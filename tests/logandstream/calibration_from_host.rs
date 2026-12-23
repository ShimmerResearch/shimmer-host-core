//! The unit's calibrations given to a configuration by the host (DEV-1801).
//!
//! A unit read through a dock or its USB port gives its configuration bytes and no calibration
//! dump: the dock protocol has no calibration read. Its calibrations are in the file it keeps on
//! its SD card, /Calibration/calib_<MAC>, which is a calibration dump byte for byte. The host
//! reads that file and gives it to the configuration; a range change then writes the unit's own
//! calibration for the new range, and the configuration gives back the dump to write to the card
//! after the configuration, as Consensys does (AbstractDock.parseCalibDumpFile, writeCalibFile).
//!
//! Each case reads a recorded unit over Bluetooth for the truth (its model, with the dump the
//! handshake read), then reads the same bytes as a dock gives them, with the dump the unit sent
//! standing in for the card's file.

use crate::common;

use common::*;
use shimmer_host_core::common::time::{rtc_ms_from_ticks, rtc_ticks_from_ms};
use shimmer_host_core::logandstream::calibration::{
    CalibrationDump, CalibrationFile, CalibrationFileRecord,
};
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::model::{
    DeviceModel, Imu, SENSOR_ADXL371_ACCEL_HIGHG, SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LIS3MDL_MAG_ALT,
    SENSOR_LSM303_ACCEL, SENSOR_LSM303_MAG, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO,
    SENSOR_MPU9X50_GYRO,
};

const START_MS: u64 = 1790960000000;
const IDENTITY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// When a person typed a calibration, by the host's clock.
const TYPED_MS: i64 = 1797000000000;

/// A recorded unit as its handshake read it, and the calibration dump it sent.
fn unit(session: &str) -> (Traced, Vec<u8>) {
    let mut p = Traced::untraced();
    handshake(&mut p, session, START_MS);
    let dump = p.calibration_dump().expect("the unit's dump").to_vec();
    (p, dump)
}

/// The unit's configuration as a dock gives it: the bytes alone.
fn docked(model: &DeviceModel) -> Configuration {
    Configuration::for_device(
        model.hardware_version,
        model.firmware_version,
        model.expansion_board,
        &model.config,
    )
    .unwrap()
}

/// Each range setting with a calibration block: its key, its sensor and the block's first byte.
fn ranges(model: &DeviceModel) -> &'static [(&'static str, u16, usize)] {
    if model.hardware_version == 10 {
        &[
            ("accel_ln_range", SENSOR_LSM6DSV_ACCEL_LN, 34),
            ("gyro_range", SENSOR_LSM6DSV_GYRO, 55),
            ("wr_accel_range", SENSOR_LIS2DW12_ACCEL_WR, 97),
        ]
    } else {
        &[
            ("gyro_range", SENSOR_MPU9X50_GYRO, 55),
            ("wr_accel_range", SENSOR_LSM303_ACCEL, 97),
        ]
    }
}

fn options(config: &Configuration, key: &str) -> Vec<u8> {
    let setting = config.settings().into_iter().find(|s| s.key == key).unwrap();
    setting.options.iter().map(|&(v, _)| v as u8).collect()
}

fn sensor_id(r: &CalibrationFileRecord) -> u16 {
    r.sensor_id
}

fn range(r: &CalibrationFileRecord) -> u8 {
    r.range
}

fn record_of(dump: &[u8], sensor_id: u16, range: u8) -> Vec<u8> {
    let file = CalibrationFile::parse(dump);
    let mut records = file.records.into_iter();
    let r = records.find(|r| (r.sensor_id, r.range) == (sensor_id, range));
    r.unwrap_or_else(|| panic!("no record for sensor {} range {}", sensor_id, range)).bytes
}

