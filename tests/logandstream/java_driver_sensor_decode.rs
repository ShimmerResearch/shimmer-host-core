//! The channels decoded last (DEV-1339): a Shimmer3R's high-g accel (ADXL371) and second mag
//! (LIS3MDL), the BMP581, a Shimmer3's BMP180, and the bridge amplifier; and a Shimmer3's
//! alternative accel and mag (DEV-1451); against the Java driver's buildMsg, streamed and from SD
//! data files: tests/data/java_sensor_decode.txt, written by
//! tools/java-reference/SensorDecodeReference.java. Every column the Java adds, in its order, with
//! its units, and every value to the last bit.
//!
//! Where the Java adds no calibrated value, for a pressure sensor an SD header says it cannot
//! calibrate, this library gives NaN, the value the Java's arrays hold
//! (ShimmerObject.isPressureSensorCalibratable).

use crate::common;

use common::*;
use shimmer_host_core::logandstream::model::{
    DeviceModel, Format, SENSOR_ADXL371_ACCEL_HIGHG, SENSOR_LIS3MDL_MAG_ALT,
};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

const REFERENCE: &str = "tests/data/java_sensor_decode.txt";
const START_MS: u64 = 1790960000000;

/// The two channels SystemTimestampPlot adds after buildMsg, which the Java reference does not
/// run.
const PLOT: [&str; 2] = ["System_Timestamp_Plot", "System_Timestamp_Plot_Zeroed"];

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[derive(Debug, Default)]
struct Case {
    name: String,
    sd: bool,
    fields: Vec<(String, String)>,
    /// (name, CAL or UNCAL, units)
    columns: Vec<(String, String, String)>,
    packets: Vec<(Vec<u8>, Vec<String>)>,
}

impl Case {
    fn field(&self, key: &str) -> &str {
        &self.fields.iter().find(|(k, _)| k == key).unwrap().1
    }

    /// A hex field, empty for "-".
    fn bytes(&self, key: &str) -> Vec<u8> {
        match self.field(key).split(' ').next().unwrap() {
            "-" => Vec::new(),
            h => hex(h),
        }
    }
}

fn cases() -> Vec<Case> {
    let text = repo_text(REFERENCE);
    let mut cases = Vec::new();
    let mut case = Case::default();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        match key {
            "CASE" => {
                let (name, kind) = rest.split_once(' ').unwrap();
                case = Case {
                    name: name.into(),
                    sd: kind == "sd",
                    ..Default::default()
                };
            }
            "END" => cases.push(std::mem::take(&mut case)),
            _ if key.starts_with("COLUMNS") => {
                case.columns = line
                    .split('\t')
                    .skip(1)
                    .map(|c| {
                        let p: Vec<&str> = c.split('|').collect();
                        (p[0].into(), p[1].into(), p[2].into())
                    })
                    .collect();
            }
            "PACKET" => {
                let mut fields = rest.split('\t');
                let packet = hex(fields.next().unwrap());
                case.packets
                    .push((packet, fields.map(String::from).collect()));
            }
            "DEVICE" | "CONFIG" | "PRESSURE" | "DUMP" | "INQUIRY" | "HEADER" => {
                case.fields.push((key.into(), rest.into()))
            }
            _ => panic!("not a reference line: {}", line),
        }
    }
    cases
}

/// The model as the Java exporter builds it, in the same order: versions, board, configuration,
/// the pressure coefficients reply, the calibration dump, the inquiry.
fn streamed_model(c: &Case) -> DeviceModel {
    let d: Vec<u16> = c
        .field("DEVICE")
        .split(' ')
        .map(|n| n.parse().unwrap())
        .collect();
    let mut m = DeviceModel::new();
    m.apply_hardware_version(d[0] as u8);
    let [major0, major1] = d[1].to_le_bytes();
    m.apply_firmware_version(&[3, 0, major0, major1, d[2] as u8, d[3] as u8]);
    m.apply_expansion_board(&[d[4] as u8, d[5] as u8, d[6] as u8]);
    m.apply_config_bytes(&c.bytes("CONFIG"));
    let pressure = c.bytes("PRESSURE");
    if !pressure.is_empty() {
        let applied = m.apply_pressure_coefficients(&pressure);
        assert_eq!(
            applied.is_none(),
            c.field("PRESSURE").ends_with("applied"),
            "{}: {:?}",
            c.name,
            applied
        );
    }
    m.apply_calibration_dump(&c.bytes("DUMP"));
    m.apply_inquiry(&c.bytes("INQUIRY"));
    m.prepare_for_streaming();
    m
}

