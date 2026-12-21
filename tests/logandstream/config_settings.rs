//! Named settings and sensors turned on and off, against the Java driver (DEV-1256).
//!
//! tests/data/java_config_settings.txt holds what the driver writes when each setting is changed
//! (every value its options hold, a spread of values for the numbers and names), and
//! tests/data/java_config_sensors.txt what it writes when each sensor is turned on and off, for
//! each configuration in tests/data/config_write_devices.txt and config_settings_devices.txt
//! (tools/java-reference/ConfigSettingsReference.java). Each configuration was first normalised
//! by the driver, so that it regenerates it unchanged: every byte the driver's output differs in
//! is the change's, and the library must give the same bytes, all 384 of them: the calibration
//! block a range change rewrites with the device's calibration for the new range, and an ExG
//! sensor's registers and enable bits, included.
//!
//! tests/data/java_config_sensor_states.txt holds the driver's sensor map as it reads each
//! configuration as it stands: which sensors are on, whether the board has them, which conflict,
//! and the expansion power it would write; the library's `sensor_enabled`, `problems` and the
//! expansion power must agree.
//!
//! A change edits the bytes the device holds: on the configurations as recorded, not normalised,
//! each change must leave every bit outside its own fields as the device has it.
//!
//! Where the driver is wrong, against the firmware, the library departs from it, and the test
//! says so where it checks the change: it asserts what the driver writes, then what the library
//! writes instead.

use crate::common;

use common::repo_text;
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::model::{Imu, SENSOR_LSM303_MAG, SHIMMER_3R};

/// The LIS2DW12's rate code in a low-power mode for a sampling rate: the slowest that keeps up,
/// as the firmware corrects one that does not (log-and-stream-common
/// ShimConfig_lis2dw12OdrForFreq, which it applies only where the rate falls short, so code 1,
/// 1.6 Hz in these modes, stands up to 1.6 Hz), up to code 6, 200 Hz, the most these modes give.
/// Where the driver's SensorLIS2DW12 sets code 1 whatever the sampling rate.
pub(crate) fn lis2dw12_low_power_code(rate: f64) -> u8 {
    [(1.6, 1), (12.5, 2), (25.0, 3), (50.0, 4), (100.0, 5)]
        .iter()
        .find(|&&(limit, _)| rate <= limit)
        .map_or(6, |&(_, code)| code)
}

/// The LSM6DSV's rate code for a sampling rate, as SensorLSM6DSV.getGyroRateFromFreq derives it
/// out of its low-power mode (and log-and-stream-common ShimConfig_lsm6dsvOdrForFreq corrects a
/// rate that falls short).
pub(crate) fn lsm6dsv_code(rate: f64) -> u8 {
    [
        (7.5, 2),
        (30.0, 4),
        (60.0, 5),
        (120.0, 6),
        (240.0, 7),
        (480.0, 8),
        (960.0, 9),
        (1920.0, 10),
        (3840.0, 11),
    ]
    .iter()
    .find(|&&(limit, _)| rate <= limit)
    .map_or(12, |&(_, code)| code)
}

/// Byte 3's low-noise accel (bit 7) and gyro (bit 6); byte 4's wide-range accel (bit 4).
const LN_ACCEL_ON: u8 = 0x80;
const GYRO_ON: u8 = 0x40;
const WR_ACCEL_ON: u8 = 0x10;
/// The LSM6DSV's rate (byte 7) and the LIS2DW12's (byte 6, bits 4-7).
const IMU_RATE: usize = 7;
const WR_ACCEL_SETUP: usize = 6;
/// The mag's range (byte 8, bits 5-7) and its calibration block.
const MAG_SETUP: usize = 8;
const MAG_BLOCK: std::ops::Range<usize> = 76..97;

struct Device {
    name: String,
    hardware: u8,
    firmware: (u16, u8, u8),
    board: [u8; 3],
    bytes: Vec<u8>,
}

