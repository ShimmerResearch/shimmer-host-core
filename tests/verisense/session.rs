//! A Verisense on one link (`src/verisense/session.rs`): the bootstrap, a connection retried,
//! streaming started and stopped with its ACK lost, the operational configuration written with
//! the comms interlock and the Bluetooth-off guard (DEV-1096), and the logged data transferred,
//! checked, refused and repeated; and the guard's and the interlock's rules on a configuration's
//! bytes.
//!
//! The sensor is scripted after the firmware's handlers (asm_payload_parse.c): each read answered
//! with its response, each write with its ACK, the logged data a data response at a time, each
//! taken with ACK_NEXT_STAGE and the next sent, each refused sent again, and an ACK of DATA when
//! there is no more.
//!
//! The last tests write the session traces every binding replays (conformance/README.md): the
//! same sensor, through a session that records each call and what it produced.

use crate::common;

use std::collections::HashSet;

use common::trace::TracedVerisenseSession;

use shimmer_host_core::verisense::message::{crc16_ccitt, encode, Command, Property};
use shimmer_host_core::verisense::operational_config::{
    bluetooth_enabled, enforce_bluetooth_off_guard, enforce_comms_interlock, supports_bluetooth_off,
    BLUETOOTH_OFF_MIN_FIRMWARE,
};
use shimmer_host_core::verisense::payloads::ProductionConfig;
use shimmer_host_core::verisense::session::*;
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

const BLUETOOTH: u8 = 0x10;
const USB: u8 = 0x08;

fn fw(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion { major, minor, internal }
}

fn header(command: Command, property: Property) -> u8 {
    command.mask() | property.mask()
}

/// The driver's default operational configuration, Bluetooth and USB on.
fn operational() -> Vec<u8> {
    let hex = "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
               183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// The configuration with Bluetooth off, USB on.
fn bluetooth_off() -> Vec<u8> {
    let mut c = operational();
    c[1] &= !BLUETOOTH;
    c
}

fn production(version: FirmwareVersion) -> Vec<u8> {
    let hardware = HardwareVersion { major: 68, minor: 9 };
    ProductionConfig::new("2F31", "E1234567", hardware, version).bytes().unwrap()
}

/// A logged-data payload: its index, its bytes, its CRC-16/CCITT.
fn data_payload(index: u16, n: usize) -> Vec<u8> {
    let mut p = index.to_le_bytes().to_vec();
    p.extend((0..n).map(|i| (i as u16 * 13 + index) as u8));
    let crc = crc16_ccitt(&p);
    p.extend(crc.to_le_bytes());
    p
}

/// A Verisense, scripted after the firmware's handlers.
struct Sensor {
    production: Vec<u8>,
    operational: Vec<u8>,
    /// Requests (by header) never answered.
    silent: HashSet<u8>,
    /// The logged data, a payload at a time, and the next to send.
    logged: Vec<Vec<u8>>,
    next: usize,
    /// Sends of a payload, by its place, with its CRC broken.
    corrupt: Vec<(usize, u32)>,
    /// The ACK of this payload's place lost once: the payload sent again.
    lose_ack: Option<usize>,
    /// Each answer cut into pieces of this many bytes.
    piece: Option<usize>,
    /// Stream payloads sent after a start's ACK, and after a stop before its ACK (if any).
    stream: Vec<Vec<u8>>,
    stop_ack: bool,
    /// What was written to it, and the operational configuration it holds.
    writes: Vec<Write>,
}

impl Sensor {
    fn new(version: FirmwareVersion) -> Self {
        Sensor {
            production: production(version),
            operational: operational(),
            silent: HashSet::new(),
            logged: Vec::new(),
            next: 0,
            corrupt: Vec::new(),
            lose_ack: None,
            piece: None,
            stream: Vec::new(),
            stop_ack: false,
            writes: Vec::new(),
        }
    }

    fn message(command: Command, property: Property, payload: &[u8]) -> Vec<u8> {
        encode(header(command, property), payload)
    }

    fn stream(&self) -> Vec<Vec<u8>> {
        let m = |p: &Vec<u8>| Self::message(Command::Response, Property::Streaming, p);
        self.stream.iter().map(m).collect()
    }

    fn send_logged(&mut self) -> Vec<u8> {
        let Some(p) = self.logged.get(self.next).cloned() else {
            return Self::message(Command::Ack, Property::Data, &[]);
        };
        let mut p = p;
        if let Some(c) = self.corrupt.iter_mut().find(|c| c.0 == self.next && c.1 > 0) {
            c.1 -= 1;
            let n = p.len();
            p[n - 1] ^= 0xFF;
        }
        Self::message(Command::Response, Property::Data, &p)
    }

    fn answer(&mut self, w: &Write) -> Vec<Vec<u8>> {
        self.writes.push(w.clone());
        let h = w.bytes[0];
        if self.silent.contains(&h) {
            return Vec::new();
        }
        let whole: Vec<Vec<u8>> = match h {
            0x13 => vec![Self::message(Command::Response, Property::ConfigProd, &self.production.clone())],
            0x14 => vec![Self::message(Command::Response, Property::ConfigOper, &self.operational.clone())],
            0x24 => {
                self.operational = w.bytes[3..].to_vec();
                vec![Self::message(Command::Ack, Property::ConfigOper, &[])]
            }
            0x2A if w.bytes[3] == 1 => {
                let mut out = vec![Self::message(Command::Ack, Property::Streaming, &[])];
                out.extend(self.stream());
                out
            }
            0x2A => {
                let mut out = self.stream();
                if self.stop_ack {
                    out.push(Self::message(Command::Ack, Property::Streaming, &[]));
                }
                out
            }
            0x12 => vec![self.send_logged()],
            0x82 => {
                if self.lose_ack == Some(self.next) {
                    self.lose_ack = None;
                } else {
                    self.next += 1;
                }
                vec![self.send_logged()]
            }
            0x72 => vec![self.send_logged()],
            _ => Vec::new(),
        };
        match self.piece {
            None => whole,
            Some(n) => whole.iter().flat_map(|m| m.chunks(n).map(<[u8]>::to_vec).collect::<Vec<_>>()).collect(),
        }
    }
}

/// Every write and event of a run, and when it ended.
struct Run {
    writes: Vec<Write>,
    events: Vec<Event>,
    end: u64,
}

const START: u64 = 1000;

/// What `run` drives: a session, or a traced one.
trait Link {
    fn receive(&mut self, bytes: &[u8], now: u64) -> Output;
    fn tick(&mut self, now: u64) -> Output;
    fn next_deadline(&self) -> Option<u64>;
}

impl Link for VerisenseSession {
    fn receive(&mut self, bytes: &[u8], now: u64) -> Output {
        VerisenseSession::receive(self, bytes, now)
    }
    fn tick(&mut self, now: u64) -> Output {
        VerisenseSession::tick(self, now)
    }
    fn next_deadline(&self) -> Option<u64> {
        VerisenseSession::next_deadline(self)
    }
}

impl Link for TracedVerisenseSession {
    fn receive(&mut self, bytes: &[u8], now: u64) -> Output {
        TracedVerisenseSession::receive(self, bytes, now)
    }
    fn tick(&mut self, now: u64) -> Output {
        TracedVerisenseSession::tick(self, now)
    }
    fn next_deadline(&self) -> Option<u64> {
        VerisenseSession::next_deadline(self)
    }
}

/// Runs the session against the sensor from `out` until `done` holds for an event and nothing is
/// left to answer: each write answered 20 ms after it, each deadline ticked.
fn run(
    s: &mut impl Link,
    sensor: &mut Sensor,
    out: Output,
    start: u64,
    done: impl Fn(&Event) -> bool,
) -> Run {
    let mut all = Run {
        writes: out.writes.clone(),
        events: out.events,
        end: start,
    };
    let mut pending: Vec<(u64, Write)> = out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !all.events.iter().any(&done) {
        assert!(t < start + 120_000, "the run did not finish: {:?}", all.events);
        let deadline = s.next_deadline();
        let o = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = t.max(when);
                let mut o = Output::default();
                for (i, chunk) in sensor.answer(&w).into_iter().enumerate() {
                    let r = s.receive(&chunk, t + i as u64);
                    o.writes.extend(r.writes);
                    o.events.extend(r.events);
                }
                o
            }
            _ => match deadline {
                Some(d) => {
                    t = t.max(d);
                    s.tick(t)
                }
                None => break,
            },
        };
        pending.extend(o.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(o.writes);
        all.events.extend(o.events);
    }
    all.end = t;
    all
}

