//! The Verisense's calibration blob: each inertial sensor's calibration at each of its ranges, as
//! the device holds it, gives it to a host and takes it back (CMD_AR_CFG_CALIB, 0x0D), and its
//! CRC, which every payload the device logs carries to say which calibration it was recorded
//! against. The firmware decides all of it (verisense-firmware: docs/VERISENSE_CALIBRATION.md, the
//! doc, and Includes/ASM_common_source/Calibration/asm_calibration.c and .h, which hold the blob
//! and seed it). The Java driver has no blob: its Verisense calibrations are the defaults
//! `data_block` applies.
//!
//! A blob is a 12-byte header (its length less 2, the format's version, the board and firmware
//! that wrote it, and how many blocks follow), then the blocks, each a calibration sensor at one
//! range: a 12-byte header (the sensor's ID, the range with the calibration's quality in its top
//! two bits, the data's length, and when it was calibrated) and the data, 60 bytes of float32 for
//! an inertial sensor (the doc, §2). All of it is LSB first. A blob read here gives the same bytes
//! when written back; carrying them over the link is the session's.
//!
//! A sample's physical value is `alignment · K⁻¹ · (raw − bias)`, K the sensitivities on the
//! diagonal (the doc, §3): the alignment is the one to apply, as the blob holds it, where the Java
//! driver holds the inverse and inverts it (`data_block`'s defaults are the driver's).
//! `data_block::DataState::set_calibration` calibrates the samples with a device's blob.
//!
//! Where the firmware leaves the choice to the host, the library makes these: a blob of any format
//! version is read, and written back with its own; a blob whose blocks do not end at its end is
//! refused, as the firmware never writes one; and a value is applied as the blob holds it.

use super::message::crc16_ccitt;
use super::{FirmwareVersion, HardwareVersion};

/// `SC_CALIB_FORMAT_VERSION`: the layout the firmware writes, and the only one it loads from its
/// EEPROM, seeding the defaults over any other (the doc, §5 and §10). Version 1 had the same
/// layout.
pub const FORMAT_VERSION: u8 = 2;

/// The first firmware with the blob: it answers CMD_AR_CFG_CALIB and logs the blob's CRC in each
/// payload's header, where earlier firmware NACKs the command or lets it time out (the doc, §1 and
/// §10).
pub const FIRMWARE_WITH_BLOB: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 0,
    internal: 4,
};

/// Whether the firmware has the blob (`FIRMWARE_WITH_BLOB`).
pub fn firmware_has_blob(firmware: FirmwareVersion) -> bool {
    firmware >= FIRMWARE_WITH_BLOB
}

/// The first firmware a calibration blob can be written to over the link: before it, a 128-byte
/// chunk (a 133-byte message) overran the firmware's receive buffer, corrupting its RAM and the
/// blob (verisense-firmware 2a865b02, "Fix buffer overflow issues in BLE/USB data handling",
/// first in v2.00.006; ASM_definitions.h, `gTxByteBuf.p_rsp_data`). The read is safe from
/// `FIRMWARE_WITH_BLOB`.
pub const FIRMWARE_BLOB_WRITABLE: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 0,
    internal: 6,
};

/// Whether the blob can be written to this firmware over the link (`FIRMWARE_BLOB_WRITABLE`).
pub fn firmware_takes_blob_write(firmware: FirmwareVersion) -> bool {
    firmware >= FIRMWARE_BLOB_WRITABLE
}

const HEADER_BYTES: usize = 12;
const BLOCK_HEADER_BYTES: usize = 12;
/// `SC_DATA_LEN_IMU`: an inertial sensor's data, 15 float32s.
pub const IMU_BYTES: usize = 60;
/// The range byte: the full scale's index in bits 5-0, the quality in bits 7-6 (the doc, §2.2.1).
const RANGE_MASK: u8 = 0x3F;
const QUALITY_SHIFT: u32 = 6;
const QUALITY_MASK: u8 = 0x03;

