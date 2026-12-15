//! The calibration dump (GET_CALIB_DUMP, 0x9A), what it is matched to, and the inertial channels
//! calibrated with it while streaming: each record is applied to the sensor ID and range it
//! names, if the device has that sensor at that range; blank, foreign and truncated records leave
//! the defaults in force; and a sample is calibrated with the calibration of the range in use.
//!
//! Checked against the Java driver: ShimmerDevice.calibByteDumpParse and
//! calibByteDumpParsePerSensor, the sensor IDs of Configuration.Shimmer3.SENSOR_ID (the firmware's
//! shimmer_calibration.h), and ShimmerObject.buildMsg's inertial channels. Values are
//! hand-computed from the sensors' default sensitivities and alignments.

use shimmer_host_core::common::kinematic::{KinematicCalibration, RADIO_DUMP, UNKNOWN};
use shimmer_host_core::logandstream::model::{
    DeviceModel, Format, Sample, SENSOR_ANALOG_ACCEL, SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LIS2MDL_MAG,
    SENSOR_LSM303_ACCEL, SENSOR_LSM303_MAG, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO,
    SENSOR_MPU9X50_GYRO,
};

/// The BMP390's pressure coefficients, as a dump may carry them: not an inertial sensor.
const SENSOR_BMP390_PRESSURE: u16 = 43;
/// The Shimmer3R's high-g accel and second mag, which this library does not calibrate.
const SENSOR_ADXL371_ACCEL: u16 = 40;
const SENSOR_LIS3MDL_MAG: u16 = 41;

const GYRO: [&str; 3] = ["Gyro_X", "Gyro_Y", "Gyro_Z"];

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

fn close3(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| close(a[i], b[i]))
}

/// A 21-byte calibration record: offsets and sensitivities as big-endian i16, then the alignment
/// in hundredths.
fn record(offset: [i16; 3], sensitivity: [i16; 3], alignment: [[i8; 3]; 3]) -> Vec<u8> {
    let mut r = Vec::new();
    for v in offset.iter().chain(&sensitivity) {
        r.extend(v.to_be_bytes());
    }
    r.extend(
        alignment
            .iter()
            .flatten()
            .map(|&v| (v as i16 * 100) as i8 as u8),
    );
    r
}

/// A dump as the device sends it: its length, the version it was written by, then each record as
/// [sensor ID (2 bytes LE), range, length, calibration time (8 bytes), calibration bytes].
fn dump(hardware: u8, records: &[(u16, u8, Vec<u8>)]) -> Vec<u8> {
    let mut d = vec![0, 0, hardware, 0, 3, 0, 1, 0, 1, 16];
    for (sensor, range, bytes) in records {
        d.extend(sensor.to_le_bytes());
        d.extend([*range, bytes.len() as u8]);
        d.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        d.extend(bytes);
    }
    let length = (d.len() - 2) as u16;
    d[..2].copy_from_slice(&length.to_le_bytes());
    d
}

const LSM6DSV: [[i8; 3]; 3] = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]];
const IDENTITY: [[i8; 3]; 3] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

/// A Shimmer3R on LogAndStream v1.01.016 with a GSR+ board, its configuration bytes blank.
fn shimmer3r() -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    m.apply_config_bytes(&[0; 384]);
    m
}

/// A Shimmer3 on LogAndStream v1.01.003 with the given board, its configuration bytes blank.
fn shimmer3(board: [u8; 3]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(3);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 3]);
    m.apply_expansion_board(&board);
    m.apply_config_bytes(&[0; 384]);
    m
}

/// A Shimmer3R's inquiry reply at 51.2 Hz streaming the gyro: the gyro range is bits 16-17 of
/// the settings (with bit 34 its third bit).
fn shimmer3r_gyro_inquiry(gyro_range: u8) -> Vec<u8> {
    let mut settings = [0u8; 7];
    settings[2] = gyro_range & 0x03;
    settings[4] = (gyro_range >> 2) << 2;
    [&[0x80, 0x02][..], &settings, &[3, 1, 0x0A, 0x0B, 0x0C]].concat()
}

fn calibrated(m: &DeviceModel, s: &Sample, names: [&str; 3]) -> [f64; 3] {
    names.map(|n| s.values[m.channel_index(n, Format::Calibrated).unwrap()])
}

fn raw(m: &DeviceModel, s: &Sample, names: [&str; 3]) -> [f64; 3] {
    names.map(|n| s.values[m.channel_index(n, Format::Raw).unwrap()])
}

/// A packet at `ticks` carrying three little-endian i16, as a Shimmer3R sends its gyro.
fn le_packet(ticks: u32, values: [i16; 3]) -> Vec<u8> {
    let mut p = ticks.to_le_bytes()[..3].to_vec();
    for v in values {
        p.extend(v.to_le_bytes());
    }
    p
}

