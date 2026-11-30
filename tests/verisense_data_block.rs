//! Verisense data blocks decoded into samples, against the Java driver (DEV-1381), and where the
//! library departs from it, against the firmware.
//!
//! tests/data/java_verisense_data.txt (tools/java-reference/VerisenseDataReference.java) holds,
//! for each board, firmware and operational configuration, the stream payloads a device so
//! configured sends and every sample the driver makes of each: every channel raw and calibrated,
//! and the times; the sampling-rate limits it judges each sensor's blocks by, and whether it
//! judges each block continuous with the one before. The driver is the check for every value and
//! time where it decodes as the firmware means. Where it does not (each named in
//! `Departure`), each test builds the firmware's value, requires the library to give it, and
//! requires the driver's recorded value to be the one its own rule gives, so that the departure
//! stays visible.

mod common;

use std::collections::BTreeMap;

use common::{java_double, repo_text, same};
use shimmer_logandstream::verisense::data_block::{
    decode_stream_payload, DataBlock, DataConfig, DataState, Sample, ACCEL_1, ADC, GYRO_ACCEL2,
    LIGHT, LSM6DSV, PPG, SKIN_TEMP,
};
use shimmer_logandstream::verisense::operational_config::OperationalConfig;
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

const REFERENCE: &str = "tests/data/java_verisense_data.txt";

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// One channel's value in one of the driver's samples.
#[derive(Debug, Clone)]
struct JavaValue {
    channel: String,
    units: String,
    raw: Option<f64>,
    calibrated: Option<f64>,
}

#[derive(Debug, Clone)]
struct JavaSample {
    time_ms: f64,
    values: Vec<JavaValue>,
}

#[derive(Debug, Clone)]
struct JavaBlock {
    payload: Vec<u8>,
    /// The samples and the end time, or the exception the driver threw.
    decoded: Result<(f64, Vec<JavaSample>), String>,
    continuous: Option<bool>,
}

#[derive(Debug, Clone)]
struct Case {
    name: String,
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
    config: Vec<u8>,
    /// Settings the driver misread, set to the firmware's: (setting, driver's, firmware's).
    fixes: Vec<(String, i64, i64)>,
    blocks: Vec<JavaBlock>,
    /// The sampling-rate limits: (sensor ID, sensor, min, max).
    windows: Vec<(u8, String, f64, f64)>,
}

fn bits(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s, 16).unwrap())
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    let mut columns: Vec<(String, String, String)> = Vec::new();
    for line in repo_text(REFERENCE).lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| f[i].parse::<u16>().unwrap();
        if f[0] == "CASE" {
            cases.push(Case {
                name: f[1].to_string(),
                hardware: HardwareVersion {
                    major: n(2) as u8,
                    minor: n(3) as u8,
                },
                firmware: FirmwareVersion {
                    major: n(4) as u8,
                    minor: n(5) as u8,
                    internal: n(6),
                },
                config: unhex(f[8]),
                fixes: Vec::new(),
                blocks: Vec::new(),
                windows: Vec::new(),
            });
            continue;
        }
        let case = cases.last_mut().unwrap();
        assert_eq!(case.name, f[1]);
        match f[0] {
            "FIX" => case.fixes.push((
                f[2].to_string(),
                f[3].parse().unwrap(),
                f[4].parse().unwrap(),
            )),
            "BLOCK" => case.blocks.push(JavaBlock {
                payload: unhex(f[3]),
                decoded: Err("no END line".to_string()),
                continuous: None,
            }),
            "ERROR" => case.blocks.last_mut().unwrap().decoded = Err(f[3].to_string()),
            "END" => case.blocks.last_mut().unwrap().decoded = Ok((java_double(f[4]), Vec::new())),
            "COLUMNS" => {
                columns = f[3..]
                    .iter()
                    .map(|c| {
                        let p: Vec<&str> = c.split('|').collect();
                        (p[0].to_string(), p[1].to_string(), p[2].to_string())
                    })
                    .collect()
            }
            "SAMPLE" => {
                let mut values: Vec<JavaValue> = Vec::new();
                for ((channel, format, units), v) in columns.iter().zip(&f[5..]) {
                    let v = java_double(v);
                    let i = match values.iter().position(|x| &x.channel == channel) {
                        Some(i) => i,
                        None => {
                            values.push(JavaValue {
                                channel: channel.clone(),
                                units: String::new(),
                                raw: None,
                                calibrated: None,
                            });
                            values.len() - 1
                        }
                    };
                    if format == "CAL" {
                        values[i].calibrated = Some(v);
                        values[i].units = units.clone();
                    } else {
                        values[i].raw = Some(v);
                    }
                }
                let block = case.blocks.last_mut().unwrap();
                block.decoded.as_mut().unwrap().1.push(JavaSample {
                    time_ms: java_double(f[4]),
                    values,
                });
            }
            "CONTINUOUS" => {
                let i: usize = f[2].parse().unwrap();
                case.blocks[i].continuous = Some(f[3] == "1");
            }
            "WINDOW" => case
                .windows
                .push((n(2) as u8, f[3].to_string(), bits(f[4]), bits(f[5]))),
            other => panic!("unknown line {}", other),
        }
    }
    cases
}

