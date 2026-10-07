//! SD data files, read as Consensys imports them (the Java ShimmerSDLog): three files logged on
//! supported firmware, and their Consensys exports (see tests/data/README.md). The exports hold
//! the calibrated channels only, at full double precision, so the values are compared bit for
//! bit. So far the core decodes the clocks of these files; their sensors (wide-range accel, GSR,
//! PPG, pressure, ExG) are sized, so every record is framed right, but not yet decoded.

mod common;

use common::*;
use shimmer_logandstream::model::Format;
use shimmer_logandstream::protocol::Event;
use shimmer_logandstream::sd_data_file::SdDataFile;

const FILES: [(&str, &str); 3] = [
    (
        "shimmer3_gsr_ppg",
        "Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.004, 51.2 Hz, SD data file, records of 13 bytes",
    ),
    (
        "shimmer3r_bmp390_gsr",
        "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.014, 51.2 Hz, SD data file, records of 19 bytes",
    ),
    (
        "shimmer3r_exg_24bit",
        "Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.015, 51.2 Hz, SD data file, records of 23 bytes",
    ),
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

#[test]
fn every_record_is_read_and_its_real_time_is_consensys_to_the_bit() {
    for (name, summary) in FILES {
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
        assert_eq!(columns[0], "Timestamp_Unix_CAL");
        let real_time = sd
            .model()
            .channel_index("RealTime", Format::Calibrated)
            .unwrap();
        for (i, (sample, row)) in samples.iter().zip(&rows).enumerate() {
            assert!(
                same(sample[real_time], row[0]),
                "{} row {}: {} != {}",
                name,
                i,
                sample[real_time],
                row[0]
            );
        }
    }
}

#[test]
fn the_clocks_start_at_the_headers_initial_timestamp() {
    for (name, _) in FILES {
        let (sd, _, samples) = read(&file(name), 1 << 16);
        let ticks = sd.model().channel_index("Timestamp", Format::Raw).unwrap();
        let ms = sd
            .model()
            .channel_index("Timestamp", Format::Calibrated)
            .unwrap();
        let h = file(name);
        let initial = [h[251], h[255], h[254], h[253], h[252]]
            .iter()
            .fold(0u64, |v, &b| v << 8 | b as u64);
        assert_eq!(samples[0][ticks], initial as f64, "{}", name);
        assert_eq!(
            samples[0][ms],
            initial as f64 / 32768.0 * 1000.0,
            "{}",
            name
        );
        let names: Vec<&str> = sd.channels().iter().map(|c| c.name).collect();
        assert_eq!(
            names,
            [
                "Clock 3_LSB",
                "Clock 3_LSB",
                "Timestamp",
                "Timestamp",
                "RealTime",
                "RealTime"
            ],
            "{}: only the clocks are decoded so far",
            name
        );
    }
}

#[test]
fn how_the_file_is_split_makes_no_difference() {
    for (name, _) in FILES {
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

#[test]
fn shimmer3_firmware_older_than_v1_01_003_is_refused() {
    let mut bytes = file("shimmer3_gsr_ppg");
    bytes[38] = 1; // v1.01.002
    bytes[39] = 2;
    let (_, events, samples) = read(&bytes, 1 << 16);
    assert!(samples.is_empty());
    assert!(
        matches!(&events[..], [Event::Error(m)] if m.contains("older than LogAndStream v1.01.003"))
    );
}

/// SD sync, which none of the recordings uses: the documented framing, on a file made from a real
/// header. Every block of up to 512 bytes starts with a 9-byte offset; records never straddle.
#[test]
fn with_sd_sync_every_block_starts_with_its_offset() {
    let real = file("shimmer3_gsr_ppg");
    let record = 13;
    let mut bytes = real[..256].to_vec();
    bytes[16] |= 0x04; // SDH_TIME_SYNC
    let per_block = (512 - 9) / record; // 38
    let records: Vec<&[u8]> = real[256..].chunks(record).take(per_block * 2 + 5).collect();
    for (i, r) in records.iter().enumerate() {
        if i % per_block == 0 {
            // Block 0: +1234 ticks; block 1: -56; block 2: none recorded.
            bytes.extend(match i / per_block {
                0 => [0, 0xD2, 0x04, 0, 0, 0, 0, 0, 0],
                1 => [1, 56, 0, 0, 0, 0, 0, 0, 0],
                _ => [0xFF; 9],
            });
        }
        bytes.extend_from_slice(r);
    }
    let (sd, events, samples) = read(&bytes, 100);

    assert!(matches!(&events[0], Event::Initialised(m) if m.ends_with(", SD sync")));
    assert_eq!(others(&events), Vec::<&Event>::new());
    assert_eq!(samples.len(), records.len());
    let offset = sd.model().channel_index("Offset", Format::Raw).unwrap();
    let offsets: Vec<f64> = samples.iter().map(|s| s[offset]).collect();
    assert_eq!(offsets[0], 1234.0);
    assert_eq!(offsets[per_block], -56.0);
    assert!(offsets[2 * per_block].is_nan());
    assert!(
        offsets[1].is_nan(),
        "only a block's first record carries one"
    );
    // The records themselves are those of the file without sync.
    let (_, _, plain) = read(&real, 1 << 16);
    let ticks = sd.model().channel_index("Timestamp", Format::Raw).unwrap();
    for (i, s) in samples.iter().enumerate() {
        assert_eq!(s[ticks], plain[i][ticks], "record {}", i);
    }
}
