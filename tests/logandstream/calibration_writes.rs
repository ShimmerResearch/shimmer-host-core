//! Calibration writes (DEV-1256): the 21-byte record generated from a calibration, the calibration
//! dump regenerated from a device's calibrations, a calibration set into the dump or into the
//! configuration bytes' calibration block, and the real-time clock's encoding.
//!
//! Checked against the Java driver to the last bit: tests/data/java_calibration_writes.txt, from
//! tools/java-reference/CalibWriteReference.java (CalibDetailsKinematic.setCurrentValues,
//! updateCurrentOffsetVector and generateCalParamByteArray, ShimmerDevice.calibByteDumpParse and
//! calibByteDumpGenerate, ShimmerObject.configBytesGenerate, UtilShimmer's clock conversions and
//! ShimmerBluetooth's RWC_RESPONSE). Each device is built as connecting builds the driver's model:
//! its identity and expansion board, its configuration bytes, then a calibration dump crafted for
//! it (dated records, extremes, a negative sensitivity, an all-0xFF record and a foreign sensor).

use crate::common;

use std::collections::HashMap;

use common::{java_double, repo_text};
use shimmer_host_core::common::kinematic::{KinematicCalibration, Matrix};
use shimmer_host_core::common::time::rtc_bytes;
use shimmer_host_core::common::time::{rtc_ms_from_ticks, rtc_ticks_from_ms};
use shimmer_host_core::logandstream::calibration::{CalibrationDump, CalibrationFile};
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::model::{
    DeviceModel, Imu, SENSOR_ADXL371_ACCEL_HIGHG, SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LIS3MDL_MAG_ALT,
    SENSOR_LSM303_MAG, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO, SENSOR_MPU9X50_GYRO,
};

const REFERENCE: &str = "tests/data/java_calibration_writes.txt";
const DEVICE_FILES: [&str; 2] = [
    "tests/data/config_write_devices.txt",
    "tests/data/calib_write_devices.txt",
];
/// The calibration blocks' offsets in the configuration bytes, and where the reference's copy of
/// them (bytes 34-174) starts.
const BLOCKS: [usize; 6] = [34, 55, 76, 97, 133, 154];
const BLOCKS_START: usize = 34;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// A starting configuration: name hardware major minor internal board(3) config.
struct Device {
    hardware: u8,
    firmware: (u16, u8, u8),
    board: [u8; 3],
    config: Vec<u8>,
}

fn devices() -> HashMap<String, Device> {
    let mut devices = HashMap::new();
    for file in DEVICE_FILES {
        for line in repo_text(file).lines() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split_whitespace().collect();
            let n = |i: usize| f[i].parse::<u16>().unwrap();
            let device = Device {
                hardware: n(1) as u8,
                firmware: (n(2), n(3) as u8, n(4) as u8),
                board: [n(5) as u8, n(6) as u8, n(7) as u8],
                config: unhex(f[8]),
            };
            devices.insert(f[0].to_string(), device);
        }
    }
    devices
}

/// The model as connecting builds it: identity, board, configuration bytes, then the dump.
fn model(d: &Device, dump: &[u8]) -> DeviceModel {
    let (major, minor, internal) = d.firmware;
    let [m0, m1] = major.to_le_bytes();
    let mut m = DeviceModel::new();
    m.apply_hardware_version(d.hardware);
    m.apply_firmware_version(&[3, 0, m0, m1, minor, internal]);
    m.apply_expansion_board(&d.board);
    m.apply_config_bytes(&d.config);
    m.apply_calibration_dump(dump);
    m
}

/// A calibration as the reference lists it: offset, sensitivity, alignment by rows.
fn values(v: &[f64]) -> ([f64; 3], [f64; 3], Matrix) {
    (
        [v[0], v[1], v[2]],
        [v[3], v[4], v[5]],
        [
            [v[6], v[7], v[8]],
            [v[9], v[10], v[11]],
            [v[12], v[13], v[14]],
        ],
    )
}

/// One SET line: on a fresh model, a calibration set, and the dump and blocks the driver made.
struct Set {
    device: String,
    sensor: u16,
    range: u8,
    values: Vec<f64>,
    dump: Vec<u8>,
    blocks: Vec<u8>,
}

/// One OFFSET line: the offset replaced, not nudged, and the dump.
struct Offset {
    device: String,
    sensor: u16,
    range: u8,
    offset: [f64; 3],
    dump: Vec<u8>,
}

