//! Calibration dump writes and the device's clock, on the wire: SET_CALIB_DUMP's chunks, their
//! pauses and the read-back, a refusal, a link lost part-way, the calls refused outside READY,
//! and GET_RWC's reply however it is split.
//!
//! The device is scripted after the recorded units, with checksums on (one byte) as their
//! handshakes leave them: SET_CALIB_DUMP stores the chunk in its calibration memory (or, while it
//! logs to its SD card, is refused), GET_CALIB_DUMP and GET_INFOMEM answer from what it holds, the
//! inquiry from its configuration and its recorded channels, GET_RWC from its clock, and anything
//! else as recorded. The reference is the Java driver: ShimmerBluetooth.writeCalibrationDump
//! (writeMem in chunks of 128 bytes from address 0, then readCalibrationDump), the pauses after
//! each chunk's ACK, readRealTimeClock and RWC_RESPONSE, and writeRealTimeClock.

mod common;

use common::*;
use shimmer_host_core::calibration::CalibrationDump;
use shimmer_host_core::crc::crc;
use shimmer_host_core::model::{
    SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO,
};
use shimmer_host_core::protocol::{
    rtc_bytes, Event, Output, State, CONFIG_CHUNK_PAUSE_MS, CONFIG_LAST_CHUNK_PAUSE_MS,
    DEFAULT_TIMEOUT_MS, GET_CALIB_DUMP_COMMAND, GET_INFOMEM_COMMAND, GET_RWC_COMMAND, INQUIRY_COMMAND,
    RWC_RESPONSE, SET_CALIB_DUMP_COMMAND, SET_RWC_COMMAND, START_STREAMING_COMMAND,
    UPD_CALIB_DUMP_COMMAND,
};

const START_MS: u64 = 1790960000000;
const SHIMMER3R: u8 = 10;

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

/// A recorded unit after its handshake, answering what a calibration write or a clock read sends.
struct Device {
    hardware: u8,
    config: Vec<u8>,
    /// Its calibration memory, the dump at its start.
    calibration: Vec<u8>,
    recorded: SessionResponder,
    /// The inquiry reply's tail: channel count, buffer size, the channels.
    channels: Vec<u8>,
    /// Its clock, in 32768 Hz ticks.
    clock: u64,
    logging: bool,
    /// The configuration bytes UPD_CALIB_DUMP changes, as the firmware's applying its dump to
    /// the configuration would: (offset, new value).
    applies: Vec<(usize, u8)>,
    /// Calibration memory bytes it holds after a SET_CALIB_DUMP other than written: (offset,
    /// value).
    stores: Vec<(usize, u8)>,
    /// Commands it does not answer.
    silent: Vec<u8>,
    /// Commands whose reply comes after a stray 0xFE: a byte the link delivers before the ACK,
    /// which is no refusal of a command the firmware does not refuse.
    stray: Vec<u8>,
}

impl Device {
    /// The unit of `session`, holding the configuration the protocol read and its calibrations.
    fn after(p: &Traced, session: &str) -> Self {
        let entries = load_session(session);
        let inquiry: Vec<u8> = entries
            .iter()
            .skip_while(|e| !(e.tx && e.data == [INQUIRY_COMMAND]))
            .skip(1)
            .take_while(|e| !e.tx)
            .flat_map(|e| e.data.clone())
            .collect();
        let hardware = p.model().hardware_version;
        // ACK, opcode, the divider, then 7 configuration bytes on a Shimmer3R and 4 on a Shimmer3.
        let settings = if hardware == SHIMMER3R { 11 } else { 8 };
        let mut calibration = CalibrationDump::of(p.model()).bytes();
        calibration.resize(4096, 0);
        Device {
            hardware,
            config: p.model().config.clone(),
            calibration,
            recorded: SessionResponder::new(entries),
            channels: inquiry[settings..inquiry.len() - 1].to_vec(),
            clock: 0x0102030405060708,
            logging: false,
            applies: Vec::new(),
            stores: Vec::new(),
            silent: Vec::new(),
            stray: Vec::new(),
        }
    }

    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        let length = || w[1] as usize;
        let at = || w[2] as usize | (w[3] as usize) << 8;
        if self.silent.contains(&w[0]) {
            return Vec::new();
        }
        if self.stray.contains(&w[0]) {
            let mut reply = vec![0xFE];
            self.stray.retain(|&c| c != w[0]);
            reply.extend(self.answer(w));
            return reply;
        }
        match w[0] {
            // Refused while sensing (ShimBt_isCmdBlockedWhileSensing).
            UPD_CALIB_DUMP_COMMAND if self.logging => framed(vec![0xFE]),
            UPD_CALIB_DUMP_COMMAND => {
                for &(at, value) in &self.applies {
                    self.config[at] = value;
                }
                framed(vec![0xFF])
            }
            SET_CALIB_DUMP_COMMAND if self.logging => framed(vec![0xFE]),
            SET_CALIB_DUMP_COMMAND => {
                self.calibration[at()..at() + length()].copy_from_slice(&w[4..4 + length()]);
                for &(at, value) in &self.stores {
                    self.calibration[at] = value;
                }
                framed(vec![0xFF])
            }
            GET_CALIB_DUMP_COMMAND => {
                let mut f = vec![0xFF, 0x99, w[1], w[2], w[3]];
                f.extend_from_slice(&self.calibration[at()..at() + length()]);
                framed(f)
            }
            GET_INFOMEM_COMMAND => {
                let mut f = vec![0xFF, 0x8D, length() as u8];
                f.extend_from_slice(&self.config[at()..at() + length()]);
                framed(f)
            }
            INQUIRY_COMMAND => {
                let c = &self.config;
                let mut f = vec![0xFF, 0x02, c[0], c[1]];
                f.extend_from_slice(&c[6..10]);
                if self.hardware == SHIMMER3R {
                    f.extend_from_slice(&c[130..133]);
                }
                f.extend_from_slice(&self.channels);
                framed(f)
            }
            GET_RWC_COMMAND => {
                let mut f = vec![0xFF, RWC_RESPONSE];
                f.extend(self.clock.to_le_bytes());
                framed(f)
            }
            SET_RWC_COMMAND => {
                self.clock = u64::from_le_bytes(w[1..9].try_into().unwrap());
                framed(vec![0xFF])
            }
            START_STREAMING_COMMAND => framed(vec![0xFF]),
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().flat_map(|e| e.data).collect(),
                None => panic!("nothing recorded for {}", hex(w)),
            },
        }
    }
}

/// Every write, when it went, and the events of every call.
struct Run {
    writes: Vec<(u64, Vec<u8>)>,
    events: Vec<Event>,
}

impl Run {
    fn of(&self, opcode: u8) -> Vec<&Vec<u8>> {
        self.writes
            .iter()
            .filter(|(_, w)| w[0] == opcode)
            .map(|(_, w)| w)
            .collect()
    }
}

/// Runs the protocol against the device from `out` until it is READY again: each write answered
/// 20 ms after it, each deadline ticked.
fn run(p: &mut Traced, device: &mut Device, out: Output, start: u64) -> Run {
    let mut all = Run {
        writes: out.writes.iter().map(|w| (start, w.clone())).collect(),
        events: out.events,
    };
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while p.state() != State::Ready || !pending.is_empty() {
        assert!(t < start + 10_000, "the write did not finish");
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let reply = device.answer(&w);
                p.receive(&reply, t)
            }
            _ => {
                t = deadline.expect("a deadline while not READY");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(out.writes.into_iter().map(|w| (t, w)));
        all.events.extend(out.events);
    }
    all
}