fn format(f: Format) -> &'static str {
    match f {
        Format::Calibrated => "CAL",
        Format::Raw => "UNCAL",
    }
}

/// Every column the Java adds, in its order, with its units; then every value of every packet.
fn check(c: &Case, channels: &[(String, String, String)], samples: &[Vec<f64>]) {
    let ours: Vec<(String, String, String)> = channels.to_vec();
    let theirs: Vec<(String, String, String)> = c
        .columns
        .iter()
        .zip(&ours)
        .map(|(java, ours)| {
            // No calibrated value: the units are this library's.
            let units = if java.2 == "-" { &ours.2 } else { &java.2 };
            (java.0.clone(), java.1.clone(), units.clone())
        })
        .collect();
    assert_eq!(ours.len(), c.columns.len(), "{}: {:?}", c.name, ours);
    assert_eq!(ours, theirs, "{}", c.name);
    assert_eq!(samples.len(), c.packets.len(), "{}", c.name);
    for (i, (values, (_, java))) in samples.iter().zip(&c.packets).enumerate() {
        for (k, column) in c.columns.iter().enumerate() {
            let want = if java[k] == "-" {
                f64::NAN
            } else {
                java_double(&java[k])
            };
            assert!(
                same(values[k], want),
                "{} packet {}, {} {}: {} != {}",
                c.name,
                i,
                column.0,
                column.1,
                values[k],
                want
            );
        }
    }
}

fn columns_of(
    channels: &[shimmer_host_core::logandstream::model::Channel],
) -> Vec<(String, String, String)> {
    channels
        .iter()
        .filter(|ch| !PLOT.contains(&ch.name))
        .map(|ch| (ch.name.into(), format(ch.format).into(), ch.units.into()))
        .collect()
}

fn check_streamed(c: &Case) {
    let mut m = streamed_model(c);
    let samples: Vec<Vec<f64>> = c
        .packets
        .iter()
        .enumerate()
        .map(|(i, (packet, _))| {
            let mut v = m.decode(packet, START_MS + 20 * i as u64).values;
            v.truncate(v.len() - PLOT.len());
            v
        })
        .collect();
    check(c, &columns_of(m.channels()), &samples);
}

fn check_sd(c: &Case) {
    let mut file = c.bytes("HEADER");
    for (record, _) in &c.packets {
        file.extend(record);
    }
    let mut sd = SdDataFile::new();
    let mut events = sd.receive(&file);
    events.extend(sd.finish());
    let samples: Vec<Vec<f64>> = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.values.clone()),
            Event::Error(e) => panic!("{}: {}", c.name, e),
            _ => None,
        })
        .collect();
    check(c, &columns_of(sd.channels()), &samples);
}

fn run(prefix: &str) -> usize {
    let cases: Vec<Case> = cases()
        .into_iter()
        .filter(|c| c.name.starts_with(prefix))
        .collect();
    assert!(!cases.is_empty(), "{}", prefix);
    for c in &cases {
        if c.sd {
            check_sd(c);
        } else {
            check_streamed(c);
        }
    }
    cases.len()
}

#[test]
fn the_reference_holds_every_case() {
    let cases = cases();
    assert_eq!(cases.len(), 42);
    assert_eq!(cases.iter().filter(|c| c.sd).count(), 19);
    assert_eq!(cases.iter().map(|c| c.packets.len()).sum::<usize>(), 630);
}

/// The ADXL371 and LIS3MDL at each of the LIS3MDL's ranges (the ADXL371 has one, +/-200 g), each
/// calibrated by the configuration's block for the range it names and a dump with a record for
/// every range; at their defaults; with the range the inquiry gives over the configuration's; and
/// on a board without them (SR48-8-1), which the Java decodes anyway, at the defaults.
#[test]
fn a_shimmer3r_high_g_accel_and_second_mag_stream_as_java() {
    assert_eq!(run("shimmer3r_high_g_alt_mag"), 6);
    assert_eq!(run("shimmer3r_alt_mag_range_from_the_inquiry"), 1);
}

/// The BMP581 by the SR number with no coefficients reply, named in-band on its own board and on
/// a BMP390 board; and a BMP390 named in-band on a BMP581 board.
#[test]
fn a_shimmer3r_bmp581_streams_as_java() {
    assert_eq!(run("shimmer3r_bmp581"), 3);
    assert_eq!(run("shimmer3r_bmp390_in_band_on_a_bmp581_board"), 1);
}

