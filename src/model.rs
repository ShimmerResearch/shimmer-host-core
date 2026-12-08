//! The device behind the protocol: identity and firmware rules, where Shimmer3 and Shimmer3R
//! differ, configuration, calibration and packet decoding. The protocol feeds it the parsed
//! handshake replies and asks it to decode data packets; nothing here does I/O.
//!
//! Ported from the Java `LogAndStreamModel` and the driver code it reuses: ShimmerVerObject,
//! ShimmerObject (configuration, inquiry, packet layout, buildMsg), ShimmerDevice (calibration
//! dump), TimestampUnwrap, SystemTimestampPlot, and the sensor classes (LSM6DSV, LIS2DW12 and
//! LIS2MDL on a Shimmer3R, with the ADXL371 high-g accel and LIS3MDL second mag; KXRB5-2042 or
//! KXTC9-2050, MPU9150 or MPU9250, LSM303DLHC or LSM303AHTR on a Shimmer3; and, in `sensors`, the
//! ADC, bridge amplifier, GSR+, ExG, BMP180, BMP280, BMP390 and BMP581). The arithmetic follows the
//! Java expression for expression, so the doubles come out identical.
//!
//! Decoded: the timestamp, low-noise, wide-range and high-g accel, gyro, both mags, battery, the
//! ADCs (named for the PPG, resistance amplifier or skin temperature probe they carry), ExG,
//! pressure and temperature, the bridge amplifier, GSR, the firmware's heart rate, and the
//! per-packet channels the Java adds (battery %, reception rates, system timestamps, event
//! marker). A channel ID the Java does not know is parsed for its size, so the packet layout stays
//! right, but not decoded.
//!
//! The same device can instead be configured from an SD data file's header and decode its records
//! (`apply_sd_header`, `decode_sd_record`), as the Java ShimmerSDLog does with buildMsg's SD path:
//! the same channels, with the SD file's clocks in place of the Bluetooth-only ones.

use crate::audio::{sound_level_db_a, SOUND_LEVEL_CHANNEL, SOUND_LEVEL_UNITS};
use crate::calibration::{GyroOnTheFly, KinematicCalibration, INFOMEM, RADIO_DUMP, SD_HEADER};
use crate::sensors::{
    adc_millivolts, bmp581, bridge_amp_millivolts, exg_millivolts_per_count, exg_mode, gsr,
    math_pow, skin_temperature, Bmp180, Bmp280, Bmp390, ExgChip, ExgMode,
};

pub const SHIMMER_3: u8 = 3; // ShimmerVerDetails.HW_ID
pub const SHIMMER_3R: u8 = 10;
pub const LOGANDSTREAM: u16 = 3; // ShimmerVerDetails.FW_ID

// --- Shimmer3 firmware releases ------------------------------------------------------------------
//
// The one ladder of LogAndStream releases on a Shimmer3: the version codes the Java driver gates
// on, and each feature with the release it came with. A Shimmer3R has every feature on every
// release; its own rules (checksums dropped at a stop before v1.00.011, the LED states suite before
// v1.00.031, the BMP581 rule) stay where they are.

/// ShimmerVerObject's version codes for LogAndStream on a Shimmer3, each with the first release
/// that has it, highest first. Below v0.1.0 a release has none (-1).
const SHIMMER3_VERSION_CODES: [((u16, u8, u8), i32); 7] = [
    ((0, 16, 6), 9),
    ((0, 13, 7), 8),
    ((0, 6, 5), 7),
    ((0, 5, 4), 6),
    ((0, 3, 0), 5),
    ((0, 2, 0), 4),
    ((0, 1, 0), 3),
];

/// What a Shimmer3's LogAndStream release may not have yet, each with the release it came with
/// (`Feature::first_release`), from the Java driver's gates and, where it is silent, the
/// firmware's release tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// GET_DAUGHTER_CARD_ID: version code 5 (ShimmerBluetooth.readExpansionBoardID). Before it,
    /// the board is not asked for, and the sensors are the earlier IMU's.
    ExpansionBoardRead,
    /// GET_STATUS (ShimmerVerObject.isSupportedBtStatusRequest).
    StatusRead,
    /// The configuration memory, GET_INFOMEM and SET_INFOMEM: version code 6
    /// (ShimmerBluetooth.readConfigBytes). Before it, the handshake reads the calibration, the
    /// pressure sensor's coefficients and the ExG registers by their own commands, as the Java
    /// driver does (initializeShimmer3or3R), and nothing is written.
    ConfigurationMemory,
    /// A 3-byte timestamp in each data packet and SD record: version code 6
    /// (ShimmerObject.updateTimestampByteLength); a 2-byte one before.
    ThreeByteTimestamp,
    /// START_LOGGING_ONLY, STOP_LOGGING_ONLY and UPD_SDLOG_CFG: version code 6
    /// (ShimmerBluetooth.startSDLogging, stopSDLogging).
    SdLoggingCommands,
    /// START_SDBT and STOP_SDBT, streaming and logging together: every LogAndStream release, as the
    /// Java driver sends them on any (ShimmerBluetooth.startDataLogAndStreaming,
    /// stopStreamingAndLogging); the firmware's first tag, LogAndStream_v0.8.0, has both.
    StreamingAndLoggingCommands,
    /// GET_VBATT (ShimmerVerObject.isSupportedBtBatteryRequest).
    BatteryRead,
    /// GET_RWC, the device's clock read: version code 6, from which the Java driver reads it
    /// before streaming (ShimmerBluetooth.initialiseStreaming, `getFirmwareVersionCode() >= 6`).
    /// SET_RWC is not gated: the driver writes the clock on any LogAndStream release that answers
    /// the status (ShimmerBluetooth, STATUS_RESPONSE, writeRealTimeClock).
    RealTimeClockRead,
    /// The configuration memory at flat addresses 0-383; before, at the MSP430's information
    /// memory pages from 0x1800 (ConfigByteLayoutShimmer3, MSP430_5XX_INFOMEM_D_ADDRESS).
    FlatConfigurationAddresses,
    /// The RTC error LEDs' setting (ConfigByteLayoutShimmer3.maskShowErrorLedsRwc).
    RtcErrorLeds,
    /// The calibration dump, GET_CALIB_DUMP and SET_CALIB_DUMP
    /// (ShimmerVerObject.isSupportedCalibDump).
    CalibrationDump,
    /// The SD header's expansion board, bytes 214-216
    /// (ShimmerVerObject.isSupportedExpansionBrdIdInSdHeader).
    ExpansionBoardInSdHeader,
    /// Derived-sensor bytes 3-7, configuration bytes 118-122
    /// (ShimmerVerObject.isSupportedEightByteDerivedSensors); three bytes, 31-33, before.
    EightByteDerivedSensors,
    /// The SD error LEDs' setting (ConfigByteLayoutShimmer3.maskShowErrorLedsSd).
    SdErrorLeds,
    /// The low-power autostop setting (Configuration.Shimmer3.configOptionLowPowerAutoStop).
    LowPowerAutostop,
    /// GET_BT_VERSION_STR: version code 8 (ShimmerVerObject.isSupportedBtFwVerRequest).
    BluetoothModuleVersion,
    /// The data-rate test, SET_DATA_RATE_TEST: the Java driver does not gate it. The firmware's
    /// tags first have it on LogAndStream_Shimmer3_BLE_v0.16.002, but v0.16.003 does not, so it
    /// counts from v0.16.004, which has it, as every release since does.
    DataRateTest,
    /// The factory self-test, SET_FACTORY_TEST, as `factory_test` reads its report: from
    /// log-and-stream-common's first Shimmer3 release.
    FactoryTest,
    /// The factory test's LED states suite (3), log-and-stream-common's `Test/shimmer_test.c`.
    FactoryTestLedStates,
    /// The expansion board's memory read and written by address, GET_DAUGHTER_CARD_MEM and
    /// SET_DAUGHTER_CARD_MEM: the Java driver does not name them. Every Shimmer3R release has
    /// them (`Comms/shimmer_bt_uart.c` from the first); on a Shimmer3 they are taken from
    /// log-and-stream-common's first release, the earliest whose source shows them, and refused on
    /// earlier ones, which may have them but are not confirmed to.
    ExpansionBoardMemory,
}

impl Feature {
    /// The first Shimmer3 LogAndStream release with it.
    pub const fn first_release(self) -> (u16, u8, u8) {
        match self {
            Feature::StreamingAndLoggingCommands => (0, 1, 0),
            Feature::ExpansionBoardRead => (0, 3, 0),
            Feature::StatusRead => (0, 5, 2),
            Feature::ConfigurationMemory
            | Feature::ThreeByteTimestamp
            | Feature::SdLoggingCommands
            | Feature::RealTimeClockRead => (0, 5, 4),
            Feature::BatteryRead => (0, 5, 9),
            Feature::RtcErrorLeds => (0, 5, 12),
            Feature::FlatConfigurationAddresses => (0, 5, 16),
            Feature::CalibrationDump => (0, 6, 7),
            Feature::ExpansionBoardInSdHeader => (0, 6, 13),
            Feature::EightByteDerivedSensors => (0, 7, 1),
            Feature::SdErrorLeds => (0, 7, 12),
            Feature::LowPowerAutostop => (0, 9, 6),
            Feature::BluetoothModuleVersion => (0, 13, 7),
            Feature::DataRateTest => (0, 16, 4),
            Feature::FactoryTest => (1, 0, 3),
            Feature::FactoryTestLedStates => (1, 0, 5),
            Feature::ExpansionBoardMemory => (1, 0, 3),
        }
    }

    /// What it is, for a refusal's reason.
    pub const fn what(self) -> &'static str {
        match self {
            Feature::ExpansionBoardRead => "expansion board read",
            Feature::StatusRead => "status read",
            Feature::ConfigurationMemory => "configuration memory (GET_INFOMEM, SET_INFOMEM)",
            Feature::ThreeByteTimestamp => "3-byte timestamp",
            Feature::SdLoggingCommands => "SD logging commands",
            Feature::StreamingAndLoggingCommands => "streaming and logging together commands",
            Feature::BatteryRead => "battery read",
            Feature::RealTimeClockRead => "clock read (GET_RWC)",
            Feature::FlatConfigurationAddresses => "flat configuration addresses",
            Feature::RtcErrorLeds => "RTC error LEDs setting",
            Feature::CalibrationDump => "calibration dump",
            Feature::ExpansionBoardInSdHeader => "expansion board in its SD header",
            Feature::EightByteDerivedSensors => "eight derived-sensor bytes",
            Feature::SdErrorLeds => "SD error LEDs setting",
            Feature::LowPowerAutostop => "low-power autostop setting",
            Feature::BluetoothModuleVersion => "Bluetooth module version read",
            Feature::DataRateTest => "data-rate test",
            Feature::FactoryTest => "factory test",
            Feature::FactoryTestLedStates => "factory test LED states suite",
            Feature::ExpansionBoardMemory => {
                "expansion board memory access (GET_DAUGHTER_CARD_MEM, SET_DAUGHTER_CARD_MEM)"
            }
        }
    }
}

/// Where the configuration memory starts on firmware without flat addresses: the MSP430's
/// information memory, page D (ConfigByteLayout.MSP430_5XX_INFOMEM_D_ADDRESS).
const LEGACY_CONFIG_BYTE_START_ADDRESS: usize = 0x1800;

const RTC_HZ: f64 = 32768.0; // the packet timestamp's clock
const CLOCK_HZ: f64 = 32768.0; // the sampling clock, unless the TCXO is in use
const TCXO_HZ: f64 = 255765.625; // 16.369 MHz / 64
const TCXO_20MHZ_HZ: f64 = 312500.0; // 20 MHz / 64, on an SR47-1-1 board
const CONFIG_BYTE_LENGTH: usize = 384;
const CONFIG_BYTE_START_ADDRESS: usize = 0;

// Expansion board SR numbers (ShimmerVerDetails.HW_ID_SR_CODES).
const SR_SHIMMER3: u8 = 31;
const SR_PROTO3_MINI: u8 = 36;
const SR_EXG: u8 = 37;
const SR_PROTO3_DELUXE: u8 = 38;
const SR_EXG_UNIFIED: u8 = 47;
const SR_GSR_UNIFIED: u8 = 48;
const SR_BR_AMP_UNIFIED: u8 = 49;

// Calibration sensor IDs (Configuration.Shimmer3.SENSOR_ID), as the calibration dump names them.
pub const SENSOR_ANALOG_ACCEL: u16 = 2; // Shimmer3: KXRB5-2042 or KXTC9-2050
pub const SENSOR_MPU9X50_GYRO: u16 = 30;
pub const SENSOR_LSM303_ACCEL: u16 = 31; // the wide-range accel: LSM303DLHC or LSM303AHTR
pub const SENSOR_LSM303_MAG: u16 = 32;
pub const SENSOR_LSM6DSV_ACCEL_LN: u16 = 37; // Shimmer3R
pub const SENSOR_LSM6DSV_GYRO: u16 = 38;
pub const SENSOR_LIS2DW12_ACCEL_WR: u16 = 39;
pub const SENSOR_ADXL371_ACCEL_HIGHG: u16 = 40; // a Shimmer3R whose board carries them
pub const SENSOR_LIS3MDL_MAG_ALT: u16 = 41;
pub const SENSOR_LIS2MDL_MAG: u16 = 42;

/// The pressure sensors (ShimmerObject.PRESSURE_SENSOR_ID), as the coefficients reply and the SD
/// header number them.
pub const PRESSURE_SENSOR_BMP180: u8 = 0;
pub const PRESSURE_SENSOR_BMP280: u8 = 1;
pub const PRESSURE_SENSOR_BMP390: u8 = 2;
pub const PRESSURE_SENSOR_BMP581: u8 = 3;

/// Which inertial sensors the device carries, from its hardware and expansion board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Imu {
    /// Not known yet.
    #[default]
    Unknown,
    /// LSM6DSV (accel, gyro) and LIS2MDL (mag).
    Shimmer3R,
    /// KXTC9-2050, MPU9250 and LSM303AHTR (ShimmerObject.isSupportedNewImuSensors).
    Shimmer3NewImu,
    /// KXRB5-2042, MPU9150 and LSM303DLHC: earlier boards, and the driver's default.
    Shimmer3,
}

/// Calibrated, or as the device sent it: the Java ObjectCluster's CAL and UNCAL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Calibrated,
    Raw,
}

/// One column of every sample: a channel in one format, with its units. Names and units are the
/// Java driver's, and the columns come in its order: each channel calibrated, then raw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub name: &'static str,
    pub format: Format,
    pub units: &'static str,
}

/// One decoded data packet: its device timestamp, the PC time it arrived (the read that carried
/// its last byte, with checksums off too, where it is framed only once the next frame starts), its
/// raw bytes (without header and checksum), and one value per channel, in the order of
/// `DeviceModel::channels`.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub timestamp_ticks: u32,
    pub pc_time_ms: u64,
    pub packet: Vec<u8>,
    pub values: Vec<f64>,
}

// --- Packet layout (ShimmerObject.interpretDataPacketFormat, UtilParseData.parseData) ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    U8,
    I16,
    I16R,
    U12,
    U14,
    U16,
    U16R,
    U24,
    U24R,
    I24R,
    /// "i12*>": MSB << 4 | LSB >> 4, as a 12-bit two's complement.
    I12Shifted,
}

impl Kind {
    fn size(self) -> usize {
        match self {
            Kind::U8 => 1,
            Kind::U24 | Kind::U24R | Kind::I24R => 3,
            _ => 2,
        }
    }

    /// Unsigned types are not masked to their width, as in the Java.
    fn parse(self, b: &[u8]) -> i64 {
        let le = |n: usize| (0..n).fold(0i64, |v, i| v | (b[i] as i64) << (8 * i));
        let be = |n: usize| (0..n).fold(0i64, |v, i| v << 8 | b[i] as i64);
        let signed = |v: i64, bits: u32| {
            if v >= 1 << (bits - 1) {
                v - (1 << bits)
            } else {
                v
            }
        };
        match self {
            Kind::U8 => b[0] as i64,
            Kind::U12 | Kind::U14 | Kind::U16 => le(2),
            Kind::U16R => be(2),
            Kind::I16 => signed(le(2), 16),
            Kind::I16R => signed(be(2), 16),
            Kind::U24 => le(3),
            Kind::U24R => be(3),
            Kind::I24R => signed(be(3), 24),
            Kind::I12Shifted => signed((b[0] as i64) << 4 | (b[1] as i64) >> 4, 12),
        }
    }
}

/// A channel's type by its ID (ShimmerObject.interpretDataPacketFormat), or None for an ID that
/// takes no bytes on this hardware. One nobody describes takes two, as the Java's u12 fallback. The
/// sound level (0x38, DEV-1413) is the firmware's, which the Java does not have: a signed 16-bit
/// little-endian count on a Shimmer3R, and nothing on a Shimmer3, which has no microphone and never
/// lists it.
fn channel_kind(imu: Imu, id: u8) -> Option<Kind> {
    if imu == Imu::Shimmer3R {
        return Some(match id {
            0x00..=0x0C => Kind::I16,        // accel LN, battery, accel WR, mag, gyro
            0x0D..=0x13 => Kind::U14,        // ADCs
            0x14..=0x16 => Kind::I12Shifted, // high-g accel
            0x17..=0x19 => Kind::I16,        // alternative mag
            0x1A | 0x1B => Kind::U24,        // temperature and pressure
            0x1C => Kind::U16,               // GSR
            0x1D | 0x20 => Kind::U8,         // ExG status
            0x1E | 0x1F | 0x21 | 0x22 => Kind::I24R, // ExG 24-bit
            0x23..=0x26 => Kind::I16R,       // ExG 16-bit
            SOUND_LEVEL_CHANNEL => Kind::I16, // sound level, 0.01 dB(A)
            _ => Kind::U12,                  // bridge amp, and any unknown ID
        });
    }
    Some(match id {
        0x00..=0x06 => Kind::I16, // accel LN, battery, accel WR
        0x07..=0x09 if imu == Imu::Shimmer3NewImu => Kind::I16, // LSM303AHTR mag
        0x07..=0x09 => Kind::I16R, // LSM303DLHC mag
        0x0A..=0x0C => Kind::I16R, // gyro
        0x0D..=0x13 => Kind::U12, // ADCs
        // The alternative accel and mag: the MPU9x50/ICM-20948 accel, read from ACCEL_XOUT_H, and
        // its AK8975/AK8963/AK09916, read from HXL (shimmer3-firmware I2C_configureChannels).
        0x14..=0x16 => Kind::I16R,
        0x17..=0x19 => Kind::I16,
        SOUND_LEVEL_CHANNEL => return None,
        0x1A => Kind::U16R, // BMP180/BMP280 temperature
        0x1B => Kind::U24R, // and pressure
        0x1C => Kind::U16,
        0x1D | 0x20 => Kind::U8,
        0x1E | 0x1F | 0x21 | 0x22 => Kind::I24R,
        0x23..=0x26 => Kind::I16R,
        _ => Kind::U12,
    })
}

