//! A Verisense's operational configuration where the firmware, not the Java driver, is the
//! reference (DEV-1381): the fields the driver reads wrongly or does not have, the firmware's
//! rules for Bluetooth and USB, and which boards and firmware have which sensors and settings.
//!
//! Every expected value here is the firmware's, written out from it rather than taken from the
//! library: its layout (gOPERBytes, Includes/ASM_common_source/ASM_definitions.h),
//! docs/VERISENSE_OPERATIONAL_CONFIGURATION.md (the doc), the corrections it makes when it takes a
//! configuration (taskProcessOperationalConfig, Includes/ASM_common_source/AppMain/main.c), and its
//! board rules (Includes/ASM_common_source/HAL_Shimmer_drivers/shimmer_boards.c), each cited by
//! its symbol as the firmware's main branch has it at v2.01.003. A field's first firmware is the
//! first release on that branch to hold it.

use std::collections::{BTreeMap, BTreeSet};

use shimmer_logandstream::verisense::operational_config::{
    self, OperationalConfig, LENGTH, LENGTH_SECOND_GENERATION,
};
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

fn hw(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

fn fw(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

const IMU: HardwareVersion = HardwareVersion {
    major: 61,
    minor: 1,
};
const GSR_PLUS: HardwareVersion = HardwareVersion {
    major: 62,
    minor: 7,
};
const PULSE_PLUS_9: HardwareVersion = HardwareVersion {
    major: 68,
    minor: 9,
};
/// The first release that lets Bluetooth be off (DEV-1096), and later than every other here.
const V2_01_003: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 1,
    internal: 3,
};

/// The driver's defaults (OperationalConfigPayload.DEFAULT_OP_CONFIG_BYTES_FW_1_02_70), with
/// Bluetooth, USB, the device and recording on (GEN_CFG_0 bits 4, 3, 1 and 0).
fn defaults() -> Vec<u8> {
    let hex = "5a000000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
               183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
    let hex: String = hex.split_whitespace().collect();
    let mut bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    assert_eq!(bytes.len(), LENGTH);
    bytes[1] = 0x1B;
    bytes
}

/// The same in the second-generation layout: 92 bytes (OP_CONFIG_SIZE, ASM_definitions.h), the
/// block from byte 72 zero.
fn defaults_92() -> Vec<u8> {
    let mut bytes = defaults();
    bytes.resize(LENGTH_SECOND_GENERATION, 0);
    bytes
}

fn config(hardware: HardwareVersion, firmware: FirmwareVersion, bytes: &[u8]) -> OperationalConfig {
    OperationalConfig::new(hardware, firmware, bytes).unwrap()
}

fn has(c: &OperationalConfig, key: &str) -> bool {
    c.settings().iter().any(|s| s.key == key)
}

fn label(c: &OperationalConfig, key: &str, value: i64) -> &'static str {
    let setting = c.settings().into_iter().find(|s| s.key == key).unwrap();
    setting.options.iter().find(|o| o.0 == value).unwrap().1
}

/// Each byte a change made differ, with the bits that differ.
fn changed(before: &[u8], after: &[u8]) -> Vec<(usize, u8)> {
    assert_eq!(before.len(), after.len());
    before
        .iter()
        .zip(after)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, a ^ b))
        .collect()
}

// --- Byte 51, the times, GEN_CFG_2 ---------------------------------------------------------------

#[test]
fn byte_51_holds_the_gsr_range_in_bits_2_0_and_the_adc_oversampling_in_bits_7_4() {
    // gsrRangeSetting : 3, a spare bit, adcOversampleRate : 4 (ASM_definitions.h).
    let mut bytes = defaults();
    bytes[51] = 0x08;
    for (range, rate) in [(0u8, 0u8), (1, 8), (2, 3), (3, 5), (4, 1)] {
        let mut c = config(GSR_PLUS, fw(1, 2, 100), &bytes);
        c.set("gsr_range", range as i64).unwrap();
        c.set("adc_oversampling_rate", rate as i64).unwrap();
        assert_eq!(
            c.bytes()[51],
            rate << 4 | 0x08 | range,
            "{} {}",
            range,
            rate
        );
        assert!(changed(&bytes, c.bytes()).iter().all(|&(at, _)| at == 51));
        let back = config(GSR_PLUS, fw(1, 2, 100), c.bytes());
        assert_eq!(back.get("gsr_range"), Some(range as i64));
        assert_eq!(back.get("adc_oversampling_rate"), Some(rate as i64));
    }
    // Past 256x, the firmware takes 64x (taskProcessOperationalConfig, main.c).
    for code in 9..16u8 {
        bytes[51] = code << 4;
        let c = config(GSR_PLUS, fw(1, 2, 100), &bytes);
        assert_eq!(c.get("adc_oversampling_rate"), Some(6), "{}", code);
    }
    // The oversampling from v1.02.100 (ASM-1957).
    let mut c = config(GSR_PLUS, fw(1, 2, 99), &bytes);
    assert_eq!(c.get("adc_oversampling_rate"), None);
    assert!(c.set("adc_oversampling_rate", 1).is_err());
    assert!(has(&c, "gsr_range"));
}

#[test]
fn the_recording_times_are_four_bytes_little_endian() {
    // uint32_t start_time and end_time (ASM_definitions.h): bytes 21-24 and 25-28 (the
    // doc, §6.1).
    let bytes = defaults();
    let mut c = config(IMU, V2_01_003, &bytes);
    c.set("recording_start_time", 0x1234_5678).unwrap();
    c.set("recording_end_time", 0xFEDC_BA98).unwrap();
    assert_eq!(
        &c.bytes()[21..29],
        &[0x78, 0x56, 0x34, 0x12, 0x98, 0xBA, 0xDC, 0xFE]
    );
    assert!(changed(&bytes, c.bytes())
        .iter()
        .all(|&(at, _)| (21..29).contains(&at)));
    let back = config(IMU, V2_01_003, c.bytes());
    assert_eq!(back.get("recording_start_time"), Some(0x1234_5678));
    assert_eq!(back.get("recording_end_time"), Some(0xFEDC_BA98));
    // Held to the four bytes.
    c.set("recording_start_time", 1 << 40).unwrap();
    c.set("recording_end_time", -1).unwrap();
    assert_eq!(&c.bytes()[21..29], &[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]);
}

