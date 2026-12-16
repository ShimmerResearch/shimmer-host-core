//! The configuration bytes (InfoMem) as the library reads them: where the handshake reads them
//! from, when they count as never written, and the fields the decode depends on (the ranges, the
//! derived sensors, the ExG registers, the TCXO and the four calibration blocks), on configuration
//! bytes built here byte by byte. The reference is the Java driver's
//! ShimmerObject.configBytesParse and the sensor classes' configBytesParse, over the layout
//! ConfigByteLayoutShimmer3 gives the firmware here (Shimmer3 from LogAndStream v1.01.003, and
//! Shimmer3R): flat addresses from 0, the derived sensors at 31-33 then 118-122,
//! and the calibration blocks at 34, 55, 76 and 97.
//!
//! One case holds the Java driver's behaviour where the library differs, and is ignored until the
//! library follows it: all eight derived-sensor bytes are read, not the first four.
//!
//! Not covered here, as the library does not read them: the enabled-sensor bits, the expansion
//! power, the baud rate, the names, the trial and SD settings, the MAC address, and the sync nodes
//! (SD sync is not supported). The high-g accel's and alternative mag's calibration blocks (133,
//! 154), and the pressure resolution a BMP180 uses, are in
//! tests/logandstream/java_driver_sensor_decode.rs. Editing fields other than the sampling rate is
//! the host's (tests/logandstream/configuration_sampling_rate.rs and
//! tests/logandstream/config_write.rs for the sampling rate). Older layouts, of SDLog and BtStream,
//! belong to firmware the library refuses; LogAndStream's earlier ones (at 0x1800, three
//! derived-sensor bytes) are in tests/logandstream/older_firmware_ladder.rs and
//! tests/logandstream/older_firmware_handshake.rs.

use crate::common;

use common::Traced;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::kinematic::INFOMEM;
use shimmer_host_core::logandstream::model::{
    DeviceModel, SENSOR_ANALOG_ACCEL, SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LIS2MDL_MAG,
    SENSOR_LSM303_ACCEL, SENSOR_LSM303_MAG, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO,
    SENSOR_MPU9X50_GYRO, SHIMMER_3, SHIMMER_3R,
};
use shimmer_host_core::logandstream::protocol::SETTLE_MS;

const T0: u64 = 1790960000000;
const SIZE: usize = 384;
/// The supported firmware the cases run: the first Shimmer3 release the library takes, and the
/// recorded Shimmer3R's.
const SHIMMER3_FIRMWARE: (u8, u8, u8) = (1, 1, 3);
const SHIMMER3R_FIRMWARE: (u8, u8, u8) = (1, 1, 16);

fn firmware(hardware: u8) -> (u8, u8, u8) {
    if hardware == SHIMMER_3R {
        SHIMMER3R_FIRMWARE
    } else {
        SHIMMER3_FIRMWARE
    }
}

/// A device with its identity read: the hardware, its LogAndStream release and the board.
fn device(hardware: u8, board: [u8; 3]) -> DeviceModel {
    let (major, minor, internal) = firmware(hardware);
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    m.apply_firmware_version(&[3, 0, major, 0, minor, internal]);
    m.apply_expansion_board(&board);
    m
}

/// Each platform with a board it ships with.
fn platforms() -> [(u8, [u8; 3]); 2] {
    [(SHIMMER_3, [48, 3, 0]), (SHIMMER_3R, [48, 8, 1])]
}

/// Configuration bytes written once (the divider is not 0xFF), every other byte 0.
fn written() -> Vec<u8> {
    let mut c = vec![0u8; SIZE];
    c[0..2].copy_from_slice(&64u16.to_le_bytes()); // 512 Hz
    c[2] = 1; // buffer size
    c
}

/// A 21-byte calibration block: the offsets and a sensitivity per axis as big-endian i16, then
/// the alignment as nine i8 / 100, here the identity.
fn block(offset: [i16; 3], sensitivity: i16) -> Vec<u8> {
    let mut b: Vec<u8> = offset
        .iter()
        .chain(&[sensitivity; 3])
        .flat_map(|v| v.to_be_bytes())
        .collect();
    b.extend([100, 0, 0, 0, 100, 0, 0, 0, 100]);
    b
}

/// A reply with the one-byte checksum the handshake turns on.
fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

// --- Where the configuration is read from --------------------------------------------------------

