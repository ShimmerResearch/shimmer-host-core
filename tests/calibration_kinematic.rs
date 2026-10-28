//! Inertial calibration, piece by piece: the 3x3 inverse, C = inv(R) inv(K) (U - b), the 21-byte
//! calibration record, which source may replace a calibration, and each sensor's defaults.
//!
//! Checked against the Java driver: UtilCalibration (matrixInverse3x3,
//! calibrateInertialSensorData), CalibDetailsKinematic.parseCalParamByteArray, CalibDetails
//! (CALIB_READ_SOURCE and parseCalibDump) and the sensor classes' default calibrations
//! (SensorLSM303DLHC, SensorLSM303AH, SensorLSM6DSV, SensorLIS2DW12, SensorKionixKXRB52042,
//! SensorMPU9X50). Hand-computed values where the arithmetic is exact.

use shimmer_logandstream::calibration::{
    inverse3x3, KinematicCalibration, Matrix, INFOMEM, RADIO_DUMP, SD_HEADER, UNKNOWN,
};
use shimmer_logandstream::model::{
    DeviceModel, SENSOR_ANALOG_ACCEL, SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LIS2MDL_MAG,
    SENSOR_LSM303_ACCEL, SENSOR_LSM303_MAG, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO,
    SENSOR_MPU9X50_GYRO,
};

const IDENTITY: [[i8; 3]; 3] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
/// The Kionix accel's and the MPU9x50 gyro's alignment: X and Y swapped, every axis flipped.
const SWAP_XY_FLIP: [[i8; 3]; 3] = [[0, -1, 0], [-1, 0, 0], [0, 0, -1]];
/// The LSM303DLHC's: X and Z flipped.
const FLIP_XZ: [[i8; 3]; 3] = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]];

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

fn round3(v: [f64; 3]) -> [f64; 3] {
    v.map(|x| x.round() + 0.0)
}

fn diagonal(m: Matrix) -> [f64; 3] {
    [m[0][0], m[1][1], m[2][2]]
}

/// A 21-byte calibration record: offsets and sensitivities as big-endian i16, then the alignment
/// as nine i8 in hundredths.
fn record(offset: [i16; 3], sensitivity: [i16; 3], alignment_hundredths: [i8; 9]) -> Vec<u8> {
    let mut r = Vec::new();
    for v in offset.iter().chain(&sensitivity) {
        r.extend(v.to_be_bytes());
    }
    r.extend(alignment_hundredths.map(|v| v as u8));
    r
}

/// A Shimmer3 on LogAndStream v1.01.003 with the given expansion board, at its defaults.
fn shimmer3(board: [u8; 3]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(3);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 3]);
    m.apply_expansion_board(&board);
    m
}

/// A Shimmer3R on LogAndStream v1.01.016 with a GSR+ board, at its defaults.
fn shimmer3r() -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    m
}

/// An older-sensor board (LSM303DLHC, MPU9150, KXRB5-2042), and a newer one (LSM303AHTR, MPU9250,
/// KXTC9-2050), as ShimmerObject.isSupportedNewImuSensors tells them apart.
const OLDER_BOARD: [u8; 3] = [31, 4, 0];
const NEWER_BOARD: [u8; 3] = [48, 4, 2];

// --- The inverse ------------------------------------------------------------------------------

#[test]
fn a_matrix_with_determinant_one_inverts_to_its_adjugate_exactly() {
    let inv = inverse3x3(&[[1.0, 2.0, 3.0], [0.0, 1.0, 4.0], [5.0, 6.0, 0.0]]);
    assert_eq!(
        inv,
        [[-24.0, 18.0, 5.0], [20.0, -15.0, -4.0], [-5.0, 4.0, 1.0]]
    );
}

