//! Scenarios for a Verisense's operational configuration: each setting read from the bits it
//! lives in, set and written back, and the sensors' enable bits, through the library's settings,
//! with the Java driver's results (VerisenseDevice.configBytesParse and configBytesGenerate, the
//! sensor classes' setters, API_00004_VerisenseConfigByteParsingAndGeneration).
//!
//! Where the driver is wrong by the firmware (its Includes/ASM_common_source/ASM_definitions.h and
//! docs/VERISENSE_OPERATIONAL_CONFIGURATION.md), these hold the firmware's layout: the GSR range is
//! byte 51's bits 2-0, under the ADC oversampling's 7-4; a LIS2DW12 mode of 2 is single conversion
//! and 3 reserved, and its high-performance code 2 is 12.5 Hz; the LSM6DS3's FIFO, accel and gyro
//! rates are its three registers' fields, and its FIFO threshold FIFO_CTRL1-2; the PPG's proximity
//! mode is the whole of byte 71. Where the driver and the firmware agree, they hold both's:
//! CTRL7_G's bit 7 is the gyro's high-performance mode off (G_HM_MODE), its digital high-pass
//! filter bits 6 and 3. Where the firmware leaves the choice to the host, they hold the library's:
//! a setting is written to its own field alone (a LIS2DW12 power-down leaves its mode), a sensor
//! turned on while its rate is off gets a rate, and a part's settings stay when its sensors are
//! turned off.

use shimmer_logandstream::verisense::operational_config::OperationalConfig;
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

const V1_02_088: FirmwareVersion = FirmwareVersion {
    major: 1,
    minor: 2,
    internal: 88,
};
/// The first release with the ADC's oversampling (ASM-1957).
const V1_02_100: FirmwareVersion = FirmwareVersion {
    major: 1,
    minor: 2,
    internal: 100,
};
const IMU: HardwareVersion = HardwareVersion {
    major: 61,
    minor: 1,
};
const GSR_PLUS: HardwareVersion = HardwareVersion {
    major: 62,
    minor: 7,
};
const PULSE_PLUS: HardwareVersion = HardwareVersion {
    major: 68,
    minor: 7,
};

/// The driver's defaults (OperationalConfigPayload.DEFAULT_OP_CONFIG_BYTES_FW_1_02_70).
const DEFAULTS: &str =
    "5a000000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
                        183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
/// A configured device's: the LIS2DW12 on at 25 Hz in low-power mode, ±8 g; the PPG's four
/// channels; Bluetooth, the device and recording on; the ADC off by the rate 63; the adaptive
/// scheduler at 426 minutes after 3 failures.
const ACCEL1_ON: &str =
    "5a977400003020007f00d80f00000000800000000000000000000000000003f4183c000a0f00\
                         183c000a0f00183c000a0f00ffffaa01033c000e00006328cccc1e000a0000000001";
/// The same with the LIS2DW12 off.
const ACCEL1_OFF: &str =
    "5a177400000000007f00d80f00000000800000000000000000000000000003f4183c000a0f00\
                          183c000a0f00183c000a0f00ffffaa01033c000e00006328cccc1e000a0000000001";

fn unhex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn config(hardware: HardwareVersion, bytes: &[u8]) -> OperationalConfig {
    OperationalConfig::new(hardware, V1_02_088, bytes).unwrap()
}

/// The same on firmware with the ADC's oversampling.
fn oversampling(hardware: HardwareVersion, bytes: &[u8]) -> OperationalConfig {
    OperationalConfig::new(hardware, V1_02_100, bytes).unwrap()
}

/// The configuration with byte `at` changed by `f`.
fn edited(
    hardware: HardwareVersion,
    base: &str,
    at: usize,
    f: impl Fn(u8) -> u8,
) -> OperationalConfig {
    let mut bytes = unhex(base);
    bytes[at] = f(bytes[at]);
    config(hardware, &bytes)
}

/// The value the bytes read back as, by a configuration that has only just read them.
fn read_back(c: &OperationalConfig, key: &str) -> i64 {
    config(c.hardware(), c.bytes()).get(key).unwrap()
}

// --- Each option set reads back, as API_00004 checks ---------------------------------------------

#[test]
fn each_ble_tx_power_set_reads_back() {
    let mut c = config(IMU, &unhex(DEFAULTS));
    for code in [8, 7, 6, 5, 4, 3, 2, 0, 252, 248, 244, 240, 236, 255] {
        c.set("ble_tx_power", code).unwrap();
        assert_eq!(read_back(&c, "ble_tx_power"), code);
    }
}

