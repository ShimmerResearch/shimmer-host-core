//! The operational configuration's settings, each with the field it lives in: its name and label
//! (the Java driver's configuration label where it has one), its options in the firmware doc's
//! words (docs/VERISENSE_OPERATIONAL_CONFIGURATION.md), the values a write is held to, the codes
//! the firmware reserves, and the boards and firmware that offer it.

use super::*;

/// A setting and the field it lives in: `bytes` bytes from `at`, the least significant first, of
/// which `width` bits from `shift` (all of them where `width` is 0). A write is held to `min` and
/// `max`, the field's own limits unless the doc gives others, and a code in `reserved` is refused.
pub(super) struct Spec {
    pub(super) setting: Setting,
    pub(super) at: usize,
    pub(super) shift: u32,
    pub(super) width: u32,
    pub(super) bytes: usize,
    pub(super) min: i64,
    pub(super) max: i64,
    pub(super) reserved: &'static [i64],
    pub(super) offered: fn(&Board) -> bool,
}

impl Spec {
    /// The field's bits, in place.
    pub(super) fn mask(&self) -> u32 {
        let all = if self.bytes == 4 {
            u32::MAX
        } else {
            (1u32 << (8 * self.bytes)) - 1
        };
        if self.width == 0 {
            all
        } else {
            ((1u32 << self.width) - 1) << self.shift
        }
    }

    /// The last byte it reaches.
    pub(super) fn end(&self) -> usize {
        self.at + self.bytes
    }
}

/// A setting of `width` bits from bit `shift` of byte `at`, held to them.
const fn bits(
    key: &'static str,
    label: &'static str,
    options: &'static [(i64, &'static str)],
    at: usize,
    shift: u32,
    width: u32,
) -> Spec {
    Spec {
        setting: Setting {
            key,
            label,
            options,
            text: false,
            read_only: None,
            rates_hz: &[],
        },
        at,
        shift,
        width,
        bytes: 1,
        min: 0,
        max: (1 << width) - 1,
        reserved: &[],
        offered: always,
    }
}

/// A setting of `n` whole bytes from `at`, the least significant first, held to them.
const fn bytes(
    key: &'static str,
    label: &'static str,
    options: &'static [(i64, &'static str)],
    at: usize,
    n: usize,
) -> Spec {
    let mut s = bits(key, label, options, at, 0, 0);
    s.bytes = n;
    s.max = if n == 4 {
        u32::MAX as i64
    } else {
        (1 << (8 * n)) - 1
    };
    s
}

impl Spec {
    /// Held to `max` (and `min`), the doc's limits.
    const fn held(mut self, min: i64, max: i64) -> Spec {
        self.min = min;
        self.max = max;
        self
    }

    /// Of `width` bits of its bytes.
    const fn width(mut self, width: u32) -> Spec {
        self.width = width;
        self.max = (1 << width) - 1;
        self
    }

    /// Refusing the codes the firmware reserves.
    const fn reserving(mut self, codes: &'static [i64]) -> Spec {
        self.reserved = codes;
        self
    }

    /// Offered where `offered` says.
    const fn when(mut self, offered: fn(&Board) -> bool) -> Spec {
        self.offered = offered;
        self
    }
}

// Which boards and firmware offer a setting: the firmware that added its field, and the part it
// belongs to (`Board::has`).
fn always(_: &Board) -> bool {
    true
}
fn before_bluetooth_en(b: &Board) -> bool {
    b.firmware < BLUETOOTH_EN_HONOURED
}
fn passkey(b: &Board) -> bool {
    (PASSKEY_IN_OPERATIONAL_CONFIG..PASSKEY_IN_PRODUCTION_CONFIG).contains(&b.firmware)
}
/// Heart rate is computed from a PPG channel.
fn hr_ppg_channel(b: &Board) -> bool {
    b.firmware >= STEP_COUNT && (b.has(Part::Ppg) || b.has(Part::Max86150))
}
fn inactivity_timeout(b: &Board) -> bool {
    b.firmware >= INACTIVITY_TIMEOUT
}
fn resume_on_activity(b: &Board) -> bool {
    b.firmware >= RESUME_ON_ACTIVITY
}
fn low_battery_auto_stop(b: &Board) -> bool {
    b.firmware >= LOW_BATTERY_AUTO_STOP
}
fn leds(b: &Board) -> bool {
    b.has(Part::Leds)
}
/// The LEDs' brightness follows the light sensor.
fn led_brightness(b: &Board) -> bool {
    b.has(Part::Leds) && b.has(Part::Light)
}
fn adc(b: &Board) -> bool {
    b.adc()
}
fn adc_oversampling(b: &Board) -> bool {
    b.adc() && b.firmware >= ADC_OVERSAMPLING
}
fn gsr(b: &Board) -> bool {
    b.has(Part::Gsr)
}
fn lis2dw12(b: &Board) -> bool {
    b.has(Part::Lis2dw12)
}
fn lsm6ds3(b: &Board) -> bool {
    b.has(Part::Lsm6ds3)
}
/// Bytes 18-20 from the firmware that lays them out.
fn lsm6dsv(b: &Board) -> bool {
    b.has(Part::Lsm6dsv) && b.firmware >= SECOND_GENERATION
}
fn mag(b: &Board) -> bool {
    b.has(Part::Mag) && b.firmware >= SECOND_GENERATION
}
fn ppg(b: &Board) -> bool {
    b.has(Part::Ppg)
}
/// GEN_CFG_3's PPG_FW_CONTROL, on a Pulse+ from revision 9 from firmware v2.02.000; earlier
/// firmware ignores the bit.
fn ppg_fw_control(b: &Board) -> bool {
    data_block::has_ppg_fw_control(b.hardware, b.firmware)
}
/// GEN_CFG_3's PPG_BOTH_PDS, on a Pulse+ from revision 9 from firmware v2.02.000; earlier firmware
/// ignores the bit.
fn ppg_both_pds(b: &Board) -> bool {
    data_block::has_ppg_both_pds(b.hardware, b.firmware)
}
fn light(b: &Board) -> bool {
    b.has(Part::Light)
}
fn skin_temperature(b: &Board) -> bool {
    b.has(Part::SkinTemperature)
}
fn algo_hub(b: &Board) -> bool {
    b.has(Part::AlgoHub)
}
fn person(b: &Board) -> bool {
    b.has(Part::AlgoHub) && b.firmware >= PERSON
}

