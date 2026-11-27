//! Where a stream sits on the time axis (C ABI 28): the host's clock at the first packet, or the
//! device's own real-time clock once a read of it has been made, and how far to believe either.
//!
//! A read of the clock before the stream places the first sample on it: the clock as the reply gave
//! it, taken forward by the host's time since the middle of the round trip; on a Shimmer3R, whose
//! packet timestamp is the low 24 bits of the same 32768 Hz counter, then moved to the value those
//! bits give nearest to it (exact to the tick while the host's clock is within 256 s of the
//! device's). Each sample after is that place plus the ticks since. `System_Timestamp_Plot` is that
//! time. The reference is the Java driver for the counter and the clock's reply
//! (`rtc_ms_from_ticks`, the unwrapped Timestamp); the placement on the clock is the library's own,
//! the Java driver placing a stream on the host's clock alone (SystemTimestampPlot).

mod common;

use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::model::{ClockRead, DeviceModel, Format, TimelineSource, SHIMMER_3R};
use shimmer_logandstream::protocol::{Event, State, RWC_RESPONSE};

const START_MS: u64 = 1790960000000;
const ACK: [u8; 2] = [0xFF, 0xF4];
/// The recorded Shimmer3R's packets: 23 bytes.
const PACKET_SIZE: usize = 23;

fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut v = frame.to_vec();
    v.push(crc(frame)[0]);
    v
}

/// A data packet whose 3-byte timestamp is `ticks`.
fn packet(ticks: u32) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend(&ticks.to_le_bytes()[..3]);
    p.resize(1 + PACKET_SIZE, 0);
    with_crc(&p)
}

/// The reply to GET_RWC for a clock at `ms` since 1970.
fn clock_reply(ms: u64) -> Vec<u8> {
    let mut f = vec![0xFF, RWC_RESPONSE];
    f.extend((ms * 32768 / 1000).to_le_bytes());
    with_crc(&f)
}

fn plot_times(events: &[Event], p: &Traced) -> Vec<f64> {
    let at = p
        .model()
        .channel_index("System_Timestamp_Plot", Format::Calibrated)
        .unwrap();
    events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.values[at]),
            _ => None,
        })
        .collect()
}

// --- The model --------------------------------------------------------------------------------

fn streaming_model(hardware: u8) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    let mut inquiry = vec![0u8; 11];
    inquiry[0..2].copy_from_slice(&640u16.to_le_bytes());
    inquiry[9] = 1;
    inquiry.push(0x1C);
    m.apply_inquiry(&inquiry);
    m.prepare_for_streaming();
    m
}

fn plot_of(m: &mut DeviceModel, ticks: u32, pc_ms: u64) -> f64 {
    let mut p = ticks.to_le_bytes()[..3].to_vec();
    p.resize(m.packet_size, 0);
    let s = m.decode(&p, pc_ms);
    s.values[m.channel_index("System_Timestamp_Plot", Format::Calibrated).unwrap()]
}

#[test]
fn with_no_clock_read_the_plot_time_is_the_host_s_at_the_first_packet() {
    let mut m = streaming_model(SHIMMER_3R);
    assert_eq!(m.timeline().0, TimelineSource::Host);
    assert!(m.timeline().1.is_nan() && m.timeline().2.is_nan());
    let first = plot_of(&mut m, 1000, 5_000);
    assert_eq!(first, 5_000.0, "the host's clock at the first packet");
    let second = plot_of(&mut m, 1000 + 32768, 9_999);
    assert_eq!(second, 6_000.0, "then the device's time carried forward, whatever the host says");
}

#[test]
fn an_unidentified_device_has_no_timeline() {
    let m = DeviceModel::new();
    let (source, skew, uncertainty) = m.timeline();
    assert_eq!(source, TimelineSource::None);
    assert!(skew.is_nan() && uncertainty.is_nan());
}

