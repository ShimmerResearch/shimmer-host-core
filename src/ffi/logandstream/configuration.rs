//! A configuration under edit, whose bytes a protocol then writes.

use crate::ffi::*;

// --- Configurations under edit (ABI 7) ---------------------------------------------------------
//
// A configuration handle edits a device's configuration bytes as the Java driver changes them
// (`configure::Configuration`): settings by name, sensors on and off with the driver's rules, the
// sampling rate. Nothing reaches the device until the host writes the bytes
// (`shimmer_host_core_logandstream_write_configuration`). The settings and their options can change with an
// edit (a rate's options follow the low-power mode): read them by index after the edit.

/// The configuration a connected device holds, as its handshake read it, to edit; null before the
/// handshake has read it. Free it with `shimmer_host_core_logandstream_config_free`; it does not depend on
/// the protocol afterwards.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_new_from_device(
    p: *mut ShimmerLogAndStream,
) -> *mut ShimmerLogAndStreamConfiguration {
    with(p, ptr::null_mut(), |p| {
        Configuration::of(p.protocol.model())
            .map_or(ptr::null_mut(), ShimmerLogAndStreamConfiguration::new)
    })
}

/// The settings a connected Shimmer3 before LogAndStream v0.5.4 holds, which has no configuration
/// memory, as its handshake read them by their own commands, in the configuration's layout, to
/// edit and write with `shimmer_host_core_logandstream_configure`: only the settings and sensors a command
/// carries are offered. Null before the handshake has read them, and on a release with
/// configuration memory (`config_new_from_device` is its configuration). Free it with
/// `shimmer_host_core_logandstream_config_free`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_new_from_older_device(
    p: *mut ShimmerLogAndStream,
) -> *mut ShimmerLogAndStreamConfiguration {
    with(p, ptr::null_mut(), |p| {
        Configuration::of_older(p.protocol.model())
            .map_or(ptr::null_mut(), ShimmerLogAndStreamConfiguration::new)
    })
}

/// Configuration bytes read some other way (a docked device's, a file's), from a LogAndStream
/// device with this hardware version, firmware version and expansion board (as
/// `shimmer_host_core_logandstream_device` gives them), to edit; null for bytes too short to be a
/// configuration, or hardware or firmware the library does not support.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_new(
    hardware: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
    board_id: u32,
    board_revision: u32,
    board_special: u32,
    data: *const u8,
    len: u32,
) -> *mut ShimmerLogAndStreamConfiguration {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    let small = |v: u32| u8::try_from(v).ok();
    let (Some(hardware), Ok(major), Some(minor), Some(internal)) = (
        small(hardware),
        u16::try_from(firmware_major),
        small(firmware_minor),
        small(firmware_internal),
    ) else {
        return ptr::null_mut();
    };
    let (Some(id), Some(revision), Some(special)) =
        (small(board_id), small(board_revision), small(board_special))
    else {
        return ptr::null_mut();
    };
    catch_unwind(|| {
        Configuration::for_device(
            hardware,
            (major, minor, internal),
            [id, revision, special],
            bytes,
        )
    })
    .ok()
    .flatten()
    .map_or(ptr::null_mut(), ShimmerLogAndStreamConfiguration::new)
}

/// Frees a configuration handle; null is ignored.
///
/// # Safety
/// `c` must be null or a handle from `shimmer_host_core_logandstream_config_new*`, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_free(
    c: *mut ShimmerLogAndStreamConfiguration,
) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// The bytes as edited so far, `len` of them, to write with `write_configuration`; valid until
/// the next edit or the handle is freed.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_bytes(
    c: *mut ShimmerLogAndStreamConfiguration,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        *len = c.config.bytes().len() as u32;
        c.config.bytes().as_ptr()
    })
}

/// The sampling rate the bytes hold, in Hz.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_sampling_rate(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> f64 {
    with(c, f64::NAN, |c| c.config.sampling_rate())
}

/// Sets the sampling rate as the Java driver does: corrected to one the device's clock divides
/// to, and every sensor's own rate re-derived from it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_set_sampling_rate(
    c: *mut ShimmerLogAndStreamConfiguration,
    rate_hz: f64,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.config.set_sampling_rate(rate_hz);
        SHIMMER_OK
    })
}

