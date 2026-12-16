//! SD sessions: a logging session's files (`000`, `001`, ...) read as one recording, on files
//! built here byte by byte from the header layout (log-and-stream-common
//! docs/SHIMMER3_SD_CARD_FORMAT.md) as the firmware writes a session: the header built once when
//! logging starts, at the head of every file with that file's own initial timestamp, and a new
//! file every hour of sampling (`SDCard/shimmer_sd_data_file.c`, ShimSdDataFile_writeToCard). The
//! files here hold a few records each.
//!
//! The reference is the Java driver, as Consensys imports a session: UtilDock lists its files (no
//! dot in a name, and a file holding only its header left out), ImportManager and
//! ParserLoggedDataToDatabase put them in the order of their numbers and refuse a number given
//! twice or a header unlike the first's, and each file is read by a ShimmerSDLog of its own. Where
//! the Java's two ways of reading a session part, over the gyro's on-the-fly calibration, its CSV
//! export is followed (`the_gyros_on_the_fly_calibration_starts_afresh_in_each_file`).
//!
//! Three sessions are kept as conformance traces (`sd_session_*`, the last tests here): a good one
//! with its files chosen, a file refused, and every file holding only its header.

use crate::common;

use common::trace::TracedSdSession;
use shimmer_host_core::logandstream::model::{Format, SD_SYNC_NOT_SUPPORTED, SENSOR_MPU9X50_GYRO};
use shimmer_host_core::logandstream::protocol::Event;
use shimmer_host_core::logandstream::sd_session::{session_files, SdSession};

// The header's sensor bits, bytes 3-7 (ShimmerObject.SDLogHeader).
const ACCEL_LN: u64 = 1 << 7;
const GYRO: u64 = 1 << 6;
const GSR: u64 = 1 << 2;

const SHIMMER_3: u8 = 3;
const SHIMMER_3R: u8 = 10;
/// A Shimmer3R's channel IDs, as its header lists them from byte 314.
const SHIMMER_3R_BATTERY: u8 = 0x03;
const SHIMMER_3R_GSR: u8 = 0x1C;

/// The device's clock, in 32768 Hz ticks, at the start of most sessions here.
const START: u64 = 0x12_3456_7000;
/// 51.2 Hz: the ticks from one sample to the next.
const PERIOD: u64 = 640;
const MAC: [u8; 6] = [0x00, 0x06, 0x66, 0x46, 0xB6, 0x77];

const GYRO_XYZ: [&str; 3] = ["Gyro_X", "Gyro_Y", "Gyro_Z"];

/// The header LogAndStream writes at the head of every file of a session: 51.2 Hz (divider 640),
/// the hardware, firmware and expansion board (a Shimmer3 GSR+ on v1.01.005, a Shimmer3R GSR+ on
/// v1.01.016), the enabled sensors (bytes 3-7), the MAC address (24-29) and trial ID 1 (32); a
/// Shimmer3R's lists its records' channels from byte 314, here GSR alone. The calibration blocks
/// (76-181), the BMP280's last two coefficient bytes and the pressure sensor ID (222-224) are
/// 0xFF, never written. Everything else is 0: no SD sync, no RTC difference, an initial
/// timestamp of 0.
fn header(hardware: u8, sensors: u64) -> Vec<u8> {
    let shimmer3r = hardware == SHIMMER_3R;
    let mut h = vec![0u8; if shimmer3r { 384 } else { 256 }];
    h[0..2].copy_from_slice(&(PERIOD as u16).to_le_bytes());
    h[3..8].copy_from_slice(&sensors.to_le_bytes()[..5]);
    h[24..30].copy_from_slice(&MAC);
    h[31] = hardware; // 30-31, big-endian
    h[32] = 1; // SDH_MYTRIAL_ID
    h[35] = 3; // LogAndStream; 34-35, big-endian
    h[37] = 1; // v1, 36-37, big-endian
    h[38] = 1;
    h[39] = if shimmer3r { 16 } else { 5 };
    h[76..182].fill(0xFF);
    h[214..217].copy_from_slice(if shimmer3r { &[48, 8, 1] } else { &[48, 3, 0] });
    h[222..225].fill(0xFF);
    if shimmer3r {
        set_channels(&mut h, &[SHIMMER_3R_GSR]);
    }
    h
}

