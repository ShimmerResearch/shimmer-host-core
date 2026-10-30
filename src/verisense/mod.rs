//! Verisense: the protocol a Verisense speaks over BLE, and the device behind it. It is not
//! LogAndStream, so it is a module of its own beside `protocol` and `model`, and shares nothing
//! with them but the crate's rules: no I/O, no threads, no clock, and the Java driver
//! (`com.shimmerresearch.verisense`) as the reference.
//!
//! `message` is the BLE message format and its checksum; `payloads` reads the payloads a host
//! asks for (status, production configuration, time, pending events and the debug reads);
//! `operational_config` is the operational configuration as named settings.

pub mod message;
pub mod operational_config;
pub mod payloads;

/// `ShimmerVerDetails.HW_ID`: the Verisense boards' SR numbers.
pub const VERISENSE_IMU: u8 = 61;
pub const VERISENSE_GSR_PLUS: u8 = 62;
pub const VERISENSE_PPG: u8 = 63;
pub const VERISENSE_DEV_BRD: u8 = 64;
pub const VERISENSE_PULSE_PLUS: u8 = 68;

/// A Verisense board's hardware version: the SR number and its revision, as the production
/// configuration holds them, after the Java `VerisenseDevice.correctHwVersion` (0 is the
/// development board, 64, and 1 the IMU board, 61).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareVersion {
    pub major: u8,
    pub minor: u8,
}

/// The firmware version a Verisense reports in its production configuration. Ordered as the Java
/// `ShimmerVerObject` compares them: major, then minor, then internal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FirmwareVersion {
    pub major: u8,
    pub minor: u8,
    pub internal: u16,
}