/// How many settings this configuration has (those its hardware, firmware and board carry).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_setting_count(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> u32 {
    with(c, 0, |c| c.config.settings().len() as u32)
}

/// Setting `i`'s name (e.g. "gyro_range"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_setting_key(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.key),
            None => ptr::null(),
        }
    })
}

/// Setting `i`'s label, as the Java driver names it; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_setting_label(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.label),
            None => ptr::null(),
        }
    })
}

/// 1 if setting `i` is text (a name: `get_text`, `set_text`), 0 if a number; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_setting_is_text(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> i32 {
    with(c, -1, |c| {
        c.config
            .settings()
            .get(i as usize)
            .map_or(-1, |s| i32::from(s.text))
    })
}

/// Why setting `i` can be read but not set; null if it can be set, or is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_setting_read_only(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c
            .config
            .settings()
            .get(i as usize)
            .and_then(|s| s.read_only)
        {
            Some(why) => c.name(why),
            None => ptr::null(),
        }
    })
}

/// How many values setting `i` takes, where it is a choice; 0 for a number or text, or out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_setting_option_count(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> u32 {
    with(c, 0, |c| {
        c.config
            .settings()
            .get(i as usize)
            .map_or(0, |s| s.options.len() as u32)
    })
}

/// Option `j` of setting `i`: its value; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_setting_option_value(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
    j: u32,
) -> i64 {
    with(c, 0, |c| {
        c.config
            .settings()
            .get(i as usize)
            .and_then(|s| s.options.get(j as usize))
            .map_or(0, |o| o.0)
    })
}

/// Option `j` of setting `i`: its label, as the Java driver's; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_setting_option_label(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
    j: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        let settings = c.config.settings();
        match settings
            .get(i as usize)
            .and_then(|s| s.options.get(j as usize))
        {
            Some(o) => c.name(o.1),
            None => ptr::null(),
        }
    })
}

/// A number setting's value into `value`: an option's value, or the number itself. Refused for a
/// setting this configuration does not have, or a text one.
///
/// # Safety
/// `key` must be a NUL-terminated string; `value` must point at a writable i64.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_get(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
    value: *mut i64,
) -> i32 {
    let (Some(key), Some(value)) = (host_str(key), value.as_mut()) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| match c.config.get(key) {
        Some(v) => {
            *value = v;
            c.outcome(Ok(()))
        }
        None => c.outcome(Err(format!("no number setting {}", key))),
    })
}

/// Sets a number setting as the Java driver sets it. Refused for a setting this configuration
/// does not have, one that is read-only, or a value it does not take.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_set(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
    value: i64,
) -> i32 {
    let Some(key) = host_str(key) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set(key, value);
        c.outcome(result)
    })
}

/// A text setting's value, UTF-8; null for a setting this configuration does not have, or a
/// number one. Valid until the next call to this function.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_get_text(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
) -> *const c_char {
    let Some(key) = host_str(key) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| match c.config.get_text(key) {
        Some(text) => {
            c.text = c_string(&text);
            c.text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// ABI 45: what a text setting becomes when it is set empty, UTF-8, for a host to show as its
/// placeholder: device_name "Shimmer_" and the last four hex digits of the MAC address the bytes
/// hold, trial_name "DefaultTrial", as the Java driver names them. Null for a setting this
/// configuration does not have, or a number one. Valid until the next call to this function.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_default_text(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
) -> *const c_char {
    let Some(key) = host_str(key) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| match c.config.default_text(key) {
        Some(text) => {
            c.default_text = c_string(&text);
            c.default_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// ABI 45: 1 if the bytes were never written (the first six are 0xFF, as an erased configuration
/// memory reads), else 0. SHIMMER_ERROR_ARGUMENT for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_blank(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| i32::from(c.config.blank()))
}

/// Sets a text setting (UTF-8) as the Java driver sets it. Refused as `set` is.
///
/// # Safety
/// `key` and `text` must be NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_set_text(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
    text: *const c_char,
) -> i32 {
    let (Some(key), Some(text)) = (host_str(key), host_str(text)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set_text(key, text);
        c.outcome(result)
    })
}

/// How many sensors this configuration's device can turn on.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_sensor_count(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> u32 {
    with(c, 0, |c| c.config.sensors().len() as u32)
}

/// Sensor `i`'s name (e.g. "gyro", "ecg"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_sensor_key(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.sensors().get(i as usize) {
            Some(&key) => c.name(key),
            None => ptr::null(),
        }
    })
}