/// With the card's file given, a docked range change writes the unit's own calibration for the
/// new range into the sensor's block, as it does for a unit read over Bluetooth. Giving the file
/// changes no byte of the configuration: the blocks are the unit's for the ranges in use already.
/// Without the file a range change can only write the range's default.
#[test]
fn a_docked_range_change_writes_the_units_own_calibration_once_its_dump_is_given() {
    let mut only_with_the_dump = 0;
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let (p, dump) = unit(session);
        let model = p.model();
        for &(key, sensor, at) in ranges(model) {
            for range in options(&docked(model), key) {
                let what = format!("{} {} = {}", session, key, range);
                let mut config = docked(model);
                let taken = config.apply_calibration_dump(&dump);
                assert!(taken > 0, "{}", what);
                assert_eq!(config.bytes(), &model.config[..], "{}: giving the dump", what);
                config.set(key, i64::from(range)).unwrap();
                let own = model.calibration(sensor, range).unwrap().record();
                assert_eq!(config.bytes()[at..at + 21], own, "{}", what);
                assert_eq!(own[..], record_of(&dump, sensor, range)[..], "{}: the file's", what);

                let mut without = docked(model);
                without.set(key, i64::from(range)).unwrap();
                if without.bytes()[at..at + 21] != own {
                    only_with_the_dump += 1;
                }
            }
        }
    }
    assert!(only_with_the_dump > 0, "no range's calibration needed the dump");
}

/// Bytes that are no dump of this kind of device give nothing and change nothing: an empty
/// file, a blank one, one cut short before its first record, and a Shimmer3's given to a
/// Shimmer3R, whose sensors it does not name.
#[test]
fn a_dump_that_is_not_the_devices_gives_no_calibration() {
    let (r3, r3_dump) = unit(SHIMMER3R_SESSION);
    let (s3, s3_dump) = unit(SHIMMER3_SESSION);
    let (r3, s3) = (r3.model(), s3.model());

    let mut config = docked(r3);
    let blank = [0xFFu8; 200];
    for (what, bytes) in [
        ("empty", &[][..]),
        ("blank", &blank[..]),
        ("cut short", &r3_dump[..12]),
        ("a Shimmer3's", &s3_dump[..]),
    ] {
        assert_eq!(config.apply_calibration_dump(bytes), 0, "{}", what);
        assert!(config.calibration_dump().is_none(), "{}: no dump to write", what);
        assert_eq!(config.bytes(), &r3.config[..], "{}", what);
    }

    // Its own: every record for a sensor and range the device has. A unit's dump can hold more,
    // records for sensors its hardware does not carry, which are passed over.
    for (model, dump) in [(r3, &r3_dump), (s3, &s3_dump)] {
        let records = CalibrationFile::parse(dump).records;
        let has = |r: &&_| model.calibration(sensor_id(r), range(r)).is_some();
        let own = records.iter().filter(has).count();
        assert!(own >= 8, "{} of {}", own, records.len());
        assert_eq!(docked(model).apply_calibration_dump(dump), own);
    }
}

