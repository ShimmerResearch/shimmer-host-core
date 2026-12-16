//! SD data file cases that tests/logandstream/sd_data_file.rs does not already cover (the header,
//! the records' decoding, and the time of the first record and across a session's files), on files
//! built here byte by byte from the header layout (log-and-stream-common
//! docs/SHIMMER3_SD_CARD_FORMAT.md, the Java ShimmerSDLog.processSDLogHeader).
//!
//! The reference is the Java driver, as Consensys imports with it. Every file read here is from
//! LogAndStream, the firmware this library supports; it does not read SDLog firmware's. Two cases
//! hold the Java's behaviour where a simpler reader would go wrong:
//!
//! - a record a few ticks behind the one before is reordered (TimestampUnwrap), not counted as a
//!   wrap; counting any step back as one, as the Java did before its timestamp-unwrap fix, places
//!   it, and every record after it, 512 s late;
//! - a file with no records, a zero rate divider or no channels is read, not refused.
//!
//! An SR47-1-1 board's TCXO runs at 20 MHz, as the Java's isTcxoClock20MHz has it
//! (`an_sr47_1_1_boards_tcxo_runs_at_20_mhz`).

use crate::common;

use common::*;
use shimmer_host_core::logandstream::model::{
    Format, PRESSURE_SENSOR_BMP180, PRESSURE_SENSOR_BMP280, PRESSURE_SENSOR_BMP390,
    PRESSURE_SENSOR_BMP581, SD_SYNC_NOT_SUPPORTED, SENSOR_ANALOG_ACCEL, SENSOR_LSM303_ACCEL,
    SENSOR_LSM303_MAG, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_MPU9X50_GYRO,
};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;
use shimmer_host_core::logandstream::sensors::{
    exg_millivolts_per_count, exg_mode, Bmp280, Bmp390, ExgMode,
};

// The header's sensor bits, bytes 3-7 (ShimmerObject.SDLogHeader).
const ACCEL_LN: u64 = 1 << 7;
const GYRO: u64 = 1 << 6;
const MAG: u64 = 1 << 5;
const EXG1_24BIT: u64 = 1 << 4;
const EXG2_24BIT: u64 = 1 << 3;
const GSR: u64 = 1 << 2;
const ECG_TO_HR_FW: u64 = 1 << 14;
const BATTERY: u64 = 1 << 13;
const ACCEL_WR: u64 = 1 << 12;
const MPL_TEMPERATURE: u64 = 1 << 17;
const BMPX80: u64 = 1 << 18;
const GYRO_MPU_MPL: u64 = 1 << 39;

const SHIMMER_3: u8 = 3;
const SHIMMER_3R: u8 = 10;
const TICKS_24: u64 = 1 << 24;

/// The header both platforms share, as LogAndStream writes it: 51.2 Hz (divider 640), the
/// hardware and firmware, the enabled sensors (bytes 3-7) and the expansion board (214-216). The
/// calibration blocks (76-181), the BMP280's last two coefficient bytes (222-223) and the
/// pressure sensor ID (224) are 0xFF, never written, so the defaults apply. Everything else is 0:
/// no SD sync, no TCXO, no RTC difference, an initial timestamp of 0.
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
    h
}

fn shimmer3(firmware: (u16, u8, u8), sensors: u64, board: [u8; 3]) -> Vec<u8> {
    header(SHIMMER_3, firmware, sensors, board)
}

/// A Shimmer3R's header lists its records' channels, by channel ID, from byte 314.
fn shimmer3r(firmware: (u16, u8, u8), ids: &[u8], board: [u8; 3]) -> Vec<u8> {
    let mut h = header(SHIMMER_3R, firmware, 0, board);
    h[314] = ids.len() as u8;
    h[315..315 + ids.len()].copy_from_slice(ids);
    h
}

/// SDH_INITIAL_TIMESTAMP: byte 251 the most significant of five, then 255 down to 252.
fn set_initial_timestamp(h: &mut [u8], ticks: u64) {
    let b = ticks.to_le_bytes();
    h[252..256].copy_from_slice(&b[..4]);
    h[251] = b[4];
}

/// SDH_RTC_DIFF: eight bytes, big-endian.
fn set_rtc_difference(h: &mut [u8], ticks: u64) {
    h[44..52].copy_from_slice(&ticks.to_be_bytes());
}

/// A record: its 24-bit timestamp, little-endian, then its channels' bytes.
fn record(ticks: u64, fields: &[u8]) -> Vec<u8> {
    [&(ticks as u32).to_le_bytes()[..3], fields].concat()
}

fn file(header: &[u8], records: &[Vec<u8>]) -> Vec<u8> {
    [header.to_vec(), records.concat()].concat()
}

fn le16(v: i32) -> [u8; 2] {
    (v as u16).to_le_bytes()
}

fn be16(v: i32) -> [u8; 2] {
    (v as u16).to_be_bytes()
}

/// The whole file at once: the reader, its events, and the samples' values.
fn read(bytes: &[u8]) -> (SdDataFile, Vec<Event>, Vec<Vec<f64>>) {
    let mut sd = SdDataFile::new();
    let mut events = sd.receive(bytes);
    events.extend(sd.finish());
    let samples = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.values.clone()),
            _ => None,
        })
        .collect();
    (sd, events, samples)
}

/// The calibrated channels' names, in order.
fn names(sd: &SdDataFile) -> Vec<&'static str> {
    sd.channels()
        .iter()
        .filter(|c| c.format == Format::Calibrated)
        .map(|c| c.name)
        .collect()
}

fn value(sd: &SdDataFile, sample: &[f64], name: &str, format: Format) -> f64 {
    let i = sd
        .model()
        .channel_index(name, format)
        .unwrap_or_else(|| panic!("no {} {:?} among {:?}", name, format, names(sd)));
    sample[i]
}

fn raw(sd: &SdDataFile, sample: &[f64], name: &str) -> f64 {
    value(sd, sample, name, Format::Raw)
}

fn cal(sd: &SdDataFile, sample: &[f64], name: &str) -> f64 {
    value(sd, sample, name, Format::Calibrated)
}

/// The raw values of three channels.
fn raw3(sd: &SdDataFile, sample: &[f64], channels: [&str; 3]) -> [f64; 3] {
    channels.map(|c| raw(sd, sample, c))
}

