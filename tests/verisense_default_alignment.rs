//! The second generation's default alignment and sensitivities (an SR68-9 Pulse+ and an SR61-5
//! IMU: the LSM6DSV's accel and gyro, and the LIS2MDL behind its sensor hub), ported from the
//! Java driver's own guard of them (ASM_PC_00032_Gen2DefaultAlignment, over
//! `SensorLSM6DSV.APPLIED_ALIGNMENT_LSM6DSV_ACCEL_GYRO`, `APPLIED_ALIGNMENT_LIS2MDL_MAG` and
//! `SENS_MAG`) and checked against the firmware's seed (verisense-firmware:
//! Includes/ASM_common_source/Calibration/asm_calibration.c, SC_LSM6DSV_ALIGN and
//! SC_LIS2MDL_ALIGN; docs/VERISENSE_CALIBRATION.md). The driver, the firmware and the library
//! agree: accel and gyro X, Y, Z from the chip's Y, Z, X, a proper rotation; the mag X, Y, Z from
//! its X, Z, Y, a reflection, as the LIS2MDL's frame is left-handed; the mag at 667 LSB per gauss.
//!
//! Each alignment here is measured, not read: a raw sample along one chip axis at a time is
//! decoded, and the calibrated sample times the sensitivity is that column of the matrix the
//! decoder applies. tests/verisense_data_block.rs holds every decoded LSM6DSV sample to the
//! driver's own output, to the last bit.
//!
//! Two of the Java tests have no counterpart here. The cached inverse product
//! (`getDefaultMatrixMultipliedInverseAMSM`) is the driver's precomputation; the library's
//! decoded values, which come out of its own, are what the tests below assert. The sensor-map
//! rebuild has nothing to port: a configuration here is a value made afresh for each decode, not
//! a map rebuilt in place.

use shimmer_logandstream::verisense::calibration::{
    CalibrationBlob, LIS2MDL_MAG, LSM6DSV_ACCEL, LSM6DSV_GYRO,
};
use shimmer_logandstream::verisense::data_block::{
    decode_data_block, DataBlock, DataConfig, DataState, Lsm6dsv, LSM6DSV,
};
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

type Matrix = [[f64; 3]; 3];

/// The applied accel and gyro alignment, as the driver and the firmware write it.
const ACCEL_GYRO: Matrix = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
/// The applied mag alignment.
const MAG: Matrix = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];

/// The accel's LSB per m/s² at ±2 g to ±16 g (0.061 to 0.488 mg/LSB).
const ACCEL_SENSITIVITY: [f64; 4] = [1671.665922915, 835.832961457, 417.916480729, 208.958240364];
/// The gyro's LSB per deg/s at ±125 to ±2000 dps (4.375 to 70 mdps/LSB).
const GYRO_SENSITIVITY: [f64; 5] = [
    228.571428571,
    114.285714286,
    57.142857143,
    28.571428571,
    14.285714286,
];
/// The mag's LSB per gauss.
const MAG_SENSITIVITY: f64 = 667.0;

const PULSE_PLUS_9: HardwareVersion = HardwareVersion {
    major: 68,
    minor: 9,
};
const IMU_5: HardwareVersion = HardwareVersion {
    major: 61,
    minor: 5,
};

fn firmware() -> FirmwareVersion {
    FirmwareVersion {
        major: 2,
        minor: 0,
        internal: 9,
    }
}

/// The LSM6DSV's FIFO tags.
const TAG_GYRO: u8 = 0x01;
const TAG_ACCEL: u8 = 0x02;
const TAG_MAG: u8 = 0x0E;

/// One of the LSM6DSV's three streams at one range, alone in its block.
#[derive(Clone, Copy)]
enum Stream {
    Accel(u8),
    Gyro(u8),
    Mag,
}

impl Stream {
    fn config(self, hardware: HardwareVersion) -> DataConfig {
        let mut config = DataConfig::new(hardware, firmware());
        config.lsm6dsv = Some(Lsm6dsv {
            accel: match self {
                Stream::Accel(r) => Some((r, 60.0)),
                _ => None,
            },
            gyro: match self {
                Stream::Gyro(r) => Some((r, 60.0)),
                _ => None,
            },
            mag_rate_hz: matches!(self, Stream::Mag).then_some(30.0),
            accel_op_mode: matches!(self, Stream::Accel(_)).then_some(0),
            gyro_op_mode: matches!(self, Stream::Gyro(_)).then_some(0),
        });
        config
    }