fn result(events: &[Event]) -> (bool, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::ConfigurationResult {
                complete, message, ..
            } => Some((*complete, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

fn errors(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

/// The recorded unit, READY: the protocol, the time, and the device.
fn ready(session: &str) -> (Traced, u64, Device) {
    ready_traced(session, "")
}

/// `ready`, recording a conformance trace of that name (none if it is empty).
fn ready_traced(session: &str, name: &str) -> (Traced, u64, Device) {
    let mut p = Traced::new(name);
    let t = handshake(&mut p, session, START_MS);
    let device = Device::after(&p, session);
    (p, t, device)
}

/// `[length][offset LSB][offset MSB]` of each chunk.
fn headers(chunks: &[&Vec<u8>]) -> Vec<(usize, usize)> {
    chunks
        .iter()
        .map(|c| (c[1] as usize, c[2] as usize | (c[3] as usize) << 8))
        .collect()
}

/// A dump of `n` records for the sensors the Shimmer3R has, as long as the Java driver's records
/// make it: 10 + 33 n bytes.
fn dump_of(n: usize) -> Vec<u8> {
    let mut d = vec![0, 0, 10, 0, 3, 0, 1, 0, 1, 16];
    for i in 0..n {
        d.extend((SENSOR_LIS2DW12_ACCEL_WR).to_le_bytes());
        d.extend([(i % 4) as u8, 21]);
        d.extend(((START_MS * 32768 / 1000) + i as u64).to_le_bytes());
        d.extend([0x40 + i as u8; 21]);
    }
    let length = (d.len() - 2) as u16;
    d[..2].copy_from_slice(&length.to_le_bytes());
    d
}

// --- A dump written -----------------------------------------------------------------------------

#[test]
fn a_calibration_dump_is_written_from_address_0_in_chunks_of_128_then_read_back_and_taken_in() {
    // The low-noise accel's calibration at ±2 g changed, the dump regenerated, and written: four
    // chunks, each acknowledged, with the driver's pauses after each ACK; then the configuration,
    // the dump and the channels are read back. No apply command is sent: the firmware applies a
    // dump once it has received as many bytes as its first two say.
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let mut dump = CalibrationDump::of(p.model());
    let alignment = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
    dump.set(
        SENSOR_LSM6DSV_ACCEL_LN,
        0,
        [12.0, -34.0, 56.0],
        [1700.0, 1650.0, 1690.0],
        alignment,
    )
    .unwrap();
    let bytes = dump.bytes();
    assert_eq!(bytes.len(), 10 + 15 * 33);

    let out = p.write_calibration_dump(&bytes, t0 + 10);
    assert_eq!(out.events, vec![Event::StateChanged(State::Configuring)]);
    let all = run(&mut p, &mut device, out, t0 + 10);

    let chunks = all.of(SET_CALIB_DUMP_COMMAND);
    assert_eq!(
        headers(&chunks),
        vec![(128, 0), (128, 128), (128, 256), (121, 384)]
    );
    assert_eq!(chunks[0][..4], [SET_CALIB_DUMP_COMMAND, 128, 0, 0]);
    let written: Vec<u8> = chunks.iter().flat_map(|c| c[4..].to_vec()).collect();
    assert_eq!(written, bytes);
    assert_eq!(device.calibration[..bytes.len()], bytes[..]);
    // Each chunk 20 ms after the last one's write, which is its ACK, then its pause.
    let sent: Vec<u64> = all
        .writes
        .iter()
        .filter(|(_, w)| w[0] == SET_CALIB_DUMP_COMMAND)
        .map(|(t, _)| *t)
        .collect();
    for pair in sent.windows(2) {
        assert_eq!(pair[1] - pair[0], 20 + CONFIG_CHUNK_PAUSE_MS);
    }
    let last = all
        .writes
        .iter()
        .position(|(_, w)| w[0] == SET_CALIB_DUMP_COMMAND && w[2..4] == [128, 1])
        .unwrap();
    let (when, next) = &all.writes[last + 1];
    assert_eq!(next[..], [GET_INFOMEM_COMMAND, 0x80, 0x00, 0x00]);
    assert_eq!(when - all.writes[last].0, 20 + CONFIG_LAST_CHUNK_PAUSE_MS);
    assert!(all.of(UPD_CALIB_DUMP_COMMAND).is_empty());
    assert_eq!(all.of(GET_CALIB_DUMP_COMMAND).len(), 4);
    assert_eq!(all.of(INQUIRY_COMMAND).len(), 1);

    let (complete, message) = result(&all.events);
    assert!(complete);
    assert_eq!(
        message,
        "calibration dump: 4 chunk(s) written and read back"
    );
    assert!(errors(&all.events).is_empty(), "{:?}", all.events);
    assert_eq!(p.state(), State::Ready);
    // The dump read back is taken in: the new calibration is the one in force, and the dump
    // regenerated from the device is the one written.
    let accel = p.model().calibration(SENSOR_LSM6DSV_ACCEL_LN, 0).unwrap();
    assert_eq!(accel.current_offset, Some([12.0, -34.0, 56.0]));
    assert_eq!(CalibrationDump::of(p.model()).bytes(), bytes);
}

#[test]
fn a_dump_goes_in_chunks_of_128_bytes_whatever_its_length() {
    // As the Java driver's writeMem cuts it, over Bluetooth Classic and BLE alike.
    for (n, expected) in [
        (2, vec![(76, 0)]),
        (4, vec![(128, 0), (14, 128)]),
        (8, vec![(128, 0), (128, 128), (18, 256)]),
    ] {
        let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
        let dump = dump_of(n);
        let out = p.write_calibration_dump(&dump, t0 + 10);
        let all = run(&mut p, &mut device, out, t0 + 10);
        assert_eq!(headers(&all.of(SET_CALIB_DUMP_COMMAND)), expected, "{}", n);
        assert!(all.of(UPD_CALIB_DUMP_COMMAND).is_empty());
        assert_eq!(device.calibration[..dump.len()], dump[..]);
        let (complete, message) = result(&all.events);
        assert!(complete, "{}", message);
    }
}

#[test]
fn a_dump_refused_while_the_device_logs_sends_no_more_chunks_and_is_read_back() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let held = device.calibration.clone();
    device.logging = true;
    let out = p.write_calibration_dump(&dump_of(8), t0 + 10);
    let all = run(&mut p, &mut device, out, t0 + 10);
    assert_eq!(all.of(SET_CALIB_DUMP_COMMAND).len(), 1);
    assert_eq!(all.writes[1].1[..], [GET_INFOMEM_COMMAND, 0x80, 0x00, 0x00]);
    let (complete, message) = result(&all.events);
    assert!(!complete);
    assert!(
        message.starts_with("calibration dump: refused (NACK)"),
        "{}",
        message
    );
    assert!(errors(&all.events).is_empty());
    assert_eq!(p.state(), State::Ready);
    assert_eq!(device.calibration, held);
}

// --- The dump applied again (UPD_CALIB_DUMP) -----------------------------------------------------

/// The command alone, `[0x9B]`, acknowledged; then, after the pause that follows a configuration
/// write's last chunk, the configuration, the dump and the channels read back, as after a write,
/// and the result says how many configuration bytes the device changed. Traced.
#[test]
fn the_dump_applied_again_is_the_command_alone_then_read_back() {
    let (mut p, t0, mut device) = ready_traced(SHIMMER3R_SESSION, "calibration_dump_applied_again");
    // A byte of the configuration's calibration that the dump held otherwise.
    let at = 40;
    let value = device.config[at] ^ 0x5A;
    device.applies.push((at, value));
    let out = p.update_calibration_dump(t0 + 10);
    assert_eq!(out.writes, vec![vec![UPD_CALIB_DUMP_COMMAND]]);
    assert_eq!(out.events, vec![Event::StateChanged(State::Configuring)]);
    let all = run(&mut p, &mut device, out, t0 + 10);

    assert_eq!(all.of(UPD_CALIB_DUMP_COMMAND).len(), 1);
    let (when, next) = &all.writes[1];
    assert_eq!(next[..], [GET_INFOMEM_COMMAND, 0x80, 0x00, 0x00]);
    assert_eq!(when - all.writes[0].0, 20 + CONFIG_LAST_CHUNK_PAUSE_MS);
    assert_eq!(all.of(GET_INFOMEM_COMMAND).len(), 3);
    assert_eq!(all.of(GET_CALIB_DUMP_COMMAND).len(), 4);
    assert_eq!(all.of(INQUIRY_COMMAND).len(), 1);
    assert!(all.of(SET_CALIB_DUMP_COMMAND).is_empty());

    assert_eq!(
        result(&all.events),
        (
            true,
            "calibration dump update: applied and read back; 1 configuration byte(s) changed"
                .to_string()
        )
    );
    assert!(all
        .events
        .iter()
        .any(|e| matches!(e, Event::Initialised(_))));
    assert!(errors(&all.events).is_empty(), "{:?}", all.events);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config[at], value);
}

#[test]
fn the_dump_applied_again_with_nothing_to_change_says_so() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let out = p.update_calibration_dump(t0 + 10);
    let all = run(&mut p, &mut device, out, t0 + 10);
    assert_eq!(
        result(&all.events),
        (
            true,
            "calibration dump update: applied and read back; the configuration is as it was"
                .to_string()
        )
    );
}

/// Refused while the device logs (NACK): not complete, and what it holds is still read back.
/// Traced.
#[test]
fn the_dump_applied_again_while_the_device_logs_is_refused_and_read_back() {
    let (mut p, t0, mut device) = ready_traced(
        SHIMMER3R_SESSION,
        "calibration_dump_applied_again_refused_while_logging",
    );
    device.logging = true;
    device.applies.push((40, 0x00));
    let held = device.config.clone();
    let out = p.update_calibration_dump(t0 + 10);
    let all = run(&mut p, &mut device, out, t0 + 10);
    assert_eq!(all.writes[1].1[..], [GET_INFOMEM_COMMAND, 0x80, 0x00, 0x00]);
    let (complete, message) = result(&all.events);
    assert!(!complete);
    assert!(
        message.starts_with("calibration dump update: refused (NACK)"),
        "{}",
        message
    );
    assert!(errors(&all.events).is_empty());
    assert_eq!(p.state(), State::Ready);
    assert_eq!(device.config, held);
}

/// Unanswered, the protocol fails, as for any command from READY, and the result is not complete.
#[test]
fn the_dump_applied_again_unanswered_fails_the_protocol() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    device.silent.push(UPD_CALIB_DUMP_COMMAND);
    p.update_calibration_dump(t0 + 10);
    let deadline = p.next_deadline().unwrap();
    let out = p.tick(deadline);
    let (complete, message) = result(&out.events);
    assert!(!complete);
    assert!(
        message.starts_with("calibration dump update: not finished; no ACK to UPD_CALIB_DUMP"),
        "{}",
        message
    );
    assert_eq!(p.state(), State::Failed);
}

