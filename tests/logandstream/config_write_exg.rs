//! The ExG chips' configuration against the Java driver (DEV-1256): their settings, the registers
//! each ExG sensor loads, and writing the registers to a device.
//!
//! tests/data/java_config_exg.txt holds what the driver makes of each change
//! (tools/java-reference/ExgConfigReference.java) on each device with an ExG board in
//! tests/data/config_write_devices.txt and tests/data/config_write_exg_devices.txt. The driver
//! regenerates a chip's registers from their settings whenever one of them changes, so a change
//! owns the chips it changes (bytes 10-19, 20-29) whole, and, for the resolution and the sensors,
//! the ExG enable bits: those must be the driver's, and every other byte the device's own. The
//! driver regenerates both chips when it writes, so on every device whose registers are already
//! as the driver makes them (all but shimmer3_exg_odd), all of bytes 10-29 must be its own.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::exg::{apply_sensor_defaults, EXG_SENSORS};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, SET_EXG_REGS_COMMAND, SET_INFOMEM_COMMAND,
};
use shimmer_host_core::logandstream::sensors::{exg_mode, ExgChip, ExgMode};

const START_MS: u64 = 1790960000000;

/// A configuration the reference starts from.
struct Device {
    name: String,
    hardware: u8,
    firmware: (u16, u8, u8),
    board: [u8; 3],
    bytes: Vec<u8>,
}

impl Device {
    fn config(&self) -> Configuration {
        self.config_of(&self.bytes)
    }

    fn config_of(&self, bytes: &[u8]) -> Configuration {
        Configuration::for_device(self.hardware, self.firmware, self.board, bytes).unwrap()
    }

    /// The registers it holds are as the driver generates them.
    fn normalised(&self) -> bool {
        self.name != "shimmer3_exg_odd"
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn devices() -> Vec<Device> {
    [
        "tests/data/config_write_devices.txt",
        "tests/data/config_write_exg_devices.txt",
    ]
    .iter()
    .flat_map(|path| {
        repo_text(path)
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                let n = |i: usize| f[i].parse::<u8>().unwrap();
                Device {
                    name: f[0].to_string(),
                    hardware: n(1),
                    firmware: (n(2) as u16, n(3), n(4)),
                    board: [n(5), n(6), n(7)],
                    bytes: unhex(f[8]),
                }
            })
            .collect::<Vec<_>>()
    })
    .collect()
}

fn device<'a>(devices: &'a [Device], name: &str) -> &'a Device {
    devices.iter().find(|d| d.name == name).unwrap()
}

/// The reference's lines of one kind, split into fields.
fn reference(kind: &str) -> Vec<Vec<String>> {
    repo_text("tests/data/java_config_exg.txt")
        .lines()
        .filter(|l| l.starts_with(&format!("{} ", kind)))
        .map(|l| l.split_whitespace().map(str::to_string).collect())
        .collect()
}

/// The registers and enable bits of bytes 0-29 a change owns: whole chips, and bytes 3 and 5's ExG
/// bits.
fn owned(chips: &[usize], enable_bits: bool) -> [u8; 30] {
    let mut owned = [0u8; 30];
    for &chip in chips {
        owned[10 + 10 * chip..20 + 10 * chip].fill(0xFF);
    }
    if enable_bits {
        owned[3] |= 0x18;
        owned[5] |= 0x18;
    }
    owned
}

/// The chips a setting regenerates, as the driver's setter does.
fn chips_set_by(key: &str) -> &'static [usize] {
    match key {
        "exg_resolution" => &[],
        "exg_reference_electrode" | "exg_chip1_ch1_gain" | "exg_chip1_ch2_gain" => &[0],
        "exg_respiration_detect_freq"
        | "exg_respiration_detect_phase"
        | "exg_chip2_ch1_gain"
        | "exg_chip2_ch2_gain" => &[1],
        _ => &[0, 1],
    }
}

/// Every byte the change owns is the driver's, and every other the device's.
fn check(what: &str, device: &Device, ours: &[u8], held: &[u8], java: &[u8], owned: &[u8; 30]) {
    for (i, &mask) in owned.iter().enumerate() {
        assert_eq!(
            ours[i] & mask,
            java[i] & mask,
            "{}: byte {} (bits {:02x}): ours {:02x}, the driver's {:02x}",
            what,
            i,
            mask,
            ours[i],
            java[i]
        );
        assert_eq!(
            ours[i] & !mask,
            held[i] & !mask,
            "{}: byte {}, which the change does not own, changed",
            what,
            i
        );
    }
    assert_eq!(ours[30..], held[30..], "{}: bytes 30 on changed", what);
    if device.normalised() {
        assert_eq!(ours[10..30], java[10..30], "{}: the registers", what);
    }
}

// --- The settings ------------------------------------------------------------------------------

#[test]
fn each_exg_board_has_the_java_driver_s_exg_settings_and_options() {
    let devices = devices();
    let mut checked = 0;
    for f in reference("OPTIONS") {
        let d = device(&devices, &f[1]);
        let config = d.config();
        let settings = config.settings();
        let setting = settings.iter().find(|s| s.key == f[2]);
        let what = format!("{} {}", f[1], f[2]);
        if f[3] == "-" {
            assert!(setting.is_none(), "{}: not the device's", what);
            assert_eq!(config.get(&f[2]), None, "{}", what);
        } else {
            let setting = setting.unwrap_or_else(|| panic!("{}: missing", what));
            let options: Vec<i64> = setting.options.iter().map(|&(v, _)| v).collect();
            let java: Vec<i64> = f[3..].iter().map(|v| v.parse().unwrap()).collect();
            assert_eq!(options, java, "{}", what);
            assert!(!setting.label.is_empty() && !setting.text && setting.read_only.is_none());
        }
        checked += 1;
    }
    assert_eq!(checked, 135, "every reference line");
}