/// 1 if the sensor is on, 0 if off; -1 if the device has no such sensor.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_sensor_enabled(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
) -> i32 {
    let Some(key) = host_str(key) else {
        return -1;
    };
    with(c, -1, |c| {
        c.config.sensor_enabled(key).map_or(-1, i32::from)
    })
}

/// Turns a sensor on (`on` 1) or off (0) with the Java driver's rules: what else that changes (a
/// conflicting sensor turned off, the expansion power) is in the notes (`config_note_count`,
/// `config_note`). Refused for a sensor the device does not have.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_set_sensor_enabled(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
    on: i32,
) -> i32 {
    let Some(key) = host_str(key) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.notes.clear();
        match c.config.set_sensor_enabled(key, on != 0) {
            Ok(notes) => {
                c.notes = notes.iter().map(|n| c_string(n)).collect();
                c.outcome(Ok(()))
            }
            Err(why) => c.outcome(Err(why)),
        }
    })
}

/// How many notes the last sensor change made.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_note_count(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> u32 {
    with(c, 0, |c| c.notes.len() as u32)
}

/// Note `i` of the last sensor change; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_note(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        c.notes.get(i as usize).map_or(ptr::null(), |n| n.as_ptr())
    })
}

/// How many problems the bytes as they stand have (sensors on that conflict, a sensor on the
/// board lacks, an IMU slower than the sampling rate); each is then `config_problem`, until the
/// next call to this function.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_problem_count(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> u32 {
    with(c, 0, |c| {
        c.problems = c.config.problems().iter().map(|p| c_string(p)).collect();
        c.problems.len() as u32
    })
}

/// Problem `i`, as `config_problem_count` last found them; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_problem(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        c.problems
            .get(i as usize)
            .map_or(ptr::null(), |p| p.as_ptr())
    })
}

/// Why sensor `key` cannot be turned on: the board does not carry it (the boards that do, and this
/// one, are named), the hardware has no such part, or this firmware release has no command that
/// writes it; null when it can be turned on, which includes a sensor that conflicts with one that
/// is on (turning it on turns the other off). A key the library has no sensor of gets its own
/// reason. Valid until the next call to this function on the handle.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_sensor_unavailable(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
) -> *const c_char {
    let Some(key) = host_str(key) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| match c.config.sensor_unavailable(key) {
        Some(why) => {
            c.reason = c_string(&why);
            c.reason.as_ptr()
        }
        None => ptr::null(),
    })
}

/// How many ExG modes this device has (ECG, EMG, test signal and so on, in a picker's order); 0
/// for a device without ExG.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_exg_mode_count(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> u32 {
    with(c, 0, |c| c.config.exg_modes().len() as u32)
}

/// ExG mode `i`'s label ("ECG", "EMG", "Test signal"...); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_exg_mode_label(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.exg_modes().get(i as usize) {
            Some(&(_, label)) => c.name(label),
            None => ptr::null(),
        }
    })
}

/// ExG mode `i`'s sensor key (the one `config_set_sensor_enabled` takes); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_exg_mode_sensor(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.exg_modes().get(i as usize) {
            Some(&(key, _)) => c.name(key),
            None => ptr::null(),
        }
    })
}

/// The ExG mode the chips are in: its index, or -1 for none (and for a device without ExG).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_exg_mode(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> i32 {
    with(c, -1, |c| c.config.exg_mode().map_or(-1, |i| i as i32))
}

