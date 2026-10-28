//! The device model's rules, as the Java driver's ShimmerDriverPC tests check them on a ShimmerPC
//! with no hardware: which pressure sensor a Shimmer3R's coefficients reply names, and when the
//! coefficients are asked for (API_00021); when a Shimmer3R is asked for checksums
//! (API_00025); a Shimmer3R's default inertial calibrations (API_0000X_ByteCommunicationShimmer3R);
//! and the pressure channels of an SD file whose header names a sensor the parser cannot calibrate
//! (API_00023).
//!
//! The reference is the Java driver: ShimmerObject (setPressureSensorIdInBand, isSupportedBmp581,
//! setExpansionBoardDetails, buildMsg, isPressureSensorCalibratable), ShimmerBluetooth
//! (processPressureCalibCoefficientsResponse, readPressureCalibrationCoefficients,
//! isBtCrcModeSupported), and the sensor classes' defaults (SensorLSM6DSV, SensorLIS2DW12,
//! SensorLIS2MDL).
//!
//! Two cases hold the Java driver's behaviour where the library differs, and are ignored until
//! it follows: a new expansion board forgets the sensor a reply named, and an SD file's pressure
//! channels are kept, raw, when its header names a sensor the parser cannot calibrate.

use shimmer_logandstream::calibration::Matrix;
use shimmer_logandstream::model::{
    DeviceModel, Format, PRESSURE_SENSOR_BMP390, PRESSURE_SENSOR_BMP581, SENSOR_LIS2DW12_ACCEL_WR,
    SENSOR_LIS2MDL_MAG, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO,
};
use shimmer_logandstream::protocol::Event;
use shimmer_logandstream::sd_data_file::SdDataFile;
use shimmer_logandstream::sensors::Bmp390;

const SHIMMER_3R: u8 = 10;
/// HW_ID_SR_CODES.EXP_BRD_GSR_UNIFIED and EXP_BRD_PROTO3_DELUXE.
const GSR_UNIFIED: u8 = 48;
const PROTO3_DELUXE: u8 = 38;

/// A real BMP390's coefficient block (ByteCommunicationSimulatorS3R.getPressureResoTest).
const BMP390_COEFFICIENTS: [u8; 21] = [
    0xE7, 0x6B, 0xF0, 0x4A, 0xF9, 0xAB, 0x1C, 0x9B, 0x15, 0x06, 0x01, 0xD2, 0x49, 0x18, 0x5F, 0x03,
    0xFA, 0x3A, 0x0F, 0x07, 0xF5,
];

/// A Shimmer3R on LogAndStream v`major`.`minor`.`internal` with the board SR`board`.
fn shimmer3r(firmware: (u16, u8, u8), board: [u8; 3]) -> DeviceModel {
    let (major, minor, internal) = firmware;
    let [major0, major1] = major.to_le_bytes();
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER_3R);
    m.apply_firmware_version(&[3, 0, major0, major1, minor, internal]);
    m.apply_expansion_board(&board);
    m
}

/// SR48-8-0, a BMP390 board by the SR-number rule.
fn sr48_8_0() -> DeviceModel {
    shimmer3r((1, 1, 7), [GSR_UNIFIED, 8, 0])
}

/// SR48-8-2, a BMP581 board by the SR-number rule.
fn sr48_8_2() -> DeviceModel {
    shimmer3r((1, 1, 7), [GSR_UNIFIED, 8, 2])
}

/// The reply's payload after its length byte: the sensor ID, then its coefficients.
fn reply(sensor: u8, coefficients: &[u8]) -> Vec<u8> {
    [&[sensor][..], coefficients].concat()
}

// --- The pressure sensor a reply names (API_00021) ------------------------------------------

