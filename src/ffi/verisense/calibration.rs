//! A Verisense's calibration blob.

use crate::ffi::*;

// --- A Verisense's calibration blob (ABI 20) -------------------------------------------------------
//
// `verisense::calibration`: the blob a Verisense holds (CMD_AR_CFG_CALIB), read or seeded as the
// firmware seeds it, its header and blocks, an inertial sensor's calibration at a range, its bytes
// to write back; and the blob set on a stream or files, so that their inertial sensors' samples are
// calibrated with the device's own calibration.

/// The calibration sensors' IDs (`calibration::LSM6DSV_ACCEL` and the others).
pub const SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL: i32 = calibration::LSM6DSV_ACCEL as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_GYRO: i32 = calibration::LSM6DSV_GYRO as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LIS2DW12_ACCEL: i32 = calibration::LIS2DW12_ACCEL as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_ACCEL: i32 = calibration::LSM6DS3_ACCEL as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_GYRO: i32 = calibration::LSM6DS3_GYRO as i32;
pub const SHIMMER_VERISENSE_CALIBRATION_LIS2MDL_MAG: i32 = calibration::LIS2MDL_MAG as i32;

/// A calibration blob, or none, why the last parse was refused, and the buffers it has given.
pub struct ShimmerVerisenseCalibration {
    blob: Option<CalibrationBlob>,
    refusal: CString,
    bytes: Vec<u8>,
    values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseCalibration {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerVerisenseCalibration {
    fn hold(&mut self, blob: Option<CalibrationBlob>) {
        self.bytes = blob
            .as_ref()
            .and_then(|b| b.bytes().ok())
            .unwrap_or_default();
        self.blob = blob;
    }
}

/// A handle holding no blob, until `verisense_calibration_parse` or `_seed`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_new(
) -> *mut ShimmerVerisenseCalibration {
    Box::into_raw(Box::new(ShimmerVerisenseCalibration {
        blob: None,
        refusal: CString::default(),
        bytes: Vec::new(),
        values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `c` must come from `shimmer_host_core_verisense_calibration_new` and not be used afterwards.
/// Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_free(
    c: *mut ShimmerVerisenseCalibration,
) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// Reads a blob as the device gave it, in place of what the handle held. SHIMMER_OK, or
/// SHIMMER_ERROR_REFUSED with why in `verisense_calibration_refusal` (shorter than its header, its
/// length field not its length less 2, a block past its end, bytes after its last block), and then
/// it holds none.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_parse(
    c: *mut ShimmerVerisenseCalibration,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(
        c,
        SHIMMER_ERROR_INTERNAL,
        |c| match CalibrationBlob::parse(data) {
            Ok(blob) => {
                c.hold(Some(blob));
                c.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                c.hold(None);
                c.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        },
    )
}

/// The blob the firmware seeds for this board and firmware where its EEPROM holds none, in place of
/// what the handle held. Board and firmware numbers past their fields are SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_seed(
    c: *mut ShimmerVerisenseCalibration,
    hardware_major: u32,
    hardware_minor: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
) -> i32 {
    let (Some(hardware), Some(firmware)) = (
        hardware_version(hardware_major, hardware_minor),
        firmware_version(firmware_major, firmware_minor, firmware_internal),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.hold(Some(CalibrationBlob::seed(hardware, firmware)));
        c.refusal = CString::default();
        SHIMMER_OK
    })
}

/// Why the last parse was refused; empty after one that was not, and after a seed.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_refusal(
    c: *mut ShimmerVerisenseCalibration,
) -> *const c_char {
    with(c, ptr::null(), |c| c.refusal.as_ptr())
}

/// The blob's bytes, as the device holds them and takes them back, `len` of them; null with `len`
/// 0 when the handle holds none. Valid until the next parse or seed.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_bytes(
    c: *mut ShimmerVerisenseCalibration,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        if c.bytes.is_empty() {
            return ptr::null();
        }
        *len = c.bytes.len() as u32;
        c.bytes.as_ptr()
    })
}

/// The blob's header, 7 values: its format version, the board (major, minor) and firmware (major,
/// minor, internal) that wrote it, and its reserved bytes; null when the handle holds none. Valid
/// until the next of these value calls.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_values(
    c: *mut ShimmerVerisenseCalibration,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(c, ptr::null(), |c| {
        let Some(b) = &c.blob else {
            return ptr::null();
        };
        c.values = vec![
            f64::from(b.format_version),
            f64::from(b.hardware.major),
            f64::from(b.hardware.minor),
            f64::from(b.firmware.major),
            f64::from(b.firmware.minor),
            f64::from(b.firmware.internal),
            f64::from(b.reserved),
        ];
        doubles(&c.values, count)
    })
}

/// How many blocks the blob holds; 0 when the handle holds none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_block_count(
    c: *mut ShimmerVerisenseCalibration,
) -> u32 {
    with(c, 0, |c| {
        c.blob.as_ref().map_or(0, |b| b.blocks.len() as u32)
    })
}

