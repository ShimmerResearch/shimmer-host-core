//! shimmer-web-sdk's data-rate test cases (tests/shimmer3r/data-rate-test.test.ts, origin/main
//! f7c92d7) that tests/data_rate.rs and the framer's own tests (src/framing.rs) do not already
//! cover. As there, a Shimmer3R is brought to READY by its recorded handshake, which leaves the
//! session with one checksum byte, so every ACK here is 0xFF 0xF4, and test packets carry none.
//!
//! The web SDK's client reads a BLE link (bytes in notifications) and a byte-stream link (Classic
//! SPP, which it reframes) by different paths; this core has one path for both, so each case is
//! run with the bytes cut as the web SDK cuts them.

mod common;

use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::framing::DataRateFramer;
use shimmer_logandstream::protocol::{
    DataRate, Event, Output, State, DATA_RATE_QUIET_MS, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND,
};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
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

fn count(out: &Output, matches: fn(&Event) -> bool) -> usize {
    out.events.iter().filter(|e| matches(e)).count()
}

fn is_sample(e: &Event) -> bool {
    matches!(e, Event::Sample(_))
}

fn is_status(e: &Event) -> bool {
    matches!(e, Event::Status(_))
}

fn is_discarded(e: &Event) -> bool {
    matches!(e, Event::Discarded(_))
}

/// A data packet in the recorded Shimmer3R's layout (`size` bytes after the header byte), zeros
/// but for its timestamp, with its checksum.
fn data_packet(size: usize, ticks: u32) -> Vec<u8> {
    let mut packet = vec![0x00];
    packet.extend(&ticks.to_le_bytes()[..3]);
    packet.resize(1 + size, 0);
    packet.push(crc(&packet)[0]);
    packet
}

/// The link is the stream's again: START_STREAMING goes out, and packets decode to samples.
fn streams_as_before(p: &mut Traced, t: u64) {
    assert_eq!(p.start_streaming(t).writes, vec![vec![0x07]]);
    p.receive(&ACK, t + 20);
    assert_eq!(p.state(), State::Streaming);
    let size = p.model().packet_size;
    let bytes: Vec<u8> = [640, 1280, 1920]
        .into_iter()
        .flat_map(|ticks| data_packet(size, ticks))
        .collect();
    let out = p.receive(&bytes, t + 40);
    let ticks: Vec<u32> = out
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.timestamp_ticks),
            _ => None,
        })
        .collect();
    assert_eq!(ticks, [640, 1280, 1920], "{:?}", out.events);
}

/// The web SDK's notification sizes: odd, so that packet boundaries drift through every offset.
const NOTIFY_SIZES: [usize; 6] = [97, 101, 103, 107, 109, 113];

/// On BLE the notifications are cut wherever the module cut them, and while the counter's high
/// bytes are 0x00 many begin with 0x00, the DATA_PACKET header, though the device's channels are
/// known, as they are when it streams. Not one test byte may be taken for a sample or dropped, and
/// the link streams as before once the test is over. The session's checksum byte is on throughout,
/// which the test packets do not carry.
#[test]
fn test_bytes_cut_anywhere_are_all_counted_and_none_taken_for_samples() {
    let (mut p, t0) = ready("");
    assert!(!p.channels().is_empty(), "a stream layout exists");
    p.start_data_rate_test(500, t0);
    let started = t0 + 20;
    let stream = test_packets(0, 12_000);
    let mut chunks = vec![(started, ACK.to_vec())];
    let mut sent = 0;
    for (k, t) in (started..started + 500).enumerate() {
        let n = NOTIFY_SIZES[k % NOTIFY_SIZES.len()];
        chunks.push((t, stream[sent..sent + n].to_vec()));
        sent += n;
    }
    let starting_0x00 = chunks[1..].iter().filter(|(_, c)| c[0] == 0x00).count();
    assert!(starting_0x00 > 100, "{} begin with 0x00", starting_0x00);
    // In flight when the stop went out: the rest of the packet it cut, two more, then the ACK.
    let end = sent.div_ceil(5) * 5 + 10;
    chunks.push((started + 510, [&stream[sent..end], &ACK[..]].concat()));

    let out = run(&mut p, chunks, started + 1000);

    assert_eq!(out.writes, vec![STOP.to_vec()]);
    assert_eq!(count(&out, is_sample), 0);
    assert_eq!(count(&out, is_status), 0);
    assert_eq!(count(&out, is_discarded), 0, "{:?}", out.events);
    let (measured, complete, _) = result(&out);
    assert!(complete);
    let sent = sent as u64;
    assert_eq!(
        measured,
        rate(sent, 500, sent / 5),
        "every byte up to the stop, every whole packet in them"
    );
    assert_eq!(p.state(), State::Ready);
    streams_as_before(&mut p, started + 1000);
}

