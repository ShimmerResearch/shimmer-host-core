//! The operational configuration: how a Verisense records, when it wakes its radio, and each
//! sensor's settings, read and changed as named settings, as the Java driver reads and writes them
//! (VerisenseDevice.configBytesParse and configBytesGenerate over BLUETOOTH, with each sensor
//! class's part of them; the layout is OperationalConfigPayload.OP_CONFIG_BYTE_INDEX).
//!
//! An `OperationalConfig` is a device's bytes under edit, with the board and firmware they belong
//! to (the production configuration's): which sensors exist and which bytes the driver reads
//! depend on both. A setting is read as the driver reads it, its corrections included (a code past
//! an option's last read as the last, a LIS2DW12 rate its mode does not have read as power-down).
//!
//! A change is edited into the bytes the device holds: each field the driver's model changes is
//! written as its configBytesGenerate writes it, and every other bit stays as the device has it.
//! The driver itself writes a whole new image from its defaults
//! (OperationalConfigPayload.DEFAULT_OP_CONFIG_BYTES_FW_1_02_70), 72 bytes long, which resets what
//! it does not model: GEN_CFG_2 bits 7-4, GEN_CFG_3 (byte 4), the layout byte (9), the LSM6DSV bytes
//! (18-20), the inactivity timeout (29), the ADC oversampling (byte 51 bits 4-0), the PPG currents
//! and tuning (61-70) and everything from byte 72 of a second-generation layout. Here they are
//! kept. A sensor's part left with nothing on has its fields put back to those defaults, as the
//! driver writes a part that is off. So from a configuration the driver itself wrote, every change
//! gives the driver's bytes exactly (tests/data/java_verisense_settings.txt).
//!
//! The driver reads a sensor's settings only while the sensor is on (each sensor class's
//! configBytesParse), so they exist here only then; turning a sensor on gives it the driver's
//! defaults (setDefaultConfigForSensor). The battery's and the GSR's are read whatever their state.
//! The second-generation sensors (LSM6DSV, VD6283, MLX90632) have no part in the driver's
//! operational configuration, so they are not offered.

use super::{FirmwareVersion, HardwareVersion};
use crate::configure::Setting;

/// The configuration's length (OperationalConfigPayload.getPayloadConfigSizeForFwVersion).
pub const LENGTH: usize = 72;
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

// Bytes (OperationalConfigPayload.OP_CONFIG_BYTE_INDEX).
/// Accel1, accel2 and gyro on in bits 7-5, Bluetooth 4, USB 3, prioritise long-term flash 2,
/// device enabled 1, recording enabled 0.
const GEN_CFG_0: usize = 1;
/// GSR, PPG green, red and IR, ECG and PPG blue on in bits 7-2, data compression 1-0.
const GEN_CFG_1: usize = 2;
/// The passkey mode in bits 3-2, the battery on 1, the battery type 0.
const GEN_CFG_2: usize = 3;
/// LIS2DW12: rate in bits 7-4, mode 3-2, low-power mode 1-0.
const ACCEL1_CFG_0: usize = 5;
/// LIS2DW12: bandwidth in bits 7-6, range 5-4, filtered data type 3, low noise 2.
const ACCEL1_CFG_1: usize = 6;
/// LIS2DW12: high-pass reference mode in bit 1.
const ACCEL1_CFG_2: usize = 7;
/// LIS2DW12: FIFO mode in bits 7-5, FIFO threshold 4-0.
const ACCEL1_CFG_3: usize = 8;
/// LSM6DS3, eight bytes: the FIFO threshold (12 bits, from the rate), FIFO_CTRL2 to 5, CTRL1_XL,
/// CTRL2_G, CTRL7_G and CTRL8_XL, as the firmware writes them to the chip.
const GYRO_ACCEL2_CFG_0: usize = 10;
/// Four bytes each, the least significant first.
const START_TIME: usize = 21;
const END_TIME: usize = 25;
const BLE_RETRY_COUNT: usize = 30;
const BLE_TX_POWER: usize = 31;
/// Three pending-event schedules of six bytes: the interval in hours, the wake-up time in minutes
/// (two bytes), the wake-up duration in minutes, the retry interval in minutes (two bytes).
const BLE_DATA_TRANS_WKUP_INT_HRS: usize = 32;
const BLE_STATUS_WKUP_INT_HRS: usize = 38;
const BLE_RTC_SYNC_WKUP_INT_HRS: usize = 44;
/// The ADC's sampling rate (battery and GSR) in bits 5-0.
const ADC_SAMPLE_RATE: usize = 50;
/// The GSR range in bits 7-5.
const GSR_RANGE_SETTING: usize = 51;
const ADAPTIVE_SCHEDULER_INT: usize = 52;
const ADAPTIVE_SCHEDULER_FAILCOUNT_MAX: usize = 54;
const PPG_REC_DUR_SECS: usize = 55;
const PPG_REC_INT_MINS: usize = 57;
/// MAX86916: sample averaging in bits 7-5.
const PPG_FIFO_CONFIG: usize = 59;
/// MAX86916: ADC resolution in bits 6-5, sample rate 4-2, pulse width 1-0.
const PPG_MODE_CONFIG2: usize = 60;
/// MAX86916: proximity detection mode in bits 1-0.
const PROX_AGC_MODE: usize = 71;

