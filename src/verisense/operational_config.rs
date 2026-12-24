//! The operational configuration: how a Verisense records, when it wakes its radio, and each
//! sensor's settings, read and changed as named settings.
//!
//! The firmware decides what the bytes mean: the layout is its gOPERBytes
//! (Includes/ASM_common_source/ASM_definitions.h) and docs/VERISENSE_OPERATIONAL_CONFIGURATION.md
//! (the doc), which sensors and settings a device has is its board rules
//! (Includes/ASM_common_source/HAL_Shimmer_drivers/shimmer_boards.c) and the release each field
//! arrived in, and it keeps Bluetooth and USB from both being off. The Java driver reads the
//! fields the same way where it has them (VerisenseDevice.configBytesParse), and its tests check
//! the library against it there. Where the driver is wrong by the firmware, the library follows
//! the firmware; each such place says so.
//!
//! Where the firmware leaves a choice to the host, the library makes these, which are not the
//! driver's: each setting is a field read as it is and written alone, every other bit kept as the
//! device has it; a value past a field is held to it, and only the codes the firmware reserves are
//! refused; the sensors' enable bits are independent (the firmware itself turns the LSM6DS3 off
//! when the LIS2DW12 is on); a sensor turned on whose rate is off gets a rate (`RATE_DEFAULTS`),
//! and a rate is turned off when every sensor sharing it is; and the options are worded as the doc
//! words them. A part's settings are offered wherever the board has the part, whether or not its
//! sensors are on (the firmware ignores a part's settings while it is off).

mod settings;

use super::data_block;
use super::payloads::ProductionConfig;
use super::{
    FirmwareVersion, HardwareVersion, VERISENSE_DEV_BRD, VERISENSE_GSR_PLUS, VERISENSE_IMU,
    VERISENSE_PPG, VERISENSE_PULSE_PLUS,
};
use crate::common::setting::Setting;
use settings::{Spec, SPECS};

/// The fewest bytes the firmware takes (OP_CONFIG_SIZE_BASIC, ASM_definitions.h): a field past
/// the bytes a configuration holds is not there.
pub const LENGTH_BASIC: usize = 50;
/// The layout before the second generation's block (OP_CONFIG_SIZE_PRE_V9), and the driver's
/// length (OperationalConfigPayload.getPayloadConfigSizeForFwVersion).
pub const LENGTH: usize = 72;
/// The second-generation layout (OP_CONFIG_SIZE), which adds bytes 72-91.
pub const LENGTH_SECOND_GENERATION: usize = 92;
/// The first byte of a valid configuration (isConfigOperValid); an erased one is 0xFF.
const VALID_CONFIG_BYTE: u8 = 0x5A;

// The enable bits' bytes (ASM_definitions.h, GEN_CFG_0 to GEN_CFG_3): accel1, accel2 and gyro on
// in GEN_CFG_0's bits 7-5, with Bluetooth 4 and USB 3; GSR, PPG green, red and IR, ECG and PPG
// blue in GEN_CFG_1's bits 7-2; step count, charging voltage and battery in GEN_CFG_2's bits 5,
// 2 and 1; mag, ambient light, skin temperature and the algorithm hub in GEN_CFG_3's bits 2-5
// (whose bit 7, PPG_FW_CONTROL, is a setting, `ppg_fw_control`, and bit 6, PPG_BOTH_PDS, another,
// `ppg_both_pds`).
const GEN_CFG_0: usize = 1;
const GEN_CFG_1: usize = 2;
const GEN_CFG_2: usize = 3;
const GEN_CFG_3: usize = 4;
const BLUETOOTH_EN: u8 = 0x10;
const USB_EN: u8 = 0x08;
/// The algorithm's subject (bytes 86-91): height, weight and age, 0 for the firmware's default.
const PERSON_HEIGHT: usize = 86;