/// Every setting, in the order a host shows them.
pub(super) static SPECS: &[Spec] = &[
    // General: GEN_CFG_0 to GEN_CFG_2, the recording window and the BLE schedules (the doc, §3 and
    // §6.1-6.4).
    bits(
        "bluetooth_enabled",
        "Bluetooth Enabled",
        BLUETOOTH_ENABLED_OPTIONS,
        1,
        4,
        1,
    ),
    bits("usb_enabled", "USB Enabled", USB_ENABLED_OPTIONS, 1, 3, 1),
    // GEN_CFG_0 bit 2, which firmware from v2.00.007 ignores (DEV-806; cfg0UnusedBit2,
    // ASM_definitions.h).
    bits(
        "prioritise_long_term_flash",
        "Prioritise Long-Term Flash",
        PRIORITISE_LONG_TERM_FLASH_OPTIONS,
        1,
        2,
        1,
    )
    .when(before_bluetooth_en),
    bits(
        "device_enabled",
        "Device Enabled",
        DEVICE_ENABLED_OPTIONS,
        1,
        1,
        1,
    ),
    bits(
        "recording_enabled",
        "Recording Enabled",
        RECORDING_ENABLED_OPTIONS,
        1,
        0,
        1,
    ),
    // 3 is reserved (the doc, §3.2), and refused; the driver fails on reading it.
    bits(
        "data_compression_mode",
        "Data Compression Mode",
        DATA_COMPRESSION_MODE_OPTIONS,
        2,
        0,
        2,
    )
    .reserving(&[3]),
    // VerisenseDevice.PASSKEY_MODE: GEN_CFG_2 bits 3-2 in firmware v1.02.093 to v1.02.098
    // (ASM-1793); from v1.02.099 the passkey is the production configuration's (ASM-1845).
    bits(
        "passkey_mode",
        "Passkey Mode",
        PASSKEY_MODE_OPTIONS,
        3,
        2,
        2,
    )
    .when(passkey),
    bits(
        "battery_type",
        "Battery Type",
        BATTERY_TYPE_OPTIONS,
        3,
        0,
        1,
    ),
    // Minutes since 1 January 1970, in the device's local time: four bytes (start_time,
    // ASM_definitions.h).
    bytes("recording_start_time", "Recording Start Time", &[], 21, 4),
    bytes("recording_end_time", "Recording End Time", &[], 25, 4),
    // Unsigned (connectionTriesPerDay), where the driver reads a signed byte.
    bytes(
        "ble_connection_retries_per_day",
        "BLE Connection Retries Per Day",
        &[],
        30,
        1,
    ),
    // The codes the firmware takes (the doc, §6.2); 0xFF, which it reads as -1 dBm and changes to
    // -12 dBm (isSupportedTxPower, hal_sd_nus.c), is not offered.
    bytes("ble_tx_power", "BLE TX Power", BLE_TX_POWER_OPTIONS, 31, 1),
    // The interval in hours: 24 and more runs every so many hours (interruptTimeCalculation,
    // hal_rtc.c), so a write is held to the byte. The wake-up and retry times are minutes of a
    // day, held to 1439 (the doc, §6.2).
    bytes(
        "data_transfer_interval_hours",
        "Data Transfer Interval (hours)",
        &[],
        32,
        1,
    ),
    bytes(
        "data_transfer_wakeup_time_minutes",
        "Data Transfer Wake-up Time (minutes)",
        &[],
        33,
        2,
    )
    .held(0, 1439),
    bytes(
        "data_transfer_wakeup_duration_minutes",
        "Data Transfer Wake-up Duration (minutes)",
        &[],
        35,
        1,
    ),
    bytes(
        "data_transfer_retry_interval_minutes",
        "Data Transfer Retry Interval (minutes)",
        &[],
        36,
        2,
    )
    .held(0, 1439),
    bytes(
        "status_sync_interval_hours",
        "Status Sync Interval (hours)",
        &[],
        38,
        1,
    ),
    bytes(
        "status_sync_wakeup_time_minutes",
        "Status Sync Wake-up Time (minutes)",
        &[],
        39,
        2,
    )
    .held(0, 1439),
    bytes(
        "status_sync_wakeup_duration_minutes",
        "Status Sync Wake-up Duration (minutes)",
        &[],
        41,
        1,
    ),
    bytes(
        "status_sync_retry_interval_minutes",
        "Status Sync Retry Interval (minutes)",
        &[],
        42,
        2,
    )
    .held(0, 1439),
    bytes(
        "rwc_sync_interval_hours",
        "RWC Sync Interval (hours)",
        &[],
        44,
        1,
    ),
    bytes(
        "rwc_sync_wakeup_time_minutes",
        "RWC Sync Wake-up Time (minutes)",
        &[],
        45,
        2,
    )
    .held(0, 1439),
    bytes(
        "rwc_sync_wakeup_duration_minutes",
        "RWC Sync Wake-up Duration (minutes)",
        &[],
        47,
        1,
    ),
    bytes(
        "rwc_sync_retry_interval_minutes",
        "RWC Sync Retry Interval (minutes)",
        &[],
        48,
        2,
    )
    .held(0, 1439),
    bytes(
        "adaptive_scheduler_interval",
        "Adaptive Scheduler Interval (minutes)",
        &[],
        52,
        2,
    ),
    bytes(
        "adaptive_scheduler_fail_count",
        "Adaptive Scheduler Fail Count",
        &[],
        54,
        1,
    ),
    bytes(
        "ppg_recording_duration_seconds",
        "PPG Recording Duration (seconds)",
        &[],
        55,
        2,
    ),
    bytes(
        "ppg_recording_interval_minutes",
        "PPG Recording Interval (minutes)",
        &[],
        57,
        2,
    ),
    bits(
        "hr_ppg_channel",
        "HR PPG Channel",
        HR_PPG_CHANNEL_OPTIONS,
        3,
        6,
        2,
    )
    .when(hr_ppg_channel),
    bits(
        "pending_events_scheduler_disabled",
        "Pending Events Scheduler Disabled",
        PENDING_EVENTS_SCHEDULER_DISABLED_OPTIONS,
        3,
        4,
        1,
    )
    .when(inactivity_timeout),
    bits(
        "inactive_timeout_minutes",
        "Inactive Timeout (minutes)",
        &[],
        29,
        0,
        6,
    )
    .when(inactivity_timeout),
    bits(
        "resume_recording_on_activity",
        "Resume Recording on Activity",
        RESUME_RECORDING_ON_ACTIVITY_OPTIONS,
        29,
        6,
        1,
    )
    .when(resume_on_activity),
    bits(
        "low_battery_auto_stop_disabled",
        "Low-Battery Auto-Stop Disabled",
        LOW_BATTERY_AUTO_STOP_DISABLED_OPTIONS,
        3,
        3,
        1,
    )
    .when(low_battery_auto_stop),
    // The LEDs: GEN_CFG_3's mode, and their brightness from the light (the doc, §3.4 and §9).
    bits("led_mode", "LED Mode", LED_MODE_OPTIONS, 4, 0, 2)
        .reserving(&[3])
        .when(leds),
    // LED_AUTO_BRIGHTNESS_CFG bit 0, which the firmware holds off for now
    // (taskProcessOperationalConfig, main.c).
    bits(
        "led_auto_brightness",
        "LED Auto-Brightness",
        LED_AUTO_BRIGHTNESS_OPTIONS,
        82,
        0,
        1,
    )
    .when(led_brightness),
    bytes("led_max_brightness", "LED Max Brightness", &[], 83, 1).when(led_brightness),
    bytes("led_lux_threshold", "LED Lux Threshold", &[], 84, 2).when(led_brightness),
    // The ADC, bytes 50-51 (the doc, §6.3).
    bits(
        "adc_sampling_rate",
        "ADC Sampling Rate",
        ADC_SAMPLING_RATE_OPTIONS,
        50,
        0,
        6,
    )
    .when(adc),
    // adcOversampleRate: past 256x the firmware takes 64x (taskProcessOperationalConfig, main.c),
    // and so it reads.
    bits(
        "adc_oversampling_rate",
        "ADC Oversampling Rate",
        ADC_OVERSAMPLING_RATE_OPTIONS,
        51,
        4,
        4,
    )
    .when(adc_oversampling),
    // gsrRangeSetting, bits 2-0, where the driver reads bits 7-5.
    bits("gsr_range", "GSR Range", GSR_RANGE_OPTIONS, 51, 0, 3).when(gsr),
    // The LIS2DW12, bytes 5-8 (the doc, §4).
    bits("accel1_range", "Range", ACCEL1_RANGE_OPTIONS, 6, 4, 2).when(lis2dw12),
    // ODR, each code labelled with its rate in high-performance and in low-power mode
    // (lis2dw12SamplingRatesHp and Lp, hal_lis2dw12.h): code 2 is 12.5 Hz in either, where the
    // driver takes it as power-down in high-performance mode.
    bits("accel1_rate", "Accel_Rate", ACCEL1_RATE_OPTIONS, 5, 4, 4).when(lis2dw12),
    // MODE: 2 is single conversion and 3 reserved (the doc, §4.1), where the driver reads both as
    // high-performance mode.
    bits("accel1_mode", "Mode", ACCEL1_MODE_OPTIONS, 5, 2, 2)
        .reserving(&[3])
        .when(lis2dw12),
    bits("accel1_lp_mode", "LP Mode", ACCEL1_LP_MODE_OPTIONS, 5, 0, 2).when(lis2dw12),
    bits(
        "accel1_bandwidth",
        "Bandwidth Filter",
        ACCEL1_BANDWIDTH_OPTIONS,
        6,
        6,
        2,
    )
    .when(lis2dw12),
    bits(
        "accel1_filtered_data_type",
        "Filtered Data Type Selection",
        ACCEL1_FILTERED_DATA_TYPE_OPTIONS,
        6,
        3,
        1,
    )
    .when(lis2dw12),
    bits(
        "accel1_low_noise",
        "Low Noise",
        ACCEL1_LOW_NOISE_OPTIONS,
        6,
        2,
        1,
    )
    .when(lis2dw12),
    bits(
        "accel1_hp_reference_mode",
        "High-Pass Filter Reference Mode",
        ACCEL1_HP_REFERENCE_MODE_OPTIONS,
        7,
        1,
        1,
    )
    .when(lis2dw12),
    bits(
        "accel1_fifo_mode",
        "FIFO Mode",
        ACCEL1_FIFO_MODE_OPTIONS,
        8,
        5,
        3,
    )
    .reserving(&[2, 5, 7])
    .when(lis2dw12),
    bits("accel1_fifo_threshold", "FIFO Threshold", &[], 8, 0, 5).when(lis2dw12),
    // The LSM6DS3, bytes 10-17, its registers' fields as they are (the doc, §5a): three rates, the
    // FIFO's, the accel's and the gyro's.
    // FIFO_CTRL5's rate, which the driver reads as the LSM6DS3's one rate and writes to all three
    // registers.
    bits(
        "accel2_gyro_fifo_rate",
        "FIFO Rate",
        ACCEL2_GYRO_FIFO_RATE_OPTIONS,
        13,
        3,
        4,
    )
    .when(lsm6ds3),
    bits("accel2_rate", "Accel Rate", ACCEL2_RATE_OPTIONS, 14, 4, 4).when(lsm6ds3),
    bits("gyro_rate", "Gyro Rate", GYRO_RATE_OPTIONS, 15, 4, 4).when(lsm6ds3),
    bits(
        "accel2_range",
        "Accel_Range",
        ACCEL2_RANGE_OPTIONS,
        14,
        2,
        2,
    )
    .when(lsm6ds3),
    bits("gyro_range", "Gyro_Range", GYRO_RANGE_OPTIONS, 15, 2, 2).when(lsm6ds3),
    bits(
        "accel2_fifo_decimation",
        "Accel FIFO Decimation",
        ACCEL2_FIFO_DECIMATION_OPTIONS,
        12,
        0,
        3,
    )
    .when(lsm6ds3),
    bits(
        "gyro_fifo_decimation",
        "Gyro FIFO Decimation",
        GYRO_FIFO_DECIMATION_OPTIONS,
        12,
        3,
        3,
    )
    .when(lsm6ds3),
    bits(
        "accel2_gyro_fifo_mode",
        "FIFO Mode",
        ACCEL2_GYRO_FIFO_MODE_OPTIONS,
        13,
        0,
        3,
    )
    .reserving(&[2, 5, 7])
    .when(lsm6ds3),
    // FIFO_CTRL1 and FIFO_CTRL2's bits 3-0: twelve bits, which the firmware writes to the
    // registers as they are (LSM6DS3_configFifo, hal_lsm6ds3.c).
    bytes("accel2_gyro_fifo_threshold", "FIFO Threshold", &[], 10, 2)
        .width(12)
        .when(lsm6ds3),
    bits(
        "accel2_bandwidth",
        "Accel Anti-Aliasing Bandwidth Filter",
        ACCEL2_BANDWIDTH_OPTIONS,
        14,
        0,
        2,
    )
    .when(lsm6ds3),
    bits(
        "gyro_full_scale_125dps",
        "Gyro Full Scale at 125 dps",
        GYRO_FULL_SCALE_125DPS_OPTIONS,
        15,
        1,
        1,
    )
    .when(lsm6ds3),
    bits(
        "gyro_high_performance_disabled",
        "Gyro High-Performance Mode Disabled",
        GYRO_HIGH_PERFORMANCE_DISABLED_OPTIONS,
        16,
        7,
        1,
    )
    .when(lsm6ds3),
    bits(
        "gyro_high_pass_filter",
        "Gyro Digital High-Pass Filter",
        GYRO_HIGH_PASS_FILTER_OPTIONS,
        16,
        6,
        1,
    )
    .when(lsm6ds3),
    bits(
        "gyro_high_pass_cut_off",
        "Gyro High-Pass Filter Cut-Off",
        GYRO_HIGH_PASS_CUT_OFF_OPTIONS,
        16,
        4,
        2,
    )
    .when(lsm6ds3),
    bits(
        "gyro_high_pass_reset",
        "Gyro Digital High-Pass Filter Reset",
        GYRO_HIGH_PASS_RESET_OPTIONS,
        16,
        3,
        1,
    )
    .when(lsm6ds3),
    bits(
        "rounding_status",
        "Rounding Status",
        ROUNDING_STATUS_OPTIONS,
        16,
        2,
        1,
    )
    .when(lsm6ds3),
    bits(
        "timer_pedo_fifo_enable",
        "Timer and Pedometer in FIFO",
        TIMER_PEDO_FIFO_ENABLE_OPTIONS,
        11,
        7,
        1,
    )
    .when(lsm6ds3),
    bits(
        "timer_pedo_fifo_drdy",
        "FIFO Write at Every Step",
        TIMER_PEDO_FIFO_DRDY_OPTIONS,
        11,
        6,
        1,
    )
    .when(lsm6ds3),
    bits(
        "accel2_lpf2_selection",
        "Accel Low-Pass Filter LPF2",
        ACCEL2_LPF2_SELECTION_OPTIONS,
        17,
        7,
        1,
    )
    .when(lsm6ds3),
    bits(
        "accel2_filter_cut_off",
        "Accel Filter Cut-Off",
        &[],
        17,
        5,
        2,
    )
    .when(lsm6ds3),
    bits(
        "accel2_high_pass_slope_filter",
        "Accel High-Pass or Slope Filter",
        ACCEL2_HIGH_PASS_SLOPE_FILTER_OPTIONS,
        17,
        2,
        1,
    )
    .when(lsm6ds3),
    bits(
        "accel2_low_pass_on_6d",
        "Low-Pass Filter on 6D",
        ACCEL2_LOW_PASS_ON_6D_OPTIONS,
        17,
        0,
        1,
    )
    .when(lsm6ds3),
    // The LSM6DSV and the LIS2MDL, bytes 18-20, the registers' codes (the doc, §5b), but for the
    // mag's rate code and the two operating modes, which are the configuration's own codes. Each
    // rate is labelled with the modes that have it (LSM6DSV datasheet DS13476, Tables 51 and 54):
    // the firmware runs a rate its mode lacks at another (`lsm6dsv_accel_rate_for_mode`).
    bits(
        "lsm6dsv_accel_rate",
        "Accel Rate",
        LSM6DSV_ACCEL_RATE_OPTIONS,
        18,
        0,
        4,
    )
    .when(lsm6dsv),
    bits(
        "lsm6dsv_accel_range",
        "Accel Range",
        LSM6DSV_ACCEL_RANGE_OPTIONS,
        18,
        4,
        2,
    )
    .when(lsm6dsv),
    // lsm6dsvOpModeXl, bits 7-6 (DEV-1638, the doc §5b.1): 0, high-performance, is what every
    // configuration held before the field. Firmware without it ignores the bits and runs
    // high-performance (`LSM6DSV_OP_MODES_MIN_FIRMWARE`).
    bits(
        "lsm6dsv_accel_op_mode",
        "Accel Operating Mode",
        LSM6DSV_ACCEL_OP_MODE_OPTIONS,
        18,
        6,
        2,
    )
    .when(lsm6dsv),
    // Code 1 is reserved: the gyro has no 1.875 Hz (the doc, §5b.2).
    bits(
        "lsm6dsv_gyro_rate",
        "Gyro Rate",
        LSM6DSV_GYRO_RATE_OPTIONS,
        19,
        0,
        4,
    )
    .reserving(&[1])
    .when(lsm6dsv),
    bits(
        "lsm6dsv_gyro_range",
        "Gyro Range",
        LSM6DSV_GYRO_RANGE_OPTIONS,
        19,
        4,
        4,
    )
    .when(lsm6dsv),
    // lsm6dsvOpModeG, byte 20's bit 2 (DEV-1638, the doc §5b.3), beside the mag's rate; bits 7-3
    // are unused. Ignored, as the accel's is, by firmware without it.
    bits(
        "lsm6dsv_gyro_op_mode",
        "Gyro Operating Mode",
        LSM6DSV_GYRO_OP_MODE_OPTIONS,
        20,
        2,
        1,
    )
    .when(lsm6dsv),
    bits("mag_rate", "Mag Rate", MAG_RATE_OPTIONS, 20, 0, 2).when(mag),
    // The PPG, bytes 59-71 (the doc, §6.5): the MAX86916, or the MAX86176 behind the algorithm
    // hub. Of these the hub's PPG reads only PPG_SR (25 or 200 Hz), unless the firmware runs it
    // itself, when it reads PPG_SR and SMP_AVE as the MAX86916 does.
    //
    // PPG_FW_CONTROL, GEN_CFG_3's bit 7, from firmware v2.02.000 on a Pulse+ from revision 9 (the
    // doc, §3.4): with one of green, IR and red on and `algo_hub` off, the firmware runs the
    // MAX86176 itself, the hub only a bridge, at PPG_SR's rate over SMP_AVE's samples, 200 Hz at
    // most (`data_block::fw_ppg_rate_hz`), and with no algorithm
    // (`OperationalConfig::ppg_fw_control_active`); with `algo_hub` on the algorithm runs and the
    // bit is ignored. Bytes 61-64, 66 and 71 then set how the firmware drives the LEDs, with the
    // meaning they have on the MAX86916 (the doc, §6; the sensor hub doc, §4.4); a zero is used
    // as zero.
    bits(
        "ppg_fw_control",
        "PPG Firmware Control",
        PPG_FW_CONTROL_OPTIONS,
        4,
        7,
        1,
    )
    .when(ppg_fw_control),
    // PPG_BOTH_PDS, GEN_CFG_3's bit 6 (which was PPG_VIA_HUB), from firmware v2.02.000 on a Pulse+
    // from revision 9 (the doc, §3.4): the PPG block holds both photodiodes of each of green, IR and
    // red that is on, the second (green's photodiode 3, IR's and red's photodiode 1) after the
    // first, whoever runs the PPG and at either rate (`OperationalConfig::ppg_both_pds_active`).
    // The second is not regulated, and can read full scale.
    bits(
        "ppg_both_pds",
        "PPG Both Photodiodes",
        PPG_BOTH_PDS_OPTIONS,
        4,
        6,
        1,
    )
    .when(ppg_both_pds),
    bits(
        "ppg_sample_rate",
        "PPG Rate",
        PPG_SAMPLE_RATE_OPTIONS,
        60,
        2,
        3,
    )
    .when(ppg),
    bits(
        "ppg_pulse_width",
        "Pulse Width",
        PPG_PULSE_WIDTH_OPTIONS,
        60,
        0,
        2,
    )
    .when(ppg),
    bits(
        "ppg_adc_resolution",
        "ADC Range",
        PPG_ADC_RESOLUTION_OPTIONS,
        60,
        5,
        2,
    )
    .when(ppg),
    bits(
        "ppg_sample_average",
        "Sample Average",
        PPG_SAMPLE_AVERAGE_OPTIONS,
        59,
        5,
        3,
    )
    .reserving(&[6, 7])
    .when(ppg),
    // The whole of byte 71, which the firmware passes to the MAX86916 as it is (ppgProxMode). With
    // PPG_FW_CONTROL the firmware reads its bits 1-0 alone: 0 a fixed current with the LEDs never
    // off; 1 the AGC, with green and red off while off skin, its frames going on at its rate; 2 or 3
    // the AGC and the MAX86176's own proximity mode, with no frames at all while off skin.
    bytes(
        "ppg_proximity_detection_mode",
        "Proximity Detection Mode",
        PPG_PROXIMITY_DETECTION_MODE_OPTIONS,
        71,
        1,
    )
    .when(ppg),
    // Milliamps, held to the byte; the doc gives 204 mA as the practical most. With PPG_FW_CONTROL:
    // the current the LEDs start at, and the fixed one with the AGC off.
    bytes(
        "ppg_led_default_current",
        "PPG Default LED Current (mA)",
        &[],
        61,
        1,
    )
    .when(ppg),
    // With PPG_FW_CONTROL, the AGC's ceiling for IR and red, and for green (there is no blue LED);
    // the firmware holds each to the MAX86176's 127.5 mA.
    bytes(
        "ppg_led_max_current_red_ir",
        "PPG Max Red and IR LED Current (mA)",
        &[],
        62,
        1,
    )
    .when(ppg),
    bytes(
        "ppg_led_max_current_green_blue",
        "PPG Max Green and Blue LED Current (mA)",
        &[],
        63,
        1,
    )
    .when(ppg),
    // With PPG_FW_CONTROL, the AGC's target as a share of the ADC's positive range (the doc gives
    // 10-90%).
    bytes(
        "ppg_agc_target_percent",
        "PPG AGC Target (% of range)",
        &[],
        64,
        1,
    )
    .held(0, 100)
    .when(ppg),
    // With PPG_FW_CONTROL, IR's current while off skin.
    bytes(
        "ppg_led_pilot_current",
        "PPG Pilot LED Current (mA)",
        &[],
        66,
        1,
    )
    .when(ppg),
    // The crosstalks, bytes 67-70: the firmware passes each byte as it is; the doc uses bits 4-0,
    // so a write is held to 31.
    bytes("ppg_dac1_crosstalk", "PPG DAC1 Crosstalk", &[], 67, 1)
        .held(0, 31)
        .when(ppg),
    bytes("ppg_dac2_crosstalk", "PPG DAC2 Crosstalk", &[], 68, 1)
        .held(0, 31)
        .when(ppg),
    bytes("ppg_dac3_crosstalk", "PPG DAC3 Crosstalk", &[], 69, 1)
        .held(0, 31)
        .when(ppg),
    bytes("ppg_dac4_crosstalk", "PPG DAC4 Crosstalk", &[], 70, 1)
        .held(0, 31)
        .when(ppg),
    // The second generation's block, bytes 72-91 (the doc, §9 and §9a).
    bytes("light_gain", "Light Gain", LIGHT_GAIN_OPTIONS, 72, 1)
        .held(0, 7)
        .when(light),
    bytes(
        "light_exposure",
        "Light Exposure",
        LIGHT_EXPOSURE_OPTIONS,
        73,
        1,
    )
    .held(0, 7)
    .when(light),
    bits(
        "light_dark_channel",
        "Light Dark Channel",
        LIGHT_DARK_CHANNEL_OPTIONS,
        74,
        1,
        1,
    )
    .when(light),
    bytes(
        "light_sample_rate",
        "Light Sample Rate",
        LIGHT_SAMPLE_RATE_OPTIONS,
        75,
        1,
    )
    .held(0, 6)
    .when(light),
    bits(
        "skin_temperature_measurement",
        "Skin Temperature Measurement",
        SKIN_TEMPERATURE_MEASUREMENT_OPTIONS,
        76,
        0,
        1,
    )
    .when(skin_temperature),
    // The MLX90632's refresh code (0.5 to 64 Hz), offered as the medical output rate it gives,
    // half the refresh rate (the doc, §9).
    bits(
        "skin_temperature_refresh_rate",
        "Skin Temperature Refresh Rate",
        SKIN_TEMPERATURE_REFRESH_RATE_OPTIONS,
        76,
        1,
        3,
    )
    .when(skin_temperature),
    bytes(
        "algo_operating_mode",
        "Algorithm Operating Mode",
        ALGO_OPERATING_MODE_OPTIONS,
        78,
        1,
    )
    .held(0, 5)
    .when(algo_hub),
    bits(
        "algo_report_mode",
        "Algorithm Report Mode",
        ALGO_REPORT_MODE_OPTIONS,
        79,
        0,
        2,
    )
    .reserving(&[3])
    .when(algo_hub),
    bits(
        "algo_report_period",
        "Algorithm Report Period",
        &[],
        79,
        2,
        6,
    )
    .when(algo_hub),
    bits(
        "algo_afe_enabled",
        "Algorithm AFE Enabled",
        ALGO_AFE_ENABLED_OPTIONS,
        80,
        0,
        1,
    )
    .when(algo_hub),
    bits(
        "algo_scd_enabled",
        "Algorithm SCD Enabled",
        ALGO_SCD_ENABLED_OPTIONS,
        80,
        1,
        1,
    )
    .when(algo_hub),
    bits(
        "algo_auto_pd_current",
        "Algorithm Auto PD Current",
        ALGO_AUTO_PD_CURRENT_OPTIONS,
        80,
        2,
        1,
    )
    .when(algo_hub),
    bytes("algo_initial_hr", "Algorithm Initial HR (bpm)", &[], 81, 1).when(algo_hub),
    // The algorithm's subject: 0 in any is the firmware's default (175 cm, 78 kg, 30 years).
    bytes("person_height_cm", "Person Height (cm)", &[], 86, 2).when(person),
    bytes("person_weight_kg", "Person Weight (kg)", &[], 88, 2).when(person),
    bytes("person_age", "Person Age (years)", &[], 90, 1).when(person),
    bytes(
        "person_gender",
        "Person Gender",
        PERSON_GENDER_OPTIONS,
        91,
        1,
    )
    .held(0, 1)
    .when(person),
];