/// Only from READY, as any configuration call.
#[test]
fn the_dump_applied_again_outside_ready_fails_and_sends_nothing() {
    let mut p = Traced::untraced();
    let out = p.update_calibration_dump(START_MS);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["update_calibration_dump() called in state Disconnected"]
    );
}

// --- Refused by the library ---------------------------------------------------------------------

#[test]
fn a_dump_write_before_the_handshake_or_while_streaming_fails_and_sends_nothing() {
    let mut p = Traced::untraced();
    let out = p.write_calibration_dump(&dump_of(2), START_MS);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["write_calibration_dump() called in state Disconnected"]
    );

    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let out = p.start_streaming(t0 + 10);
    let ack = device.answer(&out.writes[0]);
    p.receive(&ack, t0 + 30);
    assert_eq!(p.state(), State::Streaming);
    let out = p.write_calibration_dump(&dump_of(2), t0 + 40);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["write_calibration_dump() called in state Streaming"]
    );
    assert!(device.calibration[..76] != dump_of(2)[..]);
}

/// The firmware takes a dump whose first two bytes say how many follow them, from its 8-byte version
/// header up to its 1024-byte calibration memory, and applies it as soon as it has that many
/// (log-and-stream-common `Calibration/shimmer_calibration.c`, ShimCalib_ramWrite; the
/// communication protocol's section 7.6): it NACKs a start declaring more or fewer, takes the
/// chunks after as nothing started, and would apply a dump that declares fewer bytes than are sent
/// part-way and never apply one that declares more. So each of those is refused unsent: a result
/// that is not complete, nothing sent, and the device READY. An empty dump writes nothing, as in
/// the Java driver.
#[test]
fn a_dump_the_firmware_would_not_take_whole_is_refused_unsent_and_an_empty_one_writes_nothing() {
    let declaring = |declared: u16, len: usize| {
        let mut dump = vec![0x5A; len];
        dump[..2].copy_from_slice(&declared.to_le_bytes());
        dump
    };
    let size = |n: usize| {
        format!(
            "calibration dump: not sent; {} byte(s), and the device takes 10 to 1024",
            n
        )
    };
    let mismatch = |declared: usize, n: usize| {
        format!(
            "calibration dump: not sent; its first two bytes say {} byte(s) follow them, and {} do",
            declared, n
        )
    };
    let refused = [
        (declaring(1498, 1500), size(1500)),
        (declaring(1024, 1026), size(1026)),
        (declaring(4095, 4097), size(4097)),
        (declaring(100, 300), mismatch(100, 298)),
        (declaring(500, 300), mismatch(500, 298)),
        (declaring(7, 9), size(9)),
        (vec![0x02, 0x00], size(2)),
        (vec![0x08], size(1)),
    ];
    for (dump, message) in refused {
        let (mut p, t0, _) = ready(SHIMMER3R_SESSION);
        let out = p.write_calibration_dump(&dump, t0 + 10);
        assert!(out.writes.is_empty(), "{}", message);
        assert_eq!(result(&out.events), (false, message.clone()));
        assert!(errors(&out.events).is_empty(), "{:?}", out.events);
        assert_eq!(p.state(), State::Ready, "{}", message);
    }

    // The bounds themselves are written: 10 bytes declaring 8, and 1024 declaring 1022.
    for (len, first) in [(10, 10), (1024, 128)] {
        let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
        let dump = declaring((len - 2) as u16, len);
        let out = p.write_calibration_dump(&dump, t0 + 10);
        assert_eq!(out.writes[0][..4], [SET_CALIB_DUMP_COMMAND, first, 0, 0]);
        let all = run(&mut p, &mut device, out, t0 + 10);
        assert_eq!(all.of(SET_CALIB_DUMP_COMMAND).len(), len.div_ceil(128));
        assert_eq!(device.calibration[..len], dump[..]);
        let (complete, message) = result(&all.events);
        assert!(complete, "{}", message);
    }

    let (mut p, t0, _) = ready(SHIMMER3R_SESSION);
    let out = p.write_calibration_dump(&[], t0 + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        result(&out.events),
        (true, "calibration dump: empty; nothing written".to_string())
    );
    assert_eq!(p.state(), State::Ready);
}

