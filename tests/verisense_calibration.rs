//! The Verisense calibration blob (DEV-1381): its bytes, its CRC, the default the firmware seeds
//! and its gate, and a device's calibration applied to decoded samples, against the firmware
//! (verisense-firmware: docs/VERISENSE_CALIBRATION.md, the doc, and
//! Includes/ASM_common_source/Calibration/asm_calibration.c and .h). The Java driver has no blob.
//! The layout, CRC and seed expectations are literals worked out from the doc alone, so that a
//! change to any of them shows here as a deliberate edit.

mod common;

use common::same;
use shimmer_logandstream::verisense::calibration::{
    calibration_sensors, crc, firmware_has_blob, CalibrationBlob, CalibrationBlock, ImuCalibration,
    FIRMWARE_WITH_BLOB, FORMAT_VERSION, IMU_BYTES, LIS2DW12_ACCEL, LIS2MDL_MAG, LSM6DS3_ACCEL,
    LSM6DS3_GYRO, LSM6DSV_ACCEL, LSM6DSV_GYRO,
};
use shimmer_logandstream::verisense::data_block::{
    decode_data_block, decode_logged_block, decode_stream_payload, DataBlock, DataConfig,
    DataState, Lis2dw12, Lsm6ds3, Lsm6dsv, ACCEL_1, GYRO_ACCEL2, LSM6DSV,
};
use shimmer_logandstream::verisense::operational_config::{self, OperationalConfig};
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

