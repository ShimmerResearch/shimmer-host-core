//! The sensors' data blocks decoded into samples: a port of how the Java driver decodes a data
//! block (`VerisenseDevice.parseDataBlockMetaData` and `parseDataBlockData`, the sensor classes'
//! `processDataCustom`, `DataBlockDetails` and `VerisenseTimeDetails`), and of the sampling-rate
//! limits that judge whether two blocks follow on (`UtilCsvSplitting`). Where the driver is wrong or
//! has no such behaviour, the Verisense firmware is the reference (verisense-firmware:
//! docs/VERISENSE_SENSOR_DATA_STORAGE_FORMAT.md, the doc, and
//! Includes/ASM_common_source/SensorDataManagement/recordBuffers.c, which builds the blocks), and
//! each such place says so.
//!
//! A data block is the sensor's ID, the microcontroller clock's ticks when its last sample was
//! taken (24 bits, LSB first, wrapping each minute), and the samples. While streaming, each
//! STREAMING message carries one (`decode_stream_payload`); a payload the device logged holds
//! several, with the configuration and the clock in its header and footer, and reading those is
//! the file reader's (`data_file`), which hands each block and its end time to
//! `decode_logged_block`. What a block
//! holds follows from the configuration: `DataConfig` is what decoding needs of it, which
//! `DataConfig::of` takes from the operational configuration, and the file parser from a payload
//! header.
//!
//! Each sample holds the channels the driver gives it, by the driver's names and units, each raw
//! (the driver's UNCAL) and calibrated (CAL) with the sensor's default calibration, or an inertial
//! sensor's with the device's own where the state holds it (`DataState::set_calibration`); a
//! channel the driver computes has no raw value. A block's samples are timed back from its end
//! time at the sensor's rate, the last at the end, as the driver times them
//! (`calculateStartTimeMs`, then the period added sample by sample), on the clock the end time is
//! on: the microcontroller's while streaming, the real-world clock's in a file.

use super::calibration::{
    CalibrationBlob, ImuCalibration, LIS2DW12_ACCEL, LIS2MDL_MAG, LSM6DS3_ACCEL, LSM6DS3_GYRO,
    LSM6DSV_ACCEL, LSM6DSV_GYRO,
};
use super::operational_config::OperationalConfig;
use super::payloads::rtc_ms;
use super::{FirmwareVersion, HardwareVersion, VERISENSE_GSR_PLUS, VERISENSE_PULSE_PLUS};
use crate::common::battery::{battery_percentage, battery_volts, BATTERY_ERROR_VOLTS};
use crate::common::kinematic::KinematicCalibration;

/// The data block sensor IDs (`DataBlockDetails.DATABLOCK_SENSOR_ID`; the firmware's SENSOR_IDS,
/// recordBuffers.h).
pub const ADC: u8 = 1;
pub const ACCEL_1: u8 = 2;
pub const GYRO_ACCEL2: u8 = 3;
pub const PPG: u8 = 4;
pub const BIOZ: u8 = 5;
pub const LSM6DSV: u8 = 6;
pub const LIGHT: u8 = 7;
pub const ALGO_HUB: u8 = 8;
pub const SKIN_TEMP: u8 = 9;
pub const FLICKER: u8 = 10;

/// The microcontroller clock's ticks in a minute, after which a block's ticks wrap.
pub const TICKS_PER_MINUTE: u32 = 60 * 32768;

/// The bytes before a block's samples: the sensor ID and the three tick bytes.
const BLOCK_HEADER: usize = 4;
/// A stream message's CRC, after the block (recordBuffers.c, streamSensorData).
const CRC_BYTES: usize = 2;
/// The LED currents a first-generation PPG block is streamed with, after its samples
/// (streamSensorData, STREAM_LED_CURRENT_BYTES).
const STREAM_LED_CURRENT_BYTES: usize = 16;

// --- The configuration -----------------------------------------------------------------------------

/// The LIS2DW12: its range code (0-3, ±2 g to ±16 g) and its rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lis2dw12 {
    pub range: u8,
    pub rate_hz: f64,
}

/// The LSM6DS3: the gyro's range code (0-3, 250-2000 dps) and the accel's (0 ±2 g, 1 ±16 g, 2 ±4 g,
/// 3 ±8 g), each where it is on, and the FIFO's rate, at which both enter the FIFO.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lsm6ds3 {
    pub gyro_range: Option<u8>,
    pub accel_range: Option<u8>,
    pub rate_hz: f64,
}

/// The LSM6DSV and the LIS2MDL behind its sensor hub: the accel's range code (0-3, ±2 g to ±16 g)
/// and rate, the gyro's (0-4, 125-2000 dps) and the mag's rate, each where it is on; and the
/// accel's operating mode (0 high-performance, 1-3 low-power modes 1-3) and the gyro's (0
/// high-performance, 1 low-power), each where its sensor is on, as the firmware ran them: 0 for
/// firmware without the modes (DEV-1638), which runs both high-performance. Decoding does not
/// depend on them: a sample's scale is its range's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lsm6dsv {
    pub accel: Option<(u8, f64)>,
    pub gyro: Option<(u8, f64)>,
    pub mag_rate_hz: Option<f64>,
    pub accel_op_mode: Option<u8>,
    pub gyro_op_mode: Option<u8>,
}

/// The PPG: the channels on, in the order a first-generation block holds them (red, IR, green,
/// blue: setupEnabledLedChannels, hal_max86xxx.c), its ADC range code (0-3) and its rate. On a
/// second-generation board (`hub`) the block is the MAX86176's, through the algorithm hub: from
/// firmware v2.02.000 a count and the green, IR and red channels on, signed, before it three
/// channels whichever are on, of which only green is what it is named (`hub_ppg_counted`,
/// `HUB_PPG_COLUMNS_WARNING`); blue is never among them, as the board has no blue LED.
/// `fw_control` is whether the firmware runs a Pulse+'s PPG itself, the hub only a bridge
/// (`ppg_fw_control_active`): its block is the same, at PPG_SR's rate over SMP_AVE's samples
/// (`fw_ppg_rate_hz`). `both_pds` is whether each of green, IR and red that is on carries both
/// of the photodiodes it is measured on (`ppg_both_pds_active`): two values each, the first as
/// without it, then the second.
#[derive(Debug, Clone, PartialEq)]
pub struct Ppg {
    pub red: bool,
    pub ir: bool,
    pub green: bool,
    pub blue: bool,
    pub adc_range: u8,
    pub rate_hz: f64,
    pub hub: bool,
    pub fw_control: bool,
    pub both_pds: bool,
}

/// The ADC's channels: the battery, the GSR at its range setting (0-3, or 4 for auto-range) and the
/// charging voltage, each where it is on, sampled together at one rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Adc {
    pub battery: bool,
    pub gsr_range: Option<u8>,
    pub vprog: bool,
    pub rate_hz: f64,
}

/// The VD6283: its gain and exposure indexes, whether slot 1 holds the dark channel, and its rate
/// index as a payload header holds it (0 not stored, 1-6 0.5-20 Hz, 7-15 reserved).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub gain_index: u8,
    pub exposure_index: u8,
    pub dark_channel: bool,
    pub rate_index: u8,
}

/// The MLX90632: its refresh code (0-7, 0.5-64 Hz) and whether it measures in extended mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinTemperature {
    pub refresh_code: u8,
    pub extended: bool,
}

/// What decoding a data block needs to know: the board, the firmware, and each sensor that is on
/// with the settings its samples depend on; None for a sensor that is off or the board does not
/// have.
#[derive(Debug, Clone, PartialEq)]
pub struct DataConfig {
    pub hardware: HardwareVersion,
    pub firmware: FirmwareVersion,
    pub accel1: Option<Lis2dw12>,
    pub gyro_accel2: Option<Lsm6ds3>,
    pub lsm6dsv: Option<Lsm6dsv>,
    pub ppg: Option<Ppg>,
    pub adc: Option<Adc>,
    pub light: Option<Light>,
    pub skin_temperature: Option<SkinTemperature>,
    /// Whether the Pulse+'s algorithm hub records what its algorithm finds (`ALGO_HUB_EN`), in
    /// blocks of its own (`algorithm_hub`).
    pub algorithm_hub: bool,
}

/// `LIS2DW12_ACCEL_RATE`: each ODR code's rate in high-performance mode and in low-power mode
/// (lis2dw12SamplingRatesHp and Lp, hal_lis2dw12.h). Code 2 is 12.5 Hz in either, as the LIS2DW12
/// datasheet has it (CTRL1, ODR): the driver has no high-performance entry for it and reads it as
/// power-down, 0 Hz. A code past 9 reads as 9, as the driver reads it.
pub(super) const LIS2DW12_RATES_HP: [f64; 10] = [
    0.0, 12.5, 12.5, 25.0, 50.0, 100.0, 200.0, 400.0, 800.0, 1600.0,
];
pub(super) const LIS2DW12_RATES_LP: [f64; 10] = [
    0.0, 1.6, 12.5, 25.0, 50.0, 100.0, 200.0, 200.0, 200.0, 200.0,
];

/// `LSM6DS3_RATE`, for the FIFO's rate (FIFO_CTRL5, ODR_FIFO), with the datasheet's two fastest,
/// 3.33 and 6.66 kHz, as the table's doubling continues: the driver reads them as 1.66 kHz. A code
/// past 10 reads as 10.
pub(super) const LSM6DS3_FIFO_RATES: [f64; 11] = [
    0.0, 12.5, 26.0, 52.0, 104.0, 208.0, 416.0, 833.0, 1666.0, 3332.0, 6664.0,
];

/// `LSM6DSV_RATE`: ODR_XL and ODR_G; a code past 12 reads as 12, as the driver reads it.
pub(super) const LSM6DSV_RATES: [f64; 13] = [
    0.0, 1.875, 7.5, 15.0, 30.0, 60.0, 120.0, 240.0, 480.0, 960.0, 1920.0, 3840.0, 7680.0,
];

/// `LIS2MDL_RATE`: the mag's output (sensor-hub) rate codes.
pub(super) const MAG_RATES: [f64; 4] = [15.0, 30.0, 60.0, 120.0];

/// `MAX86916_SAMPLE_RATE` (PPG_SR, setPpgSampleRateHzFromConfigByte in hal_max86xxx.c).
pub(super) const PPG_RATES: [f64; 8] = [50.0, 100.0, 200.0, 400.0, 800.0, 1000.0, 1600.0, 3200.0];

/// The samples the MAX86916 averages into each one in its FIFO, by SMP_AVE (MAX86916 datasheet,
/// FIFO Configuration register): 1 to 32, and 32 for the codes past it.
pub(super) const PPG_AVERAGING: [f64; 8] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 32.0, 32.0];