// --- A link lost part-way -----------------------------------------------------------------------

#[test]
fn a_dump_write_split_by_a_lost_link_ends_unfinished_and_nothing_of_it_reaches_the_next_link() {
    // Three chunks to write, the link lost in the pause after the second's ACK: the third never
    // goes, nor the read-back, then or later. The next link's protocol starts afresh.
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let held = device.calibration.clone();
    let out = p.write_calibration_dump(&dump_of(8), t0 + 10);
    let out = p.receive(&device.answer(&out.writes[0]), t0 + 30);
    assert!(out.writes.is_empty(), "the pause");
    let out = p.tick(t0 + 30 + CONFIG_CHUNK_PAUSE_MS);
    assert_eq!(out.writes[0][..4], [SET_CALIB_DUMP_COMMAND, 128, 128, 0]);
    let acked_at = t0 + 30 + CONFIG_CHUNK_PAUSE_MS + 20;
    let out = p.receive(&device.answer(&out.writes[0]), acked_at);
    assert!(out.writes.is_empty());

    let lost = p.link_lost("dropped", acked_at + 10);
    assert_eq!(
        result(&lost.events),
        (
            false,
            "calibration dump: not finished; the link was lost".to_string()
        )
    );
    assert!(lost.writes.is_empty());
    assert_eq!(p.next_deadline(), None);
    assert!(p.tick(acked_at + CONFIG_CHUNK_PAUSE_MS).is_empty());
    assert!(p.tick(acked_at + 10_000).is_empty());
    assert_eq!(device.calibration[256..274], held[256..274], "never sent");
    assert_eq!(p.state(), State::Disconnected);

    let mut next = Traced::untraced();
    let t1 = acked_at + 20_000;
    assert!(next.connect(t1).writes.is_empty());
    let out = next.tick(t1 + 300);
    assert_eq!(
        out.writes,
        vec![vec![0x3F]],
        "the handshake's first command"
    );
}

// --- The device's clock -------------------------------------------------------------------------

/// GET_RWC's reply, `[ACK][0x90][8 bytes of ticks][checksum]`, taken whole, a byte per read, or
/// its ACK first, as each recorded unit sends it: one REAL_TIME_CLOCK event, once it is whole. The milliseconds are the Java driver's, as
/// tests/data/java_calibration_writes.txt has them (RWC lines), and for 2026-10-02 12:00 UTC.
#[test]
fn the_device_s_clock_is_read_from_its_reply_however_the_reply_is_split() {
    let clocks = [
        (0x0102030405060708_u64, 2216304314892054_i64),
        (
            u64::from_le_bytes([0, 0, 0xC0, 0xF0, 0x5F, 0x35, 0, 0]),
            1790960000000,
        ),
        (1790942400000 * 32768 / 1000, 1790942400000),
    ];
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        for (ticks, ms) in clocks {
            for split in ["whole", "a byte per read", "ACK first"] {
                let what = format!("{} {} {}", session, ticks, split);
                let (mut p, t0, mut device) = ready(session);
                device.clock = ticks;
                let out = p.read_real_time_clock(t0 + 10);
                assert_eq!(out.writes, vec![vec![GET_RWC_COMMAND]], "{}", what);
                assert_eq!(p.real_time_clock(), None);
                let reply = device.answer(&out.writes[0]);
                assert_eq!(reply.len(), 11);
                let reads: Vec<Vec<u8>> = match split {
                    "whole" => vec![reply],
                    "a byte per read" => reply.iter().map(|&b| vec![b]).collect(),
                    _ => vec![reply[..1].to_vec(), reply[1..].to_vec()],
                };
                let mut events = Vec::new();
                for (i, read) in reads.iter().enumerate() {
                    assert_eq!(p.real_time_clock(), None, "{}: before read {}", what, i);
                    events.extend(p.receive(read, t0 + 30 + i as u64).events);
                }
                assert_eq!(p.real_time_clock(), Some(ms), "{}", what);
                assert_eq!(events, vec![Event::RealTimeClock(ms)], "{}", what);
                assert_eq!(p.state(), State::Ready);
            }
        }
    }
}

/// Bytes after the ACK that do not start with the reply's opcode are not read as the clock: the
/// protocol reports them where the reply was awaited, as for any command, and never takes them.
#[test]
fn bytes_after_the_clock_s_ack_that_are_not_its_reply_are_not_taken_for_the_clock() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let out = p.read_real_time_clock(t0 + 10);
    let junk = [0xFF, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
    let out_junk = p.receive(&junk, t0 + 30);
    assert_eq!(
        errors(&out_junk.events),
        ["expected response 0x90 to GET_RWC, got 0x11"]
    );
    let reply = device.answer(&out.writes[0]);
    p.receive(&reply[1..], t0 + 40);
    assert_eq!(p.real_time_clock(), None);
}

/// SET_RWC carries the wall clock when it is sent, not when it was asked for: here behind a clock
/// read still on its way.
#[test]
fn the_device_s_clock_is_set_to_the_wall_clock_when_the_command_is_sent() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let out = p.set_real_time_clock(t0 + 10);
    assert_eq!(
        out.writes,
        vec![[&[SET_RWC_COMMAND][..], &rtc_bytes(t0 + 10)].concat()]
    );
    let out = p.receive(&device.answer(&out.writes[0]), t0 + 30);
    assert!(out.is_empty(), "{:?}", out);
    assert_eq!(device.clock, u64::from_le_bytes(rtc_bytes(t0 + 10)));

    let read = p.read_real_time_clock(t0 + 100);
    assert!(
        p.set_real_time_clock(t0 + 110).writes.is_empty(),
        "behind the read"
    );
    let out = p.receive(&device.answer(&read.writes[0]), t0 + 120);
    assert_eq!(
        out.writes,
        vec![[&[SET_RWC_COMMAND][..], &rtc_bytes(t0 + 120)].concat()]
    );
    assert!(p.real_time_clock().is_some());
}

#[test]
fn the_clock_calls_outside_ready_fail_and_send_nothing() {
    let mut p = Traced::untraced();
    let out = p.read_real_time_clock(START_MS);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["read_real_time_clock() called in state Disconnected"]
    );
    let mut p = Traced::untraced();
    let out = p.set_real_time_clock(START_MS);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["set_real_time_clock() called in state Disconnected"]
    );
}

// --- The dump and the inquiry as the protocol holds them (C ABI 26) -----------------------------