const fn version(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

// The firmware that added each field: the earliest release tag (ASM_IMU_FW_V*) holding the commit
// that added it to ASM_definitions.h, or that changed the rule.
/// The battery as a channel (VerisenseDevice's CCF21_010_3).
const BATTERY: FirmwareVersion = version(1, 2, 88);
/// The passkey mode in GEN_CFG_2 (ASM-1793)...
const PASSKEY_IN_OPERATIONAL_CONFIG: FirmwareVersion = version(1, 2, 93);
/// ...until the passkey moved to the production configuration (ASM-1845).
const PASSKEY_IN_PRODUCTION_CONFIG: FirmwareVersion = version(1, 2, 99);
/// The ADC's oversampling (adcOversampleRate, ASM-1957).
const ADC_OVERSAMPLING: FirmwareVersion = version(1, 2, 100);
/// The step count and the HR PPG channel (ppgToHrChSelect).
const STEP_COUNT: FirmwareVersion = version(1, 2, 106);
/// The charging voltage as a channel (chEnVprog).
const VPROG: FirmwareVersion = version(1, 2, 119);
/// The inactivity timeout and the pending-events scheduler's off switch (ASM-2432), and GEN_CFG_3's
/// LED mode.
const INACTIVITY_TIMEOUT: FirmwareVersion = version(1, 4, 4);
/// Resume recording on activity (resumeRecOnActivity, ASM-2432).
const RESUME_ON_ACTIVITY: FirmwareVersion = version(1, 4, 5);
/// The second-generation boards and the LSM6DSV (shimmer_boards.c's
/// ShimBrd_isSecondGenDesignForHwVersion).
const SECOND_GENERATION_BOARDS: FirmwareVersion = version(1, 4, 13);
/// The mag's enable bit (magEn).
const MAG: FirmwareVersion = version(1, 4, 16);
/// The second generation's settings: the LSM6DSV's bytes, and the light, the skin temperature
/// and the algorithm hub with bytes 72-85.
const SECOND_GENERATION: FirmwareVersion = version(1, 4, 23);
/// The algorithm's subject, bytes 86-91 (personHeightCm).
const PERSON: FirmwareVersion = version(2, 0, 4);
/// GEN_CFG_0's long-term-flash bit retired (DEV-806).
const BLUETOOTH_EN_HONOURED: FirmwareVersion = version(2, 0, 7);
/// The low-battery auto-stop's off switch (DEV-366).
const LOW_BATTERY_AUTO_STOP: FirmwareVersion = version(2, 0, 15);
/// The SoftDevice run for USB with Bluetooth off (DEV-1096, main.c, turnOnSoftDeviceForUsbAlone):
/// before it, a device with Bluetooth off could not be reached over USB either.
const USB_WITH_BLUETOOTH_OFF: FirmwareVersion = version(2, 1, 3);

/// Whether the version is a release's: an erased production configuration reports a major of
/// 0xFF, and a blank one 0.0.0.
fn known(firmware: FirmwareVersion) -> bool {
    firmware.major != 0xFF && firmware != version(0, 0, 0)
}

/// The first firmware that can be reached over USB with Bluetooth off, v2.01.003 (DEV-1096).
pub const BLUETOOTH_OFF_MIN_FIRMWARE: FirmwareVersion = USB_WITH_BLUETOOTH_OFF;

/// Whether firmware of this version may have Bluetooth off: v2.01.003 or later. Never for a version
/// not known: none read, an erased production configuration's 0xFF, a blank one's 0.0.0.
pub fn supports_bluetooth_off(firmware: Option<FirmwareVersion>) -> bool {
    firmware.is_some_and(|f| known(f) && f >= USB_WITH_BLUETOOTH_OFF)
}

/// Whether an operational configuration has Bluetooth on (GEN_CFG_0's BLUETOOTH_EN); false for
/// bytes too short to hold it.
pub fn bluetooth_enabled(config: &[u8]) -> bool {
    config.get(GEN_CFG_0).is_some_and(|g| g & BLUETOOTH_EN != 0)
}

/// The firmware's comms interlock (enforceCommsChannelInterlock, main.c) on a configuration's
/// bytes: Bluetooth and USB never both off. Both turned on if they were, saying so; nothing else
/// touched, and nothing done to bytes too short to hold them.
pub fn enforce_comms_interlock(config: &mut [u8]) -> Option<String> {
    let g = config.get_mut(GEN_CFG_0)?;
    if *g & (BLUETOOTH_EN | USB_EN) != 0 {
        return None;
    }
    *g |= BLUETOOTH_EN | USB_EN;
    Some("bluetooth_enabled and usb_enabled turned on: the firmware never has both off".to_string())
}

/// Bluetooth kept on, saying so, for firmware that cannot be reached over USB with it off: before
/// v2.01.003, or of no known version (DEV-1096). Nothing else touched; nothing done to bytes too
/// short, or with Bluetooth on.
pub fn enforce_bluetooth_off_guard(
    config: &mut [u8],
    firmware: Option<FirmwareVersion>,
) -> Option<String> {
    let g = config.get_mut(GEN_CFG_0)?;
    if *g & BLUETOOTH_EN != 0 || supports_bluetooth_off(firmware) {
        return None;
    }
    *g |= BLUETOOTH_EN;
    Some(if firmware.is_some_and(known) {
        "bluetooth_enabled kept on: firmware before v2.01.003 cannot be reached over USB with \
         Bluetooth off"
            .to_string()
    } else {
        "bluetooth_enabled kept on: the firmware's version is not known, and firmware before \
         v2.01.003 cannot be reached over USB with Bluetooth off"
            .to_string()
    })
}

// --- The algorithm hub and the PPG -------------------------------------------------------------

/// The first firmware on which a Pulse+ with the MAX32674C algorithm hub (SR68-9 and later) streams
/// its PPG without the hub's algorithm turned on: v2.02.000 (hal_algoHubStream.c, "How the hub's
/// algorithm is run").
///
/// On those boards the MAX86176 is wired to the hub, and up to v2.01.006 the hub measures nothing
/// unless its algorithm runs, as the firmware starts the hub's stream: a PPG channel on alone, or
/// with the algorithm in report mode 0, streams no samples at all. The fix runs the algorithm for
/// every PPG start, never hands the hub report mode 0, and turns the AFE's automatic exposure
/// control on whenever the PPG runs; so on it the PPG needs no `algo_hub`, and report mode 0, or the
/// control off with the PPG on, no longer leave the hub silent or saturated.
pub const HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE: Option<FirmwareVersion> = Some(FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 0,
});

/// Whether this board's PPG streams only while the algorithm hub runs (`algo_hub` on, with a report
/// mode and the AFE's automatic exposure control): on a Pulse+ from revision 9, whose firmware is
/// older than `fixed_from` or of no known version, and always while `fixed_from` is None (see
/// `HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE`). False on every other board.
///
/// This is the rule alone, by board and firmware fix: it does not ask whether the firmware offers
/// the hub at all. `OperationalConfig::ppg_needs_algorithm_hub` holds it only where the board
/// offers the hub (`algo_hub`, from firmware v1.04.023), and is what a host with a configuration
/// asks.
pub fn ppg_needs_algorithm_hub(
    hardware: HardwareVersion,
    firmware: Option<FirmwareVersion>,
    fixed_from: Option<FirmwareVersion>,
) -> bool {
    if hardware.major != VERISENSE_PULSE_PLUS || hardware.minor < 9 {
        return false;
    }
    match (fixed_from, firmware.filter(|&f| known(f))) {
        (Some(fixed), Some(firmware)) => firmware < fixed,
        _ => true,
    }
}

/// What in an operational configuration leaves the algorithm hub sending nothing, or the PPG empty
/// or saturated (`OperationalConfig::algorithm_hub_issues`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlgorithmHubIssue {
    /// A PPG channel on, `algo_hub` off, on a board and firmware whose PPG needs it
    /// (`ppg_needs_algorithm_hub`): the PPG will be empty.
    PpgWithoutAlgorithmHub,
    /// `algo_hub` on with `algo_report_mode` 0: the hub runs no algorithm and sends no samples.
    ReportModeOff,
    /// `algo_hub` on with `algo_afe_enabled` 0: the AFE saturates, and the PPG reads full scale.
    AutomaticExposureOff,
}

impl AlgorithmHubIssue {
    /// The issue's key.
    pub fn key(self) -> &'static str {
        match self {
            AlgorithmHubIssue::PpgWithoutAlgorithmHub => "ppg_without_algorithm_hub",
            AlgorithmHubIssue::ReportModeOff => "algorithm_report_mode_off",
            AlgorithmHubIssue::AutomaticExposureOff => "algorithm_afe_off",
        }
    }

    /// What it means, and what to set, in plain words.
    pub fn message(self) -> &'static str {
        match self {
            AlgorithmHubIssue::PpgWithoutAlgorithmHub => {
                "the PPG will be empty: on this firmware the algorithm hub measures the PPG only \
                 while its algorithm runs; turn algo_hub on as well"
            }
            AlgorithmHubIssue::ReportModeOff => {
                "the algorithm hub will send nothing: with algo_report_mode 0 it runs no \
                 algorithm, so there is no heart rate and no PPG; set algo_report_mode to 1 (Basic)"
            }
            AlgorithmHubIssue::AutomaticExposureOff => {
                "any PPG channel on will read full scale: with algo_afe_enabled 0 the algorithm \
                 hub's automatic exposure control is off and its front end saturates; set \
                 algo_afe_enabled to 1"
            }
        }
    }
}

// --- The LSM6DSV's operating modes -------------------------------------------------------------

