//! SD logging started and stopped (DEV-1339): START_LOGGING_ONLY and STOP_LOGGING_ONLY from READY,
//! the clock set before a start, each call's one LOGGING_RESULT, the link kept when the device
//! does not answer, and the configuration, ExG and calibration writes the device refuses while it
//! logs. And a device found logging when the host connects keeps its clock.
//!
//! The reference is the Java driver: ShimmerBluetooth.startSDLogging and stopSDLogging, what it
//! takes the device's logging state to be after their ACKs (processAckFromSetCommand), after no
//! reply (checkForAckOrRespTask) and after a status (parseStatusByte), and whether the handshake's
//! status sets the clock (processInstreamResponse).
//! tests/data/java_sd_logging.txt holds its output (tools/java-reference/SdLoggingReference.java).
//!
//! The device is scripted after the recorded units, with checksums on (one byte) as their
//! handshakes leave them: it acknowledges the logging commands and SET_RWC, logs once told to
//! (and its status says so), refuses SET_INFOMEM, SET_EXG_REGS and SET_CALIB_DUMP while it logs
//! (ShimBt_isCmdBlockedWhileSensing), answers GET_INFOMEM, GET_CALIB_DUMP and the inquiry from what
//! it holds, and anything else as recorded.

use crate::common;

use std::collections::HashSet;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::common::time::rtc_bytes;
use shimmer_host_core::logandstream::calibration::CalibrationDump;
use shimmer_host_core::logandstream::model::SHIMMER_3R;
use shimmer_host_core::logandstream::protocol::{
    Event, Output, DEFAULT_TIMEOUT_MS, GET_CALIB_DUMP_COMMAND, GET_INFOMEM_COMMAND,
    GET_STATUS_COMMAND, INQUIRY_COMMAND, SET_CALIB_DUMP_COMMAND, SET_EXG_REGS_COMMAND,
    SET_INFOMEM_COMMAND, SET_RWC_COMMAND, START_LOGGING_ONLY_COMMAND, START_SDBT_COMMAND,
    START_STREAMING_COMMAND, STATUS_READ_PERIOD_MS, STOP_LOGGING_ONLY_COMMAND,
};

const START_MS: u64 = 1790960000000;
/// Status byte 0 of an idle unit: an SD card in, the clock set.
const IDLE: u8 = 0x24;
/// Logging and sensing besides.
const LOGGING: u8 = 0x2E;

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

/// A recorded unit after its handshake.
struct Device {
    hardware: u8,
    config: Vec<u8>,
    calibration: Vec<u8>,
    recorded: SessionResponder,
    /// The inquiry reply's tail: channel count, buffer size, the channels.
    channels: Vec<u8>,
    logging: bool,
    /// Commands it does not answer.
    silent: HashSet<u8>,
    /// Refuses a log's start (NACK), as firmware that cannot log then and says so.
    refuse_log_start: bool,
}

impl Device {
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
        let settings = if hardware == SHIMMER_3R { 11 } else { 8 };
        let mut calibration = CalibrationDump::of(p.model()).bytes();
        calibration.resize(4096, 0);
        Device {
            hardware,
            config: p.model().config.clone(),
            calibration,
            recorded: SessionResponder::new(entries),
            channels: inquiry[settings..inquiry.len() - 1].to_vec(),
            logging: false,
            silent: HashSet::new(),
            refuse_log_start: false,
        }
    }

    /// `[ACK][0x8A][0x71][status]`: one status byte on a Shimmer3, two on this Shimmer3R.
    fn status(&self) -> Vec<u8> {
        let mut f = vec![0xFF, 0x8A, 0x71, if self.logging { LOGGING } else { IDLE }];
        if self.hardware == SHIMMER_3R {
            f.push(0x00);
        }
        framed(f)
    }

    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        if self.silent.contains(&w[0]) {
            return Vec::new();
        }
        let length = || w[1] as usize;
        let at = || w[2] as usize | (w[3] as usize) << 8;
        match w[0] {
            SET_INFOMEM_COMMAND | SET_EXG_REGS_COMMAND | SET_CALIB_DUMP_COMMAND if self.logging => {
                framed(vec![0xFE])
            }
            SET_INFOMEM_COMMAND => {
                self.config[at()..at() + length()].copy_from_slice(&w[4..4 + length()]);
                framed(vec![0xFF])
            }
            SET_EXG_REGS_COMMAND => {
                let chip = 10 + 10 * w[1] as usize;
                self.config[chip..chip + 10].copy_from_slice(&w[4..14]);
                framed(vec![0xFF])
            }
            SET_CALIB_DUMP_COMMAND => {
                self.calibration[at()..at() + length()].copy_from_slice(&w[4..4 + length()]);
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
                if self.hardware == SHIMMER_3R {
                    f.extend_from_slice(&c[130..133]);
                }
                f.extend_from_slice(&self.channels);
                framed(f)
            }
            START_LOGGING_ONLY_COMMAND | START_SDBT_COMMAND if self.refuse_log_start => {
                framed(vec![0xFE])
            }
            START_LOGGING_ONLY_COMMAND => {
                self.logging = true;
                framed(vec![0xFF])
            }
            STOP_LOGGING_ONLY_COMMAND => {
                self.logging = false;
                framed(vec![0xFF])
            }
            SET_RWC_COMMAND | START_STREAMING_COMMAND => framed(vec![0xFF]),
            GET_STATUS_COMMAND => self.status(),
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().flat_map(|e| e.data).collect(),
                None => panic!("nothing recorded for {}", hex(w)),
            },
        }
    }
}

