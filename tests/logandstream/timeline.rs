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

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{TimelineSource, TimelineState, ESTIMATE_WINDOW_MS};
use shimmer_host_core::logandstream::protocol::{Event, Output, RWC_RESPONSE};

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
        // To a microsecond: RealTime is ms since 1970, about 1.8e12, where a double's step is
        // about 0.0002 ms.
        assert!(((rt - rt0) - (ts - ts0)).abs() < 1e-3, "{} vs {}", rt - rt0, ts - ts0);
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
    // The device's clock against the host's at the read: the value read, less the read's
    // midpoint (sent at t + 10, answered at t + 30).
    let read = (high + raw0 - 1000.0 * PER_MS) as u64;
    let skew = read as f64 / PER_MS - (t + 20) as f64;
    assert!((state.skew_ms - skew).abs() < 1e-6, "{:?} vs {}", state, skew);
}

/// Where the estimated rule places a Shimmer3 stream's first sample: each packet's arrival, less
/// the read's midpoint and less the counter's time since the first sample, read as the clock at
/// the first sample; the earliest of them over the first ESTIMATE_WINDOW_MS of arrivals (the
/// packet that closes the window counted), since each is late by its packet's delay.
fn placed_by_the_fastest(rwc: u64, mid_ms: u64, samples: &[(u64, Vec<f64>)], values: &[(f64, f64)]) -> f64 {
    let first_arrival = samples[0].0;
    let ts0 = values[0].1;
    let mut earliest = f64::INFINITY;
    for ((arrival, _), &(_, ts)) in samples.iter().zip(values) {
        let first_ms = rwc as f64 / PER_MS + (*arrival as f64 - mid_ms as f64) - (ts - ts0);
        earliest = earliest.min(first_ms);
        if *arrival as f64 >= first_arrival as f64 + ESTIMATE_WINDOW_MS {
            break;
        }
    }
    earliest
}

#[test]
fn a_shimmer3_stream_is_placed_by_its_fastest_packet_in_the_first_half_second() {
    let mut p = Traced::new("timeline_shimmer3_estimated");
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    // GET_RWC sent at t + 10 and answered at t + 30: the midpoint t + 20, 10 ms either way.
    let rwc = 58_700_000_000_000u64;
    read_clock(&mut p, rwc, t + 10);
    let samples = stream(&mut p, SHIMMER3_SESSION, t + 1000, None);
    let values = real_time_and_timestamp(&p, &samples);
    let expected = placed_by_the_fastest(rwc, t + 20, &samples, &values);
    assert!((values[0].0 - expected).abs() < 1e-3, "{} vs {}", values[0].0, expected);
    // Never later than the first packet alone would have placed it.
    let by_the_first = rwc as f64 / PER_MS + (samples[0].0 - (t + 20)) as f64;
    assert!(values[0].0 <= by_the_first + 1e-3, "{} vs {}", values[0].0, by_the_first);
    spaced_by_the_counter(&values);
    let state = p.timeline(samples.last().unwrap().0 + 10).unwrap();
    assert_eq!(state.source, TimelineSource::Estimated);
    assert!((state.first_sample_ms - values[0].0).abs() < 1e-3, "{:?}", state);
    assert_eq!(state.uncertainty_ms, 10.0);
    // The device's clock against the host's at the read, whichever packet places the stream.
    let skew = rwc as f64 / PER_MS - (t + 20) as f64;
    assert!((state.skew_ms - skew).abs() < 1e-6, "{:?} vs {}", state, skew);
    assert!(state.skew_ms > 0.0, "the device is ahead here: {:?}", state);
}

#[test]
fn a_shimmer3_stream_whose_first_packets_come_late_is_placed_by_the_ones_on_time() {
    // The stream's first data notification arrives 60 ms late, as a link that buffers at the
    // start delivers it; the rest on time. The first packet alone would place
    // the stream 60 ms late, give or take its own recorded delay.
    let mut p = Traced::new("timeline_shimmer3_estimated_first_packets_late");
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let rwc = 58_700_000_000_000u64;
    read_clock(&mut p, rwc, t + 10);
    let entries = load_session(SHIMMER3_SESSION);
    let start = entries
        .iter()
        .position(|e| e.tx && e.data.first() == Some(&0x07))
        .expect("START_STREAMING");
    let start_ms = entries[start].time_ms;
    let t0 = t + 1000;
    p.start_streaming(t0);
    let mut samples = Vec::new();
    for e in entries[start + 1..].iter().take_while(|e| !e.tx) {
        let at = t0 + (e.time_ms - start_ms);
        // entries[start + 1] is START_STREAMING's ACK; the data starts after it.
        let first_data = entries[start + 2].time_ms - start_ms;
        let at = if e.time_ms - start_ms >= first_data { at.max(t0 + first_data + 60) } else { at };
        for event in p.receive(&e.data, at).events {
            if let Event::Sample(s) = event {
                samples.push((s.pc_time_ms, s.values));
            }
        }
    }
    let values = real_time_and_timestamp(&p, &samples);
    let expected = placed_by_the_fastest(rwc, t + 20, &samples, &values);
    assert!((values[0].0 - expected).abs() < 1e-3, "{} vs {}", values[0].0, expected);
    let by_the_first = rwc as f64 / PER_MS + (samples[0].0 - (t + 20)) as f64;
    assert!(by_the_first - values[0].0 > 40.0, "{} vs {}", values[0].0, by_the_first);
    spaced_by_the_counter(&values);
}