fn cal3(sd: &SdDataFile, sample: &[f64], channels: [&str; 3]) -> [f64; 3] {
    channels.map(|c| cal(sd, sample, c))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

fn close3(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(&b).all(|(x, y)| close(*x, *y))
}

fn errors(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

const ACCEL_LN_XYZ: [&str; 3] = ["Accel_LN_X", "Accel_LN_Y", "Accel_LN_Z"];
const ACCEL_WR_XYZ: [&str; 3] = ["Accel_WR_X", "Accel_WR_Y", "Accel_WR_Z"];
const GYRO_XYZ: [&str; 3] = ["Gyro_X", "Gyro_Y", "Gyro_Z"];
const MAG_XYZ: [&str; 3] = ["Mag_X", "Mag_Y", "Mag_Z"];

// --- The header ----------------------------------------------------------------------------------

/// The device's identity, rate and settings, and all eight bytes of the derived sensors (40-42,
/// then 217-221), up to bit 63: every LogAndStream release this library reads writes all eight.
/// The header's MAC address, trial fields and configuration time are not read, decoding needs
/// none of them.
#[test]
fn a_header_gives_the_device_its_identity_rate_and_settings() {
    let mut h = shimmer3((1, 1, 5), GSR, [48, 3, 0]);
    h[0..2].copy_from_slice(&512u16.to_le_bytes());
    h[11] = 2 << 1; // GSR range 2
    h[40..43].copy_from_slice(&[0x01, 0x23, 0x45]);
    h[217..222].copy_from_slice(&[0x67, 0x89, 0xAB, 0xCD, 0xEF]);

    let (sd, events, samples) = read(&file(&h, &[record(100, &le16(2000))]));

    assert_eq!(
        events[0],
        Event::Initialised(
            "Shimmer3 GSR+ (SR48-3-0), LogAndStream v1.01.005, 64 Hz, SD data file, records of 5 bytes"
                .into()
        )
    );
    let m = sd.model();
    assert_eq!(m.hardware_version, SHIMMER_3);
    assert_eq!(m.firmware_identifier, 3);
    assert_eq!(m.firmware_version, (1, 1, 5));
    assert_eq!(m.sampling_rate, 64.0);
    assert_eq!(m.expansion_board, [48, 3, 0]);
    assert_eq!(m.gsr_range, 2);
    assert_eq!(m.derived_sensors, 0xEFCD_AB89_6745_2301);
    assert_eq!(cal(&sd, &samples[0], "GSR_Range"), 2.0);
}

/// A Shimmer3's records are laid out from its enabled sensors, in ShimmerSDLog's fixed order, each
/// with its own type: low-noise accel, battery, GSR, gyro (big-endian), and an older board's
/// LSM303DLHC mag big-endian in the order X, Z, Y. 25 bytes.
#[test]
fn a_shimmer3_records_layout_follows_its_enabled_sensors_in_the_javas_order() {
    let h = shimmer3((1, 1, 5), ACCEL_LN | GYRO | MAG | BATTERY | GSR, [31, 4, 0]);
    let fields = [
        &le16(100)[..],
        &le16(101),
        &le16(102),
        &le16(2500), // battery
        &le16(2000), // GSR
        &be16(-300),
        &be16(200),
        &be16(-100),
        &be16(11),  // mag X
        &be16(-33), // Z
        &be16(22),  // Y
    ]
    .concat();

    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

    assert_eq!(sd.model().packet_size, 25);
    let s = &samples[0];
    assert_eq!(raw3(&sd, s, ACCEL_LN_XYZ), [100.0, 101.0, 102.0]);
    assert_eq!(raw(&sd, s, "Battery"), 2500.0);
    assert_eq!(raw(&sd, s, "GSR_Skin_Resistance"), 2000.0);
    assert_eq!(raw3(&sd, s, GYRO_XYZ), [-300.0, 200.0, -100.0]);
    assert_eq!(raw3(&sd, s, MAG_XYZ), [11.0, 22.0, -33.0]);
}

/// A board with the newer sensors (here SR48-3-0) logs its LSM303AHTR mag little-endian, X, Y, Z,
/// and carries a BMP280, whose 24 coefficient bytes are 160-181 and then 222-223.
#[test]
fn a_newer_board_logs_its_mag_x_y_z_and_its_bmp280_takes_all_24_coefficient_bytes() {
    let mut h = shimmer3((1, 1, 5), MAG | BMPX80, [48, 3, 0]);
    // dig_T1 to dig_P9, little-endian: Bosch's defaults but for dig_P9, in 222-223.
    let words: [i32; 12] = [
        27504, 26435, -1000, 36477, -10685, 3024, 2855, 140, -7, 15500, -14600, 5000,
    ];
    let coefficients: Vec<u8> = words.iter().flat_map(|&w| le16(w)).collect();
    h[160..182].copy_from_slice(&coefficients[..22]);
    h[222..224].copy_from_slice(&coefficients[22..]);
    let (ut, up) = (32493u32, 6642368u32);
    let fields = [
        &le16(11)[..],
        &le16(22),
        &le16(-33),
        &be16(ut as i32), // temperature, then pressure, big-endian
        &up.to_be_bytes()[1..],
    ]
    .concat();

    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

    let s = &samples[0];
    assert_eq!(sd.model().pressure_sensor(), Some(PRESSURE_SENSOR_BMP280));
    assert_eq!(raw3(&sd, s, MAG_XYZ), [11.0, 22.0, -33.0]);
    assert_eq!(raw(&sd, s, "Pressure_BMP280"), up as f64);
    assert_eq!(raw(&sd, s, "Temperature_BMP280"), ut as f64);
    let (pa, celsius) = Bmp280::parse(&coefficients)
        .unwrap()
        .compensate(up as f64, ut as f64);
    assert!(same(cal(&sd, s, "Pressure_BMP280"), pa / 1000.0));
    assert!(same(cal(&sd, s, "Temperature_BMP280"), celsius));
    let mut default_p9 = coefficients.clone();
    default_p9[22..].copy_from_slice(&le16(6000));
    let without_222 = Bmp280::parse(&default_p9).unwrap();
    assert_ne!(
        without_222.compensate(up as f64, ut as f64).0,
        pa,
        "222-223 count"
    );
}

/// The four calibration blocks, 21 bytes each (offsets and sensitivities as big-endian i16, then
/// the alignment as nine i8 / 100), calibrate their own sensors: wide-range accel from 76, gyro
/// from 97 (its sensitivity x100), mag from 118, low-noise accel from 139.
#[test]
fn the_four_calibration_blocks_each_calibrate_their_own_sensor() {
    fn block(offset: [i32; 3], sensitivity: i32) -> Vec<u8> {
        let mut b: Vec<u8> = offset
            .iter()
            .chain(&[sensitivity; 3])
            .flat_map(|&v| be16(v))
            .collect();
        b.extend([100, 0, 0, 0, 100, 0, 0, 0, 100]); // aligned with the board
        b
    }
    let mut h = shimmer3((1, 1, 5), ACCEL_LN | ACCEL_WR | GYRO | MAG, [48, 3, 0]);
    h[76..97].copy_from_slice(&block([1, 2, 3], 50));
    h[97..118].copy_from_slice(&block([4, 5, 6], 10000));
    h[118..139].copy_from_slice(&block([7, 8, 9], 10));
    h[139..160].copy_from_slice(&block([10, 11, 12], 100));
    // In the record's order: low-noise accel, gyro, wide-range accel, mag; each one unit a side.
    let fields = [
        [110, 211, 312].map(le16).concat(),
        [104, 205, 306].map(be16).concat(),
        [51, 102, 153].map(le16).concat(),
        [17, 28, 39].map(le16).concat(),
    ]
    .concat();

    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

    let s = &samples[0];
    for channels in [ACCEL_LN_XYZ, GYRO_XYZ, ACCEL_WR_XYZ, MAG_XYZ] {
        let got = cal3(&sd, s, channels);
        assert!(close3(got, [1.0, 2.0, 3.0]), "{:?}: {:?}", channels, got);
    }
    let m = sd.model();
    for (sensor, offset) in [
        (SENSOR_LSM303_ACCEL, [1.0, 2.0, 3.0]),
        (SENSOR_MPU9X50_GYRO, [4.0, 5.0, 6.0]),
        (SENSOR_LSM303_MAG, [7.0, 8.0, 9.0]),
        (SENSOR_ANALOG_ACCEL, [10.0, 11.0, 12.0]),
    ] {
        let c = m.calibration(sensor, 0).unwrap();
        assert_eq!(c.current_offset, Some(offset), "sensor {}", sensor);
    }
}

/// LogAndStream logs no MPL channels: the MPL temperature bit (17) is cleared and the bits above
/// 23 (the MPL gyro is 39) are not read, so only the low-noise accel is in the record.
#[test]
fn a_logandstream_file_carries_no_mpl_channels() {
    let h = shimmer3(
        (1, 1, 5),
        ACCEL_LN | MPL_TEMPERATURE | GYRO_MPU_MPL,
        [48, 3, 0],
    );
    let fields = [0x10, 0x20, 0x30].map(le16).concat();

    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

    assert_eq!(sd.model().packet_size, 9);
    assert_eq!(
        names(&sd),
        [
            "Clock 3_LSB",
            "Timestamp",
            "Accel_LN_X",
            "Accel_LN_Y",
            "Accel_LN_Z"
        ]
    );
    assert_eq!(raw3(&sd, &samples[0], ACCEL_LN_XYZ), [16.0, 32.0, 48.0]);
}

/// A Shimmer3R's record follows the header's channel table, each channel sized by its ID, from any
/// LogAndStream release, with a 3-byte timestamp: low-noise accel and gyro, battery, the high-g
/// accel (12 bits in two bytes each), BMP390 temperature and pressure, and GSR, 31 bytes.
#[test]
fn a_shimmer3r_record_follows_the_channel_table_in_its_header() {
    let ids = [
        0x00, 0x01, 0x02, 0x0A, 0x0B, 0x0C, 0x03, 0x14, 0x15, 0x16, 0x1A, 0x1B, 0x1C,
    ];
    let h = shimmer3r((0, 1, 0), &ids, [48, 8, 1]);
    let fields = [
        [-1, 2, -3, 4, -5, 6, 3000].map(le16).concat(),
        vec![0x12, 0x30, 0x7F, 0xF0, 0x80, 0x00], // high-g
        vec![0x00, 0x00, 0x19, 0x00, 0xA8, 0x61], // temperature, pressure
        le16(2000).to_vec(),
    ]
    .concat();

    let (sd, _, samples) = read(&file(&h, &[record(0x123456, &fields)]));

    assert_eq!(sd.model().packet_size, 31);
    assert_eq!(sd.model().channel_ids, ids);
    let s = &samples[0];
    assert_eq!(raw(&sd, s, "Clock 3_LSB"), 0x123456 as f64);
    assert_eq!(raw3(&sd, s, ACCEL_LN_XYZ), [-1.0, 2.0, -3.0]);
    assert_eq!(raw3(&sd, s, GYRO_XYZ), [4.0, -5.0, 6.0]);
    assert_eq!(raw(&sd, s, "Battery"), 3000.0);
    assert_eq!(raw(&sd, s, "Temperature_BMP390"), 1638400.0);
    assert_eq!(raw(&sd, s, "Pressure_BMP390"), 6400000.0);
    assert_eq!(raw(&sd, s, "GSR_Skin_Resistance"), 2000.0);
}

/// The LSM6DSV gyro has six ranges: bits 0-1 in config setup byte 2 (header byte 10), bit 2 in
/// setup byte 4 (header byte 12). Ranges 4 and 5 are not ranges 0 and 1: each is decoded with its
/// own default sensitivity (14, 7; 114 for range 1).
#[test]
fn the_shimmer3r_gyro_range_takes_its_third_bit_from_config_setup_byte_4() {
    for (range, setup2, setup4, sensitivity) in [
        (4, 0x00, 0x04, 14.0),
        (5, 0x01, 0x04, 7.0),
        (1, 0x01, 0x00, 114.0),
    ] {
        let mut h = shimmer3r((1, 1, 16), &[0x0A, 0x0B, 0x0C], [48, 8, 1]);
        h[10] = setup2;
        h[12] = setup4;
        let fields = [1400; 3].map(le16).concat();

        let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

        assert_eq!(sd.model().gyro_range, range);
        // The LSM6DSV's alignment flips X and Z.
        let u = 1400.0 / sensitivity;
        let got = cal3(&sd, &samples[0], GYRO_XYZ);
        assert!(close3(got, [-u, u, -u]), "range {}: {:?}", range, got);
    }
}

/// The LSM6DSV low-noise accel's range is bits 6-7 of config setup byte 3 (header byte 11), and
/// the header's calibration block (139) is read into that range's slot (DEV-1163; the Java's
/// ADV_API_00083). Read as ±2 g whatever the range, a blank block decoded a ±16 g file 8x too
/// small, and a populated one gave the right values from the ±2 g slot.
#[test]
fn the_shimmer3r_low_noise_accel_range_comes_from_config_setup_byte_3() {
    let ids = [0x00, 0x01, 0x02];
    // 10 m/s² at ±16 g, 1.25 at ±2 g.
    let fields = [2090, 0, 0].map(le16).concat();
    for (range, sensitivity) in [(0, 1672.0), (1, 836.0), (2, 418.0), (3, 209.0)] {
        let mut h = shimmer3r((1, 1, 18), &ids, [48, 8, 1]);
        h[11] = range << 6;

        let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

        assert_eq!(sd.model().accel_range, range);
        // The LSM6DSV's alignment flips X and Z.
        let got = cal3(&sd, &samples[0], ACCEL_LN_XYZ);
        let want = [-2090.0 / sensitivity, 0.0, 0.0];
        assert!(close3(got, want), "range {}: {:?}", range, got);
    }

    // A block as the firmware writes it, at ±16 g: no offset, a sensitivity of 200 on each axis,
    // the default alignment. It is that range's calibration; ±2 g keeps its default.
    let mut h = shimmer3r((1, 1, 18), &ids, [48, 8, 1]);
    h[11] = 3 << 6;
    let alignment = [-100i8, 0, 0, 0, 100, 0, 0, 0, -100].map(|v| v as u8);
    let block = [vec![0; 6], [200; 3].map(be16).concat(), alignment.to_vec()].concat();
    h[139..160].copy_from_slice(&block);

    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

    let read_at = |range| {
        let c = sd
            .model()
            .calibration(SENSOR_LSM6DSV_ACCEL_LN, range)
            .unwrap();
        c.current_sensitivity.map(|s| s[0][0])
    };
    assert_eq!(read_at(3), Some(200.0));
    assert_eq!(read_at(0), None);
    let got = cal3(&sd, &samples[0], ACCEL_LN_XYZ);
    assert!(close3(got, [-2090.0 / 200.0, 0.0, 0.0]), "{:?}", got);
}

/// A refusal case: its name, hardware, firmware identifier and version, and what the ERROR says.
type RefusedFile<'a> = (&'a str, u8, u8, (u16, u8, u8), &'a str);

/// Files this library does not read, one ERROR each and no records: SDLog firmware (whatever its
/// version, old or new), LogAndStream before v0.1.0, its first release, on a Shimmer3, and other
/// hardware or firmware.
#[test]
fn files_from_other_firmware_or_hardware_are_refused() {
    let not_logandstream = "is not LogAndStream";
    let cases: [RefusedFile; 10] = [
        ("SDLog v0.5.43", SHIMMER_3, 2, (0, 5, 43), not_logandstream),
        ("SDLog v0.8.68", SHIMMER_3, 2, (0, 8, 68), not_logandstream),
        ("SDLog v0.11.5", SHIMMER_3, 2, (0, 11, 5), not_logandstream),
        (
            "LogAndStream v0.0.9",
            SHIMMER_3,
            3,
            (0, 0, 9),
            "older than LogAndStream v0.01.000",
        ),
        ("SR30", 4, 3, (1, 1, 5), "not a Shimmer3 or Shimmer3R"),
        ("Shimmer2R", 2, 3, (1, 1, 5), "not a Shimmer3 or Shimmer3R"),
        ("GQ 802.15.4", SHIMMER_3, 9, (1, 1, 5), not_logandstream),
        ("GQ BLE", SHIMMER_3, 5, (1, 1, 5), not_logandstream),
        ("StroKare", SHIMMER_3, 15, (1, 1, 5), not_logandstream),
        ("BtStream", SHIMMER_3, 1, (1, 1, 5), not_logandstream),
    ];
    for (what, hardware, firmware_id, firmware, why) in cases {
        let mut h = header(hardware, firmware, GSR, [48, 3, 0]);
        h[35] = firmware_id;

        let (_, events, samples) = read(&file(&h, &[record(100, &le16(2000))]));

        assert!(samples.is_empty(), "{}", what);
        assert!(
            matches!(&events[..], [Event::Error(m)] if m.contains(why)),
            "{}: {:?}",
            what,
            events
        );
    }
}

/// A file that ends before its header does: before the hardware version that sizes the header,
/// inside a Shimmer3's 256 bytes, and a Shimmer3R's cut at 256, which is not read as a Shimmer3's.
#[test]
fn a_file_that_ends_inside_its_header_is_an_error_at_its_end() {
    let shimmer3 = shimmer3((1, 1, 5), GSR, [48, 3, 0]);
    let shimmer3r = shimmer3r((1, 1, 16), &[0x1C], [48, 8, 1]);
    for bytes in [
        &shimmer3[..31],
        &shimmer3[..39],
        &shimmer3[..200],
        &shimmer3r[..256],
    ] {
        let (_, events, _) = read(bytes);
        let expected = format!(
            "the file ends inside its header, after {} byte(s)",
            bytes.len()
        );
        assert_eq!(events, [Event::Error(expected)]);
    }
}

/// Files a stricter reader might refuse, the Java's ShimmerSDLog reads, and so does this library:
/// a file with no records (INITIALISED, then nothing), a sampling divider of 0 (an infinite rate,
/// the records still read), and a header that enables no channels (records of a timestamp alone),
/// on either platform.
#[test]
fn an_empty_file_a_zero_divider_and_no_channels_are_read_not_refused() {
    let h = shimmer3((1, 1, 5), GSR, [48, 3, 0]);
    let (sd, events, _) = read(&h);
    assert!(
        matches!(&events[..], [Event::Initialised(_)]),
        "{:?}",
        events
    );
    assert_eq!(sd.records(), 0);

    let mut zero = h.clone();
    zero[0..2].fill(0);
    let records = [record(100, &le16(2000)), record(740, &le16(2000))];
    let (sd, events, samples) = read(&file(&zero, &records));
    assert!(errors(&events).is_empty());
    assert!(sd.model().sampling_rate.is_infinite());
    let ticks: Vec<f64> = samples.iter().map(|s| raw(&sd, s, "Timestamp")).collect();
    assert_eq!(ticks, [0.0, 640.0]);

    for h in [
        shimmer3((1, 1, 5), 0, [48, 3, 0]),
        shimmer3r((1, 1, 16), &[], [48, 8, 1]),
    ] {
        let (sd, events, samples) = read(&file(&h, &[record(100, &[]), record(740, &[])]));
        assert!(errors(&events).is_empty());
        assert_eq!(sd.model().packet_size, 3);
        assert_eq!(names(&sd), ["Clock 3_LSB", "Timestamp"]);
        assert_eq!(samples.len(), 2);
    }
}

/// The ExG chips' registers are bytes 56-65 (chip 1) and 66-75 (chip 2), on both platforms; they
/// decide the mode, which names the channels, and each channel's gain. All zero on a header from
/// a board without ExG.
#[test]
fn the_exg_registers_come_from_the_header_and_name_the_channels() {
    let ecg = (
        [2, 160, 16, 64, 64, 45, 0, 0, 2, 3],
        [2, 160, 16, 64, 71, 0, 0, 0, 2, 1],
    );
    let mut h = shimmer3((1, 1, 5), EXG1_24BIT | EXG2_24BIT, [47, 3, 0]);
    h[56..66].copy_from_slice(&ecg.0);
    h[66..76].copy_from_slice(&ecg.1);
    let fields = [
        &[0x00][..],
        &[0x00, 0x10, 0x00], // chip 1: 4096
        &[0xFF, 0xF0, 0x00], // -4096
        &[0x00],
        &[0x00, 0x00, 0x01],
        &[0x00, 0x00, 0x02],
    ]
    .concat();

    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

    let chips = sd.model().exg_chips;
    assert_eq!((chips[0].registers, chips[1].registers), ecg);
    assert_eq!(exg_mode(&chips, [true, true, false, false]), ExgMode::Ecg);
    assert_eq!(chips[0].gain(0), 4);
    let channels = names(&sd);
    for name in [
        "ECG_LL-RA_24BIT",
        "ECG_LA-RA_24BIT",
        "ECG_Vx-RL_24BIT",
        "ECG_LL-LA_24BIT",
    ] {
        assert!(channels.contains(&name), "{} among {:?}", name, channels);
    }
    let per_count = exg_millivolts_per_count(4, false);
    let s = &samples[0];
    assert!(same(cal(&sd, s, "ECG_LL-RA_24BIT"), 4096.0 * per_count));
    assert!(close(cal(&sd, s, "ECG_LL-LA_24BIT"), 8192.0 * per_count));

    let (sd, _, _) = read(&shimmer3((1, 1, 5), GSR, [48, 3, 0]));
    assert!(sd.model().exg_chips.iter().all(|c| c.registers == [0; 10]));

    let test_signal = [2, 163, 16, 5, 5, 0, 0, 0, 2, 1];
    let mut h = shimmer3r(
        (1, 1, 16),
        &[0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22],
        [47, 8, 1],
    );
    h[56..66].copy_from_slice(&test_signal);
    h[66..76].copy_from_slice(&test_signal);
    let (sd, _, _) = read(&h);
    assert_eq!(
        exg_mode(&sd.model().exg_chips, [true, true, false, false]),
        ExgMode::TestSignal
    );
    let channels = names(&sd);
    for name in [
        "Test_CHIP1_CH1_24BIT",
        "Test_CHIP1_CH2_24BIT",
        "Test_CHIP2_CH1_24BIT",
        "Test_CHIP2_CH2_24BIT",
    ] {
        assert!(channels.contains(&name), "{} among {:?}", name, channels);
    }
}

// --- The pressure sensor -------------------------------------------------------------------------

/// A pressure case: hardware, firmware version, expansion board, the header's pressure byte, and
/// the sensor the library should take it for.
type PressureCase = (u8, (u16, u8, u8), [u8; 3], u8, Option<u8>);

/// Which pressure sensor a file's pressure channels are decoded for. Header byte 224 names it from
/// LogAndStream v1.01.006 on a Shimmer3 and v1.01.018 on a Shimmer3R (the version numbers overlap,
/// so the gate checks the hardware): bits 0-6 the sensor, numbered as the coefficients reply
/// numbers them, bit 7 that the firmware inferred it from the board, 0xFE none fitted, 0xFF not
/// recorded. Otherwise, or where the firmware is older, the board decides: on a Shimmer3 its IMU
/// generation, on a Shimmer3R its SR number and the firmware (a BMP581 from v1.01.006). An ID the
/// platform does not carry, or does not know, gives no sensor, with no fallback to the board, and
/// the channels are left uncalibrated under the platform's default name (the Java's
/// isPressureSensorCalibratable): a Shimmer3R's the BMP390's, a Shimmer3's the BMP180's.
#[test]
fn the_pressure_sensor_is_the_headers_where_the_firmware_records_it_else_the_boards() {
    let (bmp180, bmp280, bmp390, bmp581) = (
        Some(PRESSURE_SENSOR_BMP180),
        Some(PRESSURE_SENSOR_BMP280),
        Some(PRESSURE_SENSOR_BMP390),
        Some(PRESSURE_SENSOR_BMP581),
    );
    let (newer, older) = ([31, 6, 0], [31, 5, 0]); // a Shimmer3's IMU generation, by SR31's revision
    let (sr48_8_1, sr48_8_2) = ([48, 8, 1], [48, 8, 2]); // a Shimmer3R's BMP390 and BMP581 boards
    #[rustfmt::skip]
    let cases: [PressureCase; 32] = [
        (SHIMMER_3, (1, 1, 6), newer, 0x00, bmp180),
        (SHIMMER_3, (1, 1, 6), older, 0x01, bmp280),
        (SHIMMER_3, (1, 1, 6), newer, 0x01, bmp280),
        (SHIMMER_3, (1, 1, 6), newer, 0xFE, None),
        (SHIMMER_3, (1, 1, 6), newer, 0x04, None),
        (SHIMMER_3, (1, 1, 6), newer, 0x03, None), // a BMP581 is not a Shimmer3's
        (SHIMMER_3, (1, 1, 18), newer, 0x00, bmp180),
        (SHIMMER_3, (1, 1, 5), newer, 0x00, bmp280), // not recorded before v1.01.006
        (SHIMMER_3, (1, 1, 6), newer, 0xFF, bmp280),
        (SHIMMER_3, (1, 1, 6), older, 0xFF, bmp180),
        (SHIMMER_3R, (1, 1, 6), sr48_8_1, 0x03, bmp390), // not recorded before v1.01.018
        (SHIMMER_3R, (1, 1, 17), sr48_8_1, 0x03, bmp390),
        (SHIMMER_3R, (1, 1, 18), sr48_8_1, 0x03, bmp581),
        (SHIMMER_3R, (1, 2, 0), sr48_8_1, 0x03, bmp581),
        (SHIMMER_3R, (2, 0, 0), sr48_8_1, 0x03, bmp581),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x02, bmp390),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x03, bmp581),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0xFF, bmp581),
        (SHIMMER_3R, (1, 1, 18), sr48_8_1, 0xFF, bmp390),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x83, bmp581), // inferred
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x04, None),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x7D, None),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x7E, None),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x7F, None),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x84, None),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0xFE, None),
        (SHIMMER_3R, (1, 1, 18), sr48_8_2, 0x01, None), // a BMP280 is not a Shimmer3R's
        (SHIMMER_3R, (1, 1, 6), sr48_8_2, 0xFF, bmp581),
        (SHIMMER_3R, (1, 1, 5), sr48_8_2, 0xFF, bmp390), // no BMP581 before v1.01.006
        (SHIMMER_3R, (1, 1, 6), [38, 4, 2], 0xFF, bmp581),
        (SHIMMER_3R, (1, 1, 6), [48, 7, 2], 0xFF, bmp581),
        (SHIMMER_3R, (1, 1, 6), [48, 8, 0], 0xFF, bmp390),
    ];
    for (hardware, firmware, board, byte_224, expected) in cases {
        let case = format!(
            "hardware {}, v{:?}, SR{:?}, byte 224 0x{:02X}",
            hardware, firmware, board, byte_224
        );
        let mut h = if hardware == SHIMMER_3 {
            shimmer3(firmware, BMPX80, board)
        } else {
            shimmer3r(firmware, &[0x1B, 0x1A], board)
        };
        h[224] = byte_224;
        // Temperature and pressure: 2 and 3 bytes on a Shimmer3, 3 and 3 on a Shimmer3R.
        let fields = vec![0x12; if hardware == SHIMMER_3 { 5 } else { 6 }];

        let (sd, events, samples) = read(&file(&h, &[record(100, &fields), record(740, &fields)]));

        assert!(errors(&events).is_empty(), "{}", case);
        assert_eq!(sd.model().pressure_sensor(), expected, "{}", case);
        let decoded: Vec<&str> = names(&sd)
            .into_iter()
            .filter(|n| n.starts_with("Pressure") || n.starts_with("Temperature"))
            .collect();
        let expected_names: &[&str] = match expected {
            Some(PRESSURE_SENSOR_BMP280) => &["Pressure_BMP280", "Temperature_BMP280"],
            Some(PRESSURE_SENSOR_BMP390) => &["Pressure_BMP390", "Temperature_BMP390"],
            Some(PRESSURE_SENSOR_BMP581) => &["Pressure_BMP581", "Temperature_BMP581"],
            None if hardware == SHIMMER_3R => &["Pressure_BMP390", "Temperature_BMP390"],
            _ => &["Pressure_BMP180", "Temperature_BMP180"],
        };
        assert_eq!(decoded, expected_names, "{}", case);
        assert_eq!(samples.len(), 2, "{}", case);
    }
}