    fn tag(self) -> u8 {
        match self {
            Stream::Accel(_) => TAG_ACCEL,
            Stream::Gyro(_) => TAG_GYRO,
            Stream::Mag => TAG_MAG,
        }
    }

    fn channels(self) -> [&'static str; 3] {
        match self {
            Stream::Accel(_) => ["Accel2_X", "Accel2_Y", "Accel2_Z"],
            Stream::Gyro(_) => ["Gyro_X", "Gyro_Y", "Gyro_Z"],
            Stream::Mag => ["Mag_X", "Mag_Y", "Mag_Z"],
        }
    }

    fn sensitivity(self) -> f64 {
        match self {
            Stream::Accel(r) => ACCEL_SENSITIVITY[r as usize],
            Stream::Gyro(r) => GYRO_SENSITIVITY[r as usize],
            Stream::Mag => MAG_SENSITIVITY,
        }
    }

    /// The calibration sensor and range the firmware's blob holds it under.
    fn blob_key(self) -> (u16, u8) {
        match self {
            Stream::Accel(r) => (LSM6DSV_ACCEL, r),
            Stream::Gyro(r) => (LSM6DSV_GYRO, r),
            Stream::Mag => (LIS2MDL_MAG, 0),
        }
    }

    /// Every range of every stream.
    fn all() -> Vec<Stream> {
        let mut all: Vec<Stream> = (0..4).map(Stream::Accel).collect();
        all.extend((0..5).map(Stream::Gyro));
        all.push(Stream::Mag);
        all
    }
}

/// One stream's sample of raw counts, decoded, with the device's calibration blob or without.
fn decode(
    hardware: HardwareVersion,
    stream: Stream,
    raw: [i16; 3],
    blob: Option<CalibrationBlob>,
) -> DataBlock {
    let mut data = 1u16.to_le_bytes().to_vec();
    data.push(stream.tag() << 3);
    for v in raw {
        data.extend_from_slice(&v.to_le_bytes());
    }
    let mut block = vec![LSM6DSV, 0, 0, 0];
    block.extend_from_slice(&data);
    let mut state = DataState::new();
    state.set_calibration(blob);
    decode_data_block(&stream.config(hardware), &block, 1000.0, &mut state).unwrap()
}

fn calibrated(block: &DataBlock, stream: Stream) -> [f64; 3] {
    stream
        .channels()
        .map(|c| block.samples[0].value(c).unwrap().calibrated)
}

const COUNTS: i16 = 1000;

/// The alignment the decoder applies to a stream: column j is what a raw sample of `COUNTS`
/// along chip axis j calibrates to, times the sensitivity over `COUNTS`.
fn applied_alignment(
    hardware: HardwareVersion,
    stream: Stream,
    blob: Option<&CalibrationBlob>,
) -> Matrix {
    let mut m = [[0.0; 3]; 3];
    for j in 0..3 {
        let mut raw = [0; 3];
        raw[j] = COUNTS;
        let v = calibrated(&decode(hardware, stream, raw, blob.cloned()), stream);
        for i in 0..3 {
            m[i][j] = v[i] * stream.sensitivity() / COUNTS as f64;
        }
    }
    m
}

fn assert_matrix(what: &str, expected: &Matrix, actual: &Matrix, tolerance: f64) {
    for i in 0..3 {
        for j in 0..3 {
            assert!(
                (expected[i][j] - actual[i][j]).abs() <= tolerance,
                "{}: row {} is {:?}, not {:?}",
                what,
                i,
                actual[i],
                expected[i]
            );
        }
    }
}

fn det(m: &Matrix) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn expected(stream: Stream) -> &'static Matrix {
    match stream {
        Stream::Mag => &MAG,
        _ => &ACCEL_GYRO,
    }
}

/// Test_01: an SR68-9 Pulse+ applies the second generation's alignment by default, with no blob,
/// at every range of the accel and the gyro, and to the mag.
#[test]
fn a_pulse_plus_sr68_9_applies_the_second_generations_alignment_by_default() {
    for stream in Stream::all() {
        let what = format!("SR68-9 {:?}", stream.channels()[0]);
        let m = applied_alignment(PULSE_PLUS_9, stream, None);
        assert_matrix(&what, expected(stream), &m, 1e-9);
    }
}

