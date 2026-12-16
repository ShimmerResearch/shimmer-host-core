//! A streamed sample's time, as the device model gives it from each packet's 3-byte timestamp:
//! Timestamp, the device's 32768 Hz counter unwrapped (ShimmerObject.parseTimestampShimmer3 and
//! unwrapTimeStamp, with the Java's TimestampUnwrap), and System_Timestamp_Plot, the host's
//! clock at the first sample carried forward on the device's (the Java's SystemTimestampPlot).
//! Both start afresh with each stream, as the Java's initialiseStreaming resets them. The Java
//! driver is the reference throughout. The rule's shared vectors are in
//! tests/logandstream/timeline_unwrap_vectors.rs; these are the scenarios around them.
//!
//! The rate is always known here, as it is once the inquiry has been answered, except where a
//! test says otherwise: with it unknown there is no reorder window, as in the Java, and every
//! step back is a wrap.

use shimmer_host_core::logandstream::model::{DeviceModel, Format, SHIMMER_3R};

const TICKS_24: u32 = 1 << 24;

/// A Shimmer3R on LogAndStream v1.01.016 streaming GSR alone at 32768 Hz / `divider`, as its
/// inquiry reply sets it up, ready for its first packet.
fn streaming(divider: u16) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3R);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    let mut inquiry = vec![0u8; 11];
    inquiry[0..2].copy_from_slice(&divider.to_le_bytes());
    inquiry[9] = 1; // one channel
    inquiry.push(0x1C); // GSR
    m.apply_inquiry(&inquiry);
    m.prepare_for_streaming();
    m
}

/// 51.2 Hz, 640 ticks a sample: a reorder window of 5120 ticks.
fn at_51_2_hz() -> DeviceModel {
    streaming(640)
}

/// The channels a packet is given, from its timestamp and the PC time it arrived at.
fn decode(m: &mut DeviceModel, ticks: u32, pc_time_ms: u64) -> Vec<f64> {
    let mut p = ticks.to_le_bytes()[..3].to_vec();
    p.resize(m.packet_size, 0);
    m.decode(&p, pc_time_ms).values
}

fn value(m: &DeviceModel, sample: &[f64], name: &str, format: Format) -> f64 {
    sample[m.channel_index(name, format).unwrap()]
}

/// Each packet's Timestamp (calibrated), in ms.
fn times(m: &mut DeviceModel, ticks: &[u32]) -> Vec<f64> {
    ticks
        .iter()
        .map(|&t| {
            let s = decode(m, t, 0);
            value(m, &s, "Timestamp", Format::Calibrated)
        })
        .collect()
}

/// Counter ticks in ms, as the Java converts them: ticks / 32768 Hz x 1000.
fn ms(ticks: u64) -> f64 {
    ticks as f64 / 32768.0 * 1000.0
}

/// The counter runs at 32768 Hz, 32.768 ticks a millisecond. A stream's first sample is placed at
/// its own counter value, not at zero, and its raw Timestamp is the packet's.
#[test]
fn a_samples_time_is_its_counter_at_32768_hz_from_the_first_sample_on() {
    let mut m = at_51_2_hz();
    let first = decode(&mut m, 1000, 0);
    assert_eq!(
        value(&m, &first, "Timestamp", Format::Calibrated),
        30.517578125
    );
    assert_eq!(value(&m, &first, "Timestamp", Format::Raw), 1000.0);
    let a_second_later = decode(&mut m, 1000 + 32768, 0);
    assert_eq!(
        value(&m, &a_second_later, "Timestamp", Format::Calibrated),
        1030.517578125
    );
}

/// Across a wrap of the counter (every 512 s) the time runs on, a sample period at a time.
#[test]
fn the_time_runs_on_across_a_wrap_one_sample_period_at_a_time() {
    let mut m = at_51_2_hz();
    let start = TICKS_24 - 20 * 640;
    let ticks: Vec<u32> = (0..40).map(|i| (start + i * 640) % TICKS_24).collect();
    assert_eq!(ticks.windows(2).filter(|w| w[1] < w[0]).count(), 1);

    let got = times(&mut m, &ticks);

    let expected: Vec<f64> = (0..40).map(|i| ms((start + i * 640) as u64)).collect();
    assert_eq!(got, expected);
}

/// A packet that arrives behind the one before it, within eight sample periods, is a reordered
/// one: it is placed when it was taken, behind its predecessor, and no wrap is counted, so the
/// next packet is where it should be.
#[test]
fn a_packet_behind_its_predecessor_is_placed_where_it_was_taken() {
    let mut m = at_51_2_hz();
    let got = times(&mut m, &[100_000, 99_000, 101_000]);
    assert_eq!(got, [ms(100_000), ms(99_000), ms(101_000)]);
}

