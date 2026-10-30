//! The operational configuration's settings: their names, the driver's labels where it has them
//! and the firmware's words otherwise, and their options (each sensor class's ISensorConfig enum,
//! or the firmware's table in docs/VERISENSE_OPERATIONAL_CONFIGURATION.md).

use crate::configure::Setting;

const fn choice(
    key: &'static str,
    label: &'static str,
    options: &'static [(i64, &'static str)],
) -> Setting {
    Setting {
        key,
        label,
        options,
        text: false,
        read_only: None,
    }
}

const fn number(key: &'static str, label: &'static str) -> Setting {
    choice(key, label, &[])
}

pub(super) const OFF_ON: &[(i64, &str)] = &[(0, "Off"), (1, "On")];

// The settings, with the driver's configuration labels where it has them (each sensor class's
// GuiLabelConfig) and its own words otherwise, and their options: the codes and labels of the enum
// each setter takes (the ISensorConfig enums).
pub(super) static BLUETOOTH_ENABLED: Setting =
    choice("bluetooth_enabled", "Bluetooth Enabled", OFF_ON);
pub(super) static USB_ENABLED: Setting = choice("usb_enabled", "USB Enabled", OFF_ON);
/// GEN_CFG_0 bit 2, which firmware from v2.00.007 ignores (DEV-806; ASM_definitions.h,
/// cfg0UnusedBit2).
pub(super) static PRIORITISE_LONG_TERM_FLASH: Setting = choice(
    "prioritise_long_term_flash",
    "Prioritise Long-Term Flash",
    OFF_ON,
);
pub(super) static DEVICE_ENABLED: Setting = choice("device_enabled", "Device Enabled", OFF_ON);
pub(super) static RECORDING_ENABLED: Setting =
    choice("recording_enabled", "Recording Enabled", OFF_ON);
/// AsmBinaryFileConstants.DATA_COMPRESSION_MODE.
pub(super) static DATA_COMPRESSION_MODE: Setting = choice(
    "data_compression_mode",
    "Data Compression Mode",
    &[(0, "NONE"), (1, "ZLIB"), (2, "XZ")],
);
/// VerisenseDevice.PASSKEY_MODE: GEN_CFG_2 bits 3-2 in firmware v1.02.093 to v1.02.098 (ASM-1793);
/// from v1.02.099 the passkey is the production configuration's (ASM-1845).
pub(super) static PASSKEY_MODE: Setting = choice(
    "passkey_mode",
    "Passkey Mode",
    &[(0, "SECURE"), (1, "NONE"), (2, "CUSTOM")],
);
/// VerisenseDevice.BATTERY_TYPE.
pub(super) static BATTERY_TYPE: Setting = choice(
    "battery_type",
    "Battery Type",
    &[(0, "ZINC_AIR"), (1, "NIMH")],
);
/// Minutes since 1 January 1970, in the device's local time: four bytes, as the firmware holds
/// them (ASM_definitions.h, start_time).
pub(super) static RECORDING_START_TIME: Setting =
    number("recording_start_time", "Recording Start Time");