/// Block `i`, 4 values: its calibration sensor's ID, its range, its quality (0 to 3) and when it was
/// calibrated, seconds since 1970 (0 for a default the firmware seeded); null if out of range.
/// Valid until the next of these value calls.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_block_values(
    c: *mut ShimmerVerisenseCalibration,
    i: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(c, ptr::null(), |c| {
        let Some(b) = c.blob.as_ref().and_then(|b| b.blocks.get(i as usize)) else {
            return ptr::null();
        };
        c.values = vec![
            f64::from(b.sensor_id),
            f64::from(b.range),
            f64::from(b.quality),
            b.time_s as f64,
        ];
        doubles(&c.values, count)
    })
}

/// Block `i`'s data, `len` bytes (an inertial sensor's 60); null if out of range or empty.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_block_data(
    c: *mut ShimmerVerisenseCalibration,
    i: u32,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        match c.blob.as_ref().and_then(|b| b.blocks.get(i as usize)) {
            Some(b) if !b.data.is_empty() => {
                *len = b.data.len() as u32;
                b.data.as_ptr()
            }
            _ => ptr::null(),
        }
    })
}

/// A calibration sensor's calibration at a range, as the firmware finds it (the first block for
/// them whose data is an inertial sensor's), 15 values: the bias (3), the sensitivity (3) and the
/// alignment (9, row by row), each the float32 the blob holds; null where the blob has none. Valid
/// until the next of these value calls.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_imu(
    c: *mut ShimmerVerisenseCalibration,
    sensor_id: u32,
    range: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    let (Ok(sensor_id), Ok(range)) = (u16::try_from(sensor_id), u8::try_from(range)) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| {
        let Some(imu) = c.blob.as_ref().and_then(|b| b.imu(sensor_id, range)) else {
            return ptr::null();
        };
        c.values = imu
            .bias
            .iter()
            .chain(&imu.sensitivity)
            .chain(imu.alignment.iter().flatten())
            .map(|&v| f64::from(v))
            .collect();
        doubles(&c.values, count)
    })
}

/// The CRC-16/CCITT of a blob's bytes, all of them: the calibration's version, which each payload
/// the device logs carries. SHIMMER_ERROR_ARGUMENT for a null pointer with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_calibration_crc(
    data: *const u8,
    len: u32,
) -> i32 {
    match bytes(data, len) {
        Some(data) => i32::from(calibration::crc(data)),
        None => SHIMMER_ERROR_ARGUMENT,
    }
}

/// How many calibration sensors a board's blob holds, by its generation; 0 for numbers past their
/// fields.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_sensor_count(
    hardware_major: u32,
    hardware_minor: u32,
) -> u32 {
    hardware_version(hardware_major, hardware_minor)
        .map_or(0, |h| calibration::calibration_sensors(h).len() as u32)
}

/// Its calibration sensor `i`'s ID, in the blob's order; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_sensor(
    hardware_major: u32,
    hardware_minor: u32,
    i: u32,
) -> i32 {
    hardware_version(hardware_major, hardware_minor)
        .and_then(|h| calibration::calibration_sensors(h).get(i as usize).copied())
        .map_or(-1, i32::from)
}

/// 1 if this firmware has the blob (from v2.00.004), 0 if not; SHIMMER_ERROR_ARGUMENT for numbers
/// past their fields.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_firmware_has_blob(
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
) -> i32 {
    match firmware_version(firmware_major, firmware_minor, firmware_internal) {
        Some(f) => i32::from(calibration::firmware_has_blob(f)),
        None => SHIMMER_ERROR_ARGUMENT,
    }
}

/// A Verisense board's version from the host's numbers; None past their fields.
fn hardware_version(major: u32, minor: u32) -> Option<HardwareVersion> {
    Some(HardwareVersion {
        major: u8::try_from(major).ok()?,
        minor: u8::try_from(minor).ok()?,
    })
}

/// A Verisense firmware's version from the host's numbers; None past their fields.
fn firmware_version(major: u32, minor: u32, internal: u32) -> Option<FirmwareVersion> {
    Some(FirmwareVersion {
        major: u8::try_from(major).ok()?,
        minor: u8::try_from(minor).ok()?,
        internal: u16::try_from(internal).ok()?,
    })
}

/// The blob a calibration handle holds, a copy; None for a null handle or one holding none.
fn blob_of(c: *mut ShimmerVerisenseCalibration) -> Option<CalibrationBlob> {
    with(c, None, |c| c.blob.clone())
}

/// Calibrates the stream's inertial sensors' samples from its next block on with the blob `c`
/// holds (a copy): each sensor with the blob's block at the range it is at, and with its default
/// where the blob has none. Null, or a handle holding no blob, goes back to the defaults.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_stream_set_calibration(
    s: *mut ShimmerVerisenseStream,
    c: *mut ShimmerVerisenseCalibration,
) -> i32 {
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let blob = blob_of(c);
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        s.state.set_calibration(blob);
        SHIMMER_OK
    })
}

/// As `verisense_stream_set_calibration`, for the files read from now on, and read again by
/// `verisense_files_recover_rtc`. Which blob a file was recorded against (its payloads' calibration
/// CRC) is the host's to match.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_set_calibration(
    f: *mut ShimmerVerisenseFiles,
    c: *mut ShimmerVerisenseCalibration,
) -> i32 {
    if f.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let blob = blob_of(c);
    with(f, SHIMMER_ERROR_INTERNAL, |f| {
        f.calibration = blob;
        SHIMMER_OK
    })
}
