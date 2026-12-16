//! A Verisense's operational configuration under edit.

use crate::ffi::*;

// --- A Verisense's operational configuration under edit -------------------------------------------

/// A Verisense's operational configuration (the bytes the device sent), on the board and firmware
/// its production configuration gives (`hardware_major` 61-64 or 68 and `hardware_minor`, then
/// the firmware's version), to edit; padded to the second-generation layout's 92 bytes, as
/// `OperationalConfig::pad` pads it, so that every field is there. Null for a board that is not a
/// Verisense's, fewer than the 50 bytes the firmware takes, bytes that are not a configuration (the
/// first 0x5A), or a version out of range.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_new(
    hardware_major: u32,
    hardware_minor: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
    data: *const u8,
    len: u32,
) -> *mut ShimmerVerisenseConfig {
    let Some(data) = bytes(data, len) else {
        return ptr::null_mut();
    };
    let small = |v: u32| u8::try_from(v).ok();
    let (Some(major), Some(minor), Some(fw_major), Some(fw_minor), Ok(internal)) = (
        small(hardware_major),
        small(hardware_minor),
        small(firmware_major),
        small(firmware_minor),
        u16::try_from(firmware_internal),
    ) else {
        return ptr::null_mut();
    };
    let hardware = HardwareVersion { major, minor };
    let firmware = FirmwareVersion {
        major: fw_major,
        minor: fw_minor,
        internal,
    };
    catch_unwind(|| {
        let mut config = OperationalConfig::new(hardware, firmware, data)?;
        config.pad();
        Some(config)
    })
    .ok()
    .flatten()
    .map_or(ptr::null_mut(), |config| {
        Box::into_raw(Box::new(ShimmerVerisenseConfig {
            config,
            names: HashMap::new(),
            notes: Vec::new(),
            refusal: CString::default(),
            issues: Vec::new(),
            poisoned: false,
        }))
    })
}

/// Frees an operational configuration handle; null is ignored.
///
/// # Safety
/// `c` must be null or a handle from `shimmer_host_core_verisense_config_new`, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_free(
    c: *mut ShimmerVerisenseConfig,
) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// The bytes as edited so far, `len` of them, to write with the WRITE_OPERATIONAL_CONFIG request;
/// valid until the next edit or the handle is freed.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_bytes(
    c: *mut ShimmerVerisenseConfig,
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

/// How many settings this configuration has (those its board and firmware offer). Every one is a
/// number, and can be set.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_count(
    c: *mut ShimmerVerisenseConfig,
) -> u32 {
    with(c, 0, |c| c.config.settings().len() as u32)
}

/// Setting `i`'s name (e.g. "accel1_rate"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_key(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.key),
            None => ptr::null(),
        }
    })
}

/// Setting `i`'s label, for display; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_label(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.label),
            None => ptr::null(),
        }
    })
}

/// How many values setting `i` takes, where it is a choice; 0 for a number, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_option_count(
    c: *mut ShimmerVerisenseConfig,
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
pub extern "C" fn shimmer_host_core_verisense_config_setting_option_value(
    c: *mut ShimmerVerisenseConfig,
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

/// Option `j` of setting `i`: its label, worded as the firmware's documentation words it; null if
/// out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_setting_option_label(
    c: *mut ShimmerVerisenseConfig,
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

/// A setting's value into `value`: the code or number its field holds. Refused for a setting this
/// configuration does not have.
///
/// # Safety
/// `key` must be a NUL-terminated string; `value` must point at a writable i64.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_get(
    c: *mut ShimmerVerisenseConfig,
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
            c.refusal = CString::default();
            SHIMMER_OK
        }
        None => {
            c.refusal = c_string(&format!("no setting {}", key));
            SHIMMER_ERROR_REFUSED
        }
    })
}

/// Writes a setting into its field alone (`OperationalConfig::set`): a value past the field's
/// limits is held to them; then Bluetooth and USB are kept as the firmware keeps them, each such
/// change a note (`verisense_config_note_count`). Refused for a setting this configuration does
/// not have, or a code the firmware reserves.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_set(
    c: *mut ShimmerVerisenseConfig,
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

/// How many sensors this configuration's board can turn on.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_sensor_count(
    c: *mut ShimmerVerisenseConfig,
) -> u32 {
    with(c, 0, |c| c.config.sensors().len() as u32)
}

/// Sensor `i`'s name (e.g. "accel1", "gsr"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_sensor_key(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.sensors().get(i as usize) {
            Some(&key) => c.name(key),
            None => ptr::null(),
        }
    })
}

/// 1 if the sensor is on, 0 if off; -1 if the board has no such sensor.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_sensor_enabled(
    c: *mut ShimmerVerisenseConfig,
    key: *const c_char,
) -> i32 {
    let Some(key) = host_str(key) else {
        return -1;
    };
    with(c, -1, |c| {
        c.config.sensor_enabled(key).map_or(-1, i32::from)
    })
}

/// Turns a sensor on (`on` 1) or off (0) (`OperationalConfig::set_sensor_enabled`): its enable
/// bit, a rate for it if its rate is off, its rate off with the last sensor sharing it, and
/// Bluetooth and USB as `verisense_config_set` keeps them; what else changed is in the notes.
/// Refused for a sensor the board does not have.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_config_set_sensor_enabled(
    c: *mut ShimmerVerisenseConfig,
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
        let result = c.config.set_sensor_enabled(key, on != 0);
        c.outcome(result)
    })
}

/// How many notes the last change (`verisense_config_set` or `verisense_config_set_sensor_enabled`)
/// made, one for each other change it made; none after a refusal.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_note_count(
    c: *mut ShimmerVerisenseConfig,
) -> u32 {
    with(c, 0, |c| c.notes.len() as u32)
}

/// Note `i` of the last change; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_note(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        c.notes.get(i as usize).map_or(ptr::null(), |n| n.as_ptr())
    })
}

/// Why the last change, or read, was refused (SHIMMER_ERROR_REFUSED); empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_refusal(
    c: *mut ShimmerVerisenseConfig,
) -> *const c_char {
    with(c, ptr::null(), |c| c.refusal.as_ptr())
}

/// 1 if this board and firmware stream the PPG only while the algorithm hub runs
/// (`OperationalConfig::ppg_needs_algorithm_hub`): a Pulse+ from revision 9 on every firmware
/// released so far, where the board offers the hub (`algo_hub`, from firmware v1.04.023). 0 if not,
/// and for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(
    c: *mut ShimmerVerisenseConfig,
) -> i32 {
    with(c, 0, |c| i32::from(c.config.ppg_needs_algorithm_hub()))
}

/// How many issues the bytes as they are have that leave the algorithm hub sending nothing, or the
/// PPG empty or saturated (`OperationalConfig::algorithm_hub_issues`), found afresh by this call and
/// kept for `verisense_config_issue_key` and `verisense_config_issue`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_issue_count(
    c: *mut ShimmerVerisenseConfig,
) -> u32 {
    with(c, 0, |c| {
        c.issues = c.config.algorithm_hub_issues();
        c.issues.len() as u32
    })
}

/// Issue `i`'s key, as `verisense_config_issue_count` last found them; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_issue_key(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        let issue = c.issues.get(i as usize).copied();
        issue.map_or(ptr::null(), |issue| c.name(issue.key()))
    })
}

/// Issue `i`'s message, what it means and what to set; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_config_issue(
    c: *mut ShimmerVerisenseConfig,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        let issue = c.issues.get(i as usize).copied();
        issue.map_or(ptr::null(), |issue| c.name(issue.message()))
    })
}