/// The dump the configuration gives back, to write to the card after a docked configuration
/// write. With the card's file given and nothing edited it is the dump a unit read over Bluetooth
/// would be sent (`CalibrationDump::of`). After edits it holds, for each sensor, the block the
/// configuration now has under the range now in use, a calibration typed for another range under
/// that range, and the file's records everywhere else.
#[test]
fn the_dump_to_write_back_holds_the_files_records_and_the_calibrations_typed_since() {
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let (p, dump) = unit(session);
        let model = p.model();
        let mut config = docked(model);
        config.apply_calibration_dump(&dump);
        assert_eq!(
            config.calibration_dump().unwrap().bytes(),
            CalibrationDump::of(model).bytes(),
            "{}: nothing edited",
            session
        );

        let (key, sensor, at) = ranges(model)[0];
        let all = options(&config, key);
        let was = config.get(key).unwrap() as u8;
        let now = *all.iter().find(|&&r| r != was).unwrap();
        let other = all.iter().copied().find(|&r| r != was && r != now);
        // Typed for the range in use: the block takes it. Then the range changed.
        config
            .set_calibration_for_range(
                sensor,
                was,
                [11.0, -12.0, 13.0],
                [1500.0; 3],
                IDENTITY,
                TYPED_MS,
            )
            .unwrap();
        let typed_in_use = config.bytes()[at..at + 21].to_vec();
        assert_ne!(typed_in_use, model.config[at..at + 21], "{}", session);
        config.set(key, i64::from(now)).unwrap();
        // Typed for a range not in use: no byte changes.
        if let Some(other) = other {
            let bytes = config.bytes().to_vec();
            config
                .set_calibration_for_range(
                    sensor,
                    other,
                    [-21.0, 22.0, 23.0],
                    [1600.0; 3],
                    IDENTITY,
                    TYPED_MS,
                )
                .unwrap();
            assert_eq!(config.bytes(), &bytes[..], "{}", session);
        }

        let back = config.calibration_dump().unwrap().bytes();
        assert_eq!(record_of(&back, sensor, was), typed_in_use, "{}: typed, in use", session);
        let block = config.bytes()[at..at + 21].to_vec();
        assert_eq!(record_of(&back, sensor, now), block, "{}: the range in use", session);
        assert_eq!(block, record_of(&dump, sensor, now), "{}: the file's", session);
        if let Some(other) = other {
            let typed = record_of(&back, sensor, other);
            assert_ne!(typed, record_of(&dump, sensor, other), "{}: typed", session);
            // A change to that range writes it, and back again the first one typed.
            config.set(key, i64::from(other)).unwrap();
            assert_eq!(config.bytes()[at..at + 21], typed[..], "{}", session);
            config.set(key, i64::from(was)).unwrap();
            assert_eq!(config.bytes()[at..at + 21], typed_in_use[..], "{}", session);
        }
        // Every other sensor and range the device has is the file's.
        let written = CalibrationFile::parse(&back).records;
        assert!(written.len() >= 8, "{}: {} records", session, written.len());
        for w in written.iter().filter(|w| w.sensor_id != sensor) {
            let given = CalibrationFile::parse(&dump).records;
            let g = given.iter().find(|g| (g.sensor_id, g.range) == (w.sensor_id, w.range));
            let what = format!("{}: sensor {} range {}", session, w.sensor_id, w.range);
            assert_eq!(g.map(|g| &g.bytes), Some(&w.bytes), "{}", what);
        }
    }
}

/// With no file to give, a calibration a person types is held all the same: for a range not in
/// use it waits for the range change, and one typed for the range in use is there again after a
/// change away and back. There is no dump to write back: the unit writes its file from its own
/// dump at undock. A sensor or range the device does not have is refused, and so are a value that
/// is not a number and a time before 1970.
#[test]
fn a_typed_calibration_is_held_for_its_range_with_no_dump_given() {
    let (p, _) = unit(SHIMMER3R_SESSION);
    let model = p.model();
    let (key, sensor, at) = ranges(model)[1];
    let mut config = docked(model);
    let was = config.get(key).unwrap() as u8;
    let other = options(&config, key).into_iter().find(|&r| r != was).unwrap();

    let read = config.bytes().to_vec();
    config
        .set_calibration_for_range(
            sensor,
            other,
            [1.0, 2.0, 3.0],
            [65.5, 65.5, 65.5],
            IDENTITY,
            TYPED_MS,
        )
        .unwrap();
    assert_eq!(config.bytes(), &read[..]);
    config.set(key, i64::from(other)).unwrap();
    let typed = config.bytes()[at..at + 21].to_vec();
    assert_eq!(typed[..6], [0, 1, 0, 2, 0, 3]);
    assert_eq!(typed[6..8], 6550u16.to_be_bytes(), "a gyro's sensitivity, in hundredths");
    config.set(key, i64::from(was)).unwrap();
    assert_eq!(config.bytes()[at..at + 21], read[at..at + 21], "the block as it was read");
    assert!(config.calibration_dump().is_none(), "no file given, no dump to write");

    let nan = config.set_calibration_for_range(
        sensor,
        was,
        [f64::NAN; 3],
        [1.0; 3],
        IDENTITY,
        TYPED_MS,
    );
    assert_eq!(nan.unwrap_err(), "a calibration value is not a number");
    let none = config.set_calibration_for_range(sensor, 99, [0.0; 3], [1.0; 3], IDENTITY, TYPED_MS);
    assert_eq!(
        none.unwrap_err(),
        format!("the device has no calibration for sensor {} at range 99", sensor)
    );
    assert!(config
        .set_calibration_for_range(SENSOR_MPU9X50_GYRO, 0, [0.0; 3], [1.0; 3], IDENTITY, TYPED_MS)
        .is_err());
    let early = config.set_calibration_for_range(sensor, was, [0.0; 3], [1.0; 3], IDENTITY, -1);
    assert_eq!(early.unwrap_err(), "a calibration time before 1970");
    assert_eq!(config.bytes(), &read[..]);
}