#[test]
fn each_lis2dw12_option_set_reads_back() {
    let mut c = config(IMU, &unhex(DEFAULTS));
    c.set_sensor_enabled("accel1", true).unwrap();
    // Each LIS2DW12_ACCEL_RATE: a code in its mode, power-down in low-power mode.
    let rates = [
        (0, 0),
        (1, 1),
        (3, 1),
        (4, 1),
        (5, 1),
        (6, 1),
        (7, 1),
        (8, 1),
        (9, 1),
        (1, 0),
        (2, 0),
        (3, 0),
        (4, 0),
        (5, 0),
        (6, 0),
        (7, 0),
        (8, 0),
        (9, 0),
    ];
    for (code, mode) in rates {
        c.set("accel1_mode", mode).unwrap();
        c.set("accel1_rate", code).unwrap();
        assert_eq!(read_back(&c, "accel1_rate"), code);
        assert_eq!(
            read_back(&c, "accel1_mode"),
            if code == 0 { 0 } else { mode }
        );
    }
    for (key, codes) in [
        ("accel1_bandwidth", &[0, 1, 2, 3][..]),
        ("accel1_range", &[0, 1, 2, 3]),
        ("accel1_lp_mode", &[0, 1, 2, 3]),
        ("accel1_mode", &[0, 1]),
        ("accel1_filtered_data_type", &[0, 1]),
        ("accel1_low_noise", &[0, 1]),
        ("accel1_hp_reference_mode", &[0, 1]),
        ("accel1_fifo_mode", &[0, 1, 3, 4, 6]),
        ("accel1_fifo_threshold", &(0..32).collect::<Vec<i64>>()),
    ] {
        for &code in codes {
            c.set(key, code).unwrap();
            assert_eq!(read_back(&c, key), code, "{} {}", key, code);
        }
    }
}

#[test]
fn each_lsm6ds3_option_set_reads_back() {
    let mut c = config(IMU, &unhex(DEFAULTS));
    c.set_sensor_enabled("accel2", true).unwrap();
    c.set_sensor_enabled("gyro", true).unwrap();
    for (key, codes) in [
        ("accel2_range", &[0, 2, 3, 1][..]),
        ("gyro_range", &[0, 1, 2, 3]),
        // The driver's one rate is three registers' (FIFO_CTRL5, CTRL1_XL and CTRL2_G), the FIFO's
        // and the accel's to 6.66 kHz (the doc, §5.4-5.6).
        ("accel2_gyro_fifo_rate", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
        ("accel2_rate", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]),
        ("gyro_rate", &[0, 1, 2, 3, 4, 5, 6, 7, 8]),
        ("gyro_fifo_decimation", &[0, 1, 2, 3, 4, 5, 6, 7]),
        ("accel2_fifo_decimation", &[0, 1, 2, 3, 4, 5, 6, 7]),
        ("accel2_gyro_fifo_mode", &[0, 1, 3, 4, 6]),
        ("accel2_bandwidth", &[0, 1, 2, 3]),
        ("gyro_high_pass_cut_off", &[0, 1, 2, 3]),
    ] {
        for &code in codes {
            c.set(key, code).unwrap();
            assert_eq!(read_back(&c, key), code, "{} {}", key, code);
        }
    }
}

#[test]
fn the_battery_turned_on_reads_back_on() {
    let mut c = config(IMU, &unhex(DEFAULTS));
    c.set_sensor_enabled("vbatt", true).unwrap();
    assert_eq!(config(IMU, c.bytes()).sensor_enabled("vbatt"), Some(true));
    // Turned on with the ADC off, it runs at 128 Hz.
    assert_eq!(read_back(&c, "adc_sampling_rate"), 19);
}

#[test]
fn each_gsr_range_set_reads_back() {
    let mut c = config(GSR_PLUS, &unhex(DEFAULTS));
    c.set_sensor_enabled("gsr", true).unwrap();
    for code in 0..=4 {
        c.set("gsr_range", code).unwrap();
        assert_eq!(read_back(&c, "gsr_range"), code);
    }
}

#[test]
fn each_max86916_option_set_reads_back() {
    let mut c = config(PULSE_PLUS, &unhex(DEFAULTS));
    for k in ["ppg_blue", "ppg_green", "ppg_ir", "ppg_red"] {
        c.set_sensor_enabled(k, true).unwrap();
    }
    for (key, codes) in [
        ("ppg_adc_resolution", &[0, 1, 2, 3][..]),
        ("ppg_pulse_width", &[0, 1, 2, 3]),
        ("ppg_sample_average", &[0, 1, 2, 3, 4, 5]),
        ("ppg_sample_rate", &[0, 1, 2, 3, 4, 5, 6, 7]),
        ("ppg_proximity_detection_mode", &[0, 1, 2]),
    ] {
        for &code in codes {
            c.set(key, code).unwrap();
            assert_eq!(read_back(&c, key), code, "{} {}", key, code);
        }
    }
}

// --- The configuration's own settings ------------------------------------------------------------

#[test]
fn the_bluetooth_flag_reads_from_gen_cfg_0_bit_4() {
    let c = config(IMU, &unhex(ACCEL1_ON));
    assert_eq!(c.get("bluetooth_enabled"), Some(1));
    let c = edited(IMU, ACCEL1_ON, 1, |b| b & !0x10);
    assert_eq!(c.get("bluetooth_enabled"), Some(0));
    assert_eq!(c.get("usb_enabled"), Some(0));
}

// --- The LIS2DW12 ------------------------------------------------------------------------------

#[test]
fn the_lis2dw12_is_on_by_its_enable_bit() {
    assert_eq!(
        edited(IMU, ACCEL1_OFF, 1, |b| b | 0x80).sensor_enabled("accel1"),
        Some(true)
    );
    assert_eq!(
        config(IMU, &unhex(ACCEL1_OFF)).sensor_enabled("accel1"),
        Some(false)
    );
}

