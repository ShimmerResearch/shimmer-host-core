//! Calibrations apart from a device (C ABI 46): a calibration dump read from bytes and built record
//! by record, a calibration's 21-byte record read and written, and each sensor's defaults by IMU,
//! sensor ID and range.
//!
//! Checked against the Java driver: ShimmerDevice.calibByteDumpParse and calibByteDumpGenerate,
//! CalibDetailsKinematic.parseCalParamByteArray and generateCalParamByteArray (its (int) cast
//! truncating an offset, Math.round rounding a sensitivity), and the sensor classes' default
//! calibrations (SensorLSM303DLHC, SensorLSM303AH, SensorLSM6DSV, SensorLIS2DW12, SensorLIS2MDL,
//! SensorADXL371, SensorLIS3MDL, SensorKionixKXRB52042, SensorMPU9X50). Hand-computed values.

use shimmer_host_core::logandstream::calibration::{
    calibration_record, calibration_sensitivity_scale, calibration_unit, default_calibration,
    default_calibration_range, default_calibration_ranges, parse_calibration_record,
    CalibrationFile, CalibrationFileRecord,
};
use shimmer_host_core::logandstream::model::{
    Imu, SENSOR_ADXL371_ACCEL_HIGHG, SENSOR_ANALOG_ACCEL, SENSOR_LIS2DW12_ACCEL_WR,
    SENSOR_LIS3MDL_MAG_ALT, SENSOR_LSM303_ACCEL, SENSOR_LSM303_MAG, SENSOR_LSM6DSV_ACCEL_LN,
    SENSOR_LSM6DSV_GYRO, SENSOR_MPU9X50_GYRO,
};

/// The Kionix low-noise accel's default record: offset 2047, sensitivity 83, X and Y swapped and
/// every axis flipped.
fn kionix_record() -> [u8; 21] {
    calibration_record(
        [2047.0; 3],
        [83.0; 3],
        [0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0],
        1.0,
    )
}

fn offset(v: &[f64; 15]) -> [f64; 3] {
    [v[0], v[1], v[2]]
}

fn sensitivity(v: &[f64; 15]) -> [f64; 3] {
    [v[3], v[4], v[5]]
}

fn alignment(v: &[f64; 15]) -> [f64; 9] {
    v[6..].try_into().unwrap()
}

// --- The calibration dump ----------------------------------------------------------------------

#[test]
fn a_two_record_dump_goes_round_unchanged() {
    let mut file = CalibrationFile::new(10, 3, 1, 0, 22);
    file.add(CalibrationFileRecord {
        sensor_id: 0x0100,
        range: 0,
        time: [0; 8],
        bytes: kionix_record().to_vec(),
    })
    .unwrap();
    file.add(CalibrationFileRecord {
        sensor_id: 0x0200,
        range: 2,
        time: [1, 2, 3, 4, 5, 6, 7, 8],
        bytes: kionix_record().to_vec(),
    })
    .unwrap();
    let dump = file.bytes();
    let parsed = CalibrationFile::parse(&dump);

    assert_eq!(parsed.stated_length as usize, dump.len() - 2);
    assert_eq!(
        (
            parsed.hardware_version,
            parsed.firmware_identifier,
            parsed.firmware_major,
            parsed.firmware_minor,
            parsed.firmware_internal
        ),
        (10, 3, 1, 0, 22)
    );
    assert_eq!(parsed.records.len(), 2);
    assert_eq!(
        (parsed.records[0].sensor_id, parsed.records[0].range),
        (0x0100, 0)
    );
    assert!(parsed.records[0].is_default());
    assert_eq!(
        (parsed.records[1].sensor_id, parsed.records[1].range),
        (0x0200, 2)
    );
    assert!(!parsed.records[1].is_default());
    assert_eq!(parsed, file);
    assert_eq!(parsed.bytes(), dump);
    // The record inside still reads as the low-noise accel's calibration.
    let values = parse_calibration_record(&parsed.records[1].bytes, 1.0).unwrap();
    assert_eq!(offset(&values), [2047.0; 3]);
    assert_eq!(sensitivity(&values), [83.0; 3]);
}

