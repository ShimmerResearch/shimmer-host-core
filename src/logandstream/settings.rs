//! Named settings in the configuration bytes (DEV-1256): each sensor's range, rate and mode, and
//! the SD logging, trial and Bluetooth settings, read and set by name on a `Configuration` as the
//! Java driver sets them (ShimmerObject.setConfigValueUsingConfigLabel and the setters behind it).
//! The ExG chips' settings are `exg`'s, reached through the same names.
//!
//! A setting exists where the device's configuration carries it: a sensor's settings where its
//! part is fitted and the Java driver offers them for this hardware and expansion board (its
//! configuration options), the SD logging, trial and Bluetooth settings on every supported
//! device, configuration byte 232's where the firmware has the event channel
//! (`Configuration::event_channel`), and byte 233's where a Shimmer3R's firmware records audio
//! (`Configuration::audio`), neither of which the Java driver has yet.

use crate::common::kinematic::RADIO_DUMP;
use crate::common::setting::Setting;
use crate::logandstream::audio::{self, AUDIO_MODE_BYTE, AUDIO_MODE_OPTIONS};
use crate::logandstream::configure::{self, corrected_sampling_rate, set_bits, Configuration};
use crate::logandstream::event_channel::{
    self, BUTTON_LOG_MODE_BYTE, BUTTON_MODE_OPTIONS, LOG_TRIGGER_OPTIONS, TRIGGER_SHIFT,
};
use crate::logandstream::exg;
use crate::logandstream::model::{
    Feature, Imu, PRESSURE_SENSOR_BMP180, PRESSURE_SENSOR_BMP280, PRESSURE_SENSOR_BMP581,
    SENSOR_LSM303_MAG, SHIMMER_3R,
};

// Configuration bytes (ConfigByteLayoutShimmer3).
/// Wide-range accel: rate in bits 7-4, range 3-2, low-power mode 1, and in bit 0 the Shimmer3's
/// high-resolution mode or the Shimmer3R's high-performance mode.
pub(crate) const SETUP_0: usize = 6;
/// The gyro's rate: the MPU9x50's divider, or the LSM6DSV's code (gyro and low-noise accel).
pub(crate) const SETUP_1: usize = 7;
/// Mag range in bits 7-5 (on a Shimmer3R, the LIS3MDL's), mag rate 4-2, gyro range 1-0.
pub(crate) const SETUP_2: usize = 8;
/// The low-noise accel's range (Shimmer3R) or the MPU9x50 accel's in bits 7-6, the pressure
/// resolution 5-4, the GSR range 3-1, the internal expansion power 0.
pub(crate) const SETUP_3: usize = 9;
const BAUD_RATE: usize = 30;
/// Shimmer3R: the ADXL371's rate in bits 7-6, the gyro range's third bit 2, the pressure
/// resolution's third bit 0.
pub(crate) const SETUP_4: usize = 130;
/// Shimmer3R: the LIS3MDL's rate in bits 5-0.
const SETUP_5: usize = 131;
const DEVICE_NAME: usize = 187;
const TRIAL_NAME: usize = 199;
const NAME_LENGTH: usize = 12;
/// Four bytes, the most significant first.
const CONFIG_TIME: usize = 211;
const TRIAL_ID: usize = 215;
const NUMBER_OF_SHIMMERS: usize = 216;
/// Button start in bit 5, the RTC error LEDs 4, Bluetooth disabled 3, the SD error LEDs 0.
const EXPERIMENT_0: usize = 217;
/// Single touch start in bit 7 (read, not set), low-power autostop 0. The TCXO, bit 4, is not a
/// setting.
const EXPERIMENT_1: usize = 218;
/// Two bytes each, the most significant first.
const ESTIMATED_LENGTH: usize = 220;
const MAXIMUM_LENGTH: usize = 222;
const MAC: usize = 224;

// The calibration blocks, 21 bytes each (ConfigByteLayoutShimmer3): the low-noise accel, the
// gyro, the mag, the wide-range accel, and a Shimmer3R's ADXL371 and LIS3MDL.
pub(crate) const CALIBRATION_ACCEL_LN: usize = 34;
pub(crate) const CALIBRATION_GYRO: usize = 55;
pub(crate) const CALIBRATION_MAG: usize = 76;
pub(crate) const CALIBRATION_WR_ACCEL: usize = 97;
pub(crate) const CALIBRATION_ALT_ACCEL: usize = 133;
pub(crate) const CALIBRATION_ALT_MAG: usize = 154;
const CALIBRATION_BLOCKS: [usize; 6] = [34, 55, 76, 97, 133, 154];

/// The trial name the Java driver gives an empty one (ShimmerDevice.DEFAULT_EXPERIMENT_NAME).
pub const DEFAULT_TRIAL_NAME: &str = "DefaultTrial";

/// The name the Java driver gives a device left unnamed (ShimmerDevice.setShimmerUserAssignedName
/// with getMacIdFromUartParsed): "Shimmer_" and the last four hex digits of its MAC address.
pub fn default_device_name(mac: &[u8; 6]) -> String {
    format!("Shimmer_{:02X}{:02X}", mac[4], mac[5])
}

/// ShimmerDevice.INVALID_TRIAL_NAME_CHAR: a name keeps letters, digits, '.' and '_'.
fn valid_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '.' || c == '_'
}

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
        rates_hz: &[],
    }
}

/// A rate: a choice whose options are rates, each in Hz by its value (`Setting::rates_hz`). The
/// labels are the Java driver's, which say the same; `tests` holds the two to each other.
const fn rate(
    key: &'static str,
    label: &'static str,
    options: &'static [(i64, &'static str)],
    rates_hz: &'static [(i64, f64)],
) -> Setting {
    Setting {
        rates_hz,
        ..choice(key, label, options)
    }
}

/// A part's single range, which the configuration does not store.
const fn fixed(
    key: &'static str,
    label: &'static str,
    options: &'static [(i64, &'static str)],
) -> Setting {
    Setting {
        key,
        label,
        options,
        text: false,
        read_only: Some("the part has one range"),
        rates_hz: &[],
    }
}

const fn text(key: &'static str, label: &'static str) -> Setting {
    Setting {
        key,
        label,
        options: &[],
        text: true,
        read_only: None,
        rates_hz: &[],
    }
}

const OFF_ON: &[(i64, &str)] = &[(0, "Off"), (1, "On")];
const ACCEL_RANGES: &[(i64, &str)] = &[(0, "± 2g"), (1, "± 4g"), (2, "± 8g"), (3, "± 16g")];

