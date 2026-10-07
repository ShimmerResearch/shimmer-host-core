//! The device behind the protocol: identity and firmware rules, where Shimmer3 and Shimmer3R
//! differ, configuration, calibration and packet decoding. The protocol feeds it the parsed
//! handshake replies and asks it to decode data packets; nothing here does I/O.
//!
//! Ported from the Java `LogAndStreamModel` and the driver code it reuses: ShimmerVerObject,
//! ShimmerObject (configuration, inquiry, packet layout, buildMsg), ShimmerDevice (calibration
//! dump), TimestampUnwrap, SystemTimestampPlot, and the sensor classes (LSM6DSV and LIS2MDL on a
//! Shimmer3R; KXRB5-2042 or KXTC9-2050, MPU9150 or MPU9250, LSM303DLHC or LSM303AHTR on a
//! Shimmer3). The arithmetic follows the Java expression for expression, so the doubles come out
//! identical.
//!
//! Decoded: the timestamp, low-noise accel, gyro, mag, battery, and the per-packet channels the
//! Java adds (battery %, reception rates, system timestamps, event marker). Other channels are
//! parsed for their size, so the packet layout stays right, but not decoded.
//!
//! The same device can instead be configured from an SD data file's header and decode its records
//! (`apply_sd_header`, `decode_sd_record`), as the Java ShimmerSDLog does with buildMsg's SD path:
//! the same channels, with the SD file's clocks in place of the Bluetooth-only ones.

use crate::calibration::{GyroOnTheFly, KinematicCalibration, INFOMEM, RADIO_DUMP, SD_HEADER};

pub const SHIMMER_3: u8 = 3; // ShimmerVerDetails.HW_ID
pub const SHIMMER_3R: u8 = 10;
pub const LOGANDSTREAM: u16 = 3; // ShimmerVerDetails.FW_ID

const RTC_HZ: f64 = 32768.0; // the packet timestamp's clock
const CLOCK_HZ: f64 = 32768.0; // the sampling clock, unless the TCXO is in use
const TCXO_HZ: f64 = 255765.625;
const CONFIG_BYTE_LENGTH: usize = 384;
const CONFIG_BYTE_START_ADDRESS: usize = 0;

// Expansion board SR numbers (ShimmerVerDetails.HW_ID_SR_CODES).
const SR_SHIMMER3: u8 = 31;
const SR_PROTO3_MINI: u8 = 36;
const SR_PROTO3_DELUXE: u8 = 38;
const SR_EXG_UNIFIED: u8 = 47;
const SR_GSR_UNIFIED: u8 = 48;
const SR_BR_AMP_UNIFIED: u8 = 49;

/// The boards' names (ShimmerVerDetails.mMapOfShimmerHardware), for the Shimmer3 family's SR
/// numbers only, as shimmer-web-sdk shows them.
const SR_BOARD_NAMES: [(u8, &str); 15] = [
    (8, "Bridge Amplifier+"),
    (9, "Span"),
    (14, "GSR+"),
    (31, "IMU"),
    (36, "PROTO3 Mini"),
    (37, "ECG/EMG"),
    (38, "PROTO3 Deluxe"),
    (41, "Base15U"),
    (42, "Base6U"),
    (44, "200g Accel"),
    (46, "GPS"),
    (47, "ECG/EMG/Resp"),
    (48, "GSR+"),
    (49, "Bridge Amplifier+"),
    (55, "High-g Accel"),
];

// Calibration sensor IDs (Configuration.Shimmer3.SENSOR_ID), as the calibration dump names them.
pub const SENSOR_ANALOG_ACCEL: u16 = 2; // Shimmer3: KXRB5-2042 or KXTC9-2050
pub const SENSOR_MPU9X50_GYRO: u16 = 30;
pub const SENSOR_LSM303_MAG: u16 = 32;
pub const SENSOR_LSM6DSV_ACCEL_LN: u16 = 37; // Shimmer3R
pub const SENSOR_LSM6DSV_GYRO: u16 = 38;
pub const SENSOR_LIS2MDL_MAG: u16 = 42;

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

/// One decoded data packet: its device timestamp, the PC time it arrived, its raw bytes (without
/// header and checksum), and one value per channel, in the order of `DeviceModel::channels`.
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