/// Each channel takes its bytes, so that the channels after it stay in place: a Shimmer3's
/// BMP180 (then the firmware's heart rate), a Shimmer3R's BMP581 (then GSR), and a Shimmer3R
/// channel ID nobody knows, read as two bytes, as the Java reads it, and decoded to nothing.
#[test]
fn each_channel_takes_its_bytes_and_one_nobody_knows_takes_two() {
    let h = shimmer3((1, 1, 5), BMPX80 | ECG_TO_HR_FW, [31, 4, 0]);
    let fields = [0x12, 0x34, 0x56, 0x78, 0x9A, 72];
    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));
    assert_eq!(sd.model().pressure_sensor(), Some(PRESSURE_SENSOR_BMP180));
    assert_eq!(sd.model().packet_size, 9);
    assert_eq!(
        names(&sd),
        [
            "Clock 3_LSB",
            "Timestamp",
            "Pressure_BMP180",
            "Temperature_BMP180",
            "ECGtoHR_FW"
        ]
    );
    assert_eq!(raw(&sd, &samples[0], "Temperature_BMP180"), 0x1234 as f64);
    assert_eq!(raw(&sd, &samples[0], "Pressure_BMP180"), 0x56789A as f64);
    assert_eq!(cal(&sd, &samples[0], "ECGtoHR_FW"), 72.0);

    let mut h = shimmer3r((1, 1, 18), &[0x1B, 0x1A, 0x1C], [48, 8, 2]);
    h[224] = 0x03; // a BMP581
    h[11] = 1 << 1; // GSR range 1
    let fields = [&[0x00, 0xA8, 0x61, 0x00, 0x00, 0x19][..], &le16(2000)].concat();
    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));
    assert_eq!(sd.model().packet_size, 11);
    assert_eq!(cal(&sd, &samples[0], "Pressure_BMP581"), 100.0);
    assert_eq!(cal(&sd, &samples[0], "Temperature_BMP581"), 25.0);
    assert_eq!(raw(&sd, &samples[0], "GSR_Skin_Resistance"), 2000.0);
    assert_eq!(raw(&sd, &samples[0], "GSR_Range"), 1.0);

    let h = shimmer3r((1, 1, 16), &[0x7F, 0x1C], [48, 8, 1]);
    let (sd, _, samples) = read(&file(&h, &[record(100, &[0xAA, 0xBB, 0xD0, 0x07])]));
    assert_eq!(sd.model().packet_size, 7);
    assert_eq!(
        names(&sd),
        [
            "Clock 3_LSB",
            "Timestamp",
            "GSR_Range",
            "GSR_Skin_Resistance",
            "GSR_Skin_Conductance"
        ]
    );
    assert_eq!(raw(&sd, &samples[0], "GSR_Skin_Resistance"), 2000.0);
}