/// Handshake, clock read and START_STREAMING for an estimated Shimmer3 stream, untraced; returns
/// the recorded notifications after the start, each with its time after it, and when it started.
fn estimated_stream_ready() -> (Traced, Vec<(u64, Vec<u8>)>, u64) {
    let mut p = Traced::untraced();
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    read_clock(&mut p, 58_700_000_000_000, t + 10);
    let entries = load_session(SHIMMER3_SESSION);
    let start = entries
        .iter()
        .position(|e| e.tx && e.data.first() == Some(&0x07))
        .expect("START_STREAMING");
    let notifications = entries[start + 1..]
        .iter()
        .take_while(|e| !e.tx)
        .map(|e| (e.time_ms - entries[start].time_ms, e.data.clone()))
        .collect();
    let t0 = t + 1000;
    p.start_streaming(t0);
    // START_STREAMING's ACK, then the data.
    let mut notifications: Vec<(u64, Vec<u8>)> = notifications;
    let (after, ack) = notifications.remove(0);
    p.receive(&ack, t0 + after);
    assert_eq!(p.state(), State::Streaming);
    (p, notifications, t0)
}

fn sample_count(events: &[Event]) -> usize {
    events.iter().filter(|e| matches!(e, Event::Sample(_))).count()
}

#[test]
fn an_estimated_stream_s_first_samples_are_held_until_it_is_placed_then_given_out_in_order() {
    let (mut p, notifications, t0) = estimated_stream_ready();
    let first = notifications[0].0;
    let mut held = 0;
    let mut released = Vec::new();
    for (after, data) in &notifications {
        let out = p.receive(data, t0 + after);
        if *after < first + ESTIMATE_WINDOW_MS as u64 {
            assert_eq!(sample_count(&out.events), 0, "held at +{} ms", after);
            assert!(p.timeline(t0 + after).is_none(), "not placed yet");
            assert_eq!(p.next_deadline().map(|d| d <= t0 + first + ESTIMATE_WINDOW_MS as u64), Some(true));
            held += 1;
        } else {
            for event in out.events {
                if let Event::Sample(s) = event {
                    released.push(s);
                }
            }
            break;
        }
    }
    assert!(held >= 3, "{} notifications in the window", held);
    // Out together once placed, in the order they came, spaced by the counter.
    assert!(p.timeline(t0 + 600).is_some());
    let ts: Vec<u32> = released.iter().map(|s| s.timestamp_ticks).collect();
    assert!(ts.windows(2).all(|w| w[1] > w[0]), "{:?}", ts);
    let rt: Vec<f64> = released.iter().map(|s| *s.values.last().unwrap()).collect();
    for (w, t) in rt.windows(2).zip(ts.windows(2)) {
        assert!(((w[1] - w[0]) - f64::from(t[1] - t[0]) / PER_MS).abs() < 1e-3);
    }
}

#[test]
fn a_tick_when_the_window_ends_gives_out_what_was_held() {
    let (mut p, notifications, t0) = estimated_stream_ready();
    // Three notifications, then nothing more arrives.
    for (after, data) in &notifications[..3] {
        assert_eq!(sample_count(&p.receive(data, t0 + after).events), 0);
    }
    let due = p.next_deadline().unwrap();
    assert!(due <= t0 + notifications[0].0 + ESTIMATE_WINDOW_MS as u64, "{}", due);
    assert_eq!(sample_count(&p.tick(due - 1).events), 0);
    let out = p.tick(due);
    assert!(sample_count(&out.events) >= 3, "{:?}", out.events);
    assert_eq!(p.timeline(due).unwrap().source, TimelineSource::Estimated);
}