// The calibration sensors' IDs (SC_SENSOR_*): their own, not the data blocks' sensor IDs, as the
// LSM6DSV's data block carries three sensors (the doc, §2.3).
/// The LSM6DSV's accel, in the LSM6DSV's data block (`data_block::LSM6DSV`).
pub const LSM6DSV_ACCEL: u16 = 37;
/// The LSM6DSV's gyro, in the LSM6DSV's data block.
pub const LSM6DSV_GYRO: u16 = 38;
/// The LIS2DW12, fitted on both generations (`data_block::ACCEL_1`).
pub const LIS2DW12_ACCEL: u16 = 39;
/// The LSM6DS3's accel, in the LSM6DS3's data block (`data_block::GYRO_ACCEL2`).
pub const LSM6DS3_ACCEL: u16 = 40;
/// The LSM6DS3's gyro, in the LSM6DS3's data block.
pub const LSM6DS3_GYRO: u16 = 41;
/// The LIS2MDL behind the LSM6DSV's sensor hub, in the LSM6DSV's data block.
pub const LIS2MDL_MAG: u16 = 42;

/// The CRC-16/CCITT of a blob's bytes, all of them (`AsmCalib_getCrc16`): the calibration's
/// version, which each payload's header carries from firmware v2.00.004 (the doc, §6).
pub fn crc(blob: &[u8]) -> u16 {
    crc16_ccitt(blob)
}

// --- An inertial sensor's calibration ----------------------------------------------------------

/// An inertial sensor's calibration at one range (`sc_imu_data_t`; the doc, §2.4), in float32 as
/// the blob holds it: the bias in counts and the sensitivity in counts per unit (m/s², deg/s or
/// gauss), each per axis, and the alignment, row by row, that turns the sensor's axes into the
/// device's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImuCalibration {
    pub bias: [f32; 3],
    pub sensitivity: [f32; 3],
    pub alignment: [[f32; 3]; 3],
}

impl ImuCalibration {
    /// Reads an inertial sensor's 60 bytes: the bias, the sensitivity, then the alignment row by
    /// row, each a float32 LSB first. None for data of any other length.
    pub fn parse(data: &[u8]) -> Option<ImuCalibration> {
        if data.len() != IMU_BYTES {
            return None;
        }
        let f = |i: usize| f32::from_le_bytes(data[4 * i..4 * i + 4].try_into().expect("4 bytes"));
        Some(ImuCalibration {
            bias: [f(0), f(1), f(2)],
            sensitivity: [f(3), f(4), f(5)],
            alignment: [
                [f(6), f(7), f(8)],
                [f(9), f(10), f(11)],
                [f(12), f(13), f(14)],
            ],
        })
    }

    /// The 60 bytes `parse` reads.
    pub fn bytes(&self) -> [u8; IMU_BYTES] {
        let mut out = [0; IMU_BYTES];
        let values = self
            .bias
            .iter()
            .chain(&self.sensitivity)
            .chain(self.alignment.iter().flatten());
        for (chunk, v) in out.chunks_mut(4).zip(values) {
            chunk.copy_from_slice(&v.to_le_bytes());
        }
        out
    }

    /// A sample's three raw axes in the sensor's units on the device's axes:
    /// `alignment · K⁻¹ · (raw − bias)` (the doc, §3): each axis's bias taken off and the result
    /// divided by its sensitivity, then turned by the alignment.
    pub fn apply(&self, raw: [f64; 3]) -> [f64; 3] {
        let v: [f64; 3] =
            std::array::from_fn(|i| (raw[i] - self.bias[i] as f64) / self.sensitivity[i] as f64);
        self.alignment
            .map(|row| row[0] as f64 * v[0] + row[1] as f64 * v[1] + row[2] as f64 * v[2])
    }
}

// --- The blob ----------------------------------------------------------------------------------

