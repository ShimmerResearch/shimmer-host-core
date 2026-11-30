//! The binary files a Verisense logs, read into payloads, blocks and samples, against ASM_PC's
//! file parser (DEV-1381), and where the library departs from it, against the firmware.
//!
//! tests/data/java_verisense_files.txt (tools/java-reference/VerisenseFileReference.java) holds
//! synthetic files built from the firmware's storage format, and for each what the parser makes of
//! it: the payloads it reads, its times and footers, every block and sample, where it starts afresh,
//! where it starts a new CSV for a sensor, its warnings, how its parse ended, and the CSVs
//! `AsmBinaryFileParse` itself wrote. The parser is the check for every value and time where it
//! reads as the firmware writes. Where it does not (each named in `Departure`), each test builds the
//! firmware's value, requires the library to give it, and requires the parser's recorded value to be
//! the one its own rule gives, so that the departure stays visible.

mod common;

use std::collections::BTreeMap;

use common::{java_double, repo_text, same};
use shimmer_logandstream::verisense::data_block::{
    Sample, ACCEL_1, ADC, ALGO_HUB, GYRO_ACCEL2, HUB_PPG_COLUMNS_WARNING, LIGHT, LSM6DSV, PPG,
    SKIN_TEMP,
};
use shimmer_logandstream::verisense::data_file::{
    read_data_file, recover_rtc, DataFile, Payload, Problem, Restart, RunStart,
};
use shimmer_logandstream::verisense::fields;

const REFERENCE: &str = "tests/data/java_verisense_files.txt";

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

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

/// A block as the parser lists it: a whole block (part 0) or a half of one split at midday or
/// midnight (1, 2).
#[derive(Debug, Clone)]
struct JavaBlock {
    offset: usize,
    sensor_id: u8,
    part: u8,
    /// Its sample count; an LSM6DSV block's reference stream's.
    count: usize,
    end_ms: f64,
    samples: Vec<JavaSample>,
}

#[derive(Debug, Clone)]
struct JavaTimes {
    start_ms: f64,
    end_ms: f64,
    uc_start_ms: f64,
    uc_end_ms: f64,
    temperature_raw: i64,
    temperature_c: f64,
    battery_mv: i64,
}

#[derive(Debug, Clone)]
struct JavaPayload {
    offset: usize,
    index: u16,
    length: u16,
    crc: bool,
    restart: Option<String>,
    /// None where the parser threw before it had read the payload.
    times: Option<JavaTimes>,
    blocks: Vec<JavaBlock>,
}

#[derive(Debug, Clone)]
struct Case {
    name: String,
    bytes: Vec<u8>,
    payloads: Vec<JavaPayload>,
    /// (sensor, payload, block as listed, reason).
    segments: Vec<(String, usize, usize, String)>,
    warnings: Vec<String>,
    end: String,
    /// The sensor-data CSVs `AsmBinaryFileParse` wrote: (file, data lines).
    csvs: Vec<(String, usize)>,
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    let mut columns: Vec<(String, String, String)> = Vec::new();
    for line in repo_text(REFERENCE).lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "FILE" {
            cases.push(Case {
                name: f[1].to_string(),
                bytes: unhex(f[2]),
                payloads: Vec::new(),
                segments: Vec::new(),
                warnings: Vec::new(),
                end: String::new(),
                csvs: Vec::new(),
            });
            continue;
        }
        let case = cases.last_mut().unwrap();
        assert_eq!(case.name, f[1]);
        let n = |i: usize| f[i].parse::<usize>().unwrap();
        match f[0] {
            "PAYLOAD" => case.payloads.push(JavaPayload {
                offset: n(3),
                index: n(4) as u16,
                length: n(5) as u16,
                crc: f[6] == "1",
                restart: None,
                times: None,
                blocks: Vec::new(),
            }),
            "RESTART" => case.payloads[n(2)].restart = Some(f[3].to_string()),
            "TIMES" => {
                case.payloads[n(2)].times = Some(JavaTimes {
                    start_ms: java_double(f[3]),
                    end_ms: java_double(f[4]),
                    uc_start_ms: java_double(f[5]),
                    uc_end_ms: java_double(f[6]),
                    temperature_raw: f[7].parse().unwrap(),
                    temperature_c: java_double(f[8]),
                    battery_mv: f[9].parse().unwrap(),
                })
            }
            "BLOCK" => case.payloads[n(2)].blocks.push(JavaBlock {
                offset: n(4),
                sensor_id: n(5) as u8,
                part: n(6) as u8,
                count: n(7),
                end_ms: java_double(f[9]),
                samples: Vec::new(),
            }),
            "COLUMNS" => {
                columns = f[4..]
                    .iter()
                    .map(|c| {
                        let p: Vec<&str> = c.split('|').collect();
                        (p[0].to_string(), p[1].to_string(), p[2].to_string())
                    })
                    .collect()
            }
            "SAMPLE" => {
                let mut values: Vec<JavaValue> = Vec::new();
                for ((channel, format, units), v) in columns.iter().zip(&f[6..]) {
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
                let block = &mut case.payloads[n(2)].blocks[n(3)];
                block.samples.push(JavaSample {
                    time_ms: java_double(f[5]),
                    values,
                });
            }
            "SEGMENT" => case
                .segments
                .push((f[2].to_string(), n(3), n(4), f[5].to_string())),
            "WARN" => case.warnings.push(f[2].to_string()),
            "END" => case.end = f[2].to_string(),
            "CSV" => case.csvs.push((f[2].to_string(), n(3))),
            other => panic!("unknown line {}", other),
        }
    }
    cases
}

