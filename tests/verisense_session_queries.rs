//! A Verisense session's queries (`src/verisense/session.rs`, `VerisenseSession::query`): the
//! status (STATUS and STATUS2), the clock read and set, and the BLE link's parameters read and its
//! optimisation asked for, with their requests' bytes (`message`).
//!
//! The sensor is scripted after the firmware's handlers (asm_payload_parse.c): STATUS answered with
//! the battery measured once a connection and STATUS2 with it measured afresh (the firmware's
//! getStatusMessage, VERISENSE_COMMUNICATION_PROTOCOL.md 7.2); READ TIME with its clock, and WRITE
//! TIME setting it and ACKed (7.3); the BLE link's debug reads (debug modes 0x16 and 0x17, from
//! v1.04.023) answered with prepareBleLinkParamsResponse's ten bytes, the optimisation asking for
//! a 2M PHY, a short connection interval and a long data length, which the link has from the next
//! read on (7.10); and the bootstrap's configurations and the calibration blob as the session's
//! other tests script them.
//!
//! The last tests write the queries' traces. The C ABI does not carry the queries yet, so their
//! traces go in `conformance/library-traces/`, which no binding replays; the recorded sensor
//! (`bindings/CAPTURE.md`) answers from them. `verisense_session_host_view` is what a host does on
//! connecting to a Verisense, in its order, for the recorded sensor to answer.

mod common;

use std::collections::HashSet;

use common::trace::TracedVerisenseSession;

use shimmer_logandstream::verisense::calibration::CalibrationBlob;
use shimmer_logandstream::verisense::message::{encode, header, Command, Property};
use shimmer_logandstream::verisense::payloads::{
    BleLinkParameters, ProductionConfig, StatusPayload, TimePayload,
};
use shimmer_logandstream::verisense::session::*;
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

const START: u64 = 1000;
/// The sensor's clock at START: 2026-11-20 10:00:00, on the clock a host sets it to.
const CLOCK_AT_START_MS: i64 = 1_795_168_800_000;