/// The first firmware that runs the LSM6DSV's accel and gyro in the operating modes the
/// configuration selects (`lsm6dsv_accel_op_mode`, byte 18's bits 7-6, and `lsm6dsv_gyro_op_mode`,
/// byte 20's bit 2; DEV-1638), and runs a rate the mode lacks at one it has: v2.02.000
/// (lsm6dsv_op_mode.h). Earlier firmware ignores both modes, runs both high-performance, and hands
/// the chip each rate code as it is, code 1 among them, which is undefined for the accel in
/// high-performance mode and reserved for the gyro (the firmware's operational configuration doc,
/// §5b.4).
pub const LSM6DSV_OP_MODES_MIN_FIRMWARE: Option<FirmwareVersion> = Some(FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 0,
});

/// Whether firmware of this version runs the LSM6DSV's operating modes: from `from` (see
/// `LSM6DSV_OP_MODES_MIN_FIRMWARE`). Never while `from` is None, nor for a version not known (none
/// read, an erased production configuration's 0xFF, a blank one's 0.0.0).
pub fn lsm6dsv_op_modes_honoured(
    firmware: Option<FirmwareVersion>,
    from: Option<FirmwareVersion>,
) -> bool {
    match (firmware.filter(|&f| known(f)), from) {
        (Some(firmware), Some(from)) => firmware >= from,
        _ => false,
    }
}

// The rate codes the rule turns on (ODR_XL and ODR_G, LSM6DSV datasheet DS13476 Tables 51 and 54).
const ODR_OFF: u8 = 0;
/// 1.875 Hz: the accel's in its low-power modes only, and reserved for the gyro.
const ODR_1HZ875: u8 = 1;
/// 7.5 Hz: the accel's in high-performance mode only.
const ODR_7HZ5: u8 = 2;
const ODR_15HZ: u8 = 3;
/// 240 Hz: the fastest rate of a low-power mode.
const ODR_240HZ: u8 = 7;

/// The accel's rate code as firmware from `LSM6DSV_OP_MODES_MIN_FIRMWARE` runs it in `op_mode`
/// (`lsm6dsv_accel_op_mode`: 0 high-performance, 1-3 low-power modes 1-3): the code itself where the
/// mode has that rate, and otherwise the mode kept and the rate changed (lsm6dsvAccelOdrForOpMode,
/// Includes/ASM_common_source/LSM6DSV/lsm6dsv_op_mode.h; the firmware's operational configuration
/// doc, §5b.4). High-performance mode has 7.5 Hz to 7680 Hz, so 1.875 Hz (code 1) runs at 7.5 Hz
/// (2); the low-power modes have 1.875 Hz and 15 to 240 Hz, so 7.5 Hz runs at 15 Hz (3) and a code
/// above 240 Hz (7) at 240 Hz (datasheet DS13476, Table 51). Off (0) stays off, and in
/// high-performance mode codes 13-15, which the datasheet reserves, are left as they are.
pub fn lsm6dsv_accel_rate_for_mode(code: u8, op_mode: u8) -> u8 {
    if code == ODR_OFF {
        code
    } else if op_mode == 0 {
        if code == ODR_1HZ875 {
            ODR_7HZ5
        } else {
            code
        }
    } else if code == ODR_7HZ5 {
        ODR_15HZ
    } else {
        code.min(ODR_240HZ)
    }
}

/// The gyro's rate code as firmware from `LSM6DSV_OP_MODES_MIN_FIRMWARE` runs it in `op_mode`
/// (`lsm6dsv_gyro_op_mode`: 0 high-performance, 1 low-power), by the accel's rule
/// (lsm6dsvGyroOdrForOpMode, lsm6dsv_op_mode.h; the doc, §5b.4): the gyro has no 1.875 Hz, so code
/// 1, which the datasheet reserves, runs at 7.5 Hz (2) in either mode; low-power mode has 7.5 to
/// 240 Hz, so a code above 240 Hz (7) runs at 240 Hz there (datasheet DS13476, Table 54). Off (0)
/// stays off, and in high-performance mode codes 13-15 are left as they are.
pub fn lsm6dsv_gyro_rate_for_mode(code: u8, op_mode: u8) -> u8 {
    if code == ODR_1HZ875 {
        ODR_7HZ5
    } else if op_mode != 0 {
        code.min(ODR_240HZ)
    } else {
        code
    }
}

/// The LSM6DSV's accel and gyro as the firmware runs them (`OperationalConfig::lsm6dsv_run`): each
/// one's operating mode (0 high-performance) and rate code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lsm6dsvRun {
    pub accel_op_mode: u8,
    pub accel_rate: u8,
    pub gyro_op_mode: u8,
    pub gyro_rate: u8,
}

/// What in an operational configuration runs the LSM6DSV otherwise than it says
/// (`OperationalConfig::lsm6dsv_issues`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lsm6dsvIssue {
    /// On firmware that runs the operating modes: the accel's rate code `configured` is one its
    /// mode `op_mode` lacks, and runs as `runs` (`lsm6dsv_accel_rate_for_mode`).
    AccelRateChanged {
        op_mode: u8,
        configured: u8,
        runs: u8,
    },
    /// The same for the gyro (`lsm6dsv_gyro_rate_for_mode`).
    GyroRateChanged {
        op_mode: u8,
        configured: u8,
        runs: u8,
    },
    /// On firmware without the operating modes, or of no known version: the accel set to low-power
    /// mode `op_mode`, which the firmware ignores, running it high-performance.
    AccelOpModeIgnored { op_mode: u8 },
    /// The same for the gyro's low-power mode.
    GyroOpModeIgnored,
    /// On such firmware: the accel's rate code 1, 1.875 Hz, which the firmware hands the chip as it
    /// is while running it high-performance, a mode without that rate: undefined.
    AccelRateUndefined,
    /// On such firmware: the gyro's rate code 1, which the datasheet reserves and the firmware hands
    /// the chip as it is.
    GyroRateUndefined,
}

/// A rate code's rate (`data_block::LSM6DSV_RATES`), "off" for 0, and the code for one past them.
fn lsm6dsv_rate_text(code: u8) -> String {
    if code == ODR_OFF {
        return "off".to_string();
    }
    match super::data_block::LSM6DSV_RATES.get(code as usize) {
        Some(hz) => format!("{} Hz", hz),
        None => format!("code {}", code),
    }
}

/// The accel's mode (`lsm6dsv_accel_op_mode`), and the gyro's, in words.
fn lsm6dsv_mode_text(gyro: bool, op_mode: u8) -> String {
    match (gyro, op_mode) {
        (_, 0) => "high-performance mode".to_string(),
        (true, _) => "low-power mode".to_string(),
        (false, m) => format!("low-power mode {}", m),
    }
}