#[derive(Default)]
struct Reference {
    dump_in: HashMap<String, Vec<u8>>,
    /// The regenerated dump, and the blocks.
    base: HashMap<String, (Vec<u8>, Vec<u8>)>,
    sets: Vec<Set>,
    offsets: Vec<Offset>,
    /// ms, ticks, ms again.
    rtc: Vec<(i64, [u8; 8], i64)>,
    /// ticks, ms.
    rwc: Vec<([u8; 8], i64)>,
}

fn reference() -> Reference {
    let mut r = Reference::default();
    let ticks = |s: &str| -> [u8; 8] { unhex(s).try_into().unwrap() };
    for line in repo_text(REFERENCE).lines() {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split(' ').collect();
        match f[0] {
            "DUMPIN" => {
                r.dump_in.insert(f[1].into(), unhex(f[2]));
            }
            "BASE" => {
                r.base.insert(f[1].into(), (unhex(f[2]), unhex(f[3])));
            }
            "SET" => r.sets.push(Set {
                device: f[1].into(),
                sensor: f[2].parse().unwrap(),
                range: f[3].parse().unwrap(),
                values: f[4..19].iter().map(|v| java_double(v)).collect(),
                dump: unhex(f[19]),
                blocks: unhex(f[20]),
            }),
            "OFFSET" => r.offsets.push(Offset {
                device: f[1].into(),
                sensor: f[2].parse().unwrap(),
                range: f[3].parse().unwrap(),
                offset: [f[4], f[5], f[6]].map(java_double),
                dump: unhex(f[7]),
            }),
            "RTC" => r
                .rtc
                .push((f[1].parse().unwrap(), ticks(f[2]), f[3].parse().unwrap())),
            "RWC" => r.rwc.push((ticks(f[1]), f[2].parse().unwrap())),
            other => panic!("unexpected line {}", other),
        }
    }
    r
}

/// A dump's record: (sensor ID, range), then (time, calibration bytes).
type Record = ((u16, u8), ([u8; 8], Vec<u8>));

/// The records of a dump, in its order.
fn records(dump: &[u8]) -> Vec<Record> {
    let mut out = Vec::new();
    let mut i = 10;
    while i + 12 <= dump.len() {
        let end = i + 12 + dump[i + 3] as usize;
        let key = (u16::from_le_bytes([dump[i], dump[i + 1]]), dump[i + 2]);
        let time = dump[i + 4..i + 12].try_into().unwrap();
        out.push((key, (time, dump[i + 12..end].to_vec())));
        i = end;
    }
    out
}

/// A dump split into the one the Java driver writes, which holds only the device's own sensors and
/// ranges, and the records it holds besides.
fn as_the_driver_writes_it(dump: &[u8], m: &DeviceModel) -> (Vec<u8>, Vec<Record>) {
    let (own, besides): (Vec<Record>, Vec<Record>) = records(dump)
        .into_iter()
        .partition(|((sensor, range), _)| m.calibration(*sensor, *range).is_some());
    let mut out = dump[..10].to_vec();
    for ((sensor, range), (time, bytes)) in own {
        out.extend(sensor.to_le_bytes());
        out.extend([range, bytes.len() as u8]);
        out.extend(time);
        out.extend(bytes);
    }
    let length = (out.len() - 2) as u16;
    out[..2].copy_from_slice(&length.to_le_bytes());
    (out, besides)
}

/// The records of a dump the device sent that the driver drops: for a sensor or range the device
/// has no calibration for.
fn dropped_by_the_driver(sent: &[u8], m: &DeviceModel) -> Vec<Record> {
    let mut dropped: Vec<Record> = records(sent)
        .into_iter()
        .filter(|((sensor, range), _)| m.calibration(*sensor, *range).is_none())
        .collect();
    dropped.sort_by_key(|(key, _)| *key);
    dropped
}

// --- The dump -----------------------------------------------------------------------------------

/// Byte for byte the driver's, but for the records the driver drops, which are kept as the device
/// sent them (DEV-1852).
#[test]
fn a_device_s_calibrations_regenerate_into_the_dump_the_java_driver_writes() {
    let devices = devices();
    let r = reference();
    assert_eq!(r.base.len(), 9);
    let mut kept = 0;
    for (name, (java, _)) in &r.base {
        let m = model(&devices[name], &r.dump_in[name]);
        let (ours, besides) = as_the_driver_writes_it(&CalibrationDump::of(&m).bytes(), &m);
        assert_eq!(hex(&ours), hex(java), "{}", name);
        assert_eq!(besides, dropped_by_the_driver(&r.dump_in[name], &m), "{}", name);
        kept += besides.len();
    }
    assert!(kept > 0, "no device's dump holds a record the driver drops");
}