fn fw(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

fn hw(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

/// The driver's default operational configuration.
fn operational() -> Vec<u8> {
    let hex = "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
               183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The BLE link before an optimisation: the 1M PHY, a 30 ms interval, 27-byte link-layer packets.
const LINK_BEFORE: [u8; 6] = [0xF7, 0x00, 0x1B, 0x00, 0x18, 0x00];
/// After it: 251-byte packets at 7.5 ms.
const LINK_AFTER: [u8; 6] = [0xF7, 0x00, 0xFB, 0x00, 0x06, 0x00];
/// What the optimisation asked for: a PHY, connection parameters and a data length update.
const ASKED_ALL: u8 = 0x07;

/// A Verisense, scripted after the firmware's handlers.
struct Sensor {
    production: Vec<u8>,
    calibration: Vec<u8>,
    /// The battery measured last (mV), and how much each fresh measurement finds it has fallen.
    battery_mv: u16,
    fall_mv: u16,
    /// Measured this connection yet (STATUS repeats the first measurement).
    measured: bool,
    /// The clock at START, on its own count, as set.
    clock_at_start_ms: i64,
    /// The link has been optimised.
    optimised: bool,
    /// Requests (by header, or a debug write's mode) never answered, and NACKed.
    silent: HashSet<u8>,
    refused: HashSet<u8>,
    writes: Vec<Write>,
}

impl Sensor {
    fn new(firmware: FirmwareVersion) -> Self {
        Sensor {
            production: ProductionConfig::new("2F31", "E1234567", hw(68, 9), firmware)
                .bytes()
                .unwrap(),
            calibration: CalibrationBlob::seed(hw(68, 9), fw(2, 1, 3))
                .bytes()
                .unwrap(),
            battery_mv: 3950,
            fall_mv: 5,
            measured: false,
            clock_at_start_ms: CLOCK_AT_START_MS,
            optimised: false,
            silent: HashSet::new(),
            refused: HashSet::new(),
            writes: Vec::new(),
        }
    }

    fn message(command: Command, property: Property, payload: &[u8]) -> Vec<u8> {
        encode(header(command, property), payload)
    }

    fn clock_ms(&self, now: u64) -> i64 {
        self.clock_at_start_ms + (now - START) as i64
    }

    /// The status (getStatusMessage), 66 bytes as current firmware sends it: the battery measured
    /// afresh for STATUS2, and for STATUS once a connection.
    fn status(&mut self, fresh: bool, now: u64) -> Vec<u8> {
        if fresh || !self.measured {
            if self.measured {
                self.battery_mv -= self.fall_mv;
            }
            self.measured = true;
        }
        let mv = self.battery_mv;
        let percent = ((mv.saturating_sub(3300)) / 9).min(100) as u8;
        let time = TimePayload::from_ms(self.clock_ms(now) as f64);
        let mut p = vec![0u8; 66];
        p[..6].copy_from_slice(&[0x31, 0x2F, 0x67, 0x45, 0x23, 0xE1]);
        p[6..10].copy_from_slice(&(time.minutes as u32).to_le_bytes());
        p[10..12].copy_from_slice(&mv.to_le_bytes());
        p[12] = percent;
        // No transfer yet, successful or failed.
        p[13..21].copy_from_slice(&[0xFF; 8]);
        // 400 MB free of 512 MB.
        p[21..24].copy_from_slice(&409_600u32.to_le_bytes()[..3]);
        // Power good.
        p[26] = 0x08;
        p[34..37].copy_from_slice(&(time.ticks as u32).to_le_bytes()[..3]);
        p[37..43].copy_from_slice(&[0xFF; 6]);
        // The next upload: none scheduled.
        p[43..47].copy_from_slice(&[0xFF; 4]);
        p[57] = (409_600u32 >> 24) as u8;
        p[60..64].copy_from_slice(&524_288u32.to_le_bytes());
        // The charger present (XC6803), powered down: not charging.
        p[64] = 0x01 | 0b011 << 1;
        p
    }

    /// prepareBleLinkParamsResponse: ATT MTU, data length, interval, the PHYs, the result, and
    /// whether connected.
    fn ble_link(&self, result: u8) -> Vec<u8> {
        let (link, phy) = if self.optimised {
            (LINK_AFTER, 2)
        } else {
            (LINK_BEFORE, 1)
        };
        let mut p = link.to_vec();
        p.extend_from_slice(&[phy, phy, result, 0x01]);
        Self::message(Command::Response, Property::FwDebug, &p)
    }

    fn answer(&mut self, w: &Write, now: u64) -> Vec<Vec<u8>> {
        self.writes.push(w.clone());
        let h = w.bytes[0];
        // A debug write by its mode, as CMD_AR_TEST_CMD takes it.
        let key = if h == 0x29 && w.bytes.len() == 4 {
            w.bytes[3]
        } else {
            h
        };
        if self.silent.contains(&key) {
            return Vec::new();
        }
        if self.refused.contains(&key) {
            let property = Property::of_header(h).unwrap();
            return vec![Self::message(Command::NackGeneric, property, &[])];
        }
        let whole = match (h, key) {
            (0x13, _) => Self::message(
                Command::Response,
                Property::ConfigProd,
                &self.production.clone(),
            ),
            (0x14, _) => Self::message(Command::Response, Property::ConfigOper, &operational()),
            (0x1D, _) => Self::message(
                Command::Response,
                Property::Calibration,
                &self.calibration.clone(),
            ),
            (0x11, _) => {
                let p = self.status(false, now);
                Self::message(Command::Response, Property::Status, &p)
            }
            (0x1C, _) => {
                let p = self.status(true, now);
                Self::message(Command::Response, Property::Status2, &p)
            }
            (0x15, _) => {
                let t = TimePayload::from_ms(self.clock_ms(now) as f64);
                Self::message(Command::Response, Property::Time, &t.bytes())
            }
            (0x25, _) => {
                // The fast path: the clock set as the packet arrives.
                let t = TimePayload::parse(&w.bytes[3..]).unwrap();
                self.clock_at_start_ms = t.ms() as i64 - (now - START) as i64;
                Self::message(Command::Ack, Property::Time, &[])
            }
            (0x29, 0x16) => self.ble_link(0),
            (0x29, 0x17) => {
                // The firmware asks for the updates and answers at once, with the link as it
                // still is; the updates take effect by the next read.
                let reply = self.ble_link(ASKED_ALL);
                self.optimised = true;
                reply
            }
            (0x29, _) => Self::message(Command::NackGeneric, Property::FwDebug, &[]),
            _ => return Vec::new(),
        };
        vec![whole]
    }
}

trait Link {
    fn receive(&mut self, bytes: &[u8], now: u64) -> Output;
    fn tick(&mut self, now: u64) -> Output;
    fn query(&mut self, query: Query, now: u64) -> Output;
    fn next_deadline(&self) -> Option<u64>;
}

impl Link for VerisenseSession {
    fn receive(&mut self, bytes: &[u8], now: u64) -> Output {
        VerisenseSession::receive(self, bytes, now)
    }
    fn tick(&mut self, now: u64) -> Output {
        VerisenseSession::tick(self, now)
    }
    fn query(&mut self, query: Query, now: u64) -> Output {
        VerisenseSession::query(self, query, now)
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
    fn query(&mut self, query: Query, now: u64) -> Output {
        TracedVerisenseSession::query(self, query, now)
    }
    fn next_deadline(&self) -> Option<u64> {
        VerisenseSession::next_deadline(self)
    }
}

/// Everything a run produced, and when it ended.
#[derive(Default)]
struct Run {
    writes: Vec<Write>,
    events: Vec<Event>,
    operations: Vec<OperationEvent>,
    queries: Vec<QueryResult>,
    end: u64,
}

impl Run {
    fn add(&mut self, o: Output) {
        self.writes.extend(o.writes);
        self.events.extend(o.events);
        self.operations.extend(o.operations);
        self.queries.extend(o.queries);
    }

    /// The run's one query result.
    fn result(&self) -> QueryResult {
        assert_eq!(self.queries.len(), 1, "one result: {:?}", self.queries);
        self.queries[0].clone()
    }
}

/// Runs the session against the sensor from `out` until nothing is left to answer or wait for:
/// each write answered 20 ms after it, each deadline ticked.
fn run(s: &mut impl Link, sensor: &mut Sensor, out: Output, start: u64) -> Run {
    let mut pending: Vec<(u64, Write)> =
        out.writes.iter().map(|w| (start + 20, w.clone())).collect();
    let mut all = Run::default();
    all.add(out);
    let mut t = start;
    loop {
        assert!(
            t < start + 60_000,
            "the run did not finish: {:?}",
            all.queries
        );
        let deadline = s.next_deadline();
        let o = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = t.max(when);
                let mut o = Output::default();
                for chunk in sensor.answer(&w, t) {
                    let r = s.receive(&chunk, t);
                    o.writes.extend(r.writes);
                    o.events.extend(r.events);
                    o.operations.extend(r.operations);
                    o.queries.extend(r.queries);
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
        all.add(o);
    }
    all.end = t;
    all
}

fn ready_on(s: &mut impl Link, sensor: &mut Sensor, out: Output) -> u64 {
    let r = run(s, sensor, out, START);
    assert!(
        r.events.iter().any(|e| matches!(e, Event::Ready { .. })),
        "{:?}",
        r.events
    );
    r.end
}

fn ready(sensor: &mut Sensor) -> (VerisenseSession, u64) {
    let mut s = VerisenseSession::new();
    let out = s.connect(START);
    let t = ready_on(&mut s, sensor, out);
    (s, t)
}

/// A query run to its end, from `t`.
fn ask(s: &mut impl Link, sensor: &mut Sensor, query: Query, t: u64) -> Run {
    let out = s.query(query, t);
    run(s, sensor, out, t)
}

// --- The requests --------------------------------------------------------------------------------

/// Each query's request, as the firmware takes it (VERISENSE_COMMUNICATION_PROTOCOL.md 7.2, 7.3,
/// 7.10).
#[test]
fn each_querys_request() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let set = TimePayload::from_ms(CLOCK_AT_START_MS as f64).bytes();
    let mut set_request = vec![0x25, 0x07, 0x00];
    set_request.extend_from_slice(&set);
    for (query, request) in [
        (Query::Status, vec![0x11, 0x00, 0x00]),
        (Query::Status2, vec![0x1C, 0x00, 0x00]),
        (Query::Time, vec![0x15, 0x00, 0x00]),
        (Query::SetTime(CLOCK_AT_START_MS), set_request),
        (Query::BleLinkParameters, vec![0x29, 0x01, 0x00, 0x16]),
        (Query::BleLinkOptimisation, vec![0x29, 0x01, 0x00, 0x17]),
    ] {
        let out = s.query(query, t);
        assert_eq!(out.writes.len(), 1, "{:?}", query);
        assert_eq!(out.writes[0].bytes, request, "{:?}", query);
        assert!(!out.writes[0].with_response);
        assert_eq!(s.next_deadline(), Some(t + REQUEST_TIMEOUT_MS));
        // Answered before the next.
        let r = run(&mut s, &mut sensor, out, t);
        assert!(r.result().complete, "{:?}", r.result());
    }
}

// --- The status ----------------------------------------------------------------------------------

/// STATUS repeats the battery measured once this connection; STATUS2 measures it afresh.
#[test]
fn the_status_and_status2_are_read() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let read = |r: &Run| StatusPayload::parse(r.result().payload.as_deref().unwrap()).unwrap();

    let first = ask(&mut s, &mut sensor, Query::Status, t);
    let q = first.result();
    assert_eq!((q.query, q.complete), (Query::Status, true));
    assert_eq!(
        q.message,
        "the status read: the battery 3950 mV, 72% (as measured this connection)"
    );
    let status = read(&first);
    assert_eq!(status.battery_level_millivolts, 3950);
    assert_eq!(status.storage_capacity_kb, Some(524_288));
    assert_eq!(s.state(), State::Ready);

    let again = ask(&mut s, &mut sensor, Query::Status, first.end);
    assert_eq!(read(&again).battery_level_millivolts, 3950);

    let fresh = ask(&mut s, &mut sensor, Query::Status2, again.end);
    let q = fresh.result();
    assert_eq!((q.query, q.complete), (Query::Status2, true));
    assert_eq!(
        q.message,
        "the status read: the battery 3945 mV, 71% (measured afresh)"
    );
    assert_eq!(read(&fresh).battery_level_millivolts, 3945);
    assert_eq!(s.state(), State::Ready);
}

/// A reply that does not read as a status ends the query not complete, its payload given.
#[test]
fn a_reply_that_does_not_read_is_not_complete() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let _ = s.query(Query::Status2, t);
    let short = encode(0x3C, &[0x01; 10]);
    let out = s.receive(&short, t + 20);
    assert_eq!(out.queries.len(), 1);
    let q = &out.queries[0];
    assert!(!q.complete);
    assert_eq!(q.payload.as_deref(), Some(&[0x01; 10][..]));
    assert_eq!(
        q.message,
        "the reply could not be read: a status is at least 24 bytes; this is 10"
    );
    assert_eq!(s.state(), State::Ready);
    assert_eq!(s.next_deadline(), None);
}

/// Another message while a query waits is discarded, and the query goes on waiting for its own.
#[test]
fn another_message_does_not_end_a_query() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let asked = s.query(Query::Time, t);
    let out = s.receive(&encode(0x4A, &[]), t + 10);
    assert!(out.queries.is_empty());
    assert_eq!(
        out.events,
        vec![Event::Discarded(
            "a message not asked for (header 0x4A)".into()
        )]
    );
    let r = run(&mut s, &mut sensor, asked, t + 10);
    assert!(r.result().complete);
}

// --- The clock -----------------------------------------------------------------------------------

/// The clock read gives the device's time; a set is ACKed, and the next read gives the time set,
/// less nothing but the time since.
#[test]
fn the_clock_is_read_and_set() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let read = ask(&mut s, &mut sensor, Query::Time, t);
    let q = read.result();
    assert!(q.complete);
    let clock = TimePayload::parse(q.payload.as_deref().unwrap()).unwrap();
    // Read 20 ms after it was asked, on a clock START put at CLOCK_AT_START_MS.
    let expected = TimePayload::from_ms((CLOCK_AT_START_MS + (t + 20 - START) as i64) as f64);
    assert_eq!(clock, expected);
    assert_eq!(
        q.message,
        format!(
            "the clock read: {} minutes and {} ticks since 1970",
            expected.minutes, expected.ticks
        )
    );

    // Set an hour ahead.
    let ahead = CLOCK_AT_START_MS + 3_600_000;
    let set = ask(&mut s, &mut sensor, Query::SetTime(ahead), read.end);
    let q = set.result();
    assert_eq!(
        (q.query, q.complete, q.payload.clone(), q.message.as_str()),
        (Query::SetTime(ahead), true, None, "the clock set")
    );
    let back = ask(&mut s, &mut sensor, Query::Time, set.end);
    let clock = TimePayload::parse(back.result().payload.as_deref().unwrap()).unwrap();
    // The set put the clock at `ahead` (to the tick) when it arrived, at `set.end`; the read is
    // answered 20 ms after that.
    let expected_ms = TimePayload::from_ms(ahead as f64).ms() as i64 + (back.end - set.end) as i64;
    assert!(
        (clock.ms() as i64 - expected_ms).abs() <= 1,
        "{} {}",
        clock.ms(),
        expected_ms
    );
}

