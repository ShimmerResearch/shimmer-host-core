//! SD data file cases from the Consensys back end's tests of ShimmerSDLog (Shimmer-Advance-API,
//! ShimmerDriverAdvanced/src/test/java/com/shimmerresearch/binaryfile), the reader Consensys
//! imports with and the one this library's SD reader ports. Each file is built byte by byte as the
//! Java test builds it, header and records, and read through `SdDataFile`.
//!
//! Only the scenarios tests/logandstream/sd_data_file.rs, sd_data_file_cases.rs and
//! sd_file_records.rs do not already hold are here:
//!
//! - ADV_API_00031: records the firmware never stamped (timestamp 0), two of them in a long
//!   504 Hz file that also crosses a wrap of the 24-bit timestamp, and the same file clean;
//! - ADV_API_00039: the pressure sensor named in header byte 224 on a Shimmer3R, where the
//!   firmware is too old for the byte to count, and where the firmware inferred the sensor;
//! - ADV_API_00083: the low-noise accel's range on a Shimmer3R whose header holds a calibration
//!   block of zeros, as the Java test writes it, and one equal to the range's defaults.
//!
//! The Java's headers leave everything they do not set at 0, the calibration blocks included, where
//! the other SD tests here fill the blocks with 0xFF: a block of zeros is blank too.

use shimmer_host_core::common::kinematic::SD_HEADER;
use shimmer_host_core::logandstream::model::{
    Format, PRESSURE_SENSOR_BMP390, PRESSURE_SENSOR_BMP581, SENSOR_LSM6DSV_ACCEL_LN, SHIMMER_3,
    SHIMMER_3R,
};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

/// The header both Java tests write, Shimmer3 or Shimmer3R, as LogAndStream writes it: the
/// sampling divider, the hardware and firmware, a MAC, trial 1 of one Shimmer, the expansion board,
/// the pressure sensor ID (224) and the initial timestamp (251, then 255 down to 252). Everything
/// else is 0: no sensors, no SD sync, blank calibration blocks.
fn header(
    hardware: u8,
    firmware: (u16, u8, u8),
    divider: u16,
    board: [u8; 3],
    byte_224: u8,
    initial: u64,
) -> Vec<u8> {
    let mut h = vec![0u8; if hardware == SHIMMER_3R { 384 } else { 256 }];
    h[0..2].copy_from_slice(&divider.to_le_bytes());
    h[2] = 1; // buffer size
    h[18] = 54; // broadcast interval
    h[24..30].copy_from_slice(&[0x00, 0x06, 0x66, 0x80, 0xE0, 0xE1]);
    h[31] = hardware; // 30-31, big-endian
    h[32] = 1; // trial ID
    h[33] = 1; // number of Shimmers
    h[35] = 3; // LogAndStream; 34-35, big-endian
    h[36..38].copy_from_slice(&firmware.0.to_be_bytes());
    h[38] = firmware.1;
    h[39] = firmware.2;
    h[214..217].copy_from_slice(&board);
    h[224] = byte_224;
    let b = initial.to_le_bytes();
    h[252..256].copy_from_slice(&b[..4]);
    h[251] = b[4];
    h
}

/// A Shimmer3R's header lists its records' channels, by channel ID, from byte 314.
fn channel_table(h: &mut [u8], ids: &[u8]) {
    h[314] = ids.len() as u8;
    h[315..315 + ids.len()].copy_from_slice(ids);
}