const BLUETOOTH_ENABLED_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const USB_ENABLED_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const PRIORITISE_LONG_TERM_FLASH_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const DEVICE_ENABLED_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const RECORDING_ENABLED_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const DATA_COMPRESSION_MODE_OPTIONS: &[(i64, &str)] =
    &[(0, "Off"), (1, "ZLIB (future)"), (2, "XZ (future)")];
const PASSKEY_MODE_OPTIONS: &[(i64, &str)] = &[(0, "SECURE"), (1, "NONE"), (2, "CUSTOM")];
const BATTERY_TYPE_OPTIONS: &[(i64, &str)] = &[(0, "Zinc-Air"), (1, "NiMH")];
const BLE_TX_POWER_OPTIONS: &[(i64, &str)] = &[
    (8, "+8 dBm"),
    (7, "+7 dBm"),
    (6, "+6 dBm"),
    (5, "+5 dBm"),
    (4, "+4 dBm"),
    (3, "+3 dBm"),
    (2, "+2 dBm"),
    (0, "+0 dBm"),
    (252, "-4 dBm"),
    (248, "-8 dBm"),
    (244, "-12 dBm"),
    (240, "-16 dBm"),
    (236, "-20 dBm"),
    (216, "-40 dBm"),
];
const HR_PPG_CHANNEL_OPTIONS: &[(i64, &str)] = &[(0, "IR"), (1, "RED"), (2, "GREEN"), (3, "BLUE")];
const PENDING_EVENTS_SCHEDULER_DISABLED_OPTIONS: &[(i64, &str)] =
    &[(0, "Enabled"), (1, "Disabled")];