// The settings, with the Java driver's configuration labels and options (each sensor class's
// GuiLabelConfig and ConfigOptionDetailsSensor), one per part where they differ.
static ACCEL_LN_RANGE: Setting = choice("accel_ln_range", "Low Noise Accel Range", ACCEL_RANGES);
static WR_ACCEL_RANGE: Setting = choice("wr_accel_range", "Wide Range Accel Range", ACCEL_RANGES);
/// SensorLSM303AH: its range codes are not in range order.
static WR_ACCEL_RANGE_LSM303AH: Setting = choice(
    "wr_accel_range",
    "Wide Range Accel Range",
    &[(0, "± 2g"), (2, "± 4g"), (3, "± 8g"), (1, "± 16g")],
);
/// SensorLSM303DLHC: code 8 is low-power mode's alone.
static WR_ACCEL_RATE_LSM303DLHC: Setting = rate(
    "wr_accel_rate",
    "Wide Range Accel Rate",
    &[
        (0, "Power-down"),
        (1, "1.0Hz"),
        (2, "10.0Hz"),
        (3, "25.0Hz"),
        (4, "50.0Hz"),
        (5, "100.0Hz"),
        (6, "200.0Hz"),
        (7, "400.0Hz"),
        (9, "1344.0Hz"),
    ],
    &[(1, 1.0), (2, 10.0), (3, 25.0), (4, 50.0), (5, 100.0), (6, 200.0), (7, 400.0), (9, 1344.0)],
);
static WR_ACCEL_RATE_LSM303DLHC_LOW_POWER: Setting = rate(
    "wr_accel_rate",
    "Wide Range Accel Rate",
    &[
        (0, "Power-down"),
        (1, "1.0Hz"),
        (2, "10.0Hz"),
        (3, "25.0Hz"),
        (4, "50.0Hz"),
        (5, "100.0Hz"),
        (6, "200.0Hz"),
        (7, "400.0Hz"),
        (8, "1620.0Hz"),
        (9, "5376.0Hz"),
    ],
    &[(1, 1.0), (2, 10.0), (3, 25.0), (4, 50.0), (5, 100.0), (6, 200.0), (7, 400.0), (8, 1620.0), (9, 5376.0)],
);
static WR_ACCEL_RATE_LSM303AH: Setting = rate(
    "wr_accel_rate",
    "Wide Range Accel Rate",
    &[
        (0, "Power-down"),
        (1, "12.5Hz"),
        (2, "25.0Hz"),
        (3, "50.0Hz"),
        (4, "100.0Hz"),
        (5, "200.0Hz"),
        (6, "400.0Hz"),
        (7, "800.0Hz"),
        (8, "1600.0Hz"),
        (9, "3200.0Hz"),
        (10, "6400.0Hz"),
    ],
    &[(1, 12.5), (2, 25.0), (3, 50.0), (4, 100.0), (5, 200.0), (6, 400.0), (7, 800.0), (8, 1600.0), (9, 3200.0), (10, 6400.0)],
);
/// SensorLSM303AH: its low-power rates are codes 8-15.
static WR_ACCEL_RATE_LSM303AH_LOW_POWER: Setting = rate(
    "wr_accel_rate",
    "Wide Range Accel Rate",
    &[
        (0, "Power-down"),
        (8, "1.0Hz"),
        (9, "12.5Hz"),
        (10, "25.0Hz"),
        (11, "50.0Hz"),
        (12, "100.0Hz"),
        (13, "200.0Hz"),
        (14, "400.0Hz"),
        (15, "800.0Hz"),
    ],
    &[(8, 1.0), (9, 12.5), (10, 25.0), (11, 50.0), (12, 100.0), (13, 200.0), (14, 400.0), (15, 800.0)],
);
static WR_ACCEL_RATE_LIS2DW12: Setting = rate(
    "wr_accel_rate",
    "Wide Range Accel Rate",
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
    &[(1, 12.5), (2, 12.5), (3, 25.0), (4, 50.0), (5, 100.0), (6, 200.0), (7, 400.0), (8, 800.0), (9, 1600.0)],
);
static WR_ACCEL_RATE_LIS2DW12_LOW_POWER: Setting = rate(
    "wr_accel_rate",
    "Wide Range Accel Rate",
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
    &[(1, 1.6), (2, 12.5), (3, 25.0), (4, 50.0), (5, 100.0), (6, 200.0), (7, 200.0), (8, 200.0), (9, 200.0)],
);
static WR_ACCEL_LOW_POWER: Setting = choice(
    "wr_accel_low_power",
    "Wide Range Accel Low-Power Mode",
    OFF_ON,
);
static GYRO_RANGE_MPU9X50: Setting = choice(
    "gyro_range",
    "Gyro Range",
    &[
        (0, "+/- 250dps"),
        (1, "+/- 500dps"),
        (2, "+/- 1000dps"),
        (3, "+/- 2000dps"),
    ],
);
static GYRO_RANGE_LSM6DSV: Setting = choice(
    "gyro_range",
    "Gyro Range",
    &[
        (0, "+/- 125dps"),
        (1, "+/- 250dps"),
        (2, "+/- 500dps"),
        (3, "+/- 1000dps"),
        (4, "+/- 2000dps"),
        (5, "+/- 4000dps"),
    ],
);
/// SensorMPU9X50: the divider of the gyro's 8 kHz output (the low-pass filter is off on
/// LogAndStream), 0-255. The driver re-derives it from the sampling rate whenever it writes the
/// configuration, its correction for the MPU9x50's motion-processing channels, which LogAndStream
/// does not have (sensorMapCheckandCorrectHwDependencies, setDefaultMpu9150MplSensorConfig), so
/// it cannot be set apart from the sampling rate.
static IMU_RATE_MPU9X50: Setting = Setting {
    read_only: Some("the Java driver derives it from the sampling rate whenever it writes"),
    ..choice("imu_rate", "Gyro Sampling Rate", &[])
};
/// SensorLSM6DSV: the rate of the gyro and the low-noise accel. The driver's codes run to 13 but
/// its labels stop at 12, so 0-12 are offered.
static IMU_RATE_LSM6DSV: Setting = rate(
    "imu_rate",
    "Gyro Sampling Rate",
    &[
        (0, "Power-down"),
        (1, "1.875Hz"),
        (2, "7.5Hz"),
        (3, "12.0Hz"),
        (4, "30.0Hz"),
        (5, "60.0Hz"),
        (6, "120.0Hz"),
        (7, "240.0Hz"),
        (8, "480.0Hz"),
        (9, "960.0Hz"),
        (10, "1920.0Hz"),
        (11, "3840.0Hz"),
        (12, "7680.0Hz"),
    ],
    &[(1, 1.875), (2, 7.5), (3, 12.0), (4, 30.0), (5, 60.0), (6, 120.0), (7, 240.0), (8, 480.0), (9, 960.0), (10, 1920.0), (11, 3840.0), (12, 7680.0)],
);
/// SensorLSM303DLHC: there is no range 0.
static MAG_RANGE_LSM303DLHC: Setting = choice(
    "mag_range",
    "Mag Range",
    &[
        (1, "+/- 1.3Ga"),
        (2, "+/- 1.9Ga"),
        (3, "+/- 2.5Ga"),
        (4, "+/- 4.0Ga"),
        (5, "+/- 4.7Ga"),
        (6, "+/- 5.6Ga"),
        (7, "+/- 8.1Ga"),
    ],
);
/// SensorLSM303AH and SensorLIS2MDL: one range.
static MAG_RANGE_FIXED: Setting = fixed("mag_range", "Mag Range", &[(0, "+/- 49.152Ga")]);
static MAG_RATE_LSM303DLHC: Setting = rate(
    "mag_rate",
    "Mag Rate",
    &[
        (0, "0.75Hz"),
        (1, "1.5Hz"),
        (2, "3.0Hz"),
        (3, "7.5Hz"),
        (4, "15.0Hz"),
        (5, "30.0Hz"),
        (6, "75.0Hz"),
        (7, "220.0Hz"),
    ],
    &[(0, 0.75), (1, 1.5), (2, 3.0), (3, 7.5), (4, 15.0), (5, 30.0), (6, 75.0), (7, 220.0)],
);
static MAG_RATE: Setting = rate(
    "mag_rate",
    "Mag Rate",
    &[(0, "10.0Hz"), (1, "20.0Hz"), (2, "50.0Hz"), (3, "100.0Hz")],
    &[(0, 10.0), (1, 20.0), (2, 50.0), (3, 100.0)],
);
/// SensorADXL371: one range.
static ALT_ACCEL_RANGE: Setting =
    fixed("alt_accel_range", "High G Accel Range", &[(0, "+/- 200g")]);