/// A record: its 24-bit timestamp, little-endian, then its channels' bytes.
fn record(ticks: u64, fields: &[u8]) -> Vec<u8> {
    [&(ticks as u32).to_le_bytes()[..3], fields].concat()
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

fn errors(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

/// The calibrated channels' names, in order.
fn names(sd: &SdDataFile) -> Vec<&'static str> {
    sd.channels()
        .iter()
        .filter(|c| c.format == Format::Calibrated)
        .map(|c| c.name)
        .collect()
}

fn value(sd: &SdDataFile, sample: &[f64], name: &str, format: Format) -> f64 {
    let i = sd
        .model()
        .channel_index(name, format)
        .unwrap_or_else(|| panic!("no {} {:?} among {:?}", name, format, names(sd)));
    sample[i]
}

// --- ADV_API_00031: records the firmware never stamped -------------------------------------------

/// 32768 Hz / 65, 504.123 Hz, the rate the Java test's field evidence is in.
const PERIOD_TICKS: u64 = 65;
const ROWS: usize = 3000;
/// Near the top of the 24-bit range, so that the file crosses a wrap 63 records in.
const FIRST_TICK: u64 = 0xFFF000;

/// The Java test's file: a Shimmer3 on LogAndStream v1.01.003 logging gyro, mag (byte 3, 0x60)
/// and wide-range accel (byte 4, 0x10), 21-byte records one period apart from `FIRST_TICK`, the
/// header's initial timestamp, with the records at `never_stamped` stamped 0. Their fields are
/// numbered, so that a record read at the wrong offset would not look plausible.
fn never_stamped_file(never_stamped: &[usize]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut h = header(
        SHIMMER_3,
        (1, 1, 3),
        PERIOD_TICKS as u16,
        [31, 6, 0],
        0xFF,
        FIRST_TICK,
    );
    h[3] = 0x60;
    h[4] = 0x10;
    let records = (0..ROWS)
        .map(|i| {
            let ticks = if never_stamped.contains(&i) {
                0
            } else {
                (FIRST_TICK + i as u64 * PERIOD_TICKS) & 0xFF_FFFF
            };
            let fields: Vec<u8> = (3..21).map(|j| (i + j) as u8).collect();
            record(ticks, &fields)
        })
        .collect();
    (h, records)
}

fn timestamps(sd: &SdDataFile, samples: &[Vec<f64>]) -> Vec<f64> {
    samples
        .iter()
        .map(|s| value(sd, s, "Timestamp", Format::Raw))
        .collect()
}

/// ADV_API_00031 testZeroTimestampRowsAreDropped. Read as a wrap of the 24-bit timestamp, a record
/// stamped 0 adds 512 s to every record after it: four of them turned a customer's 9 min 30 s
/// trial into 43 min 38 s. Two in the middle of the file, after its wrap, are dropped and
/// counted; the rest keep their times, rising by a period at a time across the wrap and by two
/// across each drop, so the file spans exactly the samples it took.
#[test]
fn records_never_stamped_are_dropped_and_the_time_runs_on_across_the_wrap() {
    let (h, records) = never_stamped_file(&[500, 1500]);

    let (sd, events, samples) = read(&h, &records);

    assert!(errors(&events).is_empty(), "{:?}", errors(&events));
    assert_eq!(sd.model().packet_size, 21);
    assert_eq!(samples.len(), ROWS - 2);
    assert_eq!((sd.records(), sd.dropped_records()), (ROWS as u64, 2));
    let discarded = events
        .iter()
        .filter(|e| matches!(e, Event::Discarded(_)))
        .count();
    assert_eq!(discarded, 2);

    let t = timestamps(&sd, &samples);
    let steps: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(steps.iter().all(|&s| s > 0.0), "not strictly increasing");
    // A wrap missed or one made up would show as a step of 2^24 ticks.
    let largest = steps.iter().cloned().fold(0.0, f64::max);
    assert!(largest < (4 * PERIOD_TICKS) as f64, "a step of {}", largest);
    assert_eq!(
        t[t.len() - 1] - t[0],
        ((ROWS - 1) as u64 * PERIOD_TICKS) as f64
    );
}

/// ADV_API_00031 testCleanFileIsUnchanged: the same file with no record left unstamped keeps every
/// record, drops none, and steps one period at a time, the wrap included.
#[test]
fn a_file_with_every_record_stamped_is_read_whole_across_its_wrap() {
    let (h, records) = never_stamped_file(&[]);

    let (sd, events, samples) = read(&h, &records);

    assert!(errors(&events).is_empty(), "{:?}", errors(&events));
    assert_eq!(samples.len(), ROWS);
    assert_eq!(sd.dropped_records(), 0);
    assert!(!events.iter().any(|e| matches!(e, Event::Discarded(_))));
    let t = timestamps(&sd, &samples);
    for (i, w) in t.windows(2).enumerate() {
        assert_eq!(w[1] - w[0], PERIOD_TICKS as f64, "record {}", i + 1);
    }
}

// --- ADV_API_00039: the pressure sensor in header byte 224 ---------------------------------------

/// The Java test's Shimmer3R boards either side of the SR-number rule (isSupportedBmp581).
const SR31_10_0: [u8; 3] = [31, 10, 0];
const SR31_11_2: [u8; 3] = [31, 11, 2];

/// The Java test's Shimmer3R file: 51.2 Hz, pressure and temperature only (byte 5, 0x04; channel
/// IDs 0x1A temperature and 0x1B pressure), a pressure calibration block of non-zero bytes
/// (160-181), and 20 records of a 3-byte temperature and a 3-byte pressure.
fn pressure_file(internal: u8, board: [u8; 3], byte_224: u8) -> (SdDataFile, Vec<Vec<f64>>) {
    let mut h = header(SHIMMER_3R, (1, 1, internal), 640, board, byte_224, 0x1000);
    h[5] = 0x04;
    for (i, b) in h[160..182].iter_mut().enumerate() {
        *b = 0x11 + i as u8;
    }
    channel_table(&mut h, &[0x1A, 0x1B]);
    let records: Vec<Vec<u8>> = (0..20)
        .map(|i| {
            let fields: Vec<u8> = (3..9).map(|j| (0x40 + i + j) as u8).collect();
            record(0x1000 + i as u64 * 640, &fields)
        })
        .collect();

    let (sd, events, samples) = read(&h, &records);

    assert!(errors(&events).is_empty(), "{:?}", errors(&events));
    assert_eq!(
        sd.model().packet_size,
        9,
        "the sensor's bytes are taken either way"
    );
    assert_eq!(samples.len(), 20);
    (sd, samples)
}

/// The calibrated pressure and temperature channels, by name: the Java finds them by name, in no
/// order.
fn pressure_names(sd: &SdDataFile) -> Vec<&'static str> {
    let mut found: Vec<&str> = names(sd)
        .into_iter()
        .filter(|n| n.starts_with("Pressure") || n.starts_with("Temperature"))
        .collect();
    found.sort_unstable();
    found
}