/// Every write, and the events of every call, and when the run ended.
struct Run {
    writes: Vec<Vec<u8>>,
    events: Vec<Event>,
    end: u64,
}

/// Runs the protocol against the device from `out` until `done` holds for an event and nothing is
/// left to answer: each write answered 20 ms after it, each deadline ticked.
fn run(
    p: &mut Traced,
    device: &mut Device,
    out: Output,
    start: u64,
    done: impl Fn(&Event) -> bool,
) -> Run {
    let mut all = Run {
        writes: out.writes.clone(),
        events: out.events,
        end: start,
    };
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !all.events.iter().any(&done) {
        assert!(
            t < start + 10_000,
            "the call did not finish: {:?}",
            all.events
        );
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let reply = device.answer(&w);
                if reply.is_empty() {
                    continue;
                }
                p.receive(&reply, t)
            }
            _ => {
                t = deadline.expect("a deadline while the call is unfinished");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    }
    all.end = t;
    all
}

fn is_logging_result(e: &Event) -> bool {
    matches!(e, Event::LoggingResult { .. })
}

fn is_configuration_result(e: &Event) -> bool {
    matches!(e, Event::ConfigurationResult { .. })
}

fn is_status(e: &Event) -> bool {
    matches!(e, Event::Status(_))
}