fn is_ready(e: &Event) -> bool {
    matches!(e, Event::Ready { .. })
}

fn is_error(e: &Event) -> bool {
    matches!(e, Event::Error { .. })
}

fn is_result(e: &Event) -> bool {
    matches!(e, Event::Result { .. })
}

fn is_sync_result(e: &Event) -> bool {
    matches!(e, Event::SyncResult { .. })
}

fn result(events: &[Event]) -> (Request, bool, String) {
    let r: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::Result { request, complete, message } => Some((*request, *complete, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(r.len(), 1, "one result: {:?}", events);
    r[0].clone()
}

/// A session READY on the sensor.
fn ready(sensor: &mut Sensor) -> (VerisenseSession, u64) {
    let mut s = VerisenseSession::new();
    let out = s.connect(START);
    let r = run(&mut s, sensor, out, START, is_ready);
    assert_eq!(s.state(), State::Ready, "{:?}", r.events);
    (s, r.end)
}

fn written_config(sensor: &Sensor) -> Vec<u8> {
    sensor.writes.iter().rev().find(|w| w.bytes[0] == 0x24).map(|w| w.bytes[3..].to_vec()).expect("a write")
}

// --- The bootstrap -------------------------------------------------------------------------------

/// The production configuration read, then the operational one: READY, with both.
#[test]
fn the_bootstrap_reads_both_configurations() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let mut s = VerisenseSession::new();
    let out = s.connect(START);
    assert_eq!(out.writes, [Write { bytes: vec![0x13, 0, 0], with_response: false }]);
    let r = run(&mut s, &mut sensor, out, START, is_ready);
    assert_eq!(r.writes[1].bytes, [0x14, 0, 0]);
    assert_eq!(s.firmware(), Some(fw(2, 1, 3)));
    assert_eq!(s.operational(), Some(&operational()[..]));
    assert!(r.events.contains(&Event::State(State::Ready)));
}

/// A unit never provisioned: its production configuration erased, and its operational one not
/// valid, is taken for erased too.
#[test]
fn a_unit_never_provisioned_is_ready_with_both_erased() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.production = vec![0xFF; 56];
    sensor.operational = vec![0xFF; 92];
    let (s, _) = ready(&mut sensor);
    assert_eq!((s.production(), s.operational()), (None, None));
}

