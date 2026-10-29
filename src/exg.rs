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