/// A Shimmer3R's channel table: how many, at 314, then their IDs from 315.
fn set_channels(h: &mut [u8], ids: &[u8]) {
    h[314] = ids.len() as u8;
    h[315..315 + ids.len()].copy_from_slice(ids);
}

/// SDH_INITIAL_TIMESTAMP, the clock when the file was created: byte 251 the most significant of
/// five, then 255 down to 252. A Shimmer3R's clock has 64 bits, and the top three bytes go in
/// SDH_RTC_DIFF_0..2 (44-46), most significant first (docs/SHIMMER3_SD_CARD_FORMAT.md §3.3).
fn set_initial_timestamp(h: &mut [u8], ticks: u64) {
    let b = ticks.to_le_bytes();
    h[252..256].copy_from_slice(&b[..4]);
    h[251] = b[4];
    if h.len() == 384 {
        h[44..47].copy_from_slice(&[b[7], b[6], b[5]]);
    }
}

/// SDH_RTC_DIFF on a Shimmer3: eight bytes, big-endian.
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

/// A header created at `created`, then a GSR record sampled at each of `counters`: the clock when
/// it was sampled, of which the record keeps the low 24 bits.
fn gsr_file(mut h: Vec<u8>, created: u64, counters: &[u64]) -> Vec<u8> {
    set_initial_timestamp(&mut h, created);
    let records: Vec<Vec<u8>> = counters
        .iter()
        .map(|&c| record(c, &2000u16.to_le_bytes()))
        .collect();
    file(&h, &records)
}

/// `count` samples one period apart from the `first`th of the session, which starts at START.
fn counters(first: u64, count: u64) -> Vec<u64> {
    (first..first + count).map(|i| START + i * PERIOD).collect()
}

/// A Shimmer3 GSR+ session as the firmware writes it, each file created as its first record was
/// sampled: `files` files of `each` records.
fn session(files: u64, each: u64) -> Vec<(String, Vec<u8>)> {
    (0..files)
        .map(|n| {
            let c = counters(n * each, each);
            (
                format!("{:03}", n),
                gsr_file(header(SHIMMER_3, GSR), c[0], &c),
            )
        })
        .collect()
}

/// Reads the files as one session, in the order given, each `chunk` bytes at a time: the
/// session, every event, and the samples' values.
fn read<N: AsRef<str>>(
    files: &[(N, Vec<u8>)],
    chunk: usize,
) -> (SdSession, Vec<Event>, Vec<Vec<f64>>) {
    let mut s = SdSession::new();
    let mut events = Vec::new();
    for (name, bytes) in files {
        events.extend(s.start_file(name.as_ref()));
        for part in bytes.chunks(chunk) {
            events.extend(s.receive(part));
        }
    }
    events.extend(s.finish());
    let samples = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.values.clone()),
            _ => None,
        })
        .collect();
    (s, events, samples)
}

/// The events that are not a SAMPLE.
fn others(events: &[Event]) -> Vec<&Event> {
    events
        .iter()
        .filter(|e| !matches!(e, Event::Sample(_)))
        .collect()
}

fn initialised(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Initialised(_)))
        .count()
}

fn value(s: &SdSession, sample: &[f64], name: &str, format: Format) -> f64 {
    sample[s.model().channel_index(name, format).unwrap()]
}

/// A channel's raw value in every sample.
fn raw(s: &SdSession, samples: &[Vec<f64>], name: &str) -> Vec<f64> {
    samples
        .iter()
        .map(|v| value(s, v, name, Format::Raw))
        .collect()
}

fn as_f64(ticks: &[u64]) -> Vec<f64> {
    ticks.iter().map(|&t| t as f64).collect()
}

// --- Choosing the files -------------------------------------------------------------------------

/// The files are read in the order of their numbers, whatever order the directory lists them in,
/// as one recording: one INITIALISED, then every record of each file in turn, the time running on
/// across them a sample period at a time. Numbers, not names, give the order: the firmware names
/// file 1000 after 999, and a name may carry more zeros than the firmware's three digits.
#[test]
fn a_sessions_files_are_read_in_the_order_of_their_numbers_as_one_recording() {
    let written = session(3, 4);
    let listed = [&written[2], &written[0], &written[1]];
    let names: Vec<&str> = listed.iter().map(|(n, _)| n.as_str()).collect();
    let order = session_files(&names).unwrap();
    assert_eq!(order, ["000", "001", "002"]);

    let files: Vec<&(String, Vec<u8>)> = order
        .iter()
        .map(|n| *listed.iter().find(|(m, _)| m == n).unwrap())
        .collect();
    let files: Vec<(String, Vec<u8>)> = files.into_iter().cloned().collect();
    let (s, events, samples) = read(&files, 1 << 16);

    assert_eq!(initialised(&events), 1);
    assert_eq!(others(&events).len(), 1, "{:?}", others(&events));
    assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&counters(0, 12)));
    assert_eq!(s.records(), 12);

    assert_eq!(
        session_files(&["1000", "999", "0998", "001"]).unwrap(),
        ["001", "0998", "999", "1000"]
    );
}