/// Takes a device through the handshake to its configuration reads, answers each with its chunk
/// of `config`, and returns the reads.
fn configuration_reads(
    p: &mut Traced,
    hardware: u8,
    board: [u8; 3],
    config: &[u8],
) -> Vec<Vec<u8>> {
    let (major, minor, internal) = firmware(hardware);
    let mut t = T0;
    assert!(p.connect(t).writes.is_empty());
    t += SETTLE_MS;
    assert_eq!(p.tick(t).writes, vec![vec![0x3F]], "GET_SHIMMER_VERSION");
    t += 10;
    assert_eq!(
        p.receive(&[0xFF, 0x25, hardware], t).writes,
        vec![vec![0x2E]],
        "GET_FW_VERSION"
    );
    t += 10;
    let reply = [0xFF, 0x2F, 0x03, 0x00, major, 0x00, minor, internal];
    assert_eq!(
        p.receive(&reply, t).writes,
        vec![vec![0x66, 0x03, 0x00]],
        "GET_DAUGHTER_CARD_ID"
    );
    t += 10;
    let reply = [0xFF, 0x65, 0x03, board[0], board[1], board[2]];
    assert_eq!(
        p.receive(&reply, t).writes,
        vec![vec![0x8B, 0x01]],
        "SET_CRC"
    );
    t += 10;
    // Both releases have SET_FEATURE, and neither the log-start NACK: the opt-in is refused.
    assert_eq!(
        p.receive(&framed(vec![0xFF]), t).writes,
        vec![vec![0xB7, 0x04, 0x01]],
        "SET_FEATURE"
    );
    t += 10;
    let mut out = p.receive(&framed(vec![0xFE]), t);
    let mut reads = Vec::new();
    for chunk in config.chunks(128) {
        let read = out.writes[0].clone();
        assert_eq!(read[0], 0x8E, "GET_INFOMEM");
        reads.push(read);
        let mut reply = vec![0xFF, 0x8D, chunk.len() as u8];
        reply.extend_from_slice(chunk);
        t += 10;
        out = p.receive(&framed(reply), t);
    }
    reads
}

/// Every firmware the library supports keeps its configuration at flat addresses from 0, 384
/// bytes: the handshake reads it as three 128-byte chunks, at 0, 128 and 256, and puts them
/// together in that order. (Older firmware addressed it from the MSP430's 0x1800.)
#[test]
fn the_configuration_is_read_from_address_zero_in_three_128_byte_chunks_on_both_platforms() {
    let config: Vec<u8> = (0..SIZE).map(|i| (i % 251) as u8).collect();
    for (hardware, board) in platforms() {
        let mut p = Traced::untraced();

        let reads = configuration_reads(&mut p, hardware, board, &config);

        assert_eq!(
            reads,
            vec![
                vec![0x8E, 0x80, 0x00, 0x00],
                vec![0x8E, 0x80, 0x80, 0x00],
                vec![0x8E, 0x80, 0x00, 0x01],
            ],
            "hardware {}",
            hardware
        );
        assert_eq!(p.model().config, config, "hardware {}", hardware);
    }
}

// --- What is read -------------------------------------------------------------------------------

/// Configuration bytes whose first six bytes are all 0xFF were never written
/// (ConfigByteLayout.checkConfigBytesValid): none of their fields is read, here the GSR range, the
/// derived sensors and the low-noise accel's calibration block. Any of the six bytes otherwise,
/// and they are read.
#[test]
fn configuration_bytes_that_start_with_six_0xff_were_never_written_and_are_not_read() {
    let mut blank = vec![0xFFu8; SIZE];
    blank[9] = 2 << 1; // GSR range 2
    blank[31..34].copy_from_slice(&[0x07, 0x00, 0x00]);
    blank[118..123].fill(0x00);
    blank[34..55].copy_from_slice(&block([1, 2, 3], 100));
    let mut written = blank.clone();
    written[5] = 0x00;

    let mut m = device(SHIMMER_3R, [48, 8, 1]);
    m.apply_config_bytes(&blank);
    assert_eq!(m.gsr_range, 0, "the default, untouched");
    assert_eq!(m.derived_sensors, 0);
    let accel = m.calibration(SENSOR_LSM6DSV_ACCEL_LN, 0).unwrap();
    assert_eq!(accel.current_offset, None, "the default calibration");

    let mut m = device(SHIMMER_3R, [48, 8, 1]);
    m.apply_config_bytes(&written);
    assert_eq!(m.gsr_range, 2);
    assert_eq!(m.derived_sensors, 0x07);
    let accel = m.calibration(SENSOR_LSM6DSV_ACCEL_LN, 0).unwrap();
    assert_eq!(accel.current_offset, Some([1.0, 2.0, 3.0]));
}