#[test]
fn the_lis2dw12_range_reads_from_accel1_cfg_1_bits_5_4() {
    for range in 0..4u8 {
        let c = edited(IMU, ACCEL1_ON, 6, |b| (b & 0xCF) | range << 4);
        assert_eq!(c.get("accel1_range"), Some(range as i64));
    }
}

#[test]
fn the_lis2dw12_range_set_reads_back_and_is_written_to_its_bits() {
    let mut c = edited(IMU, ACCEL1_ON, 6, |b| b & 0xCF);
    for range in [1, 2, 3, 0] {
        c.set("accel1_range", range).unwrap();
        assert_eq!(c.get("accel1_range"), Some(range));
        assert_eq!((c.bytes()[6] >> 4 & 0x03) as i64, range);
    }
}

#[test]
fn the_lis2dw12_mode_reads_as_its_register_holds_it() {
    // Single conversion (2) and the reserved code (3) as they are (the doc, §4.1), where the
    // driver reads both as high-performance mode.
    for (bits, mode) in [(0u8, 0), (1, 1), (2, 2), (3, 3)] {
        let c = edited(IMU, ACCEL1_ON, 5, |b| (b & 0xF3) | bits << 2);
        assert_eq!(c.get("accel1_mode"), Some(mode), "{}", bits);
    }
}

#[test]
fn the_lis2dw12_rate_reads_as_its_code_in_either_mode() {
    // Low-power mode, as the device's configuration holds it. Each code is labelled with its rate
    // in both modes where they differ: 1.6 Hz for code 1 and 200 Hz for codes 7-9 in low-power
    // mode, as the driver and the firmware (lis2dw12SamplingRatesLp, hal_lis2dw12.h) both have
    // them.
    let labels = [
        "Power-down",
        "12.5/1.6 Hz",
        "12.5 Hz",
        "25 Hz",
        "50 Hz",
        "100 Hz",
        "200 Hz",
        "400/200 Hz",
        "800/200 Hz",
        "1600/200 Hz",
    ];
    for code in 0..10u8 {
        let c = edited(IMU, ACCEL1_ON, 5, |b| (b & 0x0F) | code << 4);
        assert_eq!(c.get("accel1_mode"), Some(0));
        assert_eq!(c.get("accel1_rate"), Some(code as i64));
        let rate = c
            .settings()
            .into_iter()
            .find(|s| s.key == "accel1_rate")
            .unwrap();
        let label = rate.options.iter().find(|o| o.0 == code as i64).unwrap().1;
        assert_eq!(label, labels[code as usize]);
    }
    // In high-performance mode, code 2 is 12.5 Hz (lis2dw12SamplingRatesHp, hal_lis2dw12.h), where
    // the driver reads power-down in low-power mode.
    let c = edited(IMU, ACCEL1_ON, 5, |b| (b & 0x03) | 0x24);
    assert_eq!(
        (c.get("accel1_rate"), c.get("accel1_mode")),
        (Some(2), Some(1))
    );
    let c = edited(IMU, ACCEL1_ON, 5, |b| (b & 0x03) | 0x94);
    assert_eq!(
        (c.get("accel1_rate"), c.get("accel1_mode")),
        (Some(9), Some(1))
    );
}

#[test]
fn the_lis2dw12_rate_set_is_written_as_its_code() {
    let mut c = config(IMU, &unhex(ACCEL1_ON));
    for code in 0..=6 {
        c.set("accel1_mode", 0).unwrap();
        c.set("accel1_rate", code).unwrap();
        assert_eq!(c.get("accel1_rate"), Some(code));
        assert_eq!((c.bytes()[5] >> 4) as i64, code);
    }
    for code in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] {
        c.set("accel1_mode", 1).unwrap();
        c.set("accel1_rate", code).unwrap();
        assert_eq!(c.get("accel1_rate"), Some(code));
        assert_eq!((c.bytes()[5] >> 4) as i64, code);
        // The mode is its own field: power-down leaves it, where the driver's setAccelRate takes
        // low-power mode.
        assert_eq!(c.get("accel1_mode"), Some(1));
    }
}

#[test]
fn the_lis2dw12_low_power_mode_reads_from_accel1_cfg_0_bits_1_0() {
    for lp in 0..4u8 {
        let c = edited(IMU, ACCEL1_ON, 5, |b| (b & 0xFC) | lp);
        assert_eq!(c.get("accel1_lp_mode"), Some(lp as i64));
    }
}

#[test]
fn the_lis2dw12_filters_read_from_their_bits() {
    let c = edited(IMU, ACCEL1_ON, 6, |b| b | 0x08);
    assert_eq!(c.get("accel1_filtered_data_type"), Some(1));
    let c = edited(IMU, ACCEL1_ON, 6, |b| b | 0x04);
    assert_eq!(c.get("accel1_low_noise"), Some(1));
    let c = edited(IMU, ACCEL1_ON, 7, |b| b | 0x02);
    assert_eq!(c.get("accel1_hp_reference_mode"), Some(1));
    for mode in [0u8, 1] {
        for bw in 0..4u8 {
            let mut bytes = unhex(ACCEL1_ON);
            bytes[5] = (bytes[5] & 0xF3) | mode << 2;
            bytes[6] = (bytes[6] & 0x3F) | bw << 6;
            assert_eq!(config(IMU, &bytes).get("accel1_bandwidth"), Some(bw as i64));
        }
    }
    for fifo in [0u8, 1, 3, 4, 6] {
        let c = edited(IMU, ACCEL1_ON, 8, |b| (b & 0x1F) | fifo << 5);
        assert_eq!(c.get("accel1_fifo_mode"), Some(fifo as i64));
    }
}

