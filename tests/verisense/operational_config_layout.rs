//! The operational configuration's layout as the firmware lays it out (gOPERBytes,
//! Includes/ASM_common_source/ASM_definitions.h, and docs/VERISENSE_OPERATIONAL_CONFIGURATION.md,
//! the doc), written out for the tests: the bits each setting lives in, and the values a write is
//! held to.
#![allow(dead_code)]

/// A setting's field: each byte with the bits it holds there, the values a write is held to, and
/// the bits a write may change with it (the other half of a rule).
pub struct Field {
    pub bits: Vec<(usize, u8)>,
    pub min: i64,
    pub max: i64,
    pub tied: Vec<(usize, u8)>,
}

impl Field {
    /// The value its bits hold in `bytes`.
    pub fn value(&self, bytes: &[u8]) -> i64 {
        let mut value = 0i64;
        let mut width = 0;
        for &(at, mask) in &self.bits {
            let shift = mask.trailing_zeros();
            value |= (((bytes[at] & mask) >> shift) as i64) << width;
            width += mask.count_ones();
        }
        value
    }
}

fn bits(at: usize, mask: u8) -> Field {
    Field {
        bits: vec![(at, mask)],
        min: 0,
        max: (mask >> mask.trailing_zeros()) as i64,
        tied: Vec::new(),
    }
}

/// `n` whole bytes from `at`, the least significant first.
fn bytes(at: usize, n: usize) -> Field {
    Field {
        bits: (at..at + n).map(|i| (i, 0xFF)).collect(),
        min: 0,
        max: (1i64 << (8 * n)) - 1,
        tied: Vec::new(),
    }
}

fn held(mut f: Field, max: i64) -> Field {
    f.max = max;
    f
}

/// A pending-event schedule's part: the interval in hours, the wake-up time and its duration in
/// minutes, and the retry interval (the doc, §6.2). The times are minutes of a day, to 1439.
fn schedule(from: usize, part: usize) -> Field {
    match part {
        0 => bytes(from, 1),
        1 => held(bytes(from + 1, 2), 1439),
        2 => bytes(from + 3, 1),
        _ => held(bytes(from + 4, 2), 1439),
    }
}