/// The GSR range is bits 1-3 of config setup byte 3 (9), the derived sensors start at 31 (read
/// only when bytes 31 and 32 are not 0xFF), and each ExG chip's ten registers run whole, CONFIG1
/// first: chip 1 at 10-19, chip 2 at 20-29. Bit 0 of byte 9, the expansion power, and the baud
/// rate at 30 are not read.
#[test]
fn the_gsr_range_derived_sensors_and_exg_registers_are_read_where_the_firmware_keeps_them() {
    let mut config = written();
    config[3..6].copy_from_slice(&[0xE0, 0x20, 0x01]); // enabled sensors
    config[9] = 2 << 1 | 1; // GSR range 2, expansion power on
    for i in 0..10 {
        config[10 + i] = 0xA0 + i as u8;
        config[20 + i] = 0xB0 + i as u8;
    }
    config[30] = 0x09; // baud rate
    config[31..34].copy_from_slice(&[0x07, 0x00, 0x00]);

    for (hardware, board) in platforms() {
        let mut m = device(hardware, board);
        m.apply_config_bytes(&config);

        let what = format!("hardware {}", hardware);
        assert_eq!(m.gsr_range, 2, "{}", what);
        assert_eq!(m.derived_sensors, 0x07, "{}", what);
        assert_eq!(
            m.exg_chips[0].registers,
            [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9],
            "{}",
            what
        );
        assert_eq!(
            m.exg_chips[1].registers,
            [0xB0, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9],
            "{}",
            what
        );
    }

    // Byte 32 at 0xFF: no derived sensors, whatever byte 31 holds.
    config[32] = 0xFF;
    let mut m = device(SHIMMER_3, [48, 3, 0]);
    m.apply_config_bytes(&config);
    assert_eq!(m.derived_sensors, 0);
}

/// An inquiry for a Shimmer3 with no channels, at `divider`.
fn shimmer3_inquiry(divider: u16) -> Vec<u8> {
    let [lo, hi] = divider.to_le_bytes();
    vec![lo, hi, 0x00, 0x00, 0x00, 0x00, 0, 0x01]
}

/// The sampling rate is the sampling clock over the stored divider: 640 is 51.2 Hz and 320 is
/// 102.4 Hz on the 32768 Hz clock. A divider of 0 is an infinite rate, as the Java's
/// convertSamplingRateBytesToFreq divides it, not no rate.
#[test]
fn the_sampling_rate_is_the_32768_hz_clock_over_the_stored_divider() {
    for (divider, rate) in [(640, 51.2), (320, 102.4), (64, 512.0), (0, f64::INFINITY)] {
        let mut m = device(SHIMMER_3, [48, 3, 0]);
        m.apply_config_bytes(&written());
        m.apply_inquiry(&shimmer3_inquiry(divider));
        assert_eq!(m.sampling_rate, rate, "divider {}", divider);
    }
}

/// Experiment config byte 1 (218), bit 4: the device samples on its TCXO, 16.369 MHz / 64, or
/// 20 MHz / 64 on an SR47-1-1 board (ShimmerObject.getSamplingClockFreq), and the divider counts
/// that clock's ticks. Bit 7, single-touch start, is not read.
#[test]
fn the_tcxo_bit_puts_the_sampling_rate_on_the_tcxo_clock() {
    for (board, experiment_config_1, clock) in [
        ([48, 3, 0], 0x80, 32768.0),
        ([48, 3, 0], 0x90, 255765.625),
        ([47, 1, 1], 0x90, 312500.0),
    ] {
        let mut config = written();
        config[218] = experiment_config_1;
        let mut m = device(SHIMMER_3, board);
        m.apply_config_bytes(&config);
        m.apply_inquiry(&shimmer3_inquiry(64));
        assert_eq!(
            m.sampling_rate,
            clock / 64.0,
            "board {:?}, byte 218 0x{:02X}",
            board,
            experiment_config_1
        );
    }
}

/// The gyro range is bits 0-1 of config setup byte 2 (8). The Shimmer3R's LSM6DSV has six ranges,
/// the third bit in bit 2 of config setup byte 4 (130), and its low-noise accel's range is bits 6-7
/// of config setup byte 3 (9) (SensorLSM6DSV.configBytesParse). On a Shimmer3 byte 130 holds the
/// MPU9150's MPL settings, and its gyro range is the two bits alone (SensorMPU9X50).
#[test]
fn the_shimmer3r_gyro_range_takes_its_third_bit_from_config_setup_byte_4_and_a_shimmer3_s_does_not()
{
    let mut config = written();
    config[8] = 3 << 5 | 5 << 2 | 1; // mag range 3, mag rate 5, gyro range bits 0-1: 1
    config[9] = 2 << 6 | 1 << 4 | 4 << 1 | 1; // accel range 2, pressure, GSR range 4, power
    config[130] = 0b1011_1111; // bit 2, the gyro range's third bit, among others

    let mut m = device(SHIMMER_3R, [48, 8, 1]);
    m.apply_config_bytes(&config);
    assert_eq!(m.gyro_range, 5);
    assert_eq!(m.accel_range, 2);

    let mut m = device(SHIMMER_3, [48, 3, 0]);
    m.apply_config_bytes(&config);
    assert_eq!(m.gyro_range, 1);

    config[130] = 0b1011_1011;
    let mut m = device(SHIMMER_3R, [48, 8, 1]);
    m.apply_config_bytes(&config);
    assert_eq!(m.gyro_range, 1);
}