// The decoded channels by their channel IDs: the inertial sensors, in the Java's order; the
// battery; the ADCs; ExG; pressure; the bridge amplifier; GSR; and the firmware's heart rate.
type Inertial = ([u8; 3], [&'static str; 3], &'static str);
const INERTIAL: [Inertial; 6] = [
    (
        [0x00, 0x01, 0x02],
        ["Accel_LN_X", "Accel_LN_Y", "Accel_LN_Z"],
        "m/(s^2)",
    ),
    (
        [0x04, 0x05, 0x06],
        ["Accel_WR_X", "Accel_WR_Y", "Accel_WR_Z"],
        "m/(s^2)",
    ),
    (
        [0x14, 0x15, 0x16],
        ["Accel_HighG_X", "Accel_HighG_Y", "Accel_HighG_Z"],
        "m/(s^2)",
    ),
    (
        [0x17, 0x18, 0x19],
        ["Mag_Alt_X", "Mag_Alt_Y", "Mag_Alt_Z"],
        "local_flux",
    ),
    ([0x0A, 0x0B, 0x0C], ["Gyro_X", "Gyro_Y", "Gyro_Z"], "deg/s"),
    (
        [0x07, 0x08, 0x09],
        ["Mag_X", "Mag_Y", "Mag_Z"],
        "local_flux",
    ),
];
const ACCEL_LN: usize = 0;
const ACCEL_WR: usize = 1;
/// A Shimmer3R's ADXL371 and LIS3MDL. On a Shimmer3 the same IDs carry other sensors, named in
/// `SHIMMER3_ALT`.
const HIGH_G_ACCEL: usize = 2;
const ALT_MAG: usize = 3;
/// A Shimmer3's sensors on the high-g accel's and the second mag's IDs: the MPU9x50/ICM-20948
/// accel and its magnetometer. The Java driver decodes them raw only, under the names a Shimmer3
/// SD file gives them (ShimmerObject.buildMsg), so their calibrated columns hold NaN.
const SHIMMER3_ALT: [(usize, [&str; 3]); 2] = [
    (HIGH_G_ACCEL, ["Accel_MPU_X", "Accel_MPU_Y", "Accel_MPU_Z"]),
    (ALT_MAG, ["Mag_MPU_X", "Mag_MPU_Y", "Mag_MPU_Z"]),
];
const GYRO: usize = 4;
const MAG: usize = 5;
const BATTERY: u8 = 0x03;

/// The ADCs in buildMsg's order: channel ID, then the Shimmer3's name and the Shimmer3R's.
const ADCS: [(u8, &str, &str); 7] = [
    (0x0D, "Ext_Exp_A7", "Ext_Exp_A0"),
    (0x0E, "Ext_Exp_A6", "Ext_Exp_A1"),
    (0x0F, "Ext_Exp_A15", "Ext_Exp_A2"),
    (0x10, "Int_Exp_A1", "Int_Exp_A3"),
    (0x11, "Int_Exp_A12", "Int_Exp_A0"),
    (0x12, "Int_Exp_A13", "Int_Exp_A1"),
    (0x13, "Int_Exp_A14", "Int_Exp_A2"),
];
const TEMPERATURE: u8 = 0x1A;
const PRESSURE: u8 = 0x1B;
const GSR: u8 = 0x1C;
/// The bridge amplifier's high-gain and low-gain channels.
const BRIDGE_AMP: [u8; 2] = [0x27, 0x28];
/// The firmware's heart rate from ECG, which only a Shimmer3's SD data files carry (see
/// sd_layout_shimmer3).
const HEART_RATE: u8 = 0xE6;
/// Each ExG chip's status, then its two channels: 24-bit, then 16-bit.
const EXG_IDS: [[u8; 3]; 4] = [
    [0x1D, 0x1E, 0x1F],
    [0x20, 0x21, 0x22],
    [0x1D, 0x23, 0x24],
    [0x20, 0x25, 0x26],
];

// Derived sensors (Configuration.Shimmer3.DerivedSensorsBitMask) that rename an ADC.
const DERIVED_RES_AMP: u64 = 1 << 0;
const DERIVED_SKIN_TEMP: u64 = 1 << 1;
const DERIVED_PPG_12_13: u64 = 1 << 2;
const DERIVED_PPG1_12_13: u64 = 1 << 3;
const DERIVED_PPG2_1_14: u64 = 1 << 4;
const DERIVED_GYRO_ON_THE_FLY_CAL: u64 = 1 << 29;

/// How an ADC is calibrated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdcUnit {
    Millivolts,
    SkinTemperature,
}

/// One ExG chip's channels at one resolution, as buildMsg names them for the mode: the status,
/// then each channel decoded, with its millivolts per count.
#[derive(Debug, Clone, PartialEq)]
struct ExgDecode {
    status: (u8, &'static str),
    channels: Vec<(u8, &'static str, f64)>,
}

/// What a packet decodes to beyond the clocks, fixed with the channels: each group's channels, in
/// buildMsg's order.
#[derive(Debug, Default, Clone, PartialEq)]
struct Decoding {
    inertial: [bool; 6],
    /// The inertial groups decoded raw only: a Shimmer3's `SHIMMER3_ALT`.
    raw_only: [bool; 6],
    battery: bool,
    adcs: Vec<(u8, &'static str, AdcUnit)>,
    exg: Vec<ExgDecode>,
    /// The pressure sensor, None where it cannot be calibrated, and its channels' names:
    /// pressure, then temperature.
    pressure: Option<(Option<u8>, &'static str, &'static str)>,
    bridge_amp: bool,
    gsr: bool,
    /// A Shimmer3R's sound level (DEV-1413).
    sound_level: bool,
    heart_rate: bool,
    ecg_ll_la: Option<ExgDifference>,
}

/// ECG LL-LA, chip 1's two channels' difference: its name, and each channel's ID with its
/// millivolts per count.
type ExgDifference = (&'static str, (u8, f64), (u8, f64));

// --- Calibration defaults (the sensor classes) -------------------------------------------------

const LSM6DSV_ALIGNMENT: [[i8; 3]; 3] = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]];
const LIS2MDL_ALIGNMENT: [[i8; 3]; 3] = [[-1, 0, 0], [0, -1, 0], [0, 0, -1]];
const LIS2DW12_ALIGNMENT: [[i8; 3]; 3] = [[0, -1, 0], [-1, 0, 0], [0, 0, -1]];
const KIONIX_ALIGNMENT: [[i8; 3]; 3] = [[0, -1, 0], [-1, 0, 0], [0, 0, -1]];
const MPU9X50_ALIGNMENT: [[i8; 3]; 3] = [[0, -1, 0], [-1, 0, 0], [0, 0, -1]];
const LSM303AH_ALIGNMENT: [[i8; 3]; 3] = [[0, -1, 0], [1, 0, 0], [0, 0, -1]];
const LSM303DLHC_ALIGNMENT: [[i8; 3]; 3] = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]];
const ADXL371_ALIGNMENT: [[i8; 3]; 3] = [[0, 1, 0], [1, 0, 0], [0, 0, -1]];
const LIS3MDL_ALIGNMENT: [[i8; 3]; 3] = [[1, 0, 0], [0, -1, 0], [0, 0, -1]];

/// Every (sensor ID, range) the device has a calibration for, at its defaults; with a Shimmer3R's
/// high-g accel and second mag where its board carries them.
fn default_calibrations(
    imu: Imu,
    high_g_accel: bool,
    alt_mag: bool,
) -> Vec<((u16, u8), KinematicCalibration)> {
    let same = |s: f64| [s, s, s];
    let zero = [0.0; 3];
    let mut c = Vec::new();
    if high_g_accel {
        let k = KinematicCalibration::new(same(10.0), same(1.0), ADXL371_ALIGNMENT, 1.0);
        c.push(((SENSOR_ADXL371_ACCEL_HIGHG, 0), k));
    }
    if alt_mag {
        for (r, s) in [6842.0, 3421.0, 2281.0, 1711.0].into_iter().enumerate() {
            let k = KinematicCalibration::new(zero, same(s), LIS3MDL_ALIGNMENT, 1.0);
            c.push(((SENSOR_LIS3MDL_MAG_ALT, r as u8), k)); // ±4/8/12/16 Ga
        }
    }
    match imu {
        Imu::Unknown => {}
        Imu::Shimmer3R => {
            for (r, s) in [1672.0, 836.0, 418.0, 209.0].into_iter().enumerate() {
                let k = KinematicCalibration::new(zero, same(s), LSM6DSV_ALIGNMENT, 1.0);
                c.push(((SENSOR_LSM6DSV_ACCEL_LN, r as u8), k)); // ±2/4/8/16 g
            }
            for (r, s) in [229.0, 114.0, 57.0, 29.0, 14.0, 7.0]
                .into_iter()
                .enumerate()
            {
                let k = KinematicCalibration::new(zero, same(s), LSM6DSV_ALIGNMENT, 100.0);
                c.push(((SENSOR_LSM6DSV_GYRO, r as u8), k)); // 125..4000 dps
            }
            let k = KinematicCalibration::new(zero, same(667.0), LIS2MDL_ALIGNMENT, 1.0);
            c.push(((SENSOR_LIS2MDL_MAG, 0), k));
            for (r, s) in [1671.0, 836.0, 418.0, 209.0].into_iter().enumerate() {
                let k = KinematicCalibration::new(zero, same(s), LIS2DW12_ALIGNMENT, 1.0);
                c.push(((SENSOR_LIS2DW12_ACCEL_WR, r as u8), k)); // ±2/4/8/16 g
            }
        }
        Imu::Shimmer3NewImu | Imu::Shimmer3 => {
            let new = imu == Imu::Shimmer3NewImu;
            // The low-noise accel, ±2 g: a KXRB5-2042 on the older boards, a KXTC9-2050 on the newer.
            // Both read 2047 at zero g and 83 counts per m/s². The KXTC9-2050's output is
            // ratiometric to its supply: its datasheet gives 1.65 V and 660 mV/g at 3.3 V, with an
            // offset and a sensitivity ratiometric error. Every Shimmer3 board that carries it runs
            // it from the 3.0 V rail that is also the ADC's reference, where it gives 1.5 V and
            // 600 mV/g, the KXRB5-2042's figures. So the Java driver's defaults (DEV-1521) and the
            // firmware's own default calibration record (log-and-stream-common
            // ShimCalib_setDefaultKionixCalib) are 2047 and 83 for both.
            let k = KinematicCalibration::new(same(2047.0), same(83.0), KIONIX_ALIGNMENT, 1.0);
            c.push(((SENSOR_ANALOG_ACCEL, 0), k));
            for (r, s) in [131.0, 65.5, 32.8, 16.4].into_iter().enumerate() {
                let k = KinematicCalibration::new(zero, same(s), MPU9X50_ALIGNMENT, 100.0);
                c.push(((SENSOR_MPU9X50_GYRO, r as u8), k)); // 250..2000 dps
            }
            if new {
                let k = KinematicCalibration::new(zero, same(667.0), LSM303AH_ALIGNMENT, 1.0);
                c.push(((SENSOR_LSM303_MAG, 0), k));
                // The LSM303AHTR's range settings run ±2, 16, 4, 8 g.
                for (r, s) in [(0, 1671.0), (2, 836.0), (3, 418.0), (1, 209.0)] {
                    let k = KinematicCalibration::new(zero, same(s), LSM303AH_ALIGNMENT, 1.0);
                    c.push(((SENSOR_LSM303_ACCEL, r), k));
                }
            } else {
                for (r, s) in [1631.0, 815.0, 408.0, 135.0].into_iter().enumerate() {
                    let k = KinematicCalibration::new(zero, same(s), LSM303DLHC_ALIGNMENT, 1.0);
                    c.push(((SENSOR_LSM303_ACCEL, r as u8), k)); // ±2/4/8/16 g
                }
                let dlhc = [
                    [1100.0, 1100.0, 980.0], // ±1.3 Ga (range 1)
                    [855.0, 855.0, 760.0],
                    [670.0, 670.0, 600.0],
                    [450.0, 450.0, 400.0],
                    [400.0, 400.0, 355.0],
                    [330.0, 330.0, 295.0],
                    [230.0, 230.0, 205.0], // ±8.1 Ga (range 7)
                ];
                for (r, s) in dlhc.into_iter().enumerate() {
                    let k = KinematicCalibration::new(zero, s, LSM303DLHC_ALIGNMENT, 1.0);
                    c.push(((SENSOR_LSM303_MAG, r as u8 + 1), k));
                }
            }
        }
    }
    c
}

// --- Timestamps (TimestampUnwrap) ---------------------------------------------------------------

const TICKS_MAX_3_BYTE: f64 = (1 << 24) as f64;
const WRAP_WINDOW_TICKS: f64 = 32768.0;
const REORDER_PERIODS: f64 = 8.0;
const MAX_WINDOW_DIVISOR: f64 = 8.0;

fn reorder_window_ticks(sampling_rate: f64, max_ticks: f64) -> f64 {
    if sampling_rate.is_nan() || sampling_rate.is_infinite() || sampling_rate <= 0.0 {
        return 0.0;
    }
    let window = REORDER_PERIODS * RTC_HZ / sampling_rate;
    window.min(max_ticks / MAX_WINDOW_DIVISOR)
}

/// TimestampUnwrap.unwrap: (unwrapped, cycle, rejected).
fn unwrap(
    raw: f64,
    last: f64,
    cycle: f64,
    max_ticks: f64,
    window: f64,
    has_previous: bool,
) -> (f64, f64, bool) {
    if !has_previous {
        return (raw, 0.0, false);
    }
    let last_raw = last - (max_ticks * cycle);
    let mut forward = raw - last_raw;
    if forward < 0.0 {
        forward += max_ticks;
    }
    let backwards = max_ticks - forward;
    let candidate = if forward == 0.0 {
        last // a duplicate
    } else if backwards <= window {
        last - backwards // reordered
    } else if max_ticks == TICKS_MAX_3_BYTE
        && raw == 0.0
        && last_raw < (max_ticks - WRAP_WINDOW_TICKS)
    {
        return (last, cycle, true); // a record the firmware never stamped
    } else {
        last + forward
    };
    (candidate, (candidate / max_ticks).floor(), false)
}

// --- The sensor's clock as the samples' time (C ABI 32) ------------------------------------------
//
// log-and-stream-common docs/SHIMMER3_TIMEKEEPING.md §7.1, "Placing a recording on an absolute
// timeline", streamed data. A clock read (GET_RWC) anchors the stream:
//
// - Shimmer3R, exact. The packet takes RTC_get32() and the clock RTC_get64(), the same counter
//   (shimmer3r-firmware Core/Src/rtc.c), so a packet's three bytes are the low 24 bits of the value
//   GET_RWC returns: the first packet is the value congruent to them, mod 2^24, nearest the read
//   plus the host's elapsed time, which has only to be good to +/-256 s to pick the wrap.
// - Shimmer3, estimated. The clock is the counter plus an offset that never goes over Bluetooth
//   (shimmer3-firmware hal_RTC.c), so the offset is taken from the read's midpoint against a
//   packet's arrival, half the read's round trip its uncertainty. Every packet's arrival is later
//   than its sampling by the link's delay, never earlier, so each one gives an offset that places
//   the stream too late by that delay. The stream's first packets come slowest: on Shimmer3s over
//   BLE the first was 40 to 48 ms slower than the stream's fastest, in every one of five streams.
//   So the stream is placed by the earliest of the offsets its packets give in the first
//   ESTIMATE_WINDOW_MS of arrivals, the packet with the least delay, and those samples are held
//   until then (`settle`). What is left is the fastest packet's own delay.
// - Neither, host-anchored: no read, or a clock the status says was never set. The first packet's
//   arrival, as System_Timestamp_Plot (what Consensys plots against).
//
// Sample spacing is the device's own counter in every case. A gap in the stream longer than half
// the counter's period hides whole wraps from the counter; the host's clock shows them, so the
// timeline adds them back (the Java driver's `Timestamp` is left as it computes it).

/// How long an estimated stream's first arrivals are watched for the packet with the least delay,
/// on the host's clock from the first. Its samples are held until then.
pub const ESTIMATE_WINDOW_MS: f64 = 500.0;

/// Where a stream's `RealTime` values come from (C ABI 32).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineSource {
    /// The first packet's arrival on the host's clock.
    Host = 1,
    /// A Shimmer3: the clock read's offset from the counter, from the read's midpoint.
    Estimated = 2,
    /// A Shimmer3R: the packet timestamp is the clock's low 24 bits.
    Exact = 3,
}

/// A clock read: the device's clock in 32768 Hz ticks, and the host's wall clock (ms since 1970)
/// halfway between GET_RWC sent and its reply, with half the round trip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineAnchor {
    pub rwc_ticks: u64,
    pub host_mid_ms: f64,
    pub half_round_trip_ms: f64,
}

/// How a stream's `RealTime` values were placed (C ABI 32).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineState {
    pub source: TimelineSource,
    /// The stream's first sample, in ms since 1970 on the device's clock.
    pub first_sample_ms: f64,
    /// How far that may be off: 0 for exact, half the read's round trip for estimated (to which
    /// the fastest packet's own delay adds, always later), NaN for the host's.
    pub uncertainty_ms: f64,
    /// The counter's wraps the host's clock showed a gap hid, added back.
    pub recovered_wraps: u32,
    /// Exact only: how far the estimate was from the nearest value another wrap would have given,
    /// in ms (the anchor holds while it is above 0); NaN otherwise.
    pub wrap_margin_ms: f64,
    /// The device's clock minus the host's, in ms, from the clock read that anchored the stream:
    /// the value read against the host's clock at the read's midpoint, give or take half the
    /// read's round trip. Above 0 when the device is ahead. NaN for the host's (C ABI 37).
    pub skew_ms: f64,
}

#[derive(Debug, Default)]
struct Timeline {
    anchor: Option<TimelineAnchor>,
    /// The status's "RTC set" bit, as last read, or true once the device acknowledges a clock set
    /// (SET_RWC); None until either.
    rtc_set: Option<bool>,
    /// The stream's: its state once its first sample is placed, the offset from its counter's
    /// ticks to the clock's, the wraps added back, and the previous sample's ticks and arrival.
    state: Option<TimelineState>,
    offset_ticks: f64,
    extra_wraps: f64,
    last: Option<(f64, f64)>,
    /// An estimated stream within its first ESTIMATE_WINDOW_MS: the samples so far carry the
    /// first packet's offset (`offset_ticks`), until `settle` places them by the earliest.
    settling: Option<Settling>,
    /// Set when the stream is placed: how far the samples given out while settling must move, in
    /// ms (never above 0); taken by `settle`.
    shift_ms: Option<f64>,
}

/// An estimated stream's first arrivals: until when they are watched, the earliest offset their
/// packets give so far, the first sample's ticks, and the read's half round trip and skew.
#[derive(Debug, Clone, Copy)]
struct Settling {
    until_ms: f64,
    earliest_offset: f64,
    first_ticks: f64,
    half_round_trip_ms: f64,
    skew_ms: f64,
}

