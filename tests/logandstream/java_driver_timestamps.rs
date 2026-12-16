//! Two timestamp-unwrap cases from the Java driver's own tests that the conformance vectors
//! (tests/logandstream/timeline_unwrap_vectors.rs) do not hold: a recording with several records
//! the firmware never stamped, and a sampling rate of minus infinity. Each runs through both of the
//! library's timestamp paths, an SD data file's records (`SdDataFile`) and streamed packets
//! (`DeviceModel::decode`).
//!
//! Checked against the Java driver's TimestampUnwrap (unwrap and reorderWindowTicks), as its
//! API_00009_TimestampUnwrapTest (testFourBadRecordsNoLongerInflateARecording) and
//! API_00010_TimestampUnwrapVectorsTest (testWindowIsZeroForEveryShapeOfUnknownRate) state it.
//!
//! Not covered here: the 2-byte counter of older firmware, which the library refuses.

use shimmer_host_core::logandstream::model::{DeviceModel, Format, SHIMMER_3, SHIMMER_3R};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

const TICKS_24: i64 = 1 << 24;
/// 65 ticks of the 32768 Hz clock a sample: 504.123 Hz, the rate of the customer's recording the
/// Java's fix was made for.
const PERIOD: u32 = 65;

/// Unwrapped ticks in ms, as the Java converts them: ticks / 32768 Hz x 1000.
fn ms(ticks: i64) -> f64 {
    ticks as f64 / 32768.0 * 1000.0
}

/// A Shimmer3 SD data file from LogAndStream v1.01.005, GSR alone, at 32768 Hz / `divider`, with
/// a record at each of `ticks`. Its header's initial timestamp is the first record's own, so each
/// record's Timestamp (raw) is its unwrapped counter value.
fn sd_file(divider: u16, ticks: &[u32]) -> Vec<u8> {
    let mut f = vec![0u8; 256];
    f[0..2].copy_from_slice(&divider.to_le_bytes());
    f[3] = 1 << 2; // GSR
    f[31] = SHIMMER_3;
    f[35] = 3; // LogAndStream
    f[37] = 1;
    f[38] = 1;
    f[39] = 5;
    f[76..182].fill(0xFF);
    f[214..217].copy_from_slice(&[48, 3, 0]);
    f[222..225].fill(0xFF);
    // SDH_INITIAL_TIMESTAMP: byte 251 the most significant of five, then 255 down to 252.
    f[252..255].copy_from_slice(&ticks[0].to_le_bytes()[..3]);
    for &t in ticks {
        f.extend_from_slice(&t.to_le_bytes()[..3]);
        f.extend_from_slice(&2000u16.to_le_bytes());
    }
    f
}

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

/// The time a streamed packet stamped `ticks` is given, in ms: its Timestamp (calibrated).
fn streamed_ms(m: &mut DeviceModel, ticks: u32) -> f64 {
    let mut p = ticks.to_le_bytes()[..3].to_vec();
    p.resize(m.packet_size, 0);
    let at = m.channel_index("Timestamp", Format::Calibrated).unwrap();
    m.decode(&p, 0).values[at]
}

/// 800 samples from tick 1,000,000, one period apart, with a record stamped zero before the
/// 200th, the 400th and the 600th, as the customer's file had them.
fn recording_with_records_never_stamped() -> (Vec<u32>, Vec<u32>) {
    let first = 1_000_000;
    let mut sampled = Vec::new();
    let mut written = Vec::new();
    for i in 0..800 {
        if i > 0 && i % 200 == 0 {
            written.push(0);
        }
        let t = first + i * PERIOD;
        sampled.push(t);
        written.push(t);
    }
    (sampled, written)
}

/// A record stamped zero from the middle of the counter's range is one the firmware never
/// stamped, not a wrap. Read as wraps, the customer's four such records added 2048 s to a
/// 9 min 30 s recording. Here, at the recording's rate and with the rate unknown (a divider of 0,
/// no reorder window), as the Java's test runs it: each is dropped, no wrap is counted, and the
/// recording spans exactly the samples taken.
#[test]
fn records_never_stamped_do_not_lengthen_a_recording_read_from_its_sd_data_file() {
    let (sampled, written) = recording_with_records_never_stamped();
    for divider in [PERIOD as u16, 0] {
        let mut sd = SdDataFile::new();
        let mut events = sd.receive(&sd_file(divider, &written));
        events.extend(sd.finish());

        assert_eq!(sd.dropped_records(), 3, "divider {}", divider);
        let raw = sd.model().channel_index("Timestamp", Format::Raw).unwrap();
        let got: Vec<f64> = events
            .iter()
            .filter_map(|e| match e {
                Event::Sample(s) => Some(s.values[raw]),
                _ => None,
            })
            .collect();
        let expected: Vec<f64> = sampled.iter().map(|&t| t as f64).collect();
        assert_eq!(got, expected, "divider {}", divider);
        assert_eq!(
            got[got.len() - 1] - got[0],
            (799 * PERIOD) as f64,
            "divider {}",
            divider
        );
    }
}

/// The same recording streamed: each record never stamped holds the time before it, and the last
/// sample is where it was taken, 799 periods after the first.
#[test]
fn packets_never_stamped_do_not_lengthen_a_streamed_recording() {
    let (sampled, written) = recording_with_records_never_stamped();
    let mut m = streaming(PERIOD as u16);
    let got: Vec<f64> = written.iter().map(|&t| streamed_ms(&mut m, t)).collect();
    let mut held = Vec::new();
    let mut last = 0.0;
    for &t in &written {
        if t != 0 {
            last = ms(t as i64);
        }
        held.push(last);
    }
    assert_eq!(got, held);
    assert_eq!(
        got[got.len() - 1],
        ms((sampled[0] + 799 * PERIOD) as i64),
        "the last sample is 799 periods on"
    );
}

/// Minus infinity is not a rate either, so it gives no reorder window: a packet one tick behind
/// the one before is a wrap of the counter, as with every other unknown rate (zero, negative,
/// infinite, not a number), never a reorder that would lose the wrap.
#[test]
fn a_rate_of_minus_infinity_gives_no_reorder_window() {
    const FROM: u32 = 8_000_000;
    let mut m = streaming(640);
    m.sampling_rate = f64::NEG_INFINITY;
    assert_eq!(streamed_ms(&mut m, FROM), ms(FROM as i64));
    assert_eq!(
        streamed_ms(&mut m, FROM - 1),
        ms((FROM - 1) as i64 + TICKS_24)
    );
}
