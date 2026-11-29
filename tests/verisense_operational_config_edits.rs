//! How a Verisense's operational configuration is edited where the firmware leaves the choice to
//! the host (DEV-1381): the rate a sensor gets when it is turned on, a rate turned off with its
//! last sensor, the sensors' bits independent of each other, each setting written alone, a value
//! past its field held to it, the options' wording, Bluetooth and USB kept on every change, short
//! configurations and their padding, and codes past the options read as they are.
//!
//! The firmware takes the bytes as they are (docs/VERISENSE_OPERATIONAL_CONFIGURATION.md, the
//! doc), and resolves what it must itself (taskProcessOperationalConfig in main.c turns the
//! LSM6DS3 off while the LIS2DW12 is on), so the expected values here are the library's own, stated
//! plainly. Where the firmware decides (its reserved codes, its layout, its boards), the firmware's
//! tests hold it.

use shimmer_logandstream::verisense::operational_config::{
    OperationalConfig, LENGTH, LENGTH_BASIC, LENGTH_SECOND_GENERATION,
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

const V2_01_003: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 1,
    internal: 3,
};

/// The driver's defaults (OperationalConfigPayload.DEFAULT_OP_CONFIG_BYTES_FW_1_02_70), with
/// Bluetooth, USB, the device and recording on, every sensor off and every rate off.
fn defaults() -> Vec<u8> {
    let hex = "5a000000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
               183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
    let mut bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    bytes[1] = 0x1B;
    bytes
}

fn defaults_92() -> Vec<u8> {
    let mut bytes = defaults();
    bytes.resize(LENGTH_SECOND_GENERATION, 0);
    bytes
}

fn config(hardware: HardwareVersion, bytes: &[u8]) -> OperationalConfig {
    OperationalConfig::new(hardware, V2_01_003, bytes).unwrap()
}

fn has(c: &OperationalConfig, key: &str) -> bool {
    c.settings().iter().any(|s| s.key == key)
}

fn label(c: &OperationalConfig, key: &str, code: i64) -> Option<&'static str> {
    let s = c.settings().into_iter().find(|s| s.key == key).unwrap();
    s.options.iter().find(|o| o.0 == code).map(|o| o.1)
}

// --- Rates when a sensor is turned on and off ----------------------------------------------------

#[test]
fn a_sensor_turned_on_while_its_rate_is_off_gets_a_rate() {
    // The LIS2DW12 at 50 Hz; the LSM6DS3's accel and gyro at 52 Hz, the LSM6DSV's at 15 Hz; the
    // ADC at 128 Hz for any of its channels; the light at 1 Hz; the skin temperature's refresh
    // at 16 Hz; the algorithm hub in WHRM.
    for (hardware, bytes, key, at, mask, value) in [
        (hw(61, 1), defaults(), "accel1", 5, 0xF0, 0x40),
        (hw(61, 1), defaults(), "accel2", 14, 0xF0, 0x30),
        (hw(61, 1), defaults(), "gyro", 15, 0xF0, 0x30),
        (hw(61, 1), defaults(), "vbatt", 50, 0x3F, 19),
        (hw(62, 7), defaults(), "gsr", 50, 0x3F, 19),
        (hw(64, 1), defaults(), "bioz", 50, 0x3F, 19),
        (hw(68, 8), defaults(), "vprog", 50, 0x3F, 19),
        (hw(61, 5), defaults_92(), "accel2", 18, 0x0F, 3),
        (hw(61, 5), defaults_92(), "gyro", 19, 0x0F, 3),
        (hw(61, 5), defaults_92(), "ambient_light", 75, 0xFF, 2),
        (hw(68, 9), defaults_92(), "skin_temperature", 76, 0x0E, 0x0A),
        (hw(68, 9), defaults_92(), "algo_hub", 78, 0xFF, 1),
    ] {
        let mut c = config(hardware, &bytes);
        c.set_sensor_enabled(key, true).unwrap();
        assert_eq!(c.bytes()[at] & mask, value, "{:?} {}", hardware, key);
        // Every other byte as it was but the sensor's bit, and the algorithm hub's report mode and
        // automatic exposure control (tests/verisense_algorithm_hub.rs).
        let hub = |i: usize| key == "algo_hub" && (i == 79 || i == 80);
        let others: Vec<usize> = (0..bytes.len())
            .filter(|&i| bytes[i] != c.bytes()[i] && i != at && !hub(i))
            .collect();
        assert!(
            others.iter().all(|&i| i <= 4),
            "{:?} {}: {:?}",
            hardware,
            key,
            others
        );
    }
    // A rate already set is kept; so is one for a sensor already on.
    let mut bytes = defaults();
    bytes[5] = 0x70;
    let mut c = config(hw(61, 1), &bytes);
    c.set_sensor_enabled("accel1", true).unwrap();
    assert_eq!(c.bytes()[5], 0x70);
    let mut bytes = defaults();
    bytes[1] |= 0x80;
    let mut c = config(hw(61, 1), &bytes);
    let notes = c.set_sensor_enabled("accel1", true).unwrap();
    assert_eq!(c.bytes()[5], 0x40);
    assert_eq!(notes, ["accel1_rate set to 4"]);
    // The mag, the PPG and the step count have no rate that is off: their bits alone.
    let mut c = config(hw(68, 9), &defaults_92());
    for key in ["mag", "ppg_green", "step_count"] {
        let before = c.bytes().to_vec();
        assert_eq!(
            c.set_sensor_enabled(key, true).unwrap(),
            Vec::<String>::new()
        );
        let changed: Vec<usize> = (0..before.len())
            .filter(|&i| before[i] != c.bytes()[i])
            .collect();
        assert_eq!(changed.len(), 1, "{}", key);
    }
}