/// A block of the blob: a calibration sensor's calibration at one range (the doc, §2.2).
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationBlock {
    /// The calibration sensor (`LSM6DSV_ACCEL` and the others).
    pub sensor_id: u16,
    /// The full scale's index, bits 5-0 of its byte: ±2 g to ±16 g as 0-3 for an accel, 125 to
    /// 2000 dps as 0-4 for the LSM6DSV's gyro and 250 to 2000 dps as 0-3 for the LSM6DS3's, 0 for
    /// the mag.
    pub range: u8,
    /// The calibration's quality, bits 7-6 of the range's byte: 0 unknown, 1 poor, 2 ok, 3 good.
    /// No firmware sets it yet, so it is 0 (the doc, §2.2.1).
    pub quality: u8,
    /// When it was calibrated, in seconds since 1970; 0 for a default the firmware seeded.
    pub time_s: u64,
    /// The calibration: an inertial sensor's 60 bytes (`imu`), or any other kept as it is.
    pub data: Vec<u8>,
}

impl CalibrationBlock {
    /// An inertial sensor's block, a default (time 0) of unknown quality.
    pub fn new(sensor_id: u16, range: u8, calibration: &ImuCalibration) -> CalibrationBlock {
        CalibrationBlock {
            sensor_id,
            range,
            quality: 0,
            time_s: 0,
            data: calibration.bytes().to_vec(),
        }
    }

    /// The inertial sensor's calibration, where the data is one (60 bytes).
    pub fn imu(&self) -> Option<ImuCalibration> {
        ImuCalibration::parse(&self.data)
    }

    /// Whether it is a default the firmware seeded rather than the device's own calibration: its
    /// time is 0 (the doc, §10).
    pub fn is_default(&self) -> bool {
        self.time_s == 0
    }
}

/// A Verisense's calibration blob (the doc, §2).
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationBlob {
    /// The layout's version (`FORMAT_VERSION`).
    pub format_version: u8,
    /// The board that wrote it, as its production configuration holds it.
    pub hardware: HardwareVersion,
    /// The firmware that wrote it.
    pub firmware: FirmwareVersion,
    /// Bytes 10-11, 0 so far, kept to write back as they were.
    pub reserved: u16,
    pub blocks: Vec<CalibrationBlock>,
}

