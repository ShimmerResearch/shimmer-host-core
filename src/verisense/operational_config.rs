//! The operational configuration: how a Verisense records, when it wakes its radio, and each
//! sensor's settings, read and changed as named settings. The Java driver is the reference where
//! it models a field (VerisenseDevice.configBytesParse and configBytesGenerate over BLUETOOTH,
//! with each sensor class's part of them); the firmware is where the driver is wrong or has no
//! such field (gOPERBytes in the firmware's Includes/ASM_common_source/ASM_definitions.h, and
//! docs/VERISENSE_OPERATIONAL_CONFIGURATION.md). Each departure from the driver is noted where it
//! is made.
//!
//! An `OperationalConfig` is a device's bytes under edit, with the board and firmware they belong
//! to (the production configuration's): which sensors and settings exist depends on both, as the
//! firmware decides it (Includes/ASM_common_source/HAL_Shimmer_drivers/shimmer_boards.c, and the
//! firmware version each field arrived in). A setting is read as the driver reads it, its
//! corrections included, where the firmware agrees; a code the firmware defines reads as itself.
//!
//! A change is edited into the bytes the device holds: each field the change touches is written
//! as the driver's configBytesGenerate writes it, or as the firmware lays it out, and every other
//! bit stays as the device has it. The driver itself writes a whole new image, 72 bytes long, from
//! its defaults (OperationalConfigPayload.DEFAULT_OP_CONFIG_BYTES_FW_1_02_70), which resets every
//! field it does not model; here they are kept, and those the firmware defines are settings. A
//! sensor's part left with nothing on has its fields put back to those defaults, as the driver
//! writes a part that is off. So from a configuration the driver itself wrote, every change gives
//! the driver's bytes, except where this module departs from it
//! (tests/data/java_verisense_settings.txt).
//!
//! A sensor's settings exist only while it is on: the driver reads them only then (each sensor
//! class's configBytesParse), and so does the firmware for the second-generation sensors (the doc,
//! §9). Turning a sensor on gives it the driver's defaults (setDefaultConfigForSensor). The ADC's
//! (battery, GSR, charging voltage) are read whatever their state.

mod settings;

use super::payloads::ProductionConfig;
use super::{
    FirmwareVersion, HardwareVersion, VERISENSE_DEV_BRD, VERISENSE_GSR_PLUS, VERISENSE_IMU,
    VERISENSE_PPG, VERISENSE_PULSE_PLUS,
};
use crate::configure::Setting;
use settings::*;

/// The configuration's length in the driver (OperationalConfigPayload
/// .getPayloadConfigSizeForFwVersion), and the firmware's before its second-generation layout.
pub const LENGTH: usize = 72;
/// The firmware's second-generation layout (OP_CONFIG_SIZE, ASM_definitions.h), which adds
/// bytes 72-91; a field there exists only where the bytes reach it.
pub const LENGTH_SECOND_GENERATION: usize = 92;
/// The first byte of a valid configuration (AbstractPayload.VALID_CONFIG_BYTE); an erased one is
/// 0xFF.
const VALID_CONFIG_BYTE: u8 = 0x5A;

/// The driver's defaults, which its write starts from
/// (OperationalConfigPayload.DEFAULT_OP_CONFIG_BYTES_FW_1_02_70).
const DEFAULTS: [u8; LENGTH] = [
    0x5A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x00, 0x7F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xF4,
    0x18, 0x3C, 0x00, 0x0A, 0x0F, 0x00, 0x18, 0x3C, 0x00, 0x0A, 0x0F, 0x00, 0x18, 0x3C, 0x00, 0x0A,
    0x0F, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x3C, 0x00, 0x0E, 0x00, 0x00, 0x63, 0x28, 0xCC, 0xCC,
    0x1E, 0x00, 0x0A, 0x00, 0x00, 0x00, 0x00, 0x01,
];

// Bytes (OperationalConfigPayload.OP_CONFIG_BYTE_INDEX; ASM_definitions.h, GEN_CFG_0 to
// PPG_PROX_MODE).
/// Accel1, accel2 and gyro on in bits 7-5, Bluetooth 4, USB 3, prioritise long-term flash 2,
/// device enabled 1, recording enabled 0.
const GEN_CFG_0: usize = 1;
/// GSR, PPG green, red and IR, ECG and PPG blue on in bits 7-2, data compression 1-0.
const GEN_CFG_1: usize = 2;
/// The HR PPG channel in bits 7-6, step count on 5, the pending-events scheduler off 4, the
/// low-battery auto-stop off 3, charging voltage on 2, battery on 1, battery type 0
/// (ASM_definitions.h); in the driver, a passkey mode in bits 3-2.
const GEN_CFG_2: usize = 3;
/// The LED mode in bits 1-0, and mag, ambient light, skin temperature and algorithm hub on in
/// bits 2-5 (ASM_definitions.h).
const GEN_CFG_3: usize = 4;
/// LIS2DW12: rate in bits 7-4, mode 3-2, low-power mode 1-0.
const ACCEL1_CFG_0: usize = 5;
/// LIS2DW12: bandwidth in bits 7-6, range 5-4, filtered data type 3, low noise 2.
const ACCEL1_CFG_1: usize = 6;
/// LIS2DW12: high-pass reference mode in bit 1.
const ACCEL1_CFG_2: usize = 7;
/// LIS2DW12: FIFO mode in bits 7-5, FIFO threshold 4-0.
const ACCEL1_CFG_3: usize = 8;
/// LSM6DS3, eight bytes the firmware writes to its registers as they are: the FIFO threshold (12
/// bits), FIFO_CTRL3 and 5, CTRL1_XL, CTRL2_G, CTRL7_G and CTRL8_XL (LSM6DS3/hal_lsm6ds3.c,
/// LSM6DS3_configFifo and LSM6DS3_configAccelAndGyro).
const GYRO_ACCEL2_CFG_0: usize = 10;
/// LSM6DSV: accel rate in bits 3-0 and range 5-4; gyro rate 3-0 and range 7-4; the mag's output
/// rate in bits 1-0 (ASM_definitions.h).
const LSM6DSV_CFG_0: usize = 18;
const LSM6DSV_CFG_1: usize = 19;
const LSM6DSV_CFG_2: usize = 20;
/// Four bytes each, the least significant first.
const START_TIME: usize = 21;
const END_TIME: usize = 25;
/// The inactivity timeout in bits 5-0, resume recording on activity 6 (ASM_definitions.h).
const INACTIVE_TIMEOUT: usize = 29;
const BLE_RETRY_COUNT: usize = 30;
const BLE_TX_POWER: usize = 31;
/// Three pending-event schedules of six bytes: the interval in hours, the wake-up time in minutes
/// (two bytes), the wake-up duration in minutes, the retry interval in minutes (two bytes).
const BLE_DATA_TRANS_WKUP_INT_HRS: usize = 32;
const BLE_STATUS_WKUP_INT_HRS: usize = 38;
const BLE_RTC_SYNC_WKUP_INT_HRS: usize = 44;
/// The ADC's sampling rate (battery, GSR, charging voltage) in bits 5-0.
const ADC_SAMPLE_RATE: usize = 50;
/// The GSR range in bits 2-0, the ADC oversampling 7-4 (ASM_definitions.h).
const ADC_CHANNEL_SETTINGS_1: usize = 51;
const ADAPTIVE_SCHEDULER_INT: usize = 52;
const ADAPTIVE_SCHEDULER_FAILCOUNT_MAX: usize = 54;
const PPG_REC_DUR_SECS: usize = 55;
const PPG_REC_INT_MINS: usize = 57;
/// PPG: sample averaging in bits 7-5.
const PPG_FIFO_CONFIG: usize = 59;
/// PPG: ADC resolution in bits 6-5, sample rate 4-2, pulse width 1-0.
const PPG_MODE_CONFIG2: usize = 60;
/// PPG: the default LED current, the red and IR and the green and blue maxima, the AGC target
/// (61-64), the pilot LED current (66) and four DAC crosstalks (67-70, bits 4-0).
const PPG_MA_DEFAULT: usize = 61;
const PPG_MA_LED_PILOT: usize = 66;
const PPG_DAC1_CROSSTALK: usize = 67;
/// PPG: proximity detection mode in bits 1-0.
const PROX_AGC_MODE: usize = 71;
/// The second-generation block (ASM_definitions.h, LIGHT_GAIN_INDEX to PERSON_GENDER).
const LIGHT_GAIN_INDEX: usize = 72;
const LIGHT_EXPOSURE_INDEX: usize = 73;
const LIGHT_CONFIG: usize = 74;
const LIGHT_SAMPLE_RATE_INDEX: usize = 75;
const SKIN_TEMP_CONFIG: usize = 76;
const ALGO_OP_MODE: usize = 78;
const ALGO_REPORT_MODE_RATE: usize = 79;
const ALGO_CONTROL: usize = 80;
const ALGO_INITIAL_HR: usize = 81;
const LED_AUTO_BRIGHTNESS_CFG: usize = 82;
const LED_MAX_BRIGHTNESS: usize = 83;
const LED_LUX_THRESHOLD: usize = 84;
const PERSON_HEIGHT: usize = 86;
const PERSON_WEIGHT: usize = 88;
const PERSON_AGE: usize = 90;
const PERSON_GENDER: usize = 91;