#[test]
fn a_dump_lays_out_its_length_version_and_records_lsb_first() {
    let mut file = CalibrationFile::new(0x010A, 3, 0x0201, 7, 9);
    assert_eq!(file.bytes(), [8, 0, 0x0A, 1, 3, 0, 1, 2, 7, 9]);
    file.add(CalibrationFileRecord {
        sensor_id: 0x1234,
        range: 5,
        time: [1, 2, 3, 4, 5, 6, 7, 8],
        bytes: vec![0xAA, 0xBB],
    })
    .unwrap();
    assert_eq!(
        file.bytes(),
        [
            22, 0, 0x0A, 1, 3, 0, 1, 2, 7, 9, // length, version
            0x34, 0x12, 5, 2, 1, 2, 3, 4, 5, 6, 7, 8, 0xAA, 0xBB, // the record
        ]
    );
    assert_eq!(file.stated_length, 22);
}

#[test]
fn an_all_zero_dump_holds_no_records() {
    let parsed = CalibrationFile::parse(&[0; 64]);
    assert!(parsed.records.is_empty());
    assert_eq!(parsed.stated_length, 0);
}

#[test]
fn a_trailing_record_cut_short_is_dropped() {
    let mut file = CalibrationFile::new(3, 2, 0, 11, 5);
    file.add(CalibrationFileRecord {
        sensor_id: 1,
        range: 0,
        time: [0; 8],
        bytes: kionix_record().to_vec(),
    })
    .unwrap();
    let full = file.bytes();
    // The record's header is all there, its calibration bytes are not.
    let parsed = CalibrationFile::parse(&full[..full.len() - 5]);
    assert!(parsed.records.is_empty());
    assert_eq!(parsed.hardware_version, 3);
}

#[test]
fn a_dump_too_short_for_a_version_reads_as_zeros() {
    let parsed = CalibrationFile::parse(&[5, 0, 10]);
    assert_eq!(parsed.stated_length, 5);
    assert_eq!(parsed.hardware_version, 0);
    assert!(CalibrationFile::parse(&[]).records.is_empty());
    assert_eq!(CalibrationFile::parse(&[7]).stated_length, 0);
}

#[test]
fn a_record_of_more_than_255_bytes_is_refused() {
    let mut file = CalibrationFile::new(10, 3, 1, 0, 22);
    let refused = file.add(CalibrationFileRecord {
        sensor_id: 37,
        range: 0,
        time: [0; 8],
        bytes: vec![1; 256],
    });
    assert!(refused.is_err());
    assert!(file.records.is_empty());
}

// --- The 21-byte record ------------------------------------------------------------------------

#[test]
fn a_record_reads_offsets_and_sensitivities_big_endian_and_alignment_in_hundredths() {
    let record = [
        0x00, 0x64, 0x00, 0xC8, 0xFF, 0xCE, // offsets 100, 200, -50
        0x03, 0xE8, 0x03, 0xE8, 0x03, 0xE8, // sensitivities 1000
        100, 0, 0, 0, 100, 0, 0, 0, 100, // the identity
    ];
    let values = parse_calibration_record(&record, 1.0).unwrap();
    assert_eq!(offset(&values), [100.0, 200.0, -50.0]);
    assert_eq!(sensitivity(&values), [1000.0; 3]);
    assert_eq!(
        alignment(&values),
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
    );
}

#[test]
fn a_gyro_record_divides_its_sensitivities_by_100() {
    let record = [
        0, 0, 0, 0, 0, 0, // offsets 0
        0x33, 0x2C, 0x33, 0x2C, 0x33, 0x2C, // sensitivities 13100
        100, 0, 0, 0, 100, 0, 0, 0, 100,
    ];
    let values = parse_calibration_record(&record, 100.0).unwrap();
    assert_eq!(sensitivity(&values), [131.0; 3]);
}

#[test]
fn a_blank_or_short_record_holds_no_calibration() {
    assert_eq!(parse_calibration_record(&[0xFF; 21], 1.0), None);
    assert_eq!(parse_calibration_record(&[0x00; 21], 1.0), None);
    assert_eq!(parse_calibration_record(&[0x11; 20], 1.0), None);
}

#[test]
fn an_accel_record_goes_round_unchanged() {
    let align = [0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0];
    let record = calibration_record([2047.0, -5.0, 100.0], [83.0, 84.0, 85.0], align, 1.0);
    let values = parse_calibration_record(&record, 1.0).unwrap();
    assert_eq!(offset(&values), [2047.0, -5.0, 100.0]);
    assert_eq!(sensitivity(&values), [83.0, 84.0, 85.0]);
    assert_eq!(alignment(&values), align);
}

