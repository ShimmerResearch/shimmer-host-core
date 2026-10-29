//! Named settings in the configuration bytes (DEV-1256): each sensor's range, rate and mode, and
//! the SD logging, trial and Bluetooth settings, read and set by name on a `Configuration` as the
//! Java driver sets them (ShimmerObject.setConfigValueUsingConfigLabel and the setters behind it).
//! The ExG chips' settings are `exg`'s, reached through the same names.

use crate::configure::{Configuration, Setting};
use crate::exg;

impl Configuration {
    /// The settings this device's configuration has: those its hardware, firmware and expansion
    /// board carry.
    pub fn settings(&self) -> Vec<&'static Setting> {
        let mut settings: Vec<&'static Setting> = Vec::new();
        settings.extend(exg::settings(self));
        settings
    }

    /// A number setting's value as the bytes hold it: an option's code, or the number itself.
    /// None if this configuration has no such setting.
    pub fn get(&self, key: &str) -> Option<i64> {
        exg::get(self, key)
    }

    /// Sets a number setting as the Java driver sets it. Refused, with why, for a setting this
    /// configuration does not have, one that is read-only, or a value it does not take.
    pub fn set(&mut self, key: &str, value: i64) -> Result<(), String> {
        exg::set(self, key, value).unwrap_or_else(|| Err(format!("no setting {}", key)))
    }
}