impl Device {
    fn config(&self) -> Configuration {
        Configuration::for_device(self.hardware, self.firmware, self.board, &self.bytes).unwrap()
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The reference's records, tab-separated, with the devices it starts from.
fn reference(path: &str) -> (Vec<Device>, Vec<Vec<String>>) {
    let mut devices = Vec::new();
    let mut records = Vec::new();
    for line in repo_text(path).lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<String> = line.split('\t').map(str::to_string).collect();
        if f[0] == "DEVICE" {
            let n = |i: usize| f[i].parse::<u16>().unwrap();
            devices.push(Device {
                name: f[1].clone(),
                hardware: n(2) as u8,
                firmware: (n(3), n(4) as u8, n(5) as u8),
                board: [n(6) as u8, n(7) as u8, n(8) as u8],
                bytes: unhex(&f[9]),
            });
        } else {
            records.push(f);
        }
    }
    (devices, records)
}

fn device<'a>(devices: &'a [Device], name: &str) -> &'a Device {
    devices.iter().find(|d| d.name == name).unwrap()
}

/// The driver's bytes: the device's with the changed bytes ("index=hex,...").
fn with_changes(bytes: &[u8], changes: &str) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    if changes != "-" {
        for change in changes.split(',') {
            let (at, value) = change.split_once('=').unwrap();
            bytes[at.parse::<usize>().unwrap()] = u8::from_str_radix(value, 16).unwrap();
        }
    }
    bytes
}

fn assert_same(what: &str, ours: &[u8], java: &[u8]) {
    for i in 0..java.len() {
        assert!(
            ours[i] == java[i],
            "{}: byte {}: ours {:02x}, the driver's {:02x}",
            what,
            i,
            ours[i],
            java[i]
        );
    }
}

const SETTINGS: &str = "tests/data/java_config_settings.txt";
const SENSORS: &str = "tests/data/java_config_sensors.txt";
const STATES: &str = "tests/data/java_config_sensor_states.txt";