/// The firmware from which a second-generation PPG block (the MAX86176's, through the algorithm
/// hub) starts with its sample count and holds only the green, IR and red channels on, from which
/// those are the true green (photodiode 1), IR and red (photodiode 2) as signed values
/// (`HUB_PPG_COLUMNS_WARNING` says what they were before), and from which PPG_SR can run it at 200
/// Hz: v2.02.000 (the firmware's storage format doc, §4.4, and how the firmware drains the hub into
/// a block).
///
/// The counted, signed layout and the 200 Hz rate are keyed to firmware v2.02.000, the release that
/// is to carry them; a build that writes them but reports an older version is read with the older
/// layout.
pub const HUB_PPG_COUNTED: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 0,
};

/// The hub PPG's rate, one sample per MAX86176 frame: 25 Hz, or 200 Hz from PPG_SR's code 2 (the
/// doc, §4.4).
const HUB_PPG_RATE_HZ: f64 = 25.0;
const HUB_PPG_FAST_RATE_HZ: f64 = 200.0;
const HUB_PPG_FAST_CODE: i64 = 2;

/// Whether a second-generation PPG block is the counted layout, `[count][count samples of the
/// channels on]`, by the firmware that wrote it (`HUB_PPG_COUNTED`); before it, the block is
/// samples of green, IR and red with no count.
pub fn hub_ppg_counted(firmware: FirmwareVersion) -> bool {
    firmware >= HUB_PPG_COUNTED
}

/// Whether the PPG records, from its channel enables (GEN_CFG_1, or a payload header's byte 17):
/// any of them on a first-generation board. On a second-generation one blue is ignored from
/// v2.02.000, which has no blue LED to record and records no hub PPG for blue alone (the doc,
/// §4.4); before it, any of the four started the hub's PPG.
pub(super) fn ppg_records(
    hub: bool,
    firmware: FirmwareVersion,
    red: bool,
    ir: bool,
    green: bool,
    blue: bool,
) -> bool {
    red || ir || green || (blue && !(hub && hub_ppg_counted(firmware)))
}

/// The PPG's rate from its PPG_SR and SMP_AVE codes. The MAX86916's is its sample rate over the
/// samples it averages into each (`PPG_RATES`, `PPG_AVERAGING`). The hub's MAX86176 runs at 25 Hz,
/// or from v2.02.000 at 200 Hz where PPG_SR is 2 (200 Hz) or above; it averages nothing, and
/// earlier firmware ignored PPG_SR for it (the doc, §4.4, and the rate the firmware sets the hub's
/// PPG to for a configuration). The 200 Hz rate is keyed to v2.02.000, as the layout is
/// (`HUB_PPG_COUNTED`): a build that runs it but reports an older version is read at 25 Hz.
///
/// Where the firmware runs the PPG itself (`fw_control`, `ppg_fw_control_active`, from v2.02.000)
/// the rate is the MAX86916's rule again, PPG_SR's rate over SMP_AVE's samples, with PPG_SR as
/// given: a payload header's byte 21 holds the code the firmware ran. An operational
/// configuration's code is the one asked for, which the firmware may step down first
/// (`fw_ppg_sample_rate_code`), and `DataConfig::of` takes that step before it comes here
/// (verisense-firmware's sensor hub doc, §4.4, and its storage format doc, §4.4).
pub(super) fn ppg_rate_hz(
    hub: bool,
    firmware: FirmwareVersion,
    fw_control: bool,
    sample_rate_code: i64,
    average_code: i64,
) -> f64 {
    if !hub || fw_control {
        at(&PPG_RATES, sample_rate_code) / at(&PPG_AVERAGING, average_code)
    } else if hub_ppg_counted(firmware) && sample_rate_code >= HUB_PPG_FAST_CODE {
        HUB_PPG_FAST_RATE_HZ
    } else {
        HUB_PPG_RATE_HZ
    }
}

/// The frame clock the firmware runs the MAX86176 on where it runs the PPG itself
/// (PPG_FW_CONTROL): the AFE's own 32.000 kHz oscillator, which every PPG_SR and SMP_AVE pair
/// divides exactly (verisense-firmware's sensor hub doc, §4.4; MAX86176_PPG_FRAME_CLK_HZ,
/// max86176_ppg.h).
const FW_PPG_FRAME_CLOCK_HZ: f64 = 32000.0;

/// The frame clocks one frame of that setup takes, three measurements of four 117.1 µs exposures
/// (the MAX86176 datasheet's tMEASUREMENT; max86176Ppg_frameClocksPerFrame, max86176_ppg.c). The
/// frame divider has to be greater.
const FW_PPG_FRAME_CLOCKS: f64 = 133.0;

/// The PPG_SR code the firmware runs where it runs a Pulse+'s PPG itself (PPG_FW_CONTROL), for an
/// operational configuration's PPG_SR (byte 60, bits 4-2) and SMP_AVE (byte 59, bits 7-5): the code
/// asked for, stepped down one code at a time, SMP_AVE kept, while the frame divider, 32000 ×
/// SMP_AVE's samples ÷ PPG_SR's rate, is no greater than the 133 frame clocks a frame takes. So the
/// fastest it runs is 200 Hz: PPG_SR 400 Hz and above with SMP_AVE 1 run at 200 Hz, as does
/// 1000 Hz with SMP_AVE 4 (800 / 4). Code 0 always fits (verisense-firmware:
/// algoHubStream_fwPpgRateForConfig, hal_algoHubStream.c; its sensor hub doc, §4.4).
///
/// A payload header's byte 21 records the code the firmware ran, so a logged payload's rate needs
/// no step; predicting a stream's rate from an operational configuration does.
pub fn fw_ppg_sample_rate_code(sample_rate_code: i64, average_code: i64) -> i64 {
    let divider =
        |code: i64| FW_PPG_FRAME_CLOCK_HZ * at(&PPG_AVERAGING, average_code) / at(&PPG_RATES, code);
    let mut code = sample_rate_code.clamp(0, PPG_RATES.len() as i64 - 1);
    while code > 0 && divider(code) <= FW_PPG_FRAME_CLOCKS {
        code -= 1;
    }
    code
}

/// The rate the firmware runs a Pulse+'s PPG at where it runs it itself (PPG_FW_CONTROL), for an
/// operational configuration's PPG_SR and SMP_AVE codes: the rate of the PPG_SR code it runs
/// (`fw_ppg_sample_rate_code`) over SMP_AVE's samples, as the first generation's MAX86916 has it
/// (50 to 3200 Hz over 1, 2, 4, 8, 16, then 32 for codes 5-7). So 1.5625 to 200 Hz: 25 Hz is
/// PPG_SR 50 Hz with SMP_AVE 2 (verisense-firmware's sensor hub doc, §4.4).
pub fn fw_ppg_rate_hz(sample_rate_code: i64, average_code: i64) -> f64 {
    at(
        &PPG_RATES,
        fw_ppg_sample_rate_code(sample_rate_code, average_code),
    ) / at(&PPG_AVERAGING, average_code)
}

/// The firmware from which a Pulse+ with the algorithm hub runs its PPG itself where the
/// operational configuration's PPG_FW_CONTROL asks: v2.02.000 (verisense-firmware's operational
/// configuration doc, §3.4, and its sensor hub doc, §4.4). Earlier firmware ignores the bit, and
/// copies it into a payload header's byte 29 without acting on it, so a header's bit is read by the
/// firmware that wrote it.
pub const PPG_FW_CONTROL_MIN_FIRMWARE: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 0,
};

/// GEN_CFG_3's PPG_FW_CONTROL (bit 7) and ALGO_HUB_EN (bit 5): the operational configuration's
/// byte 4, which a payload header's byte 29 copies.
const PPG_FW_CONTROL: u8 = 0x80;
pub(super) const ALGO_HUB_EN: u8 = 0x20;
/// GEN_CFG_1's green, red and IR enables (0x40, 0x20, 0x10): the operational configuration's byte
/// 2, whose channel bits a payload header's byte 17 holds the same.
const GREEN_RED_IR: u8 = 0x70;

/// Whether the firmware runs a Pulse+'s PPG itself (PPG_FW_CONTROL), from GEN_CFG_1 and GEN_CFG_3:
/// the operational configuration's bytes 2 and 4, or a payload header's bytes 17 and 29. The hub
/// then only bridges: the firmware sets up the MAX86176, regulates its LEDs (AGC) and turns the
/// visible ones off while the sensor is off skin, and no algorithm runs, so there is no algorithm
/// block (sensor ID 8). The PPG block (sensor ID 4) is the counted layout as ever, at PPG_SR's
/// rate over SMP_AVE's samples, 200 Hz at most (`fw_ppg_rate_hz`), up to 24 samples a block above
/// 25 Hz.
///
/// It applies where the board and firmware have it (`has_ppg_fw_control`), GEN_CFG_3's bit 7 is set
/// and its ALGO_HUB_EN clear (with ALGO_HUB_EN set the algorithm runs, and the bit is ignored), and
/// GEN_CFG_1 has one of green, IR and red on (verisense-firmware's operational configuration doc,
/// §3.4; its storage format doc, header byte 29; its sensor hub doc, §4.4).
pub fn ppg_fw_control_active(
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
    gen_cfg_1: u8,
    gen_cfg_3: u8,
) -> bool {
    has_ppg_fw_control(hardware, firmware)
        && gen_cfg_3 & PPG_FW_CONTROL != 0
        && gen_cfg_3 & ALGO_HUB_EN == 0
        && gen_cfg_1 & GREEN_RED_IR != 0
}

/// Whether a board has the algorithm hub, a MAX32674C between the microcontroller and the PPG's
/// MAX86176: a Pulse+ from revision 9, SR68-9 and SR68-10 (shimmer_boards.c,
/// ShimBrd_isMax32674CSupportedForHwVersion).
pub fn has_algorithm_hub(hardware: HardwareVersion) -> bool {
    hardware.major == VERISENSE_PULSE_PLUS && hardware.minor >= 9
}

/// Whether a board and firmware have PPG_FW_CONTROL: a Pulse+ from revision 9 (SR68-9 and SR68-10),
/// whose MAX86176 is behind the MAX32674C hub, on firmware from v2.02.000
/// (`PPG_FW_CONTROL_MIN_FIRMWARE`).
pub fn has_ppg_fw_control(hardware: HardwareVersion, firmware: FirmwareVersion) -> bool {
    has_algorithm_hub(hardware) && firmware >= PPG_FW_CONTROL_MIN_FIRMWARE
}

