//! What a host does around a Verisense, named by the library.

use crate::ffi::*;

// --- A Verisense host's utilities (ABI 23) -------------------------------------------------------
//
// What a host does around a Verisense, named by the library so that every host does it the same
// (`verisense::identity`, `verisense::file_names`, `payloads::charger_status_text`): finding a
// unit by its advertised name, pairing, and naming what it syncs. Those that give text keep it on
// a messages handle (`verisense_new`), valid until its next such call, and say why the library
// refused in `verisense_refusal`, which is empty after every other such call.

/// ABI 23: the folders under a sensor's: its synced binary files, its calibration CSV files, and
/// the calibration blobs read from it (`file_names`).
pub const SHIMMER_VERISENSE_BINARY_FILES_FOLDER: &str = file_names::BINARY_FILES;
pub const SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER: &str = file_names::CALIBRATION_PARAMETERS;
pub const SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER: &str = file_names::SENSOR_CALIBRATION;

/// For the utilities that give text: the text, or why the library refused (NULL either way where
/// it has none, an argument out of range included).
fn verisense_text(
    m: *mut ShimmerVerisenseMessages,
    f: impl FnOnce() -> Option<Result<String, String>>,
) -> *const c_char {
    with(m, ptr::null(), |m| {
        m.refusal = CString::default();
        match f() {
            Some(Ok(text)) => {
                m.text = c_string(&text);
                m.text.as_ptr()
            }
            Some(Err(why)) => {
                m.refusal = c_string(&why);
                ptr::null()
            }
            None => ptr::null(),
        }
    })
}

/// The six-digit PIN a Verisense with no passkey set pairs with, from its ID
/// (`identity::pairing_pin`): its 2nd, 4th and 6th hex digits each modulo 10, then its last two as
/// a number in three digits. Trimmed, a leading `Verisense-` dropped; null, `verisense_refusal`
/// saying why, unless at least 8 hex digits are left.
///
/// # Safety
/// `unique_id` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_pairing_pin(
    m: *mut ShimmerVerisenseMessages,
    unique_id: *const c_char,
) -> *const c_char {
    let id = host_str(unique_id);
    verisense_text(m, || Some(identity::pairing_pin(id?)))
}

/// The fixed passkey a passkey ID stands for (`identity::default_passkey_for_id`): "123456" for
/// "01"; null for any other, which has none to write. It lasts as long as the library.
///
/// # Safety
/// `passkey_id` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_default_passkey(
    passkey_id: *const c_char,
) -> *const c_char {
    let Some(id) = host_str(passkey_id) else {
        return ptr::null();
    };
    identity::default_passkey_for_id(id).map_or(ptr::null(), leaked_c_str)
}

/// A `'static` string as a NUL-terminated one that lasts as long as the library, made once each.
pub(crate) fn leaked_c_str(text: &'static str) -> *const c_char {
    static MADE: OnceLock<std::sync::Mutex<HashMap<&'static str, &'static CStr>>> = OnceLock::new();
    let mut made = MADE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    made.entry(text)
        .or_insert_with(|| Box::leak(c_string(text).into_boxed_c_str()))
        .as_ptr()
}

/// Part `part` of an advertised name, `<prefix>-<passkey ID>-<ID>` (`AdvertisedName::parse`): 0
/// the prefix, dashes and all, 1 the passkey ID, 2 the ID. Null for a name that is not one (fewer
/// than three parts, or one empty: a name without a passkey ID is not split), and for a part out
/// of range.
///
/// # Safety
/// `name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_advertised_name_part(
    m: *mut ShimmerVerisenseMessages,
    name: *const c_char,
    part: u32,
) -> *const c_char {
    let name = host_str(name);
    verisense_text(m, || {
        let parsed = AdvertisedName::parse(name?)?;
        Some(Ok(match part {
            0 => parsed.prefix,
            1 => parsed.passkey_id,
            2 => parsed.unique_id,
            _ => return None,
        }))
    })
}