// Boards (ShimmerVerDetails.HW_ID, the SR numbers).
const VERISENSE_IMU: u8 = 61;
const VERISENSE_GSR_PLUS: u8 = 62;
const VERISENSE_PPG: u8 = 63;
const VERISENSE_DEV_BRD: u8 = 64;
const VERISENSE_PULSE_PLUS: u8 = 68;

const fn version(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

// Firmware (VerisenseDevice.FW_CHANGES).
/// The operational configuration as the driver knows it (payload design v7)...
const CCF20_012_4: FirmwareVersion = version(1, 2, 70);
/// ...except in this one (VerisenseDevice.FW_SPECIAL_VERSIONS.V_1_02_071).
const V_1_02_071: FirmwareVersion = version(1, 2, 71);
/// The battery as a sensor, and the ADC's rate and the GSR range in bytes 50-51.
const CCF21_010_3: FirmwareVersion = version(1, 2, 88);
/// Second-generation hardware: the LSM6DSV, VD6283 and MLX90632 in place of the LSM6DS3.
const CCF_GEN2: FirmwareVersion = version(2, 0, 4);

/// The parts whose settings the configuration holds, each a Java sensor class.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Lis2dw12,
    Battery,
    Lsm6ds3,
    Max86150,
    Max86916,
    Gsr,
}

/// A sensor with an enable bit: the library's key (the firmware's name for its bit), the bit in
/// the driver's enabled-sensors word (Configuration.Verisense.SensorBitmap: GEN_CFG_0 in the low
/// byte, GEN_CFG_1 and GEN_CFG_2 together in the high byte), and the parts it can be.
struct Sensor {
    key: &'static str,
    bit: u16,
    parts: &'static [Part],
}

const fn sensor(key: &'static str, bit: u16, parts: &'static [Part]) -> Sensor {
    Sensor { key, bit, parts }
}

/// In the order of the driver's sensor map, which its rules run in.
const SENSORS: [Sensor; 10] = [
    sensor("accel1", 0x0080, &[Part::Lis2dw12]),
    sensor("vbatt", 0x0200, &[Part::Battery]),
    sensor("gyro", 0x0020, &[Part::Lsm6ds3]),
    sensor("accel2", 0x0040, &[Part::Lsm6ds3]),
    sensor("ppg_red", 0x2000, &[Part::Max86150, Part::Max86916]),
    sensor("ppg_ir", 0x1000, &[Part::Max86150, Part::Max86916]),
    sensor("ecg", 0x0800, &[Part::Max86150]),
    sensor("ppg_green", 0x4000, &[Part::Max86916]),
    sensor("ppg_blue", 0x0400, &[Part::Max86916]),
    sensor("gsr", 0x8000, &[Part::Gsr]),
];

/// The sensors each sensor conflicts with (SensorDetailsRef.mListOfSensorIdsConflicting): the
/// LIS2DW12 and the LSM6DS3 are never on together.
fn conflicts(key: &str) -> &'static [&'static str] {
    match key {
        "accel1" => &["accel2", "gyro"],
        "accel2" | "gyro" => &["accel1"],
        _ => &[],
    }
}

/// What a board and firmware carry (VerisenseDevice.sensorAndConfigMapsCreate).
#[derive(Clone, Copy)]
struct Board {
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
}

impl Board {
    fn has(&self, part: Part) -> bool {
        let (id, rev) = (self.hardware.major, self.hardware.minor);
        // doesHwSupportMax86xxx: the MAX86150 on a revision-0 dev or PPG board, else the MAX86916.
        let ppg = matches!(id, VERISENSE_DEV_BRD | VERISENSE_PPG | VERISENSE_PULSE_PLUS);
        let max86150 = matches!(id, VERISENSE_DEV_BRD | VERISENSE_PPG) && rev == 0;
        match part {
            Part::Lis2dw12 => true,
            Part::Battery => self.firmware >= CCF21_010_3,
            // doesHwSupportLsm6ds3, before the second-generation firmware.
            Part::Lsm6ds3 => {
                self.firmware < CCF_GEN2
                    && matches!(
                        id,
                        VERISENSE_DEV_BRD | VERISENSE_IMU | VERISENSE_GSR_PLUS | VERISENSE_PPG
                    )
            }
            Part::Max86150 => ppg && max86150,
            Part::Max86916 => ppg && !max86150,
            // doesHwSupportGsr.
            Part::Gsr => {
                id == VERISENSE_GSR_PLUS
                    || (matches!(id, VERISENSE_PULSE_PLUS | VERISENSE_IMU) && rev >= 5)
            }
        }
    }

    /// The sensor is in the driver's sensor map for this board.
    fn carries(&self, s: &Sensor) -> bool {
        s.parts.iter().any(|&p| self.has(p))
    }

    /// The driver keeps the sensor on (isVerCompatibleWithAnyOf): of the sensors in the map, only
    /// the MAX86150's are not, on a dev board (they are the revision-0 PPG board's).
    fn fitted(&self, s: &Sensor) -> bool {
        self.carries(s)
            && !(self.has(Part::Max86150)
                && s.parts.contains(&Part::Max86150)
                && self.hardware.major != VERISENSE_PPG)
    }

    /// The ADC's rate and the GSR range are in the bytes (ConfigByteLayoutVerisenseAdc and
    /// ConfigByteLayoutGsr, payload design v12).
    fn adc(&self) -> bool {
        self.firmware >= CCF21_010_3
    }
}