/// The reference's dumps hold what the driver's do: one record per sensor and range, by sensor ID
/// then range; the high-g accel and second mag only on the board that carries them; nothing for
/// a sensor the device does not have; and the crafted dump's times, where they survive the
/// driver's milliseconds, with a time-less record undated.
#[test]
fn the_regenerated_dump_holds_every_calibration_in_order_and_only_the_device_s() {
    let r = reference();
    let keys = |name: &str| -> Vec<(u16, u8)> {
        records(&r.base[name].0)
            .into_iter()
            .map(|(k, _)| k)
            .collect()
    };
    for name in r.base.keys() {
        let k = keys(name);
        let mut sorted = k.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(k, sorted, "{}", name);
        assert!(!k.iter().any(|&(s, _)| s == 99), "{}", name);
    }
    let alt = |name: &str| {
        keys(name)
            .iter()
            .any(|&(s, _)| s == SENSOR_ADXL371_ACCEL_HIGHG)
    };
    assert!(alt("shimmer3r_altparts"));
    assert!(!alt("shimmer3r_2f31"));
    let lis3mdl = keys("shimmer3r_altparts")
        .iter()
        .filter(|&&(s, _)| s == SENSOR_LIS3MDL_MAG_ALT)
        .count();
    assert_eq!(lis3mdl, 4);
    // The first record of the crafted dump is dated 1790960000000 ms exactly, which survives; the
    // fourth was undated, and stays so.
    let base = records(&r.base["shimmer3r_2f31"].0);
    assert_eq!(rtc_ms_from_ticks(base[0].1 .0), 1790960000000);
    assert_eq!(base[3].1 .0, [0; 8]);
}

/// A dump the device sent comes back as the Java driver regenerates it: byte for byte where its
/// records are the device's own and their times whole milliseconds; otherwise, as in the Java, a
/// time between milliseconds comes back up to 32 ticks earlier. A record for a sensor the device
/// does not have, which the Java drops, comes back as it was, its time too.
#[test]
fn a_dump_read_from_the_device_comes_back_as_the_java_driver_regenerates_it() {
    let devices = devices();
    let r = reference();
    let d = &devices["shimmer3r_2f31"];
    let first = CalibrationDump::of(&model(d, &[])).bytes();
    // Read back and regenerated: unchanged, the defaults and InfoMem's undated.
    assert_eq!(CalibrationDump::of(&model(d, &first)).bytes(), first);

    // The crafted dump, from the reference: its records at 1790960000000 + k * 1000003 ticks.
    let dumped = &r.dump_in["shimmer3r_2f31"];
    let again = &r.base["shimmer3r_2f31"].0;
    let sent: HashMap<(u16, u8), [u8; 8]> = records(dumped)
        .into_iter()
        .filter(|(_, (_, record))| record.iter().any(|&b| b != 0xFF))
        .map(|(k, (t, _))| (k, t))
        .collect();
    let mut moved = 0;
    for (key, (time, _)) in records(again) {
        if let Some(sent) = sent.get(&key) {
            let (a, b) = (i64::from_le_bytes(*sent), i64::from_le_bytes(time));
            if a != b && b != 0 {
                assert!((0..=32).contains(&(a - b)), "{:?}: {} -> {}", key, a, b);
                moved += 1;
            }
        }
    }
    assert!(moved > 0, "some times move");
    assert!(records(dumped).iter().any(|((s, _), _)| *s == 99));
    assert!(!records(again).iter().any(|((s, _), _)| *s == 99));
    let of_99 = |dump: &[u8]| -> Vec<Record> {
        records(dump).into_iter().filter(|((s, _), _)| *s == 99).collect()
    };
    let m = model(d, dumped);
    assert_eq!(of_99(&CalibrationDump::of(&m).bytes()), of_99(dumped));

    // A dump read again replaces what was kept from the one before.
    let mut m = m;
    m.apply_calibration_dump(&first);
    assert!(of_99(&CalibrationDump::of(&m).bytes()).is_empty());
}