/// A step back of 10000 ticks (0.3 s, sixteen periods at 51.2 Hz) is not a reorder: the counter
/// wrapped during a dropout of almost 512 s. With the rate unknown there is no window at all, as
/// in the Java (TimestampUnwrap.reorderWindowTicks), so it is a wrap then too.
#[test]
fn a_step_back_beyond_eight_periods_is_a_wrap_whether_the_rate_is_known_or_not() {
    let mut unknown = at_51_2_hz();
    unknown.sampling_rate = f64::NAN;
    for mut m in [at_51_2_hz(), unknown] {
        let got = times(&mut m, &[16_700_000, 16_690_000]);
        let wrapped = 16_700_000 + (TICKS_24 - 10_000) as u64;
        assert_eq!(
            got,
            [ms(16_700_000), ms(wrapped)],
            "at {} Hz",
            m.sampling_rate
        );
    }
}

/// A timestamp of exactly zero is a wrap only if the sample before it was within a second (32768
/// ticks) of the top of the counter's range. From further down it is a record the firmware never
/// stamped, and the time holds where it was.
#[test]
fn a_zero_is_a_wrap_only_within_a_second_of_the_top_of_the_range() {
    let mut m = at_51_2_hz();
    let got = times(&mut m, &[TICKS_24 - 32768, 0]);
    assert_eq!(got, [ms((TICKS_24 - 32768) as u64), ms(TICKS_24 as u64)]);

    let mut m = at_51_2_hz();
    let got = times(&mut m, &[TICKS_24 - 32769, 0]);
    let held = ms((TICKS_24 - 32769) as u64);
    assert_eq!(got, [held, held]);
}

/// A recording at 504.123 Hz with a packet never stamped every 200 samples, as LogAndStream
/// v1.00.x to v1.01.003 could send under SD back-pressure: each holds the time before it, and the
/// recording is as long as it was recorded, not 512 s longer for each.
#[test]
fn a_recording_with_unstamped_packets_keeps_its_length() {
    let mut m = streaming(65);
    let start = 1_000_000;
    let mut first = None;
    let mut last = 0.0;
    for i in 0..800u32 {
        if i > 0 && i % 200 == 0 {
            let held = times(&mut m, &[0])[0];
            assert_eq!(held, last, "sample {}", i);
        }
        last = times(&mut m, &[start + i * 65])[0];
        first.get_or_insert(last);
    }
    assert_eq!(first, Some(ms(start as u64)));
    assert_eq!(last, ms((start + 799 * 65) as u64));
}

/// A sample whose timestamp was rejected keeps the time before it, and so does its
/// System_Timestamp_Plot, the time it is plotted at; its System_Timestamp is its own PC time.
#[test]
fn a_rejected_sample_is_plotted_at_the_held_time() {
    let mut m = at_51_2_hz();
    let good = decode(&mut m, 7_406_506, 1_000_000);
    let bad = decode(&mut m, 0, 1_000_002);
    for name in ["Timestamp", "System_Timestamp_Plot"] {
        let (a, b) = (
            value(&m, &good, name, Format::Calibrated),
            value(&m, &bad, name, Format::Calibrated),
        );
        assert_eq!(a, b, "{}", name);
    }
    let pc = value(&m, &bad, "System_Timestamp", Format::Calibrated);
    assert_eq!(pc, 1_000_002.0);
}

/// System_Timestamp_Plot, as Consensys plots a stream: the first sample is placed at the PC time
/// it arrived at, and every later one that far from it on the device's clock, whenever it
/// arrives. Here the next sample comes 32768 ticks (1 s) later on the device and 999 ms later on
/// the PC, and is plotted 1000 ms on.
#[test]
fn the_plot_takes_the_first_sample_as_now_then_follows_the_device_clock() {
    const NOW: u64 = 1_700_000_000_000;
    let mut m = at_51_2_hz();
    let first = decode(&mut m, 500_000, NOW);
    let next = decode(&mut m, 500_000 + 32768, NOW + 999);

    let plot = |s: &[f64]| value(&m, s, "System_Timestamp_Plot", Format::Calibrated);
    assert_eq!(plot(&first), NOW as f64);
    assert_eq!(plot(&next), (NOW + 1000) as f64);
    let zeroed = value(
        &m,
        &next,
        "System_Timestamp_Plot_Zeroed",
        Format::Calibrated,
    );
    assert_eq!(zeroed, 1000.0);
    let pc = value(&m, &next, "System_Timestamp", Format::Calibrated);
    assert_eq!(pc, (NOW + 999) as f64);
}

/// A new stream starts both afresh: its first sample passes through the unwrap as the first of a
/// stream does, though it is far behind the last stream's last sample, and is plotted at the PC
/// time it arrives at.
#[test]
fn a_new_stream_starts_its_unwrap_and_its_plot_afresh() {
    const NOW: u64 = 1_700_000_000_000;
    let mut m = at_51_2_hz();
    decode(&mut m, 1000, NOW);
    decode(&mut m, 16_000_000, NOW + 10_000);

    m.prepare_for_streaming();
    let first = decode(&mut m, 50_000, NOW + 30_000);

    assert_eq!(
        value(&m, &first, "Timestamp", Format::Calibrated),
        ms(50_000)
    );
    assert_eq!(
        value(&m, &first, "System_Timestamp_Plot", Format::Calibrated),
        (NOW + 30_000) as f64
    );
}