#[test]
fn gen_cfg_2_holds_what_each_firmware_puts_there() {
    // GEN_CFG_2 (ASM_definitions.h, the doc §3.3): the battery type bit 0, the battery 1,
    // the charging voltage 2, low-battery auto-stop off 3, the pending-events scheduler off 4, the
    // step count 5, the HR PPG channel 7-6. From v1.02.093 (ASM-1793) bits 3-2 held the passkey
    // mode, which v1.02.099 moved to the production configuration (ASM-1845).
    let ppg = hw(63, 1);
    let bytes = defaults();

    for (firmware, there) in [
        (fw(1, 2, 92), false),
        (fw(1, 2, 93), true),
        (fw(1, 2, 98), true),
        (fw(1, 2, 99), false),
        (V2_01_003, false),
    ] {
        let c = config(IMU, firmware, &bytes);
        assert_eq!(has(&c, "passkey_mode"), there, "{:?}", firmware);
    }
    let mut c = config(IMU, fw(1, 2, 93), &bytes);
    c.set("passkey_mode", 2).unwrap();
    assert_eq!(changed(&bytes, c.bytes()), [(3, 0x08)]);

    // The step count from v1.02.107, with an LSM6DS3.
    assert!(!config(IMU, fw(1, 2, 106), &bytes)
        .sensors()
        .contains(&"step_count"));
    let mut c = config(IMU, fw(1, 2, 107), &bytes);
    c.set_sensor_enabled("step_count", true).unwrap();
    assert_eq!(changed(&bytes, c.bytes()), [(3, 0x20)]);

    // The HR PPG channel from v1.02.107, with a PPG.
    assert!(!has(&config(ppg, fw(1, 2, 106), &bytes), "hr_ppg_channel"));
    assert!(!has(&config(IMU, fw(1, 2, 107), &bytes), "hr_ppg_channel"));
    let mut c = config(ppg, fw(1, 2, 107), &bytes);
    c.set("hr_ppg_channel", 2).unwrap();
    assert_eq!(changed(&bytes, c.bytes()), [(3, 0x80)]);

    // The charging voltage on a Pulse+ revision 8 from v1.02.123
    // (isBatteryChargerLtc4123PresentWithVprogConnected, hal_ltc4123.c); a second-generation
    // board has it off (taskProcessOperationalConfig, main.c).
    for (hardware, firmware, there) in [
        (hw(68, 8), fw(1, 2, 122), false),
        (hw(68, 8), fw(1, 2, 123), true),
        (hw(68, 7), fw(1, 2, 123), false),
        (PULSE_PLUS_9, V2_01_003, false),
    ] {
        let c = config(hardware, firmware, &bytes);
        assert_eq!(c.sensors().contains(&"vprog"), there, "{:?}", hardware);
    }
    let mut c = config(hw(68, 8), fw(1, 2, 123), &bytes);
    c.set_sensor_enabled("vprog", true).unwrap();
    assert_eq!(c.bytes()[3], 0x04);

    // The pending-events scheduler's off switch, with the inactivity timeout, from v1.04.008.
    for (firmware, there) in [(fw(1, 4, 7), false), (fw(1, 4, 8), true)] {
        let c = config(IMU, firmware, &bytes);
        assert_eq!(has(&c, "pending_events_scheduler_disabled"), there);
        assert_eq!(has(&c, "inactive_timeout_minutes"), there);
    }
    let mut c = config(IMU, fw(1, 4, 8), &bytes);
    c.set("pending_events_scheduler_disabled", 1).unwrap();
    assert_eq!(changed(&bytes, c.bytes()), [(3, 0x10)]);

    // Low-battery auto-stop off from v2.00.015 (DEV-366).
    for (firmware, there) in [(fw(2, 0, 14), false), (fw(2, 0, 15), true)] {
        let c = config(IMU, firmware, &bytes);
        assert_eq!(has(&c, "low_battery_auto_stop_disabled"), there);
    }
    let mut c = config(IMU, fw(2, 0, 15), &bytes);
    c.set("low_battery_auto_stop_disabled", 1).unwrap();
    assert_eq!(changed(&bytes, c.bytes()), [(3, 0x08)]);
}

#[test]
fn the_long_term_flash_bit_is_a_setting_only_before_v2_00_007() {
    // GEN_CFG_0 bit 2, which v2.00.007 retired (DEV-806): cfg0UnusedBit2 (ASM_definitions.h).
    let bytes = defaults();
    let mut c = config(IMU, fw(2, 0, 6), &bytes);
    c.set("prioritise_long_term_flash", 1).unwrap();
    assert_eq!(changed(&bytes, c.bytes()), [(1, 0x04)]);
    assert!(!has(
        &config(IMU, fw(2, 0, 7), &bytes),
        "prioritise_long_term_flash"
    ));
}

#[test]
fn byte_29_holds_the_inactivity_timeout_and_resume_recording() {
    // inactiveTimeoutMinutes : 6, resumeRecOnActivity : 1, a spare bit (ASM_definitions.h),
    // from v1.04.008.
    let mut bytes = defaults();
    bytes[29] = 0x80;
    let mut c = config(IMU, fw(1, 4, 8), &bytes);
    c.set("inactive_timeout_minutes", 45).unwrap();
    assert_eq!(c.bytes()[29], 0x80 | 45);
    c.set("resume_recording_on_activity", 1).unwrap();
    assert_eq!(c.bytes()[29], 0xC0 | 45);
    // 0..63 (the doc, §6.1).
    c.set("inactive_timeout_minutes", 100).unwrap();
    assert_eq!(c.bytes()[29], 0xFF);
    let back = config(IMU, fw(1, 4, 8), c.bytes());
    assert_eq!(back.get("inactive_timeout_minutes"), Some(63));
    assert_eq!(back.get("resume_recording_on_activity"), Some(1));
    assert!(!has(
        &config(IMU, fw(1, 4, 7), &bytes),
        "resume_recording_on_activity"
    ));
}

#[test]
fn the_general_settings_the_firmware_adds_take_its_codes() {
    // The source cases' settings, each on a board that has it: a Pulse+ revision 8 has a PPG and
    // LEDs, a GSR+ an LSM6DS3 for the step count.
    let bytes = defaults();
    let mut c = config(hw(68, 8), V2_01_003, &bytes);
    // ppgToHrChSelect, GEN_CFG_2 bits 7-6: IR, red, green, blue.
    for channel in 0..4 {
        c.set("hr_ppg_channel", channel).unwrap();
        assert_eq!(c.bytes()[3] >> 6, channel as u8);
    }
    for value in [-1, 4] {
        assert!(c.set("hr_ppg_channel", value).is_err(), "{}", value);
    }
    // inactiveTimeoutMinutes, byte 29 bits 5-0: 0..63, a value past them held to them.
    for minutes in [0, 63, 20] {
        c.set("inactive_timeout_minutes", minutes).unwrap();
        assert_eq!(c.bytes()[29], minutes as u8);
    }
    c.set("inactive_timeout_minutes", -1).unwrap();
    assert_eq!(c.bytes()[29], 0);
    c.set("inactive_timeout_minutes", 64).unwrap();
    assert_eq!(c.bytes()[29], 63);
    // resumeRecOnActivity, byte 29 bit 6.
    c.set("resume_recording_on_activity", 1).unwrap();
    assert_eq!(c.bytes()[29] & 0x40, 0x40);
    c.set("resume_recording_on_activity", 0).unwrap();
    assert_eq!(c.bytes()[29] & 0x40, 0);
    // pendingEventsSchedulerDisabled, GEN_CFG_2 bit 4: 0 is the scheduler running.
    c.set("pending_events_scheduler_disabled", 0).unwrap();
    assert_eq!(c.bytes()[3] & 0x10, 0);
    c.set("pending_events_scheduler_disabled", 1).unwrap();
    assert_eq!(c.bytes()[3] & 0x10, 0x10);
    // ledMode, GEN_CFG_3 bits 1-0: off, on and low-power; 3 is reserved (the doc, §3.4).
    for mode in 0..3 {
        c.set("led_mode", mode).unwrap();
        assert_eq!(c.bytes()[4] & 0x03, mode as u8);
    }
    for value in [-1, 3, 4] {
        assert!(c.set("led_mode", value).is_err(), "{}", value);
    }
    // chEnStepCounter, GEN_CFG_2 bit 5: the step count, a sensor.
    let mut c = config(GSR_PLUS, V2_01_003, &bytes);
    c.set_sensor_enabled("step_count", false).unwrap();
    assert_eq!(c.bytes()[3] & 0x20, 0);
    c.set_sensor_enabled("step_count", true).unwrap();
    assert_eq!(c.bytes()[3] & 0x20, 0x20);
}

