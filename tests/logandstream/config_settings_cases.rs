//! Named settings, sensors on and off, and what a configuration breaks, case by case (DEV-1256):
//! each setting's fields and options, the sensors' conflicts and the expansion power, the names,
//! the IMU rate check, and settings written to a device. The reference is the Java driver
//! (ShimmerObject.setConfigValueUsingConfigLabel and the sensor classes' setters,
//! ShimmerDevice.setSensorEnabledState); tests/logandstream/config_settings.rs checks every setting
//! and sensor against what it writes, byte for byte. Where these cases expect something else of the
//! driver, they hold the driver's behaviour.
//!
//! The devices are the recorded units' configurations (tests/data/config_write_devices.txt), on
//! the expansion boards a case needs.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::setting::Setting;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::model::{
    DeviceModel, Imu, SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LSM303_ACCEL, SENSOR_LSM303_MAG,
    SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO, SENSOR_MPU9X50_GYRO,
};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, GET_INFOMEM_COMMAND, INQUIRY_COMMAND, SET_INFOMEM_COMMAND,
};
use shimmer_host_core::logandstream::settings::DEFAULT_TRIAL_NAME;

const START_MS: u64 = 1790960000000;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A recorded configuration (tests/data/config_write_devices.txt), on `board` if given.
fn recorded(name: &str, board: Option<[u8; 3]>) -> Configuration {
    let text = repo_text("tests/data/config_write_devices.txt");
    let line = text
        .lines()
        .find(|l| l.split_whitespace().next() == Some(name))
        .unwrap();
    let f: Vec<&str> = line.split_whitespace().collect();
    let n = |i: usize| f[i].parse::<u8>().unwrap();
    let board = board.unwrap_or([n(5), n(6), n(7)]);
    Configuration::for_device(n(1), (n(2) as u16, n(3), n(4)), board, &unhex(f[8])).unwrap()
}

/// The recorded Shimmer3R (LogAndStream v1.01.016, SR48-8-1 GSR+): low-noise accel, gyro, mag
/// and battery on, at 51.2 Hz.
fn shimmer3r() -> Configuration {
    recorded("shimmer3r_2f31", None)
}

/// The recorded Shimmer3 (LogAndStream v1.01.003, SR48-4-2 GSR+, the newer sensors).
fn shimmer3() -> Configuration {
    recorded("shimmer3_3e36", None)
}

/// The same bytes with some of them replaced.
fn with_bytes(config: &Configuration, bytes: &[(usize, u8)]) -> Configuration {
    let mut b = config.bytes().to_vec();
    for &(at, value) in bytes {
        b[at] = value;
    }
    let d = config.device();
    Configuration::for_device(
        d.hardware_version,
        d.firmware_version,
        d.expansion_board,
        &b,
    )
    .unwrap()
}

fn options(config: &Configuration, key: &str) -> Vec<(i64, &'static str)> {
    let s = config.settings().into_iter().find(|s| s.key == key);
    s.unwrap_or_else(|| panic!("no setting {}", key))
        .options
        .to_vec()
}

fn values(config: &Configuration, key: &str) -> Vec<i64> {
    let mut v: Vec<i64> = options(config, key).iter().map(|o| o.0).collect();
    v.sort();
    v
}

/// The bytes that differ.
fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// Every configuration the cases use: each platform, each sensor generation and board.
fn every_configuration() -> Vec<Configuration> {
    let mut all = vec![
        shimmer3r(),
        recorded("shimmer3r_altparts", None),
        recorded("shimmer3r_2f31", Some([48, 8, 2])), // a BMP581
        recorded("shimmer3r_2f31", Some([47, 8, 1])), // ExG
        recorded("shimmer3r_2f31", Some([49, 4, 0])), // bridge amplifier
        shimmer3(),
        recorded("shimmer3_older", None),
        recorded("shimmer3_exg", None),
        recorded("shimmer3_3e36", Some([49, 4, 0])),
        recorded("shimmer3_3e36", Some([38, 4, 0])), // Proto3 Deluxe
    ];
    // And each in the wide-range accel's low-power mode, whose rates differ.
    for i in 0..all.len() {
        let mut low_power = with_bytes(&all[i], &[]);
        low_power.set("wr_accel_low_power", 1).unwrap();
        all.push(low_power);
    }
    all
}

// --- Options --------------------------------------------------------------------------------

/// Every option list: no value twice (one option would be unreachable), every label set and
/// trimmed, every value a byte's.
#[test]
fn every_setting_s_options_are_distinct_labelled_and_fit_their_byte() {
    for config in every_configuration() {
        for s in config.settings() {
            let mut seen: Vec<i64> = Vec::new();
            for &(value, label) in s.options {
                assert!(!seen.contains(&value), "{}: {} twice", s.key, value);
                seen.push(value);
                assert!((0..=255).contains(&value), "{}: {}", s.key, value);
                assert!(
                    !label.is_empty() && label.trim() == label,
                    "{}: {:?}",
                    s.key,
                    label
                );
            }
        }
    }
}

/// Every option of every setting is taken, and read back; a part's single range is read-only,
/// and so is single touch start, which reads what the bytes hold.
#[test]
fn every_option_of_every_setting_is_taken_and_read_back() {
    for config in every_configuration() {
        for s in not_exg(config.settings()) {
            for &(value, _) in s.options {
                let mut c = with_bytes(&config, &[]);
                if s.read_only.is_some() {
                    if s.options.len() == 1 {
                        assert_eq!(c.get(s.key), Some(value), "{}", s.key);
                    }
                    assert!(c.set(s.key, value).is_err(), "{}", s.key);
                    continue;
                }
                c.set(s.key, value).unwrap();
                // The LSM303DLHC's 1.620 kHz becomes code 9 in low-power mode
                // (setLSM303DigitalAccelRate).
                let dlhc = c.device().imu == Imu::Shimmer3;
                let low_power = c.get("wr_accel_low_power") == Some(1);
                let expected = match s.key {
                    "wr_accel_rate" if dlhc && low_power && value == 8 => 9,
                    _ => value,
                };
                // The expansion power follows the sensors (checkIfInternalExpBrdPowerIsNeeded).
                if s.key != "internal_exp_power" {
                    assert_eq!(c.get(s.key), Some(expected), "{} = {}", s.key, value);
                }
            }
        }
    }
}

/// The ranges a host offers are the Java driver's: the wide-range accel's four, the gyro's six on
/// a Shimmer3R's LSM6DSV and four on a Shimmer3's MPU9x50, the GSR's four and auto-range.
#[test]
fn the_ranges_offered_are_the_java_driver_s() {
    for config in [shimmer3r(), shimmer3(), recorded("shimmer3_older", None)] {
        assert_eq!(values(&config, "wr_accel_range"), [0, 1, 2, 3]);
    }
    for config in [shimmer3r(), shimmer3()] {
        assert_eq!(values(&config, "gsr_range"), [0, 1, 2, 3, 4]);
        assert_eq!(options(&config, "gsr_range")[4], (4, "Auto Range"));
        assert_eq!(
            options(&config, "gsr_range")[0].1,
            "8k\u{2126} to 63k\u{2126}"
        );
    }
    assert_eq!(values(&shimmer3r(), "gyro_range"), [0, 1, 2, 3, 4, 5]);
    assert_eq!(values(&shimmer3(), "gyro_range"), [0, 1, 2, 3]);
    // The LSM303AH's range codes are not in range order.
    let ah: Vec<i64> = options(&shimmer3(), "wr_accel_range")
        .iter()
        .map(|o| o.0)
        .collect();
    assert_eq!(ah, [0, 2, 3, 1]);
    assert_eq!(options(&shimmer3(), "wr_accel_range")[3], (1, "± 16g"));
    // A Shimmer3R's wide-range accel, gyro and GSR range: each value taken.
    let mut config = shimmer3r();
    for range in 0..4 {
        config.set("wr_accel_range", range).unwrap();
        assert_eq!(config.get("wr_accel_range"), Some(range));
    }
    for range in 0..6 {
        config.set("gyro_range", range).unwrap();
        assert_eq!(config.get("gyro_range"), Some(range));
    }
    for range in 0..5 {
        config.set("gsr_range", range).unwrap();
        assert_eq!(config.get("gsr_range"), Some(range));
    }
}

/// The driver's option lists as they are: the LSM303AH's low-power rates are codes 8-15, the
/// LSM6DSV's rates stop at the 13 the driver labels, the baud rates start with the default, and
/// the parts with one range offer it.
#[test]
fn the_option_lists_keep_the_java_driver_s_oddities() {
    let mut ah = shimmer3();
    ah.set("wr_accel_low_power", 1).unwrap();
    let low_power: Vec<i64> = options(&ah, "wr_accel_rate").iter().map(|o| o.0).collect();
    assert_eq!(low_power, [0, 8, 9, 10, 11, 12, 13, 14, 15]);

    let rates = options(&shimmer3r(), "imu_rate");
    assert_eq!(rates.len(), 13);
    assert_eq!(rates[12], (12, "7680.0Hz"));

    let baud = options(&shimmer3(), "bluetooth_baud_rate");
    assert_eq!(&baud[..2], [(0, "115200"), (1, "1200")]);

    let altparts = recorded("shimmer3r_altparts", None);
    for (config, key, option) in [
        (&altparts, "alt_accel_range", (0, "+/- 200g")),
        (&altparts, "mag_range", (0, "+/- 49.152Ga")),
        (&shimmer3(), "mag_range", (0, "+/- 49.152Ga")),
    ] {
        assert_eq!(options(config, key), [option], "{}", key);
        let s = config
            .settings()
            .into_iter()
            .find(|s| s.key == key)
            .unwrap();
        assert!(s.read_only.is_some(), "{}", key);
        assert_eq!(config.get(key), Some(0));
    }
}