pub(super) static RECORDING_END_TIME: Setting = number("recording_end_time", "Recording End Time");
pub(super) static BLE_CONNECTION_RETRIES_PER_DAY: Setting = number(
    "ble_connection_retries_per_day",
    "BLE Connection Retries Per Day",
);
/// VerisenseDevice.BLE_TX_POWER, and 0xD8, which the firmware takes as -40 dBm too
/// (docs/VERISENSE_OPERATIONAL_CONFIGURATION.md §6.2): each code is the byte the firmware takes.
pub(super) static BLE_TX_POWER_SETTING: Setting = choice(
    "ble_tx_power",
    "BLE TX Power",
    &[
        (8, "+8 dBm"),
        (7, "+7 dBm"),
        (6, "+6 dBm"),
        (5, "+5 dBm"),
        (4, "+4 dBm"),
        (3, "+3 dBm"),
        (2, "+2 dBm"),
        (0, "0 dBm"),
        (252, "-4 dBm"),
        (248, "-8 dBm"),
        (244, "-12 dBm"),
        (240, "-16 dBm"),
        (236, "-20 dBm"),
        (255, "-40 dBm"),
        (216, "-40 dBm"),
    ],
);
/// The data transfer, status and real-world-clock schedules (pendingEventScheduleDataTransfer,
/// StatusSync and RwcSync), each part as its PendingEventSchedule setter takes it.
pub(super) static SCHEDULES: [[Setting; 4]; 3] = [
    [
        number(
            "data_transfer_interval_hours",
            "Data Transfer Interval (hours)",
        ),
        number(
            "data_transfer_wakeup_time_minutes",
            "Data Transfer Wake-up Time (minutes)",
        ),
        number(
            "data_transfer_wakeup_duration_minutes",
            "Data Transfer Wake-up Duration (minutes)",
        ),
        number(
            "data_transfer_retry_interval_minutes",
            "Data Transfer Retry Interval (minutes)",
        ),
    ],
    [
        number("status_sync_interval_hours", "Status Sync Interval (hours)"),
        number(
            "status_sync_wakeup_time_minutes",
            "Status Sync Wake-up Time (minutes)",
        ),
        number(
            "status_sync_wakeup_duration_minutes",
            "Status Sync Wake-up Duration (minutes)",
        ),
        number(
            "status_sync_retry_interval_minutes",
            "Status Sync Retry Interval (minutes)",
        ),
    ],
    [
        number("rwc_sync_interval_hours", "RWC Sync Interval (hours)"),
        number(
            "rwc_sync_wakeup_time_minutes",
            "RWC Sync Wake-up Time (minutes)",
        ),
        number(
            "rwc_sync_wakeup_duration_minutes",
            "RWC Sync Wake-up Duration (minutes)",
        ),
        number(
            "rwc_sync_retry_interval_minutes",
            "RWC Sync Retry Interval (minutes)",
        ),
    ],
];
pub(super) static ADAPTIVE_SCHEDULER_INTERVAL: Setting = number(
    "adaptive_scheduler_interval",
    "Adaptive Scheduler Interval (minutes)",
);
pub(super) static ADAPTIVE_SCHEDULER_FAIL_COUNT: Setting = number(
    "adaptive_scheduler_fail_count",
    "Adaptive Scheduler Fail Count",
);
pub(super) static PPG_RECORDING_DURATION: Setting = number(
    "ppg_recording_duration_seconds",
    "PPG Recording Duration (seconds)",
);
pub(super) static PPG_RECORDING_INTERVAL: Setting = number(
    "ppg_recording_interval_minutes",
    "PPG Recording Interval (minutes)",
);
/// SensorBattVoltageVerisense.ADC_SAMPLING_RATES: 32768 Hz over a divider.
pub(super) static ADC_SAMPLING_RATE: Setting = choice(
    "adc_sampling_rate",
    "ADC Sampling Rate",
    &[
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
    ],
);
/// SensorGSRVerisense.GSR_RANGE, in byte 51 bits 2-0 as the firmware has it
/// (Includes/ASM_common_source/ASM_definitions.h, gsrRangeSetting).
pub(super) static GSR_RANGE: Setting = choice(
    "gsr_range",
    "GSR Range",
    &[
        (0, "8kΩ to 63kΩ"),
        (1, "63kΩ to 220kΩ"),
        (2, "220kΩ to 680kΩ"),
        (3, "680kΩ to 4.7MΩ"),
        (4, "Auto-Range"),
    ],
);