/// The one logging result: start, complete and the message.
fn logging_result(events: &[Event]) -> (bool, bool, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::LoggingResult {
                start,
                complete,
                message,
            } => Some((*start, *complete, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

fn configuration_result(events: &[Event]) -> (bool, String) {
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

fn opcodes(writes: &[Vec<u8>]) -> Vec<u8> {
    writes.iter().map(|w| w[0]).collect()
}

/// The recorded unit, READY: the protocol (traced as `name`, or not if empty), the time, and the
/// device.
fn ready(name: &str, session: &str) -> (Traced, u64, Device) {
    let mut p = Traced::new(name);
    let t = handshake(&mut p, session, START_MS);
    let device = Device::after(&p, session);
    (p, t, device)
}

/// The device's status read, so that the core knows whether it logs; the time after.
fn read_status(p: &mut Traced, device: &mut Device, t: u64) -> u64 {
    let out = p.read_status(t);
    run(p, device, out, t, is_status).end
}

// --- Against the Java driver ---------------------------------------------------------------------

fn session_of(device: &str) -> &'static str {
    match device {
        "shimmer3_v1.01.003" => SHIMMER3_SESSION,
        "shimmer3r_v1.01.016" => SHIMMER3R_SESSION,
        other => panic!("no recording of {}", other),
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The core's writes, as the driver queues them: SET_RWC with its clock, which the driver fills in
/// when it sends it (zero in its queue), and every other command as it is.
fn as_queued(writes: &[Vec<u8>]) -> Vec<Vec<u8>> {
    writes
        .iter()
        .map(|w| match w[0] {
            SET_RWC_COMMAND => {
                let mut q = w.clone();
                q[1..].fill(0);
                q
            }
            _ => w.clone(),
        })
        .collect()
}

/// The recorded unit READY, with the core taking it to be logging or not as the line says: told
/// so by its status.
fn ready_logging(device: &str, logging: &str) -> (Traced, u64, Device) {
    let session = session_of(device);
    let (mut p, t, mut d) = ready("", session);
    assert!(
        p.model()
            .firmware_version_text()
            .ends_with(&device[device.len() - 8..]),
        "{} is {}",
        device,
        p.model().firmware_version_text()
    );
    d.logging = logging == "1";
    let t = read_status(&mut p, &mut d, t + 10);
    assert_eq!(p.sd_logging(), d.logging);
    (p, t, d)
}

fn call(p: &mut Traced, call: &str, t: u64) -> Output {
    match call {
        "start" => p.start_logging(t),
        "stop" => p.stop_logging(t),
        other => panic!("no call {}", other),
    }
}

/// Every case the Java driver's output holds: what each call sends, what the core takes the
/// device's logging state to be after each ACK, after no reply and after a status, the link kept
/// when no reply comes, and the clock set in the handshake only if its status says the device is
/// not logging.
#[test]
fn the_logging_calls_do_what_the_java_driver_does() {
    let reference = repo_text("tests/data/java_sd_logging.txt");
    let mut cases = 0;
    for line in reference.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split(' ').collect();
        match f[0] {
            "QUEUE" => {
                let (mut p, t, mut d) = ready_logging(f[1], f[3]);
                let out = call(&mut p, f[2], t + 10);
                // The first command goes at once, and each next one once the last is answered.
                assert_eq!(out.writes.len(), 1, "{}", line);
                let sent = out.writes[0].clone();
                let r = run(&mut p, &mut d, out, t + 10, is_logging_result);
                let expected: Vec<Vec<u8>> = f[4..].iter().map(|i| unhex(i)).collect();
                assert_eq!(as_queued(&r.writes), expected, "{}", line);
                if sent[0] == SET_RWC_COMMAND {
                    assert_eq!(sent[1..], rtc_bytes(t + 10), "stamped when sent: {}", line);
                }
            }
            "ACK" => {
                let (mut p, t, mut d) = ready_logging(f[1], f[3]);
                let out = call(&mut p, f[2], t + 10);
                let r = run(&mut p, &mut d, out, t + 10, is_logging_result);
                let (start, complete, message) = logging_result(&r.events);
                assert_eq!(start, f[2] == "start", "{}", line);
                assert!(complete, "{}: {}", line, message);
                assert_eq!(p.sd_logging(), f[4] == "1", "{}", line);
                assert_eq!(p.state(), State::Ready, "{}", line);
            }
            "TIMEOUT" => {
                let (mut p, t, mut d) = ready_logging(f[1], f[3]);
                d.silent = [START_LOGGING_ONLY_COMMAND, STOP_LOGGING_ONLY_COMMAND].into();
                let out = call(&mut p, f[2], t + 10);
                let r = run(&mut p, &mut d, out, t + 10, is_logging_result);
                let (_, complete, message) = logging_result(&r.events);
                assert!(!complete, "{}: {}", line, message);
                assert_eq!(p.sd_logging(), f[4] == "1", "{}", line);
                assert_eq!(f[5], "0", "the driver keeps the link: {}", line);
                assert!(errors(&r.events).is_empty(), "{}: {:?}", line, r.events);
                assert_eq!(p.state(), State::Ready, "{}", line);
                assert_eq!(f[6], "0", "{}", line);
                let last = r.writes.last().unwrap()[0];
                assert!(
                    matches!(last, START_LOGGING_ONLY_COMMAND | STOP_LOGGING_ONLY_COMMAND),
                    "nothing left to send after it: {}",
                    line
                );
            }
            "STATUS" => {
                let session = session_of(f[1]);
                let (mut p, t, mut d) = ready("", session);
                let mut push = vec![0xFF, 0x8A, 0x71, unhex(f[2])[0]];
                if d.hardware == SHIMMER_3R {
                    push.push(0x00);
                }
                let out = p.receive(&framed(push), t + 10);
                assert!(out.events.iter().any(is_status), "{}", line);
                assert_eq!(p.sd_logging(), f[3] == "1", "{}", line);
                d.logging = p.sd_logging();
                let out = p.start_logging(t + 20);
                let r = run(&mut p, &mut d, out, t + 20, is_logging_result);
                let expected: Vec<Vec<u8>> = f[4..].iter().map(|i| unhex(i)).collect();
                assert_eq!(as_queued(&r.writes), expected, "{}", line);
            }
            "CONNECT" => {
                let entries = with_handshake_status(session_of(f[1]), unhex(f[2])[0]);
                let mut p = Traced::untraced();
                handshake_with(&mut p, entries, START_MS);
                assert_eq!(p.sd_logging(), f[3] == "1", "{}", line);
                let clock: Vec<Vec<u8>> = p
                    .writes()
                    .into_iter()
                    .filter(|w| w[0] == SET_RWC_COMMAND)
                    .collect();
                let expected: Vec<Vec<u8>> = f[4..]
                    .iter()
                    .filter(|&&i| i != "-")
                    .map(|i| unhex(i))
                    .collect();
                assert_eq!(as_queued(&clock), expected, "{}", line);
            }
            other => panic!("unknown line {}", other),
        }
        cases += 1;
    }
    assert_eq!(cases, 54);
}

/// A recorded session, its reply to the handshake's GET_STATUS made `status` (and USB unplugged on
/// the Shimmer3R).
fn with_handshake_status(session: &str, status: u8) -> Vec<Entry> {
    let mut entries = load_session(session);
    let tx = entries
        .iter()
        .position(|e| e.tx && e.data == [GET_STATUS_COMMAND])
        .expect("the recorded handshake reads the status");
    let mut reply = vec![0xFF, 0x8A, 0x71, status];
    if session == SHIMMER3R_SESSION {
        reply.push(0x00);
    }
    entries[tx + 1].data = framed(reply);
    entries
}

// --- The traces ----------------------------------------------------------------------------------

/// A device logging when the host connects, as the handshake's status says: its clock is not set,
/// so that the log under way keeps its time, and the core takes it to be logging.
#[test]
fn a_device_logging_when_the_host_connects_keeps_its_clock() {
    let mut p = Traced::new("connected_while_logging");
    handshake_with(
        &mut p,
        with_handshake_status(SHIMMER3R_SESSION, LOGGING),
        START_MS,
    );

    assert!(!opcodes(&p.writes()).contains(&SET_RWC_COMMAND));
    assert!(p.sd_logging());
    assert_eq!(p.state(), State::Ready);
}

/// The handshake's status read unanswered: the handshake carries on without it, and the clock is
/// left as it is, since the core cannot tell whether the device logs. The Java driver sets the
/// clock only when the status comes.
#[test]
fn an_unanswered_status_in_the_handshake_leaves_the_clock_and_carries_on() {
    let mut entries = load_session(SHIMMER3R_SESSION);
    let tx = entries
        .iter()
        .position(|e| e.tx && e.data == [GET_STATUS_COMMAND])
        .unwrap();
    entries.remove(tx + 1);
    let mut p = Traced::new("connected_status_unanswered");
    handshake_with(&mut p, entries, START_MS);

    assert!(!opcodes(&p.writes()).contains(&SET_RWC_COMMAND));
    assert!(!p.sd_logging());
    assert_eq!(p.state(), State::Ready);
}

/// SET_RWC, then START_LOGGING_ONLY, each acknowledged; READY throughout; then the status the
/// host reads to see the device logging.
#[test]
fn starting_logging_sets_the_clock_then_starts_and_the_status_shows_it() {
    let (mut p, t, mut device) = ready("logging_started", SHIMMER3R_SESSION);

    let out = p.start_logging(t + 10);
    assert_eq!(out.writes.len(), 1);
    assert_eq!(out.writes[0][0], SET_RWC_COMMAND);
    assert_eq!(out.writes[0][1..], rtc_bytes(t + 10));
    assert!(out.events.is_empty(), "READY throughout: {:?}", out.events);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);

    assert_eq!(
        opcodes(&r.writes),
        [SET_RWC_COMMAND, START_LOGGING_ONLY_COMMAND]
    );
    let (start, complete, message) = logging_result(&r.events);
    assert!(start && complete);
    assert_eq!(
        message,
        "SD logging start: acknowledged; the device logs if it can (an SD card in and usable, not \
         docked or on USB), as its status shows"
    );
    assert_eq!(r.events.len(), 1, "{:?}", r.events);
    assert_eq!(p.state(), State::Ready);
    assert!(p.sd_logging());

    let out = p.read_status(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_status);
    match &r.events[..] {
        [Event::Status(s)] => assert!(s.sd_logging && s.sensing && !s.streaming),
        other => panic!("{:?}", other),
    }
}

/// A device already logging when the host connects (as its status says): STOP_LOGGING_ONLY,
/// acknowledged, and the status then says it has stopped.
#[test]
fn stopping_logging_sends_the_stop_and_the_status_shows_it() {
    let (mut p, t, mut device) = ready("logging_stopped", SHIMMER3R_SESSION);
    device.logging = true;
    let t = read_status(&mut p, &mut device, t + 10);
    assert!(p.sd_logging());

    let out = p.stop_logging(t + 10);
    assert_eq!(out.writes, [vec![STOP_LOGGING_ONLY_COMMAND]]);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);

    let (start, complete, message) = logging_result(&r.events);
    assert!(!start && complete);
    assert_eq!(message, "SD logging stop: acknowledged");
    assert_eq!(p.state(), State::Ready);
    assert!(!p.sd_logging());

    let out = p.read_status(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_status);
    match &r.events[..] {
        [Event::Status(s)] => assert!(!s.sd_logging && !s.sensing),
        other => panic!("{:?}", other),
    }
}

/// No ACK to START_LOGGING_ONLY: after the timeout the result is not complete, and the link is
/// kept READY with the device taken to be logging, as the Java driver's ACK timer does.
#[test]
fn a_start_left_unanswered_ends_not_complete_and_keeps_the_link() {
    let (mut p, t, mut device) = ready("logging_start_unanswered", SHIMMER3R_SESSION);
    device.silent.insert(START_LOGGING_ONLY_COMMAND);

    let out = p.start_logging(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);

    let (start, complete, message) = logging_result(&r.events);
    assert!(start && !complete);
    assert_eq!(
        message,
        "SD logging start: no ACK to START_LOGGING_ONLY within 2000 ms; carrying on, as the Java \
         driver does"
    );
    // SET_RWC's reply at +20, START_LOGGING_ONLY sent then and given up 2 s later.
    assert_eq!(r.end, t + 30 + DEFAULT_TIMEOUT_MS);
    assert!(errors(&r.events).is_empty());
    assert_eq!(p.state(), State::Ready);
    assert!(p.sd_logging());
}

/// A device that cannot log refuses START_LOGGING_ONLY (NACK), as firmware that says so does:
/// the result is not complete and says why, the device is not taken to be logging, and the link
/// stays READY with no wait for a timeout.
#[test]
fn a_start_the_device_refuses_ends_not_complete_at_once() {
    let (mut p, t, mut device) = ready("logging_start_refused", SHIMMER3R_SESSION);
    device.refuse_log_start = true;

    let out = p.start_logging(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);

    assert_eq!(
        opcodes(&r.writes),
        [SET_RWC_COMMAND, START_LOGGING_ONLY_COMMAND]
    );
    let (start, complete, message) = logging_result(&r.events);
    assert!(start && !complete);
    assert_eq!(
        message,
        "SD logging start: refused (NACK); the device logs only when undocked, off USB, with an \
         SD card in and usable, and with logging turned on in its configuration"
    );
    // SET_RWC answered at +20, the NACK at +40: no timeout waited out.
    assert_eq!(r.end, t + 50);
    assert!(errors(&r.events).is_empty(), "{:?}", r.events);
    assert_eq!(p.state(), State::Ready);
    assert!(!p.sd_logging());

    let out = p.read_status(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_status);
    match &r.events[..] {
        [Event::Status(s)] => assert!(!s.sd_logging && !s.sensing),
        other => panic!("{:?}", other),
    }
}

/// START_SDBT refused (NACK): nothing starts, not even the stream. STARTING goes back to READY,
/// one LOGGING_RESULT says why, and the link answers the next command.
#[test]
fn a_combined_start_the_device_refuses_goes_back_to_ready() {
    let (mut p, t, mut device) = ready("logging_sdbt_refused", SHIMMER3R_SESSION);
    device.refuse_log_start = true;

    let out = p.start_streaming_and_logging(t + 10);
    assert_eq!(out.writes, [vec![START_SDBT_COMMAND]]);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);

    let states: Vec<State> = r
        .events
        .iter()
        .filter_map(|e| match e {
            Event::StateChanged(s) => Some(*s),
            _ => None,
        })
        .collect();
    assert_eq!(states, [State::Starting, State::Ready]);
    let (start, complete, message) = logging_result(&r.events);
    assert!(start && !complete);
    assert!(
        message.ends_with("and started nothing, not even the stream"),
        "{}",
        message
    );
    assert!(errors(&r.events).is_empty(), "{:?}", r.events);
    assert_eq!(p.state(), State::Ready);
    assert!(!p.sd_logging());

    let out = p.read_status(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_status);
    match &r.events[..] {
        [Event::Status(s)] => assert!(!s.sd_logging && !s.streaming),
        other => panic!("{:?}", other),
    }
}

/// Logging started, then a configuration write: the device refuses its chunk (NACK), what it
/// holds is read back, and the result says why. Once logging stops, the same write goes through.
#[test]
fn a_configuration_write_is_refused_while_the_device_logs() {
    let (mut p, t, mut device) = ready("config_refused_while_logging", SHIMMER3R_SESSION);
    let held = p.model().config.clone();
    let bytes = p.model().config_with_sampling_rate(256.0).unwrap();

    let out = p.start_logging(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);
    assert!(device.logging);

    let out = p.write_configuration(&bytes, r.end + 10);
    let r = run(
        &mut p,
        &mut device,
        out,
        r.end + 10,
        is_configuration_result,
    );
    let (complete, message) = configuration_result(&r.events);
    assert!(!complete);
    assert_eq!(
        message,
        "configuration: refused (NACK); the device does not take a configuration while it is \
         logging to its SD card"
    );
    assert_eq!(
        opcodes(&r.writes)
            .iter()
            .filter(|&&o| o == SET_INFOMEM_COMMAND)
            .count(),
        1
    );
    assert_eq!(p.model().config, held, "read back, unchanged");
    assert_eq!(p.state(), State::Ready);

    let out = p.stop_logging(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_logging_result);
    let out = p.write_configuration(&bytes, r.end + 10);
    let r = run(
        &mut p,
        &mut device,
        out,
        r.end + 10,
        is_configuration_result,
    );
    let (complete, message) = configuration_result(&r.events);
    assert!(complete, "{}", message);
    assert_eq!(p.model().config, bytes);
    assert_eq!(p.sampling_rate(), 256.0);
}

// --- More cases ----------------------------------------------------------------------------------

/// The ExG registers and a calibration dump are refused as the configuration is, and each result
/// says why.
#[test]
fn exg_and_calibration_writes_are_refused_while_the_device_logs() {
    let (mut p, t, mut device) = ready("", SHIMMER3R_SESSION);
    let out = p.start_logging(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);

    let mut registers = p.model().config[10..30].to_vec();
    registers[0] ^= 0x01;
    let out = p.write_exg_registers(&registers, r.end + 10);
    let r = run(
        &mut p,
        &mut device,
        out,
        r.end + 10,
        is_configuration_result,
    );
    let (complete, message) = configuration_result(&r.events);
    assert!(!complete);
    assert!(
        message.starts_with("ExG registers: refused (NACK); the device does not take"),
        "{}",
        message
    );

    let dump = CalibrationDump::of(p.model()).bytes();
    let out = p.write_calibration_dump(&dump, r.end + 10);
    let r = run(
        &mut p,
        &mut device,
        out,
        r.end + 10,
        is_configuration_result,
    );
    let (complete, message) = configuration_result(&r.events);
    assert!(!complete);
    assert!(
        message.starts_with("calibration dump: refused (NACK); the device does not take"),
        "{}",
        message
    );
    assert_eq!(p.state(), State::Ready);
}

/// Known to be logging (its status says so), the device is not given the clock again: the start
/// is START_LOGGING_ONLY alone, as the Java driver sends it.
#[test]
fn a_start_while_the_device_is_known_to_log_leaves_its_clock_alone() {
    let (mut p, t, mut device) = ready("", SHIMMER3_SESSION);
    device.logging = true;
    let t = read_status(&mut p, &mut device, t + 10);

    let out = p.start_logging(t + 10);
    assert_eq!(out.writes, [vec![START_LOGGING_ONLY_COMMAND]]);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);
    assert!(logging_result(&r.events).1);
}