// --- Fields -----------------------------------------------------------------------------------

/// Each setting's field, as ConfigByteLayoutShimmer3 places it: on bytes otherwise zero, the
/// field and nothing else.
#[test]
fn each_setting_writes_its_own_field() {
    let zero = |config: Configuration| {
        let zeros: Vec<(usize, u8)> = (6..10).chain(128..133).map(|i| (i, 0)).collect();
        with_bytes(&config, &zeros)
    };
    let r3 = || zero(recorded("shimmer3r_altparts", None));
    // The configuration, the setting and its value, and the bytes then.
    type Case = (Configuration, &'static str, i64, &'static [(usize, u8)]);
    let cases: [Case; 13] = [
        (r3(), "wr_accel_rate", 9, &[(6, 0x90)]),
        (r3(), "wr_accel_range", 3, &[(6, 0x0C)]),
        // Low-power mode sets bit 1 and clears high-resolution mode, bit 0; the accel is off,
        // so its rate is power-down.
        (r3(), "wr_accel_low_power", 1, &[(6, 0x02)]),
        (r3(), "wr_accel_low_power", 0, &[(6, 0x01)]),
        (r3(), "imu_rate", 12, &[(7, 12)]),
        (r3(), "mag_rate", 3, &[(8, 0x0C), (131, 0)]),
        (r3(), "alt_mag_range", 3, &[(8, 0x60)]),
        (r3(), "gyro_range", 5, &[(8, 0x01), (130, 0x04)]),
        (r3(), "accel_ln_range", 3, &[(9, 0xC0)]),
        (r3(), "alt_accel_rate", 3, &[(130, 0xC0)]),
        (r3(), "alt_mag_rate", 0x3A, &[(131, 0x3A), (130, 0)]),
        (
            zero(recorded("shimmer3r_2f31", Some([48, 8, 2]))),
            "pressure_resolution",
            7,
            &[(9, 0x30), (130, 0x01)],
        ),
        (
            zero(recorded("shimmer3_older", None)),
            "mag_range",
            7,
            &[(8, 0xE0)],
        ),
    ];
    for (mut config, key, value, expected) in cases {
        let held = config.bytes().to_vec();
        config.set(key, value).unwrap();
        for &(at, byte) in expected {
            assert_eq!(config.bytes()[at], byte, "{} = {}: byte {}", key, value, at);
        }
        for i in changed(&held, config.bytes()) {
            assert!(
                expected.iter().any(|&(at, _)| at == i) || calibration_block(key).contains(&i),
                "{} = {}: byte {} changed",
                key,
                value,
                i
            );
        }
        assert_eq!(config.get(key), Some(value), "{}", key);
    }
}

/// Values a setting does not take are refused and change nothing: a range past the part's, the
/// Shimmer3R gyro's range 5 on a Shimmer3's MPU9x50 (whose range field has no third bit; config
/// setup byte 4 is the motion-processing library's there), and an LIS3MDL rate that is not one of
/// its codes, so nothing spills into the bits beside it.
#[test]
fn a_value_a_setting_does_not_take_is_refused_and_changes_nothing() {
    for (mut config, key, value) in [
        (shimmer3r(), "wr_accel_range", 4),
        (shimmer3r(), "wr_accel_range", -1),
        (shimmer3r(), "gyro_range", 6),
        (shimmer3r(), "gyro_range", -1),
        (shimmer3(), "gyro_range", 5),
        (recorded("shimmer3r_altparts", None), "alt_mag_range", 4),
        (recorded("shimmer3r_altparts", None), "alt_mag_rate", 0xFF),
        (shimmer3r(), "imu_rate", 0xA5),
        (shimmer3r(), "pressure_resolution", 7),
        (shimmer3r(), "no_such_setting", 0),
    ] {
        let held = config.bytes().to_vec();
        assert!(config.set(key, value).is_err(), "{} = {}", key, value);
        assert_eq!(config.bytes(), held, "{} = {}", key, value);
    }
}

/// A setting edits its field in the byte it shares: config setup byte 3 keeps the bits a change
/// of the GSR range does not own, and a bit of config setup byte 0 the others.
#[test]
fn a_setting_keeps_the_other_bits_of_its_byte() {
    // GSR on, the expansion power on, and the MPU9x50 accel's range bits set.
    let mut config = with_bytes(&shimmer3(), &[(3, 0xE4), (9, 0xC1)]);
    config.set("gsr_range", 3).unwrap();
    assert_eq!(config.bytes()[9], 0b1100_0111);

    let mut config = with_bytes(&shimmer3r(), &[(6, 0xFF)]);
    config.set("wr_accel_range", 0).unwrap();
    assert_eq!(config.bytes()[6], 0b1111_0011, "only bits 2-3 cleared");

    // ConfigSetupByte4's bit 1, which only the firmware uses, stays.
    let mut config = with_bytes(&shimmer3r(), &[(130, 0x02)]);
    config.set("wr_accel_low_power", 0).unwrap();
    assert_eq!(config.bytes()[130] & 0x02, 0x02);
}

/// One field changed changes only its byte, and the calibration blocks stay as they are through a
/// change of the names.
#[test]
fn a_setting_changes_only_its_own_bytes() {
    let held = shimmer3r().bytes().to_vec();
    let mut config = shimmer3r();
    config.set("wr_accel_rate", 4).unwrap();
    assert_eq!(changed(&held, config.bytes()), [6]);

    let mut config = shimmer3r();
    config.set_text("device_name", "AB").unwrap();
    let names = changed(&held, config.bytes());
    assert!(!names.is_empty() && names.iter().all(|i| (187..199).contains(i)));

    config.set_text("trial_name", "RENAMED").unwrap();
    assert_eq!(config.bytes()[34..118], held[34..118]);
    assert_eq!(config.bytes()[133..175], held[133..175]);
}

/// The SD, trial and time fields where the firmware has them: the names at 187 and 199, the
/// configuration time at 211-214 (most significant first), the trial ID and number of Shimmers
/// at 215 and 216, the experiment settings at 217 and 218, and the estimated and maximum
/// durations at 220-221 and 222-223, most significant first.
#[test]
fn the_sd_and_trial_settings_are_where_the_firmware_has_them() {
    for mut config in [shimmer3(), shimmer3r()] {
        config.set("configuration_time", 0x1234_ABCD).unwrap();
        config.set("trial_id", 9).unwrap();
        config.set("number_of_shimmers", 5).unwrap();
        config.set("estimated_experiment_length", 0x1234).unwrap();
        config.set("maximum_experiment_length", 0x5678).unwrap();
        config.set_text("device_name", "DevX").unwrap();
        config.set_text("trial_name", "Trial9").unwrap();
        let b = config.bytes();
        assert_eq!(b[211..215], [0x12, 0x34, 0xAB, 0xCD]);
        assert_eq!(b[215..217], [9, 5]);
        assert_eq!(b[220..224], [0x12, 0x34, 0x56, 0x78]);
        assert_eq!(&b[187..191], b"DevX");
        assert_eq!(&b[199..205], b"Trial9");
        assert_eq!(config.get("configuration_time"), Some(0x1234_ABCD));
        assert_eq!(config.get("estimated_experiment_length"), Some(0x1234));
        assert_eq!(config.get("maximum_experiment_length"), Some(0x5678));

        // The experiment settings' bits: bytes 217 and 218 cleared first.
        let mut config = with_bytes(&config, &[(217, 0), (218, 0)]);
        for (key, at, bit) in [
            ("button_start", 217, 0x20),
            ("rtc_error_leds", 217, 0x10),
            ("bluetooth_disabled", 217, 0x08),
            ("sd_error_leds", 217, 0x01),
            ("low_power_autostop", 218, 0x01),
        ] {
            config.set(key, 1).unwrap();
            assert_eq!(config.bytes()[at] & bit, bit, "{}", key);
            assert_eq!(config.get(key), Some(1), "{}", key);
        }
        assert_eq!(config.bytes()[217], 0x39);
        assert_eq!(config.bytes()[218], 0x01);
    }
}

/// Single touch start, byte 218 bit 7, is deprecated: no LogAndStream release is built with it
/// (`IS_SUPPORTED_SINGLE_TOUCH` is 0), and the firmware clears the bit on every configuration it
/// takes (`ShimConfig_checkAndCorrectConfig`). So it is offered, read as the bytes hold it, and
/// not set, with a reason that says it is deprecated. The Java driver still sets it
/// (tests/logandstream/config_settings.rs keeps its value beside this).
#[test]
fn single_touch_start_is_read_and_not_set_because_it_is_deprecated() {
    for config in [shimmer3(), shimmer3r()] {
        let setting = config
            .settings()
            .into_iter()
            .find(|s| s.key == "single_touch")
            .expect("offered");
        let why = setting.read_only.expect("read-only");
        assert!(why.to_lowercase().contains("deprecated"), "{}", why);

        for stored in [0x00, 0x80, 0x91] {
            let mut held = with_bytes(&config, &[(218, stored)]);
            assert_eq!(held.get("single_touch"), Some((stored >> 7) as i64));
            for value in [0, 1] {
                let refused = held.set("single_touch", value).unwrap_err();
                assert!(refused.contains("deprecated"), "{}", refused);
            }
            assert_eq!(held.bytes()[218], stored, "left as stored");
        }
    }
}