const RESUME_RECORDING_ON_ACTIVITY_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const LOW_BATTERY_AUTO_STOP_DISABLED_OPTIONS: &[(i64, &str)] = &[(0, "Enabled"), (1, "Disabled")];
const LED_MODE_OPTIONS: &[(i64, &str)] = &[(0, "Off"), (1, "On"), (2, "Low-power")];
const LED_AUTO_BRIGHTNESS_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const ADC_SAMPLING_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Off"),
    (1, "32768.0 Hz"),
    (2, "16384.0 Hz"),
    (3, "8192.0 Hz"),
    (4, "6553.6 Hz"),
    (5, "4096.0 Hz"),
    (6, "3276.8 Hz"),
    (7, "2048.0 Hz"),
    (8, "1638.4 Hz"),
    (9, "1310.72 Hz"),
    (10, "1024.0 Hz"),
    (11, "819.2 Hz"),
    (12, "655.36 Hz"),
    (13, "512.0 Hz"),
    (14, "409.6 Hz"),
    (15, "327.68 Hz"),
    (16, "256.0 Hz"),
    (17, "204.8 Hz"),
    (18, "163.84 Hz"),
    (19, "128.0 Hz"),
    (20, "102.4 Hz"),
    (21, "81.92 Hz"),
    (22, "64.0 Hz"),
    (23, "51.2 Hz"),
    (24, "40.96 Hz"),
    (25, "32.0 Hz"),
    (26, "25.6 Hz"),
    (27, "20.48 Hz"),
    (28, "16.0 Hz"),
    (29, "12.8 Hz"),
    (30, "10.24 Hz"),
    (31, "8.0 Hz"),
    (32, "6.4 Hz"),
    (33, "5.12 Hz"),
    (34, "4.0 Hz"),
    (35, "3.2 Hz"),
    (36, "2.56 Hz"),
    (37, "2.0 Hz"),
    (38, "1.6 Hz"),
    (39, "1.28 Hz"),
    (40, "1.0 Hz"),
    (41, "0.8 Hz"),
    (42, "0.64 Hz"),
];
const ADC_OVERSAMPLING_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Disabled"),
    (1, "2x"),
    (2, "4x"),
    (3, "8x"),
    (4, "16x"),
    (5, "32x"),
    (6, "64x"),
    (7, "128x"),
    (8, "256x"),
];
const GSR_RANGE_OPTIONS: &[(i64, &str)] = &[
    (0, "Range 0 (8k-63k or 125uS-15.87uS)"),
    (1, "Range 1 (63k-220k or 15.87uS-4.5uS)"),
    (2, "Range 2 (220k-680k or 4.5uS-1.47uS)"),
    (3, "Range 3 (680k-4.7M or 1.47uS-0.21uS)"),
    (4, "Auto-Range"),
];
const ACCEL1_RANGE_OPTIONS: &[(i64, &str)] = &[(0, "+-2g"), (1, "+-4g"), (2, "+-8g"), (3, "+-16g")];
const ACCEL1_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Power-down"),
    (1, "12.5/1.6 Hz"),
    (2, "12.5 Hz"),
    (3, "25 Hz"),
    (4, "50 Hz"),
    (5, "100 Hz"),
    (6, "200 Hz"),
    (7, "400/200 Hz"),
    (8, "800/200 Hz"),
    (9, "1600/200 Hz"),
];
const ACCEL1_MODE_OPTIONS: &[(i64, &str)] = &[
    (0, "Low-Power"),
    (1, "High-Performance"),
    (2, "Single conversion"),
];
const ACCEL1_LP_MODE_OPTIONS: &[(i64, &str)] = &[(0, "LP1"), (1, "LP2"), (2, "LP3"), (3, "LP4")];
const ACCEL1_BANDWIDTH_OPTIONS: &[(i64, &str)] =
    &[(0, "ODR/2"), (1, "ODR/4"), (2, "ODR/10"), (3, "ODR/20")];