/// The cases the reader refuses whole: a design before v8, which the parser reads as its older
/// design.
fn refused(case: &Case) -> bool {
    case.name == "design_v7"
}

fn case(name: &str) -> Case {
    cases().into_iter().find(|c| c.name == name).unwrap()
}

/// The library's payload at the parser's payload's offset.
fn at(file: &DataFile, offset: usize) -> Option<&Payload> {
    file.payloads.iter().find(|p| p.offset == offset)
}

/// The parser's blocks of a payload, whole: (its place among the payload's blocks, its parts).
fn whole_blocks(p: &JavaPayload) -> Vec<(usize, Vec<&JavaBlock>)> {
    let mut offsets: Vec<usize> = p.blocks.iter().map(|b| b.offset).collect();
    offsets.sort_unstable();
    offsets.dedup();
    offsets
        .iter()
        .enumerate()
        .map(|(k, &o)| (k, p.blocks.iter().filter(|b| b.offset == o).collect()))
        .collect()
}

/// Where the library departs from the parser, by case and channel: what of its output the
/// comparison leaves to the departure's own test.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Departure {
    /// Its times: the parser's rate is wrong.
    Times,
    /// Its calibrated values.
    Calibrated,
    /// The whole channel: the parser reads the block at the wrong offsets.
    Channel,
    /// Its continuity: the parser's rate, or its samples, are wrong.
    Runs,
    /// The payload's start, which is its earliest block's.
    Start,
}

/// The departures, each tested on its own (the data blocks' departures in
/// tests/verisense_data_block.rs), for a case, the board's SR number and a channel.
fn departures(case: &str, board: u8, channel: &str) -> Vec<Departure> {
    let mut d = Vec::new();
    // The PPG's rate over its averaging (data blocks); the charging voltage, which the parser does
    // not read, and so reads the battery's block at the wrong offsets.
    if case == "ppg_sr68_6" {
        d.extend([Departure::Runs, Departure::Start]);
        if channel.starts_with("PPG") {
            d.push(Departure::Times);
        }
    }
    if case == "battery_vprog_sr68_8" {
        d.extend([Departure::Runs, Departure::Start]);
        if ["Battery", "USB_Connection_State"].contains(&channel) {
            d.push(Departure::Channel);
        }
    }
    // The LSM6DSV's mag spread back from the end (data blocks).
    if channel.starts_with("Mag") {
        d.push(Departure::Times);
    }
    // The GSR+'s battery divider of 2.0, the USB connection from bit 15 (data blocks).
    if channel == "USB_Connection_State" || (board == 62 && channel == "Battery") {
        d.push(Departure::Calibrated);
    }
    d
}

/// The channels the parser's algorithms add (`VerisenseDeviceAdvanced`), which are not the reader's.
fn is_algorithm(channel: &str) -> bool {
    channel.starts_with("PPGtoHR") || channel.starts_with("PPG_IBI")
}

/// Each channel's values in order, with their sample's time: (time, raw, calibrated, units).
type Points = BTreeMap<String, Vec<(f64, Option<f64>, f64, String)>>;