// SensorLIS2DW12.
pub(super) static ACCEL1_RANGE: Setting = choice(
    "accel1_range",
    "Range",
    &[(0, "± 2g"), (1, "± 4g"), (2, "± 8g"), (3, "± 16g")],
);
/// LIS2DW12_ACCEL_RATE in high-performance mode, with code 2, which the driver lacks: 12.5 Hz, as
/// the firmware has it (Includes/ASM_common_source/LIS2DW12/hal_lis2dw12.h,
/// lis2dw12SamplingRatesHp).
pub(super) static ACCEL1_RATE: Setting = choice(
    "accel1_rate",
    "Accel_Rate",
    &[
        (0, "Power-down"),
        (1, "12.5Hz"),
        (2, "12.5Hz"),
        (3, "25.0Hz"),
        (4, "50.0Hz"),
        (5, "100.0Hz"),
        (6, "200.0Hz"),
        (7, "400.0Hz"),
        (8, "800.0Hz"),
        (9, "1600.0Hz"),
    ],
);
/// In low-power mode, where codes 7-9 are 200 Hz too (lis2dw12SamplingRatesLp), and in single
/// conversion mode.
pub(super) static ACCEL1_RATE_LOW_POWER: Setting = choice(
    "accel1_rate",
    "Accel_Rate",
    &[
        (0, "Power-down"),
        (1, "1.6Hz"),
        (2, "12.5Hz"),
        (3, "25.0Hz"),
        (4, "50.0Hz"),
        (5, "100.0Hz"),
        (6, "200.0Hz"),
        (7, "200.0Hz"),
        (8, "200.0Hz"),
        (9, "200.0Hz"),
    ],
);
/// LIS2DW12_MODE, and single conversion (2), which the driver lacks: the register's MODE field
/// (docs/VERISENSE_OPERATIONAL_CONFIGURATION.md §4.1).
pub(super) static ACCEL1_MODE: Setting = choice(
    "accel1_mode",
    "Mode",
    &[
        (0, "Low-Power Mode (12/14-bit resolution)"),
        (1, "High-Performance Mode (14-bit resolution)"),
        (2, "Single Conversion Mode"),
    ],
);
pub(super) static ACCEL1_LP_MODE: Setting = choice(
    "accel1_lp_mode",
    "LP Mode",
    &[
        (0, "LP1: 12-bit resolution, Noise=4.5mg(RMS)"),
        (1, "LP2: 14-bit resolution, Noise=2.4mg(RMS)"),
        (2, "LP3: 14-bit resolution, Noise=1.8mg(RMS)"),
        (3, "LP4: 14-bit resolution, Noise=1.3mg(RMS)"),
    ],
);
pub(super) static ACCEL1_BANDWIDTH: Setting = choice(
    "accel1_bandwidth",
    "Bandwidth Filter",
    &[
        (0, "ODR/2 (up to ODR = 800 Hz, 400 Hz when ODR = 1600 Hz)"),
        (1, "ODR/4 (HP/LP)"),
        (2, "ODR/10 (HP/LP)"),
        (3, "ODR/20 (HP/LP)"),
    ],
);
pub(super) static ACCEL1_FILTERED_DATA_TYPE: Setting = choice(
    "accel1_filtered_data_type",
    "Filtered Data Type Selection",
    &[
        (0, "Low-pass filter path selected"),
        (1, "High-pass filter path selected"),
    ],
);
pub(super) static ACCEL1_LOW_NOISE: Setting = choice(
    "accel1_low_noise",
    "Low Noise",
    &[(0, "Disabled"), (1, "Enabled")],
);
pub(super) static ACCEL1_HP_REFERENCE_MODE: Setting = choice(
    "accel1_hp_reference_mode",
    "High-Pass Filter Reference Mode",
    &[
        (0, "High-pass filter reference mode disabled"),
        (1, "High-pass filter reference mode enabled"),
    ],
);
pub(super) static ACCEL1_FIFO_MODE: Setting = choice(
    "accel1_fifo_mode",
    "FIFO Mode",
    &[
        (0, "Bypass mode: FIFO turned off"),
        (1, "FIFO mode: Stops collecting data when FIFO is full"),
        (
            3,
            "Continuous-to-FIFO: Stream mode until trigger is deasserted, then FIFO mode",
        ),
        (
            4,
            "Bypass-to-Continuous: Bypass mode until trigger is deasserted, then FIFO mode",
        ),
        (
            6,
            "Continuous mode: If the FIFO is full, the new sample overwrites the older sample",
        ),
    ],
);
pub(super) static ACCEL1_FIFO_THRESHOLD: Setting = choice(
    "accel1_fifo_threshold",
    "FIFO Threshold",
    &[
        (0, "0"),
        (1, "1"),
        (2, "2"),
        (3, "3"),
        (4, "4"),
        (5, "5"),
        (6, "6"),
        (7, "7"),
        (8, "8"),
        (9, "9"),
        (10, "10"),
        (11, "11"),
        (12, "12"),
        (13, "13"),
        (14, "14"),
        (15, "15"),
        (16, "16"),
        (17, "17"),
        (18, "18"),
        (19, "19"),
        (20, "20"),
        (21, "21"),
        (22, "22"),
        (23, "23"),
        (24, "24"),
        (25, "25"),
        (26, "26"),
        (27, "27"),
        (28, "28"),
        (29, "29"),
        (30, "30"),
        (31, "31"),
    ],
);