/// A channel's type by its ID, or None for an ID that takes no bytes on this hardware (the Java
/// gives Shimmer3 no branch for the Shimmer3R-only high-g accel and alternative mag).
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
            _ => Kind::U12,                  // bridge amp, and any unknown ID
        });
    }
    Some(match id {
        0x00..=0x06 => Kind::I16, // accel LN, battery, accel WR
        0x07..=0x09 if imu == Imu::Shimmer3NewImu => Kind::I16, // LSM303AHTR mag
        0x07..=0x09 => Kind::I16R, // LSM303DLHC mag
        0x0A..=0x0C => Kind::I16R, // gyro
        0x0D..=0x13 => Kind::U12, // ADCs
        0x14..=0x19 => return None,
        0x1A => Kind::U16R, // BMP180/BMP280 temperature
        0x1B => Kind::U24R, // and pressure
        0x1C => Kind::U16,
        0x1D | 0x20 => Kind::U8,
        0x1E | 0x1F | 0x21 | 0x22 => Kind::I24R,
        0x23..=0x26 => Kind::I16R,
        _ => Kind::U12,
    })
}

// The decoded channels: the inertial sensors, in the Java's order, by their channel IDs; and the
// battery.
type Inertial = ([u8; 3], [&'static str; 3], &'static str);
const INERTIAL: [Inertial; 3] = [
    (
        [0x00, 0x01, 0x02],
        ["Accel_LN_X", "Accel_LN_Y", "Accel_LN_Z"],
        "m/(s^2)",
    ),
    ([0x0A, 0x0B, 0x0C], ["Gyro_X", "Gyro_Y", "Gyro_Z"], "deg/s"),
    (
        [0x07, 0x08, 0x09],
        ["Mag_X", "Mag_Y", "Mag_Z"],
        "local_flux",
    ),
];
const ACCEL_LN: usize = 0;
const GYRO: usize = 1;
const MAG: usize = 2;
const BATTERY: u8 = 0x03;

// --- Calibration defaults (the sensor classes) -------------------------------------------------

const LSM6DSV_ALIGNMENT: [[i8; 3]; 3] = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]];
const LIS2MDL_ALIGNMENT: [[i8; 3]; 3] = [[-1, 0, 0], [0, -1, 0], [0, 0, -1]];
const KIONIX_ALIGNMENT: [[i8; 3]; 3] = [[0, -1, 0], [-1, 0, 0], [0, 0, -1]];
const MPU9X50_ALIGNMENT: [[i8; 3]; 3] = [[0, -1, 0], [-1, 0, 0], [0, 0, -1]];
const LSM303AH_ALIGNMENT: [[i8; 3]; 3] = [[0, -1, 0], [1, 0, 0], [0, 0, -1]];
const LSM303DLHC_ALIGNMENT: [[i8; 3]; 3] = [[-1, 0, 0], [0, 1, 0], [0, 0, -1]];