/// A name with a dot is not a data file (sdlog.cfg, a host's notes, a copy) and is left out, so
/// its bytes are never read, as UtilDock lists a session's files.
#[test]
fn a_name_with_a_dot_is_not_a_data_file_and_is_left_out() {
    let mut folder = session(2, 2);
    folder.push(("header.txt".into(), vec![1, 2, 3]));
    let names = [
        "000",
        "header.txt",
        "001",
        "sdlog.cfg",
        ".Trashes",
        "000.bak",
    ];
    let order = session_files(&names).unwrap();
    assert_eq!(order, ["000", "001"]);

    let files: Vec<(String, Vec<u8>)> = order
        .iter()
        .map(|n| folder.iter().find(|(m, _)| m == n).unwrap().clone())
        .collect();
    let (_, events, samples) = read(&files, 1 << 16);
    assert_eq!(samples.len(), 4);
    assert_eq!(others(&events).len(), 1, "{:?}", others(&events));
}

/// Every name without a dot must be a file's number, in decimal digits alone, which the Java takes
/// it for (Integer.valueOf); and there must be at least one.
#[test]
fn a_name_that_is_not_a_number_or_no_data_file_at_all_is_refused() {
    for name in [
        "notes",
        "",
        "1a",
        "+1",
        "-1",
        " 1",
        "99999999999999999999999",
    ] {
        assert_eq!(
            session_files(&["000", name]).unwrap_err(),
            format!(
                "\"{}\" is not a data file's name: a session's files are named by their numbers, 000, 001, ...",
                name
            )
        );
    }
    for names in [&[][..], &["sdlog.cfg", "header.txt"][..]] {
        assert_eq!(
            session_files(names).unwrap_err(),
            "no data file: a session's files are named by their numbers, 000, 001, ..."
        );
    }
}

/// Two files with the same number cannot both be the session's, so neither is chosen: the Java
/// refuses the second ("Duplicate log file").
#[test]
fn a_file_number_given_twice_is_refused() {
    assert_eq!(
        session_files(&["000", "001", "000"]).unwrap_err(),
        "file 0 is given twice, as \"000\" and \"000\""
    );
    assert_eq!(
        session_files(&["1", "000", "001"]).unwrap_err(),
        "file 1 is given twice, as \"001\" and \"1\""
    );
}

// --- Reading them ------------------------------------------------------------------------------