/// A BMP390's words are the record's, in whichever order the channel table gives them, kept raw
/// (0xFE5556 is a temperature word, not a negative number) and compensated with the coefficients
/// in header bytes 160-180, here a real unit's.
#[test]
fn a_bmp390s_words_are_kept_and_compensated_in_either_channel_order() {
    let coefficients = repo_bytes("tests/data/sd/shimmer3r_bmp390_gsr.bin")[160..182].to_vec();
    let bmp390 = Bmp390::parse(&coefficients).unwrap();
    let words = [(6400000u32, 1638400u32), (0xFFFFFF, 0xFE5556)];
    for pressure_first in [true, false] {
        let ids = if pressure_first {
            [0x1B, 0x1A]
        } else {
            [0x1A, 0x1B]
        };
        let mut h = shimmer3r((1, 1, 6), &ids, [48, 8, 1]);
        h[160..182].copy_from_slice(&coefficients);
        let records: Vec<Vec<u8>> = words
            .iter()
            .zip([100, 740])
            .map(|(&(up, ut), ticks)| {
                let (p, t) = (&up.to_le_bytes()[..3], &ut.to_le_bytes()[..3]);
                let fields = if pressure_first { [p, t] } else { [t, p] };
                record(ticks, &fields.concat())
            })
            .collect();

        let (sd, _, samples) = read(&file(&h, &records));

        for (s, &(up, ut)) in samples.iter().zip(&words) {
            let case = format!("pressure first {}, {:x} {:x}", pressure_first, up, ut);
            assert_eq!(raw(&sd, s, "Pressure_BMP390"), up as f64, "{}", case);
            assert_eq!(raw(&sd, s, "Temperature_BMP390"), ut as f64, "{}", case);
            let (pa, celsius) = bmp390.compensate(up as f64, ut as f64);
            assert!(
                same(cal(&sd, s, "Pressure_BMP390"), pa / 1000.0),
                "{}",
                case
            );
            assert!(same(cal(&sd, s, "Temperature_BMP390"), celsius), "{}", case);
        }
    }
}