/// Every (sensor ID, range) the device has a calibration for, at its defaults.
fn default_calibrations(imu: Imu) -> Vec<((u16, u8), KinematicCalibration)> {
    let same = |s: f64| [s, s, s];
    let zero = [0.0; 3];
    let mut c = Vec::new();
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
        }
        Imu::Shimmer3NewImu | Imu::Shimmer3 => {
            let new = imu == Imu::Shimmer3NewImu;
            // KXTC9-2050: 1.65 V zero-g offset, 660 mV/g; KXRB5-2042: 1.5 V, 600 mV/g. ±2 g.
            let (offset, s) = if new { (2253.0, 92.0) } else { (2047.0, 83.0) };
            let k = KinematicCalibration::new(same(offset), same(s), KIONIX_ALIGNMENT, 1.0);
            c.push(((SENSOR_ANALOG_ACCEL, 0), k));
            for (r, s) in [131.0, 65.5, 32.8, 16.4].into_iter().enumerate() {
                let k = KinematicCalibration::new(zero, same(s), MPU9X50_ALIGNMENT, 100.0);
                c.push(((SENSOR_MPU9X50_GYRO, r as u8), k)); // 250..2000 dps
            }
            if new {
                let k = KinematicCalibration::new(zero, same(667.0), LSM303AH_ALIGNMENT, 1.0);
                c.push(((SENSOR_LSM303_MAG, 0), k));
            } else {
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

/// Math.pow(x, n) for n = 2, 3, 4, rounded once, as Math.pow is. The fit below cancels terms of
/// some 10^5 down to a percentage, so a power rounded twice, as `powf` or repeated multiplication
/// may give, moves the result by about 1e-10. The square is kept exactly as a double-double
/// (hi + lo) and multiplied out with fused multiply-adds.
fn pow(x: f64, n: u32) -> f64 {
    let hi = x * x;
    let lo = x.mul_add(x, -hi);
    match n {
        2 => hi,
        3 => {
            let p = hi * x;
            p + (hi.mul_add(x, -p) + lo * x)
        }
        4 => {
            let p = hi * hi;
            p + (hi.mul_add(hi, -p) + 2.0 * hi * lo)
        }
        _ => unreachable!("only the battery fit's powers"),
    }
}

/// ShimmerBattStatusDetails.calculateBattPercentage: a 4th-order fit, clamped to 0..100.
fn battery_percentage(mut volts: f64) -> f64 {
    if volts > (4.167 + 0.2) {
        volts = 4.167;
    } else if volts < (3.2 - 0.2) {
        volts = 3.2;
    }
    let pct = (1109.739792 * pow(volts, 4)) - (17167.12674 * pow(volts, 3))
        + (99232.71686 * pow(volts, 2))
        - (253825.397 * volts)
        + 242266.0527;
    // As Java's ifs: NaN passes through.
    pct.clamp(0.0, 100.0)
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

/// An SD data file's clocks, from its header (ShimmerSDLog.processSDLogHeader).
#[derive(Debug, Default)]
struct SdClock {
    /// SDH_INITIAL_TIMESTAMP: where the first record sits, in 32768 Hz ticks.
    initial_ticks: u64,
    /// SDH_RTC_DIFF, read as the Java reads it, an 8-byte offset to real-world time. On a
    /// Shimmer3R the field holds the initial timestamp's top three bytes instead, and adding it
    /// completes that timestamp, so the sum is right on both.
    rtc_difference_ticks: u64,
    /// The first record's own timestamp, deducted so that the Timestamp channel starts at the
    /// initial timestamp.
    first_ticks: Option<f64>,
    /// SD sync (SDH_TRIAL_CONFIG0): every block of records starts with the node's 9-byte offset.
    sync: bool,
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
/// the inquiry's, so that the decoder finds them; the MPU9150's and the firmware heart rate, which
/// the inquiry has no IDs for and nothing decodes, take IDs of their own (0xE0 on).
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
        (SD_ACCEL_MPU, &[(0xE0, I16R), (0xE1, I16R), (0xE2, I16R)]),
        (SD_MAG_MPU, &[(0xE3, I16), (0xE4, I16), (0xE5, I16)]),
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

/// UtilParseData's "u72", an SD sync offset: a sign byte (1 negative; 0xFF, as 0, positive), then
/// a 60-bit magnitude, LSB first. All ones means there was no offset (NaN).
fn sd_sync_offset(b: &[u8]) -> f64 {
    let negative = b[0] == 1;
    let magnitude = (1..9).fold(0i64, |v, i| {
        let byte = if i == 8 { b[i] & 0x0F } else { b[i] };
        v | (byte as i64) << (8 * (i - 1))
    });
    if magnitude == (1 << 60) - 1 {
        f64::NAN
    } else if negative {
        -(magnitude as f64)
    } else {
        magnitude as f64
    }
}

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

    pub accel_range: u8,
    pub gyro_range: u8,
    calibrations: Vec<((u16, u8), KinematicCalibration)>,
    gyro_on_the_fly: GyroOnTheFly,
    /// (channel ID, type, offset) of each channel after the 3-byte timestamp.
    layout: Vec<(u8, Kind, usize)>,
    channels: Vec<Channel>,
    /// Which of INERTIAL are decoded, and whether the battery is; fixed with `channels`.
    decoded: [bool; 3],
    decoded_battery: bool,
    battery_percentage: f64,
    stream: StreamState,
    sd: SdClock,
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

    /// ShimmerVerObject's version-code table, for LogAndStream on Shimmer3 and Shimmer3R.
    fn version_code(&self) -> i32 {
        if self.firmware_identifier != LOGANDSTREAM {
            return -1;
        }
        let v = self.firmware_version;
        match self.hardware_version {
            SHIMMER_3R if v >= (0, 0, 1) => 8,
            SHIMMER_3 if v >= (0, 16, 6) => 9,
            SHIMMER_3 if v >= (0, 13, 7) => 8,
            SHIMMER_3 if v >= (0, 6, 5) => 7,
            _ => -1,
        }
    }

    fn firmware_at_least(&self, version: (u16, u8, u8)) -> bool {
        self.firmware_identifier == LOGANDSTREAM && self.firmware_version >= version
    }

    pub fn is_supported_hardware(&self) -> bool {
        self.hardware_version == SHIMMER_3 || self.hardware_version == SHIMMER_3R
    }

    pub fn device_name(&self) -> &'static str {
        if self.hardware_version == SHIMMER_3R {
            "Shimmer3R"
        } else {
            "Shimmer3"
        }
    }

    /// The hardware as Shimmer's labels and shimmer-capture-web name it, e.g. "Shimmer3R GSR+
    /// (SR48-8-1)": the platform, the expansion board's name, and its SR code (id, revision,
    /// special revision). An unnamed board shows only its code; an unprogrammed one (all 0x00 or
    /// all 0xFF) leaves just the platform.
    pub fn hardware_text(&self) -> String {
        let platform = self.device_name();
        let [id, rev, special] = self.expansion_board;
        if [id, rev, special] == [0x00; 3] || [id, rev, special] == [0xFF; 3] {
            return platform.to_string();
        }
        match SR_BOARD_NAMES.iter().find(|(code, _)| *code == id) {
            Some((_, name)) => format!("{} {} (SR{}-{}-{})", platform, name, id, rev, special),
            None => format!("{} (SR{}-{}-{})", platform, id, rev, special),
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

    /// None if supported, otherwise why not. Shimmer3 needs LogAndStream v1.01.003 or later; every
    /// Shimmer3R LogAndStream release is supported.
    pub fn unsupported_firmware(&self) -> Option<String> {
        if self.firmware_identifier != LOGANDSTREAM {
            return Some(format!(
                "firmware {} is not LogAndStream",
                self.firmware_version_text()
            ));
        }
        if self.hardware_version == SHIMMER_3 && !self.firmware_at_least((1, 1, 3)) {
            return Some(format!(
                "Shimmer3 firmware {} is older than LogAndStream v1.01.003; update the firmware",
                self.firmware_version_text()
            ));
        }
        None
    }

    /// ShimmerBluetooth.isBtCrcModeSupported.
    pub fn is_bt_crc_mode_supported(&self) -> bool {
        self.firmware_version_code >= 8
    }

    /// DAUGHTER_CARD_ID_RESPONSE: the expansion board, which decides a Shimmer3's sensors.
    pub fn apply_expansion_board(&mut self, three: &[u8]) {
        self.expansion_board = [three[0], three[1], three[2]];
        self.update_imu();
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
        self.calibrations = default_calibrations(imu);
    }

    /// ShimmerObject.isSupportedNewImuSensors, for a Shimmer3.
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

    pub fn config_byte_start_address(&self) -> usize {
        CONFIG_BYTE_START_ADDRESS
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

    /// Derived sensor bit 29 (GYRO_ON_THE_FLY_CAL): derived-sensors byte 3 (byte 118), bit 5. The
    /// derived bytes count only if the first two are not 0xFF (parseEnabledDerivedSensorsForMaps).
    pub fn gyro_on_the_fly_enabled(&self) -> bool {
        self.config_valid()
            && self.config[31] != 0xFF
            && self.config[32] != 0xFF
            && self.config[118] & 0x20 != 0
    }

    /// Experiment config byte 1 (byte 218), bit 4.
    fn uses_tcxo(&self) -> bool {
        self.config_valid() && self.config[218] & 0x10 != 0
    }

    /// The parts of ShimmerObject.configBytesParse and the sensor classes' parsers that the decode
    /// depends on: the ranges, then each sensor's calibration at its current range.
    pub fn apply_config_bytes(&mut self, config: &[u8]) {
        self.config = config.to_vec();
        if !self.config_valid() {
            return; // the Java falls back to its default configuration
        }
        let (accel, gyro, mag) = match self.imu {
            Imu::Unknown => return,
            Imu::Shimmer3R => {
                self.accel_range = (config[9] >> 6) & 0x03;
                self.gyro_range = ((config[130] >> 2) & 0x01) << 2 | (config[8] & 0x03);
                (
                    SENSOR_LSM6DSV_ACCEL_LN,
                    SENSOR_LSM6DSV_GYRO,
                    SENSOR_LIS2MDL_MAG,
                )
            }
            Imu::Shimmer3NewImu | Imu::Shimmer3 => {
                self.gyro_range = config[8] & 0x03;
                (SENSOR_ANALOG_ACCEL, SENSOR_MPU9X50_GYRO, SENSOR_LSM303_MAG)
            }
        };
        let (accel_range, gyro_range, mag_range) = (
            self.accel_range_in_use(),
            self.gyro_range,
            self.mag_range_in_use(),
        );
        for (sensor_id, range, record) in [
            (accel, accel_range, 34..55),
            (gyro, gyro_range, 55..76),
            (mag, mag_range, 76..97),
        ] {
            if let Some(c) = self.calibration_mut(sensor_id, range) {
                c.parse(&config[record], INFOMEM);
            }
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

    /// The calibration of a (sensor ID, range), for inspection.
    pub fn calibration(&self, sensor_id: u16, range: u8) -> Option<&KinematicCalibration> {
        self.calibrations
            .iter()
            .find(|(key, _)| *key == (sensor_id, range))
            .map(|(_, c)| c)
    }

    /// Kept for when pressure is decoded; only an empty reply is rejected.
    pub fn apply_pressure_coefficients(&mut self, payload: &[u8]) -> Option<String> {
        if payload.is_empty() {
            return Some("zero length, no sensor ID".to_string());
        }
        self.pressure_coefficients = payload.to_vec();
        None
    }

    /// ShimmerDevice.calibByteDumpParse: after the length (2 bytes) and version (8 bytes),
    /// records of [sensor ID u16 LE, range, length, 8-byte time, calibration bytes]. A later
    /// record for the same sensor and range replaces an earlier one; a truncated one ends it.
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
            if let Some(c) = self.calibration_mut(sensor_id, range) {
                c.parse(&record, RADIO_DUMP);
            }
            i = end;
        }
    }

    /// INQUIRY_RESPONSE payload: the sampling rate and ranges, then the channel list, which sets
    /// the packet layout (ShimmerObject.interpretInqResponse and interpretDataPacketFormat).
    pub fn apply_inquiry(&mut self, inquiry: &[u8]) {
        let clock = if self.uses_tcxo() { TCXO_HZ } else { CLOCK_HZ };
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
        }
        let count = inquiry[self.inquiry_channel_count_index()] as usize;
        let start = self.inquiry_settings_length();
        self.apply_channel_ids(&inquiry[start..start + count]);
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

    /// Each channel's offset, after the 3-byte timestamp, and the packet size.
    fn set_layout(&mut self, channels: Vec<(u8, Kind)>) {
        self.layout.clear();
        let mut offset = 3;
        for (id, kind) in channels {
            self.layout.push((id, kind, offset));
            offset += kind.size();
        }
        self.packet_size = offset;
    }

    // --- SD data files -------------------------------------------------------------------------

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
    /// core reads.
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
        self.apply_expansion_board(&h[214..217]);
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
            sync: (h[16] >> 2) & 0x01 != 0,
            tcxo: (h[17] >> 4) & 0x01 != 0,
        };

        // The ranges, then each sensor's calibration at its range. The header's blocks run
        // wide-range accel (76), gyro (97), mag (118), low-noise accel (139): not InfoMem's order.
        self.gyro_range = h[10] & 0x03;
        if self.imu == Imu::Shimmer3R {
            self.gyro_range |= ((h[12] >> 2) & 0x01) << 2;
        }
        for (group, at) in [(ACCEL_LN, 139), (GYRO, 97), (MAG, 118)] {
            let (sensor_id, range) = self.inertial_calibration(group);
            if let Some(c) = self.calibration_mut(sensor_id, range) {
                c.parse(&h[at..at + 21], SD_HEADER);
            }
        }

        if self.imu == Imu::Shimmer3R {
            // A Shimmer3R's header lists the channels, as the inquiry does.
            let count = h[314] as usize;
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

    /// Whether each block of records in the file starts with a 9-byte sync offset.
    pub fn sd_sync(&self) -> bool {
        self.sd.sync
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
            // ShimmerObject.parseTimestampShimmer3 for SD, then the sync offset buildMsg adds.
            if self.sd.rtc_difference_ticks != 0 {
                both(&mut c, "RealTime", "ms", "Ticks");
            }
            if self.sd.sync {
                both(&mut c, "Offset", "no_units", "no_units");
            }
        }
        for (group, (ids, names, units)) in INERTIAL.iter().enumerate() {
            let (sensor_id, range) = self.inertial_calibration(group);
            let in_packet = ids
                .iter()
                .all(|id| self.layout.iter().any(|(i, _, _)| i == id));
            self.decoded[group] = in_packet && self.calibration(sensor_id, range).is_some();
            if self.decoded[group] {
                for name in names {
                    both(&mut c, name, units, "no_units");
                }
            }
        }
        self.decoded_battery = self.layout.iter().any(|(i, _, _)| *i == BATTERY);
        if self.decoded_battery {
            both(&mut c, "Battery", "mV", "no_units");
        }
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
        let timestamp_ticks = packet[0] as u32 | (packet[1] as u32) << 8 | (packet[2] as u32) << 16;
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

        let mut gyro_values = None;
        for (group, (ids, _, _)) in INERTIAL.iter().enumerate() {
            if !self.decoded[group] {
                continue;
            }
            let (sensor_id, range) = self.inertial_calibration(group);
            let u = self.raw3(packet, *ids).unwrap_or([f64::NAN; 3]);
            let cal = self
                .calibration(sensor_id, range)
                .map_or([f64::NAN; 3], |c| c.apply(u));
            for axis in 0..3 {
                v.extend([cal[axis], u[axis]]);
            }
            if group == GYRO {
                gyro_values = Some((cal, u));
            }
        }
        if self.decoded_battery {
            let battery = self.raw(packet, BATTERY).unwrap_or(f64::NAN);
            // SensorADC.calibrateU12AdcValueToMillivolts: 3 V reference, then the x2 divider.
            let mv = (battery - 0.0) * ((3000.0 / 1.0) / 4095.0) * 2.0;
            v.extend([mv, battery]);
            self.battery_percentage = battery_percentage(mv / 1000.0);
        }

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
        debug_assert_eq!(v.len(), self.channels.len());

        // ShimmerDevice.processData, which buildMsg ends with: the enabled algorithms.
        if let (true, Some((cal, uncal))) = (self.gyro_on_the_fly_enabled(), gyro_values) {
            let (sensor_id, range) = self.inertial_calibration(GYRO);
            let mut otf = std::mem::take(&mut self.gyro_on_the_fly);
            if let Some(calibration) = self.calibration_mut(sensor_id, range) {
                otf.update(calibration, cal, uncal);
            }
            self.gyro_on_the_fly = otf;
        }
        Sample {
            timestamp_ticks,
            pc_time_ms,
            packet: packet.to_vec(),
            values: v,
        }
    }

    /// ShimmerObject.buildMsg (SD) on one record of an SD data file: the timestamp, then the
    /// record's channels, in the record's layout. `offset` is the 9-byte sync offset that leads
    /// the record if it starts a block. None for a record the firmware never stamped, which the
    /// Java drops (ShimmerSDLog.readPacketMsg).
    pub fn decode_sd_record(&mut self, record: &[u8], offset: Option<&[u8]>) -> Option<Sample> {
        let timestamp_ticks = record[0] as u32 | (record[1] as u32) << 8 | (record[2] as u32) << 16;
        let ticks = timestamp_ticks as f64;
        let mut v = Vec::with_capacity(self.channels.len());
        v.extend([ticks, ticks]); // Clock 3_LSB

        let first = *self.sd.first_ticks.get_or_insert(ticks);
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
            let clock = if self.sd.tcxo { TCXO_HZ } else { CLOCK_HZ };
            v.extend([rtc / clock * 1000.0, rtc]);
        }
        if self.sd.sync {
            v.extend([f64::NAN, offset.map_or(f64::NAN, sd_sync_offset)]);
        }

        for (group, (ids, _, _)) in INERTIAL.iter().enumerate() {
            if !self.decoded[group] {
                continue;
            }
            let (sensor_id, range) = self.inertial_calibration(group);
            let u = self.raw3(record, *ids).unwrap_or([f64::NAN; 3]);
            let cal = self
                .calibration(sensor_id, range)
                .map_or([f64::NAN; 3], |c| c.apply(u));
            for axis in 0..3 {
                v.extend([cal[axis], u[axis]]);
            }
        }
        if self.decoded_battery {
            let battery = self.raw(record, BATTERY).unwrap_or(f64::NAN);
            let mv = (battery - 0.0) * ((3000.0 / 1.0) / 4095.0) * 2.0;
            v.extend([mv, battery]);
        }
        debug_assert_eq!(v.len(), self.channels.len());
        Some(Sample {
            timestamp_ticks,
            pc_time_ms: 0,
            packet: record.to_vec(),
            values: v,
        })
    }

    fn unwrap(&mut self, ticks: f64) -> f64 {
        let window = reorder_window_ticks(self.sampling_rate, TICKS_MAX_3_BYTE);
        let s = &mut self.stream;
        let (unwrapped, cycle, rejected) = unwrap(
            ticks,
            s.last_unwrapped,
            s.cycle,
            TICKS_MAX_3_BYTE,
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