/// The calibration dump a recorded session's handshake read: the reply to each GET_CALIB_DUMP,
/// `[ACK][0x99][length][address LSB][address MSB][bytes]`, its bytes joined in order and cut to
/// the length the first two give (which does not count those two).
fn recorded_dump(session: &str) -> Vec<u8> {
    let entries = load_session(session);
    let mut dump = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        if !(e.tx && e.data.first() == Some(&GET_CALIB_DUMP_COMMAND)) {
            continue;
        }
        let reply: Vec<u8> = entries[i + 1..]
            .iter()
            .take_while(|e| !e.tx)
            .flat_map(|e| e.data.clone())
            .collect();
        assert_eq!(reply[..2], [0xFF, 0x99], "{}", session);
        let n = reply[2] as usize;
        assert_eq!(reply[3..5], e.data[2..4], "the page asked for");
        dump.extend_from_slice(&reply[5..5 + n]);
    }
    let length = u16::from_le_bytes([dump[0], dump[1]]) as usize + 2;
    assert!(dump.len() >= length, "{}: the whole dump was read", session);
    dump.truncate(length);
    dump
}

/// What the protocol holds is the dump the handshake read, byte for byte as each recorded unit
/// sent it, its two length bytes first; nothing before.
#[test]
fn the_dump_held_is_the_handshake_s_as_the_device_sent_it() {
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let mut p = Traced::untraced();
        assert_eq!(
            p.calibration_dump(),
            None,
            "{}: before the handshake",
            session
        );
        handshake(&mut p, session, START_MS);
        let expected = recorded_dump(session);
        assert!(expected.len() > 128, "{}: more than one page", session);
        assert_eq!(p.calibration_dump(), Some(&expected[..]), "{}", session);
    }
}

/// A Shimmer3 from LogAndStream v0.6.7 serves its dump, held as served; one before it has none to
/// read, and none is held.
#[test]
fn the_dump_held_on_older_shimmer3_releases_is_the_one_served_or_none() {
    use common::older_shimmer3::{handshake_older, OlderShimmer3};
    for (release, held) in [((0, 6, 7), true), ((0, 6, 5), false), ((0, 5, 3), false)] {
        let mut dev = OlderShimmer3::new(release);
        let mut p = Traced::untraced();
        handshake_older(&mut p, &mut dev, START_MS);
        assert_eq!(p.state(), State::Ready, "{:?}", release);
        let expected = held.then_some(&dev.calib_dump[..]);
        assert_eq!(p.calibration_dump(), expected, "{:?}", release);
    }
}

/// A dump whose first page gives its length as 0xFFFF, as an erased calibration memory does, is
/// read no further and left unapplied, as the Java driver leaves it (its MAX_CALIB_DUMP_MAX
/// ceiling), and no dump is held: here the read-back after UPD_CALIB_DUMP, whose result is
/// complete; the calibrations in force stay as they were. Traced.
#[test]
fn a_dump_whose_length_reads_erased_is_not_held() {
    let (mut p, t0, mut device) = ready_traced(SHIMMER3R_SESSION, "calibration_dump_erased");
    assert_eq!(
        p.calibration_dump_query(t0 + 5),
        Some(recorded_dump(SHIMMER3R_SESSION))
    );
    let calibrations = CalibrationDump::of(p.model()).bytes();
    device.calibration[..2].copy_from_slice(&[0xFF, 0xFF]);

    let out = p.update_calibration_dump(t0 + 10);
    let all = run(&mut p, &mut device, out, t0 + 10);
    assert_eq!(
        all.of(GET_CALIB_DUMP_COMMAND).len(),
        1,
        "its first page alone"
    );
    let (complete, message) = result(&all.events);
    assert!(complete, "{}", message);
    assert_eq!(p.state(), State::Ready);
    let end = all.writes.last().unwrap().0 + 100;
    assert_eq!(p.calibration_dump_query(end), None);
    assert_eq!(CalibrationDump::of(p.model()).bytes(), calibrations);
}

/// After `write_calibration_dump`, the dump held is the device's read-back, not the bytes
/// written: none from the write's start until the read-back has read it, then what the device
/// holds, here a byte other than written, which the result counts. Traced: the dump asked before
/// the handshake (none), after it, and after the write.
#[test]
fn after_a_dump_write_the_dump_held_is_the_device_s_read_back() {
    let mut p = Traced::new("calibration_dump_written");
    assert_eq!(p.calibration_dump_query(START_MS - 100), None);
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut device = Device::after(&p, SHIMMER3R_SESSION);
    assert_eq!(
        p.calibration_dump_query(t0 + 5),
        Some(recorded_dump(SHIMMER3R_SESSION))
    );
    let mut dump = CalibrationDump::of(p.model());
    dump.set(
        SENSOR_LSM6DSV_GYRO,
        1,
        [3.0, -2.0, 1.0],
        [114.0, 115.0, 113.0],
        GYRO_ALIGNMENT,
    )
    .unwrap();
    let written = dump.bytes();
    // A byte of the first record's time stamp, which the device holds otherwise.
    let at = 20;
    device.stores.push((at, written[at] ^ 0x01));

    let out = p.write_calibration_dump(&written, t0 + 10);
    assert_eq!(p.state(), State::Configuring);
    assert_eq!(
        p.calibration_dump(),
        None,
        "until the read-back has read it"
    );
    let all = run(&mut p, &mut device, out, t0 + 10);
    assert_eq!(
        result(&all.events),
        (
            true,
            "calibration dump: 4 chunk(s) written and read back; the device holds 1 byte(s) \
             other than written"
                .to_string()
        )
    );
    let end = all.writes.last().unwrap().0 + 100;
    let held = p.calibration_dump_query(end).expect("read back");
    assert_eq!(held, device.calibration[..written.len()]);
    assert_eq!(held.len(), written.len());
    assert_eq!(held[at], written[at] ^ 0x01);
    assert_eq!(held[..at], written[..at]);
    assert_eq!(held[at + 1..], written[at + 1..]);
}

/// The inquiry held is the last one read: after a write, the one its read-back asks for, here
/// with the divider UPD_CALIB_DUMP changed in the device's configuration.
#[test]
fn the_inquiry_held_is_the_one_read_after_a_write() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let before = p.inquiry_response().expect("the handshake's").to_vec();
    device.applies.push((0, device.config[0] ^ 0x01));
    let out = p.update_calibration_dump(t0 + 10);
    let all = run(&mut p, &mut device, out, t0 + 10);
    assert_eq!(all.of(INQUIRY_COMMAND).len(), 1);

    let reply = device.answer(&[INQUIRY_COMMAND]);
    let after = p.inquiry_response().expect("the read-back's");
    assert_eq!(
        after,
        &reply[2..reply.len() - 1],
        "after its opcode, without its checksum"
    );
    assert_eq!(after[0], before[0] ^ 0x01, "the new divider");
    assert_eq!(after[1..], before[1..]);
    assert_eq!(p.inquiry_channel_ids(), Some(&before[11..]));
}

// --- The traces a binding replays ---------------------------------------------------------------

const GYRO_ALIGNMENT: [[f64; 3]; 3] = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];

