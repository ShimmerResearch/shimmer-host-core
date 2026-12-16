//! The whole state machine replayed against the two recorded sessions, on a simulated clock: each
//! write is answered as recorded, delayed as recorded. Ports of the Java SessionResponder and
//! ProtocolReplay, and of the API_00027 tests: the handshake completes against the real device's
//! replies, and the samples streamed are exactly those the Java decoder produced.

use crate::common;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use common::*;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{Format, Sample};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, GET_STATUS_COMMAND, GET_VBATT_COMMAND,
};

const START_MS: u64 = 1790960000000; // the Java replay's origin

struct Replay {
    responder: SessionResponder,
    now: u64,
    order: u64,
    pending: BinaryHeap<Reverse<(u64, u64, Vec<u8>)>>,
    events: Vec<Event>,
    samples: Vec<Sample>,
    timestamps: Vec<u32>,
}

impl Replay {
    /// Connects, starts streaming once ready, and runs until the recording is exhausted. With a
    /// name, the run is kept as a conformance trace.
    fn run(entries: Vec<Entry>, trace: Option<&str>) -> (Replay, Traced) {
        Self::run_from(entries, trace, START_MS)
    }

    fn run_from(entries: Vec<Entry>, trace: Option<&str>, start_ms: u64) -> (Replay, Traced) {
        let mut p = trace.map_or_else(Traced::untraced, Traced::new);
        let mut r = Replay {
            responder: SessionResponder::new(entries),
            now: start_ms,
            order: 0,
            pending: BinaryHeap::new(),
            events: Vec::new(),
            samples: Vec::new(),
            timestamps: Vec::new(),
        };
        let out = p.connect(r.now);
        r.handle(out);
        let mut started = false;
        while p.state() != State::Failed {
            if !started && p.state() == State::Ready {
                started = true;
                let out = p.start_streaming(r.now);
                r.handle(out);
                continue;
            }
            let next_delivery = r.pending.peek().map(|Reverse((t, _, _))| *t);
            match (next_delivery, p.next_deadline()) {
                // The recording is used up. While streaming, a deadline remains (the next battery
                // read), but it is past the end of the recording.
                (None, _) if p.state() == State::Streaming => break,
                (None, None) => break,
                (Some(t), d) if d.is_none_or(|d| t <= d) => {
                    let Reverse((when, _, data)) = r.pending.pop().unwrap();
                    r.now = r.now.max(when);
                    let out = p.receive(&data, r.now);
                    r.handle(out);
                }
                (_, Some(d)) => {
                    r.now = d;
                    let out = p.tick(r.now);
                    r.handle(out);
                }
                _ => unreachable!(),
            }
        }
        (r, p)
    }

    fn handle(&mut self, out: Output) {
        for e in out.events {
            if let Event::Sample(s) = e {
                self.timestamps.push(s.timestamp_ticks);
                self.samples.push(s);
            } else {
                self.events.push(e);
            }
        }
        for w in out.writes {
            if let Some((tx_time, rx)) = self.responder.answer(&w) {
                for e in rx {
                    let delay = e.time_ms.saturating_sub(tx_time);
                    self.order += 1;
                    self.pending
                        .push(Reverse((self.now + delay, self.order, e.data)));
                }
            }
        }
    }

    fn errors(&self) -> Vec<String> {
        self.events
            .iter()
            .filter_map(|e| {
                if let Event::Error(m) = e {
                    Some(m.clone())
                } else {
                    None
                }
            })
            .collect()
    }
}

fn check_session(
    session: &str,
    trace: &str,
    reference: &str,
    expected_samples: usize,
    initialised: &str,
) {
    let (r, p) = Replay::run(load_session(session), Some(trace));

    assert_eq!(r.errors(), Vec::<String>::new());
    assert_eq!(p.state(), State::Streaming);
    assert_eq!(p.sampling_rate(), 51.2);
    assert!(
        r.responder.unanswered.is_empty(),
        "unanswered: {:02X?}",
        r.responder.unanswered
    );
    assert!(r.events.contains(&Event::Initialised(initialised.into())));
    assert_eq!(r.timestamps, java_timestamps(reference));
    assert_eq!(r.timestamps.len(), expected_samples);
}

#[test]
fn shimmer3r_handshake_completes_and_streams_the_same_samples_as_java() {
    check_session(
        SHIMMER3R_SESSION,
        "shimmer3r_session",
        SHIMMER3R_REFERENCE,
        493,
        "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.016, 51.2 Hz, packet size 23",
    );
}