/// The TCXO, byte 218 bit 4, is not offered at all: no LogAndStream build supports one
/// (`IS_SUPPORTED_TCXO`), and the firmware clears the bit on every configuration it takes, as
/// `apply_tcxo_rule` does before a write. The Java driver still sets it
/// (tests/logandstream/config_settings.rs keeps what it writes beside this).
#[test]
fn the_tcxo_is_not_a_setting_because_no_firmware_build_supports_one() {
    for config in [shimmer3(), shimmer3r()] {
        for stored in [0x00, 0x10] {
            let mut held = with_bytes(&config, &[(218, stored)]);
            assert!(!held.settings().iter().any(|s| s.key == "tcxo"));
            assert_eq!(held.get("tcxo"), None);
            for value in [0, 1] {
                assert_eq!(held.set("tcxo", value), Err("no setting tcxo".to_string()));
            }
            assert_eq!(held.bytes()[218], stored, "left as stored");
            let cleared = held.apply_tcxo_rule();
            assert_eq!(cleared.is_empty(), stored == 0);
            assert_eq!(
                held.bytes()[218],
                0x00,
                "cleared before a write, as the firmware does"
            );
        }
    }
}

/// The settings other than the ExG chips'. Those are checked against the Java driver in
/// tests/logandstream/config_write_exg.rs: its ExG setters regenerate a chip's registers, so one
/// set as it reads can change the chip's other bits (RESP2's, for one), and a resolution set with
/// no ExG channel on has no bits to hold it.
fn not_exg(settings: Vec<&'static Setting>) -> impl Iterator<Item = &'static Setting> {
    settings.into_iter().filter(|s| !s.key.starts_with("exg_"))
}

/// The calibration block a range setting writes with the device's calibration for the range now
/// in use, as the Java driver does, and as it does not for a Shimmer3's mag
/// (tests/logandstream/config_settings.rs checks it against the driver); empty for any other
/// setting. The bytes may not hold that calibration yet: a block never written reads as the
/// range's default.
fn calibration_block(key: &str) -> std::ops::Range<usize> {
    match key {
        "accel_ln_range" => 34..55,
        "gyro_range" => 55..76,
        "mag_range" => 76..97,
        "wr_accel_range" => 97..118,
        "alt_mag_range" => 154..175,
        _ => 0..0,
    }
}

/// The whole configuration's settings round-trip: set, read back, and set as read changes no byte
/// outside the setting's calibration block.
#[test]
fn every_setting_set_as_it_reads_changes_nothing() {
    for config in every_configuration() {
        for s in not_exg(config.settings()) {
            let mut c = with_bytes(&config, &[]);
            let held = c.bytes().to_vec();
            if s.read_only.is_some() {
                continue;
            }
            if s.text {
                let name = c.get_text(s.key).unwrap();
                c.set_text(s.key, &name).unwrap();
            } else {
                let value = c.get(s.key).unwrap();
                if s.options.is_empty() || s.options.iter().any(|o| o.0 == value) {
                    c.set(s.key, value).unwrap();
                }
            }
            let block = calibration_block(s.key);
            for i in changed(&held, c.bytes()) {
                assert!(block.contains(&i), "{}: byte {} changed", s.key, i);
            }
        }
    }
}

/// The settings of a configuration with every field set, read as the bytes hold them.
#[test]
fn each_setting_reads_the_value_its_bytes_hold() {
    let config = with_bytes(
        &recorded("shimmer3r_altparts", None),
        &[
            (0, 32),
            (1, 0),
            (6, 0x90),
            (7, 7),
            (9, 0x10),
            (130, 0x01),
            (131, 0x3A),
            (211, 0x5F),
            (212, 0x0A),
            (213, 0x0B),
            (214, 0x0C),
            (220, 0x01),
            (221, 0x02),
            (222, 0x03),
            (223, 0x04),
        ],
    );
    assert_eq!(config.sampling_rate(), 1024.0);
    assert_eq!(config.get("wr_accel_rate"), Some(9));
    assert_eq!(config.get("imu_rate"), Some(7));
    // The pressure resolution's third bit in config setup byte 4.
    assert_eq!(config.get("pressure_resolution"), Some(5));
    assert_eq!(config.get("alt_mag_rate"), Some(0x3A));
    assert_eq!(config.get("configuration_time"), Some(0x5F0A_0B0C));
    assert_eq!(config.get("estimated_experiment_length"), Some(0x0102));
    assert_eq!(config.get("maximum_experiment_length"), Some(0x0304));
    assert_eq!(
        config.get_text("device_name").as_deref(),
        Some("Shimmer_2F31")
    );
    assert_eq!(
        config.get_text("trial_name").as_deref(),
        Some("DefaultTrial")
    );
    assert_eq!(config.get("device_name"), None, "text");
}

/// The numbers as the driver's setters correct them: each duration and count kept to its field,
/// the estimated duration and the number of Shimmers at least 1.
#[test]
fn the_numbers_are_corrected_as_the_java_driver_corrects_them() {
    let mut config = shimmer3r();
    for (key, value, expected) in [
        ("estimated_experiment_length", 0xBEEF, 0xBEEF),
        ("estimated_experiment_length", 65536, 65535),
        ("estimated_experiment_length", 0, 1),
        ("maximum_experiment_length", 0, 0),
        ("maximum_experiment_length", -5, 1),
        ("trial_id", 256, 255),
        ("trial_id", -1, 1),
        ("number_of_shimmers", 0, 1),
        ("configuration_time", 0x7FAB_CDEF, 0x7FAB_CDEF),
    ] {
        config.set(key, value).unwrap();
        assert_eq!(config.get(key), Some(expected), "{} = {}", key, value);
    }
    assert!(config.set("configuration_time", 1 << 32).is_err());
}

// --- Names ------------------------------------------------------------------------------------

#[test]
fn a_name_is_cut_to_its_field_and_padded_with_0xff() {
    let mut config = shimmer3();
    config
        .set_text("device_name", "ThisNameIsWayTooLong")
        .unwrap();
    assert_eq!(&config.bytes()[187..199], b"ThisNameIsWa");
    config.set_text("device_name", "AB").unwrap();
    assert_eq!(&config.bytes()[187..189], b"AB");
    assert!(config.bytes()[189..199].iter().all(|&b| b == 0xFF));
    assert_eq!(config.get_text("device_name").as_deref(), Some("AB"));
}

/// ShimmerDevice.setShimmerUserAssignedName and setTrialNameAndCheck: the characters a name may
/// not have are dropped; a device name may not start with a digit, and an empty one is the
/// device's MAC name; a trial name over 12 characters is cut to 11, and an empty one is the
/// default.
#[test]
fn the_names_are_checked_as_the_java_driver_checks_them() {
    let mut config = shimmer3r();
    for (name, expected) in [
        ("NODE-07", "NODE07"),
        ("1abc", "S1abc"),
        ("a b-c!", "abc"),
        ("", "Shimmer_2F31"),
    ] {
        config.set_text("device_name", name).unwrap();
        assert_eq!(
            config.get_text("device_name").as_deref(),
            Some(expected),
            "{:?}",
            name
        );
    }
    assert!(config.set_text("device_name", "!!!").is_err());
    for (name, expected) in [
        ("TRIAL-9", "TRIAL9"),
        ("ABCDEFGHIJKL", "ABCDEFGHIJKL"),
        ("ABCDEFGHIJKLM", "ABCDEFGHIJK"),
        ("!!!", DEFAULT_TRIAL_NAME),
    ] {
        config.set_text("trial_name", name).unwrap();
        assert_eq!(
            config.get_text("trial_name").as_deref(),
            Some(expected),
            "{:?}",
            name
        );
    }
}

/// configBytesParse reads a name as printable ASCII up to the first byte that is not.
#[test]
fn a_name_is_read_up_to_its_first_unprintable_byte() {
    let name = |bytes: &[u8]| {
        let at: Vec<(usize, u8)> = bytes
            .iter()
            .enumerate()
            .map(|(i, &b)| (187 + i, b))
            .collect();
        with_bytes(&shimmer3(), &at)
            .get_text("device_name")
            .unwrap()
    };
    assert_eq!(name(b"ABCDEFGHIJKL"), "ABCDEFGHIJKL");
    assert_eq!(name(&[b'A', b'B', 0xFF, 0xFF]), "AB");
    assert_eq!(name(&[b'A', b'B', 0x00, b'C']), "AB");
}

// --- Sensors ----------------------------------------------------------------------------------

/// The Shimmer3R's LSM6DSV takes the gyro's defaults (SensorLSM6DSV.setDefaultLSM6DSVGyroSensor
/// Config): on, out of low-power mode at the rate the sampling rate needs; off, power-down once
/// the low-noise accel is off too. Off while the accel stays on, it keeps the rate the sampling
/// rate needs, where the driver puts it in low-power mode, 1.875 Hz, a rate firmware before
/// LogAndStream v1.01.014 streams as is and later firmware raises
/// (ShimConfig_checkAndCorrectConfig).
#[test]
fn the_gyro_on_and_off_sets_the_lsm6dsv_rate() {
    let none = recorded("shimmer3r_2f31_none", None);
    let mut config = with_bytes(&none, &[]);
    config.set_sensor_enabled("gyro", true).unwrap();
    assert_eq!(config.get("imu_rate"), Some(5), "60 Hz for 51.2 Hz");
    let mut fast = with_bytes(&none, &[]);
    fast.set_sampling_rate(102.4);
    fast.set_sensor_enabled("gyro", true).unwrap();
    assert_eq!(fast.get("imu_rate"), Some(6), "120 Hz for 102.4 Hz");

    let mut config = shimmer3r();
    config.set_sensor_enabled("gyro", false).unwrap();
    assert_eq!(
        config.get("imu_rate"),
        Some(5),
        "the accel is on: 60 Hz for 51.2 Hz, not the driver's 1.875 Hz"
    );
    config.set_sensor_enabled("gyro", true).unwrap();
    assert_eq!(config.get("imu_rate"), Some(5));
    config.set_sensor_enabled("accel_ln", false).unwrap();
    config.set_sensor_enabled("gyro", false).unwrap();
    assert_eq!(config.get("imu_rate"), Some(0), "power-down: neither is on");
}

/// The low-noise accel turned on while the gyro is off takes the LSM6DSV rate the sampling rate
/// needs, as the two share it: the driver leaves the rate as it stands, power-down or the gyro's
/// low-power 1.875 Hz included, which firmware before LogAndStream v1.01.014 runs as is. With the
/// gyro on the rate is the gyro's, and stands.
#[test]
fn the_ln_accel_turned_on_alone_takes_the_lsm6dsv_rate_the_sampling_rate_needs() {
    for (rate, held, code) in [(51.2, 0, 5), (204.8, 1, 7), (8.0, 9, 4)] {
        let mut none = recorded("shimmer3r_2f31_none", None);
        none.set_sampling_rate(rate);
        let mut config = with_bytes(&none, &[(7, held)]);
        config.set_sensor_enabled("accel_ln", true).unwrap();
        assert_eq!(config.get("imu_rate"), Some(code), "{} Hz from code {}", rate, held);
    }
    let mut config = shimmer3r();
    config.set_sensor_enabled("accel_ln", false).unwrap();
    config.set("imu_rate", 1).unwrap();
    config.set_sensor_enabled("accel_ln", true).unwrap();
    assert_eq!(config.get("imu_rate"), Some(1), "the gyro's, with the gyro on");
}

/// The Shimmer3R's LIS2DW12 in a low-power mode takes the slowest rate that keeps up with the
/// sampling rate, as the firmware corrects it (ShimConfig_lis2dw12OdrForFreq), up to 200 Hz, the
/// most those modes give: put in the mode, and when the sampling rate changes in it. The driver
/// sets code 1, 1.6 Hz in those modes, whatever the sampling rate, which the firmware raises from
/// LogAndStream v1.01.014 and earlier firmware runs as is. Out of them, the driver's ladder.
#[test]
fn a_low_power_lis2dw12_takes_the_slowest_rate_that_keeps_up() {
    let cases = [
        (1.0, 1),
        (1.6, 1),
        (2.0, 2),
        (8.0, 2),
        (16.0, 3),
        (32.0, 4),
        (51.2, 5),
        (64.0, 5),
        (128.0, 6),
        (512.0, 6),
        (1024.0, 6),
    ];
    for (rate, code) in cases {
        let mut c = recorded("shimmer3r_2f31_none", None);
        c.set_sampling_rate(rate);
        c.set_sensor_enabled("accel_wr", true).unwrap();
        c.set("wr_accel_low_power", 1).unwrap();
        assert_eq!(c.get("wr_accel_rate"), Some(code), "{} Hz: put in low-power mode", rate);
        let mut moved = recorded("shimmer3r_2f31_none", None);
        moved.set_sensor_enabled("accel_wr", true).unwrap();
        moved.set("wr_accel_low_power", 1).unwrap();
        moved.set_sampling_rate(rate);
        assert_eq!(moved.get("wr_accel_rate"), Some(code), "{} Hz: set in low-power mode", rate);
    }
    // Off, power-down in either mode.
    let mut off = recorded("shimmer3r_2f31_none", None);
    off.set("wr_accel_low_power", 1).unwrap();
    off.set_sampling_rate(51.2);
    assert_eq!(off.get("wr_accel_rate"), Some(0));
}

/// A Shimmer3 LSM303AH's power mode is set before its rate. Neither order is refused, but the
/// mode set last re-derives the rate from the sampling rate, as the driver's setLowPowerAccelWR
/// does for every part, so a rate set first does not stay.
#[test]
fn an_lsm303ah_power_mode_is_set_before_its_rate() {
    let mut mode_first = shimmer3();
    assert_eq!(mode_first.get("wr_accel_low_power"), Some(0));
    mode_first.set("wr_accel_low_power", 1).unwrap();
    mode_first.set("wr_accel_rate", 12).unwrap();
    assert_eq!(mode_first.get("wr_accel_rate"), Some(12));
    assert_eq!(mode_first.get("wr_accel_low_power"), Some(1));

    // The rate first: it takes its mode, and the mode set after it re-derives the rate, here
    // power-down as the accel is off.
    let mut rate_first = shimmer3();
    rate_first.set("wr_accel_rate", 12).unwrap();
    assert_eq!(rate_first.get("wr_accel_low_power"), Some(1));
    let mut derived = shimmer3();
    derived.set("wr_accel_low_power", 1).unwrap();
    rate_first.set("wr_accel_low_power", 1).unwrap();
    assert_eq!(rate_first.get("wr_accel_rate"), derived.get("wr_accel_rate"));
    assert_ne!(rate_first.get("wr_accel_rate"), Some(12));
}

/// A Shimmer3's LSM303AH rate code that only the other power mode has puts the part in that mode:
/// the firmware's LSM303AHTR_accelInit runs codes 1-7 as high-resolution rates and 11-15 as
/// low-power ones whatever the low-power bit holds. The driver writes the current mode's fastest
/// instead (SensorLSM303AH.setLSM303DigitalAccelRate). Codes 8-10, which both modes have, keep the
/// mode: out of low-power mode they are 1600, 3200 and 6400 Hz.
#[test]
fn an_lsm303ah_rate_of_the_other_power_mode_takes_that_mode() {
    let mut c = shimmer3();
    assert_eq!(c.device().imu, Imu::Shimmer3NewImu);
    assert_eq!(c.get("wr_accel_low_power"), Some(0));
    c.set("wr_accel_rate", 11).unwrap();
    assert_eq!(c.get("wr_accel_low_power"), Some(1));
    assert_eq!(c.get("wr_accel_rate"), Some(11));
    assert_eq!(c.bytes()[6] & 0x03, 0x02, "low power on, high resolution off");
    c.set("wr_accel_rate", 9).unwrap();
    assert_eq!(c.get("wr_accel_low_power"), Some(1), "9 is in both: the mode stays");
    c.set("wr_accel_rate", 3).unwrap();
    assert_eq!(c.get("wr_accel_low_power"), Some(0));
    assert_eq!(c.get("wr_accel_rate"), Some(3));
    assert_eq!(c.bytes()[6] & 0x03, 0x01, "high resolution on, low power off");
    c.set("wr_accel_rate", 10).unwrap();
    assert_eq!(c.get("wr_accel_low_power"), Some(0), "10 is in both: the mode stays");

    // Neither the older LSM303DLHC nor the Shimmer3R's LIS2DW12 changes mode: each part runs a
    // code of the other mode as the driver corrects it.
    let mut older = recorded("shimmer3_older", None);
    older.set("wr_accel_rate", 8).unwrap();
    assert_eq!(older.get("wr_accel_low_power"), Some(0));
    let mut r3 = shimmer3r();
    r3.set("wr_accel_low_power", 1).unwrap();
    r3.set("wr_accel_rate", 9).unwrap();
    assert_eq!(r3.get("wr_accel_low_power"), Some(1));
}

/// The low-noise accel turned off while the gyro is off leaves the LSM6DSV powered down, as the
/// gyro turned off last does: the rate its turning on set does not stay behind.
#[test]
fn the_ln_accel_turned_off_with_the_gyro_off_powers_the_lsm6dsv_down() {
    let none = recorded("shimmer3r_2f31_none", None);
    let mut config = with_bytes(&none, &[(7, 0)]);
    assert_eq!(config.get("imu_rate"), Some(0));
    config.set_sensor_enabled("accel_ln", true).unwrap();
    assert_eq!(config.get("imu_rate"), Some(5));
    config.set_sensor_enabled("accel_ln", false).unwrap();
    assert_eq!(config.get("imu_rate"), Some(0), "power-down: neither is on");
}

/// SensorLSM6DSV.getGyroRateFromFreq's ladder skips code 3 (12 Hz): whatever the sampling rate, a
/// gyro turned on never gets it.
#[test]
fn a_gyro_turned_on_never_gets_the_lsm6dsv_s_code_3() {
    for half_hz in 2..=4096 {
        let mut config = recorded("shimmer3r_2f31_none", None);
        config.set_sampling_rate(half_hz as f64 / 2.0);
        config.set_sensor_enabled("gyro", true).unwrap();
        let code = config.get("imu_rate").unwrap();
        assert!(
            code != 3 && (2..=12).contains(&code),
            "{} Hz: {}",
            half_hz / 2,
            code
        );
    }
}

/// The conflicts as each sensor's SensorDetailsRef lists them: GSR with the internal ADC it reads
/// (Int A1 on a Shimmer3, labelled A3 on a Shimmer3R) and Int A14 (A2), the bridge amplifier and
/// its resistance amplifier, and the ExG; the bridge amplifier with Int A12 and A13 (A0, A1),
/// A14, GSR and the ExG; the ExG with every internal ADC. The driver lists more than a table of
/// shared inputs would: the bridge amplifier's two probes conflict, and a PPG conflicts with the
/// ExG, which does not list it back. A pair is found whichever of the two lists it.
#[test]
fn the_conflicts_are_the_java_driver_s() {
    // Sensors on together, whatever board: their bits in bytes 3-5 and 31.
    let bits = |sensors: &[&str]| -> Configuration {
        let mut b = [0u8; 3];
        let mut derived = 0u8;
        for s in sensors {
            match *s {
                "gsr" => b[0] |= 0x04,
                "int_exp_adc_a1" => b[1] |= 0x04,
                "int_exp_adc_a12" => b[1] |= 0x02,
                "int_exp_adc_a13" => b[1] |= 0x01,
                "int_exp_adc_a14" => b[2] |= 0x80,
                "bridge_amp" => b[1] |= 0x80,
                "resistance_amp" => {
                    b[1] |= 0x04;
                    derived |= 0x01
                }
                "skin_temperature_probe" => {
                    b[1] |= 0x04;
                    derived |= 0x02
                }
                "ppg" => {
                    b[1] |= 0x01;
                    derived |= 0x04
                }
                "exg_custom" => b[0] |= 0x18,
                _ => unreachable!(),
            }
        }
        with_bytes(
            &shimmer3(),
            &[(3, b[0]), (4, b[1]), (5, b[2]), (9, 0x09), (31, derived)],
        )
    };
    let conflict = |a: &str, b: &str| {
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        format!("{} and {} are both on, and conflict", a, b)
    };
    for (a, b) in [
        ("gsr", "int_exp_adc_a1"),
        ("gsr", "int_exp_adc_a14"),
        ("gsr", "bridge_amp"),
        ("gsr", "exg_custom"),
        ("bridge_amp", "int_exp_adc_a12"),
        ("bridge_amp", "int_exp_adc_a13"),
        ("bridge_amp", "int_exp_adc_a14"),
        ("bridge_amp", "exg_custom"),
        ("exg_custom", "int_exp_adc_a1"),
        ("exg_custom", "int_exp_adc_a12"),
        ("exg_custom", "int_exp_adc_a13"),
        ("exg_custom", "int_exp_adc_a14"),
        ("resistance_amp", "skin_temperature_probe"),
        ("ppg", "exg_custom"),
        ("gsr", "resistance_amp"),
    ] {
        let problems = bits(&[a, b]).problems();
        assert!(
            problems.contains(&conflict(a, b)),
            "{} {}: {:?}",
            a,
            b,
            problems
        );
    }
    // Not conflicts: the bridge amplifier and Int A1, GSR and the PPG beside it, nor the ExG's
    // 24-bit and 16-bit channels, which are its resolution.
    for pair in [["bridge_amp", "int_exp_adc_a1"], ["gsr", "ppg"]] {
        let problems = bits(&pair).problems();
        assert!(
            !problems.iter().any(|p| p.contains("conflict")),
            "{:?}: {:?}",
            pair,
            problems
        );
    }
    let exg = recorded("shimmer3_exg", None);
    let both = with_bytes(&exg, &[(3, 0xF8), (5, 0x18), (9, 0x09)]);
    assert_eq!(both.problems(), Vec::<String>::new());
    // Any of the four ExG bits is the ExG on.
    for (at, bit) in [(3, 0x10), (3, 0x08), (5, 0x10), (5, 0x08)] {
        let one = with_bytes(&exg, &[(at, bit), (9, 0x01)]);
        assert_eq!(
            one.sensor_enabled("exg_custom"),
            Some(true),
            "{} {:02x}",
            at,
            bit
        );
    }
}

/// Turning a sensor on turns off what it conflicts with and what the board does not have, and
/// switches the expansion power on for a sensor that needs it, with a note for each change: GSR
/// on a Shimmer3R's GSR+ board, with the internal ADC it reads (Int A3 there, which the board
/// uses) on.
#[test]
fn turning_gsr_on_turns_off_the_adc_it_reads_and_powers_the_board() {
    let mut config = with_bytes(&shimmer3r(), &[(4, 0x24)]);
    assert_eq!(
        config.sensor_enabled("int_exp_adc_a1"),
        None,
        "not a sensor of this board"
    );
    let notes = config.set_sensor_enabled("gsr", true).unwrap();
    assert_eq!(config.bytes()[4] & 0x04, 0);
    assert_eq!(config.sensor_enabled("gsr"), Some(true));
    assert_eq!(config.get("internal_exp_power"), Some(1));
    assert_eq!(
        notes,
        [
            "int_exp_adc_a1 turned off: this board does not have it",
            "internal_exp_power turned on: gsr needs it",
        ]
    );
    // The ADC cannot be turned back on: the board uses its input.
    assert!(config.set_sensor_enabled("int_exp_adc_a1", true).is_err());
    assert_eq!(config.sensor_enabled("gsr"), Some(true));

    // Turning the last sensor that needs it off switches the power off, and puts the GSR back to
    // auto-range (ShimmerObject.setDefaultGsrSensorConfig).
    config.set("gsr_range", 2).unwrap();
    let notes = config.set_sensor_enabled("gsr", false).unwrap();
    assert_eq!(config.get("internal_exp_power"), Some(0));
    assert!(notes.contains(&"internal_exp_power turned off: nothing on needs it".to_string()));
    assert!(
        notes.contains(&"gsr_range set to 4".to_string()),
        "{:?}",
        notes
    );
}

/// The newest wins between two sensors the board both has: a PPG on Int A13 turns that ADC off,
/// and the ADC turned on turns the PPG off (ShimmerObject's PPG and the ADC's lists).
#[test]
fn the_sensor_turned_on_wins_over_the_one_it_conflicts_with() {
    let mut config = shimmer3();
    config.set_sensor_enabled("int_exp_adc_a13", true).unwrap();
    let notes = config.set_sensor_enabled("ppg", true).unwrap();
    assert_eq!(config.sensor_enabled("int_exp_adc_a13"), Some(false));
    assert!(notes.contains(&"int_exp_adc_a13 turned off: it conflicts with ppg".to_string()));
    config.set_sensor_enabled("int_exp_adc_a12", true).unwrap();
    assert_eq!(config.sensor_enabled("ppg"), Some(false));
    assert_eq!(config.sensor_enabled("int_exp_adc_a12"), Some(true));
}

/// The ExG on clears every sensor it conflicts with and powers the board; the gyro, which it does
/// not conflict with, stays on. On an ExG board those sensors are ones it does not have, so they
/// go either way.
#[test]
fn the_exg_on_clears_what_it_conflicts_with_and_powers_the_board() {
    let exg = recorded("shimmer3_exg", None);
    // Int A1, A12, A13, A14, GSR and the bridge amplifier on, with the gyro.
    let mut config = with_bytes(&exg, &[(3, 0x44), (4, 0x87), (5, 0x80), (9, 0x00)]);
    config.set_sensor_enabled("ecg", true).unwrap();
    assert_eq!(config.bytes()[3] & 0x04, 0, "GSR");
    assert_eq!(
        config.bytes()[4] & 0x87,
        0,
        "the ADCs and the bridge amplifier"
    );
    assert_eq!(config.bytes()[5] & 0x80, 0, "Int A14");
    assert_eq!(config.sensor_enabled("gyro"), Some(true));
    assert_eq!(config.get("internal_exp_power"), Some(1));
}

/// The expansion power as checkIfInternalExpBrdPowerIsNeeded decides it: off while nothing that
/// needs it is on, whatever is asked; on while GSR, the bridge amplifier, the ExG or a PPG is; and
/// as asked while only an internal ADC is, which may be wired to something that needs it.
#[test]
fn the_expansion_power_follows_the_sensors_that_need_it() {
    let mut config = shimmer3();
    config.set("internal_exp_power", 1).unwrap();
    assert_eq!(
        config.get("internal_exp_power"),
        Some(0),
        "nothing needs it"
    );

    config.set_sensor_enabled("int_exp_adc_a13", true).unwrap();
    for asked in [1, 0, 1] {
        config.set("internal_exp_power", asked).unwrap();
        assert_eq!(config.get("internal_exp_power"), Some(asked), "an ADC only");
    }
    config.set_sensor_enabled("gyro", true).unwrap();
    assert_eq!(config.get("internal_exp_power"), Some(1), "as it was");

    for (mut config, sensor) in [
        (shimmer3(), "gsr"),
        (shimmer3(), "ppg"),
        (recorded("shimmer3_3e36", Some([49, 4, 0])), "bridge_amp"),
        (ecg(), "ecg"),
    ] {
        config.set_sensor_enabled(sensor, true).unwrap();
        assert_eq!(config.get("internal_exp_power"), Some(1), "{}", sensor);
        config.set("internal_exp_power", 0).unwrap();
        assert_eq!(
            config.get("internal_exp_power"),
            Some(1),
            "{} needs it",
            sensor
        );
    }
    let mut config = shimmer3();
    config.set_sensor_enabled("gyro", true).unwrap();
    assert_eq!(
        config.get("internal_exp_power"),
        Some(0),
        "the gyro does not need it"
    );
}

/// What a configuration breaks as it stands: GSR on with the internal ADC it reads, on a board
/// that uses that ADC, and the expansion power off.
#[test]
fn a_configuration_s_problems_are_each_named() {
    let config = with_bytes(&shimmer3r(), &[(3, 0xE4), (4, 0x24), (9, 0x08)]);
    let mut problems = config.problems();
    problems.sort();
    assert_eq!(
        problems,
        [
            "gsr and int_exp_adc_a1 are both on, and conflict",
            "int_exp_adc_a1 is on, but this board does not have it",
            "the internal expansion power is off, but gsr needs it",
        ]
    );
    // The recorded configurations break nothing.
    for config in [shimmer3(), shimmer3r(), recorded("shimmer3_older", None)] {
        assert_eq!(config.problems(), Vec::<String>::new());
    }
}

/// The rules' own result breaks no rule: a sensor turned on or off leaves no conflict it caused,
/// no sensor the board lacks, and the power on that a sensor needs.
#[test]
fn turning_a_sensor_leaves_no_problem_the_rules_make() {
    // GSR, the bridge amplifier, Int A12 and A14 on a Shimmer3R's GSR+ board, the power off.
    let messy = with_bytes(&shimmer3r(), &[(3, 0xE4), (4, 0xA2), (5, 0x80), (9, 0x08)]);
    assert!(messy.problems().len() >= 3, "{:?}", messy.problems());
    let mut config = with_bytes(&messy, &[]);
    config.set_sensor_enabled("battery", true).unwrap();
    assert_eq!(config.problems(), Vec::<String>::new());
    assert_eq!(config.sensor_enabled("gsr"), Some(true));
    assert_eq!(config.sensor_enabled("int_exp_adc_a12"), Some(true));
}

/// The board decides: on a bridge-amplifier board (SR49) GSR goes and the bridge amplifier stays,
/// on an ExG board (SR47) GSR goes, and on a board with neither (SR31) both are a problem and both
/// go. A Shimmer3R has the bridge amplifier only on its own board, from revision 3; a board the
/// driver does not know has none of the boards' sensors.
#[test]
fn the_board_decides_which_sensors_a_device_has() {
    let both = [(3, 0xE4), (4, 0xA0), (9, 0x09)];
    let mut bridge = with_bytes(&recorded("shimmer3_3e36", Some([49, 4, 0])), &both);
    bridge.set_sensor_enabled("battery", true).unwrap();
    assert_eq!(bridge.sensor_enabled("bridge_amp"), Some(true));
    assert_eq!(bridge.bytes()[3] & 0x04, 0, "GSR off");

    let mut exg = with_bytes(&recorded("shimmer3_exg", None), &both);
    let mut problems = exg.problems();
    problems.sort();
    assert_eq!(
        problems,
        [
            "bridge_amp and gsr are both on, and conflict",
            "bridge_amp is on, but this board does not have it",
            "gsr is on, but this board does not have it",
        ]
    );
    exg.set_sensor_enabled("battery", true).unwrap();
    assert_eq!(exg.bytes()[3] & 0x04, 0, "GSR off");
    assert_eq!(exg.bytes()[4] & 0x80, 0, "the bridge amplifier off");

    let neither = recorded("shimmer3_older", None);
    for sensor in ["gsr", "bridge_amp", "int_exp_adc_a1", "ecg", "ppg"] {
        assert!(!neither.sensors().contains(&sensor), "{}", sensor);
        assert_eq!(neither.sensor_enabled(sensor), None);
    }
    assert!(neither.sensors().contains(&"gyro"));

    assert!(!shimmer3r().sensors().contains(&"bridge_amp"));
    assert!(with_bytes(&shimmer3r(), &[(4, 0xA0)])
        .problems()
        .contains(&"bridge_amp is on, but this board does not have it".to_string()));
    let r3_bridge = recorded("shimmer3r_2f31", Some([49, 4, 0]));
    assert!(r3_bridge.sensors().contains(&"bridge_amp"));

    let unknown = recorded("shimmer3_3e36", Some([0xFF, 0xFF, 0xFF]));
    assert_eq!(
        unknown.sensors(),
        [
            "accel_ln",
            "gyro",
            "mag",
            "accel_wr",
            "pressure",
            "battery",
            "ext_exp_adc_a7",
            "ext_exp_adc_a6",
            "ext_exp_adc_a15"
        ]
    );
    let mut gsr = with_bytes(&unknown, &[(3, 0xE4), (9, 0x09)]);
    assert!(gsr.set_sensor_enabled("gsr", true).is_err());
    assert_eq!(
        gsr.problems(),
        ["gsr is on, but this board does not have it"]
    );
}

/// A Shimmer3 with an ExG board in ECG mode: both chips' 24-bit channels on, chip 2's second
/// input to the right-leg drive (ShimmerObject.isEXGUsingDefaultECGConfiguration).
fn ecg() -> Configuration {
    with_bytes(
        &recorded("shimmer3_exg", None),
        &[(3, 0xF8), (9, 0x09), (24, 0x07)],
    )
}

/// An ExG mode already set up, turned on again: the expansion power stays on, and nothing is
/// wrong.
#[test]
fn the_exg_s_mode_keeps_the_expansion_power_on() {
    let mut ecg = ecg();
    assert_eq!(ecg.sensor_enabled("ecg"), Some(true));
    ecg.set_sensor_enabled("ecg", true).unwrap();
    assert_eq!(ecg.get("internal_exp_power"), Some(1));
    assert_eq!(ecg.problems(), Vec::<String>::new());
}

// --- The IMU rate check -----------------------------------------------------------------------

/// The IMU rate check (problems): an LSM6DSV whose rate is below the sampling rate while the
/// low-noise accel or the gyro is on repeats readings; one powered down sends none. Nothing is
/// said while neither is on, for a code with no rate, or for a divider the clock cannot take.
#[test]
fn an_imu_slower_than_the_sampling_rate_is_a_problem() {
    let imu = |divider: u16, code: u8, sensors: u8| {
        let [lo, hi] = divider.to_le_bytes();
        let config = with_bytes(&shimmer3r(), &[(0, lo), (1, hi), (3, sensors), (7, code)]);
        config
            .problems()
            .into_iter()
            .find(|p| p.starts_with("the IMU"))
    };
    assert_eq!(imu(640, 5, 0xC0), None, "60 Hz for 51.2 Hz");
    let staircase = imu(320, 1, 0xC0).unwrap();
    assert!(
        staircase.contains("1.875 Hz") && staircase.contains("102.4 Hz"),
        "{}",
        staircase
    );
    assert!(staircase.contains("about 54.6 times"), "{}", staircase);
    assert!(imu(320, 5, 0xC0).unwrap().contains("60 Hz"));
    assert!(imu(640, 0, 0xC0).unwrap().contains("powered down"));
    assert_eq!(imu(320, 1, 0x04), None, "neither accel nor gyro on");
    assert!(imu(320, 1, 0x80).is_some(), "the accel alone");
    assert!(imu(320, 1, 0x40).is_some(), "the gyro alone");
    assert_eq!(imu(0, 1, 0xC0), None, "no sampling rate");
    assert_eq!(imu(320, 13, 0xC0), None, "no rate for code 13");

    // A Shimmer3's MPU9x50 at its low-power 31.25 Hz under 51.2 Hz.
    let slow = with_bytes(&shimmer3(), &[(7, 0xFF)]);
    assert!(slow.problems().iter().any(|p| p.contains("31.25 Hz")));
}

// --- The wide-range accel rate check -----------------------------------------------------------

/// The wide-range accel check (problems), Shimmer3R: config setup byte 0 bit 0 is the LIS2DW12's
/// high-performance mode, and with it clear the part is in a low-power mode that delivers at most
/// 200 Hz whatever bit 1 says. A Shimmer3R found configured at 256 Hz held 0x62 there (200 Hz,
/// low-power), and about one packet in five carried no new reading; the Java driver writes 0x71
/// (400 Hz, high-performance) when the sensor is turned on.
#[test]
fn a_wide_range_accel_in_low_power_above_200_hz_is_a_problem() {
    let base = shimmer3r();
    let wr = |divider: u16, byte0: u8, on: bool| {
        let [lo, hi] = divider.to_le_bytes();
        let sensors = if on {
            base.bytes()[4] | 0x10
        } else {
            base.bytes()[4] & !0x10
        };
        let config = with_bytes(&base, &[(0, lo), (1, hi), (4, sensors), (6, byte0)]);
        config
            .problems()
            .into_iter()
            .find(|p| p.starts_with("the wide-range accel"))
    };
    // 32768 / 128 = 256 Hz, / 160 = 204.8 Hz, / 256 = 128 Hz, / 640 = 51.2 Hz.
    let found = wr(128, 0x62, true).unwrap();
    assert!(found.contains("low-power mode"), "{}", found);
    assert!(found.contains("at most 200 Hz"), "{}", found);
    assert!(found.contains("256 Hz"), "{}", found);
    assert!(found.contains("about 22%"), "{}", found);
    assert!(found.contains("turn wr_accel_low_power off"), "{}", found);
    assert_eq!(wr(128, 0x71, true), None, "the driver's 0x71 at 256 Hz");
    // Bit 0 alone decides: low-power mode 1 (bit 1 clear) and a saturating code are low-power too.
    for byte0 in [0x60, 0x70, 0x72, 0x92] {
        let p = wr(160, byte0, true).unwrap();
        assert!(p.contains("low-power mode"), "{:#04x}: {}", byte0, p);
    }
    assert_eq!(wr(256, 0x62, true), None, "low-power at 128 Hz keeps up");
    assert_eq!(wr(128, 0x62, false), None, "accel_wr off");
    assert_eq!(
        wr(128, 0x02, false),
        None,
        "the driver's disabled default, 0x02"
    );
    assert_eq!(wr(0, 0x62, true), None, "no sampling rate");

    // Slower than the sampling rate in high-performance mode, and the low-power 1.6 Hz.
    let slow = wr(128, 0x61, true).unwrap();
    assert!(
        slow.contains("runs at 200 Hz (wr_accel_rate 6)"),
        "{}",
        slow
    );
    assert!(slow.contains("about 22%"), "{}", slow);
    let lp = wr(640, 0x12, true).unwrap();
    assert!(
        lp.contains("1.6 Hz (wr_accel_rate 1, low-power mode)"),
        "{}",
        lp
    );
    assert!(wr(640, 0x01, true).unwrap().contains("powered down"));
    assert_eq!(wr(640, 0xF1, true), None, "no rate for code 15");

    // A Shimmer3's LSM303 is another part: nothing is said.
    let s3 = shimmer3();
    let mut b = s3.bytes().to_vec();
    b[0] = 128;
    b[1] = 0;
    b[4] |= 0x10;
    b[6] = 0x62;
    let s3 = with_bytes(&s3, &[(0, b[0]), (1, b[1]), (4, b[4]), (6, b[6])]);
    assert!(!s3
        .problems()
        .iter()
        .any(|p| p.starts_with("the wide-range accel")));
}

/// Turning the wide-range accel on as the driver does (setDefaultLIS2DW12AccelSensorConfig)
/// leaves nothing for the check to find, from the driver's disabled default 0x02 or from 0x62.
#[test]
fn turning_the_wide_range_accel_on_clears_low_power() {
    for byte0 in [0x02, 0x62] {
        let mut config = with_bytes(&shimmer3r(), &[(6, byte0)]);
        config.set_sampling_rate(256.0);
        config.set_sensor_enabled("accel_wr", true).unwrap();
        assert_eq!(config.bytes()[6], 0x71, "from {:#04x}", byte0);
        assert!(
            !config
                .problems()
                .iter()
                .any(|p| p.starts_with("the wide-range accel")),
            "{:?}",
            config.problems()
        );
    }
}

// --- The Java driver's setThenGetConfiguration --------------------------------------------------

/// ADV_API_00010's settings on an older-sensor Shimmer3 (LSM303DLHC, MPU9150): at 204.8 Hz, the
/// low-noise accel, the wide-range accel at range 3 and rate 3, the mag at range 3 and rate 3, and
/// the gyro at range 3, each sensor turned on before its settings; read back from the bytes.
#[test]
fn settings_set_after_their_sensors_read_back() {
    let mut config = recorded("shimmer3_older_none", None);
    config.set_sampling_rate(204.8);
    config.set_sensor_enabled("accel_ln", true).unwrap();
    config.set_sensor_enabled("accel_wr", true).unwrap();
    config.set("wr_accel_range", 3).unwrap();
    config.set("wr_accel_rate", 3).unwrap();
    config.set_sensor_enabled("mag", true).unwrap();
    config.set("mag_range", 3).unwrap();
    config.set("mag_rate", 3).unwrap();
    config.set_sensor_enabled("gyro", true).unwrap();
    config.set("gyro_range", 3).unwrap();
    for (key, value) in [
        ("wr_accel_range", 3),
        ("wr_accel_rate", 3),
        ("mag_range", 3),
        ("mag_rate", 3),
        ("gyro_range", 3),
    ] {
        assert_eq!(config.get(key), Some(value), "{}", key);
    }
    for sensor in ["accel_ln", "accel_wr", "mag", "gyro"] {
        assert_eq!(config.sensor_enabled(sensor), Some(true), "{}", sensor);
    }
}

// --- Written to a device ----------------------------------------------------------------------

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

/// A recorded unit after its handshake, answering what a configuration write sends, as
/// tests/logandstream/session_config_writes.rs scripts it: SET_INFOMEM stores the chunk,
/// GET_INFOMEM answers from what it holds, the inquiry from its configuration and the channels it
/// streams, anything else as recorded.
struct Device {
    hardware: u8,
    config: Vec<u8>,
    recorded: SessionResponder,
    /// The inquiry reply's tail: channel count, buffer size, the channels.
    channels: Vec<u8>,
}

impl Device {
    fn after(p: &Traced, session: &str) -> Self {
        let entries = load_session(session);
        let inquiry: Vec<u8> = entries
            .iter()
            .skip_while(|e| !(e.tx && e.data == [INQUIRY_COMMAND]))
            .skip(1)
            .take_while(|e| !e.tx)
            .flat_map(|e| e.data.clone())
            .collect();
        let hardware = p.model().hardware_version;
        let settings = if hardware == 10 { 11 } else { 8 };
        Device {
            hardware,
            config: p.model().config.clone(),
            recorded: SessionResponder::new(entries),
            channels: inquiry[settings..inquiry.len() - 1].to_vec(),
        }
    }

    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        let length = || w[1] as usize;
        let at = || w[2] as usize | (w[3] as usize) << 8;
        match w[0] {
            SET_INFOMEM_COMMAND => {
                self.config[at()..at() + length()].copy_from_slice(&w[4..4 + length()]);
                framed(vec![0xFF])
            }
            GET_INFOMEM_COMMAND => {
                let mut f = vec![0xFF, 0x8D, length() as u8];
                f.extend_from_slice(&self.config[at()..at() + length()]);
                framed(f)
            }
            INQUIRY_COMMAND => {
                let c = &self.config;
                let mut f = vec![0xFF, 0x02, c[0], c[1]];
                f.extend_from_slice(&c[6..10]);
                if self.hardware == 10 {
                    f.extend_from_slice(&c[130..133]);
                }
                f.extend_from_slice(&self.channels);
                framed(f)
            }
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().flat_map(|e| e.data).collect(),
                None => panic!("nothing recorded for {}", hex(w)),
            },
        }
    }
}