/// The four calibration blocks, 21 bytes each, calibrate their own sensors at the range the
/// configuration sets: low-noise accel from 34, gyro from 55, mag from 76 and wide-range accel
/// from 97 (the Java's idxAnalogAccelCalibration, idxMPU9150GyroCalibration,
/// idxLSM303DLHCMagCalibration and idxLSM303DLHCAccelCalibration), on a Shimmer3 and a Shimmer3R
/// alike. The same sensor at another range keeps its defaults.
#[test]
fn the_four_calibration_blocks_each_calibrate_their_own_sensor_at_its_range() {
    let mut config = written();
    config[6] = 3 << 2; // wide-range accel range 3
    config[8] = 2; // gyro range 2
    config[9] = 1 << 6; // the Shimmer3R's low-noise accel range 1
    config[34..55].copy_from_slice(&block([1, 2, 3], 100));
    config[55..76].copy_from_slice(&block([4, 5, 6], 6550));
    config[76..97].copy_from_slice(&block([7, 8, 9], 600));
    config[97..118].copy_from_slice(&block([10, 11, 12], 800));

    for (hardware, board, sensors) in [
        (
            SHIMMER_3,
            [48, 3, 0],
            [
                (SENSOR_ANALOG_ACCEL, 0, None),
                (SENSOR_MPU9X50_GYRO, 2, Some(1)),
                (SENSOR_LSM303_MAG, 0, None),
                (SENSOR_LSM303_ACCEL, 3, Some(0)),
            ],
        ),
        (
            SHIMMER_3R,
            [48, 8, 1],
            [
                (SENSOR_LSM6DSV_ACCEL_LN, 1, Some(0)),
                (SENSOR_LSM6DSV_GYRO, 2, Some(1)),
                (SENSOR_LIS2MDL_MAG, 0, None),
                (SENSOR_LIS2DW12_ACCEL_WR, 3, Some(0)),
            ],
        ),
    ] {
        let mut m = device(hardware, board);
        m.apply_config_bytes(&config);

        let offsets = [
            [1.0, 2.0, 3.0],
            [4.0, 5.0, 6.0],
            [7.0, 8.0, 9.0],
            [10.0, 11.0, 12.0],
        ];
        for ((sensor, range, other_range), offset) in sensors.into_iter().zip(offsets) {
            let what = format!("hardware {}, sensor {} range {}", hardware, sensor, range);
            let c = m.calibration(sensor, range).unwrap();
            assert_eq!(c.current_offset, Some(offset), "{}", what);
            assert_eq!(c.source, INFOMEM, "{}", what);
            if let Some(other) = other_range {
                let c = m.calibration(sensor, other).unwrap();
                assert_eq!(c.current_offset, None, "{}: range {}", what, other);
            }
        }
    }
}

/// Every firmware the library supports keeps eight bytes of derived sensors, 31-33 then 118-122
/// (ConfigByteLayoutShimmer3: idxDerivedSensors3-7 for a Shimmer3R, and for any firmware with
/// ShimmerVerObject.isSupportedEightByteDerivedSensors, LogAndStream v0.7.1 on), and the Java
/// driver reads all eight, up to bit 63 (ShimmerObject.parseEnabledDerivedSensorsForMaps,
/// ShimmerObject.java:5241-5247). The library reads an SD header's eight the same way.
#[test]
fn all_eight_derived_sensor_bytes_are_read() {
    let mut config = written();
    config[31..34].copy_from_slice(&[0x01, 0x02, 0x04]);
    config[118..123].copy_from_slice(&[0x08, 0x10, 0x20, 0x40, 0x80]);
    for (hardware, board) in platforms() {
        let mut m = device(hardware, board);
        m.apply_config_bytes(&config);
        assert_eq!(
            m.derived_sensors, 0x8040_2010_0804_0201,
            "hardware {}",
            hardware
        );
    }
}
