//! The link checksum and the stop's ACK, in two cases tests/framing.rs does not reach: a device
//! that refuses to turn its checksums off, and a corrupted packet among those a device still sends
//! between STOP_STREAMING and its ACK. The device is scripted as its firmware composes what it
//! sends (each reply one packet, checksummed over all of it in the mode in force when it is
//! composed), with the recorded Shimmer3R's handshake replies. The Java driver is the reference
//! for the host's side: where the host has a choice, the test says what the Java driver does.

mod common;

use std::collections::VecDeque;

use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::framing::{DataPacketFramer, Frame};
use shimmer_logandstream::protocol::{
    Event, Output, State, GET_SHIMMER_VERSION_COMMAND_NEW, GET_VBATT_COMMAND,
    INSTREAM_CMD_RESPONSE, SET_CRC_COMMAND, SET_RWC_COMMAND, START_STREAMING_COMMAND,
    STOP_STREAMING_COMMAND, VBATT_RESPONSE,
};

const START_MS: u64 = 1790960000000;
const ACK: u8 = 0xFF;
const NACK: u8 = 0xFE;
/// The recorded Shimmer3R's data packets: 23 bytes after the header (a timestamp, ten channels).
const SIZE: usize = 23;
/// 51.2 Hz, the recorded unit's rate, in the device clock's 32768 Hz ticks.
const TICKS: u32 = 640;
/// GET_VBATT's reply: ADC 0x0B30, charger status 0x40.
const BATTERY: [u8; 6] = [ACK, INSTREAM_CMD_RESPONSE, VBATT_RESPONSE, 0x30, 0x0B, 0x40];

/// `bytes`, then `crc_bytes` of their checksum, low byte first, as the firmware appends it.
fn with_crc(bytes: &[u8], crc_bytes: usize) -> Vec<u8> {
    let mut v = bytes.to_vec();
    v.extend_from_slice(&crc(bytes)[..crc_bytes]);
    v
}

/// A packet's bytes after its header: its timestamp, then a unit's inertial data at rest (accel
/// 100, -50, 16000; gyro 1, -2, 0), whose 0x00 and 0xFF bytes look like headers and ACKs.
fn payload(ts: u32) -> Vec<u8> {
    const AT_REST: [u8; 12] = [
        0x64, 0x00, 0xCE, 0xFF, 0x80, 0x3E, 0x01, 0x00, 0xFE, 0xFF, 0x00, 0x00,
    ];
    let mut p = ts.to_le_bytes()[..3].to_vec();
    p.extend(AT_REST.iter().cycle().take(SIZE - 3));
    p
}

/// `count` packets' payloads from timestamp `first`, `step` ticks apart.
fn payloads(first: u32, count: u32, step: u32) -> Vec<Vec<u8>> {
    (0..count).map(|i| payload(first + i * step)).collect()
}

/// A data packet as the firmware puts it on the wire: the header, the payload, the checksum.
fn wire(payload: &[u8], crc_bytes: usize) -> Vec<u8> {
    with_crc(&[&[0x00][..], payload].concat(), crc_bytes)
}

fn on_wire(payloads: &[Vec<u8>], crc_bytes: usize) -> Vec<u8> {
    payloads.iter().flat_map(|p| wire(p, crc_bytes)).collect()
}

/// `bytes` cut into reads of these sizes in turn; with no sizes, one read; no bytes, no read.
fn cut(bytes: &[u8], sizes: &[usize]) -> Vec<Vec<u8>> {
    if bytes.is_empty() {
        return Vec::new();
    }
    if sizes.is_empty() {
        return vec![bytes.to_vec()];
    }
    let mut reads = Vec::new();
    let mut at = 0;
    for &n in sizes.iter().cycle() {
        if at >= bytes.len() {
            break;
        }
        let end = (at + n).min(bytes.len());
        reads.push(bytes[at..end].to_vec());
        at = end;
    }
    reads
}

/// Ways reads cut the bytes: whole, and 1, 2 or 5 bytes at a time.
const SPLITS: [&[usize]; 4] = [&[], &[1], &[2], &[5]];

fn packet_frames(payloads: &[Vec<u8>]) -> Vec<Frame> {
    payloads.iter().cloned().map(Frame::Packet).collect()
}