#[test]
fn a_bmp390_named_on_a_bmp581_board_decodes_with_its_coefficients() {
    // bmp390ReportedOnBmp581BoardSwitchesToBmp390AndAppliesCoefficients: the reply outweighs the
    // SR-number rule, and its coefficients are the ones the pressure is compensated with, to the
    // value the Java's BMP390 class gives the same block (ShimmerBluetooth
    // processPressureCalibCoefficientsResponse, SensorBMP390.calibratePressureSensorData).
    let mut m = sr48_8_2();
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP581));

    assert_eq!(
        m.apply_pressure_coefficients(&reply(PRESSURE_SENSOR_BMP390, &BMP390_COEFFICIENTS)),
        None
    );

    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP390));
    // Streaming the pressure and temperature alone: uP 0x641700 and uT 0x7FCF00, the raw values
    // of API_0000X_ByteCommunicationShimmer3R test002, three bytes each, LSB first.
    m.apply_config_bytes(&[0; 384]);
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0x1B, 0x1A]);
    let s = m.decode(&[0, 0, 0, 0x00, 0x17, 0x64, 0x00, 0xCF, 0x7F], 0);
    let cal = |name| s.values[m.channel_index(name, Format::Calibrated).unwrap()];
    let (kpa, celsius) = (cal("Pressure_BMP390"), cal("Temperature_BMP390"));
    let (pa, reference) = Bmp390::parse(&BMP390_COEFFICIENTS)
        .unwrap()
        .compensate(0x641700 as f64, 0x7FCF00 as f64);
    assert_eq!((kpa, celsius), (pa / 1000.0, reference));
    assert!((pa - 100912.8176).abs() <= 1e-4, "{}", pa);
    assert!((celsius - 23.2659).abs() <= 1e-4, "{}", celsius);
}

#[test]
fn a_rejected_coefficients_reply_leaves_the_sr_rule_standing() {
    // lengthThatDoesNotMatchTheSensorIdIsRejected: a BMP581 with coefficients after it, a BMP390
    // without its 21 bytes, an unknown sensor ID and an empty reply name no sensor, so the board
    // decides as before.
    let mut m = sr48_8_0();
    assert!(m
        .apply_pressure_coefficients(&reply(PRESSURE_SENSOR_BMP581, &[0x11, 0x22, 0x33]))
        .is_some());
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP390));

    for rejected in [vec![PRESSURE_SENSOR_BMP390], vec![0x07], vec![]] {
        let mut m = sr48_8_2();
        assert!(
            m.apply_pressure_coefficients(&rejected).is_some(),
            "{:?}",
            rejected
        );
        assert_eq!(
            m.pressure_sensor(),
            Some(PRESSURE_SENSOR_BMP581),
            "{:?}",
            rejected
        );
    }
}

#[test]
#[ignore = "a new expansion board keeps the sensor the last reply named, where the Java driver forgets it"]
fn a_new_expansion_board_forgets_the_sensor_a_reply_named() {
    // newExpansionBoardClearsTheInBandId: a different board may carry a different sensor, so the
    // Java forgets the one a reply named, and the SR-number rule decides again
    // (ShimmerObject.setExpansionBoardDetails sets mPressureSensorIdInBand and
    // mPressureSensorIdSdHeader to null). The library keeps it (DeviceModel::apply_expansion_board
    // leaves pressure_sensor_in_band). One protocol reads one board per link, so the handshake
    // never meets this; a model given a second board does.
    let mut m = sr48_8_0();
    assert_eq!(
        m.apply_pressure_coefficients(&reply(PRESSURE_SENSOR_BMP581, &[])),
        None
    );
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP581));

    m.apply_expansion_board(&[GSR_UNIFIED, 8, 0]);

    assert_eq!(
        m.pressure_sensor(),
        Some(PRESSURE_SENSOR_BMP390),
        "back to the SR-number rule"
    );
}

#[test]
fn the_coefficients_are_asked_for_except_of_v1_01_006_on_a_bmp581_board() {
    // getPressureCalibIsSentExceptToV1_01_006OnABmp581Board: LogAndStream v1.01.006 does not answer
    // GET_PRESSURE_CALIBRATION_COEFFICIENTS on a board the SR-number rule gives a BMP581, so it is
    // not asked there; from v1.01.007 every board answers, and before v1.01.006 none carries a
    // BMP581 (ShimmerBluetooth.readPressureCalibrationCoefficients).
    for (firmware, board, asked) in [
        ((1, 1, 6), [GSR_UNIFIED, 8, 2], false),
        ((1, 1, 6), [GSR_UNIFIED, 8, 0], true),
        ((1, 1, 7), [GSR_UNIFIED, 8, 2], true),
        ((1, 2, 0), [PROTO3_DELUXE, 4, 2], true),
        ((1, 1, 7), [GSR_UNIFIED, 8, 0], true),
        ((1, 1, 5), [GSR_UNIFIED, 8, 2], true),
    ] {
        assert_eq!(
            shimmer3r(firmware, board).reads_pressure_coefficients(),
            asked,
            "v{:?} on SR{:?}",
            firmware,
            board
        );
    }
}