/// The four channel gains, which have no configuration label, on every ExG board; and no ExG
/// setting at all on another board, or on a Shimmer3R with an SR37, which the driver gives none.
#[test]
fn the_channel_gains_are_on_every_exg_board_and_no_exg_setting_is_on_another() {
    let devices = devices();
    for d in &devices {
        let config = d.config();
        let keys: Vec<&str> = config
            .settings()
            .iter()
            .map(|s| s.key)
            .filter(|k| k.starts_with("exg_"))
            .collect();
        let gains = keys.iter().filter(|k| k.ends_with("_gain")).count();
        if [37, 47].contains(&d.board[0]) {
            assert_eq!(gains, 5, "{}: the gain and the four channel gains", d.name);
        } else {
            assert!(keys.is_empty(), "{}: {:?}", d.name, keys);
        }
    }
    let shimmer3r = device(&devices, "shimmer3r_exg");
    let sr37 = Configuration::for_device(10, (1, 1, 16), [37, 2, 0], &shimmer3r.bytes).unwrap();
    assert!(!sr37.settings().iter().any(|s| s.key.starts_with("exg_")));
    assert_eq!(sr37.get("exg_gain"), None);
}

/// The respiration phase's steps follow the modulation clock (SensorEXG
/// ListOfExGRespirationDetectPhase32khz and 64khz), on whatever sensor is on: the driver does not
/// lock the respiration settings while respiration is off.
#[test]
fn the_respiration_phase_steps_follow_the_modulation_clock() {
    let devices = devices();
    let mut config = device(&devices, "shimmer3_exg_ecg24").config();
    let phases = |config: &Configuration| -> Vec<(i64, &'static str)> {
        config
            .settings()
            .iter()
            .find(|s| s.key == "exg_respiration_detect_phase")
            .unwrap()
            .options
            .to_vec()
    };
    let at_32khz = phases(&config);
    assert_eq!(at_32khz.len(), 16);
    assert_eq!(at_32khz[0], (0, "0\u{B0}"));
    assert_eq!(at_32khz[10], (10, "112.5\u{B0}"));
    assert_eq!(at_32khz[15], (15, "168.75\u{B0}"));
    config.set("exg_respiration_detect_phase", 15).unwrap();
    assert!(config.set("exg_respiration_detect_freq", 1).is_ok());
    let at_64khz = phases(&config);
    assert_eq!(at_64khz.len(), 8);
    assert_eq!(at_64khz[5], (5, "112.5\u{B0}"));
    assert_eq!(at_64khz[7], (7, "157.5\u{B0}"));
    // The clock resets the phase to its default: 157.5 degrees at 64 kHz, 112.5 at 32.
    assert_eq!(config.get("exg_respiration_detect_phase"), Some(7));
    assert!(config.set("exg_respiration_detect_phase", 15).is_err());
    assert!(config.set("exg_respiration_detect_phase", 8).is_err());
    config.set("exg_respiration_detect_freq", 0).unwrap();
    assert_eq!(config.get("exg_respiration_detect_phase"), Some(10));
    config.set("exg_respiration_detect_phase", 15).unwrap();
    assert_eq!(config.get("exg_respiration_detect_phase"), Some(15));
}

/// The resolution as the driver derives it from the enable bits: 16-bit if either chip's 16-bit
/// bit is on, before any 24-bit one; 24-bit, the driver's default, with none on.
#[test]
fn the_exg_resolution_reads_from_the_enable_bits_16_bit_first() {
    let devices = devices();
    let d = device(&devices, "shimmer3_exg");
    for (byte3, byte5, resolution) in [
        (0x18, 0x00, 1),
        (0x00, 0x18, 0),
        (0x10, 0x00, 1),
        (0x00, 0x10, 0),
        (0x10, 0x10, 0),
        (0x00, 0x00, 1),
    ] {
        let mut bytes = d.bytes.clone();
        bytes[3] |= byte3;
        bytes[5] |= byte5;
        let config = d.config_of(&bytes);
        assert_eq!(
            config.get("exg_resolution"),
            Some(resolution),
            "{:02x} {:02x}",
            byte3,
            byte5
        );
    }
}

/// The configuration labels are SensorEXG.GuiLabelConfig's.
#[test]
fn the_exg_settings_carry_the_java_driver_s_configuration_labels() {
    let devices = devices();
    let config = device(&devices, "shimmer3_exg").config();
    let label = |key: &str| {
        config
            .settings()
            .iter()
            .find(|s| s.key == key)
            .unwrap()
            .label
    };
    for (key, java) in [
        ("exg_resolution", "Resolution"),
        ("exg_gain", "Gain"),
        ("exg_rate", "ExG Rate"),
        ("exg_reference_electrode", "Reference Electrode"),
        ("exg_lead_off_detection", "Lead-Off Detection"),
        ("exg_lead_off_current", "Lead-Off Current"),
        ("exg_lead_off_comparator", "Lead-Off Comparator Threshold"),
        ("exg_respiration_detect_freq", "Respiration Detection Freq"),
        (
            "exg_respiration_detect_phase",
            "Respiration Detection Phase",
        ),
    ] {
        assert_eq!(label(key), java);
    }
}