/// A block the unit holds that differs from its card's file, such as the range's default an
/// earlier docked range change wrote while the unit stayed docked, takes the file's record when
/// the file is given: docked, the card's file is the unit's calibration, and at undock the unit
/// sets the block from it. No other byte changes, and the dump to write back holds the file's
/// record.
#[test]
fn a_block_that_differs_from_the_card_s_file_takes_the_file_s_record() {
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let (p, dump) = unit(session);
        let model = p.model();
        let (key, sensor, at) = ranges(model)[0];
        let mut bytes = model.config.clone();
        bytes[at + 1] ^= 0x10; // the offset's X changed by 16 counts
        let stale = bytes[at..at + 21].to_vec();
        let mut config = Configuration::for_device(
            model.hardware_version,
            model.firmware_version,
            model.expansion_board,
            &bytes,
        )
        .unwrap();
        let in_use = config.get(key).unwrap() as u8;
        let file = record_of(&dump, sensor, in_use);
        assert_ne!(stale, file, "{}", session);

        config.apply_calibration_dump(&dump);
        assert_eq!(config.bytes()[at..at + 21], file[..], "{}: the file's record", session);
        assert_eq!(config.bytes(), &model.config[..], "{}: no other byte", session);
        let back = config.calibration_dump().unwrap().bytes();
        assert_eq!(record_of(&back, sensor, in_use), file, "{}: the file's", session);
        assert_eq!(back, CalibrationDump::of(model).bytes(), "{}", session);
    }
}

/// A calibration typed before the card's file is given stays as typed: the file is older than it.
/// The file's records fill every other range, and the dump dates the typed one by the time the
/// host gave.
#[test]
fn a_file_given_after_a_typed_calibration_leaves_the_typed_one() {
    let (p, dump) = unit(SHIMMER3R_SESSION);
    let model = p.model();
    let (key, sensor, at) = ranges(model)[1];
    let mut config = docked(model);
    let was = config.get(key).unwrap() as u8;
    let other = options(&config, key).into_iter().find(|&r| r != was).unwrap();
    config
        .set_calibration_for_range(sensor, other, [4.0, 5.0, 6.0], [70.0; 3], IDENTITY, TYPED_MS)
        .unwrap();
    config
        .set_calibration_for_range(sensor, was, [7.0, 8.0, 9.0], [71.0; 3], IDENTITY, TYPED_MS)
        .unwrap();
    let typed_in_use = config.bytes()[at..at + 21].to_vec();

    let own = docked(model).apply_calibration_dump(&dump);
    assert_eq!(config.apply_calibration_dump(&dump), own - 2, "the two typed passed over");
    assert_eq!(config.bytes()[at..at + 21], typed_in_use[..]);
    let back = config.calibration_dump().unwrap().bytes();
    assert_eq!(record_of(&back, sensor, was), typed_in_use);
    assert_ne!(record_of(&back, sensor, was), record_of(&dump, sensor, was));
    config.set(key, i64::from(other)).unwrap();
    let typed_other = config.bytes()[at..at + 21].to_vec();
    assert_eq!(typed_other[..6], [0, 4, 0, 5, 0, 6]);
    assert_eq!(record_of(&back, sensor, other), typed_other);

    let time = |range: u8| {
        let file = CalibrationFile::parse(&back);
        let r = file.records.into_iter().find(|r| (r.sensor_id, r.range) == (sensor, range));
        rtc_ms_from_ticks(r.unwrap().time)
    };
    for range in [was, other] {
        let ms = time(range);
        assert!((0..=1).contains(&(TYPED_MS - ms)), "range {}: {} ms", range, ms);
    }
    assert_ne!(rtc_ticks_from_ms(TYPED_MS), [0; 8]);
}