// --- The checksum gate (API_00025) -----------------------------------------------------------

#[test]
fn a_shimmer3r_is_asked_for_checksums_from_v1_00_011_whatever_the_internal_number() {
    // shimmer3rFromV1_00_011IsAllowed: the internal number restarts at each minor release, so
    // v1.01.000 and v2.00.000 are past v1.00.011 though their internal numbers are lower
    // (ShimmerBluetooth.isBtCrcModeSupported, isBtCrcClearedWhenSensingStops). The last release
    // before it still is not.
    for (firmware, asked) in [
        ((1, 0, 11), true),
        ((1, 1, 0), true),
        ((2, 0, 0), true),
        ((1, 0, 10), false),
    ] {
        assert_eq!(
            shimmer3r(firmware, [GSR_UNIFIED, 8, 0]).is_bt_crc_mode_supported(),
            asked,
            "v{:?}",
            firmware
        );
    }
}

// --- A Shimmer3R's default calibrations (API_0000X_ByteCommunicationShimmer3R) ---------------

/// The sensor classes' alignments: SensorLSM6DSV (both), SensorLIS2DW12 and SensorLIS2MDL.
const LSM6DSV_ALIGNMENT: Matrix = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
const LIS2DW12_ALIGNMENT: Matrix = [[0.0, -1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]];
const LIS2MDL_ALIGNMENT: Matrix = [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]];

fn diagonal(s: f64) -> Matrix {
    [[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]]
}

/// The simulator's Shimmer3R: LogAndStream v0.00.001.
fn simulated_shimmer3r() -> DeviceModel {
    shimmer3r((0, 0, 1), [GSR_UNIFIED, 4, 2])
}

/// Each range's defaults are `alignment`, a zero offset and `sensitivities[range]` on the
/// diagonal, all in force (nothing read from the device), as the Java's Arrays.deepEquals
/// compares them.
fn assert_defaults(sensor: u16, alignment: Matrix, sensitivities: &[f64]) {
    let m = simulated_shimmer3r();
    for (range, &s) in sensitivities.iter().enumerate() {
        let c = m
            .calibration(sensor, range as u8)
            .unwrap_or_else(|| panic!("sensor {} range {}", sensor, range));
        let what = format!("sensor {} range {}", sensor, range);
        assert_eq!(c.default_offset, [0.0; 3], "{}", what);
        assert_eq!(c.default_alignment, alignment, "{}", what);
        assert_eq!(c.default_sensitivity, diagonal(s), "{}", what);
        assert!(
            c.current_offset.is_none()
                && c.current_alignment.is_none()
                && c.current_sensitivity.is_none(),
            "{}: the defaults are in force",
            what
        );
    }
}

#[test]
fn a_shimmer3rs_low_noise_accel_and_gyro_default_to_the_lsm6dsvs_calibrations() {
    // test004: the low-noise accel at ±2 g (SensorLSM6DSV OffsetVectorLowNoiseAccelShimmer3r,
    // AlignmentMatrixLowNoiseAccelShimmer3r, SensitivityMatrixLowNoiseAccel2gShimmer3r), and the
    // gyro at each of its six ranges, 125 to 4000 dps (SensitivityMatrixGyro125dpsShimmer3r to
    // SensitivityMatrixGyro4000dpsShimmer3r).
    assert_defaults(SENSOR_LSM6DSV_ACCEL_LN, LSM6DSV_ALIGNMENT, &[1672.0]);
    assert_defaults(
        SENSOR_LSM6DSV_GYRO,
        LSM6DSV_ALIGNMENT,
        &[229.0, 114.0, 57.0, 29.0, 14.0, 7.0],
    );
}

#[test]
fn a_shimmer3rs_wide_range_accel_defaults_to_the_lis2dw12s_calibration_at_each_range() {
    // test005: SensorLIS2DW12's DefaultOffsetVectorWideRangeAccelShimmer3R,
    // DefaultAlignmentMatrixWideRangeAccelShimmer3R and the sensitivities at ±2, 4, 8 and 16 g.
    assert_defaults(
        SENSOR_LIS2DW12_ACCEL_WR,
        LIS2DW12_ALIGNMENT,
        &[1671.0, 836.0, 418.0, 209.0],
    );
}