/// One calibration written with `write_calibration`: the device's dump as its handshake read it,
/// with the gyro's at ±250 dps set, written whole, read back and taken in.
#[test]
fn one_calibration_written_is_the_device_s_dump_with_it_set() {
    let mut p = Traced::new("calibration_written");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut device = Device::after(&p, SHIMMER3R_SESSION);
    // Whole numbers, as the dump's record holds them.
    let (offset, sensitivity) = ([3.0, -2.0, 1.0], [114.0, 115.0, 113.0]);
    let mut expected = CalibrationDump::of(p.model());
    expected
        .set(SENSOR_LSM6DSV_GYRO, 1, offset, sensitivity, GYRO_ALIGNMENT)
        .unwrap();
    let expected = expected.bytes();

    let out = p.write_calibration(
        SENSOR_LSM6DSV_GYRO,
        1,
        offset,
        sensitivity,
        GYRO_ALIGNMENT,
        t0 + 10,
    );
    let run = run(&mut p, &mut device, out, t0 + 10);

    let (complete, message) = result(&run.events);
    assert!(complete, "{}", message);
    assert_eq!(device.calibration[..expected.len()], expected[..]);
    let gyro = p.model().calibration(SENSOR_LSM6DSV_GYRO, 1).unwrap();
    assert_eq!(
        gyro.current_offset,
        Some(offset),
        "taken in from the dump read back"
    );
    assert_eq!(p.state(), State::Ready);
}

/// A calibration with a value that is not a number: refused at once, with a result that is not
/// complete, and nothing written.
#[test]
fn a_calibration_that_is_not_a_number_writes_nothing() {
    let mut p = Traced::new("calibration_not_a_number");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let out = p.write_calibration(
        SENSOR_LSM6DSV_GYRO,
        1,
        [f64::NAN, 0.0, 0.0],
        [114.0, 114.0, 114.0],
        GYRO_ALIGNMENT,
        t0 + 10,
    );
    assert!(out.writes.is_empty());
    let (complete, message) = result(&out.events);
    assert!(!complete);
    assert!(message.ends_with("; nothing written"), "{}", message);
    assert_eq!(p.state(), State::Ready);
}

/// The device's clock read (one REAL_TIME_CLOCK event) and set, as a binding replays them.
#[test]
fn the_device_s_clock_read_and_set() {
    let mut p = Traced::new("clock_read_and_set");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut device = Device::after(&p, SHIMMER3R_SESSION);
    let ms = 1790942400000;
    device.clock = ms as u64 * 32768 / 1000;

    let out = p.read_real_time_clock(t0 + 10);
    let events = p.receive(&device.answer(&out.writes[0]), t0 + 30).events;
    assert_eq!(events, vec![Event::RealTimeClock(ms)]);

    let out = p.set_real_time_clock(t0 + 100);
    assert!(p
        .receive(&device.answer(&out.writes[0]), t0 + 120)
        .is_empty());
    assert_eq!(device.clock, u64::from_le_bytes(rtc_bytes(t0 + 100)));
    assert_eq!(p.state(), State::Ready);
}

// --- The clock set to a given time, the inquiry and the dump read again (C ABI 27) -------------