impl Lsm6dsvIssue {
    /// The issue's key.
    pub fn key(self) -> &'static str {
        match self {
            Lsm6dsvIssue::AccelRateChanged { .. } => "lsm6dsv_accel_rate_changed",
            Lsm6dsvIssue::GyroRateChanged { .. } => "lsm6dsv_gyro_rate_changed",
            Lsm6dsvIssue::AccelOpModeIgnored { .. } => "lsm6dsv_accel_op_mode_ignored",
            Lsm6dsvIssue::GyroOpModeIgnored => "lsm6dsv_gyro_op_mode_ignored",
            Lsm6dsvIssue::AccelRateUndefined => "lsm6dsv_accel_rate_undefined",
            Lsm6dsvIssue::GyroRateUndefined => "lsm6dsv_gyro_rate_undefined",
        }
    }

    /// What it means, and what to set, in plain words.
    pub fn message(self) -> String {
        match self {
            Lsm6dsvIssue::AccelRateChanged {
                op_mode,
                configured,
                runs,
            } => rate_changed_message(false, op_mode, configured, runs),
            Lsm6dsvIssue::GyroRateChanged {
                op_mode,
                configured,
                runs,
            } => rate_changed_message(true, op_mode, configured, runs),
            Lsm6dsvIssue::AccelOpModeIgnored { op_mode } => format!(
                "the accel will run in high-performance mode, not {}: firmware without the \
                 LSM6DSV's operating modes ignores lsm6dsv_accel_op_mode; set it to 0 \
                 (high-performance)",
                lsm6dsv_mode_text(false, op_mode)
            ),
            Lsm6dsvIssue::GyroOpModeIgnored => "the gyro will run in high-performance mode, not \
                 low-power mode: firmware without the LSM6DSV's operating modes ignores \
                 lsm6dsv_gyro_op_mode; set it to 0 (high-performance)"
                .to_string(),
            Lsm6dsvIssue::AccelRateUndefined => "lsm6dsv_accel_rate 1 (1.875 Hz) is undefined \
                 here: firmware without the LSM6DSV's operating modes runs the accel in \
                 high-performance mode, which has no 1.875 Hz, and hands the chip the code as it \
                 is; set lsm6dsv_accel_rate to 2 (7.5 Hz) or above"
                .to_string(),
            Lsm6dsvIssue::GyroRateUndefined => "lsm6dsv_gyro_rate 1 is reserved: the gyro has no \
                 1.875 Hz, and firmware without the LSM6DSV's operating modes hands the \
                 chip the code as it is; set lsm6dsv_gyro_rate to 2 (7.5 Hz) or above"
                .to_string(),
        }
    }
}

/// A rate changed for its mode, in words: what it runs at, why, and what to set.
fn rate_changed_message(gyro: bool, op_mode: u8, configured: u8, runs: u8) -> String {
    let (sensor, key) = if gyro {
        ("gyro", "lsm6dsv_gyro")
    } else {
        ("accel", "lsm6dsv_accel")
    };
    let mode = lsm6dsv_mode_text(gyro, op_mode);
    let why = match configured {
        ODR_1HZ875 if gyro => "the gyro has no 1.875 Hz, and its code 1 is reserved".to_string(),
        ODR_1HZ875 | ODR_7HZ5 => format!("{} has no {}", mode, lsm6dsv_rate_text(configured)),
        _ => format!("{} has nothing above 240 Hz", mode),
    };
    let other_mode = match (gyro, op_mode, configured) {
        // Code 1 is no gyro rate in either mode.
        (true, _, ODR_1HZ875) => String::new(),
        (false, 0, _) => format!(", or {}_op_mode to a low-power mode", key),
        _ => format!(", or {}_op_mode to 0 (high-performance)", key),
    };
    format!(
        "the {} will run at {} ({}_rate {}), not {}: {}; set {}_rate to {}{}",
        sensor,
        lsm6dsv_rate_text(runs),
        key,
        runs,
        lsm6dsv_rate_text(configured),
        why,
        key,
        runs,
        other_mode
    )
}

/// The parts whose settings the configuration holds, each a firmware driver.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Lis2dw12,
    Battery,
    Lsm6ds3,
    /// The LSM6DSV of a second-generation board.
    Lsm6dsv,
    /// The LIS2MDL, behind the LSM6DSV's sensor hub.
    Mag,
    Max86150,
    /// The MAX86916, or on a second-generation Pulse+ the MAX86176 behind the algorithm hub,
    /// which takes the same bytes (the doc, §2).
    Ppg,
    /// A PPG with a blue LED: the MAX86916.
    PpgBlue,
    Gsr,
    /// The MAX30002, whose BioZ the GSR's enable bit turns on (main.c,
    /// taskProcessOperationalConfig).
    Bioz,
    Vprog,
    StepCounter,
    Light,
    SkinTemperature,
    AlgoHub,
    Leds,
}

/// A sensor with an enable bit: the library's key (the firmware's name for its bit), the bit, and
/// the parts it can be.
struct Sensor {
    key: &'static str,
    at: usize,
    mask: u8,
    parts: &'static [Part],
}

const fn sensor(key: &'static str, at: usize, mask: u8, parts: &'static [Part]) -> Sensor {
    Sensor {
        key,
        at,
        mask,
        parts,
    }
}

/// The driver's sensors in the order of its sensor map, then the firmware's own.
const SENSORS: [Sensor; 17] = [
    sensor("accel1", GEN_CFG_0, 0x80, &[Part::Lis2dw12]),
    sensor("vbatt", GEN_CFG_2, 0x02, &[Part::Battery]),
    sensor("gyro", GEN_CFG_0, 0x20, &[Part::Lsm6ds3, Part::Lsm6dsv]),
    sensor("accel2", GEN_CFG_0, 0x40, &[Part::Lsm6ds3, Part::Lsm6dsv]),
    sensor("ppg_red", GEN_CFG_1, 0x20, &[Part::Max86150, Part::Ppg]),
    sensor("ppg_ir", GEN_CFG_1, 0x10, &[Part::Max86150, Part::Ppg]),
    sensor("ecg", GEN_CFG_1, 0x08, &[Part::Max86150]),
    sensor("ppg_green", GEN_CFG_1, 0x40, &[Part::Ppg]),
    sensor("ppg_blue", GEN_CFG_1, 0x04, &[Part::PpgBlue]),
    sensor("gsr", GEN_CFG_1, 0x80, &[Part::Gsr]),
    sensor("bioz", GEN_CFG_1, 0x80, &[Part::Bioz]),
    sensor("vprog", GEN_CFG_2, 0x04, &[Part::Vprog]),
    sensor("step_count", GEN_CFG_2, 0x20, &[Part::StepCounter]),
    sensor("mag", GEN_CFG_3, 0x04, &[Part::Mag]),
    sensor("ambient_light", GEN_CFG_3, 0x08, &[Part::Light]),
    sensor(
        "skin_temperature",
        GEN_CFG_3,
        0x10,
        &[Part::SkinTemperature],
    ),
    sensor("algo_hub", GEN_CFG_3, 0x20, &[Part::AlgoHub]),
];

/// A rate a group of sensors shares: the sensors, its setting on a first- and on a
/// second-generation board, the code a sensor turned on gets while the rate is off, and the off
/// code, written when every sensor sharing it is off.
type RateDefault = (
    &'static [&'static str],
    &'static str,
    &'static str,
    i64,
    i64,
);

