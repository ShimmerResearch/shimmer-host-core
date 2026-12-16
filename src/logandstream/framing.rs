//! The framers for the two modes in which the device sends a stream rather than replies.
//!
//! `DataPacketFramer` splits the bytes a streaming Shimmer sends into data packets: a port of the
//! streaming half of the Java `LogAndStreamProtocol.receive`. Bytes may arrive in any chunks. A
//! packet is `[0x00][packet_size bytes][checksum]`; with checksums on, a packet whose checksum
//! does not match is skipped one byte at a time until the stream lines up again, and with them
//! off, the bytes after a packet must start the next frame (0x00, an ACK, or one of the frames
//! below that start with 0x8A). A command answered while the device streams arrives between
//! packets as an in-stream reply, `[ACK][0x8A][opcode][payload][checksum]` (the firmware's
//! INSTREAM_CMD_RESPONSE), or, for a command that is only acknowledged, as a bare ACK, or a bare
//! NACK where the firmware refuses it. So does a status the firmware pushes unasked,
//! `[ACK][0x8A][0x71][status][checksum]`, or without the ACK once a host has turned that prefix
//! off (SET_INSTREAM_RESPONSE_ACK_PREFIX_STATE), its checksum then over the rest
//! (log-and-stream-common `Comms/shimmer_bt_uart.c` `ShimBt_instreamStatusRespSend`). Once the
//! link has opted in to the event channel (DEV-971), its record frames,
//! `[0x8A][0xBB][length][record][CRC-16]`, come between packets too, with no ACK and their own CRC
//! (`event_channel`).
//!
//! `DataRateFramer` does the same for the data-rate test's packets (SET_DATA_RATE_TEST).

use crate::common::crc::crc;
use crate::logandstream::event_channel::{self, EventRecord, FrameLength};
use crate::logandstream::protocol::{
    DATA_RATE_TEST_RESPONSE, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, VBATT_RESPONSE,
};

pub const DATA_PACKET: u8 = 0x00;
pub const ACK: u8 = 0xFF;
/// The firmware's refusal of a command, NACK_COMMAND_PROCESSED.
pub const NACK: u8 = 0xFE;
/// `[0xA5][counter u32 LE]`: the firmware's DATA_RATE_TEST_PACKET_SIZE.
pub const DATA_RATE_TEST_PACKET_SIZE: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// One data packet, without its header byte and checksum.
    Packet(Vec<u8>),
    /// The acknowledgement the caller said to expect, such as STOP_STREAMING's.
    Ack,
    /// The refusal the caller said may come instead of it, to a command sent mid-stream.
    Nack,
    /// An in-stream reply: the nested response opcode, and its payload without the checksum.
    InStream { opcode: u8, payload: Vec<u8> },
    /// An event channel record, from a frame whose own CRC checked out.
    Event(EventRecord),
    /// Bytes dropped to resynchronise, reported before the frame that followed them.
    Dropped(usize),
}

enum BareAck {
    Found,
    Not,
    /// The bytes so far could still be one.
    Incomplete,
}

/// What the bytes at a 0x8A are, as a status pushed without its ACK prefix.
enum UnprefixedStatus {
    /// One, this long with its checksum.
    Frame(usize),
    Not,
    /// The bytes so far could still be one.
    NeedMore,
}