impl Case {
    fn config(&self) -> OperationalConfig {
        OperationalConfig::new(self.hardware, self.firmware, &self.config).unwrap()
    }

    /// The library's decoding of every block, in order, one state carried through.
    fn decode(&self) -> Vec<Result<DataBlock, String>> {
        let config = self.config();
        let mut state = DataState::new();
        self.blocks
            .iter()
            .map(|b| decode_stream_payload(&config, &b.payload, &mut state))
            .collect()
    }
}

/// Each channel's values in order, with their sample's time: (time, raw, calibrated, units).
type Points = BTreeMap<String, Vec<(f64, Option<f64>, f64, String)>>;

fn java_points(samples: &[JavaSample]) -> Points {
    let mut points = Points::new();
    for s in samples {
        for v in &s.values {
            points.entry(v.channel.clone()).or_default().push((
                s.time_ms,
                v.raw,
                v.calibrated.expect("every channel has a calibrated value"),
                v.units.clone(),
            ));
        }
    }
    points
}

fn library_points(samples: &[Sample]) -> Points {
    let mut points = Points::new();
    for s in samples {
        for v in &s.values {
            points.entry(v.channel.to_string()).or_default().push((
                s.time_ms,
                v.raw,
                v.calibrated,
                v.units.to_string(),
            ));
        }
    }
    points
}

/// Where the library departs from the driver, for a case and channel: what of the driver's
/// output the comparison leaves to the departure's own test.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Departure {
    /// The times: the driver's rate is wrong.
    Times,
    /// The calibrated values.
    Calibrated,
    /// The whole channel: the driver reads the block at the wrong offsets, or names it otherwise.
    Channel,
    /// The driver's limits and continuity: its rate is wrong.
    Window,
}

/// The departures, each tested on its own below.
fn departures(case: &Case, channel: &str) -> Vec<Departure> {
    let name = case.name.as_str();
    let mut d = Vec::new();
    // The PPG's rate over its averaging; the LIS2DW12's code 2 in high-performance mode; the
    // LSM6DS3's two fastest FIFO rates.
    if name.starts_with("ppg_average")
        || name == "lis2dw12_hp2"
        || [
            "lsm6ds3_fifo_rate9",
            "lsm6ds3_fifo_rate10",
            "lsm6ds3_fifo_rate15",
        ]
        .contains(&name)
    {
        d.extend([Departure::Times, Departure::Window]);
    }
    // The LSM6DSV's mag spread back from the end, and its streams at different rates timed each
    // on its own; with no accel or gyro, the mag at its own rate.
    if name.starts_with("lsm6dsv") && channel.starts_with("Mag") {
        d.push(Departure::Times);
    }
    if name == "lsm6dsv_8" && channel.starts_with("Gyro") {
        d.push(Departure::Channel);
    }
    if name == "lsm6dsv_7" {
        d.extend([Departure::Times, Departure::Window]);
    }
    // An LSM6DS3 on second-generation firmware, which the driver has no LSM6DS3 for; the ADC's
    // rate off, which the driver holds as NaN; the hub PPG's 25 Hz, where the driver takes the
    // MAX86916's rate.
    if name == "lsm6ds3_gen2_firmware" || name == "battery_rate_off" || name == "ppg_hub_sr68_9" {
        d.push(Departure::Window);
    }
    // The battery behind the GSR+'s divider of 2.0; the USB connection from bit 15.
    if case.hardware.major == 62 && channel == "Battery" {
        d.push(Departure::Calibrated);
    }
    if channel == "USB_Connection_State" {
        d.push(Departure::Calibrated);
    }
    // The second generation's PPG block, the charging voltage's block, the dark channel's name.
    if name == "ppg_hub_sr68_9" || name == "vprog_sr68_8" {
        d.push(Departure::Channel);
    }
    if name.starts_with("light") && channel == "Light_Visible" {
        d.push(Departure::Channel);
    }
    d
}

