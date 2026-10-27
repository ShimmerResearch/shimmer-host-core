//! Command sequencing: late replies after a stop, a link lost with a command pending, how replies
//! are framed, the version and identity reads, and setting the device's clock. Ported from
//! shimmer-web-sdk's tests at origin/main f7c92d7:
//!
//! - tests/shimmer3r/stop-stray-ack.test.ts
//! - tests/shimmer3r/link-reset-pending-ack.test.ts
//! - tests/shimmer3/link-reset-pending-ack.test.ts
//! - tests/shimmer3r/protocol.test.ts
//! - tests/shimmer3/protocol.test.ts
//! - tests/shimmer3r/identity-reads.test.ts
//! - tests/shimmer3r/rwc.test.ts
//!
//! The web SDK's client writes STOP without waiting for its ACK, and one client object serves one
//! link after another, so many of its cases are about an ACK or a reply reaching the wrong waiter.
//! Here one command is in flight at a time, STOP waits for its ACK, reads asked for while STARTING
//! or STOPPING are deferred, and one protocol object serves one link. Each case is ported as the
//! scenario the library must survive: the device's bytes in the same order and chunking, plus the
//! checksum byte the session's checksum mode adds. The tests then assert what the library does.
//! The cases not ported, and why, are listed at the end of this file.

mod common;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::model::{BatteryStatus, DeviceModel, DeviceStatus, Format};
use shimmer_logandstream::protocol::{
    rtc_bytes, Event, Output, State, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, GET_VBATT_COMMAND,
    SETTLE_MS, SET_RWC_COMMAND, START_STREAMING_COMMAND, STOP_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;
/// An ACK and its checksum: both recorded handshakes leave checksums on (one byte).
const ACK: [u8; 2] = [0xFF, 0xF4];
const GET_SHIMMER_VERSION: u8 = 0x3F;
const GET_FW_VERSION: u8 = 0x2E;
const GET_DAUGHTER_CARD_ID: u8 = 0x66;
const SET_CRC: u8 = 0x8B;
const GET_INFOMEM: u8 = 0x8E;
const GET_PRESSURE_COEFFICIENTS: u8 = 0xA7;
const GET_CALIB_DUMP: u8 = 0x9A;
const INQUIRY: u8 = 0x01;
/// The web SDK's classic Shimmer3 INQUIRY_RESPONSE (as Java's ShimmerObject.interpretInqResponse
/// lays it out): 32768 / 640 = 51.2 Hz; config word 0x05000000, so GSR range 2; three channels,
/// buffer size 1; gyro X, Y and Z.
const SHIMMER3_INQUIRY: [u8; 12] = [
    0x02, 0x80, 0x02, 0x00, 0x00, 0x00, 0x05, 0x03, 0x01, 0x0A, 0x0B, 0x0C,
];

fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut v = frame.to_vec();
    v.push(crc(frame)[0]);
    v
}

fn errors(out: &Output) -> Vec<&str> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

fn discarded(out: &Output) -> Vec<&str> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

fn statuses(out: &Output) -> Vec<DeviceStatus> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Status(s) => Some(*s),
            _ => None,
        })
        .collect()
}

fn batteries(out: &Output) -> Vec<BatteryStatus> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Battery(b) => Some(*b),
            _ => None,
        })
        .collect()
}