pub fn field(key: &str) -> Field {
    match key {
        // GEN_CFG_0 to GEN_CFG_3, bytes 1-4 (the doc, §3): Bluetooth and USB are never both off.
        "bluetooth_enabled" => Field {
            tied: vec![(1, 0x08)],
            ..bits(1, 0x10)
        },
        "usb_enabled" => Field {
            tied: vec![(1, 0x10)],
            ..bits(1, 0x08)
        },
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
        // ACCEL1_CFG_0 to 3, bytes 5-8 (§4).
        "accel1_rate" => bits(5, 0xF0),
        "accel1_mode" => bits(5, 0x0C),
        "accel1_lp_mode" => bits(5, 0x03),
        "accel1_bandwidth" => bits(6, 0xC0),
        "accel1_range" => bits(6, 0x30),
        "accel1_filtered_data_type" => bits(6, 0x08),
        "accel1_low_noise" => bits(6, 0x04),
        "accel1_hp_reference_mode" => bits(7, 0x02),
        "accel1_fifo_mode" => bits(8, 0xE0),
        "accel1_fifo_threshold" => bits(8, 0x1F),
        // GYRO_ACCEL2_CFG_0 to 7, bytes 10-17 (§5a): FIFO_CTRL1 and 2's threshold, twelve bits.
        "accel2_gyro_fifo_threshold" => Field {
            bits: vec![(10, 0xFF), (11, 0x0F)],
            min: 0,
            max: 4095,
            tied: Vec::new(),
        },
        "timer_pedo_fifo_enable" => bits(11, 0x80),
        "timer_pedo_fifo_drdy" => bits(11, 0x40),
        "gyro_fifo_decimation" => bits(12, 0x38),
        "accel2_fifo_decimation" => bits(12, 0x07),
        "accel2_gyro_fifo_rate" => bits(13, 0x78),
        "accel2_gyro_fifo_mode" => bits(13, 0x07),
        "accel2_rate" => bits(14, 0xF0),
        "accel2_range" => bits(14, 0x0C),
        "accel2_bandwidth" => bits(14, 0x03),
        "gyro_rate" => bits(15, 0xF0),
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
        // LSM6DSV_CFG_0 to 2, bytes 18-20 (§5b): lsm6dsvOpModeXl in byte 18's bits 7-6 and
        // lsm6dsvOpModeG in byte 20's bit 2 (DEV-1638); byte 20's bits 7-3 unused.
        "lsm6dsv_accel_rate" => bits(18, 0x0F),
        "lsm6dsv_accel_range" => bits(18, 0x30),
        "lsm6dsv_accel_op_mode" => bits(18, 0xC0),
        "lsm6dsv_gyro_rate" => bits(19, 0x0F),
        "lsm6dsv_gyro_range" => bits(19, 0xF0),
        "lsm6dsv_gyro_op_mode" => bits(20, 0x04),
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
        // Bytes 55-71 (§6.5): the AGC target is a percentage, the crosstalks' bits 4-0 are used.
        "ppg_recording_duration_seconds" => bytes(55, 2),
        "ppg_recording_interval_minutes" => bytes(57, 2),
        "ppg_sample_average" => bits(59, 0xE0),
        "ppg_adc_resolution" => bits(60, 0x60),
        "ppg_sample_rate" => bits(60, 0x1C),
        "ppg_pulse_width" => bits(60, 0x03),
        "ppg_led_default_current" => bytes(61, 1),
        "ppg_led_max_current_red_ir" => bytes(62, 1),
        "ppg_led_max_current_green_blue" => bytes(63, 1),
        "ppg_agc_target_percent" => held(bytes(64, 1), 100),
        "ppg_led_pilot_current" => bytes(66, 1),
        "ppg_dac1_crosstalk" => held(bytes(67, 1), 31),
        "ppg_dac2_crosstalk" => held(bytes(68, 1), 31),
        "ppg_dac3_crosstalk" => held(bytes(69, 1), 31),
        "ppg_dac4_crosstalk" => held(bytes(70, 1), 31),
        "ppg_proximity_detection_mode" => bytes(71, 1),
        // Bytes 72-91 (§9, §9a): the light's indexes to their tables' ends, the algorithm's mode
        // to RR (5), and the subject's gender 0 or 1.
        "light_gain" => held(bytes(72, 1), 7),
        "light_exposure" => held(bytes(73, 1), 7),
        "light_dark_channel" => bits(74, 0x02),
        "light_sample_rate" => held(bytes(75, 1), 6),
        "skin_temperature_measurement" => bits(76, 0x01),
        "skin_temperature_refresh_rate" => bits(76, 0x0E),
        "algo_operating_mode" => held(bytes(78, 1), 5),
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
        "person_gender" => held(bytes(91, 1), 1),
        other => panic!("no firmware field for {}", other),
    }
}

/// The codes the firmware reserves in a setting's field (the doc), which the library refuses.
pub fn reserved(key: &str) -> &'static [i64] {
    match key {
        "data_compression_mode" | "accel1_mode" | "led_mode" => &[3],
        "accel1_fifo_mode" | "accel2_gyro_fifo_mode" => &[2, 5, 7],
        "ppg_sample_average" => &[6, 7],
        // 0 is what a configuration holds until it is set, and the firmware hands it to the hub as
        // it is: an option, "Off (no samples)". 3 is no report mode the firmware names.
        "algo_report_mode" => &[3],
        // The gyro has no 1.875 Hz: ODR_G's code 1 is reserved (§5b.2).
        "lsm6dsv_gyro_rate" => &[1],
        _ => &[],
    }
}
