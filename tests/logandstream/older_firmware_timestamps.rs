//! The 2-byte timestamp of a Shimmer3 before LogAndStream v0.5.4 (ShimmerObject
//! .updateTimestampByteLength), streamed and in SD data files, and what else an older release's
//! SD header holds differently: no expansion board before v0.6.13
//! (ShimmerVerObject.isSupportedExpansionBrdIdInSdHeader), and no rebuilt first-record time on a
//! 2-byte counter (SdTimestampAnchor.firstTsOffsetFromInitialTsTicks).
//!
//! The unwrap vectors are log-and-stream-common's Test/conformance/timestamp_unwrap.json,
//! revision 1, the six for the 2-byte counter, which the Java driver's TimestampUnwrap runs
//! (API_00010_TimestampUnwrapVectorsTest, API_00009_TimestampUnwrapTest). The rule is the
//! 3-byte counter's with a 2^16 modulo, except that a zero is never an unstamped record: a 2-byte
//! counter's whole range is 2 s, so a stall really can cross it. The Java driver has no
//! recovery of wraps from the host's clock, nor does the library: the PC time a packet arrives at
//! never moves its timestamp.

use crate::common;

use common::TracedSdDataFile;
use shimmer_host_core::logandstream::model::{DeviceModel, Format, SHIMMER_3};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

const TICKS_16: i64 = 1 << 16;

struct Vector {
    id: &'static str,
    rate_hz: f64,
    raw: &'static [u32],
    unwrapped: &'static [i64],
    final_cycle: i64,
}

const VECTORS: [Vector; 6] = [
    Vector {
        id: "wrap-16bit",
        rate_hz: 51.2,
        raw: &[65436, 28],
        unwrapped: &[65436, 65564],
        final_cycle: 1,
    },
    Vector {
        id: "zero-on-16bit-is-a-wrap",
        rate_hz: 51.2,
        raw: &[30000, 0],
        unwrapped: &[30000, 65536],
        final_cycle: 1,
    },
    Vector {
        id: "reorder-one-period-16bit",
        rate_hz: 51.2,
        raw: &[40000, 41280, 40640, 41920],
        unwrapped: &[40000, 41280, 40640, 41920],
        final_cycle: 0,
    },
    Vector {
        id: "wrap-after-heavy-loss-16bit",
        rate_hz: 51.2,
        raw: &[60000, 1000],
        unwrapped: &[60000, 66536],
        final_cycle: 1,
    },
    Vector {
        id: "wrap-spanning-dropout-1p8s-16bit",
        rate_hz: 51.2,
        raw: &[60000, 53446],
        unwrapped: &[60000, 118982],
        final_cycle: 1,
    },
    Vector {
        id: "low-rate-clamp-16bit",
        rate_hz: 32.0,
        raw: &[60000, 1000],
        unwrapped: &[60000, 66536],
        final_cycle: 1,
    },
];

/// A Shimmer3 on LogAndStream `version`, streaming GSR alone at 32768 Hz / `divider`.
fn streaming(version: (u8, u8), divider: u16) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3);
    m.apply_firmware_version(&[3, 0, 0, 0, version.0, version.1]);
    let mut inquiry = vec![0u8; 8];
    inquiry[0..2].copy_from_slice(&divider.to_le_bytes());
    inquiry[6] = 1;
    inquiry.push(0x1C);
    m.apply_inquiry(&inquiry);
    m.prepare_for_streaming();
    m
}

fn divider(rate_hz: f64) -> u16 {
    (32768.0 / rate_hz).round() as u16
}

/// The unwrapped ticks a streamed packet with this timestamp is given, the PC time it arrived at
/// `pc_ms`.
fn streamed(m: &mut DeviceModel, ticks: u32, pc_ms: u64) -> f64 {
    let mut packet = ticks.to_le_bytes()[..m.timestamp_bytes()].to_vec();
    packet.resize(m.packet_size, 0);
    let at = m.channel_index("Timestamp", Format::Calibrated).unwrap();
    m.decode(&packet, pc_ms).values[at] * 32768.0 / 1000.0
}