/// Every block whose samples the driver and the library both give: every channel the driver
/// gives, the library gives with the same units and the same values and times to the last bit,
/// but for the departures; and the block's end time.
#[test]
fn every_sample_is_the_java_drivers_where_it_decodes_as_the_firmware_means() {
    let mut blocks = 0;
    let mut values = 0;
    for case in cases() {
        for (i, (java, ours)) in case.blocks.iter().zip(case.decode()).enumerate() {
            let (Ok((end_ms, samples)), Ok(ours)) = (&java.decoded, &ours) else {
                continue;
            };
            let at = format!("{} block {}", case.name, i);
            assert!(same(*end_ms, ours.end_time_ms), "{}: end time", at);
            blocks += 1;
            let theirs = java_points(samples);
            let mine = library_points(&ours.samples);
            for (channel, points) in &theirs {
                let skip = departures(&case, channel);
                if skip.contains(&Departure::Channel) {
                    continue;
                }
                let mine = mine
                    .get(channel)
                    .unwrap_or_else(|| panic!("{}: no {}", at, channel));
                assert_eq!(points.len(), mine.len(), "{}: {} values", at, channel);
                for (k, (j, m)) in points.iter().zip(mine).enumerate() {
                    let at = format!("{} {} #{}", at, channel, k);
                    if !skip.contains(&Departure::Times) {
                        assert!(same(j.0, m.0), "{}: time {} vs {}", at, j.0, m.0);
                    }
                    if !skip.contains(&Departure::Calibrated) {
                        assert!(same(j.2, m.2), "{}: calibrated {} vs {}", at, j.2, m.2);
                    }
                    if let Some(raw) = m.1 {
                        assert!(same(j.1.unwrap(), raw), "{}: raw", at);
                    }
                    assert_eq!(j.3, m.3, "{}: units", at);
                    values += 1;
                }
            }
        }
    }
    assert!(
        blocks > 190 && values > 15_000,
        "{} blocks, {} values",
        blocks,
        values
    );
}

/// The sampling-rate limits the driver judges each sensor's blocks by, and whether it judges each
/// block continuous with the one before, but where its rate is wrong.
#[test]
fn the_gap_windows_and_continuity_are_the_java_drivers() {
    let mut windows = 0;
    let mut judged = 0;
    for case in cases() {
        let departs = departures(&case, "").contains(&Departure::Window);
        let config = DataConfig::of(&case.config());
        for (id, sensor, min, max) in &case.windows {
            if departs {
                continue;
            }
            // A sensor that is off has no window; the driver's holds its sensor's default rate.
            let Some(window) = config.gap_window(*id) else {
                assert_eq!(case.name, "refused", "{}", sensor);
                continue;
            };
            assert!(
                same(window.0, *min) && same(window.1, *max),
                "{} {}: {:?} vs ({}, {})",
                case.name,
                sensor,
                window,
                min,
                max
            );
            windows += 1;
        }
        for (java, ours) in case.blocks.iter().zip(case.decode()) {
            if let (Some(continuous), Ok(ours), false) = (java.continuous, ours, departs) {
                assert_eq!(ours.continuous, Some(continuous), "{}", case.name);
                judged += 1;
            }
        }
    }
    assert!(windows > 100 && judged > 80, "{} {}", windows, judged);
}