impl Timeline {
    fn start_stream(&mut self) {
        self.state = None;
        self.offset_ticks = 0.0;
        self.extra_wraps = 0.0;
        self.last = None;
        self.settling = None;
        self.shift_ms = None;
    }

    /// Whether an estimated stream's samples are still being held for its placing.
    fn is_settling(&self) -> bool {
        self.settling.is_some()
    }

    /// Places an estimated stream by the earliest offset its packets gave, if it is not placed
    /// yet, and returns how far the samples given out while it settled move, in ms (0 if none).
    fn settle(&mut self) -> f64 {
        if let Some(s) = self.settling.take() {
            self.place(s);
        }
        self.shift_ms.take().unwrap_or(0.0)
    }

    fn place(&mut self, s: Settling) {
        let per_ms = RTC_HZ / 1000.0;
        self.shift_ms = Some((s.earliest_offset - self.offset_ticks) / per_ms);
        self.offset_ticks = s.earliest_offset;
        self.state = Some(TimelineState {
            source: TimelineSource::Estimated,
            first_sample_ms: (s.first_ticks + s.earliest_offset) / per_ms,
            uncertainty_ms: s.half_round_trip_ms,
            recovered_wraps: self.extra_wraps as u32,
            wrap_margin_ms: f64::NAN,
            skew_ms: s.skew_ms,
        });
    }

    /// One sample's `RealTime`: `raw` its timestamp, `unwrapped` the counter unwrapped, `pc_ms` its
    /// arrival. The first sample of a stream places the stream.
    fn stamp(&mut self, raw: f64, unwrapped: f64, pc_ms: f64, modulo: f64, exact: bool) -> f64 {
        let per_ms = RTC_HZ / 1000.0;
        if let Some((last_unwrapped, last_ms)) = self.last {
            let host_ticks = (pc_ms - last_ms) * per_ms;
            if host_ticks > modulo / 2.0 {
                let missed = ((host_ticks - (unwrapped - last_unwrapped)) / modulo).round();
                if missed > 0.0 {
                    self.extra_wraps += missed;
                }
            }
        }
        self.last = Some((unwrapped, pc_ms));
        let ticks = unwrapped + self.extra_wraps * modulo;
        if let Some(s) = self.settling.as_mut() {
            // Still settling: this packet's offset, if earlier, places the stream better. The
            // sample carries the first packet's until `settle` moves it.
            if let Some(a) = self.anchor {
                let offset = a.rwc_ticks as f64 - (ticks - (pc_ms - a.host_mid_ms) * per_ms);
                s.earliest_offset = s.earliest_offset.min(offset);
            }
            let value = (ticks + self.offset_ticks) / per_ms;
            if pc_ms >= s.until_ms {
                let s = *s;
                self.settling = None;
                self.place(s);
            }
            return value;
        }
        if self.state.is_none() {
            let anchor = self.anchor.filter(|_| self.rtc_set != Some(false));
            let (source, offset, uncertainty, margin, skew) = match anchor {
                Some(a) if exact => {
                    let estimate = a.rwc_ticks as f64 + (pc_ms - a.host_mid_ms) * per_ms;
                    let base = (a.rwc_ticks as f64 / modulo).floor() * modulo + raw;
                    let candidate = base + ((estimate - base) / modulo).round() * modulo;
                    let margin = (modulo / 2.0 - (candidate - estimate).abs()) / per_ms;
                    let skew = a.rwc_ticks as f64 / per_ms - a.host_mid_ms;
                    (TimelineSource::Exact, candidate - ticks, 0.0, margin, skew)
                }
                Some(a) => {
                    // The first packet's offset, until the window's earliest replaces it.
                    let counter_at_read = ticks - (pc_ms - a.host_mid_ms) * per_ms;
                    let offset = a.rwc_ticks as f64 - counter_at_read;
                    self.offset_ticks = offset;
                    self.settling = Some(Settling {
                        until_ms: pc_ms + ESTIMATE_WINDOW_MS,
                        earliest_offset: offset,
                        first_ticks: ticks,
                        half_round_trip_ms: a.half_round_trip_ms,
                        skew_ms: a.rwc_ticks as f64 / per_ms - a.host_mid_ms,
                    });
                    return (ticks + offset) / per_ms;
                }
                None => {
                    let offset = pc_ms * per_ms - ticks;
                    (TimelineSource::Host, offset, f64::NAN, f64::NAN, f64::NAN)
                }
            };
            self.offset_ticks = offset;
            self.state = Some(TimelineState {
                source,
                first_sample_ms: (ticks + offset) / per_ms,
                uncertainty_ms: uncertainty,
                recovered_wraps: 0,
                wrap_margin_ms: margin,
                skew_ms: skew,
            });
        }
        if let Some(state) = self.state.as_mut() {
            state.recovered_wraps = self.extra_wraps as u32;
        }
        (ticks + self.offset_ticks) / per_ms
    }
}

impl DeviceModel {
    /// Whether a Bluetooth stream gets the `RealTime` channel (C ABI 32): the sample's time on
    /// the device's clock, in ms since 1970. Off by default. It takes effect when the channels are
    /// next listed (the handshake's INITIALISED, and after a configuration write or an inquiry).
    pub fn set_sensor_clock_time(&mut self, on: bool) {
        self.sensor_clock_time = on;
    }

    pub fn sensor_clock_time(&self) -> bool {
        self.sensor_clock_time
    }

    /// A clock read's reply: the device's clock in ticks, and when GET_RWC was sent and answered on
    /// the host's wall clock. It anchors the streams that start after it.
    pub fn anchor_timeline(&mut self, rwc_ticks: u64, sent_ms: f64, reply_ms: f64) {
        self.timeline.anchor = Some(TimelineAnchor {
            rwc_ticks,
            host_mid_ms: (sent_ms + reply_ms) / 2.0,
            half_round_trip_ms: (reply_ms - sent_ms) / 2.0,
        });
    }

    /// The clock was set (SET_RWC): the last read no longer says where it stands.
    pub fn clear_timeline_anchor(&mut self) {
        self.timeline.anchor = None;
    }

    /// The status's "RTC set" bit: a clock never set does not anchor a stream.
    pub fn set_timeline_rtc_set(&mut self, set: bool) {
        self.timeline.rtc_set = Some(set);
    }

    /// The last clock read, as it anchors a stream; None before one, and after the clock is set.
    pub fn timeline_anchor(&self) -> Option<TimelineAnchor> {
        self.timeline.anchor
    }

    /// How the stream's `RealTime` values were placed; None before its first sample (an
    /// estimated stream: until it is placed, ESTIMATE_WINDOW_MS after its first arrival), and when
    /// the channel is off.
    pub fn timeline_state(&self) -> Option<TimelineState> {
        self.timeline.state
    }

    /// Whether an estimated stream is still in its first ESTIMATE_WINDOW_MS: the samples decoded
    /// since it started are to be held, and moved by `settle_timeline` before they are given out.
    pub fn timeline_settling(&self) -> bool {
        self.timeline.is_settling()
    }

    /// Places an estimated stream now, if it is still settling, by the earliest offset its
    /// packets gave so far. Returns how far the `RealTime` of each sample decoded while it settled
    /// moves, in ms: 0 or less, and 0 once taken.
    pub fn settle_timeline(&mut self) -> f64 {
        self.timeline.settle()
    }
}

/// ShimmerBattStatusDetails.BATTERY_ERROR_VOLTAGE: above it, a reading is not a battery's.
pub(crate) const BATTERY_ERROR_VOLTS: f64 = 4.5;

/// ShimmerBattStatusDetails.calculateBattPercentage: a 4th-order fit, clamped to 0..100.
pub(crate) fn battery_percentage(mut volts: f64) -> f64 {
    if volts > (4.167 + 0.2) {
        volts = 4.167;
    } else if volts < (3.2 - 0.2) {
        volts = 3.2;
    }
    let pct = (1109.739792 * math_pow(volts, 4)) - (17167.12674 * math_pow(volts, 3))
        + (99232.71686 * math_pow(volts, 2))
        - (253825.397 * volts)
        + 242266.0527;
    // As Java's ifs: NaN passes through.
    pct.clamp(0.0, 100.0)
}

/// GET_VBATT's reply, `[adc LSB][adc MSB][charger status]`, as the Java driver's
/// ShimmerBattStatusDetails reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatteryStatus {
    pub adc: u16,
    pub volts: f64,
    /// The charge in percent; -1 if the reading is not a battery's (above 4.5 V).
    pub percent: f64,
    /// The charger's status byte, as the firmware sends it.
    pub charger_status: u8,
}

impl BatteryStatus {
    /// From the reply's three bytes.
    pub fn from_reply(reply: &[u8]) -> Self {
        let adc = u16::from_le_bytes([reply[0], reply[1]]);
        let volts = battery_volts(adc);
        BatteryStatus {
            adc,
            volts,
            percent: if volts <= BATTERY_ERROR_VOLTS {
                battery_percentage(volts)
            } else {
                -1.0
            },
            charger_status: reply[2],
        }
    }

    /// ShimmerBattStatusDetails.setChargingStatus's text for the charger's status byte.
    pub fn charging_text(&self) -> &'static str {
        if self.volts > BATTERY_ERROR_VOLTS {
            return "checking";
        }
        match self.charger_status {
            0xC0 => "charging suspended",
            0x40 => "fully charged",
            0x80 => "charging",
            0x00 => "bad battery",
            0xFF => "unknown",
            _ => "error",
        }
    }

    /// As the C ABI gives them, in this order: volts, percent, and the charger's status byte.
    pub fn values(&self) -> [f64; 3] {
        [self.volts, self.percent, f64::from(self.charger_status)]
    }

    /// One line, e.g. "3.93 V, 76.7 %, charging suspended".
    pub fn summary(&self) -> String {
        let percent = if self.percent < 0.0 {
            "unknown %".to_string()
        } else {
            format!("{:.1} %", self.percent)
        };
        format!("{:.2} V, {}, {}", self.volts, percent, self.charging_text())
    }
}

/// The status bytes of `[ACK][0x8A][0x71][status]`, as the Java driver's
/// ShimmerBluetooth.parseStatusByte reads them. Every release that answers GET_STATUS sends all of
/// the first byte's bits (a Shimmer3's from LogAndStream v0.5.2; v0.8.0, its first tagged release,
/// already sends them all); only a Shimmer3R from v1.00.024 sends the second byte, with USB in bit
/// 0, and from DEV-99 audio recording and audio fault in bits 1 and 2
/// (`shimmerStatus.usbPluggedIn | ShimAudio_statusBits()`, log-and-stream-common
/// docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceStatus {
    pub docked: bool,
    pub sensing: bool,
    pub rtc_set: bool,
    pub sd_logging: bool,
    pub streaming: bool,
    pub sd_present: bool,
    pub sd_error: bool,
    pub red_led_on: bool,
    /// None when the firmware does not say.
    pub usb_plugged_in: Option<bool>,
    /// Audio is being captured for the current log: the second byte's bit 1 (DEV-99,
    /// docs/SHIMMER3R_AUDIO.md §5). None where that byte is absent. Firmware before DEV-99 sends
    /// 0 there, so a false is the device's word only where it has said it records audio
    /// (`DeviceModel::audio`).
    pub audio_recording: Option<bool>,
    /// This session's audio failed or was degraded: the second byte's bit 2. It stays set after
    /// logging stops, until the next session starts; the audio status says which fault. None where
    /// the byte is absent, and to be read as `audio_recording` is.
    pub audio_fault: Option<bool>,
}

impl DeviceStatus {
    /// From the status bytes, one or two.
    pub fn from_bytes(status: &[u8]) -> Self {
        let bit = |n: u8| status[0] & (1 << n) != 0;
        DeviceStatus {
            docked: bit(0),
            sensing: bit(1),
            rtc_set: bit(2),
            sd_logging: bit(3),
            streaming: bit(4),
            sd_present: bit(5),
            sd_error: bit(6),
            red_led_on: bit(7),
            usb_plugged_in: status.get(1).map(|&b| b & 0x01 != 0),
            audio_recording: status.get(1).map(|&b| b & crate::audio::STATUS_BIT_RECORDING != 0),
            audio_fault: status.get(1).map(|&b| b & crate::audio::STATUS_BIT_FAULT != 0),
        }
    }

    /// As the C ABI gives them, in this order, each 1 or 0: docked, sensing, RTC set, SD logging,
    /// streaming, SD card present, SD error, red LED on, USB plugged in (-1 if not known), and
    /// from C ABI 22 audio recording and audio fault (each -1 where the second status byte is
    /// absent).
    pub fn values(&self) -> [f64; 11] {
        let f = |b: bool| if b { 1.0 } else { 0.0 };
        [
            f(self.docked),
            f(self.sensing),
            f(self.rtc_set),
            f(self.sd_logging),
            f(self.streaming),
            f(self.sd_present),
            f(self.sd_error),
            f(self.red_led_on),
            self.usb_plugged_in.map_or(-1.0, f),
            self.audio_recording.map_or(-1.0, f),
            self.audio_fault.map_or(-1.0, f),
        ]
    }

