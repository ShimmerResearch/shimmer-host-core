//! Stream framing, the link checksum (the firmware's BT CRC mode) and bare ACKs, as scenarios on
//! the wire. The firmware behaviour they rest on (what each reply is checksummed over, what the
//! device sends around a stop or a status push) is the device's, so it is scripted as the device
//! does it. The Java driver is the reference for the host's side: where the host has a choice,
//! the Java driver's behaviour is asserted and the test says so, and where the core does
//! otherwise, the test says why.
//!
//! Framing alone goes through `DataPacketFramer`. Sessions go through the protocol: against the
//! recorded Shimmer3R (checksums on, one byte), or against `Firmware`, a device scripted as its
//! firmware composes what it sends, for the firmware versions the recordings do not cover.
//!
//! Not covered here: a checksum mode the host chooses (the handshake always asks for one byte, as
//! the Java driver does; a mode set afterwards with `set_crc_mode` is
//! tests/logandstream/crc_mode.rs's, and is used here only where a scenario is run in every mode),
//! so neither a width changed mid-stream nor SET_INSTREAM_RESPONSE_ACK_PREFIX_STATE (0xA3), which a
//! two-byte checksum needs on some releases (but a push without the prefix, as a host before this
//! one may have left the firmware, is covered); commands sent mid-stream to set the clock or the
//! sampling rate, or to toggle the LED (a logging start and stop sent mid-stream are covered); SD
//! file transfer and SD sync; framing by timestamps and the reported rate.

use crate::common;

use std::collections::VecDeque;

use common::*;
use shimmer_host_core::common::battery::BatteryStatus;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::framing::{DataPacketFramer, Frame};
use shimmer_host_core::logandstream::model::DeviceStatus;
use shimmer_host_core::logandstream::protocol::{
    Event, Output, GET_STATUS_COMMAND, GET_VBATT_COMMAND, INSTREAM_CMD_RESPONSE, SET_CRC_COMMAND,
    START_LOGGING_ONLY_COMMAND, START_SDBT_COMMAND, START_STREAMING_COMMAND, STATUS_RESPONSE,
    STOP_LOGGING_ONLY_COMMAND, STOP_SDBT_COMMAND, STOP_STREAMING_COMMAND, VBATT_RESPONSE,
};

const START_MS: u64 = 1790960000000;
const ACK: u8 = 0xFF;
const NACK: u8 = 0xFE;
/// The recorded Shimmer3R's data packets: 23 bytes after the header (a timestamp, ten channels).
const SIZE: usize = 23;
/// 51.2 Hz, the recorded units' rate, in the device clock's 32768 Hz ticks.
const TICKS: u32 = 640;
/// The status byte of a unit with its clock set and an SD card in, idle and streaming.
const IDLE: u8 = 0x24;
const STREAMING: u8 = 0x34;
const DOCKED: u8 = 0x01;
/// GET_VBATT's reply: ADC 0x0B30, charger status 0x40.
const BATTERY: [u8; 6] = [ACK, INSTREAM_CMD_RESPONSE, VBATT_RESPONSE, 0x30, 0x0B, 0x40];

/// `bytes`, then `crc_bytes` of their checksum, low byte first, as the firmware appends it.
fn with_crc(bytes: &[u8], crc_bytes: usize) -> Vec<u8> {
    let mut v = bytes.to_vec();
    v.extend_from_slice(&crc(bytes)[..crc_bytes]);
    v
}

/// A packet's `size` bytes after its header: its timestamp, then a unit's inertial data at rest
/// (accel 100, -50, 16000; gyro 1, -2, 0), whose 0x00 and 0xFF bytes look like headers and ACKs.
fn payload(ts: u32, size: usize) -> Vec<u8> {
    const AT_REST: [u8; 12] = [
        0x64, 0x00, 0xCE, 0xFF, 0x80, 0x3E, 0x01, 0x00, 0xFE, 0xFF, 0x00, 0x00,
    ];
    let mut p = ts.to_le_bytes()[..3].to_vec();
    p.extend(AT_REST.iter().cycle().take(size - 3));
    p
}

/// `count` packets' payloads from timestamp `first`, `step` ticks apart, of `size` bytes.
fn payloads_of(size: usize, first: u32, count: u32, step: u32) -> Vec<Vec<u8>> {
    (0..count)
        .map(|i| payload(first + i * step, size))
        .collect()
}

/// The same, for the recorded Shimmer3R.
fn payloads(first: u32, count: u32, step: u32) -> Vec<Vec<u8>> {
    payloads_of(SIZE, first, count, step)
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

fn framed(f: &mut DataPacketFramer, reads: Vec<Vec<u8>>) -> Vec<Frame> {
    reads.iter().flat_map(|r| f.push(r)).collect()
}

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

fn statuses(events: &[Event]) -> Vec<DeviceStatus> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Status(s) => Some(*s),
            _ => None,
        })
        .collect()
}

fn batteries(events: &[Event]) -> Vec<BatteryStatus> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Battery(b) => Some(*b),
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

/// A Shimmer3 or Shimmer3R as its firmware composes what it sends: each reply is one packet,
/// checksummed over all of it, its ACK included, in the mode in force when it is composed
/// (ShimBt_sendRsp). SET_CRC switches the mode while the command is processed, so its own ACK
/// has the new width; a stop's ACK is composed before sensing stops.
/// The handshake's replies are the recorded unit's (sent with one checksum byte from SET_CRC on),
/// except the firmware version, which can be another.
struct Firmware {
    recorded: SessionResponder,
    /// LogAndStream v1.minor.internal, as GET_FW_VERSION reports it; None for the recorded unit's.
    version: Option<(u8, u8)>,
    /// The checksum bytes it appends now: its link CRC mode.
    crc: usize,
    /// Shimmer3R LogAndStream before v1.00.011 turns its CRC off whenever sensing stops, once the
    /// stop's ACK has been composed, and does not say so (S4Sens_stopSensing; removed in
    /// v1.00.011).
    clears_crc_at_stop: bool,
    streaming: bool,
    /// Its status bytes: two on a Shimmer3R from LogAndStream v1.00.024, one before and on a
    /// Shimmer3.
    status_bytes: usize,
    /// The stack buffer it builds a status push in: six bytes on a Shimmer3R before v1.00.050,
    /// 3 + status bytes + 3 from it, seven on a Shimmer3 (from the firmware source). A push that
    /// does not fit hardfaults it, and it sends nothing more.
    push_buffer: usize,
    /// Whether its pushes carry the ACK prefix: on from startup and after a disconnect it sees,
    /// and off where a host before this one turned it off (SET_INSTREAM_RESPONSE_ACK_PREFIX_STATE)
    /// and the link dropped without the firmware seeing it.
    ack_prefix: bool,
    hardfaulted: bool,
    /// Commands it never answers, whole.
    ignored: Vec<Vec<u8>>,
    /// A reply a link fault corrupts after its checksum was computed: its opcode, and the byte.
    corrupt: Option<(u8, usize)>,
    /// The size of each read the host gets; 0 for one read per reply or packet, as over BLE.
    read: usize,
    /// Everything written to it, in order.
    written: Vec<Vec<u8>>,
}

impl Firmware {
    /// The recorded Shimmer3R, reporting LogAndStream v1.minor.internal, or its own v1.01.016.
    fn shimmer3r(version: Option<(u8, u8)>) -> Self {
        let v = version.unwrap_or((1, 16));
        Firmware {
            recorded: SessionResponder::new(load_session(SHIMMER3R_SESSION)),
            version,
            crc: 0,
            clears_crc_at_stop: v < (0, 11),
            streaming: false,
            status_bytes: if v >= (0, 24) { 2 } else { 1 },
            push_buffer: if v >= (0, 50) { 8 } else { 6 },
            ack_prefix: true,
            hardfaulted: false,
            ignored: Vec::new(),
            corrupt: None,
            read: 0,
            written: Vec::new(),
        }
    }

    /// The recorded Shimmer3, LogAndStream v1.01.003. No Shimmer3 firmware turns its CRC off when
    /// sensing stops, only at startup and on a disconnect.
    fn shimmer3() -> Self {
        Firmware {
            recorded: SessionResponder::new(load_session(SHIMMER3_SESSION)),
            status_bytes: 1,
            push_buffer: 7,
            ..Firmware::shimmer3r(None)
        }
    }

    fn compose(&self, msg: &[u8]) -> Vec<u8> {
        with_crc(msg, self.crc)
    }

    fn status(&self, first: u8) -> Vec<u8> {
        [first, 0x00][..self.status_bytes].to_vec()
    }