/// startSDLogging queues SET_RWC, then START_LOGGING_ONLY: a status the firmware pushes while each
/// awaits its ACK is reported and answers neither (the Android driver's
/// AAPI_00003_StreamingInstreamResponseTest, here from READY).
#[test]
fn a_status_pushed_while_a_start_awaits_its_ack_answers_nothing() {
    let (mut p, t, device) = ready("", SHIMMER3R_SESSION);
    let ack = framed(vec![0xFF]);

    let out = p.start_logging(t + 10);
    assert_eq!(opcodes(&out.writes), [SET_RWC_COMMAND]);
    for (i, next) in [Some(START_LOGGING_ONLY_COMMAND), None]
        .into_iter()
        .enumerate()
    {
        let at = t + 20 + 20 * i as u64;
        let out = p.receive(&device.status(), at);
        assert!(out.writes.is_empty(), "nothing answered: {:?}", out.writes);
        assert!(
            matches!(&out.events[..], [Event::Status(_)]),
            "{:?}",
            out.events
        );

        let out = p.receive(&ack, at + 5);
        assert_eq!(opcodes(&out.writes), next.into_iter().collect::<Vec<_>>());
        assert_eq!(
            out.events.iter().filter(|e| is_logging_result(e)).count(),
            i
        );
    }
}