/// Each sensor the firmware seeds: its ID, its default sensitivity at each range, and its
/// alignment.
type Seed = (u16, &'static [f64], [[f32; 3]; 3]);

// The default seed values (asm_calibration.c, SC_ACCEL_SENS and the others; the doc, §4): the
// datasheets' sensitivities, the same on each axis, each the float32 nearest the value here.
const ACCEL_SENSITIVITY: [f64; 4] = [1671.665922915, 835.832961457, 417.916480729, 208.958240364];
const LSM6DSV_GYRO_SENSITIVITY: [f64; 5] = [
    228.571428571,
    114.285714286,
    57.142857143,
    28.571428571,
    14.285714286,
];
const LSM6DS3_GYRO_SENSITIVITY: [f64; 4] =
    [114.285714286, 57.142857143, 28.571428571, 14.285714286];
const MAG_SENSITIVITY: [f64; 1] = [667.0];

// The alignments for each generation, onto the device's axes (+X the strap, +Y out of the face,
// +Z toward the hand): the LIS2DW12 is mounted differently on each, and the LIS2MDL's frame is
// left-handed, so its alignment is a reflection.
const LSM6DSV_ALIGNMENT: [[f32; 3]; 3] = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
const LIS2DW12_SECOND_GENERATION_ALIGNMENT: [[f32; 3]; 3] =
    [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
const LIS2MDL_ALIGNMENT: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
const LIS2DW12_FIRST_GENERATION_ALIGNMENT: [[f32; 3]; 3] =
    [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
const LSM6DS3_ALIGNMENT: [[f32; 3]; 3] = [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]];

/// A second-generation board's: the LSM6DSV's accel and gyro, the LIS2DW12 and the LIS2MDL.
const SECOND_GENERATION: [Seed; 4] = [
    (LSM6DSV_ACCEL, &ACCEL_SENSITIVITY, LSM6DSV_ALIGNMENT),
    (LSM6DSV_GYRO, &LSM6DSV_GYRO_SENSITIVITY, LSM6DSV_ALIGNMENT),
    (
        LIS2DW12_ACCEL,
        &ACCEL_SENSITIVITY,
        LIS2DW12_SECOND_GENERATION_ALIGNMENT,
    ),
    (LIS2MDL_MAG, &MAG_SENSITIVITY, LIS2MDL_ALIGNMENT),
];

/// A first-generation board's: the LIS2DW12 and the LSM6DS3's accel and gyro.
const FIRST_GENERATION: [Seed; 3] = [
    (
        LIS2DW12_ACCEL,
        &ACCEL_SENSITIVITY,
        LIS2DW12_FIRST_GENERATION_ALIGNMENT,
    ),
    (LSM6DS3_ACCEL, &ACCEL_SENSITIVITY, LSM6DS3_ALIGNMENT),
    (LSM6DS3_GYRO, &LSM6DS3_GYRO_SENSITIVITY, LSM6DS3_ALIGNMENT),
];

/// The sensors the firmware seeds for a board, by its generation (ShimBrd_isSecondGenDesign).
fn seeded(hardware: HardwareVersion) -> &'static [Seed] {
    if hardware.is_second_generation() {
        &SECOND_GENERATION
    } else {
        &FIRST_GENERATION
    }
}

/// The calibration sensors a board's blob holds, in the blob's order: on a second-generation
/// board the LSM6DSV's accel and gyro, the LIS2DW12 and the LIS2MDL; on a first-generation board
/// the LIS2DW12 and the LSM6DS3's accel and gyro (the doc, §2.3 and §4). A second-generation
/// board does not record from its LIS2DW12 (`operational_config::sensors` has no `accel1` for it),
/// so that block calibrates none of its samples.
pub fn calibration_sensors(hardware: HardwareVersion) -> Vec<u16> {
    seeded(hardware).iter().map(|s| s.0).collect()
}

fn u16_le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

impl CalibrationBlob {
    /// The blob the firmware seeds where its EEPROM holds none it can load
    /// (`AsmCalib_seedDefaults`; the doc, §4): for each of the board's calibration sensors
    /// (`calibration_sensors`), a block at each of its ranges in order, with no bias, the
    /// datasheet's sensitivity at the range on each axis and the sensor's alignment for the
    /// board's generation, a default of unknown quality. Byte for byte what the firmware seeds for
    /// the board and firmware: 14 blocks, 1020 bytes, on a second-generation board; 12, 876 bytes,
    /// on a first-generation one.
    pub fn seed(hardware: HardwareVersion, firmware: FirmwareVersion) -> CalibrationBlob {
        let blocks = seeded(hardware)
            .iter()
            .flat_map(|&(sensor_id, sensitivities, alignment)| {
                sensitivities.iter().enumerate().map(move |(range, &s)| {
                    let imu = ImuCalibration {
                        bias: [0.0; 3],
                        sensitivity: [s as f32; 3],
                        alignment,
                    };
                    CalibrationBlock::new(sensor_id, range as u8, &imu)
                })
            })
            .collect();
        CalibrationBlob {
            format_version: FORMAT_VERSION,
            hardware,
            firmware,
            reserved: 0,
            blocks,
        }
    }

    /// Reads a blob. Refused where it is shorter than its header, its length field is not its
    /// length less 2, a block's header or data runs past its end, or bytes follow its last block.
    pub fn parse(bytes: &[u8]) -> Result<CalibrationBlob, String> {
        if bytes.len() < HEADER_BYTES {
            return Err(format!(
                "a calibration blob is at least {} bytes; this is {}",
                HEADER_BYTES,
                bytes.len()
            ));
        }
        let length = u16_le(bytes, 0) as usize + 2;
        if length != bytes.len() {
            return Err(format!(
                "a calibration blob's length field gives {} bytes; this is {}",
                length,
                bytes.len()
            ));
        }
        let count = bytes[9] as usize;
        let mut blocks = Vec::with_capacity(count);
        let mut at = HEADER_BYTES;
        for k in 0..count {
            let header = bytes
                .get(at..at + BLOCK_HEADER_BYTES)
                .ok_or_else(|| format!("block {} of {} starts past the blob's end", k, count))?;
            let data_at = at + BLOCK_HEADER_BYTES;
            let data = bytes
                .get(data_at..data_at + header[3] as usize)
                .ok_or_else(|| {
                    format!("block {} of {}'s data runs past the blob's end", k, count)
                })?;
            blocks.push(CalibrationBlock {
                sensor_id: u16_le(header, 0),
                range: header[2] & RANGE_MASK,
                quality: (header[2] >> QUALITY_SHIFT) & QUALITY_MASK,
                time_s: u64::from_le_bytes(header[4..12].try_into().expect("8 bytes")),
                data: data.to_vec(),
            });
            at = data_at + data.len();
        }
        if at != bytes.len() {
            return Err(format!(
                "the blob's {} blocks end at byte {}, but it is {} bytes",
                count,
                at,
                bytes.len()
            ));
        }
        Ok(CalibrationBlob {
            format_version: bytes[2],
            hardware: HardwareVersion {
                major: bytes[3],
                minor: bytes[4],
            },
            firmware: FirmwareVersion {
                major: bytes[5],
                minor: bytes[6],
                internal: u16_le(bytes, 7),
            },
            reserved: u16_le(bytes, 10),
            blocks,
        })
    }

    /// The blob's bytes, as `parse` reads them, each range and quality held to its bits as the
    /// firmware packs them (SC_CAL_RANGE_PACK). Refused for what its fields cannot hold: more than
    /// 255 blocks, a block's data over 255 bytes, or a blob over 65537 bytes.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        if self.blocks.len() > u8::MAX as usize {
            return Err(format!(
                "a calibration blob holds at most 255 blocks; this has {}",
                self.blocks.len()
            ));
        }
        let mut out = vec![0; HEADER_BYTES];
        out[2] = self.format_version;
        out[3] = self.hardware.major;
        out[4] = self.hardware.minor;
        out[5] = self.firmware.major;
        out[6] = self.firmware.minor;
        out[7..9].copy_from_slice(&self.firmware.internal.to_le_bytes());
        out[9] = self.blocks.len() as u8;
        out[10..12].copy_from_slice(&self.reserved.to_le_bytes());
        for b in &self.blocks {
            let length = u8::try_from(b.data.len()).map_err(|_| {
                format!(
                    "a block's data is at most 255 bytes; sensor {} range {} has {}",
                    b.sensor_id,
                    b.range,
                    b.data.len()
                )
            })?;
            out.extend_from_slice(&b.sensor_id.to_le_bytes());
            out.push((b.range & RANGE_MASK) | ((b.quality & QUALITY_MASK) << QUALITY_SHIFT));
            out.push(length);
            out.extend_from_slice(&b.time_s.to_le_bytes());
            out.extend_from_slice(&b.data);
        }
        let length = u16::try_from(out.len() - 2).map_err(|_| {
            format!(
                "a calibration blob is at most 65537 bytes; this would be {}",
                out.len()
            )
        })?;
        out[0..2].copy_from_slice(&length.to_le_bytes());
        Ok(out)
    }

    /// A calibration sensor's calibration at a range: the first block for them whose data is an
    /// inertial sensor's, as the firmware finds a block (AsmCalib_blockRead), by the range's index
    /// alone (`parse` keeps the quality apart). None where the blob has no such block.
    pub fn imu(&self, sensor_id: u16, range: u8) -> Option<ImuCalibration> {
        self.blocks
            .iter()
            .filter(|b| b.sensor_id == sensor_id && b.range == range)
            .find_map(CalibrationBlock::imu)
    }
}