static ALT_ACCEL_RATE: Setting = rate(
    "alt_accel_rate",
    "High G Accel Rate",
    &[(0, "320Hz"), (1, "640Hz"), (2, "1280Hz"), (3, "2560Hz")],
    &[(0, 320.0), (1, 640.0), (2, 1280.0), (3, 2560.0)],
);
static ALT_MAG_RANGE: Setting = choice(
    "alt_mag_range",
    "Alternate Mag Range",
    &[
        (0, "+/- 4Ga"),
        (1, "+/- 8Ga"),
        (2, "+/- 12Ga"),
        (3, "+/- 16Ga"),
    ],
);
/// SensorLIS3MDL: each code is a mode and a rate, so they are not in order.
static ALT_MAG_RATE: Setting = rate(
    "alt_mag_rate",
    "Alternate Mag Rate",
    &[
        (1, "1000Hz"),
        (17, "560Hz"),
        (33, "300Hz"),
        (49, "155Hz"),
        (62, "80Hz"),
        (58, "20Hz"),
        (8, "10Hz"),
    ],
    &[(1, 1000.0), (17, 560.0), (33, 300.0), (49, 155.0), (62, 80.0), (58, 20.0), (8, 10.0)],
);
static PRESSURE_RESOLUTION_BMP180: Setting = choice(
    "pressure_resolution",
    "Pressure Resolution",
    &[(0, "Low"), (1, "Standard"), (2, "High"), (3, "Very High")],
);
static PRESSURE_RESOLUTION_BMP280: Setting = choice(
    "pressure_resolution",
    "Pressure Resolution",
    &[(0, "Low"), (1, "Standard"), (2, "High"), (3, "Ultra High")],
);
static PRESSURE_RESOLUTION_BMP390: Setting = choice(
    "pressure_resolution",
    "Pressure Resolution",
    &[
        (0, "Ultra Low"),
        (1, "Low"),
        (2, "Standard"),
        (3, "High"),
        (4, "Ultra High"),
        (5, "Highest"),
    ],
);
static PRESSURE_RESOLUTION_BMP581: Setting = choice(
    "pressure_resolution",
    "Pressure Resolution",
    &[
        (0, "Lowest Power"),
        (1, "Low"),
        (2, "Standard"),
        (3, "High"),
        (4, "High Res"),
        (5, "Very High Res"),
        (6, "Ultra High Res"),
        (7, "Highest Res"),
    ],
);
static GSR_RANGE: Setting = choice(
    "gsr_range",
    "GSR Range",
    &[
        (0, "8kΩ to 63kΩ"),
        (1, "63kΩ to 220kΩ"),
        (2, "220kΩ to 680kΩ"),
        (3, "680kΩ to 4.7MΩ"),
        (4, "Auto Range"),
    ],
);
static INTERNAL_EXP_POWER: Setting = choice(
    "internal_exp_power",
    "Internal Expansion Board Power",
    OFF_ON,
);
/// Configuration.Shimmer3.ListofBluetoothBaudRates: the default first.
static BLUETOOTH_BAUD_RATE: Setting = choice(
    "bluetooth_baud_rate",
    "Bluetooth Baud Rate",
    &[
        (0, "115200"),
        (1, "1200"),
        (2, "2400"),
        (3, "4800"),
        (4, "9600"),
        (5, "19200"),
        (6, "38400"),
        (7, "57600"),
        (8, "230400"),
        (9, "460800"),
        (10, "921600"),
    ],
);
/// Logging to the SD card only (ShimmerObject.isDisableBluetooth), under the driver's label for
/// that choice.
static BLUETOOTH_DISABLED: Setting = choice(
    "bluetooth_disabled",
    "<html>SD Log Recording<br>Only</html>",
    OFF_ON,
);
static BUTTON_START: Setting = choice("button_start", "User Button", OFF_ON);
/// Single touch start, byte 218 bit 7: deprecated. No LogAndStream release is built with it
/// (`IS_SUPPORTED_SINGLE_TOUCH` is 0, log-and-stream-common `log_and_stream_definitions.h`), and
/// the firmware clears the bit on every configuration it takes
/// (`ShimConfig_checkAndCorrectConfig`), so it is read as the bytes hold it and not set. The Java
/// driver still sets it (setSingleTouch).
static SINGLE_TOUCH: Setting = Setting {
    read_only: Some(
        "deprecated: no LogAndStream firmware is built with single touch, and it clears the \
         setting on every configuration it takes",
    ),
    ..choice("single_touch", "Single Touch Start", OFF_ON)
};
static RTC_ERROR_LEDS: Setting = choice("rtc_error_leds", "RTC Error LEDs", OFF_ON);
static SD_ERROR_LEDS: Setting = choice("sd_error_leds", "SD Error LEDs", OFF_ON);
static LOW_POWER_AUTOSTOP: Setting = choice("low_power_autostop", "Low-power Autostop", OFF_ON);
static ESTIMATED_EXPERIMENT_LENGTH: Setting =
    choice("estimated_experiment_length", "Estimated Duration", &[]);
static MAXIMUM_EXPERIMENT_LENGTH: Setting =
    choice("maximum_experiment_length", "Maximum Duration", &[]);
static TRIAL_ID_SETTING: Setting = choice("trial_id", "Experiment ID", &[]);
static NUMBER_OF_SHIMMERS_SETTING: Setting =
    choice("number_of_shimmers", "Number Of Shimmers", &[]);
static CONFIGURATION_TIME: Setting = choice("configuration_time", "Config Time", &[]);
static DEVICE_NAME_SETTING: Setting = text("device_name", "Shimmer Name");
static TRIAL_NAME_SETTING: Setting = text("trial_name", "Trial Name");
// Configuration byte 232 (DEV-971), from log-and-stream-common
// docs/SHIMMER3_CONFIGURATION_INFOMEM.md §8.3: the Java driver has no such settings yet.
static BUTTON_MODE: Setting = choice("button_mode", "Button Mode", BUTTON_MODE_OPTIONS);
static LOG_TRIGGERS: Setting = choice("log_triggers", "What Else Starts Logging", LOG_TRIGGER_OPTIONS);
static TTL_INPUT: Setting = choice("ttl_input", "Record TTL Input", OFF_ON);
// Configuration byte 233 (DEV-99), from log-and-stream-common
// docs/SHIMMER3_CONFIGURATION_INFOMEM.md §8.5. Modes 2 and 3 record speech: a host asks the user
// before setting them (`audio::mode_records_speech`).
static AUDIO_MODE: Setting = choice("audio_mode", "Audio Recording", AUDIO_MODE_OPTIONS);
// Byte 233's bit 4 (DEV-1413): the sound level, channel 0x38 in the data, whatever the mode. Nominal
// dB(A): from the microphone's datasheet sensitivity, not checked against a calibrated meter.
// Firmware without the channel reads it back Off.
static SOUND_LEVEL: Setting = choice("sound_level", "Sound Level", OFF_ON);

