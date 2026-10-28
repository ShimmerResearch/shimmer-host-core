//! Setting the sampling rate, beyond tests/config_write.rs: the LSM6DSV's own rate (config setup
//! byte 1, byte 7) as the Shimmer3R's sampling rate re-derives it, in low-power mode and across
//! every rate; and rates the device cannot take. Checked against the Java driver:
//! ShimmerDevice.correctSamplingRate for the rate, and SensorLSM6DSV.getGyroRateFromFreq and
//! checkLowPowerGyro for the LSM6DSV.
//!
//! One case holds the Java driver's behaviour where the library differs, and is ignored until the
//! library follows it: a rate that is not a number.
//!
//! Covered in tests/config_write.rs, against the bytes the Java driver writes for 36 rates and
//! 14 configurations: the LSM6DSV's rate ladder (each rate the first at or above the sampling
//! rate, once the rate is corrected), its power-down when neither the gyro nor the low-noise accel
//! is enabled, and every byte the change does not own left as the device holds it.
//!
//! Not covered here, as the library does not have them: enabling or disabling sensors, which in
//! the Java driver also takes the LSM6DSV out of, or into, low-power mode; and a check that an
//! existing configuration's sensor rates keep up with its sampling rate.

mod common;

use common::repo_text;
use shimmer_logandstream::configure::corrected_sampling_rate;
use shimmer_logandstream::model::DeviceModel;

/// Config setup byte 1: the LSM6DSV's rate code, for the gyro and the low-noise accel.
const LSM6DSV_RATE: usize = 7;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The recorded Shimmer3R (tests/data/config_write_devices.txt): LogAndStream v1.01.016 on an
/// SR48-8-1 board, at 51.2 Hz, its low-noise accel, gyro and mag enabled, the LSM6DSV at code 5
/// (60 Hz).
fn recorded_shimmer3r() -> DeviceModel {
    let text = repo_text("tests/data/config_write_devices.txt");
    let line = text
        .lines()
        .find(|l| l.starts_with("shimmer3r_2f31 "))
        .unwrap();
    let f: Vec<&str> = line.split_whitespace().collect();
    let mut m = DeviceModel::new();
    m.apply_hardware_version(10);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 1]);
    m.apply_config_bytes(&unhex(f[8]));
    assert_eq!(m.config[LSM6DSV_RATE], 5);
    m
}

/// The Java ladder goes from code 2 (7.5 Hz) to code 4 (30 Hz): whatever the sampling rate, the
/// LSM6DSV is never set to code 3.
#[test]
fn the_lsm6dsv_rate_ladder_never_picks_code_3() {
    let m = recorded_shimmer3r();
    for half_hz in 1..=4000 {
        let rate = half_hz as f64 / 2.0;
        let code = m.config_with_sampling_rate(rate).unwrap()[LSM6DSV_RATE];
        assert!(
            (2..=12).contains(&code) && code != 3,
            "{} Hz: {}",
            rate,
            code
        );
    }
}

/// The LSM6DSV's low-power mode is its rate code 1 (1.875 Hz): the Java driver reads the mode back
/// from the stored rate (SensorLSM6DSV.checkLowPowerGyro, in configBytesParse and after each rate
/// change) and, in it, keeps code 1 whatever the sampling rate (getGyroRateFromFreq). Out of
/// low-power mode, the rate follows the sampling rate.
#[test]
fn an_lsm6dsv_in_low_power_mode_stays_there_whatever_the_sampling_rate() {
    let mut low_power = recorded_shimmer3r();
    let mut config = low_power.config.clone();
    config[LSM6DSV_RATE] = 1;
    low_power.apply_config_bytes(&config);
    let normal = recorded_shimmer3r();

    for (rate, code) in [(1.0, 2), (51.2, 5), (512.0, 9), (2048.0, 11)] {
        let ours = low_power.config_with_sampling_rate(rate).unwrap();
        assert_eq!(ours[LSM6DSV_RATE], 1, "{} Hz in low-power mode", rate);
        let ours = normal.config_with_sampling_rate(rate).unwrap();
        assert_eq!(ours[LSM6DSV_RATE], code, "{} Hz", rate);
    }
}

/// A rate below 1 Hz is set to 1 Hz, and one above the 2048 Hz maximum to 2048 Hz, as
/// ShimmerDevice.correctSamplingRate clamps it; each sensor's rate is derived from the rate set
/// (for the LSM6DSV, code 2 at 1 Hz and code 11 at 2048 Hz).
#[test]
fn a_rate_the_device_cannot_take_is_clamped_as_the_java_driver_clamps_it() {
    let m = recorded_shimmer3r();
    for (asked, set, divider, code) in [
        (0.0, 1.0, 32768u16, 2),
        (-1.0, 1.0, 32768, 2),
        (f64::NEG_INFINITY, 1.0, 32768, 2),
        (f64::INFINITY, 2048.0, 16, 11),
        (1.0e9, 2048.0, 16, 11),
    ] {
        assert_eq!(corrected_sampling_rate(asked), set, "{} Hz", asked);
        let ours = m.config_with_sampling_rate(asked).unwrap();
        assert_eq!(ours[0..2], divider.to_le_bytes(), "{} Hz", asked);
        assert_eq!(ours[LSM6DSV_RATE], code, "{} Hz", asked);
    }
}

/// A rate that is not a number passes both of correctSamplingRate's clamps, and its rounding
/// (Java's Math.round of NaN is 0) makes it 0 Hz. The Java driver then writes the divider 32768 /
/// 0, rounded to a long and cut to two bytes, 0xFFFF, and derives the LSM6DSV's code 2 from 0 Hz
/// (ShimmerDevice.correctSamplingRate and convertSamplingRateFreqToBytes,
/// SensorLSM6DSV.getGyroRateFromFreq).
#[test]
#[ignore = "the library carries NaN through: it corrects it to NaN, not 0 Hz, and writes the \
            divider 0 and the LSM6DSV's code 12"]
fn a_rate_that_is_not_a_number_is_corrected_as_the_java_driver_corrects_it() {
    assert_eq!(corrected_sampling_rate(f64::NAN), 0.0);
    let ours = recorded_shimmer3r()
        .config_with_sampling_rate(f64::NAN)
        .unwrap();
    assert_eq!(ours[0..2], [0xFF, 0xFF]);
    assert_eq!(ours[LSM6DSV_RATE], 2);
}