/// The sensors with an enable bit in this board's operational configuration that the Java driver
/// lets be on, by the library's keys, in the driver's order: the LIS2DW12 (`accel1`) on every
/// board; the battery (`vbatt`) from firmware v1.02.088; the LSM6DS3 (`gyro`, `accel2`) on the
/// IMU, GSR+, PPG and dev boards before the second-generation firmware (v2.00.004); the MAX86150
/// (`ppg_red`, `ppg_ir`, `ecg`) on a revision-0 PPG board, or the MAX86916 (`ppg_red`, `ppg_ir`,
/// `ppg_green`, `ppg_blue`) on a later PPG or dev board and the Pulse+; and the GSR (`gsr`) on the
/// GSR+, and on the Pulse+ and IMU from revision 5 (VerisenseDevice.sensorAndConfigMapsCreate).
pub fn sensors(hardware: HardwareVersion, firmware: FirmwareVersion) -> Vec<&'static str> {
    let board = Board { hardware, firmware };
    SENSORS
        .iter()
        .filter(|s| board.fitted(s))
        .map(|s| s.key)
        .collect()
}

// --- The driver's model -------------------------------------------------------------------------

/// A pending-event schedule (PendingEventSchedule).
#[derive(Clone, Copy)]
struct Schedule {
    interval_hours: u8,
    wakeup_time_minutes: u16,
    wakeup_duration_minutes: u8,
    retry_interval_minutes: u16,
}