// --- Values the driver misreads ------------------------------------------------------------------

#[test]
fn values_the_driver_misreads_read_as_the_firmware_holds_them() {
    let mut bytes = defaults();
    // connectionTriesPerDay, a uint8_t (ASM_definitions.h): 0..255 (the doc, §6.2).
    for tries in [0u8, 127, 128, 200, 255] {
        bytes[30] = tries;
        let c = config(IMU, V2_01_003, &bytes);
        assert_eq!(c.get("ble_connection_retries_per_day"), Some(tries as i64));
    }
    let mut c = config(IMU, V2_01_003, &bytes);
    c.set("ble_connection_retries_per_day", 250).unwrap();
    assert_eq!(c.bytes()[30], 250);

    // Every BLE_TX_POWER code the doc lists (§6.2), 0xD8 among them, is the byte itself.
    for code in [
        0x08u8, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x00, 0xFC, 0xF8, 0xF4, 0xF0, 0xEC, 0xFF, 0xD8,
    ] {
        bytes[31] = 0x00;
        let mut c = config(IMU, V2_01_003, &bytes);
        c.set("ble_tx_power", code as i64).unwrap();
        assert_eq!(c.bytes()[31], code);
        bytes[31] = code;
        assert_eq!(
            config(IMU, V2_01_003, &bytes).get("ble_tx_power"),
            Some(code as i64)
        );
    }
    assert_eq!(
        label(&config(IMU, V2_01_003, &bytes), "ble_tx_power", 0xD8),
        "-40 dBm"
    );

    // DATA_COMPRESSION_MODE 3, reserved (GEN_CFG_1 bits 1-0, the doc §3.2).
    bytes[2] |= 0x03;
    assert_eq!(
        config(IMU, V2_01_003, &bytes).get("data_compression_mode"),
        Some(3)
    );

    // The reserved FIFO modes, 2, 5 and 7 (FIFO_CTRL5 bits 2-0, the doc §5.4; and the LIS2DW12's
    // FMode, §4.4), as they are.
    let mut bytes = defaults();
    bytes[1] |= 0x40;
    for mode in [2u8, 5, 7] {
        bytes[13] = mode;
        let c = config(IMU, V2_01_003, &bytes);
        assert_eq!(c.get("accel2_gyro_fifo_mode"), Some(mode as i64));
    }
    let mut bytes = defaults();
    bytes[1] |= 0x80;
    for mode in [2u8, 5, 7] {
        bytes[8] = mode << 5;
        let c = config(IMU, V2_01_003, &bytes);
        assert_eq!(c.get("accel1_fifo_mode"), Some(mode as i64));
    }
}

#[test]
fn the_lis2dw12_rate_codes_are_the_firmware_s_in_each_mode() {
    // lis2dw12SamplingRatesHp and Lp (hal_lis2dw12.h): in high-performance mode codes 1
    // and 2 are both 12.5 Hz; in low-power mode 7 to 9 are all 200 Hz. And MODE 2 is single
    // conversion (the doc, §4.1).
    let mut bytes = defaults();
    bytes[1] |= 0x80;
    bytes[5] = 0x24;
    let c = config(IMU, V2_01_003, &bytes);
    assert_eq!(
        (c.get("accel1_rate"), c.get("accel1_mode")),
        (Some(2), Some(1))
    );
    assert_eq!(label(&c, "accel1_rate", 1), label(&c, "accel1_rate", 2));
    assert_eq!(label(&c, "accel1_rate", 2), "12.5Hz");
    let mut c = config(IMU, V2_01_003, &bytes);
    c.set("accel1_rate", 2).unwrap();
    assert_eq!(c.bytes()[5], 0x24);
    bytes[5] = 0x70;
    let c = config(IMU, V2_01_003, &bytes);
    for code in 7..10 {
        assert_eq!(label(&c, "accel1_rate", code), "200.0Hz");
    }
    bytes[5] = 0x28;
    let c = config(IMU, V2_01_003, &bytes);
    assert_eq!(c.get("accel1_mode"), Some(2));
    assert_eq!(label(&c, "accel1_mode", 2), "Single Conversion Mode");
}

// --- Bluetooth and USB ---------------------------------------------------------------------------

#[test]
fn the_firmware_never_has_bluetooth_and_usb_both_off() {
    // enforceCommsChannelInterlock (main.c): Bluetooth and USB both off is both on, and
    // GEN_CFG_0's other bits stay as they are.
    let mut bytes = defaults();
    bytes[1] = 0x9B;
    let both_on = "bluetooth_enabled and usb_enabled turned on: the firmware never has both off";

    // 1/1 to 1/0 and 0/1, each let through.
    let mut c = config(IMU, V2_01_003, &bytes);
    assert_eq!(c.set("usb_enabled", 0).unwrap(), Vec::<String>::new());
    assert_eq!(c.bytes()[1], 0x93);
    let mut c = config(IMU, V2_01_003, &bytes);
    assert_eq!(c.set("bluetooth_enabled", 0).unwrap(), Vec::<String>::new());
    assert_eq!(c.bytes()[1], 0x8B);
    // Then the other off: both on, and said.
    assert_eq!(c.set("usb_enabled", 0).unwrap(), [both_on]);
    assert_eq!(c.bytes()[1], 0x9B);
    let mut c = config(IMU, V2_01_003, &bytes);
    c.set("usb_enabled", 0).unwrap();
    assert_eq!(c.set("bluetooth_enabled", 0).unwrap(), [both_on]);
    assert_eq!(c.bytes(), &bytes[..]);
    // Either turned on from 0/1 or 1/0 is plain.
    let mut c = config(IMU, V2_01_003, &bytes);
    c.set("usb_enabled", 0).unwrap();
    assert_eq!(c.set("usb_enabled", 1).unwrap(), Vec::<String>::new());
    assert_eq!(c.bytes(), &bytes[..]);
}

