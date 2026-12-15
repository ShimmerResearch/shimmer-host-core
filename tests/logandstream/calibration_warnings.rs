//! What to tell a person about the device's calibrations (C ABI 30, DEV-1527): a Shimmer3 whose own
//! low-noise accel calibration is the pre-2025 KXTC9-2050 default record, offset 2253 and
//! sensitivity 92 on every axis with the Kionix alignment. LogAndStream wrote it before DEV-4
//! (log-and-stream-common 8dce5c2, February 2025; ShimCalib_setDefaultKionixCalib), and it reads
//! about 17 % high on every Shimmer3, which runs the part at 3.0 V.
//!
//! The rule is the Java driver's (SensorKionixAccel.isStaleKxtc9DefaultCalibration and
//! ShimmerObject.isLnAccelCalibrationStaleDefault): warn, never substitute. The record stays in
//! force, so what decodes the samples is unchanged; only the warning is new. Values alone decide
//! it, and only a record read from the device counts, not a default.
//!
//! The recorded Shimmer3 (3E36, LogAndStream v1.01.005), a unit first set up before DEV-4, holds
//! that record in its calibration dump, and its SD recording in its header: both are warned of as
//! they are. The SD header, its record replaced, shows what is not.

use crate::common;

use common::*;
use shimmer_host_core::common::kinematic::{RADIO_DUMP, SD_HEADER};
use shimmer_host_core::logandstream::calibration::{
    is_stale_kxtc9_default, CalibrationWarning, STALE_LN_ACCEL_DEFAULT_WARNING,
};
use shimmer_host_core::logandstream::model::{DeviceModel, SENSOR_ANALOG_ACCEL};
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

const START_MS: u64 = 1790960000000;

/// A 21-byte calibration record as the firmware stores it (CalibDetailsKinematic): the offsets and
/// sensitivities as big-endian i16, then the alignment as nine i8, each times 100.
fn record(offset: i16, sensitivity: i16, alignment: [i8; 9]) -> [u8; 21] {
    let mut r = [0u8; 21];
    for axis in 0..3 {
        r[2 * axis..2 * axis + 2].copy_from_slice(&offset.to_be_bytes());
        r[6 + 2 * axis..8 + 2 * axis].copy_from_slice(&sensitivity.to_be_bytes());
    }
    for (i, a) in alignment.iter().enumerate() {
        r[12 + i] = *a as u8;
    }
    r
}

/// The Kionix low-noise accel's default alignment, times 100.
const KIONIX: [i8; 9] = [0, -100, 0, -100, 0, 0, 0, 0, -100];

/// The low-noise accel calibration a host reads (C ABI 13): in force, whether the device's own,
/// and where it was read.
fn ln_accel(model: &DeviceModel) -> ([f64; 15], bool, u8) {
    let v = model
        .calibration_views()
        .into_iter()
        .find(|v| v.sensor_id == SENSOR_ANALOG_ACCEL)
        .expect("a Shimmer3's low-noise accel");
    (v.in_force, v.own, v.source)
}

/// The stale record, in force: offset 2253 and sensitivity 92 on every axis, the Kionix alignment.
const STALE_IN_FORCE: [f64; 15] = [
    2253.0, 2253.0, 2253.0, 92.0, 92.0, 92.0, 0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0,
];