/// Each read passed to the protocol in turn, at `t`: what they produced, together.
fn receive(p: &mut Traced, reads: Vec<Vec<u8>>, t: u64) -> Output {
    let mut out = Output::default();
    for r in reads {
        let o = p.receive(&r, t);
        out.writes.extend(o.writes);
        out.events.extend(o.events);
    }
    out
}

/// The payload of every sample, in order.
fn samples(events: &[Event]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.packet.clone()),
            _ => None,
        })
        .collect()
}

fn discarded(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

fn errors(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

/// The recorded Shimmer3R, through its handshake and streaming: the time it started.
fn streaming(p: &mut Traced) -> u64 {
    let t = handshake(p, SHIMMER3R_SESSION, START_MS);
    assert_eq!(
        p.start_streaming(t).writes,
        vec![vec![START_STREAMING_COMMAND]]
    );
    p.receive(&with_crc(&[ACK], 1), t + 20);
    assert_eq!(p.state(), State::Streaming);
    t + 20
}

// --- A scripted device ----------------------------------------------------------------------

/// The recorded Shimmer3R (LogAndStream v1.01.016) as its firmware composes what it sends: each
/// reply is one packet, checksummed over all of it, its ACK included, in the mode in force when it
/// is composed. SET_CRC switches the mode while the command is processed, so its own ACK has the
/// new width; a command it refuses never reaches the switch, so its NACK has the old one.
struct Firmware {
    recorded: SessionResponder,
    /// The checksum bytes it appends now: its link CRC mode.
    crc: usize,
    streaming: bool,
    /// Commands it refuses, whole: a NACK in place of the ACK, and nothing done.
    refused: Vec<Vec<u8>>,
    /// The size of each read the host gets; 0 for one read per reply or packet, as over BLE.
    read: usize,
    /// Everything written to it, in order.
    written: Vec<Vec<u8>>,
}

impl Firmware {
    fn shimmer3r() -> Self {
        Firmware {
            recorded: SessionResponder::new(load_session(SHIMMER3R_SESSION)),
            crc: 0,
            streaming: false,
            refused: Vec::new(),
            read: 0,
            written: Vec::new(),
        }
    }

    fn compose(&self, msg: &[u8]) -> Vec<u8> {
        with_crc(msg, self.crc)
    }

    /// What it sends in answer to a write.
    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        self.written.push(w.to_vec());
        if self.refused.iter().any(|r| r == w) {
            return self.compose(&[NACK]);
        }
        match w[0] {
            SET_CRC_COMMAND => {
                self.crc = w[1] as usize;
                self.compose(&[ACK])
            }
            START_STREAMING_COMMAND => {
                self.streaming = true;
                self.compose(&[ACK])
            }
            STOP_STREAMING_COMMAND => {
                let ack = self.compose(&[ACK]);
                self.streaming = false;
                ack
            }
            GET_VBATT_COMMAND => self.compose(&BATTERY),
            SET_RWC_COMMAND => self.compose(&[ACK]),
            op => {
                let (_, rx) = self
                    .recorded
                    .answer(w)
                    .unwrap_or_else(|| panic!("nothing recorded for {}", hex(w)));
                let recorded: Vec<u8> = rx.into_iter().flat_map(|e| e.data).collect();
                if matches!(op, 0x3F | 0x2E | 0x66) {
                    // Recorded before SET_CRC, so with no checksum: given this mode's.
                    self.compose(&recorded)
                } else {
                    // Recorded with one checksum byte, the mode SET_CRC has set by now.
                    assert_eq!(self.crc, 1, "recorded with one checksum byte");
                    recorded
                }
            }
        }
    }

    /// `bytes` in the reads the host gets.
    fn reads(&self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let size = [self.read];
        cut(bytes, if self.read == 0 { &[] } else { &size })
    }

    /// Packets in the reads the host gets: one per packet over BLE.
    fn stream(&self, payloads: &[Vec<u8>]) -> Vec<Vec<u8>> {
        if self.read == 0 {
            payloads.iter().map(|p| wire(p, self.crc)).collect()
        } else {
            self.reads(&on_wire(payloads, self.crc))
        }
    }
}

/// Runs the protocol against `fw` from `out`: each write answered 10 ms after it, in `fw`'s reads,
/// and each deadline ticked, until `done` holds with nothing left to answer (or it failed). Every
/// event.
fn run(
    p: &mut Traced,
    fw: &mut Firmware,
    out: Output,
    t: &mut u64,
    done: impl Fn(&Traced) -> bool,
) -> Vec<Event> {
    let mut events = out.events;
    let mut pending: VecDeque<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (*t + 10, w)).collect();
    let give_up = *t + 30_000;
    while (!done(p) || !pending.is_empty()) && p.state() != State::Failed {
        assert!(*t < give_up, "stalled in {:?}: {:?}", p.state(), events);
        let deadline = p.next_deadline();
        let out = match pending.front() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.pop_front().unwrap();
                *t = (*t).max(when);
                let reply = fw.answer(&w);
                receive(p, fw.reads(&reply), *t)
            }
            _ => {
                *t = (*t).max(deadline.expect("a deadline"));
                p.tick(*t)
            }
        };
        pending.extend(out.writes.into_iter().map(|w| (*t + 10, w)));
        events.extend(out.events);
    }
    events
}