/// A header change and the ERROR it gives the file it is in.
type Unlike = (fn(&mut Vec<u8>), &'static str);

/// Every file's header must say what the first's says, else the file is refused, with an ERROR
/// that names it and says what differs, and none of its records is read; the session goes on
/// with the next file. What is compared is what Consensys compares
/// (ParserLoggedDataToDatabase.compareSDHeader): the MAC address, the sampling rate, the enabled
/// sensors and the trial ID; and the channels, so that every sample has the same columns (a
/// Shimmer3 whose RTC difference is set has a real-time channel more). The firmware writes the
/// same header in every file of a session, so none of these differ but in a file from elsewhere.
#[test]
fn a_file_whose_header_is_not_the_firsts_is_refused_saying_which_and_why() {
    let shimmer3: [Unlike; 5] = [
        (
            |h| h[28..30].copy_from_slice(&[0x12, 0x34]),
            "its MAC address (000666461234) is not the first file's (00066646B677)",
        ),
        (
            |h| h[0..2].copy_from_slice(&320u16.to_le_bytes()),
            "its sampling rate (102.4 Hz) is not the first file's (51.2 Hz)",
        ),
        (
            |h| h[3] |= ACCEL_LN as u8,
            "its enabled sensors (header bytes 3-7) are not the first file's",
        ),
        (
            |h| h[32] = 2,
            "its trial ID (2) is not the first file's (1)",
        ),
        (
            |h| set_rtc_difference(h, 55605813443136),
            "its channels are not the first file's",
        ),
    ];
    let shimmer3r: [Unlike; 5] = [
        (
            |h| h[24] = 0xE8,
            "its MAC address (E8066646B677) is not the first file's (00066646B677)",
        ),
        (
            |h| h[0..2].copy_from_slice(&1280u16.to_le_bytes()),
            "its sampling rate (25.6 Hz) is not the first file's (51.2 Hz)",
        ),
        (
            |h| h[4] |= 0x20, // battery
            "its enabled sensors (header bytes 3-7) are not the first file's",
        ),
        (
            |h| h[32] = 0,
            "its trial ID (0) is not the first file's (1)",
        ),
        (
            |h| set_channels(h, &[SHIMMER_3R_BATTERY, SHIMMER_3R_GSR]),
            "its channels are not the first file's",
        ),
    ];
    for (hardware, cases) in [(SHIMMER_3, shimmer3), (SHIMMER_3R, shimmer3r)] {
        for (change, why) in cases {
            let files: Vec<(String, Vec<u8>)> = (0..3)
                .map(|n| {
                    let c = counters(n * 4, 4);
                    let mut h = header(hardware, GSR);
                    if n == 1 {
                        change(&mut h);
                    }
                    (format!("{:03}", n), gsr_file(h, c[0], &c))
                })
                .collect();
            let (s, events, samples) = read(&files, 100);

            let expected = Event::Error(format!("file 001 refused: {}", why));
            assert_eq!(others(&events)[1..], [&expected], "{}", why);
            let kept = [counters(0, 4), counters(8, 4)].concat();
            assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&kept), "{}", why);
            assert_eq!(s.records(), 8);
        }
    }
}

/// What a header holds that is not compared: the MPL channels' sensor bits, which ShimmerSDLog
/// clears for LogAndStream (bit 1 of byte 5, bytes 6 and 7), and the fields that are each file's
/// own or say nothing of the records, such as the configuration time (52-55). A file differing
/// only there is read.
#[test]
fn what_the_header_holds_besides_is_not_compared() {
    let files: Vec<(String, Vec<u8>)> = (0..2)
        .map(|n| {
            let c = counters(n * 4, 4);
            let mut h = header(SHIMMER_3, GSR);
            if n == 1 {
                h[5] |= 0x02;
                h[6..8].fill(0xFF);
                h[52..56].copy_from_slice(&[0x69, 0x0A, 0x1B, 0x2C]);
            }
            (format!("{:03}", n), gsr_file(h, c[0], &c))
        })
        .collect();
    let (s, events, samples) = read(&files, 1 << 16);
    assert_eq!(others(&events).len(), 1, "{:?}", others(&events));
    assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&counters(0, 8)));
}

/// A file holding only its header, as one does when logging stops just after the firmware opens
/// a new file, holds no record and adds none, wherever it is in the session; nor does an empty
/// file, which one the firmware opened as the power failed may be. Both are left out, as
/// UtilDock leaves out a file of no more than a header, and the rest of the session is kept. On a
/// Shimmer3R the header is 384 bytes, not the 256 UtilDock tests for.
#[test]
fn a_file_holding_only_its_header_is_left_out_and_the_rest_of_the_session_kept() {
    for hardware in [SHIMMER_3, SHIMMER_3R] {
        let header_only = |created: u64| gsr_file(header(hardware, GSR), created, &[]);
        let records = |first: u64| {
            let c = counters(first, 3);
            gsr_file(header(hardware, GSR), c[0], &c)
        };
        let files = [
            ("000", header_only(START)),
            ("001", records(0)),
            ("002", header_only(START + 3 * PERIOD)),
            ("003", records(3)),
            ("004", Vec::new()),
        ];
        let (s, events, samples) = read(&files, 100);

        assert_eq!(others(&events).len(), 1, "{:?}", others(&events));
        assert!(matches!(events[0], Event::Initialised(_)));
        assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&counters(0, 6)));
        assert_eq!(s.records(), 6);
    }
}