fn firmware(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

fn board(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

const IDENTITY: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// Rows taking X from Z, Y from X and Z from Y.
const SWAP: [[f32; 3]; 3] = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
/// The ±2 g sensitivity, LSB per m/s².
const S_2G: f32 = 1671.665922915_f64 as f32;

fn imu(bias: [f32; 3], sensitivity: [f32; 3], alignment: [[f32; 3]; 3]) -> ImuCalibration {
    ImuCalibration {
        bias,
        sensitivity,
        alignment,
    }
}

/// An SR68-8 on v1.02.073's blob of two LSM6DSV accel blocks: a default at ±2 g, and at ±16 g a
/// calibration of its own, calibrated at a time whose bytes are 1 to 8, with a bias and an
/// alignment that swaps the axes.
fn two_blocks() -> CalibrationBlob {
    let mut own = CalibrationBlock::new(
        LSM6DSV_ACCEL,
        3,
        &imu([-1.5, 2.25, -3.75], [208.95; 3], SWAP),
    );
    own.time_s = u64::from_le_bytes([1, 2, 3, 4, 5, 6, 7, 8]);
    CalibrationBlob {
        format_version: FORMAT_VERSION,
        hardware: board(68, 8),
        firmware: firmware(1, 2, 73),
        reserved: 0,
        blocks: vec![
            CalibrationBlock::new(LSM6DSV_ACCEL, 0, &imu([0.0; 3], [S_2G; 3], IDENTITY)),
            own,
        ],
    }
}

fn det(m: [[f32; 3]; 3]) -> f32 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn column(m: [[f32; 3]; 3], j: usize) -> [f32; 3] {
    [m[0][j], m[1][j], m[2][j]]
}

// --- The codec -------------------------------------------------------------------------------------

/// A blob written and read back gives its header, its blocks and their float32 values as they
/// were, each value as float32 holds it.
#[test]
fn a_blob_reads_back_the_header_blocks_and_float32_values_it_was_written_with() {
    let written = two_blocks();
    let read = CalibrationBlob::parse(&written.bytes().unwrap()).unwrap();
    assert_eq!(read, written);
    assert_eq!(read.format_version, 2);
    assert_eq!((read.hardware.major, read.hardware.minor), (68, 8));
    assert_eq!(read.firmware, firmware(1, 2, 73));
    assert_eq!(read.blocks.len(), 2);

    let b0 = &read.blocks[0];
    assert_eq!((b0.sensor_id, b0.range, b0.quality), (LSM6DSV_ACCEL, 0, 0));
    assert_eq!(b0.data.len(), IMU_BYTES);
    assert!(b0.is_default());
    let c0 = b0.imu().unwrap();
    assert_eq!(c0.bias, [0.0; 3]);
    assert_eq!(c0.sensitivity[0] as f64, 1671.6658935546875);
    assert_eq!(c0.alignment, IDENTITY);

    let b1 = &read.blocks[1];
    assert_eq!(b1.range, 3);
    assert!(!b1.is_default());
    assert_eq!(b1.time_s.to_le_bytes(), [1, 2, 3, 4, 5, 6, 7, 8]);
    let c1 = b1.imu().unwrap();
    assert_eq!(c1.bias, [-1.5, 2.25, -3.75]);
    assert_eq!(c1.sensitivity[0] as f64, 208.9499969482422);
    assert_eq!(c1.alignment, SWAP);
}

/// A sensor's calibration is found by its calibration ID and range; a sensor the blob has no
/// block for has none, and nor does a block whose data is not an inertial sensor's.
#[test]
fn a_sensors_calibration_is_found_by_its_id_and_range() {
    let mut blob = two_blocks();
    assert_eq!(
        blob.imu(LSM6DSV_ACCEL, 3).unwrap().bias,
        [-1.5, 2.25, -3.75]
    );
    assert_eq!(blob.imu(LSM6DSV_ACCEL, 0).unwrap().sensitivity[0], S_2G);
    assert_eq!(blob.imu(LIS2DW12_ACCEL, 0), None);
    assert_eq!(blob.imu(LSM6DSV_ACCEL, 1), None);
    // The first block for a sensor and range is the one taken, as the firmware's lookup takes it;
    // one of another length is passed over.
    blob.blocks.insert(
        0,
        CalibrationBlock {
            data: vec![0; 12],
            ..CalibrationBlock::new(LSM6DSV_ACCEL, 3, &imu([0.0; 3], [1.0; 3], IDENTITY))
        },
    );
    blob.blocks.push(CalibrationBlock::new(
        LSM6DSV_ACCEL,
        3,
        &imu([9.0; 3], [1.0; 3], IDENTITY),
    ));
    let read = CalibrationBlob::parse(&blob.bytes().unwrap()).unwrap();
    assert_eq!(read.blocks[0].imu(), None);
    assert_eq!(
        read.imu(LSM6DSV_ACCEL, 3).unwrap().bias,
        [-1.5, 2.25, -3.75]
    );
}

/// The quality is the range byte's bits 7-6 (the doc, §2.2.1): range 3 of quality 3 (good) is
/// 0xC3, read back as range 3 and quality 3, and found at range 3.
#[test]
fn the_quality_is_packed_in_the_range_bytes_top_two_bits_apart_from_the_range() {
    let mut blob = two_blocks();
    blob.blocks[1].quality = 3;
    let bytes = blob.bytes().unwrap();
    // The second block's range byte: after the header (12) and the first block (12 + 60).
    assert_eq!(bytes[12 + 72 + 2], 0xC3);
    let read = CalibrationBlob::parse(&bytes).unwrap();
    assert_eq!((read.blocks[1].range, read.blocks[1].quality), (3, 3));
    assert_eq!(
        read.imu(LSM6DSV_ACCEL, 3).unwrap().bias,
        [-1.5, 2.25, -3.75]
    );
    // Quality 1 (poor) on range 0, and each held to its bits.
    blob.blocks[0].quality = 1;
    blob.blocks[1].range = 0x43;
    blob.blocks[1].quality = 6;
    let bytes = blob.bytes().unwrap();
    assert_eq!((bytes[12 + 2], bytes[12 + 72 + 2]), (0x40, 0x83));
}

/// A blob read is written back with its own format version, an older firmware's 1 among them, as
/// the firmware loads only its own and seeds over any other (the doc, §10); a seed is version 2.
#[test]
fn a_blob_keeps_its_format_version_and_a_seed_is_version_2() {
    let mut blob = two_blocks();
    blob.format_version = 1;
    let bytes = blob.bytes().unwrap();
    assert_eq!(bytes[2], 1);
    assert_eq!(CalibrationBlob::parse(&bytes).unwrap().format_version, 1);
    assert_eq!(FORMAT_VERSION, 2);
    let seed = CalibrationBlob::seed(board(68, 9), firmware(2, 0, 4));
    assert_eq!(seed.bytes().unwrap()[2], 2);
}

/// The bytes, every one a literal from the doc's §2: the header (length less 2, version, board,
/// firmware with its 16-bit patch, block count, reserved), each block's header (its 16-bit ID, its
/// range, its data's length, its 8 time bytes) and its data, every float32 LSB first.
#[test]
fn the_bytes_are_laid_out_as_the_firmware_lays_them_out() {
    let bytes = two_blocks().bytes().unwrap();
    assert_eq!(bytes.len(), 12 + 2 * (12 + 60));
    // The header: 154, version 2, SR68-8, v1.02.073, 2 blocks, reserved 0.
    assert_eq!(&bytes[..12], &[154, 0, 2, 68, 8, 1, 2, 73, 0, 2, 0, 0]);
    // The first block: ID 37, range 0, 60 bytes, a default (time 0).
    assert_eq!(&bytes[12..24], &[37, 0, 0, 60, 0, 0, 0, 0, 0, 0, 0, 0]);
    let one = [0x00, 0x00, 0x80, 0x3F];
    let s_2g = [0x4F, 0xF5, 0xD0, 0x44];
    let mut data = vec![0; 12];
    for _ in 0..3 {
        data.extend_from_slice(&s_2g);
    }
    for row in 0..3 {
        for col in 0..3 {
            data.extend_from_slice(if row == col { &one } else { &[0; 4] });
        }
    }
    assert_eq!(&bytes[24..84], &data[..]);
    // The second: ID 37, range 3, 60 bytes, time bytes 1 to 8; bias -1.5, 2.25 and -3.75,
    // sensitivity 208.95, and the rows 0 0 1, 1 0 0, 0 1 0.
    assert_eq!(&bytes[84..96], &[37, 0, 3, 60, 1, 2, 3, 4, 5, 6, 7, 8]);
    let mut data = vec![
        0x00, 0x00, 0xC0, 0xBF, 0x00, 0x00, 0x10, 0x40, 0x00, 0x00, 0x70, 0xC0,
    ];
    for _ in 0..3 {
        data.extend_from_slice(&[0x33, 0xF3, 0x50, 0x43]);
    }
    for row in [[0, 0, 1], [1, 0, 0], [0, 1, 0]] {
        for v in row {
            data.extend_from_slice(if v == 1 { &one } else { &[0; 4] });
        }
    }
    assert_eq!(&bytes[96..156], &data[..]);
}

/// The CRC is CRC-16/CCITT (0xFFFF, 0x1021, no final XOR) over every byte of the blob
/// (AsmCalib_getCrc16; the doc, §6): "123456789" gives 0x29B1, and these two blocks 0xE490. A
/// byte changed changes it.
#[test]
fn the_crc_is_crc16_ccitt_over_the_whole_blob() {
    assert_eq!(crc(b"123456789"), 0x29B1);
    let bytes = two_blocks().bytes().unwrap();
    assert_eq!(crc(&bytes), 0xE490);
    let mut changed = bytes.clone();
    changed[12 + 12] ^= 0xFF;
    assert_ne!(crc(&changed), 0xE490);
    let mut last = bytes;
    *last.last_mut().unwrap() ^= 0x01;
    assert_ne!(crc(&last), 0xE490);
}

/// A blob shorter than its header, whose length field is not its length less 2, whose blocks run
/// past its end, or with bytes after its last block, is refused.
#[test]
fn a_malformed_blob_is_refused() {
    let short = CalibrationBlob::parse(&[0; 4]).unwrap_err();
    assert!(short.contains("at least 12 bytes"), "{}", short);

    let bytes = two_blocks().bytes().unwrap();
    let cut = CalibrationBlob::parse(&bytes[..bytes.len() - 1]).unwrap_err();
    assert!(cut.contains("length field"), "{}", cut);

    // Three blocks counted where two are held.
    let mut counted = bytes.clone();
    counted[9] = 3;
    let more = CalibrationBlob::parse(&counted).unwrap_err();
    assert!(more.contains("block 2 of 3 starts past"), "{}", more);

    // The last block's data said to be longer than the blob holds.
    let mut long = bytes.clone();
    long[84 + 3] = 61;
    let past = CalibrationBlob::parse(&long).unwrap_err();
    assert!(past.contains("block 1 of 2's data runs past"), "{}", past);

    // One block counted where two are held: the second's bytes follow the last.
    let mut one = bytes.clone();
    one[9] = 1;
    let after = CalibrationBlob::parse(&one).unwrap_err();
    assert!(after.contains("end at byte 84"), "{}", after);

    // The header alone, of no blocks, is a blob.
    let empty = CalibrationBlob::parse(&[10, 0, 2, 61, 5, 2, 0, 4, 0, 0, 0, 0]).unwrap();
    assert!(empty.blocks.is_empty());
}

/// What the fields cannot hold is not written: a block's data over 255 bytes, more than 255
/// blocks.
#[test]
fn what_the_fields_cannot_hold_is_not_written() {
    let mut blob = two_blocks();
    blob.blocks[1].data = vec![0; 256];
    assert!(blob.bytes().unwrap_err().contains("at most 255 bytes"));
    let mut blob = two_blocks();
    blob.blocks = vec![blob.blocks[0].clone(); 256];
    assert!(blob.bytes().unwrap_err().contains("at most 255 blocks"));
    blob.blocks.truncate(255);
    assert_eq!(blob.bytes().unwrap().len(), 12 + 255 * 72);
}

// --- The math --------------------------------------------------------------------------------------

/// `alignment · K⁻¹ · (raw − bias)` (the doc, §3): with no bias and the identity, each axis over
/// its sensitivity.
#[test]
fn identity_alignment_and_no_bias_divide_by_the_sensitivity() {
    let c = imu([0.0; 3], [10.0, 20.0, 30.0], IDENTITY);
    assert_eq!(c.apply([100.0, 200.0, 300.0]), [10.0, 10.0, 10.0]);
}

/// The bias is taken off before the sensitivity divides.
#[test]
fn the_bias_is_taken_off_before_the_sensitivity_divides() {
    let c = imu([10.0, 20.0, 30.0], [10.0, 20.0, 30.0], IDENTITY);
    assert_eq!(c.apply([110.0, 220.0, 330.0]), [10.0, 10.0, 10.0]);
}

/// The alignment is applied as it is, row by row: rows 0 0 1, 1 0 0, 0 1 0 give Z, X, Y.
#[test]
fn the_alignment_is_applied_row_by_row() {
    let c = imu([0.0; 3], [1.0; 3], SWAP);
    assert_eq!(c.apply([100.0, 200.0, 300.0]), [300.0, 100.0, 200.0]);
}

/// The sensitivity divides each sensor axis before the alignment turns them: 10, 40 and 90 over
/// 10, 20 and 30 are 1, 2 and 3, turned to 3, 1 and 2.
#[test]
fn the_sensitivity_divides_before_the_alignment_turns() {
    let c = imu([0.0; 3], [10.0, 20.0, 30.0], SWAP);
    assert_eq!(c.apply([10.0, 40.0, 90.0]), [3.0, 1.0, 2.0]);
}

// --- The firmware, the time and the seed -------------------------------------------------------------

/// The blob is on firmware from v2.00.004 (the doc, §1).
#[test]
fn the_blob_is_on_firmware_from_v2_00_004() {
    assert_eq!(FIRMWARE_WITH_BLOB, firmware(2, 0, 4));
    for (major, minor, internal, has) in [
        (2, 0, 4, true),
        (2, 0, 5, true),
        (2, 1, 0, true),
        (2, 2, 0, true),
        (2, 0, 3, false),
        (1, 9, 9, false),
        (1, 4, 23, false),
    ] {
        assert_eq!(
            firmware_has_blob(firmware(major, minor, internal)),
            has,
            "v{}.{}.{}",
            major,
            minor,
            internal
        );
    }
}

/// A block's time is seconds since 1970 in 8 bytes, least significant first (the doc, §2.2).
#[test]
fn a_calibration_time_is_seconds_since_1970_lsb_first() {
    let mut blob = two_blocks();
    blob.blocks[0].time_s = 1_750_000_000;
    let bytes = blob.bytes().unwrap();
    let time = &bytes[12 + 4..12 + 12];
    assert_eq!(time, &[0x80, 0xE1, 0x4E, 0x68, 0, 0, 0, 0]);
    assert_eq!(time[0], (1_750_000_000u64 & 0xFF) as u8);
    let read = CalibrationBlob::parse(&bytes).unwrap();
    assert_eq!(read.blocks[0].time_s, 1_750_000_000);
    assert!(!read.blocks[0].is_default());
}

/// A time of 0, its 8 bytes 0, is a default the firmware seeded (the doc, §10).
#[test]
fn a_time_of_0_is_a_seeded_default() {
    let bytes = two_blocks().bytes().unwrap();
    assert_eq!(&bytes[12 + 4..12 + 12], &[0; 8]);
    let read = CalibrationBlob::parse(&bytes).unwrap();
    assert_eq!(read.blocks[0].time_s, 0);
    assert!(read.blocks[0].is_default());
}

/// A second-generation board (SR61-5/6, SR68-9/10) holds the LSM6DSV's accel and gyro, the
/// LIS2DW12 and the LIS2MDL (the doc, §2.3 and §4). The accel and gyro alignments are rotations
/// (determinant 1) and the LIS2MDL's a reflection (-1), its frame being left-handed; each takes the
/// device's Y from the sensor's Z. The board does not record from its LIS2DW12.
#[test]
fn a_second_generation_board_holds_the_lsm6dsv_lis2dw12_and_lis2mdl() {
    for (major, minor) in [(68, 9), (68, 10), (61, 5), (61, 6)] {
        let hardware = board(major, minor);
        assert_eq!(
            calibration_sensors(hardware),
            [LSM6DSV_ACCEL, LSM6DSV_GYRO, LIS2DW12_ACCEL, LIS2MDL_MAG]
        );
        let seed = CalibrationBlob::seed(hardware, firmware(2, 0, 4));
        let alignment = |id: u16| seed.imu(id, 0).unwrap().alignment;
        assert_eq!(det(alignment(LSM6DSV_ACCEL)), 1.0);
        assert_eq!(det(alignment(LSM6DSV_GYRO)), 1.0);
        assert_eq!(det(alignment(LIS2DW12_ACCEL)), 1.0);
        assert_eq!(det(alignment(LIS2MDL_MAG)), -1.0);
        for id in calibration_sensors(hardware) {
            assert_eq!(column(alignment(id), 2), [0.0, 1.0, 0.0], "{}", id);
        }
        let recorded = operational_config::sensors(hardware, firmware(2, 0, 4));
        assert!(recorded.contains(&"accel2") && recorded.contains(&"gyro"));
        assert!(!recorded.contains(&"accel1"));
    }
}

/// A first-generation board holds the LIS2DW12 and the LSM6DS3's accel and gyro, its alignments
/// the transposes of the first-generation calibration document's rotations, all rotations (the
/// doc, §4): the LIS2DW12 on the top face takes the device's Y from its Z, the LSM6DS3 on the
/// bottom face from minus its Z. The LSM6DS3's gyro has 4 ranges, 0 the 250 dps one.
#[test]
fn a_first_generation_board_holds_the_lis2dw12_and_lsm6ds3() {
    for (major, minor) in [(62, 1), (61, 4), (63, 1), (68, 8)] {
        let hardware = board(major, minor);
        assert_eq!(
            calibration_sensors(hardware),
            [LIS2DW12_ACCEL, LSM6DS3_ACCEL, LSM6DS3_GYRO]
        );
    }
    let seed = CalibrationBlob::seed(board(62, 1), firmware(2, 0, 4));
    let alignment = |id: u16| seed.imu(id, 0).unwrap().alignment;
    assert_eq!(
        alignment(LIS2DW12_ACCEL),
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]
    );
    let lsm6ds3 = [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]];
    assert_eq!(alignment(LSM6DS3_ACCEL), lsm6ds3);
    assert_eq!(alignment(LSM6DS3_GYRO), lsm6ds3);
    for id in [LIS2DW12_ACCEL, LSM6DS3_ACCEL, LSM6DS3_GYRO] {
        assert_eq!(det(alignment(id)), 1.0);
    }
    assert_eq!(column(alignment(LIS2DW12_ACCEL), 2), [0.0, 1.0, 0.0]);
    assert_eq!(column(alignment(LSM6DS3_ACCEL), 2), [0.0, -1.0, 0.0]);
    let gyro: Vec<u8> = seed
        .blocks
        .iter()
        .filter(|b| b.sensor_id == LSM6DS3_GYRO)
        .map(|b| b.range)
        .collect();
    assert_eq!(gyro, [0, 1, 2, 3]);
    assert_eq!(
        seed.imu(LSM6DS3_GYRO, 0).unwrap().sensitivity,
        [114.285714286_f64 as f32; 3]
    );
    let recorded = operational_config::sensors(board(62, 1), firmware(2, 0, 4));
    assert!(["accel1", "accel2", "gyro"]
        .iter()
        .all(|s| recorded.contains(s)));
}

