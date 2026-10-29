//! Cases for the channels decoded last (DEV-1339): a Shimmer3R's high-g accel (ADXL371) and second
//! mag (LIS3MDL), the BMP581, a Shimmer3's BMP180, and the bridge amplifier, streamed and from SD
//! data files. Each states the Java driver's behaviour: SensorADXL371 and SensorLIS3MDL (their
//! default calibrations), CalibDetailsBmp581, SensorBMP180 and CalibDetailsBmp180, and
//! ShimmerObject.buildMsg and interpretDataPacketFormat; tests/java_driver_sensor_decode.rs checks
//! the same paths against the driver's own output to the last bit.
//!
//! The BMP180's figures are the datasheet's (BST-BMP180-DS000 3.5): its coefficients, and UT 27898
//! and UP 23843 at oversampling 0, which give 15.0 deg C and, in its integer arithmetic, 69964 Pa.
//! The Java computes in doubles, so it gives 69961 Pa, and so does this library.

use shimmer_logandstream::configure::Configuration;
use shimmer_logandstream::model::{
    DeviceModel, Format, Sample, PRESSURE_SENSOR_BMP390, PRESSURE_SENSOR_BMP581,
    SENSOR_ADXL371_ACCEL_HIGHG, SENSOR_LIS3MDL_MAG_ALT,
};
use shimmer_logandstream::protocol::Event;
use shimmer_logandstream::sd_data_file::SdDataFile;
use shimmer_logandstream::sensors::{bmp581, Bmp180, Bmp280, Bmp390};

/// BST-BMP180-DS000 3.5's coefficients, AC1 to MD, each big-endian.
const BMP180_DATASHEET: [u8; 22] = [
    0x01, 0x98, 0xFF, 0xB8, 0xC7, 0xD1, 0x7F, 0xE5, 0x7F, 0xF5, 0x5A, 0x71, 0x18, 0x2E, 0x00, 0x04,
    0x80, 0x00, 0xDD, 0xF9, 0x0B, 0x34,
];
/// BST-BMP280-DS001's, dig_T1 to dig_P9, each little-endian.
const BMP280_DATASHEET: [u8; 24] = [
    0x70, 0x6B, 0x43, 0x67, 0x18, 0xFC, 0x7D, 0x8E, 0x43, 0xD6, 0xD0, 0x0B, 0x27, 0x0B, 0x8C, 0x00,
    0xF9, 0xFF, 0x8C, 0x3C, 0xF8, 0xC6, 0x70, 0x17,
];
/// A real BMP390's coefficients, as CalibDetailsBmp390.main has them.
const BMP390_COEFFICIENTS: [u8; 21] = [
    0xE7, 0x6B, 0xF0, 0x4A, 0xF9, 0xAB, 0x1C, 0x9B, 0x15, 0x06, 0x01, 0xD2, 0x49, 0x18, 0x5F, 0x03,
    0xFA, 0x3A, 0x0F, 0x07, 0xF5,
];
/// The datasheet's UT and UP; the packet carries UP left-aligned, by 8 - oversampling bits.
const UT: f64 = 27898.0;
const UP: u32 = 23843;
/// A BMP581's 100 kPa and 25 deg C: pressure, then temperature, each 24-bit little-endian.
const BMP581_FRAME: [u8; 6] = [0x00, 0xA8, 0x61, 0x00, 0x00, 0x19];

const SHIMMER3: u8 = 3;
const SHIMMER3R: u8 = 10;
const ALT_ACCEL: [&str; 3] = ["Accel_HighG_X", "Accel_HighG_Y", "Accel_HighG_Z"];
const ALT_MAG: [&str; 3] = ["Mag_Alt_X", "Mag_Alt_Y", "Mag_Alt_Z"];

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() < tolerance
}

// --- Streamed --------------------------------------------------------------------------------------

/// A device as the handshake configures it: versions, board, configuration bytes (all zero, a
/// valid configuration), the pressure coefficients reply if any, then an inquiry reply at
/// 51.2 Hz with these config setup bytes and channels.
fn streamed(
    hardware: u8,
    firmware: (u16, u8, u8),
    board: [u8; 3],
    pressure: Option<&[u8]>,
    setup: &[u8],
    channels: &[u8],
) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    let [major0, major1] = firmware.0.to_le_bytes();
    m.apply_firmware_version(&[3, 0, major0, major1, firmware.1, firmware.2]);
    m.apply_expansion_board(&board);
    m.apply_config_bytes(&[0; 384]);
    if let Some(reply) = pressure {
        assert_eq!(m.apply_pressure_coefficients(reply), None);
    }
    let count = [channels.len() as u8, 1];
    m.apply_inquiry(&[&[0x80, 0x02][..], setup, &count, channels].concat());
    m.prepare_for_streaming();
    m
}

/// A Shimmer3R with both of the extra inertial sensors (SR48-8-0), and its seven setup bytes.
fn shimmer3r(pressure: Option<&[u8]>, setup: [u8; 7], channels: &[u8]) -> DeviceModel {
    streamed(
        SHIMMER3R,
        (1, 1, 16),
        [48, 8, 0],
        pressure,
        &setup,
        channels,
    )
}