const fn version(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

// Firmware: the driver's (VerisenseDevice.FW_CHANGES), and the first release with each field in
// the firmware's history (its ticket).
/// The operational configuration as the driver knows it (payload design v7)...
const CCF20_012_4: FirmwareVersion = version(1, 2, 70);
/// ...except in this one (VerisenseDevice.FW_SPECIAL_VERSIONS.V_1_02_071).
const V_1_02_071: FirmwareVersion = version(1, 2, 71);
/// The battery as a sensor (CCF21_010_3).
const CCF21_010_3: FirmwareVersion = version(1, 2, 88);
/// The passkey mode in GEN_CFG_2 (ASM-1793)...
const PASSKEY_IN_OPERATIONAL_CONFIG: FirmwareVersion = version(1, 2, 93);
/// ...until the passkey moved to the production configuration (ASM-1845).
const PASSKEY_IN_PRODUCTION_CONFIG: FirmwareVersion = version(1, 2, 99);
/// The ADC's oversampling in byte 51 (ASM-1957).
const ADC_OVERSAMPLING: FirmwareVersion = version(1, 2, 100);
/// The step count and the HR PPG channel (ASM-2053, ASM-2049).
const STEP_COUNT: FirmwareVersion = version(1, 2, 107);
/// The charging voltage as a channel (ASM-2240).
const VPROG: FirmwareVersion = version(1, 2, 123);
/// The pending-events scheduler's off switch and the inactivity timeout (ASM-2429, ASM-2432).
const INACTIVITY_TIMEOUT: FirmwareVersion = version(1, 4, 8);
/// Second-generation hardware: GEN_CFG_3, the LSM6DSV and the block from byte 72 (the driver's
/// CCF_GEN2 too).
const SECOND_GENERATION: FirmwareVersion = version(2, 0, 4);
/// BLUETOOTH_EN honoured, with the comms interlock, and the long-term-flash bit retired (DEV-806).
const BLUETOOTH_EN: FirmwareVersion = version(2, 0, 7);
/// The low-battery auto-stop's off switch (DEV-366).
const LOW_BATTERY_AUTO_STOP: FirmwareVersion = version(2, 0, 15);
/// The SoftDevice run for USB with Bluetooth off (DEV-1096, main.c, turnOnSoftDeviceForUsbAlone):
/// before it, a device with Bluetooth off could not be reached over USB either.
const USB_WITH_BLUETOOTH_OFF: FirmwareVersion = version(2, 1, 3);

/// Whether the version is a release's: an erased production configuration reports a major of
/// 0xFF.
fn known(firmware: FirmwareVersion) -> bool {
    firmware.major != 0xFF
}

/// The parts whose settings the configuration holds, each a firmware driver.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Lis2dw12,
    Battery,
    Lsm6ds3,
    /// The LSM6DSV, with the LIS2MDL behind its sensor hub.
    Lsm6dsv,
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

/// The driver's sensors in the order of its sensor map, which its rules run in, then the
/// firmware's own.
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
    sensor("mag", GEN_CFG_3, 0x04, &[Part::Lsm6dsv]),
    sensor("ambient_light", GEN_CFG_3, 0x08, &[Part::Light]),
    sensor(
        "skin_temperature",
        GEN_CFG_3,
        0x10,
        &[Part::SkinTemperature],
    ),
    sensor("algo_hub", GEN_CFG_3, 0x20, &[Part::AlgoHub]),
];

/// The ADC's channels, which share its rate.
const ADC_CHANNELS: [&str; 3] = ["vbatt", "gsr", "vprog"];

/// The sensors each sensor conflicts with (SensorDetailsRef.mListOfSensorIdsConflicting): the
/// LIS2DW12 and the LSM6DS3 are never on together, as the firmware has it too (main.c,
/// taskProcessOperationalConfig).
fn conflicts(key: &str) -> &'static [&'static str] {
    match key {
        "accel1" => &["accel2", "gyro"],
        "accel2" | "gyro" => &["accel1"],
        _ => &[],
    }
}

/// What a board and firmware carry, as the firmware decides it (shimmer_boards.c).
#[derive(Clone, Copy)]
struct Board {
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
}

impl Board {
    /// ShimBrd_isSecondGenDesignForHwVersion (shimmer_boards.c): SR61-5/6 and SR68-9/10.
    fn second_generation(&self) -> bool {
        let (id, rev) = (self.hardware.major, self.hardware.minor);
        (id == VERISENSE_IMU && rev >= 5) || (id == VERISENSE_PULSE_PLUS && rev >= 9)
    }

    fn has(&self, part: Part) -> bool {
        let (id, rev, fw) = (self.hardware.major, self.hardware.minor, self.firmware);
        let gen2 = self.second_generation() && fw >= SECOND_GENERATION;
        match part {
            // ShimBrd_isLis2dw12SupportedForHwVersion (shimmer_boards.c); the driver has it on
            // every board.
            Part::Lis2dw12 => {
                matches!(id, VERISENSE_DEV_BRD | VERISENSE_GSR_PLUS | VERISENSE_PPG)
                    || (id == VERISENSE_IMU && rev <= 4)
                    || (id == VERISENSE_PULSE_PLUS && rev <= 8)
            }
            Part::Battery => fw >= CCF21_010_3,
            // ShimBrd_isLsm6ds3SupportedForHwVersion (shimmer_boards.c), by board alone; the
            // driver has it by firmware version.
            Part::Lsm6ds3 => {
                matches!(id, VERISENSE_DEV_BRD | VERISENSE_GSR_PLUS | VERISENSE_PPG)
                    || (id == VERISENSE_IMU && rev <= 4)
            }
            Part::Lsm6dsv | Part::Light => gen2,
            // doesHwSupportMax86xxx: the MAX86150 on a revision-0 dev or PPG board, which the
            // driver keeps on only on the PPG board; the firmware takes it on both
            // (ShimBrd_isMax86xxxSupportedForHwVersion, shimmer_boards.c).
            Part::Max86150 => matches!(id, VERISENSE_DEV_BRD | VERISENSE_PPG) && rev == 0,
            Part::Ppg => {
                (matches!(id, VERISENSE_DEV_BRD | VERISENSE_PPG) && rev >= 1)
                    || id == VERISENSE_PULSE_PLUS
            }
            // The MAX86176 has no blue LED, and the firmware holds the blue channel off on a
            // second-generation board (main.c, taskProcessOperationalConfig).
            Part::PpgBlue => self.has(Part::Ppg) && !self.second_generation(),
            // ShimBrd_isGsrSupportedForHwVersion (shimmer_boards.c), as the driver has it.
            Part::Gsr => {
                id == VERISENSE_GSR_PLUS
                    || (matches!(id, VERISENSE_PULSE_PLUS | VERISENSE_IMU) && rev >= 5)
            }
            // ShimBrd_isMax30002SupportedForHwVersion (shimmer_boards.c).
            Part::Bioz => {
                id == VERISENSE_DEV_BRD || (id == VERISENSE_PULSE_PLUS && (1..=4).contains(&rev))
            }
            // isBatteryChargerLtc4123PresentWithVprogConnected (hal_ltc4123.c).
            Part::Vprog => id == VERISENSE_PULSE_PLUS && rev == 8 && fw >= VPROG,
            // isLsm6dsXOnAndStepCountEnabled (main.c): an LSM6DS3 or LSM6DSV.
            Part::StepCounter => {
                (self.has(Part::Lsm6ds3) || self.has(Part::Lsm6dsv)) && fw >= STEP_COUNT
            }
            // ShimBrd_isIrTempSupportedForHwVersion and ShimBrd_isMax32674CSupportedForHwVersion
            // (shimmer_boards.c).
            Part::SkinTemperature | Part::AlgoHub => gen2 && id == VERISENSE_PULSE_PLUS,
            // ShimBrd_isLedsSupportedForHwVersion (shimmer_boards.c); an SR68-7 has them only
            // in its internal revision 1, which the hardware version does not hold.
            Part::Leds => {
                fw >= SECOND_GENERATION
                    && (matches!(id, VERISENSE_DEV_BRD | VERISENSE_GSR_PLUS)
                        || (id == VERISENSE_IMU && rev >= 5)
                        || (id == VERISENSE_PULSE_PLUS && rev >= 8))
            }
        }
    }

    fn carries(&self, s: &Sensor) -> bool {
        s.parts.iter().any(|&p| self.has(p))
    }

    /// The ADC's rate is in the bytes: the GSR's from the first, the battery's from v1.02.088 (the
    /// driver reads it only from v1.02.088).
    fn adc(&self) -> bool {
        self.has(Part::Gsr) || self.has(Part::Battery)
    }

    /// The firmware has this sensor's enable bit: the driver's always; the charging voltage's, the
    /// step count's and GEN_CFG_3's from the firmware that added them (before them, bits 3-2 of
    /// GEN_CFG_2 were the passkey mode's).
    fn has_bit(&self, s: &Sensor) -> bool {
        match s.key {
            "vprog" => self.firmware >= VPROG,
            "step_count" => self.firmware >= STEP_COUNT,
            _ => s.at != GEN_CFG_3 || self.firmware >= SECOND_GENERATION,
        }
    }
}

