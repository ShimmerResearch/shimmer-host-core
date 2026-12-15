//! Pressure cases from the Java driver's own tests that the library's other tests do not already
//! hold: the pressure sensor ID an SD header records (byte 224) and the firmware gate that decides
//! whether it is trusted, and a BMP390 with no coefficients to calibrate by.
//!
//! Checked against the Java driver: SdHeaderPressureSensorId (parse and isSupported), as its
//! API_00022_SdHeaderPressureSensorIdTest states it, and CalibDetailsBmp390
//! (parseCalParamByteArray, calibratePressureSensorData), as its
//! API_00024_Bmp390MissingCoefficientsTest states it. The cases
//! tests/logandstream/sd_data_file_cases.rs
//! (`the_pressure_sensor_is_the_headers_where_the_firmware_records_it_else_the_boards`) and
//! tests/logandstream/pressure_sensor.rs already run are not repeated.
//!
//! Not covered here: SDLog firmware, which wrote something else at byte 224, and hardware other
//! than a Shimmer3 or Shimmer3R; the library refuses both files.

use shimmer_host_core::logandstream::model::{
    DeviceModel, Format, PRESSURE_SENSOR_BMP180, PRESSURE_SENSOR_BMP280, PRESSURE_SENSOR_BMP390,
    PRESSURE_SENSOR_BMP581, SHIMMER_3, SHIMMER_3R,
};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

// --- The SD header's pressure sensor ID (SdHeaderPressureSensorId) ----------------------------

/// The header's sensor bit for the BMP180/BMP280 (byte 5, bit 2), ShimmerObject.SDLogHeader.
const BMPX80: u64 = 1 << 18;

/// The header as LogAndStream writes it, at 51.2 Hz: the hardware, the firmware, the enabled
/// sensors and the expansion board. The calibration blocks (76-181) and bytes 222-224 are 0xFF,
/// never written; everything else is 0.
fn header(hardware: u8, firmware: (u16, u8, u8), sensors: u64, board: [u8; 3]) -> Vec<u8> {
    let mut h = vec![0u8; if hardware == SHIMMER_3R { 384 } else { 256 }];
    h[0..2].copy_from_slice(&640u16.to_le_bytes());
    h[3..8].copy_from_slice(&sensors.to_le_bytes()[..5]);
    h[31] = hardware; // 30-31, big-endian
    h[35] = 3; // LogAndStream; 34-35, big-endian
    h[36..38].copy_from_slice(&firmware.0.to_be_bytes());
    h[38] = firmware.1;
    h[39] = firmware.2;
    h[76..182].fill(0xFF);
    h[214..217].copy_from_slice(&board);
    h[222..225].fill(0xFF);
    if hardware == SHIMMER_3R {
        // A Shimmer3R's header lists its records' channels: pressure, then temperature.
        h[314] = 2;
        h[315..317].copy_from_slice(&[0x1B, 0x1A]);
    }
    h
}

/// A header on `firmware` with `byte_224` recorded, and the sensor and pressure channels the
/// library reads the file with.
fn read_pressure(
    hardware: u8,
    firmware: (u16, u8, u8),
    board: [u8; 3],
    byte_224: u8,
) -> (Option<u8>, Vec<&'static str>) {
    // A Shimmer3's header gives its sensors by bit, a Shimmer3R's by its channel list.
    let sensors = if hardware == SHIMMER_3 { BMPX80 } else { 0 };
    let mut h = header(hardware, firmware, sensors, board);
    h[224] = byte_224;
    // Temperature and pressure: 2 and 3 bytes on a Shimmer3, 3 and 3 on a Shimmer3R.
    let fields = vec![0x12; if hardware == SHIMMER_3 { 5 } else { 6 }];
    let record = [&[100, 0, 0][..], &fields].concat();
    let mut sd = SdDataFile::new();
    let mut events = sd.receive(&[h, record].concat());
    events.extend(sd.finish());
    assert!(
        !events.iter().any(|e| matches!(e, Event::Error(_))),
        "{:?}",
        events
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Sample(_)))
            .count(),
        1
    );
    let names = sd
        .channels()
        .iter()
        .filter(|c| c.format == Format::Calibrated)
        .map(|c| c.name)
        .filter(|n| n.starts_with("Pressure") || n.starts_with("Temperature"))
        .collect();
    (sd.model().pressure_sensor(), names)
}