/// What a previous test left in flight, from mid-packet on 0x00 counter bytes and with its stop's
/// ACK at the end, comes before this test's ACK and packets. Not a byte reaches the stream decoder.
/// The leftover ACK is the first after the command, so it is taken for the start's; the device's
/// own ACK is then two test bytes outside a packet.
#[test]
fn an_earlier_tests_leftovers_before_the_start_ack_never_reach_the_stream_decoder() {
    let (mut p, t0) = ready("");
    p.start_data_rate_test(100, t0);
    let leftovers = [vec![0x00, 0x00], test_packets(0x4702, 30), ACK.to_vec()].concat();
    let started = t0 + 20;
    let chunks = vec![
        (
            started,
            [leftovers, ACK.to_vec(), test_packets(0, 40)].concat(),
        ),
        (started + 105, ACK.to_vec()),
    ];

    let out = run(&mut p, chunks, started + 1000);

    assert_eq!(count(&out, is_sample), 0);
    assert!(out
        .events
        .contains(&Event::Discarded("152 unexpected byte(s) dropped".into())));
    let (measured, complete, _) = result(&out);
    assert!(complete);
    assert_eq!(
        measured,
        DataRate {
            bytes: 202,
            elapsed_ms: 100,
            packets: 40,
            missing_packets: 0,
            dropped_bytes: 2,
        }
    );
    assert_eq!(p.state(), State::Ready);
}

/// After the stop, a notification begins on counter 0x24718AFF's first byte: FF 8A 71 24 01 00,
/// which reads as a status push, and 3 KB more follow, then the ACK. None of it is a status or a
/// sample: those bytes cannot be how a test's stream ends, so no ACK is told apart, and the link
/// is handed back once the stop's timeout has passed with the link quiet. Then it streams as
/// before.
#[test]
fn test_bytes_after_the_stop_that_read_as_a_status_push_stay_test_bytes() {
    let (mut p, t0) = ready("websdk_data_rate_test_status_lookalike_after_the_stop");
    p.start_data_rate_test(100, t0);
    let started = t0 + 20;
    let stop = started + 100;
    let mut chunks = vec![(started, [&ACK[..], &test_packets(0, 20)[..]].concat())];
    chunks.push((stop + 5, vec![0xFF, 0x8A, 0x71, 0x24, 0x01, 0x00]));
    for k in 0..30 {
        let more = [vec![0x00, 0x00], test_packets(30 + 20 * k, 20)].concat();
        chunks.push((stop + 30 + k as u64, more));
    }
    chunks.push((stop + 60, ACK.to_vec()));

    let out = run(&mut p, chunks, stop + DEFAULT_TIMEOUT_MS);

    assert_eq!(out.writes, vec![STOP.to_vec()]);
    assert_eq!(count(&out, is_status), 0);
    assert_eq!(count(&out, is_sample), 0);
    assert!(out.events.iter().any(
        |e| matches!(e, Event::Discarded(m) if m.contains("no ACK to the data-rate test's stop"))
    ));
    let (measured, complete, _) = result(&out);
    assert!(complete, "the measurement itself was whole");
    assert_eq!(measured, rate(100, 100, 20));
    assert_eq!(p.state(), State::Ready);
    streams_as_before(&mut p, stop + DEFAULT_TIMEOUT_MS + 10);
}

/// How the stop's ACK arrives after the stream's last bytes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum AckComes {
    /// At the end of the tail's notification (BLE), or straight after it (a byte stream).
    WithTheTail,
    InANotificationOfItsOwn,
    /// 0xFF, then its checksum byte.
    SplitInTwo,
    /// In the very millisecond the stop went out.
    InTheStopsMillisecond,
    /// The stream ends on whole packets and no ACK comes, as a Classic module holding its last
    /// frames back can.
    Never,
}