/// The blocks the driver throws on: those the library refuses as well, and those it decodes as the
/// firmware sends them.
#[test]
fn the_blocks_the_java_driver_throws_on() {
    let mut refused = Vec::new();
    let mut decoded = Vec::new();
    for case in cases() {
        for (i, (java, ours)) in case.blocks.iter().zip(case.decode()).enumerate() {
            if java.decoded.is_ok() {
                continue;
            }
            match ours {
                Err(_) => refused.push(format!("{}#{}", case.name, i)),
                Ok(b) => decoded.push(format!("{}#{}:{}", case.name, i, b.samples.len())),
            }
        }
    }
    // Sensor IDs without a decoder (0, 5, 8, 10, 11, 255), the second generation's on a
    // first-generation board (6, 7, 9), sensors the configuration has off, a sample cut short,
    // an LSM6DSV entry count past its bytes, and a PPG block from a board without a PPG.
    assert_eq!(
        refused,
        [
            "refused#0",
            "refused#1",
            "refused#2",
            "refused#3",
            "refused#4",
            "refused#5",
            "refused#6",
            "refused#7",
            "refused#8",
            "refused#9",
            "refused#10",
            "refused_lsm6dsv#1",
            "hosts_ppg#0",
        ]
    );
    // The firmware streams what it reads: half a FIFO, and none; and the LSM6DS3 a first-
    // generation board has, on second-generation firmware, which the driver takes for an LSM6DSV.
    assert_eq!(
        decoded,
        [
            "lsm6ds3_gen2_firmware#0:6",
            "lsm6ds3_gen2_firmware#1:6",
            "refused#11:16",
            "refused#12:0",
        ]
    );
}

/// A block of a byte over its last whole sample is refused, where the driver decodes the samples
/// its FIFO size gives and passes over the rest: the firmware streams whole samples
/// (recordBuffers.c, streamSensorData).
#[test]
fn a_block_with_part_of_a_sample_is_refused() {
    let case = cases().into_iter().find(|c| c.name == "refused").unwrap();
    let ours = case.decode();
    assert!(case.blocks[13].decoded.is_ok());
    assert_eq!(case.blocks[13].payload.len(), 4 + 194 + 2);
    assert!(ours[13]
        .as_ref()
        .unwrap_err()
        .contains("samples of 6 bytes"));
}

/// A rate that is off (code 0) cannot time samples, which the driver times at an infinite period
/// (its first sample at minus infinity, the rest NaN), or for the ADC at a NaN one; the library
/// refuses the block.
#[test]
fn a_sensor_whose_rate_is_off_is_refused() {
    for name in [
        "lis2dw12_lp0",
        "lis2dw12_hp0",
        "lsm6ds3_fifo_rate0",
        "battery_rate_off",
    ] {
        let case = cases().into_iter().find(|c| c.name == name).unwrap();
        let (_, samples) = case.blocks[0].decoded.as_ref().unwrap();
        let first = samples[0].time_ms;
        assert!(first == f64::NEG_INFINITY || first.is_nan(), "{}", name);
        assert!(samples[1].time_ms.is_nan(), "{}", name);
        let error = case.decode()[0].clone().unwrap_err();
        assert!(error.contains("rate is off"), "{}: {}", name, error);
    }
}

fn case(name: &str) -> Case {
    cases().into_iter().find(|c| c.name == name).unwrap()
}

/// Times `count` samples back from `end` at `hz`, as the driver does.
fn times(end: f64, count: usize, hz: f64) -> Vec<f64> {
    let period = 1.0 / hz;
    let mut t = end - ((count as f64 - 1.0) * period * 1000.0);
    let mut out = Vec::new();
    for _ in 0..count {
        out.push(t);
        t += period * 1000.0;
    }
    out
}

fn sample_times(samples: &[Sample], channel: &str) -> Vec<f64> {
    samples
        .iter()
        .filter(|s| s.value(channel).is_some())
        .map(|s| s.time_ms)
        .collect()
}

fn java_times(samples: &[JavaSample], channel: &str) -> Vec<f64> {
    samples
        .iter()
        .filter(|s| s.values.iter().any(|v| v.channel == channel))
        .map(|s| s.time_ms)
        .collect()
}

fn assert_times(at: &str, got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{}", at);
    for (g, w) in got.iter().zip(want) {
        assert!(same(*g, *w), "{}: {} vs {}", at, g, w);
    }
}