/// Puts the ExG chips in mode `i`, or off for -1: the mode's registers and the resolution's enable
/// bits as the Java driver sets them when the mode's sensor is turned on, the other ExG modes
/// turned off with it, so two are never on together. What else it changed is in the notes
/// (`config_note_count`). Refused for an index the device does not have.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_set_exg_mode(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: i32,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let mode = match i {
        -1 => None,
        i if i >= 0 => Some(i as usize),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.notes.clear();
        match c.config.set_exg_mode(mode) {
            Ok(notes) => {
                c.notes = notes.iter().map(|n| c_string(n)).collect();
                c.outcome(Ok(()))
            }
            Err(why) => c.outcome(Err(why)),
        }
    })
}

/// ABI 47. Replaces ExG chip `chip`'s (0 or 1) ten register bytes, configuration bytes 10-19 and
/// then 20-29, with the `len` bytes at `data`, as a host sets a bank it edits by hand. Only those
/// bytes change: the mode the chips are in, the sensors and the ExG settings then read what the
/// bank holds, and the handle keeps all it knows of the device it was read from (its calibrations,
/// the button mode it was read in). A host that makes a new handle from the edit's bytes instead
/// loses both. Refused for another chip, or for anything but ten bytes.
///
/// # Safety
/// `data` must point at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_set_exg_registers(
    c: *mut ShimmerLogAndStreamConfiguration,
    chip: u32,
    data: *const u8,
    len: u32,
) -> i32 {
    if c.is_null() || data.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let Some(registers) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set_exg_registers(chip as usize, registers);
        c.outcome(result)
    })
}

// --- The unit's calibrations, given by the host (ABI 49, DEV-1801) ------------------------------
//
// A unit read through a dock or its USB port gives its configuration and no calibration dump. Its
// calibrations are in the file it keeps on its SD card, /Calibration/calib_<MAC>, a calibration
// dump byte for byte. The host reads it and gives it to the configuration, may type a calibration
// for any range, and after a docked configuration write writes the dump the configuration gives
// back to that file. The library touches no file system.

/// ABI 49. Takes the unit's calibrations from a calibration dump the host read: the bytes of its
/// SD card's /Calibration/calib_<MAC>, or a GET_CALIB_DUMP reply (`calibration_dump`). Each
/// record for a sensor and range the device has replaces what the configuration held for it, so
/// a range change then writes the unit's own calibration for the new range. A blank or short
/// record, one for a sensor or range the device does not have, and one for a range a calibration
/// was typed for (`config_set_calibration_for_range`) are passed over; one for a sensor or range
/// the device does not have is kept as it is for `config_calibration_dump`. The block for a range in
/// use takes the file's record where the two differ, as the unit sets it from the file at
/// undock; no other byte changes. Gives how many records it took: 0 for bytes that are not this
/// kind of device's dump, which change nothing and leave no dump to write back.
/// SHIMMER_ERROR_ARGUMENT for a null handle, or null data with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_apply_calibration_dump(
    c: *mut ShimmerLogAndStreamConfiguration,
    data: *const u8,
    len: u32,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let Some(dump) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let taken = c.config.apply_calibration_dump(dump);
        i32::try_from(taken).unwrap_or(i32::MAX)
    })
}

/// ABI 49. Sets the unit's calibration for a sensor (its calibration dump sensor ID) at any of
/// its ranges, as a person types one: its offset (3 values), sensitivity (3) and alignment (9, by
/// rows), as `write_calibration` takes them, dated `calib_time_ms` (milliseconds since 1970, by
/// the host's clock). For the range in use the sensor's calibration block takes it; for another
/// range no byte changes, and a later change to that range writes it. A dump given later leaves it
/// as typed. A Shimmer3 LSM303DLHC's mag block holds the calibration of the mag range set, as the
/// firmware files it. SHIMMER_OK, or SHIMMER_ERROR_REFUSED (`config_message` says why) for a
/// sensor or range the device has no calibration for, a value that is not a number, or a time
/// before 1970.
///
/// # Safety
/// `offset` and `sensitivity` must each point at 3 readable doubles, `alignment` at 9; they need
/// not be aligned.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_set_calibration_for_range(
    c: *mut ShimmerLogAndStreamConfiguration,
    sensor_id: u32,
    range: u32,
    offset: *const f64,
    sensitivity: *const f64,
    alignment: *const f64,
    calib_time_ms: i64,
) -> i32 {
    if c.is_null() || offset.is_null() || sensitivity.is_null() || alignment.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let offset: [f64; 3] = ptr::read_unaligned(offset as *const [f64; 3]);
    let sensitivity: [f64; 3] = ptr::read_unaligned(sensitivity as *const [f64; 3]);
    let a: [f64; 9] = ptr::read_unaligned(alignment as *const [f64; 9]);
    let alignment = [[a[0], a[1], a[2]], [a[3], a[4], a[5]], [a[6], a[7], a[8]]];
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = match (u16::try_from(sensor_id), u8::try_from(range)) {
            (Ok(sensor_id), Ok(range)) => c.config.set_calibration_for_range(
                sensor_id,
                range,
                offset,
                sensitivity,
                alignment,
                calib_time_ms,
            ),
            _ => Err(format!(
                "the device has no calibration for sensor {} at range {}",
                sensor_id, range
            )),
        };
        c.outcome(result)
    })
}