/// The seed is the firmware's byte for byte (AsmCalib_seedDefaults; the doc, §4): on an SR68-9 on
/// v2.00.004, 14 blocks (the LSM6DSV's accel at 4 ranges, its gyro at 5, the LIS2DW12 at 4, the
/// LIS2MDL at 1), 1020 bytes, of no bias, the datasheet's sensitivity at the range on each axis and
/// the sensor's alignment, every one a default of unknown quality; on an SR62-1, 12 blocks (the
/// LIS2DW12, the LSM6DS3's accel and gyro, 4 each), 876 bytes. The CRCs are of the bytes built from
/// the doc's tables alone.
#[test]
fn the_seed_is_the_firmwares_byte_for_byte() {
    let seed = CalibrationBlob::seed(board(68, 9), firmware(2, 0, 4));
    let bytes = seed.bytes().unwrap();
    assert_eq!(bytes.len(), 1020);
    assert_eq!(&bytes[..12], &[0xFA, 0x03, 2, 68, 9, 2, 0, 4, 0, 14, 0, 0]);
    assert_eq!(crc(&bytes), 0x12AA);
    assert_eq!(CalibrationBlob::parse(&bytes).unwrap(), seed);
    let blocks: Vec<(u16, u8)> = seed.blocks.iter().map(|b| (b.sensor_id, b.range)).collect();
    let mut want = Vec::new();
    want.extend((0..4).map(|r| (LSM6DSV_ACCEL, r)));
    want.extend((0..5).map(|r| (LSM6DSV_GYRO, r)));
    want.extend((0..4).map(|r| (LIS2DW12_ACCEL, r)));
    want.push((LIS2MDL_MAG, 0));
    assert_eq!(blocks, want);
    assert!(seed
        .blocks
        .iter()
        .all(|b| b.is_default() && b.quality == 0 && b.data.len() == 60));

    // The doc's values, each the float32 nearest it.
    let accel: [f64; 4] = [1671.665922915, 835.832961457, 417.916480729, 208.958240364];
    let gyro: [f64; 5] = [
        228.571428571,
        114.285714286,
        57.142857143,
        28.571428571,
        14.285714286,
    ];
    for (r, s) in accel.into_iter().enumerate() {
        let c = seed.imu(LSM6DSV_ACCEL, r as u8).unwrap();
        assert_eq!((c.bias, c.sensitivity), ([0.0; 3], [s as f32; 3]));
        assert_eq!(
            c.alignment,
            [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]
        );
        let c = seed.imu(LIS2DW12_ACCEL, r as u8).unwrap();
        assert_eq!(c.sensitivity, [s as f32; 3]);
        assert_eq!(
            c.alignment,
            [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]]
        );
    }
    for (r, s) in gyro.into_iter().enumerate() {
        let c = seed.imu(LSM6DSV_GYRO, r as u8).unwrap();
        assert_eq!(c.sensitivity, [s as f32; 3]);
        assert_eq!(
            c.alignment,
            [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]
        );
    }
    let mag = seed.imu(LIS2MDL_MAG, 0).unwrap();
    assert_eq!(mag.sensitivity, [667.0; 3]);
    assert_eq!(
        mag.alignment,
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]
    );

    let seed = CalibrationBlob::seed(board(62, 1), firmware(2, 0, 4));
    let bytes = seed.bytes().unwrap();
    assert_eq!(bytes.len(), 876);
    assert_eq!(&bytes[..12], &[0x6A, 0x03, 2, 62, 1, 2, 0, 4, 0, 12, 0, 0]);
    assert_eq!(crc(&bytes), 0xFAAE);
    let lsm6ds3_gyro: [f64; 4] = [114.285714286, 57.142857143, 28.571428571, 14.285714286];
    for (r, s) in lsm6ds3_gyro.into_iter().enumerate() {
        assert_eq!(
            seed.imu(LSM6DS3_GYRO, r as u8).unwrap().sensitivity,
            [s as f32; 3]
        );
        assert_eq!(
            seed.imu(LSM6DS3_ACCEL, r as u8).unwrap().sensitivity,
            [accel[r] as f32; 3]
        );
    }
}