/// The PPG's samples come at its rate over the samples it averages into each (MAX86916
/// datasheet, FIFO Configuration, SMP_AVE: adjacent samples averaged and decimated); the driver
/// times them at the undivided rate, so a block spans a fraction of the time it covers.
#[test]
fn the_ppg_is_timed_at_its_rate_over_its_averaging() {
    for average in 1..8 {
        let case = case(&format!("ppg_average{}", average));
        let samples = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 32.0, 32.0][average];
        // 200 Hz (code 2), red and IR.
        let config = DataConfig::of(&case.config());
        assert_eq!(config.sampling_rate(PPG), Some(200.0 / samples));
        for (java, ours) in case.blocks.iter().zip(case.decode()) {
            let ours = ours.unwrap();
            let (end, java) = java.decoded.as_ref().unwrap();
            let at = case.name.clone();
            assert_times(
                &at,
                &sample_times(&ours.samples, "PPG_Red"),
                &times(*end, 17, 200.0 / samples),
            );
            assert_times(&at, &java_times(java, "PPG_Red"), &times(*end, 17, 200.0));
        }
        let window = config.gap_window(PPG).unwrap();
        assert!(same(window.0, 200.0 / samples * 0.9) && same(window.1, 200.0 / samples * 1.1));
        let java = case.windows.iter().find(|w| w.0 == PPG).unwrap();
        assert!(same(java.2, 200.0 * 0.9) && same(java.3, 200.0 * 1.1));
    }
}

/// The LIS2DW12's ODR code 2 is 12.5 Hz in high-performance mode as in low-power (LIS2DW12
/// datasheet, CTRL1; hal_lis2dw12.h); the driver has no such entry and reads it as power-down.
/// And the LSM6DS3's FIFO rate codes 9 and 10 are 3.33 and 6.66 kHz (LSM6DS3 datasheet,
/// FIFO_CTRL5), 15 past them; the driver reads all three as 1.66 kHz.
#[test]
fn the_rate_codes_the_java_driver_misreads() {
    let lis = case("lis2dw12_hp2");
    let (end, java) = lis.blocks[0].decoded.as_ref().unwrap();
    let ours = lis.decode()[0].clone().unwrap();
    assert_times(
        "hp2",
        &sample_times(&ours.samples, "Accel1_X"),
        &times(*end, 32, 12.5),
    );
    assert_eq!(java[0].time_ms, f64::NEG_INFINITY);
    assert_eq!(lis.windows[0].2, 0.0);
    assert_eq!(
        DataConfig::of(&lis.config()).gap_window(ACCEL_1),
        Some((12.5 * 0.9, 12.5 * 1.1))
    );

    for (code, hz) in [(9, 3332.0), (10, 6664.0), (15, 6664.0)] {
        let case = case(&format!("lsm6ds3_fifo_rate{}", code));
        for (java, ours) in case.blocks.iter().zip(case.decode()) {
            let ours = ours.unwrap();
            let (end, java) = java.decoded.as_ref().unwrap();
            assert_times(
                &case.name,
                &sample_times(&ours.samples, "Gyro_X"),
                &times(*end, 4, hz),
            );
            assert_times(
                &case.name,
                &java_times(java, "Gyro_X"),
                &times(*end, 4, 1666.0),
            );
        }
        assert_eq!(
            DataConfig::of(&case.config()).sampling_rate(GYRO_ACCEL2),
            Some(hz)
        );
    }
}