#[test]
fn firmware_before_v2_01_003_keeps_bluetooth_on() {
    // DEV-1096: before v2.01.003 the firmware ran USB only while its SoftDevice was on, and ran
    // that only for Bluetooth, so with Bluetooth off it could be reached over neither (main.c,
    // isSoftDeviceNeededForUsb). Before v2.00.007 it ignored the bit, but kept it for a later
    // firmware to act on. An erased production configuration's version (0xFF) is no release.
    let mut bytes = defaults();
    bytes[1] = 0x9B;
    let kept = "bluetooth_enabled kept on: firmware before v2.01.003 cannot be reached over USB \
                with Bluetooth off";
    let unknown = "bluetooth_enabled kept on: the firmware's version is not known, and firmware \
                   before v2.01.003 cannot be reached over USB with Bluetooth off";
    for (firmware, note) in [
        (fw(1, 2, 87), kept),
        (fw(2, 0, 6), kept),
        (fw(2, 0, 7), kept),
        (fw(2, 1, 2), kept),
        (fw(255, 255, 65535), unknown),
    ] {
        let mut c = config(PULSE_PLUS_9, firmware, &bytes);
        assert_eq!(
            c.set("bluetooth_enabled", 0).unwrap(),
            [note],
            "{:?}",
            firmware
        );
        assert_eq!(c.bytes(), &bytes[..], "{:?}", firmware);
        // With USB off as well: Bluetooth still kept on, USB off.
        c.set("usb_enabled", 0).unwrap();
        assert_eq!(c.set("bluetooth_enabled", 0).unwrap(), [note]);
        assert_eq!(c.bytes()[1], 0x93);
        // Bluetooth on is let alone, whatever the firmware.
        let mut c = config(PULSE_PLUS_9, firmware, &bytes);
        assert_eq!(c.set("usb_enabled", 0).unwrap(), Vec::<String>::new());
        assert_eq!(c.bytes()[1], 0x93);
    }
    for firmware in [V2_01_003, fw(2, 2, 0), fw(3, 0, 0)] {
        let mut c = config(PULSE_PLUS_9, firmware, &bytes);
        assert_eq!(c.set("bluetooth_enabled", 0).unwrap(), Vec::<String>::new());
        assert_eq!(changed(&bytes, c.bytes()), [(1, 0x10)], "{:?}", firmware);
    }
    // Asked for USB on with Bluetooth off on old firmware: Bluetooth goes back on.
    let mut old = bytes.clone();
    old[1] = 0x8B;
    let mut c = config(PULSE_PLUS_9, fw(2, 1, 2), &old);
    assert_eq!(c.set("usb_enabled", 1).unwrap(), [kept]);
    assert_eq!(c.bytes()[1], 0x9B);
}

// --- Fields the driver does not offer ------------------------------------------------------------

#[test]
fn the_ppg_currents_and_crosstalk_are_bytes_61_to_70() {
    // ppgMaDefault, ppgMaMaxRedIr, ppgMaMaxGreenBlue, ppgAgcTargetPercentOfRange, ppgUnused,
    // ppgMaPilotLed and ppgDac1-4Crosstalk (ASM_definitions.h): the crosstalks in bits 4-0
    // (the doc, §6.5).
    let pulse_plus = hw(68, 7);
    let mut bytes = defaults();
    bytes[2] |= 0x70;
    bytes[65] = 0xA5;
    bytes[67..71].fill(0xE0);
    let mut c = config(pulse_plus, V2_01_003, &bytes);
    for (key, value) in [
        ("ppg_led_default_current", 11),
        ("ppg_led_max_current_red_ir", 22),
        ("ppg_led_max_current_green_blue", 33),
        ("ppg_agc_target_percent", 44),
        ("ppg_led_pilot_current", 55),
        ("ppg_dac1_crosstalk", 1),
        ("ppg_dac2_crosstalk", 2),
        ("ppg_dac3_crosstalk", 3),
        ("ppg_dac4_crosstalk", 31),
    ] {
        c.set(key, value).unwrap();
    }
    assert_eq!(
        &c.bytes()[61..71],
        &[11, 22, 33, 44, 0xA5, 55, 0xE1, 0xE2, 0xE3, 0xFF]
    );
    assert!(changed(&bytes, c.bytes())
        .iter()
        .all(|&(at, _)| (61..71).contains(&at)));
    let back = config(pulse_plus, V2_01_003, c.bytes());
    assert_eq!(back.get("ppg_led_pilot_current"), Some(55));
    assert_eq!(back.get("ppg_dac3_crosstalk"), Some(3));
    // Held to the driver's limits: 204 mA, 100% and 31.
    c.set("ppg_led_default_current", 300).unwrap();
    c.set("ppg_agc_target_percent", 150).unwrap();
    c.set("ppg_dac1_crosstalk", 40).unwrap();
    assert_eq!(
        (c.bytes()[61], c.bytes()[64], c.bytes()[67]),
        (204, 100, 0xFF)
    );
    // Only with a PPG, and while one of its channels is on.
    assert!(!has(
        &config(GSR_PLUS, V2_01_003, &bytes),
        "ppg_led_default_current"
    ));
    bytes[2] &= !0x74;
    assert!(!has(
        &config(pulse_plus, V2_01_003, &bytes),
        "ppg_led_default_current"
    ));
}

#[test]
fn the_lsm6ds3_fifo_threshold_is_fifo_ctrl1_and_ctrl2() {
    // The firmware writes GYRO_ACCEL2_CFG_0 to FIFO_CTRL1 and GYRO_ACCEL2_CFG_1 to FIFO_CTRL2,
    // whose bits 3-0 are the threshold's top four (LSM6DS3_configFifo, hal_lsm6ds3.c; the doc,
    // §5.1-5.2).
    let mut bytes = defaults();
    bytes[1] |= 0x60;
    bytes[11] = 0xC0;
    let mut c = config(IMU, V2_01_003, &bytes);
    c.set("accel2_gyro_fifo_threshold", 0xABC).unwrap();
    assert_eq!((c.bytes()[10], c.bytes()[11]), (0xBC, 0xCA));
    assert_eq!(
        config(IMU, V2_01_003, c.bytes()).get("accel2_gyro_fifo_threshold"),
        Some(0xABC)
    );
    // Twelve bits: more is held to 4095.
    c.set("accel2_gyro_fifo_threshold", 0x1ABC).unwrap();
    assert_eq!((c.bytes()[10], c.bytes()[11]), (0xFF, 0xCF));
    // The thresholds the source case reads: 2028, 1014, 540, 288 and 150.
    for (lsb, msb, threshold) in [
        (0xECu8, 0x07u8, 2028),
        (0xF6, 0x03, 1014),
        (0x1C, 0x02, 540),
        (0x20, 0x01, 288),
        (0x96, 0x00, 150),
    ] {
        bytes[10] = lsb;
        bytes[11] = 0xC0 | msb;
        let c = config(IMU, V2_01_003, &bytes);
        assert_eq!(c.get("accel2_gyro_fifo_threshold"), Some(threshold));
    }
    // An LSM6DSV has none: its FIFO is the firmware's own.
    assert!(!has(
        &config(hw(61, 5), V2_01_003, &bytes),
        "accel2_gyro_fifo_threshold"
    ));
}