#[test]
fn each_exg_setting_reads_as_the_java_driver_reads_it() {
    let devices = devices();
    let mut checked = 0;
    for f in reference("GET") {
        let config = device(&devices, &f[1]).config();
        let java: i64 = f[3].parse().unwrap();
        assert_eq!(config.get(&f[2]), Some(java), "{} {}", f[1], f[2]);
        checked += 1;
    }
    assert_eq!(checked, 191, "every reference line");
}

/// Each setting at each of its values, on each device, writes the driver's registers; a value the
/// setting does not offer (a reference electrode or respiration phase that the chips'
/// configuration does not take) is refused, where the driver replaces it with its first option.
///
/// On an SR37 with no ExG sensor on, the driver's write clears the registers whatever was set:
/// configBytesGenerate's sensor-map check turns respiration, which an SR37 does not have, off
/// (sensorMapCheckandCorrectHwDependencies), and with no ExG sensor on that clears them
/// (setDefaultConfigForSensor). That is the write's, not the setting's: the library keeps the
/// setting as the driver sets it on an SR47-3, whose chips' clocks are not joined either, from the
/// same bytes.
#[test]
fn each_exg_setting_set_to_each_value_writes_what_the_java_driver_writes() {
    let devices = devices();
    let lines = reference("SET");
    let (mut set, mut refused, mut cleared_by_the_write) = (0, 0, 0);
    for f in &lines {
        let d = device(&devices, &f[1]);
        let (key, value) = (f[2].as_str(), f[3].parse::<i64>().unwrap());
        let mut java = unhex(&f[4]);
        let what = format!("{} {} = {}", d.name, key, value);
        let mut config = d.config();
        let offered = config
            .settings()
            .iter()
            .find(|s| s.key == key)
            .unwrap()
            .options
            .iter()
            .any(|&(v, _)| v == value);
        let result = config.set(key, value);
        if !offered {
            assert!(result.is_err(), "{}: refused", what);
            assert_eq!(config.bytes(), d.bytes, "{}: unchanged", what);
            refused += 1;
            continue;
        }
        assert_eq!(result, Ok(()), "{}", what);
        let none_on = d.bytes[3] & 0x18 == 0 && d.bytes[5] & 0x18 == 0;
        if d.board[0] == 37 && none_on && !chips_set_by(key).is_empty() {
            assert_eq!(java[10..30], d.bytes[10..30], "{}: cleared", what);
            let sr47 = lines
                .iter()
                .find(|g| g[1] == "shimmer3_exg_rev3" && g[2] == key && g[3] == f[3])
                .unwrap();
            assert_eq!(
                device(&devices, "shimmer3_exg_rev3").bytes[..30],
                d.bytes[..30]
            );
            java = unhex(&sr47[4]);
            cleared_by_the_write += 1;
        }
        let owned = owned(chips_set_by(key), key == "exg_resolution");
        check(&what, d, config.bytes(), &d.bytes, &java, &owned);
        // With no ExG channel on, the bytes have nowhere to hold the resolution: it stays the
        // driver's default, where the driver's model would keep the one set until it writes.
        let reads = if key == "exg_resolution" && none_on {
            1
        } else {
            value
        };
        assert_eq!(config.get(key), Some(reads), "{}: reads back", what);
        set += 1;
    }
    assert_eq!(
        (set, refused, cleared_by_the_write),
        (1131, 48, 60),
        "every reference line"
    );
}

/// A chip's registers, a value of 7 for the gain, a negative value: refused, the bytes unchanged.
#[test]
fn a_value_an_exg_setting_does_not_offer_is_refused() {
    let devices = devices();
    let d = device(&devices, "shimmer3_exg_ecg24");
    let mut config = d.config();
    for (key, value) in [
        ("exg_gain", 7),
        ("exg_chip1_ch1_gain", 9),
        ("exg_chip2_ch1_gain", -1),
        ("exg_rate", 7),
        ("exg_lead_off_detection", 2),
        ("exg_respiration_detect_freq", 2),
        ("exg_reference_electrode", 1),
        ("exg_reference_electrode", 3),
        ("exg_resolution", 256),
    ] {
        assert!(config.set(key, value).is_err(), "{} = {}", key, value);
    }
    assert_eq!(config.bytes(), d.bytes);
    assert!(config.set("exg_registers", 0).is_err());
}

