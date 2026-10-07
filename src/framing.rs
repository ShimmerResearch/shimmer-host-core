//! The framers for the two modes in which the device sends a stream rather than replies.
//!
//! `DataPacketFramer` splits the bytes a streaming Shimmer sends into data packets: a port of the
//! streaming half of the Java `LogAndStreamProtocol.receive`. Bytes may arrive in any chunks. A
//! packet is `[0x00][packet_size bytes][checksum]`; with checksums on, a packet whose checksum
//! does not match is skipped one byte at a time until the stream lines up again, and with them
//! off, the byte after a packet must start the next one (0x00 or an ACK).
//!
//! `DataRateFramer` does the same for the data-rate test's packets (SET_DATA_RATE_TEST).

use crate::crc::crc;
use crate::protocol::DATA_RATE_TEST_RESPONSE;

pub const DATA_PACKET: u8 = 0x00;
pub const ACK: u8 = 0xFF;
/// `[0xA5][counter u32 LE]`: the firmware's DATA_RATE_TEST_PACKET_SIZE.
pub const DATA_RATE_TEST_PACKET_SIZE: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// One data packet, without its header byte and checksum.
    Packet(Vec<u8>),
    /// The acknowledgement the caller said to expect, such as STOP_STREAMING's.
    Ack,
    /// Bytes dropped to resynchronise, reported before the frame that followed them.
    Dropped(usize),
}

pub struct DataPacketFramer {
    packet_size: usize,
    crc_bytes: usize,
    rx: Vec<u8>,
    dropped: usize,
    ack_expected: bool,
}

impl DataPacketFramer {
    /// `packet_size` excludes the header byte and checksum; `crc_bytes` is 0, 1 or 2.
    pub fn new(packet_size: usize, crc_bytes: usize) -> Self {
        DataPacketFramer {
            packet_size,
            crc_bytes,
            rx: Vec::new(),
            dropped: 0,
            ack_expected: false,
        }
    }

    /// The next ACK in the stream answers a command (START_ or STOP_STREAMING), not noise.
    pub fn expect_ack(&mut self) {
        self.ack_expected = true;
    }

    /// Bytes received from the device, in the order they arrived.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Frame> {
        self.rx.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut at = 0; // consumed so far; drained once at the end
        while at < self.rx.len() {
            let rest = &self.rx[at..];
            if rest[0] == DATA_PACKET {
                let size = self.packet_size;
                // With no checksum, the next packet's header is what confirms this one's length.
                let needed = 1
                    + size
                    + if self.crc_bytes > 0 {
                        self.crc_bytes
                    } else {
                        1
                    };
                if rest.len() < needed {
                    break;
                }
                let valid = if self.crc_bytes > 0 {
                    let expected = crc(&rest[..1 + size]);
                    rest[1 + size] == expected[0]
                        && (self.crc_bytes < 2 || rest[2 + size] == expected[1])
                } else {
                    rest[1 + size] == DATA_PACKET || rest[1 + size] == ACK
                };
                if !valid {
                    at += 1;
                    self.dropped += 1;
                    continue;
                }
                let payload = rest[1..1 + size].to_vec();
                self.report_dropped(&mut out);
                out.push(Frame::Packet(payload));
                at += 1 + size + self.crc_bytes;
            } else if rest[0] == ACK && self.ack_expected {
                if rest.len() < 1 + self.crc_bytes {
                    break;
                }
                at += 1 + self.crc_bytes;
                self.ack_expected = false;
                self.report_dropped(&mut out);
                out.push(Frame::Ack);
                // An ACK changes what the bytes after it mean (after STOP_STREAMING's, they are
                // no longer stream), so stop: the caller continues with `push(&[])` or takes them
                // back with `take_buffered`.
                break;
            } else {
                at += 1;
                self.dropped += 1;
            }
        }
        self.rx.drain(..at);
        out
    }

    /// The bytes received but not yet framed, which the framer gives up.
    pub fn take_buffered(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.rx)
    }

    fn report_dropped(&mut self, out: &mut Vec<Frame>) {
        if self.dropped > 0 {
            out.push(Frame::Dropped(self.dropped));
            self.dropped = 0;
        }
    }
}

fn test_packet(counter: u32) -> [u8; DATA_RATE_TEST_PACKET_SIZE] {
    let c = counter.to_le_bytes();
    [DATA_RATE_TEST_RESPONSE, c[0], c[1], c[2], c[3]]
}