/// The sensors a board can turn on, by the library's keys, as the firmware decides
/// (shimmer_boards.c): the LIS2DW12 (`accel1`) on the dev, GSR+ and PPG boards, the
/// first-generation IMU and the Pulse+ to revision 8; the battery (`vbatt`) from firmware
/// v1.02.088; the LSM6DS3 (`gyro`, `accel2`) on the dev, GSR+ and PPG boards and the
/// first-generation IMU, and on a second-generation board from firmware v2.00.004 the LSM6DSV
/// (`gyro`, `accel2`, `mag`), the ambient light (`ambient_light`), and on the Pulse+ the skin
/// temperature (`skin_temperature`) and the algorithm hub (`algo_hub`); the MAX86150 (`ppg_red`,
/// `ppg_ir`, `ecg`) on a revision-0 dev or PPG board, else the PPG (`ppg_red`, `ppg_ir`,
/// `ppg_green`, and `ppg_blue` but on a second-generation board) on the dev and PPG boards and the
/// Pulse+; the GSR (`gsr`) on the GSR+, and the Pulse+ and IMU from revision 5; BioZ (`bioz`) on
/// the dev board and the Pulse+ revisions 1-4; the charging voltage (`vprog`) on a Pulse+ revision
/// 8 from v1.02.123; and the step count (`step_count`) with an LSM6DS3 or LSM6DSV from v1.02.107.
pub fn sensors(hardware: HardwareVersion, firmware: FirmwareVersion) -> Vec<&'static str> {
    let board = Board { hardware, firmware };
    SENSORS
        .iter()
        .filter(|s| board.carries(s))
        .map(|s| s.key)
        .collect()
}

// --- The driver's model --------------------------------------------------------------------------

/// A pending-event schedule (PendingEventSchedule).
#[derive(Clone, Copy)]
struct Schedule {
    interval_hours: u8,
    wakeup_time_minutes: u16,
    wakeup_duration_minutes: u8,
    retry_interval_minutes: u16,
}

/// The configuration as the driver holds it after configBytesParse, each field corrected as its
/// enum's getForConfigValue corrects it where the firmware agrees; a code the firmware defines
/// (a reserved FIFO mode, the LIS2DW12's single conversion) is kept as it is.
#[derive(Clone)]
struct Model {
    /// Each sensor's enable bit (`SENSORS`), as read until a sensor changes.
    on: [bool; SENSORS.len()],
    bluetooth: bool,
    usb: bool,
    prioritise_long_term_flash: bool,
    device: bool,
    recording: bool,
    compression: u8,
    battery_type: u8,
    start_time: u32,
    end_time: u32,
    retries: u8,
    tx_power: u8,
    schedules: [Schedule; 3],
    adaptive_interval: u16,
    adaptive_fail_count: u8,
    ppg_duration: u16,
    ppg_interval: u16,
    /// SensorBattVoltageVerisense's and SensorGSRVerisense's ADC rates: one byte, which the GSR's
    /// is written over.
    adc_rate_battery: u8,
    adc_rate_gsr: u8,
    gsr_range: u8,
    accel1: Lis2dw12,
    imu: Lsm6ds3,
    ppg: Max86916,
}

#[derive(Clone, Copy)]
struct Lis2dw12 {
    rate: u8,
    mode: u8,
    lp_mode: u8,
    range: u8,
    bandwidth: u8,
    filtered_data_type: u8,
    low_noise: u8,
    hp_reference_mode: u8,
    fifo_mode: u8,
    fifo_threshold: u8,
}

/// SensorLIS2DW12.setDefaultConfigForSensor: ±4 g, 25 Hz in high-performance mode, continuous to
/// FIFO with a threshold of 31.
const LIS2DW12_DEFAULTS: Lis2dw12 = Lis2dw12 {
    rate: 3,
    mode: 1,
    lp_mode: 0,
    range: 1,
    bandwidth: 0,
    filtered_data_type: 0,
    low_noise: 0,
    hp_reference_mode: 0,
    fifo_mode: 3,
    fifo_threshold: 31,
};

#[derive(Clone, Copy)]
struct Lsm6ds3 {
    rate: u8,
    fifo_mode: u8,
    fifo_threshold: u16,
    accel_range: u8,
    gyro_range: u8,
    bandwidth: u8,
    accel_decimation: u8,
    gyro_decimation: u8,
    full_scale_125dps: bool,
    high_performance_disabled: bool,
    high_pass_filter: bool,
    high_pass_cut_off: u8,
    high_pass_reset: bool,
    rounding_status: bool,
    timer_pedo_fifo_enable: bool,
    timer_pedo_fifo_drdy: bool,
    lpf2_selection: bool,
    filter_cut_off: u8,
    high_pass_slope_filter: bool,
    low_pass_on_6d: bool,
}

/// SensorLSM6DS3.setDefaultConfigForSensor: 52 Hz, ±4 g, ±500 dps, both in the FIFO undecimated,
/// continuous mode (the FIFO threshold follows from the rate).
const LSM6DS3_DEFAULTS: Lsm6ds3 = Lsm6ds3 {
    rate: 3,
    fifo_mode: 6,
    fifo_threshold: 4056,
    accel_range: 2,
    gyro_range: 1,
    bandwidth: 0,
    accel_decimation: 1,
    gyro_decimation: 1,
    full_scale_125dps: false,
    high_performance_disabled: false,
    high_pass_filter: false,
    high_pass_cut_off: 0,
    high_pass_reset: false,
    rounding_status: false,
    timer_pedo_fifo_enable: false,
    timer_pedo_fifo_drdy: false,
    lpf2_selection: false,
    filter_cut_off: 0,
    high_pass_slope_filter: false,
    low_pass_on_6d: false,
};

#[derive(Clone, Copy)]
struct Max86916 {
    sample_rate: u8,
    pulse_width: u8,
    adc_resolution: u8,
    sample_average: u8,
    proximity_detection_mode: u8,
    /// Bytes 61-64 and 66: the default LED current, the red and IR and green and blue maxima, the
    /// AGC target, and the pilot LED current, which the driver holds but does not write.
    default_current: u8,
    max_current_red_ir: u8,
    max_current_green_blue: u8,
    agc_target_percent: u8,
    pilot_current: u8,
    dac_crosstalk: [u8; 4],
}

/// SensorMAX86916.setDefaultConfigForSensor: 50 Hz, 400 us, 15 bits, no averaging, proximity
/// detection in driver mode; LEDs at 40 mA to at most 204 mA, an AGC target of 30%, the pilot at
/// 10 mA, no crosstalk cancelled (the driver's defaults image holds the same).
const MAX86916_DEFAULTS: Max86916 = Max86916 {
    sample_rate: 0,
    pulse_width: 3,
    adc_resolution: 3,
    sample_average: 0,
    proximity_detection_mode: 1,
    default_current: 40,
    max_current_red_ir: 204,
    max_current_green_blue: 204,
    agc_target_percent: 30,
    pilot_current: 10,
    dac_crosstalk: [0; 4],
};

/// ADC_SAMPLING_RATES.FREQ_51_2_HZ: an ADC channel's rate when it is turned on (OFF, 0, when it is
/// turned off).
const ADC_51_2_HZ: u8 = 23;
/// GSR_RANGE.AUTO_RANGE.
const GSR_AUTO_RANGE: u8 = 4;

fn u16_le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// UtilShimmer.nudgeInteger and nudgeLong: held to 0-`max`.
fn nudge(value: i64, max: i64) -> i64 {
    value.clamp(0, max)
}

/// SensorLIS2DW12.setAccelRateConfigValue: the rate with this code (9 at most) in this mode;
/// power-down puts the LIS2DW12 in low-power mode, its rate's (LIS2DW12_ACCEL_RATE.POWER_DOWN).
/// Departs from the driver: code 2 in high-performance mode is 12.5 Hz, as the firmware has it
/// (hal_lis2dw12.h, lis2dw12SamplingRatesHp), where the driver takes it as power-down.
fn lis2dw12_rate(code: u8, mode: u8) -> (u8, u8) {
    match code.min(9) {
        0 => (0, 0),
        code => (code, mode),
    }
}