fn java_points(samples: &[&JavaSample]) -> Points {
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

/// Every payload the parser reads whole, the reader reads at the same place, with the same index and
/// length; each the parser skips for its CRC, the reader skips for it too.
#[test]
fn every_payload_the_parser_reads_the_reader_reads_at_the_same_place() {
    let mut read = 0;
    let mut skipped = 0;
    for case in cases().iter().filter(|c| !refused(c)) {
        let file = read_data_file(&case.bytes);
        for p in &case.payloads {
            if !p.crc {
                assert!(
                    file.problems.iter().any(
                        |q| matches!(q, Problem::Crc { offset, index, .. } if *offset == p.offset && *index == p.index)
                    ),
                    "{}: no CRC problem at {}",
                    case.name,
                    p.offset
                );
                assert!(at(&file, p.offset).is_none());
                skipped += 1;
                continue;
            }
            if p.times.is_none() {
                continue;
            }
            let ours = at(&file, p.offset)
                .unwrap_or_else(|| panic!("{}: no payload at {}", case.name, p.offset));
            assert_eq!(
                (ours.index, ours.length),
                (p.index, p.length),
                "{}",
                case.name
            );
            read += 1;
        }
    }
    assert!(read > 70 && skipped == 1, "{} {}", read, skipped);
}

/// Each payload's times, on both clocks, its temperature and its battery, as the parser gives
/// them, but the battery above 4095 mV and the departures' starts.
#[test]
fn each_payloads_times_and_footer_are_the_parsers() {
    let mut payloads = 0;
    for case in cases().iter().filter(|c| !refused(c)) {
        let file = read_data_file(&case.bytes);
        for p in &case.payloads {
            let Some(t) = &p.times else { continue };
            let ours = at(&file, p.offset).unwrap();
            let at = format!("{} payload at {}", case.name, p.offset);
            assert!(same(ours.end_time_ms, t.end_ms), "{}: end", at);
            if !departures(&case.name, ours.hardware.major, "").contains(&Departure::Start) {
                assert!(
                    same(ours.start_time_ms, t.start_ms),
                    "{}: start {} vs {}",
                    at,
                    ours.start_time_ms,
                    t.start_ms
                );
                // The parser holds Double.MAX_VALUE and Double.MIN_VALUE where it has no clock.
                match ours.uc_start_time_ms {
                    Some(ms) => assert!(same(ms, t.uc_start_ms), "{}: uc start", at),
                    None => assert_eq!(t.uc_start_ms, f64::MAX, "{}", at),
                }
            }
            match ours.uc_end_time_ms {
                Some(ms) => assert!(same(ms, t.uc_end_ms), "{}: uc end", at),
                None => assert_eq!(t.uc_end_ms, f64::from_bits(1), "{}", at),
            }
            assert_eq!(ours.temperature_raw as i64, t.temperature_raw, "{}", at);
            assert!(same(ours.temperature_c, t.temperature_c), "{}: °C", at);
            if ours.design < 13 {
                // The parser keeps 12 bits of the battery before the second generation.
                assert_eq!(ours.battery_mv as i64 & 0x0FFF, t.battery_mv, "{}", at);
            } else {
                assert_eq!(ours.battery_mv as i64, t.battery_mv, "{}", at);
            }
            payloads += 1;
        }
    }
    assert!(payloads > 70, "{}", payloads);
}

/// Every sample of every block the parser decodes, every channel it gives but its algorithms', the
/// library gives with the same units, values and times to the last bit, but for the departures;
/// and each block's end. A block the parser splits at midday or midnight is the library's one
/// block.
#[test]
fn every_sample_is_the_parsers_where_it_reads_as_the_firmware_writes() {
    let mut blocks = 0;
    let mut values = 0;
    for case in cases().iter().filter(|c| !refused(c)) {
        let file = read_data_file(&case.bytes);
        for p in &case.payloads {
            if p.times.is_none() {
                continue;
            }
            let ours = at(&file, p.offset).unwrap();
            for (k, parts) in whole_blocks(p) {
                let at = format!("{} payload at {} block {}", case.name, p.offset, k);
                let mine = ours
                    .blocks
                    .iter()
                    .find(|b| b.index == k)
                    .unwrap_or_else(|| panic!("{}: not decoded", at));
                assert_eq!(mine.block.sensor_id, parts[0].sensor_id, "{}", at);
                let last = parts.last().unwrap();
                assert!(same(mine.block.end_time_ms, last.end_ms), "{}: end", at);
                let samples: Vec<&JavaSample> = parts.iter().flat_map(|b| &b.samples).collect();
                let theirs = java_points(&samples);
                let mine = library_points(&mine.block.samples);
                for (channel, points) in &theirs {
                    let skip = departures(&case.name, ours.hardware.major, channel);
                    if is_algorithm(channel) || skip.contains(&Departure::Channel) {
                        continue;
                    }
                    let mine = mine
                        .get(channel)
                        .unwrap_or_else(|| panic!("{}: no {}", at, channel));
                    assert_eq!(points.len(), mine.len(), "{}: {} values", at, channel);
                    for (n, (j, m)) in points.iter().zip(mine).enumerate() {
                        let at = format!("{} {} #{}", at, channel, n);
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
                blocks += 1;
            }
        }
    }
    assert!(blocks > 150 && values > 15_000, "{} {}", blocks, values);
}

/// The block an LSM6DS3, LSM6DSV, PPG or ADC block's parser key names, and the library's sensor ID
/// for a parser key.
fn sensor_id(key: &str) -> u8 {
    match key {
        "LIS2DW12" => ACCEL_1,
        "LSM6DS3" => GYRO_ACCEL2,
        "LSM6DSV" => LSM6DSV,
        "MAX86916" => PPG,
        "Battery" | "GSR" => ADC,
        "VD6283" => LIGHT,
        "MLX90632" => SKIN_TEMP,
        other => panic!("{}", other),
    }
}

/// Where the parser starts afresh, and where it starts a new CSV for a sensor, the library gives:
/// each restart and its reason, and each run's start and its reason, and a split inside a block at
/// the parser's sample; and nowhere else.
#[test]
fn the_restarts_and_runs_are_the_parsers() {
    let mut restarts = 0;
    let mut runs = 0;
    let mut splits = 0;
    for case in cases().iter().filter(|c| !refused(c)) {
        let file = read_data_file(&case.bytes);
        let departs = departures(&case.name, 0, "").contains(&Departure::Runs);
        let mut expected: Vec<(usize, usize, String)> = Vec::new();
        for (number, p) in case.payloads.iter().enumerate() {
            if p.times.is_none() {
                continue;
            }
            let ours = at(&file, p.offset).unwrap();
            let restart = match p.restart.as_deref() {
                None => None,
                Some("config") => Some(Restart::ConfigurationChanged),
                Some("reset") => Some(Restart::Reset),
                Some("midday" | "midnight") => Some(Restart::MiddayOrMidnight),
                Some(other) => panic!("{}", other),
            };
            assert_eq!(ours.restart, restart, "{} payload {}", case.name, number);
            restarts += restart.is_some() as usize;
            if departs {
                continue;
            }
            let whole = whole_blocks(p);
            for (key, _, listed, reason) in case.segments.iter().filter(|s| s.1 == number) {
                let b = &p.blocks[*listed];
                let (k, parts) = whole
                    .iter()
                    .find(|(_, parts)| parts[0].offset == b.offset)
                    .unwrap();
                let mine = ours.blocks.iter().find(|x| x.index == *k).unwrap();
                assert_eq!(mine.block.sensor_id, sensor_id(key));
                let at = format!("{} payload {} block {} {}", case.name, number, k, key);
                if b.part == 2 {
                    assert_eq!(reason, "transition", "{}", at);
                    assert_eq!(mine.split_at, Some(parts[0].count), "{}", at);
                    expected.push((number, *k, "split".to_string()));
                    splits += 1;
                } else {
                    let run = match reason.as_str() {
                        "start" => RunStart::Start,
                        "gap" => RunStart::Gap,
                        "transition" => RunStart::MiddayOrMidnight,
                        other => panic!("{}", other),
                    };
                    assert_eq!(mine.run, Some(run), "{}", at);
                    expected.push((number, *k, "run".to_string()));
                    runs += 1;
                }
            }
            // And nowhere else.
            for b in &ours.blocks {
                let listed = |what: &str| {
                    expected
                        .iter()
                        .any(|e| e.0 == number && e.1 == b.index && e.2 == what)
                };
                let at = format!("{} payload {} block {}", case.name, number, b.index);
                assert_eq!(b.run.is_some(), listed("run"), "{}: {:?}", at, b.run);
                assert_eq!(b.split_at.is_some(), listed("split"), "{}", at);
            }
        }
    }
    assert!(
        restarts >= 12 && runs > 60 && splits == 5,
        "{} {} {}",
        restarts,
        runs,
        splits
    );
}

/// The CSVs `AsmBinaryFileParse` itself wrote for the LIS2DW12, where it is the only accel and the
/// parse ran to the end: one for each run of the library's, each of its run's samples.
#[test]
fn the_parsers_own_accel_csvs_are_the_runs() {
    let mut files = 0;
    for case in cases().iter().filter(|c| !refused(c)) {
        let file = read_data_file(&case.bytes);
        let ids: Vec<u8> = file
            .payloads
            .iter()
            .flat_map(|p| p.blocks.iter().map(|b| b.block.sensor_id))
            .collect();
        let other_accel = ids.iter().any(|&i| i == GYRO_ACCEL2 || i == LSM6DSV);
        if case.end != "ok" || other_accel {
            continue;
        }
        let theirs: Vec<usize> = case
            .csvs
            .iter()
            .filter(|(f, _)| f.starts_with("Accel_DEFAULT_CAL"))
            .map(|c| c.1)
            .collect();
        if theirs.is_empty() || departures(&case.name, 0, "").contains(&Departure::Runs) {
            continue;
        }
        let mut runs: Vec<usize> = Vec::new();
        for b in file.payloads.iter().flat_map(|p| &p.blocks) {
            if b.block.sensor_id != ACCEL_1 {
                continue;
            }
            let n = b.block.samples.len();
            if b.run.is_some() || runs.is_empty() {
                runs.push(0);
            }
            match b.split_at {
                Some(s) => {
                    *runs.last_mut().unwrap() += s;
                    runs.push(n - s);
                }
                None => *runs.last_mut().unwrap() += n,
            }
        }
        assert_eq!(runs, theirs, "{}", case.name);
        files += theirs.len();
    }
    assert!(files > 25, "{}", files);
}

/// The ambient light's rate field: the parser warns of a reserved index, and of 0 from firmware
/// v2.02.000, once; of 0 from earlier firmware, which did not store it, not at all.
#[test]
fn the_light_rate_warnings_are_the_parsers() {
    for (name, index) in [
        ("light_rate_not_stored", None),
        ("light_rate_zero_on_v2_02", Some(0)),
        ("light_rate_reserved", Some(9)),
    ] {
        let case = case(name);
        let file = read_data_file(&case.bytes);
        let ours: Vec<u8> = file
            .problems
            .iter()
            .filter_map(|p| match p {
                Problem::LightRate { index, .. } => Some(*index),
                _ => None,
            })
            .collect();
        assert_eq!(ours, index.into_iter().collect::<Vec<u8>>(), "{}", name);
        assert_eq!(case.warnings.len(), ours.len(), "{}", name);
        if index == Some(9) {
            assert!(case.warnings[0].contains("reserved index 9"));
        }
    }
}

/// A file the parser cannot read to its end: cut short in its last payload, or ending in an erased
/// bank. The parser throws there, keeping what it read; the reader stops there and says why.
#[test]
fn a_file_cut_short_or_ending_in_an_erased_bank_stops_there() {
    let cut = case("cut_short");
    assert_eq!(cut.end, "IOException: No bytes available in input stream");
    let file = read_data_file(&cut.bytes);
    assert_eq!(file.payloads.len(), 1);
    assert_eq!(
        file.problems,
        [Problem::CutShort {
            offset: 441,
            needed: 441,
            available: 291
        }]
    );
    for name in ["erased_bank", "erased_only"] {
        let case = case(name);
        assert!(case.end.starts_with("IOException: Bad Crc binary file"));
        let file = read_data_file(&case.bytes);
        let offset = file
            .payloads
            .first()
            .map_or(0, |p| p.offset + p.length as usize + 6);
        assert_eq!(file.problems, [Problem::Erased { offset }], "{}", name);
        assert_eq!(file.payloads.len(), case.payloads.len());
    }
    // A payload whose CRC fails is skipped, and the next is judged against the one before it.
    let file = read_data_file(&case("bad_crc").bytes);
    assert_eq!(file.payloads.len(), 2);
    assert_eq!(file.payloads[1].blocks[0].run, Some(RunStart::Gap));
}

// --- Departures ----------------------------------------------------------------------------------

/// The parser's own payloads before the one it throws on.
fn read_by_the_parser(case: &Case) -> usize {
    case.payloads.iter().filter(|p| p.times.is_some()).count()
}

/// Before firmware v2.02.000 (here v2.01.003) the second-generation Pulse+'s PPG block is the
/// algorithm hub's samples of green, IR and red with no count, taken as the 32 its staging holds
/// at most (hal_algoHubStream.c, NUM_ALGO_PPG_SAMPLES_PER_BLOCK and ALGO_PPG_BYTES_PER_SAMPLE), at
/// 25 Hz whatever PPG_SR holds (here 200 Hz); the parser takes it for 17 samples of each channel on
/// (`calculateFifoBlockSize`), loses its place and throws on the next block. Its values are the
/// FIFO words as the firmware wrote them, unsigned, and the reader warns, once, that two of the
/// three hold other measurements than their names (DEV-1619).
#[test]
fn a_second_generation_ppg_block_is_the_hubs_32_samples() {
    let case = case("gen2_ppg_hub_sr68_9");
    assert!(case.end.contains("SensorID=0xE8 not supported"));
    assert_eq!(read_by_the_parser(&case), 0);
    let file = read_data_file(&case.bytes);
    let firmware = file.payloads[0].firmware;
    assert_eq!(
        file.problems,
        [Problem::HubPpgColumns {
            payload: 0,
            firmware
        }]
    );
    let record = fields::problem(&file.problems[0]);
    assert!(record.contains(&("kind", fields::Value::Text("HUB_PPG_COLUMNS".to_string()))));
    assert!(record.contains(&(
        "warning",
        fields::Value::Text(HUB_PPG_COLUMNS_WARNING.to_string())
    )));
    let p = &file.payloads[0];
    assert_eq!((p.firmware.major, p.firmware.minor), (2, 1));
    // PPG_SR, header byte 21's bits 4-2: 200 Hz.
    assert_eq!((case.bytes[21] >> 2) & 0x07, 2);
    let blocks: Vec<usize> = p.blocks.iter().map(|b| b.block.samples.len()).collect();
    assert_eq!(blocks, [32, 32, 32]);
    for b in &p.blocks {
        assert_eq!(b.block.sampling_rate, 25.0);
    }
    let continuous: Vec<Option<bool>> = p.blocks.iter().map(|b| b.block.continuous).collect();
    assert_eq!(continuous, [None, Some(true), Some(true)]);
    let first = &p.blocks[0].block.samples[0];
    let raw = &case.bytes[4 + 32 + 4..];
    let count =
        |i: usize| u32::from_le_bytes([raw[3 * i], raw[3 * i + 1], raw[3 * i + 2], 0]) as f64;
    assert_eq!(first.value("PPG_Green").unwrap().raw, Some(count(0)));
    assert_eq!(first.value("PPG_Red").unwrap().raw, Some(count(2)));
}

/// From firmware v2.02.000 the hub's PPG block is counted: its sample count, then that many
/// samples of the header's green, IR and red that are on (byte 17; blue ignored), 3, 6 or 9 bytes
/// each, so that the block is walked by its count and the block after it found; at 25 Hz, or 200
/// Hz where PPG_SR (byte 21) is 2 or above (hal_algoHubStream.c, copyAlgoPpgSampleBufferAndReset;
/// the doc, §4.4). Each block holds what one drain of the hub read. Each value is signed, 24 bits
/// least significant first, from -524288 to full scale's 524287 (DEV-1619), and nothing is warned
/// of. The parser takes the block for the MAX86916's 17 samples of each channel on, and throws.
#[test]
fn a_hub_ppg_block_from_v2_02_000_is_walked_by_its_count() {
    type Expected<'a> = (&'a str, &'a [usize], &'a [&'a str], f64, &'a str);
    let cases: [Expected; 3] = [
        (
            "gen2_ppg_hub_counted_sr68_9",
            &[6, 7, 6, 32],
            &["PPG_Green", "PPG_Red"],
            25.0,
            "ArrayIndexOutOfBoundsException",
        ),
        (
            "gen2_ppg_hub_ir_200hz_sr68_10",
            &[24, 24, 24, 9],
            &["PPG_IR"],
            200.0,
            "SensorID=0x84 not supported",
        ),
        (
            "gen2_ppg_hub_all_sr68_9",
            &[5, 6],
            &["PPG_Green", "PPG_IR", "PPG_Red"],
            25.0,
            "ArrayIndexOutOfBoundsException",
        ),
    ];
    for (name, counts, channels, rate, end) in cases {
        let case = case(name);
        assert!(case.end.contains(end), "{}: {}", name, case.end);
        assert_eq!(read_by_the_parser(&case), 0);
        let file = read_data_file(&case.bytes);
        assert!(file.problems.is_empty(), "{}: {:?}", name, file.problems);
        assert_eq!(file.payloads[0].firmware.minor, 2);
        let ppg: Vec<_> = file
            .payloads
            .iter()
            .flat_map(|p| &p.blocks)
            .map(|b| &b.block)
            .filter(|b| b.sensor_id == PPG)
            .collect();
        let samples: Vec<usize> = ppg.iter().map(|b| b.samples.len()).collect();
        assert_eq!(samples, counts, "{}", name);
        for (k, b) in ppg.iter().enumerate() {
            assert_eq!(b.sampling_rate, rate, "{}", name);
            assert_eq!(
                b.continuous,
                (k > 0).then_some(true),
                "{} block {}",
                name,
                k
            );
            for s in &b.samples {
                let names: Vec<&str> = s.values.iter().map(|v| v.channel).collect();
                assert_eq!(names, channels, "{}", name);
            }
        }
        // The first block is the payload's first: its count, then its first sample's channels,
        // their bytes sign-extended from bit 23.
        let data = &case.bytes[4 + 32 + 4..];
        assert_eq!(data[0] as usize, counts[0]);
        for (i, channel) in channels.iter().enumerate() {
            let b = &data[1 + 3 * i..4 + 3 * i];
            let count = (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f64;
            assert_eq!(ppg[0].samples[0].value(channel).unwrap().raw, Some(count));
        }
    }
    // Each file's first sample holds the extremes: -1, full scale, the least.
    let first = |name: &str| -> Vec<f64> {
        let file = read_data_file(&case(name).bytes);
        let block = &file.payloads[0].blocks[0].block;
        block.samples[..2]
            .iter()
            .flat_map(|s| s.values.iter().map(|v| v.calibrated))
            .collect()
    };
    let counted = first("gen2_ppg_hub_counted_sr68_9");
    assert_eq!(counted[..3], [524287.0, -524288.0, -1.0]);
    let ir = first("gen2_ppg_hub_ir_200hz_sr68_10");
    assert_eq!(ir, [524287.0, -524288.0]);
    let all = first("gen2_ppg_hub_all_sr68_9");
    assert_eq!(all[..3], [-1.0, 524287.0, -524288.0]);
    // The battery's block after the IR blocks, found by their counts.
    let file = read_data_file(&case("gen2_ppg_hub_ir_200hz_sr68_10").bytes);
    let ids: Vec<u8> = file.payloads[0]
        .blocks
        .iter()
        .map(|b| b.block.sensor_id)
        .collect();
    assert_eq!(ids, [PPG, PPG, ADC]);
    assert_eq!(file.payloads[0].blocks[2].block.samples.len(), 96);
}

/// A recording of the slow sensors alone: the firmware records whichever sensors are on
/// (backupConfigSettings, GEN_CFG_3); the parser refuses the file, finding none of its "primary"
/// sensors' rates (`getSamplingRateShimmer`, "Sampling frequency is zero").
#[test]
fn a_recording_of_the_slow_sensors_alone_is_read() {
    let case = case("gen2_slow_sensors_only_sr68_10");
    assert_eq!(
        case.end,
        "IOException: Sampling frequency is zero. Exiting..."
    );
    let file = read_data_file(&case.bytes);
    assert!(file.problems.is_empty(), "{:?}", file.problems);
    let ids: Vec<u8> = file
        .payloads
        .iter()
        .flat_map(|p| p.blocks.iter().map(|b| b.block.sensor_id))
        .collect();
    assert_eq!(ids.iter().filter(|&&i| i == LIGHT).count(), 3);
    assert_eq!(ids.iter().filter(|&&i| i == SKIN_TEMP).count(), 2);
    // The dark channel, at the rate index's 5 Hz; the skin temperature at 16 Hz over 3.
    let light = &file.payloads[0].blocks[0].block;
    assert_eq!(light.sampling_rate, 5.0);
    assert!(light.samples[0].value("Light_Dark").is_some());
    let skin = file
        .payloads
        .iter()
        .flat_map(|p| &p.blocks)
        .find(|b| b.block.sensor_id == SKIN_TEMP);
    assert_eq!(skin.unwrap().block.sampling_rate, 16.0 / 3.0);
}

/// A first-generation board on second-generation firmware: the firmware takes the LIS2DW12 and the
/// LSM6DS3 the board has (ShimBrd_isLsm6dsvSupported, by the board); the parser takes the LSM6DSV
/// from firmware v2.00.004 whatever the board, drops the LIS2DW12, and throws.
#[test]
fn a_first_generation_board_on_second_generation_firmware_is_read_by_its_board() {
    let case = case("gen1_board_fw2_sr62");
    assert_eq!(case.end, "ArithmeticException: / by zero");
    let file = read_data_file(&case.bytes);
    assert!(file.problems.is_empty(), "{:?}", file.problems);
    let p = &file.payloads[0];
    assert_eq!(p.design, 14);
    assert!(p.data_config.lsm6dsv.is_none());
    let lsm6ds3 = p.data_config.gyro_accel2.unwrap();
    assert_eq!(
        (lsm6ds3.gyro_range, lsm6ds3.accel_range, lsm6ds3.rate_hz),
        (Some(0), Some(1), 52.0)
    );
    assert_eq!(p.data_config.accel1.unwrap().rate_hz, 50.0);
    let ids: Vec<u8> = file
        .payloads
        .iter()
        .flat_map(|p| p.blocks.iter().map(|b| b.block.sensor_id))
        .collect();
    assert_eq!(ids.iter().filter(|&&i| i == ACCEL_1).count(), 2);
    assert_eq!(ids.iter().filter(|&&i| i == GYRO_ACCEL2).count(), 6);
    assert_eq!(ids.iter().filter(|&&i| i == ADC).count(), 1);
}

/// A block the parser has no length for (a reserved sensor ID), or no decoder for (the algorithm
/// hub's): the parser throws and reads no more of the file. The payload's length delimits it
/// (PayloadPackaging writes it), so the reader skips the payload it cannot walk, walks past the
/// algorithm hub's block by its count, and reads on.
#[test]
fn a_payload_with_a_block_the_parser_cannot_read_does_not_end_the_file() {
    let unknown = case("unknown_block");
    assert!(unknown.end.contains("SensorID=0x0A not supported"));
    assert_eq!(read_by_the_parser(&unknown), 0);
    let file = read_data_file(&unknown.bytes);
    assert!(matches!(
        &file.problems[..],
        [Problem::Unreadable {
            offset: 0,
            index: 0,
            ..
        }]
    ));
    assert_eq!(file.payloads.len(), 1);
    assert_eq!(file.payloads[0].blocks.len(), 2);

    let hub = case("algo_hub_block");
    assert!(hub.end.contains("SensorID=0x08 not supported"));
    let file = read_data_file(&hub.bytes);
    assert!(matches!(
        &file.problems[..],
        [Problem::NotDecoded {
            payload: 0,
            block: 2,
            sensor_id: ALGO_HUB,
            ..
        }]
    ));
    let blocks: usize = file.payloads.iter().map(|p| p.blocks.len()).sum();
    assert_eq!(blocks, 4);
}

/// A sensor whose rate is off in the header: its blocks cannot be timed and are refused, and the
/// others' are read; the parser refuses the whole file when it is its "primary" sensor
/// (`getSamplingRateShimmer`).
#[test]
fn a_sensor_whose_rate_is_off_is_refused_alone() {
    let case = case("rate_off");
    assert_eq!(
        case.end,
        "IOException: Sampling frequency is zero. Exiting..."
    );
    let file = read_data_file(&case.bytes);
    let refused: Vec<u8> = file
        .problems
        .iter()
        .map(|p| match p {
            Problem::NotDecoded { sensor_id, .. } => *sensor_id,
            other => panic!("{:?}", other),
        })
        .collect();
    assert_eq!(refused, [ACCEL_1, ACCEL_1]);
    let decoded: Vec<u8> = file
        .payloads
        .iter()
        .flat_map(|p| p.blocks.iter().map(|b| b.block.sensor_id))
        .collect();
    assert_eq!(decoded, [ADC, ADC]);
}

/// The charging voltage (VPROG): the firmware sets bit 0 of header byte 17 for it
/// (backupConfigSettings) and writes its word after the battery's in each ADC sample; the parser
/// ignores the bit, so takes the block for 96 battery samples and its words for batteries, and
/// judges each block a gap.
#[test]
fn the_charging_voltage_is_read_from_its_header_bit() {
    let case = case("battery_vprog_sr68_8");
    let file = read_data_file(&case.bytes);
    let adc = &file.payloads[0].blocks[0];
    assert!(file.payloads[0].data_config.adc.unwrap().vprog);
    assert_eq!(adc.block.samples.len(), 48);
    let raw = &case.bytes[4 + 25 + 4..];
    let word = |i: usize| (u16::from_le_bytes([raw[2 * i], raw[2 * i + 1]]) & 0x0FFF) as f64;
    assert_eq!(
        adc.block.samples[1].value("Battery").unwrap().raw,
        Some(word(2))
    );
    assert_eq!(
        adc.block.samples[1].value("Charging_Voltage").unwrap().raw,
        Some(word(3))
    );
    // The parser: 96 samples, the second its charging voltage's word, and a gap at the next block.
    let java = &case.payloads[0].blocks[0];
    assert_eq!(java.samples.len(), 96);
    let battery = java.samples[1]
        .values
        .iter()
        .find(|v| v.channel == "Battery")
        .unwrap();
    assert_eq!(battery.raw, Some(word(1)));
    assert!(case
        .segments
        .iter()
        .any(|s| s.0 == "Battery" && s.3 == "gap"));
    assert!(file
        .payloads
        .iter()
        .flat_map(|p| &p.blocks)
        .all(|b| b.run != Some(RunStart::Gap)));
}

/// The footer's battery is the firmware's millivolts in 16 bits (hal_asm_battery.c,
/// measureBatteryVoltage; the doc, §9.5); the parser keeps 12 bits before the second generation, so
/// a full battery's 4150 mV reads 54.
#[test]
fn the_footers_battery_is_sixteen_bits() {
    let case = case("lis2dw12_gsr_sr62");
    let file = read_data_file(&case.bytes);
    assert_eq!(file.payloads[0].battery_mv, 4150);
    assert_eq!(case.payloads[0].times.as_ref().unwrap().battery_mv, 54);
}

/// A payload from before design v8 (firmware v1.02.070) holds no data blocks: the reader refuses
/// it, walking past it by its length (its configuration's 20 bytes not counted, before v8); the
/// parser reads it as its older design.
#[test]
fn a_payload_before_design_v8_is_refused() {
    let case = case("design_v7");
    assert_eq!(case.end, "ok");
    let file = read_data_file(&case.bytes);
    assert!(file.payloads.is_empty());
    let refused: Vec<(usize, u16)> = file
        .problems
        .iter()
        .map(|p| match p {
            Problem::UnsupportedDesign { offset, index, .. } => (*offset, *index),
            other => panic!("{:?}", other),
        })
        .collect();
    assert_eq!(refused, [(0, 0)]);
    assert_eq!(case.bytes.len(), 4 + 20 + 400 + 2);
}

// --- The real-world clock --------------------------------------------------------------------------

/// A boot whose first payloads were stored before the clock was set, in a file of their own, and
/// whose next payload, in the next file, has it set: `recover_rtc` gives the first file the second's
/// offset, so each sample is its microcontroller time plus that offset, and another boot's file,
/// whose clock is never set, is left on the microcontroller's clock and said so.
#[test]
fn payloads_stored_before_the_clock_was_set_take_the_offset_of_the_next_with_it_set() {
    let unset = case("rtc_unset_file");
    let set = case("rtc_set_file");
    let other = case("rtc_other_boot_file");
    let plain = read_data_file(&unset.bytes);
    assert!(plain
        .payloads
        .iter()
        .all(|p| p.is_clock_set() == Some(false)));
    let set_file = read_data_file(&set.bytes);
    let offset = set_file.payloads[0].rwc_offset_ms.unwrap();
    assert!(offset > 1.7e12);
    assert_eq!(
        set_file.payloads[0].index,
        plain.payloads.last().unwrap().index + 1
    );

    let files = recover_rtc(&[&unset.bytes, &set.bytes, &other.bytes]);
    for (p, q) in files[0].payloads.iter().zip(&plain.payloads) {
        assert_eq!(p.rwc_offset_ms, Some(offset));
        assert!(same(p.end_time_ms, q.uc_end_time_ms.unwrap() + offset));
        for (b, c) in p.blocks.iter().zip(&q.blocks) {
            assert_eq!(b.uc_end_time_ms, c.uc_end_time_ms);
            assert!(same(
                b.block.end_time_ms,
                c.uc_end_time_ms.unwrap() + offset
            ));
            // Timed back on the microcontroller's clock, then moved by the offset.
            for (s, t) in b.block.samples.iter().zip(&c.block.samples) {
                assert!((s.time_ms - (t.time_ms + offset)).abs() < 1e-3);
            }
        }
    }
    assert!(files[0].problems.is_empty());
    assert_eq!(files[1], set_file);
    let other_file = &files[2];
    assert_eq!(
        other_file.problems,
        [Problem::ClockNotRecovered { payload: 0 }]
    );
    assert_eq!(other_file.payloads, read_data_file(&other.bytes).payloads);
}

/// The clock set part way through a file: the payloads before take the offset of the first after,
/// and the run follows on across them once recovered, where read alone the jump from 1970 is a gap.
#[test]
fn the_clock_set_part_way_through_a_file_recovers_the_payloads_before() {
    let case = case("rtc_set_within_file");
    let plain = read_data_file(&case.bytes);
    assert_eq!(
        plain
            .payloads
            .iter()
            .map(|p| p.is_clock_set())
            .collect::<Vec<_>>(),
        [Some(false), Some(false), Some(true)]
    );
    assert_eq!(plain.payloads[2].blocks[0].run, Some(RunStart::Gap));
    let files = recover_rtc(&[&case.bytes]);
    let offset = plain.payloads[2].rwc_offset_ms;
    assert!(files[0].payloads.iter().all(|p| p.rwc_offset_ms == offset));
    // The schedule after the clock was set starts 2000 ticks after the last packaging: an overlap,
    // which is still a gap, but now a small one.
    let p = &files[0].payloads[2];
    let before = files[0].payloads[1]
        .blocks
        .last()
        .unwrap()
        .block
        .end_time_ms;
    let first = p.blocks[0].block.end_time_ms;
    assert!(first - before < 1000.0, "{}", first - before);
}