#[test]
fn a_rate_is_turned_off_with_the_last_sensor_sharing_it() {
    // The ADC's channels share its rate: the GSR off leaves the battery's, the battery off then
    // turns it off.
    let mut bytes = defaults();
    bytes[2] = 0x80;
    bytes[3] = 0x02;
    bytes[50] = 27;
    let mut c = config(hw(62, 7), &bytes);
    c.set_sensor_enabled("gsr", false).unwrap();
    assert_eq!(c.bytes()[50], 27);
    assert_eq!(
        c.set_sensor_enabled("vbatt", false).unwrap(),
        ["adc_sampling_rate set to 0"]
    );
    assert_eq!(c.bytes()[50], 0);
    // Each sensor with a rate of its own: off, its rate's off code; the rest as it was. The
    // skin temperature's off code is the slowest refresh, the algorithm hub's raw.
    let mut bytes = defaults_92();
    bytes[1] = 0xFB;
    bytes[4] = 0x38;
    bytes[5] = 0x64;
    bytes[14] = 0x5C;
    bytes[15] = 0x6C;
    bytes[75] = 5;
    bytes[76] = 0x0B;
    bytes[78] = 4;
    for (hardware, key, at, value) in [
        (hw(61, 1), "accel1", 5, 0x04),
        (hw(61, 1), "accel2", 14, 0x0C),
        (hw(61, 1), "gyro", 15, 0x0C),
        (hw(68, 9), "ambient_light", 75, 0),
        (hw(68, 9), "skin_temperature", 76, 0x01),
        (hw(68, 9), "algo_hub", 78, 0),
    ] {
        let mut c = config(hardware, &bytes);
        c.set_sensor_enabled(key, false).unwrap();
        assert_eq!(c.bytes()[at], value, "{}", key);
    }
}