/// The firmware from which a Pulse+ with the algorithm hub records both photodiodes of each PPG
/// colour where the operational configuration's PPG_BOTH_PDS asks: v2.02.000 (verisense-firmware's
/// operational configuration doc, §3.4). Earlier firmware ignores the bit, which was PPG_VIA_HUB
/// and no released host wrote, and copies it into a payload header's byte 29 without acting on it.
pub const PPG_BOTH_PDS_MIN_FIRMWARE: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 0,
};

/// GEN_CFG_3's PPG_BOTH_PDS (bit 6): the operational configuration's byte 4, which a payload
/// header's byte 29 copies.
const PPG_BOTH_PDS: u8 = 0x40;

/// Whether a Pulse+'s PPG block carries both photodiodes of each of green, IR and red that is on
/// (PPG_BOTH_PDS), from GEN_CFG_1 and GEN_CFG_3: the operational configuration's bytes 2 and 4, or
/// a payload header's bytes 17 and 29. The MAX86176 measures each LED on two photodiodes, green on
/// PD1 and PD3, IR and red on PD2 and PD1; without the bit the block holds each LED's first, the one
/// its exposure control holds in range. With it each is followed by its second, which nothing
/// regulates, so that it can read full scale. The block is the counted layout as ever, at its rate,
/// with 6 bytes for each of green, IR and red on in place of 3 (`hub_ppg_channels`).
///
/// It applies where the board and firmware have it (`has_ppg_both_pds`), GEN_CFG_3's bit 6 is set
/// and GEN_CFG_1 has one of green, IR and red on, whoever runs the PPG: the hub's algorithm or the
/// firmware itself (`ppg_fw_control_active`) (verisense-firmware's operational configuration doc,
/// §3.4; its storage format doc, header byte 29 and §4.4; its sensor hub doc, §4.3).
pub fn ppg_both_pds_active(
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
    gen_cfg_1: u8,
    gen_cfg_3: u8,
) -> bool {
    has_ppg_both_pds(hardware, firmware)
        && gen_cfg_3 & PPG_BOTH_PDS != 0
        && gen_cfg_1 & GREEN_RED_IR != 0
}

/// Whether a board and firmware have PPG_BOTH_PDS: a Pulse+ from revision 9 (SR68-9 and SR68-10),
/// whose MAX86176 is behind the MAX32674C hub, on firmware from v2.02.000
/// (`PPG_BOTH_PDS_MIN_FIRMWARE`).
pub fn has_ppg_both_pds(hardware: HardwareVersion, firmware: FirmwareVersion) -> bool {
    has_algorithm_hub(hardware) && firmware >= PPG_BOTH_PDS_MIN_FIRMWARE
}

/// `ADC_SAMPLING_RATES`: 32768 Hz divided by the code's divider, as the driver lists them; a code
/// past 42 reads as 42, as the driver reads it.
pub(super) const ADC_RATES: [f64; 43] = [
    0.0, 32768.0, 16384.0, 8192.0, 6553.6, 4096.0, 3276.8, 2048.0, 1638.4, 1310.72, 1024.0, 819.2,
    655.36, 512.0, 409.6, 327.68, 256.0, 204.8, 163.84, 128.0, 102.4, 81.92, 64.0, 51.2, 40.96,
    32.0, 25.6, 20.48, 16.0, 12.8, 10.24, 8.0, 6.4, 5.12, 4.0, 3.2, 2.56, 2.0, 1.6, 1.28, 1.0, 0.8,
    0.64,
];

/// `SensorVD6283.EXPOSURE_US_TABLE` and `GAIN_8P8_TABLE` (vd6283_exposureIndexToUs and
/// vd6283_gainIndexToValue, App_vd6283tx.c).
const LIGHT_EXPOSURE_US: [i32; 8] = [100000, 1600, 6400, 12800, 25600, 51200, 102400, 204800];
const LIGHT_GAIN_8P8: [i32; 8] = [
    0x0100, 0x01AB, 0x0280, 0x0500, 0x0A00, 0x1900, 0x3200, 0x42AB,
];
/// `VD6283_RATE`: the rate indexes' rates (slowSensorRateMs, hal_slowSensorSampler.c).
const LIGHT_RATES: [f64; 7] = [0.0, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0];
const LIGHT_MIN_RATE_HZ: f64 = 0.5;
const LIGHT_MAX_RATE_HZ: f64 = 20.0;

/// `SensorMLX90632.REFRESH_HZ_TABLE`.
const SKIN_TEMPERATURE_REFRESH_HZ: [f64; 8] = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];

pub(super) fn at<const N: usize>(table: &[f64; N], code: i64) -> f64 {
    table[code.clamp(0, N as i64 - 1) as usize]
}

impl DataConfig {
    /// A board and firmware with every sensor off, for the sensors to be set on it one by one (a
    /// payload header's, say).
    pub fn new(hardware: HardwareVersion, firmware: FirmwareVersion) -> DataConfig {
        DataConfig {
            hardware,
            firmware,
            accel1: None,
            gyro_accel2: None,
            lsm6dsv: None,
            ppg: None,
            adc: None,
            light: None,
            skin_temperature: None,
            algorithm_hub: false,
        }
    }

    /// What the operational configuration sets, for the board and firmware it was read with, as
    /// the firmware reads it: a sensor is on where its enable bit is and the board has it
    /// (`OperationalConfig::sensor_enabled`), and its settings are its fields'. The driver reads
    /// the same fields where it has them, but the GSR's range from the ADC oversampling's bits,
    /// and not the second generation's at all.
    ///
    /// The ambient light's rate index is the one the firmware runs it at, which it writes into a
    /// payload header (the operational configuration doc, §9): the configured index, or 1 Hz for
    /// one that is off (0) or past the table.
    ///
    /// Whether the firmware runs a Pulse+'s PPG itself is the configuration's
    /// (`OperationalConfig::ppg_fw_control_active`), on the firmware it was read with: a stream
    /// carries no payload header to say so. Its rate is then PPG_SR's over SMP_AVE's, PPG_SR first
    /// stepped down as the firmware steps it (`fw_ppg_rate_hz`).
    pub fn of(config: &OperationalConfig) -> DataConfig {
        let on = |key: &str| config.sensor_enabled(key) == Some(true);
        let get = |key: &str| config.get(key).unwrap_or(0);
        let hardware = config.hardware();
        let second_generation = hardware.is_second_generation();

        let accel1 = on("accel1").then(|| {
            let mode = get("accel1_mode");
            let code = get("accel1_rate");
            Lis2dw12 {
                range: get("accel1_range") as u8,
                // MODE 0 is low-power; the driver reads 2 and 3 as high-performance.
                rate_hz: if mode == 0 {
                    at(&LIS2DW12_RATES_LP, code)
                } else {
                    at(&LIS2DW12_RATES_HP, code)
                },
            }
        });
        let (gyro, accel2) = (on("gyro"), on("accel2"));
        let gyro_accel2 = (!second_generation && (gyro || accel2)).then(|| Lsm6ds3 {
            gyro_range: gyro.then(|| get("gyro_range") as u8),
            accel_range: accel2.then(|| get("accel2_range") as u8),
            rate_hz: at(&LSM6DS3_FIFO_RATES, get("accel2_gyro_fifo_rate")),
        });
        let mag = on("mag");
        // The modes and rates as the firmware runs them (`OperationalConfig::lsm6dsv_run`).
        let run = config.lsm6dsv_run();
        let lsm6dsv = (second_generation && (gyro || accel2 || mag)).then(|| Lsm6dsv {
            accel: accel2.then(|| {
                (
                    get("lsm6dsv_accel_range") as u8,
                    at(&LSM6DSV_RATES, run.map_or(0, |r| r.accel_rate as i64)),
                )
            }),
            gyro: gyro.then(|| {
                (
                    get("lsm6dsv_gyro_range").min(4) as u8,
                    at(&LSM6DSV_RATES, run.map_or(0, |r| r.gyro_rate as i64)),
                )
            }),
            mag_rate_hz: mag.then(|| at(&MAG_RATES, get("mag_rate"))),
            accel_op_mode: accel2.then(|| run.map_or(0, |r| r.accel_op_mode)),
            gyro_op_mode: gyro.then(|| run.map_or(0, |r| r.gyro_op_mode)),
        });
        let (red, ir, green, blue) = (on("ppg_red"), on("ppg_ir"), on("ppg_green"), on("ppg_blue"));
        let firmware = config.firmware();
        let hub = second_generation;
        let fw_control = config.ppg_fw_control_active();
        let average = get("ppg_sample_average");
        // The code the firmware runs, where it runs the PPG itself; a payload header records it.
        let sample_rate = if fw_control {
            fw_ppg_sample_rate_code(get("ppg_sample_rate"), average)
        } else {
            get("ppg_sample_rate")
        };
        let both_pds = config.ppg_both_pds_active();
        let ppg = ppg_records(hub, firmware, red, ir, green, blue).then(|| Ppg {
            red,
            ir,
            green,
            blue,
            adc_range: get("ppg_adc_resolution") as u8,
            rate_hz: ppg_rate_hz(hub, firmware, fw_control, sample_rate, average),
            hub,
            fw_control,
            both_pds,
        });
        let (battery, gsr, vprog) = (on("vbatt"), on("gsr"), on("vprog"));
        let adc = (battery || gsr || vprog).then(|| Adc {
            battery,
            gsr_range: gsr.then(|| get("gsr_range").min(4) as u8),
            vprog,
            rate_hz: at(&ADC_RATES, get("adc_sampling_rate")),
        });
        let light = on("ambient_light").then(|| {
            let index = get("light_sample_rate");
            Light {
                gain_index: get("light_gain") as u8,
                exposure_index: get("light_exposure") as u8,
                dark_channel: get("light_dark_channel") != 0,
                rate_index: if (1..=6).contains(&index) {
                    index as u8
                } else {
                    2
                },
            }
        });
        let skin_temperature = on("skin_temperature").then(|| SkinTemperature {
            refresh_code: get("skin_temperature_refresh_rate") as u8,
            extended: get("skin_temperature_measurement") == 1,
        });
        DataConfig {
            accel1,
            gyro_accel2,
            lsm6dsv,
            ppg,
            adc,
            light,
            skin_temperature,
            algorithm_hub: on("algo_hub"),
            ..DataConfig::new(hardware, firmware)
        }
    }