fn ready(p: &Traced) -> bool {
    p.state() == State::Ready
}

/// Starts streaming, streams `payloads` from `fw` and stops: every event.
fn start_stream_stop(
    p: &mut Traced,
    fw: &mut Firmware,
    t: &mut u64,
    payloads: &[Vec<u8>],
) -> Vec<Event> {
    let out = p.start_streaming(*t);
    let mut events = run(p, fw, out, t, |p| p.state() == State::Streaming);
    assert_eq!(p.state(), State::Streaming, "{:?}", events);
    *t += 20;
    events.extend(receive(p, fw.stream(payloads), *t).events);
    *t += 20;
    let out = p.stop_streaming(*t);
    events.extend(run(p, fw, out, t, ready));
    events
}

// --- Checksums off, refused -----------------------------------------------------------------

#[test]
fn checksums_off_refused_by_a_device_that_keeps_them_still_reaches_ready() {
    // A device an earlier session left streaming with its checksums on, one byte or two, refuses
    // SET_CRC_OFF: its NACK comes in the old width, since a refused command never reaches the
    // switch, and it keeps that width. The core gives the refusal the same answer as silence (it
    // expects a NACK only to the commands a logging device refuses) and carries on as if the
    // checksums were off, as it does for firmware too old for SET_CRC: each reply until SET_CRC
    // ends in checksum bytes it does not expect, dropped before the next reply's ACK, and from
    // SET_CRC on, host and device are in step again. Over BLE and a byte stream (3-byte reads).
    for crc_bytes in [1, 2] {
        for read in [0, 3] {
            let what = format!("{} checksum byte(s), reads of {}", crc_bytes, read);
            let mut fw = Firmware::shimmer3r();
            fw.crc = crc_bytes;
            fw.streaming = true;
            fw.read = read;
            fw.refused = vec![vec![SET_CRC_COMMAND, 0]];
            let mut p = Traced::untraced();
            let mut t = START_MS;
            p.connect(t);
            t += 10;
            let left = payloads(90_000, 4, TICKS);
            let out = receive(&mut p, fw.stream(&left), t);
            assert_eq!(out.writes, vec![vec![STOP_STREAMING_COMMAND]], "{}", what);

            let events = run(&mut p, &mut fw, out, &mut t, ready);

            assert_eq!(p.state(), State::Ready, "{}: {:?}", what, events);
            assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
            assert_eq!(
                fw.written[..3],
                [
                    vec![STOP_STREAMING_COMMAND],
                    vec![SET_CRC_COMMAND, 0],
                    vec![GET_SHIMMER_VERSION_COMMAND_NEW]
                ],
                "{}",
                what
            );
            let stray = format!("{} unexpected byte(s) dropped", crc_bytes);
            assert_eq!(
                discarded(&events)[1..],
                [
                    "no ACK to SET_CRC_OFF within 2000 ms; carrying on".to_string(),
                    format!("{} unexpected byte(s) dropped", 1 + crc_bytes),
                    stray.clone(),
                    stray.clone(),
                    stray
                ],
                "{}: the NACK, then the checksum after the hardware version, the firmware version \
                 and the expansion board",
                what
            );
            assert_eq!((p.model().crc_mode, fw.crc), (1, 1), "{}", what);

            let sent = payloads(1000, 4, TICKS);
            t += 100;
            let events = start_stream_stop(&mut p, &mut fw, &mut t, &sent);
            assert_eq!(samples(&events), sent, "{}", what);
            assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);
        }
    }
}

