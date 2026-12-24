//! Verisense: the protocol a Verisense speaks over BLE, and the device behind it. It is not
//! LogAndStream, so it is a module of its own beside `protocol` and `model`, and shares nothing
//! with them but the crate's rules: no I/O, no threads, no clock.
//!
//! The Java driver (`com.shimmerresearch.verisense`) is the reference wherever it is right, and the
//! tests check it against the driver's own output. Where the driver is wrong or has no such
//! behaviour (it cannot read a status from firmware v1.02.102 on, for one), the reference is the
//! Verisense firmware itself (verisense-firmware, its source and its docs/), and the tests assert
//! the departure beside the driver's value. Where the firmware leaves a choice to the host (how an
//! out-of-range value is treated, a setting's label, what turning a sensor on writes besides its
//! bit), each item's doc says the choice made, and it is the same for every host.
//!
//! `message` is the BLE message format and its checksum; `payloads` reads the payloads a host
//! asks for (status, production configuration, time, pending events and the debug reads), and
//! `fields` gives each as named numbers and text, the shape the C ABI gives every binding;
//! `operational_config` is the operational configuration as named settings; `data_block` decodes
//! the sensors' data blocks into samples; `data_file` reads the binary files a Verisense logs,
//! whose blocks, payloads and problems `fields` gives as named fields too, and a block's samples as
//! columns. `session` is a Verisense on one link: its bootstrap, streaming, the operational
//! configuration's write, the logged data's transfer, the calibration blob read and written, and
//! the MAX86xxx PPG LED test, whose verdict `ppg_led_test` gives. `dfu` updates its firmware, with
//! application-only packages and nothing else. `identity` derives a device's pairing PIN and
//! passkey and splits and builds its advertised name; `file_names` names the files and folders a
//! host writes what it syncs from one into. `factory_test_run` takes a factory test report from the link
//! (the session's `run_factory_test_report`), for `factory_test_report` to read. `hub_firmware` sends
//! a Pulse+'s algorithm hub its own firmware (`upload_hub_firmware`), and `throughput_test` measures
//! the link (`run_throughput_test`).

pub mod calibration;
pub mod data_block;
pub mod data_file;
pub mod dfu;
pub mod factory_test_report;
pub mod factory_test_run;
pub mod fields;
pub mod file_names;
pub mod hub_firmware;
pub mod identity;
pub mod message;
pub mod operational_config;
pub mod payloads;
pub mod ppg_led_test;
pub mod session;
pub mod throughput_test;

/// `ShimmerVerDetails.HW_ID`: the Verisense boards' SR numbers.
pub const VERISENSE_IMU: u8 = 61;
pub const VERISENSE_GSR_PLUS: u8 = 62;
pub const VERISENSE_PPG: u8 = 63;
pub const VERISENSE_DEV_BRD: u8 = 64;
pub const VERISENSE_PULSE_PLUS: u8 = 68;

/// A Verisense board's hardware version: the SR number and its revision, as the production
/// configuration holds them, after `payloads::correct_hw_version` (1, the legacy IMU board, is
/// read as 61).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareVersion {
    pub major: u8,
    pub minor: u8,
}

impl HardwareVersion {
    /// A second-generation board: SR61-5/6 and SR68-9/10 (shimmer_boards.c,
    /// ShimBrd_isSecondGenDesignForHwVersion).
    pub fn is_second_generation(&self) -> bool {
        (self.major == VERISENSE_IMU && self.minor >= 5)
            || (self.major == VERISENSE_PULSE_PLUS && self.minor >= 9)
    }
}

/// The firmware version a Verisense reports in its production configuration. Ordered as the Java
/// `ShimmerVerObject` compares them: major, then minor, then internal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FirmwareVersion {
    pub major: u8,
    pub minor: u8,
    pub internal: u16,
}

/// `major.minor.internal`, each in decimal, unpadded: `2.1.3`.
impl std::fmt::Display for FirmwareVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.internal)
    }
}