/// A session none of whose files holds a sample has no data: an ERROR at its end, after the
/// INITIALISED of its first header, if any file had one.
#[test]
fn a_session_whose_every_file_holds_only_its_header_has_no_data() {
    let no_data = Event::Error("no data: none of the session's files holds a sample".into());
    let header_only = |created: u64| gsr_file(header(SHIMMER_3, GSR), created, &[]);
    let one = [("000", header_only(START))];
    let several = [
        ("000", header_only(START)),
        ("001", header_only(START + PERIOD)),
        ("002", Vec::new()),
    ];
    for files in [&one[..], &several[..]] {
        let (s, events, samples) = read(files, 1 << 16);
        assert!(samples.is_empty());
        assert!(matches!(&events[..], [Event::Initialised(_), e] if *e == no_data));
        assert_eq!(s.records(), 0);
    }
    let (_, events, _) = read(&[("000", Vec::new())], 1);
    assert_eq!(events, [no_data]);
}

/// The gyro's on-the-fly offset calibration (derived sensor bit 29) starts afresh in each file,
/// from the offset its header carries: a still gyro (257 on every axis, its calibration blank) at
/// 51.2 Hz reads the stored offset for the first 51 records of each file, until a window of a
/// second's samples has filled, and exactly 0 after. Each file's estimates are its own, the
/// second file's as many as its records allow.
///
/// That is how the Java's CSV export reads a session (ParserLoggedDataToCSV): each file's
/// ShimmerSDLog with its own algorithm modules, loadAlgorithmVariablesFromAnotherDevice carrying
/// nothing for this one. Consensys's database import (ParserLoggedDataToDatabase.parseDataToDB)
/// hands every later file the first file's modules instead, whose estimates update the first
/// file's calibration (GyroOnTheFlyCalModule.processDataRealTime calibrates its own
/// mShimmerDevice), so no later file is re-estimated at all: not followed. The firmware leaves it
/// to the host, and every header of a session carries the same stored calibration.
#[test]
fn the_gyros_on_the_fly_calibration_starts_afresh_in_each_file() {
    let still = |first: u64, count: u64| {
        let mut h = header(SHIMMER_3, GYRO);
        h[217] = 1 << 5; // derived sensor bit 29: byte 217 holds bits 24-31
        set_initial_timestamp(&mut h, START + first * PERIOD);
        let records: Vec<Vec<u8>> = (first..first + count)
            .map(|i| record(START + i * PERIOD, &[0x01; 6]))
            .collect();
        file(&h, &records)
    };
    let files = [("000", still(0, 60)), ("001", still(60, 55))];
    let (s, _, samples) = read(&files, 100);
    assert_eq!(samples.len(), 115);

    let gyro = |i: usize| GYRO_XYZ.map(|c| value(&s, &samples[i], c, Format::Calibrated));
    let stored = gyro(0);
    assert!(stored.iter().all(|&v| v != 0.0), "{:?}", stored);
    for (start, count) in [(0, 60), (60, 55)] {
        for i in start..start + count {
            if i - start <= 50 {
                assert_eq!(
                    gyro(i),
                    stored,
                    "record {} of the file from {}",
                    i - start,
                    start
                );
            } else {
                assert!(
                    gyro(i).iter().all(|v| v.to_bits() == 0),
                    "{}: {:?}",
                    i,
                    gyro(i)
                );
            }
        }
    }
    let calibration = s.model().calibration(SENSOR_MPU9X50_GYRO, 0).unwrap();
    assert_eq!(calibration.current_offset, Some([257.0; 3]));
}