/// A Shimmer3 with the older sensors (SR31-4-0), its BMP180, and its four setup bytes.
fn shimmer3(pressure: Option<&[u8]>, setup: [u8; 4], channels: &[u8]) -> DeviceModel {
    streamed(SHIMMER3, (1, 1, 3), [31, 4, 0], pressure, &setup, channels)
}

/// Inquiry setup bytes with the pressure resolution (oversampling) in config setup byte 3,
/// bits 4-5 (bits 28-29 of the four).
fn oversampling(oss: u8) -> [u8; 4] {
    [0, 0, 0, oss << 4]
}

fn packet(ticks: u32, fields: &[&[u8]]) -> Vec<u8> {
    [&ticks.to_le_bytes()[..3], &fields.concat()].concat()
}

/// The ADXL371's 12-bit value, left-justified, big-endian.
fn i12(v: i32) -> [u8; 2] {
    let w = ((v & 0xFFF) << 4) as u16;
    w.to_be_bytes()
}

fn le24(v: u32) -> [u8; 3] {
    let b = v.to_le_bytes();
    [b[0], b[1], b[2]]
}

fn be24(v: u32) -> [u8; 3] {
    let b = v.to_be_bytes();
    [b[1], b[2], b[3]]
}

fn value(m: &DeviceModel, s: &Sample, name: &str, format: Format) -> f64 {
    s.values[m
        .channel_index(name, format)
        .unwrap_or_else(|| panic!("no {} {:?}", name, format))]
}

fn cal(m: &DeviceModel, s: &Sample, name: &str) -> f64 {
    value(m, s, name, Format::Calibrated)
}

fn raw(m: &DeviceModel, s: &Sample, name: &str) -> f64 {
    value(m, s, name, Format::Raw)
}

fn units(m: &DeviceModel, name: &str) -> (&'static str, &'static str) {
    let of = |format| {
        m.channels()
            .iter()
            .find(|c| c.name == name && c.format == format)
            .unwrap()
            .units
    };
    (of(Format::Calibrated), of(Format::Raw))
}

/// The channels with a raw column, in order, but for the clocks.
fn decoded(channels: &[shimmer_logandstream::model::Channel]) -> Vec<&'static str> {
    channels
        .iter()
        .filter(|c| c.format == Format::Raw)
        .map(|c| c.name)
        .filter(|n| *n != "Clock 3_LSB" && *n != "Timestamp")
        .collect()
}

// --- The high-g accel and the second mag ---------------------------------------------------------

/// Calibration sensor IDs 40 and 41 are the ADXL371 and the LIS3MDL (Configuration.Shimmer3
/// .SENSOR_ID), and their defaults are SensorADXL371's (offset 10, unit sensitivity) and
/// SensorLIS3MDL's (offset 0, 6842, 3421, 2281 and 1711 LSB/gauss at +/-4, 8, 12 and 16 Ga), each
/// with its sensor's alignment.
#[test]
fn the_high_g_accel_and_second_mag_have_the_javas_default_calibrations() {
    assert_eq!(
        (SENSOR_ADXL371_ACCEL_HIGHG, SENSOR_LIS3MDL_MAG_ALT),
        (40, 41)
    );
    let m = shimmer3r(None, [0; 7], &[]);
    let diagonal = |s: f64| [[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]];

    let adxl = m.calibration(SENSOR_ADXL371_ACCEL_HIGHG, 0).unwrap();
    assert_eq!(adxl.default_offset, [10.0; 3]);
    assert_eq!(adxl.default_sensitivity, diagonal(1.0));
    assert_eq!(
        adxl.default_alignment,
        [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]]
    );
    assert!(
        m.calibration(SENSOR_ADXL371_ACCEL_HIGHG, 1).is_none(),
        "one range"
    );

    for (range, s) in [6842.0, 3421.0, 2281.0, 1711.0].into_iter().enumerate() {
        let lis = m.calibration(SENSOR_LIS3MDL_MAG_ALT, range as u8).unwrap();
        assert_eq!(lis.default_offset, [0.0; 3]);
        assert_eq!(lis.default_sensitivity, diagonal(s));
        assert_eq!(
            lis.default_alignment,
            [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]]
        );
        assert_eq!(lis.current_offset, None);
    }
    assert!(m.calibration(SENSOR_LIS3MDL_MAG_ALT, 4).is_none());
}

