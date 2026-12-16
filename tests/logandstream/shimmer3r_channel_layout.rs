//! How each channel ID is laid out in a data packet on a Shimmer3 and on a Shimmer3R, and what the
//! channels are called, as the Java driver's ShimmerObject.interpretDataPacketFormat types them
//! and buildMsg names them. A packet carries no lengths: the inquiry's channel list is all that
//! places each channel, so one wrong width moves every channel after it. Each case builds the
//! device model from an inquiry reply and decodes a packet built byte by byte.
//!
//! The platforms differ in three places. The gyro is big-endian on a Shimmer3 and little-endian on
//! a Shimmer3R. The pressure sensor's temperature takes two big-endian bytes on a Shimmer3 (BMP180,
//! BMP280) and three little-endian bytes on a Shimmer3R (BMP390), and its pressure three bytes in
//! the same byte orders. And 0x14-0x19 are different sensors: on a Shimmer3R the high-g accel and
//! second mag, on a Shimmer3 the MPU9x50/ICM-20948 accel and its magnetometer (DEV-1451), two bytes
//! each on both. The ADCs differ in name only; the bridge amplifier (0x27, 0x28) and any channel
//! ID nobody describes take two bytes on both, as the Java's u12 fallback.
//!
//! One channel is the firmware's and not the Java's: the Shimmer3R's sound level (0x38, DEV-1413),
//! a signed 16-bit little-endian count, which takes no bytes on a Shimmer3: it has no microphone and
//! never lists it. Its values are in tests/logandstream/sound_level.rs.
//!
//! The values on 0x14-0x19 are in tests/logandstream/sensor_decode_cases.rs and
//! tests/logandstream/java_driver_sensor_decode.rs.

use shimmer_host_core::logandstream::model::{DeviceModel, Format, Sample};

const START_MS: u64 = 1790960000000;
const SHIMMER_3: u8 = 3;
const SHIMMER_3R: u8 = 10;
/// A Shimmer3 IMU board with the newer sensors (so a BMP280), one with the older (a BMP180), and
/// a Shimmer3R GSR+ board (a BMP390).
const SHIMMER3_NEWER: [u8; 3] = [31, 6, 0];
const SHIMMER3_OLDER: [u8; 3] = [31, 4, 0];
const SHIMMER3R_GSR: [u8; 3] = [48, 8, 1];
const BATTERY: u8 = 0x03;
const GSR: u8 = 0x1C;

/// The bytes the Java gives each channel ID, as (first ID, last ID, on a Shimmer3, on a
/// Shimmer3R); none where it gives the ID no type.
const JAVA_WIDTHS: [(u8, u8, usize, usize); 17] = [
    (0x00, 0x02, 2, 2), // low-noise accel, i16
    (0x03, 0x03, 2, 2), // battery, i16
    (0x04, 0x06, 2, 2), // wide-range accel, i16
    (0x07, 0x09, 2, 2), // mag, i16 (big-endian on a Shimmer3's LSM303DLHC)
    (0x0A, 0x0C, 2, 2), // gyro, i16 (big-endian on a Shimmer3)
    (0x0D, 0x13, 2, 2), // the ADCs: u12 on a Shimmer3, u14 on a Shimmer3R
    (0x14, 0x16, 2, 2), // alternative accel: i16 big-endian; a Shimmer3R's 12 bits left-justified
    (0x17, 0x19, 2, 2), // alternative (second) mag, i16
    (0x1A, 0x1A, 2, 3), // the pressure sensor's temperature
    (0x1B, 0x1B, 3, 3), // and its pressure
    (0x1C, 0x1C, 2, 2), // GSR, u16
    (0x1D, 0x1D, 1, 1), // ExG chip 1's status, u8
    (0x1E, 0x1F, 3, 3), // ExG chip 1 at 24 bits, i24 big-endian
    (0x20, 0x20, 1, 1), // ExG chip 2's status
    (0x21, 0x22, 3, 3), // ExG chip 2 at 24 bits
    (0x23, 0x26, 2, 2), // ExG at 16 bits, i16 big-endian
    (0x27, 0x28, 2, 2), // the bridge amplifier, u12, on both
];