/// Each file is placed by its own header, as the Java reads each with its own ShimmerSDLog, and
/// since every header holds the device's clock in full, the time runs on across the files:
///
/// - a Shimmer3: each file's records on their own counter time (DEV-1095), headers written 5800,
///   577 and 129 ticks after their files' first records; three samples the firmware dropped at
///   the second split stay a gap; and the real time is the RTC difference on, the same in every
///   file, since the firmware builds the header once;
/// - a Shimmer3R whose clock passes 2^40 ticks (every 388 days) between its files: the header
///   holds the clock's top three bytes in SDH_RTC_DIFF, so each file's real time is its own, and
///   runs on across the split, while the Timestamp channel is each header's 40-bit clock, as the
///   Java's is.
#[test]
fn each_file_is_placed_by_its_own_header_and_the_time_runs_on_across_files() {
    let rtc = 55605813443136; // 2023, in ticks
    let shimmer3 = |created: u64, first: u64, count: u64| {
        let mut h = header(SHIMMER_3, GSR);
        set_rtc_difference(&mut h, rtc);
        let c = counters(first, count);
        gsr_file(h, c[0] + created, &c)
    };
    let files = [
        ("000", shimmer3(5800, 0, 4)),
        ("001", shimmer3(577, 4, 4)),
        ("002", shimmer3(129, 11, 4)),
    ];
    let (s, events, samples) = read(&files, 100);
    assert_eq!(others(&events).len(), 1, "{:?}", others(&events));
    let counted = [counters(0, 8), counters(11, 4)].concat();
    assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&counted));
    let real: Vec<u64> = counted.iter().map(|c| c + rtc).collect();
    assert_eq!(raw(&s, &samples, "RealTime"), as_f64(&real));

    let wrap = 51 << 40; // 51 * 2^40 ticks: 2024
    let first = wrap - 3100;
    let clock: Vec<u64> = (0..15).map(|i| first + i * PERIOD).collect();
    let shimmer3r =
        |created: u64, counters: &[u64]| gsr_file(header(SHIMMER_3R, GSR), created, counters);
    let files = [
        ("000", shimmer3r(first + 100, &clock[..10])),
        ("001", shimmer3r(clock[10] + 200, &clock[10..])),
    ];
    assert!(clock[0] < wrap && clock[10] > wrap);
    let (s, events, samples) = read(&files, 100);
    assert_eq!(others(&events).len(), 1, "{:?}", others(&events));
    assert_eq!(raw(&s, &samples, "RealTime"), as_f64(&clock));
    let header_clocks: Vec<u64> = clock
        .iter()
        .enumerate()
        .map(|(i, c)| c - if i < 10 { 50 << 40 } else { 51 << 40 })
        .collect();
    assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&header_clocks));
}

/// The records counted and dropped are the session's: the sum over its files, so far. What is
/// dropped is reported as SdDataFile reports it, with the file named, and a record's number its
/// place in its own file; the records after it keep their times.
#[test]
fn the_records_counted_and_dropped_are_the_sessions() {
    let gsr = 2000u16.to_le_bytes();
    let c = counters(0, 8);
    let mut first = header(SHIMMER_3, GSR);
    set_initial_timestamp(&mut first, c[0]);
    let records = [c[0], c[1], 0, c[3]].map(|t| record(t, &gsr));
    let first = [file(&first, &records), vec![1, 2, 3]].concat();
    let mut second = header(SHIMMER_3, GSR);
    set_initial_timestamp(&mut second, c[4]);
    let records = [c[4], 0, c[6], c[7]].map(|t| record(t, &gsr));
    let second = file(&second, &records);

    let mut s = SdSession::new();
    let mut events = s.start_file("000");
    events.extend(s.receive(&first));
    events.extend(s.finish_file());
    assert_eq!((s.records(), s.dropped_records()), (4, 1));
    events.extend(s.start_file("001"));
    events.extend(s.receive(&second));
    assert_eq!((s.records(), s.dropped_records()), (8, 2));
    events.extend(s.finish());
    assert_eq!((s.records(), s.dropped_records()), (8, 2));

    let never = "dropped: the firmware never stamped it (timestamp 0)";
    assert_eq!(
        others(&events)[1..],
        [
            &Event::Discarded(format!("file 000: record 3 {}", never)),
            &Event::Discarded(
                "file 000: 3 byte(s) at the end of the file are not a whole record".into()
            ),
            &Event::Discarded(format!("file 001: record 2 {}", never)),
        ]
    );
    let samples: Vec<Vec<f64>> = events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.values.clone()),
            _ => None,
        })
        .collect();
    let kept = [c[0], c[1], c[3], c[4], c[6], c[7]];
    assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&kept));
}

/// A file this library does not read is refused, as SdDataFile refuses it, with the file named,
/// and the session goes on with the next: one logged with SD sync, which is not supported, and
/// one that ends inside its header. If the first file is refused, the next one read is the
/// session's first, which initialises it and which every later header is compared with.
#[test]
fn a_file_this_library_does_not_read_is_refused_and_the_session_goes_on() {
    let mut sync = session(3, 4);
    sync[1].1[16] |= 0x04; // SDH_TIME_SYNC
    let mut cut = session(3, 4);
    cut[1].1.truncate(100);
    for (files, why) in [
        (sync, SD_SYNC_NOT_SUPPORTED.to_string()),
        (
            cut,
            "the file ends inside its header, after 100 byte(s)".into(),
        ),
    ] {
        let (s, events, samples) = read(&files, 100);
        let error = Event::Error(format!("file 001: {}", why));
        assert_eq!(others(&events)[1..], [&error]);
        let kept = [counters(0, 4), counters(8, 4)].concat();
        assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&kept));
    }

    let mut files = session(3, 4);
    files[0].1[16] |= 0x04;
    files[2].1[32] = 2; // a trial ID unlike file 001's
    let (s, events, samples) = read(&files, 100);
    assert!(
        matches!(
            &others(&events)[..],
            [Event::Error(a), Event::Initialised(_), Event::Error(b)]
            if a.starts_with("file 000: ") && b.starts_with("file 002 refused: its trial ID")
        ),
        "{:?}",
        others(&events)
    );
    assert_eq!(raw(&s, &samples, "Timestamp"), as_f64(&counters(4, 4)));
}