/// A resting ADXL371's counts as the bench read them, sign-extended from 12 bits, and the battery
/// after them where the layout puts it.
#[test]
fn a_resting_high_g_accel_streams_signed_12_bit_counts() {
    let mut m = shimmer3r(None, [0; 7], &[0x14, 0x15, 0x16, 0x03]);
    assert_eq!(m.packet_size, 3 + 6 + 2);
    let s = m.decode(
        &packet(640, &[&i12(1), &i12(-5), &i12(-10), &3054u16.to_le_bytes()]),
        0,
    );
    let counts: Vec<f64> = ALT_ACCEL.iter().map(|n| raw(&m, &s, n)).collect();
    assert_eq!(counts, [1.0, -5.0, -10.0]);
    assert_eq!(raw(&m, &s, "Battery"), 3054.0);
    assert_eq!(units(&m, "Accel_HighG_X"), ("m/(s^2)", "no_units"));
    // The default calibration: the alignment swaps X and Y and turns Z over, after the offset.
    let calibrated: Vec<f64> = ALT_ACCEL.iter().map(|n| cal(&m, &s, n)).collect();
    assert_eq!(calibrated, [-15.0, -9.0, 20.0]);
}

/// "i12*>": the most significant byte, then the top four bits of the next, as a 12-bit two's
/// complement; the low four bits are not part of it.
#[test]
fn the_high_g_fields_are_12_bit_left_justified_big_endian() {
    let mut m = shimmer3r(None, [0; 7], &[0x14, 0x15, 0x16]);
    let fields = [
        [0x7F, 0xF0],
        [0x80, 0x00],
        [0xFF, 0xF0],
        [0x12, 0x30],
        [0x12, 0x3F],
        [0x00, 0x0F],
    ];
    let a = m.decode(&packet(640, &[&fields[0], &fields[1], &fields[2]]), 0);
    let b = m.decode(&packet(1280, &[&fields[3], &fields[4], &fields[5]]), 20);
    let counts = |s: &Sample| ALT_ACCEL.map(|n| raw(&m, s, n));
    assert_eq!(counts(&a), [2047.0, -2048.0, -1.0]);
    assert_eq!(counts(&b), [291.0, 291.0, 0.0]);
}

/// The second mag's range is the inquiry's (the mag range field, bits 21-23 of the setup bytes,
/// setAltMagRange), so its calibration is that range's: at +/-8 Ga 3421 counts are one gauss,
/// the LIS3MDL's alignment turning Y and Z over. A later inquiry with another range is honoured.
#[test]
fn the_second_mags_range_comes_from_the_inquiry_and_follows_it() {
    let setup = |range: u8| [0, 0, range << 5, 0, 0, 0, 0];
    let mut m = shimmer3r(None, setup(1), &[0x17, 0x18, 0x19]);
    assert_eq!(m.alt_mag_range, 1);
    let fields = [3421i16.to_le_bytes(); 3];
    let s = m.decode(&packet(640, &[&fields[0], &fields[1], &fields[2]]), 0);
    let gauss = ALT_MAG.map(|n| cal(&m, &s, n));
    assert!(
        close(gauss[0], 1.0, 1e-12) && close(gauss[1], -1.0, 1e-12),
        "{:?}",
        gauss
    );
    assert!(close(gauss[2], -1.0, 1e-12), "{:?}", gauss);
    assert_eq!(units(&m, "Mag_Alt_X"), ("local_flux", "no_units"));

    let count = [3, 1];
    m.apply_inquiry(&[&[0x80, 0x02][..], &setup(2), &count, &[0x17, 0x18, 0x19]].concat());
    assert_eq!(m.alt_mag_range, 2);
    let s = m.decode(&packet(1280, &[&fields[0], &fields[1], &fields[2]]), 20);
    assert!(close(cal(&m, &s, "Mag_Alt_X"), 3421.0 / 2281.0, 1e-12));
}

// --- The BMP581 ------------------------------------------------------------------------------------

/// CalibDetailsBmp581: pressure, unsigned, over 64 (Pa); temperature, signed 24-bit, over 65536
/// (deg C), sign-extended from the unsigned word the packet carries (DEV-1102: a fridge reading,
/// 56 55 FE, had read 254.33 deg C), and masked to 24 bits first, so a value already signed reads
/// the same.
#[test]
fn a_bmp581_scales_its_words_and_its_temperature_is_signed() {
    let lsb = 1.0 / 65536.0;
    let t = |raw: f64| bmp581(0.0, raw).1;
    let p = |raw: f64| bmp581(raw, 0.0).0;
    assert_eq!(bmp581(6400000.0, 1638400.0), (100000.0, 25.0));
    assert_eq!(t(0.0), 0.0);
    assert_eq!(t(1600000.0), 24.4140625);
    assert_eq!(t(1600000.0), 1600000.0 * lsb);
    assert_eq!(t(0x7FFFFF as f64), 0x7FFFFF as f64 * lsb);
    assert!(close(t(0x7FFFFF as f64), 127.9999847, 1e-7));
    assert_eq!(t(0xFFFFFF as f64), -lsb);
    assert_eq!(t(0xFE5556 as f64), -109226.0 * lsb);
    assert!(close(t(0xFE5556 as f64), -1.6666565, 1e-7));
    assert_eq!(t(0x800000 as f64), -128.0);
    for raw in (0x800000..=0xFFFFFF).step_by(0x1111) {
        let celsius = t(raw as f64);
        assert!((-128.0..0.0).contains(&celsius), "{:#x}: {}", raw, celsius);
    }
    assert_eq!(t(-1.0), -lsb, "a value already signed");
    assert_eq!(t(-109226.0), -109226.0 * lsb);
    assert_eq!(p(6400000.0), 100000.0);
    assert_eq!(p(0xFFFFFF as f64), 0xFFFFFF as f64 / 64.0);
    assert!(close(p(0xFFFFFF as f64) / 1000.0, 262.143984375, 1e-9));
}