/// An operational configuration erased, the production one valid, as after its erase: READY with
/// none, and one written to it is there.
#[test]
fn a_unit_whose_operational_configuration_is_erased_is_ready_without_one() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.operational = vec![0xFF; 92];
    let (mut s, t) = ready(&mut sensor);
    assert_eq!(s.firmware(), Some(fw(2, 1, 3)));
    assert_eq!(s.operational(), None);
    let out = s.write_operational_config(&operational(), t);
    let r = run(&mut s, &mut sensor, out, t, is_result);
    assert!(result(&r.events).1);
    assert_eq!(s.operational(), Some(&operational()[..]));
}

/// An operational configuration neither valid nor erased, the production one valid: the bootstrap
/// fails.
#[test]
fn an_operational_configuration_not_valid_fails_the_bootstrap() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.operational = vec![0; 92];
    let mut s = VerisenseSession::new();
    let out = s.connect(START);
    let r = run(&mut s, &mut sensor, out, START, is_error);
    assert!(r.events.contains(&Event::Error {
        cause: Cause::Refused,
        message: "the device's operational configuration is not valid".into()
    }));
    assert_eq!(s.state(), State::Failed);
}

/// A read unanswered fails the bootstrap, a request timeout; a link lost, a link lost.
#[test]
fn the_bootstrap_fails_on_a_timeout_and_a_lost_link() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.silent.insert(0x14);
    let mut s = VerisenseSession::new();
    let out = s.connect(START);
    let r = run(&mut s, &mut sensor, out, START, is_error);
    let why = "request timeout: no reply to the read of the operational configuration within 3000 ms";
    assert!(r.events.contains(&Event::Error { cause: Cause::Timeout, message: why.into() }), "{:?}", r.events);

    let mut s = VerisenseSession::new();
    s.connect(START);
    let out = s.link_lost(START + 10);
    assert!(out.events.contains(&Event::Error {
        cause: Cause::LinkLost,
        message: "the link was lost during the bootstrap".into()
    }));
}

/// A reply of another property during the bootstrap fails it: an unexpected response property.
#[test]
fn an_unexpected_reply_fails_the_bootstrap() {
    let mut s = VerisenseSession::new();
    s.connect(START);
    let out = s.receive(&encode(header(Command::Response, Property::Time), &[0; 7]), START + 30);
    let failed = matches!(
        &out.events[..],
        [.., Event::Error { cause: Cause::UnexpectedReply, .. }, Event::State(State::Failed)]
    );
    assert!(failed, "{:?}", out.events);
}

// --- A connection retried ------------------------------------------------------------------------

/// A link lost during the bootstrap is retried; so is a timeout and an unexpected reply, twice.
#[test]
fn a_transient_drop_during_the_bootstrap_is_retried() {
    let mut retry = ConnectRetry::new(CONNECT_RETRIES);
    retry.begin();
    assert_eq!(
        retry.failed(AttemptEnd::Failed(Cause::LinkLost)),
        Retry::Again { retry: 1, of: 2, reason: "gatt-disconnected" }
    );
    assert_eq!(
        retry.failed(AttemptEnd::Failed(Cause::Timeout)),
        Retry::Again { retry: 2, of: 2, reason: "request-timeout" }
    );
    assert_eq!(retry.failed(AttemptEnd::Failed(Cause::UnexpectedReply)), Retry::GiveUp, "none left");
    retry.begin();
    assert_eq!(retry.failed(AttemptEnd::Failed(Cause::Refused)), Retry::GiveUp);
    assert_eq!(retry.failed(AttemptEnd::Other), Retry::GiveUp);
}

/// The host's own disconnect while an attempt runs: no retry, cancelled.
#[test]
fn a_disconnect_mid_attempt_cancels_the_retries() {
    let mut retry = ConnectRetry::new(CONNECT_RETRIES);
    retry.begin();
    retry.cancel();
    assert_eq!(retry.failed(AttemptEnd::Failed(Cause::LinkLost)), Retry::Cancelled);
}

/// A disconnect from a previous session cancels nothing of a fresh round of attempts.
#[test]
fn a_previous_sessions_disconnect_does_not_cancel_a_fresh_round() {
    let mut retry = ConnectRetry::new(CONNECT_RETRIES);
    retry.cancel();
    retry.begin();
    assert_eq!(
        retry.failed(AttemptEnd::Failed(Cause::LinkLost)),
        Retry::Again { retry: 1, of: 2, reason: "gatt-disconnected" }
    );
}

// --- Streaming -----------------------------------------------------------------------------------

/// The start waits for its ACK; then each stream payload is handed over whole, however the
/// notifications cut it.
#[test]
fn a_stream_starts_on_its_ack_and_each_payload_is_handed_over_whole() {
    for piece in [None, Some(20), Some(1)] {
        let mut sensor = Sensor::new(fw(2, 1, 3));
        sensor.piece = piece;
        let payload = data_payload(7, 120);
        sensor.stream = vec![payload.clone(), payload.clone()];
        let (mut s, t) = ready(&mut sensor);
        let out = s.start_streaming(t + 10);
        assert_eq!(out.writes, [Write { bytes: vec![0x2A, 1, 0, 1], with_response: false }]);
        let r = run(&mut s, &mut sensor, out, t + 10, |e| matches!(e, Event::StreamPayload(_)));
        assert_eq!(result(&r.events), (Request::StartStreaming, true, "streaming".into()));
        assert_eq!(s.state(), State::Streaming);
        let payloads = r.events.iter().filter(|e| **e == Event::StreamPayload(payload.clone())).count();
        assert_eq!(payloads, 2, "{:?}", piece);
    }
}