const ACCEL1_FILTERED_DATA_TYPE_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const ACCEL1_LOW_NOISE_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const ACCEL1_HP_REFERENCE_MODE_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const ACCEL1_FIFO_MODE_OPTIONS: &[(i64, &str)] = &[
    (0, "Bypass"),
    (1, "FIFO"),
    (3, "Continuous-to-FIFO"),
    (4, "Bypass-to-Continuous"),
    (6, "Continuous"),
];
const ACCEL2_GYRO_FIFO_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Disabled"),
    (1, "12.5 Hz"),
    (2, "26 Hz"),
    (3, "52 Hz"),
    (4, "104 Hz"),
    (5, "208 Hz"),
    (6, "416 Hz"),
    (7, "833 Hz"),
    (8, "1.66 kHz"),
    (9, "3.33 kHz"),
    (10, "6.66 kHz"),
];
const ACCEL2_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Power-down"),
    (1, "12.5 Hz"),
    (2, "26 Hz"),
    (3, "52 Hz"),
    (4, "104 Hz"),
    (5, "208 Hz"),
    (6, "416 Hz"),
    (7, "833 Hz"),
    (8, "1.66 kHz"),
    (9, "3.33 kHz"),
    (10, "6.66 kHz"),
];
const GYRO_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Power-down"),
    (1, "12.5 Hz"),
    (2, "26 Hz"),
    (3, "52 Hz"),
    (4, "104 Hz"),
    (5, "208 Hz"),
    (6, "416 Hz"),
    (7, "833 Hz"),
    (8, "1.66 kHz"),
];
const ACCEL2_RANGE_OPTIONS: &[(i64, &str)] = &[(0, "+-2g"), (1, "+-16g"), (2, "+-4g"), (3, "+-8g")];
const GYRO_RANGE_OPTIONS: &[(i64, &str)] = &[
    (0, "250 dps"),
    (1, "500 dps"),
    (2, "1000 dps"),
    (3, "2000 dps"),
];
const ACCEL2_FIFO_DECIMATION_OPTIONS: &[(i64, &str)] = &[
    (0, "Not in FIFO"),
    (1, "No decimation"),
    (2, "x2"),
    (3, "x3"),
    (4, "x4"),
    (5, "x8"),
    (6, "x16"),
    (7, "x32"),
];
const GYRO_FIFO_DECIMATION_OPTIONS: &[(i64, &str)] = &[
    (0, "Not in FIFO"),
    (1, "No decimation"),
    (2, "x2"),
    (3, "x3"),
    (4, "x4"),
    (5, "x8"),
    (6, "x16"),
    (7, "x32"),
];
const ACCEL2_GYRO_FIFO_MODE_OPTIONS: &[(i64, &str)] = &[
    (0, "Bypass"),
    (1, "FIFO"),
    (3, "Continuous-to-FIFO"),
    (4, "Bypass-to-Continuous"),
    (6, "Continuous"),
];
const ACCEL2_BANDWIDTH_OPTIONS: &[(i64, &str)] =
    &[(0, "400 Hz"), (1, "200 Hz"), (2, "100 Hz"), (3, "50 Hz")];