/// Writes `config`'s bytes to the device and runs the protocol until it is READY again; every
/// write, and the events.
fn write(p: &mut Traced, device: &mut Device, config: &Configuration, start: u64) -> Output {
    let out = p.write_configuration(config.bytes(), start);
    let mut all = Output {
        writes: out.writes.clone(),
        events: out.events,
    };
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while p.state() != State::Ready || !pending.is_empty() {
        assert!(t < start + 10_000, "the write did not finish");
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let reply = device.answer(&w);
                p.receive(&reply, t)
            }
            _ => {
                t = deadline.expect("a deadline while not READY");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    }
    let complete = all
        .events
        .iter()
        .any(|e| matches!(e, Event::ConfigurationResult { complete: true, .. }));
    assert!(complete, "{:?}", all.events);
    all
}

/// A recorded unit, READY, with its configuration.
fn connected(session: &str) -> (Traced, u64, Device, Configuration) {
    let mut p = Traced::untraced();
    let t = handshake(&mut p, session, START_MS);
    let device = Device::after(&p, session);
    let config = Configuration::of(p.model()).unwrap();
    (p, t, device, config)
}

/// The configuration a device holds, named: as the handshake read it.
#[test]
fn a_connected_device_s_configuration_reads_by_name() {
    let (p, _, _, config) = connected(SHIMMER3R_SESSION);
    assert_eq!(
        config.get_text("device_name").as_deref(),
        Some("Shimmer_2F31")
    );
    assert_eq!(config.sampling_rate(), 51.2);
    assert_eq!(p.model().config, config.bytes());
}