/// The channels a file decodes for `sensor`. With none to calibrate, they keep the platform's
/// default names, uncalibrated: a Shimmer3R's the BMP390's, a Shimmer3's the BMP180's.
fn pressure_channels(hardware: u8, sensor: Option<u8>) -> Vec<&'static str> {
    match sensor {
        Some(PRESSURE_SENSOR_BMP180) => vec!["Pressure_BMP180", "Temperature_BMP180"],
        Some(PRESSURE_SENSOR_BMP280) => vec!["Pressure_BMP280", "Temperature_BMP280"],
        Some(PRESSURE_SENSOR_BMP390) => vec!["Pressure_BMP390", "Temperature_BMP390"],
        Some(PRESSURE_SENSOR_BMP581) => vec!["Pressure_BMP581", "Temperature_BMP581"],
        None if hardware == SHIMMER_3R => vec!["Pressure_BMP390", "Temperature_BMP390"],
        _ => vec!["Pressure_BMP180", "Temperature_BMP180"],
    }
}

/// A Shimmer3's newer and older IMU generations, by SR31's revision: a BMP280 or a BMP180 by the
/// board. A Shimmer3R's GSR+ board SR48-8-1, which carries a BMP390.
const NEWER: [u8; 3] = [31, 6, 0];
const OLDER: [u8; 3] = [31, 5, 0];
const SR48_8_1: [u8; 3] = [48, 8, 1];

/// A case: the hardware, its LogAndStream release, its board, the header's byte 224, and the
/// sensor the library should take the file's pressure channels for.
type Case = (u8, (u16, u8, u8), [u8; 3], u8, Option<u8>);

/// Bit 7 of the ID says the firmware inferred the sensor from the board rather than asked it; the
/// sensor is bits 0-6, a BMP390 as much as a BMP581. An ID for a sensor the other platform
/// carries is no sensor of this one's, and pressure is left uncalibrated: a BMP180 on a Shimmer3R
/// as a BMP390 on a Shimmer3.
#[test]
fn an_inferred_id_names_its_sensor_and_an_id_of_the_other_platforms_sensor_names_none() {
    let cases: [Case; 3] = [
        (
            SHIMMER_3R,
            (1, 1, 18),
            [48, 8, 2],
            0x82,
            Some(PRESSURE_SENSOR_BMP390),
        ),
        (SHIMMER_3R, (1, 1, 18), [48, 8, 2], 0x00, None),
        (SHIMMER_3, (1, 1, 6), NEWER, 0x02, None),
    ];
    for (hardware, firmware, board, byte_224, expected) in cases {
        let case = format!(
            "hardware {}, v{:?}, byte 224 0x{:02X}",
            hardware, firmware, byte_224
        );
        let (sensor, names) = read_pressure(hardware, firmware, board, byte_224);
        assert_eq!(sensor, expected, "{}", case);
        assert_eq!(names, pressure_channels(hardware, expected), "{}", case);
    }
}