impl Configuration {
    /// The settings this device's configuration has: those its hardware, firmware and expansion
    /// board carry. The wide-range accel's rate offers the rates of the low-power mode the bytes
    /// hold, as the driver's option does (checkConfigOptionValues).
    pub fn settings(&self) -> Vec<&'static Setting> {
        let r3 = self.device.hardware_version == SHIMMER_3R;
        let older = self.device.imu == Imu::Shimmer3;
        let low_power = self.bits(SETUP_0, 1, 0x01) == 1;
        let mut settings: Vec<&'static Setting> = Vec::new();
        if r3 {
            settings.push(&ACCEL_LN_RANGE);
        }
        settings.push(if r3 || older {
            &WR_ACCEL_RANGE
        } else {
            &WR_ACCEL_RANGE_LSM303AH
        });
        settings.push(match (r3, older, low_power) {
            (true, _, false) => &WR_ACCEL_RATE_LIS2DW12,
            (true, _, true) => &WR_ACCEL_RATE_LIS2DW12_LOW_POWER,
            (false, true, false) => &WR_ACCEL_RATE_LSM303DLHC,
            (false, true, true) => &WR_ACCEL_RATE_LSM303DLHC_LOW_POWER,
            (false, false, false) => &WR_ACCEL_RATE_LSM303AH,
            (false, false, true) => &WR_ACCEL_RATE_LSM303AH_LOW_POWER,
        });
        settings.push(&WR_ACCEL_LOW_POWER);
        if r3 {
            settings.extend([&GYRO_RANGE_LSM6DSV, &IMU_RATE_LSM6DSV]);
        } else {
            settings.extend([&GYRO_RANGE_MPU9X50, &IMU_RATE_MPU9X50]);
        }
        if older {
            settings.extend([&MAG_RANGE_LSM303DLHC, &MAG_RATE_LSM303DLHC]);
        } else {
            settings.extend([&MAG_RANGE_FIXED, &MAG_RATE]);
        }
        if self.device.has_high_g_accel() {
            settings.extend([&ALT_ACCEL_RANGE, &ALT_ACCEL_RATE]);
        }
        if self.device.has_alt_mag() {
            settings.extend([&ALT_MAG_RANGE, &ALT_MAG_RATE]);
        }
        settings.push(match self.device.pressure_sensor() {
            Some(PRESSURE_SENSOR_BMP180) => &PRESSURE_RESOLUTION_BMP180,
            Some(PRESSURE_SENSOR_BMP280) => &PRESSURE_RESOLUTION_BMP280,
            Some(PRESSURE_SENSOR_BMP581) => &PRESSURE_RESOLUTION_BMP581,
            _ => &PRESSURE_RESOLUTION_BMP390,
        });
        if self.sensors().contains(&"gsr") {
            settings.push(&GSR_RANGE);
        }
        settings.push(&INTERNAL_EXP_POWER);
        // A release without configuration memory has a command only for the settings above and
        // the ExG chips' (`setting_commands`).
        if self.device.has(Feature::ConfigurationMemory) {
            settings.extend([
                &BLUETOOTH_BAUD_RATE,
                &BLUETOOTH_DISABLED,
                &BUTTON_START,
                &SINGLE_TOUCH,
            ]);
            // The TCXO, byte 218 bit 4, is not offered, though the Java driver has it (setTCXO):
            // no LogAndStream build supports one, and the firmware clears the bit on every
            // configuration it takes (`Configuration::apply_tcxo_rule`).
            // Each from the Shimmer3 release whose configuration first has it.
            for (setting, feature) in [
                (&RTC_ERROR_LEDS, Feature::RtcErrorLeds),
                (&SD_ERROR_LEDS, Feature::SdErrorLeds),
                (&LOW_POWER_AUTOSTOP, Feature::LowPowerAutostop),
            ] {
                if self.device.has(feature) {
                    settings.push(setting);
                }
            }
            settings.extend([
                &ESTIMATED_EXPERIMENT_LENGTH,
                &MAXIMUM_EXPERIMENT_LENGTH,
                &TRIAL_ID_SETTING,
                &NUMBER_OF_SHIMMERS_SETTING,
                &CONFIGURATION_TIME,
                &DEVICE_NAME_SETTING,
                &TRIAL_NAME_SETTING,
            ]);
        }
        if self.event_channel {
            // The log triggers are not offered while the button mode is "As before", as the
            // firmware does not read them then (`setting_gate` says why). They can still be set,
            // so that a host may set them and the mode in either order (`setting`).
            settings.push(&BUTTON_MODE);
            if !self.button_mode_as_before() {
                settings.push(&LOG_TRIGGERS);
            }
            settings.push(&TTL_INPUT);
        }
        if self.audio {
            settings.extend([&AUDIO_MODE, &SOUND_LEVEL]);
        }
        settings.extend(exg::settings(self));
        settings
    }

    /// The setting `key` names, where this configuration has it: one `settings` offers, or the log
    /// triggers while they are held for "As before" (`setting_gate`), which are still set and read.
    pub(crate) fn setting(&self, key: &str) -> Option<&'static Setting> {
        self.settings()
            .into_iter()
            .find(|s| s.key == key)
            .or_else(|| (self.event_channel && key == LOG_TRIGGERS.key).then_some(&LOG_TRIGGERS))
    }

    /// A number setting's value as the bytes hold it: an option's code, or the number itself.
    /// None if this configuration has no such setting, or it is text.
    pub fn get(&self, key: &str) -> Option<i64> {
        if let Some(value) = exg::get(self, key) {
            return Some(value);
        }
        let setting = self.setting(key)?;
        if setting.text {
            return None;
        }
        let r3 = self.device.hardware_version == SHIMMER_3R;
        let byte = |at: usize| self.bytes[at] as i64;
        let field = |at: usize, shift: u32, mask: u8| self.bits(at, shift, mask) as i64;
        Some(match key {
            "accel_ln_range" => field(SETUP_3, 6, 0x03),
            "wr_accel_range" => field(SETUP_0, 2, 0x03),
            "wr_accel_rate" => field(SETUP_0, 4, 0x0F),
            "wr_accel_low_power" => field(SETUP_0, 1, 0x01),
            "gyro_range" if r3 => field(SETUP_4, 2, 0x01) << 2 | field(SETUP_2, 0, 0x03),
            "gyro_range" => field(SETUP_2, 0, 0x03),
            "imu_rate" => byte(SETUP_1),
            "single_touch" => field(EXPERIMENT_1, 7, 0x01),
            // A part's single range, which the bytes do not hold.
            _ if setting.read_only.is_some() => setting.options[0].0,
            "mag_range" | "alt_mag_range" => field(SETUP_2, 5, 0x07),
            "mag_rate" => field(SETUP_2, 2, 0x07),
            "alt_accel_rate" => field(SETUP_4, 6, 0x03),
            "alt_mag_rate" => field(SETUP_5, 0, 0x3F),
            "pressure_resolution" if r3 => field(SETUP_4, 0, 0x01) << 2 | field(SETUP_3, 4, 0x03),
            "pressure_resolution" => field(SETUP_3, 4, 0x03),
            "gsr_range" => field(SETUP_3, 1, 0x07),
            "internal_exp_power" => field(SETUP_3, 0, 0x01),
            "bluetooth_baud_rate" => byte(BAUD_RATE),
            "bluetooth_disabled" => field(EXPERIMENT_0, 3, 0x01),
            "button_start" => field(EXPERIMENT_0, 5, 0x01),
            "rtc_error_leds" => field(EXPERIMENT_0, 4, 0x01),
            "sd_error_leds" => field(EXPERIMENT_0, 0, 0x01),
            "low_power_autostop" => field(EXPERIMENT_1, 0, 0x01),
            "estimated_experiment_length" => self.u16_be(ESTIMATED_LENGTH),
            "maximum_experiment_length" => self.u16_be(MAXIMUM_LENGTH),
            "trial_id" => byte(TRIAL_ID),
            "number_of_shimmers" => byte(NUMBER_OF_SHIMMERS),
            "configuration_time" => {
                let t = &self.bytes[CONFIG_TIME..CONFIG_TIME + 4];
                u32::from_be_bytes([t[0], t[1], t[2], t[3]]) as i64
            }
            // Byte 232's fields as stored, but a byte with bit 7 set reads as 0, as the firmware
            // acts on it: erased memory, and firmware before the byte, leave 0xFF.
            "button_mode" => self.button_log_mode_field(0, event_channel::BUTTON_MASK),
            "log_triggers" => self.button_log_mode_field(TRIGGER_SHIFT, 0x03),
            "ttl_input" => self.button_log_mode_field(5, 0x01),
            // Byte 233's mode as stored, but 0 where bit 7 or a reserved gain preset is set, with
            // either of which the firmware takes the whole byte for 0.
            "audio_mode" => {
                if self.bytes[AUDIO_MODE_BYTE] & audio::ZERO_WHEN_ANY_SET != 0 {
                    0
                } else {
                    self.bits(AUDIO_MODE_BYTE, 0, audio::MODE_MASK) as i64
                }
            }
            // Byte 233's bit 4, read as the mode is: 0 where the firmware takes the byte for 0.
            "sound_level" => {
                if self.bytes[AUDIO_MODE_BYTE] & audio::ZERO_WHEN_ANY_SET != 0 {
                    0
                } else {
                    self.bits(AUDIO_MODE_BYTE, 4, 0x01) as i64
                }
            }
            _ => return None,
        })
    }

    /// Sets a number setting as the Java driver sets it, side effects included. Refused, with
    /// why, for a setting this configuration does not have, one that is read-only or text, or a
    /// value it does not take. Where the driver corrects a value (a rate the low-power mode does
    /// not have, a number past its field), the corrected value is set.
    pub fn set(&mut self, key: &str, value: i64) -> Result<(), String> {
        if let Some(result) = exg::set(self, key, value) {
            return result;
        }
        let setting = self
            .setting(key)
            .ok_or_else(|| format!("no setting {}", key))?;
        if let Some(why) = setting.read_only {
            return Err(format!("{} cannot be set: {}", key, why));
        }
        if setting.text {
            return Err(format!("{} is text; set it with set_text", key));
        }
        match key {
            // A number, as each setter takes it.
            "estimated_experiment_length" => {
                // ShimmerObject.setExperimentDurationEstimatedInSecs: at least 1.
                self.set_u16_be(ESTIMATED_LENGTH, value.clamp(1, 65535) as u16);
            }
            "maximum_experiment_length" => {
                // setExperimentDurationMaximumInSecs: 0, no limit, stays; below it is 1.
                let v = if value < 0 { 1 } else { value.min(65535) };
                self.set_u16_be(MAXIMUM_LENGTH, v as u16);
            }
            "trial_id" => {
                // setExperimentId: 0 stays; below it is 1.
                let v = if value < 0 { 1 } else { value.min(255) };
                self.bytes[TRIAL_ID] = v as u8;
            }
            "number_of_shimmers" => {
                // setExperimentNumberOfShimmers: at least 1.
                self.bytes[NUMBER_OF_SHIMMERS] = value.clamp(1, 255) as u8;
            }
            "configuration_time" => {
                // ShimmerDevice.setConfigTime: seconds, in four bytes.
                let t = in_range(key, value, 0, u32::MAX as i64)? as u32;
                self.bytes[CONFIG_TIME..CONFIG_TIME + 4].copy_from_slice(&t.to_be_bytes());
            }
            // A choice: one of its options.
            _ => {
                let v = self.option(setting, value)?;
                self.set_choice(key, v);
            }
        }
        Ok(())
    }

    /// A text setting's value, read as the driver reads it: printable ASCII up to the first byte
    /// that is not (ShimmerObject.configBytesParse). None if this configuration has no such
    /// setting.
    pub fn get_text(&self, key: &str) -> Option<String> {
        self.setting(key)?;
        let at = match key {
            "device_name" => DEVICE_NAME,
            "trial_name" => TRIAL_NAME,
            _ => return None,
        };
        Some(
            self.bytes[at..at + NAME_LENGTH]
                .iter()
                .take_while(|&&b| (32..127).contains(&b))
                .map(|&b| b as char)
                .collect(),
        )
    }

    /// What a text setting becomes when it is set empty (`set_text`), for a host to show as the
    /// field's placeholder: the device name `default_device_name` of the MAC address the bytes hold
    /// ("Shimmer_" and its last four hex digits), the trial name `DEFAULT_TRIAL_NAME`. None if this
    /// configuration has no such setting.
    pub fn default_text(&self, key: &str) -> Option<String> {
        self.setting(key)?;
        match key {
            "device_name" => {
                let m = &self.bytes[MAC..MAC + 6];
                Some(default_device_name(&[m[0], m[1], m[2], m[3], m[4], m[5]]))
            }
            "trial_name" => Some(DEFAULT_TRIAL_NAME.to_string()),
            _ => None,
        }
    }

    /// Sets a text setting as the Java driver does: the characters a name may not have removed,
    /// then cut to the field, which is padded with 0xFF. A device name may not start with a digit
    /// (an 'S' goes before it), and an empty one becomes `default_device_name` of the MAC address
    /// the bytes hold (ShimmerDevice.setShimmerUserAssignedName). A trial name of more than 12
    /// characters is cut to 11, as the driver cuts it, and an empty one becomes
    /// `DEFAULT_TRIAL_NAME` (setTrialNameAndCheck). A device name with no character a name may
    /// have is refused: the driver fails on it.
    pub fn set_text(&mut self, key: &str, value: &str) -> Result<(), String> {
        if self.setting(key).is_none() {
            return Err(format!("no setting {}", key));
        }
        let kept: String = value.chars().filter(|&c| valid_name_char(c)).collect();
        let (at, name) = match key {
            "device_name" if value.is_empty() => {
                (DEVICE_NAME, self.default_text(key).unwrap_or_default())
            }
            "device_name" => match kept.chars().next() {
                None => return Err(format!("device name {:?} has no valid character", value)),
                Some(c) if c.is_ascii_digit() => (DEVICE_NAME, format!("S{}", kept)),
                Some(_) => (DEVICE_NAME, kept),
            },
            "trial_name" if kept.is_empty() => (TRIAL_NAME, DEFAULT_TRIAL_NAME.to_string()),
            "trial_name" if kept.len() > NAME_LENGTH => {
                (TRIAL_NAME, kept[..NAME_LENGTH - 1].into())
            }
            "trial_name" => (TRIAL_NAME, kept),
            _ => {
                return Err(match self.setting(key) {
                    Some(_) => format!("{} is a number; set it with set", key),
                    None => format!("no setting {}", key),
                })
            }
        };
        let name = name.as_bytes();
        for (i, byte) in self.bytes[at..at + NAME_LENGTH].iter_mut().enumerate() {
            *byte = name.get(i).copied().unwrap_or(0xFF);
        }
        Ok(())
    }

    /// `value` if it is one of the setting's options. The wide-range accel's rate takes the part's
    /// rates in either low-power mode, corrected as the sensor class corrects them
    /// (SensorLSM303DLHC.setLSM303DigitalAccelRate, SensorLIS2DW12.setLIS2DW12DigitalAccelRate):
    /// on the LSM303DLHC code 8 becomes code 9 in low-power mode (and stays 8 out of it, though
    /// normal mode has no code 8); on the LIS2DW12 one the current mode does not have becomes the
    /// mode's fastest, as the part runs it. On the LSM303AH a code only the other mode has puts the
    /// part in that mode (`lsm303ah_mode_for_rate`), where SensorLSM303AH.setLSM303DigitalAccelRate
    /// makes it the current mode's fastest, a rate the user did not ask for. A host sets the mode
    /// before the rate all the same: the mode set last re-derives the rate from the sampling rate
    /// (`set_wr_accel_low_power`), as the driver does for every part.
    fn option(&self, setting: &Setting, value: i64) -> Result<u8, String> {
        let modes: Vec<&Setting> = match (setting.key, self.device.imu) {
            ("wr_accel_rate", Imu::Shimmer3R) => {
                vec![&WR_ACCEL_RATE_LIS2DW12, &WR_ACCEL_RATE_LIS2DW12_LOW_POWER]
            }
            ("wr_accel_rate", Imu::Shimmer3) => vec![
                &WR_ACCEL_RATE_LSM303DLHC,
                &WR_ACCEL_RATE_LSM303DLHC_LOW_POWER,
            ],
            ("wr_accel_rate", _) => {
                vec![&WR_ACCEL_RATE_LSM303AH, &WR_ACCEL_RATE_LSM303AH_LOW_POWER]
            }
            _ => vec![setting],
        };
        let takes = |s: &Setting| s.options.iter().any(|&(v, _)| v == value);
        if !modes.iter().any(|s| takes(s)) {
            return Err(format!("{} does not take {}", setting.key, value));
        }
        let low_power = self.bits(SETUP_0, 1, 0x01) == 1;
        Ok(match self.device.imu {
            Imu::Shimmer3 if setting.key == "wr_accel_rate" && low_power && value == 8 => 9,
            Imu::Shimmer3 => value as u8,
            _ if takes(setting) => value as u8,
            Imu::Shimmer3R => setting.options[setting.options.len() - 1].0 as u8,
            // The LSM303AH: the code as asked, and its mode with it (`lsm303ah_mode_for_rate`).
            _ => value as u8,
        })
    }

    fn set_choice(&mut self, key: &str, v: u8) {
        match key {
            "accel_ln_range" => self.set_accel_ln_range(v),
            "wr_accel_range" => self.set_wr_accel_range(v),
            "wr_accel_rate" => {
                if self.device.imu == Imu::Shimmer3NewImu {
                    if let Some(low_power) = lsm303ah_mode_for_rate(v) {
                        self.set_field(SETUP_0, 1, 0x01, low_power as u8);
                        self.set_field(SETUP_0, 0, 0x01, !low_power as u8);
                    }
                }
                self.set_field(SETUP_0, 4, 0x0F, v)
            }
            "wr_accel_low_power" => {
                // The accel on or off as the driver read the bytes.
                let on = self.bytes[4] & 0x10 != 0;
                self.set_wr_accel_low_power(v == 1, on);
            }
            "gyro_range" => self.set_gyro_range(v),
            "imu_rate" => self.bytes[SETUP_1] = v,
            // The LSM303DLHC's: its calibration block always holds range 1's (the driver selects
            // the wide-range accel's calibration when it sets it, SensorLSM303DLHC
            // .setLSM303MagRange), so its block does not change.
            "mag_range" => self.set_mag_range(v),
            "alt_mag_range" => self.set_alt_mag_range(v),
            "mag_rate" => self.set_field(SETUP_2, 2, 0x07, v),
            "alt_accel_rate" => self.set_field(SETUP_4, 6, 0x03, v),
            "alt_mag_rate" => self.set_field(SETUP_5, 0, 0x3F, v),
            "pressure_resolution" => self.set_pressure_resolution(v),
            "gsr_range" => self.set_field(SETUP_3, 1, 0x07, v),
            "internal_exp_power" => {
                let power = self.expansion_power(v);
                self.set_field(SETUP_3, 0, 0x01, power);
            }
            "bluetooth_baud_rate" => self.bytes[BAUD_RATE] = v,
            "bluetooth_disabled" => self.set_field(EXPERIMENT_0, 3, 0x01, v),
            "button_start" => self.set_field(EXPERIMENT_0, 5, 0x01, v),
            "rtc_error_leds" => self.set_field(EXPERIMENT_0, 4, 0x01, v),
            "sd_error_leds" => self.set_field(EXPERIMENT_0, 0, 0x01, v),
            "low_power_autostop" => self.set_field(EXPERIMENT_1, 0, 0x01, v),
            "button_mode" => {
                // Out of "As before" (0, or a byte the firmware reads as 0), undock starts logging
                // only through the log triggers (ShimBtnLogMode_doesUndockStartLogging), which
                // the firmware clears while the mode is "As before" (ShimBtnLogMode_correct). In
                // it, undock started logging when Start Logging On Button Press was off. So the
                // change that leaves "As before" carries that on in the triggers: "Host command
                // or undock" where undock started logging, "Host command only" where it did not.
                // The Java driver leaves them at 0, so a device it sets out of "As before" no
                // longer starts logging at undock.
                //
                // Not carried, so that the triggers stand as they are:
                // - where the host has set them itself (`log_triggers_set`);
                // - on a device read out of "As before" (`read_as_before`): set to "As before" and
                //   back before a write, it keeps the triggers it holds;
                // - where the byte holds triggers in "As before". A device in it reads with them
                //   cleared, so these are a device's from another mode or a host's, in bytes the
                //   configuration was made from again;
                // - on a later change of mode, whatever Start Logging On Button Press has become
                //   since.
                // Back in "As before", the triggers this carried are cleared, as the firmware
                // clears them, and the next change out of it carries what undock does there then.
                let leaving = self.button_mode_as_before();
                let undock_started = self.bits(EXPERIMENT_0, 5, 0x01) == 0;
                let held = matches!(
                    self.button_log_mode_field(TRIGGER_SHIFT, 0x03) as u8,
                    event_channel::LOG_TRIGGERS_HOST_UNDOCK | event_channel::LOG_TRIGGERS_NONE
                );
                self.set_button_log_mode_field(0, event_channel::BUTTON_MASK, v);
                if v == 0 && self.triggers_carried {
                    self.set_button_log_mode_field(TRIGGER_SHIFT, 0x03, 0);
                    self.triggers_carried = false;
                } else if v != 0
                    && leaving
                    && self.read_as_before
                    && !self.log_triggers_set
                    && !held
                {
                    let triggers = if undock_started { 1 } else { 0 };
                    self.set_button_log_mode_field(TRIGGER_SHIFT, 0x03, triggers);
                    self.triggers_carried = true;
                }
            }
            "log_triggers" => {
                self.log_triggers_set = true;
                self.triggers_carried = false;
                self.set_button_log_mode_field(TRIGGER_SHIFT, 0x03, v)
            }
            "ttl_input" => self.set_button_log_mode_field(5, 0x01, v),
            "audio_mode" => {
                // From 0 where the firmware would take the byte for 0, so that setting the mode of
                // a 0xFF byte does not leave it off. Not corrected: `apply_audio_mode_rules` makes
                // the firmware's check before a write.
                if self.bytes[AUDIO_MODE_BYTE] & audio::ZERO_WHEN_ANY_SET != 0 {
                    self.bytes[AUDIO_MODE_BYTE] = 0;
                }
                self.set_field(AUDIO_MODE_BYTE, 0, audio::MODE_MASK, v)
            }
            "sound_level" => {
                // From 0, as the mode is set.
                if self.bytes[AUDIO_MODE_BYTE] & audio::ZERO_WHEN_ANY_SET != 0 {
                    self.bytes[AUDIO_MODE_BYTE] = 0;
                }
                self.set_field(AUDIO_MODE_BYTE, 4, 0x01, v)
            }
            _ => unreachable!("set_choice({})", key),
        }
    }

    /// The gyro's range: on a Shimmer3R one of the LSM6DSV's six, its third bit in config setup
    /// byte 4 (SensorLSM6DSV.configBytesGenerate).
    pub(crate) fn set_gyro_range(&mut self, range: u8) {
        self.set_field(SETUP_2, 0, 0x03, range & 0x03);
        if self.device.hardware_version == SHIMMER_3R {
            self.set_field(SETUP_4, 2, 0x01, range >> 2);
        }
        self.rewrite_calibration_block(CALIBRATION_GYRO);
    }

    /// The low-noise accel's range (a Shimmer3R's LSM6DSV).
    pub(crate) fn set_accel_ln_range(&mut self, range: u8) {
        self.set_field(SETUP_3, 6, 0x03, range);
        self.rewrite_calibration_block(CALIBRATION_ACCEL_LN);
    }

    pub(crate) fn set_wr_accel_range(&mut self, range: u8) {
        self.set_field(SETUP_0, 2, 0x03, range);
        self.rewrite_calibration_block(CALIBRATION_WR_ACCEL);
    }

    /// The mag's range: a Shimmer3's LSM303DLHC's, as the LSM303AH and the Shimmer3R's LIS2MDL
    /// have one. On a Shimmer3 the mag's block takes the device's calibration for the new range,
    /// as the other range changes do (`rewrite_calibration_block`). Here the library departs from
    /// the driver, which leaves the block as it was: SensorLSM303DLHC.setLSM303MagRange updates
    /// the wide-range accel's calibration in use, not the mag's. The firmware stores the block in
    /// its calibration dump under the range written with it (ShimCalib_configBytesWriteToCalibDump),
    /// so a block left as it was would give the new range the old range's calibration.
    ///
    /// The device's calibration for a range is its calibration dump's record; else, for the range
    /// the bytes were read with, the block they hold; else the range's default. The block cannot
    /// come through `rewrite_calibration_block`: the model files it under range 1, the range the
    /// driver decodes with whatever range is set (`DeviceModel::calibration_blocks`).
    pub(crate) fn set_mag_range(&mut self, range: u8) {
        self.set_field(SETUP_2, 5, 0x07, range);
        if self.device.imu != Imu::Shimmer3 {
            return;
        }
        let own = self
            .calibrations
            .iter()
            .find(|(key, _)| *key == (SENSOR_LSM303_MAG, range))
            .map(|(_, c)| c)
            .filter(|c| c.source == RADIO_DUMP);
        // A block all 0xFF or all 0 holds no calibration, as a record is read
        // (`KinematicCalibration::parse`).
        let blank = |b: &[u8; 21]| b.iter().all(|&x| x == 0xFF) || b.iter().all(|&x| x == 0);
        let record = match (own, self.mag_as_read) {
            (Some(c), _) => c.record(),
            (None, Some((read, block))) if read == range && !blank(&block) => block,
            _ => match self.device.calibration(SENSOR_LSM303_MAG, range) {
                Some(default) => default.record(),
                None => return,
            },
        };
        self.bytes[CALIBRATION_MAG..CALIBRATION_MAG + 21].copy_from_slice(&record);
    }

    /// The second mag's range (a Shimmer3R's LIS3MDL), in the field the LSM303's mag range has
    /// on a Shimmer3.
    pub(crate) fn set_alt_mag_range(&mut self, range: u8) {
        self.set_field(SETUP_2, 5, 0x07, range);
        self.rewrite_calibration_block(CALIBRATION_ALT_MAG);
    }

    /// A range change rewrites the sensor's 21-byte calibration block (`block`, its first byte)
    /// with the device's calibration for the range now in use, as configBytesGenerate writes each
    /// sensor's calibration in use (the range setters select it, updateCurrent*CalibInUse). The
    /// firmware copies the blocks into its calibration dump when bytes 0-127 are written, so a
    /// block left as it was would give the new range the old range's calibration.
    pub(crate) fn rewrite_calibration_block(&mut self, block: usize) {
        debug_assert!(CALIBRATION_BLOCKS.contains(&block));
        // The ranges in use as the edited bytes hold them; the calibrations the blocks parse to
        // are not the device's for those ranges, so they come from `calibrations`.
        let d = &self.device;
        let mut model = configure::device(
            d.hardware_version,
            d.firmware_identifier,
            d.firmware_version,
            d.expansion_board,
        );
        model.apply_config_bytes(&self.bytes);
        let Some(&(at, sensor_id, range)) = model
            .calibration_blocks()
            .iter()
            .find(|&&(at, _, _)| at == block)
        else {
            return;
        };
        if let Some((_, c)) = self
            .calibrations
            .iter()
            .find(|(k, _)| *k == (sensor_id, range))
        {
            self.bytes[at..at + 21].copy_from_slice(&c.record());
        }
    }

    /// The pressure sensor's resolution: on a Shimmer3R's BMP390 or BMP581 its third bit is in
    /// config setup byte 4 (SensorBMP390 and SensorBMP581.configBytesGenerate).
    pub(crate) fn set_pressure_resolution(&mut self, resolution: u8) {
        self.set_field(SETUP_3, 4, 0x03, resolution & 0x03);
        if self.device.hardware_version == SHIMMER_3R {
            self.set_field(SETUP_4, 0, 0x01, resolution >> 2);
        }
    }

    /// The wide-range accel's low-power mode, as setLowPowerAccelWR sets it (SensorLSM303 and
    /// SensorLIS2DW12): the high-resolution mode the opposite, and the rate re-derived from the
    /// sampling rate for the mode, or power-down while the accel (`on`) is off.
    pub(crate) fn set_wr_accel_low_power(&mut self, low_power: bool, on: bool) {
        self.set_field(SETUP_0, 1, 0x01, low_power as u8);
        self.set_field(SETUP_0, 0, 0x01, !low_power as u8);
        let rate = wr_accel_rate(self.device.imu, on, self.java_sampling_rate(), low_power);
        self.set_field(SETUP_0, 4, 0x0F, rate);
    }

    /// The sampling rate as the Java driver holds it once it has read the bytes: on the 32.768 kHz
    /// clock, corrected (setShimmerAndSensorsSamplingRate). The sensors' rates derive from it.
    pub(crate) fn java_sampling_rate(&self) -> f64 {
        corrected_sampling_rate(self.sampling_rate())
    }

    pub(crate) fn bits(&self, index: usize, shift: u32, mask: u8) -> u8 {
        (self.bytes[index] >> shift) & mask
    }

    pub(crate) fn set_field(&mut self, index: usize, shift: u32, mask: u8, value: u8) {
        set_bits(&mut self.bytes, index, mask, shift, value);
    }

    /// A field of byte 232, or 0 where bit 7 is set and the firmware takes the byte for 0.
    fn button_log_mode_field(&self, shift: u32, mask: u8) -> i64 {
        if self.bytes[BUTTON_LOG_MODE_BYTE] & event_channel::INVALID != 0 {
            return 0;
        }
        self.bits(BUTTON_LOG_MODE_BYTE, shift, mask) as i64
    }

    /// Sets a field of byte 232, starting from 0 where bit 7 is set, so that setting one field of
    /// a 0xFF byte does not leave the others reading 7. The byte is not corrected:
    /// `apply_button_log_mode_rules` makes the firmware's checks before a write.
    fn set_button_log_mode_field(&mut self, shift: u32, mask: u8, value: u8) {
        if self.bytes[BUTTON_LOG_MODE_BYTE] & event_channel::INVALID != 0 {
            self.bytes[BUTTON_LOG_MODE_BYTE] = 0;
        }
        self.set_field(BUTTON_LOG_MODE_BYTE, shift, mask, value);
    }

    fn u16_be(&self, at: usize) -> i64 {
        u16::from_be_bytes([self.bytes[at], self.bytes[at + 1]]) as i64
    }

    fn set_u16_be(&mut self, at: usize, value: u16) {
        self.bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }
}