/// The configuration as the driver holds it after configBytesParse: each field corrected as its
/// enum's getForConfigValue corrects it. A code the driver fails on (a passkey or compression mode
/// of 3, an LSM6DS3 FIFO mode of 2 or 5, a TX power it has no option for) is kept as it is.
#[derive(Clone)]
struct Model {
    /// The driver's enabled-sensors word (`Sensor::bit`), as read until a sensor changes.
    enabled: u16,
    bluetooth: bool,
    usb: bool,
    prioritise_long_term_flash: bool,
    device: bool,
    recording: bool,
    compression: u8,
    passkey: u8,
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
/// continuous mode.
const LSM6DS3_DEFAULTS: Lsm6ds3 = Lsm6ds3 {
    rate: 3,
    fifo_mode: 6,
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
}

/// SensorMAX86916.setDefaultConfigForSensor: 50 Hz, 400 us, 15 bits, no averaging, proximity
/// detection in driver mode.
const MAX86916_DEFAULTS: Max86916 = Max86916 {
    sample_rate: 0,
    pulse_width: 3,
    adc_resolution: 3,
    sample_average: 0,
    proximity_detection_mode: 1,
};

/// ADC_SAMPLING_RATES.FREQ_51_2_HZ: a battery's or GSR's rate when it is turned on (OFF, 0, when
/// it is turned off).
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

/// LIS2DW12_ACCEL_RATE.getForConfigValue: the rate with this code (9 at most) in this mode;
/// power-down for 0 or a code the mode does not have (2 in high-performance mode). Power-down is
/// low-power mode's, and SensorLIS2DW12.setAccelRate takes the rate's mode.
fn lis2dw12_rate(code: u8, mode: u8) -> (u8, u8) {
    match (code.min(9), mode) {
        (0, _) | (2, 1) => (0, 0),
        (code, mode) => (code, mode),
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
        // setAccelModeConfigValue (0-1), then setAccelRateConfigValue in that mode.
        let mode = ((b[ACCEL1_CFG_0] >> 2) & 0x03).min(1);
        let (rate, mode) = lis2dw12_rate(b[ACCEL1_CFG_0] >> 4, mode);
        let imu = &b[GYRO_ACCEL2_CFG_0..GYRO_ACCEL2_CFG_0 + 8];
        let bit = |byte: u8, shift: u32| (byte >> shift) & 1 == 1;
        // Each time is read as three bytes (UINT24), though written as four.
        let time = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], 0]);
        Model {
            enabled: (b[GEN_CFG_0] & 0xE0) as u16
                | ((b[GEN_CFG_1] & 0xFC) as u16) << 8
                | ((b[GEN_CFG_2] & 0x02) as u16) << 8,
            bluetooth: bit(b[GEN_CFG_0], 4),
            usb: bit(b[GEN_CFG_0], 3),
            prioritise_long_term_flash: bit(b[GEN_CFG_0], 2),
            device: bit(b[GEN_CFG_0], 1),
            recording: bit(b[GEN_CFG_0], 0),
            compression: b[GEN_CFG_1] & 0x03,
            passkey: (b[GEN_CFG_2] >> 2) & 0x03,
            battery_type: b[GEN_CFG_2] & 0x01,
            start_time: time(START_TIME),
            end_time: time(END_TIME),
            retries: b[BLE_RETRY_COUNT],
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
            gsr_range: (b[GSR_RANGE_SETTING] >> 5).min(GSR_AUTO_RANGE),
            accel1: Lis2dw12 {
                rate,
                mode,
                lp_mode: b[ACCEL1_CFG_0] & 0x03,
                range: (b[ACCEL1_CFG_1] >> 4) & 0x03,
                bandwidth: b[ACCEL1_CFG_1] >> 6,
                filtered_data_type: (b[ACCEL1_CFG_1] >> 3) & 1,
                low_noise: (b[ACCEL1_CFG_1] >> 2) & 1,
                hp_reference_mode: (b[ACCEL1_CFG_2] >> 1) & 1,
                // LIS2DW12_FIFO_MODE.getForConfigValue: continuous to FIFO for a reserved code.
                fifo_mode: match b[ACCEL1_CFG_3] >> 5 {
                    m @ (0 | 1 | 3 | 4 | 6) => m,
                    _ => 3,
                },
                fifo_threshold: b[ACCEL1_CFG_3] & 0x1F,
            },
            imu: Lsm6ds3 {
                rate: ((imu[3] >> 3) & 0x0F).min(8),
                // FIFO_MODE.getForConfigValue: 7 is read as 6; 2 and 5 the driver fails on.
                fifo_mode: (imu[3] & 0x07).min(6),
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
            },
        }
    }

    /// The sensor is on (isSensorEnabled): its bit, if the board has it.
    fn on(&self, board: &Board, key: &str) -> bool {
        SENSORS
            .iter()
            .any(|s| s.key == key && board.carries(s) && self.enabled & s.bit != 0)
    }

    /// One of the part's sensors is on, so the driver reads and writes its settings.
    fn part_on(&self, board: &Board, part: Part) -> bool {
        board.has(part)
            && SENSORS
                .iter()
                .any(|s| s.parts.contains(&part) && self.enabled & s.bit != 0)
    }

    /// SensorLSM6DS3.calculateFifoThreshold, as setFifoSizeInChip takes it (0 is 4056): smaller at
    /// faster rates, and twice as large above 52 Hz with one of accel and gyro on.
    fn imu_fifo_threshold(&self, board: &Board) -> u16 {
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

    /// Every field configBytesGenerate writes, as (byte, mask, value): those of a part that is off
    /// as the driver's defaults hold them.
    fn fields(&self, board: &Board) -> Vec<(usize, u8, u8)> {
        let mut f: Vec<(usize, u8, u8)> = vec![
            (GEN_CFG_0, 0xE0, self.enabled as u8 & 0xE0),
            (GEN_CFG_0, 0x10, (self.bluetooth as u8) << 4),
            (GEN_CFG_0, 0x08, (self.usb as u8) << 3),
            (
                GEN_CFG_0,
                0x04,
                (self.prioritise_long_term_flash as u8) << 2,
            ),
            (GEN_CFG_0, 0x02, (self.device as u8) << 1),
            (GEN_CFG_0, 0x01, self.recording as u8),
            (GEN_CFG_1, 0xFC, (self.enabled >> 8) as u8 & 0xFC),
            (GEN_CFG_1, 0x03, self.compression),
            (GEN_CFG_2, 0x02, (self.enabled >> 8) as u8 & 0x02),
            (GEN_CFG_2, 0x0C, self.passkey << 2),
            (GEN_CFG_2, 0x01, self.battery_type),
            (BLE_RETRY_COUNT, 0xFF, self.retries),
            (BLE_TX_POWER, 0xFF, self.tx_power),
            (
                ADAPTIVE_SCHEDULER_FAILCOUNT_MAX,
                0xFF,
                self.adaptive_fail_count,
            ),
        ];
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
            // The battery's rate, then the GSR's over it.
            let rate = if board.has(Part::Gsr) {
                self.adc_rate_gsr
            } else {
                self.adc_rate_battery
            };
            f.push((ADC_SAMPLE_RATE, 0x3F, rate));
            if board.has(Part::Gsr) {
                f.push((GSR_RANGE_SETTING, 0xE0, self.gsr_range << 5));
            }
        }

        let mut part = |on: bool, fields: &[(usize, u8, u8)]| {
            for &(at, mask, value) in fields {
                let value = if on { value } else { DEFAULTS[at] & mask };
                f.push((at, mask, value));
            }
        };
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
        if board.has(Part::Lsm6ds3) {
            let m = &self.imu;
            let fth = self.imu_fifo_threshold(board);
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
        if board.has(Part::Max86916) {
            let p = &self.ppg;
            part(
                self.part_on(board, Part::Max86916),
                &[
                    (PPG_MODE_CONFIG2, 0x03, p.pulse_width),
                    (PPG_MODE_CONFIG2, 0x1C, p.sample_rate << 2),
                    (PPG_MODE_CONFIG2, 0x60, p.adc_resolution << 5),
                    (PPG_FIFO_CONFIG, 0xE0, p.sample_average << 5),
                    (PROX_AGC_MODE, 0x03, p.proximity_detection_mode),
                ],
            );
        }
        f
    }
}

/// The defaults a sensor's class sets when the sensor is turned on or off
/// (setDefaultConfigForSensor): its part's settings, whichever of the part's sensors it is.
fn apply_defaults(m: &mut Model, key: &str, on: bool) {
    let adc = if on { ADC_51_2_HZ } else { 0 };
    match key {
        "accel1" => m.accel1 = LIS2DW12_DEFAULTS,
        "accel2" | "gyro" => m.imu = LSM6DS3_DEFAULTS,
        // The MAX86150's sensors have no settings in the configuration.
        "ppg_red" | "ppg_ir" | "ppg_green" | "ppg_blue" => m.ppg = MAX86916_DEFAULTS,
        "vbatt" => m.adc_rate_battery = adc,
        "gsr" => {
            m.adc_rate_gsr = adc;
            m.gsr_range = GSR_AUTO_RANGE;
        }
        _ => {}
    }
}