/// A time before 1970 is not sent (the device keeps its minutes unsigned).
#[test]
fn a_clock_before_1970_is_not_sent() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let out = s.query(Query::SetTime(-1), t);
    assert!(out.writes.is_empty());
    assert_eq!(out.queries.len(), 1);
    let q = &out.queries[0];
    assert!(!q.complete);
    assert_eq!(
        q.message,
        "not sent: the device's clock starts at 1970; -1 ms is before it"
    );
    assert_eq!(s.state(), State::Ready);
    assert_eq!(s.next_deadline(), None);
}

// --- The BLE link --------------------------------------------------------------------------------

/// The link's parameters read; its optimisation asked for, answered with the link as it was and
/// what was asked; then read again as the updates left it.
#[test]
fn the_ble_link_is_read_and_optimised() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let link = |r: &Run| BleLinkParameters::parse(r.result().payload.as_deref().unwrap()).unwrap();

    let before = ask(&mut s, &mut sensor, Query::BleLinkParameters, t);
    let p = link(&before);
    assert_eq!(
        (
            p.att_mtu,
            p.max_data_length,
            p.connection_interval,
            p.tx_phy
        ),
        (247, 27, 24, 1)
    );
    assert_eq!(
        before.result().message,
        "the BLE link: ATT MTU 247, data length 27, interval 30 ms, PHY 1 and 1"
    );

    let asked = ask(&mut s, &mut sensor, Query::BleLinkOptimisation, before.end);
    let p = link(&asked);
    assert_eq!(p.optimisation_result, ASKED_ALL);
    assert_eq!(p.connection_interval, 24);
    assert_eq!(
        asked.result().message,
        "the optimisation asked for (result 0x07); the BLE link: ATT MTU 247, data length 27, \
         interval 30 ms, PHY 1 and 1"
    );

    let after = ask(&mut s, &mut sensor, Query::BleLinkParameters, asked.end);
    let p = link(&after);
    assert_eq!(
        (p.max_data_length, p.connection_interval, p.tx_phy, p.rx_phy),
        (251, 6, 2, 2)
    );
    assert!(p.link_connected);
    assert_eq!(s.state(), State::Ready);
}