/// A device of `hardware` on `board`, given the channel list `ids` by an inquiry reply at 51.2 Hz
/// (divider 640) with every setting 0. A Shimmer3's reply has four settings bytes before the
/// channel count and the buffer size, a Shimmer3R's seven.
fn with_channels(hardware: u8, board: [u8; 3], ids: &[u8]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(hardware);
    m.apply_firmware_version(&if hardware == SHIMMER_3R {
        [3, 0, 1, 0, 1, 16] // LogAndStream v1.01.016
    } else {
        [3, 0, 1, 0, 1, 3] // v1.01.003
    });
    m.apply_expansion_board(&board);
    let settings = if hardware == SHIMMER_3R { 7 } else { 4 };
    let mut inquiry = vec![0x80, 0x02];
    inquiry.extend(std::iter::repeat_n(0, settings));
    inquiry.extend([ids.len() as u8, 1]);
    inquiry.extend_from_slice(ids);
    m.apply_inquiry(&inquiry);
    m
}

/// A packet: its 24-bit timestamp, then the channels' bytes.
fn packet(fields: &[&[u8]]) -> Vec<u8> {
    [&[0x80, 0x02, 0x00][..], &fields.concat()].concat()
}

fn raw(m: &DeviceModel, s: &Sample, name: &str) -> f64 {
    let at = m.channel_index(name, Format::Raw);
    s.values[at.unwrap_or_else(|| panic!("no channel {}", name))]
}

fn names(m: &DeviceModel) -> Vec<&'static str> {
    m.channels()
        .iter()
        .filter(|c| c.format == Format::Calibrated)
        .map(|c| c.name)
        .collect()
}

#[test]
fn each_channel_id_takes_the_java_drivers_width_on_each_platform() {
    // Each ID, then the battery (or, after the battery, GSR), which must still decode from where
    // the firmware put it.
    for &(first, last, shimmer3, shimmer3r) in &JAVA_WIDTHS {
        for id in first..=last {
            for (hardware, board, width) in [
                (SHIMMER_3, SHIMMER3_NEWER, shimmer3),
                (SHIMMER_3, SHIMMER3_OLDER, shimmer3),
                (SHIMMER_3R, SHIMMER3R_GSR, shimmer3r),
            ] {
                let (next, name, word) = if id == BATTERY {
                    (GSR, "GSR_Skin_Resistance", 2000u16)
                } else {
                    (BATTERY, "Battery", 3054)
                };
                let mut m = with_channels(hardware, board, &[id, next]);
                let case = format!("0x{:02X} on hardware {} {:?}", id, hardware, board);
                assert_eq!(m.packet_size, 3 + width + 2, "{}", case);
                let s = m.decode(
                    &packet(&[&vec![0xAA; width], &word.to_le_bytes()]),
                    START_MS,
                );
                assert_eq!(raw(&m, &s, name), f64::from(word), "{}", case);
            }
        }
    }

    // An ID nobody describes takes two bytes on both, as the Java's u12 fallback.
    for id in [0x29, 0x2F, 0x3F, 0x7F] {
        for (hardware, board) in [(SHIMMER_3, SHIMMER3_NEWER), (SHIMMER_3R, SHIMMER3R_GSR)] {
            let mut m = with_channels(hardware, board, &[BATTERY, id, GSR]);
            assert_eq!(m.packet_size, 3 + 2 + 2 + 2, "0x{:02X}", id);
            let s = m.decode(
                &packet(&[&[0xEE, 0x0B], &[0x11, 0x22], &[0xD0, 0x07]]),
                START_MS,
            );
            assert_eq!(raw(&m, &s, "Battery"), 3054.0);
            assert_eq!(raw(&m, &s, "GSR_Skin_Resistance"), 2000.0);
        }
    }

    // The ID whose width differs between the platforms: the pressure sensor's temperature. Its
    // pressure differs only in byte order.
    let differ: Vec<u8> = (0x00..=0x28)
        .filter(|&id| {
            with_channels(SHIMMER_3, SHIMMER3_NEWER, &[id]).packet_size
                != with_channels(SHIMMER_3R, SHIMMER3R_GSR, &[id]).packet_size
        })
        .collect();
    assert_eq!(differ, vec![0x1A]);

    // The sound level (0x38): the firmware's, two bytes on a Shimmer3R and none on a Shimmer3, so
    // GSR after it decodes from where the firmware put it on each.
    for (hardware, board, width) in [
        (SHIMMER_3, SHIMMER3_NEWER, 0),
        (SHIMMER_3R, SHIMMER3R_GSR, 2),
    ] {
        let mut m = with_channels(hardware, board, &[0x38, GSR]);
        assert_eq!(m.packet_size, 3 + width + 2, "hardware {}", hardware);
        let s = m.decode(
            &packet(&[&vec![0xAA; width], &2000u16.to_le_bytes()]),
            START_MS,
        );
        assert_eq!(raw(&m, &s, "GSR_Skin_Resistance"), 2000.0);
    }

    // An empty channel list leaves the timestamp alone, and the channels the Java adds to every
    // packet.
    let m = with_channels(SHIMMER_3R, SHIMMER3R_GSR, &[]);
    assert_eq!(m.packet_size, 3);
    assert_eq!(&names(&m)[..2], ["Clock 3_LSB", "Timestamp"]);
    assert_eq!(names(&m).len(), 2 + 7);

    // ExG chip 1 at 24 bits: its status byte, then its two channels.
    let m = with_channels(SHIMMER_3R, SHIMMER3R_GSR, &[0x1D, 0x1E, 0x1F]);
    assert_eq!(m.packet_size, 3 + 1 + 3 + 3);
}