    /// What it sends in answer to a write.
    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        self.written.push(w.to_vec());
        if self.hardfaulted || self.ignored.iter().any(|i| i == w) {
            return Vec::new();
        }
        let mut reply = match w[0] {
            0x2E if self.version.is_some() => {
                let (minor, internal) = self.version.unwrap();
                self.compose(&[ACK, 0x2F, 0x03, 0x00, 0x01, 0x00, minor, internal])
            }
            SET_CRC_COMMAND => {
                self.crc = w[1] as usize;
                self.compose(&[ACK])
            }
            START_STREAMING_COMMAND | START_SDBT_COMMAND => {
                self.streaming = true;
                self.compose(&[ACK])
            }
            STOP_STREAMING_COMMAND | STOP_SDBT_COMMAND => {
                let ack = self.compose(&[ACK]);
                self.streaming = false;
                if self.clears_crc_at_stop {
                    self.crc = 0;
                }
                ack
            }
            GET_STATUS_COMMAND => {
                let first = if self.streaming { STREAMING } else { IDLE };
                let mut msg = vec![ACK, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE];
                msg.extend(self.status(first));
                self.compose(&msg)
            }
            GET_VBATT_COMMAND => self.compose(&BATTERY),
            0x8F => self.compose(&[ACK]), // SET_RWC
            // The handshake's log-start NACK opt-in: released firmware has SET_FEATURE but not feature 4.
            0xB7 => self.compose(&[NACK]),
            op => {
                let (_, rx) = self
                    .recorded
                    .answer(w)
                    .unwrap_or_else(|| panic!("nothing recorded for {}", hex(w)));
                let recorded: Vec<u8> = rx.into_iter().flat_map(|e| e.data).collect();
                if matches!(op, 0x3F | 0x2E | 0x66) {
                    // Recorded before SET_CRC, so with no checksum: given this mode's.
                    self.compose(&recorded)
                } else if self.crc == 1 {
                    recorded
                } else {
                    // Recorded with one checksum byte, which a firmware with them off leaves out.
                    assert_eq!(self.crc, 0, "recorded with one checksum byte");
                    let bare = &recorded[..recorded.len() - 1];
                    self.compose(bare)
                }
            }
        };
        if let Some((_, i)) = self.corrupt.filter(|&(op, _)| op == w[0]) {
            reply[i] ^= 0x01;
        }
        reply
    }

    /// A data packet as it sends it now.
    fn packet(&self, payload: &[u8]) -> Vec<u8> {
        wire(payload, self.crc)
    }

    /// The status it pushes unasked when its state changes, as ShimBt_instreamStatusRespSend
    /// composes it: behind the ACK prefix if that is on, with the checksum on top. Nothing if it
    /// does not fit.
    fn push(&mut self, first: u8) -> Vec<u8> {
        let mut msg = if self.ack_prefix {
            vec![ACK]
        } else {
            Vec::new()
        };
        msg.extend([INSTREAM_CMD_RESPONSE, STATUS_RESPONSE]);
        msg.extend(self.status(first));
        let push = self.compose(&msg);
        if self.hardfaulted || push.len() > self.push_buffer {
            self.hardfaulted = true;
            return Vec::new();
        }
        push
    }

    /// The link dropped: the firmware turns its CRC off (and stops streaming).
    fn disconnected(&mut self) {
        self.crc = 0;
        self.streaming = false;
    }

    /// `bytes` in the reads the host gets.
    fn reads(&self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let size = [self.read];
        cut(bytes, if self.read == 0 { &[] } else { &size })
    }

    /// Packets in the reads the host gets: one per packet over BLE.
    fn stream(&self, payloads: &[Vec<u8>]) -> Vec<Vec<u8>> {
        if self.read == 0 {
            payloads.iter().map(|p| self.packet(p)).collect()
        } else {
            let bytes: Vec<u8> = payloads.iter().flat_map(|p| self.packet(p)).collect();
            self.reads(&bytes)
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

/// Connects to `fw` and runs the handshake: every event.
fn connect(p: &mut Traced, fw: &mut Firmware, t: &mut u64) -> Vec<Event> {
    let out = p.connect(*t);
    run(p, fw, out, t, ready)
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

/// `start_stream_stop`, with streaming and logging started and stopped together.
fn start_stream_stop_together(
    p: &mut Traced,
    fw: &mut Firmware,
    t: &mut u64,
    payloads: &[Vec<u8>],
) -> Vec<Event> {
    let out = p.start_streaming_and_logging(*t);
    let mut events = run(p, fw, out, t, |p| p.state() == State::Streaming);
    assert_eq!(p.state(), State::Streaming, "{:?}", events);
    *t += 20;
    events.extend(receive(p, fw.stream(payloads), *t).events);
    *t += 20;
    let out = p.stop_streaming_and_logging(*t);
    events.extend(run(p, fw, out, t, ready));
    events
}

// --- Framing alone --------------------------------------------------------------------------

#[test]
fn the_packet_boundary_follows_the_checksum_width_on_the_wire() {
    // Frames with no checksum, a one- and a two-byte one, and payloads of odd and even lengths
    // (the checksum pads an odd length with a zero byte; crc.rs pins the values to the device's
    // own): the frame grows by the checksum, the payload does not. With a checksum, a packet is
    // out once its checksum is in; without one, the next header confirms it, so the last one
    // waits.
    for crc_bytes in 0..=2 {
        for size in [4, 5, 22, SIZE] {
            let sent = payloads_of(size, 1000, 20, TICKS);
            let mut f = DataPacketFramer::new(size, crc_bytes);
            let frames: Vec<Frame> = sent
                .iter()
                .flat_map(|p| f.push(&wire(p, crc_bytes)))
                .collect();
            let framed = if crc_bytes == 0 { 19 } else { 20 };
            assert_eq!(
                frames,
                packet_frames(&sent[..framed]),
                "{} checksum byte(s), packets of {}",
                crc_bytes,
                size
            );
        }
    }
}

#[test]
fn two_checksum_bytes_go_low_byte_first_and_one_byte_mode_sends_the_low_byte_alone() {
    let p = payload(1000, SIZE);
    let next = payload(1000 + TICKS, SIZE);
    let [low, high] = crc(&[&[0x00][..], &p].concat());
    assert_ne!(low, high, "else the order proves nothing");
    let good = wire(&p, 2);
    let n = good.len();
    assert_eq!(good[n - 2..], [low, high]);
    assert_eq!(wire(&p, 1)[n - 2], low);

    // Swapped, or only the high byte wrong, which one byte cannot see: not a packet.
    let mut swapped = good.clone();
    swapped.swap(n - 2, n - 1);
    let mut high_wrong = good.clone();
    high_wrong[n - 1] ^= 0xFF;
    for bad in [swapped, high_wrong.clone()] {
        let frames = DataPacketFramer::new(SIZE, 2).push(&[bad, wire(&next, 2)].concat());
        assert_eq!(frames, vec![Frame::Dropped(n), Frame::Packet(next.clone())]);
    }
    // Read in one-byte mode the same bytes pass, the high byte left over as a stray byte: the
    // trade that mode makes.
    let frames = DataPacketFramer::new(SIZE, 1).push(&[high_wrong, wire(&next, 1)].concat());
    assert_eq!(
        frames,
        vec![Frame::Packet(p), Frame::Dropped(1), Frame::Packet(next)]
    );
}

#[test]
fn a_packet_with_any_one_bit_flipped_is_dropped_and_the_next_one_kept() {
    // A corrupted payload and a corrupted checksum, on a short message: 00 11 22 33 44 55.
    let p = vec![0x11, 0x22, 0x33, 0x44, 0x55];
    let next = vec![0x66, 0x77, 0x88, 0x99, 0xAA];
    for crc_bytes in [1, 2] {
        let good = wire(&p, crc_bytes);
        for i in 0..good.len() {
            for bit in 0..8 {
                let mut bad = good.clone();
                bad[i] ^= 1 << bit;
                let frames = DataPacketFramer::new(p.len(), crc_bytes)
                    .push(&[bad, wire(&next, crc_bytes)].concat());
                assert_eq!(
                    frames,
                    vec![Frame::Dropped(good.len()), Frame::Packet(next.clone())],
                    "{} checksum byte(s), byte {} bit {}",
                    crc_bytes,
                    i,
                    bit
                );
            }
        }
    }
}

#[test]
fn garbage_costs_only_its_own_bytes_even_a_header_that_takes_in_the_real_packet() {
    // Resynchronising one byte at a time, so that junk cannot swallow what follows it, and a real
    // packet found inside a rejected one: 00 03 is a header whose packet would take in the real
    // one's first bytes. Its checksum fails, and the real header is a byte on.
    let real = payload(1000, SIZE);
    let next = payload(1000 + TICKS, SIZE);
    for crc_bytes in [1, 2] {
        for junk in [vec![0x11, 0x22], vec![0x00, 0x03]] {
            let bytes = [junk, wire(&real, crc_bytes), wire(&next, crc_bytes)].concat();
            for split in SPLITS {
                let mut f = DataPacketFramer::new(SIZE, crc_bytes);
                assert_eq!(
                    framed(&mut f, cut(&bytes, split)),
                    vec![
                        Frame::Dropped(2),
                        Frame::Packet(real.clone()),
                        Frame::Packet(next.clone())
                    ]
                );
            }
        }
    }
}

#[test]
fn one_push_gives_its_frames_in_wire_order_and_keeps_an_incomplete_tail() {
    // Several messages from one buffer, an incomplete tail kept, an incomplete head kept whole,
    // and an empty buffer.
    let mut f = DataPacketFramer::new(SIZE, 1);
    assert_eq!(f.push(&[]), vec![]);
    let [a, b, c] = [1000, 1640, 2280].map(|ts| payload(ts, SIZE));
    let tail = wire(&c, 1)[..10].to_vec();
    f.expect_in_stream_reply(VBATT_RESPONSE);
    let frames = f.push(
        &[
            wire(&a, 1),
            with_crc(&BATTERY, 1),
            wire(&b, 1),
            tail.clone(),
        ]
        .concat(),
    );
    assert_eq!(
        frames,
        vec![
            Frame::Packet(a),
            Frame::InStream {
                opcode: VBATT_RESPONSE,
                payload: BATTERY[3..].to_vec()
            },
            Frame::Packet(b)
        ]
    );
    assert_eq!(f.take_buffered(), tail);

    let mut f = DataPacketFramer::new(SIZE, 1);
    assert_eq!(f.push(&tail), vec![]);
    assert_eq!(f.take_buffered(), tail);
}

#[test]
fn the_stop_ack_ends_the_framing_and_the_bytes_after_it_are_given_back() {
    // A message is dispatched before the next head is looked at, and the framing stops at an ACK
    // and leaves the rest buffered: an ACK changes what the bytes after it mean, so the framer
    // stops there, and the caller reads them anew.
    for crc_bytes in 0..=2 {
        let a = payload(1000, SIZE);
        let after = vec![0x12, 0x00, 0x34];
        let mut f = DataPacketFramer::new(SIZE, crc_bytes);
        f.expect_ack();
        let frames = f.push(
            &[
                wire(&a, crc_bytes),
                with_crc(&[ACK], crc_bytes),
                after.clone(),
            ]
            .concat(),
        );
        assert_eq!(frames, vec![Frame::Packet(a), Frame::Ack]);
        assert_eq!(f.take_buffered(), after);
    }
}

// --- Replies among the packets --------------------------------------------------------------

#[test]
fn a_bare_ack_or_nack_nobody_asked_for_costs_only_its_own_bytes() {
    // The firmware queues every reply in the ring the packets go through, so it comes at a
    // packet boundary, and checksums a bare one over its single byte: FF F4 65 after an ACK and
    // FE C5 56 after a NACK, or their first two with one checksum byte.
    assert_eq!(crc(&[ACK]), [0xF4, 0x65]);
    assert_eq!(crc(&[NACK]), [0xC5, 0x56]);
    let sent = payloads(1000, 6, TICKS);
    for crc_bytes in 0..=2 {
        // Without a checksum, a packet is confirmed only by a header or an ACK after it, as in the
        // Java driver (ShimmerBluetooth.processPacket), so a NACK there would cost the packet in
        // front of it; the core always asks for a checksum, and sends a streaming device nothing
        // it refuses.
        let replies = if crc_bytes == 0 {
            vec![vec![ACK]]
        } else {
            vec![with_crc(&[ACK], crc_bytes), with_crc(&[NACK], crc_bytes)]
        };
        for reply in replies {
            let bytes = [
                on_wire(&sent[..3], crc_bytes),
                reply.clone(),
                on_wire(&sent[3..], crc_bytes),
            ]
            .concat();
            for split in SPLITS {
                let mut f = DataPacketFramer::new(SIZE, crc_bytes);
                let mut expected = packet_frames(&sent[..3]);
                expected.push(Frame::Dropped(reply.len()));
                expected.extend(packet_frames(&sent[3..6 - usize::from(crc_bytes == 0)]));
                assert_eq!(
                    framed(&mut f, cut(&bytes, split)),
                    expected,
                    "{} checksum byte(s), {}, reads {:?}",
                    crc_bytes,
                    hex(&reply),
                    split
                );
            }
        }
    }
    // Through the protocol, with the one checksum byte it asks for.
    for reply in [with_crc(&[ACK], 1), with_crc(&[NACK], 1)] {
        for split in SPLITS {
            let mut p = Traced::untraced();
            let t = streaming(&mut p);
            let bytes = [
                on_wire(&sent[..3], 1),
                reply.clone(),
                on_wire(&sent[3..], 1),
            ]
            .concat();
            let out = receive(&mut p, cut(&bytes, split), t + 100);
            assert_eq!(samples(&out.events), sent);
            assert_eq!(discarded(&out.events), vec!["2 unexpected byte(s) dropped"]);
            assert_eq!(p.state(), State::Streaming);
        }
    }
}

#[test]
fn the_stop_ack_after_a_packet_ends_the_stream_however_the_reads_cut_it() {
    // The ACK a command waits for mid-stream (STOP_STREAMING's, the one command the core sends a
    // streaming device that is answered by an ACK alone): taken at a packet boundary, also right
    // after the first packet, split across reads, and at once: nothing comes after it to wait
    // for, and the packet in front of it is out too.
    for crc_bytes in 0..=2 {
        for count in [1, 3] {
            let sent = payloads(1000, count, TICKS);
            let bytes = [on_wire(&sent, crc_bytes), with_crc(&[ACK], crc_bytes)].concat();
            for split in SPLITS {
                let mut f = DataPacketFramer::new(SIZE, crc_bytes);
                f.expect_ack();
                let mut expected = packet_frames(&sent);
                expected.push(Frame::Ack);
                assert_eq!(framed(&mut f, cut(&bytes, split)), expected);
            }
        }
    }
    for count in [1, 3] {
        let sent = payloads(1000, count, TICKS);
        let bytes = [on_wire(&sent, 1), with_crc(&[ACK], 1)].concat();
        for split in SPLITS {
            let mut p = Traced::untraced();
            let t = streaming(&mut p);
            assert_eq!(
                p.stop_streaming(t + 100).writes,
                vec![vec![STOP_STREAMING_COMMAND]]
            );
            let out = receive(&mut p, cut(&bytes, split), t + 120);
            assert_eq!(samples(&out.events), sent);
            assert!(discarded(&out.events).is_empty(), "{:?}", out.events);
            assert_eq!(p.state(), State::Ready);
        }
    }
}

#[test]
fn a_nack_between_packets_is_a_frame_only_where_a_command_may_be_refused() {
    for crc_bytes in 0..=2 {
        for split in SPLITS {
            let case = format!("{} checksum byte(s), reads of {:?}", crc_bytes, split);
            let sent = payloads(1000, 4, TICKS);
            let bytes = [
                on_wire(&sent[..2], crc_bytes),
                with_crc(&[NACK], crc_bytes),
                on_wire(&sent[2..], crc_bytes),
            ]
            .concat();
            let mut f = DataPacketFramer::new(SIZE, crc_bytes);
            f.expect_ack();
            f.expect_nack();
            // The framer stops at the NACK, as at an ACK: the caller pushes on.
            let mut frames = Vec::new();
            for read in cut(&bytes, split) {
                frames.extend(f.push(&read));
                if frames.last() == Some(&Frame::Nack) {
                    f.stop_expecting_ack();
                    frames.extend(f.push(&[]));
                }
            }
            let framed = sent.len() - usize::from(crc_bytes == 0);
            let mut expected = packet_frames(&sent[..2]);
            expected.push(Frame::Nack);
            expected.extend(packet_frames(&sent[2..framed]));
            assert_eq!(frames, expected, "{}", case);
        }
    }
}

#[test]
fn two_in_stream_replies_at_one_packet_boundary_are_both_taken() {
    // Two replies answered back to back: the battery's and the status's.
    let sent = payloads(1000, 6, TICKS);
    let status = with_crc(
        &[ACK, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, STREAMING, 0x00],
        1,
    );
    let bytes = [
        on_wire(&sent[..3], 1),
        with_crc(&BATTERY, 1),
        status,
        on_wire(&sent[3..], 1),
    ]
    .concat();
    for split in SPLITS {
        let mut p = Traced::untraced();
        let t = streaming(&mut p);
        assert_eq!(
            p.read_battery(t + 100).writes,
            vec![vec![GET_VBATT_COMMAND]]
        );
        assert_eq!(
            p.read_status(t + 101).writes,
            vec![vec![GET_STATUS_COMMAND]]
        );

        let out = receive(&mut p, cut(&bytes, split), t + 150);

        assert_eq!(samples(&out.events), sent);
        assert_eq!(batteries(&out.events).len(), 1, "{:?}", out.events);
        assert_eq!(statuses(&out.events).len(), 1, "{:?}", out.events);
        assert!(discarded(&out.events).is_empty(), "{:?}", out.events);
    }
}

#[test]
fn a_corrupted_packet_in_front_of_a_reply_is_dropped_and_the_reply_still_taken() {
    // A packet whose checksum fails is dropped and the stream resynchronised, as the Java driver
    // does (ShimmerBluetooth.processPacket: checkCrc, then discardBufferBytesToNextPacket), so
    // every sample the core gives is the device's; the bytes are reported. One byte flipped after
    // the checksum was computed, as a link fault does.
    let sent = payloads(1000, 5, TICKS);
    let corrupted = |crc_bytes| {
        let mut bad = wire(&sent[2], crc_bytes);
        bad[8] ^= 0xFF;
        bad
    };
    let bytes = |crc_bytes| {
        [
            on_wire(&sent[..2], crc_bytes),
            corrupted(crc_bytes),
            with_crc(&BATTERY, crc_bytes),
            on_wire(&sent[3..], crc_bytes),
        ]
        .concat()
    };
    // Two checksum bytes, through the framer.
    let mut f = DataPacketFramer::new(SIZE, 2);
    f.expect_in_stream_reply(VBATT_RESPONSE);
    let mut expected = packet_frames(&sent[..2]);
    expected.push(Frame::Dropped(SIZE + 3));
    expected.push(Frame::InStream {
        opcode: VBATT_RESPONSE,
        payload: BATTERY[3..].to_vec(),
    });
    expected.extend(packet_frames(&sent[3..]));
    assert_eq!(f.push(&bytes(2)), expected);
    // One, through the protocol.
    for split in SPLITS {
        let mut p = Traced::untraced();
        let t = streaming(&mut p);
        p.read_battery(t + 100);
        let out = receive(&mut p, cut(&bytes(1), split), t + 150);
        assert_eq!(
            samples(&out.events),
            [&sent[..2], &sent[3..]].concat(),
            "reads {:?}",
            split
        );
        assert_eq!(batteries(&out.events).len(), 1);
        assert_eq!(
            discarded(&out.events),
            vec![format!("{} unexpected byte(s) dropped", SIZE + 2)]
        );
    }
}

#[test]
fn bytes_inside_a_packet_that_look_like_a_reply_are_not_taken_for_one() {
    // Payload bytes that spell a reply, while STOP_STREAMING's ACK is awaited: a bare ACK and its
    // checksum (both widths), a NACK, a battery and a status reply. A packet is taken whole once
    // its header and checksum agree, so what is inside it is never looked at.
    let lookalikes: [&[u8]; 5] = [
        &[0xFF, 0xF4],
        &[0xFF, 0xF4, 0x65],
        &[0xFE, 0xC5],
        &BATTERY,
        &[0xFF, 0x8A, 0x71, 0x34, 0x00],
    ];
    let sent: Vec<Vec<u8>> = lookalikes
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let mut p = payload(1000 + i as u32 * TICKS, SIZE);
            p[5..5 + l.len()].copy_from_slice(l);
            p
        })
        .collect();
    for split in SPLITS {
        let mut p = Traced::untraced();
        let t = streaming(&mut p);
        p.stop_streaming(t + 100);

        let out = receive(&mut p, cut(&on_wire(&sent, 1), split), t + 120);

        assert_eq!(samples(&out.events), sent);
        assert!(discarded(&out.events).is_empty(), "{:?}", out.events);
        assert_eq!(
            p.state(),
            State::Stopping,
            "the stop's ACK is still to come"
        );
        p.receive(&with_crc(&[ACK], 1), t + 140);
        assert_eq!(p.state(), State::Ready);
    }
}

// --- Starting and stopping ------------------------------------------------------------------

#[test]
fn packets_that_come_before_the_start_ack_line_up_on_their_checksums() {
    // Seen in the field: the firmware can send packets before START_STREAMING's ACK, cut anywhere
    // by the notifications, and at-rest data is full of 0xFF (-50 is CE FF). The core, as the Java
    // driver while it waits for an ACK, takes the first 0xFF for it: here one inside a packet, so
    // its checksum is a mismatch (reported, not enforced). From there the stream lines up on the
    // checksums: every whole packet of the burst comes out, and nothing else. The real ACK, after
    // them, is two stray bytes.
    let mut p = Traced::new("packets_before_the_start_ack");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_streaming(t0);
    let first = wire(&payload(50_000, SIZE), 1);
    let ff = first.iter().position(|&b| b == ACK).unwrap();
    let burst = payloads(50_000 + TICKS, 5, TICKS);

    let out = p.receive(
        &[first[ff..].to_vec(), on_wire(&burst, 1)].concat(),
        t0 + 20,
    );

    assert_eq!(p.state(), State::Streaming);
    assert_eq!(samples(&out.events), burst);
    let dropped = discarded(&out.events);
    assert_eq!(dropped.len(), 2, "{:?}", dropped);
    assert_eq!(
        dropped[0],
        "CRC mismatch on the reply to START_STREAMING (not enforced)"
    );
    let more = payloads(50_000 + 6 * TICKS, 2, TICKS);
    let out = p.receive(&[with_crc(&[ACK], 1), on_wire(&more, 1)].concat(), t0 + 25);
    assert_eq!(samples(&out.events), more);
    assert_eq!(discarded(&out.events), vec!["2 unexpected byte(s) dropped"]);
}

#[test]
fn the_start_ack_alone_or_glued_to_the_first_packet_starts_the_stream() {
    for glued in [false, true] {
        let mut p = Traced::untraced();
        let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
        p.start_streaming(t0);
        let first = payload(1000, SIZE);
        let mut bytes = with_crc(&[ACK], 1);
        if glued {
            bytes.extend(wire(&first, 1));
        }

        let out = p.receive(&bytes, t0 + 20);

        assert_eq!(p.state(), State::Streaming);
        assert_eq!(
            samples(&out.events),
            if glued { vec![first] } else { vec![] }
        );
        assert!(discarded(&out.events).is_empty(), "{:?}", out.events);
    }
}

#[test]
fn however_reads_cut_the_stream_and_whatever_its_timestamps_step_by_every_packet_decodes() {
    // Over BLE: one packet per notification; notifications of 7, 23, 5, 31 and 11 bytes, which
    // never line up with a packet; and a device streaming at another rate than its configuration
    // says (every 320 or 160 ticks where the inquiry said 640). The core, as the Java driver,
    // frames by the packet size and checks each packet's checksum, so neither the timestamps nor
    // the reported rate plays a part, and no packet comes from the wrong offset.
    let mut p = Traced::untraced();
    let t = streaming(&mut p);
    let mut first = 1000;
    for step in [TICKS, 320, 160] {
        for split in [&[SIZE + 2][..], &[7, 23, 5, 31, 11]] {
            let sent = payloads(first, 40, step);
            first += 40 * step;
            let out = receive(&mut p, cut(&on_wire(&sent, 1), split), t + 100);
            assert_eq!(samples(&out.events), sent, "every {} ticks", step);
            assert!(discarded(&out.events).is_empty());
        }
    }
    // A stream that starts mid-packet, its first five bytes lost, loses only that packet. Without
    // a checksum the core, as the Java driver, frames on the headers alone, and here would lock on
    // to the 0x00 five bytes in, which recurs a packet later: every packet from the wrong offset.
    // It always asks for a checksum.
    let mut p = Traced::untraced();
    let t = streaming(&mut p);
    let sent = payloads(1000, 40, TICKS);
    let out = receive(&mut p, cut(&on_wire(&sent, 1)[5..], &[SIZE + 2]), t + 100);
    assert_eq!(samples(&out.events), sent[1..]);
    assert_eq!(
        discarded(&out.events),
        vec![format!("{} unexpected byte(s) dropped", SIZE + 2 - 5)]
    );
}

#[test]
fn bytes_after_the_stop_ack_are_not_taken_for_samples() {
    // The firmware sends the stop's ACK after the last packet it queued, so nothing should follow
    // it; the core takes whatever does as stray bytes, as the Java driver clears its buffer once
    // the stop is answered (ShimmerBluetooth.processNotStreamingWaitForAck), and the next command
    // is answered as usual.
    let mut p = Traced::untraced();
    let t = streaming(&mut p);
    p.stop_streaming(t + 100);
    let sent = payloads(1000, 3, TICKS);
    let out = p.receive(&[on_wire(&sent, 1), with_crc(&[ACK], 1)].concat(), t + 120);
    assert_eq!(samples(&out.events), sent);
    assert_eq!(p.state(), State::Ready);

    // Starting mid-packet, where a wrong lock would find a 0x00 a packet later.
    let late = on_wire(&payloads(90_000, 10, TICKS), 1)[5..].to_vec();
    let out = p.receive(&late, t + 140);

    assert!(samples(&out.events).is_empty());
    assert_eq!(
        discarded(&out.events),
        vec![format!("{} unexpected byte(s) dropped", late.len())]
    );
    assert_eq!(
        p.read_status(t + 200).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );
    let reply = with_crc(
        &[ACK, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, IDLE, 0x00],
        1,
    );
    assert_eq!(statuses(&p.receive(&reply, t + 230).events).len(), 1);
}

// --- The checksum mode over a session -------------------------------------------------------

#[test]
fn a_reply_and_its_ack_are_checksummed_as_one_however_the_reads_cut_them() {
    // The firmware puts the ACK at the front of a reply with one checksum over both, which is
    // what makes a checksum safe over a byte stream, and a reply split across reads is checked
    // whole. The recorded unit's handshake, in reads of 1, 3, 4 or 7 bytes: it asks for one
    // checksum byte (the Java driver's default, BT_CRC_MODE.ONE_BYTE_CRC), whose ACK already
    // carries one, and no reply fails its checksum.
    for read in [1, 3, 4, 7] {
        let mut fw = Firmware::shimmer3r(None);
        fw.read = read;
        let mut p = Traced::untraced();
        let mut t = START_MS;

        let events = connect(&mut p, &mut fw, &mut t);

        assert_eq!(p.state(), State::Ready);
        assert!(
            discarded(&events).is_empty(),
            "reads of {}: {:?}",
            read,
            discarded(&events)
        );
        assert!(fw.written.contains(&vec![SET_CRC_COMMAND, 1]));
        assert_eq!(p.model().crc_mode, 1);
    }
}

#[test]
fn a_reply_whose_checksum_fails_is_taken_and_the_mismatch_reported() {
    // The Java driver checks no reply's checksum, only data packets'
    // (ShimmerBluetooth.processInstreamResponse: it "doesn't currently support checking of CRC
    // bytes on any response other then data packets"); the core takes the reply as the driver
    // does, rather than dropping it and letting the command time out, and reports the mismatch.
    let mut fw = Firmware::shimmer3r(None);
    fw.corrupt = Some((GET_VBATT_COMMAND, 4)); // the ADC's high byte, 0x0B, arrives as 0x0A
    let mut p = Traced::untraced();
    let mut t = START_MS;

    let events = connect(&mut p, &mut fw, &mut t);

    assert_eq!(p.state(), State::Ready);
    assert_eq!(
        discarded(&events),
        vec!["CRC mismatch on the reply to GET_VBATT (not enforced)"]
    );
    assert_eq!(batteries(&events)[0].adc, 0x0A30);
}

#[test]
fn a_new_link_starts_without_checksums_and_its_handshake_turns_them_on_again() {
    // A reconnect: the firmware turns its CRC off whenever the link drops, so the next link's
    // first replies carry none. One protocol serves one link, so the next link's starts with no
    // checksum and none of the last one's bytes (here half a packet), and asks for the checksum
    // again.
    let mut fw = Firmware::shimmer3r(None);
    let mut t = START_MS;
    let mut first = Traced::untraced();
    connect(&mut first, &mut fw, &mut t);
    let out = first.start_streaming(t);
    run(&mut first, &mut fw, out, &mut t, |p| {
        p.state() == State::Streaming
    });
    let half = fw.packet(&payload(1000, SIZE))[..12].to_vec();
    first.receive(&half, t + 20);
    first.link_lost("link lost", t + 30);
    fw.disconnected();
    assert!(first.receive(&half, t + 40).is_empty());

    let mut second = Traced::untraced();
    t += 1000;
    let events = connect(&mut second, &mut fw, &mut t);

    assert!(discarded(&events).is_empty(), "{:?}", events);
    assert_eq!(
        fw.written
            .iter()
            .filter(|w| **w == [SET_CRC_COMMAND, 1])
            .count(),
        2
    );
    let sent = payloads(1000, 4, TICKS);
    let events = start_stream_stop(&mut second, &mut fw, &mut t, &sent);
    assert_eq!(samples(&events), sent);
}

#[test]
fn a_device_left_streaming_with_checksums_acks_checksums_off_without_one() {
    // A switch to no checksum from one or two bytes, over BLE and a byte stream, made before any
    // version is read: the firmware applies SET_CRC before it composes the ACK, so the ACK is
    // bare. Here a device an earlier session left streaming, with its checksums on: stopped (its
    // ACK in the old width, dropped with the stream), then SET_CRC_OFF, then the handshake.
    for crc_bytes in [1, 2] {
        for read in [0, 3] {
            let mut fw = Firmware::shimmer3r(None);
            fw.crc = crc_bytes;
            fw.streaming = true;
            fw.read = read;
            let mut p = Traced::untraced();
            let mut t = START_MS;
            p.connect(t);
            t += 10;
            let left = payloads(90_000, 4, TICKS);
            let out = receive(&mut p, fw.stream(&left), t);
            assert_eq!(out.writes, vec![vec![STOP_STREAMING_COMMAND]]);

            let events = run(&mut p, &mut fw, out, &mut t, ready);

            assert_eq!(
                fw.written[..3],
                [
                    vec![STOP_STREAMING_COMMAND],
                    vec![SET_CRC_COMMAND, 0],
                    vec![0x3F]
                ]
            );
            assert!(errors(&events).is_empty());
            let dropped = left.len() * (1 + SIZE + crc_bytes) + 1 + crc_bytes;
            assert_eq!(
                discarded(&events),
                vec![format!(
                    "the device was already streaming; stopped it and dropped {} byte(s)",
                    dropped
                )]
            );
            assert_eq!(p.model().crc_mode, 1);
        }
    }
}

#[test]
fn checksums_off_unanswered_by_a_device_that_kept_them_still_reaches_ready() {
    // A switch to no checksum that is never answered, the device keeping its old width. The core
    // carries on as if it had been taken (firmware too old for SET_CRC never had a checksum), so
    // each reply until SET_CRC ends in a checksum byte it does not expect: dropped before the next
    // reply's ACK, and from SET_CRC on, both are in step again.
    let mut fw = Firmware::shimmer3r(None);
    fw.crc = 1;
    fw.streaming = true;
    fw.ignored = vec![vec![SET_CRC_COMMAND, 0]];
    let mut p = Traced::new("checksums_off_unanswered");
    let mut t = START_MS;
    p.connect(t);
    t += 10;
    let out = receive(&mut p, fw.stream(&payloads(90_000, 4, TICKS)), t);

    let events = run(&mut p, &mut fw, out, &mut t, ready);

    assert_eq!(p.state(), State::Ready);
    assert!(errors(&events).is_empty(), "{:?}", events);
    let dropped = discarded(&events);
    assert!(
        dropped.contains(&"no ACK to SET_CRC_OFF within 2000 ms; carrying on".to_string()),
        "{:?}",
        dropped
    );
    assert_eq!(
        dropped
            .iter()
            .filter(|m| *m == "1 unexpected byte(s) dropped")
            .count(),
        3,
        "after the hardware version, the firmware version and the expansion board: {:?}",
        dropped
    );
    let sent = payloads(1000, 4, TICKS);
    t += 100;
    let events = start_stream_stop(&mut p, &mut fw, &mut t, &sent);
    assert_eq!(samples(&events), sent);
    assert!(discarded(&events).is_empty(), "{:?}", events);
}

/// The handshake, a stream and its stop, the status asked for, and a second stream, against `fw`:
/// what each part gave.
fn stop_and_carry_on(p: &mut Traced, fw: &mut Firmware) {
    let what = format!("{:?}, reads of {}", fw.version, fw.read);
    let mut t = START_MS;
    let mut events = connect(p, fw, &mut t);
    assert_eq!(p.state(), State::Ready, "{}", what);
    let size = p.model().packet_size;
    let sent = payloads_of(size, 1000, 4, TICKS);
    events.extend(start_stream_stop(p, fw, &mut t, &sent));
    assert_eq!(samples(&events), sent, "{}: the first stream", what);
    assert_eq!(p.state(), State::Ready, "{}", what);

    t += 100;
    let out = p.read_status(t);
    let asked = run(p, fw, out, &mut t, ready);
    assert_eq!(
        statuses(&asked).len(),
        1,
        "{}: the command after the stop is answered: {:?}",
        what,
        asked
    );
    events.extend(asked);

    t += 100;
    let again = payloads_of(size, 90_000, 4, TICKS);
    let second = start_stream_stop(p, fw, &mut t, &again);
    assert_eq!(samples(&second), again, "{}: the second stream", what);
    events.extend(second);
    assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
    assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);
}