/// Read every setting, then set each, in order, to what it read: on registers as the driver makes
/// them nothing changes (the respiration clock resets the phase, which is set after it), and on
/// any others the chip comes out as the driver regenerates it, its read-only lead-off status
/// cleared, its must-be bits forced and its 4.033 V reference cleared (ExGConfigBytesDetails
/// setExgByteArrayConstants), whatever it held.
#[test]
fn setting_each_exg_setting_to_what_it_reads_changes_only_what_the_java_driver_regenerates() {
    let devices = devices();
    for d in devices
        .iter()
        .filter(|d| d.normalised() && [37, 47].contains(&d.board[0]))
    {
        let mut config = d.config();
        let values: Vec<(&str, i64)> = config
            .settings()
            .iter()
            .filter(|s| s.key.starts_with("exg_"))
            .map(|s| (s.key, config.get(s.key).unwrap()))
            .collect();
        for (key, value) in values {
            config.set(key, value).unwrap();
        }
        assert_eq!(config.bytes(), d.bytes, "{}", d.name);
    }
    let odd = device(&devices, "shimmer3_exg_odd");
    let java = reference("SET")
        .into_iter()
        .find(|f| f[1] == odd.name && f[2] == "exg_rate" && f[3] == "2")
        .unwrap();
    let mut config = odd.config();
    config.set("exg_rate", 2).unwrap();
    assert_eq!(
        config.bytes()[10..30],
        // CONFIG2 0xD3 held: 0xC3, the 4.033 V reference (bit 4) cleared, as the driver clears it.
        unhex("82c3fd1515c03f40028702801005050000003f03")[..]
    );
    assert_eq!(config.bytes()[10..30], unhex(&java[4])[10..30]);
}

/// Settings chain, each on the bytes the last one left: a later one of the same setting wins.
#[test]
fn exg_settings_chain_each_on_the_bytes_the_last_left() {
    let devices = devices();
    let mut config = device(&devices, "shimmer3_exg_ecg24").config();
    config.set("exg_chip1_ch1_gain", 6).unwrap();
    config.set("exg_chip2_ch2_gain", 2).unwrap();
    config.set("exg_rate", 3).unwrap();
    config.set("exg_lead_off_detection", 1).unwrap();
    assert_eq!(config.get("exg_chip1_ch1_gain"), Some(6));
    assert_eq!(config.get("exg_chip1_ch2_gain"), Some(4));
    assert_eq!(config.get("exg_chip2_ch2_gain"), Some(2));
    assert_eq!(config.get("exg_rate"), Some(3));
    assert_eq!(config.get("exg_lead_off_detection"), Some(1));
    config.set("exg_rate", 1).unwrap();
    config.set("exg_rate", 5).unwrap();
    assert_eq!(config.get("exg_rate"), Some(5));
}

/// Lead-off detection as ShimmerObject.setEXGLeadOffCurrentMode sets it: DC turns chip 1's
/// comparators and RLD lead-off sense on at 22 nA and positive 90% / negative 10%; off turns the
/// comparators, the sense and the detection off on both chips, and leaves the current and
/// threshold.
#[test]
fn lead_off_detection_turns_the_comparators_and_rld_sense_on_and_off() {
    let devices = devices();
    let mut config = device(&devices, "shimmer3_exg_ecg24").config();
    config.set("exg_lead_off_detection", 1).unwrap();
    let b = config.bytes();
    assert_eq!(b[11] & 0x40, 0x40, "chip 1's comparators");
    assert_eq!(b[15] & 0x10, 0x10, "chip 1's RLD lead-off sense");
    assert_eq!(config.get("exg_lead_off_current"), Some(1));
    assert_eq!(config.get("exg_lead_off_comparator"), Some(2));
    config.set("exg_lead_off_detection", 0).unwrap();
    let b = config.bytes();
    assert_eq!((b[11] & 0x40, b[21] & 0x40), (0, 0), "the comparators");
    assert_eq!(b[15] & 0x10, 0, "the RLD lead-off sense");
    assert_eq!((b[16] & 0x0F, b[26] & 0x0F), (0, 0), "the detection");
    assert_eq!(config.get("exg_lead_off_detection"), Some(0));
    assert_eq!(config.get("exg_lead_off_current"), Some(1));
}

/// An all-zero bank comes out of any setting with the datasheet's must-be bits (CONFIG2 bit 7,
/// LOFF bit 4, RESP1 bit 1, RESP2 bit 0): as the driver's cleared registers.
#[test]
fn an_all_zero_register_bank_comes_out_of_a_setting_with_its_must_be_bits() {
    let devices = devices();
    let d = device(&devices, "shimmer3_exg");
    let cleared = reference("OFF")
        .into_iter()
        .find(|f| f[1] == d.name)
        .map(|f| unhex(&f[3])[10..30].to_vec())
        .unwrap();
    let mut bytes = d.bytes.clone();
    bytes[10..30].fill(0);
    let mut config = d.config_of(&bytes);
    config.set("exg_rate", 0).unwrap();
    assert_eq!(config.bytes()[10..30], cleared[..]);
    assert_eq!(cleared, unhex("0080100000000000020100801000000000000201"));
}

// --- The ExG sensors ---------------------------------------------------------------------------

/// Each ExG sensor turned on, at 16 sampling rates either side of each of the chips' data rates,
/// on each board and hardware with the registers cleared and on two devices with another ExG sensor
/// on in 16-bit: the driver's registers and enable bits.
#[test]
fn turning_each_exg_sensor_on_loads_the_java_driver_s_registers_at_each_sampling_rate() {
    let devices = devices();
    let mut checked = 0;
    for f in reference("PRESET") {
        let d = device(&devices, &f[1]);
        let divider: u16 = f[3].parse().unwrap();
        let mut held = d.bytes.clone();
        held[..2].copy_from_slice(&divider.to_le_bytes());
        let mut config = d.config_of(&held);
        apply_sensor_defaults(&mut config, &f[2], true);
        let what = format!("{} {} at divider {}", d.name, f[2], divider);
        check(
            &what,
            d,
            config.bytes(),
            &held,
            &unhex(&f[4]),
            &owned(&[0, 1], true),
        );
        checked += 1;
    }
    assert_eq!(checked, 576, "every reference line");
}