// --- Decoding the records ------------------------------------------------------------------------

/// Every type a record's fields are read as, at its limits, with its sign and byte order: i16 and
/// u14 little-endian, i24 and i16 big-endian (ExG), u24 little-endian (BMP390) on a Shimmer3R;
/// u12 little-endian, i16 big-endian (gyro), u16 and u24 big-endian (BMP280) on a Shimmer3.
#[test]
fn each_field_type_is_read_with_its_sign_and_byte_order() {
    // ExG chip 1 at 24 bits and chip 2 at 16, which a zeroed chip leaves as custom channels.
    let ids = [
        0x00, 0x01, 0x02, 0x0D, 0x1D, 0x1E, 0x1F, 0x20, 0x25, 0x26, 0x1A, 0x1B,
    ];
    let h = shimmer3r((1, 1, 16), &ids, [47, 8, 1]);
    let fields = [
        &[0xFF, 0x7F, 0x00, 0x80, 0xFE, 0xFF][..], // 32767, -32768, -2
        &[0xFF, 0x3F],                             // 0x3FFF
        &[0xFE, 0xFF, 0xFF, 0xFD, 0x7F, 0xFF, 0xFF], // status 0xFE, -3, 8388607
        &[0x01, 0xFF, 0xFE, 0x12, 0x34],           // status 1, -2, 0x1234
        &[0x01, 0x02, 0x03, 0xFF, 0xFF, 0xFF],     // 0x030201, 0xFFFFFF
    ]
    .concat();
    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));
    let s = &samples[0];
    assert_eq!(raw3(&sd, s, ACCEL_LN_XYZ), [32767.0, -32768.0, -2.0]);
    assert_eq!(raw(&sd, s, "Ext_Exp_A0"), 16383.0);
    assert_eq!(raw(&sd, s, "ECG_EMG_Status1"), 254.0);
    assert_eq!(raw(&sd, s, "ExG1_CH1_24BIT"), -3.0);
    assert_eq!(raw(&sd, s, "ExG1_CH2_24BIT"), 8388607.0);
    assert_eq!(raw(&sd, s, "ECG_EMG_Status2"), 1.0);
    assert_eq!(raw(&sd, s, "ExG2_CH1_16BIT"), -2.0);
    assert_eq!(raw(&sd, s, "ExG2_CH2_16BIT"), 4660.0);
    assert_eq!(raw(&sd, s, "Temperature_BMP390"), 197121.0);
    assert_eq!(raw(&sd, s, "Pressure_BMP390"), 16777215.0);

    let h = shimmer3((1, 1, 5), ACCEL_LN | GYRO | BMPX80, [48, 3, 0]);
    let fields = [
        &[0x34, 0x02, 0xFF, 0x0F, 0x00, 0x00][..], // 0x234, 4095, 0
        &[0xFF, 0xFE, 0x80, 0x00, 0x7F, 0xFF],     // -2, -32768, 32767
        &[0xFF, 0x01, 0x01, 0x02, 0x03],           // 0xFF01, 0x010203
    ]
    .concat();
    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));
    let s = &samples[0];
    assert_eq!(raw3(&sd, s, ACCEL_LN_XYZ), [564.0, 4095.0, 0.0]);
    assert_eq!(raw3(&sd, s, GYRO_XYZ), [-2.0, -32768.0, 32767.0]);
    assert_eq!(raw(&sd, s, "Temperature_BMP280"), 65281.0);
    assert_eq!(raw(&sd, s, "Pressure_BMP280"), 66051.0);
}