#[test]
fn every_2_byte_vector_unwraps_as_specified_when_streamed() {
    for v in &VECTORS {
        let mut m = streaming((5, 3), divider(v.rate_hz));
        assert_eq!(m.timestamp_bytes(), 2);
        let got: Vec<i64> = v
            .raw
            .iter()
            .map(|&t| streamed(&mut m, t, 0).round() as i64)
            .collect();
        assert_eq!(got, v.unwrapped, "{}", v.id);
        assert_eq!(
            got.last().unwrap().div_euclid(TICKS_16),
            v.final_cycle,
            "{}",
            v.id
        );
    }
}

/// The window on the 2-byte counter: eight sample periods at 51.2 Hz (5120 ticks), and at 1 Hz
/// clamped to an eighth of the counter's range (8192), which the unclamped 262144 would exceed
/// four times over, losing every wrap. A step back as far as the window is a reorder; one tick
/// further is a wrap.
#[test]
fn the_reorder_window_at_16_bits_is_eight_periods_clamped_to_an_eighth_of_the_range() {
    for (rate, window) in [(51.2, 5120u32), (1.0, 8192)] {
        let reordered = |back: u32| {
            let mut m = streaming((5, 3), divider(rate));
            streamed(&mut m, 30000, 0);
            streamed(&mut m, 30000 - back, 0) == (30000 - back) as f64
        };
        assert!(reordered(window), "{} Hz: {} back", rate, window);
        assert!(!reordered(window + 1), "{} Hz: {} back", rate, window + 1);
    }
}

/// A long gap forward is forward motion; a few periods back is a reorder.
#[test]
fn a_long_gap_forward_is_forward_and_a_few_periods_back_a_reorder_on_the_2_byte_counter() {
    let mut m = streaming((5, 3), 640);
    assert_eq!(streamed(&mut m, 1000, 0), 1000.0);
    assert_eq!(streamed(&mut m, 50000, 0), 50000.0, "49000 ticks on, 1.5 s");
    assert_eq!(
        streamed(&mut m, 50000 - 3 * 640, 0),
        48080.0,
        "3 periods back"
    );
}

/// The host's clock says nothing of wraps: a packet 100 ms later by the PC, 3277 ticks later by
/// its counter, is 3277 ticks on, and one that arrives 3 s later by the PC, its counter 640 ticks
/// on, is still 640 ticks on, not a wrap the PC time would imply.
#[test]
fn the_host_clock_never_moves_a_2_byte_timestamp() {
    let mut m = streaming((5, 3), 640);
    assert_eq!(streamed(&mut m, 1000, 1_000_000), 1000.0);
    assert_eq!(streamed(&mut m, 4277, 1_000_100), 4277.0);
    assert_eq!(streamed(&mut m, 4917, 1_003_100), 4917.0);
}

/// A Shimmer3 SD data file from LogAndStream `version`, GSR alone at 32768 Hz / `divider`, its
/// header's initial timestamp `initial`, with a record at each of `ticks`: the expansion board
/// recorded as an SR48-3-0 (a GSR+ of the newer IMU), which a release before v0.6.13 does not
/// record.
fn sd_file(version: (u8, u8), divider: u16, initial: u32, ticks: &[u32]) -> Vec<u8> {
    let mut f = vec![0u8; 256];
    f[0..2].copy_from_slice(&divider.to_le_bytes());
    f[3] = 1 << 2; // GSR
    f[31] = SHIMMER_3;
    f[35] = 3; // LogAndStream
    f[38] = version.0;
    f[39] = version.1;
    f[76..182].fill(0xFF);
    f[214..217].copy_from_slice(&[48, 3, 0]);
    f[222..225].fill(0xFF);
    f[252..256].copy_from_slice(&initial.to_le_bytes());
    let bytes = if version < (5, 4) { 2 } else { 3 };
    for &t in ticks {
        f.extend_from_slice(&t.to_le_bytes()[..bytes]);
        f.extend_from_slice(&2000u16.to_le_bytes());
    }
    f
}