    /// What is set, e.g. "RTC set, streaming, SD card present, USB not plugged in".
    pub fn summary(&self) -> String {
        let mut set: Vec<&str> = [
            (self.docked, "docked"),
            (self.sensing, "sensing"),
            (self.rtc_set, "RTC set"),
            (self.sd_logging, "SD logging"),
            (self.streaming, "streaming"),
            (self.sd_present, "SD card present"),
            (self.sd_error, "SD error"),
            (self.red_led_on, "red LED on"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        match self.usb_plugged_in {
            Some(true) => set.push("USB plugged in"),
            Some(false) => set.push("USB not plugged in"),
            None => {}
        }
        if set.is_empty() {
            "nothing set".to_string()
        } else {
            set.join(", ")
        }
    }
}

/// The battery's ADC counts to volts: SensorADC.calibrateU12AdcValueToMillivolts with a 3.0 V
/// reference, then the driver's divider of 1.988.
pub(crate) fn battery_volts(adc: u16) -> f64 {
    let millivolts = (f64::from(adc) - 0.0) * ((3000.0 / 1.0) / 4095.0);
    (millivolts * 1.988) / 1000.0
}

#[derive(Debug, Default)]
struct StreamState {
    last_unwrapped: f64,
    cycle: f64,
    has_previous: bool,
    rejected: bool,
    start_ms_saved: bool,
    start_ms: f64,
    received_overall: u64,
    reception_trial: f64,
    first_offset: Option<f64>, // SystemTimestampPlot
    first_plot: Option<f64>,
}

/// Where the samples come from: streamed over Bluetooth, or read from an SD data file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Bluetooth,
    SdDataFile,
}

/// Why a file logged with SD sync is refused. Synchronising several nodes' logs is not released in
/// this library; Consensys imports these files.
pub const SD_SYNC_NOT_SUPPORTED: &str = "this SD data file was logged with SD sync (nodes \
    synchronised while logging), which this library does not support; import it with Consensys";

/// SdTimestampAnchor.firstTsOffsetFromInitialTsTicks (DEV-1095): what to deduct from each record's
/// unwrapped timestamp, with the header's initial timestamp added, so that the records land on
/// their own counter time. The header holds the RTC when the file was created, not the first
/// record's time, so the first record's full counter value is rebuilt from the header's high bits
/// and the record's 24-bit timestamp: the header value moved by the signed, wrap-corrected distance
/// between their low bits. A zero initial timestamp, or a distance over 10 s, keeps the earlier
/// rule, which pins the first record to the header time, as does a 2-byte timestamp (`modulo`
/// 2^16), whose firmware predates the header's initial timestamp and whose 2 s period leaves no
/// margin to rebuild it from.
fn sd_file_anchor(initial_ticks: u64, first_raw_ticks: f64, modulo: f64) -> f64 {
    const MAX_LEAD_TICKS: i64 = 10 * 32768;
    if modulo != TICKS_MAX_3_BYTE || initial_ticks == 0 {
        return first_raw_ticks;
    }
    let max = TICKS_MAX_3_BYTE as i64;
    let half = max / 2;
    let low = (initial_ticks as i64).rem_euclid(max);
    let lead = (first_raw_ticks as i64 - low + half).rem_euclid(max) - half;
    if lead.abs() > MAX_LEAD_TICKS {
        first_raw_ticks
    } else {
        first_raw_ticks - lead as f64
    }
}

/// An SD data file's clocks, from its header (ShimmerSDLog.processSDLogHeader).
#[derive(Debug, Default)]
struct SdClock {
    /// SDH_INITIAL_TIMESTAMP: where the first record sits, in 32768 Hz ticks.
    initial_ticks: u64,
    /// SDH_RTC_DIFF, read as the Java reads it, an 8-byte offset to real-world time. On a
    /// Shimmer3R the field holds the initial timestamp's top three bytes instead, and adding it
    /// completes that timestamp, so the sum is right on both.
    rtc_difference_ticks: u64,
    /// What each record's unwrapped timestamp, with the initial timestamp added, has deducted
    /// from it: set by the first record (`sd_file_anchor`).
    first_ticks: Option<f64>,
    /// The TCXO (SDH_TRIAL_CONFIG1), which the real-time clock channel is scaled by.
    tcxo: bool,
}

/// The SD header's sensor bits (ShimmerObject.SDLogHeader), as many as LogAndStream logs.
const SD_ACCEL_LN: u32 = 1 << 7;
const SD_GYRO: u32 = 1 << 6;
const SD_MAG: u32 = 1 << 5;
const SD_EXG1_24BIT: u32 = 1 << 4;
const SD_EXG2_24BIT: u32 = 1 << 3;
const SD_GSR: u32 = 1 << 2;
const SD_EXT_EXP_A7: u32 = 1 << 1;
const SD_EXT_EXP_A6: u32 = 1 << 0;
const SD_BRIDGE_AMP: u32 = 1 << 15;
const SD_ECG_TO_HR_FW: u32 = 1 << 14;
const SD_BATTERY: u32 = 1 << 13;
const SD_ACCEL_WR: u32 = 1 << 12;
const SD_EXT_EXP_A15: u32 = 1 << 11;
const SD_INT_EXP_A1: u32 = 1 << 10;
const SD_INT_EXP_A12: u32 = 1 << 9;
const SD_INT_EXP_A13: u32 = 1 << 8;
const SD_INT_EXP_A14: u32 = 1 << 23;
const SD_ACCEL_MPU: u32 = 1 << 22;
const SD_MAG_MPU: u32 = 1 << 21;
const SD_EXG1_16BIT: u32 = 1 << 20;
const SD_EXG2_16BIT: u32 = 1 << 19;
const SD_BMPX80: u32 = 1 << 18;

/// A Shimmer3's records are not self-describing: ShimmerSDLog.interpretdatapacketformat builds
/// their layout from the enabled sensors, in this fixed order, with these types. Channel IDs are
/// the inquiry's, so that the decoder finds them; the firmware heart rate, which the inquiry has
/// no ID for and nothing decodes, takes an ID of its own (0xE6).
fn sd_layout_shimmer3(enabled: u32, new_imu: bool) -> Vec<(u8, Kind)> {
    use Kind::*;
    let groups: [(u32, &[(u8, Kind)]); 21] = [
        (SD_ACCEL_LN, &[(0x00, U12), (0x01, U12), (0x02, U12)]),
        (SD_BATTERY, &[(0x03, U12)]),
        (SD_EXT_EXP_A7, &[(0x0D, U12)]),
        (SD_EXT_EXP_A6, &[(0x0E, U12)]),
        (SD_EXT_EXP_A15, &[(0x0F, U12)]),
        (SD_INT_EXP_A12, &[(0x11, U12)]),
        (SD_INT_EXP_A13, &[(0x12, U12)]),
        (SD_INT_EXP_A14, &[(0x13, U12)]),
        (SD_BRIDGE_AMP, &[(0x27, U12), (0x28, U12)]), // high, then low
        (SD_GSR, &[(0x1C, U16)]),
        (SD_INT_EXP_A1, &[(0x10, U12)]),
        (SD_GYRO, &[(0x0A, I16R), (0x0B, I16R), (0x0C, I16R)]),
        (SD_ACCEL_WR, &[(0x04, I16), (0x05, I16), (0x06, I16)]),
        (SD_MAG, &[]), // below: its order and type depend on the sensor
        (SD_ACCEL_MPU, &[(0x14, I16R), (0x15, I16R), (0x16, I16R)]),
        (SD_MAG_MPU, &[(0x17, I16), (0x18, I16), (0x19, I16)]),
        (SD_BMPX80, &[(0x1A, U16R), (0x1B, U24R)]), // temperature, then pressure
        (SD_EXG1_24BIT, &[(0x1D, U8), (0x1E, I24R), (0x1F, I24R)]),
        (SD_EXG2_24BIT, &[(0x20, U8), (0x21, I24R), (0x22, I24R)]),
        (SD_EXG1_16BIT, &[(0x1D, U8), (0x23, I16R), (0x24, I16R)]),
        (SD_EXG2_16BIT, &[(0x20, U8), (0x25, I16R), (0x26, I16R)]),
    ];
    let mut layout = Vec::new();
    for (bit, channels) in groups {
        if enabled & bit == 0 {
            continue;
        }
        if bit == SD_MAG {
            // The LSM303AHTR logs X, Y, Z little-endian; the LSM303DLHC X, Z, Y big-endian.
            layout.extend(if new_imu {
                [(0x07, I16), (0x08, I16), (0x09, I16)]
            } else {
                [(0x07, I16R), (0x09, I16R), (0x08, I16R)]
            });
        } else {
            layout.extend_from_slice(channels);
        }
    }
    if enabled & SD_ECG_TO_HR_FW != 0 {
        layout.push((0xE6, U8));
    }
    layout
}

/// A Shimmer3's enabled-sensor bits from the channels an inquiry lists, as
/// ShimmerObject.updateEnabledSensorsFromChannels sets them: a sensor is on if any of its
/// channels is listed (an ExG chip's status byte, which both resolutions share, does not count).
fn sensors_from_channels(ids: &[u8]) -> u32 {
    (0..24)
        .map(|k| 1u32 << k)
        .filter(|&bit| {
            sd_layout_shimmer3(bit, false)
                .iter()
                .any(|&(id, _)| id != 0x1D && id != 0x20 && id < 0xE0 && ids.contains(&id))
        })
        .fold(0, |bits, bit| bits | bit)
}

/// Ten ExG registers, CONFIG1 first.
fn exg_chip(registers: &[u8]) -> ExgChip {
    let mut chip = ExgChip::default();
    chip.registers.copy_from_slice(&registers[..10]);
    chip
}

/// The channels buildMsg decodes from one ExG chip in a mode, by channel (0 or 1), in its order.
/// A three-unipolar chip 1 is named as custom; in ECG chip 2's first channel is not decoded, and
/// in respiration it comes second, as respiration.
fn exg_channel_names(chip: usize, mode: ExgMode, sixteen_bit: bool) -> Vec<(usize, &'static str)> {
    use ExgMode::*;
    let n = |bit24: &'static str, bit16: &'static str| if sixteen_bit { bit16 } else { bit24 };
    match (chip, mode) {
        (0, Ecg | Respiration) => vec![
            (0, n("ECG_LL-RA_24BIT", "ECG_LL-RA_16BIT")),
            (1, n("ECG_LA-RA_24BIT", "ECG_LA-RA_16BIT")),
        ],
        (0, Emg) => vec![
            (0, n("EMG_CH1_24BIT", "EMG_CH1_16BIT")),
            (1, n("EMG_CH2_24BIT", "EMG_CH2_16BIT")),
        ],
        (0, TestSignal) => vec![
            (0, n("Test_CHIP1_CH1_24BIT", "Test_CHIP1_CH1_16BIT")),
            (1, n("Test_CHIP1_CH2_24BIT", "Test_CHIP1_CH2_16BIT")),
        ],
        (0, ThreeUnipolar | Custom) => vec![
            (0, n("ExG1_CH1_24BIT", "ExG1_CH1_16BIT")),
            (1, n("ExG1_CH2_24BIT", "ExG1_CH2_16BIT")),
        ],
        (_, Ecg) => vec![(1, n("ECG_Vx-RL_24BIT", "ECG_Vx-RL_16BIT"))],
        (_, Respiration) => vec![
            (1, n("ECG_Vx-RL_24BIT", "ECG_Vx-RL_16BIT")),
            (0, n("ECG_RESP_24BIT", "ECG_RESP_16BIT")),
        ],
        (_, TestSignal) => vec![
            (0, n("Test_CHIP2_CH1_24BIT", "Test_CHIP2_CH1_16BIT")),
            (1, n("Test_CHIP2_CH2_24BIT", "Test_CHIP2_CH2_16BIT")),
        ],
        (_, ThreeUnipolar) => vec![(1, n("ExG2_CH2_24BIT", "ExG2_CH2_16BIT"))],
        (_, Emg | Custom) => vec![
            (0, n("ExG2_CH1_24BIT", "ExG2_CH1_16BIT")),
            (1, n("ExG2_CH2_24BIT", "ExG2_CH2_16BIT")),
        ],
    }
}

/// A run of configuration bytes the firmware rewrites on a write (`config_rewritten_bytes`): the
/// bytes `start` to `start + length`, and in each the bits in `mask` (0xFF for the whole byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RewrittenBytes {
    pub start: usize,
    pub length: usize,
    pub mask: u8,
    pub what: &'static str,
}

const SHIMMER_REWRITTEN_BYTES: [RewrittenBytes; 2] = [
    RewrittenBytes { start: 224, length: 6, mask: 0xFF, what: "the Bluetooth MAC address" },
    RewrittenBytes { start: 230, length: 1, mask: 0x01, what: "the SD configuration-file flag" },
];

#[derive(Debug, Default)]
pub struct DeviceModel {
    pub hardware_version: u8,
    pub firmware_identifier: u16,
    pub firmware_version: (u16, u8, u8),
    pub firmware_version_code: i32,
    pub expansion_board: [u8; 3],
    pub imu: Imu,
    pub config: Vec<u8>,
    pub pressure_coefficients: Vec<u8>,
    pub crc_mode: u8,
    pub sampling_rate: f64,
    pub channel_ids: Vec<u8>,
    pub packet_size: usize,
    pub streaming: bool,
    pub source: Source,
    /// Whether the firmware has the event channel and configuration byte 232 (DEV-971), as the
    /// device answered when asked (`LogAndStreamProtocol::probe_event_channel`); None until then.
    /// LogAndStream_Shimmer3R v1.01.026 is the first Shimmer3R release with it, and no Shimmer3
    /// release has it yet. The builds before a release report the version of the release before
    /// them, so the device is asked.
    pub event_channel: Option<bool>,
    /// Whether the firmware records audio and has configuration byte 233 (DEV-99), as
    /// `LogAndStreamProtocol::probe_audio` found; None until then. From LogAndStream_Shimmer3R
    /// v1.01.026, the first release with it, the version says so (`audio::records_audio`); on
    /// v1.01.025, which the builds before that release report, the device is asked
    /// (`audio::may_record_audio`).
    pub audio: Option<bool>,

    pub accel_range: u8,
    pub gyro_range: u8,
    /// The wide-range accel's range setting (LSM303 or LIS2DW12).
    pub wr_accel_range: u8,
    /// A Shimmer3R's second mag's range setting (LIS3MDL, 0-3), in the field a Shimmer3's LSM303
    /// mag range has: from the configuration bytes where the board carries that mag, and from the
    /// inquiry and an SD header on every Shimmer3R. A value it does not have is ignored, as
    /// SensorLIS3MDL.setLIS3MDLAltMagRange ignores it.
    pub alt_mag_range: u8,
    /// The GSR range setting: 0-3, or 4 for auto-range.
    pub gsr_range: u8,
    /// The derived sensors (Configuration.Shimmer3.DerivedSensorsBitMask): bytes 0-3 from
    /// InfoMem (31-33, 118), bytes 0-7 from an SD header (40-42, 217-221).
    pub derived_sensors: u64,
    /// The ADS1292R ExG chips' registers.
    pub exg_chips: [ExgChip; 2],
    /// ALL_CALIBRATION_RESPONSE's records, on firmware without the configuration memory, applied
    /// with each inquiry (`apply_all_calibration`).
    legacy_calibration: Vec<u8>,
    /// On firmware without the configuration memory, its settings as the handshake read them by
    /// their own commands, in the configuration's layout (`older_config`).
    older_config: Vec<u8>,
    /// On firmware with the configuration memory, the configuration as the device runs it once
    /// setting commands have changed it (`write_running_settings`): `config` with those settings
    /// in it. None until one is acknowledged, and again whenever the stored configuration is read
    /// or written, which the device then runs.
    running: Option<Vec<u8>>,
    pub(crate) calibrations: Vec<((u16, u8), KinematicCalibration)>,
    /// A Shimmer3R's high-g accel and second mag where its board does not carry them, at their
    /// defaults. The Java decodes their channels anyway, with the sensor classes ShimmerObject
    /// starts with, which only an SD header calibrates: no configuration block or calibration dump
    /// reaches them, and the dump the driver writes leaves them out.
    unfitted: Vec<((u16, u8), KinematicCalibration)>,
    gyro_on_the_fly: GyroOnTheFly,
    /// The pressure resolution setting (config setup byte 3, bits 4-5): a BMP180's oversampling,
    /// which its compensation depends on.
    pressure_resolution: u8,
    /// A Shimmer3's BMP180 coefficients, the defaults until read.
    bmp180: Bmp180,
    /// A Shimmer3's BMP280 coefficients, the defaults until read.
    bmp280: Bmp280,
    /// The BMP390's coefficients, once read.
    bmp390: Option<Bmp390>,
    /// The pressure sensor a Shimmer3R named in its coefficients reply.
    pressure_sensor_in_band: Option<u8>,
    /// The handshake asked for the pressure sensor's coefficients and the firmware refused the
    /// command or did not answer it. Pressure and temperature then decode raw only, their
    /// calibrated values NaN, rather than compensated with a BMP180's or BMP280's defaults or an
    /// earlier link's coefficients. A BMP581 compensates on-chip and needs none, so it is not
    /// affected. Set and cleared by the handshake (`LogAndStreamProtocol`).
    pub pressure_coefficients_unserved: bool,
    /// SDH_PRESSURE_SENSOR_ID, from firmware that records it.
    pressure_sensor_sd_header: Option<u8>,
    /// SDH_BUTTON_LOG_MODE, an SD header's byte 225.
    sd_button_log_mode: Option<u8>,
    /// SDH_AUDIO_MODE, a Shimmer3R SD header's byte 226.
    sd_audio_mode: Option<u8>,
    /// (channel ID, type, offset) of each channel after the timestamp.
    layout: Vec<(u8, Kind, usize)>,
    channels: Vec<Channel>,
    /// What each packet decodes to; fixed with `channels`.
    decoding: Decoding,
    battery_percentage: f64,
    stream: StreamState,
    sd: SdClock,
    /// Whether a Bluetooth stream gets the `RealTime` channel (`set_sensor_clock_time`), and
    /// whether the channels as they are now have it: fixed with `channels`.
    sensor_clock_time: bool,
    real_time_channel: bool,
    timeline: Timeline,
}