/// The advertised name of its parts, each trimmed, joined by dashes (`AdvertisedName::build`);
/// null where any part is empty.
///
/// # Safety
/// Each string must be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_build_advertised_name(
    m: *mut ShimmerVerisenseMessages,
    prefix: *const c_char,
    passkey_id: *const c_char,
    unique_id: *const c_char,
) -> *const c_char {
    let parts = (host_str(prefix), host_str(passkey_id), host_str(unique_id));
    verisense_text(m, || {
        let name = AdvertisedName {
            prefix: parts.0?.to_string(),
            passkey_id: parts.1?.to_string(),
            unique_id: parts.2?.to_string(),
        };
        name.build().map(Ok)
    })
}

/// The four-hex-digit MAC ID at the end of an advertised name, in upper case
/// (`identity::mac_id_from_name`); null where its last part has fewer than four hex digits.
///
/// # Safety
/// `name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_mac_id_from_name(
    m: *mut ShimmerVerisenseMessages,
    name: *const c_char,
) -> *const c_char {
    let name = host_str(name);
    verisense_text(m, || identity::mac_id_from_name(name?).map(Ok))
}

/// The tag a host puts in a device's file names: the last four hex digits anywhere in an ID or a
/// name, in upper case (`identity::device_file_tag`); empty where it holds fewer than four.
///
/// # Safety
/// `id_or_name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_device_file_tag(
    m: *mut ShimmerVerisenseMessages,
    id_or_name: *const c_char,
) -> *const c_char {
    let id = host_str(id_or_name);
    verisense_text(m, || Some(Ok(identity::device_file_tag(id?))))
}

/// A synced binary file's name, `yyMMdd_HHmmss_00000.bin` (`file_names::upload_binary_file_name`):
/// when it was synced, in ms since 1970, written as UTC (pass the device's clock to name it by
/// local time), and its first payload's index. Null for an index over 65535.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_binary_file_name(
    m: *mut ShimmerVerisenseMessages,
    upload_time_ms: i64,
    first_payload_index: u32,
) -> *const c_char {
    verisense_text(m, || {
        let index = u16::try_from(first_payload_index).ok()?;
        Some(Ok(file_names::upload_binary_file_name(upload_time_ms, index)))
    })
}

/// A calibration blob's name, `yyMMdd_HHmmss_XXXX.calib` (`file_names::calibration_file_name`):
/// when it was read, and its CRC (`verisense_calibration_crc`). Null for a CRC over 65535.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_calibration_file_name(
    m: *mut ShimmerVerisenseMessages,
    read_time_ms: i64,
    calibration_crc: u32,
) -> *const c_char {
    verisense_text(m, || {
        let crc = u16::try_from(calibration_crc).ok()?;
        Some(Ok(file_names::calibration_file_name(read_time_ms, crc)))
    })
}

/// A parsed CSV file's name, `yyMMdd_HHmmss_<source>_00000.csv` (`file_names::parsed_csv_file_name`):
/// when its data starts, what it holds, trimmed, and its first payload's index. Null for an index
/// over 65535, and, `verisense_refusal` saying why, for an empty source.
///
/// # Safety
/// `data_source` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_parsed_csv_file_name(
    m: *mut ShimmerVerisenseMessages,
    start_time_ms: i64,
    data_source: *const c_char,
    first_payload_index: u32,
) -> *const c_char {
    let source = host_str(data_source);
    verisense_text(m, || {
        let index = u16::try_from(first_payload_index).ok()?;
        Some(file_names::parsed_csv_file_name(start_time_ms, source?, index))
    })
}

