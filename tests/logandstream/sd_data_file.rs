//! SD data files, read as Consensys imports them (the Java ShimmerSDLog), every value compared bit
//! for bit (see tests/data/README.md):
//!
//! - two long recordings, a Shimmer3R's (13 minutes) and a Shimmer3's (15 minutes, 102.4 Hz, its
//!   clock never set), with every inertial sensor, GSR, PPG and pressure, checked raw and
//!   calibrated, every record, against the database ConsensysPRO v2.2.11 imported each into. Each
//!   crosses a timestamp wrap, the gyro's on-the-fly offset calibration acts on both, and the
//!   Shimmer3's has gaps where the firmware dropped samples;
//! - three short files (wide-range accel, GSR, PPG, BMP390, 24-bit ExG) and their Consensys
//!   exports, which hold the calibrated channels only.
//!
//! The three exports predate two driver changes, which these files are checked against as they
//! are now: DEV-1070, which decodes a GSR code below the amplifier's reference as an open circuit
//! (`gsr_open_circuit_rows_follow_dev_1070`), and DEV-1095, which places each file on its first
//! record's own counter time rather than the header's (`each_file_starts_at_its_first_records_own_time`).

use crate::common;

use common::*;
use shimmer_host_core::logandstream::model::{Format, SD_SYNC_NOT_SUPPORTED};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;
use shimmer_host_core::logandstream::sensors::{gsr, GSR_AUTO_RANGE};

/// The files with a Consensys export, and how far each first record was sampled from the header's
/// initial timestamp, in ticks: the DEV-1095 lead their exports do not have.
const FILES: [(&str, &str, i64); 3] = [
    (
        "shimmer3_gsr_ppg",
        "Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.004, 51.2 Hz, SD data file, records of 13 bytes",
        -297,
    ),
    (
        "shimmer3r_bmp390_gsr",
        "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.014, 51.2 Hz, SD data file, records of 19 bytes",
        1733,
    ),
    (
        "shimmer3r_exg_24bit",
        "Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.015, 51.2 Hz, SD data file, records of 23 bytes",
        1679,
    ),
];

/// A recording checked against Consensys's database (see tests/data/README.md).
struct Recording {
    name: &'static str,
    summary: &'static str,
    /// DEV-1095: how far the first record was sampled from the header's initial timestamp.
    lead: i64,
    /// Ticks from one sample to the next.
    period: f64,
    /// Where the records' 24-bit timestamps wrap.
    wraps: &'static [usize],
    /// Where the firmware dropped samples: the record after the gap, and how many are missing.
    gaps: &'static [(usize, u32)],
}

const RECORDINGS: [Recording; 2] = [
    Recording {
        name: "shimmer3r_imu_gsr_bmp390_13min",
        summary: "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.018, 51.2 Hz, SD data file, records of 37 bytes",
        lead: 1414,
        period: 640.0,
        wraps: &[17467],
        gaps: &[],
    },
    Recording {
        name: "shimmer3_imu_gsr_bmp280_15min",
        summary: "Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.005, 102.4 Hz, SD data file, records of 38 bytes",
        lead: -1814,
        period: 320.0,
        wraps: &[47971],
        gaps: &[(1, 6), (13991, 12), (63134, 12), (83475, 8)],
    },
];

fn file(name: &str) -> Vec<u8> {
    repo_bytes(&format!("tests/data/sd/{}.bin", name))
}

/// A Consensys export: its column names (without the device prefix) and its rows.
fn export(name: &str) -> (Vec<String>, Vec<Vec<f64>>) {
    let text = repo_text(&format!("tests/data/sd/{}.consensys.csv", name));
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    assert!(lines.next().unwrap().starts_with("\"sep="));
    let columns = lines
        .next()
        .unwrap()
        .split('\t')
        .filter(|c| !c.is_empty())
        .map(|c| c.splitn(3, '_').nth(2).unwrap().to_string())
        .collect();
    lines.next(); // units
    let rows = lines
        .map(|l| {
            l.split('\t')
                .filter(|v| !v.is_empty())
                .map(java_double)
                .collect()
        })
        .collect();
    (columns, rows)
}