/// The one command result among the events: its opcode, whether it is complete, and its text.
fn command_result(events: &[Event]) -> (u8, bool, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::CommandResult {
                command,
                complete,
                text,
            } => Some((*command, *complete, text.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

/// SET_RWC with the time the host gave, in the device's ticks as the Java driver's
/// writeRealWorldClock(long) converts it (UtilShimmer.convertMilliSecondsToShimmerRtcDataBytesLSB,
/// `(long) (ms * 32.768)`, least significant byte first): not the wall clock, whenever it goes.
/// Acknowledged, nothing more; the clock read back is the time set. Traced.
#[test]
fn the_device_s_clock_is_set_to_a_given_time() {
    let (mut p, t0, mut device) = ready_traced(SHIMMER3R_SESSION, "clock_set_to_a_given_time");
    // 2026-01-01 00:00:00.123 UTC, far from the wall clock.
    let at = 1767225600123_u64;
    let ticks = (at as f64 * 32.768) as i64 as u64;
    assert_eq!(ticks, 57_908_448_464_830);

    let out = p.set_real_time_clock_at(at, t0 + 10);
    assert_eq!(
        out.writes,
        vec![[&[SET_RWC_COMMAND][..], &ticks.to_le_bytes()].concat()]
    );
    assert!(out.events.is_empty(), "READY throughout: {:?}", out.events);
    let out = p.receive(&device.answer(&out.writes[0]), t0 + 30);
    assert!(out.is_empty(), "{:?}", out);
    assert_eq!(device.clock, ticks);

    // Behind a read still on its way, it goes as it was asked for.
    let read = p.read_real_time_clock(t0 + 100);
    assert!(p.set_real_time_clock_at(at, t0 + 110).writes.is_empty());
    let out = p.receive(&device.answer(&read.writes[0]), t0 + 120);
    assert_eq!(
        out.writes,
        vec![[&[SET_RWC_COMMAND][..], &ticks.to_le_bytes()].concat()]
    );
    // Read back 1 ms early: each way truncates, ms to ticks as writeRealWorldClock does and ticks
    // to ms as the driver's RWC_RESPONSE does.
    assert_eq!(p.real_time_clock(), Some(1767225600122));
    p.receive(&device.answer(&out.writes[0]), t0 + 140);
    assert_eq!(p.state(), State::Ready);
}

/// Unanswered, it fails the protocol, as set_real_time_clock does.
#[test]
fn the_clock_set_to_a_given_time_unanswered_fails_the_protocol() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    device.silent.push(SET_RWC_COMMAND);
    let out = p.set_real_time_clock_at(1767225600000, t0 + 10);
    assert!(device.answer(&out.writes[0]).is_empty());
    let out = p.tick(t0 + 10 + DEFAULT_TIMEOUT_MS);
    assert_eq!(errors(&out.events), ["no ACK to SET_RWC within 2000 ms"]);
    assert_eq!(p.state(), State::Failed);
}

/// INQUIRY alone, from READY: CONFIGURING while it is asked, then READY, the channels again
/// (INITIALISED) and one COMMAND_RESULT. A reply like the one held says so; one with another
/// divider is taken in, the sampling rate with it, and says the channels are as it gives them.
/// Traced, with the inquiry held asked after each.
#[test]
fn the_inquiry_is_asked_again_on_its_own() {
    let (mut p, t0, mut device) = ready_traced(SHIMMER3R_SESSION, "inquiry_asked_again");
    let before = p.inquiry_query(t0 + 5).expect("the handshake's").0;
    let rate = p.sampling_rate();

    let out = p.inquire(t0 + 10);
    assert_eq!(out.writes, [vec![INQUIRY_COMMAND]]);
    assert_eq!(out.events, [Event::StateChanged(State::Configuring)]);
    let all = run(&mut p, &mut device, out, t0 + 10);
    assert_eq!(all.writes.len(), 1, "INQUIRY alone");
    match &all.events[..] {
        [Event::StateChanged(State::Configuring), Event::StateChanged(State::Ready), Event::Initialised(summary), Event::CommandResult {
            command,
            complete,
            text,
        }] => {
            assert!(summary.contains("51.2 Hz"), "{}", summary);
            assert_eq!(*command, INQUIRY_COMMAND);
            assert!(complete);
            assert_eq!(text, "inquiry: answered; the same reply as the one held before");
        }
        other => panic!("{:?}", other),
    }
    let end = all.writes.last().unwrap().0 + 100;
    assert_eq!(p.inquiry_query(end).expect("held").0, before);

    // The device's divider changed by another host: half the ticks, twice the rate.
    let divider = u16::from_le_bytes([device.config[0], device.config[1]]) / 2;
    device.config[..2].copy_from_slice(&divider.to_le_bytes());
    let out = p.inquire(end + 10);
    let all = run(&mut p, &mut device, out, end + 10);
    assert_eq!(
        command_result(&all.events),
        (
            INQUIRY_COMMAND,
            true,
            "inquiry: answered; the channels are as this reply gives them".to_string()
        )
    );
    assert_eq!(p.sampling_rate(), rate * 2.0);
    let end = all.writes.last().unwrap().0 + 100;
    let after = p.inquiry_query(end).expect("held").0;
    assert_eq!(after[..2], divider.to_le_bytes());
    assert_eq!(after[2..], before[2..]);
}

/// Unanswered, the inquiry fails the protocol, its result first, not complete.
#[test]
fn the_inquiry_unanswered_fails_the_protocol_after_its_result() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    device.silent.push(INQUIRY_COMMAND);
    p.inquire(t0 + 10);
    let out = p.tick(t0 + 10 + DEFAULT_TIMEOUT_MS);
    let why = "no ACK to INQUIRY within 2000 ms";
    assert_eq!(
        out.events,
        [
            Event::CommandResult {
                command: INQUIRY_COMMAND,
                complete: false,
                text: format!("inquiry: not finished; {}", why),
            },
            Event::Error(why.into()),
            Event::StateChanged(State::Failed),
        ]
    );
}

/// The dump read again, from READY: GET_CALIB_DUMP's pages alone, from address 0 for as long as
/// its first two bytes say, CONFIGURING meanwhile with no dump held, then READY and one
/// COMMAND_RESULT; the dump held is the device's, and the calibrations in use are taken from it,
/// here a gyro calibration another host wrote. Traced, with the dump asked before and after.
#[test]
fn the_calibration_dump_is_read_again_on_its_own() {
    let (mut p, t0, mut device) =
        ready_traced(SHIMMER3R_SESSION, "calibration_dump_read_again");
    assert_eq!(
        p.calibration_dump_query(t0 + 5),
        Some(recorded_dump(SHIMMER3R_SESSION))
    );
    let mut dump = CalibrationDump::of(p.model());
    let (offset, sensitivity) = ([3.0, -2.0, 1.0], [114.0, 115.0, 113.0]);
    dump.set(SENSOR_LSM6DSV_GYRO, 1, offset, sensitivity, GYRO_ALIGNMENT)
        .unwrap();
    let theirs = dump.bytes();
    device.calibration[..theirs.len()].copy_from_slice(&theirs);
    assert_ne!(
        p.model().calibration(SENSOR_LSM6DSV_GYRO, 1).unwrap().current_offset,
        Some(offset)
    );

    let out = p.read_calibration_dump(t0 + 10);
    assert_eq!(p.state(), State::Configuring);
    assert_eq!(p.calibration_dump(), None, "until the read is whole");
    let all = run(&mut p, &mut device, out, t0 + 10);
    let pages = all.of(GET_CALIB_DUMP_COMMAND);
    assert_eq!(pages.len(), all.writes.len(), "the dump's pages alone");
    let n = theirs.len();
    let expected: Vec<(usize, usize)> = (0..n)
        .step_by(128)
        .map(|at| ((n - at).min(128), at))
        .collect();
    assert_eq!(headers(&pages), expected);
    assert_eq!(
        command_result(&all.events),
        (
            GET_CALIB_DUMP_COMMAND,
            true,
            format!(
                "calibration dump read: read; {} byte(s), its two length bytes included, taken \
                 in as the handshake takes it",
                n
            )
        )
    );
    assert!(!all
        .events
        .iter()
        .any(|e| matches!(e, Event::Initialised(_))));
    assert_eq!(p.state(), State::Ready);
    let end = all.writes.last().unwrap().0 + 100;
    assert_eq!(p.calibration_dump_query(end), Some(theirs));
    assert_eq!(
        p.model().calibration(SENSOR_LSM6DSV_GYRO, 1).unwrap().current_offset,
        Some(offset),
        "taken in"
    );
}

/// A dump whose length reads 0xFFFF, an erased calibration memory's: its first page alone, no
/// dump held, the calibrations in use as they were, and the result not complete, saying why.
/// Traced.
#[test]
fn a_dump_read_again_whose_length_reads_erased_is_not_complete() {
    let (mut p, t0, mut device) =
        ready_traced(SHIMMER3R_SESSION, "calibration_dump_read_again_erased");
    let calibrations = CalibrationDump::of(p.model()).bytes();
    device.calibration[..2].copy_from_slice(&[0xFF, 0xFF]);

    let out = p.read_calibration_dump(t0 + 10);
    let all = run(&mut p, &mut device, out, t0 + 10);
    assert_eq!(all.of(GET_CALIB_DUMP_COMMAND).len(), 1, "its first page alone");
    assert_eq!(
        command_result(&all.events),
        (
            GET_CALIB_DUMP_COMMAND,
            false,
            "calibration dump read: answered, but its length reads 65535 byte(s), more than a \
             calibration dump holds (an erased calibration memory reads 65535); none is held, and \
             the calibrations in use are as they were"
                .to_string()
        )
    );
    let end = all.writes.last().unwrap().0 + 100;
    assert_eq!(p.calibration_dump_query(end), None);
    assert_eq!(CalibrationDump::of(p.model()).bytes(), calibrations);
    assert_eq!(p.state(), State::Ready);
}

/// A dump read lost with the link ends with its result, not complete, before the LINK_LOST.
#[test]
fn a_dump_read_again_cut_by_a_lost_link_ends_unfinished() {
    let (mut p, t0, _) = ready(SHIMMER3R_SESSION);
    p.read_calibration_dump(t0 + 10);
    let out = p.link_lost("gone", t0 + 20);
    assert_eq!(
        out.events,
        [
            Event::CommandResult {
                command: GET_CALIB_DUMP_COMMAND,
                complete: false,
                text: "calibration dump read: not finished; the link was lost".into(),
            },
            Event::LinkLost("gone".into()),
            Event::StateChanged(State::Disconnected),
        ]
    );
}

/// A Shimmer3 before LogAndStream v0.6.7 has no calibration dump: not sent, its result at once,
/// not complete, and the link READY throughout. From v0.6.7 it is read.
#[test]
fn a_dump_read_again_is_not_sent_to_a_release_without_one() {
    use common::older_shimmer3::{handshake_older, OlderShimmer3};
    for (release, has) in [((0, 6, 5), false), ((0, 6, 7), true)] {
        let mut dev = OlderShimmer3::new(release);
        let mut p = Traced::untraced();
        let t = handshake_older(&mut p, &mut dev, START_MS);
        let out = p.read_calibration_dump(t + 10);
        if has {
            assert_eq!(out.writes.len(), 1, "{:?}", release);
            assert_eq!(out.writes[0][0], GET_CALIB_DUMP_COMMAND);
            continue;
        }
        assert!(out.writes.is_empty(), "{:?}", release);
        let (command, complete, text) = command_result(&out.events);
        assert_eq!(command, GET_CALIB_DUMP_COMMAND);
        assert!(!complete);
        assert!(
            text.starts_with("calibration dump read: not sent; "),
            "{}",
            text
        );
        assert_eq!(out.events.len(), 1, "{:?}", out.events);
        assert_eq!(p.state(), State::Ready);
    }
}

/// Each new call outside READY fails the protocol and sends nothing.
#[allow(clippy::type_complexity)]
#[test]
fn the_new_calls_outside_ready_fail_and_send_nothing() {
    let calls: [(&str, fn(&mut Traced) -> Output); 3] = [
        ("set_real_time_clock_at", |p| {
            p.set_real_time_clock_at(START_MS, START_MS)
        }),
        ("inquire", |p| p.inquire(START_MS)),
        ("read_calibration_dump", |p| p.read_calibration_dump(START_MS)),
    ];
    for (name, call) in calls {
        let mut p = Traced::untraced();
        let out = call(&mut p);
        assert!(out.writes.is_empty(), "{}", name);
        assert_eq!(
            errors(&out.events),
            [format!("{}() called in state Disconnected", name)]
        );
    }
}

// --- The configuration read again (C ABI 34) ----------------------------------------------------

/// The configuration read again replaces the held one with what the device holds now, and
/// nothing else: the configuration's chunks and the inquiry go out (no dump read, nothing
/// written), one `CommandResult` says how many bytes differ, and the protocol is READY. Traced.
#[test]
fn the_configuration_read_again_replaces_the_held_one() {
    let (mut p, t0, mut device) = ready_traced(SHIMMER3R_SESSION, "configuration_read_again");
    let held = p.model().config.clone();
    let at = 40;
    device.config[at] ^= 0x5A;
    let out = p.read_configuration(t0 + 10);
    assert_eq!(out.events, vec![Event::StateChanged(State::Configuring)]);
    assert_eq!(out.writes[0][..], [GET_INFOMEM_COMMAND, 0x80, 0x00, 0x00]);
    let all = run(&mut p, &mut device, out, t0 + 10);

    assert_eq!(all.of(GET_INFOMEM_COMMAND).len(), 3);
    assert_eq!(all.of(INQUIRY_COMMAND).len(), 1);
    assert!(all.of(GET_CALIB_DUMP_COMMAND).is_empty());
    assert!(all.of(SET_CALIB_DUMP_COMMAND).is_empty());
    assert!(all.of(UPD_CALIB_DUMP_COMMAND).is_empty());
    assert_eq!(
        command_result(&all.events),
        (
            GET_INFOMEM_COMMAND,
            true,
            format!(
                "configuration read: {} byte(s) read; 1 differ from what was held",
                held.len()
            )
        )
    );
    assert!(all.events.iter().any(|e| matches!(e, Event::Initialised(_))));
    assert!(errors(&all.events).is_empty(), "{:?}", all.events);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config[at], held[at] ^ 0x5A);
    assert_eq!(p.model().config, device.config);
}