#[test]
fn logging_calls_outside_ready_are_refused_and_send_nothing() {
    // Refused unsent, with no result of their own, and the session goes on (DEV-1694).
    let mut p = Traced::untraced();
    p.connect(START_MS);
    let out = p.start_logging(START_MS + 10);
    assert_refused_in_state(&out, "start_logging", State::Connecting);
    assert_eq!(p.state(), State::Connecting);

    // While streaming they are taken (tests/logandstream/framing.rs), but not while a stream starts
    // or stops: its own command is in flight.
    let (mut p, t, _) = ready("", SHIMMER3R_SESSION);
    p.start_streaming(t + 10);
    assert_eq!(p.state(), State::Starting);
    let out = p.start_logging(t + 20);
    assert_refused_in_state(&out, "start_logging", State::Starting);
    assert_eq!(p.state(), State::Starting);
    p.receive(&framed(vec![0xFF]), t + 30);
    assert_eq!(p.state(), State::Streaming, "the stream's start goes on");

    let (mut p, t, _) = ready("", SHIMMER3R_SESSION);
    p.start_streaming(t + 10);
    p.receive(&framed(vec![0xFF]), t + 30);
    assert_eq!(p.state(), State::Streaming);
    p.stop_streaming(t + 40);
    assert_eq!(p.state(), State::Stopping);
    let out = p.stop_logging(t + 50);
    assert_refused_in_state(&out, "stop_logging", State::Stopping);
    assert_eq!(p.state(), State::Stopping);
}