/// The LSM6DSV's streams, each timed on its own (the doc, §4.3): the accel's at its rate back from
/// the end, as the driver times them, and the gyro's and the mag's spread evenly over the time the
/// accel's cover, each last at the end. The driver pairs the gyro's samples with the accel's, which
/// holds only at one rate, and spreads the mag's from the block's start; with no accel or gyro, it
/// times the mag's at its power-down rate.
#[test]
fn the_lsm6dsv_streams_are_each_timed_on_their_own() {
    let mut checked = 0;
    for c in 0..10 {
        let case = case(&format!("lsm6dsv_{}", c));
        let config = DataConfig::of(&case.config());
        let d = config.lsm6dsv.unwrap();
        for (java, ours) in case.blocks.iter().zip(case.decode()) {
            let ours = ours.unwrap();
            let (end, java) = java.decoded.as_ref().unwrap();
            let reference = ["Accel2_X", "Gyro_X", "Mag_X"]
                .into_iter()
                .find(|ch| !sample_times(&ours.samples, ch).is_empty())
                .unwrap();
            let rate = config.sampling_rate(LSM6DSV).unwrap();
            let reference_count = sample_times(&ours.samples, reference).len();
            let duration = (1.0 / rate * 1000.0) * reference_count as f64;
            for channel in ["Accel2_X", "Gyro_X", "Mag_X"] {
                let got = sample_times(&ours.samples, channel);
                if got.is_empty() {
                    continue;
                }
                let want = if got.len() == reference_count {
                    times(*end, got.len(), rate)
                } else {
                    let spacing = duration / got.len() as f64;
                    let mut t = end - (got.len() as f64 - 1.0) * spacing;
                    (0..got.len())
                        .map(|_| {
                            let x = t;
                            t += spacing;
                            x
                        })
                        .collect()
                };
                assert_times(&format!("{} {}", case.name, channel), &got, &want);
                checked += 1;
            }
            // The driver's mag: from the block's start, a period apart over the same span.
            let java_mag = java_times(java, "Mag_X");
            if !java_mag.is_empty() && d.accel.or(d.gyro).is_some() {
                let start = end - (reference_count as f64 - 1.0) * (1.0 / rate) * 1000.0;
                let spacing =
                    ((1.0 / rate) * 1000.0 * reference_count as f64) / java_mag.len() as f64;
                assert!(same(java_mag[0], start), "{}", case.name);
                assert!(java_mag.last().unwrap() < end, "{}", case.name);
                assert!(same(java_mag[1] - java_mag[0], spacing) || java_mag.len() == 1);
            }
        }
    }
    assert!(checked > 40, "{}", checked);
    // Accel 30 Hz and gyro 120 Hz: the driver pairs a gyro sample with each accel one and drops
    // the rest.
    let case = case("lsm6dsv_8");
    let ours = case.decode()[0].clone().unwrap();
    let (_, java) = case.blocks[0].decoded.as_ref().unwrap();
    assert_eq!(sample_times(&ours.samples, "Gyro_X").len(), 48);
    assert_eq!(java_times(java, "Gyro_X").len(), 12);
}

/// The battery: behind the GSR+'s divider of 2.0 (measureBatteryVoltage, hal_asm_battery.c), where
/// the driver takes the Shimmer3's 1.988; the USB connection from bit 15 and the charger's status
/// from bits 14-13 of its word, which the driver reads as 12 bits.
#[test]
fn the_battery_word_is_the_firmwares() {
    let mut checked = 0;
    for case in cases() {
        let decoded = case.decode();
        for (java, ours) in case.blocks.iter().zip(decoded) {
            let (Ok((_, java)), Ok(ours)) = (&java.decoded, ours) else {
                continue;
            };
            if ours.sensor_id != ADC || case.name.starts_with("vprog") {
                continue;
            }
            for (j, s) in java.iter().zip(&ours.samples) {
                let Some(battery) = s.value("Battery") else {
                    continue;
                };
                let mv = battery.raw.unwrap() * (((1.8 / 4.0 * 1000.0) / (1.0 / 4.0)) / 4095.0);
                let java_battery = j.values.iter().find(|v| v.channel == "Battery").unwrap();
                if case.hardware.major == 62 {
                    let mv = battery.raw.unwrap() * (((3.0 / 4.0 * 1000.0) / (1.0 / 4.0)) / 4095.0);
                    assert!(same(battery.calibrated, mv * 2.0), "{}", case.name);
                    assert!(
                        same(java_battery.calibrated.unwrap(), mv * 1.988),
                        "{}",
                        case.name
                    );
                } else if case.hardware.is_second_generation() {
                    assert!(same(battery.calibrated, mv * 2.469), "{}", case.name);
                } else {
                    assert!(same(battery.calibrated, mv), "{}", case.name);
                }
                checked += 1;
            }
        }
        // The flags, from the words of the case's first block.
        let payload = &case.blocks[0].payload;
        let config = DataConfig::of(&case.config());
        let Some(adc) = config.adc.filter(|a| a.battery && payload[0] == ADC) else {
            continue;
        };
        let size =
            2 * (adc.battery as usize + adc.gsr_range.is_some() as usize + adc.vprog as usize);
        let Ok(ours) = case.decode()[0].clone() else {
            continue;
        };
        for (k, s) in ours.samples.iter().enumerate() {
            let word = u16::from_le_bytes([payload[4 + k * size], payload[5 + k * size]]);
            assert_eq!(
                s.value("USB_Connection_State").unwrap().calibrated,
                (word >> 15) as f64
            );
            assert_eq!(
                s.value("Charger_State").unwrap().calibrated,
                ((word >> 13) & 3) as f64
            );
        }
        if let Ok((_, java)) = &case.blocks[0].decoded {
            assert!(java
                .iter()
                .flat_map(|s| &s.values)
                .filter(|v| v.channel == "USB_Connection_State")
                .all(|v| v.calibrated == Some(0.0)));
        }
    }
    assert!(checked > 1000, "{}", checked);
}