#[test]
fn the_configuration_read_again_with_nothing_changed_says_so() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let out = p.read_configuration(t0 + 10);
    let all = run(&mut p, &mut device, out, t0 + 10);
    let (_, complete, text) = command_result(&all.events);
    assert!(complete);
    assert!(text.ends_with("as held"), "{}", text);
}

/// The read fails the protocol outside READY, sending nothing, as a write does.
#[test]
fn the_configuration_read_outside_ready_fails_and_sends_nothing() {
    let mut p = Traced::untraced();
    let out = p.read_configuration(START_MS);
    assert!(out.writes.is_empty());
    assert_eq!(errors(&out.events), ["read_configuration() called in state Disconnected"]);

    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let out = p.start_streaming(t0 + 10);
    let ack = device.answer(&out.writes[0]);
    p.receive(&ack, t0 + 30);
    assert_eq!(p.state(), State::Streaming);
    let out = p.read_configuration(t0 + 40);
    assert!(out.writes.is_empty());
    assert_eq!(errors(&out.events), ["read_configuration() called in state Streaming"]);
}

/// Unanswered, the protocol fails and the result is not complete.
#[test]
fn a_configuration_read_unanswered_fails_the_protocol() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    device.silent.push(GET_INFOMEM_COMMAND);
    p.read_configuration(t0 + 10);
    let deadline = p.next_deadline().unwrap();
    let events = p.tick(deadline).events;
    assert_eq!(p.state(), State::Failed);
    let (_, complete, _) = command_result(&events);
    assert!(!complete);
}

/// Refused (NACK) on GET_INFOMEM: not complete, and the held configuration is untouched.
#[test]
fn a_configuration_read_refused_is_not_complete() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let held = p.model().config.clone();
    device.config[40] ^= 0x5A;
    let out = p.read_configuration(t0 + 10);
    assert_eq!(out.writes[0][0], GET_INFOMEM_COMMAND);
    // NACK the first GET_INFOMEM chunk (0xFE) with CRC; remaining GET_INFOMEM chunks are dropped
    // and INQUIRY proceeds.
    let mut nack = vec![0xFE];
    let c = crc(&nack);
    nack.extend_from_slice(&c[..usize::from(p.model().crc_mode)]);
    let next = p.receive(&nack, t0 + 20);
    let mut events = next.events;
    let mut t = t0 + 30;
    let mut writes = next.writes;
    while let Some(w) = writes.first().cloned() {
        let reply = device.answer(&w);
        let step = p.receive(&reply, t);
        events.extend(step.events);
        writes = step.writes;
        t += 10;
    }
    let (cmd, complete, msg) = command_result(&events);
    assert_eq!(cmd, GET_INFOMEM_COMMAND);
    assert!(!complete, "{}", msg);
    assert!(msg.contains("refused"), "{}", msg);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config, held);
}

/// A stray 0xFE before the reply to a configuration memory read by address is no refusal: the read
/// is answered, and its bytes are the device's. Only `read_configuration` takes a NACK on
/// GET_INFOMEM, the refusal it can meet (ShimBt_processCmd with SD sync on).
#[test]
fn a_stray_byte_before_a_configuration_memory_read_s_reply_is_no_refusal() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    device.stray.push(GET_INFOMEM_COMMAND);
    let out = p.read_configuration_memory(0, 16, t0 + 10);
    assert_eq!(out.writes[0][0], GET_INFOMEM_COMMAND);
    let all = run(&mut p, &mut device, out, t0 + 10);
    let (cmd, complete, msg) = command_result(&all.events);
    assert_eq!(cmd, GET_INFOMEM_COMMAND);
    assert!(complete, "{}", msg);
    assert_eq!(p.memory_read().map(|m| m.bytes.clone()), Some(device.config[..16].to_vec()));
}

/// A stray 0xFE before the reply to a write's read-back of the configuration is no refusal: the
/// write completes, and the configuration is read back whole.
#[test]
fn a_stray_byte_before_a_write_s_configuration_read_back_is_no_refusal() {
    let (mut p, t0, mut device) = ready(SHIMMER3R_SESSION);
    let bytes = CalibrationDump::of(p.model()).bytes();
    device.stray.push(GET_INFOMEM_COMMAND);
    let out = p.write_calibration_dump(&bytes, t0 + 10);
    let all = run(&mut p, &mut device, out, t0 + 10);
    let (complete, message) = result(&all.events);
    assert!(complete, "{}", message);
    assert!(!all.of(GET_INFOMEM_COMMAND).is_empty());
    assert_eq!(p.model().config, device.config);
}