#[test]
fn the_sensors_bits_are_independent() {
    // The LIS2DW12 and the LSM6DS3 on together: the firmware turns the LSM6DS3 off itself
    // (taskProcessOperationalConfig, main.c); the bits are written as they are asked for.
    let mut bytes = defaults();
    bytes[5] = 0x40;
    bytes[14] = 0x30;
    bytes[15] = 0x30;
    let mut c = config(hw(61, 1), &bytes);
    for key in ["accel1", "accel2", "gyro"] {
        assert_eq!(
            c.set_sensor_enabled(key, true).unwrap(),
            Vec::<String>::new()
        );
    }
    assert_eq!(c.bytes()[1], 0xFB);
    c.set_sensor_enabled("accel1", false).unwrap();
    assert_eq!(c.bytes()[1], 0x7B);
    c.set_sensor_enabled("accel1", true).unwrap();
    c.set_sensor_enabled("gyro", false).unwrap();
    assert_eq!(c.bytes()[1], 0xDB);
    // Bits for sensors the board lacks are cleared when a sensor is turned on or off, as the
    // firmware clears them: an SR68-9's LIS2DW12, ECG, blue PPG and charging voltage.
    let mut bytes = defaults_92();
    bytes[1..4].copy_from_slice(&[0xF8, 0xFC, 0x26]);
    bytes[50] = 23;
    let mut c = config(hw(68, 9), &bytes);
    c.set_sensor_enabled("vbatt", true).unwrap();
    assert_eq!(&c.bytes()[1..4], &[0x78, 0xF0, 0x22]);
}

// --- Settings ------------------------------------------------------------------------------------

#[test]
fn each_setting_is_written_alone() {
    // Power-down leaves the LIS2DW12's mode; the LSM6DS3's three rates and its FIFO threshold are
    // each their own.
    let mut bytes = defaults();
    bytes[5] = 0x44;
    bytes[10] = 0xD8;
    bytes[11] = 0x0F;
    let mut c = config(hw(61, 1), &bytes);
    c.set("accel1_rate", 0).unwrap();
    assert_eq!(c.bytes()[5], 0x04);
    for (key, value, at, byte) in [
        ("accel2_gyro_fifo_rate", 4, 13, 0x20),
        ("accel2_rate", 5, 14, 0x50),
        ("gyro_rate", 6, 15, 0x60),
    ] {
        c.set(key, value).unwrap();
        assert_eq!(c.bytes()[at], byte, "{}", key);
    }
    assert_eq!((c.bytes()[10], c.bytes()[11]), (0xD8, 0x0F));
    // A part's settings are there whatever its sensors' state, and written the same.
    assert_eq!(c.sensor_enabled("accel1"), Some(false));
    assert!(has(&c, "accel1_range"));
    let c = config(hw(68, 7), &defaults());
    assert!(has(&c, "ppg_sample_rate"));
    assert!(has(&c, "ppg_led_default_current"));
}

#[test]
fn a_value_past_its_field_is_held_to_it() {
    // To the field's bits, or to the doc's limits where it gives them; a reserved code it lands
    // on is refused.
    let mut bytes = defaults_92();
    bytes[2] = 0x74;
    let cases: [(HardwareVersion, &str, i64, usize, u8, u8); 22] = [
        (hw(61, 1), "bluetooth_enabled", 2, 1, 0x10, 0x10),
        (hw(61, 1), "device_enabled", -1, 1, 0x02, 0x00),
        (hw(61, 1), "ble_tx_power", 100, 31, 0xFF, 100),
        (hw(61, 1), "ble_tx_power", 256, 31, 0xFF, 0xFF),
        (hw(62, 7), "adc_sampling_rate", 43, 50, 0x3F, 43),
        (hw(62, 7), "adc_sampling_rate", 64, 50, 0x3F, 63),
        (hw(62, 7), "gsr_range", 5, 51, 0x07, 5),
        (
            hw(61, 1),
            "data_transfer_wakeup_time_minutes",
            1440,
            33,
            0xFF,
            0x9F,
        ),
        (
            hw(61, 1),
            "data_transfer_wakeup_time_minutes",
            1440,
            34,
            0xFF,
            0x05,
        ),
        (
            hw(61, 1),
            "status_sync_retry_interval_minutes",
            65535,
            42,
            0xFF,
            0x9F,
        ),
        (hw(61, 1), "rwc_sync_interval_hours", 64, 44, 0xFF, 64),
        (hw(61, 1), "accel1_fifo_threshold", 32, 8, 0x1F, 31),
        (hw(68, 7), "ppg_led_default_current", 300, 61, 0xFF, 255),
        (hw(68, 7), "ppg_agc_target_percent", 150, 64, 0xFF, 100),
        (hw(68, 7), "ppg_dac1_crosstalk", 40, 67, 0xFF, 31),
        (hw(68, 9), "algo_operating_mode", 2, 78, 0xFF, 2),
        (hw(68, 9), "algo_operating_mode", 9, 78, 0xFF, 5),
        (hw(68, 9), "light_sample_rate", 9, 75, 0xFF, 6),
        (hw(68, 9), "lsm6dsv_gyro_range", 5, 19, 0xF0, 0x50),
        (hw(68, 9), "person_height_cm", 0, 86, 0xFF, 0),
        (hw(68, 9), "person_age", 204, 90, 0xFF, 204),
        (hw(68, 9), "person_gender", 5, 91, 0xFF, 1),
    ];
    for (hardware, key, value, at, mask, expected) in cases {
        let mut c = config(hardware, &bytes);
        c.set(key, value).unwrap();
        assert_eq!(c.bytes()[at] & mask, expected, "{} = {}", key, value);
    }
    for (key, value) in [
        ("led_mode", 7),
        ("data_compression_mode", 9),
        ("ppg_sample_average", 9),
        ("algo_report_mode", 3),
    ] {
        let mut c = config(hw(68, 9), &bytes);
        assert!(c.set(key, value).is_err(), "{} = {}", key, value);
    }
}