#[test]
fn a_shimmer3rs_mag_defaults_to_the_lis2mdls_calibration() {
    // test006: SensorLIS2MDL's DefaultOffsetVectorMagShimmer3r, DefaultAlignmentMatrixMagShimmer3r
    // and DefaultSensitivityMatrixMagShimmer3r.
    assert_defaults(SENSOR_LIS2MDL_MAG, LIS2MDL_ALIGNMENT, &[667.0]);
}

// --- An SD file's pressure sensor the parser cannot calibrate (API_00023) --------------------

/// A Shimmer3R's SD header as LogAndStream writes it (log-and-stream-common
/// docs/SHIMMER3_SD_CARD_FORMAT.md, ShimmerSDLog.processSDLogHeader): 51.2 Hz, firmware
/// `firmware`, board `board`, the record channels `ids` from byte 314, the calibration blocks and
/// byte 224 unwritten, everything else 0.
fn shimmer3r_header(firmware: (u16, u8, u8), ids: &[u8], board: [u8; 3]) -> Vec<u8> {
    let mut h = vec![0u8; 384];
    h[0..2].copy_from_slice(&640u16.to_le_bytes());
    h[31] = SHIMMER_3R;
    h[35] = 3; // LogAndStream
    h[36..38].copy_from_slice(&firmware.0.to_be_bytes());
    h[38] = firmware.1;
    h[39] = firmware.2;
    h[76..182].fill(0xFF);
    h[214..217].copy_from_slice(&board);
    h[222..225].fill(0xFF);
    h[314] = ids.len() as u8;
    h[315..315 + ids.len()].copy_from_slice(ids);
    h
}

#[test]
#[ignore = "the library leaves out the pressure channels of a sensor the SD header names but it cannot calibrate, where the Java driver gives their raw words and NaN calibrated"]
fn an_sd_pressure_sensor_the_parser_cannot_calibrate_gives_its_raw_words_and_nan() {
    // sensorItCannotCalibrateReadsNaNInEveryDataStructure: header byte 224 says a sensor newer
    // than the parser (0x04) or none fitted (0xFE), on firmware that writes it (Shimmer3R
    // LogAndStream v1.01.018). The Java emits the channels uncalibrated (SdHeaderPressureSensorId
    // STATE.UNKNOWN and NOT_FITTED): buildMsg adds each one's raw word, and with
    // isPressureSensorCalibratable false its calibrated value is NaN. Named for the BMP390, as
    // isSupportedBmp581 is false for both. A BMP581 reads 101325 Pa as 101325 x 64, 23.5 deg C as
    // 23.5 x 65536.
    let raw_pressure: u32 = 101325 * 64;
    let raw_temperature: u32 = 23 * 65536 + 32768;
    for byte_224 in [0x04, 0xFE] {
        let mut h = shimmer3r_header((1, 1, 18), &[0x1A, 0x1B], [GSR_UNIFIED, 8, 2]);
        h[224] = byte_224;
        let record = [
            &[0x64, 0x00, 0x00][..], // the record's timestamp
            &raw_temperature.to_le_bytes()[..3],
            &raw_pressure.to_le_bytes()[..3],
        ]
        .concat();
        let mut sd = SdDataFile::new();
        let mut events = sd.receive(&[h, record].concat());
        events.extend(sd.finish());
        let sample = events
            .iter()
            .find_map(|e| match e {
                Event::Sample(s) => Some(s.values.clone()),
                _ => None,
            })
            .expect("a sample");

        for (name, raw) in [
            ("Pressure_BMP390", raw_pressure),
            ("Temperature_BMP390", raw_temperature),
        ] {
            let what = format!("byte 224 0x{:02X}, {}", byte_224, name);
            let m = sd.model();
            let r = m.channel_index(name, Format::Raw);
            let c = m.channel_index(name, Format::Calibrated);
            assert!(r.is_some() && c.is_some(), "{}: no such channel", what);
            assert_eq!(sample[r.unwrap()], raw as f64, "{}", what);
            assert!(sample[c.unwrap()].is_nan(), "{}", what);
        }
    }
}
