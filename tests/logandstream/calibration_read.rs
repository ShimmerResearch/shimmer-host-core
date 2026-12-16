//! The device's calibrations read (C ABI 13): every inertial calibration the model holds, by
//! sensor ID then range, the one in force and the defaults, named as the configuration names its
//! sensors and their ranges.
//!
//! The values are the model's own, which decodes to the Java driver's output to the last bit
//! (tests/logandstream/calibration.rs, tests/logandstream/calibration_dump.rs): what this holds
//! them to is that what a host reads is what decodes its samples, and that each part falls back to
//! its default on its own.

use crate::common;

use common::*;
use shimmer_host_core::common::kinematic::{KinematicCalibration, INFOMEM, RADIO_DUMP};
use shimmer_host_core::logandstream::calibration::CalibrationView;
use shimmer_host_core::logandstream::model::DeviceModel;

const START_MS: u64 = 1790960000000;

fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The model's calibration as the view gives it: in force (each part the device's where it gave
/// it), and the defaults.
fn expected(c: &KinematicCalibration) -> ([f64; 15], [f64; 15]) {
    let flat = |o: [f64; 3], s: [[f64; 3]; 3], a: [[f64; 3]; 3]| {
        let mut v = [0.0; 15];
        v[..3].copy_from_slice(&o);
        for i in 0..3 {
            v[3 + i] = s[i][i];
            v[6 + 3 * i..9 + 3 * i].copy_from_slice(&a[i]);
        }
        v
    };
    (
        flat(
            c.current_offset.unwrap_or(c.default_offset),
            c.current_sensitivity.unwrap_or(c.default_sensitivity),
            c.current_alignment.unwrap_or(c.default_alignment),
        ),
        flat(c.default_offset, c.default_sensitivity, c.default_alignment),
    )
}

/// Every view is the model's calibration at its sensor and range, bit for bit.
fn check_against_model(m: &DeviceModel, views: &[CalibrationView]) {
    for v in views {
        let c = m.calibration(v.sensor_id, v.range).expect("a calibration the model holds");
        let (in_force, defaults) = expected(c);
        assert_eq!(v.in_force.map(f64::to_bits), in_force.map(f64::to_bits), "{:?}", v);
        assert_eq!(v.defaults.map(f64::to_bits), defaults.map(f64::to_bits), "{:?}", v);
        assert_eq!(v.source, c.source);
        assert_eq!(v.calib_time_ms, c.calib_time_ms);
    }
}

/// The recorded Shimmer3R: none before the handshake; after it, a calibration for every range of
/// its low-noise accel, gyro and wide-range accel and its one mag range, as the model decodes with
/// them, labelled as its configuration's range settings label them.
#[test]
fn the_recorded_shimmer3rs_calibrations_are_those_it_decodes_with() {
    let mut p = Traced::new("calibrations_read");
    assert!(p.calibrations(START_MS - 10).is_empty());
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let views = p.calibrations(t + 10);
    let named: Vec<(u16, u8, &str, &str)> = views
        .iter()
        .map(|v| (v.sensor_id, v.range, v.sensor_key, v.range_label.as_str()))
        .collect();
    assert_eq!(
        named,
        [
            (37, 0, "accel_ln", "± 2g"),
            (37, 1, "accel_ln", "± 4g"),
            (37, 2, "accel_ln", "± 8g"),
            (37, 3, "accel_ln", "± 16g"),
            (38, 0, "gyro", "+/- 125dps"),
            (38, 1, "gyro", "+/- 250dps"),
            (38, 2, "gyro", "+/- 500dps"),
            (38, 3, "gyro", "+/- 1000dps"),
            (38, 4, "gyro", "+/- 2000dps"),
            (38, 5, "gyro", "+/- 4000dps"),
            (39, 0, "accel_wr", "± 2g"),
            (39, 1, "accel_wr", "± 4g"),
            (39, 2, "accel_wr", "± 8g"),
            (39, 3, "accel_wr", "± 16g"),
            (42, 0, "mag", "+/- 49.152Ga"),
        ]
    );
    check_against_model(p.model(), &views);
    // Its dump calibrated the ranges in use, which its configuration's blocks hold too.
    assert!(views.iter().any(|v| v.own && v.source >= INFOMEM));
}

/// The recorded Shimmer3: its analog accel's one range as "± 2g", which no setting labels, and
/// its MPU9x50 gyro's and LSM303 parts' ranges as their settings label them.
#[test]
fn the_recorded_shimmer3s_calibrations_are_named_by_its_parts() {
    let mut p = Traced::untraced();
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let views = p.calibrations(t + 10);
    check_against_model(p.model(), &views);
    let find = |id: u16, range: u8| views.iter().find(|v| (v.sensor_id, v.range) == (id, range)).unwrap();
    assert_eq!((find(2, 0).sensor_key, find(2, 0).range_label.as_str()), ("accel_ln", "± 2g"));
    assert_eq!((find(30, 3).sensor_key, find(30, 3).range_label.as_str()), ("gyro", "+/- 2000dps"));
    assert_eq!(find(31, 0).sensor_key, "accel_wr");
    assert_eq!(find(32, 0).sensor_key, "mag");
    assert!(views.iter().all(|v| !v.range_label.starts_with("range ")), "{:?}", views);
}

/// The crafted Shimmer3R dump of tests/data/java_shimmer3r_calibration_dump.txt: a record whose
/// three parts the device gave is its own; the all-0xFF one leaves its range at the defaults; the
/// dump's records are dated.
#[test]
fn a_dumps_records_are_the_devices_own_and_a_blank_one_leaves_the_defaults() {
    let text = repo_text("tests/data/java_shimmer3r_calibration_dump.txt");
    let input = |name: &str| hex(text.lines().find(|l| l.starts_with(&format!("{},", name))).unwrap().split(',').nth(1).unwrap());
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[0x30, 0x08, 0x01]);
    m.apply_config_bytes(&input("config"));
    m.apply_calibration_dump(&input("dump"));
    m.apply_inquiry(&input("inquiry"));
    let views = m.calibration_views();
    check_against_model(&m, &views);
    let own: Vec<(u16, u8)> = views.iter().filter(|v| v.own).map(|v| (v.sensor_id, v.range)).collect();
    assert!(own.contains(&(37, 0)) && own.contains(&(38, 1)), "{:?}", own);
    for v in views.iter().filter(|v| v.own) {
        assert!(v.source == RADIO_DUMP || v.source == INFOMEM, "{:?}", v);
    }
    for v in views.iter().filter(|v| !v.own) {
        assert_eq!(v.in_force.map(f64::to_bits), v.defaults.map(f64::to_bits), "{:?}", v);
    }
}