#[test]
fn a_calibration_set_in_the_dump_gives_the_dump_the_java_driver_writes() {
    let devices = devices();
    let r = reference();
    assert_eq!(r.sets.len(), 132);
    for s in &r.sets {
        let m = model(&devices[&s.device], &r.dump_in[&s.device]);
        let mut dump = CalibrationDump::of(&m);
        let (o, k, a) = values(&s.values);
        dump.set(s.sensor, s.range, o, k, a).unwrap();
        let (ours, besides) = as_the_driver_writes_it(&dump.bytes(), &m);
        assert_eq!(besides, dropped_by_the_driver(&r.dump_in[&s.device], &m), "{}", s.device);
        assert_eq!(
            hex(&ours),
            hex(&s.dump),
            "{} {} {} {:?}",
            s.device,
            s.sensor,
            s.range,
            s.values
        );
    }
}

/// Java sets the calibration of the range in use into that sensor's block, and only that range's:
/// set for another range, every block is as it was. The library edits the one block and keeps
/// every other byte the device's.
///
/// Except a Shimmer3 LSM303DLHC's mag at a range other than 1. Java takes range 1's calibration
/// into its block whatever range is set, and the firmware then files it as the range set's. The
/// library takes the range set's, as the firmware files it
/// (`an_older_shimmer3_s_mag_block_holds_the_calibration_of_the_mag_range_set`).
#[test]
fn a_calibration_set_in_the_configuration_changes_its_block_as_the_java_driver_writes_it() {
    let devices = devices();
    let r = reference();
    let (mut set, mut refused, mut departed) = (0, 0, 0);
    for s in &r.sets {
        let d = &devices[&s.device];
        let what = format!("{} {} {}", s.device, s.sensor, s.range);
        let mut config = Configuration::for_device(d.hardware, d.firmware, d.board, &d.config)
            .expect("a supported device");
        let (o, k, a) = values(&s.values);
        let java_base = &r.base[&s.device].1;
        let mag_range = d.config[8] >> 5;
        let dlhc_mag = config.device().imu == Imu::Shimmer3 && s.sensor == SENSOR_LSM303_MAG;
        if dlhc_mag && mag_range != 1 && (s.range == 1 || s.range == mag_range) {
            departed += 1;
            let ours = config.set_calibration(s.sensor, s.range, o, k, a);
            let at = 76 - BLOCKS_START;
            let java_block = &s.blocks[at..at + 21];
            if s.range == 1 {
                // Java's: range 1's into the block. The library's: refused.
                assert_ne!(java_block, &java_base[at..at + 21], "{}", what);
                assert!(ours.is_err(), "{}", what);
                assert_eq!(config.bytes(), &d.config[..], "{}", what);
            } else {
                // Java's: refused. The library's: the range set's into the block.
                assert_eq!(java_block, &java_base[at..at + 21], "{}", what);
                ours.unwrap();
                set += 1;
                // The Java's record for the range, as it puts it in the dump.
                let dump = CalibrationFile::parse(&s.dump);
                let key = (s.sensor, s.range);
                let java = dump.records.iter().find(|r| (r.sensor_id, r.range) == key);
                let java = &java.expect("the Java's record").bytes;
                assert_eq!(hex(&config.bytes()[76..97]), hex(java), "{}", what);
                for i in (0..d.config.len()).filter(|i| !(76..97).contains(i)) {
                    assert_eq!(config.bytes()[i], d.config[i], "{}: byte {}", what, i);
                }
            }
            continue;
        }
        match config.set_calibration(s.sensor, s.range, o, k, a) {
            Ok(()) => {
                set += 1;
                let ours = config.bytes();
                let changed: Vec<usize> = BLOCKS
                    .into_iter()
                    .filter(|&b| ours[b..b + 21] != d.config[b..b + 21])
                    .collect();
                assert_eq!(changed.len(), 1, "{}", what);
                let b = changed[0];
                let java = &s.blocks[b - BLOCKS_START..b - BLOCKS_START + 21];
                assert_eq!(hex(&ours[b..b + 21]), hex(java), "{}", what);
                assert_ne!(java, &java_base[b - BLOCKS_START..b - BLOCKS_START + 21]);
                for i in (0..ours.len()).filter(|i| !(b..b + 21).contains(i)) {
                    assert_eq!(ours[i], d.config[i], "{}: byte {}", what, i);
                }
            }
            Err(why) => {
                refused += 1;
                assert_eq!(hex(&s.blocks), hex(java_base), "{}: {}", what, why);
                assert_eq!(config.bytes(), &d.config[..], "{}", what);
            }
        }
    }
    // Each device's four inertial blocks, and the board with the high-g accel and second mag
    // their two.
    assert_eq!(set, 9 * 4 + 2 * 2, "set {} refused {}", set, refused);
    assert!(departed >= 2, "no LSM303DLHC mag at a range other than 1");
}