/// ADV_API_00039 s3rOldFirmwareIgnoresTheByte. A Shimmer3R records the sensor from LogAndStream
/// v1.01.018; v1.01.006 to v1.01.017 pass the Shimmer3's threshold, not their own, so their byte
/// is ignored, whatever it says, and the SR number decides. Each BMP390 is decoded on the header's
/// coefficients; a BMP581's decoding is in tests/logandstream/sensor_decode_cases.rs.
#[test]
fn a_shimmer3r_before_v1_01_018_ignores_the_byte_and_its_board_decides() {
    for (internal, board, byte_224, sensor) in [
        (17, SR31_10_0, 0x03, PRESSURE_SENSOR_BMP390),
        (17, SR31_11_2, 0x02, PRESSURE_SENSOR_BMP581),
        (6, SR31_10_0, 0x03, PRESSURE_SENSOR_BMP390),
        (17, SR31_10_0, 0x04, PRESSURE_SENSOR_BMP390),
    ] {
        let case = format!("v1.01.{:03}, SR{:?}, 0x{:02X}", internal, board, byte_224);

        let (sd, samples) = pressure_file(internal, board, byte_224);

        assert_eq!(sd.model().pressure_sensor(), Some(sensor), "{}", case);
        if sensor == PRESSURE_SENSOR_BMP390 {
            assert_eq!(
                pressure_names(&sd),
                ["Pressure_BMP390", "Temperature_BMP390"],
                "{}",
                case
            );
            for name in ["Temperature_BMP390", "Pressure_BMP390"] {
                let v = value(&sd, &samples[0], name, Format::Calibrated);
                assert!(v.is_finite(), "{}: {} {}", case, name, v);
            }
        }
    }
}

/// ADV_API_00039 s3rInferredBmp581. Bit 7 says the firmware inferred the sensor from the board
/// rather than reading its chip ID; bits 0-6 still name it, so 0x83 is a BMP581 even on a board
/// the SR-number rule takes for a BMP390's. The Java also reports the inference
/// (isPressureSensorInferred), for the caller to warn about; this library does not expose it.
#[test]
fn a_sensor_the_firmware_inferred_is_still_the_one_it_names() {
    let (sd, _) = pressure_file(18, SR31_10_0, 0x83);
    assert_eq!(sd.model().pressure_sensor(), Some(PRESSURE_SENSOR_BMP581));

    // Without the byte, the board would have given a BMP390.
    let (sd, _) = pressure_file(18, SR31_10_0, 0xFF);
    assert_eq!(sd.model().pressure_sensor(), Some(PRESSURE_SENSOR_BMP390));
}

