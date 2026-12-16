//! The data-rate test (SET_DATA_RATE_TEST) on a Shimmer3R brought to READY by its recorded
//! handshake, which leaves the session with one checksum byte, so every ACK here is 0xFF 0xF4.
//! The cases are those that the protocol (rather than the framer, see src/framing.rs) decides. Each test also keeps its calls and their output as a
//! conformance trace, under its own name.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::{
    DataRate, Event, Output, DATA_RATE_PROGRESS_MS, DATA_RATE_QUIET_MS, DEFAULT_TIMEOUT_MS,
    SETTLE_MS, STATUS_READ_PERIOD_MS,
};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
const START: [u8; 2] = [0xA4, 0x01];
const STOP: [u8; 2] = [0xA4, 0x00];

fn test_packet(counter: u32) -> [u8; 5] {
    let c = counter.to_le_bytes();
    [0xA5, c[0], c[1], c[2], c[3]]
}

fn test_packets(first: u32, count: u32) -> Vec<u8> {
    (first..first + count).flat_map(test_packet).collect()
}

/// A Shimmer3R, READY: the protocol and the time.
fn ready(trace: &str) -> (Traced, u64) {
    let mut p = if trace.is_empty() {
        Traced::untraced()
    } else {
        Traced::new(trace)
    };
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    (p, t)
}

/// Delivers each chunk at its time, ticking whenever a deadline comes first, then ticks through
/// every deadline up to `until`. Returns everything produced.
fn run(p: &mut Traced, chunks: Vec<(u64, Vec<u8>)>, until: u64) -> Output {
    let mut all = Output::default();
    let mut add = |out: Output| {
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    };
    for (t, data) in chunks {
        while let Some(d) = p.next_deadline().filter(|&d| d <= t) {
            add(p.tick(d));
        }
        add(p.receive(&data, t));
    }
    while let Some(d) = p.next_deadline().filter(|&d| d <= until) {
        add(p.tick(d));
    }
    all
}

/// `bytes` cut into `size`-byte notifications, the first at `first` and one every `every` ms.
fn notifications(bytes: &[u8], size: usize, first: u64, every: u64) -> Vec<(u64, Vec<u8>)> {
    bytes
        .chunks(size)
        .enumerate()
        .map(|(i, c)| (first + every * i as u64, c.to_vec()))
        .collect()
}

fn progress(out: &Output) -> Vec<DataRate> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::DataRateProgress(rate) => Some(*rate),
            _ => None,
        })
        .collect()
}

