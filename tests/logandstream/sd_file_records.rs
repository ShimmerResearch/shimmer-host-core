//! SD data file records: where a timestamp of zero is a wrap and where a record never stamped,
//! the times of the records around one that was dropped, a calibration block in the header
//! beside one never written, and the gyro's on-the-fly offset calibration. The reference is the
//! Java driver's ShimmerSDLog, as Consensys imports with it: its TimestampUnwrap and
//! SdTimestampAnchor for the times, CalibDetailsKinematic for the header's blocks, and
//! GyroOnTheFlyCalModule for the gyro. The files are built here byte by byte from the header
//! layout (log-and-stream-common docs/SHIMMER3_SD_CARD_FORMAT.md), but for one cut from a real
//! recording.

use crate::common;

use common::*;
use shimmer_host_core::common::kinematic::{SD_HEADER, UNKNOWN};
use shimmer_host_core::logandstream::model::{
    Format, SENSOR_ANALOG_ACCEL, SENSOR_LSM303_ACCEL, SENSOR_MPU9X50_GYRO, SHIMMER_3,
};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

// The header's sensor bits, bytes 3-7 (ShimmerObject.SDLogHeader).
const ACCEL_LN: u64 = 1 << 7;
const GYRO: u64 = 1 << 6;
const GSR: u64 = 1 << 2;
const ACCEL_WR: u64 = 1 << 12;

const TICKS_24: u32 = 1 << 24;

/// A Shimmer3's header, as LogAndStream writes it: 32768 Hz / `divider`, the firmware, the
/// enabled sensors and the expansion board. The calibration blocks (76-181), the BMP280's last
/// two coefficient bytes and the pressure sensor ID (222-224) are 0xFF, never written; everything
/// else is 0, which includes an initial timestamp of 0 and no RTC difference.
fn shimmer3(firmware: (u16, u8, u8), divider: u16, sensors: u64, board: [u8; 3]) -> Vec<u8> {
    let mut h = vec![0u8; 256];
    h[0..2].copy_from_slice(&divider.to_le_bytes());
    h[3..8].copy_from_slice(&sensors.to_le_bytes()[..5]);
    h[31] = SHIMMER_3;
    h[35] = 3; // LogAndStream
    h[36..38].copy_from_slice(&firmware.0.to_be_bytes());
    h[38] = firmware.1;
    h[39] = firmware.2;
    h[76..182].fill(0xFF);
    h[214..217].copy_from_slice(&board);
    h[222..225].fill(0xFF);
    h
}

/// A record: its 24-bit timestamp, little-endian, then its channels' bytes.
fn record(ticks: u32, fields: &[u8]) -> Vec<u8> {
    [&ticks.to_le_bytes()[..3], fields].concat()
}

/// The whole file at once: the reader, its events, and the samples' values.
fn read(header: &[u8], records: &[Vec<u8>]) -> (SdDataFile, Vec<Event>, Vec<Vec<f64>>) {
    let mut sd = SdDataFile::new();
    let mut events = sd.receive(&[header.to_vec(), records.concat()].concat());
    events.extend(sd.finish());
    let samples = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.values.clone()),
            _ => None,
        })
        .collect();
    (sd, events, samples)
}

fn value(sd: &SdDataFile, sample: &[f64], name: &str, format: Format) -> f64 {
    sample[sd.model().channel_index(name, format).unwrap()]
}

fn cal3(sd: &SdDataFile, sample: &[f64], channels: [&str; 3]) -> [f64; 3] {
    channels.map(|c| value(sd, sample, c, Format::Calibrated))
}

fn close3(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1e-12)
}

fn le16(v: i32) -> [u8; 2] {
    (v as u16).to_le_bytes()
}

const ACCEL_LN_XYZ: [&str; 3] = ["Accel_LN_X", "Accel_LN_Y", "Accel_LN_Z"];
const ACCEL_WR_XYZ: [&str; 3] = ["Accel_WR_X", "Accel_WR_Y", "Accel_WR_Z"];
const GYRO_XYZ: [&str; 3] = ["Gyro_X", "Gyro_Y", "Gyro_Z"];

/// A record stamped zero just after one at the top of the counter's range is the counter
/// wrapping onto zero, not a record the firmware never stamped: it is kept, a period on, and so
/// are the records after it. The first record is pinned to the header's initial timestamp, 0.
#[test]
fn a_zero_just_after_the_top_of_the_range_is_a_wrap_not_a_record_never_stamped() {
    let h = shimmer3((1, 1, 5), 640, GSR, [48, 3, 0]);
    let records = [TICKS_24 - 640, 0, 640].map(|t| record(t, &le16(2000)));

    let (sd, events, samples) = read(&h, &records);

    assert_eq!(sd.dropped_records(), 0);
    assert!(!events.iter().any(|e| matches!(e, Event::Discarded(_))));
    let ticks: Vec<f64> = samples
        .iter()
        .map(|s| value(&sd, s, "Timestamp", Format::Raw))
        .collect();
    assert_eq!(ticks, [0.0, 640.0, 1280.0]);
}

