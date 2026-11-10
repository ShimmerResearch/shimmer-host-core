//! The names a host gives what it takes from a Verisense: each binary file it syncs, each
//! calibration blob it reads, each CSV file it parses one into, the folders they go in, and a
//! duplicate's suffix. Writing them is the host's; the library only names them, so that every host
//! names them the same.
//!
//! A time is milliseconds since 1970, and its date and time of day are written as they stand, as
//! UTC: a host that names files by the device's clock (local civil time, as `message::write_time`
//! sets it) passes that clock's milliseconds. Each name starts `yyMMdd_HHmmss_`, the year's last two
//! digits first.

use super::identity::trim;

/// The folder under a sensor's for the binary files synced from it.
pub const BINARY_FILES: &str = "BinaryFiles";
/// The folder under a sensor's for its calibration CSV files.
pub const CALIBRATION_PARAMETERS: &str = "CalibrationParameters";
/// The folder under a sensor's for the calibration blobs read from it (`calibration_file_name`).
pub const SENSOR_CALIBRATION: &str = "SensorCalibration";

/// `yyMMdd_HHmmss` of a time in milliseconds since 1970, as UTC.
fn timestamp(time_ms: i64) -> String {
    let seconds = time_ms.div_euclid(1000);
    let (days, second_of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // The proleptic Gregorian date of a day since 1970 (days_from_civil's inverse).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{:02}{:02}{:02}_{:02}{:02}{:02}",
        year.rem_euclid(100),
        month,
        day,
        second_of_day / 3600,
        second_of_day / 60 % 60,
        second_of_day % 60
    )
}

/// A synced binary file's name, `yyMMdd_HHmmss_00000.bin`: when it was synced, and the index of
/// its first payload (`message::Message::payload_index`) in five digits.
pub fn upload_binary_file_name(upload_time_ms: i64, first_payload_index: u16) -> String {
    format!(
        "{}_{:05}.bin",
        timestamp(upload_time_ms),
        first_payload_index
    )
}

/// A calibration blob's name, `yyMMdd_HHmmss_XXXX.calib`: when it was read, and its CRC
/// (`calibration::crc`) in four upper-case hex digits. The CRC is the calibration's version, which
/// each payload the device logs carries, so that a file's payloads can be matched to the blob they
/// were calibrated with. It goes in `SENSOR_CALIBRATION`.
pub fn calibration_file_name(read_time_ms: i64, calibration_crc: u16) -> String {
    format!("{}_{:04X}.calib", timestamp(read_time_ms), calibration_crc)
}

/// A parsed CSV file's name, `yyMMdd_HHmmss_<source>_00000.csv`: when its data starts, what it
/// holds (such as `Payload_Metadata`), trimmed, and the index of its first payload in five digits.
/// Refused where the source is empty.
pub fn parsed_csv_file_name(
    start_time_ms: i64,
    data_source: &str,
    first_payload_index: u16,
) -> Result<String, String> {
    let source = trim(data_source);
    if source.is_empty() {
        return Err("a parsed file's data source must not be empty".to_string());
    }
    Ok(format!(
        "{}_{}_{:05}.csv",
        timestamp(start_time_ms),
        source,
        first_payload_index
    ))
}

/// The folders a sensor's files go in, under the host's chosen folder: the trial's ID, the
/// participant's, then the sensor's own (the 12 hex digits of its production configuration),
/// each trimmed. Refused where any is empty, `.` or `..`, or holds a slash or a backslash, so that
/// none can leave the chosen folder.
pub fn sensor_folder_segments(
    trial_id: &str,
    participant_id: &str,
    sensor_unique_id: &str,
) -> Result<[String; 3], String> {
    let clean = |value: &str, label: &str| -> Result<String, String> {
        let v = trim(value);
        if v.is_empty() {
            return Err(format!("the {} must not be empty", label));
        }
        if v.contains(['/', '\\']) || v == "." || v == ".." {
            return Err(format!("the {} must not hold a path separator", label));
        }
        Ok(v.to_string())
    };
    Ok([
        clean(trial_id, "trial ID")?,
        clean(participant_id, "participant ID")?,
        clean(sensor_unique_id, "sensor ID")?,
    ])
}

/// A file's name with ` (n)` before its extension, the last dot's (`a.csv` as `a (2).csv`), or at
/// its end where it has none or only a leading dot. Refused where `n` is under 2: the first file
/// keeps its name.
pub fn apply_duplicate_suffix(file_name: &str, duplicate_index: u32) -> Result<String, String> {
    if duplicate_index < 2 {
        return Err(format!(
            "a duplicate's index is 2 or more, not {}",
            duplicate_index
        ));
    }
    Ok(match file_name.rfind('.') {
        Some(dot) if dot > 0 => format!(
            "{} ({}){}",
            &file_name[..dot],
            duplicate_index,
            &file_name[dot..]
        ),
        _ => format!("{} ({})", file_name, duplicate_index),
    })
}

/// The first of `file_name`, then its duplicates from ` (2)` up, that none of `existing` is.
pub fn next_available_duplicate_file_name<S: AsRef<str>>(
    file_name: &str,
    existing: &[S],
) -> String {
    let taken = |name: &str| existing.iter().any(|e| e.as_ref() == name);
    if !taken(file_name) {
        return file_name.to_string();
    }
    (2..)
        .map(|i| apply_duplicate_suffix(file_name, i).expect("2 or more"))
        .find(|candidate| !taken(candidate))
        .expect("a name is free")
}