/// The records of a dump that another does not hold as they are: sensor, range, time and bytes.
fn missing(from: &[u8], given: &[u8]) -> Vec<(u16, u8)> {
    let held = CalibrationFile::parse(from).records;
    let records = CalibrationFile::parse(given).records.into_iter();
    records.filter(|r| !held.contains(r)).map(|r| (r.sensor_id, r.range)).collect()
}

/// The dump to write back holds every record the card's file held, one for a sensor or range the
/// configuration has no calibration for (DEV-1852) byte for byte as the file held it. The recorded
/// Shimmer3's file has the LSM303 mag's ranges 1 to 6, and a Shimmer3's can hold its alternative
/// accelerometer's and mag's (sensors 33 and 34), which the firmware files since DEV-996.
#[test]
fn the_dump_to_write_back_keeps_the_files_records_it_does_not_take() {
    let (p, dump) = unit(SHIMMER3_SESSION);
    let model = p.model();
    let mut file = CalibrationFile::parse(&dump);
    let own = mag_record([5, -10, 12], [448, 453, 398]);
    // A time the driver's milliseconds would move, which a record kept as it is keeps.
    let time = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x07, 0x00];
    assert_ne!(rtc_ticks_from_ms(rtc_ms_from_ticks(time)), time);
    for sensor_id in [33u16, 34] {
        file.add(CalibrationFileRecord { sensor_id, range: 0, time, bytes: own.clone() }).unwrap();
    }
    let given = file.bytes();
    let mut config = docked(model);
    let taken = config.apply_calibration_dump(&given);
    assert!(taken < file.records.len(), "the records kept are not counted as taken");
    let not_taken: Vec<(u16, u8)> = CalibrationFile::parse(&given)
        .records
        .iter()
        .map(|r| (r.sensor_id, r.range))
        .filter(|&(sensor, range)| model.calibration(sensor, range).is_none())
        .collect();
    assert!(not_taken.contains(&(33, 0)) && not_taken.contains(&(SENSOR_LSM303_MAG, 1)));

    let back = config.calibration_dump().unwrap().bytes();
    let lost = missing(&back, &given);
    assert!(
        !not_taken.iter().any(|key| lost.contains(key)),
        "{} of {} records taken; lost from the dump to write back (sensor, range): {:?}",
        taken,
        file.records.len(),
        lost
    );
    // In the dump's order, by sensor then range, each once, and its stated length right.
    let written = CalibrationFile::parse(&back);
    let keys: Vec<(u16, u8)> = written.records.iter().map(|r| (r.sensor_id, r.range)).collect();
    assert!(keys.windows(2).all(|k| k[0] < k[1]), "{:?}", keys);
    assert_eq!(usize::from(written.stated_length), back.len() - 2);

    // They stay through edits, and through the same file given again.
    let (key, sensor, _) = ranges(model)[0];
    for range in options(&config, key) {
        config.set(key, i64::from(range)).unwrap();
    }
    config
        .set_calibration_for_range(sensor, 0, [1.0, 2.0, 3.0], [70.0; 3], IDENTITY, TYPED_MS)
        .unwrap();
    config.apply_calibration_dump(&given);
    let edited = config.calibration_dump().unwrap().bytes();
    let lost = missing(&edited, &given);
    assert!(!not_taken.iter().any(|key| lost.contains(key)), "{:?}", lost);
    assert_eq!(edited.len(), back.len(), "none twice");

    // One it has no calibration for is kept, not made editable.
    let refused = config.set_calibration_for_range(33, 0, [0.0; 3], [1.0; 3], IDENTITY, TYPED_MS);
    assert!(refused.is_err());
}