#[test]
fn gen_cfg_3_holds_the_second_generation_sensors_and_the_led_mode() {
    // GEN_CFG_3 (ASM_definitions.h, the doc §3.4): the LED mode bits 1-0, the mag 2, the
    // ambient light 3, the skin temperature 4, the algorithm hub 5; bits 7-6 spare. From v2.00.004.
    let mut bytes = defaults();
    bytes[4] = 0xC0;
    let mut c = config(PULSE_PLUS_9, fw(2, 0, 4), &bytes);
    for (key, bit) in [
        ("mag", 0x04u8),
        ("ambient_light", 0x08),
        ("skin_temperature", 0x10),
        ("algo_hub", 0x20),
    ] {
        assert_eq!(c.sensor_enabled(key), Some(false), "{}", key);
        let before = c.bytes().to_vec();
        c.set_sensor_enabled(key, true).unwrap();
        assert_eq!(changed(&before, c.bytes()), [(4, bit)], "{}", key);
        let back = config(PULSE_PLUS_9, fw(2, 0, 4), c.bytes());
        assert_eq!(back.sensor_enabled(key), Some(true), "{}", key);
    }
    c.set("led_mode", 2).unwrap();
    assert_eq!(c.bytes()[4], 0xFE);

    // An SR61-5 has the mag and the light, not the skin temperature or the hub
    // (ShimBrd_isIrTempSupportedForHwVersion and ShimBrd_isMax32674CSupportedForHwVersion,
    // shimmer_boards.c).
    let c = config(hw(61, 5), fw(2, 0, 4), &bytes);
    assert_eq!(c.sensor_enabled("mag"), Some(false));
    assert_eq!(c.sensor_enabled("ambient_light"), Some(false));
    assert_eq!(c.sensor_enabled("skin_temperature"), None);
    assert_eq!(c.sensor_enabled("algo_hub"), None);
    // Before v2.00.004, none of them, and GEN_CFG_3 is left as the device holds it.
    let c = config(PULSE_PLUS_9, fw(2, 0, 3), &bytes);
    for key in ["mag", "ambient_light", "skin_temperature", "algo_hub"] {
        assert_eq!(c.sensor_enabled(key), None, "{}", key);
    }
    assert!(!has(&c, "led_mode"));
    let mut old = bytes.clone();
    old[4] = 0xFF;
    let mut c = config(PULSE_PLUS_9, fw(2, 0, 3), &old);
    c.set_sensor_enabled("vbatt", true).unwrap();
    assert_eq!(c.bytes()[4], 0xFF);
    // The LED mode where the board has LEDs (ShimBrd_isLedsSupportedForHwVersion,
    // shimmer_boards.c). An SR68-7 has them only in its internal revision 1, which the hardware
    // version does not hold, so not there.
    for (hardware, there) in [
        (hw(68, 7), false),
        (hw(62, 7), true),
        (hw(64, 1), true),
        (hw(61, 5), true),
        (hw(61, 6), true),
        (hw(68, 8), true),
        (PULSE_PLUS_9, true),
        (hw(61, 4), false),
        (hw(63, 1), false),
        (hw(68, 6), false),
    ] {
        let c = config(hardware, fw(2, 0, 4), &bytes);
        assert_eq!(has(&c, "led_mode"), there, "{:?}", hardware);
    }
}

#[test]
fn the_lsm6dsv_and_the_mag_are_bytes_18_to_20() {
    // LSM6DSV_CFG_0-2 (ASM_definitions.h, the doc §5b): the accel's rate in bits 3-0 and
    // range 5-4, the gyro's rate 3-0 and range 7-4, the mag's output rate 1-0; the register's own
    // codes. The source case's 0x24, 0x13 and 0x02: the accel at 30 Hz, ±8 g, the gyro at 15 Hz,
    // 250 dps, the mag at 60 Hz.
    let gen2_imu = hw(61, 5);
    let mut bytes = defaults();
    bytes[1] |= 0x60;
    bytes[4] = 0x04;
    bytes[18] = 0x24;
    bytes[19] = 0x13;
    bytes[20] = 0x02;
    let c = config(gen2_imu, fw(2, 0, 4), &bytes);
    for (key, value, name) in [
        ("lsm6dsv_accel_rate", 4, "30 Hz"),
        ("lsm6dsv_accel_range", 2, "± 8g"),
        ("lsm6dsv_gyro_rate", 3, "15 Hz"),
        ("lsm6dsv_gyro_range", 1, "250 dps"),
        ("mag_rate", 2, "60 Hz"),
    ] {
        assert_eq!(c.get(key), Some(value), "{}", key);
        assert_eq!(label(&c, key, value), name, "{}", key);
    }
    // Written to their bits; the spare bits as they were.
    bytes[18] = 0xC0;
    bytes[19] = 0x00;
    bytes[20] = 0xFC;
    let mut c = config(gen2_imu, fw(2, 0, 4), &bytes);
    for (key, value) in [
        ("lsm6dsv_accel_rate", 12),
        ("lsm6dsv_accel_range", 3),
        ("lsm6dsv_gyro_rate", 10),
        ("lsm6dsv_gyro_range", 4),
        ("mag_rate", 3),
    ] {
        c.set(key, value).unwrap();
    }
    assert_eq!(&c.bytes()[18..21], &[0xFC, 0x4A, 0xFF]);
    // Each while its sensor is on: the accel's, the gyro's, the mag's.
    for (on, keys) in [
        (0x40u8, ["lsm6dsv_accel_rate", "lsm6dsv_accel_range"]),
        (0x20, ["lsm6dsv_gyro_rate", "lsm6dsv_gyro_range"]),
    ] {
        bytes[1] = 0x1B | on;
        bytes[4] = 0;
        let c = config(gen2_imu, fw(2, 0, 4), &bytes);
        let all = [
            "lsm6dsv_accel_rate",
            "lsm6dsv_accel_range",
            "lsm6dsv_gyro_rate",
            "lsm6dsv_gyro_range",
            "mag_rate",
        ];
        for key in all {
            assert_eq!(has(&c, key), keys.contains(&key), "{} {}", on, key);
        }
    }
    // Not on a first-generation board, whose bytes 18-20 are reserved.
    bytes[1] |= 0x60;
    let c = config(hw(61, 4), fw(2, 0, 4), &bytes);
    assert!(!has(&c, "lsm6dsv_accel_rate"));
    assert!(has(&c, "accel2_gyro_rate"));
}