impl DeviceModel {
    pub fn new() -> Self {
        DeviceModel {
            sampling_rate: f64::NAN,
            firmware_version_code: -1,
            // The default configuration's; InfoMem and the inquiry set the real one.
            gyro_range: 1,
            battery_percentage: -1.0,
            stream: StreamState {
                start_ms: -1.0,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    // --- Identity and firmware ---------------------------------------------------------------

    pub fn apply_hardware_version(&mut self, version: u8) {
        self.hardware_version = version;
        self.update_imu();
    }

    /// FW_VERSION_RESPONSE: identifier (2 bytes LE), major (2 bytes LE), minor, internal.
    pub fn apply_firmware_version(&mut self, six: &[u8]) {
        self.firmware_identifier = u16::from_le_bytes([six[0], six[1]]);
        self.firmware_version = (u16::from_le_bytes([six[2], six[3]]), six[4], six[5]);
        self.firmware_version_code = self.version_code();
    }

    /// ShimmerVerObject's version-code table, for LogAndStream on Shimmer3 and Shimmer3R: a
    /// Shimmer3R's every release is code 8, a Shimmer3's the rung of `SHIMMER3_VERSION_CODES` it
    /// has reached, and -1 below the first.
    fn version_code(&self) -> i32 {
        if self.firmware_identifier != LOGANDSTREAM {
            return -1;
        }
        let v = self.firmware_version;
        match self.hardware_version {
            SHIMMER_3R if v >= (0, 0, 1) => 8,
            SHIMMER_3 => SHIMMER3_VERSION_CODES
                .iter()
                .find(|(first, _)| v >= *first)
                .map_or(-1, |&(_, code)| code),
            _ => -1,
        }
    }

    fn firmware_at_least(&self, version: (u16, u8, u8)) -> bool {
        self.firmware_identifier == LOGANDSTREAM && self.firmware_version >= version
    }

    /// Whether the firmware has a feature that came with a Shimmer3 LogAndStream release
    /// (`Feature`). Every Shimmer3R release has them all, as does any device before its firmware
    /// is known.
    pub fn has(&self, feature: Feature) -> bool {
        self.hardware_version != SHIMMER_3 || self.firmware_at_least(feature.first_release())
    }

    /// Why the firmware cannot do what a feature is needed for, or None if it can: e.g.
    /// "LogAndStream v0.5.3 has no battery read; it came with v0.5.9".
    pub fn lacks(&self, feature: Feature) -> Option<String> {
        if self.has(feature) {
            return None;
        }
        let (major, minor, internal) = feature.first_release();
        Some(format!(
            "{} has no {}; it came with v{}.{:02}.{:03}",
            self.firmware_version_text(),
            feature.what(),
            major,
            minor,
            internal
        ))
    }

    /// How many bytes a data packet's or an SD record's timestamp takes
    /// (ShimmerObject.updateTimestampByteLength): 2 on a Shimmer3 before LogAndStream v0.5.4
    /// (version code 6), 3 on every later release and every Shimmer3R.
    pub fn timestamp_bytes(&self) -> usize {
        if self.has(Feature::ThreeByteTimestamp) {
            3
        } else {
            2
        }
    }

    /// The timestamp counter's modulo: 2^24, or 2^16 for a 2-byte timestamp.
    fn timestamp_modulo(&self) -> f64 {
        (1u32 << (8 * self.timestamp_bytes())) as f64
    }

    pub fn is_supported_hardware(&self) -> bool {
        self.hardware_version == SHIMMER_3 || self.hardware_version == SHIMMER_3R
    }

    /// Whether the firmware takes DUMMY_COMMAND without answering it: Shimmer3 LogAndStream
    /// v1.00.013 and later, Shimmer3R v1.00.046 and later (log-and-stream-common d4d5428,
    /// `Comms/shimmer_bt_uart.c`, which reached those releases). Earlier firmware ACKs it, as does
    /// any device before its firmware is known.
    pub fn dummy_command_unanswered(&self) -> bool {
        match self.hardware_version {
            SHIMMER_3 => self.firmware_at_least((1, 0, 13)),
            SHIMMER_3R => self.firmware_at_least((1, 0, 46)),
            _ => false,
        }
    }

    /// How many status bytes GET_STATUS answers with: two on a Shimmer3R from LogAndStream
    /// v1.00.024 (the second, USB plugged in), one on earlier ones and on a Shimmer3.
    pub fn status_byte_count(&self) -> usize {
        if self.hardware_version == SHIMMER_3R && self.firmware_at_least((1, 0, 24)) {
            2
        } else {
            1
        }
    }

    /// An ExG board: ECG/EMG (SR37) or ECG/EMG/Resp (SR47).
    pub fn has_exg_board(&self) -> bool {
        matches!(self.expansion_board[0], SR_EXG | SR_EXG_UNIFIED)
    }

    /// ShimmerObject.isShimmer3RwithHighGAccelSupport: a Shimmer3R whose board carries the ADXL371.
    pub fn has_high_g_accel(&self) -> bool {
        self.hardware_version == SHIMMER_3R
            && (self.expansion_board[0] == SR_SHIMMER3 || self.has_alt_parts_board())
    }

    /// ShimmerObject.isShimmer3RwithAltMagSupport: a Shimmer3R whose board carries the LIS3MDL.
    pub fn has_alt_mag(&self) -> bool {
        self.hardware_version == SHIMMER_3R
            && (self.expansion_board == [SR_SHIMMER3, 11, 0] || self.has_alt_parts_board())
    }

    /// The boards that both of the above list.
    fn has_alt_parts_board(&self) -> bool {
        matches!(
            self.expansion_board,
            [SR_PROTO3_DELUXE, 4, 0]
                | [SR_BR_AMP_UNIFIED, 4, 0]
                | [SR_GSR_UNIFIED, 6, 0]
                | [SR_GSR_UNIFIED, 7, 0]
                | [SR_GSR_UNIFIED, 7, 1]
                | [SR_GSR_UNIFIED, 8, 0]
                | [SR_EXG_UNIFIED, 7, 0]
                | [SR_EXG_UNIFIED, 7, 1]
                | [SR_EXG_UNIFIED, 8, 0]
        )
    }

    pub fn device_name(&self) -> &'static str {
        if self.hardware_version == SHIMMER_3R {
            "Shimmer3R"
        } else {
            "Shimmer3"
        }
    }

    /// The hardware as Shimmer's labels name it, e.g. "Shimmer3R GSR+
    /// (SR48-8-1)": the platform, the expansion board's name, and its SR code (id, revision,
    /// special revision). An unnamed board shows only its code; an unprogrammed one (all 0x00 or
    /// all 0xFF) leaves just the platform.
    pub fn hardware_text(&self) -> String {
        let platform = self.device_name();
        let [id, rev, special] = self.expansion_board;
        if [id, rev, special] == [0x00; 3] || [id, rev, special] == [0xFF; 3] {
            return platform.to_string();
        }
        let code = crate::expansion_board::sr_code([id, rev, special]);
        match crate::expansion_board::board_name(id) {
            Some(name) => format!("{} {} ({})", platform, name, code),
            None => format!("{} ({})", platform, code),
        }
    }

    /// The firmware as its release tags spell the version, e.g. "LogAndStream v1.01.016" (the
    /// Java's firmware label and getFirmwareVersionParsedVersionNumberFilled).
    pub fn firmware_version_text(&self) -> String {
        let (major, minor, internal) = self.firmware_version;
        let label = if self.firmware_identifier == LOGANDSTREAM {
            "LogAndStream".to_string()
        } else {
            format!("firmware ID {}", self.firmware_identifier)
        };
        format!("{} v{}.{:02}.{:03}", label, major, minor, internal)
    }

    /// The Bluetooth MAC address, as the Java driver's getMacIdFromInfoMem gives it: configuration
    /// bytes 224-229, where the firmware keeps its Bluetooth module's (shimmer_config.c), as 12
    /// upper-case hex digits in that order (ShimmerObject.configBytesParse,
    /// UtilShimmer.bytesToHexString), on a Shimmer3 and a Shimmer3R alike. None until the
    /// configuration is read, and for one the driver does not parse (its first six bytes all 0xFF).
    /// None too for a unit not provisioned, all six 0xFF, which the firmware takes for no
    /// configuration at all (ShimConfig_areConfigBytesValid); the driver gives "FFFFFFFFFFFF".
    /// And None for all six zero, which no Bluetooth module reports: the driver takes it, as it
    /// takes all 0xFF, for no address (UtilShimmer.isValidMac, MAC_ADDRESS_ZEROS).
    pub fn mac_address(&self) -> Option<String> {
        let mac = self.config.get(224..230).filter(|_| self.config_valid())?;
        if mac == [0xFF; 6] || mac == [0x00; 6] {
            return None;
        }
        Some(mac.iter().map(|b| format!("{:02X}", b)).collect())
    }

    /// The configuration bytes the firmware rewrites itself on a configuration write, which a
    /// read-back must not hold against the host: the Bluetooth MAC address, bytes 224-229, which
    /// it overwrites with the address its own Bluetooth module reports, and the SD
    /// configuration-file flag, byte 230 bit 0, which it rewrites as it regenerates its SD
    /// configuration (log-and-stream-common `shimmer_config.c`; the Java driver's
    /// `idxSDConfigDelayFlag`, 128 + 102). The two layouts the model knows, a Shimmer3's and a
    /// Shimmer3R's, share them; none for any other hardware, and before the handshake has said
    /// which this is.
    pub fn config_rewritten_bytes(&self) -> &'static [RewrittenBytes] {
        match self.hardware_version {
            SHIMMER_3 | SHIMMER_3R => &SHIMMER_REWRITTEN_BYTES,
            _ => &[],
        }
    }

    /// None if supported, otherwise why not. Every LogAndStream release is supported: on a
    /// Shimmer3 those with a version code (from v0.1.0), what each has decided by `Feature`; on a
    /// Shimmer3R all of them. BtStream and SDLog, separate firmwares, are not.
    pub fn unsupported_firmware(&self) -> Option<String> {
        if self.firmware_identifier != LOGANDSTREAM {
            return Some(format!(
                "firmware {} is not LogAndStream",
                self.firmware_version_text()
            ));
        }
        if self.hardware_version == SHIMMER_3 && self.firmware_version_code < 0 {
            let (major, minor, internal) =
                SHIMMER3_VERSION_CODES[SHIMMER3_VERSION_CODES.len() - 1].0;
            return Some(format!(
                "Shimmer3 firmware {} is older than LogAndStream v{}.{:02}.{:03}, the first \
                 release; update the firmware",
                self.firmware_version_text(),
                major,
                minor,
                internal
            ));
        }
        None
    }

    /// ShimmerBluetooth.isBtCrcModeSupported: not on a Shimmer3R before LogAndStream v1.00.011
    /// (isBtCrcClearedWhenSensingStops). That firmware turns its checksums off whenever streaming
    /// stops (shimmer3r-firmware c8016de3 took the setBtCrcMode(CRC_OFF) calls out), so a host that
    /// turned them on would expect them on every reply after the first stop.
    pub fn is_bt_crc_mode_supported(&self) -> bool {
        let drops_them_at_stop =
            self.hardware_version == SHIMMER_3R && !self.firmware_at_least((1, 0, 11));
        self.firmware_version_code >= 8 && !drops_them_at_stop
    }

    /// Whether the firmware runs this factory test suite (SET_FACTORY_TEST): it acknowledges any
    /// suite, and runs, and prints a report for, only those below its FACTORY_TEST_COUNT
    /// (`Comms/shimmer_bt_uart.c`, ShimBt_processCmd). Suites 0 to 2 run on every Shimmer3R
    /// release (from LogAndStream v0.00.002) and on a Shimmer3 from v1.00.003
    /// (`Feature::FactoryTest`). The LED states (3) came with log-and-stream-common's
    /// `Test/shimmer_test.c`: Shimmer3R LogAndStream v1.00.031 and Shimmer3 v1.00.005.
    pub fn runs_factory_test_suite(&self, suite: u8) -> bool {
        match suite {
            0..=2 => self.has(Feature::FactoryTest),
            3 => {
                self.has(Feature::FactoryTestLedStates)
                    && (self.hardware_version != SHIMMER_3R || self.firmware_at_least((1, 0, 31)))
            }
            _ => false,
        }
    }

    /// DAUGHTER_CARD_ID_RESPONSE: the expansion board, which decides a Shimmer3's sensors. A
    /// different board may carry a different pressure sensor, so the one a reply or an SD header
    /// named is forgotten (ShimmerObject.setExpansionBoardDetails), and either is applied after it.
    pub fn apply_expansion_board(&mut self, three: &[u8]) {
        self.expansion_board = [three[0], three[1], three[2]];
        self.pressure_sensor_in_band = None;
        self.pressure_sensor_sd_header = None;
        self.update_imu();
    }

    /// Why the firmware does not take this checksum mode (SET_CRC: 0 off, 1 or 2 bytes), as the
    /// Java driver's writeBtCommsCrcMode refuses one, or None if it does. Off needs the command,
    /// version code 8 (a Shimmer3 from LogAndStream v0.13.7, every Shimmer3R); on also needs a
    /// firmware that keeps it once sensing stops (`is_bt_crc_mode_supported`: not a Shimmer3R
    /// before v1.00.011); and 2 bytes are refused on a Shimmer3R from v1.00.024 to v1.00.049,
    /// whose pushed status overruns its buffer with a 2-byte checksum and faults
    /// (isTwoByteCrcOverrunningStatusPush; log-and-stream-common's ShimBt_instreamStatusRespSend
    /// before v1.00.050). A mode above 2 is not one: the firmware takes it as off
    /// (ShimBt_setCrcMode), so it is refused too.
    pub fn crc_mode_refusal(&self, mode: u8) -> Option<String> {
        let firmware = self.firmware_version_text();
        if mode > 2 {
            return Some(format!(
                "checksum mode {} is not one (0 off, 1 or 2 bytes)",
                mode
            ));
        }
        if self.firmware_version_code < 8 {
            return Some(format!(
                "{} has no checksums; they came with v0.13.7",
                firmware
            ));
        }
        if mode > 0 && !self.is_bt_crc_mode_supported() {
            return Some(format!(
                "{} turns checksums off whenever sensing stops without saying so; they are kept \
                 from v1.00.011",
                firmware
            ));
        }
        let status_push_overrun = self.hardware_version == SHIMMER_3R
            && self.firmware_at_least((1, 0, 24))
            && !self.firmware_at_least((1, 0, 50));
        if mode == 2 && status_push_overrun {
            return Some(format!(
                "{} faults when it pushes its status with a 2-byte checksum; 2 bytes are taken \
                 from v1.00.050, and 1 byte here",
                firmware
            ));
        }
        None
    }

    pub fn apply_crc_mode(&mut self, mode: u8) {
        self.crc_mode = mode;
    }

    /// As the Java recreates its sensor classes when the hardware or expansion board changes:
    /// the sensors, at their default calibrations.
    fn update_imu(&mut self) {
        let imu = match self.hardware_version {
            SHIMMER_3R => Imu::Shimmer3R,
            SHIMMER_3 if self.is_new_imu_per_sr_number() => Imu::Shimmer3NewImu,
            SHIMMER_3 => Imu::Shimmer3,
            _ => Imu::Unknown,
        };
        self.imu = imu;
        let (high_g, alt_mag) = (self.has_high_g_accel(), self.has_alt_mag());
        self.calibrations = default_calibrations(imu, high_g, alt_mag);
        self.unfitted = if imu == Imu::Shimmer3R {
            default_calibrations(Imu::Unknown, !high_g, !alt_mag)
        } else {
            Vec::new()
        };
        self.alt_mag_range = 0;
        self.pressure_resolution = 0;
        self.bmp180 = Bmp180::default();
        self.bmp280 = Bmp280::default();
    }

    /// ShimmerObject.isSupportedNewImuSensors: by the board's SR number alone, whatever the
    /// hardware. A Shimmer3's IMU generation; on a Shimmer3R it only decides how long an SD
    /// header's pressure coefficients block is read (`apply_sd_header`).
    fn is_new_imu_per_sr_number(&self) -> bool {
        let [id, rev, special] = self.expansion_board;
        (id == SR_EXG_UNIFIED && rev >= 3)
            || (id == SR_GSR_UNIFIED && rev >= 3)
            || (id == SR_BR_AMP_UNIFIED && rev >= 3)
            || (id == SR_SHIMMER3 && rev >= 6)
            || special == 171 // any expansion board on a new-IMU base board
            || (id == SR_PROTO3_DELUXE && rev >= 3)
            || (id == SR_PROTO3_MINI && rev >= 3)
    }

    // --- Where the handshake differs ---------------------------------------------------------

    pub fn config_byte_length(&self) -> usize {
        CONFIG_BYTE_LENGTH
    }

    /// Where GET_INFOMEM and SET_INFOMEM address the configuration's first byte: 0, or 0x1800 on
    /// a Shimmer3 before LogAndStream v0.5.16 (`Feature::FlatConfigurationAddresses`).
    pub fn config_byte_start_address(&self) -> usize {
        if self.has(Feature::FlatConfigurationAddresses) {
            CONFIG_BYTE_START_ADDRESS
        } else {
            LEGACY_CONFIG_BYTE_START_ADDRESS
        }
    }

    /// INQUIRY_RESPONSE: the settings bytes before the channel list.
    pub fn inquiry_settings_length(&self) -> usize {
        if self.hardware_version == SHIMMER_3R {
            11
        } else {
            8
        }
    }

    /// INQUIRY_RESPONSE: which settings byte holds the channel count.
    pub fn inquiry_channel_count_index(&self) -> usize {
        if self.hardware_version == SHIMMER_3R {
            9
        } else {
            6
        }
    }

    /// As ShimmerBluetooth.readPressureCalibrationCoefficients decides: every supported Shimmer3
    /// (code 9); a Shimmer3R except on v1.01.006 with a BMP581 by SR number, which NACKs it.
    pub fn reads_pressure_coefficients(&self) -> bool {
        if self.hardware_version == SHIMMER_3R {
            return !self.is_bmp581_per_sr_number() || self.firmware_at_least((1, 1, 7));
        }
        self.firmware_version_code >= 9
    }

    /// ShimmerObject.isSupportedBmp581(svo, ebd): the SR-number rule and its firmware guard.
    fn is_bmp581_per_sr_number(&self) -> bool {
        if self.hardware_version != SHIMMER_3R {
            return false;
        }
        let gte = |sr: u8, rev: u8, special: u8| {
            let [id, r, s] = self.expansion_board;
            id == sr && if r != rev { r > rev } else { s >= special }
        };
        let board = gte(SR_SHIMMER3, 11, 2)
            || gte(SR_PROTO3_DELUXE, 4, 2)
            || gte(SR_EXG_UNIFIED, 8, 2)
            || (gte(SR_GSR_UNIFIED, 7, 2) && !gte(SR_GSR_UNIFIED, 8, 0))
            || gte(SR_GSR_UNIFIED, 8, 2)
            || gte(SR_BR_AMP_UNIFIED, 4, 2);
        board && self.firmware_at_least((1, 1, 6))
    }

    // --- Configuration and calibration -------------------------------------------------------

    /// ConfigByteLayout: config bytes starting with six 0xFF were never written.
    fn config_valid(&self) -> bool {
        self.config.len() >= CONFIG_BYTE_LENGTH && self.config[..6] != [0xFF; 6]
    }

    /// Derived sensor bit 29 (GYRO_ON_THE_FLY_CAL), which the Java runs over Bluetooth and on SD
    /// import alike.
    pub fn gyro_on_the_fly_enabled(&self) -> bool {
        self.derived_sensors & DERIVED_GYRO_ON_THE_FLY_CAL != 0
    }

    /// Experiment config byte 1 (byte 218), bit 4.
    fn uses_tcxo(&self) -> bool {
        self.config_valid() && self.config[218] & 0x10 != 0
    }

    /// The TCXO's sampling clock, as ShimmerObject.getSamplingClockFreq: 20 MHz / 64 on an SR47-1-1
    /// board (isTcxoClock20MHz), 16.369 MHz / 64 on every other.
    fn tcxo_hz(&self) -> f64 {
        if self.expansion_board == [SR_EXG_UNIFIED, 1, 1] {
            TCXO_20MHZ_HZ
        } else {
            TCXO_HZ
        }
    }

    /// The parts of ShimmerObject.configBytesParse and the sensor classes' parsers that the decode
    /// depends on: the ranges, then each sensor's calibration at its current range.
    pub fn apply_config_bytes(&mut self, config: &[u8]) {
        self.config = config.to_vec();
        self.running = None;
        self.derived_sensors = 0;
        if !self.config_valid() {
            return; // the Java falls back to its default configuration
        }
        // Config setup bytes 0 and 3, the ExG chips' registers, and the derived sensors, which
        // count only if their first two bytes are not 0xFF: eight bytes, 31-33 then 118-122, or
        // the first three on a Shimmer3 before LogAndStream v0.7.1
        // (ShimmerObject.parseEnabledDerivedSensorsForMaps, isSupportedEightByteDerivedSensors).
        self.wr_accel_range = (config[6] >> 2) & 0x03;
        self.gsr_range = (config[9] >> 1) & 0x07;
        self.pressure_resolution = (config[9] >> 4) & 0x03;
        if self.has_alt_mag() {
            self.set_alt_mag_range((config[8] >> 5) & 0x07);
        }
        self.exg_chips = [exg_chip(&config[10..20]), exg_chip(&config[20..30])];
        let derived_bytes = self.derived_sensor_bytes();
        self.derived_sensors = if config[31] != 0xFF && config[32] != 0xFF {
            derived_bytes
                .iter()
                .enumerate()
                .fold(0, |d, (i, &at)| d | (config[at] as u64) << (8 * i))
        } else {
            0
        };
        match self.imu {
            Imu::Unknown => return,
            Imu::Shimmer3R => {
                self.accel_range = (config[9] >> 6) & 0x03;
                self.gyro_range = ((config[130] >> 2) & 0x01) << 2 | (config[8] & 0x03);
            }
            Imu::Shimmer3NewImu | Imu::Shimmer3 => self.gyro_range = config[8] & 0x03,
        }
        for (at, sensor_id, range) in self.calibration_blocks() {
            if let Some(c) = self.calibration_mut(sensor_id, range) {
                c.parse(&config[at..at + 21], INFOMEM);
            }
        }
    }

    /// The configuration bytes' calibration blocks: each one's offset, and the sensor and range
    /// whose calibration it holds, the range in use (each sensor class's configBytesParse and
    /// configBytesGenerate); the high-g accel's and the second mag's where a Shimmer3R's board
    /// carries them.
    pub(crate) fn calibration_blocks(&self) -> Vec<(usize, u16, u8)> {
        let mut blocks: Vec<(usize, u16, u8)> =
            [(34, ACCEL_LN), (55, GYRO), (76, MAG), (97, ACCEL_WR)]
                .into_iter()
                .map(|(at, group)| {
                    let (sensor_id, range) = self.inertial_calibration(group);
                    (at, sensor_id, range)
                })
                .collect();
        if self.has_high_g_accel() {
            blocks.push((133, SENSOR_ADXL371_ACCEL_HIGHG, 0));
        }
        if self.has_alt_mag() {
            blocks.push((154, SENSOR_LIS3MDL_MAG_ALT, self.alt_mag_range));
        }
        blocks
    }

    /// SensorLIS3MDL.setLIS3MDLAltMagRange: one of its four ranges, or no change.
    fn set_alt_mag_range(&mut self, range: u8) {
        if range <= 3 {
            self.alt_mag_range = range;
        }
    }

    /// A Shimmer3's analog accel has one range.
    fn accel_range_in_use(&self) -> u8 {
        if self.imu == Imu::Shimmer3R {
            self.accel_range
        } else {
            0
        }
    }

    /// The LSM303AHTR and LIS2MDL have one range. For the LSM303DLHC the driver always uses its
    /// first range's calibration (1, ±1.3 Ga), whatever range is configured:
    /// SensorLSM303DLHC.setLSM303MagRange updates the wide-range accel's calibration in use, not
    /// the mag's. Kept, so that the values match the driver's.
    fn mag_range_in_use(&self) -> u8 {
        if self.imu == Imu::Shimmer3 {
            1
        } else {
            0
        }
    }

    fn calibration_mut(&mut self, sensor_id: u16, range: u8) -> Option<&mut KinematicCalibration> {
        self.calibrations
            .iter_mut()
            .find(|(key, _)| *key == (sensor_id, range))
            .map(|(_, c)| c)
    }

    /// The calibration a sensor is decoded with: the device's, or, for a Shimmer3R's high-g accel
    /// or second mag that its board does not carry, the default the Java decodes it with.
    fn decoding_calibration(&self, sensor_id: u16, range: u8) -> Option<&KinematicCalibration> {
        let key = (sensor_id, range);
        self.calibrations
            .iter()
            .chain(&self.unfitted)
            .find(|(k, _)| *k == key)
            .map(|(_, c)| c)
    }

    fn decoding_calibration_mut(
        &mut self,
        sensor_id: u16,
        range: u8,
    ) -> Option<&mut KinematicCalibration> {
        let key = (sensor_id, range);
        self.calibrations
            .iter_mut()
            .chain(self.unfitted.iter_mut())
            .find(|(k, _)| *k == key)
            .map(|(_, c)| c)
    }

    /// The calibration of a (sensor ID, range), for inspection.
    pub fn calibration(&self, sensor_id: u16, range: u8) -> Option<&KinematicCalibration> {
        self.calibrations
            .iter()
            .find(|(key, _)| *key == (sensor_id, range))
            .map(|(_, c)| c)
    }

    /// PRESSURE_CALIBRATION_COEFFICIENTS_RESPONSE: the sensor ID, then its coefficients
    /// (ShimmerBluetooth.processPressureCalibCoefficientsResponse). A Shimmer3R's reply names its
    /// sensor, which overrides the SR-number rule; a BMP390's coefficients are applied, and a
    /// BMP581 has none. A Shimmer3's are applied if they are for the sensor it carries, its BMP180
    /// or BMP280, and refused otherwise.
    pub fn apply_pressure_coefficients(&mut self, payload: &[u8]) -> Option<String> {
        if payload.is_empty() {
            return Some("zero length, no sensor ID".to_string());
        }
        self.pressure_coefficients = payload.to_vec();
        let (sensor, coefficients) = (payload[0], &payload[1..]);
        let expected = match sensor {
            PRESSURE_SENSOR_BMP180 => 22,
            PRESSURE_SENSOR_BMP280 => 24,
            PRESSURE_SENSOR_BMP390 => 21,
            PRESSURE_SENSOR_BMP581 => 0, // self-compensating
            _ => return Some(format!("unknown sensor ID {}", sensor)),
        };
        if coefficients.len() != expected {
            return Some(format!(
                "sensor ID {} with {} coefficient bytes, expected {}",
                sensor,
                coefficients.len(),
                expected
            ));
        }
        if self.hardware_version == SHIMMER_3R {
            if sensor != PRESSURE_SENSOR_BMP390 && sensor != PRESSURE_SENSOR_BMP581 {
                return Some(format!(
                    "a Shimmer3R carries a BMP390 or BMP581, not sensor ID {}",
                    sensor
                ));
            }
            self.pressure_sensor_in_band = Some(sensor);
            if sensor == PRESSURE_SENSOR_BMP390 {
                if let Some(b) = Bmp390::parse(coefficients) {
                    self.bmp390 = Some(b);
                }
            }
            self.update_channels();
        } else if self.pressure_sensor() != Some(sensor) {
            return Some(format!(
                "coefficients for sensor ID {}, but the board carries sensor ID {}",
                sensor,
                self.pressure_sensor().map_or(-1, i32::from)
            ));
        } else {
            match sensor {
                PRESSURE_SENSOR_BMP180 => {
                    if let Some(b) = Bmp180::parse(coefficients) {
                        self.bmp180 = b;
                    }
                }
                PRESSURE_SENSOR_BMP280 => {
                    if let Some(b) = Bmp280::parse(coefficients) {
                        self.bmp280 = b;
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The pressure sensor fitted, as the Java decides it: on a Shimmer3R the sensor named in-band,
    /// then the SD header's, then the SR-number rule (isSupportedBmp581); on a Shimmer3 the SD
    /// header's, then the IMU generation (isSupportedBmp280). None if the SD header says the
    /// sensor is not fitted or not one this platform carries, when the Java leaves pressure
    /// uncalibrated.
    pub fn pressure_sensor(&self) -> Option<u8> {
        let r3 = self.hardware_version == SHIMMER_3R;
        if let (true, Some(sensor)) = (r3, self.pressure_sensor_in_band) {
            return Some(sensor);
        }
        if let Some(value) = self.pressure_sensor_sd_header {
            // SdHeaderPressureSensorId: 0xFE not fitted; bits 0-6 the sensor, bit 7 inferred.
            let sensor = value & 0x7F;
            let handled = if r3 {
                sensor == PRESSURE_SENSOR_BMP390 || sensor == PRESSURE_SENSOR_BMP581
            } else {
                sensor == PRESSURE_SENSOR_BMP180 || sensor == PRESSURE_SENSOR_BMP280
            };
            return (value != 0xFE && handled).then_some(sensor);
        }
        Some(if r3 && self.is_bmp581_per_sr_number() {
            PRESSURE_SENSOR_BMP581
        } else if r3 {
            PRESSURE_SENSOR_BMP390
        } else if self.imu == Imu::Shimmer3NewImu {
            PRESSURE_SENSOR_BMP280
        } else {
            PRESSURE_SENSOR_BMP180
        })
    }

    /// Where the configuration holds the derived-sensor bytes, lowest first: 31-33 then 118-122,
    /// or only 31-33 on a Shimmer3 before LogAndStream v0.7.1
    /// (`Feature::EightByteDerivedSensors`).
    pub(crate) fn derived_sensor_bytes(&self) -> &'static [usize] {
        const EIGHT: [usize; 8] = [31, 32, 33, 118, 119, 120, 121, 122];
        if self.has(Feature::EightByteDerivedSensors) {
            &EIGHT
        } else {
            &EIGHT[..3]
        }
    }

    /// ShimmerDevice.isSupportedDerivedSensors, for the firmware this core reads.
    fn supports_derived_sensors(&self) -> bool {
        self.hardware_version == SHIMMER_3R || self.firmware_at_least((0, 3, 17))
    }

    /// ShimmerDevice.calibByteDumpParse: after the length (2 bytes) and version (8 bytes),
    /// records of [sensor ID u16 LE, range, length, 8-byte time, calibration bytes], each taken
    /// with its time. A later record for the same sensor and range replaces an earlier one; a
    /// truncated one ends it.
    pub fn apply_calibration_dump(&mut self, dump: &[u8]) {
        if dump.iter().all(|&b| b == 0) || dump.len() <= 2 {
            return;
        }
        let mut i = 10;
        while dump.len().saturating_sub(i) > 12 {
            // As the Java computes it, sign extension and all.
            let sensor_id =
                (((dump[i + 1] as i8 as i32) << 8 | dump[i] as i8 as i32) & 0xFFFF) as u16;
            let range = dump[i + 2];
            let end = i + 12 + dump[i + 3] as usize;
            if end > dump.len() {
                break;
            }
            let record = dump[i + 12..end].to_vec();
            let time: [u8; 8] = dump[i + 4..i + 12].try_into().unwrap();
            if let Some(c) = self.calibration_mut(sensor_id, range) {
                c.parse_dump_record(time, &record, RADIO_DUMP);
            }
            i = end;
        }
    }

    // --- Firmware without the configuration memory ------------------------------------------

    /// ALL_CALIBRATION_RESPONSE, read where the firmware has no configuration memory
    /// (`Feature::ConfigurationMemory`): four 21-byte records, the low-noise accel's, the gyro's,
    /// the mag's and the wide-range accel's, as the configuration's calibration blocks hold them
    /// (ShimmerBluetooth.processAccelCalReadBytes and the three after it). The Java driver reads
    /// the ranges first, so each lands at its sensor's range in use: here the inquiry gives the
    /// ranges, and the records are applied with it. They are the same records the configuration's
    /// calibration blocks hold on later firmware, and are given that source (`INFOMEM`): the Java
    /// driver's own, LEGACY_BT_COMMAND, has no value in the C ABI's SHIMMER_CALIBRATION_FROM_*.
    pub fn apply_all_calibration(&mut self, records: &[u8]) {
        self.legacy_calibration = records.to_vec();
    }

    /// The records ALL_CALIBRATION_RESPONSE gave, each at its sensor's range in use.
    fn apply_legacy_calibration(&mut self) {
        if self.legacy_calibration.len() < 4 * 21 {
            return;
        }
        for (k, group) in [ACCEL_LN, GYRO, MAG, ACCEL_WR].into_iter().enumerate() {
            let (sensor_id, range) = self.inertial_calibration(group);
            let record = self.legacy_calibration[21 * k..21 * (k + 1)].to_vec();
            if let Some(c) = self.calibration_mut(sensor_id, range) {
                c.parse(&record, INFOMEM);
            }
        }
    }

    /// EXG_REGS_RESPONSE, read where the firmware has no configuration memory: one chip's ten
    /// ADS1292R registers, chip 0 or 1 (ShimmerBluetooth.setEXG1RegisterArray,
    /// setEXG2RegisterArray).
    pub fn apply_exg_registers(&mut self, chip: usize, registers: &[u8]) {
        if chip < 2 && registers.len() >= 10 {
            self.exg_chips[chip] = exg_chip(registers);
            if !self.has(Feature::ConfigurationMemory) {
                let at = 10 + 10 * chip;
                self.older_config_mut()[at..at + 10].copy_from_slice(&registers[..10]);
            }
        }
    }

    /// On firmware without the configuration memory (`Feature::ConfigurationMemory`), the
    /// settings the handshake read by their own commands, where the configuration bytes hold
    /// them: the sampling rate (bytes 0-1), the buffer size (2), the sensors the channels show
    /// (3-5, as ShimmerObject.updateEnabledSensorsFromChannels reads them), the four config setup
    /// bytes (6-9) and both ExG chips' registers (10-29); every other byte 0. None until the
    /// inquiry has been read, and on firmware with the configuration memory.
    /// `configure::Configuration::of_older` edits them, and `LogAndStreamProtocol::configure`
    /// writes them (`setting_commands`).
    pub fn older_config(&self) -> Option<&[u8]> {
        let read = !self.has(Feature::ConfigurationMemory)
            && !self.sampling_rate.is_nan()
            && self.older_config.len() == CONFIG_BYTE_LENGTH;
        read.then_some(&self.older_config[..])
    }

    fn older_config_mut(&mut self) -> &mut Vec<u8> {
        self.older_config.resize(CONFIG_BYTE_LENGTH, 0);
        &mut self.older_config
    }

    /// The configuration the device runs: the stored one (`config`), with the settings that
    /// setting commands changed since it was last read or written (`write_running_settings`).
    pub fn running_config(&self) -> &[u8] {
        self.running.as_deref().unwrap_or(&self.config)
    }

    /// A setting command the device acknowledged (`setting_commands`), taken into the settings
    /// as the Java driver's processAckFromSetCommand takes it: the ExG chips' registers at once
    /// (SET_EXG_REGS); the rest, which the inquiry after the write reads back, into the bytes.
    pub fn apply_setting_command(&mut self, data: &[u8]) {
        if self.has(Feature::ConfigurationMemory) {
            let config = &self.config;
            let running = self.running.get_or_insert_with(|| config.clone());
            crate::setting_commands::apply(running, data);
        } else {
            crate::setting_commands::apply(self.older_config_mut(), data);
        }
        if let [crate::setting_commands::SET_EXG_REGS_COMMAND, chip @ (0 | 1), _, _, registers @ ..] =
            data
        {
            if registers.len() >= 10 {
                self.exg_chips[*chip as usize] = exg_chip(registers);
            }
        }
    }

    /// The pressure sensor's coefficients command on a Shimmer3 before version code 9, which has
    /// no GET_PRESSURE_CALIBRATION_COEFFICIENTS (ShimmerBluetooth.readPressureCalibrationCoefficients):
    /// the BMP280's for a board that carries one (isSupportedBmp280), the BMP180's otherwise. The
    /// command, its response and the response's length; None where the firmware has the newer
    /// command, or is not a Shimmer3's.
    pub fn legacy_pressure_coefficients_command(&self) -> Option<(u8, u8, usize)> {
        if self.hardware_version != SHIMMER_3 || self.firmware_version_code >= 9 {
            return None;
        }
        Some(if self.pressure_sensor() == Some(PRESSURE_SENSOR_BMP280) {
            (0xA0, 0x9F, 24)
        } else {
            (0x59, 0x58, 22)
        })
    }

    /// BMP180_CALIBRATION_COEFFICIENTS_RESPONSE or BMP280_CALIBRATION_COEFFICIENTS_RESPONSE: the
    /// coefficients alone, for the sensor `legacy_pressure_coefficients_command` asked, applied as
    /// a PRESSURE_CALIBRATION_COEFFICIENTS_RESPONSE naming it would be.
    pub fn apply_legacy_pressure_coefficients(&mut self, response: u8, coefficients: &[u8]) {
        let sensor = if response == 0x9F {
            PRESSURE_SENSOR_BMP280
        } else {
            PRESSURE_SENSOR_BMP180
        };
        let payload: Vec<u8> = std::iter::once(sensor)
            .chain(coefficients.iter().copied())
            .collect();
        let _ = self.apply_pressure_coefficients(&payload);
    }

    /// INQUIRY_RESPONSE payload: the sampling rate and ranges, then the channel list, which sets
    /// the packet layout (ShimmerObject.interpretInqResponse and interpretDataPacketFormat).
    pub fn apply_inquiry(&mut self, inquiry: &[u8]) {
        let clock = if self.uses_tcxo() {
            self.tcxo_hz()
        } else {
            CLOCK_HZ
        };
        self.sampling_rate = clock / (inquiry[0] as u32 + ((inquiry[1] as u32) << 8)) as f64;
        let settings = u64::from_le_bytes({
            let mut b = [0u8; 8];
            let n = if self.hardware_version == SHIMMER_3R {
                7
            } else {
                4
            };
            b[..n].copy_from_slice(&inquiry[2..2 + n]);
            b
        });
        self.gyro_range = ((settings >> 16) & 0x03) as u8;
        if self.hardware_version == SHIMMER_3R {
            self.gyro_range += (((settings >> 34) & 0x01) as u8) << 2;
            // The mag range field holds the second mag's (setAltMagRange).
            self.set_alt_mag_range(((settings >> 21) & 0x07) as u8);
        }
        self.wr_accel_range = ((settings >> 2) & 0x03) as u8;
        self.gsr_range = ((settings >> 25) & 0x07) as u8;
        self.pressure_resolution = ((settings >> 28) & 0x03) as u8;
        self.apply_legacy_calibration();
        let count = inquiry[self.inquiry_channel_count_index()] as usize;
        let start = self.inquiry_settings_length();
        self.apply_channel_ids(&inquiry[start..start + count]);
        if !self.has(Feature::ConfigurationMemory) {
            // A Shimmer3's inquiry: the divider, the four config setup bytes, the channel count
            // and the buffer size (`older_config`).
            let sensors = sensors_from_channels(&self.channel_ids);
            let config = self.older_config_mut();
            config[0..2].copy_from_slice(&inquiry[0..2]);
            config[2] = inquiry[7];
            config[3..6].copy_from_slice(&sensors.to_le_bytes()[..3]);
            config[6..10].copy_from_slice(&inquiry[2..6]);
        }
        self.update_channels();
    }

    /// The packet layout from a channel list (ShimmerObject.interpretDataPacketFormat).
    fn apply_channel_ids(&mut self, ids: &[u8]) {
        self.channel_ids = ids.to_vec();
        let layout = ids
            .iter()
            .filter_map(|&id| channel_kind(self.imu, id).map(|kind| (id, kind)))
            .collect();
        self.set_layout(layout);
    }

    /// Each channel's offset, after the timestamp (`timestamp_bytes`), and the packet size.
    fn set_layout(&mut self, channels: Vec<(u8, Kind)>) {
        self.layout.clear();
        let mut offset = self.timestamp_bytes();
        for (id, kind) in channels {
            self.layout.push((id, kind, offset));
            offset += kind.size();
        }
        self.packet_size = offset;
    }

    // --- SD data files -------------------------------------------------------------------------

    /// An SD header's byte 225 (SDH_BUTTON_LOG_MODE, DEV-971): configuration byte 232 as the
    /// firmware acted on it for this file, its button mode, log triggers and TTL input, raw.
    /// Firmware before the field leaves 0xFF, which `event_channel::ButtonLogMode::decode` reads as
    /// "as before" by the byte's own rule. None until a header is read. From the firmware source
    /// only: no file that carries the field has been read yet.
    pub fn sd_button_log_mode(&self) -> Option<u8> {
        self.sd_button_log_mode
    }

    /// A Shimmer3R SD header's byte 226 (SDH_AUDIO_MODE, DEV-99): configuration byte 233 as the
    /// firmware acted on it for this file, what the microphone recorded into `audio/` beside it,
    /// raw. Firmware before the field leaves 0xFF, which `audio::mode` reads as off by the byte's
    /// own rule. None until a header is read, and for a Shimmer3, which has no microphone. From the
    /// firmware source only: no file that carries the field has been read yet.
    pub fn sd_audio_mode(&self) -> Option<u8> {
        self.sd_audio_mode
    }

    /// The header size of an SD data file from this hardware: SD_HEAD_SIZE.
    pub fn sd_header_size(hardware_version: u8) -> usize {
        if hardware_version == SHIMMER_3R {
            384
        } else {
            256
        }
    }

    /// Configures the device from an SD data file's header, as ShimmerSDLog.processSDLogHeader
    /// does, so far as decoding depends on it: identity, the firmware gate, the sampling rate,
    /// the clocks, ranges and calibration, and the record layout. Err if the file is not one this
    /// core reads, including one logged with SD sync, which is not supported.
    pub fn apply_sd_header(&mut self, h: &[u8]) -> Result<(), String> {
        let hardware = (h[30] as u16) << 8 | h[31] as u16;
        if hardware > u8::MAX as u16 {
            return Err(format!("the SD header gives hardware version {}", hardware));
        }
        self.apply_hardware_version(hardware as u8);
        if !self.is_supported_hardware() {
            return Err(format!(
                "SD data file from hardware version {}, not a Shimmer3 or Shimmer3R",
                hardware
            ));
        }
        // Identifier and major version big-endian here, little-endian in FW_VERSION_RESPONSE.
        self.apply_firmware_version(&[h[35], h[34], h[37], h[36], h[38], h[39]]);
        if let Some(why) = self.unsupported_firmware() {
            return Err(why);
        }
        // SDH_TIME_SYNC (SDH_TRIAL_CONFIG0 bit 2): the nodes synchronised while logging, and
        // every 512-byte block of records starts with the node's offset.
        if (h[16] >> 2) & 0x01 != 0 {
            return Err(SD_SYNC_NOT_SUPPORTED.to_string());
        }
        // The board from LogAndStream v0.6.13; before it, none is recorded, and the Java's
        // stand-in (HW_ID_SR_CODES.LOG_FILE) names no board, so the sensors are the earlier IMU's.
        if self.has(Feature::ExpansionBoardInSdHeader) {
            self.apply_expansion_board(&h[214..217]);
        } else {
            self.apply_expansion_board(&[0; 3]);
        }
        self.source = Source::SdDataFile;
        self.stream = StreamState {
            start_ms: -1.0,
            ..Default::default()
        };

        // Worked out before the TCXO flag is read, so from the 32768 Hz clock whatever it says.
        let divider = h[0] as u32 | (h[1] as u32) << 8;
        self.sampling_rate = CLOCK_HZ / divider as f64;
        let initial = [h[251], h[255], h[254], h[253], h[252]]; // most significant first
        self.sd = SdClock {
            initial_ticks: initial.iter().fold(0u64, |v, &b| v << 8 | b as u64),
            rtc_difference_ticks: u64::from_be_bytes(h[44..52].try_into().unwrap()),
            first_ticks: None,
            tcxo: (h[17] >> 4) & 0x01 != 0,
        };

        // The ranges, the derived sensors and the ExG chips' registers; then each sensor's
        // calibration at its range. The header's blocks run wide-range accel (76), gyro (97), mag
        // (118), low-noise accel (139): not InfoMem's order.
        self.wr_accel_range = (h[8] >> 2) & 0x03;
        self.gyro_range = h[10] & 0x03;
        if self.imu == Imu::Shimmer3R {
            // The LSM6DSV's (DEV-1163), so its calibration block lands in this range's slot; and
            // the second mag's, in the mag range field.
            self.accel_range = (h[11] >> 6) & 0x03;
            self.gyro_range |= ((h[12] >> 2) & 0x01) << 2;
            self.set_alt_mag_range((h[10] >> 5) & 0x07);
        }
        self.gsr_range = (h[11] >> 1) & 0x07;
        self.pressure_resolution = (h[11] >> 4) & 0x03;
        // Derived bytes 3-7 from LogAndStream v0.7.1 on (isSupportedEightByteDerivedSensors).
        self.derived_sensors = h[40] as u64 | (h[41] as u64) << 8 | (h[42] as u64) << 16;
        if self.firmware_at_least(Feature::EightByteDerivedSensors.first_release()) {
            for (i, &b) in h[217..222].iter().enumerate() {
                self.derived_sensors |= (b as u64) << (24 + 8 * i);
            }
        }
        // The gyro's on-the-fly offset calibration starts afresh for each file.
        self.gyro_on_the_fly = GyroOnTheFly::default();
        if self.gyro_on_the_fly_enabled() {
            self.gyro_on_the_fly.set_window(self.sampling_rate);
        }
        self.exg_chips = [exg_chip(&h[56..66]), exg_chip(&h[66..76])];
        for (group, at) in [(ACCEL_WR, 76), (GYRO, 97), (MAG, 118), (ACCEL_LN, 139)] {
            let (sensor_id, range) = self.inertial_calibration(group);
            if let Some(c) = self.calibration_mut(sensor_id, range) {
                c.parse(&h[at..at + 21], SD_HEADER);
            }
        }
        // A Shimmer3R's high-g accel (256) and second mag (285), whether its board carries them
        // or not: ShimmerSDLog parses them into the sensor classes the decode uses either way.
        if self.imu == Imu::Shimmer3R {
            let alt_mag_range = self.alt_mag_range;
            for (sensor_id, range, at) in [
                (SENSOR_ADXL371_ACCEL_HIGHG, 0, 256),
                (SENSOR_LIS3MDL_MAG_ALT, alt_mag_range, 285),
            ] {
                if let Some(c) = self.decoding_calibration_mut(sensor_id, range) {
                    c.parse(&h[at..at + 21], SD_HEADER);
                }
            }
        }
        // SdHeaderPressureSensorId: trusted from LogAndStream v1.01.018 on a Shimmer3R and
        // v1.01.006 on a Shimmer3; 0xFF, the header's fill, means not recorded.
        let records_sensor = if self.imu == Imu::Shimmer3R {
            self.firmware_at_least((1, 1, 18))
        } else {
            self.firmware_at_least((1, 1, 6))
        };
        self.pressure_sensor_sd_header = (records_sensor && h[224] != 0xFF).then_some(h[224]);
        self.sd_button_log_mode = Some(h[225]);
        self.sd_audio_mode = (self.hardware_version == SHIMMER_3R).then_some(h[226]);
        // The coefficients block (160) is read as 24 bytes, its last two from 222 where the Java's
        // isSupportedBmp280 holds: on a Shimmer3 for a BMP280, on a Shimmer3R for a board of the
        // newer-IMU generation by SR number. A block never written, all 0xFF, is skipped only if
        // those two are 0xFF too; else it parses as coefficients, as in the Java.
        let mut coefficients = [0u8; 24];
        coefficients[..22].copy_from_slice(&h[160..182]);
        let tail = if self.imu == Imu::Shimmer3R {
            self.is_new_imu_per_sr_number()
        } else {
            self.pressure_sensor() == Some(PRESSURE_SENSOR_BMP280)
        };
        if tail {
            coefficients[22..].copy_from_slice(&h[222..224]);
        }
        match self.pressure_sensor() {
            Some(PRESSURE_SENSOR_BMP390) => self.bmp390 = Bmp390::parse(&coefficients),
            Some(PRESSURE_SENSOR_BMP280) => {
                if let Some(b) = Bmp280::parse(&coefficients) {
                    self.bmp280 = b;
                }
            }
            Some(PRESSURE_SENSOR_BMP180) => {
                if let Some(b) = Bmp180::parse(&coefficients) {
                    self.bmp180 = b;
                }
            }
            _ => {}
        }

        if self.imu == Imu::Shimmer3R {
            // A Shimmer3R's header lists the channels, as the inquiry does.
            let count = h[314] as usize;
            if 315 + count > h.len() {
                return Err(format!(
                    "the SD header lists {} channels, more than it has room for",
                    count
                ));
            }
            self.apply_channel_ids(&h[315..315 + count]);
        } else {
            // LogAndStream logs no MPL channels: their bits are cleared (parseEnabledDerivedSensorsForMaps).
            let enabled = h[3] as u32 | (h[4] as u32) << 8 | ((h[5] & !0x02) as u32) << 16;
            self.channel_ids.clear();
            self.set_layout(sd_layout_shimmer3(enabled, self.imu == Imu::Shimmer3NewImu));
        }
        self.update_channels();
        Ok(())
    }

    /// The columns of every sample, in the Java driver's order (see `Channel`); empty until the
    /// inquiry reply.
    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }

    /// Where a channel is in `Sample::values`.
    pub fn channel_index(&self, name: &str, format: Format) -> Option<usize> {
        self.channels
            .iter()
            .position(|c| c.name == name && c.format == format)
    }

    /// The calibration an inertial sensor is decoded with: its sensor ID and range.
    fn inertial_calibration(&self, group: usize) -> (u16, u8) {
        let r3 = self.imu == Imu::Shimmer3R;
        match group {
            ACCEL_LN if r3 => (SENSOR_LSM6DSV_ACCEL_LN, self.accel_range_in_use()),
            ACCEL_LN => (SENSOR_ANALOG_ACCEL, self.accel_range_in_use()),
            ACCEL_WR if r3 => (SENSOR_LIS2DW12_ACCEL_WR, self.wr_accel_range),
            ACCEL_WR => (SENSOR_LSM303_ACCEL, self.wr_accel_range),
            HIGH_G_ACCEL => (SENSOR_ADXL371_ACCEL_HIGHG, 0), // one range, +/-200 g
            ALT_MAG => (SENSOR_LIS3MDL_MAG_ALT, self.alt_mag_range),
            GYRO if r3 => (SENSOR_LSM6DSV_GYRO, self.gyro_range),
            GYRO => (SENSOR_MPU9X50_GYRO, self.gyro_range),
            _ if r3 => (SENSOR_LIS2MDL_MAG, self.mag_range_in_use()),
            _ => (SENSOR_LSM303_MAG, self.mag_range_in_use()),
        }
    }

    /// The channels a packet decodes to, once the packet layout is known: buildMsg's, in its
    /// order. The ranges, and so the calibrations, are settled by then.
    fn update_channels(&mut self) {
        fn both(
            c: &mut Vec<Channel>,
            name: &'static str,
            units: &'static str,
            raw_units: &'static str,
        ) {
            c.push(Channel {
                name,
                format: Format::Calibrated,
                units,
            });
            c.push(Channel {
                name,
                format: Format::Raw,
                units: raw_units,
            });
        }
        let mut c = Vec::new();
        both(&mut c, "Clock 3_LSB", "Ticks", "Ticks");
        both(&mut c, "Timestamp", "ms", "Ticks");
        if self.source == Source::SdDataFile {
            // ShimmerObject.parseTimestampShimmer3 for SD.
            if self.sd.rtc_difference_ticks != 0 {
                both(&mut c, "RealTime", "ms", "Ticks");
            }
        }
        let d = self.decoding();
        for (group, (_, names, units)) in INERTIAL.iter().enumerate() {
            if d.inertial[group] {
                for name in names {
                    both(&mut c, name, units, "no_units");
                }
            } else if d.raw_only[group] {
                let (_, names) = SHIMMER3_ALT.iter().find(|&&(g, _)| g == group).unwrap();
                for name in names {
                    both(&mut c, name, "no_units", "no_units");
                }
            }
        }
        if d.battery {
            both(&mut c, "Battery", "mV", "no_units");
        }
        for &(_, name, unit) in &d.adcs {
            let units = match unit {
                AdcUnit::Millivolts => "mV",
                AdcUnit::SkinTemperature => "Degrees Celsius",
            };
            both(&mut c, name, units, "no_units");
        }
        for chip in &d.exg {
            both(&mut c, chip.status.1, "no_units", "no_units");
            for &(_, name, _) in &chip.channels {
                both(&mut c, name, "mV", "no_units");
            }
        }
        if let Some((_, pressure, temperature)) = d.pressure {
            both(&mut c, pressure, "kPa", "no_units");
            both(&mut c, temperature, "Degrees Celsius", "no_units");
        }
        if d.bridge_amp {
            both(&mut c, "Bridge_Amp_High", "mV", "no_units");
            both(&mut c, "Bridge_Amp_Low", "mV", "no_units");
        }
        if d.gsr {
            both(&mut c, "GSR_Range", "no_units", "no_units");
            both(&mut c, "GSR_Skin_Resistance", "kOhms", "no_units");
            // The raw conductance is in microsiemens too, as the Java labels it: buildMsg adds it
            // with ObjectCluster.addUncalDataToMap, which takes channelGsrMicroSiemens's units.
            both(&mut c, "GSR_Skin_Conductance", "uS", "uS");
        }
        // The firmware's, after GSR, as the Java has no section for it: nominal dB(A), NaN for no
        // level.
        if d.sound_level {
            both(&mut c, "Sound_Level", SOUND_LEVEL_UNITS, "no_units");
        }
        // Calibrated only, as the Java adds them.
        let calibrated = |c: &mut Vec<Channel>, name, units| {
            c.push(Channel {
                name,
                format: Format::Calibrated,
                units,
            })
        };
        if d.heart_rate {
            calibrated(&mut c, "ECGtoHR_FW", "BPM");
        }
        if let Some((name, _, _)) = d.ecg_ll_la {
            calibrated(&mut c, name, "mV");
        }
        self.decoding = d;
        if self.source == Source::SdDataFile {
            self.channels = c;
            return;
        }
        // The channels the Java adds to every Bluetooth packet.
        for (name, units) in [
            ("Batt_Percentage", "%"),
            ("Packet_Reception_Rate_Current", "%"),
            ("Packet_Reception_Rate_Trial", "%"),
            ("System_Timestamp", "ms"),
            ("Event_Marker", "no_units"),
            ("System_Timestamp_Plot", "ms"),
            ("System_Timestamp_Plot_Zeroed", "ms"),
        ] {
            c.push(Channel {
                name,
                format: Format::Calibrated,
                units,
            });
        }
        // The sample's time on the device's clock (`set_sensor_clock_time`), named as the SD
        // path's (SensorShimmerClock.REAL_TIME_CLOCK).
        self.real_time_channel = self.sensor_clock_time;
        if self.real_time_channel {
            c.push(Channel {
                name: "RealTime",
                format: Format::Calibrated,
                units: "ms",
            });
        }
        self.channels = c;
    }

    // --- Streaming -----------------------------------------------------------------------------

    /// What ShimmerBluetooth.startStreaming resets: packet counters and the timestamp; and what
    /// initializeAlgorithms sets: the gyro on-the-fly window.
    pub fn prepare_for_streaming(&mut self) {
        self.stream = StreamState {
            start_ms: -1.0,
            ..Default::default()
        };
        self.timeline.start_stream();
        if self.gyro_on_the_fly_enabled() {
            self.gyro_on_the_fly.set_window(self.sampling_rate);
        }
    }

    pub fn streaming_started(&mut self) {
        self.streaming = true;
    }

    pub fn streaming_stopped(&mut self) {
        self.streaming = false;
    }

    /// GET_VBATT's reply, as the Java driver's new ShimmerBattStatusDetails reads it: the
    /// battery's ADC counts to volts (SensorADC.calibrateU12AdcValueToMillivolts with a 3.0 V
    /// reference, then the driver's divider of 1.988), then the charge fit. Above 4.5 V the reading
    /// is not a battery's, and the percentage is unknown (-1). A packet that carries the battery
    /// voltage updates the percentage again, so the latest of the two wins, as in the Java.
    pub fn apply_battery_status(&mut self, adc: u16) {
        let volts = battery_volts(adc);
        self.battery_percentage = if volts <= BATTERY_ERROR_VOLTS {
            battery_percentage(volts)
        } else {
            -1.0
        };
    }

    /// The battery's charge in percent, as the Batt_Percentage channel reports it; -1 if unknown.
    pub fn battery_percentage(&self) -> f64 {
        self.battery_percentage
    }

    fn raw(&self, packet: &[u8], id: u8) -> Option<f64> {
        let &(_, kind, offset) = self.layout.iter().find(|(i, _, _)| *i == id)?;
        Some(kind.parse(&packet[offset..offset + kind.size()]) as f64)
    }

    fn raw3(&self, packet: &[u8], ids: [u8; 3]) -> Option<[f64; 3]> {
        Some([
            self.raw(packet, ids[0])?,
            self.raw(packet, ids[1])?,
            self.raw(packet, ids[2])?,
        ])
    }

    /// ShimmerObject.buildMsg (Bluetooth), then SystemTimestampPlot: one value per channel.
    pub fn decode(&mut self, packet: &[u8], pc_time_ms: u64) -> Sample {
        let timestamp_ticks = self.timestamp_ticks(packet);
        let mut v = Vec::with_capacity(self.channels.len());

        let ticks = timestamp_ticks as f64;
        v.extend([ticks, ticks]); // Clock 3_LSB
        let unwrapped = self.unwrap(ticks);
        let ms = unwrapped / RTC_HZ * 1000.0;
        self.stream.received_overall += 1;
        if !self.stream.rejected {
            self.trial_packet_loss(ms);
        }
        v.extend([ms, ticks]); // Timestamp

        let gyro_values = self.decode_sensors(packet, &mut v);

        let s = &mut self.stream;
        v.push(self.battery_percentage);
        v.push(0.0); // Packet_Reception_Rate_Current: set only by a manager's timer
        v.push(s.reception_trial);
        v.push(pc_time_ms as f64); // System_Timestamp
        v.push(-1.0); // Event_Marker
        let offset = *s.first_offset.get_or_insert(pc_time_ms as f64 - ms);
        let plot = ms + offset;
        let first_plot = *s.first_plot.get_or_insert(plot);
        v.extend([plot, plot - first_plot]); // System_Timestamp_Plot, and zeroed
        if self.real_time_channel {
            let modulo = self.timestamp_modulo();
            let exact = self.imu == Imu::Shimmer3R && modulo == TICKS_MAX_3_BYTE;
            v.push(self.timeline.stamp(ticks, unwrapped, pc_time_ms as f64, modulo, exact));
        }
        debug_assert_eq!(v.len(), self.channels.len());

        self.run_algorithms(gyro_values);
        Sample {
            timestamp_ticks,
            pc_time_ms,
            packet: packet.to_vec(),
            values: v,
        }
    }

    /// ShimmerObject.buildMsg (SD) on one record of an SD data file: the timestamp, then the
    /// record's channels, in the record's layout. None for a record the firmware never stamped,
    /// which the Java drops (ShimmerSDLog.readPacketMsg).
    pub fn decode_sd_record(&mut self, record: &[u8]) -> Option<Sample> {
        let timestamp_ticks = self.timestamp_ticks(record);
        let ticks = timestamp_ticks as f64;
        let mut v = Vec::with_capacity(self.channels.len());
        v.extend([ticks, ticks]); // Clock 3_LSB

        let (initial, modulo) = (self.sd.initial_ticks, self.timestamp_modulo());
        let first = *self
            .sd
            .first_ticks
            .get_or_insert_with(|| sd_file_anchor(initial, ticks, modulo));
        let unwrapped = self.unwrap(ticks);
        if self.stream.rejected {
            return None;
        }
        // As parseTimestampShimmer3, expression for expression.
        let mut timestamp = unwrapped + self.sd.initial_ticks as f64;
        timestamp -= first;
        v.extend([timestamp / RTC_HZ * 1000.0, timestamp]);
        if self.sd.rtc_difference_ticks != 0 {
            let rtc = timestamp + self.sd.rtc_difference_ticks as f64;
            let clock = if self.sd.tcxo {
                self.tcxo_hz()
            } else {
                CLOCK_HZ
            };
            v.extend([rtc / clock * 1000.0, rtc]);
        }

        let gyro_values = self.decode_sensors(record, &mut v);
        debug_assert_eq!(v.len(), self.channels.len());
        self.run_algorithms(gyro_values);
        Some(Sample {
            timestamp_ticks,
            pc_time_ms: 0,
            packet: record.to_vec(),
            values: v,
        })
    }

    /// What a packet decodes to, from its layout and the configuration: buildMsg's sensor
    /// sections, in its order.
    fn decoding(&self) -> Decoding {
        let has = |id: u8| self.layout.iter().any(|(i, _, _)| *i == id);
        let r3 = self.hardware_version == SHIMMER_3R;
        let pick = |shimmer3: &'static str, shimmer3r: &'static str| {
            if r3 {
                shimmer3r
            } else {
                shimmer3
            }
        };
        let mut d = Decoding::default();
        for (group, (ids, _, _)) in INERTIAL.iter().enumerate() {
            if !r3 && SHIMMER3_ALT.iter().any(|&(g, _)| g == group) {
                d.raw_only[group] = ids.iter().all(|&id| has(id));
                continue;
            }
            let (sensor_id, range) = self.inertial_calibration(group);
            d.inertial[group] = ids.iter().all(|&id| has(id))
                && self.decoding_calibration(sensor_id, range).is_some();
        }
        d.battery = has(BATTERY);

        // The ADCs, renamed for the derived sensor on them.
        let derived = self.derived_sensors;
        let renames = self.supports_derived_sensors();
        for &(id, shimmer3, shimmer3r) in &ADCS {
            if !has(id) {
                continue;
            }
            let mut name = pick(shimmer3, shimmer3r);
            if renames {
                let is = |bit: u64| derived & bit != 0;
                name = match id {
                    0x10 if is(DERIVED_PPG2_1_14) => pick("PPG2_A1", "PPG2_A3"),
                    0x10 if is(DERIVED_RES_AMP) => "Resistance_Amp",
                    0x10 if is(DERIVED_SKIN_TEMP) => "Skin_Temperature",
                    0x11 if is(DERIVED_PPG_12_13) => pick("PPG_A12", "PPG_A0"),
                    0x11 if is(DERIVED_PPG1_12_13) => pick("PPG1_A12", "PPG1_A0"),
                    0x12 if is(DERIVED_PPG_12_13) => pick("PPG_A13", "PPG_A1"),
                    0x12 if is(DERIVED_PPG1_12_13) => pick("PPG1_A13", "PPG1_A1"),
                    0x13 if is(DERIVED_PPG2_1_14) => pick("PPG2_A14", "PPG2_A2"),
                    _ => name,
                };
            }
            // A1's calibration follows the skin temperature bit, whatever its name.
            let unit = if id == 0x10 && derived & DERIVED_SKIN_TEMP != 0 {
                AdcUnit::SkinTemperature
            } else {
                AdcUnit::Millivolts
            };
            d.adcs.push((id, name, unit));
        }

        // ExG: chip 1 then chip 2, 24-bit then 16-bit, named for the mode.
        let enabled = EXG_IDS.map(|ids| has(ids[1]) && has(ids[2]));
        let mode = exg_mode(&self.exg_chips, enabled);
        for (section, ids) in EXG_IDS.iter().enumerate() {
            if !enabled[section] || !has(ids[0]) {
                continue;
            }
            let (chip, sixteen_bit) = (section % 2, section >= 2);
            let gains = [0, 1]
                .map(|ch| exg_millivolts_per_count(self.exg_chips[chip].gain(ch), sixteen_bit));
            let status = if chip == 0 {
                "ECG_EMG_Status1"
            } else {
                "ECG_EMG_Status2"
            };
            d.exg.push(ExgDecode {
                status: (ids[0], status),
                channels: exg_channel_names(chip, mode, sixteen_bit)
                    .into_iter()
                    .map(|(ch, name)| (ids[1 + ch], name, gains[ch]))
                    .collect(),
            });
        }
        if matches!(mode, ExgMode::Ecg | ExgMode::Respiration) {
            let chip1 = |section: usize, name| {
                let ids = EXG_IDS[section];
                let sixteen_bit = section >= 2;
                let f =
                    |ch: usize| exg_millivolts_per_count(self.exg_chips[0].gain(ch), sixteen_bit);
                (name, (ids[1], f(0)), (ids[2], f(1)))
            };
            d.ecg_ll_la = if enabled[2] {
                Some(chip1(2, "ECG_LL-LA_16BIT"))
            } else if enabled[0] {
                Some(chip1(0, "ECG_LL-LA_24BIT"))
            } else {
                None
            };
        }

        if has(PRESSURE) && has(TEMPERATURE) {
            let sensor = self.pressure_sensor();
            // The SD header names a sensor the parser cannot calibrate, or none fitted: the Java
            // keeps the channels under the platform's default name, a Shimmer3R's BMP390 and a
            // Shimmer3's BMP180, raw, with NaN calibrated (isPressureSensorCalibratable).
            let named = sensor.unwrap_or(if r3 {
                PRESSURE_SENSOR_BMP390
            } else {
                PRESSURE_SENSOR_BMP180
            });
            let (pressure, temperature) = match named {
                PRESSURE_SENSOR_BMP180 => ("Pressure_BMP180", "Temperature_BMP180"),
                PRESSURE_SENSOR_BMP280 => ("Pressure_BMP280", "Temperature_BMP280"),
                PRESSURE_SENSOR_BMP390 => ("Pressure_BMP390", "Temperature_BMP390"),
                _ => ("Pressure_BMP581", "Temperature_BMP581"),
            };
            d.pressure = Some((sensor, pressure, temperature));
        }
        d.bridge_amp = BRIDGE_AMP.iter().all(|&id| has(id));
        d.gsr = has(GSR);
        d.sound_level = has(SOUND_LEVEL_CHANNEL);
        d.heart_rate = has(HEART_RATE);
        d
    }

    /// buildMsg's sensor sections, after the clocks, for each channel in `decoding`: calibrated,
    /// then raw. Returns the gyro's values, for its on-the-fly calibration.
    fn decode_sensors(&mut self, packet: &[u8], v: &mut Vec<f64>) -> Option<([f64; 3], [f64; 3])> {
        let d = std::mem::take(&mut self.decoding);
        let raw = |id: u8| self.raw(packet, id).unwrap_or(f64::NAN);
        let mut gyro_values = None;
        for (group, (ids, _, _)) in INERTIAL.iter().enumerate() {
            if d.raw_only[group] {
                let u = self.raw3(packet, *ids).unwrap_or([f64::NAN; 3]);
                for axis in u {
                    v.extend([f64::NAN, axis]);
                }
                continue;
            }
            if !d.inertial[group] {
                continue;
            }
            let (sensor_id, range) = self.inertial_calibration(group);
            let u = self.raw3(packet, *ids).unwrap_or([f64::NAN; 3]);
            let cal = self
                .decoding_calibration(sensor_id, range)
                .map_or([f64::NAN; 3], |c| c.apply(u));
            for axis in 0..3 {
                v.extend([cal[axis], u[axis]]);
            }
            if group == GYRO {
                gyro_values = Some((cal, u));
            }
        }
        let mut battery_volts = None;
        if d.battery {
            let battery = raw(BATTERY);
            // SensorADC.calibrateU12AdcValueToMillivolts: 3 V reference, then the x2 divider.
            let mv = adc_millivolts(battery) * 2.0;
            v.extend([mv, battery]);
            battery_volts = Some(mv / 1000.0);
        }
        for &(id, _, unit) in &d.adcs {
            let u = raw(id);
            let cal = match unit {
                AdcUnit::Millivolts => adc_millivolts(u),
                AdcUnit::SkinTemperature => skin_temperature(u),
            };
            v.extend([cal, u]);
        }
        for chip in &d.exg {
            let status = raw(chip.status.0);
            v.extend([status, status]);
            for &(id, _, millivolts_per_count) in &chip.channels {
                let u = raw(id);
                v.extend([u * millivolts_per_count, u]);
            }
        }
        if let Some((sensor, _, _)) = d.pressure {
            let (up, ut) = (raw(PRESSURE), raw(TEMPERATURE));
            // Coefficients the firmware would not serve: raw only (a BMP581 needs none).
            let unserved = self.pressure_coefficients_unserved
                && matches!(
                    sensor,
                    Some(PRESSURE_SENSOR_BMP180 | PRESSURE_SENSOR_BMP280 | PRESSURE_SENSOR_BMP390)
                );
            let (pa, celsius) = match sensor {
                _ if unserved => (f64::NAN, f64::NAN),
                Some(PRESSURE_SENSOR_BMP180) => {
                    self.bmp180.compensate(up, ut, self.pressure_resolution)
                }
                Some(PRESSURE_SENSOR_BMP280) => self.bmp280.compensate(up, ut),
                Some(PRESSURE_SENSOR_BMP390) => self
                    .bmp390
                    .map_or((f64::NAN, f64::NAN), |b| b.compensate(up, ut)),
                Some(_) => bmp581(up, ut),
                None => (f64::NAN, f64::NAN),
            };
            v.extend([pa / 1000.0, up, celsius, ut]);
        }
        if d.bridge_amp {
            let [high, low] = BRIDGE_AMP.map(raw);
            let (high_mv, low_mv) = bridge_amp_millivolts(high, low);
            v.extend([high_mv, high, low_mv, low]);
        }
        if d.gsr {
            let g = gsr(raw(GSR), self.gsr_range);
            let range = g.range as f64;
            v.extend([
                range,
                range,
                g.kohms,
                g.code,
                g.microsiemens,
                g.code_decoded,
            ]);
        }
        if d.sound_level {
            let u = raw(SOUND_LEVEL_CHANNEL);
            v.extend([sound_level_db_a(u), u]);
        }
        if d.heart_rate {
            // SensorECGToHRFw.INVALID_HR_SUBSTITUTE for the firmware's "none" (255).
            let bpm = raw(HEART_RATE);
            v.push(if bpm == 255.0 { -1.0 } else { bpm });
        }
        if let Some((_, (id1, f1), (id2, f2))) = d.ecg_ll_la {
            v.push(raw(id1) * f1 - raw(id2) * f2);
        }
        if let Some(volts) = battery_volts {
            self.battery_percentage = battery_percentage(volts);
        }
        self.decoding = d;
        gyro_values
    }

    /// ShimmerDevice.processData, which buildMsg ends with: the enabled algorithms. The gyro's
    /// on-the-fly offset calibration takes effect from the next sample.
    fn run_algorithms(&mut self, gyro_values: Option<([f64; 3], [f64; 3])>) {
        if let (true, Some((cal, uncal))) = (self.gyro_on_the_fly_enabled(), gyro_values) {
            let (sensor_id, range) = self.inertial_calibration(GYRO);
            let mut otf = std::mem::take(&mut self.gyro_on_the_fly);
            if let Some(calibration) = self.calibration_mut(sensor_id, range) {
                otf.update(calibration, cal, uncal);
            }
            self.gyro_on_the_fly = otf;
        }
    }

    /// A packet's or record's timestamp, little-endian: 3 bytes, or 2 (`timestamp_bytes`).
    fn timestamp_ticks(&self, packet: &[u8]) -> u32 {
        packet[..self.timestamp_bytes()]
            .iter()
            .rev()
            .fold(0, |t, &b| t << 8 | b as u32)
    }

    fn unwrap(&mut self, ticks: f64) -> f64 {
        let modulo = self.timestamp_modulo();
        let window = reorder_window_ticks(self.sampling_rate, modulo);
        let s = &mut self.stream;
        let (unwrapped, cycle, rejected) = unwrap(
            ticks,
            s.last_unwrapped,
            s.cycle,
            modulo,
            window,
            s.has_previous,
        );
        s.last_unwrapped = unwrapped;
        s.cycle = cycle;
        s.rejected = rejected;
        s.has_previous = true;
        unwrapped
    }

    /// ShimmerObject.calculateTrialPacketLoss.
    fn trial_packet_loss(&mut self, ms: f64) {
        let s = &mut self.stream;
        if !s.start_ms_saved {
            s.start_ms_saved = true;
            s.start_ms = ms;
        }
        if s.start_ms > 0.0 {
            let expected = ((ms - s.start_ms) / ((1.0 / self.sampling_rate) * 1000.0)) as i64;
            let rate = if expected == 0 {
                f64::INFINITY
            } else {
                (s.received_overall as f64 / expected as f64) * 100.0
            };
            // UtilShimmer.nudgeDouble: Math.max and Math.min, which, as clamp, pass NaN through.
            s.reception_trial = rate.clamp(0.0, 100.0);
        }
    }
}

#[cfg(test)]
mod timeline_tests {
    //! The arithmetic of docs/SHIMMER3_TIMEKEEPING.md §7.1 (log-and-stream-common), on its own.

    use super::*;

    const M24: f64 = TICKS_MAX_3_BYTE;
    const PER_MS: f64 = RTC_HZ / 1000.0;

    fn anchored(rwc_ticks: u64, sent_ms: f64, reply_ms: f64) -> Timeline {
        Timeline {
            anchor: Some(TimelineAnchor {
                rwc_ticks,
                host_mid_ms: (sent_ms + reply_ms) / 2.0,
                half_round_trip_ms: (reply_ms - sent_ms) / 2.0,
            }),
            ..Timeline::default()
        }
    }

    #[test]
    fn a_shimmer3r_is_placed_to_the_tick() {
        // The clock read 100 ms before the first packet arrives: the packet's three bytes are the
        // low 24 bits of the clock then, which is the read plus 100 ms of ticks.
        let high = (5.0e13 / M24).floor() * M24;
        let raw = 1_000_000.0;
        let packet_ticks = high + raw;
        let rwc = (packet_ticks - 100.0 * PER_MS) as u64;
        let mut t = anchored(rwc, 1000.0, 1040.0);
        // 3 ms of buffering on the host's side makes no difference to an exact anchor.
        let first = t.stamp(raw, raw, 1123.0, M24, true);
        assert_eq!(first, packet_ticks / PER_MS);
        let state = t.state.unwrap();
        assert_eq!(state.source, TimelineSource::Exact);
        assert_eq!(state.uncertainty_ms, 0.0);
        assert!(state.wrap_margin_ms > 255_000.0, "{:?}", state);
        // The next sample, 640 ticks on: the device's own spacing.
        let next = t.stamp(raw + 640.0, raw + 640.0, 1150.0, M24, true);
        assert_eq!(next, (packet_ticks + 640.0) / PER_MS);
    }

    #[test]
    fn a_shimmer3r_packet_just_past_a_wrap_takes_the_next_wrap() {
        // The read just before the counter wrapped, the packet just after: its low bits are small.
        let high = (5.0e13 / M24).floor() * M24;
        let rwc = (high - 50.0) as u64;
        let mut t = anchored(rwc, 0.0, 0.0);
        let first = t.stamp(100.0, 100.0, 10.0, M24, true);
        assert_eq!(first, (high + 100.0) / PER_MS);
    }

    #[test]
    fn a_shimmer3_is_placed_from_the_read_s_midpoint() {
        // The counter is not the clock: the clock read says where the clock stood at the read's
        // midpoint; the first packet's counter, less the host's time since then, where the counter
        // stood. Half the round trip is how far that may be off.
        let rwc = 58_000_000_000_000u64;
        let mut t = anchored(rwc, 1000.0, 1040.0);
        let first = t.stamp(5000.0, 5000.0, 1220.0, M24, false);
        assert!((first - (rwc as f64 / PER_MS + 200.0)).abs() < 1e-6, "{}", first);
        // Not placed until its first ESTIMATE_WINDOW_MS of arrivals are in.
        assert!(t.is_settling());
        assert!(t.state.is_none());
        // With no other packet, the first one's offset stands: nothing moves.
        assert_eq!(t.settle(), 0.0);
        let state = t.state.unwrap();
        assert_eq!(state.source, TimelineSource::Estimated);
        assert_eq!(state.first_sample_ms, first);
        assert_eq!(state.uncertainty_ms, 20.0);
        assert!(state.wrap_margin_ms.is_nan());
    }

    #[test]
    fn a_shimmer3_is_placed_by_its_fastest_packet_in_the_first_half_second() {
        // Packets every 640 ticks (19.53 ms). The first arrives 60 ms after it was sampled, those
        // behind it 45 ms, then 5 ms, then 20 ms: each later packet gives an earlier offset, and
        // the 5 ms one places the stream, 55 ms earlier than the first would have.
        let rwc = 58_000_000_000_000u64;
        let mut t = anchored(rwc, 1000.0, 1040.0);
        let period = 640.0 / PER_MS;
        let sampled = |n: f64| 1100.0 + n * period;
        let first = t.stamp(5000.0, 5000.0, sampled(0.0) + 60.0, M24, false);
        let mut given = vec![first];
        for (n, delay) in [(1.0, 45.0), (2.0, 45.0), (3.0, 5.0), (4.0, 20.0)] {
            let ticks = 5000.0 + n * 640.0;
            given.push(t.stamp(ticks, ticks, sampled(n) + delay, M24, false));
            assert!(t.is_settling());
        }
        // Until placed, every sample carries the first packet's offset, spaced by the counter.
        for (n, v) in given.iter().enumerate() {
            assert!((v - (first + n as f64 * period)).abs() < 1e-3);
        }
        // A packet past the window places the stream. It still carries the first packet's offset,
        // as the samples before it do: all of them move 55 ms earlier.
        let n = 30.0;
        let ticks = 5000.0 + n * 640.0;
        let late = t.stamp(ticks, ticks, sampled(n) + 30.0, M24, false);
        assert!(!t.is_settling());
        assert!((late - (first + n * period)).abs() < 1e-3);
        let shift = t.settle();
        assert!((shift + 55.0).abs() < 1e-3, "{}", shift);
        let state = t.state.unwrap();
        assert!((state.first_sample_ms - (first - 55.0)).abs() < 1e-3, "{:?}", state);
        assert_eq!(state.uncertainty_ms, 20.0);
        // Placed, later samples take the placed offset at once, and nothing moves again.
        let ticks = 5000.0 + 31.0 * 640.0;
        let next = t.stamp(ticks, ticks, sampled(31.0) + 70.0, M24, false);
        assert!((next - (state.first_sample_ms + 31.0 * period)).abs() < 1e-3);
        assert_eq!(t.settle(), 0.0);
    }

    #[test]
    fn an_exact_or_host_placed_stream_is_never_held() {
        let high = (5.0e13 / M24).floor() * M24;
        let mut t = anchored((high + 1000.0) as u64, 0.0, 10.0);
        t.stamp(2000.0, 2000.0, 100.0, M24, true);
        assert!(!t.is_settling());
        assert_eq!(t.state.unwrap().source, TimelineSource::Exact);
        let mut t = Timeline::default();
        t.stamp(2000.0, 2000.0, 100.0, M24, false);
        assert!(!t.is_settling());
        assert_eq!(t.state.unwrap().source, TimelineSource::Host);
    }

    #[test]
    fn a_clock_said_never_set_after_a_stream_is_placed_does_not_move_it() {
        // The status is the device's from then on: the next stream, not this one.
        let high = (5.0e13 / M24).floor() * M24;
        let mut t = anchored((high + 1000.0) as u64, 0.0, 10.0);
        let first = t.stamp(2000.0, 2000.0, 100.0, M24, true);
        t.rtc_set = Some(false);
        let next = t.stamp(2640.0, 2640.0, 120.0, M24, true);
        assert!((next - first - 640.0 / PER_MS).abs() < 1e-3, "{} {}", first, next);
        assert_eq!(t.state.unwrap().source, TimelineSource::Exact);
    }

    #[test]
    fn without_a_read_or_with_a_clock_never_set_the_host_s_clock_places_it() {
        let mut t = Timeline::default();
        assert_eq!(t.stamp(5000.0, 5000.0, 1_790_960_000_000.0, M24, true), 1_790_960_000_000.0);
        assert_eq!(t.state.unwrap().source, TimelineSource::Host);
        assert!(t.state.unwrap().uncertainty_ms.is_nan());
        let mut t = anchored(58_000_000_000_000, 0.0, 10.0);
        t.rtc_set = Some(false);
        assert_eq!(t.stamp(5000.0, 5000.0, 1_790_960_000_000.0, M24, true), 1_790_960_000_000.0);
        assert_eq!(t.state.unwrap().source, TimelineSource::Host);
    }

    #[test]
    fn a_gap_longer_than_half_the_counter_s_period_adds_back_the_wraps_it_hid() {
        // 512 s a wrap of 24 bits: 600 s of host time with the counter 88 s on is one wrap hidden.
        let mut t = Timeline::default();
        let first = t.stamp(0.0, 0.0, 0.0, M24, true);
        let later = t.stamp(88.0 * RTC_HZ, 88.0 * RTC_HZ, 600_000.0, M24, true);
        assert!((later - first - (88.0 + 512.0) * 1000.0).abs() < 1e-6, "{}", later - first);
        assert_eq!(t.state.unwrap().recovered_wraps, 1);
        // A gap shorter than half a period hides nothing.
        let mut t = Timeline::default();
        t.stamp(0.0, 0.0, 0.0, M24, true);
        t.stamp(200.0 * RTC_HZ, 200.0 * RTC_HZ, 200_000.0, M24, true);
        assert_eq!(t.state.unwrap().recovered_wraps, 0);
    }

    #[test]
    fn a_new_stream_places_itself_afresh_and_keeps_the_read() {
        let mut t = anchored(58_000_000_000_000, 0.0, 10.0);
        t.stamp(5000.0, 5000.0, 100.0, M24, false);
        t.start_stream();
        assert!(t.state.is_none());
        assert!(t.anchor.is_some());
    }
}