/// The BLE link's debug reads need firmware v1.04.023; before it, and with no firmware known
/// (a unit never provisioned), they are not sent.
#[test]
fn the_ble_link_queries_need_v1_04_023() {
    for query in [Query::BleLinkParameters, Query::BleLinkOptimisation] {
        let mut old = Sensor::new(fw(1, 4, 22));
        let (mut s, t) = ready(&mut old);
        let out = s.query(query, t);
        assert!(out.writes.is_empty(), "{:?}", query);
        assert_eq!(
            out.queries[0].message,
            "not sent: the BLE link's debug reads need firmware 1.4.23 or later; this is 1.4.22"
        );
        assert!(!out.queries[0].complete);

        let mut first = Sensor::new(fw(1, 4, 23));
        let (mut s, t) = ready(&mut first);
        assert!(
            ask(&mut s, &mut first, query, t).result().complete,
            "{:?}",
            query
        );

        let mut blank = Sensor::new(fw(2, 1, 3));
        blank.production = vec![0xFF; 56];
        let mut s = VerisenseSession::new();
        let out = s.connect(START);
        let t = ready_on(&mut s, &mut blank, out);
        let out = s.query(query, t);
        assert!(out.writes.is_empty());
        assert_eq!(
            out.queries[0].message,
            "not sent: the BLE link's debug reads need firmware 1.4.23 or later; the firmware is \
             not known"
        );
    }
}