// SensorLSM6DS3.
pub(super) static ACCEL2_GYRO_RATE: Setting = choice(
    "accel2_gyro_rate",
    "Accel_Gyro_Rate",
    &[
        (0, "Power-down"),
        (1, "12.5Hz"),
        (2, "26.0Hz"),
        (3, "52.0Hz"),
        (4, "104.0Hz"),
        (5, "208.0Hz"),
        (6, "416.0Hz"),
        (7, "833.0Hz"),
        (8, "1666.0Hz"),
    ],
);
/// LSM6DS3_ACCEL_RANGE: its codes are not in range order.
pub(super) static ACCEL2_RANGE: Setting = choice(
    "accel2_range",
    "Accel_Range",
    &[(0, "± 2g"), (2, "± 4g"), (3, "± 8g"), (1, "± 16g")],
);
pub(super) static GYRO_RANGE: Setting = choice(
    "gyro_range",
    "Gyro_Range",
    &[
        (0, "± 250dps"),
        (1, "± 500dps"),
        (2, "± 1000dps"),
        (3, "± 2000dps"),
    ],
);
const FIFO_DECIMATION: &[(i64, &str)] = &[
    (0, "Sensor not in FIFO"),
    (1, "No decimation"),
    (2, "Decimation with factor 2"),
    (3, "Decimation with factor 3"),
    (4, "Decimation with factor 4"),
    (5, "Decimation with factor 8"),
    (6, "Decimation with factor 16"),
    (7, "Decimation with factor 32"),
];
pub(super) static ACCEL2_FIFO_DECIMATION: Setting = choice(
    "accel2_fifo_decimation",
    "Accel FIFO Decimation",
    FIFO_DECIMATION,
);
pub(super) static GYRO_FIFO_DECIMATION: Setting = choice(
    "gyro_fifo_decimation",
    "Gyro FIFO Decimation",
    FIFO_DECIMATION,
);
/// FIFO_MODE (its "full2" is the driver's).
pub(super) static ACCEL2_GYRO_FIFO_MODE: Setting = choice(
    "accel2_gyro_fifo_mode",
    "FIFO Mode",
    &[
        (0, "Bypass mode: FIFO turned off"),
        (1, "FIFO mode: Stops collecting data when FIFO is full2"),
        (
            3,
            "Continuous mode until trigger is deasserted, then FIFO mode",
        ),
        (
            4,
            "Bypass mode until trigger is deasserted, then continuous mode",
        ),
        (
            6,
            "Continuous mode: If the FIFO is full, the new sample overwrites the older sample",
        ),
    ],
);
pub(super) static ACCEL2_BANDWIDTH: Setting = choice(
    "accel2_bandwidth",
    "Accel Anti-Aliasing Bandwidth Filter",
    &[(0, "400 Hz"), (1, "200 Hz"), (2, "100 Hz"), (3, "50 Hz")],
);
pub(super) static GYRO_FULL_SCALE_125DPS: Setting = choice(
    "gyro_full_scale_125dps",
    "Gyro Full Scale at 125 dps",
    OFF_ON,
);
/// The G_HM_MODE bit, which turns the gyro's high-performance mode off (the driver's
/// isGyroHighPerformanceMode returns the bit as it is).
pub(super) static GYRO_HIGH_PERFORMANCE_DISABLED: Setting = choice(
    "gyro_high_performance_disabled",
    "Gyro High-Performance Mode Disabled",
    OFF_ON,
);
pub(super) static GYRO_HIGH_PASS_FILTER: Setting = choice(
    "gyro_high_pass_filter",
    "Gyro Digital High-Pass Filter",
    OFF_ON,
);
pub(super) static GYRO_HIGH_PASS_CUT_OFF: Setting = choice(
    "gyro_high_pass_cut_off",
    "Gyro High-Pass Filter Cut-Off",
    &[
        (0, "0.0081 Hz"),
        (1, "0.0324 Hz"),
        (2, "2.07 Hz"),
        (3, "16.32 Hz"),
    ],
);
pub(super) static GYRO_HIGH_PASS_RESET: Setting = choice(
    "gyro_high_pass_reset",
    "Gyro Digital High-Pass Filter Reset",
    OFF_ON,
);
pub(super) static ROUNDING_STATUS: Setting = choice("rounding_status", "Rounding Status", OFF_ON);
/// TIMER_PEDO_FIFO_EN: the timestamp and step counter in the FIFO.
pub(super) static TIMER_PEDO_FIFO_ENABLE: Setting = choice(
    "timer_pedo_fifo_enable",
    "Timer and Pedometer in FIFO",
    OFF_ON,
);
/// TIMER_PEDO_FIFO_DRDY: a FIFO write at every step detected.
pub(super) static TIMER_PEDO_FIFO_DRDY: Setting =
    choice("timer_pedo_fifo_drdy", "FIFO Write at Every Step", OFF_ON);
