//! Calibrations apart from a device: a calibration dump's bytes, a calibration's 21-byte record,
//! and each sensor's defaults.

use crate::ffi::*;
use crate::logandstream::calibration::{
    self, calibration_record, parse_calibration_record, CalibrationFile, CalibrationFileRecord,
};
use crate::logandstream::model::Imu;

// --- Calibrations apart from a device (ABI 46) ---------------------------------------------------
//
// What a host needs to show, edit and save a Shimmer3's or Shimmer3R's calibrations with no device
// connected: a calibration dump read from bytes or built record by record (`CalibrationFile`), a
// calibration's 21-byte record read or written, and each sensor's defaults by IMU, sensor ID and
// range. The bytes are those `calibration_dump` gives and `write_calibration_dump` takes.

/// The IMUs whose sensors have defaults (`default_calibration_ranges` and the others).
pub const SHIMMER_LOGANDSTREAM_IMU_SHIMMER3: i32 = 1;
pub const SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU: i32 = 2;
pub const SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R: i32 = 3;

fn imu(code: i32) -> Option<Imu> {
    match code {
        SHIMMER_LOGANDSTREAM_IMU_SHIMMER3 => Some(Imu::Shimmer3),
        SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU => Some(Imu::Shimmer3NewImu),
        SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R => Some(Imu::Shimmer3R),
        _ => None,
    }
}

/// A calibration dump held as bytes, and the buffers the handle has given.
pub struct ShimmerLogAndStreamCalibrationCodec {
    file: CalibrationFile,
    dump: Vec<u8>,
    header: Vec<f64>,
    values: Vec<f64>,
    record: Vec<u8>,
    poisoned: bool,
}