/// The whole file, `chunk` bytes at a time: the events, and the samples' values.
fn read(bytes: &[u8], chunk: usize) -> (SdDataFile, Vec<Event>, Vec<Vec<f64>>) {
    let mut sd = SdDataFile::new();
    let mut events = Vec::new();
    for part in bytes.chunks(chunk) {
        events.extend(sd.receive(part));
    }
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

fn others(events: &[Event]) -> Vec<&Event> {
    events
        .iter()
        .filter(|e| !matches!(e, Event::Sample(_) | Event::Initialised(_)))
        .collect()
}

/// The channel a Consensys export column holds.
fn channel_of(column: &str) -> &str {
    channel_of_handle(column.strip_suffix("_CAL").expect("a calibrated column"))
}

/// The channel a Consensys name holds: the export's and the database's names are the driver's
/// database handles where it has one, and its channel names otherwise.
fn channel_of_handle(name: &str) -> &str {
    match name {
        "Timestamp_Unix" | "Real_Time_Clock" => "RealTime",
        "TimeStamp" => "Timestamp",
        "Clock_3_LSB" => "Clock 3_LSB",
        "KXTC9_2050_X" => "Accel_LN_X",
        "KXTC9_2050_Y" => "Accel_LN_Y",
        "KXTC9_2050_Z" => "Accel_LN_Z",
        "LSM303AHTR_ACC_X" => "Accel_WR_X",
        "LSM303AHTR_ACC_Y" => "Accel_WR_Y",
        "LSM303AHTR_ACC_Z" => "Accel_WR_Z",
        "MPU9250_GYRO_X" => "Gyro_X",
        "MPU9250_GYRO_Y" => "Gyro_Y",
        "MPU9250_GYRO_Z" => "Gyro_Z",
        "LSM303AHTR_MAG_X" => "Mag_X",
        "LSM303AHTR_MAG_Y" => "Mag_Y",
        "LSM303AHTR_MAG_Z" => "Mag_Z",
        "F5437a_Int_A2_Battery" => "Battery",
        "F5437a_PPG_A13" => "PPG_A13",
        "BMP280_Pressure" => "Pressure_BMP280",
        "BMP280_Temperature" => "Temperature_BMP280",
        "LSM6DSV_X" => "Accel_LN_X",
        "LSM6DSV_Y" => "Accel_LN_Y",
        "LSM6DSV_Z" => "Accel_LN_Z",
        "LIS2DW12_ACC_X" => "Accel_WR_X",
        "LIS2DW12_ACC_Y" => "Accel_WR_Y",
        "LIS2DW12_ACC_Z" => "Accel_WR_Z",
        "LSM6DSV_GYRO_X" => "Gyro_X",
        "LSM6DSV_GYRO_Y" => "Gyro_Y",
        "LSM6DSV_GYRO_Z" => "Gyro_Z",
        "LIS2MDL_MAG_X" => "Mag_X",
        "LIS2MDL_MAG_Y" => "Mag_Y",
        "LIS2MDL_MAG_Z" => "Mag_Z",
        "F5437a_Int_A1_GSR" => "GSR_Skin_Resistance",
        "GSR_Conductance" => "GSR_Skin_Conductance",
        "F5437a_PPG_A1" => "PPG_A1",
        "BMP390_Pressure" => "Pressure_BMP390",
        "BMP390_Temperature" => "Temperature_BMP390",
        _ => name,
    }
}

/// The header's initial timestamp, in ticks.
fn initial_ticks(h: &[u8]) -> f64 {
    [h[251], h[255], h[254], h[253], h[252]]
        .iter()
        .fold(0u64, |v, &b| v << 8 | b as u64) as f64
}

/// Whether a record's GSR code is one DEV-1070 decodes differently: below the reference on a
/// range other than 3.
fn gsr_open_circuit(sd: &SdDataFile, sample: &[f64]) -> bool {
    let code = sd.model().channel_index("GSR_Skin_Resistance", Format::Raw);
    let range = sd.model().channel_index("GSR_Range", Format::Raw);
    match (code, range) {
        (Some(code), Some(range)) => sample[code] < 683.0 && sample[range] != 3.0,
        _ => false,
    }
}

#[test]
fn every_record_and_every_channel_is_consensys_to_the_bit() {
    for (name, summary, lead) in FILES {
        let (sd, events, samples) = read(&file(name), 1 << 16);
        let (columns, rows) = export(name);

        assert_eq!(events[0], Event::Initialised(summary.into()), "{}", name);
        assert_eq!(others(&events), Vec::<&Event>::new(), "{}", name);
        assert_eq!(
            samples.len(),
            rows.len(),
            "{}: one sample per exported row",
            name
        );

        // The same calibrated channels as the export, but for the device's own clocks.
        let mut ours: Vec<&str> = sd
            .channels()
            .iter()
            .filter(|c| c.format == Format::Calibrated)
            .map(|c| c.name)
            .filter(|n| *n != "Clock 3_LSB" && *n != "Timestamp")
            .collect();
        let mut theirs: Vec<&str> = columns.iter().map(|c| channel_of(c)).collect();
        ours.sort();
        theirs.sort();
        assert_eq!(ours, theirs, "{}: the exported channels", name);

        let gsr_columns = ["GSR_Skin_Resistance", "GSR_Skin_Conductance"];
        let real_time_ticks = sd.model().channel_index("RealTime", Format::Raw).unwrap();
        for (c, column) in columns.iter().enumerate() {
            let channel = channel_of(column);
            let at = sd
                .model()
                .channel_index(channel, Format::Calibrated)
                .unwrap();
            for (i, (sample, row)) in samples.iter().zip(&rows).enumerate() {
                if gsr_columns.contains(&channel) && gsr_open_circuit(&sd, sample) {
                    continue; // DEV-1070
                }
                let ours = if channel == "RealTime" {
                    // DEV-1095: the export's time is the lead earlier, computed as the Java did.
                    (sample[real_time_ticks] - lead as f64) / 32768.0 * 1000.0
                } else {
                    sample[at]
                };
                assert!(
                    same(ours, row[c]),
                    "{} row {}, {}: {} != {}",
                    name,
                    i,
                    channel,
                    ours,
                    row[c]
                );
            }
        }
    }
}

/// The rows the exports predate DEV-1070 for: a code below 683 on ranges 0-2 used to give a
/// negative resistance, floored to 8 kOhm (125 uS, the most the device can report). Now it is an
/// open circuit, decoded as range 3 at the limit, as range 3 itself always was. The range channel
/// still reports the range the sample was measured on.
#[test]
fn gsr_open_circuit_rows_follow_dev_1070() {
    let mut changed = 0;
    for name in ["shimmer3_gsr_ppg", "shimmer3r_bmp390_gsr"] {
        let (sd, _, samples) = read(&file(name), 1 << 16);
        let (columns, rows) = export(name);
        let column = |n: &str| columns.iter().position(|c| channel_of(c) == n).unwrap();
        let index = |n: &str| sd.model().channel_index(n, Format::Calibrated).unwrap();
        let open = gsr((3 << 14 | 682) as f64, GSR_AUTO_RANGE);
        for (sample, row) in samples.iter().zip(&rows) {
            if !gsr_open_circuit(&sd, sample) {
                continue;
            }
            changed += 1;
            assert_eq!(row[column("GSR_Skin_Resistance")], 8.0, "{}", name);
            assert_eq!(row[column("GSR_Skin_Conductance")], 125.0, "{}", name);
            assert_eq!(sample[index("GSR_Skin_Resistance")], open.kohms, "{}", name);
            assert_eq!(sample[index("GSR_Skin_Conductance")], open.microsiemens);
            assert_eq!(sample[index("GSR_Range")], row[column("GSR_Range")]);
        }
        assert_eq!(gsr(0.0, GSR_AUTO_RANGE).kohms, open.kohms);
    }
    assert!(changed > 0, "the recordings start with the electrodes off");
}

/// DEV-1095: the header's initial timestamp is when the file was created, not when its first
/// record was sampled, so the first record is placed on its own counter time: the header's high
/// bits with the record's own 24-bit timestamp, the signed distance between their low bits away.
/// The leads here are those of the recordings, worked out from their bytes.
#[test]
fn each_file_starts_at_its_first_records_own_time() {
    let recordings = RECORDINGS.iter().map(|r| (r.name, r.summary, r.lead));
    for (name, _, lead) in FILES.into_iter().chain(recordings) {
        let (sd, _, samples) = read(&file(name), 1 << 16);
        let ticks = sd.model().channel_index("Timestamp", Format::Raw).unwrap();
        let ms = sd
            .model()
            .channel_index("Timestamp", Format::Calibrated)
            .unwrap();
        let clock = sd
            .model()
            .channel_index("Clock 3_LSB", Format::Raw)
            .unwrap();
        let initial = initial_ticks(&file(name));
        let first = initial + lead as f64;
        assert_eq!(samples[0][ticks], first, "{}", name);
        assert_eq!(samples[0][ms], first / 32768.0 * 1000.0, "{}", name);
        assert_eq!(
            first % 16777216.0,
            samples[0][clock],
            "{}: its low bits are the record's own",
            name
        );
        let names: Vec<&str> = sd.channels().iter().map(|c| c.name).collect();
        let clock_set = sd.model().channel_index("RealTime", Format::Raw).is_some();
        let clocks = ["Clock 3_LSB", "Clock 3_LSB", "Timestamp", "Timestamp"];
        let real_time = ["RealTime", "RealTime"];
        let expected: Vec<&str> = if clock_set {
            clocks.iter().chain(&real_time).copied().collect()
        } else {
            clocks.to_vec()
        };
        assert_eq!(
            names[..expected.len()],
            expected[..],
            "{}: the clocks come first",
            name
        );
    }
}

/// A Shimmer3 whose clock was never set logs an RTC difference of 0, and its file has no
/// real-time channel, as in the Java (isRtcDifferenceSet); Consensys stores none either.
#[test]
fn a_file_from_a_device_whose_clock_was_never_set_has_no_real_time() {
    let name = "shimmer3_imu_gsr_bmp280_15min";
    assert_eq!(file(name)[44..52], [0; 8]);
    let (sd, _, _) = read(&file(name), 1 << 16);
    assert!(sd.model().channel_index("RealTime", Format::Raw).is_none());
    assert!(sd
        .model()
        .channel_index("RealTime", Format::Calibrated)
        .is_none());
    let reference = database_reference(name);
    assert!(!reference
        .columns
        .iter()
        .any(|(n, _)| n == "Real_Time_Clock"));
}

#[test]
fn how_the_file_is_split_makes_no_difference() {
    for (name, _, _) in FILES {
        let bytes = file(name);
        let (_, _, whole) = read(&bytes, bytes.len());
        let (_, _, byte_at_a_time) = read(&bytes, 1);
        assert_eq!(byte_at_a_time.len(), whole.len(), "{}", name);
        for (a, b) in byte_at_a_time.iter().zip(&whole) {
            assert!(a.iter().zip(b).all(|(x, y)| same(*x, *y)), "{}", name);
        }
    }
}

#[test]
fn a_record_the_firmware_never_stamped_is_dropped() {
    let mut bytes = file("shimmer3_gsr_ppg");
    let record = 256 + 1000 * 13;
    bytes[record..record + 3].fill(0);
    let (sd, events, samples) = read(&bytes, 1 << 16);

    assert_eq!(samples.len(), 4527 - 1);
    assert_eq!(sd.dropped_records(), 1);
    assert!(matches!(others(&events)[..], [Event::Discarded(m)] if m.contains("record 1001")));
    // The records after it keep their times.
    let (_, _, clean) = read(&file("shimmer3_gsr_ppg"), 1 << 16);
    assert_eq!(samples[1000], clean[1001]);
}

#[test]
fn bytes_left_over_at_the_end_are_reported() {
    let mut bytes = file("shimmer3r_exg_24bit");
    bytes.extend([0x12, 0x34, 0x56]);
    let (_, events, samples) = read(&bytes, 1 << 16);

    assert_eq!(samples.len(), 2533);
    assert!(matches!(others(&events)[..], [Event::Discarded(m)] if m.contains("3 byte(s)")));
}

#[test]
fn a_file_cut_inside_its_header_is_an_error() {
    let (_, events, samples) = read(&file("shimmer3r_exg_24bit")[..300], 64);
    assert!(samples.is_empty());
    assert!(matches!(&events[..], [Event::Error(m)] if m.contains("inside its header")));
}

/// Every LogAndStream release from v0.1.0, the first with a version code, is read; a file from one
/// before it is refused.
#[test]
fn shimmer3_firmware_older_than_v0_1_0_is_refused() {
    let mut bytes = file("shimmer3_gsr_ppg");
    bytes[37] = 0; // v0.00.009
    bytes[38] = 0;
    bytes[39] = 9;
    let (_, events, samples) = read(&bytes, 1 << 16);
    assert!(samples.is_empty());
    assert!(
        matches!(&events[..], [Event::Error(m)] if m.contains("older than LogAndStream v0.01.000"))
    );
}

#[test]
fn a_shimmer3r_header_listing_more_channels_than_it_holds_is_an_error() {
    // Byte 314 counts the channel IDs from byte 315 on. Past the header's end they were read out
    // of bounds: a panic, which the C ABI turns into a reader that refuses every later call.
    let mut bytes = file("shimmer3r_exg_24bit");
    bytes[314] = 0xFF;
    let (_, events, samples) = read(&bytes, 1 << 16);
    assert!(samples.is_empty());
    assert!(
        matches!(&events[..], [Event::Error(m)] if m.contains("more than it has room for")),
        "{:?}",
        events
    );
}

/// SD sync (nodes synchronised while logging) is not supported: a file logged with it is refused,
/// before any record is read, and pointed to Consensys PRO.
#[test]
fn a_file_logged_with_sd_sync_is_refused() {
    let mut bytes = file("shimmer3_gsr_ppg");
    bytes[16] |= 0x04; // SDH_TIME_SYNC
    let (_, events, samples) = read(&bytes, 100);

    assert!(samples.is_empty());
    assert!(matches!(&events[..], [Event::Error(m)] if m == SD_SYNC_NOT_SUPPORTED));
    assert!(SD_SYNC_NOT_SUPPORTED.contains("import it with Consensys PRO"));
}

/// The reference written by tools/consensys_db_reference.py from Consensys's database: the column
/// names, the sampled rows (by row number), and a hash of every block of rows.
struct DatabaseReference {
    columns: Vec<(String, Format)>,
    rows: Vec<(usize, Vec<f64>)>,
    block_rows: usize,
    block_hashes: Vec<(usize, u64)>,
    row_count: usize,
}

fn database_reference(name: &str) -> DatabaseReference {
    let text = repo_text(&format!("tests/data/sd/{}.consensys.csv", name));
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').skip(1).collect();
    let columns = header
        .iter()
        .map(|h| {
            let (name, format) = h.split_once('|').unwrap();
            let format = if format == "CAL" {
                Format::Calibrated
            } else {
                Format::Raw
            };
            (name.to_string(), format)
        })
        .collect();
    let rows = lines
        .map(|l| {
            let mut fields = l.split(',');
            let row = fields.next().unwrap().parse().unwrap();
            (row, fields.map(java_double).collect())
        })
        .collect();

    let text = repo_text(&format!("tests/data/sd/{}.consensys.fnv", name));
    let mut lines = text.lines();
    let first = lines.next().unwrap();
    // "rows 38954, blocks of 64, columns <the CSV's columns>"
    let (counts, hashed_columns) = first.split_once(", columns ").unwrap();
    assert_eq!(hashed_columns.split(',').collect::<Vec<_>>(), header);
    let numbers: Vec<usize> = counts
        .split(|c: char| !c.is_ascii_digit())
        .filter(|n| !n.is_empty())
        .map(|n| n.parse().unwrap())
        .collect();
    let block_hashes = lines
        .map(|l| {
            let (start, hash) = l.split_once(',').unwrap();
            (
                start.parse().unwrap(),
                u64::from_str_radix(hash, 16).unwrap(),
            )
        })
        .collect();
    DatabaseReference {
        columns,
        rows,
        block_rows: numbers[1],
        block_hashes,
        row_count: numbers[0],
    }
}

/// FNV-1a 64, as the reference's hashes are made.
fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash = (hash ^ b as u64).wrapping_mul(0x100000001B3);
    }
    hash
}