/// A Shimmer3R's clock read, the host's clock 3 s behind the device's: each plot time minus the
/// host's time is the device's offset, to the tick.
#[test]
fn a_shimmer3r_stream_sits_on_the_device_s_clock_exactly() {
    let mut m = streaming_model(SHIMMER_3R);
    let device_ms = 1_795_684_500_050.0;
    let host_ms = 1_795_684_497_000.0;
    m.apply_clock_read(ClockRead { device_ms, host_ms, round_trip_ms: 40.0 });
    let (source, skew, uncertainty) = m.timeline();
    assert_eq!(source, TimelineSource::ClockAligned);
    assert_eq!(skew, 3050.0);
    assert_eq!(uncertainty, 0.0);

    // The stream starts 20 s after the read, its counter at the clock's low 24 bits plus those 20 s.
    let counter_at_read = (device_ms * 32.768).round() as u64;
    let first_ticks = ((counter_at_read + (20.0 * 32768.0) as u64) & 0xFF_FFFF) as u32;
    let arrival = host_ms as u64 + 20_000;
    let first = plot_of(&mut m, first_ticks, arrival);
    let expected = (counter_at_read + 20 * 32768) as f64 / 32.768;
    assert!((first - expected).abs() < 1e-3, "{} against {}", first, expected);
    let later = plot_of(&mut m, first_ticks + 32768, arrival + 1_000);
    assert!((later - first - 1000.0).abs() < 1e-6, "a second on: {}", later - first);
    // The plot time minus the host's is the device's offset from it.
    assert!((first - arrival as f64 - skew).abs() < 1.0, "{}", first - arrival as f64);
}

/// A Shimmer3's counter and clock differ by an offset the host cannot read, so its first sample is
/// the clock read taken forward by the host time since it, good to half the round trip.
#[test]
fn a_shimmer3_stream_sits_on_the_clock_read_taken_forward() {
    let mut m = streaming_model(shimmer_logandstream::model::SHIMMER_3);
    m.apply_clock_read(ClockRead {
        device_ms: 1_795_684_500_050.0,
        host_ms: 1_795_684_500_000.0,
        round_trip_ms: 40.0,
    });
    let (source, skew, uncertainty) = m.timeline();
    assert_eq!((source, skew, uncertainty), (TimelineSource::ClockEstimated, 50.0, 20.0));
    let first = plot_of(&mut m, 12345, 1_795_684_500_000 + 2_000);
    assert!((first - 1_795_684_502_050.0).abs() < 0.05, "{}", first);
    let later = plot_of(&mut m, 12345 + 16384, 1_795_684_500_000 + 9_999);
    assert!((later - first - 500.0).abs() < 1e-6);
}

/// A stream that has begun keeps the time it began with: a read made after its first packet
/// changes the next stream only.
#[test]
fn a_read_made_during_a_stream_changes_the_next_stream_only() {
    let mut m = streaming_model(SHIMMER_3R);
    let first = plot_of(&mut m, 100, 7_000);
    m.apply_clock_read(ClockRead { device_ms: 1e12, host_ms: 9_000.0, round_trip_ms: 0.0 });
    assert_eq!(m.timeline().0, TimelineSource::Host, "the stream running keeps its source");
    let second = plot_of(&mut m, 100 + 32768, 7_100);
    assert_eq!(second - first, 1000.0);
    m.prepare_for_streaming();
    let again = plot_of(&mut m, 200, 9_000);
    assert!(again > 9.0e11, "the next stream is on the clock: {}", again);
}

// --- The protocol -----------------------------------------------------------------------------