#[test]
fn an_offset_set_without_rounding_goes_into_the_record_as_the_java_driver_truncates_it() {
    let devices = devices();
    let r = reference();
    assert!(r.offsets.len() > 60);
    let mut truncated = 0;
    for o in &r.offsets {
        let m = model(&devices[&o.device], &r.dump_in[&o.device]);
        let mut c = m.calibration(o.sensor, o.range).unwrap().clone();
        c.update_offset(o.offset);
        let java: HashMap<(u16, u8), Vec<u8>> = records(&o.dump)
            .into_iter()
            .map(|(k, (_, rec))| (k, rec))
            .collect();
        let what = format!("{} {} {}", o.device, o.sensor, o.range);
        assert_eq!(
            hex(&c.record()),
            hex(&java[&(o.sensor, o.range)]),
            "{}",
            what
        );
        if c.current_sensitivity.is_some() {
            truncated += 1;
        }
    }
    assert!(truncated > 20);
}

// --- One record ---------------------------------------------------------------------------------

const LSM6DSV: [[i8; 3]; 3] = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]];

/// A low-noise accel's calibration (sensitivity in counts per m/s^2, no scale) and a gyro's
/// (counts per deg/s, stored x100).
fn accel() -> KinematicCalibration {
    KinematicCalibration::new([0.0; 3], [1672.0; 3], LSM6DSV, 1.0)
}

fn gyro() -> KinematicCalibration {
    KinematicCalibration::new([0.0; 3], [229.0; 3], LSM6DSV, 100.0)
}

fn current(c: &KinematicCalibration) -> ([f64; 3], [f64; 3], Matrix) {
    let s = c.current_sensitivity.unwrap();
    (
        c.current_offset.unwrap(),
        [s[0][0], s[1][1], s[2][2]],
        c.current_alignment.unwrap(),
    )
}

#[test]
fn a_record_generated_from_an_accel_calibration_reads_back_as_the_same_calibration() {
    let alignment = [[0.0, -1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]];
    let mut c = accel();
    c.set_current([2047.0, -5.0, 100.0], [83.0, 84.0, 85.0], alignment)
        .unwrap();
    let record = c.record();
    assert_eq!(
        record,
        [
            0x07, 0xFF, 0xFF, 0xFB, 0x00, 0x64, 0x00, 0x53, 0x00, 0x54, 0x00, 0x55, 0, 0x9C, 0,
            0x9C, 0, 0, 0, 0, 0x9C
        ]
    );
    let mut back = accel();
    back.parse(&record, shimmer_host_core::common::kinematic::RADIO_DUMP);
    assert_eq!(
        current(&back),
        ([2047.0, -5.0, 100.0], [83.0, 84.0, 85.0], alignment)
    );
}

/// The record keeps whole counts: an offset set as the driver sets one (setCurrentValues) is
/// rounded half up first, but one the gyro's on-the-fly calibration set, which is not rounded,
/// loses its fraction toward zero (generateCalParamByteArray's (int) cast).
#[test]
fn a_fractional_offset_is_truncated_toward_zero_unless_it_was_rounded_when_set() {
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let offset_of =
        |record: [u8; 21]| [0, 2, 4].map(|i| i16::from_be_bytes([record[i], record[i + 1]]));
    let mut c = accel();
    c.set_current([2.9, -2.9, 100.4], [1.0; 3], identity)
        .unwrap();
    assert_eq!(offset_of(c.record()), [3, -3, 100]);
    c.update_offset([2.9, -2.9, 100.4]);
    assert_eq!(offset_of(c.record()), [2, -2, 100]);
}

#[test]
fn a_gyro_s_sensitivity_goes_into_the_record_in_hundredths_and_reads_back_exactly() {
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut c = gyro();
    c.set_current([0.0; 3], [131.0, 65.5, 32.8], identity)
        .unwrap();
    let record = c.record();
    let sensitivity = [6, 8, 10].map(|i| i16::from_be_bytes([record[i], record[i + 1]]));
    assert_eq!(sensitivity, [13100, 6550, 3280]);
    let mut back = gyro();
    back.parse(&record, shimmer_host_core::common::kinematic::RADIO_DUMP);
    assert_eq!(current(&back).1, [131.0, 65.5, 32.8]);
}

#[test]
fn a_calibration_that_is_not_a_number_is_refused_and_changes_nothing() {
    let mut c = gyro();
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    assert!(c
        .set_current([0.0, f64::NAN, 0.0], [131.0; 3], identity)
        .is_err());
    assert!(c.current_offset.is_none());
    assert_eq!(c.record(), gyro().record());
}