#[test]
fn a_code_past_the_options_reads_as_it_is() {
    // But for the ADC's oversampling, which the firmware takes as 64x past 256x.
    let mut bytes = defaults();
    bytes[2] = 0x74;
    bytes[5] = 0xF0;
    bytes[13] = 0x78;
    bytes[50] = 0x3F;
    bytes[51] = 0xF0;
    bytes[59] = 0xE0;
    bytes[71] = 0xFD;
    let c = config(hw(64, 1), &bytes);
    for (key, value) in [
        ("accel1_rate", 15),
        ("accel2_gyro_fifo_rate", 15),
        ("adc_sampling_rate", 63),
        ("adc_oversampling_rate", 6),
        ("ppg_sample_average", 7),
        ("ppg_proximity_detection_mode", 253),
    ] {
        assert_eq!(c.get(key), Some(value), "{}", key);
    }
}

#[test]
fn the_options_are_worded_as_the_doc_words_them() {
    let c = config(hw(68, 7), &defaults());
    for (key, code, name) in [
        ("bluetooth_enabled", 1, "Enabled"),
        ("data_compression_mode", 0, "Off"),
        ("hr_ppg_channel", 1, "RED"),
        ("ble_tx_power", 0xD8, "-40 dBm"),
        ("ppg_proximity_detection_mode", 1, "AGC On / Driver Prox"),
        ("ppg_proximity_detection_mode", 2, "AGC On / Hybrid Prox"),
        ("ppg_adc_resolution", 0, "7.8125 / 4096"),
        ("ppg_adc_resolution", 3, "62.5 / 32768"),
        ("ppg_sample_average", 0, "1"),
        ("ppg_sample_average", 5, "32"),
        ("accel1_range", 0, "+-2g"),
        ("accel1_rate", 1, "12.5/1.6 Hz"),
        ("gsr_range", 0, "Range 0 (8k-63k or 125uS-15.87uS)"),
    ] {
        assert_eq!(label(&c, key, code), Some(name), "{} {}", key, code);
    }
    // 0xFF is not a TX power the firmware takes, nor 3 a compression mode.
    assert_eq!(label(&c, "ble_tx_power", 0xFF), None);
    assert_eq!(label(&c, "data_compression_mode", 3), None);
    // The skin temperature's refresh codes, as the medical output rates they give.
    let c = config(hw(68, 9), &defaults_92());
    assert_eq!(
        label(&c, "skin_temperature_refresh_rate", 0),
        Some("0.25 Hz")
    );
    assert_eq!(label(&c, "skin_temperature_refresh_rate", 7), Some("32 Hz"));
}

// --- Bluetooth and USB ---------------------------------------------------------------------------