pub(super) static ACCEL2_LPF2_SELECTION: Setting = choice(
    "accel2_lpf2_selection",
    "Accel Low-Pass Filter LPF2",
    OFF_ON,
);
/// HIGH_PASS_FILTER_CUT_OFF_FREQ_ACCEL with LPF2 off: the slope and high-pass filter's.
pub(super) static ACCEL2_FILTER_CUT_OFF: Setting = choice(
    "accel2_filter_cut_off",
    "Accel Filter Cut-Off",
    &[
        (0, "Rate/4"),
        (1, "Rate/100"),
        (2, "Rate/9"),
        (3, "Rate/400"),
    ],
);
/// With LPF2 on: the low-pass filter's.
pub(super) static ACCEL2_FILTER_CUT_OFF_LOW_PASS: Setting = choice(
    "accel2_filter_cut_off",
    "Accel Filter Cut-Off",
    &[
        (0, "Rate/50"),
        (1, "Rate/100"),
        (2, "Rate/9"),
        (3, "Rate/400"),
    ],
);
pub(super) static ACCEL2_HIGH_PASS_SLOPE_FILTER: Setting = choice(
    "accel2_high_pass_slope_filter",
    "Accel High-Pass or Slope Filter",
    OFF_ON,
);
pub(super) static ACCEL2_LOW_PASS_ON_6D: Setting =
    choice("accel2_low_pass_on_6d", "Low-Pass Filter on 6D", OFF_ON);

// SensorMAX86916.
pub(super) static PPG_SAMPLE_RATE: Setting = choice(
    "ppg_sample_rate",
    "PPG Rate",
    &[
        (0, "50.0Hz"),
        (1, "100.0Hz"),
        (2, "200.0Hz"),
        (3, "400.0Hz"),
        (4, "800.0Hz"),
        (5, "1000.0Hz"),
        (6, "1600.0Hz"),
        (7, "3200.0Hz"),
    ],
);
pub(super) static PPG_PULSE_WIDTH: Setting = choice(
    "ppg_pulse_width",
    "Pulse Width",
    &[(0, "50us"), (1, "100us"), (2, "200us"), (3, "400us")],
);
pub(super) static PPG_ADC_RESOLUTION: Setting = choice(
    "ppg_adc_resolution",
    "ADC Range",
    &[(0, "12-bit"), (1, "13-bit"), (2, "14-bit"), (3, "15-bit")],
);
pub(super) static PPG_SAMPLE_AVERAGE: Setting = choice(
    "ppg_sample_average",
    "Sample Average",
    &[
        (0, "No averaging"),
        (1, "2"),
        (2, "4"),
        (3, "8"),
        (4, "16"),
        (5, "32"),
    ],
);
pub(super) static PPG_PROXIMITY_DETECTION_MODE: Setting = choice(
    "ppg_proximity_detection_mode",
    "Proximity Detection Mode",
    &[
        (0, "Auto-gain Off, Proximity Detection Off"),
        (1, "Auto-gain Off, Proximity Detection - Driver Mode"),
        (2, "Auto-gain Off, Proximity detection - Hybrid Mode"),
    ],
);