/// A setting written: the range set in the configuration, written, read back, and the device's
/// model holding it, the GSR range and the ranges its calibration is chosen by.
#[test]
fn ranges_set_and_written_reach_the_device_and_its_model() {
    for (session, key, value) in [
        (SHIMMER3R_SESSION, "gsr_range", 2),
        (SHIMMER3R_SESSION, "wr_accel_range", 1),
        (SHIMMER3R_SESSION, "gyro_range", 5),
        (SHIMMER3_SESSION, "gsr_range", 2),
    ] {
        let (mut p, t, mut device, mut config) = connected(session);
        config.set(key, value).unwrap();
        write(&mut p, &mut device, &config, t + 10);
        assert_eq!(device.config, config.bytes(), "{}", key);
        assert_eq!(p.model().config, config.bytes(), "{}: read back", key);
        let model = p.model();
        let held = match key {
            "gsr_range" => model.gsr_range,
            "wr_accel_range" => model.wr_accel_range,
            _ => model.gyro_range,
        };
        assert_eq!(held as i64, value, "{}", key);
        assert_eq!(Configuration::of(model).unwrap().get(key), Some(value));
    }
}

/// The expansion power written: on a Shimmer3 with only an internal ADC on, as asked.
#[test]
fn the_expansion_power_written_reaches_the_device() {
    let (mut p, t, mut device, mut config) = connected(SHIMMER3_SESSION);
    config.set_sensor_enabled("int_exp_adc_a13", true).unwrap();
    config.set("internal_exp_power", 1).unwrap();
    write(&mut p, &mut device, &config, t + 10);
    assert_eq!(p.model().config[9] & 0x01, 0x01);
    assert_eq!(
        Configuration::of(p.model())
            .unwrap()
            .get("internal_exp_power"),
        Some(1)
    );
}