#[test]
fn bluetooth_and_usb_are_kept_as_the_firmware_keeps_them_on_every_change() {
    // Whatever the change, a sensor's included: never both off (enforceCommsChannelInterlock in
    // main.c), first; then, before v2.01.003 or on no known version, Bluetooth on (DEV-1096).
    let both = "bluetooth_enabled and usb_enabled turned on: the firmware never has both off";
    let kept = "bluetooth_enabled kept on: firmware before v2.01.003 cannot be reached over USB \
                with Bluetooth off";
    for (gen_cfg_0, firmware, key, value, after, notes) in [
        (0x88u8, fw(2, 1, 2), "device_enabled", 1, 0x9Au8, vec![kept]),
        (0x80, V2_01_003, "device_enabled", 1, 0x9A, vec![both]),
        (0x90, fw(2, 1, 2), "bluetooth_enabled", 0, 0x98, vec![both]),
        (0x88, V2_01_003, "device_enabled", 1, 0x8A, vec![]),
    ] {
        let mut bytes = defaults();
        bytes[1] = gen_cfg_0;
        let mut c = OperationalConfig::new(hw(61, 1), firmware, &bytes).unwrap();
        assert_eq!(c.set(key, value).unwrap(), notes, "{:02X}", gen_cfg_0);
        assert_eq!(c.bytes()[1], after, "{:02X}", gen_cfg_0);
    }
    let mut bytes = defaults();
    bytes[1] = 0x88;
    bytes[5] = 0x40;
    let mut c = OperationalConfig::new(hw(61, 1), fw(2, 1, 2), &bytes).unwrap();
    assert_eq!(c.set_sensor_enabled("accel1", true).unwrap(), [kept]);
    assert_eq!(c.bytes()[1], 0x98);
}

// --- Lengths and firmware ------------------------------------------------------------------------

#[test]
fn a_configuration_from_50_bytes_has_the_fields_it_reaches() {
    let bytes = defaults();
    let c = config(hw(62, 7), &bytes[..LENGTH_BASIC]);
    assert!(has(&c, "rwc_sync_retry_interval_minutes"));
    assert!(!has(&c, "adc_sampling_rate"));
    let c = config(hw(62, 7), &bytes[..51]);
    assert!(has(&c, "adc_sampling_rate"));
    assert!(!has(&c, "gsr_range"));
    // A sensor's rate past the bytes is left alone.
    let mut c = config(hw(62, 7), &bytes[..LENGTH_BASIC]);
    c.set_sensor_enabled("gsr", true).unwrap();
    assert_eq!(c.bytes().len(), LENGTH_BASIC);
}

#[test]
fn a_short_configuration_is_padded_to_the_second_generation_layout() {
    // The bytes it adds are 0 but for the algorithm's subject: 175 cm, 78 kg, 30 years (the
    // firmware's defaults, the doc §9a). Its own bytes are kept, the layout marker among them.
    for length in [LENGTH_BASIC, LENGTH, 86] {
        let mut bytes = defaults_92();
        bytes[9] = 0x07;
        bytes[72..92].fill(0xAA);
        let bytes = &bytes[..length];
        let mut c = config(hw(68, 9), bytes);
        c.pad();
        let padded = c.bytes();
        assert_eq!(padded.len(), LENGTH_SECOND_GENERATION);
        assert_eq!(&padded[..length], bytes);
        let mut rest = [0u8; LENGTH_SECOND_GENERATION];
        rest[86..91].copy_from_slice(&[175, 0, 78, 0, 30]);
        assert_eq!(&padded[length..], &rest[length..], "{}", length);
        assert_eq!(c.get("person_height_cm"), Some(175));
    }
    // From 92 bytes, nothing changes.
    let mut long = defaults_92();
    long.push(0x55);
    let mut c = config(hw(68, 9), &long);
    c.pad();
    assert_eq!(c.bytes(), &long[..]);
}

#[test]
fn every_firmware_has_an_operational_configuration() {
    // Before v1.02.070, and v1.02.071, which the driver has none for: the fields their firmware
    // has.
    for firmware in [fw(1, 1, 60), fw(1, 2, 69), fw(1, 2, 71)] {
        let c = OperationalConfig::new(hw(61, 1), firmware, &defaults()).unwrap();
        assert!(has(&c, "accel1_rate"), "{:?}", firmware);
        assert!(!has(&c, "adc_sampling_rate"), "{:?}", firmware);
        assert_eq!(c.sensors(), ["accel1", "gyro", "accel2"]);
    }
}