#[test]
fn each_setting_writes_what_the_java_driver_writes() {
    let (devices, records) = reference(SETTINGS);
    let mut checked = 0;
    for f in records.iter().filter(|f| f[0] == "SET") {
        let d = device(&devices, &f[1]);
        let (key, value) = (f[2].as_str(), f[3].as_str());
        let what = format!("{} {} = {:?}", d.name, key, value);
        let mut java = with_changes(&d.bytes, &f[4]);
        let mut config = d.config();
        let r3 = config.device().hardware_version == SHIMMER_3R;
        if r3 && key == "wr_accel_low_power" && value == "1" && d.bytes[4] & WR_ACCEL_ON != 0 {
            // Not the driver's: put in its low-power mode while on, the LIS2DW12 takes the
            // slowest rate that keeps up with the sampling rate, as the firmware corrects it,
            // where the driver sets code 1, 1.6 Hz in that mode.
            assert_eq!(java[WR_ACCEL_SETUP] >> 4, 1, "{}: the driver's 1.6 Hz", what);
            let code = lis2dw12_low_power_code(config.sampling_rate());
            java[WR_ACCEL_SETUP] = (java[WR_ACCEL_SETUP] & 0x0F) | (code << 4);
        }
        if key == "wr_accel_rate" && config.device().imu == Imu::Shimmer3NewImu {
            let mode_has = config
                .settings()
                .into_iter()
                .find(|s| s.key == key)
                .unwrap()
                .options
                .iter()
                .any(|&(v, _)| v.to_string() == value);
            if !mode_has {
                // Not the driver's: on the LSM303AH, a rate code only the other power mode has
                // puts the part in that mode, as the code alone picks it (the firmware's
                // LSM303AHTR_accelInit), where the driver writes the current mode's fastest.
                assert_ne!(f[4], "-", "{}: the driver writes the mode's fastest", what);
                let code: u8 = value.parse().unwrap();
                let other = if d.bytes[WR_ACCEL_SETUP] & 0x02 == 0 { 0x02 } else { 0x01 };
                java[WR_ACCEL_SETUP] = (java[WR_ACCEL_SETUP] & 0x0C) | (code << 4) | other;
            }
        }
        if key == "mag_range" && config.device().imu == Imu::Shimmer3 {
            // Not the driver's: a range change writes the device's calibration for the new range
            // into the LSM303DLHC mag's block, as the firmware stores the block under the range
            // written with it (ShimCalib_configBytesWriteToCalibDump), where the driver leaves the
            // block as it was (SensorLSM303DLHC.setLSM303MagRange updates the wide-range accel's
            // calibration in use, not the mag's). Read without the device, its calibration is the
            // block at the range the bytes hold, else the range's default.
            let block = &d.bytes[MAG_BLOCK];
            assert_eq!(&java[MAG_BLOCK], block, "{}: the driver's", what);
            let range: u8 = value.parse().unwrap();
            let blank = block.iter().all(|&b| b == 0) || block.iter().all(|&b| b == 0xFF);
            if range != d.bytes[MAG_SETUP] >> 5 || blank {
                let default = config.device().calibration(SENSOR_LSM303_MAG, range);
                java[MAG_BLOCK].copy_from_slice(&default.unwrap().record());
            }
        }
        if key == "tcxo" {
            // Not the driver's: it sets the TCXO (the bit, and the divider on the TCXO's clock),
            // but no LogAndStream build supports one and the firmware clears the bit
            // (ShimConfig_checkAndCorrectConfig), so the library has no such setting.
            assert!(config.set(key, value.parse().unwrap()).is_err(), "{}", what);
            assert_eq!(config.get(key), None, "{}", what);
            assert_same(&what, config.bytes(), &d.bytes);
            if value == "1" {
                assert_eq!(f[4], "0=83,1=13,218=10", "{}: what the driver writes", what);
            }
            checked += 1;
            continue;
        }
        if key == "single_touch" {
            // Not the driver's: it sets single touch start, but no LogAndStream release is built
            // with it and the firmware clears the bit, so the library reads it and does not set
            // it.
            let setting = config
                .settings()
                .into_iter()
                .find(|s| s.key == key)
                .unwrap();
            assert!(setting.read_only.is_some(), "{}", what);
            assert!(config.set(key, value.parse().unwrap()).is_err(), "{}", what);
            assert_same(&what, config.bytes(), &d.bytes);
            if value == "1" {
                assert_eq!(f[4], "218=80", "{}: what the driver writes", what);
            }
            checked += 1;
            continue;
        }
        let setting = config.settings().into_iter().find(|s| s.key == key);
        let setting = setting.unwrap_or_else(|| panic!("{}: no such setting", what));
        let result = if setting.text {
            config.set_text(key, value)
        } else {
            config.set(key, value.parse().unwrap())
        };
        match setting.read_only {
            // The driver's setter does nothing for a part's one range.
            Some(_) => {
                assert!(result.is_err(), "{}: read-only", what);
                assert_eq!(f[4], "-", "{}", what);
            }
            None => result.unwrap_or_else(|e| panic!("{}: {}", what, e)),
        }
        assert_same(&what, config.bytes(), &java);
        checked += 1;
    }
    assert_eq!(checked, 2827, "every reference line");
}