impl Model {
    fn read(b: &[u8]) -> Model {
        let schedule = |at: usize| Schedule {
            interval_hours: b[at],
            wakeup_time_minutes: u16_le(b, at + 1),
            wakeup_duration_minutes: b[at + 3],
            retry_interval_minutes: u16_le(b, at + 4),
        };
        let imu = &b[GYRO_ACCEL2_CFG_0..GYRO_ACCEL2_CFG_0 + 8];
        let bit = |byte: u8, shift: u32| (byte >> shift) & 1 == 1;
        // Departs from the driver, which reads three bytes (UINT24): four, as the firmware holds
        // them (ASM_definitions.h, start_time).
        let time = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let mut on = [false; SENSORS.len()];
        for (i, s) in SENSORS.iter().enumerate() {
            on[i] = b[s.at] & s.mask != 0;
        }
        Model {
            on,
            bluetooth: bit(b[GEN_CFG_0], 4),
            usb: bit(b[GEN_CFG_0], 3),
            prioritise_long_term_flash: bit(b[GEN_CFG_0], 2),
            device: bit(b[GEN_CFG_0], 1),
            recording: bit(b[GEN_CFG_0], 0),
            // Departs from the driver, which fails on 3: the code, reserved (the doc, §3.2).
            compression: b[GEN_CFG_1] & 0x03,
            battery_type: b[GEN_CFG_2] & 0x01,
            start_time: time(START_TIME),
            end_time: time(END_TIME),
            retries: b[BLE_RETRY_COUNT],
            // Departs from the driver, which fails on a code its enum lacks, 0xD8 among them: the
            // byte the firmware takes (the doc, §6.2).
            tx_power: b[BLE_TX_POWER],
            schedules: [
                schedule(BLE_DATA_TRANS_WKUP_INT_HRS),
                schedule(BLE_STATUS_WKUP_INT_HRS),
                schedule(BLE_RTC_SYNC_WKUP_INT_HRS),
            ],
            adaptive_interval: u16_le(b, ADAPTIVE_SCHEDULER_INT),
            adaptive_fail_count: b[ADAPTIVE_SCHEDULER_FAILCOUNT_MAX],
            ppg_duration: u16_le(b, PPG_REC_DUR_SECS),
            ppg_interval: u16_le(b, PPG_REC_INT_MINS),
            adc_rate_battery: (b[ADC_SAMPLE_RATE] & 0x3F).min(42),
            adc_rate_gsr: (b[ADC_SAMPLE_RATE] & 0x3F).min(42),
            // Departs from the driver, which reads bits 7-5: bits 2-0, the firmware's
            // (ASM_definitions.h, gsrRangeSetting), as their code.
            gsr_range: b[ADC_CHANNEL_SETTINGS_1] & 0x07,
            accel1: Lis2dw12 {
                // Departs from the driver: the mode as the register holds it (single conversion is
                // 2, 3 reserved; the driver reads both as 1), and the rate as its code in it (the
                // driver reads high-performance code 2, and power-down, in low-power mode).
                rate: (b[ACCEL1_CFG_0] >> 4).min(9),
                mode: (b[ACCEL1_CFG_0] >> 2) & 0x03,
                lp_mode: b[ACCEL1_CFG_0] & 0x03,
                range: (b[ACCEL1_CFG_1] >> 4) & 0x03,
                bandwidth: b[ACCEL1_CFG_1] >> 6,
                filtered_data_type: (b[ACCEL1_CFG_1] >> 3) & 1,
                low_noise: (b[ACCEL1_CFG_1] >> 2) & 1,
                hp_reference_mode: (b[ACCEL1_CFG_2] >> 1) & 1,
                // Departs from the driver, which reads a reserved FIFO mode (2, 5, 7) as 3: the
                // code (the doc, §4.4).
                fifo_mode: b[ACCEL1_CFG_3] >> 5,
                fifo_threshold: b[ACCEL1_CFG_3] & 0x1F,
            },
            imu: Lsm6ds3 {
                // Departs from the driver, which holds the rate to 8: the FIFO's 3.33 and 6.66 kHz
                // (9 and 10) as their codes (the doc, §5.4); beyond them, 8 as the driver has it.
                rate: match (imu[3] >> 3) & 0x0F {
                    r @ 0..=10 => r,
                    _ => 8,
                },
                // Departs from the driver, which fails on 2 and 5 and reads 7 as 6: the code.
                fifo_mode: imu[3] & 0x07,
                fifo_threshold: ((imu[1] & 0x0F) as u16) << 8 | imu[0] as u16,
                accel_range: (imu[4] >> 2) & 0x03,
                gyro_range: (imu[5] >> 2) & 0x03,
                bandwidth: imu[4] & 0x03,
                accel_decimation: imu[2] & 0x07,
                gyro_decimation: (imu[2] >> 3) & 0x07,
                full_scale_125dps: bit(imu[5], 1),
                high_performance_disabled: bit(imu[6], 7),
                high_pass_filter: bit(imu[6], 6),
                high_pass_cut_off: (imu[6] >> 4) & 0x03,
                high_pass_reset: bit(imu[6], 3),
                rounding_status: bit(imu[6], 2),
                timer_pedo_fifo_enable: bit(imu[1], 7),
                timer_pedo_fifo_drdy: bit(imu[1], 6),
                lpf2_selection: bit(imu[7], 7),
                filter_cut_off: (imu[7] >> 5) & 0x03,
                high_pass_slope_filter: bit(imu[7], 2),
                low_pass_on_6d: bit(imu[7], 0),
            },
            ppg: Max86916 {
                sample_rate: (b[PPG_MODE_CONFIG2] >> 2) & 0x07,
                pulse_width: b[PPG_MODE_CONFIG2] & 0x03,
                adc_resolution: (b[PPG_MODE_CONFIG2] >> 5) & 0x03,
                sample_average: (b[PPG_FIFO_CONFIG] >> 5).min(5),
                proximity_detection_mode: (b[PROX_AGC_MODE] & 0x03).min(2),
                default_current: b[PPG_MA_DEFAULT],
                max_current_red_ir: b[PPG_MA_DEFAULT + 1],
                max_current_green_blue: b[PPG_MA_DEFAULT + 2],
                agc_target_percent: b[PPG_MA_DEFAULT + 3],
                pilot_current: b[PPG_MA_LED_PILOT],
                dac_crosstalk: [0, 1, 2, 3].map(|i| b[PPG_DAC1_CROSSTALK + i] & 0x1F),
            },
        }
    }

    fn index(key: &str) -> usize {
        SENSORS.iter().position(|s| s.key == key).unwrap()
    }

    /// The sensor is on: its bit, if the board has it.
    fn on(&self, board: &Board, key: &str) -> bool {
        let i = Model::index(key);
        board.carries(&SENSORS[i]) && self.on[i]
    }

    /// One of the part's sensors is on, so its settings are read and written (the blue channel is
    /// the PPG's).
    fn part_on(&self, board: &Board, part: Part) -> bool {
        let of = |s: &Sensor| {
            s.parts.contains(&part) || (part == Part::Ppg && s.parts.contains(&Part::PpgBlue))
        };
        board.has(part) && SENSORS.iter().any(|s| of(s) && self.on(board, s.key))
    }

    /// SensorLSM6DS3.calculateFifoThreshold, as setFifoSizeInChip takes it (0 is 4056): smaller at
    /// faster rates, and twice as large above 52 Hz with one of accel and gyro on.
    fn derived_fifo_threshold(&self, board: &Board) -> u16 {
        let fth = match self.imu.rate {
            4 => 2028,
            5 => 1014,
            6 => 540,
            7 => 288,
            8 => 150,
            _ => return 4056,
        };
        if self.on(board, "accel2") && self.on(board, "gyro") {
            fth
        } else {
            fth * 2
        }
    }

    /// The ADC's rate as the bytes get it: the battery's, then the GSR's over it.
    fn adc_rate(&self, board: &Board) -> u8 {
        if board.has(Part::Gsr) {
            self.adc_rate_gsr
        } else {
            self.adc_rate_battery
        }
    }