// --- The firmware's settings, which the driver does not model ------------------------------------
// Each is a field of gOPERBytes (Includes/ASM_common_source/ASM_definitions.h), with the options
// docs/VERISENSE_OPERATIONAL_CONFIGURATION.md gives it.

/// GEN_CFG_2 bits 7-6, ppgToHrChSelect (ASM_definitions.h): the PPG channel heart rate is
/// computed from.
pub(super) static HR_PPG_CHANNEL: Setting = choice(
    "hr_ppg_channel",
    "HR PPG Channel",
    &[(0, "IR"), (1, "Red"), (2, "Green"), (3, "Blue")],
);
/// GEN_CFG_2 bit 4 (pendingEventsSchedulerDisabled, ASM_definitions.h): 1 turns the pending-events
/// wake scheduler off.
pub(super) static PENDING_EVENTS_SCHEDULER_DISABLED: Setting = choice(
    "pending_events_scheduler_disabled",
    "Pending Events Scheduler Disabled",
    OFF_ON,
);
/// GEN_CFG_2 bit 3 (lowBattAutoStopDisabled, ASM_definitions.h, DEV-366): 1 keeps the device
/// recording below the low-battery threshold.
pub(super) static LOW_BATTERY_AUTO_STOP_DISABLED: Setting = choice(
    "low_battery_auto_stop_disabled",
    "Low-Battery Auto-Stop Disabled",
    OFF_ON,
);
/// GEN_CFG_3 bits 1-0 (ledMode, ASM_definitions.h).
pub(super) static LED_MODE: Setting = choice(
    "led_mode",
    "LED Mode",
    &[(0, "Off"), (1, "On"), (2, "Low-power")],
);
/// Byte 29 bits 5-0 (inactiveTimeoutMinutes, ASM_definitions.h): minutes without activity before
/// recording stops; 0 for never.
pub(super) static INACTIVE_TIMEOUT_MINUTES: Setting =
    number("inactive_timeout_minutes", "Inactive Timeout (minutes)");
/// Byte 29 bit 6 (resumeRecOnActivity, ASM_definitions.h): recording resumes on activity, rather
/// than stopping.
pub(super) static RESUME_RECORDING_ON_ACTIVITY: Setting = choice(
    "resume_recording_on_activity",
    "Resume Recording on Activity",
    OFF_ON,
);
/// Byte 51 bits 7-4 (adcOversampleRate, ASM_definitions.h): the ADC's oversampling.
pub(super) static ADC_OVERSAMPLING_RATE: Setting = choice(
    "adc_oversampling_rate",
    "ADC Oversampling Rate",
    &[
        (0, "Disabled"),
        (1, "2x"),
        (2, "4x"),
        (3, "8x"),
        (4, "16x"),
        (5, "32x"),
        (6, "64x"),
        (7, "128x"),
        (8, "256x"),
    ],
);
/// GYRO_ACCEL2_CFG_0 and the low four bits of GYRO_ACCEL2_CFG_1, which the firmware writes to the
/// LSM6DS3's FIFO_CTRL1 and FIFO_CTRL2 (Includes/ASM_common_source/LSM6DS3/hal_lsm6ds3.c,
/// LSM6DS3_configFifo).
pub(super) static ACCEL2_GYRO_FIFO_THRESHOLD: Setting =
    number("accel2_gyro_fifo_threshold", "FIFO Threshold");

// The PPG's currents and tuning, bytes 61-70 (ppgMaDefault to ppgDac4Crosstalk, ASM_definitions.h):
// milliamps, as the driver's SensorMAX86916 holds them.
pub(super) static PPG_LED_DEFAULT_CURRENT: Setting =
    number("ppg_led_default_current", "PPG Default LED Current (mA)");