/// The rates the sensors get when turned on: a host's choice, as the firmware takes the bytes as
/// they are.
const RATE_DEFAULTS: [RateDefault; 9] = [
    // 50 Hz.
    (&["accel1"], "accel1_rate", "accel1_rate", 4, 0),
    // 52 Hz on the LSM6DS3, 15 Hz on the LSM6DSV.
    (&["accel2"], "accel2_rate", "lsm6dsv_accel_rate", 3, 0),
    (&["gyro"], "gyro_rate", "lsm6dsv_gyro_rate", 3, 0),
    // 128 Hz: the ADC's channels share one rate (isAnAdcChannelEnabled, hal_adc.c).
    (
        &["gsr", "bioz", "vbatt", "vprog"],
        "adc_sampling_rate",
        "adc_sampling_rate",
        19,
        0,
    ),
    // 1 Hz.
    (
        &["ambient_light"],
        "light_sample_rate",
        "light_sample_rate",
        2,
        0,
    ),
    // A refresh of 16 Hz; the off code is the slowest refresh, 0.5 Hz.
    (
        &["skin_temperature"],
        "skin_temperature_refresh_rate",
        "skin_temperature_refresh_rate",
        5,
        0,
    ),
    // The algorithm hub sends nothing useful without a report mode, as with 0 it runs no algorithm
    // and sends no samples, nor without the AFE's automatic exposure control, without which the PPG
    // reads 0xB7FFFF throughout (both found on an SR68-10 with v2.01.005). That bench run found
    // useful samples only with WHRM, a report mode other than 0 and the control on, so turning the
    // hub on gives WHRM; Raw mode's output has not been checked further.
    // Off: raw, report mode 0 and the control off.
    (
        &["algo_hub"],
        "algo_operating_mode",
        "algo_operating_mode",
        1,
        0,
    ),
    // Basic.
    (&["algo_hub"], "algo_report_mode", "algo_report_mode", 1, 0),
    // On.
    (&["algo_hub"], "algo_afe_enabled", "algo_afe_enabled", 1, 0),
];

/// What a board and firmware carry, as the firmware decides it (shimmer_boards.c).
#[derive(Clone, Copy)]
struct Board {
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
}

impl Board {
    /// ShimBrd_isSecondGenDesignForHwVersion: SR61-5/6 and SR68-9/10.
    fn second_generation(&self) -> bool {
        self.hardware.is_second_generation()
    }

    fn has(&self, part: Part) -> bool {
        let (id, rev, fw) = (self.hardware.major, self.hardware.minor, self.firmware);
        match part {
            // ShimBrd_isLis2dw12SupportedForHwVersion; the driver has it on every board.
            Part::Lis2dw12 => {
                matches!(id, VERISENSE_DEV_BRD | VERISENSE_GSR_PLUS | VERISENSE_PPG)
                    || (id == VERISENSE_IMU && rev <= 4)
                    || (id == VERISENSE_PULSE_PLUS && rev <= 8)
            }
            Part::Battery => fw >= BATTERY,
            // ShimBrd_isLsm6ds3SupportedForHwVersion, by board alone; the driver has it by
            // firmware version.
            Part::Lsm6ds3 => {
                matches!(id, VERISENSE_DEV_BRD | VERISENSE_GSR_PLUS | VERISENSE_PPG)
                    || (id == VERISENSE_IMU && rev <= 4)
            }
            Part::Lsm6dsv => self.second_generation() && fw >= SECOND_GENERATION_BOARDS,
            Part::Mag => self.has(Part::Lsm6dsv) && fw >= MAG,
            Part::Light => self.second_generation() && fw >= SECOND_GENERATION,
            // doesHwSupportMax86xxx: the MAX86150 on a revision-0 dev or PPG board, which the
            // driver keeps on only on the PPG board; the firmware takes it on both
            // (ShimBrd_isMax86xxxSupportedForHwVersion).
            Part::Max86150 => matches!(id, VERISENSE_DEV_BRD | VERISENSE_PPG) && rev == 0,
            Part::Ppg => {
                (matches!(id, VERISENSE_DEV_BRD | VERISENSE_PPG) && rev >= 1)
                    || id == VERISENSE_PULSE_PLUS
            }
            // The MAX86176 has no blue LED, and the firmware holds the blue channel off on a
            // second-generation board (main.c, taskProcessOperationalConfig).
            Part::PpgBlue => self.has(Part::Ppg) && !self.second_generation(),
            // ShimBrd_isGsrSupportedForHwVersion, as the driver has it.
            Part::Gsr => {
                id == VERISENSE_GSR_PLUS
                    || (matches!(id, VERISENSE_PULSE_PLUS | VERISENSE_IMU) && rev >= 5)
            }
            // ShimBrd_isMax30002SupportedForHwVersion.
            Part::Bioz => {
                id == VERISENSE_DEV_BRD || (id == VERISENSE_PULSE_PLUS && (1..=4).contains(&rev))
            }
            // isBatteryChargerLtc4123PresentWithVprogConnected (hal_ltc4123.c).
            Part::Vprog => id == VERISENSE_PULSE_PLUS && rev == 8 && fw >= VPROG,
            // isLsm6dsXOnAndStepCountEnabled (main.c): an LSM6DS3 or LSM6DSV.
            Part::StepCounter => {
                (self.has(Part::Lsm6ds3) || self.has(Part::Lsm6dsv)) && fw >= STEP_COUNT
            }
            // ShimBrd_isIrTempSupportedForHwVersion and ShimBrd_isMax32674CSupportedForHwVersion.
            Part::SkinTemperature | Part::AlgoHub => {
                id == VERISENSE_PULSE_PLUS && rev >= 9 && fw >= SECOND_GENERATION
            }
            // ShimBrd_isLedsSupportedForHwVersion, with GEN_CFG_3's LED mode; an SR68-7 has them
            // only in its internal revision 1, which the hardware version does not hold.
            Part::Leds => {
                fw >= INACTIVITY_TIMEOUT
                    && (matches!(id, VERISENSE_DEV_BRD | VERISENSE_GSR_PLUS)
                        || (id == VERISENSE_IMU && rev >= 5)
                        || (id == VERISENSE_PULSE_PLUS && rev >= 8))
            }
        }
    }

    fn carries(&self, s: &Sensor) -> bool {
        s.parts.iter().any(|&p| self.has(p))
    }

    /// The ADC's rate is in the bytes: the GSR's from the first, the battery's from v1.02.088.
    fn adc(&self) -> bool {
        self.has(Part::Gsr) || self.has(Part::Battery)
    }

    /// The firmware has this sensor's enable bit: the driver's always, the others from the
    /// firmware that added them (before them, GEN_CFG_2's bits 3-2 were the passkey mode's).
    fn has_bit(&self, s: &Sensor) -> bool {
        match s.key {
            "vprog" => self.firmware >= VPROG,
            "step_count" => self.firmware >= STEP_COUNT,
            "mag" => self.firmware >= MAG,
            "ambient_light" | "skin_temperature" | "algo_hub" => self.firmware >= SECOND_GENERATION,
            _ => true,
        }
    }
}