/// The options each setting offers, as the driver's ConfigOptionDetailsSensor holds them for the
/// device, the wide-range accel's rate in the low-power mode the bytes hold; and a sensor's
/// setting where, and only where, the driver offers it.
#[test]
fn each_setting_offers_the_java_driver_s_options() {
    let (devices, records) = reference(SETTINGS);
    let always = [
        "Bluetooth Baud Rate",
        "User Button",
        "Single Touch Start",
        "RTC Error LEDs",
        "SD Error LEDs",
        "Low-power Autostop",
        "<html>SD Log Recording<br>Only</html>",
    ];
    for d in &devices {
        let config = d.config();
        let settings = config.settings();
        let options = |label: &str, table: &str| {
            records
                .iter()
                .find(|f| f[0] == "OPTION" && f[1] == d.name && f[2] == label && f[3] == table)
                .map(|f| f[4].clone())
        };
        // The ExG settings' options are checked in tests/logandstream/config_write_exg.rs.
        for s in settings.iter().filter(|s| !s.key.starts_with("exg_")) {
            let low_power = config.get("wr_accel_low_power") == Some(1);
            let table = if s.key == "wr_accel_rate" && low_power {
                "1"
            } else {
                "0"
            };
            let ours: Vec<String> = s
                .options
                .iter()
                .map(|(v, l)| format!("{}={}", v, l))
                .collect();
            match options(s.label, table) {
                Some(java) => assert_eq!(ours.join("|"), java, "{} {}", d.name, s.key),
                None => assert!(
                    s.options.is_empty() || always.contains(&s.label),
                    "{} {}: the driver offers no options",
                    d.name,
                    s.key
                ),
            }
        }
        // The driver offers the TCXO; the library does not, as no firmware build supports one.
        assert!(!settings.iter().any(|s| s.label == "TCX0"), "{}", d.name);
        for f in records
            .iter()
            .filter(|f| f[0] == "OPTION" && f[1] == d.name && f[2] != "TCX0")
        {
            assert!(
                settings.iter().any(|s| s.label == f[2]),
                "{}: the driver offers {:?}",
                d.name,
                f[2]
            );
        }
    }
}

#[test]
fn each_sensor_turned_on_and_off_writes_what_the_java_driver_writes() {
    let (devices, records) = reference(SENSORS);
    let mut checked = 0;
    for d in &devices {
        let lines: Vec<&Vec<String>> = records.iter().filter(|f| f[1] == d.name).collect();
        let mut keys: Vec<&str> = lines.iter().map(|f| f[2].as_str()).collect();
        keys.dedup();
        assert_eq!(d.config().sensors(), keys, "{}: the sensors", d.name);
        for f in lines {
            let (key, on) = (f[2].as_str(), f[3] == "on");
            let what = format!("{} {} {}", d.name, key, f[3]);
            let mut java = with_changes(&d.bytes, &f[4]);
            let mut config = d.config();
            let r3 = config.device().hardware_version == SHIMMER_3R;
            let rate = config.sampling_rate();
            if r3 && key == "gyro" && !on && d.bytes[3] & LN_ACCEL_ON != 0 {
                // Not the driver's: the gyro turned off while the low-noise accel stays on leaves
                // the LSM6DSV, which runs both, at the rate the sampling rate needs, where the
                // driver puts it in its low-power mode, 1.875 Hz.
                assert_eq!(java[IMU_RATE], 1, "{}: the driver's 1.875 Hz", what);
                java[IMU_RATE] = lsm6dsv_code(rate);
            }
            if r3 && key == "accel_ln" && on && d.bytes[3] & GYRO_ON == 0 {
                // Not the driver's: the low-noise accel turned on while the gyro is off takes the
                // rate the sampling rate needs, where the driver leaves the rate as it stands.
                java[IMU_RATE] = lsm6dsv_code(rate);
            }
            if r3 && key == "accel_ln" && !on && d.bytes[3] & GYRO_ON == 0 {
                // Not the driver's: the low-noise accel turned off while the gyro is off leaves
                // the LSM6DSV powered down, where the driver leaves the rate as it stands.
                assert_eq!(java[IMU_RATE], d.bytes[IMU_RATE], "{}: the driver's rate", what);
                java[IMU_RATE] = 0;
            }
            config
                .set_sensor_enabled(key, on)
                .unwrap_or_else(|e| panic!("{}: {}", what, e));
            assert_same(&what, config.bytes(), &java);
            checked += 1;
        }
    }
    assert_eq!(checked, 860, "every reference line");
}