#[test]
fn the_second_generation_block_is_bytes_72_to_91() {
    // Bytes 72-91 (ASM_definitions.h, the doc §9 and §9a), each read while its sensor is
    // on, where the bytes reach it.
    let mut bytes = defaults_92();
    bytes[4] = 0x38;
    bytes[72..92].copy_from_slice(&[
        5, 3, 0x02, 2, 0x0B, 0xAA, 1, 0x0A, 0x07, 70, 0x01, 200, 0xD2, 0x04, 180, 0, 85, 0, 42, 1,
    ]);
    let c = config(PULSE_PLUS_9, V2_01_003, &bytes);
    for (key, value) in [
        ("light_gain", 5),
        ("light_exposure", 3),
        ("light_dark_channel", 1),
        // The source case: 2, 1 Hz.
        ("light_sample_rate", 2),
        // 0x0B: extended, refresh code 5 (16 Hz).
        ("skin_temperature_measurement", 1),
        ("skin_temperature_refresh_rate", 5),
        ("algo_operating_mode", 1),
        // 0x0A: extended, period code 2.
        ("algo_report_mode", 2),
        ("algo_report_period", 2),
        ("algo_afe_enabled", 1),
        ("algo_scd_enabled", 1),
        ("algo_auto_pd_current", 1),
        ("algo_initial_hr", 70),
        ("led_auto_brightness", 1),
        ("led_max_brightness", 200),
        ("led_lux_threshold", 1234),
        ("person_height_cm", 180),
        ("person_weight_kg", 85),
        ("person_age", 42),
        ("person_gender", 1),
    ] {
        assert_eq!(c.get(key), Some(value), "{}", key);
    }
    assert_eq!(label(&c, "light_sample_rate", 2), "1 Hz");
    // Byte 77, which the firmware no longer reads, is no setting.
    assert!(c
        .settings()
        .iter()
        .all(|s| s.key != "skin_temperature_sample_rate"));

    // Written where they live: the source cases' values, and the u16s little-endian.
    let mut c = config(PULSE_PLUS_9, V2_01_003, &defaults_92());
    for key in ["ambient_light", "skin_temperature", "algo_hub"] {
        c.set_sensor_enabled(key, true).unwrap();
    }
    for (key, value) in [
        ("light_sample_rate", 3),
        ("algo_operating_mode", 3),
        ("led_lux_threshold", 1234),
        ("person_height_cm", 0x1234),
        ("person_weight_kg", 85),
        ("person_age", 42),
        ("person_gender", 1),
        ("light_dark_channel", 1),
        ("skin_temperature_refresh_rate", 7),
        ("algo_report_period", 63),
        ("algo_scd_enabled", 1),
    ] {
        c.set(key, value).unwrap();
        assert_eq!(c.get(key), Some(value), "{}", key);
    }
    let b = c.bytes();
    assert_eq!(b[75], 3);
    assert_eq!(b[78], 3);
    assert_eq!((b[84], b[85]), (0xD2, 0x04));
    assert_eq!(
        (b[86], b[87], b[88], b[89], b[90], b[91]),
        (0x34, 0x12, 85, 0, 42, 1)
    );
    assert_eq!((b[74], b[76], b[79], b[80]), (0x02, 0x0E, 0xFC, 0x02));

    // In the 72-byte layout the block is not there: the sensors are, their settings are not.
    let mut short = bytes[..LENGTH].to_vec();
    short[4] = 0x38;
    let c = config(PULSE_PLUS_9, V2_01_003, &short);
    assert_eq!(c.sensor_enabled("algo_hub"), Some(true));
    for key in [
        "light_gain",
        "skin_temperature_measurement",
        "algo_operating_mode",
    ] {
        assert!(!has(&c, key), "{}", key);
    }
    assert!(!has(&c, "led_lux_threshold"));
    // Bytes past the 92 are kept as they are.
    let mut long = bytes.clone();
    long.extend((0..36).map(|i| i as u8));
    let mut c = config(PULSE_PLUS_9, V2_01_003, &long);
    c.set("person_age", 50).unwrap();
    assert_eq!(changed(&long, c.bytes()), [(90, 42 ^ 50)]);
    // An 86-byte configuration, without the subject's bytes 86-91 (the doc, §9a), has the block
    // to the LED lux threshold, and stays 86 bytes.
    let mut c = config(PULSE_PLUS_9, V2_01_003, &bytes[..86]);
    assert!(has(&c, "led_lux_threshold"));
    assert!(!has(&c, "person_height_cm"));
    c.set("algo_initial_hr", 60).unwrap();
    assert_eq!(changed(&bytes[..86], c.bytes()), [(81, 70 ^ 60)]);
    // An SR61-5 has the light and the LEDs, not the skin temperature or the hub.
    let c = config(hw(61, 5), V2_01_003, &bytes);
    assert!(has(&c, "light_gain"));
    assert!(has(&c, "led_lux_threshold"));
    assert!(!has(&c, "algo_operating_mode"));
    assert!(!has(&c, "person_age"));
    // The LED's brightness follows the light sensor, so a GSR+, with LEDs and no light, has its
    // LED mode only.
    let c = config(GSR_PLUS, V2_01_003, &bytes);
    assert!(has(&c, "led_mode"));
    assert!(!has(&c, "led_auto_brightness"));
    assert!(!has(&c, "led_lux_threshold"));
}

// --- Boards and the ADC --------------------------------------------------------------------------

#[test]
fn each_board_has_the_sensors_its_firmware_gives_it() {
    // shimmer_boards.c: the LIS2DW12 on the dev, GSR+ and PPG boards, the IMU to revision 4 and the
    // Pulse+ to revision 8 (ShimBrd_isLis2dw12SupportedForHwVersion); the LSM6DS3 on the dev, GSR+
    // and PPG boards and the IMU to revision 4 (ShimBrd_isLsm6ds3SupportedForHwVersion); the second
    // generation (SR61-5+, SR68-9+, ShimBrd_isSecondGenDesignForHwVersion) from v2.00.004 with the
    // LSM6DSV and mag and the light, and on the Pulse+ the skin temperature and the hub
    // (ShimBrd_isIrTempSupportedForHwVersion, ShimBrd_isMax32674CSupportedForHwVersion); a PPG on
    // the dev and PPG boards and the Pulse+ (ShimBrd_isMax86xxxSupportedForHwVersion), with no blue
    // LED on the second generation (taskProcessOperationalConfig, main.c); the GSR on the GSR+, and
    // the IMU and Pulse+ from revision 5 (ShimBrd_isGsrSupportedForHwVersion); BioZ on the dev
    // board and the Pulse+ revisions 1-4 (ShimBrd_isMax30002SupportedForHwVersion); the charging
    // voltage on the Pulse+ revision 8 from v1.02.123
    // (isBatteryChargerLtc4123PresentWithVprogConnected); the battery from v1.02.088, and the step
    // count with an LSM6DS3 or LSM6DSV from v1.02.107.
    let lsm6ds3 = ["accel1", "vbatt", "gyro", "accel2", "step_count"];
    let ppg = ["ppg_red", "ppg_ir", "ppg_green", "ppg_blue"];
    let gen2 = [
        "vbatt",
        "gyro",
        "accel2",
        "gsr",
        "step_count",
        "mag",
        "ambient_light",
    ];
    let pulse_gen2 = [&gen2[..], &["ppg_red", "ppg_ir", "ppg_green"]].concat();
    let pulse_gen2 = [&pulse_gen2[..], &["skin_temperature", "algo_hub"]].concat();
    let cases: Vec<(HardwareVersion, FirmwareVersion, Vec<&str>)> = vec![
        (IMU, V2_01_003, lsm6ds3.to_vec()),
        (hw(61, 4), V2_01_003, lsm6ds3.to_vec()),
        (
            IMU,
            fw(1, 2, 106),
            vec!["accel1", "vbatt", "gyro", "accel2"],
        ),
        (IMU, fw(1, 2, 87), vec!["accel1", "gyro", "accel2"]),
        (hw(61, 5), V2_01_003, gen2.to_vec()),
        (hw(61, 6), V2_01_003, gen2.to_vec()),
        (hw(61, 5), fw(2, 0, 3), vec!["vbatt", "gsr"]),
        (GSR_PLUS, V2_01_003, [&lsm6ds3[..], &["gsr"]].concat()),
        (hw(62, 0), V2_01_003, [&lsm6ds3[..], &["gsr"]].concat()),
        (hw(63, 1), V2_01_003, [&lsm6ds3[..], &ppg].concat()),
        (hw(63, 3), V2_01_003, [&lsm6ds3[..], &ppg].concat()),
        (
            hw(64, 1),
            V2_01_003,
            [&lsm6ds3[..], &ppg, &["bioz"]].concat(),
        ),
        (
            hw(68, 1),
            V2_01_003,
            [&["accel1", "vbatt"][..], &ppg, &["bioz"]].concat(),
        ),
        (
            hw(68, 4),
            V2_01_003,
            [&["accel1", "vbatt"][..], &ppg, &["bioz"]].concat(),
        ),
        (
            hw(68, 5),
            V2_01_003,
            [&["accel1", "vbatt"][..], &ppg, &["gsr"]].concat(),
        ),
        (
            hw(68, 6),
            V2_01_003,
            [&["accel1", "vbatt"][..], &ppg, &["gsr"]].concat(),
        ),
        (
            hw(68, 7),
            V2_01_003,
            [&["accel1", "vbatt"][..], &ppg, &["gsr"]].concat(),
        ),
        (
            hw(68, 8),
            V2_01_003,
            [&["accel1", "vbatt"][..], &ppg, &["gsr", "vprog"]].concat(),
        ),
        (
            hw(68, 8),
            fw(1, 2, 122),
            [&["accel1", "vbatt"][..], &ppg, &["gsr"]].concat(),
        ),
        (PULSE_PLUS_9, V2_01_003, pulse_gen2.clone()),
        (hw(68, 10), V2_01_003, pulse_gen2.clone()),
    ];
    for (hardware, firmware, expected) in cases {
        let ours: BTreeSet<&str> = operational_config::sensors(hardware, firmware)
            .into_iter()
            .collect();
        let expected: BTreeSet<&str> = expected.into_iter().collect();
        assert_eq!(ours, expected, "{:?} {:?}", hardware, firmware);
    }
    // The revision-0 dev board has none of the second generation's.
    let dev_board = operational_config::sensors(hw(64, 0), V2_01_003);
    for key in ["mag", "ambient_light", "skin_temperature", "algo_hub"] {
        assert!(!dev_board.contains(&key), "{}", key);
    }
}