/// Each record's Timestamp (raw, in ticks): its unwrapped counter value, with the header's initial
/// timestamp added and the first record's anchor deducted; and the reader.
fn read(bytes: &[u8]) -> (SdDataFile, Vec<f64>) {
    let mut sd = SdDataFile::new();
    let mut events = sd.receive(bytes);
    events.extend(sd.finish());
    let at = sd.model().channel_index("Timestamp", Format::Raw).unwrap();
    let ticks = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.values[at]),
            Event::Error(m) => panic!("{}", m),
            _ => None,
        })
        .collect();
    (sd, ticks)
}

#[test]
fn every_2_byte_vector_unwraps_as_specified_in_an_sd_data_file() {
    for v in &VECTORS {
        let (sd, got) = read(&sd_file((5, 3), divider(v.rate_hz), v.raw[0], v.raw));
        assert_eq!(sd.model().packet_size, 4, "{}", v.id);
        let expected: Vec<f64> = v.unwrapped.iter().map(|&t| t as f64).collect();
        assert_eq!(got, expected, "{}", v.id);
    }
}

#[test]
fn an_sd_record_has_a_2_byte_timestamp_before_v0_5_4_and_3_from_it() {
    let (sd, got) = read(&sd_file((5, 3), 640, 0x1234, &[0x1234, 0x1234 + 640]));
    assert_eq!(sd.model().packet_size, 2 + 2);
    assert_eq!(got, [4660.0, 5300.0]);
    let (sd, got) = read(&sd_file((5, 4), 640, 0x123456, &[0x123456, 0x123456 + 640]));
    assert_eq!(sd.model().packet_size, 3 + 2);
    assert_eq!(got, [1193046.0, 1193686.0]);
}

/// From v0.5.4 the first record's own counter time is rebuilt from the header's initial
/// timestamp; on a 2-byte counter it is not, and the first record keeps the header's time.
#[test]
fn a_2_byte_counter_keeps_the_first_record_at_the_header_time() {
    // The header 100 ticks before the first record.
    let (_, two) = read(&sd_file(
        (5, 3),
        640,
        1_000_000,
        &[(1_000_100 % 65536) as u32],
    ));
    assert_eq!(two, [1_000_000.0]);
    let (_, three) = read(&sd_file((5, 4), 640, 1_000_000, &[1_000_100]));
    assert_eq!(three, [1_000_100.0]);
}

/// The SD header records the expansion board from v0.6.13; before it, no board is read from it,
/// and the sensors are the earlier IMU's.
#[test]
fn the_sd_header_holds_the_board_from_v0_6_13() {
    let (sd, _) = read(&sd_file((6, 12), 640, 0, &[100]));
    assert_eq!(sd.model().expansion_board, [0; 3]);
    let (sd, _) = read(&sd_file((6, 13), 640, 0, &[100]));
    assert_eq!(sd.model().expansion_board, [48, 3, 0]);
}

/// The trace: a file from v0.5.3 whose 2-byte counter wraps, read 7 bytes at a time.
#[test]
fn an_older_sd_data_file_with_2_byte_timestamps_is_traced() {
    let bytes = sd_file((5, 3), 640, 0, &[64000, 64640, 65280, 384, 1024]);
    let mut sd = TracedSdDataFile::new("sd_shimmer3_v0_5_3_2_byte_timestamps");
    let mut samples = 0;
    for chunk in bytes.chunks(7) {
        samples += sd
            .receive(chunk)
            .iter()
            .filter(|e| matches!(e, Event::Sample(_)))
            .count();
    }
    sd.finish();
    assert_eq!(samples, 5);
}