/// The ID is trusted from LogAndStream v1.01.018 on a Shimmer3R and v1.01.006 on a Shimmer3. The
/// version numbers overlap, so the gate checks the hardware: a Shimmer3R on any of v1.01.006 to
/// v1.01.017 passes the Shimmer3's line but not its own, and its board decides. Major, then
/// minor, then internal: v1.00.099 is below both lines and v1.02.000 above them. Below the line
/// even "not fitted" (0xFE) is not read, and the board decides.
#[test]
fn the_id_is_trusted_from_each_platforms_own_release_whatever_the_other_platforms_line() {
    let bmp390 = Some(PRESSURE_SENSOR_BMP390);
    let mut cases: Vec<Case> = (6..=17)
        .map(|internal| (SHIMMER_3R, (1, 1, internal), SR48_8_1, 0x03, bmp390))
        .collect();
    cases.extend([
        (SHIMMER_3R, (1, 0, 99), SR48_8_1, 0x03, bmp390),
        (
            SHIMMER_3,
            (1, 2, 0),
            OLDER,
            0x01,
            Some(PRESSURE_SENSOR_BMP280),
        ),
        (
            SHIMMER_3,
            (1, 1, 5),
            NEWER,
            0xFE,
            Some(PRESSURE_SENSOR_BMP280),
        ),
        (
            SHIMMER_3,
            (1, 1, 5),
            OLDER,
            0xFE,
            Some(PRESSURE_SENSOR_BMP180),
        ),
    ]);
    for (hardware, firmware, board, byte_224, expected) in cases {
        let case = format!(
            "hardware {}, v{:?}, SR{:?}, byte 224 0x{:02X}",
            hardware, firmware, board, byte_224
        );
        let (sensor, names) = read_pressure(hardware, firmware, board, byte_224);
        assert_eq!(sensor, expected, "{}", case);
        assert_eq!(names, pressure_channels(hardware, expected), "{}", case);
    }
}

// --- A BMP390 without coefficients (CalibDetailsBmp390) ----------------------------------------

/// The BMP390 trim block the Java's tests use (CalibDetailsBmp390.main).
const BMP390_BLOCK: [u8; 21] = [
    0xE7, 0x6B, 0xF0, 0x4A, 0xF9, 0xAB, 0x1C, 0x9B, 0x15, 0x06, 0x01, 0xD2, 0x49, 0x18, 0x5F, 0x03,
    0xFA, 0x3A, 0x0F, 0x07, 0xF5,
];

/// A Shimmer3R on LogAndStream v1.01.006 with a GSR+ board that carries a BMP390 (SR48-8-1),
/// streaming its pressure and temperature at 51.2 Hz.
fn shimmer3r_streaming_bmp390() -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3R);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 6]);
    m.apply_expansion_board(&SR48_8_1);
    m.apply_config_bytes(&[0; 384]);
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0x1B, 0x1A]);
    m.prepare_for_streaming();
    m
}

/// One packet's calibrated pressure (kPa) and temperature (deg C).
fn bmp390_pair(m: &mut DeviceModel) -> (f64, f64) {
    let s = m.decode(&[0, 0, 0, 0x00, 0x0D, 0x64, 0x00, 0xBA, 0x7F], 0);
    let cal = |name| s.values[m.channel_index(name, Format::Calibrated).unwrap()];
    (cal("Pressure_BMP390"), cal("Temperature_BMP390"))
}

/// PRESSURE_CALIBRATION_COEFFICIENTS_RESPONSE for a BMP390 (sensor ID 2) with `block`.
fn reply(block: &[u8]) -> Vec<u8> {
    [&[PRESSURE_SENSOR_BMP390][..], block].concat()
}

/// A stream can sample before the coefficients reply arrives. With no coefficients the Java
/// reports pressure and temperature as not calibrated (NaN) rather than failing, and so does the
/// library.
#[test]
fn a_bmp390_sampled_before_any_coefficients_reads_not_a_number() {
    let mut m = shimmer3r_streaming_bmp390();
    let (kpa, celsius) = bmp390_pair(&mut m);
    assert!(kpa.is_nan() && celsius.is_nan(), "{} {}", kpa, celsius);
}

/// A blank block (all 0x00 or all 0xFF) is skipped, so it does not erase coefficients already
/// read: the sensor goes on calibrating as before.
#[test]
fn a_blank_block_after_a_good_one_leaves_the_good_ones_coefficients_in_use() {
    for blank in [0x00, 0xFF] {
        let mut m = shimmer3r_streaming_bmp390();
        assert_eq!(m.apply_pressure_coefficients(&reply(&BMP390_BLOCK)), None);
        let before = bmp390_pair(&mut m);
        assert!(before.0.is_finite() && before.1.is_finite(), "{:?}", before);

        assert_eq!(m.apply_pressure_coefficients(&reply(&[blank; 21])), None);
        assert_eq!(bmp390_pair(&mut m), before, "{:#04x}", blank);
    }
}