/// A Shimmer3 file on an older board, its calibration blocks never written: the low-noise accel
/// decodes on the KXRB5-2042's defaults (offset 2047, 83 counts per m/s^2, X and Y swapped and
/// every axis flipped), and GSR on range 1 by the amplifier equation. The header's initial
/// timestamp (1000) is when the file was created, 900 ticks after the first record (100) was
/// sampled, which keeps its own counter time; so do the others. With an RTC difference set, each
/// record's real time is its timestamp plus that difference; without, there is no real-time
/// channel.
#[test]
fn a_shimmer3_file_decodes_on_its_defaults_and_each_record_keeps_its_counter_time() {
    let rtc = 55605813443136; // 2023, in ticks
    for rtc_difference in [0, rtc] {
        let mut h = shimmer3((1, 1, 5), ACCEL_LN | GSR, [31, 4, 0]);
        h[11] = 1 << 1;
        set_initial_timestamp(&mut h, 1000);
        set_rtc_difference(&mut h, rtc_difference);
        let records: Vec<Vec<u8>> = [(100, 11), (612, 12), (1124, 13)]
            .iter()
            .map(|&(ticks, x)| {
                let fields = [le16(x), le16(101), le16(102), le16(2000)].concat();
                record(ticks, &fields)
            })
            .collect();

        let (sd, _, samples) = read(&file(&h, &records));

        let first = cal3(&sd, &samples[0], ACCEL_LN_XYZ);
        assert!(
            close3(first, [1946.0 / 83.0, 2036.0 / 83.0, 1945.0 / 83.0]),
            "{:?}",
            first
        );
        assert!(close(cal(&sd, &samples[1], "Accel_LN_Y"), 2035.0 / 83.0));
        assert!(close(cal(&sd, &samples[2], "Accel_LN_Y"), 2034.0 / 83.0));
        let kohms = 287.0 / ((2000.0 * 3.0 / 4095.0) / 0.5 - 1.0);
        let microsiemens = cal(&sd, &samples[0], "GSR_Skin_Conductance");
        assert!(close(microsiemens, 1000.0 / kohms), "{}", microsiemens);

        for (s, ticks) in samples.iter().zip([100.0, 612.0, 1124.0]) {
            assert_eq!(raw(&sd, s, "Timestamp"), ticks);
            assert_eq!(cal(&sd, s, "Timestamp"), ticks / 32768.0 * 1000.0);
            if rtc_difference == 0 {
                assert!(sd.model().channel_index("RealTime", Format::Raw).is_none());
            } else {
                let real = ticks + rtc as f64;
                assert_eq!(raw(&sd, s, "RealTime"), real);
                assert_eq!(cal(&sd, s, "RealTime"), real / 32768.0 * 1000.0);
            }
        }
    }
}