// --- Sensor IDs -------------------------------------------------------------------------------

#[test]
fn the_calibration_sensor_ids_are_the_firmwares() {
    assert_eq!(
        [
            SENSOR_ANALOG_ACCEL,
            SENSOR_MPU9X50_GYRO,
            SENSOR_LSM303_ACCEL,
            SENSOR_LSM303_MAG,
            SENSOR_LSM6DSV_ACCEL_LN,
            SENSOR_LSM6DSV_GYRO,
            SENSOR_LIS2DW12_ACCEL_WR,
            SENSOR_LIS2MDL_MAG,
        ],
        [2, 30, 31, 32, 37, 38, 39, 42]
    );
}

/// The LSM6DSV's accel at its four ranges and gyro at its six, the LIS2DW12 at four, and the
/// LIS2MDL at its one; the high-g accel and second mag are not calibrated here.
#[test]
fn a_shimmer3r_has_a_calibration_for_each_inertial_sensor_at_each_of_its_ranges() {
    let m = shimmer3r();
    for (sensor, ranges) in [
        (SENSOR_LSM6DSV_ACCEL_LN, 4),
        (SENSOR_LSM6DSV_GYRO, 6),
        (SENSOR_LIS2DW12_ACCEL_WR, 4),
        (SENSOR_LIS2MDL_MAG, 1),
    ] {
        for range in 0..ranges {
            assert!(
                m.calibration(sensor, range).is_some(),
                "{} {}",
                sensor,
                range
            );
        }
        assert!(
            m.calibration(sensor, ranges).is_none(),
            "{} {}",
            sensor,
            ranges
        );
    }
    for sensor in [SENSOR_ADXL371_ACCEL, SENSOR_LIS3MDL_MAG] {
        assert!(m.calibration(sensor, 0).is_none(), "{}", sensor);
    }
}

/// Each family has its own IDs: a Shimmer3R's gyro is 38 and a Shimmer3's 30, neither has the
/// other's, and the pressure coefficients' ID is no inertial sensor's.
#[test]
fn each_family_answers_only_to_its_own_sensor_ids() {
    let r3 = shimmer3r();
    let s3 = shimmer3([31, 4, 0]);
    assert!(r3.calibration(SENSOR_LSM6DSV_GYRO, 0).is_some());
    assert!(s3.calibration(SENSOR_MPU9X50_GYRO, 0).is_some());
    assert!(s3.calibration(SENSOR_LSM6DSV_GYRO, 0).is_none());
    assert!(r3.calibration(SENSOR_MPU9X50_GYRO, 0).is_none());
    for m in [&r3, &s3] {
        assert!(m.calibration(SENSOR_BMP390_PRESSURE, 0).is_none());
    }
}

// --- The dump ---------------------------------------------------------------------------------

/// Each record lands on its own sensor and range, including two ranges of one sensor; a record
/// for the second mag, which the library does not calibrate, changes nothing else.
#[test]
fn each_record_is_applied_to_the_sensor_and_range_it_names() {
    let mut m = shimmer3r();
    m.apply_calibration_dump(&dump(
        10,
        &[
            (
                SENSOR_LSM6DSV_ACCEL_LN,
                0,
                record([12, -30, 4], [1672; 3], LSM6DSV),
            ),
            (
                SENSOR_LSM6DSV_GYRO,
                2,
                record([1, 2, 3], [5700; 3], LSM6DSV),
            ),
            (
                SENSOR_LSM6DSV_GYRO,
                0,
                record([4, 5, 6], [22900; 3], LSM6DSV),
            ),
            (
                SENSOR_LIS3MDL_MAG,
                1,
                record([7, 8, 9], [3421; 3], IDENTITY),
            ),
        ],
    ));
    let offset = |sensor, range| m.calibration(sensor, range).unwrap().current_offset;
    assert_eq!(offset(SENSOR_LSM6DSV_ACCEL_LN, 0), Some([12.0, -30.0, 4.0]));
    assert_eq!(offset(SENSOR_LSM6DSV_GYRO, 2), Some([1.0, 2.0, 3.0]));
    assert_eq!(offset(SENSOR_LSM6DSV_GYRO, 0), Some([4.0, 5.0, 6.0]));
    assert_eq!(offset(SENSOR_LSM6DSV_GYRO, 1), None);
    assert_eq!(offset(SENSOR_LIS2MDL_MAG, 0), None);
    assert_eq!(offset(SENSOR_LIS2DW12_ACCEL_WR, 0), None);
}