/// ABI 49. The calibration dump to write to the unit's SD card as /Calibration/calib_<MAC> after
/// a docked configuration write, `len` bytes, as `calibration_dump` gives a connection's: every
/// sensor and range the device has, as the configuration now holds it, and the given dump's
/// records for any other, unchanged. Null (and `len` 0) until a
/// dump has been given (`config_apply_calibration_dump`): with no file on the card the unit
/// writes one from its own dump at undock, and one written in its place would replace its
/// records. Valid until the next call of this function, or the handle is freed.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_calibration_dump(
    c: *mut ShimmerLogAndStreamConfiguration,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| match c.config.calibration_dump() {
        Some(dump) => {
            c.calibration_dump = dump.bytes();
            *len = c.calibration_dump.len() as u32;
            c.calibration_dump.as_ptr()
        }
        None => ptr::null(),
    })
}

/// How many rows of rates there are: each enabled sensor that has a rate of its own, the gyroscope,
/// the wide-range accelerometer and the magnetometer, against the sampling rate.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_rate_row_count(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> u32 {
    with(c, 0, |c| c.config.rate_rows().len() as u32)
}

/// Rate row `i`: the sensor's key ("gyro", "accel_wr", "mag", valid for the life of the handle), its
/// rate in hertz, and whether it takes a sample at least as often as the stream's (1) or not (0,
/// which `config_problem` also reports). SHIMMER_ERROR_ARGUMENT for a null pointer or an `i` out of
/// range.
///
/// # Safety
/// `sensor`, `hz` and `covers` must point at writable storage.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_rate_row(
    c: *mut ShimmerLogAndStreamConfiguration,
    i: u32,
    sensor: *mut *const c_char,
    hz: *mut f64,
    covers: *mut i32,
) -> i32 {
    if c.is_null() || sensor.is_null() || hz.is_null() || covers.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        match c.config.rate_rows().get(i as usize) {
            Some(row) => {
                // SAFETY: the safety contract guarantees writable storage, without alignment.
                unsafe {
                    ptr::write_unaligned(sensor, c.name(row.sensor));
                    ptr::write_unaligned(hz, row.hz);
                    ptr::write_unaligned(covers, i32::from(row.covers));
                }
                SHIMMER_OK
            }
            None => SHIMMER_ERROR_ARGUMENT,
        }
    })
}

/// Why the setting `key` is held or hidden on this configuration; null when it is free. The event
/// channel's settings (button_mode, log_triggers, ttl_input) until the device has said its firmware
/// has the channel, the audio settings (audio_mode, sound_level) on a Shimmer3, which has no
/// microphone, and on a Shimmer3R until the device has said its firmware records audio, and "tcxo",
/// which is no setting here, always: the firmware clears it on every write. The text is the
/// library's, for the life of the handle.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_config_setting_gate(
    c: *mut ShimmerLogAndStreamConfiguration,
    key: *const c_char,
) -> *const c_char {
    let Some(key) = host_str(key) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| match c.config.setting_gate(key) {
        Some(why) => c.name(why),
        None => ptr::null(),
    })
}

/// Why the last change was refused (SHIMMER_ERROR_REFUSED); empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_message(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> *const c_char {
    with(c, ptr::null(), |c| c.message.as_ptr())
}