fn result(out: &Output) -> (DataRate, bool, String) {
    let results: Vec<_> = out
        .events
        .iter()
        .filter_map(|e| match e {
            Event::DataRateResult {
                rate,
                complete,
                message,
            } => Some((*rate, *complete, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", out.events);
    results[0].clone()
}

fn rate(bytes: u64, elapsed_ms: u64, packets: u64) -> DataRate {
    DataRate {
        bytes,
        elapsed_ms,
        packets,
        missing_packets: 0,
        dropped_bytes: 0,
    }
}

/// A one-second test: the ACK split over two notifications with test packets straight after it,
/// 300 bytes in all, then a stop that cuts packet 62 after three bytes. Returns the output from
/// the start ACK on, and when measuring started.
fn one_second_test(p: &mut Traced, t0: u64, one_byte_at_a_time: bool) -> (Output, u64) {
    let out = p.start_data_rate_test(1000, t0);
    assert_eq!(out.writes, vec![START.to_vec()]);
    assert_eq!(p.state(), State::Testing);

    let started = t0 + 60;
    let stream = test_packets(0, 60);
    let mut chunks = vec![(t0 + 40, vec![ACK[0]])];
    chunks.push((started, [&ACK[1..], &stream[..21]].concat()));
    chunks.extend(notifications(&stream[21..], 47, started + 100, 100));
    // In flight when the stop went out: packets 60 and 61, and three bytes of 62. Then the ACK.
    let tail = [
        test_packets(60, 2),
        test_packet(62)[..3].to_vec(),
        ACK.to_vec(),
    ]
    .concat();
    chunks.push((started + 1030, tail));
    if one_byte_at_a_time {
        chunks = chunks
            .into_iter()
            .flat_map(|(t, c)| c.into_iter().map(move |b| (t, vec![b])))
            .collect();
    }
    (run(p, chunks, started + 1500), started)
}

#[test]
fn a_data_rate_test_measures_the_link_then_hands_it_back() {
    let (mut p, t0) = ready("data_rate_test");

    let (out, started) = one_second_test(&mut p, t0, false);

    let reports = progress(&out);
    assert_eq!(reports.len(), 3, "every {} ms", DATA_RATE_PROGRESS_MS);
    assert_eq!(reports[0], rate(115, 250, 23));
    assert_eq!(
        out.writes,
        vec![STOP.to_vec()],
        "stopped after its duration"
    );
    let (measured, complete, message) = result(&out);
    assert!(complete);
    assert_eq!(
        measured,
        rate(300, 1000, 60),
        "nothing after the stop is counted"
    );
    assert_eq!(
        message,
        "300 bytes in 1000 ms, 0.29 KiB/s: 60 packets, 0 missing, 0 bytes dropped"
    );
    let last_two = &out.events[out.events.len() - 2..];
    assert!(
        matches!(last_two[0], Event::DataRateResult { .. })
            && last_two[1] == Event::StateChanged(State::Ready),
        "the result comes before the link is handed back"
    );
    assert!(
        !out.events.iter().any(|e| matches!(e, Event::Discarded(_))),
        "not one test byte reached the reply parser"
    );
    // Handed back: the next command goes out as usual.
    assert_eq!(
        p.start_streaming(started + 1600).writes,
        vec![vec![0x07]],
        "START_STREAMING"
    );
}

#[test]
fn how_the_test_bytes_are_split_makes_no_difference() {
    let (mut whole, t0) = ready("");
    let (mut split, _) = ready("");

    let (a, _) = one_second_test(&mut whole, t0, false);
    let (b, _) = one_second_test(&mut split, t0, true);

    assert_eq!(result(&b), result(&a));
    assert_eq!(split.state(), State::Ready);
}

#[test]
fn the_stop_ack_waits_for_the_link_to_go_quiet() {
    let (mut p, t0) = ready("");
    p.start_data_rate_test(1000, t0);
    let started = t0 + 60;
    run(&mut p, vec![(started, ACK.to_vec())], started + 1000);
    let stop_ack_at = started + 1030;
    p.receive(
        &[test_packet(0)[..2].to_vec(), ACK.to_vec()].concat(),
        stop_ack_at,
    );

    assert_eq!(p.next_deadline(), Some(stop_ack_at + DATA_RATE_QUIET_MS));
    assert!(p.tick(stop_ack_at + DATA_RATE_QUIET_MS - 1).is_empty());
    assert_eq!(p.state(), State::Testing);
    let out = p.tick(stop_ack_at + DATA_RATE_QUIET_MS);
    assert!(result(&out).1);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_refused_data_rate_test_leaves_the_device_ready() {
    let (mut p, t0) = ready("data_rate_test_refused");
    p.start_data_rate_test(5000, t0);

    // The NACK, with its checksum, in place of the ACK: the device is logging to its SD card.
    let out = p.receive(&[0xFE, crc(&[0xFE])[0]], t0 + 40);

    let (measured, complete, message) = result(&out);
    assert!(!complete);
    assert_eq!(measured, DataRate::default());
    assert!(message.contains("refused"), "{}", message);
    assert!(out.writes.is_empty(), "nothing to stop");
    assert_eq!(p.state(), State::Ready);
    // Nothing pending but keeping the link awake: a status read 5 s after the NACK, the last
    // the link carried.
    assert_eq!(p.next_deadline(), Some(t0 + 40 + STATUS_READ_PERIOD_MS));
}

#[test]
fn a_stop_ack_that_test_data_could_have_made_is_waited_out() {
    let (mut p, t0) = ready("data_rate_test_ambiguous_stop_ack");
    p.start_data_rate_test(500, t0);
    let started = t0 + 50;
    let stream = test_packets(0, 255);
    let mut chunks = vec![(started, [&ACK[..], &stream[..100]].concat())];
    chunks.extend(notifications(&stream[100..], 294, started + 90, 90));
    let out = run(&mut p, chunks, started + 500);
    assert_eq!(out.writes, vec![STOP.to_vec()]);

    // The stop cut packet 255 (A5 FF 00 00 00) after its first byte: the ACK's 0xFF is just
    // what its next byte of data would have been.
    let out = run(
        &mut p,
        vec![(started + 520, vec![0xA5, ACK[0], ACK[1]])],
        started + 2400,
    );
    assert!(out.is_empty(), "not taken for the ACK: {:?}", out.events);
    let out = run(&mut p, vec![], started + 500 + DEFAULT_TIMEOUT_MS);

    assert!(matches!(&out.events[0], Event::Discarded(m) if m.contains("stop")));
    let (measured, complete, message) = result(&out);
    assert!(complete, "the measurement itself was whole");
    assert_eq!(measured, rate(1275, 500, 255));
    assert_eq!(
        message,
        "1275 bytes in 500 ms, 2.49 KiB/s: 255 packets, 0 missing, 0 bytes dropped"
    );
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_link_lost_during_a_data_rate_test_ends_it() {
    let (mut p, t0) = ready("data_rate_test_link_lost");
    p.start_data_rate_test(1000, t0);
    let started = t0 + 30;
    let stream = test_packets(0, 30);
    let chunks = vec![
        (started, [&ACK[..], &stream[..50]].concat()),
        (started + 100, stream[50..].to_vec()),
    ];
    run(&mut p, chunks, started + 299);

    let out = p.link_lost("device switched off", started + 300);

    let (measured, complete, message) = result(&out);
    assert!(!complete);
    assert_eq!(measured, rate(150, 300, 30));
    assert!(message.starts_with("the link was lost; before that, 150 bytes in 300 ms"));
    assert_eq!(out.events[1], Event::LinkLost("device switched off".into()));
    assert_eq!(p.state(), State::Disconnected);
    assert_eq!(p.next_deadline(), None);
}

#[test]
fn a_device_that_does_not_stop_the_data_rate_test_fails_the_protocol() {
    let (mut p, t0) = ready("data_rate_test_device_does_not_stop");
    p.start_data_rate_test(300, t0);
    let started = t0 + 20;
    let mut chunks = vec![
        (started, [&ACK[..], &test_packets(0, 5)[..]].concat()),
        (started + 100, test_packets(5, 5)),
    ];
    // The stop goes out at +300, and the packets keep coming.
    for i in 0..20 {
        chunks.push((started + 350 + 100 * i, test_packets(10 + 5 * i as u32, 5)));
    }

    let out = run(&mut p, chunks, started + 300 + DEFAULT_TIMEOUT_MS);

    let (measured, complete, message) = result(&out);
    assert!(!complete);
    assert_eq!(measured, rate(50, 300, 10));
    assert!(message.starts_with("the device did not stop the data-rate test within 2000 ms"));
    assert!(matches!(
        out.events.last(),
        Some(Event::StateChanged(State::Failed))
    ));
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn an_unanswered_data_rate_test_start_is_stopped_anyway() {
    let (mut p, t0) = ready("data_rate_test_start_unanswered");
    p.start_data_rate_test(1000, t0);

    let out = run(&mut p, vec![], t0 + DEFAULT_TIMEOUT_MS);
    assert_eq!(
        out.writes,
        vec![STOP.to_vec()],
        "in case the device did start"
    );
    assert_eq!(p.state(), State::Testing);
    let out = run(
        &mut p,
        vec![(t0 + DEFAULT_TIMEOUT_MS + 30, ACK.to_vec())],
        t0 + 5000,
    );

    let (measured, complete, message) = result(&out);
    assert!(!complete);
    assert_eq!(measured, DataRate::default());
    assert_eq!(message, "no ACK to SET_DATA_RATE_TEST within 2000 ms");
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_data_rate_test_before_the_handshake_is_refused() {
    let mut p = Traced::new("data_rate_test_before_the_handshake");
    p.connect(START_MS);
    p.tick(START_MS + SETTLE_MS);

    let out = p.start_data_rate_test(1000, START_MS + SETTLE_MS + 10);

    // Refused unsent, with no result of its own, and the handshake goes on (DEV-1694).
    assert_refused_in_state(&out, "start_data_rate_test", State::Connecting);
    assert_eq!(p.state(), State::Connecting);
}