#[test]
fn checksums_stay_in_step_across_a_stop_on_firmware_that_keeps_them() {
    // From Shimmer3R LogAndStream v1.00.011, and on every Shimmer3, the firmware keeps its CRC
    // when sensing stops, so host and device stay in step through a stop, the command after it
    // and a second stream, over BLE and a byte stream (3-byte reads).
    let devices: [fn() -> Firmware; 3] = [
        || Firmware::shimmer3r(Some((0, 11))),
        || Firmware::shimmer3r(None),
        Firmware::shimmer3,
    ];
    let mut trace = Some("checksums_kept_across_a_stop");
    for device in devices {
        for read in [0, 3] {
            let mut fw = device();
            fw.read = read;
            let mut p = trace.take().map_or_else(Traced::untraced, Traced::new);
            stop_and_carry_on(&mut p, &mut fw);
        }
    }
}

#[test]
fn checksums_on_firmware_that_drops_them_when_streaming_stops_do_not_lose_the_command_after_it() {
    // Shimmer3R LogAndStream v0.00.002 to v1.00.010 turn the CRC off whenever sensing stops,
    // unannounced (shimmer3r-firmware c8016de3, first in v1.00.011, took the
    // setBtCrcMode(CRC_OFF) calls out of s4_sensing.c). The core, as the Java driver
    // (ShimmerBluetooth.isBtCrcModeSupported, isBtCrcClearedWhenSensingStops), does not ask those
    // releases for one, so the command after the stop and the next stream come through.
    for version in [(0, 5), (0, 10)] {
        for read in [0, 3] {
            let mut fw = Firmware::shimmer3r(Some(version));
            fw.read = read;
            let mut p = Traced::untraced();
            stop_and_carry_on(&mut p, &mut fw);
            assert!(!fw.written.iter().any(|w| w[0] == SET_CRC_COMMAND));
        }
    }
}