/// Of a record given twice, in one file and then in a later one, the later stands, and one the
/// later file lacks stays, as for the records the configuration takes.
#[test]
fn a_later_files_record_replaces_the_one_kept_from_an_earlier() {
    let (p, dump) = unit(SHIMMER3_SESSION);
    let time = rtc_ticks_from_ms(START_MS as i64);
    let with = |records: &[(u16, [i16; 3])]| {
        let mut file = CalibrationFile::parse(&dump);
        for &(sensor_id, offset) in records {
            let bytes = mag_record(offset, [448, 453, 398]);
            file.add(CalibrationFileRecord { sensor_id, range: 0, time, bytes }).unwrap();
        }
        file.bytes()
    };
    let mut config = docked(p.model());
    config.apply_calibration_dump(&with(&[(33, [1, 1, 1]), (34, [2, 2, 2])]));
    config.apply_calibration_dump(&with(&[(33, [3, 3, 3])]));
    let back = config.calibration_dump().unwrap().bytes();
    assert_eq!(record_of(&back, 33, 0), mag_record([3, 3, 3], [448, 453, 398]));
    assert_eq!(record_of(&back, 34, 0), mag_record([2, 2, 2], [448, 453, 398]));
    let kept = CalibrationFile::parse(&back).records;
    assert_eq!(kept.iter().filter(|r| r.sensor_id == 33).count(), 1);
}

/// A Shimmer3R whose board the library takes not to carry the high-g accelerometer and the second
/// mag keeps the file's records for them. The firmware sets both blocks from the file at undock,
/// whatever the board, and a record the file lacks reads as zeros.
#[test]
fn a_shimmer3r_keeps_the_records_of_parts_its_board_is_taken_not_to_carry() {
    let (p, dump) = unit(SHIMMER3R_SESSION);
    let model = p.model();
    let time = rtc_ticks_from_ms(START_MS as i64);
    let mut file = CalibrationFile::parse(&dump);
    file.records.retain(|r| r.sensor_id < SENSOR_ADXL371_ACCEL_HIGHG);
    let parts = [
        (SENSOR_ADXL371_ACCEL_HIGHG, 0),
        (SENSOR_LIS3MDL_MAG_ALT, 0),
        (SENSOR_LIS3MDL_MAG_ALT, 1),
        (SENSOR_LIS3MDL_MAG_ALT, 2),
        (SENSOR_LIS3MDL_MAG_ALT, 3),
    ];
    for (sensor_id, range) in parts {
        let bytes = mag_record([7, 8, i16::from(range)], [6842, 6842, 6842]);
        file.add(CalibrationFileRecord { sensor_id, range, time, bytes }).unwrap();
    }
    let given = file.bytes();
    let blank_board = [0xFF; 3];
    let mut config =
        Configuration::for_device(10, model.firmware_version, blank_board, &model.config).unwrap();
    assert!(config.device().calibration(SENSOR_LIS3MDL_MAG_ALT, 0).is_none());
    assert!(config.apply_calibration_dump(&given) > 0);
    let back = config.calibration_dump().unwrap().bytes();
    let lost = missing(&back, &given);
    assert!(!parts.iter().any(|key| lost.contains(key)), "{:?}", lost);
}

// --- A Shimmer3's LSM303DLHC mag ----------------------------------------------------------------
//
// Its block holds the calibration of the mag range set, which the firmware files in the dump
// under that range and fills from the dump's record for that range (ShimCalib_configBytesToCalibDump
// and ShimCalib_calibDumpToConfigBytesAndSdHeaderAll, both by configBytes->magRange). The Java
// driver's model decodes the mag with range 1's calibration whatever range is set.