#[test]
fn a_fractional_offset_is_truncated_toward_zero() {
    // The Java's (int) cast, not Math.round: 2.9 and -2.9 are stored as 2 and -2.
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let record = calibration_record([2.9, -2.9, 100.4], [1.0; 3], identity, 1.0);
    let values = parse_calibration_record(&record, 1.0).unwrap();
    assert_eq!(offset(&values), [2.0, -2.0, 100.0]);
}

#[test]
fn a_gyro_record_keeps_its_sensitivities_to_hundredths() {
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let record = calibration_record([0.0; 3], [131.0, 65.5, 32.8], identity, 100.0);
    assert_eq!(&record[6..12], [0x33, 0x2C, 0x19, 0x96, 0x0C, 0xD0]);
    let values = parse_calibration_record(&record, 100.0).unwrap();
    assert_eq!(sensitivity(&values), [131.0, 65.5, 32.8]);
}

#[test]
fn a_record_written_rounds_half_up_and_keeps_low_bytes() {
    // Math.round: 0.5 up, -0.5 up to 0. An offset past 2 bytes keeps its low 2, as the Java's
    // (int) cast then byte split do; the alignment's hundredths keep their low byte.
    let record = calibration_record(
        [70000.0, -1.0, 0.0],
        [82.5, -82.5, 0.0],
        [1.005, -0.005, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0],
        1.0,
    );
    assert_eq!(&record[..6], [0x11, 0x70, 0xFF, 0xFF, 0, 0]);
    assert_eq!(&record[6..12], [0, 83, 0xFF, 0xAE, 0, 0]);
    assert_eq!(record[12], 100); // 100.49999999999999 rounds to 100
    assert_eq!(record[13], 0); // -0.5 rounds up to 0
    assert_eq!(record[20], 200); // 200 kept as its low byte, read back as -56
}

// --- Each sensor's defaults --------------------------------------------------------------------

#[test]
fn units_are_the_java_drivers() {
    assert_eq!(calibration_unit(SENSOR_ANALOG_ACCEL), Some("m/(s^2)"));
    assert_eq!(calibration_unit(SENSOR_LSM303_ACCEL), Some("m/(s^2)"));
    assert_eq!(
        calibration_unit(SENSOR_ADXL371_ACCEL_HIGHG),
        Some("m/(s^2)")
    );
    assert_eq!(calibration_unit(SENSOR_MPU9X50_GYRO), Some("deg/s"));
    assert_eq!(calibration_unit(SENSOR_LSM6DSV_GYRO), Some("deg/s"));
    assert_eq!(calibration_unit(SENSOR_LSM303_MAG), Some("local_flux"));
    assert_eq!(calibration_unit(SENSOR_LIS3MDL_MAG_ALT), Some("local_flux"));
    assert_eq!(calibration_unit(43), None); // the BMP390's pressure coefficients
}

#[test]
fn gyros_divide_their_sensitivities_by_100_and_the_rest_by_1() {
    assert_eq!(
        calibration_sensitivity_scale(SENSOR_MPU9X50_GYRO),
        Some(100.0)
    );
    assert_eq!(
        calibration_sensitivity_scale(SENSOR_LSM6DSV_GYRO),
        Some(100.0)
    );
    assert_eq!(
        calibration_sensitivity_scale(SENSOR_ANALOG_ACCEL),
        Some(1.0)
    );
    assert_eq!(
        calibration_sensitivity_scale(SENSOR_LIS3MDL_MAG_ALT),
        Some(1.0)
    );
    assert_eq!(calibration_sensitivity_scale(43), None);
}

fn default_sensitivity(imu: Imu, sensor_id: u16, range: u8) -> [f64; 3] {
    sensitivity(&default_calibration(imu, sensor_id, range).unwrap().1)
}

#[test]
fn a_shimmer3s_lsm303dlhc_wide_range_accel_has_a_sensitivity_per_range() {
    let s = |r| default_sensitivity(Imu::Shimmer3, SENSOR_LSM303_ACCEL, r);
    assert_eq!(s(0), [1631.0; 3]);
    assert_eq!(s(1), [815.0; 3]);
    assert_eq!(s(2), [408.0; 3]);
    assert_eq!(s(3), [135.0; 3]);
}