const GYRO_FULL_SCALE_125DPS_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const GYRO_HIGH_PERFORMANCE_DISABLED_OPTIONS: &[(i64, &str)] = &[(0, "Enabled"), (1, "Disabled")];
const GYRO_HIGH_PASS_FILTER_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const GYRO_HIGH_PASS_CUT_OFF_OPTIONS: &[(i64, &str)] = &[
    (0, "0.0081 Hz"),
    (1, "0.0324 Hz"),
    (2, "2.07 Hz"),
    (3, "16.32 Hz"),
];
const GYRO_HIGH_PASS_RESET_OPTIONS: &[(i64, &str)] = &[(0, "Off"), (1, "On")];
const ROUNDING_STATUS_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const TIMER_PEDO_FIFO_ENABLE_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const TIMER_PEDO_FIFO_DRDY_OPTIONS: &[(i64, &str)] = &[(0, "DRDY"), (1, "Step detect")];
const ACCEL2_LPF2_SELECTION_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const ACCEL2_HIGH_PASS_SLOPE_FILTER_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const ACCEL2_LOW_PASS_ON_6D_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const LSM6DSV_ACCEL_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Off"),
    (1, "1.875 Hz (low-power only)"),
    (2, "7.5 Hz (high-performance only)"),
    (3, "15 Hz"),
    (4, "30 Hz"),
    (5, "60 Hz"),
    (6, "120 Hz"),
    (7, "240 Hz"),
    (8, "480 Hz (high-performance only)"),
    (9, "960 Hz (high-performance only)"),
    (10, "1920 Hz (high-performance only)"),
    (11, "3840 Hz (high-performance only)"),
    (12, "7680 Hz (high-performance only)"),
];
const LSM6DSV_ACCEL_RANGE_OPTIONS: &[(i64, &str)] =
    &[(0, "+-2g"), (1, "+-4g"), (2, "+-8g"), (3, "+-16g")];