/// The start unanswered: not complete, READY.
#[test]
fn a_start_unanswered_is_not_complete() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.silent.insert(0x2A);
    let (mut s, t) = ready(&mut sensor);
    let out = s.start_streaming(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    let why = "no ACK to the stream's start within 10000 ms";
    assert_eq!(result(&r.events), (Request::StartStreaming, false, why.into()));
    assert_eq!(s.state(), State::Ready);
}

/// The start's ACK comes once the sensors are up: 3.1 s on an SR68-10 with its algorithm hub and
/// its IMU on (v2.02.000), later than another request's reply is waited for.
#[test]
fn a_start_acked_once_the_sensors_are_up_streams() {
    for late in [390, 2_700, 3_136, 9_999] {
        let mut sensor = Sensor::new(fw(2, 2, 0));
        let (mut s, t) = ready(&mut sensor);
        let _ = s.start_streaming(t);
        let before = s.tick(t + late - 1);
        assert!(before.events.is_empty(), "{} ms: {:?}", late, before.events);
        let out = s.receive(&[0x4A, 0, 0], t + late);
        assert_eq!(result(&out.events), (Request::StartStreaming, true, "streaming".into()));
        assert_eq!(s.state(), State::Streaming);
        assert_eq!(s.next_deadline(), None);
    }
}

/// The stop is written with response, and READY at once: its ACK, lost, is not waited for.
#[test]
fn a_stop_is_ready_at_once_its_ack_not_waited_for() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let out = s.start_streaming(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    assert!(result(&r.events).1);
    let out = s.stop_streaming(r.end + 10);
    assert_eq!(out.writes, [Write { bytes: vec![0x2A, 1, 0, 2], with_response: true }]);
    assert_eq!(out.events[0], Event::State(State::Ready));
    let done = "the stream stopped; its ACK is not waited for";
    assert_eq!(result(&out.events), (Request::StopStreaming, true, done.into()));
    assert_eq!(s.state(), State::Ready);
    assert_eq!(s.next_deadline(), None, "nothing waits for the ACK");
}

/// The stop's write failing is the link lost: the session is READY at the stop, and DISCONNECTED
/// at the loss, no result left waiting.
#[test]
fn a_stop_whose_write_fails_is_reconciled() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let out = s.start_streaming(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    s.stop_streaming(r.end + 10);
    let out = s.link_lost(r.end + 20);
    assert_eq!(out.events, [Event::State(State::Disconnected)]);
}

/// The stream's tail after the stop, and the stop's late ACK: discarded, READY throughout.
#[test]
fn the_streams_tail_after_a_stop_is_discarded() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let out = s.start_streaming(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    sensor.stream = vec![data_payload(1, 40)];
    sensor.stop_ack = true;
    let out = s.stop_streaming(r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, is_result);
    assert!(r.events.iter().any(|e| *e == Event::Discarded("a stream payload while not streaming".into())));
    assert!(!r.events.iter().any(|e| matches!(e, Event::StreamPayload(_))));
    assert_eq!(s.state(), State::Ready);
}

// --- The operational configuration's write ------------------------------------------------------

/// Written, ACKed, and held as the device's.
#[test]
fn an_operational_configuration_is_written() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let mut c = operational();
    c[20] = 3;
    let out = s.write_operational_config(&c, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    let done = "the operational configuration written";
    assert_eq!(result(&r.events), (Request::WriteOperationalConfig, true, done.into()));
    assert_eq!(written_config(&sensor), c);
    assert_eq!(s.operational(), Some(&c[..]));
}

/// The write's ACK comes once the new settings are applied to the sensors, as late as the
/// stream's start's when they start with it; unanswered, it is not complete.
#[test]
fn a_configuration_acked_once_the_sensors_are_up_is_written() {
    let mut c = operational();
    c[20] = 3;
    let mut sensor = Sensor::new(fw(2, 2, 0));
    let (mut s, t) = ready(&mut sensor);
    let _ = s.write_operational_config(&c, t);
    assert!(s.tick(t + 3_199).events.is_empty());
    let out = s.receive(&[0x44, 0, 0], t + 3_200);
    let done = "the operational configuration written";
    assert_eq!(result(&out.events), (Request::WriteOperationalConfig, true, done.into()));
    assert_eq!(s.operational(), Some(&c[..]));

    let _ = s.write_operational_config(&c, t + 4_000);
    assert!(s.tick(t + 13_999).events.is_empty());
    let out = s.tick(t + 14_000);
    let why = "no ACK to the operational configuration's write within 10000 ms";
    assert_eq!(result(&out.events), (Request::WriteOperationalConfig, false, why.into()));
}