    /// The rate a sensor's samples are timed at (`getSamplingRateForSensor`): the LSM6DSV's
    /// accel's, or its gyro's without it, or its mag's without either; the PPG's as `ppg_rate_hz`
    /// gives it, the MAX86916's divided by the samples it averages into each (the driver takes the
    /// undivided rate) and the hub's 25 or 200 Hz, or where the firmware runs it the MAX86916's
    /// rule, 200 Hz at most (the driver takes the MAX86916's table); the ambient light's as
    /// `light_rate_hz` gives it; and the algorithm hub's 25 Hz. None for a sensor that is off, and
    /// for the IDs no block of a sensor here carries.
    pub fn sampling_rate(&self, sensor_id: u8) -> Option<f64> {
        match sensor_id {
            ADC => self.adc.map(|a| a.rate_hz),
            ACCEL_1 => self.accel1.map(|a| a.rate_hz),
            GYRO_ACCEL2 => self.gyro_accel2.map(|g| g.rate_hz),
            PPG => self.ppg.as_ref().map(|p| p.rate_hz),
            LSM6DSV => self.lsm6dsv.and_then(|d| {
                d.accel
                    .map(|a| a.1)
                    .or(d.gyro.map(|g| g.1))
                    .or(d.mag_rate_hz)
            }),
            LIGHT => self.light.map(|l| light_rate_hz(&l)),
            SKIN_TEMP => self.skin_temperature.map(|s| skin_temperature_rate_hz(&s)),
            ALGO_HUB => self.algorithm_hub.then_some(ALGORITHM_HUB_RATE_HZ),
            _ => None,
        }
    }

    /// The sampling-rate limits that judge whether a block follows on from the sensor's block
    /// before it (`UtilCsvSplitting`): the rate its samples have between the two blocks' ends
    /// must be inside them (`is_continuous`). ±10% of the sensor's rate
    /// (`calculateSamplingRateLimits`), but for the two slow sensors, whose blocks come seconds
    /// apart and whose cadence jitters (`seedSlowSensorGapWindow`): from their rate over 1.5, so
    /// that a lost block, which halves the rate, is a gap, to 1.1 times it; the ambient light's
    /// over its whole table (0.5-20 Hz) where its rate is not known; the skin temperature's widened
    /// a further 15% each way for its conversions' slip. None for a sensor that is off.
    pub fn gap_window(&self, sensor_id: u8) -> Option<(f64, f64)> {
        match sensor_id {
            LIGHT => self.light.map(|l| {
                let (low, high) = if light_rate_known(&l) {
                    let rate = light_rate_hz(&l);
                    (rate, rate)
                } else {
                    (LIGHT_MIN_RATE_HZ, LIGHT_MAX_RATE_HZ)
                };
                (low / SLOW_SENSOR_MAX_INTER_BLOCK_GAP_RATIO, high * UPPER)
            }),
            SKIN_TEMP => self.skin_temperature.map(|s| {
                let rate = skin_temperature_rate_hz(&s);
                (
                    (rate / SLOW_SENSOR_CONVERSION_SLIP_TOLERANCE)
                        / SLOW_SENSOR_MAX_INTER_BLOCK_GAP_RATIO,
                    (rate * SLOW_SENSOR_CONVERSION_SLIP_TOLERANCE) * UPPER,
                )
            }),
            _ => self
                .sampling_rate(sensor_id)
                .map(|rate| (rate * LOWER, rate * UPPER)),
        }
    }
}

// `UtilCsvSplitting.FILE_GAP_TOLERANCE_MULTIPLIER`.
const UPPER: f64 = 1.1;
const LOWER: f64 = 0.9;
const SLOW_SENSOR_MAX_INTER_BLOCK_GAP_RATIO: f64 = 1.5;
const SLOW_SENSOR_CONVERSION_SLIP_TOLERANCE: f64 = 1.15;

/// Whether the ambient light's rate index is one of the table's (`VD6283_RATE.isStorable`): 0 is
/// a payload header from firmware before v2.02.000, which did not store it, and 7-15 are
/// reserved, which no firmware writes.
pub fn light_rate_known(light: &Light) -> bool {
    (1..=6).contains(&light.rate_index)
}

/// The VD6283's exposure in microseconds (`getExposureUs`): an index past the table reads as
/// index 0's.
fn light_exposure_us(light: &Light) -> i32 {
    LIGHT_EXPOSURE_US
        .get(light.exposure_index as usize)
        .copied()
        .unwrap_or(LIGHT_EXPOSURE_US[0])
}

/// The ambient light's rate (`SensorVD6283.getRateFreq`): its rate, but no faster than the chip
/// can measure at its exposure (one over it, and 20 Hz at most), which the firmware's rate is held
/// to as well (the doc, §4); and where the rate is not known, that bound alone.
pub fn light_rate_hz(light: &Light) -> f64 {
    let exposure_limit_hz = LIGHT_MAX_RATE_HZ.min(1e6 / light_exposure_us(light) as f64);
    if light_rate_known(light) {
        LIGHT_RATES[light.rate_index as usize].min(exposure_limit_hz)
    } else {
        exposure_limit_hz
    }
}

/// The skin temperature's output rate (`SensorMLX90632.getRateFreq`): the refresh rate over the
/// sub-measurements each output takes, 2 in medical mode and 3 in extended.
pub fn skin_temperature_rate_hz(skin: &SkinTemperature) -> f64 {
    SKIN_TEMPERATURE_REFRESH_HZ[(skin.refresh_code & 0x07) as usize]
        / if skin.extended { 3.0 } else { 2.0 }
}

/// Whether a block follows on from the sensor's block before it: the rate of its samples over
/// the time between the two blocks' end times (`UtilVerisenseDriver.calcSamplingRate`) is inside
/// the window (`UtilCsvSplitting.isSamplingRateOutsideOfLimits`). A rate that cannot be worked out
/// (no samples, or the same end time) is not, as the driver reports it.
pub fn is_continuous(
    window: (f64, f64),
    previous_end_ms: f64,
    end_ms: f64,
    samples: usize,
) -> bool {
    if samples == 0 {
        return false;
    }
    let rate = samples as f64 / ((end_ms - previous_end_ms) / 1000.0);
    !rate.is_nan() && !(rate < window.0 || rate > window.1)
}

// --- The samples -----------------------------------------------------------------------------------

/// One channel's value: the driver's name for the channel and its calibrated units, the raw value
/// the block holds (None for a channel the driver computes) and the calibrated one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Value {
    pub channel: &'static str,
    pub units: &'static str,
    pub raw: Option<f64>,
    pub calibrated: f64,
}

/// A sample: its time in milliseconds, on the clock of its block's end time, and its channels.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub time_ms: f64,
    pub values: Vec<Value>,
}

impl Sample {
    /// The value of a channel, by its name.
    pub fn value(&self, channel: &str) -> Option<&Value> {
        self.values.iter().find(|v| v.channel == channel)
    }
}

/// A data block decoded.
#[derive(Debug, Clone, PartialEq)]
pub struct DataBlock {
    pub sensor_id: u8,
    /// The ticks of the block's last sample, as the block holds them.
    pub end_ticks: u32,
    /// The time of its last sample.
    pub end_time_ms: f64,
    /// The rate its samples are timed at (`DataConfig::sampling_rate`).
    pub sampling_rate: f64,
    /// The samples in order. An LSM6DSV block's are its accel's, then its gyro's, then its mag's.
    pub samples: Vec<Sample>,
    /// Whether the block follows on from the sensor's block before it, by the sensor's gap window
    /// (`is_continuous`); None for the sensor's first.
    pub continuous: Option<bool>,
}

/// What decoding carries from one block to the next: the minutes the streamed ticks have wrapped,
/// the battery's charge as the driver last estimated it, each sensor's last block's end time, and
/// the device's calibration where a host has given it.
#[derive(Debug, Clone)]
pub struct DataState {
    minutes: i64,
    last_ticks: Option<u32>,
    battery_percentage: f64,
    last_end_ms: [Option<f64>; 11],
    calibration: Option<CalibrationBlob>,
}

impl Default for DataState {
    fn default() -> Self {
        DataState {
            minutes: 0,
            last_ticks: None,
            battery_percentage: -1.0,
            last_end_ms: [None; 11],
            calibration: None,
        }
    }
}

impl DataState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Calibrates the inertial sensors' samples from the next block on with the device's
    /// calibration blob, as read from it: each sensor with the blob's block for the range it is
    /// at, and with its default calibration where the blob has no such block, as a parser falls
    /// back (verisense-firmware: docs/VERISENSE_CALIBRATION.md, §2.2 and §8). The LSM6DS3's accel
    /// takes the block for its full scale, which the seed's sensitivities order ±2 g to ±16 g, not
    /// the register's code. None goes back to the defaults for every sensor.
    pub fn set_calibration(&mut self, calibration: Option<CalibrationBlob>) {
        self.calibration = calibration;
    }

    /// Forgets each sensor's last block, so that the next of each follows on from none: the file
    /// parser starts afresh at a configuration change, a reset, and midday or midnight between
    /// payloads (`AsmBinaryFileParse.writeAllStringBuildersToFiles`). The battery's estimate is
    /// kept, as the driver keeps it on the device.
    pub fn restart(&mut self) {
        self.last_end_ms = [None; 11];
    }

    /// A streamed block's end time from its ticks (`VerisenseDevice.parseDataBlockMetaData`):
    /// the stream carries only the ticks, so the minutes are counted here, one each time the
    /// ticks go back, from 0 at the first block. One count serves every sensor, as the firmware
    /// streams each block as it reads it, its ticks taken at the read (processCurrentPayloadRecBuffer,
    /// recordBuffers.c). A stream with no block for a minute or more loses that minute.
    fn stream_end_time_ms(&mut self, ticks: u32) -> f64 {
        if self.last_ticks.is_some_and(|last| ticks < last) {
            self.minutes += 1;
        }
        self.last_ticks = Some(ticks);
        rtc_ms(self.minutes, ticks as i64)
    }
}

/// Decodes a STREAMING message's payload (`message::Message::payload`, its CRC already checked):
/// the data block, then the 16 bytes of LED currents a first-generation PPG block is streamed
/// with, then the CRC (recordBuffers.c, streamSensorData). Its end time is its ticks with the
/// minutes counted in `state`, so on the microcontroller's clock from the minute the stream's
/// first block was in.
///
/// The samples are those the block holds: the firmware streams what it read, and the driver,
/// which counts a full FIFO's samples whatever the length, throws on a shorter block.
pub fn decode_stream_payload(
    config: &OperationalConfig,
    payload: &[u8],
    state: &mut DataState,
) -> Result<DataBlock, String> {
    let config = DataConfig::of(config);
    if payload.len() < BLOCK_HEADER + CRC_BYTES {
        return Err(format!(
            "a stream payload is at least {} bytes; this is {}",
            BLOCK_HEADER + CRC_BYTES,
            payload.len()
        ));
    }
    let mut end = payload.len() - CRC_BYTES;
    if payload[0] == PPG && !config.hardware.is_second_generation() {
        if end < BLOCK_HEADER + STREAM_LED_CURRENT_BYTES {
            return Err(format!(
                "a PPG stream payload holds {} bytes of LED currents; this is {} bytes",
                STREAM_LED_CURRENT_BYTES,
                payload.len()
            ));
        }
        end -= STREAM_LED_CURRENT_BYTES;
    }
    let block = &payload[..end];
    let end_time_ms = state.stream_end_time_ms(end_ticks(block));
    decode_data_block(&config, block, end_time_ms, state)
}