const LSM6DSV_ACCEL_OP_MODE_OPTIONS: &[(i64, &str)] = &[
    (0, "High-performance"),
    (1, "Low-power mode 1 (2 samples averaged)"),
    (2, "Low-power mode 2 (4 samples averaged)"),
    (3, "Low-power mode 3 (8 samples averaged)"),
];
const LSM6DSV_GYRO_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Off"),
    (2, "7.5 Hz"),
    (3, "15 Hz"),
    (4, "30 Hz"),
    (5, "60 Hz"),
    (6, "120 Hz"),
    (7, "240 Hz"),
    (8, "480 Hz (high-performance only)"),
    (9, "960 Hz (high-performance only)"),
    (10, "1920 Hz (high-performance only)"),
    (11, "3840 Hz (high-performance only)"),
    (12, "7680 Hz (high-performance only)"),
];
const LSM6DSV_GYRO_OP_MODE_OPTIONS: &[(i64, &str)] = &[(0, "High-performance"), (1, "Low-power")];
const LSM6DSV_GYRO_RANGE_OPTIONS: &[(i64, &str)] = &[
    (0, "125 dps"),
    (1, "250 dps"),
    (2, "500 dps"),
    (3, "1000 dps"),
    (4, "2000 dps"),
];
const MAG_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "15 Hz (LIS2MDL 20 Hz)"),
    (1, "30 Hz (LIS2MDL 50 Hz)"),
    (2, "60 Hz (LIS2MDL 100 Hz)"),
    (3, "120 Hz (LIS2MDL 100 Hz)"),
];
const PPG_SAMPLE_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "50 Hz"),
    (1, "100 Hz"),
    (2, "200 Hz"),
    (3, "400 Hz"),
    (4, "800 Hz"),
    (5, "1000 Hz"),
    (6, "1600 Hz"),
    (7, "3200 Hz"),
];
const PPG_PULSE_WIDTH_OPTIONS: &[(i64, &str)] =
    &[(0, "50 us"), (1, "100 us"), (2, "200 us"), (3, "400 us")];