fn in_range(key: &str, value: i64, min: i64, max: i64) -> Result<i64, String> {
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{} takes {}-{}, not {}", key, min, max, value))
    }
}

/// The first code whose limit `pass`es, from a ladder of (limit, code); else `top`.
fn ladder(steps: &[(f64, u8)], top: u8, pass: impl Fn(f64) -> bool) -> u8 {
    steps
        .iter()
        .find(|&&(limit, _)| pass(limit))
        .map_or(top, |&(_, code)| code)
}

/// The power mode an LSM303AH rate code runs in, where only one mode has it: Some(true) for the
/// low-power codes 11-15, Some(false) for the high-resolution codes 1-7. The firmware's
/// LSM303AHTR_accelInit writes those to the part's ODR bits whatever the low-power bit holds,
/// so the code alone picks the mode. None for 0 (power-down) and 8-10, which both modes have:
/// 1600, 3200 and 6400 Hz out of low-power mode, a low-power rate in it.
pub(crate) fn lsm303ah_mode_for_rate(code: u8) -> Option<bool> {
    let in_mode = |s: &Setting| s.options.iter().any(|&(v, _)| v == code as i64);
    match (
        in_mode(&WR_ACCEL_RATE_LSM303AH),
        in_mode(&WR_ACCEL_RATE_LSM303AH_LOW_POWER),
    ) {
        (true, false) => Some(false),
        (false, true) => Some(true),
        _ => None,
    }
}