/// A Shimmer3R whose coefficients reply names a BMP581 (ID 3, no coefficients) streams its
/// pressure in kPa and its temperature, with nothing to read first; one naming a BMP390 is
/// compensated with the coefficients it carries. The frame is pressure first (0x1B), then
/// temperature (0x1A).
#[test]
fn a_shimmer3r_streams_the_pressure_sensor_its_reply_names() {
    let mut m = shimmer3r(Some(&[3]), [0; 7], &[0x1B, 0x1A]);
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP581));
    let s = m.decode(&packet(640, &[&BMP581_FRAME]), 0);
    assert_eq!(cal(&m, &s, "Pressure_BMP581"), 100.0);
    assert_eq!(cal(&m, &s, "Temperature_BMP581"), 25.0);
    assert_eq!(raw(&m, &s, "Pressure_BMP581"), 6400000.0);
    assert_eq!(units(&m, "Pressure_BMP581"), ("kPa", "no_units"));
    assert_eq!(
        units(&m, "Temperature_BMP581"),
        ("Degrees Celsius", "no_units")
    );
    let s = m.decode(&packet(1280, &[&[0xFF, 0xFF, 0xFF, 0x56, 0x55, 0xFE]]), 20);
    assert!(close(cal(&m, &s, "Pressure_BMP581"), 262.143984375, 1e-9));
    assert!(close(cal(&m, &s, "Temperature_BMP581"), -1.6666565, 1e-7));

    let reply = [&[2][..], &BMP390_COEFFICIENTS].concat();
    let mut m = shimmer3r(Some(&reply), [0; 7], &[0x1B, 0x1A]);
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP390));
    let s = m.decode(&packet(640, &[&le24(0x640D00), &le24(0x7FBA00)]), 0);
    assert!(close(cal(&m, &s, "Pressure_BMP390"), 100.9118245, 1e-6));
}

/// The pressure resolution is the BMP180's oversampling and nothing else's: a BMP581 reads the
/// same at any setting.
#[test]
fn only_the_bmp180_uses_the_pressure_resolution() {
    let frame = |setup: [u8; 7]| {
        let mut m = shimmer3r(Some(&[3]), setup, &[0x1B, 0x1A]);
        m.decode(&packet(640, &[&BMP581_FRAME]), 0).values
    };
    assert_eq!(frame([0; 7]), frame([0, 0, 0, 3 << 4, 1, 0, 0]));

    let pressure = |oss: u8| {
        let reply = [&[0][..], &BMP180_DATASHEET].concat();
        let mut m = shimmer3(Some(&reply), oversampling(oss), &[0x1A, 0x1B]);
        let s = m.decode(&packet(640, &[&27898u16.to_be_bytes(), &be24(UP << 8)]), 0);
        cal(&m, &s, "Pressure_BMP180")
    };
    assert!((pressure(0) - pressure(3)).abs() >= 0.0005);
}

/// The BMP581 class takes the pressure resolution the configuration bytes hold when a Shimmer3R's
/// reply switches it from the BMP390 the SR number gave (here 7, which only a BMP581 has).
#[test]
fn a_switch_to_the_bmp581_keeps_the_configurations_pressure_resolution() {
    let mut config = vec![0u8; 384];
    config[9] = 3 << 4; // config setup byte 3, bits 4-5
    config[130] = 1; // config setup byte 4, bit 0
    let mut m = DeviceModel::new();
    m.apply_hardware_version(SHIMMER3R);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 16]);
    m.apply_expansion_board(&[48, 8, 0]);
    m.apply_config_bytes(&config);
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP390));
    assert_eq!(m.apply_pressure_coefficients(&[3]), None);
    assert_eq!(m.pressure_sensor(), Some(PRESSURE_SENSOR_BMP581));
    m.apply_inquiry(&[0x80, 0x02, 0, 0, 0, 0x30, 1, 0, 0, 2, 1, 0x1B, 0x1A]);
    let s = m.decode(&packet(640, &[&BMP581_FRAME]), 0);
    assert_eq!(cal(&m, &s, "Pressure_BMP581"), 100.0);
    assert_eq!(
        Configuration::of(&m).unwrap().get("pressure_resolution"),
        Some(7)
    );
}

/// The Java rebuilds its sensor classes around the pressure sensor a reply names
/// (setPressureSensorIdInBand), so its settings then offer the BMP581's eight resolutions. The
/// configuration this library edits is built from the device's identity alone
/// (`Configuration::of`), which gives the SR number's BMP390, and so its six.
#[test]
#[ignore = "library bug: Configuration::of drops the pressure sensor the reply named, so a BMP581 named in-band on a BMP390 board is offered the BMP390's resolutions"]
fn the_configuration_offers_the_resolutions_of_the_sensor_the_reply_named() {
    let mut m = shimmer3r(Some(&[3]), [0; 7], &[]);
    m.apply_config_bytes(&[0; 384]);
    let config = Configuration::of(&m).unwrap();
    let setting = config
        .settings()
        .into_iter()
        .find(|s| s.key == "pressure_resolution")
        .unwrap();
    assert_eq!(setting.options.len(), 8);
}