/// A file from a board with the TCXO (header byte 17, bit 4): the real-time clock is counted at
/// the TCXO's 16.369 MHz / 64 = 255765.625 Hz, while the timestamp stays at 32768 Hz.
#[test]
fn with_the_tcxo_the_real_time_is_on_the_tcxo_clock_and_the_timestamp_is_not() {
    let rtc = 55605813443136;
    let mut h = shimmer3((1, 1, 5), ACCEL_LN | GSR, [31, 4, 0]);
    h[17] = 1 << 4;
    set_initial_timestamp(&mut h, 1000);
    set_rtc_difference(&mut h, rtc);
    let fields = [le16(11), le16(101), le16(102), le16(2000)].concat();
    let bytes = file(&h, &[record(100, &fields), record(612, &fields)]);

    let mut f = TracedSdDataFile::new("sd_tcxo_real_time");
    let mut events = f.receive(&bytes);
    events.extend(f.finish());

    assert!(errors(&events).is_empty());
    let samples: Vec<&Vec<f64>> = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(&s.values),
            _ => None,
        })
        .collect();
    for (s, ticks) in samples.iter().zip([100.0, 612.0]) {
        assert_eq!(cal(&f, s, "Timestamp"), ticks / 32768.0 * 1000.0);
        let real = ticks + rtc as f64;
        assert_eq!(raw(&f, s, "RealTime"), real);
        assert_eq!(cal(&f, s, "RealTime"), real / 255765.625 * 1000.0);
    }
}

/// An ExG board SR47-1-1 runs its TCXO at 20 MHz: the Java's getSamplingClockFreq gives 20 MHz /
/// 64 = 312500 Hz for it (ShimmerObject.isTcxoClock20MHz), and its real-time clock is counted at
/// that rate.
#[test]
fn an_sr47_1_1_boards_tcxo_runs_at_20_mhz() {
    let rtc = 55605813443136;
    let mut h = shimmer3((1, 1, 5), ACCEL_LN | GSR, [47, 1, 1]);
    h[17] = 1 << 4;
    set_initial_timestamp(&mut h, 1000);
    set_rtc_difference(&mut h, rtc);
    let fields = [le16(11), le16(101), le16(102), le16(2000)].concat();

    let (sd, _, samples) = read(&file(&h, &[record(100, &fields)]));

    let real = 100.0 + rtc as f64;
    assert_eq!(cal(&sd, &samples[0], "RealTime"), real / 312500.0 * 1000.0);
}

/// The records' 24-bit timestamps wrap, and a record a few ticks behind the one before (within
/// eight sample periods) is one the firmware wrote out of order, not a second wrap: the Java's
/// TimestampUnwrap places it just behind. Taking any step back for a wrap, as the Java did before
/// its timestamp-unwrap fix, would place this record, and every one after it, 512 s late.
#[test]
fn a_record_a_few_ticks_behind_the_one_before_is_reordered_not_a_wrap() {
    let h = shimmer3((1, 1, 5), GSR, [48, 3, 0]);
    let ticks = [TICKS_24 - 6, TICKS_24 - 1, 4, 9, 2, 14];
    let records: Vec<Vec<u8>> = ticks.iter().map(|&t| record(t, &le16(2000))).collect();

    let mut f = TracedSdDataFile::new("sd_a_record_reordered_after_a_wrap");
    let mut events = f.receive(&file(&h, &records));
    events.extend(f.finish());

    let timestamps: Vec<f64> = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(raw(&f, &s.values, "Timestamp")),
            _ => None,
        })
        .collect();
    // From the first record: the initial timestamp is 0, which pins the first record to 0.
    assert_eq!(timestamps, [0.0, 5.0, 10.0, 15.0, 8.0, 20.0]);
}