#[test]
fn a_matrix_times_its_inverse_is_the_identity() {
    let a = [[2.0, 0.0, 1.0], [1.0, 3.0, 2.0], [1.0, 0.0, 1.0]];
    let inv = inverse3x3(&a);
    let product = a.map(|row| [0, 1, 2].map(|j| (0..3).map(|k| row[k] * inv[k][j]).sum::<f64>()));
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let off = product
        .iter()
        .flatten()
        .zip(identity.iter().flatten())
        .map(|(p, want)| (p - want).abs())
        .fold(0.0, f64::max);
    assert!(off < 1e-12, "{:?}", product);
}

/// The Java inverts by cofactors over the determinant and never checks it, so a singular matrix
/// comes back as infinities and NaNs (UtilCalibration.matrixInverse3x3), not as a refusal.
#[test]
fn a_singular_matrix_inverts_to_non_finite_values_as_in_the_java() {
    let inv = inverse3x3(&[[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [0.0, 0.0, 0.0]]);
    assert!(inv.iter().flatten().all(|v| !v.is_finite()), "{:?}", inv);
}

#[test]
fn a_sign_and_permutation_alignment_is_its_own_inverse() {
    let m = SWAP_XY_FLIP.map(|row| row.map(|v| v as f64));
    let inv = inverse3x3(&m).map(|row| row.map(|v| v + 0.0));
    assert_eq!(inv, m);
}

// --- C = inv(R) inv(K) (U - b) ---------------------------------------------------------------

#[test]
fn identity_alignment_and_zero_offset_divide_by_the_sensitivity() {
    let c = KinematicCalibration::new([0.0; 3], [2.0, 4.0, 8.0], IDENTITY, 1.0);
    assert_eq!(c.apply([10.0, 20.0, 40.0]), [5.0, 5.0, 5.0]);
}

#[test]
fn the_older_low_noise_accel_reads_zero_at_its_default_offset() {
    let m = shimmer3(OLDER_BOARD);
    let c = m.calibration(SENSOR_ANALOG_ACCEL, 0).unwrap();
    assert_eq!(c.default_offset, [2047.0; 3]);
    assert_eq!(diagonal(c.default_sensitivity), [83.0; 3]);
    assert_eq!(c.apply([2047.0; 3]), [0.0; 3]);
}

#[test]
fn the_lsm303dlhc_accel_reads_one_unit_at_its_sensitivity_on_every_range() {
    let m = shimmer3(OLDER_BOARD);
    for range in 0..4 {
        let c = m.calibration(SENSOR_LSM303_ACCEL, range).unwrap();
        let s = c.default_sensitivity[0][0];
        assert_eq!(
            round3(c.apply([s; 3])),
            [-1.0, 1.0, -1.0],
            "range {}",
            range
        );
    }
}

#[test]
fn the_gyro_alignment_swaps_x_and_y_and_flips_every_axis() {
    let c = KinematicCalibration::new([0.0; 3], [131.0; 3], SWAP_XY_FLIP, 100.0);
    let v = c.apply([0.0, 131.0, 262.0]);
    assert!(
        close(v[0], -1.0) && close(v[1], 0.0) && close(v[2], -2.0),
        "{:?}",
        v
    );
}

#[test]
fn a_mag_with_its_own_z_sensitivity_divides_each_axis_by_its_own() {
    let c = KinematicCalibration::new([0.0; 3], [1100.0, 1100.0, 980.0], FLIP_XZ, 1.0);
    let v = c.apply([1100.0, 2200.0, 980.0]);
    assert!(
        close(v[0], -1.0) && close(v[1], 2.0) && close(v[2], -1.0),
        "{:?}",
        v
    );
}

// --- The 21-byte record ------------------------------------------------------------------------

#[test]
fn a_record_is_read_big_endian_with_the_alignment_in_hundredths() {
    let mut c = KinematicCalibration::new([0.0; 3], [1.0; 3], IDENTITY, 1.0);
    c.parse(
        &record(
            [100, 200, -50],
            [1000; 3],
            [100, 0, 0, 0, 100, 0, 0, 0, 100],
        ),
        RADIO_DUMP,
    );
    assert_eq!(c.source, RADIO_DUMP);
    assert_eq!(c.current_offset, Some([100.0, 200.0, -50.0]));
    assert_eq!(diagonal(c.current_sensitivity.unwrap()), [1000.0; 3]);
    assert_eq!(
        c.current_alignment,
        Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
    );
}

#[test]
fn a_gyro_records_sensitivity_is_stored_in_hundredths() {
    let mut c = KinematicCalibration::new([0.0; 3], [1.0; 3], IDENTITY, 100.0);
    c.parse(
        &record([0; 3], [13100; 3], [100, 0, 0, 0, 100, 0, 0, 0, 100]),
        RADIO_DUMP,
    );
    assert_eq!(diagonal(c.current_sensitivity.unwrap()), [131.0; 3]);
    assert_eq!(round3(c.apply([131.0, 262.0, 393.0])), [1.0, 2.0, 3.0]);
}

/// All 0xFF is an erased record and all zeros one never written: both are skipped, and the
/// defaults stay in force (CalibDetailsKinematic.parseCalParamByteArray).
#[test]
fn an_erased_or_unwritten_record_leaves_the_defaults_in_force() {
    for fill in [0xFF, 0x00] {
        let mut c = KinematicCalibration::new([0.0; 3], [83.0; 3], SWAP_XY_FLIP, 1.0);
        c.parse(&[fill; 21], RADIO_DUMP);
        assert_eq!(c.source, UNKNOWN, "fill {:#04x}", fill);
        assert_eq!(c.current_offset, None);
        assert_eq!(c.current_sensitivity, None);
        assert_eq!(c.current_alignment, None);
    }
}

/// A dump record's length is the device's to state, and one shorter than a calibration's 21
/// bytes holds no calibration. The Java throws on it (UtilParseData.formatDataPacketReverse reads
/// past the end, an ArrayIndexOutOfBoundsException out of calibByteDumpParse), so there is no
/// Java value to match; the record should be skipped and the rest of the dump read.
#[test]
#[ignore = "a calibration dump record shorter than 21 bytes panics (index out of bounds in KinematicCalibration::parse) instead of being skipped"]
fn a_dump_record_shorter_than_a_calibration_is_skipped() {
    let mut m = shimmer3r();
    // [length][version], then a 20-byte record for the gyro at range 0 and a whole one for the
    // mag after it.
    let mut dump = vec![0, 0, 10, 0, 3, 0, 1, 0, 1, 16];
    dump.extend([SENSOR_LSM6DSV_GYRO as u8, 0, 0, 20]);
    dump.extend([0; 8]);
    dump.extend([0x11; 20]);
    dump.extend([SENSOR_LIS2MDL_MAG as u8, 0, 0, 21]);
    dump.extend([0; 8]);
    dump.extend(record(
        [5, 6, 7],
        [667; 3],
        [-100, 0, 0, 0, -100, 0, 0, 0, -100],
    ));
    m.apply_calibration_dump(&dump);
    assert_eq!(
        m.calibration(SENSOR_LSM6DSV_GYRO, 0).unwrap().source,
        UNKNOWN
    );
    assert_eq!(
        m.calibration(SENSOR_LIS2MDL_MAG, 0).unwrap().current_offset,
        Some([5.0, 6.0, 7.0])
    );
}

// --- Which source may replace a calibration -------------------------------------------------

/// CalibDetails.CALIB_READ_SOURCE, lowest priority first: UNKNOWN, SD_HEADER, LEGACY_BT_COMMAND,
/// INFOMEM, RADIO_DUMP, FILE_DUMP, USER_MODIFIED. The library reads from four of them, each at its
/// Java ordinal.
#[test]
fn the_sources_the_library_reads_keep_the_java_order_and_ordinals() {
    assert_eq!([UNKNOWN, SD_HEADER, INFOMEM, RADIO_DUMP], [0, 1, 3, 4]);
}

#[test]
fn a_record_replaces_the_calibration_only_from_a_source_of_equal_or_higher_priority() {
    let mut c = KinematicCalibration::new([0.0; 3], [1.0; 3], IDENTITY, 1.0);
    let align = [100, 0, 0, 0, 100, 0, 0, 0, 100];
    c.parse(&record([1; 3], [10; 3], align), SD_HEADER);
    assert_eq!(c.current_offset, Some([1.0; 3]));
    c.parse(&record([2; 3], [10; 3], align), RADIO_DUMP);
    assert_eq!(c.current_offset, Some([2.0; 3]), "higher priority");
    c.parse(&record([3; 3], [10; 3], align), RADIO_DUMP);
    assert_eq!(c.current_offset, Some([3.0; 3]), "equal priority");
    c.parse(&record([4; 3], [10; 3], align), INFOMEM);
    assert_eq!(c.current_offset, Some([3.0; 3]), "lower priority");
    assert_eq!(c.source, RADIO_DUMP);
}

/// The Java's dump parse lets a record with a newer calibration time past its first check whatever
/// its source (CalibDetails.parseCalibDump), but CalibDetailsKinematic.parseCalParamByteArray then
/// checks the source again on its own, so a lower-priority record never replaces the values: only
/// the time is taken. The library has no use for the time, and keeps the values as the Java does.
#[test]
fn a_lower_priority_record_never_replaces_the_values_whatever_its_time() {
    let mut c = KinematicCalibration::new([0.0; 3], [1.0; 3], IDENTITY, 1.0);
    let align = [100, 0, 0, 0, 100, 0, 0, 0, 100];
    c.parse(&record([7; 3], [10; 3], align), RADIO_DUMP);
    c.parse(&record([8; 3], [20; 3], align), SD_HEADER);
    assert_eq!(c.current_offset, Some([7.0; 3]));
    assert_eq!(diagonal(c.current_sensitivity.unwrap()), [10.0; 3]);
    assert_eq!(c.source, RADIO_DUMP);
}

// --- Defaults -------------------------------------------------------------------------------

#[test]
fn the_lsm303dlhc_accel_defaults_follow_its_range() {
    let m = shimmer3(OLDER_BOARD);
    for (range, s) in [(0, 1631.0), (1, 815.0), (2, 408.0), (3, 135.0)] {
        let c = m.calibration(SENSOR_LSM303_ACCEL, range).unwrap();
        assert_eq!(diagonal(c.default_sensitivity), [s; 3], "range {}", range);
    }
}

/// The LSM303AHTR's range settings run 2, 16, 4, 8 g, so its sensitivities map 0, 2, 3, 1.
#[test]
fn the_lsm303ah_accel_defaults_follow_its_range_settings_order() {
    let m = shimmer3(NEWER_BOARD);
    for (range, s) in [(0, 1671.0), (2, 836.0), (3, 418.0), (1, 209.0)] {
        let c = m.calibration(SENSOR_LSM303_ACCEL, range).unwrap();
        assert_eq!(diagonal(c.default_sensitivity), [s; 3], "range {}", range);
    }
}

/// The LSM6DSV's defaults, and its gyro's sensitivity stored in hundredths in a record where the
/// accel's is stored whole.
#[test]
fn the_shimmer3r_defaults_and_the_gyros_record_scale() {
    let mut m = shimmer3r();
    let accel = m.calibration(SENSOR_LSM6DSV_ACCEL_LN, 0).unwrap();
    assert_eq!(diagonal(accel.default_sensitivity), [1672.0; 3]);
    for (range, s) in [229.0, 114.0, 57.0, 29.0, 14.0, 7.0]
        .into_iter()
        .enumerate()
    {
        let gyro = m.calibration(SENSOR_LSM6DSV_GYRO, range as u8).unwrap();
        assert_eq!(
            diagonal(gyro.default_sensitivity),
            [s; 3],
            "range {}",
            range
        );
    }

    let align = [-100, 0, 0, 0, 100, 0, 0, 0, -100];
    let mut dump = vec![0, 0, 10, 0, 3, 0, 1, 0, 1, 16];
    for (sensor, sensitivity) in [
        (SENSOR_LSM6DSV_ACCEL_LN, 1672),
        (SENSOR_LSM6DSV_GYRO, 22900),
    ] {
        dump.extend([sensor as u8, 0, 0, 21]);
        dump.extend([0; 8]);
        dump.extend(record([1, 2, 3], [sensitivity; 3], align));
    }
    m.apply_calibration_dump(&dump);
    let accel = m.calibration(SENSOR_LSM6DSV_ACCEL_LN, 0).unwrap();
    assert_eq!(diagonal(accel.current_sensitivity.unwrap()), [1672.0; 3]);
    let gyro = m.calibration(SENSOR_LSM6DSV_GYRO, 0).unwrap();
    assert_eq!(diagonal(gyro.current_sensitivity.unwrap()), [229.0; 3]);
}

/// The LSM303DLHC mag has no range 0; the driver calibrates it with range 1's (1.3 Ga) whatever
/// range is configured (SensorLSM303DLHC.setLSM303MagRange updates the wide-range accel's
/// calibration in use, not the mag's).
#[test]
fn the_lsm303dlhc_mag_has_no_range_0_and_is_calibrated_with_range_1() {
    let mut m = shimmer3(OLDER_BOARD);
    assert!(m.calibration(SENSOR_LSM303_MAG, 0).is_none());
    let c = m.calibration(SENSOR_LSM303_MAG, 1).unwrap();
    assert_eq!(diagonal(c.default_sensitivity), [1100.0, 1100.0, 980.0]);

    // Configured at range 0 (config byte 8, bits 7-5), streaming the mag alone, which a
    // Shimmer3's LSM303DLHC sends big-endian.
    m.apply_config_bytes(&[0; 384]);
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0, 3, 1, 0x07, 0x08, 0x09]);
    let mut packet = vec![0x80, 0x02, 0x00];
    for v in [1100i16, 2200, 980] {
        packet.extend(v.to_be_bytes());
    }
    let s = m.decode(&packet, 0);
    let mag: Vec<f64> = ["Mag_X", "Mag_Y", "Mag_Z"]
        .iter()
        .map(|n| {
            let i = m
                .channel_index(n, shimmer_logandstream::model::Format::Calibrated)
                .unwrap();
            s.values[i]
        })
        .collect();
    assert!(
        close(mag[0], -1.0) && close(mag[1], 2.0) && close(mag[2], -1.0),
        "{:?}",
        mag
    );
}

#[test]
fn the_lis2dw12_accel_reads_one_unit_at_its_range_0_sensitivity() {
    let m = shimmer3r();
    let c = m.calibration(SENSOR_LIS2DW12_ACCEL_WR, 0).unwrap();
    assert_eq!(round3(c.apply([1671.0; 3])), [-1.0, -1.0, -1.0]);
}

/// The high-g accel (ADXL371, sensor ID 40) and the second mag (LIS3MDL, 41) are a Shimmer3R's
/// only; a Shimmer3 has no calibration for them, nor the sensors. Its low-noise accel is the
/// analog one, sensor ID 2.
#[test]
fn a_shimmer3_has_no_high_g_accel_or_second_mag_calibration() {
    assert_eq!(SENSOR_ANALOG_ACCEL, 2);
    for board in [OLDER_BOARD, NEWER_BOARD] {
        let m = shimmer3(board);
        assert!(!m.has_high_g_accel() && !m.has_alt_mag());
        for id in [40, 41] {
            assert!(m.calibration(id, 0).is_none(), "sensor {}", id);
        }
        assert!(m.calibration(SENSOR_ANALOG_ACCEL, 0).is_some());
        assert!(m.calibration(SENSOR_MPU9X50_GYRO, 0).is_some());
    }
}