// --- The BMP180 ------------------------------------------------------------------------------------

/// CalibDetailsBmp180.parseCalParamByteArray: eleven big-endian words, AC4-AC6 unsigned and the
/// rest signed; a block shorter than 22 bytes is none.
#[test]
fn the_bmp180s_coefficients_parse_signed_and_unsigned_alike() {
    let c = Bmp180::parse(&BMP180_DATASHEET).unwrap();
    assert_eq!(
        c.coefficients(),
        [
            408.0, -72.0, -14383.0, 32741.0, 32757.0, 23153.0, 6190.0, 4.0, -32768.0, -8711.0,
            2868.0
        ]
    );
    let mut unsigned = BMP180_DATASHEET;
    unsigned[6] = 0x80; // AC4 0x80E5: unsigned, 32997
    unsigned[0] = 0x80; // AC1 0x8098: signed, -32616
    let c = Bmp180::parse(&unsigned).unwrap().coefficients();
    assert_eq!((c[0], c[3]), (-32616.0, 32997.0));
    assert_eq!(Bmp180::parse(&[1; 21]), None);
}

/// The datasheet's worked example: 15.0 deg C exactly as the datasheet rounds it, and the Java's
/// 69961 Pa, within 3 Pa of the datasheet's integer walk-through.
#[test]
fn the_bmp180_gives_the_datasheet_example_as_the_java_computes_it() {
    let c = Bmp180::parse(&BMP180_DATASHEET).unwrap();
    let (pa, celsius) = c.compensate(f64::from(UP << 8), UT, 0);
    assert_eq!(celsius, 15.047124207544877);
    assert_eq!(pa, 69960.65854994976);
    assert_eq!((celsius * 10.0).round(), 150.0);
    assert_eq!(pa.round(), 69961.0);
    assert!((pa - 69964.0).abs() < 4.0);
}

/// The chip left-aligns its result in the 24-bit word whatever its oversampling, which the
/// compensation's shifts undo: the same pressure at every setting, to within the fixed-point
/// rounding, and the same temperature.
#[test]
fn the_bmp180_reads_the_same_pressure_at_every_oversampling() {
    let c = Bmp180::parse(&BMP180_DATASHEET).unwrap();
    for oss in 0..4 {
        let (pa, celsius) = c.compensate(f64::from(UP << 8), UT, oss);
        assert!(close(pa / 1000.0, 69.9606585, 0.005), "{}: {}", oss, pa);
        assert!(close(celsius, 15.0471242, 1e-6), "{}: {}", oss, celsius);
    }
}

/// A Shimmer3's BMP180 streams with the coefficients its reply carries and the oversampling the
/// inquiry gives (config setup byte 3, bits 4-5): temperature (0x1A) and pressure (0x1B), as the
/// datasheet's example. Against a word that is not left-aligned the setting shows: at
/// oversampling 3 it reads about eight times the pressure.
#[test]
fn a_shimmer3_streams_its_bmp180_with_the_inquirys_oversampling() {
    let reply = [&[0][..], &BMP180_DATASHEET].concat();
    let read = |oss: u8, up: u32| {
        let mut m = shimmer3(Some(&reply), oversampling(oss), &[0x1A, 0x1B]);
        let s = m.decode(&packet(640, &[&27898u16.to_be_bytes(), &be24(up)]), 0);
        assert_eq!(units(&m, "Pressure_BMP180"), ("kPa", "no_units"));
        (
            cal(&m, &s, "Pressure_BMP180"),
            cal(&m, &s, "Temperature_BMP180"),
        )
    };
    let (kpa, celsius) = read(0, UP << 8);
    assert_eq!((kpa, celsius), (69.96065854994976, 15.047124207544877));
    assert!(read(3, UP).0 > read(0, UP).0 * 1.5);
}

// --- The bridge amplifier -------------------------------------------------------------------------

/// buildMsg converts the bridge amplifier's channels with the board's offsets and gains: high
/// gain (0x27) offset 60, gain 551; low gain (0x28) offset 1950, gain 183.7; 3 V over 4095 counts.
#[test]
fn the_bridge_amplifier_streams_with_its_offsets_and_gains() {
    let mut m = streamed(
        SHIMMER3,
        (1, 1, 3),
        [49, 4, 0],
        None,
        &[0; 4],
        &[0x27, 0x28],
    );
    let s = m.decode(
        &packet(640, &[&4095u16.to_le_bytes(), &4095u16.to_le_bytes()]),
        0,
    );
    assert!(close(cal(&m, &s, "Bridge_Amp_High"), 5.3648711, 1e-6));
    assert!(close(cal(&m, &s, "Bridge_Amp_Low"), 8.5543199, 1e-6));
    assert_eq!(units(&m, "Bridge_Amp_High"), ("mV", "no_units"));
    let s = m.decode(
        &packet(1280, &[&60u16.to_le_bytes(), &1950u16.to_le_bytes()]),
        20,
    );
    assert_eq!(cal(&m, &s, "Bridge_Amp_High"), 0.0);
    assert_eq!(cal(&m, &s, "Bridge_Amp_Low"), 0.0);
    assert_eq!(raw(&m, &s, "Bridge_Amp_Low"), 1950.0);
}