#[test]
fn the_gyro_and_the_pressure_pair_read_in_each_platforms_byte_order() {
    // Each list ends with the battery, which must still decode from where the firmware put it.
    //
    // A Shimmer3R sends pressure, then temperature, three little-endian bytes each.
    let mut m = with_channels(
        SHIMMER_3R,
        SHIMMER3R_GSR,
        &[0x0A, 0x0B, 0x0C, 0x1B, 0x1A, BATTERY],
    );
    assert_eq!(m.packet_size, 3 + 6 + 3 + 3 + 2);
    let s = m.decode(
        &packet(&[
            &[0xE5, 0x00, 0xFB, 0xFF, 0x07, 0x00], // 229, -5, 7
            &[0x56, 0x34, 0x12],                   // 0x123456
            &[0xDE, 0xBC, 0x0A],                   // 0x0ABCDE
            &[0xEE, 0x0B],                         // 3054
        ]),
        START_MS,
    );
    assert_eq!(raw(&m, &s, "Gyro_X"), 229.0);
    assert_eq!(raw(&m, &s, "Gyro_Y"), -5.0);
    assert_eq!(raw(&m, &s, "Gyro_Z"), 7.0);
    assert_eq!(raw(&m, &s, "Pressure_BMP390"), 1193046.0);
    assert_eq!(raw(&m, &s, "Temperature_BMP390"), 703710.0);
    assert_eq!(raw(&m, &s, "Battery"), 3054.0);
    let units = |name| m.channels()[m.channel_index(name, Format::Calibrated).unwrap()].units;
    assert_eq!(units("Pressure_BMP390"), "kPa");
    assert_eq!(units("Temperature_BMP390"), "Degrees Celsius");

    // A Shimmer3 sends temperature, two bytes, then pressure, three, both big-endian, and its gyro
    // big-endian too.
    let mut m = with_channels(
        SHIMMER_3,
        SHIMMER3_NEWER,
        &[0x0A, 0x0B, 0x0C, 0x1A, 0x1B, BATTERY],
    );
    assert_eq!(m.packet_size, 3 + 6 + 2 + 3 + 2);
    let s = m.decode(
        &packet(&[
            &[0x00, 0xE5, 0xFF, 0xFB, 0x00, 0x07], // 229, -5, 7
            &[0xAB, 0xCD],                         // 0xABCD
            &[0x12, 0x34, 0x56],                   // 0x123456
            &[0xEE, 0x0B],                         // 3054
        ]),
        START_MS,
    );
    assert_eq!(raw(&m, &s, "Gyro_X"), 229.0);
    assert_eq!(raw(&m, &s, "Gyro_Y"), -5.0);
    assert_eq!(raw(&m, &s, "Gyro_Z"), 7.0);
    assert_eq!(raw(&m, &s, "Temperature_BMP280"), 43981.0);
    assert_eq!(raw(&m, &s, "Pressure_BMP280"), 1193046.0);
    assert_eq!(raw(&m, &s, "Battery"), 3054.0);

    // The same channel list takes a byte more on a Shimmer3R.
    let list = [0x1B, 0x1A, BATTERY];
    assert_eq!(
        with_channels(SHIMMER_3, SHIMMER3_NEWER, &list).packet_size,
        3 + 3 + 2 + 2
    );
    assert_eq!(
        with_channels(SHIMMER_3R, SHIMMER3R_GSR, &list).packet_size,
        3 + 3 + 3 + 2
    );

    // The low-noise accel and the battery read alike on both: little-endian, signed, as the
    // Java's i16 (so a battery word over 0x7FFF, which a 12-bit ADC never sends, is negative).
    for (hardware, board) in [(SHIMMER_3, SHIMMER3_NEWER), (SHIMMER_3R, SHIMMER3R_GSR)] {
        let mut m = with_channels(hardware, board, &[0x00, 0x01, 0x02, BATTERY]);
        let s = m.decode(
            &packet(&[&[0x01, 0x02, 0xFE, 0xFF, 0x00, 0x80], &[0x00, 0x80]]),
            START_MS,
        );
        assert_eq!(raw(&m, &s, "Accel_LN_X"), 513.0, "hardware {}", hardware);
        assert_eq!(raw(&m, &s, "Accel_LN_Y"), -2.0);
        assert_eq!(raw(&m, &s, "Accel_LN_Z"), -32768.0);
        assert_eq!(raw(&m, &s, "Battery"), -32768.0);
    }
}