// --- Applied to the samples ------------------------------------------------------------------------

fn block(id: u8, ticks: u32, data: &[u8]) -> Vec<u8> {
    let mut b = vec![id];
    b.extend_from_slice(&ticks.to_le_bytes()[..3]);
    b.extend_from_slice(data);
    b
}

fn xyz(x: i16, y: i16, z: i16) -> Vec<u8> {
    [x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn values(b: &DataBlock, sample: usize, channels: [&str; 3]) -> [f64; 3] {
    channels.map(|c| b.samples[sample].value(c).unwrap().calibrated)
}

const ACCEL1: [&str; 3] = ["Accel1_X", "Accel1_Y", "Accel1_Z"];
const ACCEL2: [&str; 3] = ["Accel2_X", "Accel2_Y", "Accel2_Z"];
const GYRO: [&str; 3] = ["Gyro_X", "Gyro_Y", "Gyro_Z"];
const MAG: [&str; 3] = ["Mag_X", "Mag_Y", "Mag_Z"];

fn with(calibration: CalibrationBlob) -> DataState {
    let mut state = DataState::new();
    state.set_calibration(Some(calibration));
    state
}

fn blob_of(hardware: HardwareVersion, blocks: Vec<CalibrationBlock>) -> CalibrationBlob {
    CalibrationBlob {
        format_version: FORMAT_VERSION,
        hardware,
        firmware: firmware(2, 0, 4),
        reserved: 0,
        blocks,
    }
}

/// An SR61-4's operational configuration with the LIS2DW12 on at ±8 g.
fn lis2dw12_config() -> OperationalConfig {
    let mut op = vec![0u8; 72];
    op[0] = 0x5A;
    op[1] = 0x98;
    op[5] = 0x30;
    op[6] = 0x20;
    OperationalConfig::new(board(61, 4), firmware(1, 2, 110), &op).unwrap()
}

/// A streamed LIS2DW12 block at ±8 g, with the device's calibration of the identity at ±8 g: each
/// axis is its raw value over the sensitivity, on its own axis, where the default turns them.
#[test]
fn a_device_calibration_at_the_sensors_range_replaces_its_default() {
    let config = lis2dw12_config();
    assert_eq!(DataConfig::of(&config).accel1.unwrap().range, 2);
    let s = 417.916480729_f64 as f32;
    let blob = blob_of(
        board(61, 4),
        vec![CalibrationBlock::new(
            LIS2DW12_ACCEL,
            2,
            &imu([0.0; 3], [s; 3], IDENTITY),
        )],
    );
    let mut payload = block(ACCEL_1, 100, &xyz(1000, -2000, 3000));
    payload.extend_from_slice(&[0, 0]);
    let device = decode_stream_payload(&config, &payload, &mut with(blob)).unwrap();
    let got = values(&device, 0, ACCEL1);
    let s = s as f64;
    assert!(same(got[0], 1000.0 / s) && same(got[1], -2000.0 / s) && same(got[2], 3000.0 / s));
    // The default takes X from Y, Y from Z and Z from X.
    let default = decode_stream_payload(&config, &payload, &mut DataState::new()).unwrap();
    let want = [-2000.0, 3000.0, 1000.0].map(|v| v / 417.916480729);
    for (got, want) in values(&default, 0, ACCEL1).into_iter().zip(want) {
        assert!((got - want).abs() < 1e-12, "{} {}", got, want);
    }
    // Only the calibrated values change: the raw values and the time are the same.
    assert_eq!(device.end_time_ms, default.end_time_ms);
    assert_eq!(device.samples[0].time_ms, default.samples[0].time_ms);
    for c in ACCEL1 {
        assert_eq!(
            device.samples[0].value(c).unwrap().raw,
            default.samples[0].value(c).unwrap().raw
        );
    }
}

/// A sensor at a range the blob has no block for keeps its default calibration, bit for bit: a
/// blob of the LIS2DW12 at ±16 g alone leaves a ±2 g block as the default decodes it, taking X from
/// Y, Y from Z and Z from X (the Java driver's alignment, which the firmware's first-generation
/// seed holds too), not the ±16 g block's identity.
#[test]
fn a_sensor_whose_range_the_blob_lacks_keeps_its_default() {
    let mut config = DataConfig::new(board(68, 8), firmware(1, 2, 73));
    config.accel1 = Some(Lis2dw12 {
        range: 0,
        rate_hz: 50.0,
    });
    let blob = blob_of(
        board(68, 8),
        vec![CalibrationBlock::new(
            LIS2DW12_ACCEL,
            3,
            &imu([0.0; 3], [1.0; 3], IDENTITY),
        )],
    );
    let data = block(ACCEL_1, 0, &xyz(1000, -2000, 3000));
    let device = decode_data_block(&config, &data, 1000.0, &mut with(blob)).unwrap();
    let default = decode_data_block(&config, &data, 1000.0, &mut DataState::new()).unwrap();
    assert_eq!(device, default);
    let got = values(&device, 0, ACCEL1);
    let s = 1671.665922915;
    assert!((got[0] - -2000.0 / s).abs() < 1e-12);
    assert!((got[1] - 3000.0 / s).abs() < 1e-12);
    assert!((got[2] - 1000.0 / s).abs() < 1e-12);
}

/// A logged block's samples take the device's calibration too, the LSM6DS3's each its own: the
/// gyro at 1000 dps its ±1000 dps block (range 2), and the accel at the register's code 1, ±16 g,
/// the block of its full scale (range 3), not the ±4 g block at range 1. The bias comes off,
/// each axis is divided by its own sensitivity, and the alignment turns them. A restart keeps
/// the calibration; none set gives the defaults back.
#[test]
fn a_logged_blocks_samples_take_the_device_calibration() {
    let mut config = DataConfig::new(board(62, 1), firmware(2, 0, 4));
    config.gyro_accel2 = Some(Lsm6ds3 {
        gyro_range: Some(2),
        accel_range: Some(1),
        rate_hz: 52.0,
    });
    let turn = [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]];
    let blob = blob_of(
        board(62, 1),
        vec![
            CalibrationBlock::new(LSM6DS3_ACCEL, 1, &imu([0.0; 3], [1.0; 3], IDENTITY)),
            CalibrationBlock::new(
                LSM6DS3_ACCEL,
                3,
                &imu([10.0, -20.0, 30.0], [200.0, 190.0, 220.0], turn),
            ),
            CalibrationBlock::new(LSM6DS3_GYRO, 2, &imu([0.0; 3], [28.5; 3], IDENTITY)),
        ],
    );
    let mut data = xyz(57, 114, 171);
    data.extend(xyz(410, -400, 250));
    let logged = block(GYRO_ACCEL2, 32768, &data);
    let mut state = with(blob);
    let b = decode_logged_block(&config, &logged, 1000.0, 5000.0, &mut state).unwrap();
    assert_eq!(values(&b, 0, GYRO), [2.0, 4.0, 6.0]);
    // (410 - 10) / 200, (-400 + 20) / 190, (250 - 30) / 220 = 2, -2, 1; turned: -2, -1, -2.
    assert_eq!(values(&b, 0, ACCEL2), [-2.0, -1.0, -2.0]);
    assert_eq!(b.samples[0].time_ms, 6000.0);
    state.restart();
    let again = decode_logged_block(&config, &logged, 1000.0, 5000.0, &mut state).unwrap();
    assert_eq!(values(&again, 0, ACCEL2), [-2.0, -1.0, -2.0]);
    state.set_calibration(None);
    let none = decode_logged_block(&config, &logged, 1000.0, 5000.0, &mut state).unwrap();
    let default =
        decode_logged_block(&config, &logged, 1000.0, 5000.0, &mut DataState::new()).unwrap();
    assert_eq!(none.samples, default.samples);
}

/// The LSM6DSV's three streams each take their own block: the accel at ±4 g its range 1, the gyro
/// at 2000 dps its range 4, the mag its only range, through the LIS2MDL's reflection.
#[test]
fn the_lsm6dsv_streams_each_take_their_own_block() {
    let mut config = DataConfig::new(board(68, 9), firmware(2, 0, 9));
    config.lsm6dsv = Some(Lsm6dsv {
        accel: Some((1, 60.0)),
        gyro: Some((4, 60.0)),
        mag_rate_hz: Some(30.0),
        accel_op_mode: Some(0),
        gyro_op_mode: Some(0),
    });
    let reflection = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
    let blob = blob_of(
        board(68, 9),
        vec![
            CalibrationBlock::new(LSM6DSV_ACCEL, 0, &imu([0.0; 3], [1.0; 3], IDENTITY)),
            CalibrationBlock::new(LSM6DSV_ACCEL, 1, &imu([0.0; 3], [100.0; 3], IDENTITY)),
            CalibrationBlock::new(LSM6DSV_GYRO, 4, &imu([0.0; 3], [10.0; 3], IDENTITY)),
            CalibrationBlock::new(LIS2MDL_MAG, 0, &imu([0.0; 3], [5.0; 3], reflection)),
        ],
    );
    let entry = |tag: u8, x: i16, y: i16, z: i16| {
        let mut e = vec![tag << 3];
        e.extend(xyz(x, y, z));
        e
    };
    let mut fifo = 3u16.to_le_bytes().to_vec();
    fifo.extend(entry(0x02, 100, -200, 300));
    fifo.extend(entry(0x01, 10, -20, 30));
    fifo.extend(entry(0x0E, 5, 10, 15));
    let b = decode_data_block(&config, &block(LSM6DSV, 0, &fifo), 1000.0, &mut with(blob)).unwrap();
    assert_eq!(values(&b, 0, ACCEL2), [1.0, -2.0, 3.0]);
    assert_eq!(values(&b, 1, GYRO), [1.0, -2.0, 3.0]);
    assert_eq!(values(&b, 2, MAG), [1.0, 3.0, 2.0]);
}

/// A blob of the firmware's seed calibrates as the defaults do, to float32's precision, its
/// alignments being the inverses of the driver's that the defaults hold: on a first-generation
/// board the LIS2DW12 and the LSM6DS3 at every range, on a second-generation one the LSM6DSV's
/// accel, gyro and mag at every range.
#[test]
fn a_seeded_blob_calibrates_as_the_defaults_do() {
    let raw = xyz(1234, -5678, 9012);
    let check = |config: &DataConfig, id: u8, data: &[u8], seed: &CalibrationBlob| {
        let b = block(id, 0, data);
        let seeded = decode_data_block(config, &b, 1000.0, &mut with(seed.clone())).unwrap();
        let default = decode_data_block(config, &b, 1000.0, &mut DataState::new()).unwrap();
        assert_eq!(seeded.samples.len(), default.samples.len());
        for (s, d) in seeded.samples.iter().zip(&default.samples) {
            for (sv, dv) in s.values.iter().zip(&d.values) {
                assert_eq!(sv.channel, dv.channel);
                let tolerance = 1e-6 * dv.calibrated.abs().max(1e-3);
                assert!(
                    (sv.calibrated - dv.calibrated).abs() <= tolerance,
                    "{} {} {}",
                    sv.channel,
                    sv.calibrated,
                    dv.calibrated
                );
            }
        }
    };

    let seed = CalibrationBlob::seed(board(61, 4), firmware(2, 0, 4));
    for range in 0..4 {
        let mut config = DataConfig::new(board(61, 4), firmware(2, 0, 4));
        config.accel1 = Some(Lis2dw12 {
            range,
            rate_hz: 50.0,
        });
        config.gyro_accel2 = Some(Lsm6ds3 {
            gyro_range: Some(range),
            accel_range: Some(range),
            rate_hz: 52.0,
        });
        check(&config, ACCEL_1, &raw, &seed);
        check(
            &config,
            GYRO_ACCEL2,
            &[raw.clone(), raw.clone()].concat(),
            &seed,
        );
    }

    let seed = CalibrationBlob::seed(board(68, 9), firmware(2, 0, 4));
    let mut fifo = 3u16.to_le_bytes().to_vec();
    for tag in [0x02u8, 0x01, 0x0E] {
        fifo.push(tag << 3);
        fifo.extend_from_slice(&raw);
    }
    for range in 0..5 {
        let mut config = DataConfig::new(board(68, 9), firmware(2, 0, 4));
        config.lsm6dsv = Some(Lsm6dsv {
            accel: Some((range.min(3), 60.0)),
            gyro: Some((range, 60.0)),
            mag_rate_hz: Some(30.0),
            accel_op_mode: Some(0),
            gyro_op_mode: Some(0),
        });
        check(&config, LSM6DSV, &fifo, &seed);
    }
}

/// Without a calibration, or with one that has no block for the sensor, the samples are those of
/// the defaults, bit for bit: the decoding the conformance vectors hold is unchanged.
#[test]
fn without_a_calibration_or_its_sensor_the_samples_are_unchanged() {
    let config = lis2dw12_config();
    let mut payload = block(ACCEL_1, 100, &xyz(1000, -2000, 3000));
    payload.extend_from_slice(&[0, 0]);
    let default = decode_stream_payload(&config, &payload, &mut DataState::new()).unwrap();
    let mut none = DataState::new();
    none.set_calibration(None);
    assert_eq!(
        decode_stream_payload(&config, &payload, &mut none).unwrap(),
        default
    );
    let other = blob_of(
        board(61, 4),
        vec![CalibrationBlock::new(
            LSM6DS3_ACCEL,
            2,
            &imu([0.0; 3], [1.0; 3], IDENTITY),
        )],
    );
    assert_eq!(
        decode_stream_payload(&config, &payload, &mut with(other)).unwrap(),
        default
    );
}