#[test]
fn the_command_after_a_combined_stop_is_answered_on_firmware_that_drops_checksums() {
    // The same releases, with streaming and logging stopped together (STOP_SDBT), over BLE and a
    // byte stream (3-byte reads): no checksum is asked for, so the status read after the stop is
    // answered, and a second stream comes through.
    for version in [(0, 5), (0, 10)] {
        for read in [0, 3] {
            let mut fw = Firmware::shimmer3r(Some(version));
            fw.read = read;
            let what = format!("v1.00.{:03}, reads of {}", version.1, read);
            let mut p = Traced::untraced();
            let mut t = START_MS;
            let mut events = connect(&mut p, &mut fw, &mut t);
            assert!(
                !fw.written.iter().any(|w| w[0] == SET_CRC_COMMAND),
                "{}",
                what
            );
            let size = p.model().packet_size;
            let sent = payloads_of(size, 1000, 4, TICKS);
            events.extend(start_stream_stop_together(&mut p, &mut fw, &mut t, &sent));
            assert_eq!(samples(&events), sent, "{}: the first stream", what);
            assert!(fw.written.contains(&vec![STOP_SDBT_COMMAND]), "{}", what);

            t += 100;
            let out = p.read_status(t);
            let asked = run(&mut p, &mut fw, out, &mut t, ready);
            assert_eq!(statuses(&asked).len(), 1, "{}: {:?}", what, asked);
            events.extend(asked);

            t += 100;
            let again = payloads_of(size, 90_000, 4, TICKS);
            let second = start_stream_stop_together(&mut p, &mut fw, &mut t, &again);
            assert_eq!(samples(&second), again, "{}: the second stream", what);
            events.extend(second);
            assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
            assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);
        }
    }
}

