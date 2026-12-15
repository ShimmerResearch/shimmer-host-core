//! A streamed sample's timeline in two cases tests/logandstream/timeline_streamed.rs and
//! tests/logandstream/timeline_unwrap_vectors.rs do not reach: a new stream whose first sample sits
//! just below the top of the counter's range, and the trial reception rate around a packet that
//! arrives late or never. Packets go through `DeviceModel::decode`, from an inquiry reply.
//!
//! The reference is the Java driver: TimestampUnwrap and ShimmerObject.resetCalibratedTimeStamp
//! for the unwrap, and ShimmerObject.calculateTrialPacketLoss for Packet_Reception_Rate_Trial.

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

/// One calibrated channel of each packet, stamped with these ticks, in turn.
fn decoded(m: &mut DeviceModel, ticks: &[u32], name: &str) -> Vec<f64> {
    let at = m.channel_index(name, Format::Calibrated).unwrap();
    ticks
        .iter()
        .map(|&t| {
            let mut p = t.to_le_bytes()[..3].to_vec();
            p.resize(m.packet_size, 0);
            m.decode(&p, 0).values[at]
        })
        .collect()
}

/// Counter ticks in ms, as the Java converts them: ticks / 32768 Hz x 1000.
fn ms(ticks: u64) -> f64 {
    ticks as f64 / 32768.0 * 1000.0
}

/// A stream start forgets the stream before it entirely, including that it had a sample at all:
/// ShimmerObject.resetCalibratedTimeStamp clears mHasPreviousTimeStamp along with the unwrapped
/// time and the cycle. So the new stream's first sample passes through even just below the top of
/// the range. Measured against a reset time of zero instead, it would be 100 ticks behind it, a
/// packet reordered across the origin, and the whole stream would land 512 s early. The stream
/// then wraps forward from it, a period on.
#[test]
fn a_new_streams_first_sample_just_below_the_top_of_the_range_passes_through() {
    let mut m = streaming(640);
    decoded(&mut m, &[1_000_000, 1_000_640], "Timestamp");

    m.prepare_for_streaming();
    let near_top = TICKS_24 - 100;
    let got = decoded(&mut m, &[near_top, 540], "Timestamp");

    let first = near_top as u64;
    assert_eq!(got, [ms(first), ms(first + 640)]);
}

/// Packet_Reception_Rate_Trial is the packets received over the sample periods since the stream's
/// first sample, clamped to 0-100 %; at the first sample no period has passed, and it reads 100.
/// A packet that arrives after the one that skipped over it costs nothing: the rate is 100 % at
/// every sample. A packet that never comes counts as the Java driver counts it: the first sample
/// is received but not expected, so it makes up for one lost packet, and the rate falls below
/// 100 % only with the second, here 5 received over 6 periods. (Counting the gaps in the
/// timestamps instead would find the first lost packet already.) At 512 Hz, 64 ticks a sample,
/// where the millisecond arithmetic is exact.
#[test]
fn a_late_packet_costs_the_reception_rate_nothing_and_lost_ones_count_as_in_java() {
    let rate = |ticks: &[u32]| decoded(&mut streaming(64), ticks, "Packet_Reception_Rate_Trial");

    assert_eq!(
        rate(&[1024, 1152, 1088, 1216]),
        [100.0; 4],
        "a swapped pair"
    );
    assert_eq!(rate(&[1024, 1152, 1216]), [100.0; 3], "one packet lost");
    assert_eq!(
        rate(&[1024, 1152, 1216, 1280, 1408]),
        [100.0, 100.0, 100.0, 100.0, (5.0 / 6.0) * 100.0],
        "two packets lost"
    );
}