#[test]
fn the_lis2dw12_settings_are_written_to_their_bits_and_stay_when_it_is_off() {
    let mut c = config(IMU, &unhex(ACCEL1_ON));
    c.set_sensor_enabled("accel1", true).unwrap();
    for (key, value) in [
        ("accel1_filtered_data_type", 1),
        ("accel1_low_noise", 1),
        ("accel1_hp_reference_mode", 1),
        ("accel1_range", 3),
        ("accel1_mode", 0),
        ("accel1_rate", 6),
        ("accel1_bandwidth", 3),
        ("accel1_fifo_mode", 0),
        ("accel1_lp_mode", 0),
    ] {
        c.set(key, value).unwrap();
    }
    let b = c.bytes();
    assert_eq!(b[1] & 0x80, 0x80);
    assert_eq!(b[5], 0x60);
    assert_eq!(b[6], 0xFC);
    assert_eq!(b[7] & 0x02, 0x02);
    assert_eq!(b[8] >> 5, 0);
    // Turned off, its rate is power-down; its other settings stay as they are, and are settings
    // still (the firmware ignores them while it is off).
    let before = c.bytes().to_vec();
    c.set_sensor_enabled("accel1", false).unwrap();
    assert_eq!(c.bytes()[1] & 0x80, 0);
    assert_eq!(c.bytes()[5], before[5] & 0x0F);
    assert_eq!(&c.bytes()[6..9], &before[6..9]);
    // And written with it off as with it on: the source's second half.
    for (key, value) in [
        ("accel1_filtered_data_type", 0),
        ("accel1_low_noise", 0),
        ("accel1_hp_reference_mode", 0),
        ("accel1_range", 2),
        ("accel1_mode", 1),
        ("accel1_rate", 9),
        ("accel1_bandwidth", 2),
        ("accel1_fifo_mode", 1),
        ("accel1_lp_mode", 3),
    ] {
        c.set(key, value).unwrap();
    }
    let b = c.bytes();
    assert_eq!(b[1] & 0x80, 0);
    assert_eq!(b[5], 0x97);
    assert_eq!(b[6] & 0xFC, 0xA0);
    assert_eq!(b[7] & 0x02, 0);
    assert_eq!(b[8] >> 5, 1);
}

// --- The LSM6DS3 -------------------------------------------------------------------------------

#[test]
fn the_lsm6ds3_accel_and_gyro_are_on_by_their_enable_bits() {
    let c = edited(IMU, ACCEL1_OFF, 1, |_| 0x57);
    assert_eq!(
        (c.sensor_enabled("accel2"), c.sensor_enabled("gyro")),
        (Some(true), Some(false))
    );
    let c = edited(IMU, ACCEL1_OFF, 1, |_| 0x37);
    assert_eq!(
        (c.sensor_enabled("accel2"), c.sensor_enabled("gyro")),
        (Some(false), Some(true))
    );
    let c = config(IMU, &unhex(ACCEL1_OFF));
    assert_eq!(
        (c.sensor_enabled("accel2"), c.sensor_enabled("gyro")),
        (Some(false), Some(false))
    );
}

/// The device's configuration with the LSM6DS3's accel and gyro on and one byte changed.
fn lsm6ds3(at: usize, f: impl Fn(u8) -> u8) -> OperationalConfig {
    let mut bytes = unhex(ACCEL1_OFF);
    bytes[1] |= 0x60;
    bytes[at] = f(bytes[at]);
    config(IMU, &bytes)
}

#[test]
fn the_lsm6ds3_ctrl7_g_bits_read_as_the_driver_reads_them() {
    // Bit 7 is G_HM_MODE, the gyro's high-performance mode off; the high-pass filter is bit 6.
    let c = lsm6ds3(16, |b| b | 0x80);
    assert_eq!(c.get("gyro_high_performance_disabled"), Some(1));
    assert_eq!(c.get("gyro_high_pass_filter"), Some(0));
    let c = lsm6ds3(16, |b| b & 0x7F);
    assert_eq!(c.get("gyro_high_performance_disabled"), Some(0));
    assert_eq!(c.get("gyro_high_pass_filter"), Some(0));
    // Bit 4 is the cut-off's low bit; the filter's reset is bit 3.
    let c = lsm6ds3(16, |b| b | 0x10);
    assert_eq!(c.get("gyro_high_pass_cut_off"), Some(1));
    assert_eq!(c.get("gyro_high_pass_reset"), Some(0));
    assert_eq!(
        lsm6ds3(16, |b| b | 0x08).get("gyro_high_pass_reset"),
        Some(1)
    );
    assert_eq!(
        lsm6ds3(16, |b| b & !0x08).get("gyro_high_pass_reset"),
        Some(0)
    );
    assert_eq!(lsm6ds3(16, |b| b | 0x04).get("rounding_status"), Some(1));
    assert_eq!(lsm6ds3(16, |b| b & !0x04).get("rounding_status"), Some(0));
    // The cut-off in bits 5-4: bits 6-5 written as 1-3 read as 2, 0 (and the filter on), 2.
    for (bits, cut_off, filter) in [(0u8, 0, 0), (1, 2, 0), (2, 0, 1), (3, 2, 1)] {
        let c = lsm6ds3(16, |b| (b & 0x9F) | bits << 5);
        assert_eq!(c.get("gyro_high_pass_cut_off"), Some(cut_off), "{}", bits);
        assert_eq!(c.get("gyro_high_pass_filter"), Some(filter), "{}", bits);
    }
}