fn end_ticks(block: &[u8]) -> u32 {
    u32::from_le_bytes([block[1], block[2], block[3], 0])
}

/// Decodes a data block, `[sensor ID][ticks, 3 bytes][samples]`, whose last sample was at
/// `end_time_ms`. Refused for a sensor ID with no decoder (none, BioZ, flicker and any past them:
/// the firmware emits no BioZ or flicker blocks), for a sensor the configuration has off, for a
/// sensor whose rate is off (its samples cannot be timed: the driver times them at an infinite
/// period), and for samples that are not whole or not the count a block starts with (the
/// LSM6DSV's, the algorithm hub's, and the hub PPG's from firmware v2.02.000).
pub fn decode_data_block(
    config: &DataConfig,
    block: &[u8],
    end_time_ms: f64,
    state: &mut DataState,
) -> Result<DataBlock, String> {
    decode(config, block, BlockTime::at(end_time_ms, 0.0), state)
}

/// Decodes a block of a payload a device logged, whose last sample was at `end_time_ms` on the
/// microcontroller's clock, onto the real-world clock `offset_ms` from it: each sample is timed
/// back from the end on the microcontroller's clock and then moved by the offset, as the file
/// parser times them (`PayloadContentsDetailsV8orAbove.applyRwcOffsetToDataBlockRwcClockTimestamps`,
/// then `parseDataBlockData` from the block's start). Its end time, and the time its continuity is
/// judged by, is the end plus the offset. Before payload design v11 the blocks carry the
/// real-world clock's ticks, and the offset is 0. Refused as `decode_data_block` refuses.
pub fn decode_logged_block(
    config: &DataConfig,
    block: &[u8],
    end_time_ms: f64,
    offset_ms: f64,
    state: &mut DataState,
) -> Result<DataBlock, String> {
    decode(config, block, BlockTime::at(end_time_ms, offset_ms), state)
}

/// A block's end time on the clock its ticks are on, and the offset its samples are moved by.
#[derive(Debug, Clone, Copy)]
struct BlockTime {
    end_ms: f64,
    offset_ms: f64,
}

impl BlockTime {
    fn at(end_ms: f64, offset_ms: f64) -> BlockTime {
        BlockTime { end_ms, offset_ms }
    }

    /// The end on the clock the samples are given on.
    fn end(&self) -> f64 {
        self.end_ms + self.offset_ms
    }
}

fn decode(
    config: &DataConfig,
    block: &[u8],
    at: BlockTime,
    state: &mut DataState,
) -> Result<DataBlock, String> {
    if block.len() < BLOCK_HEADER {
        return Err(format!(
            "a data block is at least {} bytes; this is {}",
            BLOCK_HEADER,
            block.len()
        ));
    }
    let sensor_id = block[0];
    let data = &block[BLOCK_HEADER..];
    let off = |what: &str| {
        let article = match what.as_bytes()[0] {
            b'a' | b'A' => "an",
            _ => "a",
        };
        format!(
            "{} {} block, but the configuration has the {} off",
            article, what, what
        )
    };
    let rate = config.sampling_rate(sensor_id);
    let device = state.calibration.as_ref();
    let samples = match sensor_id {
        ACCEL_1 => {
            let a = config.accel1.ok_or_else(|| off("LIS2DW12"))?;
            let default = accel_calibration(a.range, LIS2DW12_ALIGNMENT);
            let calibration = InertialCalibration::of(device, LIS2DW12_ACCEL, a.range & 3, default);
            timed(data, 6, rate, at, |s| {
                xyz(ACCEL1, ACCELERATION, &calibration, s)
            })?
        }
        GYRO_ACCEL2 => {
            let g = config.gyro_accel2.ok_or_else(|| off("LSM6DS3"))?;
            let gyro = g.gyro_range.map(|r| {
                let default =
                    calibration(LSM6DS3_GYRO_SENSITIVITY[r as usize & 3], LSM6DS3_ALIGNMENT);
                InertialCalibration::of(device, LSM6DS3_GYRO, r & 3, default)
            });
            // The accel's range codes are the register's: 0 ±2 g, 1 ±16 g, 2 ±4 g, 3 ±8 g.
            let accel = g.accel_range.map(|r| {
                let full_scale = [0, 3, 1, 2][r as usize & 3];
                let default = accel_calibration(full_scale, LSM6DS3_ALIGNMENT);
                InertialCalibration::of(device, LSM6DS3_ACCEL, full_scale, default)
            });
            let size = 6 * (gyro.is_some() as usize + accel.is_some() as usize);
            // The gyro first, then the accel (the doc, §4.2).
            timed(data, size, rate, at, |s| {
                let mut values = Vec::new();
                let mut at = 0;
                if let Some(c) = &gyro {
                    values.extend(xyz(GYRO, ANGULAR_RATE, c, &s[at..at + 6]));
                    at += 6;
                }
                if let Some(c) = &accel {
                    values.extend(xyz(ACCEL2, ACCELERATION, c, &s[at..at + 6]));
                }
                values
            })?
        }
        LSM6DSV => {
            let d = config.lsm6dsv.ok_or_else(|| off("LSM6DSV"))?;
            lsm6dsv(&d, data, at, device)?
        }
        PPG => {
            let p = config.ppg.as_ref().ok_or_else(|| off("PPG"))?;
            if p.hub {
                hub_ppg(p, config.firmware, data, rate, at)?
            } else {
                let channels = [p.red, p.ir, p.green, p.blue]
                    .iter()
                    .filter(|&&c| c)
                    .count();
                timed(data, 3 * channels, rate, at, |s| ppg(p, s))?
            }
        }
        ADC => {
            let a = config.adc.ok_or_else(|| off("ADC"))?;
            let size = 2 * (a.battery as usize + a.gsr_range.is_some() as usize + a.vprog as usize);
            let mut samples = timed(data, size, rate, at, |_| Vec::new())?;
            for (sample, bytes) in samples.iter_mut().zip(data.chunks(size)) {
                sample.values = adc(config, &a, bytes, &mut state.battery_percentage);
            }
            samples
        }
        LIGHT => {
            let l = config.light.ok_or_else(|| off("ambient light"))?;
            timed(data, 18, rate, at, |s| light(&l, s))?
        }
        SKIN_TEMP => {
            config
                .skin_temperature
                .ok_or_else(|| off("skin temperature"))?;
            timed(data, 4, rate, at, skin_temperature)?
        }
        ALGO_HUB => {
            if !config.algorithm_hub {
                return Err(off("algorithm hub"));
            }
            algorithm_hub(data, rate, at)?
        }
        other => return Err(format!("no decoder for data block sensor ID {}", other)),
    };
    let sampling_rate = config.sampling_rate(sensor_id).unwrap_or(0.0);
    // The reference stream's samples, which the driver's continuity check counts.
    let count = match sensor_id {
        LSM6DSV => lsm6dsv_reference_count(&config.lsm6dsv.expect("decoded"), data),
        _ => samples.len(),
    };
    let end_time_ms = at.end();
    let previous = state.last_end_ms[sensor_id as usize].replace(end_time_ms);
    let continuous = previous.map(|previous| {
        let window = config.gap_window(sensor_id).expect("the sensor is on");
        is_continuous(window, previous, end_time_ms, count)
    });
    Ok(DataBlock {
        sensor_id,
        end_ticks: end_ticks(block),
        end_time_ms,
        sampling_rate,
        samples,
        continuous,
    })
}

/// Cuts `data` into samples of `size` bytes, decodes each with `decode` and times them back from
/// the end at `rate`.
fn timed(
    data: &[u8],
    size: usize,
    rate: Option<f64>,
    at: BlockTime,
    decode: impl Fn(&[u8]) -> Vec<Value>,
) -> Result<Vec<Sample>, String> {
    if size == 0 {
        return Err("the configuration has none of the block's channels on".to_string());
    }
    if !data.len().is_multiple_of(size) {
        return Err(format!(
            "samples of {} bytes, but the block holds {} bytes of them",
            size,
            data.len()
        ));
    }
    let period_s = period_s(rate)?;
    let count = data.len() / size;
    Ok(data
        .chunks(size)
        .zip(times(at, count, period_s))
        .map(|(s, time_ms)| Sample {
            time_ms,
            values: decode(s),
        })
        .collect())
}

/// One over the rate (`DataBlockDetails.calculateTimestampDiffInS`); refused for a rate that is
/// off.
fn period_s(rate: Option<f64>) -> Result<f64, String> {
    match rate {
        Some(rate) if rate > 0.0 => Ok(1.0 / rate),
        _ => Err("the sensor's rate is off, so its samples cannot be timed".to_string()),
    }
}

/// `count` sample times, the last at the end, `period_s` apart, as the driver computes them: the
/// first (`VerisenseTimeDetails.calculateStartTimeMs`, then moved by the offset), then the period
/// added sample by sample (`parseDataBlockData`).
fn times(at: BlockTime, count: usize, period_s: f64) -> Vec<f64> {
    let mut t = (at.end_ms - ((count as f64 - 1.0) * period_s * 1000.0)) + at.offset_ms;
    let mut times = Vec::with_capacity(count);
    for _ in 0..count {
        times.push(t);
        t += period_s * 1000.0;
    }
    times
}

/// `count` times spread evenly over `duration_ms`, the last at the end.
fn spread(at: BlockTime, count: usize, duration_ms: f64) -> Vec<f64> {
    let spacing = duration_ms / count as f64;
    let mut t = (at.end_ms - (count as f64 - 1.0) * spacing) + at.offset_ms;
    let mut times = Vec::with_capacity(count);
    for _ in 0..count {
        times.push(t);
        t += spacing;
    }
    times
}

// --- The inertial sensors --------------------------------------------------------------------------

const ACCEL1: [&str; 3] = ["Accel1_X", "Accel1_Y", "Accel1_Z"];
const ACCEL2: [&str; 3] = ["Accel2_X", "Accel2_Y", "Accel2_Z"];
const GYRO: [&str; 3] = ["Gyro_X", "Gyro_Y", "Gyro_Z"];
const MAG: [&str; 3] = ["Mag_X", "Mag_Y", "Mag_Z"];
const ACCELERATION: &str = "m/(s^2)";
const ANGULAR_RATE: &str = "deg/s";
/// Gauss, as the driver gives every Shimmer magnetometer.
const MAGNETIC_FLUX: &str = "local_flux";
const NO_UNITS: &str = "no_units";
/// `Configuration.CHANNEL_UNITS`, BEATS_PER_MINUTE and PERCENT.
const BEATS_PER_MINUTE: &str = "BPM";
const PERCENT: &str = "%";