/// The Java's Timestamp and RealTime (calibrated, ms, as float64 bits) for the 39 records it
/// keeps of the file below.
const JAVA: [(u64, u64); 39] = [
    (0x40FB30B568000000, 0x427A0B3B95D2BCC5),
    (0x40FB31EDE8000000, 0x427A0B3B95D3F545),
    (0x40FB332668000000, 0x427A0B3B95D52DC5),
    (0x40FB345EE8000000, 0x427A0B3B95D66645),
    (0x40FB359768000000, 0x427A0B3B95D79EC5),
    (0x40FB36CFE8000000, 0x427A0B3B95D8D745),
    (0x40FB380868000000, 0x427A0B3B95DA0FC5),
    (0x40FB3940E8000000, 0x427A0B3B95DB4845),
    (0x40FB3A7968000000, 0x427A0B3B95DC80C5),
    (0x40FB3BB1E8000000, 0x427A0B3B95DDB945),
    (0x40FB3E22E8000000, 0x427A0B3B95E02A45),
    (0x40FB3F5B68000000, 0x427A0B3B95E162C5),
    (0x40FB4093E8000000, 0x427A0B3B95E29B45),
    (0x40FB41CC68000000, 0x427A0B3B95E3D3C5),
    (0x40FB4304E8000000, 0x427A0B3B95E50C45),
    (0x40FB443D68000000, 0x427A0B3B95E644C5),
    (0x40FB4575E8000000, 0x427A0B3B95E77D45),
    (0x40FB46AE68000000, 0x427A0B3B95E8B5C5),
    (0x40FB47E6E8000000, 0x427A0B3B95E9EE45),
    (0x40FB491F68000000, 0x427A0B3B95EB26C5),
    (0x40FB4A57E8000000, 0x427A0B3B95EC5F45),
    (0x40FB4B9068000000, 0x427A0B3B95ED97C5),
    (0x40FB4CC8E8000000, 0x427A0B3B95EED045),
    (0x40FB4E0168000000, 0x427A0B3B95F008C5),
    (0x40FB4F39E8000000, 0x427A0B3B95F14145),
    (0x40FB507268000000, 0x427A0B3B95F279C5),
    (0x40FB51AAE8000000, 0x427A0B3B95F3B245),
    (0x40FB52E368000000, 0x427A0B3B95F4EAC5),
    (0x40FB541BE8000000, 0x427A0B3B95F62345),
    (0x40FB555468000000, 0x427A0B3B95F75BC5),
    (0x40FB568CE8000000, 0x427A0B3B95F89445),
    (0x40FB57C568000000, 0x427A0B3B95F9CCC5),
    (0x40FB58FDE8000000, 0x427A0B3B95FB0545),
    (0x40FB5A3668000000, 0x427A0B3B95FC3DC5),
    (0x40FB5B6EE8000000, 0x427A0B3B95FD7645),
    (0x40FB5CA768000000, 0x427A0B3B95FEAEC5),
    (0x40FB5DDFE8000000, 0x427A0B3B95FFE745),
    (0x40FB5F1868000000, 0x427A0B3B96011FC5),
    (0x40FB6050E8000000, 0x427A0B3B96025845),
];

/// The first 40 records of a Shimmer3 recording (LogAndStream v1.01.004, 51.2 Hz, 13-byte
/// records), the 11th stamped zero, then five bytes that are not a whole record. The Java keeps
/// 39 records and gives the ones after the gap the times they were sampled at, two periods after
/// the 10th; this library keeps the same 39, at the same times, to the bit.
#[test]
fn a_record_never_stamped_is_dropped_and_the_rest_are_timed_as_the_java_times_them() {
    let recording = repo_bytes("tests/data/sd/shimmer3_gsr_ppg.bin");
    let mut bytes = recording[..256 + 40 * 13].to_vec();
    bytes[256 + 10 * 13..256 + 10 * 13 + 3].fill(0);
    bytes.extend([1, 2, 3, 4, 5]);

    let mut sd = SdDataFile::new();
    let mut events = sd.receive(&bytes);
    events.extend(sd.finish());

    assert_eq!(sd.model().packet_size, 13);
    assert_eq!((sd.records(), sd.dropped_records()), (40, 1));
    let samples: Vec<&Vec<f64>> = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(&s.values),
            _ => None,
        })
        .collect();
    assert_eq!(samples.len(), JAVA.len());
    for (i, (s, &(timestamp, real_time))) in samples.iter().zip(&JAVA).enumerate() {
        let got = (
            value(&sd, s, "Timestamp", Format::Calibrated),
            value(&sd, s, "RealTime", Format::Calibrated),
        );
        let java = (f64::from_bits(timestamp), f64::from_bits(real_time));
        assert!(
            same(got.0, java.0) && same(got.1, java.1),
            "{}: {:?} != {:?}",
            i,
            got,
            java
        );
    }
}