/// How the files are cut into chunks makes no difference to anything the session reports.
#[test]
fn how_the_files_are_split_into_chunks_makes_no_difference() {
    let mut files = session(3, 5);
    files[1].1.extend([1, 2]);
    let at = 256 + 2 * 5; // file 002's third record
    files[2].1[at..at + 3].fill(0);
    let (_, whole, _) = read(&files, 1 << 16);
    assert_eq!(others(&whole).len(), 3, "{:?}", others(&whole));
    for chunk in [1, 7, 256, 300] {
        let (_, events, _) = read(&files, chunk);
        assert_eq!(events, whole, "chunks of {}", chunk);
    }
}

// --- The conformance traces ---------------------------------------------------------------------

/// Reads `files` in a traced session, each `chunk` bytes at a time, then finishes it.
fn traced(name: &str, files: &[(String, Vec<u8>)], chunk: usize) -> Vec<Event> {
    let mut s = TracedSdSession::new(name);
    let mut events = Vec::new();
    for (name, bytes) in files {
        events.extend(s.start_file(name));
        for part in bytes.chunks(chunk) {
            events.extend(s.receive(part));
        }
        events.extend(s.finish_file());
    }
    events.extend(s.finish());
    events
}

/// A Shimmer3 GSR+ session of three files, listed out of order beside a name with a dot, chosen
/// and read 100 bytes at a time; and the lists refused: a name that is not a number, a number given
/// twice, none.
#[test]
fn a_session_chosen_and_read_is_kept_as_a_trace() {
    let written = session(3, 3);
    let mut s = TracedSdSession::new("sd_session_read_in_order");
    assert_eq!(
        s.choose_files(&["002", "000", "Calib.ini", "001"]),
        Ok(vec!["000".to_string(), "001".into(), "002".into()])
    );
    assert!(s.choose_files(&["000", "notes"]).is_err());
    assert!(s.choose_files(&["1", "001"]).is_err());
    assert!(s.choose_files(&[]).is_err());
    let mut samples = 0;
    for (name, bytes) in &written {
        s.start_file(name);
        for part in bytes.chunks(100) {
            samples += s
                .receive(part)
                .iter()
                .filter(|e| matches!(e, Event::Sample(_)))
                .count();
        }
    }
    assert_eq!(s.finish(), []);
    assert_eq!(samples, 9);
    assert_eq!(s.records(), 9);
}

/// The second of three files has another trial ID: it is refused saying which and why, and the
/// session goes on with the third.
#[test]
fn a_session_with_a_file_refused_is_kept_as_a_trace() {
    let mut written = session(3, 2);
    written[1].1[32] = 2;
    let events = traced("sd_session_a_file_refused", &written, 1 << 16);
    assert!(events.contains(&Event::Error(
        "file 001 refused: its trial ID (2) is not the first file's (1)".into()
    )));
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Sample(_)))
            .count(),
        4
    );
}

/// Every file holds only its header, the last nothing at all: INITIALISED, then no data.
#[test]
fn a_session_of_headers_alone_is_kept_as_a_trace() {
    let files = vec![
        (
            "000".to_string(),
            gsr_file(header(SHIMMER_3, GSR), START, &[]),
        ),
        (
            "001".to_string(),
            gsr_file(header(SHIMMER_3, GSR), START + PERIOD, &[]),
        ),
        ("002".to_string(), Vec::new()),
    ];
    let events = traced("sd_session_header_only", &files, 1 << 16);
    assert_eq!(
        events.last(),
        Some(&Event::Error(
            "no data: none of the session's files holds a sample".into()
        ))
    );
}