#[test]
fn the_adc_has_one_rate_for_its_channels() {
    // The ADC runs while any of the GSR, the battery and the charging voltage is on
    // (isAnAdcChannelEnabled, hal_adc.c), at the one rate in byte 50 (adcSamplingRate,
    // ASM_definitions.h), where 0 is off (the doc, §6.3).
    let mut bytes = defaults();
    bytes[2] |= 0x80;
    bytes[3] |= 0x02;
    bytes[50] = 27;
    // The GSR turned off leaves the battery its rate.
    let mut c = config(GSR_PLUS, V2_01_003, &bytes);
    c.set_sensor_enabled("gsr", false).unwrap();
    assert_eq!(c.bytes()[50], 27);
    assert_eq!(c.get("adc_sampling_rate"), Some(27));
    // A channel turned on with the ADC off turns it on at 51.2 Hz.
    for (hardware, key) in [(GSR_PLUS, "vbatt"), (GSR_PLUS, "gsr"), (IMU, "vbatt")] {
        let mut off = defaults();
        off[50] = 0;
        let mut c = config(hardware, V2_01_003, &off);
        c.set_sensor_enabled(key, true).unwrap();
        assert_eq!(c.bytes()[50], 23, "{:?} {}", hardware, key);
    }
}

// --- Each change keeps to its own bits -----------------------------------------------------------

/// Bits in the configuration: each byte, with a mask.
type Bits = Vec<(usize, u8)>;