#[test]
fn a_blank_record_in_a_dump_leaves_that_sensors_defaults_in_force() {
    let mut m = shimmer3r();
    m.apply_calibration_dump(&dump(
        10,
        &[
            (SENSOR_LSM6DSV_GYRO, 0, vec![0xFF; 21]),
            (SENSOR_LIS2DW12_ACCEL_WR, 0, vec![0x00; 21]),
            (
                SENSOR_LSM6DSV_ACCEL_LN,
                0,
                record([1, 1, 1], [1672; 3], LSM6DSV),
            ),
        ],
    ));
    for sensor in [SENSOR_LSM6DSV_GYRO, SENSOR_LIS2DW12_ACCEL_WR] {
        let c = m.calibration(sensor, 0).unwrap();
        assert_eq!((c.source, c.current_offset), (UNKNOWN, None), "{}", sensor);
    }
    let accel = m.calibration(SENSOR_LSM6DSV_ACCEL_LN, 0).unwrap();
    assert_eq!(
        (accel.source, accel.current_offset),
        (RADIO_DUMP, Some([1.0; 3]))
    );
}

/// A real dump also holds the pressure sensor's 22-byte coefficient block: it is stepped over by
/// its own length, and the record after it is still read.
#[test]
fn a_record_for_no_inertial_sensor_is_stepped_over() {
    let mut m = shimmer3r();
    let pressure: Vec<u8> = (0..22).map(|i| 0x40 + i).collect();
    m.apply_calibration_dump(&dump(
        10,
        &[
            (SENSOR_BMP390_PRESSURE, 0, pressure),
            (SENSOR_LIS2MDL_MAG, 0, record([2, 2, 2], [667; 3], LSM6DSV)),
        ],
    ));
    let mag = m.calibration(SENSOR_LIS2MDL_MAG, 0).unwrap();
    assert_eq!(mag.current_offset, Some([2.0; 3]));
    for (sensor, ranges) in [
        (SENSOR_LSM6DSV_ACCEL_LN, 4),
        (SENSOR_LSM6DSV_GYRO, 6),
        (SENSOR_LIS2DW12_ACCEL_WR, 4),
    ] {
        for range in 0..ranges {
            assert_eq!(m.calibration(sensor, range).unwrap().source, UNKNOWN);
        }
    }
}

/// A Shimmer3's dump names a Shimmer3's sensors: the same bytes given to a Shimmer3R change none
/// of its calibrations.
#[test]
fn a_shimmer3_dump_is_read_against_the_shimmer3_sensor_ids() {
    let flip_xz = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]];
    let bytes = dump(
        3,
        &[
            (
                SENSOR_ANALOG_ACCEL,
                0,
                record([2051, 2043, 2049], [83; 3], flip_xz),
            ),
            (
                SENSOR_LSM303_MAG,
                1,
                record([1, 2, 3], [1100, 1100, 980], flip_xz),
            ),
        ],
    );
    let mut s3 = shimmer3([31, 4, 0]);
    s3.apply_calibration_dump(&bytes);
    let accel = s3.calibration(SENSOR_ANALOG_ACCEL, 0).unwrap();
    assert_eq!(accel.current_offset, Some([2051.0, 2043.0, 2049.0]));
    let mag = s3.calibration(SENSOR_LSM303_MAG, 1).unwrap();
    assert_eq!(mag.current_offset, Some([1.0, 2.0, 3.0]));

    let mut r3 = shimmer3r();
    r3.apply_calibration_dump(&bytes);
    for (sensor, ranges) in [
        (SENSOR_LSM6DSV_ACCEL_LN, 4),
        (SENSOR_LSM6DSV_GYRO, 6),
        (SENSOR_LIS2DW12_ACCEL_WR, 4),
        (SENSOR_LIS2MDL_MAG, 1),
    ] {
        for range in 0..ranges {
            assert_eq!(r3.calibration(sensor, range).unwrap().source, UNKNOWN);
        }
    }
}

/// An all-zero dump is a device that has none (calibByteDumpParse returns at once).
#[test]
fn an_all_zero_dump_changes_nothing() {
    let mut m = shimmer3r();
    m.apply_calibration_dump(&[0; 64]);
    for range in 0..6 {
        let c = m.calibration(SENSOR_LSM6DSV_GYRO, range).unwrap();
        assert_eq!((c.source, c.current_offset), (UNKNOWN, None));
    }
}

/// The record's header is there but its calibration bytes are cut short: it is not applied
/// (calibByteDumpParse stops at a record longer than what is left).
#[test]
fn a_record_cut_short_at_the_end_of_the_dump_is_not_applied() {
    let mut m = shimmer3r();
    let full = dump(
        10,
        &[(
            SENSOR_LSM6DSV_GYRO,
            0,
            record([9, 9, 9], [22900; 3], LSM6DSV),
        )],
    );
    m.apply_calibration_dump(&full[..full.len() - 5]);
    let c = m.calibration(SENSOR_LSM6DSV_GYRO, 0).unwrap();
    assert_eq!((c.source, c.current_offset), (UNKNOWN, None));

    m.apply_calibration_dump(&full);
    let c = m.calibration(SENSOR_LSM6DSV_GYRO, 0).unwrap();
    assert_eq!(c.current_offset, Some([9.0; 3]), "the whole record is");
}