const MAG_BLOCK: std::ops::Range<usize> = 76..97;

/// A 21-byte LSM303DLHC record: offsets and sensitivities as big-endian i16, then its alignment.
fn mag_record(offset: [i16; 3], sensitivity: [i16; 3]) -> Vec<u8> {
    let mut r = vec![0u8; 21];
    for i in 0..3 {
        r[2 * i..2 * i + 2].copy_from_slice(&offset[i].to_be_bytes());
        r[6 + 2 * i..8 + 2 * i].copy_from_slice(&sensitivity[i].to_be_bytes());
    }
    r[12..].copy_from_slice(&[0x9C, 0, 0, 0, 0x64, 0, 0, 0, 0x9C]); // -1 0 0 / 0 1 0 / 0 0 -1
    r
}

/// A recorded Shimmer3 with the LSM303DLHC (tests/data/config_write_devices.txt, SR31-4-0), read
/// as a dock gives it, with the mag on at ±4.0 Ga (range 4) and a block of its own.
fn dlhc(own: &[u8]) -> Configuration {
    let text = repo_text("tests/data/config_write_devices.txt");
    let line = text
        .lines()
        .find(|l| l.split_whitespace().next() == Some("shimmer3_older"))
        .unwrap();
    let f: Vec<&str> = line.split_whitespace().collect();
    let n = |i: usize| f[i].parse::<u8>().unwrap();
    let mut bytes: Vec<u8> = (0..f[8].len() / 2)
        .map(|i| u8::from_str_radix(&f[8][2 * i..2 * i + 2], 16).unwrap())
        .collect();
    bytes[3] |= 0x20;
    bytes[8] = (bytes[8] & 0x1F) | (4 << 5);
    bytes[MAG_BLOCK].copy_from_slice(own);
    let c = Configuration::for_device(n(1), (n(2) as u16, n(3), n(4)), [n(5), n(6), n(7)], &bytes)
        .unwrap();
    assert_eq!(c.device().imu, Imu::Shimmer3);
    assert_eq!(c.get("mag_range"), Some(4));
    c
}

/// A card's file for the configuration's device holding these records, dated.
fn file_of(config: &Configuration, records: &[(u16, u8, Vec<u8>)]) -> Vec<u8> {
    let d = config.device();
    let (major, minor, internal) = d.firmware_version;
    let hardware = u16::from(d.hardware_version);
    let mut file = CalibrationFile::new(hardware, d.firmware_identifier, major, minor, internal);
    for (sensor_id, range, bytes) in records {
        let time = rtc_ticks_from_ms(START_MS as i64);
        let record = CalibrationFileRecord {
            sensor_id: *sensor_id,
            range: *range,
            time,
            bytes: bytes.clone(),
        };
        file.add(record).unwrap();
    }
    file.bytes()
}

/// The mag block goes into the dump under the mag range set, and only there. Range 1 holds its
/// default unless the file gives it a record: a blank one is passed over.
#[test]
fn a_shimmer3_lsm303dlhc_mag_block_is_filed_under_the_mag_range_set() {
    let own = mag_record([5, -10, 12], [448, 453, 398]);
    let mut config = dlhc(&own);
    let default = |range: u8| {
        let c = config_default(&dlhc(&own), range);
        c.to_vec()
    };
    let gyro = mag_record([1, 1, 1], [6550, 6550, 6550]);
    let file = file_of(
        &config,
        &[
            (SENSOR_LSM303_MAG, 1, vec![0xFF; 21]),
            (SENSOR_MPU9X50_GYRO, 0, gyro.clone()),
        ],
    );
    assert_eq!(config.apply_calibration_dump(&file), 1, "the gyro's record");
    let back = config.calibration_dump().unwrap().bytes();
    assert_eq!(record_of(&back, SENSOR_LSM303_MAG, 4), own, "the block, under range 4");
    assert_eq!(record_of(&back, SENSOR_LSM303_MAG, 1), default(1), "range 1's default");
    assert_ne!(default(1), own);
    assert_eq!(record_of(&back, SENSOR_MPU9X50_GYRO, 0), gyro);

    // The file's own record for range 4 is the unit's: the block takes it.
    let file4 = mag_record([-3, 4, -5], [460, 460, 410]);
    let mut config = dlhc(&own);
    let file = file_of(&config, &[(SENSOR_LSM303_MAG, 4, file4.clone())]);
    assert_eq!(config.apply_calibration_dump(&file), 1);
    let back = config.calibration_dump().unwrap().bytes();
    assert_eq!(record_of(&back, SENSOR_LSM303_MAG, 4), file4);
    assert_eq!(config.bytes()[MAG_BLOCK], file4[..], "the block takes the file's record");
}