/// The sensors a board can turn on, by the library's keys, as the firmware decides
/// (shimmer_boards.c): the LIS2DW12 (`accel1`) on the dev, GSR+ and PPG boards, the
/// first-generation IMU and the Pulse+ to revision 8; the battery (`vbatt`) from firmware
/// v1.02.088; the LSM6DS3 (`gyro`, `accel2`) on the dev, GSR+ and PPG boards and the
/// first-generation IMU, and on a second-generation board the LSM6DSV (`gyro`, `accel2`) from
/// v1.04.013, the mag (`mag`) from v1.04.016, and from v1.04.023 the ambient light
/// (`ambient_light`) and on the Pulse+ the skin temperature (`skin_temperature`) and the algorithm
/// hub (`algo_hub`); the MAX86150 (`ppg_red`, `ppg_ir`, `ecg`) on a revision-0 dev or PPG board,
/// else the PPG (`ppg_red`, `ppg_ir`, `ppg_green`, and `ppg_blue` but on a second-generation
/// board) on the dev and PPG boards and the Pulse+; the GSR (`gsr`) on the GSR+, and the Pulse+
/// and IMU from revision 5; BioZ (`bioz`) on the dev board and the Pulse+ revisions 1-4; the
/// charging voltage (`vprog`) on a Pulse+ revision 8 from v1.02.119; and the step count
/// (`step_count`) with an LSM6DS3 or LSM6DSV from v1.02.106.
pub fn sensors(hardware: HardwareVersion, firmware: FirmwareVersion) -> Vec<&'static str> {
    let board = Board { hardware, firmware };
    SENSORS
        .iter()
        .filter(|s| board.carries(s))
        .map(|s| s.key)
        .collect()
}

/// A Verisense's operational configuration under edit (see the module's documentation).
#[derive(Debug, Clone)]
pub struct OperationalConfig {
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
    bytes: Vec<u8>,
}

impl OperationalConfig {
    /// The operational configuration a Verisense holds, with the board and firmware its
    /// production configuration gives, whatever the firmware's version. None for a board that is
    /// not a Verisense's (61-64, 68), fewer than the 50 bytes the firmware takes, or bytes that are
    /// not a configuration (the first byte 0x5A; an erased one is 0xFF). A field past the bytes is
    /// not there (`pad` adds the rest); bytes past those the library knows are kept as they are.
    pub fn new(hardware: HardwareVersion, firmware: FirmwareVersion, bytes: &[u8]) -> Option<Self> {
        let verisense = matches!(
            hardware.major,
            VERISENSE_IMU
                | VERISENSE_GSR_PLUS
                | VERISENSE_PPG
                | VERISENSE_DEV_BRD
                | VERISENSE_PULSE_PLUS
        );
        if !verisense || bytes.len() < LENGTH_BASIC || bytes[0] != VALID_CONFIG_BYTE {
            return None;
        }
        Some(OperationalConfig {
            hardware,
            firmware,
            bytes: bytes.to_vec(),
        })
    }

    /// The operational configuration of the device whose production configuration this is.
    pub fn of(production: &ProductionConfig, bytes: &[u8]) -> Option<Self> {
        OperationalConfig::new(production.hardware, production.firmware, bytes)
    }