#[test]
fn on_shimmer3r_v1_00_024_to_v1_00_049_the_one_byte_checksum_keeps_a_status_push_in_its_buffer() {
    // Shimmer3R LogAndStream v1.00.024 to v1.00.049 build a status push in a six-byte buffer: the
    // ACK prefix, 0x8A 0x71 and two status bytes take five, so a two-byte checksum overruns it and
    // the sensor hardfaults. The core asks for one byte only, as the Java driver does, so a push
    // fits on every release, docked while READY or undocked mid-stream, and the command after the
    // stop is answered. Either side of that range, and over BLE and a byte stream (3-byte reads),
    // the same.
    let mut trace = Some("status_push_on_v1_00_049");
    for version in [(0, 49), (0, 24), (0, 23), (0, 50)] {
        for read in [0, 3] {
            let mut fw = Firmware::shimmer3r(Some(version));
            fw.read = read;
            // The scripted firmware itself: with two checksum bytes, its push would not fit
            // exactly on v1.00.024 to v1.00.049.
            assert_eq!(
                3 + fw.status_bytes + 2 > fw.push_buffer,
                (24..50).contains(&version.1)
            );
            let what = format!("v1.00.{:03}, reads of {}", version.1, read);
            let mut p = trace.take().map_or_else(Traced::untraced, Traced::new);
            let mut t = START_MS;
            let mut events = connect(&mut p, &mut fw, &mut t);
            assert!(fw.written.contains(&vec![SET_CRC_COMMAND, 1]), "{}", what);
            assert!(!fw.written.contains(&vec![SET_CRC_COMMAND, 2]), "{}", what);

            t += 100;
            let push = fw.push(IDLE | DOCKED);
            events.extend(receive(&mut p, fw.reads(&push), t).events);
            let out = p.start_streaming(t);
            events.extend(run(&mut p, &mut fw, out, &mut t, |p| {
                p.state() == State::Streaming
            }));
            let sent = payloads(1000, 8, TICKS);
            t += 20;
            events.extend(receive(&mut p, fw.stream(&sent[..4]), t).events);
            // Undocked: streaming, logging, sensing.
            let push = fw.push(0x1A);
            events.extend(receive(&mut p, fw.reads(&push), t).events);
            events.extend(receive(&mut p, fw.stream(&sent[4..]), t).events);
            let out = p.stop_streaming(t + 20);
            events.extend(run(&mut p, &mut fw, out, &mut t, ready));
            let out = p.read_status(t + 100);
            events.extend(run(&mut p, &mut fw, out, &mut t, ready));

            assert!(!fw.hardfaulted, "{}", what);
            assert_eq!(samples(&events), sent, "{}", what);
            // The handshake's own read, the two pushes, and read_status's.
            let s = statuses(&events);
            assert_eq!(s.len(), 4, "{}: {:?}", what, events);
            assert!(s[1].docked && !s[1].streaming, "{}", what);
            assert!(
                !s[2].docked && s[2].streaming && s[2].sd_logging && s[2].sensing,
                "{}",
                what
            );
            assert_eq!(
                s[2].usb_plugged_in.is_some(),
                fw.status_bytes == 2,
                "{}",
                what
            );
            assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
            assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);
        }
    }
}