/// The long recordings, every value of every record, raw and calibrated, equal to what
/// ConsensysPRO v2.2.11 stored when it imported each file: the sampled rows value by value, and
/// every row through its block's hash. Read 509 bytes at a time, so that the chunks cut records
/// anywhere.
#[test]
fn long_recordings_are_consensys_to_the_bit_raw_and_calibrated() {
    for recording in &RECORDINGS {
        check_against_database(recording);
    }
}

fn check_against_database(recording: &Recording) {
    let (name, summary) = (recording.name, recording.summary);
    let reference = database_reference(name);
    let (sd, events, samples) = read(&file(name), 509);

    assert_eq!(events[0], Event::Initialised(summary.into()), "{}", name);
    assert_eq!(others(&events), Vec::<&Event>::new(), "{}", name);
    assert_eq!(samples.len(), reference.row_count, "{}", name);

    // Every channel, raw and calibrated, is in the database.
    let at: Vec<usize> = reference
        .columns
        .iter()
        .map(|(handle, format)| {
            sd.model()
                .channel_index(channel_of_handle(handle), *format)
                .unwrap_or_else(|| panic!("{} {:?}", handle, format))
        })
        .collect();
    let mut covered = at.clone();
    covered.sort();
    covered.dedup();
    assert_eq!(
        covered.len(),
        sd.channels().len(),
        "{}: every channel is compared",
        name
    );

    for (row, expected) in &reference.rows {
        for (c, (&i, &want)) in at.iter().zip(expected).enumerate() {
            let got = samples[*row][i];
            assert!(
                same(got, want),
                "{} row {}, {} {:?}: {} != {}",
                name,
                row,
                reference.columns[c].0,
                reference.columns[c].1,
                got,
                want
            );
        }
    }
    assert_eq!(
        reference.block_hashes.len(),
        samples.len().div_ceil(reference.block_rows)
    );
    for &(start, want) in &reference.block_hashes {
        let mut hash = 0xCBF29CE484222325;
        for sample in &samples[start..(start + reference.block_rows).min(samples.len())] {
            for &i in &at {
                hash = fnv1a(hash, &sample[i].to_bits().to_le_bytes());
            }
        }
        assert_eq!(
            hash,
            want,
            "{}: rows {}..{} differ from Consensys",
            name,
            start,
            start + reference.block_rows
        );
    }
}