/// Each sensor on or off as the driver reads the bytes as they stand, whether the board has it,
/// and what the library finds wrong with them: the sensors on that conflict, a sensor on the board
/// does not have, a sensor on that needs the expansion power while it is off.
#[test]
fn each_configuration_s_sensors_and_problems_are_what_the_java_driver_makes_of_them() {
    let (devices, records) = reference(STATES);
    for d in &devices {
        let config = d.config();
        let mut expected: Vec<String> = Vec::new();
        for f in records.iter().filter(|f| f[0] == "STATE" && f[1] == d.name) {
            let (key, on, board_has_it) = (f[2].as_str(), f[3] == "1", f[4] == "1");
            let what = format!("{} {}", d.name, key);
            if board_has_it {
                assert_eq!(config.sensor_enabled(key), Some(on), "{}", what);
            } else {
                assert_eq!(config.sensor_enabled(key), None, "{}", what);
                if on {
                    expected.push(format!("{} is on, but this board does not have it", key));
                }
            }
            for other in f[5].split(',').filter(|&o| o != "-") {
                expected.push(if other == key {
                    format!("{} is on two inputs at once", key)
                } else if key < other {
                    format!("{} and {} are both on, and conflict", key, other)
                } else {
                    format!("{} and {} are both on, and conflict", other, key)
                });
            }
        }
        let power: u8 = records
            .iter()
            .find(|f| f[0] == "POWER" && f[1] == d.name)
            .map(|f| f[2].parse().unwrap())
            .unwrap();
        let held = config.get("internal_exp_power").unwrap();
        if power == 1 && held == 0 {
            expected.push("the internal expansion power".to_string());
        }
        // The power the driver writes, as the library's setting writes it when asked to keep it.
        let mut kept = d.config();
        kept.set("internal_exp_power", held).unwrap();
        assert_eq!(
            kept.get("internal_exp_power"),
            Some(power as i64),
            "{}",
            d.name
        );

        let mut problems: Vec<String> = config
            .problems()
            .into_iter()
            .filter(|p| !p.starts_with("the IMU") && !p.starts_with("the wide-range accel"))
            .map(|p| match p.starts_with("the internal expansion power") {
                true => "the internal expansion power".to_string(),
                false => p,
            })
            .collect();
        problems.sort();
        expected.sort();
        expected.dedup();
        assert_eq!(problems, expected, "{}", d.name);
    }
}

/// A calibration block, which a range change rewrites.
fn block(at: usize) -> impl Iterator<Item = (usize, u8)> {
    (at..at + 21).map(|i| (i, 0xFF))
}

/// The bits each setting owns, with its side effects: no other bit may change.
fn owned_by_setting(key: &str) -> Vec<(usize, u8)> {
    match key {
        "accel_ln_range" => [(9, 0xC0)].into_iter().chain(block(34)).collect(),
        "wr_accel_range" => [(6, 0x0C)].into_iter().chain(block(97)).collect(),
        // The rate, and on a Shimmer3's LSM303AH the power mode a code of the other mode takes.
        "wr_accel_rate" => vec![(6, 0xF3)],
        "wr_accel_low_power" => vec![(6, 0xF3)],
        "gyro_range" => [(8, 0x03), (130, 0x04)]
            .into_iter()
            .chain(block(55))
            .collect(),
        "imu_rate" => vec![(7, 0xFF)],
        "mag_range" => [(8, 0xE0)].into_iter().chain(block(76)).collect(),
        "alt_mag_range" => [(8, 0xE0)].into_iter().chain(block(154)).collect(),
        "mag_rate" => vec![(8, 0x1C)],
        "alt_accel_rate" => vec![(130, 0xC0)],
        "alt_mag_rate" => vec![(131, 0x3F)],
        "pressure_resolution" => vec![(9, 0x30), (130, 0x01)],
        "gsr_range" => vec![(9, 0x0E)],
        "internal_exp_power" => vec![(9, 0x01)],
        "bluetooth_baud_rate" => vec![(30, 0xFF)],
        "bluetooth_disabled" => vec![(217, 0x08)],
        "button_start" => vec![(217, 0x20)],
        "rtc_error_leds" => vec![(217, 0x10)],
        "sd_error_leds" => vec![(217, 0x01)],
        "single_touch" => vec![(218, 0x80)],
        "low_power_autostop" => vec![(218, 0x01)],
        // Not a setting: nothing changes.
        "tcxo" => Vec::new(),
        "estimated_experiment_length" => vec![(220, 0xFF), (221, 0xFF)],
        "maximum_experiment_length" => vec![(222, 0xFF), (223, 0xFF)],
        "trial_id" => vec![(215, 0xFF)],
        "number_of_shimmers" => vec![(216, 0xFF)],
        "configuration_time" => (211..215).map(|i| (i, 0xFF)).collect(),
        "device_name" => (187..199).map(|i| (i, 0xFF)).collect(),
        "trial_name" => (199..211).map(|i| (i, 0xFF)).collect(),
        _ => panic!("{}", key),
    }
}