// --- Provenance and the range in use ------------------------------------------------------------

#[test]
fn every_calibration_is_its_default_until_one_is_read() {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_expansion_board(&[48, 8, 1]);
    let c: &KinematicCalibration = m.calibration(SENSOR_LSM6DSV_GYRO, 0).unwrap();
    assert_eq!(c.source, UNKNOWN);
    assert_eq!(
        (c.current_offset, c.current_sensitivity, c.current_alignment),
        (None, None, None)
    );
    assert!(
        close(c.apply([229.0, 0.0, 0.0])[0], -1.0),
        "the defaults apply"
    );
}

/// A dump read while the gyro is at range 0 holds a record for range 2: the samples keep range
/// 0's defaults, and once the gyro is at range 2 they use the record, with nothing read again.
#[test]
fn a_dump_record_for_another_range_takes_effect_when_the_device_moves_to_it() {
    let mut m = shimmer3r();
    m.apply_calibration_dump(&dump(
        10,
        &[(
            SENSOR_LSM6DSV_GYRO,
            2,
            record([7, 8, 9], [5700; 3], LSM6DSV),
        )],
    ));
    m.apply_inquiry(&shimmer3r_gyro_inquiry(0));
    m.prepare_for_streaming();
    let s = m.decode(&le_packet(640, [235, 236, 237]), 0);
    assert!(close3(
        calibrated(&m, &s, GYRO),
        [-235.0 / 229.0, 236.0 / 229.0, -237.0 / 229.0]
    ));

    m.apply_inquiry(&shimmer3r_gyro_inquiry(2));
    m.prepare_for_streaming();
    let s = m.decode(&le_packet(1280, [235, 236, 237]), 0);
    assert!(close3(calibrated(&m, &s, GYRO), [-4.0, 4.0, -4.0]));
}

// --- Streamed inertial channels --------------------------------------------------------------

/// The LSM6DSV gyro at range 0, its defaults: 229 counts per deg/s, X and Z flipped.
#[test]
fn a_shimmer3r_gyro_is_calibrated_with_its_range_0_defaults() {
    let mut m = shimmer3r();
    m.apply_inquiry(&shimmer3r_gyro_inquiry(0));
    m.prepare_for_streaming();
    let s = m.decode(&le_packet(640, [229, 458, 687]), 0);
    assert_eq!(raw(&m, &s, GYRO), [229.0, 458.0, 687.0]);
    assert!(close3(calibrated(&m, &s, GYRO), [-1.0, 2.0, -3.0]));
    let units: Vec<_> = m
        .channels()
        .iter()
        .filter(|c| c.name == "Gyro_X")
        .map(|c| (c.format, c.units))
        .collect();
    assert_eq!(
        units,
        [(Format::Calibrated, "deg/s"), (Format::Raw, "no_units")]
    );
}

/// The device's own record replaces the defaults: a sensitivity of 100 deg/s per count, stored as
/// 10000, and no rotation.
#[test]
fn a_gyro_record_read_from_the_device_replaces_the_defaults() {
    let mut m = shimmer3r();
    m.apply_calibration_dump(&dump(
        10,
        &[(SENSOR_LSM6DSV_GYRO, 0, record([0; 3], [10000; 3], IDENTITY))],
    ));
    m.apply_inquiry(&shimmer3r_gyro_inquiry(0));
    m.prepare_for_streaming();
    let s = m.decode(&le_packet(640, [229, 458, 687]), 0);
    assert!(close3(calibrated(&m, &s, GYRO), [2.29, 4.58, 6.87]));
}

/// A Shimmer3's MPU9x50 gyro, sent big-endian, at range 0: 131 counts per deg/s, X and Y swapped
/// and every axis flipped.
#[test]
fn a_shimmer3_gyro_is_calibrated_with_its_range_0_defaults() {
    let mut m = shimmer3([48, 4, 2]);
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0, 3, 1, 0x0A, 0x0B, 0x0C]);
    m.prepare_for_streaming();
    let mut packet = vec![100, 0, 0];
    for v in [0i16, 131, 262] {
        packet.extend(v.to_be_bytes());
    }
    let s = m.decode(&packet, 0);
    assert_eq!(raw(&m, &s, GYRO), [0.0, 131.0, 262.0]);
    assert!(close3(calibrated(&m, &s, GYRO), [-1.0, 0.0, -2.0]));
}