#[allow(clippy::type_complexity)]
#[test]
fn a_status_push_with_or_without_its_ack_prefix_is_one_status_ready_before_an_ack_or_streaming() {
    // The firmware pushes its status when docking, logging, streaming, USB or (on a Shimmer3R
    // that records audio, DEV-99) its audio bits change, as ShimBt_instreamStatusRespSend composes
    // it: [ACK if the prefix is on][0x8A][0x71][status bytes][checksum over all of it]. The prefix
    // is off only where a host before this one turned it off and the firmware never saw that link
    // drop. Either way the push is one STATUS event, as the reply to GET_STATUS is, wherever it
    // comes: while READY, before the ACK of a command on its way, or between packets. On firmware
    // without checksums (Shimmer3R before v1.00.011), with one checksum byte and one status byte
    // (a Shimmer3R before v1.00.024, and a Shimmer3) or two; over BLE and a byte stream (3-byte
    // reads).
    let devices: [(&str, fn() -> Firmware); 4] = [
        ("Shimmer3R v1.00.010", || Firmware::shimmer3r(Some((0, 10)))),
        ("Shimmer3R v1.00.023", || Firmware::shimmer3r(Some((0, 23)))),
        ("Shimmer3R v1.01.016", || Firmware::shimmer3r(None)),
        ("Shimmer3 v1.01.003", Firmware::shimmer3),
    ];
    for (device, firmware) in devices {
        for ack_prefix in [true, false] {
            for read in [0, 3] {
                let mut fw = firmware();
                fw.read = read;
                fw.ack_prefix = ack_prefix;
                let what = format!("{}, prefix {}, reads of {}", device, ack_prefix, read);
                let mut p = Traced::untraced();
                let mut t = START_MS;
                let mut events = connect(&mut p, &mut fw, &mut t);
                assert_eq!(p.state(), State::Ready, "{}", what);

                // READY, with nothing on its way: docked.
                t += 100;
                let push = fw.push(IDLE | DOCKED);
                events.extend(receive(&mut p, fw.reads(&push), t).events);
                // Undocked just before a battery read's reply.
                t += 100;
                let out = p.read_battery(t);
                assert_eq!(out.writes, vec![vec![GET_VBATT_COMMAND]], "{}", what);
                let reply = fw.answer(&out.writes[0]);
                let push = fw.push(IDLE);
                let read_back = fw.reads(&[push, reply].concat());
                events.extend(receive(&mut p, read_back, t + 10).events);
                // Docked while streaming, between packets.
                t += 100;
                let out = p.start_streaming(t);
                events.extend(run(&mut p, &mut fw, out, &mut t, |p| {
                    p.state() == State::Streaming
                }));
                let sent = payloads_of(p.model().packet_size, 1000, 8, TICKS);
                t += 20;
                events.extend(receive(&mut p, fw.stream(&sent[..4]), t).events);
                let push = fw.push(STREAMING | DOCKED);
                events.extend(receive(&mut p, fw.reads(&push), t).events);
                events.extend(receive(&mut p, fw.stream(&sent[4..]), t).events);
                let out = p.stop_streaming(t + 20);
                events.extend(run(&mut p, &mut fw, out, &mut t, ready));

                assert!(!fw.hardfaulted, "{}", what);
                assert_eq!(samples(&events), sent, "{}", what);
                // The handshake's own read, then the three pushes.
                let s = statuses(&events);
                let flags: Vec<_> = s.iter().map(|s| (s.docked, s.streaming)).collect();
                assert_eq!(
                    flags,
                    [(false, false), (true, false), (false, false), (true, true)],
                    "{}: {:?}",
                    what,
                    events
                );
                assert!(
                    s.iter()
                        .all(|s| s.usb_plugged_in.is_some() == (fw.status_bytes == 2)),
                    "{}",
                    what
                );
                // The handshake's, and the one the push came before.
                assert_eq!(batteries(&events).len(), 2, "{}: {:?}", what, events);
                assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
                assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);
            }
        }
    }
}

/// Sets the link's checksum mode from READY, as a host that wants no checksum, or two bytes, does
/// once the handshake has left it at one: every event.
fn set_checksums(p: &mut Traced, fw: &mut Firmware, t: &mut u64, crc_bytes: usize) -> Vec<Event> {
    let out = p.set_crc_mode(crc_bytes as u8, *t);
    assert_eq!(out.writes, vec![vec![SET_CRC_COMMAND, crc_bytes as u8]]);
    let events = run(p, fw, out, t, ready);
    assert_eq!((p.crc_mode() as usize, fw.crc), (crc_bytes, crc_bytes));
    events
}