#[test]
fn a_new_imu_shimmer3s_lsm303ah_ranges_run_2_16_4_8_g() {
    let s = |r| default_sensitivity(Imu::Shimmer3NewImu, SENSOR_LSM303_ACCEL, r);
    assert_eq!(s(0), [1671.0; 3]); // ± 2 g
    assert_eq!(s(2), [836.0; 3]); // ± 4 g
    assert_eq!(s(3), [418.0; 3]); // ± 8 g
    assert_eq!(s(1), [209.0; 3]); // ± 16 g
}

#[test]
fn a_shimmer3rs_lsm6dsv_defaults() {
    assert_eq!(
        default_sensitivity(Imu::Shimmer3R, SENSOR_LSM6DSV_ACCEL_LN, 0),
        [1672.0; 3]
    );
    assert_eq!(
        default_sensitivity(Imu::Shimmer3R, SENSOR_LSM6DSV_GYRO, 5),
        [7.0; 3]
    );
    assert_eq!(
        default_calibration_ranges(Imu::Shimmer3R, SENSOR_LSM6DSV_GYRO),
        [0, 1, 2, 3, 4, 5]
    );
}

#[test]
fn a_shimmer3rs_second_mag_and_high_g_accel_have_defaults() {
    let s = |r| default_sensitivity(Imu::Shimmer3R, SENSOR_LIS3MDL_MAG_ALT, r);
    assert_eq!(s(0), [6842.0; 3]);
    assert_eq!(s(1), [3421.0; 3]);
    assert_eq!(s(2), [2281.0; 3]);
    assert_eq!(s(3), [1711.0; 3]);
    let high_g = default_calibration(Imu::Shimmer3R, SENSOR_ADXL371_ACCEL_HIGHG, 0).unwrap();
    assert_eq!(offset(&high_g.1), [10.0; 3]);
}

#[test]
fn a_shimmer3s_lsm303dlhc_mag_falls_back_to_range_1() {
    // The LSM303DLHC has no range 0; the driver's default is ± 1.3 Ga, range 1.
    assert_eq!(
        default_calibration_range(Imu::Shimmer3, SENSOR_LSM303_MAG, 0),
        Some(1)
    );
    let (range, values) = default_calibration(Imu::Shimmer3, SENSOR_LSM303_MAG, 0).unwrap();
    assert_eq!(range, 1);
    assert_eq!(sensitivity(&values), [1100.0, 1100.0, 980.0]);
    assert_eq!(
        alignment(&values),
        [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -1.0]
    );
    // A range it has is its own.
    assert_eq!(
        default_calibration_range(Imu::Shimmer3, SENSOR_LSM303_MAG, 7),
        Some(7)
    );
}

#[test]
fn a_shimmer3rs_lis2dw12_wide_range_accel_alignment() {
    let (_, values) = default_calibration(Imu::Shimmer3R, SENSOR_LIS2DW12_ACCEL_WR, 0).unwrap();
    assert_eq!(sensitivity(&values), [1671.0; 3]);
    assert_eq!(
        alignment(&values),
        [0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0]
    );
}

#[test]
fn a_sensor_an_imu_does_not_have_has_no_defaults() {
    assert_eq!(
        default_calibration(Imu::Shimmer3, SENSOR_ADXL371_ACCEL_HIGHG, 0),
        None
    );
    assert!(default_calibration_ranges(Imu::Shimmer3, SENSOR_LIS3MDL_MAG_ALT).is_empty());
    assert_eq!(
        default_calibration_range(Imu::Shimmer3R, SENSOR_MPU9X50_GYRO, 0),
        None
    );
    assert_eq!(
        default_calibration(Imu::Unknown, SENSOR_LSM6DSV_GYRO, 0),
        None
    );
}

#[test]
fn a_default_written_as_a_record_reads_back_the_same() {
    for (imu, sensor_id, range) in [
        (Imu::Shimmer3, SENSOR_MPU9X50_GYRO, 1),
        (Imu::Shimmer3, SENSOR_LSM303_MAG, 4),
        (Imu::Shimmer3R, SENSOR_LSM6DSV_GYRO, 2),
        (Imu::Shimmer3R, SENSOR_ADXL371_ACCEL_HIGHG, 0),
    ] {
        let (_, v) = default_calibration(imu, sensor_id, range).unwrap();
        let scale = calibration_sensitivity_scale(sensor_id).unwrap();
        let record = calibration_record(offset(&v), sensitivity(&v), alignment(&v), scale);
        assert_eq!(parse_calibration_record(&record, scale), Some(v));
    }
}