    /// Every field the driver's configBytesGenerate writes, and the enable bits the firmware adds,
    /// as (byte, mask, value): those of a part that is off as the driver's defaults hold them.
    fn fields(&self, board: &Board) -> Vec<(usize, u8, u8)> {
        let mut f: Vec<(usize, u8, u8)> = Vec::new();
        // The enable bits: the GSR's and BioZ's are one bit.
        for s in SENSORS.iter() {
            if !board.has_bit(s) || f.iter().any(|&(at, mask, _)| (at, mask) == (s.at, s.mask)) {
                continue;
            }
            let on = SENSORS
                .iter()
                .enumerate()
                .any(|(j, t)| (t.at, t.mask) == (s.at, s.mask) && self.on[j]);
            f.push((s.at, s.mask, if on { s.mask } else { 0 }));
        }
        f.extend([
            (GEN_CFG_0, 0x10, (self.bluetooth as u8) << 4),
            (GEN_CFG_0, 0x08, (self.usb as u8) << 3),
            (
                GEN_CFG_0,
                0x04,
                (self.prioritise_long_term_flash as u8) << 2,
            ),
            (GEN_CFG_0, 0x02, (self.device as u8) << 1),
            (GEN_CFG_0, 0x01, self.recording as u8),
            (GEN_CFG_1, 0x03, self.compression),
            (GEN_CFG_2, 0x01, self.battery_type),
            (BLE_RETRY_COUNT, 0xFF, self.retries),
            (BLE_TX_POWER, 0xFF, self.tx_power),
            (
                ADAPTIVE_SCHEDULER_FAILCOUNT_MAX,
                0xFF,
                self.adaptive_fail_count,
            ),
        ]);
        let mut bytes = |at: usize, value: &[u8]| {
            for (i, &v) in value.iter().enumerate() {
                f.push((at + i, 0xFF, v));
            }
        };
        bytes(START_TIME, &self.start_time.to_le_bytes());
        bytes(END_TIME, &self.end_time.to_le_bytes());
        let schedules = [
            BLE_DATA_TRANS_WKUP_INT_HRS,
            BLE_STATUS_WKUP_INT_HRS,
            BLE_RTC_SYNC_WKUP_INT_HRS,
        ];
        for (s, at) in self.schedules.iter().zip(schedules) {
            let [t0, t1] = s.wakeup_time_minutes.to_le_bytes();
            let [r0, r1] = s.retry_interval_minutes.to_le_bytes();
            bytes(
                at,
                &[s.interval_hours, t0, t1, s.wakeup_duration_minutes, r0, r1],
            );
        }
        bytes(
            ADAPTIVE_SCHEDULER_INT,
            &self.adaptive_interval.to_le_bytes(),
        );
        bytes(PPG_REC_DUR_SECS, &self.ppg_duration.to_le_bytes());
        bytes(PPG_REC_INT_MINS, &self.ppg_interval.to_le_bytes());

        if board.adc() {
            f.push((ADC_SAMPLE_RATE, 0x3F, self.adc_rate(board)));
            if board.has(Part::Gsr) {
                f.push((ADC_CHANNEL_SETTINGS_1, 0x07, self.gsr_range));
            }
        }

        let mut part = |on: bool, fields: &[(usize, u8, u8)]| {
            for &(at, mask, value) in fields {
                let value = if on { value } else { DEFAULTS[at] & mask };
                f.push((at, mask, value));
            }
        };
        if board.has(Part::Lis2dw12) {
            let a = &self.accel1;
            part(
                self.part_on(board, Part::Lis2dw12),
                &[
                    (ACCEL1_CFG_0, 0xF0, a.rate << 4),
                    (ACCEL1_CFG_0, 0x0C, a.mode << 2),
                    (ACCEL1_CFG_0, 0x03, a.lp_mode),
                    (ACCEL1_CFG_1, 0xC0, a.bandwidth << 6),
                    (ACCEL1_CFG_1, 0x30, a.range << 4),
                    (ACCEL1_CFG_1, 0x08, a.filtered_data_type << 3),
                    (ACCEL1_CFG_1, 0x04, a.low_noise << 2),
                    (ACCEL1_CFG_2, 0x02, a.hp_reference_mode << 1),
                    (ACCEL1_CFG_3, 0xE0, a.fifo_mode << 5),
                    (ACCEL1_CFG_3, 0x1F, a.fifo_threshold),
                ],
            );
        }
        if board.has(Part::Lsm6ds3) {
            let m = &self.imu;
            let fth = m.fifo_threshold;
            let at = |i: usize| GYRO_ACCEL2_CFG_0 + i;
            part(
                self.part_on(board, Part::Lsm6ds3),
                &[
                    (at(0), 0xFF, fth as u8),
                    (at(1), 0x0F, (fth >> 8) as u8 & 0x0F),
                    (at(1), 0x80, (m.timer_pedo_fifo_enable as u8) << 7),
                    (at(1), 0x40, (m.timer_pedo_fifo_drdy as u8) << 6),
                    (at(2), 0x07, m.accel_decimation),
                    (at(2), 0x38, m.gyro_decimation << 3),
                    (at(3), 0x78, m.rate << 3),
                    (at(3), 0x07, m.fifo_mode),
                    (at(4), 0xF0, m.rate << 4),
                    (at(4), 0x0C, m.accel_range << 2),
                    (at(4), 0x03, m.bandwidth),
                    (at(5), 0xF0, m.rate << 4),
                    (at(5), 0x0C, m.gyro_range << 2),
                    (at(5), 0x02, (m.full_scale_125dps as u8) << 1),
                    (at(6), 0x80, (m.high_performance_disabled as u8) << 7),
                    (at(6), 0x40, (m.high_pass_filter as u8) << 6),
                    (at(6), 0x30, m.high_pass_cut_off << 4),
                    (at(6), 0x08, (m.high_pass_reset as u8) << 3),
                    (at(6), 0x04, (m.rounding_status as u8) << 2),
                    (at(7), 0x80, (m.lpf2_selection as u8) << 7),
                    (at(7), 0x60, m.filter_cut_off << 5),
                    (at(7), 0x04, (m.high_pass_slope_filter as u8) << 2),
                    (at(7), 0x01, m.low_pass_on_6d as u8),
                ],
            );
        }
        if board.has(Part::Ppg) {
            let p = &self.ppg;
            let dac = |i: usize| (PPG_DAC1_CROSSTALK + i, 0x1F, p.dac_crosstalk[i]);
            part(
                self.part_on(board, Part::Ppg),
                &[
                    (PPG_MODE_CONFIG2, 0x03, p.pulse_width),
                    (PPG_MODE_CONFIG2, 0x1C, p.sample_rate << 2),
                    (PPG_MODE_CONFIG2, 0x60, p.adc_resolution << 5),
                    (PPG_FIFO_CONFIG, 0xE0, p.sample_average << 5),
                    (PROX_AGC_MODE, 0x03, p.proximity_detection_mode),
                    (PPG_MA_DEFAULT, 0xFF, p.default_current),
                    (PPG_MA_DEFAULT + 1, 0xFF, p.max_current_red_ir),
                    (PPG_MA_DEFAULT + 2, 0xFF, p.max_current_green_blue),
                    (PPG_MA_DEFAULT + 3, 0xFF, p.agc_target_percent),
                    (PPG_MA_LED_PILOT, 0xFF, p.pilot_current),
                    dac(0),
                    dac(1),
                    dac(2),
                    dac(3),
                ],
            );
        }
        f
    }
}

/// The defaults a sensor's class sets when the sensor is turned on or off
/// (setDefaultConfigForSensor): its part's settings, whichever of the part's sensors it is. The
/// firmware's own sensors have none.
fn apply_defaults(m: &mut Model, board: &Board, key: &str, on: bool) {
    let adc = if on { ADC_51_2_HZ } else { 0 };
    match key {
        "accel1" => m.accel1 = LIS2DW12_DEFAULTS,
        "accel2" | "gyro" if board.has(Part::Lsm6ds3) => m.imu = LSM6DS3_DEFAULTS,
        "ppg_red" | "ppg_ir" | "ppg_green" | "ppg_blue" if board.has(Part::Ppg) => {
            m.ppg = MAX86916_DEFAULTS
        }
        "vbatt" => m.adc_rate_battery = adc,
        "gsr" => {
            m.adc_rate_gsr = adc;
            m.gsr_range = GSR_AUTO_RANGE;
        }
        _ => {}
    }
}

// --- The firmware's fields the driver does not model ---------------------------------------------

/// A setting the driver does not model, read and written straight from the bytes: `bytes` bytes
/// from `at`, the least significant first, of which the bits `mask` << `shift`.
struct Field {
    at: usize,
    shift: u32,
    mask: u16,
    bytes: usize,
}

const fn field(at: usize, shift: u32, mask: u16) -> Field {
    Field {
        at,
        shift,
        mask,
        bytes: 1,
    }
}

const fn field16(at: usize) -> Field {
    Field {
        at,
        shift: 0,
        mask: 0xFFFF,
        bytes: 2,
    }
}

/// Where each firmware-only setting lives (ASM_definitions.h, gOPERBytes).
fn firmware_field(key: &str) -> Option<Field> {
    Some(match key {
        "passkey_mode" => field(GEN_CFG_2, 2, 0x03),
        "hr_ppg_channel" => field(GEN_CFG_2, 6, 0x03),
        "pending_events_scheduler_disabled" => field(GEN_CFG_2, 4, 0x01),
        "low_battery_auto_stop_disabled" => field(GEN_CFG_2, 3, 0x01),
        "led_mode" => field(GEN_CFG_3, 0, 0x03),
        "lsm6dsv_accel_rate" => field(LSM6DSV_CFG_0, 0, 0x0F),
        "lsm6dsv_accel_range" => field(LSM6DSV_CFG_0, 4, 0x03),
        "lsm6dsv_gyro_rate" => field(LSM6DSV_CFG_1, 0, 0x0F),
        "lsm6dsv_gyro_range" => field(LSM6DSV_CFG_1, 4, 0x0F),
        "mag_rate" => field(LSM6DSV_CFG_2, 0, 0x03),
        "inactive_timeout_minutes" => field(INACTIVE_TIMEOUT, 0, 0x3F),
        "resume_recording_on_activity" => field(INACTIVE_TIMEOUT, 6, 0x01),
        "adc_oversampling_rate" => field(ADC_CHANNEL_SETTINGS_1, 4, 0x0F),
        "light_gain" => field(LIGHT_GAIN_INDEX, 0, 0xFF),
        "light_exposure" => field(LIGHT_EXPOSURE_INDEX, 0, 0xFF),
        "light_dark_channel" => field(LIGHT_CONFIG, 1, 0x01),
        "light_sample_rate" => field(LIGHT_SAMPLE_RATE_INDEX, 0, 0xFF),
        "skin_temperature_measurement" => field(SKIN_TEMP_CONFIG, 0, 0x01),
        "skin_temperature_refresh_rate" => field(SKIN_TEMP_CONFIG, 1, 0x07),
        "algo_operating_mode" => field(ALGO_OP_MODE, 0, 0xFF),
        "algo_report_mode" => field(ALGO_REPORT_MODE_RATE, 0, 0x03),
        "algo_report_period" => field(ALGO_REPORT_MODE_RATE, 2, 0x3F),
        "algo_afe_enabled" => field(ALGO_CONTROL, 0, 0x01),
        "algo_scd_enabled" => field(ALGO_CONTROL, 1, 0x01),
        "algo_auto_pd_current" => field(ALGO_CONTROL, 2, 0x01),
        "algo_initial_hr" => field(ALGO_INITIAL_HR, 0, 0xFF),
        "led_auto_brightness" => field(LED_AUTO_BRIGHTNESS_CFG, 0, 0x01),
        "led_max_brightness" => field(LED_MAX_BRIGHTNESS, 0, 0xFF),
        "led_lux_threshold" => field16(LED_LUX_THRESHOLD),
        "person_height_cm" => field16(PERSON_HEIGHT),
        "person_weight_kg" => field16(PERSON_WEIGHT),
        "person_age" => field(PERSON_AGE, 0, 0xFF),
        "person_gender" => field(PERSON_GENDER, 0, 0xFF),
        _ => return None,
    })
}

impl Field {
    fn get(&self, b: &[u8]) -> i64 {
        let raw = if self.bytes == 2 {
            u16_le(b, self.at)
        } else {
            b[self.at] as u16
        };
        ((raw >> self.shift) & self.mask) as i64
    }