/// A sensor reporting v2.01.002: Bluetooth kept on, saying with which version; the caller's
/// bytes are its own.
#[test]
fn bluetooth_is_kept_on_for_a_sensor_reporting_v2_01_002() {
    let mut sensor = Sensor::new(fw(2, 1, 2));
    let (mut s, t) = ready(&mut sensor);
    let c = bluetooth_off();
    let out = s.write_operational_config(&c, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    let (_, complete, message) = result(&r.events);
    assert!(complete);
    assert_eq!(
        message,
        "the operational configuration written; bluetooth_enabled kept on: firmware before v2.01.003 \
         cannot be reached over USB with Bluetooth off (the device reports v2.01.002)"
    );
    assert!(bluetooth_enabled(&written_config(&sensor)));
    assert_eq!(c, bluetooth_off(), "the caller's bytes untouched");
    let reads = sensor.writes.iter().filter(|w| w.bytes[0] == 0x13).count();
    assert_eq!(reads, 1, "the bootstrap's read alone");
}

/// From v2.01.003: Bluetooth off goes through.
#[test]
fn bluetooth_off_goes_through_for_a_sensor_reporting_v2_01_003() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let out = s.write_operational_config(&bluetooth_off(), t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    assert_eq!(result(&r.events).2, "the operational configuration written");
    assert!(!bluetooth_enabled(&written_config(&sensor)));
}

/// An erased production configuration holds no version, and the 0xFF sentinel is no release:
/// Bluetooth kept on for both.
#[test]
fn bluetooth_is_kept_on_without_a_version_erased_or_the_sentinel() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.production = vec![0xFF; 56];
    let (mut s, t) = ready(&mut sensor);
    let out = s.write_operational_config(&bluetooth_off(), t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    assert!(result(&r.events).2.ends_with("(the device reports no version)"), "{:?}", r.events);
    assert!(bluetooth_enabled(&written_config(&sensor)));

    let mut sensor = Sensor::new(fw(0xFF, 0xFF, 0xFFFF));
    let (mut s, t) = ready(&mut sensor);
    let out = s.write_operational_config(&bluetooth_off(), t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    assert!(result(&r.events).2.ends_with("(the device reports v255.255.65535)"), "{:?}", r.events);
    assert!(bluetooth_enabled(&written_config(&sensor)));
}

/// No version known (the bootstrap's production configuration could not be read): the version
/// is read before a write that turns Bluetooth off; old firmware keeps it on; and a version that
/// cannot be read keeps it on too.
#[test]
fn the_version_is_read_first_when_none_is_known() {
    for (later, on, why) in [
        (Some(fw(2, 1, 3)), false, None),
        (Some(fw(2, 1, 2)), true, Some("(the device reports v2.01.002)")),
        (None, true, Some("(the device's version could not be read)")),
    ] {
        let mut sensor = Sensor::new(fw(2, 1, 3));
        sensor.production = vec![0x01, 0x02];
        let (mut s, t) = ready(&mut sensor);
        assert_eq!(s.firmware(), None);
        match later {
            Some(v) => sensor.production = production(v),
            None => {
                sensor.silent.insert(0x13);
            }
        }
        let out = s.write_operational_config(&bluetooth_off(), t + 10);
        assert_eq!(out.writes[0].bytes, [0x13, 0, 0], "the version first");
        let r = run(&mut s, &mut sensor, out, t + 10, is_result);
        let (_, complete, message) = result(&r.events);
        assert!(complete);
        assert_eq!(bluetooth_enabled(&written_config(&sensor)), on, "{:?}", later);
        assert_eq!(why.is_some_and(|w| message.ends_with(w)), why.is_some(), "{}", message);
    }
}

/// A write that keeps Bluetooth on reads no version.
#[test]
fn a_write_with_bluetooth_on_reads_no_version() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.production = vec![0x01, 0x02];
    let (mut s, t) = ready(&mut sensor);
    let out = s.write_operational_config(&operational(), t + 10);
    assert_eq!(out.writes[0].bytes[0], 0x24, "straight to the write");
}

/// Both off: both turned on, saying so, before the guard.
#[test]
fn a_write_with_both_channels_off_turns_both_on() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let mut c = operational();
    c[1] &= !(BLUETOOTH | USB);
    let out = s.write_operational_config(&c, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    assert!(result(&r.events).2.contains("bluetooth_enabled and usb_enabled turned on"));
    assert_eq!(written_config(&sensor)[1] & (BLUETOOTH | USB), BLUETOOTH | USB);
}

/// Under 50 bytes: not sent.
#[test]
fn a_configuration_too_short_is_not_sent() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let out = s.write_operational_config(&operational()[..40], t + 10);
    assert!(out.writes.is_empty());
    let why = "not sent: the firmware takes an operational configuration of 50 bytes";
    assert!(result(&out.events).2.starts_with(why));
}

// --- The comms interlock and the guard on a configuration's bytes --------------------------------

#[test]
fn the_comms_interlock_turns_both_on_only_when_both_are_off() {
    let both = BLUETOOTH | USB;
    for (gen, want) in [(0x00, both), (USB, USB), (BLUETOOTH, BLUETOOTH), (both, both)] {
        let mut c = operational();
        c[1] = (c[1] & !(BLUETOOTH | USB)) | gen;
        let others = c[1] & !(BLUETOOTH | USB);
        let note = enforce_comms_interlock(&mut c);
        assert_eq!(c[1] & (BLUETOOTH | USB), want);
        assert_eq!(c[1] & !(BLUETOOTH | USB), others, "the other bits");
        assert_eq!(note.is_some(), gen == 0);
    }
    assert_eq!(enforce_comms_interlock(&mut [0x5A]), None, "too short");
}

#[test]
fn bluetooth_off_is_supported_from_v2_01_003() {
    assert_eq!(BLUETOOTH_OFF_MIN_FIRMWARE, fw(2, 1, 3));
    for (v, yes) in [
        (fw(1, 2, 87), false),
        (fw(2, 0, 6), false),
        (fw(2, 0, 7), false),
        (fw(2, 1, 2), false),
        (fw(2, 1, 3), true),
        (fw(2, 2, 0), true),
        (fw(3, 0, 0), true),
        (fw(255, 255, 65535), false),
        (fw(0, 0, 0), false),
    ] {
        assert_eq!(supports_bluetooth_off(Some(v)), yes, "{:?}", v);
    }
    assert!(!supports_bluetooth_off(None), "no production configuration");
}