/// The charging voltage (on a Pulse+ SR68-8 from v1.02.119) is the third word of each ADC sample
/// (hal_adc.c): the battery's, the GSR's, then its own, a count in millivolts. The driver has no
/// such channel, so it reads each sample as the battery's and the GSR's alone, at the wrong
/// offsets, and finds 48 of them in a block of 32.
#[test]
fn the_charging_voltage_is_the_adc_samples_third_word() {
    let case = case("vprog_sr68_8");
    for (java, ours) in case.blocks.iter().zip(case.decode()) {
        let ours = ours.unwrap();
        let (_, java) = java.decoded.as_ref().unwrap();
        assert_eq!((ours.samples.len(), java.len()), (32, 48));
        for (k, s) in ours.samples.iter().enumerate() {
            let p = &java_payload_words(&case, &ours, k);
            assert_eq!(s.value("Battery").unwrap().raw, Some((p[0] & 0xFFF) as f64));
            assert_eq!(
                s.value("GSR_Skin_Resistance").unwrap().raw,
                Some((p[1] & 0xFFF) as f64)
            );
            let v = s.value("Charging_Voltage").unwrap();
            let count = (p[2] & 0xFFF) as f64;
            assert_eq!(v.raw, Some(count));
            assert!(same(
                v.calibrated,
                count * (((1.8 / 4.0 * 1000.0) / (1.0 / 4.0)) / 4095.0)
            ));
            assert_eq!(v.units, "mV");
        }
    }
}

/// An ADC sample's three words, from the block the library decoded.
fn java_payload_words(case: &Case, ours: &DataBlock, k: usize) -> [u16; 3] {
    let block = case
        .blocks
        .iter()
        .find(|b| {
            u32::from_le_bytes([b.payload[1], b.payload[2], b.payload[3], 0]) == ours.end_ticks
        })
        .unwrap();
    let w = |i: usize| {
        u16::from_le_bytes([
            block.payload[4 + 6 * k + 2 * i],
            block.payload[5 + 6 * k + 2 * i],
        ])
    };
    [w(0), w(1), w(2)]
}

/// On a second-generation Pulse+, the PPG block is the MAX86176's from the algorithm hub: before
/// firmware v2.02.000 (this case's v2.01.003), green, IR and red, 24 bits each, least significant
/// first, as counts, with no count before them (the doc, §4.4 and §9.2), and no LED currents after
/// it; at 25 Hz, whatever PPG_SR holds. The driver reads it as a MAX86916's, the channels on, most
/// significant first, 19 bits, at the MAX86916's rate for PPG_SR (here code 1, 100 Hz).
#[test]
fn the_second_generation_ppg_block_is_the_hubs() {
    let case = case("ppg_hub_sr68_9");
    assert!(case.firmware < shimmer_logandstream::verisense::data_block::HUB_PPG_COUNTED);
    let config = DataConfig::of(&case.config());
    assert_eq!(config.sampling_rate(PPG), Some(25.0));
    let window = config.gap_window(PPG).unwrap();
    assert!(same(window.0, 25.0 * 0.9) && same(window.1, 25.0 * 1.1));
    let (_, _, min, max) = case.windows.iter().find(|w| w.0 == PPG).unwrap();
    assert!(same(*min, 100.0 * 0.9) && same(*max, 100.0 * 1.1));
    for (java, ours) in case.blocks.iter().zip(case.decode()) {
        let ours = ours.unwrap();
        let (_, java) = java.decoded.as_ref().unwrap();
        assert_eq!(ours.samples.len(), 17);
        assert_eq!(java.len(), 17);
        assert_eq!(ours.sampling_rate, 25.0);
        let first = ours.end_time_ms - 16.0 * 40.0;
        for (k, s) in ours.samples.iter().enumerate() {
            assert!((s.time_ms - (first + 40.0 * k as f64)).abs() < 1e-6);
        }
        let data = &java_block(&case, &ours)[4..];
        for (k, s) in ours.samples.iter().enumerate() {
            for (i, channel) in ["PPG_Green", "PPG_IR", "PPG_Red"].iter().enumerate() {
                let b = &data[9 * k + 3 * i..9 * k + 3 * i + 3];
                let count = (b[0] as u32 | (b[1] as u32) << 8 | (b[2] as u32) << 16) as f64;
                let v = s.value(channel).unwrap();
                assert_eq!(
                    (v.raw, v.calibrated, v.units),
                    (Some(count), count, "no_units")
                );
            }
        }
        // The driver: red, IR and green in that order, most significant first, 19 bits.
        let b = &data[0..3];
        let msb = ((b[0] as u32 & 7) << 16 | (b[1] as u32) << 8 | b[2] as u32) as f64;
        assert_eq!(java[0].values[0].channel, "PPG_Red");
        assert_eq!(java[0].values[0].raw, Some(msb));
    }
}