/// Folder `i` of the three a sensor's files go in (`file_names::sensor_folder_segments`): 0 the
/// trial's ID, 1 the participant's, 2 the sensor's, each trimmed. Null for `i` out of range, and,
/// `verisense_refusal` saying why, where any is empty, `.` or `..`, or holds a slash or a
/// backslash.
///
/// # Safety
/// Each string must be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_sensor_folder(
    m: *mut ShimmerVerisenseMessages,
    trial_id: *const c_char,
    participant_id: *const c_char,
    sensor_unique_id: *const c_char,
    i: u32,
) -> *const c_char {
    let ids = (
        host_str(trial_id),
        host_str(participant_id),
        host_str(sensor_unique_id),
    );
    verisense_text(m, || {
        match file_names::sensor_folder_segments(ids.0?, ids.1?, ids.2?) {
            Ok(folders) => folders.get(i as usize).cloned().map(Ok),
            Err(why) => Some(Err(why)),
        }
    })
}

/// A file's name as its duplicate `n` (`file_names::apply_duplicate_suffix`): ` (n)` before its
/// extension. Null, `verisense_refusal` saying why, for `n` under 2.
///
/// # Safety
/// `file_name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_duplicate_file_name(
    m: *mut ShimmerVerisenseMessages,
    file_name: *const c_char,
    duplicate_index: u32,
) -> *const c_char {
    let name = host_str(file_name);
    verisense_text(m, || {
        Some(file_names::apply_duplicate_suffix(name?, duplicate_index))
    })
}

/// The first of `file_name`, then its duplicates from ` (2)` up, that none of the names already
/// there is (`file_names::next_available_duplicate_file_name`). `existing` holds those names, each
/// UTF-8 and ended by a NUL, one after another, `len` bytes in all (null for none). Null for a
/// null `file_name`, or names that are not UTF-8 or whose last is not ended.
///
/// # Safety
/// `file_name` must be null or a NUL-terminated string; `existing` must point at `len` readable
/// bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_next_available_file_name(
    m: *mut ShimmerVerisenseMessages,
    file_name: *const c_char,
    existing: *const u8,
    len: u32,
) -> *const c_char {
    let name = host_str(file_name);
    let existing = bytes(existing, len);
    verisense_text(m, || {
        let existing = existing?;
        let names = match existing.split_last() {
            None => Vec::new(),
            Some((0, names)) => names
                .split(|&b| b == 0)
                .map(|n| std::str::from_utf8(n).ok())
                .collect::<Option<Vec<&str>>>()?,
            Some(_) => return None,
        };
        Some(Ok(file_names::next_available_duplicate_file_name(name?, &names)))
    })
}

/// What a charger's status value (bits 1-3 of the status's charger byte) means on the charger of
/// the board with this hardware version and internal version (`payloads::charger_status_text`): 7
/// "Not read yet" on every board; a value its chip does not give, or any but 7 on a board whose
/// chip is not known, "Unknown". Null for a major, minor or value over 255 or an internal version
/// over 65535. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_charger_status_text(
    hardware_major: u32,
    hardware_minor: u32,
    hardware_internal: u32,
    status_value: u32,
) -> *const c_char {
    let (Ok(major), Ok(minor), Ok(internal), Ok(value)) = (
        u8::try_from(hardware_major),
        u8::try_from(hardware_minor),
        u16::try_from(hardware_internal),
        u8::try_from(status_value),
    ) else {
        return ptr::null();
    };
    let chip = payloads::charger_chip(HardwareVersion { major, minor }, internal);
    leaked_c_str(payloads::charger_status_text(chip, value))
}

/// A Verisense firmware version as text, `major.minor.internal`, each unpadded (`2.1.3`), as
/// `FirmwareVersion` writes it. Null for a major or minor over 255 or an internal over 65535.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_firmware_version_text(
    m: *mut ShimmerVerisenseMessages,
    major: u32,
    minor: u32,
    internal: u32,
) -> *const c_char {
    verisense_text(m, || {
        let version = FirmwareVersion {
            major: u8::try_from(major).ok()?,
            minor: u8::try_from(minor).ok()?,
            internal: u16::try_from(internal).ok()?,
        };
        Some(Ok(version.to_string()))
    })
}