    /// The bytes as edited so far, to write to the device: those read, until something changes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn hardware(&self) -> HardwareVersion {
        self.hardware
    }

    pub fn firmware(&self) -> FirmwareVersion {
        self.firmware
    }

    /// Fills a configuration shorter than the second-generation layout out to its 92 bytes, so
    /// that every field is there: the bytes it adds are 0 but for the algorithm's subject, height
    /// 175 cm, weight 78 kg and age 30 (the firmware's defaults, the doc §9a). The bytes it holds
    /// are kept, the layout marker (byte 9) among them.
    pub fn pad(&mut self) {
        if self.bytes.len() < LENGTH_SECOND_GENERATION {
            let mut full = vec![0; LENGTH_SECOND_GENERATION];
            full[PERSON_HEIGHT..PERSON_HEIGHT + 5].copy_from_slice(&[175, 0, 78, 0, 30]);
            full[..self.bytes.len()].copy_from_slice(&self.bytes);
            self.bytes = full;
        }
    }

    fn board(&self) -> Board {
        Board {
            hardware: self.hardware,
            firmware: self.firmware,
        }
    }

    // --- Sensors ---------------------------------------------------------------------------------

    /// The sensors this board can turn on (`sensors`).
    pub fn sensors(&self) -> Vec<&'static str> {
        sensors(self.hardware, self.firmware)
    }

    /// Whether the sensor is on, by its enable bit; None for a sensor this board does not have.
    pub fn sensor_enabled(&self, key: &str) -> Option<bool> {
        let s = SENSORS.iter().find(|s| s.key == key)?;
        if !self.board().carries(s) {
            return None;
        }
        Some(self.bytes[s.at] & s.mask != 0)
    }

    /// Turns a sensor on or off: its enable bit, and the bits of sensors this board does not have
    /// cleared (the firmware turns them off itself: taskProcessOperationalConfig, main.c). Turned
    /// on while its rate is off, it gets its rate (`RATE_DEFAULTS`); turned off, its rate is
    /// turned off once every sensor sharing it is off. The other sensors' bits are left as they
    /// are. Then Bluetooth and USB are kept as the firmware keeps them, as for any change (`set`).
    /// Ok holds one plain note for each other change made. Refused for a sensor this board does
    /// not have.
    pub fn set_sensor_enabled(&mut self, key: &str, on: bool) -> Result<Vec<String>, String> {
        if !self.sensors().contains(&key) {
            return Err(format!("this board has no sensor {}", key));
        }
        let board = self.board();
        let before: Vec<(&'static str, Option<i64>)> = self
            .settings()
            .iter()
            .map(|s| (s.key, self.get(s.key)))
            .collect();
        for s in SENSORS.iter().filter(|s| s.key == key) {
            self.bytes[s.at] = (self.bytes[s.at] & !s.mask) | if on { s.mask } else { 0 };
        }
        // A bit shared with a sensor the board has (the GSR's and BioZ's) stays.
        for s in SENSORS
            .iter()
            .filter(|s| board.has_bit(s) && !board.carries(s))
        {
            let shared = SENSORS
                .iter()
                .any(|o| o.at == s.at && o.mask == s.mask && board.carries(o));
            if !shared {
                self.bytes[s.at] &= !s.mask;
            }
        }
        for (keys, first, second, rate_on, rate_off) in RATE_DEFAULTS {
            if !keys.contains(&key) {
                continue;
            }
            let rate = if board.second_generation() {
                second
            } else {
                first
            };
            let Some(spec) = self.spec(rate) else {
                continue;
            };
            let any_on = keys.iter().any(|&k| self.sensor_enabled(k) == Some(true));
            if on && self.read(spec) == rate_off {
                self.write(spec, rate_on);
            }
            if !any_on {
                self.write(spec, rate_off);
            }
        }
        let mut notes = Vec::new();
        for (k, was) in before {
            let now = self.get(k);
            if let (true, Some(v)) = (now != was, now) {
                notes.push(format!("{} set to {}", k, v));
            }
        }
        notes.extend(self.comms());
        Ok(notes)
    }

    // --- The algorithm hub ------------------------------------------------------------------------

    /// Whether this board and firmware stream the PPG only while the algorithm hub runs
    /// (`ppg_needs_algorithm_hub`, with `HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE`), where the board
    /// offers the hub (`algo_hub`, from firmware v1.04.023). False where it does not, such as on a
    /// blank configuration's 0.0.0: `algo_hub` cannot be turned on there, and
    /// `algorithm_hub_issues` finds none.
    pub fn ppg_needs_algorithm_hub(&self) -> bool {
        self.board().has(Part::AlgoHub)
            && ppg_needs_algorithm_hub(
                self.hardware,
                Some(self.firmware),
                HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE,
            )
    }

    /// What in the bytes as they are leaves the algorithm hub sending nothing, or the PPG empty or
    /// saturated, in this order: a PPG channel on without `algo_hub` where the PPG needs it;
    /// `algo_hub` on with `algo_report_mode` 0; and `algo_hub` on with `algo_afe_enabled` 0. None on a
    /// board without the hub. Nothing is changed: a host shows them, and the user decides.
    ///
    /// On firmware from `HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE`, which hands the hub no report mode
    /// 0 and turns the control on with the PPG, report mode 0 is no issue, nor the control off while
    /// a PPG channel is on. Where the firmware runs the PPG itself (`ppg_fw_control_active`) the
    /// PPG needs no `algo_hub`, which would turn that off: the firmware sets the front end up and
    /// measures without the hub's algorithm (verisense-firmware's sensor hub doc, §4.4).
    pub fn algorithm_hub_issues(&self) -> Vec<AlgorithmHubIssue> {
        self.algorithm_hub_issues_from(HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE)
    }

    /// `algorithm_hub_issues`, with `fixed_from` in place of
    /// `HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE`.
    pub fn algorithm_hub_issues_from(
        &self,
        fixed_from: Option<FirmwareVersion>,
    ) -> Vec<AlgorithmHubIssue> {
        let mut issues = Vec::new();
        if !self.board().has(Part::AlgoHub) {
            return issues;
        }
        let hub = self.sensor_enabled("algo_hub") == Some(true);
        let ppg = ["ppg_green", "ppg_red", "ppg_ir", "ppg_blue"]
            .iter()
            .any(|&k| self.sensor_enabled(k) == Some(true));
        let fixed = fixed_from.is_some_and(|f| known(self.firmware) && self.firmware >= f);
        if ppg
            && !hub
            && !self.ppg_fw_control_active()
            && ppg_needs_algorithm_hub(self.hardware, Some(self.firmware), fixed_from)
        {
            issues.push(AlgorithmHubIssue::PpgWithoutAlgorithmHub);
        }
        if hub && !fixed && self.get("algo_report_mode") == Some(0) {
            issues.push(AlgorithmHubIssue::ReportModeOff);
        }
        if hub && !(fixed && ppg) && self.get("algo_afe_enabled") == Some(0) {
            issues.push(AlgorithmHubIssue::AutomaticExposureOff);
        }
        issues
    }

    // --- The LSM6DSV's operating modes ------------------------------------------------------------

    /// The LSM6DSV's accel and gyro as this firmware runs them: on firmware from
    /// `LSM6DSV_OP_MODES_MIN_FIRMWARE`, each in the mode set, at its rate as the mode has it
    /// (`lsm6dsv_accel_rate_for_mode`, `lsm6dsv_gyro_rate_for_mode`); on firmware without the modes,
    /// or of no known version, both high-performance, at the rate codes set. None where the board and
    /// firmware have no LSM6DSV settings, which are a second-generation board's from v1.04.023.
    pub fn lsm6dsv_run(&self) -> Option<Lsm6dsvRun> {
        self.lsm6dsv_run_from(LSM6DSV_OP_MODES_MIN_FIRMWARE)
    }

    /// `lsm6dsv_run`, with `from` in place of `LSM6DSV_OP_MODES_MIN_FIRMWARE`.
    pub fn lsm6dsv_run_from(&self, from: Option<FirmwareVersion>) -> Option<Lsm6dsvRun> {
        let code = |key: &str| self.get(key).map(|v| v as u8);
        let (accel_rate, gyro_rate) = (code("lsm6dsv_accel_rate")?, code("lsm6dsv_gyro_rate")?);
        if !lsm6dsv_op_modes_honoured(Some(self.firmware), from) {
            return Some(Lsm6dsvRun {
                accel_op_mode: 0,
                accel_rate,
                gyro_op_mode: 0,
                gyro_rate,
            });
        }
        let accel_op_mode = code("lsm6dsv_accel_op_mode")?;
        let gyro_op_mode = code("lsm6dsv_gyro_op_mode")?;
        Some(Lsm6dsvRun {
            accel_op_mode,
            accel_rate: lsm6dsv_accel_rate_for_mode(accel_rate, accel_op_mode),
            gyro_op_mode,
            gyro_rate: lsm6dsv_gyro_rate_for_mode(gyro_rate, gyro_op_mode),
        })
    }

    /// What in the bytes as they are runs the LSM6DSV otherwise than they say, the accel's first and
    /// then the gyro's, each only while its sensor is on (`accel2`, GEN_CFG_0's ACCEL_2_EN; `gyro`,
    /// GYRO_EN). On firmware from `LSM6DSV_OP_MODES_MIN_FIRMWARE`: a rate its mode lacks, and what it
    /// runs as instead. On firmware without the modes, or of no known version: a low-power mode,
    /// which it ignores, and rate code 1, which it hands the chip as it is. None where the board and
    /// firmware have no LSM6DSV settings. Nothing is changed: a host shows them, and the user
    /// decides.
    pub fn lsm6dsv_issues(&self) -> Vec<Lsm6dsvIssue> {
        self.lsm6dsv_issues_from(LSM6DSV_OP_MODES_MIN_FIRMWARE)
    }

    /// `lsm6dsv_issues`, with `from` in place of `LSM6DSV_OP_MODES_MIN_FIRMWARE`.
    pub fn lsm6dsv_issues_from(&self, from: Option<FirmwareVersion>) -> Vec<Lsm6dsvIssue> {
        let mut issues = Vec::new();
        let Some(run) = self.lsm6dsv_run_from(from) else {
            return issues;
        };
        let code = |key: &str| self.get(key).unwrap_or(0) as u8;
        let honoured = lsm6dsv_op_modes_honoured(Some(self.firmware), from);
        if self.sensor_enabled("accel2") == Some(true) {
            let (configured, op_mode) = (code("lsm6dsv_accel_rate"), code("lsm6dsv_accel_op_mode"));
            if honoured && run.accel_rate != configured {
                issues.push(Lsm6dsvIssue::AccelRateChanged {
                    op_mode,
                    configured,
                    runs: run.accel_rate,
                });
            }
            if !honoured && op_mode != 0 {
                issues.push(Lsm6dsvIssue::AccelOpModeIgnored { op_mode });
            }
            if !honoured && configured == ODR_1HZ875 {
                issues.push(Lsm6dsvIssue::AccelRateUndefined);
            }
        }
        if self.sensor_enabled("gyro") == Some(true) {
            let (configured, op_mode) = (code("lsm6dsv_gyro_rate"), code("lsm6dsv_gyro_op_mode"));
            if honoured && run.gyro_rate != configured {
                issues.push(Lsm6dsvIssue::GyroRateChanged {
                    op_mode,
                    configured,
                    runs: run.gyro_rate,
                });
            }
            if !honoured && op_mode != 0 {
                issues.push(Lsm6dsvIssue::GyroOpModeIgnored);
            }
            if !honoured && configured == ODR_1HZ875 {
                issues.push(Lsm6dsvIssue::GyroRateUndefined);
            }
        }
        issues
    }

    // --- The firmware's own PPG ------------------------------------------------------------------

    /// Whether the firmware runs the PPG itself, the hub only a bridge and no algorithm running,
    /// as the bytes are (`data_block::ppg_fw_control_active`): on a Pulse+ from revision 9 from
    /// firmware v2.02.000, `ppg_fw_control` on and `algo_hub` off, with one of green, IR and red
    /// on. The PPG then streams at `ppg_sample_rate`'s rate over `ppg_sample_average`'s samples,
    /// the rate stepped down to 200 Hz at most as the firmware steps it
    /// (`data_block::fw_ppg_rate_hz`), with no algorithm block,
    /// and bytes 61-66 and 71 (`ppg_led_default_current` to `ppg_led_pilot_current`, and
    /// `ppg_proximity_detection_mode`) set how the firmware drives its LEDs. A stream carries no
    /// payload header, so this is how its host knows.
    pub fn ppg_fw_control_active(&self) -> bool {
        data_block::ppg_fw_control_active(
            self.hardware,
            self.firmware,
            self.bytes[GEN_CFG_1],
            self.bytes[GEN_CFG_3],
        )
    }

    /// Whether the PPG block holds both photodiodes of each of green, IR and red that is on, as the
    /// bytes are (`data_block::ppg_both_pds_active`): on a Pulse+ from revision 9 from firmware
    /// v2.02.000, `ppg_both_pds` on with one of green, IR and red on, whoever runs the PPG. Each
    /// is followed by its second photodiode, 6 bytes for each in place of 3. A stream carries no
    /// payload header, so this is how its host knows.
    pub fn ppg_both_pds_active(&self) -> bool {
        data_block::ppg_both_pds_active(
            self.hardware,
            self.firmware,
            self.bytes[GEN_CFG_1],
            self.bytes[GEN_CFG_3],
        )
    }

    // --- Settings --------------------------------------------------------------------------------

    /// The setting's field, where this board and firmware offer it and the bytes reach it.
    fn spec(&self, key: &str) -> Option<&'static Spec> {
        let board = self.board();
        SPECS
            .iter()
            .find(|s| s.setting.key == key && (s.offered)(&board) && s.end() <= self.bytes.len())
    }

    /// The settings this configuration has: each from the firmware that added its field, a part's
    /// where the board has the part, and those the bytes reach.
    pub fn settings(&self) -> Vec<&'static Setting> {
        let board = self.board();
        SPECS
            .iter()
            .filter(|s| (s.offered)(&board) && s.end() <= self.bytes.len())
            .map(|s| &s.setting)
            .collect()
    }

    fn read(&self, spec: &Spec) -> i64 {
        let mut raw = [0u8; 4];
        raw[..spec.bytes].copy_from_slice(&self.bytes[spec.at..spec.end()]);
        ((u32::from_le_bytes(raw) & spec.mask()) >> spec.shift) as i64
    }

    fn write(&mut self, spec: &Spec, value: i64) {
        let mut raw = [0u8; 4];
        raw[..spec.bytes].copy_from_slice(&self.bytes[spec.at..spec.end()]);
        let raw = u32::from_le_bytes(raw);
        let value = ((value as u32) << spec.shift) & spec.mask();
        let raw = (raw & !spec.mask()) | value;
        let end = spec.end();
        self.bytes[spec.at..end].copy_from_slice(&raw.to_le_bytes()[..spec.bytes]);
    }

    /// A setting's value, the code or number its field holds; None if this configuration has no
    /// such setting. A code past the setting's options reads as it is, but the ADC's oversampling:
    /// past 256x the firmware takes 64x (taskProcessOperationalConfig, main.c), and so it reads.
    pub fn get(&self, key: &str) -> Option<i64> {
        let spec = self.spec(key)?;
        let value = self.read(spec);
        Some(match key {
            "adc_oversampling_rate" if value > 8 => 6,
            _ => value,
        })
    }

    /// Writes a setting into its field alone. A value past the field's limits is held to them: a
    /// field's own width, or the doc's limits where it gives them (a time of day to 1439, the
    /// PPG's AGC target to 100%, its crosstalks to 31). Refused, with why, for a setting this
    /// configuration does not have, or a code the firmware reserves.
    ///
    /// Then Bluetooth and USB are kept as the firmware keeps them, whatever the change, and Ok
    /// holds a note for each: never both off, both turned on instead (the firmware's comms
    /// interlock, enforceCommsChannelInterlock in main.c); and then Bluetooth kept on for firmware
    /// before v2.01.003, which could not be reached over USB with it off (DEV-1096), or of no known
    /// version.
    pub fn set(&mut self, key: &str, value: i64) -> Result<Vec<String>, String> {
        let spec = self
            .spec(key)
            .ok_or_else(|| format!("no setting {}", key))?;
        let value = value.clamp(spec.min, spec.max);
        if spec.reserved.contains(&value) {
            return Err(format!(
                "{} does not take {}: the firmware reserves it",
                key, value
            ));
        }
        self.write(spec, value);
        Ok(self.comms())
    }

    /// Bluetooth and USB as the firmware keeps them, after a change.
    fn comms(&mut self) -> Vec<String> {
        let firmware = Some(self.firmware);
        let interlock = enforce_comms_interlock(&mut self.bytes);
        let guard = enforce_bluetooth_off_guard(&mut self.bytes, firmware);
        interlock.into_iter().chain(guard).collect()
    }
}