    fn set(&self, b: &mut [u8], value: i64) {
        let value = nudge(value, self.mask as i64) as u16;
        if self.bytes == 2 {
            b[self.at..self.at + 2].copy_from_slice(&value.to_le_bytes());
        } else {
            let mask = (self.mask as u8) << self.shift;
            b[self.at] = (b[self.at] & !mask) | ((value as u8) << self.shift);
        }
    }
}

/// A pending-event schedule's setting: which schedule, and which of its four parts.
fn schedule_key(key: &str) -> Option<(usize, usize)> {
    SCHEDULES.iter().enumerate().find_map(|(i, parts)| {
        parts
            .iter()
            .position(|s| s.key == key)
            .map(|part| (i, part))
    })
}

// --- The configuration ---------------------------------------------------------------------------

/// A Verisense's operational configuration under edit (see the module's documentation).
#[derive(Debug, Clone)]
pub struct OperationalConfig {
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
    bytes: Vec<u8>,
}

impl OperationalConfig {
    /// The operational configuration a Verisense holds, with the board and firmware its
    /// production configuration gives. None for firmware without one as the driver knows it
    /// (before v1.02.070, and v1.02.071: getPayloadConfigSizeForFwVersion), a board that is not a
    /// Verisense's (61-64, 68), fewer than 72 bytes, or bytes that are not a configuration
    /// (OperationalConfigPayload.parsePayloadContents: the first byte 0x5A; an erased one is
    /// 0xFF). Bytes past those the library knows are kept as they are.
    pub fn new(hardware: HardwareVersion, firmware: FirmwareVersion, bytes: &[u8]) -> Option<Self> {
        let verisense = matches!(
            hardware.major,
            VERISENSE_IMU
                | VERISENSE_GSR_PLUS
                | VERISENSE_PPG
                | VERISENSE_DEV_BRD
                | VERISENSE_PULSE_PLUS
        );
        if !verisense
            || firmware < CCF20_012_4
            || firmware == V_1_02_071
            || bytes.len() < LENGTH
            || bytes[0] != VALID_CONFIG_BYTE
        {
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

    fn board(&self) -> Board {
        Board {
            hardware: self.hardware,
            firmware: self.firmware,
        }
    }

    fn model(&self) -> Model {
        Model::read(&self.bytes)
    }

    /// Writes each field whose value `model` changed from `before`'s, as the driver writes it.
    fn write(&mut self, before: &Model, model: &Model) {
        let board = self.board();
        let old = before.fields(&board);
        for ((at, mask, value), (_, _, was)) in model.fields(&board).into_iter().zip(old) {
            if value != was {
                self.bytes[at] = (self.bytes[at] & !mask) | value;
            }
        }
    }

    /// The bytes hold `at`: the second-generation block is there only in its layout.
    fn reaches(&self, at: usize) -> bool {
        at < self.bytes.len()
    }

    // --- Sensors ---------------------------------------------------------------------------------

    /// The sensors this board can turn on (`sensors`).
    pub fn sensors(&self) -> Vec<&'static str> {
        sensors(self.hardware, self.firmware)
    }

    /// Whether the sensor is on, by its enable bit; None for a sensor this board does not have.
    pub fn sensor_enabled(&self, key: &str) -> Option<bool> {
        if !self.sensors().contains(&key) {
            return None;
        }
        Some(self.model().on(&self.board(), key))
    }

    /// Turns a sensor on or off as the driver's setSensorEnabledState does. Either way the sensors
    /// it conflicts with go off (the LIS2DW12 and the LSM6DS3 are never on together), each with its
    /// defaults; the sensor's part takes its defaults (setDefaultConfigForSensor): the LIS2DW12's,
    /// the LSM6DS3's or the PPG's settings, or a battery's or GSR's ADC rate (51.2 Hz on, off off)
    /// and the GSR range (auto); and every enable bit the firmware has is written again from the
    /// sensors the board has, so a bit for one it lacks goes. A part left with nothing on has its
    /// fields put back to the driver's defaults, and the LSM6DS3's FIFO threshold follows its rate
    /// and channels. The ADC's rate is one for all its channels, so, departing from the driver, a
    /// channel turned on with the ADC off sets 51.2 Hz, and one turned off leaves the rate while
    /// another is on. Ok holds one plain note for each other change the rules made. Refused for a
    /// sensor this board does not have.
    pub fn set_sensor_enabled(&mut self, key: &str, on: bool) -> Result<Vec<String>, String> {
        if !self.sensors().contains(&key) {
            return Err(format!("this board has no sensor {}", key));
        }
        let board = self.board();
        let before = self.model();
        let settings: Vec<(&'static str, Option<i64>)> = self
            .settings()
            .iter()
            .map(|s| (s.key, self.get(s.key)))
            .collect();

        let mut model = before.clone();
        let mut state: Vec<bool> = SENSORS.iter().map(|s| model.on(&board, s.key)).collect();
        let mut why = vec![""; SENSORS.len()];
        state[Model::index(key)] = on;
        // sensorMapConflictCheckandCorrect: the conflicts, each off with its defaults.
        for &c in conflicts(key) {
            if board.carries(&SENSORS[Model::index(c)]) {
                state[Model::index(c)] = false;
                why[Model::index(c)] = "conflicts";
                apply_defaults(&mut model, &board, c, false);
            }
        }
        apply_defaults(&mut model, &board, key, on);
        // refreshEnabledSensorsFromSensorMap: every enable bit from the board's sensors.
        for (i, s) in SENSORS.iter().enumerate() {
            model.on[i] = state[i] && board.carries(s);
        }
        // The ADC's one rate (hal_adc.c, isAnAdcChannelEnabled): departs from the driver where it
        // would leave a channel on with the ADC off.
        let adc_on = ADC_CHANNELS.iter().any(|&k| model.on(&board, k));
        if ADC_CHANNELS.contains(&key) {
            if on && model.adc_rate(&board) == 0 {
                model.adc_rate_battery = ADC_51_2_HZ;
                model.adc_rate_gsr = ADC_51_2_HZ;
            } else if !on && adc_on {
                model.adc_rate_battery = before.adc_rate_battery;
                model.adc_rate_gsr = before.adc_rate_gsr;
            }
        }
        // The LSM6DS3's FIFO threshold follows its channels (updateFifoSizeInChip).
        let imu = |m: &Model| (m.on(&board, "accel2"), m.on(&board, "gyro"));
        if board.has(Part::Lsm6ds3) && (imu(&model) != imu(&before) || conflicts(key) == ["accel1"])
        {
            model.imu.fifo_threshold = model.derived_fifo_threshold(&board);
        }
        self.write(&before, &model);

        let mut notes = Vec::new();
        for (i, s) in SENSORS.iter().enumerate() {
            if s.key == key || before.on(&board, s.key) == state[i] || !board.carries(s) {
                continue;
            }
            let now = if state[i] { "on" } else { "off" };
            notes.push(match why[i] {
                "conflicts" => format!("{} turned {}: it conflicts with {}", s.key, now, key),
                _ => format!("{} turned {}", s.key, now),
            });
        }
        for (k, value) in settings {
            let now = self.get(k);
            if let (true, Some(v)) = (now != value, now) {
                notes.push(format!("{} set to {}", k, v));
            }
        }
        Ok(notes)
    }

    // --- Settings --------------------------------------------------------------------------------

    /// The settings this configuration has: the configuration's own, each from the firmware that
    /// has it; the ADC's where the board has one; a part's while one of its sensors is on (the
    /// LIS2DW12's, the LSM6DS3's, the LSM6DSV's, the PPG's, and the second generation's from byte
    /// 72, where the bytes reach them); and the LEDs'. The LIS2DW12's rate offers its mode's rates,
    /// and the LSM6DS3's filter cut-off the filter LPF2 selects.
    pub fn settings(&self) -> Vec<&'static Setting> {
        let board = self.board();
        let model = self.model();
        let fw = self.firmware;
        let mut settings: Vec<&'static Setting> = vec![&BLUETOOTH_ENABLED, &USB_ENABLED];
        // Departs from the driver: the passkey mode and the long-term-flash bit only where the
        // firmware has them.
        if fw < BLUETOOTH_EN {
            settings.push(&PRIORITISE_LONG_TERM_FLASH);
        }
        settings.extend([&DEVICE_ENABLED, &RECORDING_ENABLED, &DATA_COMPRESSION_MODE]);
        if (PASSKEY_IN_OPERATIONAL_CONFIG..PASSKEY_IN_PRODUCTION_CONFIG).contains(&fw) {
            settings.push(&PASSKEY_MODE);
        }
        settings.extend([
            &BATTERY_TYPE,
            &RECORDING_START_TIME,
            &RECORDING_END_TIME,
            &BLE_CONNECTION_RETRIES_PER_DAY,
            &BLE_TX_POWER_SETTING,
        ]);
        settings.extend(SCHEDULES.iter().flatten());
        settings.extend([
            &ADAPTIVE_SCHEDULER_INTERVAL,
            &ADAPTIVE_SCHEDULER_FAIL_COUNT,
            &PPG_RECORDING_DURATION,
            &PPG_RECORDING_INTERVAL,
        ]);
        if fw >= STEP_COUNT && (board.has(Part::Ppg) || board.has(Part::Max86150)) {
            settings.push(&HR_PPG_CHANNEL);
        }
        if fw >= INACTIVITY_TIMEOUT {
            settings.extend([
                &PENDING_EVENTS_SCHEDULER_DISABLED,
                &INACTIVE_TIMEOUT_MINUTES,
                &RESUME_RECORDING_ON_ACTIVITY,
            ]);
        }
        if fw >= LOW_BATTERY_AUTO_STOP {
            settings.push(&LOW_BATTERY_AUTO_STOP_DISABLED);
        }
        if board.has(Part::Leds) {
            settings.push(&LED_MODE);
            if board.has(Part::Light) && self.reaches(LED_LUX_THRESHOLD + 1) {
                settings.extend([
                    &LED_AUTO_BRIGHTNESS,
                    &LED_MAX_BRIGHTNESS_SETTING,
                    &LED_LUX_THRESHOLD_SETTING,
                ]);
            }
        }
        if board.adc() {
            settings.push(&ADC_SAMPLING_RATE);
            if fw >= ADC_OVERSAMPLING {
                settings.push(&ADC_OVERSAMPLING_RATE);
            }
            if board.has(Part::Gsr) {
                settings.push(&GSR_RANGE);
            }
        }
        if model.part_on(&board, Part::Lis2dw12) {
            settings.extend([
                &ACCEL1_RANGE,
                if model.accel1.mode == 1 {
                    &ACCEL1_RATE
                } else {
                    &ACCEL1_RATE_LOW_POWER
                },
                &ACCEL1_MODE,
                &ACCEL1_LP_MODE,
                &ACCEL1_BANDWIDTH,
                &ACCEL1_FILTERED_DATA_TYPE,
                &ACCEL1_LOW_NOISE,
                &ACCEL1_HP_REFERENCE_MODE,
                &ACCEL1_FIFO_MODE,
                &ACCEL1_FIFO_THRESHOLD,
            ]);
        }
        if model.part_on(&board, Part::Lsm6ds3) {
            settings.extend([
                &ACCEL2_GYRO_RATE,
                &ACCEL2_RANGE,
                &GYRO_RANGE,
                &ACCEL2_FIFO_DECIMATION,
                &GYRO_FIFO_DECIMATION,
                &ACCEL2_GYRO_FIFO_MODE,
                &ACCEL2_GYRO_FIFO_THRESHOLD,
                &ACCEL2_BANDWIDTH,
                &GYRO_FULL_SCALE_125DPS,
                &GYRO_HIGH_PERFORMANCE_DISABLED,
                &GYRO_HIGH_PASS_FILTER,
                &GYRO_HIGH_PASS_CUT_OFF,
                &GYRO_HIGH_PASS_RESET,
                &ROUNDING_STATUS,
                &TIMER_PEDO_FIFO_ENABLE,
                &TIMER_PEDO_FIFO_DRDY,
                &ACCEL2_LPF2_SELECTION,
                if model.imu.lpf2_selection {
                    &ACCEL2_FILTER_CUT_OFF_LOW_PASS
                } else {
                    &ACCEL2_FILTER_CUT_OFF
                },
                &ACCEL2_HIGH_PASS_SLOPE_FILTER,
                &ACCEL2_LOW_PASS_ON_6D,
            ]);
        }
        if board.has(Part::Lsm6dsv) {
            if model.on(&board, "accel2") {
                settings.extend([&LSM6DSV_ACCEL_RATE, &LSM6DSV_ACCEL_RANGE]);
            }
            if model.on(&board, "gyro") {
                settings.extend([&LSM6DSV_GYRO_RATE, &LSM6DSV_GYRO_RANGE]);
            }
            if model.on(&board, "mag") {
                settings.push(&MAG_RATE);
            }
        }
        if model.part_on(&board, Part::Ppg) {
            settings.extend([
                &PPG_SAMPLE_RATE,
                &PPG_PULSE_WIDTH,
                &PPG_ADC_RESOLUTION,
                &PPG_SAMPLE_AVERAGE,
                &PPG_PROXIMITY_DETECTION_MODE,
                &PPG_LED_DEFAULT_CURRENT,
                &PPG_LED_MAX_CURRENT_RED_IR,
                &PPG_LED_MAX_CURRENT_GREEN_BLUE,
                &PPG_AGC_TARGET_PERCENT,
                &PPG_LED_PILOT_CURRENT,
            ]);
            settings.extend(PPG_DAC_CROSSTALK.iter());
        }
        if model.on(&board, "ambient_light") && self.reaches(LIGHT_SAMPLE_RATE_INDEX) {
            settings.extend([
                &LIGHT_GAIN,
                &LIGHT_EXPOSURE,
                &LIGHT_DARK_CHANNEL,
                &LIGHT_SAMPLE_RATE,
            ]);
        }
        if model.on(&board, "skin_temperature") && self.reaches(SKIN_TEMP_CONFIG) {
            settings.extend([
                &SKIN_TEMPERATURE_MEASUREMENT,
                &SKIN_TEMPERATURE_REFRESH_RATE,
            ]);
        }
        if model.on(&board, "algo_hub") && self.reaches(ALGO_INITIAL_HR) {
            settings.extend([
                &ALGO_OPERATING_MODE,
                &ALGO_REPORT_MODE,
                &ALGO_REPORT_PERIOD,
                &ALGO_AFE_ENABLED,
                &ALGO_SCD_ENABLED,
                &ALGO_AUTO_PD_CURRENT,
                &ALGO_INITIAL_HR_SETTING,
            ]);
            if self.reaches(PERSON_GENDER) {
                settings.extend([
                    &PERSON_HEIGHT_CM,
                    &PERSON_WEIGHT_KG,
                    &PERSON_AGE_SETTING,
                    &PERSON_GENDER_SETTING,
                ]);
            }
        }
        settings
    }

    fn setting(&self, key: &str) -> Option<&'static Setting> {
        self.settings().into_iter().find(|s| s.key == key)
    }