/// A Shimmer3 with the older sensors streaming the battery, every ADC, the bridge amplifier, GSR
/// and the BMP180: every channel is calibrated, in buildMsg's order.
#[test]
fn every_shimmer3_channel_is_calibrated_the_bridge_amplifier_included() {
    let ids = [
        0x03, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x27, 0x28, 0x1C, 0x1A, 0x1B,
    ];
    let mut m = shimmer3(None, [0; 4], &ids);
    let fields: Vec<[u8; 2]> = (0..11).map(|_| 2000u16.to_le_bytes()).collect();
    let mut f: Vec<&[u8]> = fields.iter().map(|b| &b[..]).collect();
    let pressure = be24(UP << 8);
    let temperature = 27898u16.to_be_bytes();
    f.extend([&temperature[..], &pressure]);
    let s = m.decode(&packet(640, &f), 0);
    assert_eq!(
        decoded(m.channels()),
        [
            "Battery",
            "Ext_Exp_A7",
            "Ext_Exp_A6",
            "Ext_Exp_A15",
            "Int_Exp_A1",
            "Int_Exp_A12",
            "Int_Exp_A13",
            "Int_Exp_A14",
            "Pressure_BMP180",
            "Temperature_BMP180",
            "Bridge_Amp_High",
            "Bridge_Amp_Low",
            "GSR_Range",
            "GSR_Skin_Resistance",
            "GSR_Skin_Conductance",
        ]
    );
    for name in decoded(m.channels()) {
        assert!(cal(&m, &s, name).is_finite(), "{}", name);
    }
}

// --- SD data files ---------------------------------------------------------------------------------

/// An SD data file's header as LogAndStream writes it (see tests/sd_data_file_cases.rs): 51.2 Hz,
/// the hardware and firmware, the board, the pressure sensor ID (224); the calibration blocks,
/// the coefficients (160-181, 222-223) never written, unless given. A Shimmer3R's lists its
/// channels from byte 314; a Shimmer3's enables its sensors in bytes 3-7.
fn header(hardware: u8, firmware: (u16, u8, u8), board: [u8; 3], sensor_id: u8) -> Vec<u8> {
    let mut h = vec![0u8; if hardware == SHIMMER3R { 384 } else { 256 }];
    h[0..2].copy_from_slice(&640u16.to_le_bytes());
    h[31] = hardware;
    h[35] = 3;
    h[36..38].copy_from_slice(&firmware.0.to_be_bytes());
    h[38] = firmware.1;
    h[39] = firmware.2;
    h[76..182].fill(0xFF);
    h[214..217].copy_from_slice(&board);
    h[222..224].fill(0xFF);
    h[224] = sensor_id;
    h
}

fn shimmer3r_file(
    firmware: (u16, u8, u8),
    board: [u8; 3],
    sensor_id: u8,
    coefficients: Option<&[u8]>,
    ids: &[u8],
    records: &[&[u8]],
) -> Vec<u8> {
    let mut h = header(SHIMMER3R, firmware, board, sensor_id);
    if let Some(c) = coefficients {
        h[160..160 + c.len()].copy_from_slice(c);
    }
    h[314] = ids.len() as u8;
    h[315..315 + ids.len()].copy_from_slice(ids);
    file(h, records)
}

/// A Shimmer3 logging pressure alone (BMPX80, bit 18): temperature (u16r), then pressure (u24r).
fn shimmer3_file(
    firmware: (u16, u8, u8),
    board: [u8; 3],
    sensor_id: u8,
    coefficients: &[u8],
    records: &[&[u8]],
) -> Vec<u8> {
    let mut h = header(SHIMMER3, firmware, board, sensor_id);
    h[5] = 1 << 2;
    h[160..182].copy_from_slice(&coefficients[..22]);
    if coefficients.len() > 22 {
        h[222..224].copy_from_slice(&coefficients[22..]);
    }
    file(h, records)
}

fn file(header: Vec<u8>, records: &[&[u8]]) -> Vec<u8> {
    let mut f = header;
    for (i, r) in records.iter().enumerate() {
        f.extend_from_slice(&(1 + i as u32).to_le_bytes()[..3]);
        f.extend_from_slice(r);
    }
    f
}

struct Read {
    sd: SdDataFile,
    samples: Vec<Vec<f64>>,
}