// --- Refused, unanswered, cut short --------------------------------------------------------------

/// A NACK of the query's property refuses it; no reply in 3 s, or the link lost, ends it not
/// complete; the session is READY after each but the last.
#[test]
fn a_query_refused_unanswered_or_cut_by_the_link_is_not_complete() {
    let cases = [
        (Query::Status2, 0x1C, "the device refused it"),
        (
            Query::SetTime(CLOCK_AT_START_MS),
            0x25,
            "the device refused it",
        ),
        (
            Query::BleLinkParameters,
            0x16,
            "the device refused it (firmware without the BLE link's debug reads, or a link that \
             is not BLE)",
        ),
    ];
    for (query, key, why) in cases {
        let mut sensor = Sensor::new(fw(2, 1, 3));
        let (mut s, t) = ready(&mut sensor);
        sensor.refused.insert(key);
        let r = ask(&mut s, &mut sensor, query, t);
        let q = r.result();
        assert_eq!(
            (q.complete, q.payload.clone(), q.message.as_str()),
            (false, None, why)
        );
        assert_eq!(s.state(), State::Ready);
        assert_eq!(r.end, t + 20, "ended on the NACK, not at the deadline");
    }

    for (query, key, what) in [
        (Query::Time, 0x15, "reply"),
        (Query::SetTime(0), 0x25, "ACK"),
    ] {
        let mut sensor = Sensor::new(fw(2, 1, 3));
        let (mut s, t) = ready(&mut sensor);
        sensor.silent.insert(key);
        let r = ask(&mut s, &mut sensor, query, t);
        assert_eq!(r.end, t + REQUEST_TIMEOUT_MS);
        assert_eq!(r.result().message, format!("no {} within 3000 ms", what));
        assert_eq!(s.state(), State::Ready);
        // The next is answered.
        sensor.silent.clear();
        assert!(
            ask(&mut s, &mut sensor, Query::Status, r.end)
                .result()
                .complete
        );
    }

    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let _ = s.query(Query::BleLinkOptimisation, t);
    let out = s.link_lost(t + 5);
    assert_eq!(out.queries.len(), 1);
    assert!(!out.queries[0].complete);
    assert_eq!(out.queries[0].message, "the link was lost");
    assert_eq!(s.state(), State::Disconnected);
    assert_eq!(s.next_deadline(), None);
}