fn counter_of(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// The data-rate test's framer: splits what the device sends during SET_DATA_RATE_TEST into test
/// packets, `[0xA5][counter u32 LE]`, and checks their counters, which the firmware starts at 0 for
/// each test and steps by one per packet. Test packets carry no checksum and no ACK prefix,
/// whatever the session's checksum mode.
///
/// After the stop it finds where the stream ends. The firmware abandons the packet it was sending,
/// flushes, and then sends the ACK, so the stream usually ends part-way through a packet with the
/// ACK straight after, and a counter byte can be 0xFF too. But the counters make the stream
/// predictable: every byte of the next packet is known. So a 0xFF where the next byte of data
/// could not be 0xFF is the ACK; where it could, the two look alike and `ends_in_ack` says no. The
/// rules are those shimmer-web-sdk's `Shimmer3RClient.runDataRateTest` worked out on the bench.
pub struct DataRateFramer {
    /// The ACK as the device sends it in this session: 0xFF and its checksum, if any.
    ack: Vec<u8>,
    rx: Vec<u8>,
    /// The counter the next packet should carry.
    next: u32,
    packets: u64,
    missing_packets: u64,
    dropped_bytes: u64,
    stopped: bool,
    /// After the stop, the bytes stopped making sense (some lost at the very end).
    tail_broken: bool,
}

impl DataRateFramer {
    /// `crc_bytes` is the session's checksum mode, which the stop's ACK carries: 0, 1 or 2.
    pub fn new(crc_bytes: usize) -> Self {
        let mut ack = vec![ACK];
        ack.extend_from_slice(&crc(&[ACK])[..crc_bytes]);
        DataRateFramer {
            ack,
            rx: Vec::new(),
            next: 0,
            packets: 0,
            missing_packets: 0,
            dropped_bytes: 0,
            stopped: false,
            tail_broken: false,
        }
    }

    /// Bytes received from the device, in the order they arrived: framed and counted until the
    /// stop, and after it kept only to find the ACK.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.stopped {
            self.push_tail(bytes);
            return;
        }
        const N: usize = DATA_RATE_TEST_PACKET_SIZE;
        self.rx.extend_from_slice(bytes);
        let mut at = 0;
        while self.rx.len() - at >= N {
            let rest = &self.rx[at..];
            if rest[0] == DATA_RATE_TEST_RESPONSE {
                let c = counter_of(&rest[1..N]);
                if c == self.next {
                    self.accept(c);
                    at += N;
                    continue;
                }
                // Out of sequence: packets were lost, or this 0xA5 is inside a counter. Only the
                // next packet in sequence after it shows which.
                if rest.len() < 2 * N {
                    break;
                }
                if rest[N] == DATA_RATE_TEST_RESPONSE
                    && counter_of(&rest[N + 1..2 * N]) == c.wrapping_add(1)
                {
                    let gap = c.wrapping_sub(self.next);
                    if gap < 1 << 31 {
                        self.missing_packets += gap as u64;
                    }
                    self.accept(c);
                    at += N;
                    continue;
                }
            }
            self.dropped_bytes += 1;
            at += 1;
        }
        self.rx.drain(..at);
    }

    /// Up to the stop: (whole packets, packets missing by their counters, bytes not in a whole
    /// packet).
    pub fn counts(&self) -> (u64, u64, u64) {
        (self.packets, self.missing_packets, self.dropped_bytes)
    }

    /// The stop was sent: what arrives from now on is the end of the stream, no longer counted.
    pub fn stop(&mut self) {
        self.stopped = true;
        let rest = std::mem::take(&mut self.rx);
        self.push_tail(&rest);
    }

    /// Whether the stream, as received since the stop, ends in the stop's ACK rather than in test
    /// data.
    pub fn ends_in_ack(&self) -> bool {
        if !self.stopped || self.tail_broken || !self.rx.ends_with(&self.ack) {
            return false;
        }
        // How many bytes of a cut packet came before the candidate ACK.
        let cut = self.rx.len() - self.ack.len();
        let next = test_packet(self.next);
        // On a packet boundary only 0xA5 can be data. Inside a cut packet, the bytes before it
        // must be the packet predicted, and the candidate must sit where the data could not have
        // been 0xFF: where it could, data and ACK look alike.
        cut == 0 || (self.rx[..cut] == next[..cut] && next[cut] != ACK)
    }

    fn accept(&mut self, counter: u32) {
        self.packets += 1;
        self.next = counter.wrapping_add(1);
    }

    /// After the stop, whole packets in sequence are passed over, and what follows them is kept:
    /// a packet cut short, then the ACK.
    fn push_tail(&mut self, bytes: &[u8]) {
        if self.tail_broken {
            return;
        }
        const N: usize = DATA_RATE_TEST_PACKET_SIZE;
        self.rx.extend_from_slice(bytes);
        let mut at = 0;
        while self.rx.len() - at >= N && self.rx[at..at + N] == test_packet(self.next) {
            self.next = self.next.wrapping_add(1);
            at += N;
        }
        self.rx.drain(..at);
        // Longer than a cut packet and the ACK: not the end of a stream as it should be.
        if self.rx.len() > N - 1 + self.ack.len() {
            self.tail_broken = true;
            self.rx.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(size: usize, fill: u8, with_crc: bool) -> Vec<u8> {
        let mut p = vec![DATA_PACKET];
        p.extend(std::iter::repeat_n(fill, size));
        if with_crc {
            let c = crc(&p);
            p.push(c[0]);
        }
        p
    }

    #[test]
    fn a_packet_split_anywhere_comes_out_whole() {
        let bytes: Vec<u8> = [packet(4, 0x11, true), packet(4, 0x22, true)].concat();
        let mut f = DataPacketFramer::new(4, 1);
        let frames: Vec<Frame> = bytes.iter().flat_map(|b| f.push(&[*b])).collect();
        assert_eq!(
            frames,
            vec![Frame::Packet(vec![0x11; 4]), Frame::Packet(vec![0x22; 4])]
        );
    }

    #[test]
    fn a_bad_checksum_is_skipped_and_reported() {
        let mut bad = packet(4, 0x11, true);
        bad[2] ^= 0xFF;
        let bytes: Vec<u8> = [bad, packet(4, 0x22, true)].concat();
        let frames = DataPacketFramer::new(4, 1).push(&bytes);
        assert_eq!(
            frames,
            vec![Frame::Dropped(6), Frame::Packet(vec![0x22; 4])]
        );
    }

    #[test]
    fn without_checksums_the_next_header_confirms_a_packet() {
        let bytes: Vec<u8> = [packet(4, 0x11, false), packet(4, 0x22, false), vec![ACK]].concat();
        let mut f = DataPacketFramer::new(4, 0);
        f.expect_ack();
        let frames = f.push(&bytes);
        assert_eq!(
            frames,
            vec![
                Frame::Packet(vec![0x11; 4]),
                Frame::Packet(vec![0x22; 4]),
                Frame::Ack
            ]
        );
    }

    fn test_stream(first: u32, count: u32) -> Vec<u8> {
        (0..count)
            .flat_map(|i| test_packet(first.wrapping_add(i)))
            .collect()
    }

    #[test]
    fn test_packets_are_counted_however_the_bytes_are_split() {
        let mut f = DataRateFramer::new(0);
        for b in test_stream(0, 20) {
            f.push(&[b]);
        }
        assert_eq!(f.counts(), (20, 0, 0));
    }

    #[test]
    fn a_lost_test_packet_and_a_lost_byte_are_counted() {
        let mut bytes = test_stream(0, 3);
        bytes.extend(test_stream(4, 2)); // packet 3 lost whole
        let mut cut = test_packet(6).to_vec();
        cut.remove(3); // one byte of packet 6 lost: its other 4 are unusable
        bytes.extend(cut);
        bytes.extend(test_stream(7, 3));
        let mut f = DataRateFramer::new(0);
        f.push(&bytes);
        assert_eq!(f.counts(), (8, 2, 4));
    }

    #[test]
    fn a_test_counter_wraps_without_a_gap() {
        let mut f = DataRateFramer::new(0);
        f.next = u32::MAX - 1;
        let mut bytes = test_stream(u32::MAX - 1, 2);
        bytes.extend(test_stream(0, 2));
        f.push(&bytes);
        assert_eq!(f.counts(), (4, 0, 0));
    }

    /// Packets 0..10 counted, the stop sent, then `tail` and (if `ack`) the session's ACK.
    fn stopped(crc_bytes: usize, tail: &[u8], ack: bool) -> DataRateFramer {
        let mut f = DataRateFramer::new(crc_bytes);
        f.push(&test_stream(0, 10));
        f.stop();
        let mut bytes = tail.to_vec();
        if ack {
            bytes.extend(f.ack.clone());
        }
        f.push(&bytes);
        f
    }

    #[test]
    fn the_stop_ack_is_found_on_a_packet_boundary_or_inside_a_cut_packet() {
        for crc_bytes in 0..=2 {
            for cut in 0..DATA_RATE_TEST_PACKET_SIZE {
                // Two packets in flight when the stop went out, then the one it cut short.
                let mut tail = test_stream(10, 2);
                tail.extend_from_slice(&test_packet(12)[..cut]);
                let f = stopped(crc_bytes, &tail, true);
                assert!(
                    f.ends_in_ack(),
                    "checksum bytes {}, cut after {}",
                    crc_bytes,
                    cut
                );
                assert_eq!(
                    f.counts(),
                    (10, 0, 0),
                    "bytes after the stop are not counted"
                );
                assert!(
                    !stopped(crc_bytes, &tail, false).ends_in_ack(),
                    "no ACK yet"
                );
            }
        }
    }

    #[test]
    fn a_test_counter_byte_of_0xff_where_the_ack_would_be_is_not_taken_for_it() {
        // Packet 0x1FF's first counter byte is 0xFF: cut after its first byte, the next byte of
        // data would be 0xFF too, so data and ACK look alike.
        let mut f = DataRateFramer::new(0);
        f.push(&test_stream(0, 0x1FF));
        f.stop();
        f.push(&[DATA_RATE_TEST_RESPONSE, ACK]);
        assert!(!f.ends_in_ack());
    }

    #[test]
    fn bytes_lost_at_the_end_leave_no_ack_to_find() {
        let mut tail = test_stream(10, 1);
        tail.remove(2);
        tail.extend(test_stream(11, 1));
        assert!(!stopped(1, &tail, true).ends_in_ack());
    }
}