/// The driver turns every other ExG sensor off with the one turned off (each conflicts with the
/// others), as the sensor rules do; after any, the registers and enable bits are cleared.
#[test]
fn turning_an_exg_sensor_off_clears_the_registers_as_the_java_driver_does() {
    let devices = devices();
    let mut checked = 0;
    for f in reference("OFF") {
        let d = device(&devices, &f[1]);
        let mut config = d.config();
        apply_sensor_defaults(&mut config, &f[2], false);
        for other in EXG_SENSORS.iter().filter(|s| **s != f[2]) {
            apply_sensor_defaults(&mut config, other, false);
        }
        let what = format!("{} {} off", d.name, f[2]);
        check(
            &what,
            d,
            config.bytes(),
            &d.bytes,
            &unhex(&f[3]),
            &owned(&[0, 1], true),
        );
        checked += 1;
    }
    assert_eq!(checked, 90, "every reference line");
}

/// Turning off a sensor that is not the one on leaves the registers, as the driver does when it
/// turns an incompatible sensor off (respiration on an SR37) while another ExG sensor is on; the
/// one on, or any with none on, clears them.
#[test]
fn turning_off_an_exg_sensor_that_is_not_on_leaves_the_one_that_is() {
    let devices = devices();
    for name in ["shimmer3_sr37_ecg24", "shimmer3_exg_ecg24"] {
        let d = device(&devices, name);
        let mut config = d.config();
        for sensor in EXG_SENSORS.iter().filter(|s| **s != "ecg") {
            apply_sensor_defaults(&mut config, sensor, false);
        }
        assert_eq!(config.bytes(), d.bytes, "{}: ECG left on", name);
        apply_sensor_defaults(&mut config, "ecg", false);
        assert_eq!(
            config.bytes()[10..30],
            unhex("0080100000000000020100801000000000000201")[..]
        );
        assert_eq!(config.bytes()[3] & 0x18, 0, "{}", name);
    }
}

/// The order the driver turns them in: the new sensor on, then the one it replaces off, which
/// leaves the new one on at the resolution the old one had.
#[test]
fn turning_an_exg_sensor_on_over_another_keeps_its_resolution() {
    let devices = devices();
    let d = device(&devices, "shimmer3_exg_emg16");
    let java = reference("PRESET")
        .into_iter()
        .find(|f| f[1] == d.name && f[2] == "ecg" && f[3] == "640")
        .unwrap();
    let mut config = d.config();
    apply_sensor_defaults(&mut config, "ecg", true);
    apply_sensor_defaults(&mut config, "emg", false);
    let ours = config.bytes();
    assert_eq!(ours[10..30], unhex(&java[4])[10..30]);
    assert_eq!(ours[5] & 0x18, 0x18, "16-bit, both chips");
    assert_eq!(ours[3] & 0x18, 0);
    assert_eq!(config.get("exg_resolution"), Some(0));
}

/// The chips' data rate a preset loads follows the configuration's sampling rate as
/// ShimmerObject.setExGRateFromFreq gives it: the first of 125, 250, 500, 1000, 2000 and 4000 SPS
/// at or above the sampling rate as the driver corrects it. No divider gives exactly one of those
/// rates; these are the rates either side. A rate below 1 Hz is corrected to 1 Hz first, and one
/// above 2048 Hz to 2048 Hz.
#[test]
fn the_exg_data_rate_steps_up_past_each_of_the_chips_rates() {
    let devices = devices();
    let d = device(&devices, "shimmer3_exg");
    for (rate, code) in [
        (0.0, 0),
        (-5.0, 0),
        (1.0, 0),
        (100.0, 0),
        (124.59, 0),
        (125.07, 1),
        (200.0, 1),
        (248.24, 1),
        (250.14, 2),
        (496.48, 2),
        (504.12, 3),
        (992.97, 3),
        (1024.0, 4),
        (1927.53, 4),
        (2048.0, 5),
        (4000.0, 5),
        (8000.0, 5),
    ] {
        let mut config = d.config();
        config.set_sampling_rate(rate);
        apply_sensor_defaults(&mut config, "ecg", true);
        assert_eq!(config.get("exg_rate"), Some(code), "{} Hz", rate);
        assert_eq!(
            i64::from(config.bytes()[20] & 0x07),
            code,
            "{} Hz: chip 2",
            rate
        );
    }
}

/// Every preset sets both chips' registers as the driver does, whatever the resolution: the
/// resolution is only in the enable bits.
#[test]
fn a_preset_loads_the_same_registers_at_either_resolution() {
    let devices = devices();
    for sensor in EXG_SENSORS {
        let mut at_24 = device(&devices, "shimmer3_exg").config();
        let mut at_16 = device(&devices, "shimmer3_exg_emg16").config();
        apply_sensor_defaults(&mut at_24, sensor, true);
        apply_sensor_defaults(&mut at_16, sensor, true);
        assert_eq!(at_24.bytes()[10..30], at_16.bytes()[10..30], "{}", sensor);
        assert_eq!(at_24.get("exg_resolution"), Some(1), "{}", sensor);
        assert_eq!(at_16.get("exg_resolution"), Some(0), "{}", sensor);
        let (chip1, chip2) = (at_16.bytes()[5] & 0x10, at_16.bytes()[5] & 0x08);
        assert_eq!(chip1, 0x10, "{}", sensor);
        assert_eq!(
            chip2 != 0,
            sensor != "emg",
            "{}: EMG uses chip 1 only",
            sensor
        );
        // Loading it again changes nothing.
        let once = at_24.bytes().to_vec();
        apply_sensor_defaults(&mut at_24, sensor, true);
        assert_eq!(at_24.bytes(), once, "{}", sensor);
    }
}