#[test]
fn the_lsm6ds3_step_counter_bits_read_from_gyro_accel2_cfg_1() {
    assert_eq!(
        lsm6ds3(11, |b| b | 0x80).get("timer_pedo_fifo_enable"),
        Some(1)
    );
    assert_eq!(
        lsm6ds3(11, |b| b & 0x7F).get("timer_pedo_fifo_enable"),
        Some(0)
    );
    assert_eq!(
        lsm6ds3(11, |b| b | 0x40).get("timer_pedo_fifo_drdy"),
        Some(1)
    );
    assert_eq!(
        lsm6ds3(11, |b| b & !0x40).get("timer_pedo_fifo_drdy"),
        Some(0)
    );
}

#[test]
fn the_lsm6ds3_fifo_settings_read_from_their_bits() {
    for d in 0..8u8 {
        let c = lsm6ds3(12, |b| (b & 0xC7) | d << 3);
        assert_eq!(c.get("gyro_fifo_decimation"), Some(d as i64));
        let c = lsm6ds3(12, |b| (b & 0xF8) | d);
        assert_eq!(c.get("accel2_fifo_decimation"), Some(d as i64));
    }
    // FIFO_CTRL5's rate, to 6.66 kHz.
    for rate in 0..11u8 {
        let c = lsm6ds3(13, |b| (b & 0x87) | rate << 3);
        assert_eq!(c.get("accel2_gyro_fifo_rate"), Some(rate as i64));
    }
    for mode in [0u8, 1, 3, 4, 6] {
        let c = lsm6ds3(13, |b| (b & 0xF8) | mode);
        assert_eq!(c.get("accel2_gyro_fifo_mode"), Some(mode as i64));
    }
}

#[test]
fn the_lsm6ds3_ranges_read_from_their_bits() {
    // ±2, ±16, ±4 and ±8 g.
    for range in 0..4u8 {
        let c = lsm6ds3(14, |b| (b & 0xF3) | range << 2);
        assert_eq!(c.get("accel2_range"), Some(range as i64));
        let c = lsm6ds3(15, |b| (b & 0xF3) | range << 2);
        assert_eq!(c.get("gyro_range"), Some(range as i64));
    }
}

#[test]
fn the_lsm6ds3_accel_and_gyro_rates_are_their_registers_own() {
    // CTRL1_XL's and CTRL2_G's rate bits (the doc, §5.5-5.6), where the driver keeps one rate, read
    // from FIFO_CTRL5: power-down to 1.66 kHz.
    for rate in 0..9u8 {
        let c = lsm6ds3(14, |b| (b & 0x0F) | rate << 4);
        assert_eq!(c.get("accel2_rate"), Some(rate as i64), "{}", rate);
        assert_eq!(c.get("accel2_gyro_fifo_rate"), Some(0), "{}", rate);
        let c = lsm6ds3(15, |b| (b & 0x0F) | rate << 4);
        assert_eq!(c.get("gyro_rate"), Some(rate as i64), "{}", rate);
    }
}

#[test]
fn the_lsm6ds3_settings_are_written_to_their_bits() {
    let mut c = config(IMU, &unhex(ACCEL1_OFF));
    // Turned on with their rates off, the accel and the gyro run at 52 Hz.
    c.set_sensor_enabled("accel2", true).unwrap();
    c.set_sensor_enabled("gyro", true).unwrap();
    assert_eq!((c.bytes()[14], c.bytes()[15]), (0x30, 0x30));
    for (key, value) in [
        ("gyro_high_pass_filter", 1),
        ("gyro_high_pass_reset", 1),
        ("rounding_status", 1),
        ("timer_pedo_fifo_enable", 1),
        ("timer_pedo_fifo_drdy", 1),
        ("accel2_range", 1),
        ("accel2_rate", 7),
        ("gyro_range", 3),
        ("accel2_gyro_fifo_threshold", 288),
        ("gyro_high_pass_cut_off", 2),
        ("gyro_fifo_decimation", 6),
        ("accel2_fifo_decimation", 5),
        ("accel2_gyro_fifo_rate", 7),
        ("accel2_gyro_fifo_mode", 3),
    ] {
        c.set(key, value).unwrap();
    }
    let b = c.bytes();
    assert_eq!(b[1] & 0x60, 0x60);
    // FIFO_CTRL1-2: the threshold as set, 288 (LSM6DS3_configFifo, hal_lsm6ds3.c), with the timer
    // and pedometer bits.
    assert_eq!((b[10], b[11]), (0x20, 0xC1));
    assert_eq!(b[12], 0x35);
    // 833 Hz in FIFO_CTRL5 and CTRL1_XL; the gyro at its 52 Hz in CTRL2_G.
    assert_eq!(b[13], 0x3B);
    assert_eq!(b[14], 0x74);
    assert_eq!(b[15], 0x3C);
    assert_eq!(b[16], 0xEC);
    for (key, value) in [
        ("accel2_range", 2),
        ("accel2_rate", 1),
        ("gyro_range", 1),
        ("accel2_gyro_fifo_threshold", 2028),
        ("gyro_high_pass_cut_off", 3),
        ("gyro_fifo_decimation", 5),
        ("accel2_fifo_decimation", 4),
        ("accel2_gyro_fifo_rate", 6),
        ("accel2_gyro_fifo_mode", 1),
    ] {
        c.set(key, value).unwrap();
    }
    let b = c.bytes();
    assert_eq!((b[10], b[11]), (0xEC, 0xC7));
    assert_eq!(b[12], 0x2C);
    assert_eq!(b[13], 0x31);
    assert_eq!(b[14], 0x18);
    assert_eq!(b[15], 0x34);
    assert_eq!(b[16], 0xFC);
    // Turned off, each its rate is power-down; the rest stays as it is.
    let before = c.bytes().to_vec();
    c.set_sensor_enabled("accel2", false).unwrap();
    c.set_sensor_enabled("gyro", false).unwrap();
    let b = c.bytes();
    assert_eq!(b[1] & 0x60, 0);
    assert_eq!((b[14], b[15]), (0x08, 0x04));
    assert_eq!(&b[10..14], &before[10..14]);
    assert_eq!(&b[16..18], &before[16..18]);
}