    /// A setting's value as the bytes hold it: an option's code, or the number. None if this
    /// configuration has no such setting. Read as the driver reads it where the firmware agrees:
    /// otherwise a code the firmware defines is itself (a reserved FIFO mode, a TX power or
    /// compression mode the driver lacks, the LIS2DW12's single conversion), the times are four
    /// bytes and the retries per day unsigned. The ADC's oversampling past 256x reads as 64x, as
    /// the firmware takes it (main.c, taskProcessOperationalConfig).
    pub fn get(&self, key: &str) -> Option<i64> {
        self.setting(key)?;
        if let Some(f) = firmware_field(key) {
            let value = f.get(&self.bytes);
            return Some(match key {
                "adc_oversampling_rate" if value > 8 => 6,
                _ => value,
            });
        }
        let m = self.model();
        if let Some((s, part)) = schedule_key(key) {
            let s = &m.schedules[s];
            return Some(match part {
                0 => s.interval_hours as i64,
                1 => s.wakeup_time_minutes as i64,
                2 => s.wakeup_duration_minutes as i64,
                _ => s.retry_interval_minutes as i64,
            });
        }
        if let Some(i) = PPG_DAC_CROSSTALK.iter().position(|s| s.key == key) {
            return Some(m.ppg.dac_crosstalk[i] as i64);
        }
        let (a, imu, ppg) = (&m.accel1, &m.imu, &m.ppg);
        Some(match key {
            "bluetooth_enabled" => m.bluetooth as i64,
            "usb_enabled" => m.usb as i64,
            "prioritise_long_term_flash" => m.prioritise_long_term_flash as i64,
            "device_enabled" => m.device as i64,
            "recording_enabled" => m.recording as i64,
            "data_compression_mode" => m.compression as i64,
            "battery_type" => m.battery_type as i64,
            "recording_start_time" => m.start_time as i64,
            "recording_end_time" => m.end_time as i64,
            // Departs from the driver, which reads a signed byte: unsigned, as the firmware holds
            // it (ASM_definitions.h, connectionTriesPerDay).
            "ble_connection_retries_per_day" => m.retries as i64,
            "ble_tx_power" => m.tx_power as i64,
            "adaptive_scheduler_interval" => m.adaptive_interval as i64,
            "adaptive_scheduler_fail_count" => m.adaptive_fail_count as i64,
            "ppg_recording_duration_seconds" => m.ppg_duration as i64,
            "ppg_recording_interval_minutes" => m.ppg_interval as i64,
            "adc_sampling_rate" => m.adc_rate(&self.board()) as i64,
            "gsr_range" => m.gsr_range as i64,
            "accel1_range" => a.range as i64,
            "accel1_rate" => a.rate as i64,
            "accel1_mode" => a.mode as i64,
            "accel1_lp_mode" => a.lp_mode as i64,
            "accel1_bandwidth" => a.bandwidth as i64,
            "accel1_filtered_data_type" => a.filtered_data_type as i64,
            "accel1_low_noise" => a.low_noise as i64,
            "accel1_hp_reference_mode" => a.hp_reference_mode as i64,
            "accel1_fifo_mode" => a.fifo_mode as i64,
            "accel1_fifo_threshold" => a.fifo_threshold as i64,
            "accel2_gyro_rate" => imu.rate as i64,
            "accel2_range" => imu.accel_range as i64,
            "gyro_range" => imu.gyro_range as i64,
            "accel2_fifo_decimation" => imu.accel_decimation as i64,
            "gyro_fifo_decimation" => imu.gyro_decimation as i64,
            "accel2_gyro_fifo_mode" => imu.fifo_mode as i64,
            "accel2_gyro_fifo_threshold" => imu.fifo_threshold as i64,
            "accel2_bandwidth" => imu.bandwidth as i64,
            "gyro_full_scale_125dps" => imu.full_scale_125dps as i64,
            "gyro_high_performance_disabled" => imu.high_performance_disabled as i64,
            "gyro_high_pass_filter" => imu.high_pass_filter as i64,
            "gyro_high_pass_cut_off" => imu.high_pass_cut_off as i64,
            "gyro_high_pass_reset" => imu.high_pass_reset as i64,
            "rounding_status" => imu.rounding_status as i64,
            "timer_pedo_fifo_enable" => imu.timer_pedo_fifo_enable as i64,
            "timer_pedo_fifo_drdy" => imu.timer_pedo_fifo_drdy as i64,
            "accel2_lpf2_selection" => imu.lpf2_selection as i64,
            "accel2_filter_cut_off" => imu.filter_cut_off as i64,
            "accel2_high_pass_slope_filter" => imu.high_pass_slope_filter as i64,
            "accel2_low_pass_on_6d" => imu.low_pass_on_6d as i64,
            "ppg_sample_rate" => ppg.sample_rate as i64,
            "ppg_pulse_width" => ppg.pulse_width as i64,
            "ppg_adc_resolution" => ppg.adc_resolution as i64,
            "ppg_sample_average" => ppg.sample_average as i64,
            "ppg_proximity_detection_mode" => ppg.proximity_detection_mode as i64,
            "ppg_led_default_current" => ppg.default_current as i64,
            "ppg_led_max_current_red_ir" => ppg.max_current_red_ir as i64,
            "ppg_led_max_current_green_blue" => ppg.max_current_green_blue as i64,
            "ppg_agc_target_percent" => ppg.agc_target_percent as i64,
            "ppg_led_pilot_current" => ppg.pilot_current as i64,
            _ => return None,
        })
    }