/// A clock read taken before the stream places its samples on the clock, and the timeline says
/// where from; without one the host's clock is the source. Traced for every binding to replay.
#[test]
fn a_clock_read_before_a_stream_places_it_on_the_device_s_clock() {
    let mut p = Traced::new("stream_timeline");
    assert_eq!(p.stream_timeline(START_MS).0, TimelineSource::None, "before the handshake");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert_eq!(p.stream_timeline(t0 + 1).0, TimelineSource::Host, "no read yet");

    // The device's clock is 3 s ahead of the host's; the round trip takes 40 ms.
    let out = p.read_real_time_clock(t0 + 10);
    assert_eq!(out.writes.len(), 1);
    let events = p
        .receive(&clock_reply(START_MS + 3_000 + (t0 - START_MS) + 20), t0 + 50)
        .events;
    let Some(Event::RealTimeClock(read)) = events.first() else {
        panic!("{:?}", events)
    };
    let device_ms = *read as u64;
    assert_eq!(events.len(), 1);
    let (source, skew, uncertainty) = p.stream_timeline(t0 + 51);
    assert_eq!(source, TimelineSource::ClockAligned);
    assert_eq!(uncertainty, 0.0);
    assert_eq!(skew, device_ms as f64 - (t0 + 30) as f64, "the device's clock minus the host's at the middle");
    assert!((skew - 3_000.0).abs() < 50.0, "{}", skew);

    p.start_streaming(t0 + 100);
    p.receive(&ACK, t0 + 120);
    assert_eq!(p.state(), State::Streaming);
    // Packets whose counter runs from the device's clock at the stream's start.
    let counter = |host: u64| ((device_ms + (host - (t0 + 50))) as f64 * 32.768) as u64;
    let arrivals = [t0 + 200, t0 + 250, t0 + 300];
    let mut plots = Vec::new();
    for host in arrivals {
        let out = p.receive(&packet((counter(host) & 0xFF_FFFF) as u32), host);
        plots.extend(plot_times(&out.events, &p));
    }
    assert_eq!(plots.len(), 3);
    for (plot, host) in plots.iter().zip(arrivals) {
        let device_time = (device_ms + (host - (t0 + 50))) as f64;
        assert!((plot - device_time).abs() < 1.0, "{} against the device's {}", plot, device_time);
        assert!((plot - host as f64 - skew).abs() < 60.0, "the plot minus the host is the skew");
    }
    assert_eq!(p.stream_timeline(t0 + 400).0, TimelineSource::ClockAligned);
}

/// The same stream with no clock read keeps the host's clock at the first packet (what every trace
/// before ABI 28 holds).
#[test]
fn a_stream_with_no_clock_read_keeps_the_host_s_clock() {
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_streaming(t0 + 100);
    p.receive(&ACK, t0 + 120);
    let out = p.receive(&packet(5000), t0 + 200);
    let plots = plot_times(&out.events, &p);
    assert_eq!(plots, vec![(t0 + 200) as f64]);
    assert_eq!(p.model().timeline().0, TimelineSource::Host);
}

/// The first rows of a real recording of a Shimmer3R's gyroscope made by a capture page that places
/// the stream on the device's clock the same way: the calibrated Timestamp, the clock time written
/// beside it and the host's time as the row arrived. The sensor's clock was read 50 ms ahead of the
/// host's, twelve seconds before the first sample; the plot time is the clock time to the bit.
#[test]
fn a_shimmer3r_stream_gives_a_real_recording_s_clock_times_to_the_bit() {
    let rows = [
        (160221.58813476562_f64, 1795684512221.5881_f64, 1795684512257_u64),
        (160229.40063476562, 1795684512229.4006, 1795684512258),
        (160237.21313476562, 1795684512237.2131, 1795684512265),
    ];
    let read = ClockRead { device_ms: 1795684500050.0, host_ms: 1795684500000.0, round_trip_ms: 0.0 };
    let plots = |read: ClockRead| {
        let mut m = streaming_model(SHIMMER_3R);
        m.apply_clock_read(read);
        rows.iter()
            .map(|&(cal, _, host)| plot_of(&mut m, (cal * 32.768).round() as u32, host))
            .collect::<Vec<_>>()
    };
    let expected: Vec<f64> = rows.iter().map(|r| r.1).collect();
    assert_eq!(plots(read), expected);
    // The place is a whole number of 512 s counter periods from the device time.
    assert_eq!((rows[0].1 - rows[0].0) % (16_777_216.0 / 32.768), 0.0);
    // A read 100 s stale still picks the right counter period.
    let stale = ClockRead { device_ms: read.device_ms - 100_000.0, host_ms: read.host_ms - 100_000.0, ..read };
    assert_eq!(plots(stale), expected);
}