fn java_block<'a>(case: &'a Case, ours: &DataBlock) -> &'a [u8] {
    &case
        .blocks
        .iter()
        .find(|b| {
            u32::from_le_bytes([b.payload[1], b.payload[2], b.payload[3], 0]) == ours.end_ticks
        })
        .unwrap()
        .payload
}

/// With the dark channel on, the ambient light's slot 1 holds the covered photodiode's reading, and
/// is named for it (the doc, §9.7); the driver names it visible either way. Its values are the
/// driver's.
#[test]
fn the_ambient_lights_dark_channel_is_named_for_it() {
    let mut dark = 0;
    for case in cases().into_iter().filter(|c| c.name.starts_with("light")) {
        let config = DataConfig::of(&case.config());
        let light = config.light.unwrap();
        for (java, ours) in case.blocks.iter().zip(case.decode()) {
            let ours = ours.unwrap();
            let (_, java) = java.decoded.as_ref().unwrap();
            for (j, s) in java.iter().zip(&ours.samples) {
                let theirs = j
                    .values
                    .iter()
                    .find(|v| v.channel == "Light_Visible")
                    .unwrap();
                let slot = if light.dark_channel {
                    dark += 1;
                    assert!(s.value("Light_Visible").is_none());
                    s.value("Light_Dark").unwrap()
                } else {
                    s.value("Light_Visible").unwrap()
                };
                assert!(same(slot.calibrated, theirs.calibrated.unwrap()));
                assert_eq!(slot.raw, theirs.raw);
            }
        }
    }
    assert!(dark > 0);
}

/// Where the driver reads the GSR's range from the ADC oversampling's bits (byte 51, bits 7-5)
/// rather than its own (bits 2-0; ASM_definitions.h, gsrRangeSetting), the reference sets it to
/// the firmware's before decoding: every such fix is the library's reading.
#[test]
fn the_gsr_range_is_read_from_its_own_bits() {
    let mut fixed = 0;
    for case in cases() {
        for (setting, java, firmware) in &case.fixes {
            assert_eq!(setting, "gsr_range");
            let config = DataConfig::of(&case.config());
            assert_eq!(
                config.adc.unwrap().gsr_range,
                Some(*firmware as u8),
                "{}",
                case.name
            );
            // The driver's: bits 7-5, held to 4.
            assert_eq!(
                *java,
                ((case.config[51] >> 5) as i64).min(4),
                "{}",
                case.name
            );
            fixed += 1;
        }
    }
    assert!(fixed >= 15, "{}", fixed);
}

/// Each sensor the cases stream, decoded: so that no family goes unchecked.
#[test]
fn every_sensor_family_is_compared() {
    let mut seen = BTreeMap::new();
    for case in cases() {
        for (java, ours) in case.blocks.iter().zip(case.decode()) {
            if let (Ok(_), Ok(b)) = (&java.decoded, ours) {
                *seen.entry(b.sensor_id).or_insert(0) += b.samples.len();
            }
        }
    }
    for id in [ADC, ACCEL_1, GYRO_ACCEL2, PPG, LSM6DSV, LIGHT, SKIN_TEMP] {
        assert!(seen.get(&id).is_some_and(|&n| n > 50), "{}: {:?}", id, seen);
    }
}
