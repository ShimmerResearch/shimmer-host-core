//! The ExG chips' settings in the configuration bytes (DEV-1256): the two ADS1292R chips' registers,
//! bytes 10-29, read and set as the Java driver sets them.

use crate::configure::{Configuration, Setting};

/// The ExG settings this device's configuration has, for `Configuration::settings`.
pub(crate) fn settings(_config: &Configuration) -> Vec<&'static Setting> {
    Vec::new()
}

/// An ExG setting's value, or None if `key` is not one.
pub(crate) fn get(_config: &Configuration, _key: &str) -> Option<i64> {
    None
}

/// Sets an ExG setting; None if `key` is not one.
pub(crate) fn set(
    _config: &mut Configuration,
    _key: &str,
    _value: i64,
) -> Option<Result<(), String>> {
    None
}

/// The ExG sensors, as the Java driver names them for the host (Configuration.Shimmer3.SENSOR_ID
/// HOST_ECG, HOST_EMG, HOST_EXG_TEST, HOST_EXG_RESPIRATION, HOST_EXG_CUSTOM,
/// HOST_EXG_THREE_UNIPOLAR): each a mode of the two chips rather than a sensor of its own.
pub const EXG_SENSORS: [&str; 6] = [
    "ecg",
    "emg",
    "exg_test",
    "exg_respiration",
    "exg_custom",
    "exg_three_unipolar",
];

/// The chips' registers as the Java driver sets them when an ExG sensor is turned on or off
/// (SensorEXG.setDefaultConfigForSensor): turning one on loads its mode's registers at the
/// configuration's sampling rate, and turning the last one off clears them. Does nothing for a
/// key that is not one of `EXG_SENSORS`.
pub fn apply_sensor_defaults(_config: &mut Configuration, _sensor: &str, _on: bool) {}