#[test]
fn a_stop_cut_mid_packet_on_a_reply_opcode_still_ends_on_its_ack_and_reads_the_push_after() {
    // With the handshake's one checksum byte. Over BLE and a byte stream (3-byte reads).
    for read in [0, 3] {
        a_stop_cut_mid_packet_on_a_reply_opcode(1, read);
    }
}

/// The same stop with no checksum on the link, and with the two-byte checksum: with none, only
/// the byte after a packet says where it ends, and the stop's ACK and the push's ACK prefix are
/// that byte for the packets in front of them.
#[test]
fn a_stop_cut_mid_packet_ends_on_its_ack_with_no_checksum_and_with_two_bytes_too() {
    for crc_bytes in [0, 2] {
        for read in [0, 3] {
            a_stop_cut_mid_packet_on_a_reply_opcode(crc_bytes, read);
        }
    }
}

/// A Shimmer3R that records audio (DEV-99) stopped from streaming and logging with a packet half
/// sent: the rest of that packet, one more, the stop's ACK, then the push the firmware sends when
/// the log closes, recording off. The cut falls where the packet's bytes read C1 3D 80 3E 18 0B,
/// an SD directory listing (0xC1) whose entries run 2,840 bytes by its own header: a host that
/// took the tail as replies waited for those bytes, lost the push and timed out its next command
/// (seen on a bench unit over classic Bluetooth). The stop goes on framing packets until its ACK,
/// so every packet is a sample, the push after the ACK is a status, and the status read after it
/// is answered. With `crc_bytes` of checksum on the link, in reads of `read` bytes (0: one read
/// per packet or reply, as over BLE).
fn a_stop_cut_mid_packet_on_a_reply_opcode(crc_bytes: usize, read: usize) {
    const LOGGING: u8 = STREAMING | 0x0A; // sensing, logging
    let mut fw = Firmware::shimmer3r(Some((1, 25)));
    fw.read = read;
    let what = format!("{} checksum byte(s), reads of {}", crc_bytes, read);
    let mut p = Traced::untraced();
    let mut t = START_MS;
    let mut events = connect(&mut p, &mut fw, &mut t);
    if crc_bytes != 1 {
        events.extend(set_checksums(&mut p, &mut fw, &mut t, crc_bytes));
    }
    let out = p.start_streaming_and_logging(t);
    events.extend(run(&mut p, &mut fw, out, &mut t, |p| {
        p.state() == State::Streaming
    }));
    let size = p.model().packet_size;
    let sent = payloads_of(size, 1000, 4, TICKS);
    t += 20;
    events.extend(receive(&mut p, fw.stream(&sent[..2]), t).events);
    let recording = fw.compose(&[ACK, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, LOGGING, 0x02]);
    events.extend(receive(&mut p, fw.reads(&recording), t).events);
    events.extend(receive(&mut p, fw.stream(&sent[2..3]), t).events);

    let mut cut_one = sent[3].clone();
    cut_one[5..11].copy_from_slice(&[0xC1, 0x3D, 0x80, 0x3E, 0x18, 0x0B]);
    let cut_wire = fw.packet(&cut_one);
    events.extend(receive(&mut p, fw.reads(&cut_wire[..6]), t).events);
    let out = p.stop_streaming_and_logging(t + 5);
    assert_eq!(out.writes, vec![vec![STOP_SDBT_COMMAND]], "{}", what);
    let ack = fw.answer(&out.writes[0]);
    let last = payload(1000 + 4 * TICKS, size);
    let closed = fw.compose(&[
        ACK,
        INSTREAM_CMD_RESPONSE,
        STATUS_RESPONSE,
        STREAMING | 0x02,
        0x00,
    ]);
    let tail = [cut_wire[6..].to_vec(), fw.packet(&last), ack, closed].concat();
    t += 10;
    events.extend(receive(&mut p, fw.reads(&tail), t).events);
    assert_eq!(p.state(), State::Ready, "{}: {:?}", what, events);

    t += 10;
    let out = p.read_status(t);
    events.extend(run(&mut p, &mut fw, out, &mut t, ready));

    let mut expected = sent[..3].to_vec();
    expected.extend([cut_one, last]);
    assert_eq!(samples(&events), expected, "{}", what);
    // The handshake's read, then the two pushes and the read after the stop.
    let s = statuses(&events);
    let tail: Vec<_> = s[s.len() - 3..]
        .iter()
        .map(|s| (s.sd_logging, s.audio_recording))
        .collect();
    assert_eq!(
        tail,
        [
            (true, Some(true)),
            (false, Some(false)),
            (false, Some(false))
        ],
        "{}: {:?}",
        what,
        events
    );
    assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
    assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);
}

#[test]
fn over_ble_with_no_checksum_the_stop_ack_at_the_end_of_a_notification_cut_mid_packet_is_taken() {
    // The shape a bench Shimmer3R sent over BLE with no checksum: each packet split across two
    // notifications; then, after the stop, the rest of a packet, a whole packet and the stop's
    // ACK in one notification, and the push that closes the log in one of its own. A
    // notification is not one whole message, so the stop frames on until its ACK: a host that
    // ended the stream when it sent the stop left the ACK unseen, took the push for the next
    // status read's reply, and reported the sensor still streaming.
    let mut fw = Firmware::shimmer3r(Some((1, 25)));
    let mut p = Traced::untraced();
    let mut t = START_MS;
    let mut events = connect(&mut p, &mut fw, &mut t);
    events.extend(set_checksums(&mut p, &mut fw, &mut t, 0));
    let out = p.start_streaming_and_logging(t);
    events.extend(run(&mut p, &mut fw, out, &mut t, |p| {
        p.state() == State::Streaming
    }));
    let size = p.model().packet_size;
    let sent = payloads_of(size, 1000, 6, TICKS);
    t += 20;
    for payload in &sent[..4] {
        let packet = fw.packet(payload);
        let halves = vec![packet[..12].to_vec(), packet[12..].to_vec()];
        events.extend(receive(&mut p, halves, t).events);
    }
    let cut = fw.packet(&sent[4]);
    events.extend(p.receive(&cut[..13], t).events);

    let out = p.stop_streaming_and_logging(t + 5);
    assert_eq!(out.writes, vec![vec![STOP_SDBT_COMMAND]]);
    let ack = fw.answer(&out.writes[0]);
    assert_eq!(ack, [ACK], "no checksum on the stop's ACK");
    let tail = [cut[13..].to_vec(), fw.packet(&sent[5]), ack].concat();
    let closed = fw.compose(&[
        ACK,
        INSTREAM_CMD_RESPONSE,
        STATUS_RESPONSE,
        STREAMING | 0x02,
        0x00,
    ]);
    t += 10;
    let pushes_before = statuses(&events).len();
    events.extend(p.receive(&tail, t).events);
    assert_eq!(p.state(), State::Ready, "{:?}", events);
    events.extend(p.receive(&closed, t + 5).events);

    // Every packet, the cut one and the one after the stop included, and the one push.
    assert_eq!(samples(&events), sent);
    let pushed: Vec<_> = statuses(&events)[pushes_before..]
        .iter()
        .map(|s| (s.sd_logging, s.audio_recording))
        .collect();
    assert_eq!(pushed, [(false, Some(false))]);

    // And the link is free: the next status read is sent once, and answered as idle.
    t += 10;
    let asked = fw.written.len();
    let out = p.read_status(t);
    events.extend(run(&mut p, &mut fw, out, &mut t, ready));
    assert_eq!(fw.written[asked..], [vec![GET_STATUS_COMMAND]]);
    let last = statuses(&events).pop().unwrap();
    assert!(!last.sensing && !last.streaming, "{:?}", last);
    assert!(errors(&events).is_empty(), "{:?}", events);
    assert!(discarded(&events).is_empty(), "{:?}", events);
}

// --- SD logging added to and taken from a running stream ---------------------------------------
//
// The firmware takes START_LOGGING_ONLY and STOP_LOGGING_ONLY while it streams (neither is among
// ShimBt_isCmdBlockedWhileSensing's): it adds a log to the running stream, or takes it away, and
// sends the command's bare ACK between two packets. The Java driver sends both in any state too
// (startSDLogging, stopSDLogging) and takes the ACK from among the packets (processPacket).

/// Every logging result, in order: whether it is a start's, whether it is complete, its message.
fn logging_results(events: &[Event]) -> Vec<(bool, bool, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::LoggingResult {
                start,
                complete,
                message,
            } => Some((*start, *complete, message.clone())),
            _ => None,
        })
        .collect()
}

/// A Shimmer3R streaming with `crc_bytes` of checksum on the link, in reads of `read` bytes (0:
/// one read per packet or reply, as over BLE): the protocol, the firmware, the time and the
/// packet size.
fn streaming_with(crc_bytes: usize, read: usize) -> (Traced, Firmware, u64, usize) {
    let mut fw = Firmware::shimmer3r(Some((1, 25)));
    fw.read = read;
    let mut p = Traced::untraced();
    let mut t = START_MS;
    connect(&mut p, &mut fw, &mut t);
    if crc_bytes != 1 {
        set_checksums(&mut p, &mut fw, &mut t, crc_bytes);
    }
    let out = p.start_streaming(t);
    run(&mut p, &mut fw, out, &mut t, |p| {
        p.state() == State::Streaming
    });
    assert_eq!(p.state(), State::Streaming);
    let size = p.model().packet_size;
    (p, fw, t + 20, size)
}