/// A query from READY only, one request at a time: during the bootstrap, while streaming, or
/// while another waits, it fails the session as a call out of place.
#[test]
fn the_queries_are_from_ready_only() {
    let mut s = VerisenseSession::new();
    let _ = s.connect(START);
    let out = s.query(Query::Status2, START + 1);
    assert!(out.writes.is_empty());
    assert_eq!(s.state(), State::Failed);
    assert!(out.events.iter().any(|e| matches!(
        e,
        Event::Error { cause: Cause::Refused, message } if message == "query() called in state Bootstrapping"
    )));

    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = ready(&mut sensor);
    let _ = s.query(Query::Status2, t);
    let out = s.query(Query::Time, t + 1);
    assert!(out.writes.is_empty());
    assert_eq!(s.state(), State::Failed);
}

// --- The traces ----------------------------------------------------------------------------------

fn traced_ready(name: &str, sensor: &mut Sensor) -> (TracedVerisenseSession, u64) {
    let mut s = TracedVerisenseSession::library_only(name);
    let out = s.connect(START);
    let t = ready_on(&mut s, sensor, out);
    (s, t)
}

/// STATUS twice, then STATUS2 twice, each battery measured afresh.
#[test]
fn the_status_reads_are_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, mut t) = traced_ready("verisense_session_status_read", &mut sensor);
    for query in [Query::Status, Query::Status, Query::Status2, Query::Status2] {
        t = ask(&mut s, &mut sensor, query, t).end + 100;
    }
}