fn initialised(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Initialised(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

/// The command a write carries.
fn opcode(w: &[u8]) -> u8 {
    w[0]
}

/// The device of a recorded session, answering every write as recorded (`SessionResponder`) on
/// the tests' clock, until the write a test answers itself.
struct Recorded {
    responder: SessionResponder,
    pending: BinaryHeap<Reverse<(u64, u64, Vec<u8>)>>,
    order: u64,
    now: u64,
    /// Everything the protocol reported while `run` drove it.
    events: Vec<Event>,
}

impl Recorded {
    fn new(session: &str) -> Self {
        Recorded {
            responder: SessionResponder::new(load_session(session)),
            pending: BinaryHeap::new(),
            order: 0,
            now: START_MS,
            events: Vec::new(),
        }
    }

    /// Connects at `START_MS` and runs the recorded handshake until the write `stop` picks.
    fn connect_until(
        session: &str,
        p: &mut Traced,
        stop: impl Fn(&[u8]) -> bool,
    ) -> (Self, Vec<u8>, Vec<u8>) {
        let mut d = Recorded::new(session);
        let out = p.connect(d.now);
        let (write, reply) = d
            .run(p, out, stop)
            .expect("the write asked for before READY");
        (d, write, reply)
    }

    /// Answers `out`'s writes as recorded, delivering the replies at their recorded delays and
    /// ticking through the protocol's deadlines, until a write `stop` picks. That write goes
    /// unanswered: it is returned, at `self.now`, with its recorded reply (the notifications after
    /// it, joined). With no such write, runs to READY and returns None.
    fn run(
        &mut self,
        p: &mut Traced,
        mut out: Output,
        stop: impl Fn(&[u8]) -> bool,
    ) -> Option<(Vec<u8>, Vec<u8>)> {
        loop {
            self.events.extend(out.events);
            for w in out.writes {
                let recorded: Vec<(u64, Vec<u8>)> = self
                    .responder
                    .answer(&w)
                    .map(|(tx, rx)| {
                        rx.into_iter()
                            .map(|e| (e.time_ms.saturating_sub(tx), e.data))
                            .collect()
                    })
                    .unwrap_or_default();
                if stop(&w) {
                    assert!(self.pending.is_empty(), "an earlier reply is still coming");
                    return Some((w, recorded.into_iter().flat_map(|(_, d)| d).collect()));
                }
                for (delay, data) in recorded {
                    self.order += 1;
                    self.pending
                        .push(Reverse((self.now + delay, self.order, data)));
                }
            }
            assert_ne!(p.state(), State::Failed, "the recorded handshake failed");
            if p.state() == State::Ready && self.pending.is_empty() {
                return None;
            }
            let next = self.pending.peek().map(|Reverse((t, _, _))| *t);
            out = match (next, p.next_deadline()) {
                (Some(t), d) if d.is_none_or(|d| t <= d) => {
                    let Reverse((when, _, data)) = self.pending.pop().unwrap();
                    self.now = self.now.max(when);
                    p.receive(&data, self.now)
                }
                (_, Some(d)) => {
                    self.now = self.now.max(d);
                    p.tick(self.now)
                }
                _ => panic!("the handshake stalled"),
            };
        }
    }
}

/// How the link hands the device's bytes over, as the web SDK's scripted links do.
#[derive(Debug, Clone, Copy)]
enum Link {
    /// One notification per message.
    Ble,
    /// A byte stream, read 3 bytes at a time.
    ByteStream,
}

impl Link {
    fn chunks(self, message: &[u8]) -> Vec<Vec<u8>> {
        match self {
            Link::Ble => vec![message.to_vec()],
            Link::ByteStream => message.chunks(3).map(<[u8]>::to_vec).collect(),
        }
    }
}

/// Delivers one message as `link` carries it, a chunk a millisecond from `t`; returns everything
/// produced and the time of the last chunk.
fn deliver(p: &mut Traced, link: Link, message: &[u8], t: u64) -> (Output, u64) {
    let mut all = Output::default();
    let mut now = t;
    for (i, chunk) in link.chunks(message).into_iter().enumerate() {
        now = t + i as u64;
        let out = p.receive(&chunk, now);
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    }
    (all, now)
}

// --- After a stop (stop-stray-ack.test.ts) ------------------------------------------------------

#[test]
fn reads_asked_for_straight_after_the_stop_go_once_the_stop_is_acked() {
    // The web SDK's device holds the stop's ACK until the next command is written, which makes a
    // slow ACK deterministic: its client writes that command without waiting. Here nothing is
    // written until the stop's ACK has come, so the reads asked for meanwhile wait, and the ACK
    // can only be the stop's.
    for link in [Link::Ble, Link::ByteStream] {
        let mut p = match link {
            Link::Ble => Traced::new("websdk_reads_asked_while_stopping"),
            Link::ByteStream => Traced::untraced(),
        };
        let mut seen = Vec::new();
        let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
        p.start_streaming(t0);
        deliver(&mut p, link, &ACK, t0 + 20);
        assert_eq!(p.state(), State::Streaming);

        let stop = t0 + 1000;
        assert_eq!(
            p.stop_streaming(stop).writes,
            vec![vec![STOP_STREAMING_COMMAND]]
        );
        // In the same turn as the stop: nothing is written before its ACK.
        assert!(p.read_status(stop).is_empty(), "{:?}", link);
        assert!(p.read_battery(stop).is_empty(), "{:?}", link);
        assert_eq!(
            p.next_deadline(),
            Some(stop + DEFAULT_TIMEOUT_MS),
            "{:?}: only the stop's timeout",
            link
        );

        let (out, now) = deliver(&mut p, link, &ACK, stop + 40);
        assert_eq!(out.events, vec![Event::StateChanged(State::Ready)]);
        assert!(out.writes.is_empty());
        assert!(
            p.next_deadline().is_some_and(|d| d <= now),
            "{:?}: the status read is due",
            link
        );
        assert_eq!(p.tick(now).writes, vec![vec![GET_STATUS_COMMAND]]);
        // Docked, sensing, RTC set, SD logging and an SD card in; then USB plugged in.
        let reply = with_crc(&[0xFF, 0x8A, 0x71, 0x2F, 0x01]);
        let (out, _) = deliver(&mut p, link, &reply, now + 30);
        let s = statuses(&out);
        assert_eq!(s.len(), 1, "{:?}: {:?}", link, out.events);
        assert!(s[0].docked && s[0].sensing && s[0].sd_logging);
        assert_eq!(s[0].usb_plugged_in, Some(true));
        seen.extend(out.events);

        // The battery read waits out the stop too, and goes within a second of being asked for.
        let due = p.next_deadline().unwrap();
        assert!(due <= stop + 1000, "{:?}", link);
        assert_eq!(p.tick(due).writes, vec![vec![GET_VBATT_COMMAND]]);
        let reply = with_crc(&[0xFF, 0x8A, 0x94, 0x00, 0x08, 0x00]);
        let (out, _) = deliver(&mut p, link, &reply, due + 30);
        let b = batteries(&out);
        assert_eq!(b.len(), 1, "{:?}: {:?}", link, out.events);
        assert_eq!((b[0].adc, b[0].charger_status), (0x0800, 0x00));
        seen.extend(out.events);

        assert!(
            !seen
                .iter()
                .any(|e| matches!(e, Event::Error(_) | Event::Discarded(_))),
            "{:?}: {:?}",
            link,
            seen
        );
        assert_eq!(p.state(), State::Ready);
    }
}

#[test]
fn a_stop_whose_ack_never_comes_fails_the_protocol_and_the_reads_asked_meanwhile_never_go() {
    // The web SDK's scripted device ACKs the stop only once the next command is written. With
    // the reads waiting for that ACK, that device never sends it: the stop times out. (The Java
    // driver does not wait for this ACK: it takes the first byte after the stop as the stream's
    // end, waits 400 ms and clears its buffer, ShimmerBluetooth.java:698-700 and 790-813. The
    // firmware does ACK the stop, and here a stop not acknowledged is a device in an unknown
    // state, so the protocol fails.)
    let mut p = Traced::new("websdk_stop_unacknowledged");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_streaming(t0);
    p.receive(&ACK, t0 + 20);
    let stop = t0 + 1000;
    p.stop_streaming(stop);
    p.read_status(stop);
    p.read_battery(stop);

    assert_eq!(
        p.next_deadline(),
        Some(stop + DEFAULT_TIMEOUT_MS),
        "only the stop's timeout"
    );
    assert!(p.tick(stop + DEFAULT_TIMEOUT_MS - 1).is_empty());

    let out = p.tick(stop + DEFAULT_TIMEOUT_MS);

    assert_eq!(
        errors(&out),
        vec!["no ACK to STOP_STREAMING within 2000 ms"]
    );
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
    assert_eq!(p.next_deadline(), None);
}

// --- A link lost with a command pending (link-reset-pending-ack.test.ts, both) -------------------

/// A protocol whose link is about to drop with a command pending: the time, and the bytes the
/// old link's transport may still deliver after the drop (the rest of that command's reply).
fn pending(case: &str) -> (Traced, u64, Vec<u8>) {
    let mut p = Traced::untraced();
    let until = |op: u8, address: Option<[u8; 2]>| {
        move |w: &[u8]| opcode(w) == op && address.is_none_or(|a| w[2..4] == a)
    };
    let streaming = |p: &mut Traced| {
        let t0 = handshake(p, SHIMMER3R_SESSION, START_MS);
        p.start_streaming(t0);
        p.receive(&ACK, t0 + 20);
        assert_eq!(p.state(), State::Streaming);
        t0 + 20
    };
    match case {
        "settling a device left streaming" => {
            p.connect(START_MS);
            let stream = [0x00, 0x12, 0x34, 0x56];
            assert_eq!(
                p.receive(&stream, START_MS + 10).writes,
                vec![vec![STOP_STREAMING_COMMAND]]
            );
            (p, START_MS + 50, [&stream[..], &ACK].concat())
        }
        "GET_FW_VERSION unanswered" => {
            let (d, _, reply) =
                Recorded::connect_until(SHIMMER3R_SESSION, &mut p, until(GET_FW_VERSION, None));
            (p, d.now + 20, reply)
        }
        "GET_INFOMEM's second chunk, half answered" => {
            let (d, _, reply) = Recorded::connect_until(
                SHIMMER3_SESSION,
                &mut p,
                until(GET_INFOMEM, Some([0x80, 0x00])),
            );
            let half = reply.len() / 2;
            assert!(p.receive(&reply[..half], d.now + 30).is_empty());
            (p, d.now + 40, reply[half..].to_vec())
        }
        "GET_CALIB_DUMP's second chunk" => {
            let (d, _, reply) = Recorded::connect_until(
                SHIMMER3_SESSION,
                &mut p,
                until(GET_CALIB_DUMP, Some([0x80, 0x00])),
            );
            (p, d.now + 20, reply)
        }
        "GET_PRESSURE_CALIBRATION_COEFFICIENTS" => {
            let (d, _, reply) = Recorded::connect_until(
                SHIMMER3_SESSION,
                &mut p,
                until(GET_PRESSURE_COEFFICIENTS, None),
            );
            (p, d.now + 20, reply)
        }
        "INQUIRY, its ACK only" => {
            let (d, _, reply) =
                Recorded::connect_until(SHIMMER3_SESSION, &mut p, until(INQUIRY, None));
            assert!(p.receive(&reply[..1], d.now + 30).is_empty());
            (p, d.now + 40, reply[1..].to_vec())
        }
        "GET_STATUS while READY, its ACK only" => {
            let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
            assert_eq!(
                p.read_status(t0 + 100).writes,
                vec![vec![GET_STATUS_COMMAND]]
            );
            let reply = with_crc(&[0xFF, 0x8A, 0x71, 0x24, 0x01]);
            assert!(p.receive(&reply[..1], t0 + 130).is_empty());
            (p, t0 + 140, reply[1..].to_vec())
        }
        "START_STREAMING" => {
            let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
            assert_eq!(
                p.start_streaming(t0).writes,
                vec![vec![START_STREAMING_COMMAND]]
            );
            (p, t0 + 20, ACK.to_vec())
        }
        "STOP_STREAMING" => {
            let t = streaming(&mut p);
            p.stop_streaming(t + 1000);
            (p, t + 1020, ACK.to_vec())
        }
        "the data-rate test's stop" => {
            let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
            p.start_data_rate_test(100, t0);
            let packets: Vec<u8> = (0u32..4)
                .flat_map(|c| {
                    let c = c.to_le_bytes();
                    [0xA5, c[0], c[1], c[2], c[3]]
                })
                .collect();
            p.receive(&[&ACK[..], &packets].concat(), t0 + 20);
            assert_eq!(p.tick(t0 + 120).writes, vec![vec![0xA4, 0x00]]);
            (p, t0 + 160, ACK.to_vec())
        }
        _ => unreachable!("{}", case),
    }
}

#[test]
fn a_link_lost_with_a_command_pending_leaves_nothing_to_fire_or_answer() {
    // The web SDK's cases share one client across links, so a command stranded by the drop could
    // take the next link's ACK and reply. Here the next link gets a protocol object of its own;
    // what the old one must do is let the command go at the drop: no timeout, write or error
    // later, and the old transport's late bytes and late disconnect ignored.
    for case in [
        "settling a device left streaming",
        "GET_FW_VERSION unanswered",
        "GET_INFOMEM's second chunk, half answered",
        "GET_CALIB_DUMP's second chunk",
        "GET_PRESSURE_CALIBRATION_COEFFICIENTS",
        "INQUIRY, its ACK only",
        "GET_STATUS while READY, its ACK only",
        "START_STREAMING",
        "STOP_STREAMING",
        "the data-rate test's stop",
    ] {
        let (mut p, t, late) = pending(case);

        let out = p.link_lost("dropped", t);

        assert!(out.writes.is_empty(), "{}", case);
        assert!(errors(&out).is_empty(), "{}: {:?}", case, out.events);
        let n = out.events.len();
        assert!(n >= 2, "{}", case);
        assert_eq!(
            out.events[n - 2..],
            [
                Event::LinkLost("dropped".into()),
                Event::StateChanged(State::Disconnected)
            ],
            "{}",
            case
        );
        if case == "the data-rate test's stop" {
            // It measured for its whole duration, but the device's stop never came: the
            // figures, not complete (the web SDK's client resolves the test).
            match &out.events[0] {
                Event::DataRateResult {
                    rate,
                    complete,
                    message,
                } => {
                    assert!(!complete);
                    assert_eq!((rate.elapsed_ms, rate.packets), (100, 4));
                    assert!(message.starts_with("the link was lost; before that, "));
                }
                e => panic!("{:?}", e),
            }
        } else {
            assert_eq!(n, 2, "{}: {:?}", case, out.events);
        }
        assert_eq!(p.state(), State::Disconnected, "{}", case);
        assert_eq!(p.next_deadline(), None, "{}", case);
        assert!(p.receive(&late, t + 10).is_empty(), "{}: late bytes", case);
        assert!(p.tick(t + 10_000).is_empty(), "{}: nothing fires", case);
        // Nothing is written to the dropped link, whatever the host asks.
        assert!(p.start_streaming(t + 10_010).is_empty(), "{}", case);
        assert!(p.stop_streaming(t + 10_020).is_empty(), "{}", case);
        assert!(
            p.start_data_rate_test(1000, t + 10_030).is_empty(),
            "{}",
            case
        );
        assert!(p.set_sampling_rate(51.2, t + 10_040).is_empty(), "{}", case);
        assert!(p.read_battery(t + 10_050).is_empty(), "{}", case);
        assert!(p.read_status(t + 10_060).is_empty(), "{}", case);
        assert!(p.link_lost("late", t + 10_070).is_empty(), "{}: once", case);
    }
    // The next link's protocol starts from nothing, and gets the device ready on its own.
    let mut next = Traced::untraced();
    handshake(&mut next, SHIMMER3R_SESSION, START_MS + 60_000);
    assert_eq!(next.state(), State::Ready);
}

#[test]
fn a_reply_completed_by_the_last_chunk_before_the_drop_is_reported_with_that_chunk_only() {
    // The web SDK delivered such a result after the next link had begun. Here a call's events come
    // back with the call: the reply's are in the receive's output, and the drop adds only its own.
    let lost_only = |out: &Output| {
        out.events
            == [
                Event::LinkLost("dropped".into()),
                Event::StateChanged(State::Disconnected),
            ]
    };

    // The firmware version (Shimmer3R): taken, and the next handshake command written.
    let mut p = Traced::untraced();
    let (d, _, reply) =
        Recorded::connect_until(SHIMMER3R_SESSION, &mut p, |w| opcode(w) == GET_FW_VERSION);
    let out = p.receive(&reply, d.now + 20);
    assert_eq!(out.writes, vec![vec![GET_DAUGHTER_CARD_ID, 0x03, 0x00]]);
    assert!(lost_only(&p.link_lost("dropped", d.now + 20)));
    assert!(p.tick(d.now + 10_000).is_empty());

    // A status read (Shimmer3R), its reply after its ACK.
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.read_status(t0 + 100);
    let reply = with_crc(&[0xFF, 0x8A, 0x71, 0x24, 0x01]);
    p.receive(&reply[..1], t0 + 130);
    assert_eq!(statuses(&p.receive(&reply[1..], t0 + 135)).len(), 1);
    assert!(lost_only(&p.link_lost("dropped", t0 + 135)));

    // The inquiry (Shimmer3): taken, and SET_RWC written; the device is never INITIALISED.
    let mut p = Traced::untraced();
    let (d, _, reply) = Recorded::connect_until(SHIMMER3_SESSION, &mut p, |w| opcode(w) == INQUIRY);
    let out = p.receive(&reply, d.now + 20);
    assert_eq!(opcode(&out.writes[0]), SET_RWC_COMMAND);
    assert!(lost_only(&p.link_lost("dropped", d.now + 20)));
    assert!(p.receive(&ACK, d.now + 40).is_empty());
    assert_ne!(p.state(), State::Ready);
}

#[test]
fn a_stray_inquiry_response_byte_ahead_of_an_ack_is_dropped_not_framed() {
    // A 0x02 that leaked from a stream, and what follows it, ahead of the ACK. The web SDK framed
    // it as an INQUIRY_RESPONSE when an inquiry was awaited, taking 9 + count bytes and the ACK
    // with them. Here a reply is read only from its ACK on, so the bytes before it are dropped:
    // with the inquiry itself awaited, and with only an ACK awaited.
    for stray in [
        vec![0x02, 0, 0, 0, 0, 0, 0, 3, 0, 0xAA, 0xBB], // three channels
        vec![0x02, 0, 0, 0, 0, 0, 0, 129, 0, 0],        // more channels than there are
    ] {
        let mut p = Traced::untraced();
        let (mut d, _, reply) =
            Recorded::connect_until(SHIMMER3_SESSION, &mut p, |w| opcode(w) == INQUIRY);
        d.now += 30;

        let out = p.receive(&[&stray[..], &reply].concat(), d.now);

        assert_eq!(
            discarded(&out),
            vec![format!("{} unexpected byte(s) dropped", stray.len())]
        );
        assert_eq!(opcode(&out.writes[0]), SET_RWC_COMMAND);
        assert!(d.run(&mut p, out, |_| false).is_none());
        assert_eq!(
            p.model().channel_ids.len(),
            10,
            "the recorded unit's channels"
        );

        p.start_streaming(d.now + 100);
        let out = p.receive(&[&stray[..], &ACK].concat(), d.now + 120);
        assert_eq!(p.state(), State::Streaming);
        assert_eq!(
            discarded(&out),
            vec![format!("{} unexpected byte(s) dropped", stray.len())]
        );
    }
}

// --- How replies are framed and read (shimmer3/protocol.test.ts) --------------------------------

/// A Shimmer3 brought through its recorded handshake, with `inquiry` (INQUIRY_RESPONSE, without
/// its ACK and checksum) in place of its own reply, to READY.
fn shimmer3_with_inquiry(inquiry: &[u8]) -> (Traced, Recorded) {
    let mut p = Traced::untraced();
    let (mut d, _, _) = Recorded::connect_until(SHIMMER3_SESSION, &mut p, |w| opcode(w) == INQUIRY);
    d.now += 30;
    let out = p.receive(&with_crc(&[&[0xFF], inquiry].concat()), d.now);
    assert!(d.run(&mut p, out, |_| false).is_none());
    (p, d)
}

#[test]
fn a_shimmer3_inquiry_reply_is_read_with_its_four_config_bytes() {
    // Its channel count is at index 7 (with the 0x02), not at 10 as a Shimmer3R's: read at 10,
    // this reply would declare 0x0A channels.
    let (p, d) = shimmer3_with_inquiry(&SHIMMER3_INQUIRY);
    let m = p.model();
    assert_eq!(m.sampling_rate, 51.2);
    assert_eq!(m.gsr_range, 2);
    assert_eq!(m.channel_ids, vec![0x0A, 0x0B, 0x0C]);
    assert_eq!(
        m.packet_size,
        3 + 3 * 2,
        "the timestamp, then three 2-byte channels"
    );
    let names: Vec<&str> = p.channels().iter().map(|c| c.name).collect();
    assert!(names.contains(&"Gyro_X") && !names.contains(&"Accel_LN_X"));
    assert!(initialised(&d.events)[0].ends_with("51.2 Hz, packet size 9"));

    // No channels at all is a configuration too, and not a reply cut short.
    let (p, d) = shimmer3_with_inquiry(&[0x02, 0x80, 0x02, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01]);
    assert!(p.model().channel_ids.is_empty());
    assert!(initialised(&d.events)[0].ends_with("51.2 Hz, packet size 3"));
}

#[test]
fn an_inquiry_reply_cut_short_is_waited_for_and_never_read_as_fewer_channels() {
    // The web SDK rejects a buffer too short for its header or for the channels it declares,
    // where it once read zero channels. Here a reply's length comes from its channel count, so a
    // reply in pieces is waited for, before its count arrives and after, and read whole.
    let reply = with_crc(&[&[0xFF], &SHIMMER3_INQUIRY[..]].concat());
    let mut p = Traced::untraced();
    let (mut d, _, _) = Recorded::connect_until(SHIMMER3_SESSION, &mut p, |w| opcode(w) == INQUIRY);
    let asked = d.now;
    // Up to the channel count, the count, then all but the last channel and the checksum.
    for (i, (from, to)) in [(0, 8), (8, 9), (9, 12)].into_iter().enumerate() {
        let out = p.receive(&reply[from..to], asked + 30 + i as u64);
        assert!(out.is_empty(), "{}..{}: {:?}", from, to, out.events);
    }
    assert!(p.receive(&[], asked + 40).is_empty());
    let out = p.receive(&reply[12..], asked + 50);
    assert_eq!(opcode(&out.writes[0]), SET_RWC_COMMAND);
    d.now = asked + 50;
    assert!(d.run(&mut p, out, |_| false).is_none());
    assert_eq!(p.model().channel_ids, vec![0x0A, 0x0B, 0x0C]);

    // A reply that declares three channels and carries two, then its checksum, is short for good:
    // the checksum is read as the third channel, and the byte still missing never comes. The
    // handshake fails at the inquiry's timeout rather than go on with a channel list cut short.
    let short = with_crc(&[&[0xFF], &SHIMMER3_INQUIRY[..11]].concat());
    let mut p = Traced::new("websdk_inquiry_reply_cut_short");
    let (d, _, _) = Recorded::connect_until(SHIMMER3_SESSION, &mut p, |w| opcode(w) == INQUIRY);
    assert!(p.receive(&short, d.now + 30).is_empty());
    assert_eq!(p.next_deadline(), Some(d.now + DEFAULT_TIMEOUT_MS));

    let out = p.tick(d.now + DEFAULT_TIMEOUT_MS);

    assert_eq!(errors(&out), vec!["no response to INQUIRY within 2000 ms"]);
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn an_in_stream_reply_of_a_kind_this_host_never_asks_for_is_dropped_and_the_reply_behind_it_read() {
    // 0x88 answers GET_DIR, which the host never sends; 0xC5 and 0xC6 are SD-transfer frames.
    // The web SDK resyncs past them. Here the frame is dropped up to its opcode and said, and the
    // ACK of the reply awaited behind it still found. (After [ACK][0x8A] the next byte is read as
    // the opcode whatever it is, as the Java driver's processInstreamResponse reads it,
    // ShimmerBluetooth.java:1105-1107, so a 0xFF there is not resynced.)
    for sub in [0x88, 0xC5, 0xC6, 0x00] {
        let mut p = Traced::untraced();
        p.connect(START_MS);
        assert_eq!(
            p.tick(START_MS + SETTLE_MS).writes,
            vec![vec![GET_SHIMMER_VERSION]]
        );

        let out = p.receive(
            &[0xFF, 0x8A, sub, 0xFF, 0x25, 0x03],
            START_MS + SETTLE_MS + 20,
        );

        assert_eq!(
            discarded(&out),
            vec![format!(
                "in-stream response 0x{:02X} dropped while GET_SHIMMER_VERSION's reply was awaited",
                sub
            )]
        );
        assert_eq!(out.writes, vec![vec![GET_FW_VERSION]]);
    }
}

fn model(hardware: u8, firmware: [u8; 6]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    m.apply_firmware_version(&firmware);
    m
}

/// LogAndStream (firmware ID 3) at major.minor.internal.
fn logandstream(major: u16, minor: u8, internal: u8) -> [u8; 6] {
    let [lo, hi] = major.to_le_bytes();
    [3, 0, lo, hi, minor, internal]
}

#[test]
fn the_version_replies_and_the_firmware_gates_read_as_the_java_driver_reads_them() {
    // FW_VERSION_RESPONSE: the identifier and the major version LE16, then minor and internal.
    let m = model(3, [3, 0, 0, 0, 15, 4]);
    assert_eq!((m.firmware_identifier, m.firmware_version), (3, (0, 15, 4)));
    assert_eq!(m.firmware_version_text(), "LogAndStream v0.15.004");
    assert_eq!(
        model(10, [3, 0, 0x02, 0x01, 0, 0]).firmware_version.0,
        0x0102
    );

    // A Shimmer3 or a Shimmer3R; never a Shimmer2R (2).
    assert!(model(3, logandstream(1, 1, 3)).is_supported_hardware());
    assert!(model(10, logandstream(1, 1, 3)).is_supported_hardware());
    assert!(!model(2, logandstream(1, 1, 3)).is_supported_hardware());

    // A Shimmer3 from LogAndStream v1.01.003, compared major first; a Shimmer3R on every release.
    // The web SDK gates the battery and status reads at LogAndStream v0.5.9 and v0.5.2; every
    // firmware let through here is past both, and runs checksums (version code 8 or more), except
    // a Shimmer3R before v1.00.011, which turns them off whenever streaming stops (tests/
    // websdk_framing.rs): there the library, unlike the Java driver, does not ask for them.
    for (hardware, (major, minor, internal), accepted, checksums) in [
        (3, (1, 1, 3), true, true),
        (3, (1, 1, 5), true, true),
        (3, (2, 0, 0), true, true),
        (3, (1, 0, 99), false, false),
        (3, (0, 16, 0), false, false),
        (10, (0, 0, 1), true, false),
        (10, (1, 0, 10), true, false),
        (10, (1, 0, 11), true, true),
    ] {
        let m = model(hardware, logandstream(major, minor, internal));
        assert_eq!(
            m.unsupported_firmware().is_none(),
            accepted,
            "{}",
            m.firmware_version_text()
        );
        if accepted {
            assert_eq!(
                m.is_bt_crc_mode_supported(),
                checksums,
                "{}",
                m.firmware_version_text()
            );
        }
    }
    // Other firmware, BtStream (1) or SDLog (2), whatever its version: the Java driver never asks
    // SDLog for its status or battery either.
    for id in [1, 2] {
        let why = model(3, [id, 0, 0, 0, 22, 0])
            .unsupported_firmware()
            .unwrap();
        assert!(why.ends_with("is not LogAndStream"), "{}", why);
    }
}

#[test]
fn the_firmware_version_code_takes_each_rung_at_the_java_threshold() {
    // ShimmerVerObject's ladder, for LogAndStream, the only firmware the library takes (the web
    // SDK's BtStream and SDLog rungs are for firmware refused above).
    for (hardware, (major, minor, internal), code) in [
        (3, (0, 16, 6), 9),
        (3, (0, 16, 5), 8),
        (3, (0, 13, 7), 8),
        (3, (0, 13, 6), 7),
        (3, (0, 6, 5), 7),
        (3, (1, 1, 3), 9),
        (10, (0, 0, 1), 8),
        (3, (0, 0, 1), -1), // a Shimmer3R rung, on a Shimmer3
        (3, (0, 0, 0), -1),
    ] {
        let m = model(hardware, logandstream(major, minor, internal));
        assert_eq!(
            m.firmware_version_code,
            code,
            "hardware {} {}",
            hardware,
            m.firmware_version_text()
        );
    }
}

/// A Shimmer3's model after an inquiry listing `ids` (at 51.2 Hz, with the web SDK's config word).
fn shimmer3_channels(ids: &[u8]) -> DeviceModel {
    let mut m = model(3, logandstream(1, 1, 3));
    let mut inquiry = vec![0x80, 0x02, 0x00, 0x00, 0x00, 0x05, ids.len() as u8, 0x01];
    inquiry.extend_from_slice(ids);
    m.apply_inquiry(&inquiry);
    m
}

fn calibrated_names(m: &DeviceModel) -> Vec<&'static str> {
    m.channels()
        .iter()
        .filter(|c| c.format == Format::Calibrated)
        .map(|c| c.name)
        .collect()
}

#[test]
fn a_shimmer3_channel_list_sets_the_packet_layout_as_the_java_driver_does() {
    // Packet sizes here leave out the 0x00 header byte, which the web SDK's frame sizes count.
    // Every supported Shimmer3 firmware sends the 3-byte timestamp.
    let m = shimmer3_channels(&[0x00, 0x01, 0x02, 0x1C]);
    assert_eq!(m.packet_size, 3 + 3 * 2 + 2, "accel LN and GSR");
    let names = calibrated_names(&m);
    assert!(names.contains(&"Accel_LN_X") && names.contains(&"GSR_Skin_Conductance"));

    // BMPX80 temperature, 2 bytes big-endian, then pressure, 3 (bmpX80.h, BMPX80_PACKET_SIZE).
    assert_eq!(
        shimmer3_channels(&[0x1A, 0x1B, 0x1C]).packet_size,
        3 + 2 + 3 + 2
    );

    // The expansion ADCs, by the Shimmer3's names rather than the Shimmer3R's.
    let m = shimmer3_channels(&[0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x13]);
    assert_eq!(m.packet_size, 3 + 6 * 2);
    let adcs: Vec<&str> = calibrated_names(&m)
        .into_iter()
        .filter(|n| n.contains("_Exp_"))
        .collect();
    assert_eq!(
        adcs,
        [
            "Ext_Exp_A7",
            "Ext_Exp_A6",
            "Ext_Exp_A15",
            "Int_Exp_A1",
            "Int_Exp_A12",
            "Int_Exp_A14"
        ]
    );

    // The web SDK sizes 0x17-0x19 (the alternative mag) on a Shimmer3 too, but the Java driver
    // sizes them only on a Shimmer3R (ShimmerObject.interpretDataPacketFormat): on a Shimmer3 they
    // take no bytes. The battery and the bridge amplifier take two each.
    let m = shimmer3_channels(&[0x03, 0x17, 0x18, 0x19, 0x27, 0x28]);
    assert_eq!(m.packet_size, 3 + 2 + 2 + 2);
    assert!(calibrated_names(&m).contains(&"Battery"));

    // A channel ID nobody describes takes two bytes, as Java's u12 fallback, so the channels after
    // it stay where the firmware put them.
    let m = shimmer3_channels(&[0x00, 0x3F, 0x1C]);
    assert_eq!(m.packet_size, 3 + 2 + 2 + 2);
}

// --- Identity reads (identity-reads.test.ts) -----------------------------------------------------

#[test]
fn the_expansion_board_is_read_as_three_bytes_at_offset_zero_however_its_reply_is_split() {
    // The web SDK's readSrBoard, which the handshake does: GET_DAUGHTER_CARD_ID for 3 bytes at
    // offset 0. Its reply carries its own length, so 2-byte reads (an unframed serial link) are
    // reassembled. A page erased (0xFF) or never written (0x00) names no board.
    for (board, hardware) in [
        ([31, 10, 0], "Shimmer3R IMU (SR31-10-0)"),
        ([0xFF, 0xFF, 0xFF], "Shimmer3R"),
        ([0x00, 0x00, 0x00], "Shimmer3R"),
    ] {
        let mut p = Traced::untraced();
        let (mut d, write, _) = Recorded::connect_until(SHIMMER3R_SESSION, &mut p, |w| {
            opcode(w) == GET_DAUGHTER_CARD_ID
        });
        assert_eq!(write, vec![GET_DAUGHTER_CARD_ID, 0x03, 0x00]);

        let reply = [0xFF, 0x65, 0x03, board[0], board[1], board[2]];
        let mut out = Output::default();
        for (i, chunk) in reply.chunks(2).enumerate() {
            out = p.receive(chunk, d.now + 20 + i as u64);
        }
        assert_eq!(out.writes, vec![vec![SET_CRC, 0x01]], "{:?}", board);
        d.now += 22;
        assert!(d.run(&mut p, out, |_| false).is_none());

        assert_eq!(p.model().expansion_board, board);
        assert!(
            initialised(&d.events)[0].starts_with(&format!("{}, LogAndStream", hardware)),
            "{:?}",
            d.events
        );
    }
}

// --- Setting the clock (rwc.test.ts) ------------------------------------------------------------

#[test]
fn the_clock_is_set_last_in_the_handshake_with_the_time_it_is_sent() {
    // SET_RWC and the PC's time in 32768 Hz ticks, 8 bytes LSB first, truncated as the Java
    // driver's UtilShimmer.convertMilliSecondsToShimmerRtcDataBytesLSB (and the web SDK's
    // msToRtcBytesLE) truncate them.
    assert_eq!(
        rtc_bytes(1754820000123),
        [0xBE, 0x0F, 0xD0, 0x36, 0x4C, 0x34, 0x00, 0x00],
        "57501941764030.464 ticks"
    );

    // Stamped when it is written, as the Java driver stamps it, not when it was queued (with the
    // rest of the handshake, once the expansion board was known).
    let mut p = Traced::untraced();
    let (mut d, _, reply) =
        Recorded::connect_until(SHIMMER3R_SESSION, &mut p, |w| opcode(w) == SET_CRC);
    let queued = d.now;
    d.now += 30;
    let out = p.receive(&reply, d.now);
    let (write, _) = d
        .run(&mut p, out, |w| opcode(w) == SET_RWC_COMMAND)
        .unwrap();
    let sent = d.now;
    assert!(sent > queued);
    assert_eq!(write.len(), 9);
    assert_eq!(write[1..], rtc_bytes(sent));

    // The handshake's last command: READY once its ACK is in, checksum and all.
    assert!(p.receive(&ACK[..1], sent + 30).is_empty());
    let out = p.receive(&ACK[1..], sent + 31);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(initialised(&out.events).len(), 1);
}

// --- Not ported -----------------------------------------------------------------------------------
//
// stop-stray-ack.test.ts: the status read after stopStreamingAndLogging (no start or stop of
// streaming and logging, START_SDBT/STOP_SDBT); readFwVersion after a stop (no version reads
// outside the handshake; a late ACK taken for the next command's is covered in tests/protocol.rs);
// the status width still to learn after a stop (the handshake reads both versions before READY).
//
// link-reset-pending-ack.test.ts (Shimmer3R): writes still pending in the transport at the reset,
// and status or onInquiry callbacks that reconnect or disconnect mid-operation (TypeScript: the
// library does no I/O and calls nothing back); setSensors, ExG presets and registers, separate
// calibration groups, calibration-dump writes, InfoMem writes other than the sampling rate's (see
// tests/config_write.rs), SD listing and file reads, the factory test, and on-demand pressure
// calibration and version reads (features the library lacks); the next link's state, its status
// pushes and its version cache (one protocol object per link, so nothing carries over). An
// in-stream read lost with its link while streaming is tests/websdk_status_battery.rs's.
//
// link-reset-pending-ack.test.ts (Shimmer3): the same, and setSamplingRate's or setGSRRange's ACK
// stranded (no GSR range command; a sampling-rate write lost with its link is
// tests/config_write.rs), a callback that ends the link mid-parse (a chunk's events all come back
// from its receive call), the stream start's anchor and warnings (TypeScript), and disconnect()
// against a slow port close (the host owns the transport).
//
// shimmer3r/protocol.test.ts: all 12 test the SDK's byte helpers (u16le, sign24, hex2,
// concatU8...), TypeScript utilities with no counterpart; decoding is held to the Java driver's
// output in tests/replay.rs and tests/calibration.rs.
//
// shimmer3/protocol.test.ts: the inquiry decoder's headerless form and its result's shape, the
// schema's generation, trusted and assumed flags, and the problem sink (TypeScript API); 16-bit
// timestamps before LogAndStream v0.5.4 and BtStream (firmware the library refuses); the
// SAMPLING_RATE, calibration-group, RWC and EXG_REGS response lengths and the ExG gates (commands
// the library does not send); an unknown response opcode, ACK and NACK lengths, and the in-stream
// status and battery lengths (tests/protocol.rs, tests/status.rs, tests/battery.rs,
// tests/data_rate.rs and tests/config_write.rs); a status push framed whole so that the ACK
// behind it survives (the same bytes as tests/websdk_status_battery.rs's push during the
// handshake).
//
// identity-reads.test.ts: the eight readBtModuleVersion cases (no GET_BT_VERSION_STR).
//
// rwc.test.ts: the three getRtcTime cases (no GET_RWC); setRtcTime with a non-finite time (the
// library takes the time as an integer, and sets the clock only in the handshake).