/// Test_02: an SR61-5 IMU shares the mounting, so the same matrices.
#[test]
fn an_imu_sr61_5_applies_the_same_alignment() {
    for stream in Stream::all() {
        let what = format!("SR61-5 {:?}", stream.channels()[0]);
        let m = applied_alignment(IMU_5, stream, None);
        assert_matrix(&what, expected(stream), &m, 1e-9);
    }
}

/// Test_03: the applied matrices are the values the device console shows, and the firmware seeds
/// the same into a blob: accel and gyro a proper rotation (det +1), the mag a reflection (det -1).
#[test]
fn the_alignments_are_the_firmwares_and_the_consoles_values() {
    assert_eq!(det(&ACCEL_GYRO), 1.0);
    assert_eq!(det(&MAG), -1.0);
    for hardware in [PULSE_PLUS_9, IMU_5] {
        let seed = CalibrationBlob::seed(hardware, firmware());
        for stream in Stream::all() {
            let (id, range) = stream.blob_key();
            let imu = seed.imu(id, range).expect("the firmware seeds it");
            let seeded = imu.alignment.map(|row| row.map(|v| v as f64));
            assert_matrix("the seed's alignment", expected(stream), &seeded, 0.0);
        }
    }
}

/// Test_04: the driver holds the inverse of the alignment it applies, and the firmware's blob
/// the applied form itself. The library's default is the driver's form and its blob the
/// firmware's: a sample calibrated with the seeded blob is the sample calibrated by default, so
/// the two forms are each other's inverse, at every range.
#[test]
fn the_seeded_blob_calibrates_as_the_default_does() {
    let raw = [1234, -2345, 3456];
    for hardware in [PULSE_PLUS_9, IMU_5] {
        let seed = CalibrationBlob::seed(hardware, firmware());
        for stream in Stream::all() {
            let default = calibrated(&decode(hardware, stream, raw, None), stream);
            let seeded = calibrated(&decode(hardware, stream, raw, Some(seed.clone())), stream);
            for i in 0..3 {
                // The blob's sensitivities are float32.
                assert!(
                    (default[i] - seeded[i]).abs() <= 1e-6 * default[i].abs().max(1.0),
                    "{:?} axis {}: {} by default, {} seeded",
                    stream.channels()[i],
                    i,
                    default[i],
                    seeded[i]
                );
            }
            let m = applied_alignment(hardware, stream, Some(&seed));
            assert_matrix("the seeded blob's alignment", expected(stream), &m, 1e-6);
        }
    }
}

/// Test_05: the mag is at the LIS2MDL's 667 LSB per gauss on each axis, in gauss
/// ("local_flux", as the driver gives every Shimmer magnetometer), not 6.67 LSB per µT; the
/// firmware seeds the same.
#[test]
fn the_mag_is_at_667_lsb_per_gauss() {
    let b = decode(PULSE_PLUS_9, Stream::Mag, [667, -1334, 2001], None);
    // Mag X, Y, Z from raw X, Z, Y.
    let v = calibrated(&b, Stream::Mag);
    assert!((v[0] - 1.0).abs() < 1e-12);
    assert!((v[1] - 3.0).abs() < 1e-12);
    assert!((v[2] + 2.0).abs() < 1e-12);
    assert_eq!(b.samples[0].value("Mag_X").unwrap().units, "local_flux");
    let seed = CalibrationBlob::seed(PULSE_PLUS_9, firmware());
    assert_eq!(seed.imu(LIS2MDL_MAG, 0).unwrap().sensitivity, [667.0; 3]);
}

/// Only a second-generation board carries the LSM6DSV (SR61-5 and up, SR68-9 and up;
/// shimmer_boards.c, ShimBrd_isSecondGenDesignForHwVersion), so the alignment needs no other gate.
#[test]
fn the_second_generation_starts_at_sr61_5_and_sr68_9() {
    let board = |major, minor| HardwareVersion { major, minor };
    assert!(board(68, 9).is_second_generation() && board(61, 5).is_second_generation());
    assert!(board(68, 10).is_second_generation() && board(61, 6).is_second_generation());
    assert!(!board(68, 8).is_second_generation() && !board(61, 4).is_second_generation());
}