/// The clock read, set an hour ahead and read back; and a time before 1970 not sent.
#[test]
fn the_clock_is_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = traced_ready("verisense_session_clock_read_and_set", &mut sensor);
    let t = ask(&mut s, &mut sensor, Query::Time, t).end + 100;
    let t = ask(
        &mut s,
        &mut sensor,
        Query::SetTime(CLOCK_AT_START_MS + 3_600_000),
        t,
    )
    .end + 100;
    let t = ask(&mut s, &mut sensor, Query::Time, t).end + 100;
    let _ = ask(&mut s, &mut sensor, Query::SetTime(-1), t);
}

/// The BLE link read, optimised and read again; then on a unit on v1.04.022, neither sent.
#[test]
fn the_ble_link_is_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = traced_ready("verisense_session_ble_link", &mut sensor);
    let t = ask(&mut s, &mut sensor, Query::BleLinkParameters, t).end + 100;
    let t = ask(&mut s, &mut sensor, Query::BleLinkOptimisation, t).end + 100;
    let t = ask(&mut s, &mut sensor, Query::BleLinkParameters, t).end + 100;

    let mut old = Sensor::new(fw(1, 4, 22));
    s.new_session();
    let out = s.connect(t);
    let t = run(&mut s, &mut old, out, t).end + 100;
    let _ = s.query(Query::BleLinkParameters, t);
    let _ = s.query(Query::BleLinkOptimisation, t + 1);
}

/// STATUS2 refused, the clock read unanswered, and the link lost with a BLE link read under way.
#[test]
fn the_queries_refused_unanswered_and_cut_are_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = traced_ready("verisense_session_queries_not_complete", &mut sensor);
    sensor.refused.insert(0x1C);
    let t = ask(&mut s, &mut sensor, Query::Status2, t).end + 100;
    sensor.refused.clear();
    sensor.silent.insert(0x15);
    let t = ask(&mut s, &mut sensor, Query::Time, t).end + 100;
    let _ = s.query(Query::BleLinkParameters, t);
    let _ = s.link_lost(t + 5);
}

/// What a host does on connecting to a Verisense, in its order, for the recorded sensor to answer
/// each request as many times as a host asks it: the bootstrap; STATUS2, the clock, the BLE link
/// and the calibration read; the link optimised twice and read until it settles; STATUS2 again
/// twice (a battery refreshed while connected, a little lower each time); and the clock set and
/// read back.
#[test]
fn a_hosts_connection_is_traced() {
    let mut sensor = Sensor::new(fw(2, 1, 3));
    let (mut s, t) = traced_ready("verisense_session_host_view", &mut sensor);
    let mut t = t + 50;
    for query in [Query::Status2, Query::Time, Query::BleLinkParameters] {
        t = ask(&mut s, &mut sensor, query, t).end + 50;
    }
    let out = s.read_calibration(t);
    t = run(&mut s, &mut sensor, out, t).end + 200;
    for query in [
        Query::BleLinkParameters,
        Query::BleLinkOptimisation,
        Query::BleLinkParameters,
        Query::BleLinkOptimisation,
        Query::BleLinkParameters,
        Query::BleLinkParameters,
    ] {
        t = ask(&mut s, &mut sensor, query, t).end + 700;
    }
    for _ in 0..2 {
        t = ask(&mut s, &mut sensor, Query::Status2, t).end + 10_000;
    }
    t = ask(
        &mut s,
        &mut sensor,
        Query::SetTime(CLOCK_AT_START_MS + 60_000),
        t,
    )
    .end + 50;
    let _ = ask(&mut s, &mut sensor, Query::Time, t);
    // None of it is written with response: that is the stream's stop alone.
    assert!(sensor.writes.iter().all(|w| !w.with_response));
}