/// The accelerometers' default sensitivities in LSB per m/s², at ±2, 4, 8 and 16 g: the ST
/// datasheets' 0.061 to 0.488 mg/LSB (`DEFAULT_SENSITIVITY_MATRIX_LIS2DW12_2G` and the others;
/// the doc, §9.1.1).
const ACCEL_SENSITIVITY: [f64; 4] = [1671.665922915, 835.832961457, 417.916480729, 208.958240364];
/// The LSM6DS3's gyro at 250-2000 dps, in LSB per dps (8.75 to 70 mdps/LSB).
const LSM6DS3_GYRO_SENSITIVITY: [f64; 4] =
    [114.285714286, 57.142857143, 28.571428571, 14.285714286];
/// The LSM6DSV's gyro at 125-2000 dps (4.375 to 70 mdps/LSB; `SensorLSM6DSV.SENS_GYRO_125DPS` and
/// the others).
const LSM6DSV_GYRO_SENSITIVITY: [f64; 5] = [
    228.571428571,
    114.285714286,
    57.142857143,
    28.571428571,
    14.285714286,
];
/// The LIS2MDL's 667 LSB per gauss (`SensorLIS2MDL.DefaultSensitivityMatrixMagShimmer3r`).
const MAG_SENSITIVITY: f64 = 667.0;

/// The default alignments, as the driver holds them (the inverse of the sensor-to-device map it
/// applies): `DEFAULT_ALIGNMENT_MATRIX_LIS2DW12`, `DEFAULT_ALIGNMENT_MATRIX_LSM6DS3`,
/// `DEFAULT_ALIGNMENT_LSM6DSV_ACCEL_GYRO` and `DEFAULT_ALIGNMENT_LIS2MDL_MAG`.
const LIS2DW12_ALIGNMENT: [[i8; 3]; 3] = [[0, 0, 1], [1, 0, 0], [0, 1, 0]];
const LSM6DS3_ALIGNMENT: [[i8; 3]; 3] = [[0, 0, 1], [-1, 0, 0], [0, -1, 0]];
const LSM6DSV_ALIGNMENT: [[i8; 3]; 3] = [[0, 0, 1], [1, 0, 0], [0, 1, 0]];
const LIS2MDL_ALIGNMENT: [[i8; 3]; 3] = [[1, 0, 0], [0, 0, 1], [0, 1, 0]];

/// A default calibration: no offset, the sensitivity on each axis, the alignment
/// (`CalibDetailsKinematic`, applied as `UtilCalibration.calibrateInertialSensorData`).
fn calibration(sensitivity: f64, alignment: [[i8; 3]; 3]) -> KinematicCalibration {
    KinematicCalibration::new([0.0; 3], [sensitivity; 3], alignment, 1.0)
}

/// An accelerometer's at a range index (0 ±2 g to 3 ±16 g).
fn accel_calibration(range: u8, alignment: [[i8; 3]; 3]) -> KinematicCalibration {
    calibration(ACCEL_SENSITIVITY[range as usize & 3], alignment)
}

/// The calibration an inertial sensor's samples are given: the device's at the sensor's range,
/// where the state holds the device's blob and the blob has that block, or the sensor's default.
struct InertialCalibration {
    default: KinematicCalibration,
    device: Option<ImuCalibration>,
}

impl InertialCalibration {
    /// A calibration sensor's at a range (`calibration::CalibrationBlob::imu`), else `default`.
    fn of(
        device: Option<&CalibrationBlob>,
        sensor_id: u16,
        range: u8,
        default: KinematicCalibration,
    ) -> InertialCalibration {
        InertialCalibration {
            default,
            device: device.and_then(|blob| blob.imu(sensor_id, range)),
        }
    }

    fn apply(&self, raw: [f64; 3]) -> [f64; 3] {
        match &self.device {
            Some(device) => device.apply(raw),
            None => self.default.apply(raw),
        }
    }
}

fn i16_le(b: &[u8], at: usize) -> f64 {
    i16::from_le_bytes([b[at], b[at + 1]]) as f64
}