impl Read {
    fn of(bytes: &[u8]) -> Self {
        let mut sd = SdDataFile::new();
        let mut events = sd.receive(bytes);
        events.extend(sd.finish());
        let samples = events
            .iter()
            .filter_map(|e| match e {
                Event::Sample(s) => Some(s.values.clone()),
                Event::Error(e) => panic!("{}", e),
                _ => None,
            })
            .collect();
        Read { sd, samples }
    }

    fn get(&self, record: usize, name: &str, format: Format) -> f64 {
        let i = self.sd.model().channel_index(name, format).unwrap();
        self.samples[record][i]
    }

    fn cal(&self, record: usize, name: &str) -> f64 {
        self.get(record, name, Format::Calibrated)
    }

    fn pressure_names(&self) -> Vec<&'static str> {
        decoded(self.sd.channels())
    }

    /// The pressure and temperature of a record, calibrated, whichever sensor names them.
    fn pair(&self, record: usize) -> (f64, f64) {
        let names = self.pressure_names();
        (self.cal(record, names[0]), self.cal(record, names[1]))
    }
}

const BMP581_NAMES: [&str; 2] = ["Pressure_BMP581", "Temperature_BMP581"];
const BMP390_NAMES: [&str; 2] = ["Pressure_BMP390", "Temperature_BMP390"];
const PRESSURE_FIRST: [u8; 2] = [0x1B, 0x1A];

/// A Shimmer3R file from a BMP581 board (SR48-8-2) on v1.01.006, whose header names no sensor
/// and holds no coefficients: the SR number gives the BMP581, decoded, the sub-zero temperature
/// of DEV-1102 included.
#[test]
fn a_shimmer3r_file_from_a_bmp581_board_decodes_its_pressure() {
    let r = Read::of(&shimmer3r_file(
        (1, 1, 6),
        [48, 8, 2],
        0xFF,
        None,
        &PRESSURE_FIRST,
        &[&BMP581_FRAME, &[0xFF, 0xFF, 0xFF, 0x56, 0x55, 0xFE]],
    ));
    assert_eq!(r.pressure_names(), BMP581_NAMES);
    assert_eq!(r.sd.model().packet_size, 3 + 3 + 3);
    assert_eq!(r.pair(0), (100.0, 25.0));
    let (kpa, celsius) = r.pair(1);
    assert!(close(kpa, 262.143984375, 1e-9) && close(celsius, -1.6666565, 1e-7));
}

/// The pressure channel comes first whatever order the header's channel table gives, as buildMsg
/// adds pressure, then temperature: a temperature-first table on an SR38-4-2 (a BMP581 board by
/// the SR number).
#[test]
fn a_shimmer3r_files_pressure_comes_before_its_temperature_whatever_the_table_order() {
    let r = Read::of(&shimmer3r_file(
        (1, 1, 6),
        [38, 4, 2],
        0xFF,
        None,
        &[0x1A, 0x1B],
        &[&[0x00, 0x00, 0x19, 0x00, 0xA8, 0x61]],
    ));
    assert_eq!(r.pressure_names(), BMP581_NAMES);
    assert_eq!(r.pair(0), (100.0, 25.0));
}

/// Header byte 224 names the sensor from LogAndStream v1.01.018 and overrides the SR number either
/// way: 0x03 on a BMP390 board is a BMP581, 0x83 too (inferred by the firmware from the SR
/// number), 0x02 on a BMP581 board a BMP390 with the header's coefficients. Before v1.01.018, or
/// left at 0xFF, the SR number decides. An ID the Java does not know leaves the pressure
/// uncalibrated under the BMP390's names, with no fallback to the SR number.
#[test]
fn a_shimmer3r_file_decodes_the_pressure_sensor_its_header_names() {
    let decode = |firmware: (u16, u8, u8), board: [u8; 3], id: u8| {
        let coefficients = (board == [48, 8, 1] || id == 0x02).then_some(&BMP390_COEFFICIENTS[..]);
        Read::of(&shimmer3r_file(
            firmware,
            board,
            id,
            coefficients,
            &PRESSURE_FIRST,
            &[&BMP581_FRAME],
        ))
    };
    let bmp390 = Bmp390::parse(&BMP390_COEFFICIENTS).unwrap();
    let (pa, celsius) = bmp390.compensate(6400000.0, 1638400.0);
    let bmp390_pair = (pa / 1000.0, celsius);
    let (sr48_8_1, sr48_8_2, sr38_4_2) = ([48, 8, 1], [48, 8, 2], [38, 4, 2]);
    let v1_1_18 = (1, 1, 18);

    for (board, id) in [
        (sr48_8_1, 0x03),
        (sr48_8_1, 0x83),
        (sr48_8_2, 0x03),
        (sr48_8_2, 0xFF),
    ] {
        let r = decode(v1_1_18, board, id);
        assert_eq!(r.pressure_names(), BMP581_NAMES, "{:?} {:#x}", board, id);
        assert_eq!(r.pair(0), (100.0, 25.0), "{:?} {:#x}", board, id);
    }
    for (board, id) in [(sr38_4_2, 0x02), (sr48_8_1, 0xFF)] {
        let r = decode(v1_1_18, board, id);
        assert_eq!(r.pressure_names(), BMP390_NAMES, "{:?} {:#x}", board, id);
        assert_eq!(r.pair(0), bmp390_pair, "{:?} {:#x}", board, id);
    }
    for internal in [6, 17] {
        let r = decode((1, 1, internal), sr48_8_1, 0x03);
        assert_eq!(r.pressure_names(), BMP390_NAMES, "v1.01.0{}", internal);
        assert_eq!(r.pair(0), bmp390_pair);
        let r = decode((1, 1, internal), sr38_4_2, 0x02);
        assert_eq!(r.pressure_names(), BMP581_NAMES, "v1.01.0{}", internal);
        assert_eq!(r.pair(0), (100.0, 25.0));
    }
    for id in [0x04, 0x7D, 0x7E, 0x7F] {
        let r = decode(v1_1_18, sr38_4_2, id);
        assert_eq!(r.pressure_names(), BMP390_NAMES, "{:#x}", id);
        let (kpa, celsius) = r.pair(0);
        assert!(kpa.is_nan() && celsius.is_nan(), "{:#x}", id);
        assert_eq!(r.get(0, "Pressure_BMP390", Format::Raw), 6400000.0);
        assert_eq!(r.get(0, "Temperature_BMP390", Format::Raw), 1638400.0);
    }
}