pub(super) static PPG_LED_MAX_CURRENT_RED_IR: Setting = number(
    "ppg_led_max_current_red_ir",
    "PPG Max Red and IR LED Current (mA)",
);
pub(super) static PPG_LED_MAX_CURRENT_GREEN_BLUE: Setting = number(
    "ppg_led_max_current_green_blue",
    "PPG Max Green and Blue LED Current (mA)",
);
pub(super) static PPG_AGC_TARGET_PERCENT: Setting =
    number("ppg_agc_target_percent", "PPG AGC Target (% of range)");
pub(super) static PPG_LED_PILOT_CURRENT: Setting =
    number("ppg_led_pilot_current", "PPG Pilot LED Current (mA)");
pub(super) static PPG_DAC_CROSSTALK: [Setting; 4] = [
    number("ppg_dac1_crosstalk", "PPG DAC1 Crosstalk"),
    number("ppg_dac2_crosstalk", "PPG DAC2 Crosstalk"),
    number("ppg_dac3_crosstalk", "PPG DAC3 Crosstalk"),
    number("ppg_dac4_crosstalk", "PPG DAC4 Crosstalk"),
];

// The LSM6DSV and the LIS2MDL, bytes 18-20 (lsm6dsvOdrXl to lis2mdlOdr, ASM_definitions.h): the
// registers' codes.
const LSM6DSV_RATES: &[(i64, &str)] = &[
    (0, "Off"),
    (1, "1.875 Hz"),
    (2, "7.5 Hz"),
    (3, "15 Hz"),
    (4, "30 Hz"),
    (5, "60 Hz"),
    (6, "120 Hz"),
    (7, "240 Hz"),
    (8, "480 Hz"),
    (9, "960 Hz"),
    (10, "1920 Hz"),
    (11, "3840 Hz"),
    (12, "7680 Hz"),
];
pub(super) static LSM6DSV_ACCEL_RATE: Setting =
    choice("lsm6dsv_accel_rate", "Accel Rate", LSM6DSV_RATES);
pub(super) static LSM6DSV_ACCEL_RANGE: Setting = choice(
    "lsm6dsv_accel_range",
    "Accel Range",
    &[(0, "± 2g"), (1, "± 4g"), (2, "± 8g"), (3, "± 16g")],
);
pub(super) static LSM6DSV_GYRO_RATE: Setting =
    choice("lsm6dsv_gyro_rate", "Gyro Rate", LSM6DSV_RATES);
pub(super) static LSM6DSV_GYRO_RANGE: Setting = choice(
    "lsm6dsv_gyro_range",
    "Gyro Range",
    &[
        (0, "125 dps"),
        (1, "250 dps"),
        (2, "500 dps"),
        (3, "1000 dps"),
        (4, "2000 dps"),
    ],
);
/// The mag's output rate through the LSM6DSV's sensor hub.
pub(super) static MAG_RATE: Setting = choice(
    "mag_rate",
    "Mag Rate",
    &[(0, "15 Hz"), (1, "30 Hz"), (2, "60 Hz"), (3, "120 Hz")],
);

// The second-generation block, bytes 72-91 (lightGainIndex to personGender, ASM_definitions.h).
/// The VD6283's gain (App_vd6283tx.c, vd6283GainTable).
pub(super) static LIGHT_GAIN: Setting = choice(
    "light_gain",
    "Light Gain",
    &[
        (0, "1.0x"),
        (1, "1.67x"),
        (2, "2.5x"),
        (3, "5x"),
        (4, "10x"),
        (5, "25x"),
        (6, "50x"),
        (7, "66.67x"),
    ],
);
/// The VD6283's exposure time (App_vd6283tx.c, vd6283ExposureTableUs).
pub(super) static LIGHT_EXPOSURE: Setting = choice(
    "light_exposure",
    "Light Exposure",
    &[
        (0, "100 ms"),
        (1, "1.6 ms"),
        (2, "6.4 ms"),
        (3, "12.8 ms"),
        (4, "25.6 ms"),
        (5, "51.2 ms"),
        (6, "102.4 ms"),
        (7, "204.8 ms"),
    ],
);
/// LIGHT_CONFIG bit 1: the dark channel in place of the visible.
pub(super) static LIGHT_DARK_CHANNEL: Setting =
    choice("light_dark_channel", "Light Dark Channel", OFF_ON);