/// A header block the device wrote calibrates its sensor, and one it never wrote (0xFF) leaves
/// its sensor on its defaults, in the same file: here the low-noise accel's block (139), an
/// offset of 2000 and 80 counts per m/s^2 on each axis, aligned with the board; and the
/// wide-range accel's (76) blank, so the LSM303DLHC's ±2 g defaults apply, 1631 counts per m/s^2
/// with X and Z flipped. The model says which is which: the header's is its source, with its
/// values; the default has neither.
#[test]
fn a_written_calibration_block_calibrates_its_sensor_and_a_blank_one_leaves_the_default() {
    let mut h = shimmer3((1, 1, 5), 640, ACCEL_LN | ACCEL_WR, [31, 4, 0]);
    let mut block: Vec<u8> = [2000i16; 3]
        .iter()
        .chain(&[80i16; 3])
        .flat_map(|v| v.to_be_bytes())
        .collect();
    block.extend([100, 0, 0, 0, 100, 0, 0, 0, 100]);
    h[139..160].copy_from_slice(&block);
    let fields = [
        [2000, 2080, 2160].map(le16).concat(),
        [1631; 3].map(le16).concat(),
    ]
    .concat();

    let (sd, _, samples) = read(&h, &[record(100, &fields)]);

    let ln = cal3(&sd, &samples[0], ACCEL_LN_XYZ);
    assert!(close3(ln, [0.0, 1.0, 2.0]), "{:?}", ln);
    let wr = cal3(&sd, &samples[0], ACCEL_WR_XYZ);
    assert!(close3(wr, [-1.0, 1.0, -1.0]), "{:?}", wr);

    let m = sd.model();
    let ln = m.calibration(SENSOR_ANALOG_ACCEL, 0).unwrap();
    assert_eq!(ln.source, SD_HEADER);
    assert_eq!(ln.current_offset, Some([2000.0; 3]));
    let wr = m.calibration(SENSOR_LSM303_ACCEL, 0).unwrap();
    assert_eq!(wr.source, UNKNOWN);
    assert_eq!(wr.current_offset, None);
}

/// A still gyro logged at 51.2 Hz (LogAndStream v1.01.003), the same raw value (0x0101, 257) on
/// every axis of 60 records, its header's calibration blank, with or without derived sensor bit
/// 29, the on-the-fly offset calibration.
fn still_gyro(on_the_fly: bool) -> (SdDataFile, Vec<Vec<f64>>) {
    let mut h = shimmer3((1, 1, 3), 640, GYRO, [48, 3, 0]);
    if on_the_fly {
        h[217] = 1 << 5; // derived sensors bit 29: byte 217 holds bits 24-31
    }
    let records: Vec<Vec<u8>> = (1..=60).map(|i| record(640 * i, &[0x01; 6])).collect();
    let (sd, events, samples) = read(&h, &records);
    assert_eq!(samples.len(), 60, "{:?}", events.first());
    (sd, samples)
}

/// With bit 29 set, the gyro's offset is re-estimated once a window of a second's samples (51 at
/// 51.2 Hz) has filled and varied by less than 1.2 deg/s: the mean of the raw values, 257,
/// becomes the offset from the next record on. So the 51st record is still calibrated on the
/// default offset, and every later one reads exactly 0.
#[test]
fn the_gyro_offset_is_re_estimated_once_a_still_window_has_filled() {
    let (sd, samples) = still_gyro(true);

    let before = cal3(&sd, &samples[50], GYRO_XYZ);
    assert!(before.iter().all(|&v| v != 0.0), "{:?}", before);
    for (i, s) in samples.iter().enumerate().skip(51) {
        let after = cal3(&sd, s, GYRO_XYZ);
        assert!(after.iter().all(|v| v.to_bits() == 0), "{}: {:?}", i, after);
    }
    let gyro = sd.model().calibration(SENSOR_MPU9X50_GYRO, 0).unwrap();
    assert_eq!(gyro.current_offset, Some([257.0; 3]));
}

/// Without bit 29 the gyro keeps the offset it was given: the last record reads as the first.
#[test]
fn without_derived_sensor_bit_29_the_gyro_keeps_its_offset() {
    let (sd, samples) = still_gyro(false);

    let first = cal3(&sd, &samples[0], GYRO_XYZ);
    assert!(first.iter().all(|&v| v != 0.0), "{:?}", first);
    assert_eq!(cal3(&sd, &samples[59], GYRO_XYZ), first);
    let gyro = sd.model().calibration(SENSOR_MPU9X50_GYRO, 0).unwrap();
    assert_eq!(gyro.current_offset, None);
}