    /// Sets a setting as the driver's setter sets it, side effects included, or as the firmware
    /// lays out a field the driver does not model. Refused, with why, for a setting this
    /// configuration does not have, or a value that is not one of its options. A number is held to
    /// its field, as the driver's setter holds it (UtilShimmer.nudgeInteger and nudgeLong; the
    /// PPG's currents to 204 mA, its AGC target to 100% and its crosstalks to 31), or the
    /// firmware's field. The LIS2DW12's rate takes a code of either mode: power-down puts it in
    /// low-power mode, as the driver's setAccelRate does. The ADC's sampling rate is the battery's
    /// and the GSR's both, one byte. The LSM6DS3's FIFO threshold follows a new rate, as the driver
    /// derives it (calculateFifoThreshold); the filter cut-off keeps its code when LPF2 is turned
    /// on or off.
    ///
    /// Bluetooth and USB are kept as the firmware keeps them, which the driver does not do, and Ok
    /// holds a note for each: never both off, both turned on instead (the firmware's comms
    /// interlock, enforceCommsChannelInterlock in main.c), and Bluetooth kept on before firmware
    /// v2.01.003, which could not be reached over USB with it off (DEV-1096), or where the version
    /// is not known.
    pub fn set(&mut self, key: &str, value: i64) -> Result<Vec<String>, String> {
        let setting = self
            .setting(key)
            .ok_or_else(|| format!("no setting {}", key))?;
        let takes = setting.options.iter().any(|&(o, _)| o == value)
            || (key == "accel1_rate" && (0..=9).contains(&value));
        if !setting.options.is_empty() && !takes {
            return Err(format!("{} does not take {}", key, value));
        }
        if let Some(f) = firmware_field(key) {
            f.set(&mut self.bytes, value);
            return Ok(Vec::new());
        }
        let board = self.board();
        let before = self.model();
        let mut m = before.clone();
        let (byte, half) = (nudge(value, 0xFF) as u8, nudge(value, 0xFFFF) as u16);
        let on = value == 1;
        let mut notes = Vec::new();
        if let Some((s, part)) = schedule_key(key) {
            let s = &mut m.schedules[s];
            match part {
                0 => s.interval_hours = byte,
                1 => s.wakeup_time_minutes = half,
                2 => s.wakeup_duration_minutes = byte,
                _ => s.retry_interval_minutes = half,
            }
        } else if let Some(i) = PPG_DAC_CROSSTALK.iter().position(|s| s.key == key) {
            m.ppg.dac_crosstalk[i] = nudge(value, 31) as u8;
        } else {
            let (a, imu, ppg) = (&mut m.accel1, &mut m.imu, &mut m.ppg);
            let current = nudge(value, 204) as u8;
            match key {
                "bluetooth_enabled" => m.bluetooth = on,
                "usb_enabled" => m.usb = on,
                "prioritise_long_term_flash" => m.prioritise_long_term_flash = on,
                "device_enabled" => m.device = on,
                "recording_enabled" => m.recording = on,
                "data_compression_mode" => m.compression = byte,
                "battery_type" => m.battery_type = byte,
                "recording_start_time" => m.start_time = nudge(value, u32::MAX as i64) as u32,
                "recording_end_time" => m.end_time = nudge(value, u32::MAX as i64) as u32,
                "ble_connection_retries_per_day" => m.retries = byte,
                "ble_tx_power" => m.tx_power = byte,
                "adaptive_scheduler_interval" => m.adaptive_interval = half,
                "adaptive_scheduler_fail_count" => m.adaptive_fail_count = byte,
                "ppg_recording_duration_seconds" => m.ppg_duration = half,
                "ppg_recording_interval_minutes" => m.ppg_interval = half,
                "adc_sampling_rate" => {
                    m.adc_rate_battery = byte;
                    m.adc_rate_gsr = byte;
                }
                "gsr_range" => m.gsr_range = byte,
                "accel1_range" => a.range = byte,
                "accel1_rate" => (a.rate, a.mode) = lis2dw12_rate(byte, a.mode),
                "accel1_mode" => a.mode = byte,
                "accel1_lp_mode" => a.lp_mode = byte,
                "accel1_bandwidth" => a.bandwidth = byte,
                "accel1_filtered_data_type" => a.filtered_data_type = byte,
                "accel1_low_noise" => a.low_noise = byte,
                "accel1_hp_reference_mode" => a.hp_reference_mode = byte,
                "accel1_fifo_mode" => a.fifo_mode = byte,
                "accel1_fifo_threshold" => a.fifo_threshold = byte,
                "accel2_gyro_rate" => imu.rate = byte,
                "accel2_range" => imu.accel_range = byte,
                "gyro_range" => imu.gyro_range = byte,
                "accel2_fifo_decimation" => imu.accel_decimation = byte,
                "gyro_fifo_decimation" => imu.gyro_decimation = byte,
                "accel2_gyro_fifo_mode" => imu.fifo_mode = byte,
                "accel2_gyro_fifo_threshold" => imu.fifo_threshold = nudge(value, 0x0FFF) as u16,
                "accel2_bandwidth" => imu.bandwidth = byte,
                "gyro_full_scale_125dps" => imu.full_scale_125dps = on,
                "gyro_high_performance_disabled" => imu.high_performance_disabled = on,
                "gyro_high_pass_filter" => imu.high_pass_filter = on,
                "gyro_high_pass_cut_off" => imu.high_pass_cut_off = byte,
                "gyro_high_pass_reset" => imu.high_pass_reset = on,
                "rounding_status" => imu.rounding_status = on,
                "timer_pedo_fifo_enable" => imu.timer_pedo_fifo_enable = on,
                "timer_pedo_fifo_drdy" => imu.timer_pedo_fifo_drdy = on,
                "accel2_lpf2_selection" => imu.lpf2_selection = on,
                "accel2_filter_cut_off" => imu.filter_cut_off = byte,
                "accel2_high_pass_slope_filter" => imu.high_pass_slope_filter = on,
                "accel2_low_pass_on_6d" => imu.low_pass_on_6d = on,
                "ppg_sample_rate" => ppg.sample_rate = byte,
                "ppg_pulse_width" => ppg.pulse_width = byte,
                "ppg_adc_resolution" => ppg.adc_resolution = byte,
                "ppg_sample_average" => ppg.sample_average = byte,
                "ppg_proximity_detection_mode" => ppg.proximity_detection_mode = byte,
                "ppg_led_default_current" => ppg.default_current = current,
                "ppg_led_max_current_red_ir" => ppg.max_current_red_ir = current,
                "ppg_led_max_current_green_blue" => ppg.max_current_green_blue = current,
                "ppg_agc_target_percent" => ppg.agc_target_percent = nudge(value, 100) as u8,
                "ppg_led_pilot_current" => ppg.pilot_current = current,
                _ => unreachable!("set({})", key),
            }
            if key == "accel2_gyro_rate" {
                m.imu.fifo_threshold = m.derived_fifo_threshold(&board);
            }
            if key == "bluetooth_enabled" || key == "usb_enabled" {
                if !m.bluetooth && !known(self.firmware) {
                    m.bluetooth = true;
                    notes.push(
                        "bluetooth_enabled kept on: the firmware's version is not known, and \
                         firmware before v2.01.003 cannot be reached over USB with Bluetooth off"
                            .to_string(),
                    );
                } else if !m.bluetooth && self.firmware < USB_WITH_BLUETOOTH_OFF {
                    m.bluetooth = true;
                    notes.push(
                        "bluetooth_enabled kept on: firmware before v2.01.003 cannot be reached \
                         over USB with Bluetooth off"
                            .to_string(),
                    );
                }
                if !m.bluetooth && !m.usb {
                    m.bluetooth = true;
                    m.usb = true;
                    notes.push(
                        "bluetooth_enabled and usb_enabled turned on: the firmware never has \
                         both off"
                            .to_string(),
                    );
                }
            }
        }
        self.write(&before, &m);
        Ok(notes)
    }
}