/// Each preset, on a Shimmer3 and a Shimmer3R, in 24-bit and, set after it, 16-bit: the chips read
/// back as that sensor (sensors::exg_mode, which names the decoded channels, as the driver's
/// internalCheckExgModeAndUpdateSensorMap), at that resolution; loading it again changes nothing;
/// and turned off, no ExG channel is left on.
#[test]
fn each_preset_reads_back_as_its_sensor_and_loads_the_same_again() {
    let devices = devices();
    let modes = [
        ("ecg", ExgMode::Ecg),
        ("emg", ExgMode::Emg),
        ("exg_test", ExgMode::TestSignal),
        ("exg_respiration", ExgMode::Respiration),
        ("exg_custom", ExgMode::Custom),
        ("exg_three_unipolar", ExgMode::ThreeUnipolar),
    ];
    for name in ["shimmer3_exg", "shimmer3r_exg"] {
        for (sensor, mode) in modes {
            for resolution in [1, 0] {
                let what = format!("{} {} at {}", name, sensor, resolution);
                let mut config = device(&devices, name).config();
                apply_sensor_defaults(&mut config, sensor, true);
                config.set("exg_resolution", resolution).unwrap();
                let b = config.bytes().to_vec();
                let chip = |at: usize| ExgChip {
                    registers: b[at..at + 10].try_into().unwrap(),
                };
                let enabled =
                    [b[3] & 0x10, b[3] & 0x08, b[5] & 0x10, b[5] & 0x08].map(|bit| bit != 0);
                assert_eq!(exg_mode(&[chip(10), chip(20)], enabled), mode, "{}", what);
                assert_eq!(config.get("exg_resolution"), Some(resolution), "{}", what);
                apply_sensor_defaults(&mut config, sensor, true);
                assert_eq!(config.bytes(), b, "{}: again", what);
                apply_sensor_defaults(&mut config, sensor, false);
                assert_eq!(config.bytes()[3] & 0x18, 0, "{}: off", what);
                assert_eq!(config.bytes()[5] & 0x18, 0, "{}: off", what);
            }
        }
    }
}

/// The chips' joined clocks are the board's, not the registers': a preset on an SR47-3 clears a
/// clock bit the registers held, as the driver's does
/// (ShimmerVerObject.isSupportedExgChipClocksJoined), and one on an SR47-4 sets it.
#[test]
fn a_preset_sets_the_joined_clock_bit_by_the_board_whatever_the_registers_held() {
    let devices = devices();
    for (name, bit) in [("shimmer3_exg_rev3", 0x00), ("shimmer3_exg", 0x08)] {
        let d = device(&devices, name);
        let mut bytes = d.bytes.clone();
        bytes[11] ^= 0x08;
        let mut config = d.config_of(&bytes);
        apply_sensor_defaults(&mut config, "ecg", true);
        assert_eq!(config.bytes()[11] & 0x08, bit, "{}", name);
        let java = reference("PRESET")
            .into_iter()
            .find(|f| f[1] == name && f[2] == "ecg" && f[3] == "640")
            .unwrap();
        assert_eq!(config.bytes()[10..30], unhex(&java[4])[10..30], "{}", name);
    }
}

#[test]
fn a_sensor_that_is_not_an_exg_sensor_changes_nothing() {
    let devices = devices();
    let d = device(&devices, "shimmer3_exg_ecg24");
    let mut config = d.config();
    for sensor in ["gsr", "accel_ln", "exg", ""] {
        apply_sensor_defaults(&mut config, sensor, true);
        apply_sensor_defaults(&mut config, sensor, false);
    }
    assert_eq!(config.bytes(), d.bytes);
}

// --- Writing the registers to a device ---------------------------------------------------------

/// The recorded Shimmer3R, answering what a register write sends, with checksums on (one byte) as
/// its handshake leaves them: SET_EXG_REGS stores the chip's registers (or, while it logs to its SD
/// card, is refused), GET_INFOMEM answers from what it holds, the inquiry from its configuration
/// and its recorded channels, and anything else as recorded. `store` is what the device makes of
/// registers it is sent.
struct Shimmer3R {
    config: Vec<u8>,
    recorded: SessionResponder,
    channels: Vec<u8>,
    logging: bool,
    store: fn(usize, &mut [u8]),
    sent: Vec<Vec<u8>>,
}

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