/// A Shimmer3R's record, end to end: the battery as a signed word (calibrated, x2 for its divider,
/// as the Java does), the high-g accel's 12-bit fields, then auto-range GSR, whose range is in its
/// word's top two bits. The board (SR48-8-1) does not carry the ADXL371 and its header block (256)
/// was never written, so the accel is decoded at the default the Java gives it: offset 10, unit
/// sensitivity, X and Y swapped and Z turned over. The header was written at tick 42 and the
/// record sampled at 7, its own counter time.
#[test]
fn a_shimmer3r_record_decodes_its_battery_high_g_accel_and_auto_range_gsr() {
    let mut h = shimmer3r((1, 1, 16), &[0x03, 0x14, 0x15, 0x16, 0x1C], [48, 8, 1]);
    h[11] = 4 << 1; // auto-range
    set_initial_timestamp(&mut h, 42);
    let high_g = |v: i32| [((v >> 4) & 0xFF) as u8, ((v & 0x0F) << 4) as u8];
    let fields = [
        &le16(-1234)[..],
        &high_g(-100),
        &high_g(0),
        &high_g(2047),
        &le16(2 << 14 | 1500),
    ]
    .concat();

    let mut f = TracedSdDataFile::new("sd_shimmer3r_high_g_accel");
    let mut events = f.receive(&file(&h, &[record(7, &fields)]));
    events.extend(f.finish());

    let Some(Event::Sample(sample)) = events.get(1) else {
        panic!("{:?}", events);
    };
    let s = &sample.values;
    assert_eq!(f.model().packet_size, 3 + 2 + 6 + 2);
    let high_g = ["Accel_HighG_X", "Accel_HighG_Y", "Accel_HighG_Z"];
    assert_eq!(raw3(&f, s, high_g), [-100.0, 0.0, 2047.0]);
    assert_eq!(cal3(&f, s, high_g), [-10.0, -110.0, -2037.0]);
    assert_eq!(raw(&f, s, "Battery"), -1234.0);
    assert_eq!(cal(&f, s, "Battery"), -1234.0 * (3000.0 / 4095.0) * 2.0);
    assert_eq!(raw(&f, s, "GSR_Range"), 2.0);
    assert_eq!(raw(&f, s, "GSR_Skin_Resistance"), 1500.0);
    let kohms = 1000.0 / ((1500.0 * 3.0 / 4095.0) / 0.5 - 1.0);
    assert!(close(cal(&f, s, "GSR_Skin_Resistance"), kohms));
    assert!(close(cal(&f, s, "GSR_Skin_Conductance"), 1000.0 / kohms));
    assert_eq!(raw(&f, s, "Timestamp"), 7.0);
}

/// SD sync is not supported, and a Shimmer3R's file logged with it is refused as a Shimmer3's is
/// (tests/logandstream/sd_data_file.rs): one ERROR, before any record is read.
#[test]
fn a_shimmer3r_file_logged_with_sd_sync_is_refused() {
    let mut h = shimmer3r((1, 1, 16), &[0x1C], [48, 8, 1]);
    h[16] |= 0x04; // SDH_TIME_SYNC
    let (_, events, samples) = read(&file(&h, &[record(100, &le16(2000))]));
    assert!(samples.is_empty());
    assert_eq!(events, [Event::Error(SD_SYNC_NOT_SUPPORTED.into())]);
}

// --- The first record's time, and the time across a session's files ------------------------------

/// A Shimmer3's file, GSR only, at 32768 Hz / `divider`, its header's initial timestamp
/// `initial`, with a record at each of `ticks`.
fn timed(initial: u64, ticks: &[u64], divider: u16) -> Vec<u8> {
    let mut h = shimmer3((1, 1, 5), GSR, [48, 3, 0]);
    h[0..2].copy_from_slice(&divider.to_le_bytes());
    set_initial_timestamp(&mut h, initial);
    let records: Vec<Vec<u8>> = ticks.iter().map(|&t| record(t, &le16(2000))).collect();
    file(&h, &records)
}

fn timestamps(bytes: &[u8]) -> Vec<f64> {
    let (sd, events, samples) = read(bytes);
    assert!(errors(&events).is_empty());
    samples.iter().map(|s| raw(&sd, s, "Timestamp")).collect()
}

/// The header's initial timestamp is the RTC when the file was created, not when its first record
/// was sampled, so the first record is placed on its own counter time: the header's high bits
/// with the record's 24-bit timestamp, moved by the signed distance between their low bits, which
/// may cross a wrap of the low bits either way. A zero initial timestamp, or a distance over 10 s,
/// keeps the earlier rule, which pins the first record to the header's time.
#[test]
fn the_first_record_is_placed_on_its_own_counter_time_within_10_s_of_the_header() {
    const MAX_LEAD: u64 = 10 * 32768;
    let initial = 0x12_3456_7000;
    let low = initial % TICKS_24;
    let cases = [
        ("after the header", initial, low + 1000, initial + 1000),
        ("before the header", initial, low - 5243, initial - 5243),
        (
            "across a wrap, forward",
            0x42 * TICKS_24 + TICKS_24 - 100,
            200,
            0x42 * TICKS_24 + TICKS_24 + 200,
        ),
        (
            "across a wrap, backward",
            0x42 * TICKS_24 + 50,
            TICKS_24 - 100,
            0x42 * TICKS_24 - 100,
        ),
        ("at the limit", initial, low + MAX_LEAD, initial + MAX_LEAD),
        (
            "at the limit, before",
            initial,
            low - MAX_LEAD,
            initial - MAX_LEAD,
        ),
        ("beyond the limit", initial, low + MAX_LEAD + 1, initial),
        ("a zero initial timestamp", 0, 0xF00000, 0),
    ];
    for (what, initial, first, placed) in cases {
        let got = timestamps(&timed(initial, &[first, (first + 640) % TICKS_24], 640));
        assert_eq!(got, [placed as f64, (placed + 640) as f64], "{}", what);
    }
}

/// Each file of a session (000, 001, ...) is read on its own and carries its own header, and each
/// is placed on its records' own counter time, so the time runs on across a split by exactly one
/// sample period, wherever each header was written. The first two are made up: headers written
/// at their files' first records, then 5800 and 577 ticks after them; the last two the splits of
/// a real Shimmer3R recording at 1024 Hz (files 000 to 001, whose first records came 5332 and 129
/// ticks before their headers, and 041 to 042), each file an hour long.
#[test]
fn each_file_of_a_session_is_placed_on_its_records_own_counter_time() {
    let base = 0x12_3456_7000;
    // (initial timestamp, first record's counter value, last's) of each file; then the period.
    let sessions: [([u64; 3], [u64; 3], u64); 4] = [
        ([100, 100, 1124], [1636, 1636, 2148], 512),
        (
            [base + 5800, base, base + 1024],
            [base + 1536 + 577, base + 1536, base + 2048],
            512,
        ),
        (
            [391630116578, 391630111246, 391748082222],
            [391748082383, 391748082254, 391748082254 + 32],
            32,
        ),
        (
            [396466711492, 396466711278, 396584676654],
            [396584676817, 396584676686, 396584676686 + 32],
            32,
        ),
    ];
    // The real files' first records' own 24-bit timestamps.
    assert_eq!(
        [391630111246 % TICKS_24, 391748082254 % TICKS_24],
        [16335374, 88654]
    );
    assert_eq!(
        [396466711278 % TICKS_24, 396584676686 % TICKS_24],
        [4319982, 4844878]
    );
    for (a, b, period) in sessions {
        let mut placed = Vec::new();
        for [initial, first, last] in [a, b] {
            // The records between, far enough apart to read quickly and close enough that none
            // is taken for a wrap (or for one the firmware never stamped).
            let step = (TICKS_24 / 4 / period) * period;
            let mut counters: Vec<u64> = (first..last).step_by(step as usize).collect();
            counters.push(last);
            let ticks: Vec<u64> = counters.iter().map(|c| c % TICKS_24).collect();
            assert!(!ticks.contains(&0));
            // At 32768 Hz the divider is the period in ticks.
            let got = timestamps(&timed(initial, &ticks, period as u16));
            let expected: Vec<f64> = counters.iter().map(|&c| c as f64).collect();
            assert_eq!(got, expected, "file from {}", initial);
            placed.push((got[0], got[got.len() - 1]));
        }
        assert_eq!(placed[1].0 - placed[0].1, period as f64, "across the split");
    }
}