/// Every link and checksum mode: BLE and a byte stream (3-byte reads), with no checksum, one
/// byte and two.
fn every_link_and_checksum_mode() -> Vec<(usize, usize)> {
    let mut cases = Vec::new();
    for read in [0, 3] {
        for crc_bytes in 0..=2 {
            cases.push((crc_bytes, read));
        }
    }
    cases
}

#[test]
fn a_log_started_and_stopped_mid_stream_ends_on_its_ack_between_two_packets_and_the_stream_goes_on()
{
    for (crc_bytes, read) in every_link_and_checksum_mode() {
        let what = format!("{} checksum byte(s), reads of {}", crc_bytes, read);
        let (mut p, mut fw, t, size) = streaming_with(crc_bytes, read);
        let sent = payloads_of(size, 1000, 14, TICKS);
        let mut events = receive(&mut p, fw.stream(&sent[..4]), t).events;

        // A log started mid-stream: the command alone, and its ACK between two packets.
        let out = p.start_logging(t + 5);
        assert_eq!(
            out.writes,
            vec![vec![START_LOGGING_ONLY_COMMAND]],
            "{}",
            what
        );
        assert!(out.events.is_empty(), "{}: {:?}", what, out.events);
        assert_eq!(p.state(), State::Streaming, "{}", what);
        let between = [fw.packet(&sent[4]), fw.compose(&[ACK]), fw.packet(&sent[5])].concat();
        let started = receive(&mut p, fw.reads(&between), t + 10).events;
        let results = logging_results(&started);
        assert_eq!(results.len(), 1, "{}: {:?}", what, started);
        assert!(results[0].0 && results[0].1, "{}: {:?}", what, results);
        assert!(results[0].2.contains("acknowledged"), "{}", results[0].2);
        assert!(p.sd_logging(), "{}", what);
        events.extend(started);

        events.extend(receive(&mut p, fw.stream(&sent[6..9]), t + 20).events);
        let out = p.stop_logging(t + 25);
        assert_eq!(
            out.writes,
            vec![vec![STOP_LOGGING_ONLY_COMMAND]],
            "{}",
            what
        );
        let between = [
            fw.packet(&sent[9]),
            fw.compose(&[ACK]),
            fw.packet(&sent[10]),
        ]
        .concat();
        let stopped = receive(&mut p, fw.reads(&between), t + 30).events;
        let results = logging_results(&stopped);
        assert_eq!(results.len(), 1, "{}: {:?}", what, stopped);
        assert!(!results[0].0 && results[0].1, "{}: {:?}", what, results);
        assert!(!p.sd_logging(), "{}", what);
        events.extend(stopped);
        events.extend(receive(&mut p, fw.stream(&sent[11..]), t + 40).events);

        // Every packet but the last, which with no checksum waits for the byte after it.
        assert_eq!(p.state(), State::Streaming, "{}", what);
        let framed = sent.len() - usize::from(crc_bytes == 0);
        assert_eq!(samples(&events), sent[..framed], "{}", what);
        assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
        assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);

        // And the stream stops as any does, its last packet framed by the stop's ACK.
        let mut t = t + 50;
        let out = p.stop_streaming(t);
        events.extend(run(&mut p, &mut fw, out, &mut t, ready));
        assert_eq!(samples(&events), sent, "{}", what);
        assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
    }
}

#[test]
fn a_log_start_refused_mid_stream_ends_on_its_nack_and_costs_no_packet() {
    // Firmware released so far acknowledges a start it cannot carry out; firmware that refuses it
    // sends a NACK, between two packets while it streams.
    for (crc_bytes, read) in every_link_and_checksum_mode() {
        let what = format!("{} checksum byte(s), reads of {}", crc_bytes, read);
        let (mut p, fw, t, size) = streaming_with(crc_bytes, read);
        let sent = payloads_of(size, 1000, 6, TICKS);
        let mut events = receive(&mut p, fw.stream(&sent[..2]), t).events;
        let out = p.start_logging(t + 5);
        assert_eq!(
            out.writes,
            vec![vec![START_LOGGING_ONLY_COMMAND]],
            "{}",
            what
        );
        let between = [
            fw.packet(&sent[2]),
            fw.compose(&[NACK]),
            fw.packet(&sent[3]),
        ]
        .concat();
        events.extend(receive(&mut p, fw.reads(&between), t + 10).events);
        let results = logging_results(&events);
        assert_eq!(results.len(), 1, "{}: {:?}", what, events);
        assert!(results[0].0 && !results[0].1, "{}: {:?}", what, results);
        assert!(results[0].2.contains("refused (NACK)"), "{}", results[0].2);
        assert!(!p.sd_logging(), "{}", what);

        // The stream goes on, and no packet was lost to it.
        events.extend(receive(&mut p, fw.stream(&sent[4..]), t + 20).events);
        assert_eq!(p.state(), State::Streaming, "{}", what);
        let framed = sent.len() - usize::from(crc_bytes == 0);
        assert_eq!(samples(&events), sent[..framed], "{}", what);
        assert!(errors(&events).is_empty(), "{}: {:?}", what, events);
        assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);
    }
}

#[test]
fn a_log_start_unanswered_mid_stream_is_given_up_after_2_s_and_the_stream_goes_on() {
    let (mut p, fw, t, size) = streaming_with(1, 0);
    let sent = payloads_of(size, 1000, 4, TICKS);
    let mut events = receive(&mut p, fw.stream(&sent[..2]), t).events;
    assert!(p.start_logging(t + 5).events.is_empty());
    assert_eq!(p.next_deadline(), Some(t + 5 + 2000));
    events.extend(receive(&mut p, fw.stream(&sent[2..3]), t + 1000).events);
    assert!(logging_results(&events).is_empty());
    events.extend(p.tick(t + 5 + 2000).events);
    let results = logging_results(&events);
    assert_eq!(results.len(), 1, "{:?}", events);
    // As from READY, and as the Java driver's ACK timer: not complete, and taken to have worked.
    assert!(results[0].0 && !results[0].1, "{:?}", results);
    assert_eq!(
        results[0].2,
        "SD logging start: no ACK to START_LOGGING_ONLY within 2000 ms while streaming; carrying \
         on, as the Java driver does"
    );
    assert!(p.sd_logging());
    events.extend(receive(&mut p, fw.stream(&sent[3..]), t + 2100).events);
    assert_eq!(p.state(), State::Streaming);
    assert_eq!(samples(&events), sent);
    assert!(errors(&events).is_empty(), "{:?}", events);
}

#[test]
fn a_link_lost_before_a_mid_stream_log_start_is_answered_ends_it_unfinished() {
    let (mut p, fw, t, size) = streaming_with(1, 0);
    receive(&mut p, fw.stream(&payloads_of(size, 1000, 2, TICKS)), t);
    p.start_logging(t + 5);
    let out = p.link_lost("gone", t + 10);
    let results = logging_results(&out.events);
    assert_eq!(results.len(), 1, "{:?}", out.events);
    assert!(results[0].0 && !results[0].1);
    assert_eq!(
        results[0].2,
        "SD logging start: not finished; the link was lost"
    );
}

#[test]
fn the_stop_after_a_mid_stream_log_start_takes_the_second_ack_for_its_own() {
    // A log's start and the stream's stop sent one after the other, both answered among the last
    // packets: the first ACK is the start's, as the firmware answers in order, the second the
    // stop's.
    for crc_bytes in 0..=2 {
        let (mut p, mut fw, t, size) = streaming_with(crc_bytes, 0);
        let sent = payloads_of(size, 1000, 4, TICKS);
        let mut events = receive(&mut p, fw.stream(&sent[..2]), t).events;
        p.start_logging(t + 5);
        let out = p.stop_streaming(t + 6);
        assert_eq!(out.writes, vec![vec![STOP_STREAMING_COMMAND]]);
        let stop_ack = fw.answer(&out.writes[0]);
        let tail = [
            fw.packet(&sent[2]),
            fw.compose(&[ACK]),
            fw.packet(&sent[3]),
            stop_ack,
        ]
        .concat();
        events.extend(p.receive(&tail[..tail.len() - 1], t + 10).events);
        events.extend(p.receive(&tail[tail.len() - 1..], t + 11).events);
        assert_eq!(
            p.state(),
            State::Ready,
            "{} checksum byte(s): {:?}",
            crc_bytes,
            events
        );
        let results = logging_results(&events);
        assert_eq!(results.len(), 1, "{:?}", events);
        assert!(results[0].0 && results[0].1);
        assert_eq!(samples(&events), sent, "{} checksum byte(s)", crc_bytes);
        assert!(errors(&events).is_empty(), "{:?}", events);
        assert!(discarded(&events).is_empty(), "{:?}", events);
    }
}