#[test]
fn bluetooth_enabled_is_read_from_its_bit() {
    assert!(bluetooth_enabled(&operational()));
    assert!(!bluetooth_enabled(&bluetooth_off()));
    assert!(!bluetooth_enabled(&[]) && !bluetooth_enabled(&[0x5A]));
}

#[test]
fn the_guard_keeps_bluetooth_on_before_v2_01_003_and_lets_it_off_from_it() {
    let before = [Some(fw(2, 1, 2)), Some(fw(2, 0, 6)), None];
    for v in before {
        let mut c = bluetooth_off();
        let others = c[1] & !BLUETOOTH;
        assert!(enforce_bluetooth_off_guard(&mut c, v).is_some(), "{:?}", v);
        assert!(bluetooth_enabled(&c));
        assert_eq!(c[1] & !BLUETOOTH, others, "the other bits");
    }
    let mut c = bluetooth_off();
    assert_eq!(enforce_bluetooth_off_guard(&mut c, Some(fw(2, 1, 3))), None);
    assert!(!bluetooth_enabled(&c));
    for v in [None, Some(fw(1, 0, 0)), Some(fw(3, 0, 0))] {
        let mut c = operational();
        assert_eq!(enforce_bluetooth_off_guard(&mut c, v), None, "Bluetooth on is left alone");
        assert_eq!(c, operational());
    }
    assert_eq!(enforce_bluetooth_off_guard(&mut [0x5A], None), None, "too short");
}

// --- The logged data's transfer ------------------------------------------------------------------

/// Each payload handed over, whole, and acknowledged; the device's ACK of DATA ends it.
#[test]
fn the_logged_data_is_transferred_and_each_payload_acknowledged() {
    for piece in [None, Some(20)] {
        let mut sensor = Sensor::new(fw(2, 1, 3));
        sensor.piece = piece;
        sensor.logged = (0..3).map(|i| data_payload(i, 500)).collect();
        let (mut s, t) = ready(&mut sensor);
        let out = s.sync(t + 10);
        assert_eq!(out.writes[0].bytes, [0x12, 0, 0]);
        let r = run(&mut s, &mut sensor, out, t + 10, is_sync_result);
        let taken: Vec<_> = r
            .events
            .iter()
            .filter_map(|e| match e {
                Event::SyncPayload { index, payload } => Some((*index, payload.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(taken, (0..3).map(|i| (i, data_payload(i, 500))).collect::<Vec<_>>(), "{:?}", piece);
        assert!(r.events.contains(&Event::SyncResult {
            complete: true,
            payloads: 3,
            message: "the logged data transferred: 3 payloads".into()
        }));
        let acks = sensor.writes.iter().filter(|w| w.bytes == [0x82, 0, 0]).count();
        assert_eq!(acks, 3);
        assert_eq!(s.state(), State::Ready);
    }
}

/// A payload that fails its CRC is refused and sent again; the repeat is taken.
#[test]
fn a_payload_that_fails_its_crc_is_refused_and_taken_when_sent_again() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.logged = (0..2).map(|i| data_payload(i, 100)).collect();
    sensor.corrupt = vec![(1, 2)];
    let (mut s, t) = ready(&mut sensor);
    let out = s.sync(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_sync_result);
    assert_eq!(sensor.writes.iter().filter(|w| w.bytes == [0x72, 0, 0]).count(), 2);
    assert!(r.events.iter().any(|e| matches!(e, Event::SyncResult { complete: true, payloads: 2, .. })));
}

/// The ACK lost: the device sends the same payload again, acknowledged but not handed over twice.
#[test]
fn a_payload_sent_again_after_a_lost_ack_is_not_handed_over_twice() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.logged = (0..3).map(|i| data_payload(i, 100)).collect();
    sensor.lose_ack = Some(1);
    let (mut s, t) = ready(&mut sensor);
    let out = s.sync(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_sync_result);
    let indices: Vec<u16> = r
        .events
        .iter()
        .filter_map(|e| match e {
            Event::SyncPayload { index, .. } => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(indices, [0, 1, 2]);
    assert_eq!(sensor.writes.iter().filter(|w| w.bytes == [0x82, 0, 0]).count(), 4);
}

/// Refused five times in a row: the transfer ends, not complete, with what it took.
#[test]
fn five_refusals_in_a_row_end_the_transfer() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.logged = (0..2).map(|i| data_payload(i, 100)).collect();
    sensor.corrupt = vec![(1, 99)];
    let (mut s, t) = ready(&mut sensor);
    let out = s.sync(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_sync_result);
    assert!(r.events.contains(&Event::SyncResult {
        complete: false,
        payloads: 1,
        message: "not finished: 5 refusals in a row; the last, a data response failed its CRC".into()
    }));
    assert_eq!(sensor.writes.iter().filter(|w| w.bytes == [0x72, 0, 0]).count(), 5);
    assert_eq!(s.state(), State::Ready);
}

/// Nothing for 5 s: before any reply, the read asked again; after one, a refusal.
#[test]
fn a_transfer_that_goes_quiet_asks_again() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    s.sync(t + 10);
    assert_eq!(s.next_deadline(), Some(t + 10 + DATA_TIMEOUT_MS));
    let out = s.tick(t + 10 + DATA_TIMEOUT_MS);
    assert_eq!(out.writes[0].bytes, [0x12, 0, 0], "the read again");
    let payload = encode(header(Command::Response, Property::Data), &data_payload(0, 10));
    s.receive(&payload, t + 6000);
    let out = s.tick(t + 6000 + DATA_TIMEOUT_MS);
    assert_eq!(out.writes[0].bytes, [0x72, 0, 0], "a refusal");
}

/// The link lost mid-transfer: not finished, DISCONNECTED.
#[test]
fn a_transfer_ends_when_the_link_is_lost() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    s.sync(t + 10);
    let out = s.link_lost(t + 100);
    assert_eq!(
        out.events,
        [
            Event::SyncResult {
                complete: false,
                payloads: 0,
                message: "not finished: the link was lost".into()
            },
            Event::State(State::Disconnected)
        ]
    );
}

/// Each command from READY only.
#[test]
fn commands_are_from_ready_only() {
    let mut s = VerisenseSession::new();
    let out = s.sync(START);
    assert!(out.writes.is_empty());
    let why = "sync() called in state Disconnected".to_string();
    assert!(out.events.contains(&Event::Error { cause: Cause::Refused, message: why }));
}

// --- The traces every binding replays ----------------------------------------------------------

/// A traced session READY on the sensor.
fn traced_ready(name: &str, sensor: &mut Sensor) -> (TracedVerisenseSession, u64) {
    let mut s = TracedVerisenseSession::new(name);
    let out = s.connect(START);
    let r = run(&mut s, sensor, out, START, is_ready);
    assert_eq!(s.state(), State::Ready, "{:?}", r.events);
    (s, r.end)
}

/// The bootstrap: both configurations read, the production one given as its fields.
#[test]
fn the_bootstrap_is_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (s, _) = traced_ready("verisense_session_bootstrap", &mut sensor);
    assert_eq!(s.firmware(), Some(fw(2, 1, 3)));
}