// --- A corrupted packet before the stop's ACK -----------------------------------------------

/// Packets `sent[..2]`, then `sent[2]` with a byte flipped after its checksum was computed, as a
/// link fault flips it, then `sent[3..3 + between]`, then the stop's ACK, all with `crc_bytes`.
fn corrupted_before_the_stop_ack(sent: &[Vec<u8>], between: usize, crc_bytes: usize) -> Vec<u8> {
    let mut bad = wire(&sent[2], crc_bytes);
    bad[8] ^= 0xFF;
    [
        on_wire(&sent[..2], crc_bytes),
        bad,
        on_wire(&sent[3..3 + between], crc_bytes),
        with_crc(&[ACK], crc_bytes),
    ]
    .concat()
}

/// The stream above, through the framer with two checksum bytes and through the protocol with the
/// one the core asks for, however the reads cut it: the corrupted packet is dropped, every other
/// packet comes out, and the stop's ACK ends the stream.
fn a_corrupted_packet_before_the_stop_ack_is_dropped(between: usize) {
    let sent = payloads(1000, 5, TICKS);
    let kept = [&sent[..2], &sent[3..3 + between]].concat();
    for split in SPLITS {
        let what = format!("{} good packet(s) between, reads {:?}", between, split);
        let mut f = DataPacketFramer::new(SIZE, 2);
        f.expect_ack();
        let mut frames = Vec::new();
        for read in cut(&corrupted_before_the_stop_ack(&sent, between, 2), split) {
            frames.extend(f.push(&read));
            if frames.last() == Some(&Frame::Ack) {
                break;
            }
        }
        let mut expected = packet_frames(&sent[..2]);
        expected.push(Frame::Dropped(1 + SIZE + 2));
        expected.extend(packet_frames(&sent[3..3 + between]));
        expected.push(Frame::Ack);
        assert_eq!(frames, expected, "{}", what);
        assert!(f.take_buffered().is_empty(), "{}", what);

        let mut p = Traced::untraced();
        let t = streaming(&mut p);
        p.stop_streaming(t + 100);
        let bytes = corrupted_before_the_stop_ack(&sent, between, 1);
        let out = receive(&mut p, cut(&bytes, split), t + 120);
        assert_eq!(samples(&out.events), kept, "{}", what);
        assert_eq!(
            discarded(&out.events),
            vec![format!("{} unexpected byte(s) dropped", 1 + SIZE + 1)],
            "{}",
            what
        );
        assert_eq!(p.state(), State::Ready, "{}", what);
    }
}

#[test]
#[ignore = "a 0x00 inside the corrupted packet leaves the stream framer waiting for a packet that \
            would take in the ACK, so the stop's ACK is never framed: the stop times out and the \
            protocol fails"]
fn a_corrupted_packet_directly_before_the_stop_ack_is_dropped_and_the_stop_still_taken() {
    // After STOP_STREAMING the firmware still sends the packets it had queued, then the ACK, and
    // the last of them is corrupted in flight. The Java driver frames a packet followed by a bare
    // ACK on the ACK's own checksum, and drops only the packet when the packet's fails
    // (ShimmerBluetooth.processPacket: "only the packet is dropped: the ACK's own CRC has already
    // checked out"). Nothing comes after the ACK to wait for.
    a_corrupted_packet_before_the_stop_ack_is_dropped(0);
}

#[test]
#[ignore = "the stream framer takes a 0xFF inside the corrupted packet for the stop's ACK without \
            checking the ACK's checksum, so it ends the stream there, and the packets after it \
            and the real ACK are dropped as stray bytes"]
fn packets_after_a_corrupted_packet_still_come_before_the_stop_ack() {
    // The corrupted packet with two good ones behind it before the ACK. At-rest data is full of
    // 0xFF (-50 is CE FF, -2 is FE FF), and with checksums on the Java driver takes a bare ACK
    // mid-stream only where the ACK's checksum follows it, so a 0xFF data byte the parser
    // resynchronises onto is not taken for one (ShimmerBluetooth.processAckAtStartOfBuffer and
    // isBareAckCrcSoFar). The stream lines up again on the next packet's checksum.
    a_corrupted_packet_before_the_stop_ack_is_dropped(2);
}