/// Three axes, 16-bit signed LSB first, raw and calibrated.
fn xyz(
    names: [&'static str; 3],
    units: &'static str,
    calibration: &InertialCalibration,
    bytes: &[u8],
) -> Vec<Value> {
    let raw = [i16_le(bytes, 0), i16_le(bytes, 2), i16_le(bytes, 4)];
    let calibrated = calibration.apply(raw);
    (0..3)
        .map(|i| Value {
            channel: names[i],
            units,
            raw: Some(raw[i]),
            calibrated: calibrated[i],
        })
        .collect()
}

// The LSM6DSV's FIFO tags (TAG_CNT bits 7-3; the doc, §4.3).
const TAG_GYRO: u8 = 0x01;
const TAG_ACCEL: u8 = 0x02;
const TAG_MAG: u8 = 0x0E;

/// The LSM6DSV's tagged FIFO, `[entries, u16 LSB first][entries of 7 bytes]`, each entry a tag
/// and three axes; entries of other tags (the timestamp's, the temperature's) are skipped
/// (`parseDataBlockDataLsm6dsv`). The three streams come at their own rates, so each is timed on
/// its own (the doc, §4.3): the reference stream, the accel's or without it the gyro's or without
/// either the mag's, at its rate back from the end, as the driver times its samples; then each
/// other stream spread evenly over the time the reference covers (its samples over its rate), its
/// last at the end too. The driver pairs the gyro's samples with the accel's one for one, which
/// holds only where they run at one rate, and spreads the mag's from the block's start, its last a
/// period short of the end. With no reference samples, a stream is timed at its own rate. Each
/// stream is calibrated with `device`'s block for it where it has one.
fn lsm6dsv(
    d: &Lsm6dsv,
    data: &[u8],
    at: BlockTime,
    device: Option<&CalibrationBlob>,
) -> Result<Vec<Sample>, String> {
    if data.len() < 2 {
        return Err(format!(
            "an LSM6DSV block starts with its entry count; this one holds {} bytes",
            data.len()
        ));
    }
    let entries = u16::from_le_bytes([data[0], data[1]]) as usize;
    if data.len() != 2 + 7 * entries {
        return Err(format!(
            "an LSM6DSV block of {} entries is {} bytes; this one holds {}",
            entries,
            2 + 7 * entries,
            data.len()
        ));
    }
    let tagged = |tag: u8| -> Vec<&[u8]> {
        data[2..]
            .chunks(7)
            .filter(|e| (e[0] >> 3) & 0x1F == tag)
            .map(|e| &e[1..])
            .collect()
    };
    let (accel, gyro, mag) = (tagged(TAG_ACCEL), tagged(TAG_GYRO), tagged(TAG_MAG));
    let reference_hz = d
        .accel
        .map(|a| a.1)
        .or(d.gyro.map(|g| g.1))
        .or(d.mag_rate_hz);
    let period_s = period_s(reference_hz)?;
    let reference_count = lsm6dsv_reference_count(d, data);
    let duration_ms = (period_s * 1000.0) * reference_count as f64;
    let stream_times = |count: usize, own_hz: f64| -> Vec<f64> {
        if count == reference_count {
            times(at, count, period_s)
        } else if duration_ms > 0.0 {
            spread(at, count, duration_ms)
        } else {
            times(at, count, 1.0 / own_hz)
        }
    };
    let mut samples = Vec::new();
    let mut stream = |entries: &[&[u8]],
                      own_hz: f64,
                      names: [&'static str; 3],
                      units: &'static str,
                      calibration: &InertialCalibration| {
        for (e, time_ms) in entries.iter().zip(stream_times(entries.len(), own_hz)) {
            samples.push(Sample {
                time_ms,
                values: xyz(names, units, calibration, e),
            });
        }
    };
    if let Some((range, hz)) = d.accel {
        let default = accel_calibration(range, LSM6DSV_ALIGNMENT);
        let c = InertialCalibration::of(device, LSM6DSV_ACCEL, range & 3, default);
        stream(&accel, hz, ACCEL2, ACCELERATION, &c);
    }
    if let Some((range, hz)) = d.gyro {
        let range = range.min(4);
        let sensitivity = LSM6DSV_GYRO_SENSITIVITY[range as usize];
        let default = calibration(sensitivity, LSM6DSV_ALIGNMENT);
        let c = InertialCalibration::of(device, LSM6DSV_GYRO, range, default);
        stream(&gyro, hz, GYRO, ANGULAR_RATE, &c);
    }
    if let Some(hz) = d.mag_rate_hz {
        let default = calibration(MAG_SENSITIVITY, LIS2MDL_ALIGNMENT);
        let c = InertialCalibration::of(device, LIS2MDL_MAG, 0, default);
        stream(&mag, hz, MAG, MAGNETIC_FLUX, &c);
    }
    Ok(samples)
}

/// The reference stream's entries in an LSM6DSV block (`countLsm6dsvAlignedSamples`).
pub(super) fn lsm6dsv_reference_count(d: &Lsm6dsv, data: &[u8]) -> usize {
    let tag = if d.accel.is_some() {
        TAG_ACCEL
    } else if d.gyro.is_some() {
        TAG_GYRO
    } else {
        TAG_MAG
    };
    data.get(2..)
        .unwrap_or(&[])
        .chunks(7)
        .filter(|e| (e[0] >> 3) & 0x1F == tag)
        .count()
}

// --- The PPG ---------------------------------------------------------------------------------------

/// `MAX86XXX_ADC_RESOLUTION`: each ADC range's shift down to the LSB and the LSB in pA.
const PPG_ADC_SHIFT: [f64; 4] = [128.0, 64.0, 32.0, 16.0];
const PPG_ADC_LSB: [f64; 4] = [7.8125, 15.625, 31.25, 62.5];

/// A first-generation PPG sample: each channel on, in turn, as 24 bits, most significant first, of
/// which the low 19 are the MAX86916's ADC count (SensorMAX86916's processDataCustom; the doc,
/// §4.4; the doc's §9.2 reads them least significant first, against its own §4.4 and the chip's
/// FIFO), calibrated to nA (`calibratePpg`).
fn ppg(p: &Ppg, bytes: &[u8]) -> Vec<Value> {
    let range = p.adc_range as usize & 3;
    [
        (p.red, "PPG_Red"),
        (p.ir, "PPG_IR"),
        (p.green, "PPG_Green"),
        (p.blue, "PPG_Blue"),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .enumerate()
    .map(|(i, &(_, channel))| {
        let b = &bytes[3 * i..3 * i + 3];
        let count = u32::from_be_bytes([0, b[0] & 0x07, b[1], b[2]]) as f64;
        Value {
            channel,
            units: "nA",
            raw: Some(count),
            calibrated: ((count / PPG_ADC_SHIFT[range]) * PPG_ADC_LSB[range]) / 1000.0,
        }
    })
    .collect()
}

/// What a Pulse+'s hub PPG before firmware v2.02.000 holds under its channels' names: the
/// hub's first three FIFO words of each frame, of the six it gives (green, IR and red each on two
/// photodiodes), not green, IR and red. A host shows this with the samples, whose values are as
/// the firmware wrote them (`hub_ppg_columns_warning`).
pub const HUB_PPG_COLUMNS_WARNING: &str =
    "Firmware before v2.02.000 on a Pulse+ recorded the wrong \
     hub PPG measurements under two of the three names: PPG_Green is green on photodiode 1, but \
     PPG_IR is green on photodiode 3, and PPG_Red is IR on photodiode 2 with the MAX86176's FIFO \
     tag in its top four bits (bits 23-20). Red was not recorded.";

/// `HUB_PPG_COLUMNS_WARNING` where the configuration's PPG is a Pulse+'s through the hub on
/// firmware before v2.02.000, whose blocks hold those measurements; None otherwise. A file's reader
/// gives it as a problem (`data_file::Problem::HubPpgColumns`); a stream's host asks it here.
pub fn hub_ppg_columns_warning(config: &DataConfig) -> Option<&'static str> {
    config
        .ppg
        .as_ref()
        .filter(|p| p.hub && !hub_ppg_counted(config.firmware))
        .map(|_| HUB_PPG_COLUMNS_WARNING)
}

/// A 24-bit value least significant first, as the hub gives it: from v2.02.000 signed, the
/// MAX86176's 20-bit two's-complement reading with its FIFO tag stripped and its sign extended
/// (-524288 to 524287, an exposure overflow reading 524287, 0x07FFFF); before it, the FIFO word as
/// it is, unsigned and unmasked.
fn hub_ppg_value(b: &[u8], signed: bool) -> f64 {
    let word = u32::from_le_bytes([b[0], b[1], b[2], 0]);
    if signed {
        (((word << 8) as i32) >> 8) as f64
    } else {
        word as f64
    }
}

/// The channels a second-generation PPG block holds, in its order. From v2.02.000, those of
/// green (photodiode 1), IR and red (photodiode 2) that are on, blue ignored; before it, the
/// three named green, IR and red whichever are on, which hold other measurements
/// (`HUB_PPG_COLUMNS_WARNING`) (the doc, §4.4, and the channels the firmware has the hub's PPG
/// record for a configuration). Where the block holds both photodiodes of each (`both_pds`,
/// `ppg_both_pds_active`), each on is followed by its second: green on photodiode 3, IR and red on
/// photodiode 1 (PPG_Green_PD3, PPG_IR_PD1, PPG_Red_PD1), so that the six are the MAX86176's FIFO
/// words in their order where all three are on.
fn hub_ppg_channels(p: &Ppg, firmware: FirmwareVersion) -> Vec<&'static str> {
    let counted = hub_ppg_counted(firmware);
    let both = counted && p.both_pds;
    [
        (p.green, "PPG_Green", "PPG_Green_PD3"),
        (p.ir, "PPG_IR", "PPG_IR_PD1"),
        (p.red, "PPG_Red", "PPG_Red_PD1"),
    ]
    .iter()
    .filter(|(on, _, _)| *on || !counted)
    .flat_map(|&(_, first, second)| std::iter::once(first).chain(both.then_some(second)))
    .collect()
}

/// A second-generation PPG block: the MAX86176's, from the algorithm hub (the doc, §4.4 and §9.2,
/// and how the firmware drains the hub into a block). From v2.02.000 it is its sample count,
/// one byte, then that many samples of the channels on (`hub_ppg_channels`), 3, 6 or 9 bytes each,
/// or 6, 12 or 18 where it holds both photodiodes of each (`ppg_both_pds_active`),
/// and is refused where its bytes are not its count's, or where none of green, IR and red is on, as
/// the firmware records no such block. Before it, it is samples of three channels named green, IR
/// and red, 9 bytes each, with no count. Each value is 24 bits least significant first
/// (`hub_ppg_value`): signed from v2.02.000, unsigned before it. The driver reads the block as a
/// first-generation one.
fn hub_ppg(
    p: &Ppg,
    firmware: FirmwareVersion,
    data: &[u8],
    rate: Option<f64>,
    at: BlockTime,
) -> Result<Vec<Sample>, String> {
    let channels = hub_ppg_channels(p, firmware);
    let signed = hub_ppg_counted(firmware);
    let values = |s: &[u8]| -> Vec<Value> {
        channels
            .iter()
            .enumerate()
            .map(|(i, &channel)| {
                let count = hub_ppg_value(&s[3 * i..3 * i + 3], signed);
                Value {
                    channel,
                    units: NO_UNITS,
                    raw: Some(count),
                    calibrated: count,
                }
            })
            .collect()
    };
    if !hub_ppg_counted(firmware) {
        return timed(data, 9, rate, at, values);
    }
    if channels.is_empty() {
        return Err(
            "a hub PPG block, but the configuration has none of green, IR and red on".to_string(),
        );
    }
    let Some(&count) = data.first() else {
        return Err(format!(
            "a hub PPG block from firmware {} starts with its sample count; this one holds no bytes",
            HUB_PPG_COUNTED
        ));
    };
    let size = 3 * channels.len();
    let expected = 1 + count as usize * size;
    if data.len() != expected {
        return Err(format!(
            "a hub PPG block of {} samples of {} bytes is {} bytes; this one holds {}",
            count,
            size,
            expected,
            data.len()
        ));
    }
    timed(&data[1..], size, rate, at, values)
}

// --- The ADC ---------------------------------------------------------------------------------------

/// The SAADC's reference over its gain: VDD/4 at gain 1/4, 3.0 V on the GSR+ and 1.8 V on every
/// other board (`MICROCONTROLLER_ADC_PROPERTIES`; hal_adc.c, convertAdcValueToMilliVolts).
fn adc_reference(hardware: HardwareVersion) -> (f64, f64) {
    if hardware.major == VERISENSE_GSR_PLUS {
        (3.0 / 4.0, 1.0 / 4.0)
    } else {
        (1.8 / 4.0, 1.0 / 4.0)
    }
}

/// A 12-bit count in volts (`SensorADC.calibrateU12AdcValueToVolts`).
fn adc_volts(count: f64, hardware: HardwareVersion) -> f64 {
    let (v_ref_p, gain) = adc_reference(hardware);
    (count - 0.0) * ((v_ref_p / gain) / 4095.0)
}

/// A 12-bit count in millivolts (`SensorADC.calibrateU12AdcValueToMillivolts`).
fn adc_millivolts(count: f64, hardware: HardwareVersion) -> f64 {
    let (v_ref_p, gain) = adc_reference(hardware);
    (count - 0.0) * (((v_ref_p * 1000.0) / gain) / 4095.0)
}

/// The battery's divider (hal_asm_battery.c, measureBatteryVoltage): 2.0 on the GSR+, 2.469 on a
/// second-generation board, none on the others. The driver takes 1.988 on the GSR+, the
/// Shimmer3's divider (`SensorBattVoltage.BATTERY_VOLTAGE_DIVIDER_RATIO`).
fn battery_divider(hardware: HardwareVersion) -> f64 {
    if hardware.major == VERISENSE_GSR_PLUS {
        2.0
    } else if hardware.is_second_generation() {
        2.469
    } else {
        1.0
    }
}

/// A GSR front end (`SensorGSR` and `SensorGSRVerisense`; the doc, §9.3.2): each range's feedback
/// resistor in kΩ, the code below which a sample is an open circuit, and the amplifier's
/// reference in volts.
struct GsrFrontEnd {
    resistors_kohms: [f64; 4],
    open_circuit_limit: u16,
    reference_volts: f64,
}

/// The GSR+ has the Shimmer3's front end, every other board the second generation's (a 261 kΩ and
/// 100 kΩ divider off the 1.8 V rail for its reference).
fn gsr_front_end(hardware: HardwareVersion) -> GsrFrontEnd {
    if hardware.major == VERISENSE_GSR_PLUS {
        GsrFrontEnd {
            resistors_kohms: [40.2, 287.0, 1000.0, 3300.0],
            open_circuit_limit: 683,
            reference_volts: 0.5,
        }
    } else {
        GsrFrontEnd {
            resistors_kohms: [21.0, 150.0, 562.0, 1740.0],
            open_circuit_limit: 1138,
            reference_volts: 1.8 * 100.0 / (261.0 + 100.0),
        }
    }
}

/// `SHIMMER3_GSR_RESISTANCE_MIN_MAX_KOHMS`: each fixed range's window, which a resistance is held
/// to; in auto-range, 8 kΩ is the floor.
const GSR_RANGE_KOHMS: [(f64, f64); 4] =
    [(8.0, 63.0), (63.0, 220.0), (220.0, 680.0), (680.0, 4700.0)];

/// Math.max and Math.min, which pass a NaN through.
fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

fn java_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// An ADC sample: the battery's word, then the GSR's, then the charging voltage's, each that is
/// on, 16 bits LSB first (hal_adc.c, the SAADC's callback).
///
/// The battery's word holds the voltage in bits 11-0, the USB connection in bit 15 and the
/// charger's status in bits 14-13 (the doc, §9.3.1). The driver reads the word as 12 bits, so its
/// USB connection is always 0, and it gives the charger's status on no board; here both are on
/// every board, 0 where the board has no USB or no charger. The GSR+'s charge in percent is the
/// driver's estimate from the voltage, kept until a voltage that is a battery's (at most 4.5 V)
/// comes (`ShimmerBattStatusDetails`).
///
/// The GSR's word holds the code in bits 11-0 and, in auto-range, the range in bits 15-14. A code
/// below the front end's open-circuit limit, on any range, decodes as range 3 at the limit, and
/// on range 3 its raw conductance is the limit as well; the resistance is held to the range's
/// window, or in auto-range to 8 kΩ at least (`processDataCustom`,
/// `calibrateGsrDataToKOhmsWithOpenCircuitLimit`, `nudgeGsrResistance`), a floor kept as the
/// driver keeps it which no code reaches since the limit, range 0 at full scale being 8.04 kΩ.
///
/// The charging voltage (VPROG, on the Pulse+ SR68-8) is a 12-bit count in millivolts, as the
/// battery's without the divider (the doc, §9.3.1). The driver has no such channel, so it reads
/// a block holding it at the wrong offsets.
fn adc(config: &DataConfig, a: &Adc, bytes: &[u8], battery_estimate: &mut f64) -> Vec<Value> {
    let hardware = config.hardware;
    let mut words = bytes.chunks(2).map(|w| u16::from_le_bytes([w[0], w[1]]));
    let mut values = Vec::new();
    let flag = |channel, value: u16| Value {
        channel,
        units: NO_UNITS,
        raw: None,
        calibrated: value as f64,
    };
    if a.battery {
        let word = words.next().expect("sized");
        let count = word & 0x0FFF;
        values.push(Value {
            channel: "Battery",
            units: "mV",
            raw: Some(count as f64),
            calibrated: adc_millivolts(count as f64, hardware) * battery_divider(hardware),
        });
        if hardware.major == VERISENSE_GSR_PLUS {
            let volts = battery_volts(count);
            if volts <= BATTERY_ERROR_VOLTS {
                *battery_estimate = battery_percentage(volts);
            }
            values.push(Value {
                channel: "Batt_Percentage",
                units: "%",
                raw: None,
                calibrated: *battery_estimate,
            });
        }
        values.push(flag("USB_Connection_State", (word >> 15) & 0x01));
        values.push(flag("Charger_State", (word >> 13) & 0x03));
    }
    if let Some(setting) = a.gsr_range {
        let word = words.next().expect("sized");
        let front_end = gsr_front_end(hardware);
        let code = word & 0x0FFF;
        let range = if setting == 4 {
            word >> 14
        } else {
            setting as u16
        };
        let limit = front_end.open_circuit_limit;
        let clamped = if range == 3 && code < limit {
            limit
        } else {
            code
        };
        let (count, decode_range) = if clamped < limit {
            (limit, 3)
        } else {
            (clamped, range)
        };
        let feedback = front_end.resistors_kohms[decode_range as usize];
        let volts = adc_volts(count as f64, hardware);
        let kohms = feedback / ((volts / front_end.reference_volts) - 1.0);
        let kohms = if setting == 4 {
            java_max(GSR_RANGE_KOHMS[0].0, kohms)
        } else {
            let (low, high) = GSR_RANGE_KOHMS[setting as usize];
            java_max(low, java_min(high, kohms))
        };
        values.push(Value {
            channel: "GSR_Skin_Resistance",
            units: "kOhms",
            raw: Some(code as f64),
            calibrated: kohms,
        });
        values.push(Value {
            channel: "GSR_Range",
            units: NO_UNITS,
            raw: Some(range as f64),
            calibrated: range as f64,
        });
        values.push(Value {
            channel: "GSR_Skin_Conductance",
            units: "uS",
            raw: Some(clamped as f64),
            calibrated: 1000.0 / kohms,
        });
    }
    if a.vprog {
        let count = words.next().expect("sized") & 0x0FFF;
        values.push(Value {
            channel: "Charging_Voltage",
            units: "mV",
            raw: Some(count as f64),
            calibrated: adc_millivolts(count as f64, hardware),
        });
    }
    values
}

// --- The second generation's slow sensors ----------------------------------------------------------

/// `SensorVD6283.DEFAULT_EXPO_US`: the exposure the normalisation is relative to
/// (VD6283TX_DEFAULT_EXPO, App_vd6283tx.c), not the table's default.
const DEFAULT_EXPOSURE_US: f64 = 100800.0;
/// The VD6283's ALS counts to XYZ (App_vd6283tx.c); rows X, Y, Z.
const XYZ: [[f64; 3]; 3] = [
    [0.205570, 0.416700, -0.143816],
    [-0.028752, 0.506372, -0.120614],
    [-0.552625, 0.335866, 0.494781],
];

/// A count normalised for the gain and the exposure (`SensorVD6283.normalizeForXyz`).
fn normalise(l: &Light, count: f64) -> f64 {
    let gain_8p8 = LIGHT_GAIN_8P8[(l.gain_index & 0x07) as usize] as f64;
    let exposure_scale = DEFAULT_EXPOSURE_US / light_exposure_us(l) as f64;
    (exposure_scale * (count / 256.0)) / (gain_8p8 / 256.0)
}

/// An ambient light sample: red, visible, blue, green, IR and clear, each 24 bits LSB first, raw
/// and normalised for the gain and exposure; then the illuminance and the correlated colour
/// temperature from red, green and blue (`SensorVD6283.processDataCustom`, `computeLuxCct`; the
/// doc, §9.7). With the dark channel on, slot 1 holds the covered photodiode's reading instead of
/// the visible light, and is named for it, as the doc names it; the driver names it visible
/// either way.
fn light(l: &Light, bytes: &[u8]) -> Vec<Value> {
    let count =
        |i: usize| u32::from_le_bytes([bytes[3 * i], bytes[3 * i + 1], bytes[3 * i + 2], 0]) as f64;
    let slot1 = if l.dark_channel {
        "Light_Dark"
    } else {
        "Light_Visible"
    };
    let names = [
        "Light_Red",
        slot1,
        "Light_Blue",
        "Light_Green",
        "Light_IR",
        "Light_Clear",
    ];
    let mut values: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, &channel)| Value {
            channel,
            units: NO_UNITS,
            raw: Some(count(i)),
            calibrated: normalise(l, count(i)),
        })
        .collect();
    let (r, g, b) = (
        normalise(l, count(0)),
        normalise(l, count(3)),
        normalise(l, count(2)),
    );
    let x = XYZ[0][0] * r + XYZ[0][1] * g + XYZ[0][2] * b;
    let y = XYZ[1][0] * r + XYZ[1][1] * g + XYZ[1][2] * b;
    let z = XYZ[2][0] * r + XYZ[2][1] * g + XYZ[2][2] * b;
    let lux = if y < 0.0 { 0.0 } else { y };
    let norm = x + y + z;
    let mut cct = 0.0;
    if norm != 0.0 {
        let denominator = 0.1858 - y / norm;
        if denominator != 0.0 {
            let n = (x / norm - 0.3320) / denominator;
            cct = 449.0 * n * n * n + 3525.0 * n * n + 6823.3 * n + 5520.33;
        }
        if cct.is_nan() || cct <= 0.0 || cct.is_infinite() {
            cct = 0.0;
        }
    }
    values.push(Value {
        channel: "Light_Lux",
        units: "lux",
        raw: None,
        calibrated: lux,
    });
    values.push(Value {
        channel: "Light_CCT",
        units: "Kelvin",
        raw: None,
        calibrated: cct,
    });
    values
}