/// The link lost before the ACK: the result says the start did not finish, before LINK_LOST.
#[test]
fn a_link_lost_before_the_ack_ends_the_call_unfinished() {
    let (mut p, t, _) = ready("", SHIMMER3R_SESSION);
    p.start_logging(t + 10);

    let out = p.link_lost("gone", t + 20);

    assert_eq!(
        out.events,
        [
            Event::LoggingResult {
                start: true,
                complete: false,
                message: "SD logging start: not finished; the link was lost".into(),
            },
            Event::LinkLost("gone".into()),
            Event::StateChanged(State::Disconnected),
        ]
    );
}

/// SET_RWC unanswered fails the protocol, as it does for set_real_time_clock; the start it came
/// before ends unfinished.
#[test]
fn the_clock_left_unanswered_before_a_start_fails_the_protocol() {
    let (mut p, t, mut device) = ready("", SHIMMER3R_SESSION);
    device.silent.insert(SET_RWC_COMMAND);

    let out = p.start_logging(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);

    let why = "no ACK to SET_RWC within 2000 ms";
    let (start, complete, message) = logging_result(&r.events);
    assert!(start && !complete);
    assert_eq!(message, format!("SD logging start: not finished; {}", why));
    assert_eq!(errors(&r.events), [why]);
    assert_eq!(p.state(), State::Failed);
}