/// The sensors written: the configuration with only the gyro on, written; the device then answers
/// the inquiry with the gyro's channels, and the protocol's model takes them.
#[test]
fn sensors_set_and_written_change_the_channels_the_device_streams() {
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let (mut p, t, mut device, mut config) = connected(session);
        for sensor in config.sensors() {
            config.set_sensor_enabled(sensor, sensor == "gyro").unwrap();
        }
        assert_eq!(&config.bytes()[3..6], [0x40, 0, 0]);
        // Three channels, buffer size 1, the gyro's X, Y and Z.
        device.channels = vec![3, 1, 0x0A, 0x0B, 0x0C];
        let out = write(&mut p, &mut device, &config, t + 10);
        assert!(
            out.writes.iter().any(|w| w == &[INQUIRY_COMMAND]),
            "{}: inquired",
            session
        );
        assert_eq!(p.model().channel_ids, [0x0A, 0x0B, 0x0C]);
        let names: Vec<&str> = p.model().channels().iter().map(|c| c.name).collect();
        assert!(
            names.contains(&"Gyro_X") && !names.iter().any(|n| n.contains("Accel")),
            "{:?}",
            names
        );
    }
}

/// The low-noise accel alone, then the gyro alone: each written, and the first channel after the
/// timestamps the sensor's.
#[test]
fn one_sensor_then_another_written_lead_the_channels() {
    let (mut p, t, mut device, mut config) = connected(SHIMMER3R_SESSION);
    for (sensor, channels, first) in [
        ("accel_ln", [0x00, 0x01, 0x02], "Accel_LN_X"),
        ("gyro", [0x0A, 0x0B, 0x0C], "Gyro_X"),
    ] {
        for s in config.sensors() {
            config.set_sensor_enabled(s, s == sensor).unwrap();
        }
        device.channels = [vec![3, 1], channels.to_vec()].concat();
        write(
            &mut p,
            &mut device,
            &config,
            t + 10_000 * (channels[0] as u64 + 1),
        );
        let names: Vec<&str> = p.model().channels().iter().map(|c| c.name).collect();
        let after_timestamp = names
            .iter()
            .find(|n| !n.contains("Timestamp") && !n.starts_with("Clock"))
            .unwrap();
        assert_eq!(*after_timestamp, first, "{:?}", names);
    }
}