pub(super) static LIGHT_SAMPLE_RATE: Setting = choice(
    "light_sample_rate",
    "Light Sample Rate",
    &[
        (0, "Off"),
        (1, "0.5 Hz"),
        (2, "1 Hz"),
        (3, "2 Hz"),
        (4, "5 Hz"),
        (5, "10 Hz"),
        (6, "20 Hz"),
    ],
);
pub(super) static SKIN_TEMPERATURE_MEASUREMENT: Setting = choice(
    "skin_temperature_measurement",
    "Skin Temperature Measurement",
    &[(0, "Medical"), (1, "Extended")],
);
/// The MLX90632's refresh rate.
pub(super) static SKIN_TEMPERATURE_REFRESH_RATE: Setting = choice(
    "skin_temperature_refresh_rate",
    "Skin Temperature Refresh Rate",
    &[
        (0, "0.5 Hz"),
        (1, "1 Hz"),
        (2, "2 Hz"),
        (3, "4 Hz"),
        (4, "8 Hz"),
        (5, "16 Hz"),
        (6, "32 Hz"),
        (7, "64 Hz"),
    ],
);
/// The MAX32674's SH_OPERATION_* mode.
pub(super) static ALGO_OPERATING_MODE: Setting = choice(
    "algo_operating_mode",
    "Algorithm Operating Mode",
    &[(0, "Raw"), (1, "WHRM"), (3, "IRN"), (4, "HRV"), (5, "RR")],
);
pub(super) static ALGO_REPORT_MODE: Setting = choice(
    "algo_report_mode",
    "Algorithm Report Mode",
    &[(1, "Basic"), (2, "Extended")],
);
pub(super) static ALGO_REPORT_PERIOD: Setting =
    number("algo_report_period", "Algorithm Report Period");
pub(super) static ALGO_AFE_ENABLED: Setting =
    choice("algo_afe_enabled", "Algorithm AFE Enabled", OFF_ON);
pub(super) static ALGO_SCD_ENABLED: Setting =
    choice("algo_scd_enabled", "Algorithm SCD Enabled", OFF_ON);
pub(super) static ALGO_AUTO_PD_CURRENT: Setting =
    choice("algo_auto_pd_current", "Algorithm Auto PD Current", OFF_ON);
/// A heart rate to start the WHRM from, in beats per minute; 0 for none.
pub(super) static ALGO_INITIAL_HR_SETTING: Setting =
    number("algo_initial_hr", "Algorithm Initial HR (bpm)");
/// LED_AUTO_BRIGHTNESS_CFG bit 0, which the firmware holds off for now
/// (Includes/ASM_common_source/AppMain/main.c, taskProcessOperationalConfig).
pub(super) static LED_AUTO_BRIGHTNESS: Setting =
    choice("led_auto_brightness", "LED Auto-Brightness", OFF_ON);
pub(super) static LED_MAX_BRIGHTNESS_SETTING: Setting =
    number("led_max_brightness", "LED Max Brightness");
pub(super) static LED_LUX_THRESHOLD_SETTING: Setting =
    number("led_lux_threshold", "LED Lux Threshold");
// The algorithm's subject: 0 in any is the firmware's default (175 cm, 78 kg, 30 years).
pub(super) static PERSON_HEIGHT_CM: Setting = number("person_height_cm", "Person Height (cm)");
pub(super) static PERSON_WEIGHT_KG: Setting = number("person_weight_kg", "Person Weight (kg)");
pub(super) static PERSON_AGE_SETTING: Setting = number("person_age", "Person Age (years)");
pub(super) static PERSON_GENDER_SETTING: Setting = choice(
    "person_gender",
    "Person Gender",
    &[(0, "Male"), (1, "Female")],
);