/// A skin temperature sample: the object's then the ambient's, each 16 bits signed LSB first in
/// hundredths of a degree (`SensorMLX90632.processDataCustom`; the doc, §9.9).
fn skin_temperature(bytes: &[u8]) -> Vec<Value> {
    ["SkinTemp_Object", "SkinTemp_Ambient"]
        .iter()
        .enumerate()
        .map(|(i, &channel)| {
            let centi = i16_le(bytes, 2 * i);
            Value {
                channel,
                units: "Degrees Celsius",
                raw: Some(centi),
                calibrated: centi / 100.0,
            }
        })
        .collect()
}

// --- The algorithm hub -----------------------------------------------------------------------------

/// The algorithm hub's rate: a sample for each one its algorithm works on, 25 a second whatever the
/// PPG's rate (verisense-firmware's hal_algoHubStream.h, NUM_ALGO_PPG_SAMPLES_PER_BLOCK; its sensor
/// hub doc, §4.4).
const ALGORITHM_HUB_RATE_HZ: f64 = 25.0;
/// A sample's bytes (hal_algoHubStream.h, ALGO_BYTES_PER_SAMPLE).
const ALGORITHM_HUB_SAMPLE_BYTES: usize = 14;

/// The algorithm hub's block on a Pulse+ from revision 9 (the doc, §4.7; hal_algoHubStream.c,
/// appendAlgoSample): its sample count, one byte, then that many samples of 14 bytes, each value
/// LSB first, and refused where its bytes are not its count's. The driver has no such block.
///
/// - **HeartRate** in beats a minute and **SpO2** in percent, each held in tenths, as the hub's
///   firmware gives them (sensorhub_api.c, whrm_wspo2_suite_data_rx_mode1; nlq_hr.h), and each with
///   its confidence, 0 to 100 %. Not measured against a reference monitor. A confidence of 0 is no
///   reading, which the value beside it, most often 0, does not say on its own.
/// - **Activity**, the algorithm's activity class, and **SkinContact**, its skin contact state,
///   each the hub's code as it is: 0 not detected, 1 off the skin, 2 on an object and 3 on the skin
///   for the contact (nlq_hr.h, NLQ_HR_SCD_ON_SKIN).
/// - **AlgorithmAccel_X, _Y and _Z**, the acceleration the algorithm was given, in the units the
///   hub was given it, so with no scale here. The hub's firmware v50.4.4 sends zeros.
///
/// Where the algorithm runs only to hold the PPG's exposure (`algo_op_mode` 0, raw), everything
/// after the acceleration is 0.
fn algorithm_hub(data: &[u8], rate: Option<f64>, at: BlockTime) -> Result<Vec<Sample>, String> {
    let Some(&count) = data.first() else {
        return Err(
            "an algorithm hub block starts with its sample count; this one holds no bytes"
                .to_string(),
        );
    };
    let expected = 1 + count as usize * ALGORITHM_HUB_SAMPLE_BYTES;
    if data.len() != expected {
        return Err(format!(
            "an algorithm hub block of {} samples of {} bytes is {} bytes; this one holds {}",
            count,
            ALGORITHM_HUB_SAMPLE_BYTES,
            expected,
            data.len()
        ));
    }
    timed(&data[1..], ALGORITHM_HUB_SAMPLE_BYTES, rate, at, |s| {
        let u16_le = |i: usize| u16::from_le_bytes([s[i], s[i + 1]]) as f64;
        let value = |channel, units, raw: f64, per_unit: f64| Value {
            channel,
            units,
            raw: Some(raw),
            calibrated: raw / per_unit,
        };
        vec![
            value("AlgorithmAccel_X", NO_UNITS, i16_le(s, 0), 1.0),
            value("AlgorithmAccel_Y", NO_UNITS, i16_le(s, 2), 1.0),
            value("AlgorithmAccel_Z", NO_UNITS, i16_le(s, 4), 1.0),
            value("HeartRate", BEATS_PER_MINUTE, u16_le(6), 10.0),
            value("HeartRate_Confidence", PERCENT, s[8] as f64, 1.0),
            value("SpO2", PERCENT, u16_le(9), 10.0),
            value("SpO2_Confidence", PERCENT, s[11] as f64, 1.0),
            value("Activity", NO_UNITS, s[12] as f64, 1.0),
            value("SkinContact", NO_UNITS, s[13] as f64, 1.0),
        ]
    })
}