// --- Settings -----------------------------------------------------------------------------------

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

const OFF_ON: &[(i64, &str)] = &[(0, "Off"), (1, "On")];

// The settings, with the driver's configuration labels where it has them (each sensor class's
// GuiLabelConfig) and its own words otherwise, and their options: the codes and labels of the enum
// each setter takes (the ISensorConfig enums).
static BLUETOOTH_ENABLED: Setting = choice("bluetooth_enabled", "Bluetooth Enabled", OFF_ON);
static USB_ENABLED: Setting = choice("usb_enabled", "USB Enabled", OFF_ON);
static PRIORITISE_LONG_TERM_FLASH: Setting = choice(
    "prioritise_long_term_flash",
    "Prioritise Long-Term Flash",
    OFF_ON,
);
static DEVICE_ENABLED: Setting = choice("device_enabled", "Device Enabled", OFF_ON);
static RECORDING_ENABLED: Setting = choice("recording_enabled", "Recording Enabled", OFF_ON);
/// AsmBinaryFileConstants.DATA_COMPRESSION_MODE.
static DATA_COMPRESSION_MODE: Setting = choice(
    "data_compression_mode",
    "Data Compression Mode",
    &[(0, "NONE"), (1, "ZLIB"), (2, "XZ")],
);
/// VerisenseDevice.PASSKEY_MODE.
static PASSKEY_MODE: Setting = choice(
    "passkey_mode",
    "Passkey Mode",
    &[(0, "SECURE"), (1, "NONE"), (2, "CUSTOM")],
);
/// VerisenseDevice.BATTERY_TYPE.
static BATTERY_TYPE: Setting = choice(
    "battery_type",
    "Battery Type",
    &[(0, "ZINC_AIR"), (1, "NIMH")],
);
/// Minutes since 1 January 1970, in the device's local time.
static RECORDING_START_TIME: Setting = number("recording_start_time", "Recording Start Time");
static RECORDING_END_TIME: Setting = number("recording_end_time", "Recording End Time");
static BLE_CONNECTION_RETRIES_PER_DAY: Setting = number(
    "ble_connection_retries_per_day",
    "BLE Connection Retries Per Day",
);
/// VerisenseDevice.BLE_TX_POWER: each code is the byte the firmware takes.
static BLE_TX_POWER_SETTING: Setting = choice(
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
    ],
);
/// The data transfer, status and real-world-clock schedules (pendingEventScheduleDataTransfer,
/// StatusSync and RwcSync), each part as its PendingEventSchedule setter takes it.
static SCHEDULES: [[Setting; 4]; 3] = [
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
static ADAPTIVE_SCHEDULER_INTERVAL: Setting = number(
    "adaptive_scheduler_interval",
    "Adaptive Scheduler Interval (minutes)",
);
static ADAPTIVE_SCHEDULER_FAIL_COUNT: Setting = number(
    "adaptive_scheduler_fail_count",
    "Adaptive Scheduler Fail Count",
);
static PPG_RECORDING_DURATION: Setting = number(
    "ppg_recording_duration_seconds",
    "PPG Recording Duration (seconds)",
);
static PPG_RECORDING_INTERVAL: Setting = number(
    "ppg_recording_interval_minutes",
    "PPG Recording Interval (minutes)",
);
/// SensorBattVoltageVerisense.ADC_SAMPLING_RATES: 32768 Hz over a divider.
static ADC_SAMPLING_RATE: Setting = choice(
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
/// SensorGSRVerisense.GSR_RANGE.
static GSR_RANGE: Setting = choice(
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
static ACCEL1_RANGE: Setting = choice(
    "accel1_range",
    "Range",
    &[(0, "± 2g"), (1, "± 4g"), (2, "± 8g"), (3, "± 16g")],
);
/// LIS2DW12_ACCEL_RATE in high-performance mode, which has no code 2.
static ACCEL1_RATE: Setting = choice(
    "accel1_rate",
    "Accel_Rate",
    &[
        (0, "Power-down"),
        (1, "12.5Hz"),
        (3, "25.0Hz"),
        (4, "50.0Hz"),
        (5, "100.0Hz"),
        (6, "200.0Hz"),
        (7, "400.0Hz"),
        (8, "800.0Hz"),
        (9, "1600.0Hz"),
    ],
);
/// In low-power mode, where codes 7-9 are 200 Hz too.
static ACCEL1_RATE_LOW_POWER: Setting = choice(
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
static ACCEL1_MODE: Setting = choice(
    "accel1_mode",
    "Mode",
    &[
        (0, "Low-Power Mode (12/14-bit resolution)"),
        (1, "High-Performance Mode (14-bit resolution)"),
    ],
);
static ACCEL1_LP_MODE: Setting = choice(
    "accel1_lp_mode",
    "LP Mode",
    &[
        (0, "LP1: 12-bit resolution, Noise=4.5mg(RMS)"),
        (1, "LP2: 14-bit resolution, Noise=2.4mg(RMS)"),
        (2, "LP3: 14-bit resolution, Noise=1.8mg(RMS)"),
        (3, "LP4: 14-bit resolution, Noise=1.3mg(RMS)"),
    ],
);
static ACCEL1_BANDWIDTH: Setting = choice(
    "accel1_bandwidth",
    "Bandwidth Filter",
    &[
        (0, "ODR/2 (up to ODR = 800 Hz, 400 Hz when ODR = 1600 Hz)"),
        (1, "ODR/4 (HP/LP)"),
        (2, "ODR/10 (HP/LP)"),
        (3, "ODR/20 (HP/LP)"),
    ],
);
static ACCEL1_FILTERED_DATA_TYPE: Setting = choice(
    "accel1_filtered_data_type",
    "Filtered Data Type Selection",
    &[
        (0, "Low-pass filter path selected"),
        (1, "High-pass filter path selected"),
    ],
);
static ACCEL1_LOW_NOISE: Setting = choice(
    "accel1_low_noise",
    "Low Noise",
    &[(0, "Disabled"), (1, "Enabled")],
);
static ACCEL1_HP_REFERENCE_MODE: Setting = choice(
    "accel1_hp_reference_mode",
    "High-Pass Filter Reference Mode",
    &[
        (0, "High-pass filter reference mode disabled"),
        (1, "High-pass filter reference mode enabled"),
    ],
);
static ACCEL1_FIFO_MODE: Setting = choice(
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
static ACCEL1_FIFO_THRESHOLD: Setting = choice(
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
static ACCEL2_GYRO_RATE: Setting = choice(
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
static ACCEL2_RANGE: Setting = choice(
    "accel2_range",
    "Accel_Range",
    &[(0, "± 2g"), (2, "± 4g"), (3, "± 8g"), (1, "± 16g")],
);
static GYRO_RANGE: Setting = choice(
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
static ACCEL2_FIFO_DECIMATION: Setting = choice(
    "accel2_fifo_decimation",
    "Accel FIFO Decimation",
    FIFO_DECIMATION,
);
static GYRO_FIFO_DECIMATION: Setting = choice(
    "gyro_fifo_decimation",
    "Gyro FIFO Decimation",
    FIFO_DECIMATION,
);
/// FIFO_MODE (its "full2" is the driver's).
static ACCEL2_GYRO_FIFO_MODE: Setting = choice(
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
static ACCEL2_BANDWIDTH: Setting = choice(
    "accel2_bandwidth",
    "Accel Anti-Aliasing Bandwidth Filter",
    &[(0, "400 Hz"), (1, "200 Hz"), (2, "100 Hz"), (3, "50 Hz")],
);
static GYRO_FULL_SCALE_125DPS: Setting = choice(
    "gyro_full_scale_125dps",
    "Gyro Full Scale at 125 dps",
    OFF_ON,
);
/// The G_HM_MODE bit, which turns the gyro's high-performance mode off (the driver's
/// isGyroHighPerformanceMode returns the bit as it is).
static GYRO_HIGH_PERFORMANCE_DISABLED: Setting = choice(
    "gyro_high_performance_disabled",
    "Gyro High-Performance Mode Disabled",
    OFF_ON,
);
static GYRO_HIGH_PASS_FILTER: Setting = choice(
    "gyro_high_pass_filter",
    "Gyro Digital High-Pass Filter",
    OFF_ON,
);
static GYRO_HIGH_PASS_CUT_OFF: Setting = choice(
    "gyro_high_pass_cut_off",
    "Gyro High-Pass Filter Cut-Off",
    &[
        (0, "0.0081 Hz"),
        (1, "0.0324 Hz"),
        (2, "2.07 Hz"),
        (3, "16.32 Hz"),
    ],
);
static GYRO_HIGH_PASS_RESET: Setting = choice(
    "gyro_high_pass_reset",
    "Gyro Digital High-Pass Filter Reset",
    OFF_ON,
);
static ROUNDING_STATUS: Setting = choice("rounding_status", "Rounding Status", OFF_ON);
/// TIMER_PEDO_FIFO_EN: the timestamp and step counter in the FIFO.
static TIMER_PEDO_FIFO_ENABLE: Setting = choice(
    "timer_pedo_fifo_enable",
    "Timer and Pedometer in FIFO",
    OFF_ON,
);
/// TIMER_PEDO_FIFO_DRDY: a FIFO write at every step detected.
static TIMER_PEDO_FIFO_DRDY: Setting =
    choice("timer_pedo_fifo_drdy", "FIFO Write at Every Step", OFF_ON);
static ACCEL2_LPF2_SELECTION: Setting = choice(
    "accel2_lpf2_selection",
    "Accel Low-Pass Filter LPF2",
    OFF_ON,
);
/// HIGH_PASS_FILTER_CUT_OFF_FREQ_ACCEL with LPF2 off: the slope and high-pass filter's.
static ACCEL2_FILTER_CUT_OFF: Setting = choice(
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
static ACCEL2_FILTER_CUT_OFF_LOW_PASS: Setting = choice(
    "accel2_filter_cut_off",
    "Accel Filter Cut-Off",
    &[
        (0, "Rate/50"),
        (1, "Rate/100"),
        (2, "Rate/9"),
        (3, "Rate/400"),
    ],
);
static ACCEL2_HIGH_PASS_SLOPE_FILTER: Setting = choice(
    "accel2_high_pass_slope_filter",
    "Accel High-Pass or Slope Filter",
    OFF_ON,
);
static ACCEL2_LOW_PASS_ON_6D: Setting =
    choice("accel2_low_pass_on_6d", "Low-Pass Filter on 6D", OFF_ON);

// SensorMAX86916.
static PPG_SAMPLE_RATE: Setting = choice(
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
static PPG_PULSE_WIDTH: Setting = choice(
    "ppg_pulse_width",
    "Pulse Width",
    &[(0, "50us"), (1, "100us"), (2, "200us"), (3, "400us")],
);
static PPG_ADC_RESOLUTION: Setting = choice(
    "ppg_adc_resolution",
    "ADC Range",
    &[(0, "12-bit"), (1, "13-bit"), (2, "14-bit"), (3, "15-bit")],
);
static PPG_SAMPLE_AVERAGE: Setting = choice(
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
static PPG_PROXIMITY_DETECTION_MODE: Setting = choice(
    "ppg_proximity_detection_mode",
    "Proximity Detection Mode",
    &[
        (0, "Auto-gain Off, Proximity Detection Off"),
        (1, "Auto-gain Off, Proximity Detection - Driver Mode"),
        (2, "Auto-gain Off, Proximity detection - Hybrid Mode"),
    ],
);

/// A pending-event schedule's setting: which schedule, and which of its four parts.
fn schedule_key(key: &str) -> Option<(usize, usize)> {
    SCHEDULES.iter().enumerate().find_map(|(i, parts)| {
        parts
            .iter()
            .position(|s| s.key == key)
            .map(|part| (i, part))
    })
}

// --- The configuration --------------------------------------------------------------------------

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
    /// Verisense's (61-64, 68), bytes too short, or bytes that are not a configuration
    /// (OperationalConfigPayload.parsePayloadContents: the first byte 0x5A; an erased one is
    /// 0xFF). Bytes past the 72 the driver knows are kept as they are.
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

    // --- Sensors --------------------------------------------------------------------------------

    /// The sensors this board can turn on (`sensors`).
    pub fn sensors(&self) -> Vec<&'static str> {
        sensors(self.hardware, self.firmware)
    }

    /// Whether the sensor is on, as the driver reads the bytes (its enable bit); None for a sensor
    /// this board does not have.
    pub fn sensor_enabled(&self, key: &str) -> Option<bool> {
        if !self.sensors().contains(&key) {
            return None;
        }
        Some(self.model().on(&self.board(), key))
    }

    /// Turns a sensor on or off as the driver's setSensorEnabledState does. Either way the sensors
    /// it conflicts with go off (the LIS2DW12 and the LSM6DS3 are never on together), and so do
    /// those the board does not keep on, each with its defaults; the sensor's part takes its
    /// defaults (setDefaultConfigForSensor): the LIS2DW12's, the LSM6DS3's or the MAX86916's
    /// settings, or a battery's or GSR's ADC rate (51.2 Hz on, off off) and the GSR range (auto);
    /// and every enable bit is written again from the sensors the board has, so a bit for one it
    /// lacks goes. A part left with nothing on has its fields put back to the driver's defaults. Ok
    /// holds one plain note for each other change the rules made. Refused for a sensor this board
    /// does not have.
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
        let index = |k: &str| SENSORS.iter().position(|s| s.key == k).unwrap();
        let mut state: Vec<bool> = SENSORS.iter().map(|s| model.on(&board, s.key)).collect();
        let mut why = vec![""; SENSORS.len()];
        state[index(key)] = on;
        // sensorMapConflictCheckandCorrect: the conflicts, then every sensor the board does not
        // keep on, each off with its defaults.
        for &c in conflicts(key) {
            if board.carries(&SENSORS[index(c)]) {
                state[index(c)] = false;
                why[index(c)] = "conflicts";
                apply_defaults(&mut model, c, false);
            }
        }
        for (i, s) in SENSORS.iter().enumerate() {
            if board.carries(s) && !board.fitted(s) {
                state[i] = false;
                why[i] = "unfitted";
                apply_defaults(&mut model, s.key, false);
            }
        }
        apply_defaults(&mut model, key, on);
        // refreshEnabledSensorsFromSensorMap.
        model.enabled = SENSORS
            .iter()
            .zip(&state)
            .filter(|&(s, &on)| on && board.carries(s))
            .fold(0, |bits, (s, _)| bits | s.bit);
        self.write(&before, &model);

        let mut notes = Vec::new();
        for (i, s) in SENSORS.iter().enumerate() {
            if s.key == key || before.on(&board, s.key) == state[i] || !board.carries(s) {
                continue;
            }
            let now = if state[i] { "on" } else { "off" };
            notes.push(match why[i] {
                "conflicts" => format!("{} turned {}: it conflicts with {}", s.key, now, key),
                "unfitted" => format!("{} turned {}: this board does not keep it on", s.key, now),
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

    // --- Settings -------------------------------------------------------------------------------

    /// The settings this configuration has: the configuration's own on every board; the ADC's
    /// sampling rate from firmware v1.02.088, with the GSR range where the board has the GSR; and
    /// a part's while one of its sensors is on (the LIS2DW12's, the LSM6DS3's, the MAX86916's). The
    /// LIS2DW12's rate offers its mode's rates, and the LSM6DS3's filter cut-off the filter LPF2
    /// selects.
    pub fn settings(&self) -> Vec<&'static Setting> {
        let board = self.board();
        let model = self.model();
        let mut settings: Vec<&'static Setting> = vec![
            &BLUETOOTH_ENABLED,
            &USB_ENABLED,
            &PRIORITISE_LONG_TERM_FLASH,
            &DEVICE_ENABLED,
            &RECORDING_ENABLED,
            &DATA_COMPRESSION_MODE,
            &PASSKEY_MODE,
            &BATTERY_TYPE,
            &RECORDING_START_TIME,
            &RECORDING_END_TIME,
            &BLE_CONNECTION_RETRIES_PER_DAY,
            &BLE_TX_POWER_SETTING,
        ];
        settings.extend(SCHEDULES.iter().flatten());
        settings.extend([
            &ADAPTIVE_SCHEDULER_INTERVAL,
            &ADAPTIVE_SCHEDULER_FAIL_COUNT,
            &PPG_RECORDING_DURATION,
            &PPG_RECORDING_INTERVAL,
        ]);
        if board.adc() {
            settings.push(&ADC_SAMPLING_RATE);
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
        if model.part_on(&board, Part::Max86916) {
            settings.extend([
                &PPG_SAMPLE_RATE,
                &PPG_PULSE_WIDTH,
                &PPG_ADC_RESOLUTION,
                &PPG_SAMPLE_AVERAGE,
                &PPG_PROXIMITY_DETECTION_MODE,
            ]);
        }
        settings
    }

    fn setting(&self, key: &str) -> Option<&'static Setting> {
        self.settings().into_iter().find(|s| s.key == key)
    }

    /// A setting's value as the driver reads the bytes: an option's code, or the number. None if
    /// this configuration has no such setting. As the driver reads them, the start and end times
    /// are their low three bytes, and the retries per day a signed byte; a passkey or compression
    /// mode of 3, a TX power it has no option for and an LSM6DS3 FIFO mode of 2 or 5, which the
    /// driver fails on, are the codes the bytes hold.
    pub fn get(&self, key: &str) -> Option<i64> {
        self.setting(key)?;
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
        let (a, imu, ppg) = (&m.accel1, &m.imu, &m.ppg);
        Some(match key {
            "bluetooth_enabled" => m.bluetooth as i64,
            "usb_enabled" => m.usb as i64,
            "prioritise_long_term_flash" => m.prioritise_long_term_flash as i64,
            "device_enabled" => m.device as i64,
            "recording_enabled" => m.recording as i64,
            "data_compression_mode" => m.compression as i64,
            "passkey_mode" => m.passkey as i64,
            "battery_type" => m.battery_type as i64,
            "recording_start_time" => m.start_time as i64,
            "recording_end_time" => m.end_time as i64,
            "ble_connection_retries_per_day" => m.retries as i8 as i64,
            "ble_tx_power" => m.tx_power as i64,
            "adaptive_scheduler_interval" => m.adaptive_interval as i64,
            "adaptive_scheduler_fail_count" => m.adaptive_fail_count as i64,
            "ppg_recording_duration_seconds" => m.ppg_duration as i64,
            "ppg_recording_interval_minutes" => m.ppg_interval as i64,
            "adc_sampling_rate" => m.adc_rate_battery as i64,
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
            _ => return None,
        })
    }

    /// Sets a setting as the driver's setter sets it, side effects included. Refused, with why,
    /// for a setting this configuration does not have, or a value that is not one of its options.
    /// A number is held to its field, as the setter holds it (UtilShimmer.nudgeInteger and
    /// nudgeLong). The LIS2DW12's rate takes a code of either mode, as setAccelRateConfigValue
    /// does: the rate in the mode the bytes hold, or power-down where the mode has no such rate;
    /// power-down puts the LIS2DW12 in low-power mode. The ADC's sampling rate is the battery's
    /// and the GSR's both (each class's setSensorSamplingRate), one byte. The LSM6DS3's filter
    /// cut-off keeps its code when LPF2 is turned on or off, read for the filter it then selects.
    pub fn set(&mut self, key: &str, value: i64) -> Result<(), String> {
        let setting = self
            .setting(key)
            .ok_or_else(|| format!("no setting {}", key))?;
        let takes = setting.options.iter().any(|&(o, _)| o == value)
            || (key == "accel1_rate" && (0..=9).contains(&value));
        if !setting.options.is_empty() && !takes {
            return Err(format!("{} does not take {}", key, value));
        }
        let before = self.model();
        let mut m = before.clone();
        let (byte, half) = (nudge(value, 0xFF) as u8, nudge(value, 0xFFFF) as u16);
        let on = value == 1;
        if let Some((s, part)) = schedule_key(key) {
            let s = &mut m.schedules[s];
            match part {
                0 => s.interval_hours = byte,
                1 => s.wakeup_time_minutes = half,
                2 => s.wakeup_duration_minutes = byte,
                _ => s.retry_interval_minutes = half,
            }
        } else {
            let (a, imu, ppg) = (&mut m.accel1, &mut m.imu, &mut m.ppg);
            match key {
                "bluetooth_enabled" => m.bluetooth = on,
                "usb_enabled" => m.usb = on,
                "prioritise_long_term_flash" => m.prioritise_long_term_flash = on,
                "device_enabled" => m.device = on,
                "recording_enabled" => m.recording = on,
                "data_compression_mode" => m.compression = byte,
                "passkey_mode" => m.passkey = byte,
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
                _ => unreachable!("set({})", key),
            }
        }
        self.write(&before, &m);
        Ok(())
    }
}