/// Each recording crosses a wrap of the records' 24-bit timestamps, and the timeline runs on
/// through it a sample period at a time, but where the firmware dropped samples, which shows as
/// the missing periods.
#[test]
fn timestamp_wraps_are_unwrapped_and_gaps_kept() {
    for r in &RECORDINGS {
        let (sd, _, samples) = read(&file(r.name), 1 << 16);
        let clock = sd
            .model()
            .channel_index("Clock 3_LSB", Format::Raw)
            .unwrap();
        let ticks = sd.model().channel_index("Timestamp", Format::Raw).unwrap();
        let wraps: Vec<usize> = (1..samples.len())
            .filter(|&i| samples[i][clock] < samples[i - 1][clock])
            .collect();
        assert_eq!(wraps, r.wraps, "{}", r.name);
        for i in 1..samples.len() {
            let missing = r.gaps.iter().find(|g| g.0 == i).map_or(0, |g| g.1);
            assert_eq!(
                samples[i][ticks] - samples[i - 1][ticks],
                r.period * (1 + missing) as f64,
                "{} record {}",
                r.name,
                i
            );
        }
    }
}

// --- Conformance traces (conformance/README.md): what every binding must reproduce -------------

/// A recording's header and its first `records` records.
fn head(name: &str, records: usize) -> Vec<u8> {
    let bytes = file(name);
    let header = shimmer_host_core::logandstream::model::DeviceModel::sd_header_size(bytes[31]);
    let mut probe = SdDataFile::new();
    probe.receive(&bytes[..header]);
    bytes[..header + records * probe.model().packet_size].to_vec()
}

