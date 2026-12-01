//! Each streamed sample's time on the device's clock (C ABI 32): the `RealTime` channel, on when a
//! host asks for it (`set_sensor_clock_time`), anchored by the last clock read before the stream,
//! as log-and-stream-common docs/SHIMMER3_TIMEKEEPING.md §7.1 sets out:
//!
//! - a Shimmer3R, exact: its packet timestamp is the low 24 bits of the clock GET_RWC reads;
//! - a Shimmer3, estimated: the clock's offset from the counter, from the read's midpoint;
//! - neither, the first packet's arrival on the host's clock, as System_Timestamp_Plot.
//!
//! Each against the recorded unit's handshake and stream, the clock read answered as the firmware
//! answers it ([0xFF][RWC_RESPONSE][8 bytes of ticks]). Off, nothing changes (every other trace).

mod common;

use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::model::{TimelineSource, TimelineState};
use shimmer_logandstream::protocol::{Event, Output, RWC_RESPONSE};

const START_MS: u64 = 1790960000000;
const PER_MS: f64 = 32.768;
const M24: f64 = (1u32 << 24) as f64;

/// A reply as the device frames it at the link's checksum mode.
fn framed(p: &Traced, mut frame: Vec<u8>) -> Vec<u8> {
    let c = crc(&frame);
    frame.extend_from_slice(&c[..usize::from(p.model().crc_mode)]);
    frame
}

/// Reads the device's clock at `t`, answered 20 ms later with `ticks`.
fn read_clock(p: &mut Traced, ticks: u64, t: u64) {
    let out = p.read_real_time_clock(t);
    assert_eq!(out.writes, vec![vec![0x91]]);
    let mut reply = vec![0xFF, RWC_RESPONSE];
    reply.extend(ticks.to_le_bytes());
    let reply = framed(p, reply);
    let events = p.receive(&reply, t + 20).events;
    assert!(matches!(events[..], [Event::RealTimeClock(_)]), "{:?}", events);
}

/// Starts streaming at `t` and replays the recorded stream after it, each notification as long
/// after the start as it came in the recording, and `jump_ms` later for every one from `from` on.
/// Returns the samples' values and arrival times.
fn stream(p: &mut Traced, session: &str, t: u64, jump: Option<(usize, u64)>) -> Vec<(u64, Vec<f64>)> {
    let entries = load_session(session);
    let start = entries
        .iter()
        .position(|e| e.tx && e.data.first() == Some(&0x07))
        .expect("START_STREAMING");
    let start_ms = entries[start].time_ms;
    let out: Output = p.start_streaming(t);
    assert_eq!(out.writes, vec![vec![0x07]]);
    let mut samples = Vec::new();
    for (i, e) in entries[start + 1..].iter().take_while(|e| !e.tx).enumerate() {
        let mut at = t + (e.time_ms - start_ms);
        if let Some((from, jump_ms)) = jump {
            if i >= from {
                at += jump_ms;
            }
        }
        for event in p.receive(&e.data, at).events {
            if let Event::Sample(s) = event {
                samples.push((s.pc_time_ms, s.values));
            }
        }
    }
    samples
}

/// The `RealTime` values (the last channel) and the `Timestamp` ms (calibrated) of each sample.
fn real_time_and_timestamp(p: &Traced, samples: &[(u64, Vec<f64>)]) -> Vec<(f64, f64)> {
    let channels = p.model().channels();
    assert_eq!(channels.last().unwrap().name, "RealTime");
    let ts = channels.iter().position(|c| c.name == "Timestamp").unwrap();
    samples.iter().map(|(_, v)| (*v.last().unwrap(), v[ts])).collect()
}

/// Every sample after the first is as far from it on the device's clock as on its counter.
fn spaced_by_the_counter(values: &[(f64, f64)]) {
    let (rt0, ts0) = values[0];
    for &(rt, ts) in &values[1..] {
        assert!(((rt - rt0) - (ts - ts0)).abs() < 1e-6, "{} vs {}", rt - rt0, ts - ts0);
    }
}

#[test]
fn a_shimmer3r_stream_is_placed_on_its_clock_to_the_tick() {
    let mut p = Traced::new("timeline_shimmer3r_exact");
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    // The device's clock as it would read 1 s before the first packet: the first packet's three
    // bytes are the clock's low 24 bits then, the read's ticks plus a second.
    let raw0 = f64::from(java_timestamps(SHIMMER3R_REFERENCE)[0]);
    let high = ((START_MS as f64 * PER_MS) / M24).floor() * M24;
    read_clock(&mut p, (high + raw0 - 1000.0 * PER_MS) as u64, t + 10);
    let samples = stream(&mut p, SHIMMER3R_SESSION, t + 1000, None);
    let values = real_time_and_timestamp(&p, &samples);
    assert_eq!(values[0].0, (high + raw0) / PER_MS);
    spaced_by_the_counter(&values);
    let state: TimelineState = p.timeline(samples.last().unwrap().0 + 10).unwrap();
    assert_eq!(state.source, TimelineSource::Exact);
    assert_eq!(state.first_sample_ms, values[0].0);
    assert_eq!(state.uncertainty_ms, 0.0);
    assert_eq!(state.recovered_wraps, 0);
    assert!(state.wrap_margin_ms > 250_000.0, "{:?}", state);
}