#[test]
fn a_stop_or_a_lost_link_in_the_window_gives_out_what_was_held_first() {
    let (mut p, notifications, t0) = estimated_stream_ready();
    for (after, data) in &notifications[..3] {
        p.receive(data, t0 + after);
    }
    let at = t0 + notifications[3].0;
    p.stop_streaming(at);
    let out = p.receive(&framed(&p, vec![0xFF]), at + 20);
    let first_other = out.events.iter().position(|e| !matches!(e, Event::Sample(_)));
    assert!(sample_count(&out.events) >= 3, "{:?}", out.events);
    assert!(
        out.events[first_other.unwrap()..].iter().all(|e| !matches!(e, Event::Sample(_))),
        "samples before the stop's result: {:?}",
        out.events
    );
    assert_eq!(p.state(), State::Ready);

    let (mut p, notifications, t0) = estimated_stream_ready();
    for (after, data) in &notifications[..3] {
        p.receive(data, t0 + after);
    }
    let out = p.link_lost("gone", t0 + notifications[3].0);
    assert!(matches!(out.events[0], Event::Sample(_)), "{:?}", out.events);
    let lost = out.events.iter().position(|e| matches!(e, Event::LinkLost(_))).unwrap();
    assert!(out.events[..lost].iter().all(|e| matches!(e, Event::Sample(_))));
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
    assert!(state.skew_ms.is_nan(), "no read, no skew: {:?}", state);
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

/// Reads the status at `t`, answered 20 ms later: the RTC-set bit (status byte 0 bit 2) as
/// `clock_set`, the rest clear.
fn status_says_clock_set(p: &mut Traced, clock_set: bool, t: u64) {
    let out = p.read_status(t);
    assert_eq!(out.writes, vec![vec![0x72]]);
    let mut reply = vec![0xFF, 0x8A, 0x71];
    let mut status = vec![0u8; p.model().status_byte_count()];
    status[0] = if clock_set { 0x04 } else { 0 };
    reply.extend(status);
    let reply = framed(p, reply);
    let events = p.receive(&reply, t + 20).events;
    assert!(
        events.iter().any(|e| matches!(e, Event::Status(s) if s.rtc_set == clock_set)),
        "{:?}",
        events
    );
}

#[test]
fn a_shimmer3_whose_status_says_its_clock_was_never_set_streams_on_the_host_s_clock_unheld() {
    // A unit straight after a reset: its clock reads the time since the reset, about 19 minutes
    // after 1970 on the bench's RN42 units on 1 Dec 2026. A clock read anchors nothing; the
    // stream is placed as with no read, by the first packet's arrival, and nothing is held.
    let mut p = Traced::untraced();
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    status_says_clock_set(&mut p, false, t + 10);
    read_clock(&mut p, (1_166_269.0 * PER_MS) as u64, t + 100);
    let samples = stream(&mut p, SHIMMER3_SESSION, t + 1000, None);
    assert!(!p.model().timeline_settling());
    let values = real_time_and_timestamp(&p, &samples);
    // The first packet's arrival, as System_Timestamp_Plot: not 1970.
    assert_eq!(values[0].0, samples[0].0 as f64);
    spaced_by_the_counter(&values);
    let state = p.timeline(samples.last().unwrap().0 + 10).unwrap();
    assert_eq!(state.source, TimelineSource::Host, "{:?}", state);
    assert!(state.uncertainty_ms.is_nan());
    // A clock that does not tell the time gives no skew either, though it was read.
    assert!(state.skew_ms.is_nan());
}

#[test]
fn a_shimmer3r_whose_status_says_its_clock_was_never_set_streams_on_the_host_s_clock() {
    // The exact anchor too: the congruence is exact to a clock that does not tell the time.
    let mut p = Traced::untraced();
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    status_says_clock_set(&mut p, false, t + 10);
    let raw0 = f64::from(java_timestamps(SHIMMER3R_REFERENCE)[0]);
    read_clock(&mut p, (raw0 - 1000.0 * PER_MS + M24) as u64, t + 100);
    let samples = stream(&mut p, SHIMMER3R_SESSION, t + 1000, None);
    let state = p.timeline(samples.last().unwrap().0 + 10).unwrap();
    assert_eq!(state.source, TimelineSource::Host, "{:?}", state);
}

#[test]
fn a_status_that_says_the_clock_is_set_lets_the_read_place_the_stream() {
    // The other side of the rule, said by a status read rather than left unknown.
    let mut p = Traced::untraced();
    p.set_sensor_clock_time(true, START_MS - 10);
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    status_says_clock_set(&mut p, true, t + 10);
    read_clock(&mut p, 58_700_000_000_000, t + 100);
    let samples = stream(&mut p, SHIMMER3_SESSION, t + 1000, None);
    let state = p.timeline(samples.last().unwrap().0 + 10).unwrap();
    assert_eq!(state.source, TimelineSource::Estimated, "{:?}", state);
}