#[test]
fn the_lsm6ds3_settings_read_as_a_device_holds_them() {
    let mut bytes = unhex(ACCEL1_OFF);
    bytes[1] |= 0x60;
    bytes[14] = (bytes[14] & 0x03) | 0x4C;
    bytes[15] = (bytes[15] & 0x03) | 0x58;
    bytes[10] = 0xF6;
    bytes[11] = 0xC3;
    bytes[16] = (bytes[16] & 0x9F) | 0x60 | 0x94;
    bytes[12] = 0x3F;
    bytes[13] = 0x46;
    let c = config(IMU, &bytes);
    assert_eq!(c.sensor_enabled("accel2"), Some(true));
    assert_eq!(c.sensor_enabled("gyro"), Some(true));
    for (key, value) in [
        ("accel2_range", 3),
        ("gyro_range", 2),
        ("accel2_gyro_fifo_rate", 8),
        ("accel2_rate", 4),
        ("gyro_rate", 5),
        ("accel2_gyro_fifo_mode", 6),
        ("gyro_fifo_decimation", 7),
        ("accel2_fifo_decimation", 7),
        ("gyro_high_pass_cut_off", 3),
        ("gyro_high_performance_disabled", 1),
        ("gyro_high_pass_filter", 1),
        ("gyro_high_pass_reset", 0),
        ("rounding_status", 1),
        ("timer_pedo_fifo_enable", 1),
        ("timer_pedo_fifo_drdy", 1),
        // FIFO_CTRL1-2, the firmware's threshold (LSM6DS3_configFifo, hal_lsm6ds3.c).
        ("accel2_gyro_fifo_threshold", 1014),
    ] {
        assert_eq!(c.get(key), Some(value), "{}", key);
    }
}

// --- The GSR and the battery -------------------------------------------------------------------

#[test]
fn the_gsr_and_battery_are_on_by_their_enable_bits() {
    assert_eq!(
        edited(GSR_PLUS, ACCEL1_ON, 2, |b| b | 0x80).sensor_enabled("gsr"),
        Some(true)
    );
    assert_eq!(
        edited(GSR_PLUS, ACCEL1_ON, 2, |b| b & 0x7F).sensor_enabled("gsr"),
        Some(false)
    );
    assert_eq!(
        edited(GSR_PLUS, ACCEL1_ON, 3, |b| b | 0x02).sensor_enabled("vbatt"),
        Some(true)
    );
    assert_eq!(
        edited(GSR_PLUS, ACCEL1_ON, 3, |b| b & !0x02).sensor_enabled("vbatt"),
        Some(false)
    );
}

#[test]
fn the_gsr_range_reads_from_byte_51_bits_2_0() {
    // gsrRangeSetting (ASM_definitions.h), where the driver reads bits 7-5.
    for range in 0..5u8 {
        let c = edited(GSR_PLUS, ACCEL1_ON, 51, |b| (b & 0xF8) | range);
        assert_eq!(c.get("gsr_range"), Some(range as i64), "{}", range);
    }
    for range in 0..5u8 {
        let c = edited(GSR_PLUS, ACCEL1_ON, 51, |_| range << 5);
        assert_eq!(c.get("gsr_range"), Some(0), "{}", range);
    }
}

#[test]
fn the_adc_oversampling_reads_from_byte_51_bits_7_4() {
    // adcOversampleRate: disabled to 256x.
    let mut bytes = unhex(ACCEL1_ON);
    for rate in 0..9u8 {
        bytes[51] = (bytes[51] & 0x0F) | rate << 4;
        let c = oversampling(GSR_PLUS, &bytes);
        assert_eq!(
            c.get("adc_oversampling_rate"),
            Some(rate as i64),
            "{}",
            rate
        );
    }
    // Past 256x, 64x, as the firmware takes it (taskProcessOperationalConfig, main.c).
    bytes[51] |= 0xF0;
    let c = oversampling(GSR_PLUS, &bytes);
    assert_eq!(c.get("adc_oversampling_rate"), Some(6));
    // Before v1.02.100 there is none.
    assert_eq!(config(GSR_PLUS, &bytes).get("adc_oversampling_rate"), None);
}