/// The bits each setting lives in, as the firmware lays them out (ASM_definitions.h, the
/// doc §2-§9a), and those it may change with them: a rule's other half.
fn fields(key: &str) -> (Bits, Bits) {
    let bytes = |from: usize, n: usize| (from..from + n).map(|at| (at, 0xFF)).collect::<Vec<_>>();
    let bits = |at: usize, mask: u8| vec![(at, mask)];
    let schedule = |from: usize, part: usize| match part {
        0 => bytes(from, 1),
        1 => bytes(from + 1, 2),
        2 => bytes(from + 3, 1),
        _ => bytes(from + 4, 2),
    };
    let own = match key {
        // GEN_CFG_0-3, bytes 1-4 (the doc §3).
        "bluetooth_enabled" => return (bits(1, 0x10), bits(1, 0x08)),
        "usb_enabled" => return (bits(1, 0x08), bits(1, 0x10)),
        "prioritise_long_term_flash" => bits(1, 0x04),
        "device_enabled" => bits(1, 0x02),
        "recording_enabled" => bits(1, 0x01),
        "data_compression_mode" => bits(2, 0x03),
        "hr_ppg_channel" => bits(3, 0xC0),
        "pending_events_scheduler_disabled" => bits(3, 0x10),
        "low_battery_auto_stop_disabled" => bits(3, 0x08),
        "passkey_mode" => bits(3, 0x0C),
        "battery_type" => bits(3, 0x01),
        "led_mode" => bits(4, 0x03),
        // ACCEL1_CFG_0-3, bytes 5-8 (§4); power-down is low-power mode's.
        "accel1_rate" => return (bits(5, 0xF0), bits(5, 0x0C)),
        "accel1_mode" => bits(5, 0x0C),
        "accel1_lp_mode" => bits(5, 0x03),
        "accel1_bandwidth" => bits(6, 0xC0),
        "accel1_range" => bits(6, 0x30),
        "accel1_filtered_data_type" => bits(6, 0x08),
        "accel1_low_noise" => bits(6, 0x04),
        "accel1_hp_reference_mode" => bits(7, 0x02),
        "accel1_fifo_mode" => bits(8, 0xE0),
        "accel1_fifo_threshold" => bits(8, 0x1F),
        // GYRO_ACCEL2_CFG_0-7, bytes 10-17 (§5a); the FIFO threshold follows the rate.
        "accel2_gyro_fifo_threshold" => vec![(10, 0xFF), (11, 0x0F)],
        "timer_pedo_fifo_enable" => bits(11, 0x80),
        "timer_pedo_fifo_drdy" => bits(11, 0x40),
        "gyro_fifo_decimation" => bits(12, 0x38),
        "accel2_fifo_decimation" => bits(12, 0x07),
        "accel2_gyro_rate" => {
            return (
                vec![(13, 0x78), (14, 0xF0), (15, 0xF0)],
                vec![(10, 0xFF), (11, 0x0F)],
            )
        }
        "accel2_gyro_fifo_mode" => bits(13, 0x07),
        "accel2_range" => bits(14, 0x0C),
        "accel2_bandwidth" => bits(14, 0x03),
        "gyro_range" => bits(15, 0x0C),
        "gyro_full_scale_125dps" => bits(15, 0x02),
        "gyro_high_performance_disabled" => bits(16, 0x80),
        "gyro_high_pass_filter" => bits(16, 0x40),
        "gyro_high_pass_cut_off" => bits(16, 0x30),
        "gyro_high_pass_reset" => bits(16, 0x08),
        "rounding_status" => bits(16, 0x04),
        "accel2_lpf2_selection" => bits(17, 0x80),
        "accel2_filter_cut_off" => bits(17, 0x60),
        "accel2_high_pass_slope_filter" => bits(17, 0x04),
        "accel2_low_pass_on_6d" => bits(17, 0x01),
        // LSM6DSV_CFG_0-2, bytes 18-20 (§5b).
        "lsm6dsv_accel_rate" => bits(18, 0x0F),
        "lsm6dsv_accel_range" => bits(18, 0x30),
        "lsm6dsv_gyro_rate" => bits(19, 0x0F),
        "lsm6dsv_gyro_range" => bits(19, 0xF0),
        "mag_rate" => bits(20, 0x03),
        // Bytes 21-49 (§6.1-6.2).
        "recording_start_time" => bytes(21, 4),
        "recording_end_time" => bytes(25, 4),
        "inactive_timeout_minutes" => bits(29, 0x3F),
        "resume_recording_on_activity" => bits(29, 0x40),
        "ble_connection_retries_per_day" => bytes(30, 1),
        "ble_tx_power" => bytes(31, 1),
        "data_transfer_interval_hours" => schedule(32, 0),
        "data_transfer_wakeup_time_minutes" => schedule(32, 1),
        "data_transfer_wakeup_duration_minutes" => schedule(32, 2),
        "data_transfer_retry_interval_minutes" => schedule(32, 3),
        "status_sync_interval_hours" => schedule(38, 0),
        "status_sync_wakeup_time_minutes" => schedule(38, 1),
        "status_sync_wakeup_duration_minutes" => schedule(38, 2),
        "status_sync_retry_interval_minutes" => schedule(38, 3),
        "rwc_sync_interval_hours" => schedule(44, 0),
        "rwc_sync_wakeup_time_minutes" => schedule(44, 1),
        "rwc_sync_wakeup_duration_minutes" => schedule(44, 2),
        "rwc_sync_retry_interval_minutes" => schedule(44, 3),
        // Bytes 50-54 (§6.3-6.4).
        "adc_sampling_rate" => bits(50, 0x3F),
        "adc_oversampling_rate" => bits(51, 0xF0),
        "gsr_range" => bits(51, 0x07),
        "adaptive_scheduler_interval" => bytes(52, 2),
        "adaptive_scheduler_fail_count" => bytes(54, 1),
        // Bytes 55-71 (§6.5).
        "ppg_recording_duration_seconds" => bytes(55, 2),
        "ppg_recording_interval_minutes" => bytes(57, 2),
        "ppg_sample_average" => bits(59, 0xE0),
        "ppg_adc_resolution" => bits(60, 0x60),
        "ppg_sample_rate" => bits(60, 0x1C),
        "ppg_pulse_width" => bits(60, 0x03),
        "ppg_led_default_current" => bytes(61, 1),
        "ppg_led_max_current_red_ir" => bytes(62, 1),
        "ppg_led_max_current_green_blue" => bytes(63, 1),
        "ppg_agc_target_percent" => bytes(64, 1),
        "ppg_led_pilot_current" => bytes(66, 1),
        "ppg_dac1_crosstalk" => bits(67, 0x1F),
        "ppg_dac2_crosstalk" => bits(68, 0x1F),
        "ppg_dac3_crosstalk" => bits(69, 0x1F),
        "ppg_dac4_crosstalk" => bits(70, 0x1F),
        "ppg_proximity_detection_mode" => bits(71, 0x03),
        // Bytes 72-91 (§9, §9a).
        "light_gain" => bytes(72, 1),
        "light_exposure" => bytes(73, 1),
        "light_dark_channel" => bits(74, 0x02),
        "light_sample_rate" => bytes(75, 1),
        "skin_temperature_measurement" => bits(76, 0x01),
        "skin_temperature_refresh_rate" => bits(76, 0x0E),
        "algo_operating_mode" => bytes(78, 1),
        "algo_report_mode" => bits(79, 0x03),
        "algo_report_period" => bits(79, 0xFC),
        "algo_afe_enabled" => bits(80, 0x01),
        "algo_scd_enabled" => bits(80, 0x02),
        "algo_auto_pd_current" => bits(80, 0x04),
        "algo_initial_hr" => bytes(81, 1),
        "led_auto_brightness" => bits(82, 0x01),
        "led_max_brightness" => bytes(83, 1),
        "led_lux_threshold" => bytes(84, 2),
        "person_height_cm" => bytes(86, 2),
        "person_weight_kg" => bytes(88, 2),
        "person_age" => bytes(90, 1),
        "person_gender" => bytes(91, 1),
        other => panic!("no firmware field for {}", other),
    };
    (own, Vec::new())
}

#[test]
fn each_setting_changes_only_the_bits_it_lives_in() {
    // On boards and firmware that between them have every setting: each value set changes no bit
    // outside the setting's field (and its rule's other half), and a value it holds reads back.
    let mut a = defaults();
    a[1] = 0x9B;
    let mut b = defaults();
    b[1] = 0x7B;
    let mut c = defaults();
    c[1] = 0x9B;
    c[2] = 0xF4;
    c[3] = 0x06;
    let mut d = defaults_92();
    d[1] = 0x7B;
    d[2] = 0xF0;
    d[3] = 0x22;
    d[4] = 0x3D;
    let configs = [
        (IMU, fw(1, 2, 95), a),
        (IMU, V2_01_003, b),
        (hw(68, 8), V2_01_003, c),
        (PULSE_PLUS_9, V2_01_003, d),
    ];
    let mut seen = BTreeMap::new();
    for (hardware, firmware, bytes) in &configs {
        let start = config(*hardware, *firmware, bytes);
        for setting in start.settings() {
            let (own, tied) = fields(setting.key);
            let values: Vec<i64> = if setting.options.is_empty() {
                vec![0, 1, 7, 30, 200, 255, 4000, 65535, 70000, 5_000_000_000]
            } else {
                setting.options.iter().map(|o| o.0).collect()
            };
            for value in values {
                let mut c = start.clone();
                let notes = c.set(setting.key, value).unwrap();
                for (at, bits) in changed(bytes, c.bytes()) {
                    let allowed: u8 = own
                        .iter()
                        .chain(&tied)
                        .filter(|f| f.0 == at)
                        .map(|f| f.1)
                        .fold(0, |m, b| m | b);
                    assert_eq!(
                        bits & !allowed,
                        0,
                        "{:?} {:?}: {} = {} changed byte {} bits {:02X}",
                        hardware,
                        firmware,
                        setting.key,
                        value,
                        at,
                        bits
                    );
                }
                let fits = !setting.options.is_empty() || value <= 30;
                if fits && notes.is_empty() {
                    let back = config(*hardware, *firmware, c.bytes());
                    assert_eq!(back.get(setting.key), Some(value), "{}", setting.key);
                }
            }
            seen.insert(setting.key, ());
        }
    }
    // Every one of the library's 106 settings, somewhere above: these among them.
    let all: BTreeSet<&str> = [
        "bluetooth_enabled",
        "prioritise_long_term_flash",
        "passkey_mode",
        "accel1_rate",
        "accel2_gyro_rate",
        "accel2_gyro_fifo_threshold",
        "hr_ppg_channel",
        "low_battery_auto_stop_disabled",
        "adc_oversampling_rate",
        "gsr_range",
        "ppg_dac4_crosstalk",
        "led_mode",
        "lsm6dsv_gyro_range",
        "mag_rate",
        "light_dark_channel",
        "skin_temperature_refresh_rate",
        "algo_report_period",
        "led_lux_threshold",
        "person_gender",
    ]
    .into_iter()
    .collect();
    for key in all {
        assert!(seen.contains_key(key), "{} not checked", key);
    }
    assert_eq!(seen.len(), 106);
}