/// The names and the sampling rate written round-trip through the device.
#[test]
fn the_names_and_the_sampling_rate_written_round_trip_through_the_device() {
    let (mut p, t, mut device, mut config) = connected(SHIMMER3R_SESSION);
    config.set_text("device_name", "ROUNDTRIP").unwrap();
    config.set_text("trial_name", "TRIAL-9").unwrap();
    config.set_sampling_rate(512.0);
    write(&mut p, &mut device, &config, t + 10);
    let back = Configuration::of(p.model()).unwrap();
    assert_eq!(back.get_text("device_name").as_deref(), Some("ROUNDTRIP"));
    assert_eq!(
        back.get_text("trial_name").as_deref(),
        Some("TRIAL9"),
        "the driver drops '-'"
    );
    assert_eq!(back.sampling_rate(), 512.0);
    assert_eq!(p.sampling_rate(), 512.0);
}

/// On a connected device, a range change writes the device's own calibration for the new range,
/// as its handshake read it (the calibration dump over the configuration's blocks), into the
/// sensor's block: as the Java driver's model, which holds every range's calibration once the
/// dump is read. Bytes read without the device can only give the range's default, or the block
/// they hold.
#[test]
fn a_range_change_writes_the_connected_device_s_own_calibration_for_the_new_range() {
    let mut from_the_dump = 0;
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let mut p = Traced::untraced();
        handshake(&mut p, session, START_MS);
        let model = p.model();
        let r3 = model.hardware_version == 10;
        let ranges: &[(&str, u16, usize)] = if r3 {
            &[
                ("accel_ln_range", SENSOR_LSM6DSV_ACCEL_LN, 34),
                ("gyro_range", SENSOR_LSM6DSV_GYRO, 55),
                ("wr_accel_range", SENSOR_LIS2DW12_ACCEL_WR, 97),
            ]
        } else {
            &[
                ("gyro_range", SENSOR_MPU9X50_GYRO, 55),
                ("wr_accel_range", SENSOR_LSM303_ACCEL, 97),
            ]
        };
        let config = Configuration::of(model).unwrap();
        for &(key, sensor, at) in ranges {
            let setting = config.settings().into_iter().find(|s| s.key == key);
            for &(range, _) in setting.unwrap().options {
                let what = format!("{} {} = {}", session, key, range);
                let mut c = Configuration::of(model).unwrap();
                c.set(key, range).unwrap();
                let own = model.calibration(sensor, range as u8).unwrap().record();
                assert_eq!(c.bytes()[at..at + 21], own, "{}", what);
                let d = model;
                let mut without = Configuration::for_device(
                    d.hardware_version,
                    d.firmware_version,
                    d.expansion_board,
                    &d.config,
                )
                .unwrap();
                without.set(key, range).unwrap();
                if without.bytes()[at..at + 21] != own {
                    from_the_dump += 1;
                }
            }
        }
    }
    assert!(from_the_dump > 0, "no range's calibration came from a dump");
}