impl Shimmer3R {
    fn after(p: &Traced) -> Self {
        let entries = load_session(SHIMMER3R_SESSION);
        let inquiry = entries
            .iter()
            .skip_while(|e| !(e.tx && e.data == [0x01]))
            .skip(1)
            .take_while(|e| !e.tx)
            .flat_map(|e| e.data.clone())
            .collect::<Vec<u8>>();
        Shimmer3R {
            config: p.model().config.clone(),
            recorded: SessionResponder::new(entries),
            channels: inquiry[11..inquiry.len() - 1].to_vec(),
            logging: false,
            store: |_, _| {},
            sent: Vec::new(),
        }
    }

    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        self.sent.push(w.to_vec());
        let length = || w[1] as usize;
        let at = || w[2] as usize | (w[3] as usize) << 8;
        match w[0] {
            SET_EXG_REGS_COMMAND if self.logging => framed(vec![0xFE]),
            SET_EXG_REGS_COMMAND => {
                let (chip, first, count) = (w[1] as usize, w[2] as usize, w[3] as usize);
                let start = 10 + 10 * chip + first;
                let registers = &mut self.config[start..start + count];
                registers.copy_from_slice(&w[4..4 + count]);
                (self.store)(chip, registers);
                framed(vec![0xFF])
            }
            0x8E => {
                let mut f = vec![0xFF, 0x8D, length() as u8];
                f.extend_from_slice(&self.config[at()..at() + length()]);
                framed(f)
            }
            0x01 => {
                let c = &self.config;
                let mut f = vec![0xFF, 0x02, c[0], c[1]];
                f.extend_from_slice(&c[6..10]);
                f.extend_from_slice(&c[130..133]);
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

/// Runs the protocol against the device from `out` until it is READY again: each write answered
/// 20 ms after it, each deadline ticked. The events of every call.
fn run(p: &mut Traced, device: &mut Shimmer3R, out: Output, start: u64) -> Vec<Event> {
    let mut events = out.events.clone();
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.iter().map(|w| (start + 20, w.clone())).collect();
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
        events.extend(out.events);
    }
    events
}

fn result(events: &[Event]) -> (bool, f64, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::ConfigurationResult {
                complete,
                sampling_rate,
                message,
            } => Some((*complete, *sampling_rate, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

/// The registers the driver writes for ECG on a Shimmer3R's SR47 at 51.2 Hz: chip 1, then chip 2.
fn shimmer3r_ecg_registers() -> Vec<u8> {
    let devices = devices();
    device(&devices, "shimmer3r_exg_ecg24").bytes[10..30].to_vec()
}

/// SET_EXG_REGS as the driver's writeEXGConfiguration(reg, chip) sends it: the chip (0 or 1), the
/// first register (0), the count (10) and the registers as they are, for each chip that changed;
/// then the configuration read back, the channels asked for again, and READY.
#[test]
fn writing_the_exg_registers_sends_each_changed_chip_whole_and_reads_the_configuration_back() {
    let mut p = Traced::new("exg_registers_written");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut device = Shimmer3R::after(&p);
    let registers = shimmer3r_ecg_registers();

    let out = p.write_exg_registers(&registers, t0 + 10);
    let chip1 = [&[SET_EXG_REGS_COMMAND, 0, 0, 10][..], &registers[..10]].concat();
    let chip2 = [&[SET_EXG_REGS_COMMAND, 1, 0, 10][..], &registers[10..]].concat();
    assert_eq!(SET_EXG_REGS_COMMAND, 0x61);
    assert_eq!(out.writes, vec![chip1.clone()]);
    assert_eq!(p.state(), State::Configuring);
    let events = run(&mut p, &mut device, out, t0 + 10);

    assert_eq!(device.sent[..2], [chip1, chip2]);
    assert!(device.sent[2..].iter().any(|w| w[0] == 0x8E), "read back");
    assert_eq!(device.sent.last().unwrap(), &[0x01], "the inquiry last");
    assert!(events.iter().any(|e| matches!(e, Event::Initialised(_))));
    let (complete, rate, message) = result(&events);
    assert!(complete, "{}", message);
    assert_eq!(rate, 51.2);
    assert_eq!(message, "ExG registers: both chips' written and read back");
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config[10..30], registers[..]);
    assert_eq!(p.model().exg_chips[0].registers[..], registers[..10]);
    assert_eq!(p.model().exg_chips[1].registers[..], registers[10..]);
    assert_eq!(p.model().config, device.config, "the device's, whole");
}

#[test]
fn only_the_chip_whose_registers_changed_is_written() {
    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut device = Shimmer3R::after(&p);
    let mut registers = p.model().config[10..30].to_vec();
    registers[13] = 0x60; // chip 2's channel 1 at gain 12

    let out = p.write_exg_registers(&registers, t0 + 10);
    assert_eq!(
        out.writes,
        vec![[&[SET_EXG_REGS_COMMAND, 1, 0, 10][..], &registers[10..]].concat()]
    );
    let events = run(&mut p, &mut device, out, t0 + 10);

    assert_eq!(
        device
            .sent
            .iter()
            .filter(|w| w[0] == SET_EXG_REGS_COMMAND)
            .count(),
        1
    );
    let (complete, _, message) = result(&events);
    assert!(complete);
    assert_eq!(message, "ExG registers: chip 2's written and read back");
    assert_eq!(p.model().config[10..30], registers[..]);
}

/// Registers the device stores otherwise than sent (a firmware forcing a bit, a chip's must-be
/// bits): the model takes what it stored, and the result says so.
#[test]
fn registers_the_device_stores_otherwise_are_read_back_as_it_stored_them() {
    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut device = Shimmer3R::after(&p);
    // As the SR47-4 firmware forces chip 1's CONFIG2 bit 3 (the joined clocks), and the
    // ADS1292R its CONFIG2 bit 7.
    device.store = |chip, registers| {
        registers[1] |= 0x80;
        if chip == 0 {
            registers[1] |= 0x08;
        }
    };
    let zeroed = [0u8; 20];

    let out = p.write_exg_registers(&zeroed, t0 + 10);
    let events = run(&mut p, &mut device, out, t0 + 10);

    let (complete, _, message) = result(&events);
    assert!(complete, "written; the device took it");
    assert_eq!(
        message,
        "ExG registers: both chips' written and read back; the device stored 2 byte(s) other than written"
    );
    assert_eq!(p.model().config[11], 0x88);
    assert_eq!(p.model().config[21], 0x80);
    assert_eq!(p.model().config, device.config);
}

#[test]
fn a_device_logging_to_its_sd_card_refuses_the_exg_registers() {
    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();
    let mut device = Shimmer3R::after(&p);
    device.logging = true;

    let out = p.write_exg_registers(&shimmer3r_ecg_registers(), t0 + 10);
    let events = run(&mut p, &mut device, out, t0 + 10);

    assert_eq!(
        device
            .sent
            .iter()
            .filter(|w| w[0] == SET_EXG_REGS_COMMAND)
            .count(),
        1,
        "the second chip is not sent"
    );
    let (complete, _, message) = result(&events);
    assert!(!complete);
    assert!(
        message.starts_with("ExG registers: refused (NACK)"),
        "{}",
        message
    );
    assert!(events.iter().all(|e| !matches!(e, Event::Error(_))));
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config, held, "read back, unchanged");
}

#[test]
fn the_device_s_own_exg_registers_write_nothing() {
    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config[10..30].to_vec();

    let out = p.write_exg_registers(&held, t0 + 10);

    assert!(out.writes.is_empty());
    let (complete, rate, message) = result(&out.events);
    assert!(complete);
    assert_eq!(rate, 51.2);
    assert_eq!(
        message,
        "ExG registers: already the device's; nothing written"
    );
    assert_eq!(p.state(), State::Ready, "never CONFIGURING");
}

#[test]
fn exg_registers_of_another_length_fail_the_protocol() {
    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);

    let out = p.write_exg_registers(&[0; 10], t0 + 10);

    assert!(out.writes.is_empty());
    assert!(out.events.iter().any(|e| matches!(e,
        Event::Error(m) if m == "write_exg_registers() given 10 bytes; two chips' registers are 20")));
    assert_eq!(p.state(), State::Failed);
}

/// Not before the handshake, and not while streaming: the firmware refuses it while it senses.
/// Refused unsent, and the session goes on (DEV-1694).
#[test]
fn writing_the_exg_registers_outside_ready_is_refused() {
    let mut p = Traced::new("");
    p.connect(START_MS);
    let out = p.write_exg_registers(&[0; 20], START_MS + 10);
    assert_refused_in_state(&out, "write_exg_registers", State::Connecting);
    assert_eq!(p.state(), State::Connecting);

    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.start_streaming(t0 + 10);
    let ack = framed(vec![0xFF]);
    p.receive(&ack, t0 + 30);
    assert_eq!(p.state(), State::Streaming);
    let out = p.write_exg_registers(&shimmer3r_ecg_registers(), t0 + 40);
    assert_refused_in_state(&out, "write_exg_registers", State::Streaming);
    assert_eq!(p.state(), State::Streaming);
}

/// A link lost part-way ends the write with a result that is not complete; nothing is sent on
/// another link, which is another LogAndStreamProtocol.
#[test]
fn a_link_lost_during_an_exg_register_write_ends_it_with_a_result() {
    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let out = p.write_exg_registers(&shimmer3r_ecg_registers(), t0 + 10);
    assert_eq!(out.writes.len(), 1, "chip 1 sent, chip 2 waiting");

    let out = p.link_lost("device switched off", t0 + 20);

    let (complete, _, message) = result(&out.events);
    assert!(!complete);
    assert_eq!(message, "ExG registers: not finished; the link was lost");
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Disconnected);
    assert_eq!(p.next_deadline(), None);
    let after = p.tick(t0 + 5000);
    assert!(after.writes.is_empty());
}

/// The registers a `Configuration` edits are the ones written: a preset loaded on the device's
/// configuration and written as registers leaves it holding the preset's.
#[test]
fn an_exg_preset_edited_in_the_configuration_is_written_as_its_registers() {
    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut device = Shimmer3R::after(&p);
    let model = p.model();
    let mut config = Configuration::for_device(10, (1, 1, 16), [47, 8, 1], &model.config).unwrap();
    apply_sensor_defaults(&mut config, "exg_test", true);
    config.set("exg_gain", 3).unwrap();
    let registers = config.bytes()[10..30].to_vec();

    let out = p.write_exg_registers(&registers, t0 + 10);
    let events = run(&mut p, &mut device, out, t0 + 10);

    assert!(result(&events).0);
    assert_eq!(p.model().config[10..30], registers[..]);
    assert_eq!(registers, unhex("00ab103535000000020100a31035350000000201"));
    assert!(
        !device.sent.iter().any(|w| w[0] == SET_INFOMEM_COMMAND),
        "the registers only"
    );
}