/// Before anything is read, the record is the defaults'; and a dump record that holds nothing
/// leaves the calibration and its time as they were.
#[test]
fn the_record_is_the_defaults_until_a_whole_calibration_is_set() {
    let mut c = gyro();
    let defaults = c.record();
    assert_eq!(&defaults[6..8], &22900i16.to_be_bytes());
    c.update_offset([1.0, 2.0, 3.0]);
    assert_eq!(c.record(), defaults, "an offset alone is not a calibration");
    c.parse_dump_record(rtc_ticks_from_ms(1790960000000), &[0xFF; 21], 4);
    assert_eq!(c.calib_time_ms, 0);
    assert_eq!(c.record(), defaults);
}

// --- Configuration blocks -----------------------------------------------------------------------

/// The configuration holds each sensor's calibration at the range in use only; a sensor or range
/// the device does not have is refused too, the bytes unchanged.
#[test]
fn the_configuration_takes_the_calibration_of_the_range_in_use_only() {
    let devices = devices();
    let d = &devices["shimmer3r_ranges"];
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut config = Configuration::for_device(d.hardware, d.firmware, d.board, &d.config).unwrap();
    // Low-noise accel at range 2, gyro at range 5, wide-range accel at range 3.
    for (sensor, in_use, other) in [
        (SENSOR_LSM6DSV_ACCEL_LN, 2, 0),
        (SENSOR_LSM6DSV_GYRO, 5, 1),
        (SENSOR_LIS2DW12_ACCEL_WR, 3, 0),
    ] {
        let why = config
            .set_calibration(sensor, other, [1.0; 3], [100.0; 3], identity)
            .unwrap_err();
        assert!(why.contains("calibration dump"), "{}", why);
        config
            .set_calibration(sensor, in_use, [1.0; 3], [100.0; 3], identity)
            .unwrap();
    }
    for (sensor, range) in [(SENSOR_MPU9X50_GYRO, 0), (SENSOR_LSM6DSV_GYRO, 6), (99, 0)] {
        let before = config.bytes().to_vec();
        assert!(config
            .set_calibration(sensor, range, [1.0; 3], [100.0; 3], identity)
            .is_err());
        assert_eq!(config.bytes(), &before[..]);
    }
}

/// An older Shimmer3's mag (LSM303DLHC) block holds the calibration of the mag range set, where
/// the firmware files it (ShimCalib_configBytesToCalibDump, `configBytes->magRange`).
///
/// Not the driver's: it writes its first range's calibration there whatever range is set
/// (SensorLSM303DLHC.setLSM303MagRange updates the wide-range accel's calibration in use, not the
/// mag's), which the firmware then files and uses as the range set's.
#[test]
fn an_older_shimmer3_s_mag_block_holds_the_calibration_of_the_mag_range_set() {
    let devices = devices();
    let d = &devices["shimmer3_older_ranges"];
    assert_eq!(d.config[8] >> 5, 3, "the mag at range 3");
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut config = Configuration::for_device(d.hardware, d.firmware, d.board, &d.config).unwrap();
    // What the driver takes into the block.
    let java = 1;
    assert!(config
        .set_calibration(SENSOR_LSM303_MAG, java, [0.0; 3], [500.0; 3], identity)
        .is_err());
    config
        .set_calibration(SENSOR_LSM303_MAG, 3, [0.0; 3], [500.0; 3], identity)
        .unwrap();
    assert_eq!(
        &config.bytes()[82..88],
        &[0x01, 0xF4, 0x01, 0xF4, 0x01, 0xF4]
    );
}

// --- The real-time clock ------------------------------------------------------------------------

#[test]
fn the_real_time_clock_converts_as_the_java_driver_converts_it() {
    let r = reference();
    assert_eq!((r.rtc.len(), r.rwc.len()), (14, 11));
    for &(ms, ticks, back) in &r.rtc {
        assert_eq!(rtc_ticks_from_ms(ms), ticks, "{}", ms);
        assert_eq!(rtc_ms_from_ticks(ticks), back, "{}", ms);
        if ms >= 0 {
            assert_eq!(rtc_bytes(ms as u64), ticks, "{}", ms);
        }
    }
    for &(ticks, ms) in &r.rwc {
        assert_eq!(rtc_ms_from_ticks(ticks), ms, "{:?}", ticks);
    }
}

fn hex(bytes: &[u8]) -> String {
    common::hex(bytes)
}