#[test]
fn the_adc_rate_reads_from_byte_50() {
    for (byte, label) in [
        (0x21, "5.12 Hz"),
        (0x1E, "10.24 Hz"),
        (0x1B, "20.48 Hz"),
        (0x17, "51.2 Hz"),
        (19, "128.0 Hz"),
    ] {
        let c = edited(GSR_PLUS, ACCEL1_ON, 50, |_| byte);
        assert_eq!(c.get("adc_sampling_rate"), Some(byte as i64));
        let rate = c
            .settings()
            .into_iter()
            .find(|s| s.key == "adc_sampling_rate")
            .unwrap();
        assert_eq!(rate.options[byte as usize], (byte as i64, label));
    }
    // A GSR on at 128 Hz.
    let mut bytes = unhex(ACCEL1_ON);
    bytes[2] = 0x80;
    bytes[50] = 19;
    let c = config(GSR_PLUS, &bytes);
    assert_eq!(c.sensor_enabled("gsr"), Some(true));
    assert_eq!(c.get("adc_sampling_rate"), Some(19));
}

#[test]
fn the_gsr_settings_are_written_to_their_bits() {
    let mut bytes = unhex(ACCEL1_ON);
    bytes[50] = 0;
    let mut c = oversampling(GSR_PLUS, &bytes);
    c.set_sensor_enabled("gsr", true).unwrap();
    // Turned on with the ADC off, the GSR samples at 128 Hz; its range as the device holds it.
    assert_eq!(c.get("adc_sampling_rate"), Some(19));
    assert_eq!(c.bytes()[51], 0xFF);
    c.set_sensor_enabled("vbatt", false).unwrap();
    c.set("gsr_range", 2).unwrap();
    c.set("adc_sampling_rate", 27).unwrap();
    c.set("adc_oversampling_rate", 5).unwrap();
    let b = c.bytes();
    assert_eq!(b[2] & 0x80, 0x80);
    assert_eq!(b[3] & 0x02, 0x00);
    assert_eq!(b[50] & 0x3F, 27);
    // The range in bits 2-0, 32x in bits 7-4, bit 3 as it was.
    assert_eq!(b[51], 0x5A);
    // The GSR off with the battery off leaves the ADC off; the battery turned on, at 128 Hz.
    c.set_sensor_enabled("gsr", false).unwrap();
    assert_eq!(c.get("adc_sampling_rate"), Some(0));
    c.set_sensor_enabled("vbatt", true).unwrap();
    assert_eq!(c.get("adc_sampling_rate"), Some(19));
    c.set("gsr_range", 3).unwrap();
    c.set("adc_sampling_rate", 23).unwrap();
    c.set("adc_oversampling_rate", 7).unwrap();
    let b = c.bytes();
    assert_eq!(b[2] & 0x80, 0x00);
    assert_eq!(b[3] & 0x02, 0x02);
    assert_eq!(b[50] & 0x3F, 23);
    assert_eq!(b[51], 0x7B);
}

#[test]
fn the_gsr_settings_read_as_a_device_holds_them() {
    let mut bytes = unhex(ACCEL1_ON);
    bytes[2] |= 0x80;
    bytes[3] |= 0x02;
    bytes[51] = (bytes[51] & 0xF8) | 0x01;
    bytes[51] = (bytes[51] & 0x0F) | 0x60;
    bytes[50] = 0x1E;
    let c = oversampling(GSR_PLUS, &bytes);
    assert_eq!(c.sensor_enabled("gsr"), Some(true));
    assert_eq!(c.sensor_enabled("vbatt"), Some(true));
    assert_eq!(c.get("adc_sampling_rate"), Some(30));
    // Range 1 in bits 2-0 and 64x in bits 7-4, where the driver reads range 3 from bits 7-5.
    assert_eq!(c.get("gsr_range"), Some(1));
    assert_eq!(c.get("adc_oversampling_rate"), Some(6));
}

// --- The MAX86916 ------------------------------------------------------------------------------

#[test]
fn the_ppg_channels_are_on_by_their_enable_bits() {
    for (key, bit) in [
        ("ppg_green", 0x40u8),
        ("ppg_red", 0x20),
        ("ppg_ir", 0x10),
        ("ppg_blue", 0x04),
    ] {
        let c = edited(PULSE_PLUS, ACCEL1_OFF, 2, |b| b | bit);
        assert_eq!(c.sensor_enabled(key), Some(true), "{}", key);
        let c = edited(PULSE_PLUS, ACCEL1_OFF, 2, |b| b & !bit);
        assert_eq!(c.sensor_enabled(key), Some(false), "{}", key);
    }
}