/// A unit never provisioned: READY with both configurations erased; one whose operational
/// configuration alone is erased, READY and given one; and one whose operational configuration is
/// not valid, which fails.
#[test]
fn a_unit_never_provisioned_and_a_configuration_not_valid_are_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.production = vec![0xFF; 56];
    sensor.operational = vec![0xFF; 92];
    let (s, _) = traced_ready("verisense_session_never_provisioned", &mut sensor);
    assert_eq!((s.production(), s.operational()), (None, None));

    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.operational = vec![0xFF; 92];
    let (mut s, t) = traced_ready("verisense_session_operational_erased", &mut sensor);
    assert!(s.production().is_some() && s.operational().is_none());
    let out = s.write_operational_config(&operational(), t);
    run(&mut s, &mut sensor, out, t, is_result);
    assert!(s.operational().is_some());

    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.operational = vec![0; 92];
    let mut s = TracedVerisenseSession::new("verisense_session_configuration_not_valid");
    let out = s.connect(START);
    run(&mut s, &mut sensor, out, START, is_error);
    assert_eq!(s.state(), State::Failed);
}

/// Attempts at a connection, a session each: a read unanswered (a timeout) and a link lost during
/// the bootstrap, each retried; a third cancelled by the host's disconnect; then a fresh round,
/// whose refusal and other failure are not retried, and a reply of another property, retried.
#[test]
fn a_connection_retried_and_its_cancel_are_traced() {
    let mut s = TracedVerisenseSession::new("verisense_session_connect_retried");
    s.retry(CONNECT_RETRIES);
    s.retry_begin();
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.silent.insert(0x14);
    let out = s.connect(START);
    run(&mut s, &mut sensor, out, START, is_error);
    let again = s.retry_failed(AttemptEnd::Failed(Cause::Timeout));
    assert_eq!(
        again,
        Retry::Again {
            retry: 1,
            of: 2,
            reason: "request-timeout"
        }
    );

    s.new_session();
    s.connect(10_000);
    s.link_lost(10_050);
    let again = s.retry_failed(AttemptEnd::Failed(Cause::LinkLost));
    assert_eq!(
        again,
        Retry::Again {
            retry: 2,
            of: 2,
            reason: "gatt-disconnected"
        }
    );

    s.new_session();
    s.connect(20_000);
    s.retry_cancel();
    s.link_lost(20_050);
    assert_eq!(
        s.retry_failed(AttemptEnd::Failed(Cause::LinkLost)),
        Retry::Cancelled
    );

    s.retry_begin();
    assert_eq!(
        s.retry_failed(AttemptEnd::Failed(Cause::Refused)),
        Retry::GiveUp
    );
    assert_eq!(s.retry_failed(AttemptEnd::Other), Retry::GiveUp);
    s.new_session();
    s.connect(30_000);
    let reply = encode(header(Command::Response, Property::Time), &[0; 7]);
    s.receive(&reply, 30_030);
    let again = s.retry_failed(AttemptEnd::Failed(Cause::UnexpectedReply));
    assert_eq!(
        again,
        Retry::Again {
            retry: 1,
            of: 2,
            reason: "unexpected-response-property"
        }
    );
}