// --- The clock the core sets on its own, turned off (C ABI 27) -----------------------------------

/// With the core's own clock set turned off before `connect`, the handshake is the recorded one
/// without its SET_RWC, and a logging start from READY is START_LOGGING_ONLY alone; the device's
/// clock is set only when the host asks (`set_real_time_clock`). Traced, the option first.
#[test]
fn with_the_auto_clock_off_the_handshake_and_a_log_start_leave_the_clock_alone() {
    let mut with_it = Traced::untraced();
    handshake(&mut with_it, SHIMMER3R_SESSION, START_MS);
    assert!(with_it.auto_clock(), "on by default");
    assert!(opcodes(&with_it.writes()).contains(&SET_RWC_COMMAND));

    let mut p = Traced::new("auto_clock_off");
    p.set_auto_clock(false, START_MS - 100);
    assert!(!p.auto_clock());
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let without_the_clock: Vec<Vec<u8>> = with_it
        .writes()
        .into_iter()
        .filter(|w| w[0] != SET_RWC_COMMAND)
        .collect();
    assert_eq!(p.writes(), without_the_clock, "the same handshake, less its clock set");
    assert_eq!(p.channels(), with_it.channels());
    assert_eq!(p.state(), State::Ready);
    assert!(!p.sd_logging());

    let mut device = Device::after(&p, SHIMMER3R_SESSION);
    let out = p.start_logging(t + 10);
    assert_eq!(out.writes, [vec![START_LOGGING_ONLY_COMMAND]]);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);
    let (start, complete, _) = logging_result(&r.events);
    assert!(start && complete);

    let out = p.set_real_time_clock(r.end + 10);
    assert_eq!(out.writes.len(), 1, "the host's own clock set still goes");
    assert_eq!(out.writes[0][0], SET_RWC_COMMAND);
    assert_eq!(out.writes[0][1..], rtc_bytes(r.end + 10));
}