/// A 21-byte calibration record: offsets and sensitivities as big-endian i16, then the alignment
/// in hundredths, here the LSM303DLHC's.
fn mag_record(offset: [i16; 3], sensitivity: [i16; 3]) -> [u8; 21] {
    let mut r = [0u8; 21];
    for i in 0..3 {
        r[2 * i..2 * i + 2].copy_from_slice(&offset[i].to_be_bytes());
        r[6 + 2 * i..8 + 2 * i].copy_from_slice(&sensitivity[i].to_be_bytes());
    }
    r[12..].copy_from_slice(&[0x9C, 0, 0, 0, 0x64, 0, 0, 0, 0x9C]); // -1 0 0 / 0 1 0 / 0 0 -1
    r
}

/// A Shimmer3's LSM303DLHC mag range change writes the device's calibration for the new range
/// into the mag's block (76), as the other range changes do, and so does the mag turned off,
/// which sets range 1. The device's calibration is its calibration dump's record; else, at the
/// range the bytes were read with, the block they hold; else the range's default.
///
/// Not the driver's: SensorLSM303DLHC.setLSM303MagRange updates the wide-range accel's
/// calibration in use, not the mag's, so the driver leaves the block as it was whatever the
/// range. The firmware then stores the old range's calibration under the new range
/// (ShimCalib_configBytesWriteToCalibDump).
#[test]
fn a_shimmer3_mag_range_change_writes_the_new_range_s_calibration() {
    const BLOCK: std::ops::Range<usize> = 76..97;
    // A Shimmer3 with the LSM303DLHC (SR31-4-0), the mag on at ±4.0 Ga (range 4), its block a
    // calibration of its own.
    let older = recorded("shimmer3_older", None);
    let own = mag_record([5, -10, 12], [448, 453, 398]);
    let mut changes = vec![
        (3, older.bytes()[3] | 0x20),
        (8, (older.bytes()[8] & 0x1F) | (4 << 5)),
    ];
    changes.extend(BLOCK.zip(own));
    let read = || with_bytes(&older, &changes);
    assert_eq!(read().device().imu, Imu::Shimmer3);
    assert_eq!(read().get("mag_range"), Some(4));
    let device = read();
    let default = |range: u8| {
        let c = device.device().calibration(SENSOR_LSM303_MAG, range);
        c.unwrap().record()
    };
    // What the driver writes, whatever the range.
    let java = own;

    // Bytes read without the device: the block at the range they were read with, the range's
    // default at any other.
    let mut c = read();
    c.set("mag_range", 4).unwrap();
    assert_eq!(c.bytes()[BLOCK], java);
    c.set("mag_range", 2).unwrap();
    assert_eq!(c.bytes()[BLOCK], default(2));
    assert_ne!(default(2), java, "the driver's block");
    c.set("mag_range", 4).unwrap();
    assert_eq!(c.bytes()[BLOCK], own);
    let mut c = read();
    c.set_sensor_enabled("mag", false).unwrap();
    assert_eq!(c.get("mag_range"), Some(1));
    assert_eq!(c.bytes()[BLOCK], default(1));
    assert_ne!(default(1), java, "the driver's block");

    // A connected device: its calibration dump's record for the range, over the block.
    let dumped = |range: u8| mag_record([range as i16, 0, -1], [600 - range as i16; 3]);
    let mut dump = vec![0, 0, 3, 0, 3, 0, 1, 0, 1, 3];
    for range in [1u8, 2, 4] {
        dump.extend(SENSOR_LSM303_MAG.to_le_bytes());
        dump.extend([range, 21, 1, 2, 3, 4, 5, 6, 7, 8]);
        dump.extend(dumped(range));
    }
    let length = (dump.len() - 2) as u16;
    dump[..2].copy_from_slice(&length.to_le_bytes());
    let mut model = DeviceModel::new();
    let d = read();
    model.apply_hardware_version(d.device().hardware_version);
    let (major, minor, internal) = d.device().firmware_version;
    model.apply_firmware_version(&[3, 0, major as u8, 0, minor, internal]);
    model.apply_expansion_board(&d.device().expansion_board);
    model.apply_config_bytes(d.bytes());
    model.apply_calibration_dump(&dump);
    let mut c = Configuration::of(&model).unwrap();
    for (range, expected) in [
        (2, dumped(2)),
        (4, dumped(4)),
        (3, default(3)),
        (1, dumped(1)),
    ] {
        c.set("mag_range", range).unwrap();
        assert_eq!(c.bytes()[BLOCK], expected, "range {}", range);
        assert_ne!(expected, java, "range {}: the driver's block", range);
    }
    let mut c = Configuration::of(&model).unwrap();
    c.set_sensor_enabled("mag", false).unwrap();
    assert_eq!(c.bytes()[BLOCK], dumped(1));
}

/// ECG turned on, with GSR, Int A1 and the bridge amplifier on beside the low-noise accel: the
/// three it conflicts with are turned off and the accel kept (sensorMapConflictCheckandCorrect),
/// and both chips are on in 24 bit (setExgChannelBitsPerMode).
#[test]
fn ecg_turned_on_turns_off_the_sensors_it_conflicts_with_and_keeps_the_rest() {
    let exg = recorded("shimmer3_3e36", Some([47, 4, 0]));
    let mut config = with_bytes(&exg, &[(3, 0x80 | 0x04), (4, 0x04 | 0x80), (5, 0x00)]);
    let notes = config.set_sensor_enabled("ecg", true).unwrap();
    // GSR (byte 3 bit 2), Int A1 (byte 4 bit 2) and the bridge amplifier (byte 4 bit 7), which an
    // ExG board does not carry, so they are not among its sensors to ask about.
    let b = config.bytes();
    assert_eq!(
        (b[3] & 0x04, b[4] & 0x84),
        (0, 0),
        "GSR, Int A1, the bridge amplifier"
    );
    assert_eq!(config.sensor_enabled("accel_ln"), Some(true));
    assert_eq!(config.sensor_enabled("ecg"), Some(true));
    assert_eq!(config.bytes()[3] & 0x18, 0x18, "both chips in 24 bit");
    assert_eq!(config.bytes()[5] & 0x18, 0x00);
    assert!(!notes.is_empty(), "the rules say what they turned off");
}