/// The stream started on its ACK, its payloads cut into 20-byte notifications and each handed over
/// whole; the stop written with response and READY at once; its tail and late ACK discarded; a
/// start unanswered.
#[test]
fn streaming_and_its_stop_are_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.piece = Some(20);
    sensor.stream = vec![data_payload(7, 60), data_payload(8, 60)];
    let (mut s, t) = traced_ready("verisense_session_streaming", &mut sensor);
    let out = s.start_streaming(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, |e| {
        matches!(e, Event::StreamPayload(_))
    });
    assert_eq!(s.state(), State::Streaming);
    sensor.stream = vec![data_payload(9, 40)];
    sensor.stop_ack = true;
    let out = s.stop_streaming(r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, is_result);
    assert!(r.events.contains(&Event::Discarded(
        "a stream payload while not streaming".into()
    )));
    assert_eq!(s.state(), State::Ready);
    sensor.silent.insert(0x2A);
    let out = s.start_streaming(r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, is_result);
    assert!(!result(&r.events).1);
}

/// The operational configuration written: as given; with both channels off, both turned on (the
/// comms interlock); with Bluetooth off on v2.01.002, Bluetooth kept on (the guard); refused by the
/// device; and too short to send.
#[test]
fn the_operational_configurations_write_is_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 2));
    let (mut s, t) = traced_ready("verisense_session_config_written", &mut sensor);
    let mut c = operational();
    c[20] = 3;
    let out = s.write_operational_config(&c, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    assert!(result(&r.events).1);
    let mut c = operational();
    c[1] &= !(BLUETOOTH | USB);
    let out = s.write_operational_config(&c, r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, is_result);
    assert!(result(&r.events)
        .2
        .contains("bluetooth_enabled and usb_enabled turned on"));
    let out = s.write_operational_config(&bluetooth_off(), r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, is_result);
    assert!(result(&r.events)
        .2
        .ends_with("(the device reports v2.01.002)"));
    assert!(bluetooth_enabled(&written_config(&sensor)));
    let nack = encode(header(Command::NackGeneric, Property::ConfigOper), &[]);
    s.write_operational_config(&operational(), r.end + 10);
    let out = s.receive(&nack, r.end + 30);
    assert!(!result(&out.events).1);
    let out = s.write_operational_config(&operational()[..40], r.end + 50);
    assert!(out.writes.is_empty());
}

/// The version read before a write that turns Bluetooth off when none is known: on v2.01.003,
/// Bluetooth off goes through.
#[test]
fn the_version_read_before_bluetooth_off_is_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.production = vec![0x01, 0x02];
    let (mut s, t) = traced_ready("verisense_session_version_read_first", &mut sensor);
    sensor.production = production(fw(2, 1, 3));
    let out = s.write_operational_config(&bluetooth_off(), t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_result);
    assert_eq!(result(&r.events).2, "the operational configuration written");
    assert!(!bluetooth_enabled(&written_config(&sensor)));
}

/// The logged data transferred in 20-byte notifications: a payload that fails its CRC refused and
/// taken when sent again, one sent again after its ACK was lost not handed over twice.
#[test]
fn a_sync_with_a_refusal_and_a_repeat_is_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.piece = Some(20);
    sensor.logged = (0..3).map(|i| data_payload(i, 50)).collect();
    sensor.corrupt = vec![(1, 1)];
    sensor.lose_ack = Some(2);
    let (mut s, t) = traced_ready("verisense_session_sync", &mut sensor);
    let out = s.sync(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_sync_result);
    assert!(r.events.contains(&Event::SyncResult {
        complete: true,
        payloads: 3,
        message: "the logged data transferred: 3 payloads".into()
    }));
}

/// Five refusals in a row end the transfer; a transfer that goes quiet asks again, then refuses.
#[test]
fn five_refusals_and_a_quiet_transfer_are_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    sensor.logged = (0..2).map(|i| data_payload(i, 30)).collect();
    sensor.corrupt = vec![(1, 99)];
    let (mut s, t) = traced_ready("verisense_session_sync_refused", &mut sensor);
    let out = s.sync(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, is_sync_result);
    assert!(r.events.iter().any(|e| matches!(
        e,
        Event::SyncResult {
            complete: false,
            payloads: 1,
            ..
        }
    )));

    let t = r.end + 10;
    s.sync(t);
    s.tick(t + DATA_TIMEOUT_MS);
    let payload = encode(
        header(Command::Response, Property::Data),
        &data_payload(0, 10),
    );
    s.receive(&payload, t + 6000);
    let out = s.tick(t + 6000 + DATA_TIMEOUT_MS);
    assert_eq!(out.writes[0].bytes, [0x72, 0, 0]);
}

/// The link lost: mid-transfer (not finished, DISCONNECTED), while streaming, and during the
/// bootstrap (an ERROR); and a call out of place, which fails the session.
#[test]
fn a_lost_link_and_a_call_out_of_place_are_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = traced_ready("verisense_session_link_lost", &mut sensor);
    s.sync(t + 10);
    let out = s.link_lost(t + 100);
    assert_eq!(out.events.last(), Some(&Event::State(State::Disconnected)));
    s.new_session();
    let (mut s2, t) = (s, t + 1000);
    let out = s2.connect(t);
    run(&mut s2, &mut sensor, out, t, is_ready);
    let out = s2.start_streaming(t + 200);
    let r = run(&mut s2, &mut sensor, out, t + 200, is_result);
    assert_eq!(s2.state(), State::Streaming);
    s2.link_lost(r.end + 10);
    s2.new_session();
    s2.connect(t + 5000);
    let out = s2.link_lost(t + 5010);
    assert!(out.events.iter().any(is_error));
    s2.new_session();
    let out = s2.sync(t + 6000);
    assert!(out.events.iter().any(is_error));
}