/// The BMP180 with the datasheet's coefficients at each oversampling setting, the inquiry's (the
/// configuration's differs), at its defaults, refusing a BMP280's coefficients; a BMP280 board
/// refusing a BMP180's.
#[test]
fn a_shimmer3_bmp180_streams_as_java() {
    assert_eq!(run("shimmer3_bmp180"), 6);
    assert_eq!(run("shimmer3_bmp280_refuses_bmp180_coefficients"), 1);
}

#[test]
fn the_bridge_amplifier_streams_as_java_on_both_platforms() {
    assert_eq!(run("shimmer3_bridge_amplifier"), 1);
    assert_eq!(run("shimmer3r_bridge_amplifier"), 1);
}

/// A Shimmer3R's file with the high-g accel, second mag (at range 2), pressure and bridge
/// amplifier, its sensors calibrated in the header (256, 285, the BMP390's 160), for every kind
/// of pressure sensor ID; and with nothing calibrated, where the BMP390's blank block (with bytes
/// 222-223) is skipped and pressure reads NaN.
#[test]
fn a_shimmer3r_sd_data_file_decodes_as_java() {
    assert_eq!(run("sd_shimmer3r"), 7);
}

/// A Shimmer3's file with the BMP180 (the datasheet's coefficients at each oversampling), the
/// bridge amplifier and GSR; for every kind of pressure sensor ID, where a sensor the Java cannot
/// calibrate keeps the BMP180's names; with the coefficients block blank, which the Java parses
/// as coefficients; and on a newer board whose header names a BMP180.
#[test]
fn a_shimmer3_sd_data_file_decodes_as_java() {
    assert_eq!(run("sd_shimmer3_"), 12); // with the alternative accel and mag's
}

/// The second mag's range is the inquiry's, so its calibration is that range's; the
/// configuration's block went to the range the configuration names.
#[test]
fn the_second_mags_range_comes_from_the_inquiry() {
    let case = cases()
        .into_iter()
        .find(|c| c.name == "shimmer3r_alt_mag_range_from_the_inquiry")
        .unwrap();
    let m = streamed_model(&case);
    assert_eq!(m.alt_mag_range, 3);
    let range_1 = m.calibration(SENSOR_LIS3MDL_MAG_ALT, 1).unwrap();
    assert_eq!(range_1.current_offset, Some([10.0, 20.0, 30.0]));
    let range_3 = m.calibration(SENSOR_LIS3MDL_MAG_ALT, 3).unwrap();
    assert_eq!(
        range_3.current_offset, None,
        "range 3 stays at its defaults"
    );
    assert!(m.calibration(SENSOR_ADXL371_ACCEL_HIGHG, 0).is_some());
}

/// The Java labels the raw conductance in microsiemens, as it does the calibrated one: buildMsg
/// adds it with ObjectCluster.addUncalDataToMap, which takes SensorGSR.channelGsrMicroSiemens's
/// calibrated units.
#[test]
fn the_raw_gsr_conductance_has_the_units_java_gives_it() {
    let case = cases()
        .into_iter()
        .find(|c| c.name == "shimmer3_bridge_amplifier")
        .unwrap();
    let java = case
        .columns
        .iter()
        .find(|c| c.0 == "GSR_Skin_Conductance" && c.1 == "UNCAL")
        .unwrap();
    assert_eq!(java.2, "uS");
    let m = streamed_model(&case);
    let ours = m
        .channels()
        .iter()
        .find(|c| c.name == "GSR_Skin_Conductance" && c.format == Format::Raw)
        .unwrap();
    assert_eq!(ours.units, java.2);
}

/// A Shimmer3's alternative accel (0x14-0x16: the MPU9x50/ICM-20948 accel, big-endian) and
/// alternative mag (0x17-0x19: its magnetometer, little-endian), two bytes each, as the firmware
/// sends them (shimmer3-firmware I2C_configureChannels): with every other inertial sensor and the
/// pressure sensor after them on a newer board, on an older board (whose LSM303DLHC sends its mag
/// X, Z, Y), and the mag on its own; and an SD data file with both. The Java decodes them raw
/// only, as Accel_MPU and Mag_MPU, so their calibrated columns hold NaN (DEV-1451).
#[test]
fn a_shimmer3_alternative_accel_and_mag_decode_as_java() {
    assert_eq!(run("shimmer3_alt"), 3);
    assert_eq!(run("sd_shimmer3_alt"), 1);
}