#[test]
fn the_adc_block_is_named_for_each_platform_and_laid_out_alike() {
    let ids = [0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x13];
    let words: [u16; 6] = [0, 1, 2047, 4095, 8191, 16383];
    let fields: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    for (hardware, board, expected) in [
        (
            SHIMMER_3,
            SHIMMER3_NEWER,
            [
                "Ext_Exp_A7",
                "Ext_Exp_A6",
                "Ext_Exp_A15",
                "Int_Exp_A1",
                "Int_Exp_A12",
                "Int_Exp_A14",
            ],
        ),
        (
            SHIMMER_3R,
            SHIMMER3R_GSR,
            [
                "Ext_Exp_A0",
                "Ext_Exp_A1",
                "Ext_Exp_A2",
                "Int_Exp_A3",
                "Int_Exp_A0",
                "Int_Exp_A2",
            ],
        ),
    ] {
        let mut m = with_channels(hardware, board, &ids);
        assert_eq!(m.packet_size, 3 + 6 * 2, "hardware {}", hardware);
        let adcs: Vec<&str> = names(&m)
            .into_iter()
            .filter(|n| n.contains("_Exp_"))
            .collect();
        assert_eq!(adcs, expected, "hardware {}", hardware);
        // Little-endian, and not masked to the ADC's width, on both.
        let s = m.decode(&packet(&[&fields]), START_MS);
        for (name, &word) in expected.iter().zip(&words) {
            assert_eq!(raw(&m, &s, name), f64::from(word), "{}", name);
        }
    }
}

#[test]
fn a_channel_id_nobody_describes_takes_two_bytes_and_the_gyro_and_battery_around_it_decode() {
    let mut m = with_channels(
        SHIMMER_3R,
        SHIMMER3R_GSR,
        &[0x0A, 0x0B, 0x0C, 0x2F, BATTERY],
    );
    assert_eq!(m.packet_size, 3 + 6 + 2 + 2);
    let s = m.decode(
        &packet(&[
            &[0xE5, 0x00, 0x00, 0x00, 0x00, 0x00],
            &[0x11, 0x22],
            &[0xEE, 0x0B],
        ]),
        START_MS,
    );
    assert_eq!(raw(&m, &s, "Gyro_X"), 229.0);
    assert_eq!(raw(&m, &s, "Battery"), 3054.0);
    // It is not a channel of the sample: nothing decodes it.
    assert_eq!(
        names(&m)[..6],
        [
            "Clock 3_LSB",
            "Timestamp",
            "Gyro_X",
            "Gyro_Y",
            "Gyro_Z",
            "Battery"
        ]
    );
}