pub struct DataPacketFramer {
    packet_size: usize,
    crc_bytes: usize,
    rx: Vec<u8>,
    dropped: usize,
    ack_expected: bool,
    /// A command sent mid-stream may be refused: a NACK between packets is its answer, not noise.
    nack_expected: bool,
    /// The in-stream replies asked for and not yet framed, by their nested opcode.
    in_stream_expected: Vec<u8>,
    /// The status bytes in a status frame, if known.
    status_bytes: Option<usize>,
    /// Whether event record frames may come: the link has opted in.
    event_frames: bool,
    /// Frames whose checksum failed where a frame was due, since `take_crc_failures`.
    crc_failures: u64,
    /// Where each read's bytes start in `rx`, and when that read arrived (`push_at`): a packet's
    /// arrival is its last byte's.
    arrivals: Vec<(usize, u64)>,
    /// The arrival of each packet framed by the current `push`, in order.
    packet_arrivals: Vec<u64>,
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
            nack_expected: false,
            in_stream_expected: Vec::new(),
            status_bytes: None,
            event_frames: false,
            crc_failures: 0,
            arrivals: Vec::new(),
            packet_arrivals: Vec::new(),
        }
    }

    /// The frames whose checksum failed since the last call: a data packet or an in-stream reply
    /// found where the frame before it ended (nothing dropped since), which the checksum then
    /// refused. Candidates tried while resynchronising after one are not counted again, so each
    /// damaged frame counts once.
    pub fn take_crc_failures(&mut self) -> u64 {
        std::mem::take(&mut self.crc_failures)
    }

    /// Whether the link has opted in to the event channel's record frames, which then come
    /// between packets. Only then are they looked for: each is taken once its own CRC checks out,
    /// and without checksums on the link a packet followed by one is confirmed by it, as by the
    /// next packet's header.
    pub fn with_event_frames(mut self, on: bool) -> Self {
        self.event_frames = on;
        self
    }

    /// The link opts in to the event channel's record frames while streaming: they are looked
    /// for from now on, as `with_event_frames` has them looked for from the start.
    pub fn expect_event_frames(&mut self) {
        self.event_frames = true;
    }

    /// How many status bytes a status frame, `[ACK][0x8A][0x71][status]`, carries: one on a
    /// Shimmer3, two on a Shimmer3R from LogAndStream v1.00.024. The firmware pushes one when its
    /// state changes unasked (a dock, the button, a low-battery stop), and a GET_STATUS given up
    /// before streaming started may still be answered. Without it, a status frame is noise.
    pub fn with_status_bytes(mut self, count: usize) -> Self {
        self.status_bytes = Some(count);
        self
    }

    /// The payload length of each in-stream reply the framer recognises, by its nested opcode.
    fn in_stream_payload_length(&self, opcode: u8) -> Option<usize> {
        match opcode {
            VBATT_RESPONSE => Some(3), // [adc LSB][adc MSB][charger status]
            STATUS_RESPONSE => self.status_bytes,
            _ => None,
        }
    }

    /// Whether `next`, the bytes after a packet or a frame sent with no checksum, start one: a
    /// packet's header, an ACK, a NACK where one may come, an event record frame, or a status
    /// pushed without its ACK prefix. None until enough of them have come to say.
    fn starts_frame(&self, next: &[u8]) -> Option<bool> {
        match *next.first()? {
            DATA_PACKET | ACK => Some(true),
            NACK if self.nack_expected => Some(true),
            INSTREAM_CMD_RESPONSE => {
                if self.event_frames {
                    match event_channel::frame_length(next) {
                        FrameLength::NeedMore => return None,
                        FrameLength::Frame(_) => return Some(true),
                        FrameLength::NotAFrame => {}
                    }
                }
                if self.status_bytes.is_none() {
                    return Some(false);
                }
                next.get(1).map(|&opcode| opcode == STATUS_RESPONSE)
            }
            _ => Some(false),
        }
    }

    /// A status the firmware pushed with its ACK prefix turned off, `[0x8A][0x71][status]
    /// [checksum]`, at the start of `rest` (whose first byte is 0x8A): its checksum, over the
    /// 0x8A, the opcode and the status, must check out, or with no checksum the bytes after it
    /// must start a frame, as a packet's must. A status frame is never asked for this way: a
    /// GET_STATUS reply always has its ACK.
    fn unprefixed_status(&self, rest: &[u8]) -> UnprefixedStatus {
        let Some(n) = self.status_bytes else {
            return UnprefixedStatus::Not;
        };
        match rest.get(1) {
            None => return UnprefixedStatus::NeedMore,
            Some(&STATUS_RESPONSE) => {}
            Some(_) => return UnprefixedStatus::Not,
        }
        let framed = 2 + n;
        if self.crc_bytes > 0 {
            if rest.len() < framed + self.crc_bytes {
                return UnprefixedStatus::NeedMore;
            }
            let expected = crc(&rest[..framed]);
            if rest[framed..framed + self.crc_bytes] != expected[..self.crc_bytes] {
                return UnprefixedStatus::Not;
            }
            return UnprefixedStatus::Frame(framed + self.crc_bytes);
        }
        if rest.len() < framed {
            return UnprefixedStatus::NeedMore;
        }
        match self.starts_frame(&rest[framed..]) {
            None => UnprefixedStatus::NeedMore,
            Some(true) => UnprefixedStatus::Frame(framed),
            Some(false) => UnprefixedStatus::Not,
        }
    }

    /// The next ACK in the stream answers a command (START_ or STOP_STREAMING), not noise.
    pub fn expect_ack(&mut self) {
        self.ack_expected = true;
    }

    /// The ACK expected is no longer awaited (it did not come in time).
    pub fn stop_expecting_ack(&mut self) {
        self.ack_expected = false;
    }

    /// The command whose ACK is expected may be refused instead (a log's start the device cannot
    /// carry out, a feature the firmware does not have): a NACK where a frame is due, with its
    /// checksum when the link has them, is then taken as `Frame::Nack`. Otherwise a 0xFE between
    /// packets is noise.
    pub fn expect_nack(&mut self) {
        self.nack_expected = true;
    }

    /// No NACK is awaited any more.
    pub fn stop_expecting_nack(&mut self) {
        self.nack_expected = false;
    }

    /// A command was sent whose reply comes in-stream, with this nested opcode (GET_VBATT's 0x94,
    /// GET_STATUS's 0x71). Until it arrives, an ACK that ends the bytes so far may be the start of
    /// that reply rather than STOP_STREAMING's ACK, so it waits for the byte after it.
    pub fn expect_in_stream_reply(&mut self, opcode: u8) {
        self.in_stream_expected.push(opcode);
    }

    /// The reply with this opcode is no longer awaited (it did not come in time).
    pub fn stop_expecting_in_stream_reply(&mut self, opcode: u8) {
        if let Some(i) = self.in_stream_expected.iter().position(|&o| o == opcode) {
            self.in_stream_expected.remove(i);
        }
    }

    /// Bytes received from the device at `arrival_ms`, in the order they arrived: each frame,
    /// with its arrival. A packet arrived with the read that carried its last byte (its checksum's,
    /// with checksums on), as in the Java driver's replay of the recorded sessions
    /// (`tests/data/java_*_session.csv`, System_Timestamp). Without checksums the read that frames
    /// it is a later one, the one that starts the next frame, so the packet keeps its own.
    pub fn push_at(&mut self, bytes: &[u8], arrival_ms: u64) -> Vec<(Frame, u64)> {
        if !bytes.is_empty() {
            self.arrivals.push((self.rx.len(), arrival_ms));
        }
        let frames = self.push(bytes);
        let mut packets = std::mem::take(&mut self.packet_arrivals).into_iter();
        frames
            .into_iter()
            .map(|frame| {
                let at = match frame {
                    Frame::Packet(_) => packets.next().unwrap_or(arrival_ms),
                    _ => arrival_ms,
                };
                (frame, at)
            })
            .collect()
    }

    /// When the byte at `offset` in `rx` arrived, if `push_at` said.
    fn arrival_of(&self, offset: usize) -> Option<u64> {
        self.arrivals
            .iter()
            .rev()
            .find(|(start, _)| *start <= offset)
            .map(|(_, ms)| *ms)
    }

    /// Bytes received from the device, in the order they arrived.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Frame> {
        self.rx.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut at = 0; // consumed so far; drained once at the end
        while at < self.rx.len() {
            let rest = &self.rx[at..];
            if self.event_frames && rest[0] == INSTREAM_CMD_RESPONSE {
                match event_channel::frame_length(rest) {
                    FrameLength::NeedMore => break,
                    FrameLength::Frame(length) => {
                        let record = event_channel::parse_frame(&rest[..length]);
                        self.report_dropped(&mut out);
                        out.extend(record.map(Frame::Event));
                        at += length;
                        continue;
                    }
                    FrameLength::NotAFrame => {}
                }
            }
            if rest[0] == INSTREAM_CMD_RESPONSE {
                match self.unprefixed_status(rest) {
                    UnprefixedStatus::NeedMore => break,
                    UnprefixedStatus::Frame(length) => {
                        let frame = Frame::InStream {
                            opcode: STATUS_RESPONSE,
                            payload: rest[2..length - self.crc_bytes].to_vec(),
                        };
                        // As a status frame with its ACK: whatever the reply asked for, it is
                        // taken as said.
                        self.stop_expecting_in_stream_reply(STATUS_RESPONSE);
                        self.report_dropped(&mut out);
                        out.push(frame);
                        at += length;
                        continue;
                    }
                    UnprefixedStatus::Not => {}
                }
            }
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
                    match self.starts_frame(&rest[1 + size..]) {
                        None => break,
                        Some(starts) => starts,
                    }
                };
                if !valid {
                    if self.crc_bytes > 0 && self.dropped == 0 {
                        self.crc_failures += 1;
                    }
                    // A packet followed by a bare ACK, when one is awaited, is framed on the
                    // ACK's own checksum: only the packet is dropped, and the ACK is taken
                    // (ShimmerBluetooth.processPacket, isBareAckCrcSoFar). Its slot ends where
                    // the packet's length says, whatever its checksum.
                    if self.ack_expected && self.crc_bytes > 0 {
                        let slot = needed;
                        match self.bare_ack_at(rest, slot) {
                            BareAck::Incomplete => break,
                            BareAck::Found => {
                                self.dropped += slot;
                                self.report_dropped(&mut out);
                                out.push(Frame::Ack);
                                self.ack_expected = false;
                                at += slot + 1 + self.crc_bytes;
                                break;
                            }
                            BareAck::Not => {}
                        }
                    }
                    at += 1;
                    self.dropped += 1;
                    continue;
                }
                let payload = rest[1..1 + size].to_vec();
                self.report_dropped(&mut out);
                if let Some(ms) = self.arrival_of(at + size + self.crc_bytes) {
                    self.packet_arrivals.push(ms);
                }
                out.push(Frame::Packet(payload));
                at += 1 + size + self.crc_bytes;
            } else if rest[0] == ACK && rest.len() >= 2 && rest[1] == INSTREAM_CMD_RESPONSE {
                // With checksums on, STOP_STREAMING's ACK is [ACK][0xF4...], so 0x8A after an ACK
                // is always an in-stream reply.
                if rest.len() < 3 {
                    break;
                }
                // With them off, an awaited ACK with an event record frame straight after it is
                // the command's bare ACK: a frame has no ACK of its own, and the firmware sends
                // the inputs' state straight after an opt-in's.
                if self.crc_bytes == 0
                    && self.ack_expected
                    && self.event_frames
                    && rest[2] == event_channel::EVENT_RECORD_RESPONSE
                {
                    at += 1;
                    self.ack_expected = false;
                    self.report_dropped(&mut out);
                    out.push(Frame::Ack);
                    break;
                }
                let Some(length) = self.in_stream_payload_length(rest[2]) else {
                    // A reply of unknown length: noise to the framer.
                    at += 1;
                    self.dropped += 1;
                    continue;
                };
                let framed = 3 + length;
                if rest.len() < framed + self.crc_bytes {
                    break;
                }
                if self.crc_bytes > 0 {
                    let expected = crc(&rest[..framed]);
                    if rest[framed] != expected[0]
                        || (self.crc_bytes == 2 && rest[framed + 1] != expected[1])
                    {
                        if self.dropped == 0 {
                            self.crc_failures += 1;
                        }
                        at += 1;
                        self.dropped += 1;
                        continue;
                    }
                }
                let frame = Frame::InStream {
                    opcode: rest[2],
                    payload: rest[3..framed].to_vec(),
                };
                // The reply asked for, if it was: a status frame may also be pushed unasked.
                self.stop_expecting_in_stream_reply(rest[2]);
                self.report_dropped(&mut out);
                out.push(frame);
                at += framed + self.crc_bytes;
            } else if rest[0] == ACK
                && rest.len() < 2
                && (!self.in_stream_expected.is_empty() || !self.ack_expected)
            {
                // Perhaps the start of the reply asked for, or of a status frame pushed unasked:
                // wait for the byte after it. (STOP_STREAMING's ACK without checksums cannot.)
                break;
            } else if rest[0] == ACK && self.ack_expected {
                // With checksums on, an ACK is taken only with its own checksum after it, so a
                // 0xFF in a corrupted packet the stream is resynchronising through is not
                // (ShimmerBluetooth.processAckAtStartOfBuffer).
                match self.bare_ack_at(rest, 0) {
                    BareAck::Incomplete => break,
                    BareAck::Not => {
                        at += 1;
                        self.dropped += 1;
                        continue;
                    }
                    BareAck::Found => {}
                }
                at += 1 + self.crc_bytes;
                self.ack_expected = false;
                self.report_dropped(&mut out);
                out.push(Frame::Ack);
                // An ACK changes what the bytes after it mean (after STOP_STREAMING's, they are
                // no longer stream), so stop: the caller continues with `push(&[])` or takes them
                // back with `take_buffered`.
                break;
            } else if rest[0] == NACK && self.nack_expected {
                // As an ACK: taken only with its own checksum after it, when the link has them.
                match self.bare_reply_at(rest, 0, NACK) {
                    BareAck::Incomplete => break,
                    BareAck::Not => {
                        at += 1;
                        self.dropped += 1;
                        continue;
                    }
                    BareAck::Found => {}
                }
                at += 1 + self.crc_bytes;
                self.nack_expected = false;
                self.report_dropped(&mut out);
                out.push(Frame::Nack);
                // The caller says what it expects next, as after an ACK.
                break;
            } else {
                at += 1;
                self.dropped += 1;
            }
        }
        self.rx.drain(..at);
        // The read that carried the first byte still held is kept, its start moved to 0.
        let kept = self.arrivals.iter().rposition(|(start, _)| *start <= at);
        if let Some(k) = kept {
            self.arrivals.drain(..k);
        }
        for (start, _) in self.arrivals.iter_mut() {
            *start = start.saturating_sub(at);
        }
        if self.rx.is_empty() {
            self.arrivals.clear();
        }
        out
    }

    /// Whether `bytes[at..]` is a bare ACK with its checksum, as far as the bytes go. Nothing else
    /// starts that way: an in-stream reply goes on 0x8A, and no response opcode is the checksum's
    /// first byte. Without checksums, any ACK is one.
    fn bare_ack_at(&self, bytes: &[u8], at: usize) -> BareAck {
        self.bare_reply_at(bytes, at, ACK)
    }

    /// The same for a one-byte reply, `reply`: an ACK or a NACK.
    fn bare_reply_at(&self, bytes: &[u8], at: usize, reply: u8) -> BareAck {
        if bytes.len() <= at {
            return BareAck::Incomplete;
        }
        if bytes[at] != reply {
            return BareAck::Not;
        }
        let expected = crc(&[reply]);
        let received = &bytes[at + 1..bytes.len().min(at + 1 + self.crc_bytes)];
        if received.iter().zip(expected).any(|(b, e)| *b != e) {
            BareAck::Not
        } else if received.len() < self.crc_bytes {
            BareAck::Incomplete
        } else {
            BareAck::Found
        }
    }

    /// The bytes received but not yet framed, which the framer gives up.
    pub fn take_buffered(&mut self) -> Vec<u8> {
        self.arrivals.clear();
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
/// rules were worked out on the bench.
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

    fn battery_reply(with_crc: bool) -> Vec<u8> {
        let mut r = vec![ACK, INSTREAM_CMD_RESPONSE, VBATT_RESPONSE, 0x30, 0x0B, 0x40];
        if with_crc {
            let c = crc(&r);
            r.push(c[0]);
        }
        r
    }

    fn battery_frame() -> Frame {
        Frame::InStream {
            opcode: VBATT_RESPONSE,
            payload: vec![0x30, 0x0B, 0x40],
        }
    }

    #[test]
    fn an_in_stream_reply_between_packets_is_framed_on_its_own() {
        for with_crc in [true, false] {
            let bytes: Vec<u8> = [
                packet(4, 0x11, with_crc),
                battery_reply(with_crc),
                packet(4, 0x22, with_crc),
                packet(4, 0x33, with_crc),
            ]
            .concat();
            let mut f = DataPacketFramer::new(4, with_crc as usize);
            f.expect_in_stream_reply(VBATT_RESPONSE);
            let frames: Vec<Frame> = bytes.iter().flat_map(|b| f.push(&[*b])).collect();
            // Without checksums, the last packet waits for the header after it.
            let mut expected = vec![
                Frame::Packet(vec![0x11; 4]),
                battery_frame(),
                Frame::Packet(vec![0x22; 4]),
            ];
            if with_crc {
                expected.push(Frame::Packet(vec![0x33; 4]));
            }
            assert_eq!(frames, expected, "checksums {}", with_crc);
        }
    }

    #[test]
    fn a_status_frame_between_packets_is_framed_on_its_own() {
        // Pushed by the firmware unasked, or a late reply to GET_STATUS. A Shimmer3R's second status byte is usually 0x00, which would look like a packet's
        // header if the frame were dropped as noise. Fed one byte at a time.
        for with_crc in [true, false] {
            let mut status = vec![ACK, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, 0x24, 0x00];
            if with_crc {
                let c = crc(&status);
                status.push(c[0]);
            }
            let bytes: Vec<u8> = [
                packet(4, 0x11, with_crc),
                status,
                packet(4, 0x22, with_crc),
                packet(4, 0x33, with_crc),
            ]
            .concat();
            let mut f = DataPacketFramer::new(4, with_crc as usize).with_status_bytes(2);
            let frames: Vec<Frame> = bytes.iter().flat_map(|b| f.push(&[*b])).collect();
            let mut expected = vec![
                Frame::Packet(vec![0x11; 4]),
                Frame::InStream {
                    opcode: STATUS_RESPONSE,
                    payload: vec![0x24, 0x00],
                },
                Frame::Packet(vec![0x22; 4]),
            ];
            if with_crc {
                expected.push(Frame::Packet(vec![0x33; 4]));
            }
            assert_eq!(frames, expected, "checksums {}", with_crc);
        }
    }

    /// `bytes`, then `crc_bytes` of their checksum, low byte first, as the firmware appends it.
    fn with_checksum(bytes: &[u8], crc_bytes: usize) -> Vec<u8> {
        let mut v = bytes.to_vec();
        v.extend_from_slice(&crc(bytes)[..crc_bytes]);
        v
    }

    #[test]
    fn a_status_push_between_packets_is_framed_in_every_shape_the_firmware_sends() {
        // ShimBt_instreamStatusRespSend: [ACK if the prefix is on][0x8A][0x71][status bytes]
        // [checksum over all of it, if the link's checksum is on], one status byte on a
        // Shimmer3 and two on a Shimmer3R, the second here 0x02: audio recording (DEV-99). Whole,
        // and one byte at a time; with no checksum, the last packet waits for the header after
        // it.
        for crc_bytes in 0..=2 {
            for status in [vec![0x3C], vec![0x3C, 0x02]] {
                for prefix in [true, false] {
                    let mut push = if prefix { vec![ACK] } else { Vec::new() };
                    push.extend([INSTREAM_CMD_RESPONSE, STATUS_RESPONSE]);
                    push.extend(&status);
                    let push = with_checksum(&push, crc_bytes);
                    let packet = |fill: u8| {
                        with_checksum(&[&[DATA_PACKET][..], &[fill; 4]].concat(), crc_bytes)
                    };
                    let bytes = [packet(0x11), push, packet(0x22), packet(0x33)].concat();
                    let mut expected = vec![
                        Frame::Packet(vec![0x11; 4]),
                        Frame::InStream {
                            opcode: STATUS_RESPONSE,
                            payload: status.clone(),
                        },
                        Frame::Packet(vec![0x22; 4]),
                    ];
                    if crc_bytes > 0 {
                        expected.push(Frame::Packet(vec![0x33; 4]));
                    }
                    let what = format!(
                        "{} checksum byte(s), {} status byte(s), prefix {}",
                        crc_bytes,
                        status.len(),
                        prefix
                    );
                    let new =
                        || DataPacketFramer::new(4, crc_bytes).with_status_bytes(status.len());
                    assert_eq!(new().push(&bytes), expected, "{}, whole", what);
                    let mut f = new();
                    let frames: Vec<Frame> = bytes.iter().flat_map(|b| f.push(&[*b])).collect();
                    assert_eq!(frames, expected, "{}, a byte at a time", what);
                }
            }
        }
    }

    #[test]
    fn a_status_push_without_its_prefix_is_taken_only_whole() {
        // With checksums on, one whose checksum fails is dropped and the stream lines up again.
        let mut push = with_checksum(&[INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, 0x3C, 0x02], 1);
        push[3] ^= 0x01;
        let bytes: Vec<u8> = [packet(4, 0x11, true), push, packet(4, 0x22, true)].concat();
        let frames = DataPacketFramer::new(4, 1)
            .with_status_bytes(2)
            .push(&bytes);
        assert_eq!(
            frames,
            vec![
                Frame::Packet(vec![0x11; 4]),
                Frame::Dropped(5),
                Frame::Packet(vec![0x22; 4])
            ]
        );
        // With them off, the bytes after it must start a frame, as after a packet; a 0x8A before
        // anything else is noise.
        let push = [INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, 0x3C, 0x02];
        let bytes: Vec<u8> = [
            packet(4, 0x11, false),
            push.to_vec(),
            vec![0x42],
            packet(4, 0x22, false),
            vec![ACK],
        ]
        .concat();
        let mut f = DataPacketFramer::new(4, 0).with_status_bytes(2);
        f.expect_ack();
        assert_eq!(
            f.push(&bytes),
            vec![
                Frame::Packet(vec![0x11; 4]),
                Frame::Dropped(5),
                Frame::Packet(vec![0x22; 4]),
                Frame::Ack
            ]
        );
        let bytes: Vec<u8> = [
            packet(4, 0x11, false),
            vec![INSTREAM_CMD_RESPONSE, 0x72],
            packet(4, 0x22, false),
            vec![ACK],
        ]
        .concat();
        let mut f = DataPacketFramer::new(4, 0).with_status_bytes(2);
        f.expect_ack();
        assert_eq!(
            f.push(&bytes),
            vec![Frame::Dropped(7), Frame::Packet(vec![0x22; 4]), Frame::Ack]
        );
    }

    #[test]
    fn with_a_bad_checksum_an_in_stream_reply_is_dropped() {
        let mut reply = battery_reply(true);
        reply[4] ^= 0x01;
        let bytes: Vec<u8> = [packet(4, 0x11, true), reply, packet(4, 0x22, true)].concat();
        let frames = DataPacketFramer::new(4, 1).push(&bytes);
        assert_eq!(
            frames,
            vec![
                Frame::Packet(vec![0x11; 4]),
                Frame::Dropped(7),
                Frame::Packet(vec![0x22; 4])
            ]
        );
    }

    #[test]
    fn without_checksums_a_last_ack_waits_while_a_reply_is_expected() {
        // STOP_STREAMING has been sent, and GET_VBATT's reply is still to come: a lone 0xFF at
        // the end may start either.
        let mut f = DataPacketFramer::new(4, 0);
        f.expect_ack();
        f.expect_in_stream_reply(VBATT_RESPONSE);
        let frames = f.push(&[packet(4, 0x11, false), vec![ACK]].concat());
        assert_eq!(frames, vec![Frame::Packet(vec![0x11; 4])]);
        // It was the reply's, and the stop's ACK follows.
        assert_eq!(f.push(&battery_reply(false)[1..]), vec![battery_frame()]);
        assert_eq!(f.push(&[ACK]), vec![Frame::Ack]);
    }

    #[test]
    fn a_reply_no_longer_expected_frees_a_last_ack() {
        let mut f = DataPacketFramer::new(4, 0);
        f.expect_ack();
        f.expect_in_stream_reply(VBATT_RESPONSE);
        assert_eq!(f.push(&[ACK]), vec![]);
        f.stop_expecting_in_stream_reply(VBATT_RESPONSE);
        assert_eq!(f.push(&[]), vec![Frame::Ack]);
    }

    #[test]
    fn a_status_pushed_unasked_does_not_stand_for_the_reply_awaited() {
        // GET_VBATT's reply and STOP_STREAMING's ACK are both awaited when a status is pushed:
        // a lone 0xFF after it may still start the battery reply.
        let mut f = DataPacketFramer::new(4, 0).with_status_bytes(1);
        f.expect_ack();
        f.expect_in_stream_reply(VBATT_RESPONSE);
        let push = [ACK, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, 0x24];
        let frames = f.push(&[push.to_vec(), vec![ACK]].concat());
        assert_eq!(
            frames,
            vec![Frame::InStream {
                opcode: STATUS_RESPONSE,
                payload: vec![0x24]
            }]
        );
        assert_eq!(f.push(&battery_reply(false)[1..]), vec![battery_frame()]);
        assert_eq!(f.push(&[ACK]), vec![Frame::Ack]);
    }

    #[test]
    fn a_status_asked_for_while_streaming_frees_a_last_ack_once_it_comes() {
        let mut f = DataPacketFramer::new(4, 0).with_status_bytes(1);
        f.expect_ack();
        f.expect_in_stream_reply(STATUS_RESPONSE);
        let status = [ACK, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, 0x34];
        let frames = f.push(&[status.to_vec(), vec![ACK]].concat());
        assert_eq!(
            frames,
            vec![
                Frame::InStream {
                    opcode: STATUS_RESPONSE,
                    payload: vec![0x34]
                },
                Frame::Ack
            ]
        );
    }

    #[test]
    fn an_in_stream_reply_of_unknown_length_is_noise() {
        // A status push, [ACK][0x8A][0x71][status...]: its length depends on the firmware.
        let push = [ACK, INSTREAM_CMD_RESPONSE, 0x71, 0x25, 0x00];
        let bytes: Vec<u8> = [packet(4, 0x11, true), push.to_vec(), packet(4, 0x22, true)].concat();
        let frames = DataPacketFramer::new(4, 1).push(&bytes);
        assert_eq!(
            frames,
            vec![
                Frame::Packet(vec![0x11; 4]),
                Frame::Dropped(5),
                Frame::Packet(vec![0x22; 4])
            ]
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