// --- ADV_API_00083: the Shimmer3R low-noise accel's range ----------------------------------------

/// 2090 counts: 10 m/s² at ±16 g (209 counts per m/s²), 1.25 at ±2 g.
const RAW_X: i16 = 2090;
const RANGE_16G: u8 = 3;

/// The Java test's Shimmer3R file: LogAndStream v1.01.018, low-noise accel only (byte 3, 0x80;
/// channel IDs 0x00-0x02) at `range` (byte 11, bits 7-6), its calibration block (139) `block`,
/// and five records of X = 2090, Y = Z = 0.
fn ln_accel_file(range: u8, block: [u8; 21]) -> (SdDataFile, Vec<Vec<f64>>) {
    let mut h = header(SHIMMER_3R, (1, 1, 18), 640, SR31_10_0, 0xFF, 0x1000);
    h[3] = 0x80;
    h[11] = (range & 0x03) << 6;
    h[139..160].copy_from_slice(&block);
    channel_table(&mut h, &[0x00, 0x01, 0x02]);
    let fields = [RAW_X.to_le_bytes(), [0, 0], [0, 0]].concat();
    let records: Vec<Vec<u8>> = (0..5).map(|i| record(0x1000 + i * 640, &fields)).collect();

    let (sd, events, samples) = read(&h, &records);

    assert!(errors(&events).is_empty(), "{:?}", errors(&events));
    assert_eq!(sd.model().accel_range, range);
    (sd, samples)
}

/// A block as the firmware writes it: offsets and sensitivities as big-endian i16, then the
/// alignment as nine i8 x 100; here no offset and the LSM6DSV's default alignment.
fn calibration_block(sensitivity: i16) -> [u8; 21] {
    let mut c = [0u8; 21];
    for axis in 0..3 {
        c[6 + 2 * axis..8 + 2 * axis].copy_from_slice(&sensitivity.to_be_bytes());
    }
    for (i, v) in [-100i8, 0, 0, 0, 100, 0, 0, 0, -100]
        .into_iter()
        .enumerate()
    {
        c[12 + i] = v as u8;
    }
    c
}

fn calibrated_x(sd: &SdDataFile, samples: &[Vec<f64>]) -> f64 {
    value(sd, &samples[0], "Accel_LN_X", Format::Calibrated)
}

/// ADV_API_00083 blankCalibrationUsesTheDefaultForTheLoggedRange: a block of zeros, which is what
/// the Java test's header holds, is blank, so the ±16 g file decodes on the ±16 g default, 10 m/s²,
/// not on the ±2 g one, which made such files 8x too small before DEV-1163.
#[test]
fn a_calibration_block_of_zeros_leaves_the_logged_range_on_its_default() {
    let (sd, samples) = ln_accel_file(RANGE_16G, [0; 21]);

    let c = sd
        .model()
        .calibration(SENSOR_LSM6DSV_ACCEL_LN, RANGE_16G)
        .unwrap();
    assert!(c.current_sensitivity.is_none());
    assert!(c.current_offset.is_none());
    assert!(c.current_alignment.is_none());
    assert!((calibrated_x(&sd, &samples).abs() - 10.0).abs() < 1e-9);
}

/// ADV_API_00083 defaultHeaderCalibrationIsReportedAsDefault: a block equal to the range's own
/// defaults (209 counts per m/s², no offset, the default alignment) is read from the header into
/// the ±16 g slot, and its values are the defaults, so a caller comparing the two finds the
/// channel on default calibration (Consensys marks it "*"). It decodes 2090 counts to 10 m/s².
#[test]
fn a_header_block_equal_to_the_defaults_is_read_and_matches_them() {
    let (sd, samples) = ln_accel_file(RANGE_16G, calibration_block(209));

    let c = sd
        .model()
        .calibration(SENSOR_LSM6DSV_ACCEL_LN, RANGE_16G)
        .unwrap();
    assert_eq!(c.source, SD_HEADER);
    assert_eq!(c.current_sensitivity, Some(c.default_sensitivity));
    assert_eq!(c.current_offset, Some(c.default_offset));
    assert_eq!(c.current_alignment, Some(c.default_alignment));
    assert!((calibrated_x(&sd, &samples).abs() - 10.0).abs() < 1e-9);
}