/// The option sends nothing, can change at any time, and takes effect at the next clock set the
/// core would make: turned off after the handshake, a log start goes without it; turned back on,
/// the next one sets it again.
#[test]
fn the_auto_clock_can_change_at_any_time_and_sends_nothing() {
    let (mut p, t, mut device) = ready("", SHIMMER3_SESSION);
    assert!(opcodes(&p.writes()).contains(&SET_RWC_COMMAND), "the handshake's");

    let out = p.set_auto_clock(false, t + 5);
    assert!(out.is_empty(), "{:?}", out);
    let out = p.start_logging(t + 10);
    assert_eq!(out.writes, [vec![START_LOGGING_ONLY_COMMAND]]);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);
    let out = p.stop_logging(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_logging_result);
    assert!(!p.sd_logging());

    assert!(p.set_auto_clock(true, r.end + 15).is_empty());
    assert!(p.auto_clock());
    let out = p.start_logging(r.end + 20);
    assert_eq!(out.writes.len(), 1);
    assert_eq!(out.writes[0][0], SET_RWC_COMMAND, "set first again");
}

/// C ABI 38: no keep-alive status read while the device logs to its SD card, whose own work the
/// read would only interrupt, though the keep-alive is on; once logging stops, the read is due
/// STATUS_READ_PERIOD_MS after the last traffic again.
#[test]
fn the_keep_alive_pauses_while_the_device_logs() {
    let (mut p, t, mut device) = ready("keep_alive_paused_while_logging", SHIMMER3R_SESSION);
    assert!(p.keep_alive());
    let out = p.start_logging(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_logging_result);
    assert!(p.sd_logging());
    assert_ne!(p.next_deadline(), Some(r.end + STATUS_READ_PERIOD_MS));
    assert!(p.tick(r.end + STATUS_READ_PERIOD_MS).is_empty());
    assert!(p.tick(r.end + 3 * STATUS_READ_PERIOD_MS).is_empty());

    let stop = r.end + 3 * STATUS_READ_PERIOD_MS + 10;
    let out = p.stop_logging(stop);
    let r = run(&mut p, &mut device, out, stop, is_logging_result);
    assert!(!p.sd_logging());
    let due = r.end + STATUS_READ_PERIOD_MS;
    assert_eq!(p.next_deadline(), Some(due));
    assert_eq!(p.tick(due).writes, vec![vec![GET_STATUS_COMMAND]]);
}