#[test]
fn a_shimmer3_stream_is_placed_from_the_clock_read_s_midpoint() {
    let mut p = Traced::new("timeline_shimmer3_estimated");
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    // GET_RWC sent at t + 10 and answered at t + 30: the midpoint t + 20, 10 ms either way.
    let rwc = 58_700_000_000_000u64;
    read_clock(&mut p, rwc, t + 10);
    let samples = stream(&mut p, SHIMMER3_SESSION, t + 1000, None);
    let values = real_time_and_timestamp(&p, &samples);
    let first_arrival = samples[0].0 as f64;
    let expected = rwc as f64 / PER_MS + (first_arrival - (t + 20) as f64);
    assert!((values[0].0 - expected).abs() < 1e-3, "{} vs {}", values[0].0, expected);
    spaced_by_the_counter(&values);
    let state = p.timeline(samples.last().unwrap().0 + 10).unwrap();
    assert_eq!(state.source, TimelineSource::Estimated);
    assert_eq!(state.uncertainty_ms, 10.0);
}

#[test]
fn without_a_clock_read_the_first_arrival_places_it_and_a_long_gap_s_wraps_come_back() {
    let mut p = Traced::new("timeline_host_with_a_missed_wrap");
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert!(p.timeline(t + 5).is_none(), "nothing placed before a stream");
    // 600 s pass on the host's clock before the 20th notification and the counter moves on as
    // if they had not: one wrap of 512 s hidden.
    let samples = stream(&mut p, SHIMMER3R_SESSION, t + 1000, Some((20, 600_000)));
    let values = real_time_and_timestamp(&p, &samples);
    assert_eq!(values[0].0, samples[0].0 as f64);
    let state = p.timeline(samples.last().unwrap().0 + 10).unwrap();
    assert_eq!(state.source, TimelineSource::Host);
    assert_eq!(state.recovered_wraps, 1);
    // Before the gap the samples are spaced by the counter; across it, a wrap more.
    let jump = values
        .windows(2)
        .find(|w| (w[1].0 - w[0].0) - (w[1].1 - w[0].1) > 1.0)
        .expect("the gap");
    assert!(((jump[1].0 - jump[0].0) - (jump[1].1 - jump[0].1) - 512_000.0).abs() < 1e-6);
}

#[test]
fn off_by_default_and_without_the_channel() {
    let mut p = Traced::untraced();
    assert!(!p.model().sensor_clock_time());
    handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert!(p.model().channels().iter().all(|c| c.name != "RealTime"));
}

#[test]
fn a_clock_the_status_said_was_never_set_counts_once_the_library_sets_it() {
    // A unit straight after a power cycle: the handshake's status says its clock was never set,
    // the library then sets it (SET_RWC, as the auto clock does after that status), and a clock
    // read after that anchors the stream as on any set clock. No later status has said so.
    let mut p = Traced::untraced();
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let out = p.read_status(t + 10);
    assert_eq!(out.writes, vec![vec![0x72]]);
    let mut reply = vec![0xFF, 0x8A, 0x71];
    reply.extend(vec![0u8; p.model().status_byte_count()]);
    let reply = framed(&p, reply);
    let events = p.receive(&reply, t + 30).events;
    assert!(
        events.iter().any(|e| matches!(e, Event::Status(s) if !s.rtc_set)),
        "{:?}",
        events
    );
    let out = p.set_real_time_clock(t + 40);
    assert_eq!(out.writes.len(), 1);
    assert_eq!(out.writes[0][0], 0x8F);
    p.receive(&framed(&p, vec![0xFF]), t + 60);
    let raw0 = f64::from(java_timestamps(SHIMMER3R_REFERENCE)[0]);
    let high = ((START_MS as f64 * PER_MS) / M24).floor() * M24;
    read_clock(&mut p, (high + raw0 - 900.0 * PER_MS) as u64, t + 100);
    let samples = stream(&mut p, SHIMMER3R_SESSION, t + 1000, None);
    let state = p.timeline(samples.last().unwrap().0 + 10).unwrap();
    assert_eq!(state.source, TimelineSource::Exact, "{:?}", state);
}