impl Handle for ShimmerLogAndStreamCalibrationCodec {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A handle holding an empty dump (no version, no records) until `calibration_codec_parse_dump` or
/// `_start_dump`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_codec_new(
) -> *mut ShimmerLogAndStreamCalibrationCodec {
    Box::into_raw(Box::new(ShimmerLogAndStreamCalibrationCodec {
        file: CalibrationFile::default(),
        dump: Vec::new(),
        header: Vec::new(),
        values: Vec::new(),
        record: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `c` must come from `shimmer_host_core_logandstream_calibration_codec_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_free(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// Reads a calibration dump, in place of the one the handle held (`CalibrationFile::parse`:
/// lenient, so any bytes are read, holding what records they can).
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_parse_dump(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.file = CalibrationFile::parse(data);
        SHIMMER_OK
    })
}

/// Starts a new dump of a device's version, holding no records, in place of the one the handle
/// held. Numbers past their fields (2 bytes for the hardware version, firmware identifier and
/// major version, 1 for the minor and internal) are SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_codec_start_dump(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    hardware_version: u32,
    firmware_identifier: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
) -> i32 {
    let (Ok(hardware), Ok(identifier), Ok(major), Ok(minor), Ok(internal)) = (
        u16::try_from(hardware_version),
        u16::try_from(firmware_identifier),
        u16::try_from(firmware_major),
        u8::try_from(firmware_minor),
        u8::try_from(firmware_internal),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.file = CalibrationFile::new(hardware, identifier, major, minor, internal);
        SHIMMER_OK
    })
}

/// The dump's header, 6 values: its stated length (how many bytes follow the first two), then the
/// version of the device that wrote it: the hardware version, firmware identifier, and firmware
/// major, minor and internal versions. Valid until the next call to this function.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_dump_header(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(c, ptr::null(), |c| {
        let f = &c.file;
        c.header = vec![
            f64::from(f.stated_length),
            f64::from(f.hardware_version),
            f64::from(f.firmware_identifier),
            f64::from(f.firmware_major),
            f64::from(f.firmware_minor),
            f64::from(f.firmware_internal),
        ];
        doubles(&c.header, count)
    })
}

/// How many records the dump holds, in their order there.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_codec_record_count(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
) -> u32 {
    with(c, 0, |c| c.file.records.len() as u32)
}

fn record(c: &ShimmerLogAndStreamCalibrationCodec, i: u32) -> Option<&CalibrationFileRecord> {
    c.file.records.get(i as usize)
}

/// Record i's sensor ID; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_codec_record_sensor_id(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    i: u32,
) -> i32 {
    with(c, -1, |c| {
        record(c, i).map_or(-1, |r| i32::from(r.sensor_id))
    })
}

/// Record i's range; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_codec_record_range(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    i: u32,
) -> i32 {
    with(c, -1, |c| record(c, i).map_or(-1, |r| i32::from(r.range)))
}

/// Record i's time, 8 bytes of 32768 Hz ticks, LSB first (all zero: undated, the firmware's mark
/// for its defaults); null with `len` 0 if out of range. Valid until the dump changes.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_record_time(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    i: u32,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| match record(c, i) {
        Some(r) => {
            *len = 8;
            r.time.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Record i's calibration bytes, as many as its length byte states (21 for an inertial sensor's
/// record); null with `len` 0 if out of range or it holds none. Valid until the dump changes.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_record_bytes(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    i: u32,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| match record(c, i) {
        Some(r) if !r.bytes.is_empty() => {
            *len = r.bytes.len() as u32;
            r.bytes.as_ptr()
        }
        _ => ptr::null(),
    })
}

/// Adds a record after the dump's others: its sensor ID and range, its time (`time_len` must be
/// 8), and its calibration bytes (at most 255). Anything else is SHIMMER_ERROR_ARGUMENT.
///
/// # Safety
/// `time` must point at `time_len` readable bytes, and `data` at `len` (it may be null if `len`
/// is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_add_record(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    sensor_id: u32,
    range: u32,
    time: *const u8,
    time_len: u32,
    data: *const u8,
    len: u32,
) -> i32 {
    let (Some(time), Some(data)) = (bytes(time, time_len), bytes(data, len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let (Ok(sensor_id), Ok(range), Ok(time)) = (
        u16::try_from(sensor_id),
        u8::try_from(range),
        <[u8; 8]>::try_from(time),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() || data.len() > 255 {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let record = CalibrationFileRecord {
            sensor_id,
            range,
            time,
            bytes: data.to_vec(),
        };
        match c.file.add(record) {
            Ok(()) => SHIMMER_OK,
            Err(_) => SHIMMER_ERROR_ARGUMENT,
        }
    })
}

/// The dump's bytes, `len` of them (`CalibrationFile::bytes`): its length, version and records.
/// Valid until the next call to this function.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_dump(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        c.dump = c.file.bytes();
        *len = c.dump.len() as u32;
        c.dump.as_ptr()
    })
}

fn scale_ok(scale: f64) -> bool {
    scale.is_finite() && scale > 0.0
}

/// A calibration's 21-byte record read: its 15 values, write_calibration's order (offset 3,
/// sensitivity 3, alignment 9 row by row), the sensitivities divided by `sensitivity_scale`
/// (`calibration_sensitivity_scale`). Null with `count` 0 for a record that holds no calibration
/// (shorter than 21 bytes, or all 0xFF or all zero), and for a scale that is not a positive
/// number. Valid until the next of this call and `calibration_codec_default`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0); `count` must be a
/// valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_parse_record(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    data: *const u8,
    len: u32,
    sensitivity_scale: f64,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    let Some(data) = bytes(data, len) else {
        return ptr::null();
    };
    if !scale_ok(sensitivity_scale) {
        return ptr::null();
    }
    with(c, ptr::null(), |c| {
        match parse_calibration_record(data, sensitivity_scale) {
            Some(values) => {
                c.values = values.to_vec();
                doubles(&c.values, count)
            }
            None => ptr::null(),
        }
    })
}

/// A calibration's 21-byte record, from its offset[3], sensitivity[3] and alignment[9] by rows,
/// the sensitivities times `sensitivity_scale`: offsets truncated toward zero, sensitivities and
/// alignment (in hundredths) rounded half up, a value beyond its bytes keeping its low bytes.
/// Null with `len` 0 for a scale that is not a positive number. Valid until the next call to this
/// function.
///
/// # Safety
/// `offset`, `sensitivity` and `alignment` must point at 3, 3 and 9 doubles (they need not be
/// aligned); `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_record(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    offset: *const f64,
    sensitivity: *const f64,
    alignment: *const f64,
    sensitivity_scale: f64,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    if offset.is_null() || sensitivity.is_null() || alignment.is_null() {
        return ptr::null();
    }
    if !scale_ok(sensitivity_scale) {
        return ptr::null();
    }
    let offset: [f64; 3] = ptr::read_unaligned(offset as *const [f64; 3]);
    let sensitivity: [f64; 3] = ptr::read_unaligned(sensitivity as *const [f64; 3]);
    let alignment: [f64; 9] = ptr::read_unaligned(alignment as *const [f64; 9]);
    with(c, ptr::null(), |c| {
        c.record = calibration_record(offset, sensitivity, alignment, sensitivity_scale).to_vec();
        *len = 21;
        c.record.as_ptr()
    })
}

/// A sensor's default calibration at a range, for an IMU (SHIMMER_LOGANDSTREAM_IMU_*): 15 values,
/// write_calibration's order, for the range `default_calibration_range` gives. Null with `count`
/// 0 for an IMU that does not have the sensor. Valid until the next of this call and
/// `calibration_codec_parse_record`.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_codec_default(
    c: *mut ShimmerLogAndStreamCalibrationCodec,
    imu_code: i32,
    sensor_id: u32,
    range: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    let Some(defaults) = default_calibration(imu_code, sensor_id, range) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| {
        c.values = defaults.1.to_vec();
        doubles(&c.values, count)
    })
}

fn default_calibration(imu_code: i32, sensor_id: u32, range: u32) -> Option<(u8, [f64; 15])> {
    let sensor_id = u16::try_from(sensor_id).ok()?;
    // A range past a byte has no defaults, so it gets the sensor's default range.
    let range = u8::try_from(range).unwrap_or(u8::MAX);
    calibration::default_calibration(imu(imu_code)?, sensor_id, range)
}

/// The ranges a sensor of an IMU has defaults for, as a mask: bit r for range r. 0 for a sensor
/// the IMU does not have, or an unknown IMU.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_default_calibration_ranges(
    imu_code: i32,
    sensor_id: u32,
) -> u32 {
    let (Some(imu), Ok(sensor_id)) = (imu(imu_code), u16::try_from(sensor_id)) else {
        return 0;
    };
    calibration::default_calibration_ranges(imu, sensor_id)
        .into_iter()
        .filter(|&r| r < 32)
        .fold(0, |mask, r| mask | 1 << r)
}

/// The range whose defaults apply to a sensor of an IMU at `range`: that range if it has defaults,
/// else the sensor's default range (its lowest); -1 for a sensor the IMU does not have.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_default_calibration_range(
    imu_code: i32,
    sensor_id: u32,
    range: u32,
) -> i32 {
    default_calibration(imu_code, sensor_id, range).map_or(-1, |(r, _)| i32::from(r))
}

/// What a sensor's calibration records divide their sensitivities by: 100 for a gyro, 1 for the
/// other inertial sensors; -1 for a sensor ID that is not an inertial sensor's.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_sensitivity_scale(
    sensor_id: u32,
) -> i32 {
    u16::try_from(sensor_id)
        .ok()
        .and_then(calibration::calibration_sensitivity_scale)
        .map_or(-1, |s| s as i32)
}

/// The units a sensor's calibrated values are in, the Java driver's ("m/(s^2)", "deg/s",
/// "local_flux"); null for a sensor ID that is not an inertial sensor's. The text lasts as long as
/// the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_unit(sensor_id: u32) -> *const c_char {
    let unit = u16::try_from(sensor_id)
        .ok()
        .and_then(calibration::calibration_unit);
    match unit {
        Some("m/(s^2)") => c"m/(s^2)".as_ptr(),
        Some("deg/s") => c"deg/s".as_ptr(),
        Some("local_flux") => c"local_flux".as_ptr(),
        _ => ptr::null(),
    }
}