/// A Shimmer3's header names its sensor from LogAndStream v1.01.006: 0x00 a BMP180 even on a board
/// whose generation gives a BMP280 (SR48-3-0), calibrated with the header's coefficients; 0x01 a
/// BMP280 on a board that gives a BMP180 (SR48-2-0), its last two coefficient bytes from 222. None
/// fitted (0xFE) leaves the pressure uncalibrated under the BMP180's names, as the Java names a
/// Shimmer3's pressure when its header rules out a BMP280. Left at 0xFF, or on earlier firmware,
/// the board decides.
#[test]
fn a_shimmer3_file_decodes_the_pressure_sensor_its_header_names() {
    let bmp180_record = [0x6C, 0xFA, 0x5D, 0x23, 0x00]; // UT 27898, UP 23843 << 8
    let bmp280_record = [0x7E, 0xED, 0x65, 0x5A, 0xC0]; // 519888 >> 4, 415148 << 4
    let bmp180 = Bmp180::parse(&BMP180_DATASHEET)
        .unwrap()
        .compensate(f64::from(UP << 8), UT, 0);
    let bmp280 = Bmp280::parse(&BMP280_DATASHEET)
        .unwrap()
        .compensate(415148.0 * 16.0, 519888.0 / 16.0);
    assert!(close(bmp180.1, 15.0, 0.1) && close(bmp180.0, 69964.0, 5.0));
    assert!(close(bmp280.1, 25.08, 0.01) && close(bmp280.0, 100653.27, 0.01));
    let kpa = |(pa, celsius): (f64, f64)| (pa / 1000.0, celsius);
    let names180 = ["Pressure_BMP180", "Temperature_BMP180"];
    let names280 = ["Pressure_BMP280", "Temperature_BMP280"];

    for internal in [6, 18] {
        let r = Read::of(&shimmer3_file(
            (1, 1, internal),
            [48, 3, 0],
            0x00,
            &BMP180_DATASHEET,
            &[&bmp180_record],
        ));
        assert_eq!(r.pressure_names(), names180);
        assert_eq!(r.pair(0), kpa(bmp180));
    }
    let r = Read::of(&shimmer3_file(
        (1, 1, 6),
        [48, 2, 0],
        0x01,
        &BMP280_DATASHEET,
        &[&bmp280_record],
    ));
    assert_eq!(r.pressure_names(), names280);
    assert_eq!(r.pair(0), kpa(bmp280));

    let r = Read::of(&shimmer3_file(
        (1, 1, 6),
        [48, 3, 0],
        0xFE,
        &BMP280_DATASHEET,
        &[&bmp280_record],
    ));
    assert_eq!(r.pressure_names(), names180);
    let (p, t) = r.pair(0);
    assert!(p.is_nan() && t.is_nan());
    assert_eq!(r.get(0, "Pressure_BMP180", Format::Raw), 0x655AC0 as f64);
    assert_eq!(r.get(0, "Temperature_BMP180", Format::Raw), 0x7EED as f64);

    for (firmware, id) in [((1, 1, 6), 0xFF), ((1, 1, 5), 0x00)] {
        let r = Read::of(&shimmer3_file(
            firmware,
            [48, 3, 0],
            id,
            &BMP280_DATASHEET,
            &[&bmp280_record],
        ));
        assert_eq!(r.pressure_names(), names280, "{:?} {:#x}", firmware, id);
        assert_eq!(r.pair(0), kpa(bmp280));
    }
    let r = Read::of(&shimmer3_file(
        (1, 1, 6),
        [48, 2, 0],
        0xFF,
        &BMP180_DATASHEET,
        &[&bmp180_record],
    ));
    assert_eq!(r.pressure_names(), names180);
    assert_eq!(r.pair(0), kpa(bmp180));
}