/// Stopping aborts the transfer in flight, so the stream usually ends part-way through a packet,
/// the ACK straight after. Wherever the stop cut it (after 0 to 4 bytes of packet 60), and however
/// the ACK comes, it is found and the link handed back once quiet, rather than after the stop's
/// timeout; with no ACK, after the timeout. Either way the next command's reply is read as such.
/// (Every cut in every checksum mode, and cuts where the ACK cannot be told from data, are the
/// framer's own tests, and the next table's.)
#[test]
fn the_stop_ack_is_found_wherever_the_stop_cut_the_stream() {
    use AckComes::*;
    for how in [
        WithTheTail,
        InANotificationOfItsOwn,
        SplitInTwo,
        InTheStopsMillisecond,
        Never,
    ] {
        for cut in 0..5 {
            let case = format!("{:?}, cut after {}", how, cut);
            let (mut p, t0) = ready("");
            p.start_data_rate_test(100, t0);
            let started = t0 + 20;
            let stop = started + 100;
            let tail = [test_packets(40, 20), test_packet(60)[..cut].to_vec()].concat();
            let with_ack = [&tail[..], &ACK[..]].concat();
            let mut chunks = vec![(started, [&ACK[..], &test_packets(0, 40)[..]].concat())];
            chunks.extend(match how {
                WithTheTail => vec![(stop + 5, with_ack)],
                InANotificationOfItsOwn => vec![(stop + 5, tail), (stop + 8, ACK.to_vec())],
                SplitInTwo => vec![
                    (stop + 5, with_ack[..with_ack.len() - 1].to_vec()),
                    (stop + 8, vec![ACK[1]]),
                ],
                InTheStopsMillisecond => vec![(stop, with_ack)],
                Never => vec![(stop + 5, tail)],
            });
            let last = chunks.last().unwrap().0;
            let out = run(&mut p, chunks, last);
            assert_eq!(out.writes, vec![STOP.to_vec()], "{}", case);
            assert_eq!(p.state(), State::Testing, "{}", case);

            let handed_back_at = if how == Never {
                stop + DEFAULT_TIMEOUT_MS
            } else {
                last + DATA_RATE_QUIET_MS
            };
            assert_eq!(p.next_deadline(), Some(handed_back_at), "{}", case);
            let out = p.tick(handed_back_at);
            let (measured, complete, _) = result(&out);
            assert!(complete, "{}", case);
            assert_eq!(measured, rate(200, 100, 40), "{}", case);
            assert_eq!(
                count(&out, is_discarded),
                usize::from(how == Never),
                "{}: {:?}",
                case,
                out.events
            );
            assert_eq!(p.state(), State::Ready, "{}", case);

            let asked_at = handed_back_at + 10;
            assert_eq!(
                p.read_status(asked_at).writes,
                vec![vec![GET_STATUS_COMMAND]]
            );
            let reply = [0xFF, 0x8A, 0x71, 0x24, 0x00];
            let reply = [&reply[..], &crc(&reply)[..1]].concat();
            let out = p.receive(&reply, asked_at + 30);
            assert_eq!(count(&out, is_status), 1, "{}: {:?}", case, out.events);
            assert_eq!(count(&out, is_discarded), 0, "{}: {:?}", case, out.events);
        }
    }
}

/// The framer told the stream's structure: after four whole packets, a packet cut after 0 to 4
/// bytes, then the ACK with the session's checksum, for counters that put 0xA5 or 0xFF in each
/// counter byte, carry across bytes, or both, and every checksum mode. The ACK is taken exactly
/// where test data could not have put a 0xFF in its place; where it could, data and ACK are the
/// same bytes, so data is never taken for the ACK. 0xFEA50C, cut after 3, is the web SDK's own
/// example: the tail ends `a5 0e a5 fe 00 a5 0f a5 fe 00 a5 10 a5 ff`, where a parser that looked
/// for alignment from the 0xA5 inside a counter once predicted 0xFF at the candidate. This core
/// predicts from the counter it has counted to, which the framer takes up wherever a sequence
/// starts (counting the packets skipped as missing), so the high counters cost no more than the
/// low.
#[test]
fn the_stop_ack_is_told_from_test_data_whatever_bytes_the_counters_carry() {
    let bases: [u32; 16] = [
        0x3c, 0xa1, 0xa4, 0xa5, 0xfb, 0xfe, 0x1ff, 0xa5fe, 0xa5ff, 0xffa1, 0xfea50c, 0xfea50f,
        0xa5a5a1, 0xa500fb, 0xa5fffe, 0xfffa5a,
    ];
    let mut wrong = Vec::new();
    for crc_bytes in 0..=2 {
        let ack = [&[0xFF][..], &crc(&[0xFF])[..crc_bytes]].concat();
        for base in bases {
            for cut in 0..5 {
                let mut f = DataRateFramer::new(crc_bytes);
                f.push(&test_packets(base, 2));
                assert_eq!(f.counts(), (2, base as u64, 0), "counter 0x{:x}", base);
                f.stop();
                let cut_packet = test_packet(base + 4);
                let tail = [&test_packets(base + 2, 2)[..], &cut_packet[..cut], &ack[..]].concat();
                f.push(&tail);
                let expected = cut == 0 || cut_packet[cut] != 0xFF;
                if f.ends_in_ack() != expected {
                    wrong.push(format!(
                        "counter 0x{:x}, cut {}, checksum bytes {}",
                        base + 4,
                        cut,
                        crc_bytes
                    ));
                }
                assert_eq!(f.counts().0, 2, "bytes after the stop are not counted");
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}