#[test]
fn the_rule_is_on_values_alone() {
    let kionix = [[0.0, -1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]];
    let s = |x: f64| [[x, 0.0, 0.0], [0.0, x, 0.0], [0.0, 0.0, x]];
    assert!(is_stale_kxtc9_default(&[2253.0; 3], &s(92.0), &kionix));
    // The defaults since DEV-4, and a calibration a unit was given.
    assert!(!is_stale_kxtc9_default(&[2047.0; 3], &s(83.0), &kionix));
    assert!(!is_stale_kxtc9_default(&[2041.0, 2060.0, 2052.0], &s(82.0), &kionix));
    // One axis off, the sensitivity alone, or another alignment.
    assert!(!is_stale_kxtc9_default(&[2253.0, 2253.0, 2254.0], &s(92.0), &kionix));
    assert!(!is_stale_kxtc9_default(&[2253.0; 3], &s(83.0), &kionix));
    assert!(!is_stale_kxtc9_default(&[2253.0; 3], &s(92.0), &s(1.0)));
    assert_eq!(CalibrationWarning::StaleLnAccelDefault.key(), "stale_ln_accel_default");
    assert_eq!(CalibrationWarning::StaleLnAccelDefault.message(), STALE_LN_ACCEL_DEFAULT_WARNING);
    // The Java driver's words (SensorKionixAccel.STALE_LN_ACCEL_DEFAULT_WARNING).
    assert_eq!(
        STALE_LN_ACCEL_DEFAULT_WARNING,
        "This sensor's low-noise accelerometer still has the pre-2025 default calibration (offset \
         2253, sensitivity 92), which reads about 17 % high on a Shimmer3. Raw data is unaffected. \
         Recalibrate the low-noise accelerometer in Consensys to correct it."
    );
}

/// The recorded Shimmer3: none before its handshake; after it, the warning, and the record from its
/// calibration dump still in force, so its samples decode as the record says.
#[test]
fn the_recorded_shimmer3_holds_the_pre_2025_default_and_is_warned_of() {
    let mut p = Traced::new("calibration_warning_stale_ln_accel_default");
    assert!(p.calibration_warnings(START_MS - 10).is_empty());
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    assert_eq!(p.calibration_warnings(t + 10), [CalibrationWarning::StaleLnAccelDefault]);
    let (in_force, own, source) = ln_accel(p.model());
    assert!(own);
    assert_eq!(source, RADIO_DUMP);
    assert_eq!(in_force, STALE_IN_FORCE);
}

/// A Shimmer3R has no Kionix part, its low-noise accel being the LSM6DSV: none.
#[test]
fn no_warning_for_a_shimmer3r() {
    let mut p = Traced::new("calibration_warning_none");
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert!(p.calibration_warnings(t + 10).is_empty());
}

/// The recorded Shimmer3's SD data file holds the stale record in its header's low-noise accel
/// block (header bytes 139 to 159): warned of, none before the header, and the record kept in force.
#[test]
fn an_sd_file_header_holding_the_pre_2025_default_is_warned_of() {
    let bytes = repo_bytes("tests/data/sd/shimmer3_imu_gsr_bmp280_15min.bin");
    let header = DeviceModel::sd_header_size(bytes[31]);
    let mut probe = SdDataFile::new();
    probe.receive(&bytes[..header]);
    let records = header + 20 * probe.model().packet_size;
    assert_eq!(bytes[139..160], record(2253, 92, KIONIX));

    let mut f = TracedSdDataFile::new("sd_calibration_warning_stale_ln_accel_default");
    assert!(f.calibration_warnings().is_empty(), "before the header");
    f.receive(&bytes[..records]);
    assert_eq!(f.calibration_warnings(), [CalibrationWarning::StaleLnAccelDefault]);
    let (in_force, own, source) = ln_accel(f.model());
    assert!(own);
    assert_eq!(source, SD_HEADER);
    assert_eq!(in_force, STALE_IN_FORCE);
    f.finish();
}

/// The same file, its header's record replaced: none for the defaults since DEV-4 stored as its
/// own, for a calibration a unit was given, and for a blank record (all 0xFF or all zero), which
/// leaves the default in force and not the device's.
#[test]
fn no_warning_for_the_new_defaults_a_real_calibration_or_a_blank_record() {
    let original = repo_bytes("tests/data/sd/shimmer3_imu_gsr_bmp280_15min.bin");
    let header = DeviceModel::sd_header_size(original[31]);
    for block in [
        record(2047, 83, KIONIX),
        record(2041, 82, KIONIX),
        [0xFF; 21],
        [0x00; 21],
    ] {
        let mut bytes = original[..header].to_vec();
        bytes[139..160].copy_from_slice(&block);
        let mut f = SdDataFile::new();
        f.receive(&bytes);
        assert!(f.model().calibration_warnings().is_empty(), "{:02x?}", block);
    }
}