const PPG_ADC_RESOLUTION_OPTIONS: &[(i64, &str)] = &[
    (0, "7.8125 / 4096"),
    (1, "15.625 / 8192"),
    (2, "31.25 / 16384"),
    (3, "62.5 / 32768"),
];
const PPG_SAMPLE_AVERAGE_OPTIONS: &[(i64, &str)] =
    &[(0, "1"), (1, "2"), (2, "4"), (3, "8"), (4, "16"), (5, "32")];
const PPG_FW_CONTROL_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const PPG_BOTH_PDS_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const PPG_PROXIMITY_DETECTION_MODE_OPTIONS: &[(i64, &str)] = &[
    (0, "AGC Off / Prox Off"),
    (1, "AGC On / Driver Prox"),
    (2, "AGC On / Hybrid Prox"),
];
const LIGHT_GAIN_OPTIONS: &[(i64, &str)] = &[
    (0, "1.0x"),
    (1, "1.67x"),
    (2, "2.5x"),
    (3, "5.0x"),
    (4, "10.0x"),
    (5, "25.0x"),
    (6, "50.0x"),
    (7, "66.67x"),
];
const LIGHT_EXPOSURE_OPTIONS: &[(i64, &str)] = &[
    (0, "100 ms (max 10 Hz)"),
    (1, "1.6 ms (max 20 Hz)"),
    (2, "6.4 ms (max 20 Hz)"),
    (3, "12.8 ms (max 20 Hz)"),
    (4, "25.6 ms (max 20 Hz)"),
    (5, "51.2 ms (max ~19 Hz)"),
    (6, "102.4 ms (max ~9.8 Hz)"),
    (7, "204.8 ms (max ~4.9 Hz)"),
];
const LIGHT_DARK_CHANNEL_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const LIGHT_SAMPLE_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "Off"),
    (1, "0.5 Hz"),
    (2, "1 Hz"),
    (3, "2 Hz"),
    (4, "5 Hz"),
    (5, "10 Hz"),
    (6, "20 Hz"),
];
const SKIN_TEMPERATURE_MEASUREMENT_OPTIONS: &[(i64, &str)] = &[
    (0, "Medical (25–42.5 °C, ±0.2 °C)"),
    (1, "Extended (wider range, lower accuracy)"),
];
const SKIN_TEMPERATURE_REFRESH_RATE_OPTIONS: &[(i64, &str)] = &[
    (0, "0.25 Hz"),
    (1, "0.5 Hz"),
    (2, "1 Hz"),
    (3, "2 Hz"),
    (4, "4 Hz"),
    (5, "8 Hz"),
    (6, "16 Hz"),
    (7, "32 Hz"),
];
const ALGO_OPERATING_MODE_OPTIONS: &[(i64, &str)] = &[
    (0, "Raw"),
    (1, "WHRM (HR)"),
    (3, "IRN"),
    (4, "HRV"),
    (5, "RR"),
];
// The firmware names 1 and 2. 0 is what a configuration holds until it is set: the firmware hands
// it to the hub as it is, which then runs no algorithm and sends no samples, neither the
// algorithm's output nor the PPG, so it is an option, worded so. 3 stays reserved.
const ALGO_REPORT_MODE_OPTIONS: &[(i64, &str)] =
    &[(0, "Off (no samples)"), (1, "Basic"), (2, "Extended")];
const ALGO_AFE_ENABLED_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const ALGO_SCD_ENABLED_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const ALGO_AUTO_PD_CURRENT_OPTIONS: &[(i64, &str)] = &[(0, "Disabled"), (1, "Enabled")];
const PERSON_GENDER_OPTIONS: &[(i64, &str)] = &[(0, "Male"), (1, "Female")];
