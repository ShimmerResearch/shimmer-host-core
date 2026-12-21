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
use shimmer_host_core::logandstream::calibration::{
    CalibrationDump, CalibrationFile, CalibrationFileRecord,
};
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::model::{
    DeviceModel, SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LSM303_ACCEL, SENSOR_LSM6DSV_ACCEL_LN,
    SENSOR_LSM6DSV_GYRO, SENSOR_MPU9X50_GYRO,
};

const START_MS: u64 = 1790960000000;
const IDENTITY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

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
    let before = config.calibration_dump().bytes();
    let blank = [0xFFu8; 200];
    for (what, bytes) in [
        ("empty", &[][..]),
        ("blank", &blank[..]),
        ("cut short", &r3_dump[..12]),
        ("a Shimmer3's", &s3_dump[..]),
    ] {
        assert_eq!(config.apply_calibration_dump(bytes), 0, "{}", what);
        assert_eq!(config.calibration_dump().bytes(), before, "{}", what);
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
fn the_dump_to_write_back_holds_the_files_records_with_the_configurations_blocks_folded_in() {
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let (p, dump) = unit(session);
        let model = p.model();
        let mut config = docked(model);
        config.apply_calibration_dump(&dump);
        assert_eq!(
            config.calibration_dump().bytes(),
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
            .set_calibration_for_range(sensor, was, [11.0, -12.0, 13.0], [1500.0; 3], IDENTITY)
            .unwrap();
        let typed_in_use = config.bytes()[at..at + 21].to_vec();
        assert_ne!(typed_in_use, model.config[at..at + 21], "{}", session);
        config.set(key, i64::from(now)).unwrap();
        // Typed for a range not in use: no byte changes.
        if let Some(other) = other {
            let bytes = config.bytes().to_vec();
            config
                .set_calibration_for_range(sensor, other, [-21.0, 22.0, 23.0], [1600.0; 3], IDENTITY)
                .unwrap();
            assert_eq!(config.bytes(), &bytes[..], "{}", session);
        }

        let back = config.calibration_dump().bytes();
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
/// change away and back. A block the bytes hold that differs from the defaults goes into the dump
/// under its range in use. A sensor or range the device does not have is refused, and so is a
/// value that is not a number.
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
        .set_calibration_for_range(sensor, other, [1.0, 2.0, 3.0], [65.5, 65.5, 65.5], IDENTITY)
        .unwrap();
    assert_eq!(config.bytes(), &read[..]);
    config.set(key, i64::from(other)).unwrap();
    let typed = config.bytes()[at..at + 21].to_vec();
    assert_eq!(typed[..6], [0, 1, 0, 2, 0, 3]);
    assert_eq!(typed[6..8], 6550u16.to_be_bytes(), "a gyro's sensitivity, in hundredths");
    config.set(key, i64::from(was)).unwrap();
    assert_eq!(config.bytes()[at..at + 21], read[at..at + 21], "the block as it was read");

    let back = config.calibration_dump().bytes();
    assert_eq!(record_of(&back, sensor, other), typed);
    assert_eq!(record_of(&back, sensor, was), read[at..at + 21]);

    let nan = config.set_calibration_for_range(sensor, was, [f64::NAN; 3], [1.0; 3], IDENTITY);
    assert_eq!(nan.unwrap_err(), "a calibration value is not a number");
    let none = config.set_calibration_for_range(sensor, 99, [0.0; 3], [1.0; 3], IDENTITY);
    assert_eq!(
        none.unwrap_err(),
        format!("the device has no calibration for sensor {} at range 99", sensor)
    );
    assert!(config
        .set_calibration_for_range(SENSOR_MPU9X50_GYRO, 0, [0.0; 3], [1.0; 3], IDENTITY)
        .is_err());
    assert_eq!(config.bytes(), &read[..]);
}