/// The LIS2DW12's code for the sampling rate in a low-power mode: the slowest that keeps up, as
/// the firmware corrects a rate that does not (log-and-stream-common ShimConfig_lis2dw12OdrForFreq,
/// from LogAndStream v1.01.014). Code 1 (1.6 Hz in these modes) up to 1.6 Hz, where the firmware
/// leaves it; then 12.5 Hz (code 2) to 200 Hz (code 6), the most any low-power mode delivers.
pub(crate) fn lis2dw12_low_power_rate(rate: f64) -> u8 {
    ladder(
        &[(1.6, 1), (12.5, 2), (25.0, 3), (50.0, 4), (100.0, 5)],
        6,
        |limit| rate <= limit,
    )
}

/// The wide-range accel's rate for the sampling rate, as each part's getAccelRateFromFreq derives
/// it, the LIS2DW12's in a low-power mode as the firmware does (`lis2dw12_low_power_rate`):
/// power-down while the accel is off.
pub(crate) fn wr_accel_rate(imu: Imu, on: bool, rate: f64, low_power: bool) -> u8 {
    let at_most = |limit: f64| rate <= limit;
    let below = |limit: f64| rate < limit;
    match (on, imu, low_power) {
        (false, _, _) => 0,
        // In a low-power mode the slowest rate that keeps up with the sampling rate, at most the
        // 200 Hz no low-power mode passes: the firmware's ladder (log-and-stream-common
        // ShimConfig_lis2dw12OdrForFreq), not SensorLIS2DW12's code 1, which is 1.6 Hz in a
        // low-power mode whatever the sampling rate.
        (_, Imu::Shimmer3R, true) => lis2dw12_low_power_rate(rate),
        (_, Imu::Shimmer3R, false) => ladder(
            &[
                (12.5, 1),
                (25.0, 3),
                (50.0, 4),
                (100.0, 5),
                (200.0, 6),
                (400.0, 7),
                (800.0, 8),
            ],
            9,
            at_most,
        ),
        // SensorLSM303DLHC: at most 10 Hz in low-power mode, Shimmer's choice.
        (_, Imu::Shimmer3, _) if rate <= 1.0 => 1,
        (_, Imu::Shimmer3, true) => 2,
        (_, Imu::Shimmer3, false) => ladder(
            &[
                (10.0, 2),
                (25.0, 3),
                (50.0, 4),
                (100.0, 5),
                (200.0, 6),
                (400.0, 7),
            ],
            9,
            at_most,
        ),
        // SensorLSM303AH: its low-power rates are codes 8-15.
        (_, _, true) => ladder(
            &[
                (1.0, 8),
                (12.5, 9),
                (25.0, 10),
                (50.0, 11),
                (100.0, 12),
                (200.0, 13),
                (400.0, 14),
            ],
            15,
            below,
        ),
        (_, _, false) => ladder(
            &[
                (12.5, 1),
                (25.0, 2),
                (50.0, 3),
                (100.0, 4),
                (200.0, 5),
                (400.0, 6),
                (800.0, 7),
                (1600.0, 8),
                (3200.0, 9),
            ],
            10,
            below,
        ),
    }
}