#[test]
fn shimmer3_handshake_completes_and_streams_the_same_samples_as_java() {
    check_session(
        SHIMMER3_SESSION,
        "shimmer3_session",
        SHIMMER3_REFERENCE,
        414,
        "Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.003, 51.2 Hz, packet size 23",
    );
}

#[test]
fn how_the_bytes_are_split_makes_no_difference() {
    let entries = load_session(SHIMMER3R_SESSION);
    let split: Vec<Entry> = entries
        .iter()
        .flat_map(|e| {
            if e.tx {
                vec![e.clone()]
            } else {
                e.data
                    .iter()
                    .map(|b| Entry {
                        time_ms: e.time_ms,
                        tx: false,
                        data: vec![*b],
                    })
                    .collect()
            }
        })
        .collect();
    let (whole, _) = Replay::run(entries, None);
    let (one_byte_at_a_time, _) = Replay::run(split, None);

    assert_eq!(one_byte_at_a_time.errors(), Vec::<String>::new());
    assert_eq!(one_byte_at_a_time.timestamps, whole.timestamps);
}

#[test]
fn a_corrupted_packet_is_dropped_and_decoding_resumes() {
    let entries = load_session(SHIMMER3R_SESSION);
    let start = entries
        .iter()
        .position(|e| e.tx && e.data.first() == Some(&0x07))
        .unwrap();
    // The 3rd notification after START_STREAMING; byte 5 is inside its first packet's data.
    let mut corrupted_entries = entries.clone();
    let third_rx = (start + 1..entries.len())
        .filter(|&i| !entries[i].tx)
        .nth(2)
        .unwrap();
    corrupted_entries[third_rx].data[5] ^= 0xFF;

    let (clean, _) = Replay::run(entries, None);
    let (corrupted, _) = Replay::run(
        corrupted_entries,
        Some("shimmer3r_session_corrupted_packet"),
    );

    assert_eq!(corrupted.errors(), Vec::<String>::new());
    assert_eq!(
        corrupted.timestamps.len(),
        clean.timestamps.len() - 1,
        "exactly the corrupted packet is lost"
    );
    assert!(
        corrupted
            .events
            .iter()
            .any(|e| matches!(e, Event::Discarded(_))),
        "the dropped bytes are reported"
    );
    assert_eq!(corrupted.timestamps.last(), clean.timestamps.last());
}

/// Every channel, raw and calibrated, of every sample: equal to the last bit to the Java decoder's
/// for the same recording, not just close. That includes the gyro after its on-the-fly offset
/// recalibration (from sample 51 on), and the PC-clock channels, whose equality shows the replay
/// itself runs exactly as the Java one. The columns themselves (names, formats, units, order) are
/// the Java export's.
fn check_values(session: &str, reference: &str) {
    let entries = load_session(session);
    let earlier =
        round_trip(&entries, GET_STATUS_COMMAND) + round_trip(&entries, GET_VBATT_COMMAND);
    let (r, p) = Replay::run_from(entries, None, START_MS - earlier);
    let java = java_reference(reference);
    assert_eq!(r.samples.len(), java.rows.len());

    let columns: Vec<(String, String, String)> = p
        .channels()
        .iter()
        .map(|c| {
            let format = if c.format == Format::Calibrated {
                "CAL"
            } else {
                "UNCAL"
            };
            (c.name.to_string(), format.to_string(), c.units.to_string())
        })
        .collect();
    assert_eq!(columns, java.columns, "the same columns, in the same order");

    for (i, (sample, expected)) in r.samples.iter().zip(&java.rows).enumerate() {
        for (c, (&got, &want)) in sample.values.iter().zip(expected).enumerate() {
            let (channel, format, _) = &java.columns[c];
            assert!(
                same(got, want),
                "sample {}, {} {}: {} != {}",
                i,
                channel,
                format,
                got,
                want
            );
        }
    }
}

/// The Java reference was replayed through a handshake that read neither the status nor the
/// battery, so it was READY sooner by GET_STATUS's and GET_VBATT's round trips. Starting this
/// replay that much earlier lines the PC clocks up again, to the millisecond.
fn round_trip(entries: &[Entry], command: u8) -> u64 {
    let tx = entries
        .iter()
        .position(|e| e.tx && e.data == [command])
        .expect("the recording sends the command");
    let reply = entries[tx + 1..].iter().find(|e| !e.tx).unwrap();
    reply.time_ms - entries[tx].time_ms
}

#[test]
fn shimmer3r_samples_are_identical_to_the_java_decoder() {
    check_values(SHIMMER3R_SESSION, SHIMMER3R_REFERENCE);
}

#[test]
fn shimmer3_samples_are_identical_to_the_java_decoder() {
    check_values(SHIMMER3_SESSION, SHIMMER3_REFERENCE);
}