#[test]
fn the_ppg_settings_read_from_their_bits() {
    for rate in 0..8u8 {
        let c = edited(PULSE_PLUS, ACCEL1_OFF, 60, |b| (b & 0xE3) | rate << 2);
        assert_eq!(c.get("ppg_sample_rate"), Some(rate as i64));
    }
    for average in 0..6u8 {
        let c = edited(PULSE_PLUS, ACCEL1_OFF, 59, |b| (b & 0x1F) | average << 5);
        assert_eq!(c.get("ppg_sample_average"), Some(average as i64));
    }
    for range in 0..4u8 {
        let c = edited(PULSE_PLUS, ACCEL1_OFF, 60, |b| (b & 0x9F) | range << 5);
        assert_eq!(c.get("ppg_adc_resolution"), Some(range as i64));
        let c = edited(PULSE_PLUS, ACCEL1_OFF, 60, |b| (b & 0xFC) | range);
        assert_eq!(c.get("ppg_pulse_width"), Some(range as i64));
    }
    // 50, 100, 200 and 400 us.
    let c = config(PULSE_PLUS, &unhex(ACCEL1_OFF));
    let width = c
        .settings()
        .into_iter()
        .find(|s| s.key == "ppg_pulse_width")
        .unwrap();
    assert_eq!(width.options[2], (2, "200 us"));
}

#[test]
fn the_ppg_settings_are_written_to_their_bits_whether_it_is_on_or_off() {
    let mut c = config(PULSE_PLUS, &unhex(ACCEL1_OFF));
    for (key, value) in [
        ("ppg_recording_duration_seconds", 99),
        ("ppg_recording_interval_minutes", 99),
        ("ppg_sample_average", 4),
        ("ppg_sample_rate", 6),
        ("ppg_pulse_width", 2),
        ("ppg_adc_resolution", 2),
        ("ppg_led_default_current", 100),
        ("ppg_led_max_current_red_ir", 90),
        ("ppg_led_max_current_green_blue", 80),
        ("ppg_agc_target_percent", 70),
        ("ppg_led_pilot_current", 60),
        ("ppg_dac1_crosstalk", 20),
        ("ppg_dac2_crosstalk", 20),
        ("ppg_dac3_crosstalk", 20),
        ("ppg_dac4_crosstalk", 20),
    ] {
        c.set(key, value).unwrap();
    }
    let b = c.bytes();
    assert_eq!(b[2] & 0x74, 0x74);
    assert_eq!(b[59] & 0xE0, 0x80);
    assert_eq!(b[60] & 0x7F, 0x5A);
    assert_eq!((b[55], b[57]), (99, 99));
    // Bytes 61-64 and 66, and the crosstalks' bits 4-0 in 67-70 (ppgMaDefault to ppgDac4Crosstalk,
    // ASM_definitions.h).
    assert_eq!(&b[61..65], &[100, 90, 80, 70]);
    assert_eq!(b[66], 60);
    assert_eq!(&b[67..71], &[20, 20, 20, 20]);
    // Its channels off, its settings stay settings, and are written as they were on.
    for key in ["ppg_green", "ppg_red", "ppg_ir", "ppg_blue"] {
        c.set_sensor_enabled(key, false).unwrap();
    }
    for (key, value) in [
        ("ppg_recording_duration_seconds", 168),
        ("ppg_recording_interval_minutes", 168),
        ("ppg_sample_average", 3),
        ("ppg_sample_rate", 4),
        ("ppg_pulse_width", 1),
        ("ppg_adc_resolution", 1),
        ("ppg_dac1_crosstalk", 20),
        ("ppg_dac2_crosstalk", 20),
        ("ppg_dac3_crosstalk", 20),
        ("ppg_dac4_crosstalk", 20),
        ("ppg_proximity_detection_mode", 2),
    ] {
        c.set(key, value).unwrap();
    }
    let b = c.bytes();
    assert_eq!(b[2] & 0x74, 0x00);
    assert_eq!((b[55], b[57]), (168, 168));
    assert_eq!(b[59] & 0xE0, 0x60);
    assert_eq!(b[60] & 0x7F, 0x31);
    assert_eq!(&b[67..71], &[20, 20, 20, 20]);
    // ppgProxMode: the whole of byte 71.
    assert_eq!(b[71], 2);
}

#[test]
fn the_ppg_settings_read_as_a_device_holds_them() {
    let mut bytes = unhex(ACCEL1_OFF);
    bytes[2] |= 0x74;
    bytes[59] = (bytes[59] & 0x1F) | 0xA0;
    bytes[60] = (bytes[60] & 0x80) | 0x7F;
    bytes[55] = 100;
    bytes[57] = 10;
    bytes[61..67].copy_from_slice(&[50, 60, 70, 80, 0, 90]);
    for b in &mut bytes[67..71] {
        *b |= 0x1F;
    }
    let c = config(PULSE_PLUS, &bytes);
    for (key, value) in [
        ("ppg_led_default_current", 50),
        ("ppg_led_max_current_red_ir", 60),
        ("ppg_led_max_current_green_blue", 70),
        ("ppg_agc_target_percent", 80),
        ("ppg_led_pilot_current", 90),
        ("ppg_dac1_crosstalk", 31),
        ("ppg_dac4_crosstalk", 31),
        ("ppg_sample_average", 5),
        ("ppg_sample_rate", 7),
        ("ppg_adc_resolution", 3),
        ("ppg_pulse_width", 3),
        ("ppg_recording_duration_seconds", 100),
        ("ppg_recording_interval_minutes", 10),
        ("ppg_proximity_detection_mode", 1),
    ] {
        assert_eq!(c.get(key), Some(value), "{}", key);
    }
}