#[cfg(test)]
mod rate_tests {
    use super::*;

    /// Every rate, as its Java label words it ("12.5Hz", or the same in markup), equals its value
    /// in `rates_hz`; an option with no rate in its label ("Power-down") has none.
    #[test]
    fn each_rate_s_hz_is_its_label_s() {
        for s in [
            &WR_ACCEL_RATE_LSM303DLHC,
            &WR_ACCEL_RATE_LSM303DLHC_LOW_POWER,
            &WR_ACCEL_RATE_LSM303AH,
            &WR_ACCEL_RATE_LSM303AH_LOW_POWER,
            &WR_ACCEL_RATE_LIS2DW12,
            &WR_ACCEL_RATE_LIS2DW12_LOW_POWER,
            &IMU_RATE_LSM6DSV,
            &MAG_RATE_LSM303DLHC,
            &MAG_RATE,
            &ALT_ACCEL_RATE,
            &ALT_MAG_RATE,
        ] {
            assert!(!s.rates_hz.is_empty(), "{}", s.key);
            for (value, label) in s.options {
                let table = s.rates_hz.iter().find(|(v, _)| v == value).map(|(_, hz)| *hz);
                assert_eq!(table, hz_of_label(label), "{} option {} ({})", s.key, value, label);
            }
            for (value, _) in s.rates_hz {
                assert!(s.options.iter().any(|(v, _)| v == value), "{} {}", s.key, value);
            }
        }
    }

    #[test]
    fn no_other_setting_has_rates() {
        for s in [&BLUETOOTH_BAUD_RATE, &IMU_RATE_MPU9X50, &ACCEL_LN_RANGE, &MAG_RANGE_FIXED] {
            assert!(s.rates_hz.is_empty(), "{}", s.key);
        }
    }

    /// The hertz in a setting option's label ("102.4 Hz", or the same in markup), if it has one.
    fn hz_of_label(label: &str) -> Option<f64> {
        let mut plain = String::new();
        let mut in_tag = false;
        for c in label.chars() {
            match c {
                '<' => in_tag = true,
                '>' if in_tag => in_tag = false,
                _ if !in_tag => plain.push(c),
                _ => {}
            }
        }
        let lower = plain.to_ascii_lowercase();
        let end = lower.find("hz")?;
        let before = plain[..end].trim_end();
        let start = before
            .char_indices()
            .rfind(|&(_, c)| !(c.is_ascii_digit() || c == '.'))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let number = &before[start..];
        let digits = number.trim_start_matches('.');
        (!digits.is_empty() && digits.chars().next().is_some_and(|c| c.is_ascii_digit()))
            .then(|| digits.parse().ok())
            .flatten()
    }
}