/// The default record of a DLHC mag range, as the configuration's device holds it.
fn config_default(config: &Configuration, range: u8) -> [u8; 21] {
    config.device().calibration(SENSOR_LSM303_MAG, range).unwrap().record()
}

/// A calibration typed for the mag range set goes into the block, and one typed for range 1 does
/// not, as the firmware files the block. The Java driver writes range 1's there whatever range is
/// set (SensorLSM303DLHC.setLSM303MagRange updates the wide-range accel's calibration in use, not
/// the mag's), which the firmware then files and uses as the range set's.
#[test]
fn a_calibration_typed_for_a_shimmer3_lsm303dlhc_mag_goes_to_its_own_range() {
    let own = mag_record([5, -10, 12], [448, 453, 398]);
    let mut config = dlhc(&own);
    config
        .set_calibration_for_range(SENSOR_LSM303_MAG, 1, [1.0; 3], [500.0; 3], IDENTITY, TYPED_MS)
        .unwrap();
    assert_eq!(config.bytes()[MAG_BLOCK], own[..], "range 1's: not the block");
    config
        .set_calibration_for_range(SENSOR_LSM303_MAG, 4, [2.0; 3], [501.0; 3], IDENTITY, TYPED_MS)
        .unwrap();
    assert_eq!(config.bytes()[82..84], 501i16.to_be_bytes(), "range 4's: the block");

    let mut config = dlhc(&own);
    let java = "the configuration bytes hold sensor 32's calibration at range 4, the range in use; \
                range 1's is held in the calibration dump only";
    let range_1 = config.set_calibration(SENSOR_LSM303_MAG, 1, [1.0; 3], [500.0; 3], IDENTITY);
    assert_eq!(range_1.unwrap_err(), java);
    config
        .set_calibration(SENSOR_LSM303_MAG, 4, [1.0; 3], [500.0; 3], IDENTITY)
        .unwrap();
    assert_eq!(config.bytes()[82..84], 500i16.to_be_bytes());
}

/// With no file given, a calibration typed for a mag range not set is written by the change to
/// that range, as for every other sensor, and the change back writes the block as read.
#[test]
fn a_shimmer3_lsm303dlhc_mag_range_change_writes_a_typed_calibration() {
    let own = mag_record([5, -10, 12], [448, 453, 398]);
    let mut config = dlhc(&own);
    config
        .set_calibration_for_range(SENSOR_LSM303_MAG, 2, [3.0; 3], [700.0; 3], IDENTITY, TYPED_MS)
        .unwrap();
    assert_eq!(config.bytes()[MAG_BLOCK], own[..]);
    config.set("mag_range", 2).unwrap();
    assert_eq!(config.bytes()[MAG_BLOCK][..8], [0, 3, 0, 3, 0, 3, 0x02, 0xBC]);
    config.set("mag_range", 4).unwrap();
    assert_eq!(config.bytes()[MAG_BLOCK], own[..]);
    config.set("mag_range", 1).unwrap();
    assert_eq!(config.bytes()[MAG_BLOCK], config_default(&config, 1)[..]);
}