/// The bytes a sensor turned on or off may change: which sensors are on (3-5), their settings
/// (6-9, and a Shimmer3R's third bits of the gyro range and pressure resolution in 130), the ExG
/// chips' registers, the derived channels' and algorithms' bits, and the calibration blocks of the
/// ranges its defaults reset.
fn owned_by_sensor(i: usize) -> u8 {
    match i {
        3..=29 | 31..=33 | 34..=117 | 118..=122 | 133..=174 => 0xFF,
        130 => 0x05,
        _ => 0,
    }
}

fn assert_only_owned(what: &str, ours: &[u8], held: &[u8], owned: impl Fn(usize) -> u8) {
    for i in 0..held.len() {
        let mask = owned(i);
        assert_eq!(
            ours[i] & !mask,
            held[i] & !mask,
            "{}: byte {}, which the change does not own, changed",
            what,
            i
        );
    }
}

/// On the configurations as recorded, which the driver would rewrite in places (rates it
/// re-derives, bits it drops), each change edits only its own fields.
#[test]
fn a_change_leaves_every_other_bit_as_the_device_holds_it() {
    let (settings, setting_records) = reference(SETTINGS);
    let (_, sensor_records) = reference(SENSORS);
    for line in repo_text("tests/data/config_write_devices.txt").lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        let n = |i: usize| f[i].parse::<u8>().unwrap();
        let held = unhex(f[8]);
        let recorded = Device {
            name: f[0].to_string(),
            hardware: n(1),
            firmware: (n(2) as u16, n(3), n(4)),
            board: [n(5), n(6), n(7)],
            bytes: held.clone(),
        };
        assert!(settings.iter().any(|d| d.name == recorded.name));
        for r in setting_records
            .iter()
            .filter(|r| r[0] == "SET" && r[1] == recorded.name)
        {
            let (key, value) = (r[2].as_str(), r[3].as_str());
            let what = format!("{} {} = {:?}", recorded.name, key, value);
            let mut config = recorded.config();
            let _ = match value.parse::<i64>() {
                Ok(v) if key != "device_name" && key != "trial_name" => config.set(key, v),
                _ => config.set_text(key, value),
            };
            let owned = owned_by_setting(key);
            assert_only_owned(&what, config.bytes(), &held, |i| {
                owned.iter().filter(|o| o.0 == i).fold(0, |m, o| m | o.1)
            });
        }
        for r in sensor_records
            .iter()
            .filter(|r| r[0] == "SENSOR" && r[1] == recorded.name)
        {
            let what = format!("{} {} {}", recorded.name, r[2], r[3]);
            let mut config = recorded.config();
            config.set_sensor_enabled(&r[2], r[3] == "on").unwrap();
            assert_only_owned(&what, config.bytes(), &held, owned_by_sensor);
        }
    }
}