/// Feeds `bytes` to a traced reader in chunks of `chunk`, then finishes; the samples.
fn trace(name: &str, bytes: &[u8], chunk: usize) -> Vec<Event> {
    let mut f = TracedSdDataFile::new(name);
    let mut events = Vec::new();
    for part in bytes.chunks(chunk) {
        events.extend(f.receive(part));
    }
    events.extend(f.finish());
    events
}

#[test]
fn traces_of_three_recordings() {
    for (trace_name, name) in [
        ("sd_shimmer3r_imu_gsr_bmp390", RECORDINGS[0].name),
        ("sd_shimmer3_imu_gsr_bmp280", RECORDINGS[1].name),
        ("sd_shimmer3r_exg_24bit", "shimmer3r_exg_24bit"),
    ] {
        let events = trace(trace_name, &head(name, 200), 4096);
        let samples = events
            .iter()
            .filter(|e| matches!(e, Event::Sample(_)))
            .count();
        assert_eq!(samples, 200, "{}", trace_name);
    }
}

#[test]
fn trace_of_a_record_never_stamped_and_bytes_left_over() {
    let mut bytes = head("shimmer3_gsr_ppg", 40);
    bytes[256 + 10 * 13..256 + 10 * 13 + 3].fill(0);
    bytes.extend([1, 2, 3, 4, 5]);
    let events = trace("sd_a_record_never_stamped_and_bytes_left_over", &bytes, 333);
    let others: Vec<&Event> = others(&events);
    assert!(
        matches!(&others[..], [Event::Discarded(a), Event::Discarded(b)]
        if a.contains("record 11") && b.contains("5 byte(s)"))
    );
}

#[test]
fn traces_of_files_this_library_does_not_read() {
    let mut sync = head("shimmer3_gsr_ppg", 10);
    sync[16] |= 0x04; // SDH_TIME_SYNC
    let mut old_firmware = head("shimmer3_gsr_ppg", 10);
    old_firmware[37] = 0; // v0.00.009
    old_firmware[38] = 0;
    old_firmware[39] = 9;
    let cut = file("shimmer3r_exg_24bit")[..300].to_vec();
    for (trace_name, bytes) in [
        ("sd_a_file_logged_with_sd_sync_is_refused", sync),
        (
            "sd_shimmer3_firmware_older_than_v0_1_0_is_refused",
            old_firmware,
        ),
        ("sd_a_file_cut_inside_its_header", cut),
    ] {
        let events = trace(trace_name, &bytes, 1 << 16);
        assert!(
            matches!(&events[..], [Event::Error(_)]),
            "{}: {:?}",
            trace_name,
            events
        );
    }
}
