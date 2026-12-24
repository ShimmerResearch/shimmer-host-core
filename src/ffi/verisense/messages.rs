//! A Verisense's messages on one link.

use crate::ffi::*;

// --- Verisense (ABI 11) ------------------------------------------------------------------------
//
// A Verisense speaks its own protocol over BLE (`verisense`), not LogAndStream. A messages handle
// is one link's: the requests the host writes, built (`verisense_request`); the messages the
// device sends, joined from its notifications (`verisense_receive`, then `verisense_next_received`
// and its accessors); and the payloads they carry, read as named fields
// (`verisense_parse_payload`, `verisense::fields`). An operational configuration handle edits the
// device's operational configuration (`verisense::operational_config`); the host writes its bytes
// with the WRITE_OPERATIONAL_CONFIG request. Which reply answers which request, and when to give
// up waiting, are the host's.

/// One Verisense link's messages: the assembler joining what it receives and the messages joined
/// but not yet drained, the one made current, the last request built, the last payload read (its
/// records' fields: key, number, text), and why the last request or payload was refused.
pub struct ShimmerVerisenseMessages {
    assembler: MessageAssembler,
    received: VecDeque<Received>,
    current: Option<Received>,
    request: Vec<u8>,
    records: Vec<CRecord>,
    pub(crate) refusal: CString,
    /// The text the last of the host's utilities gave (ABI 23).
    pub(crate) text: CString,
    pub(crate) poisoned: bool,
}

impl Handle for ShimmerVerisenseMessages {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A Verisense's operational configuration under edit, and the strings it has returned, as a
/// `ShimmerLogAndStreamConfiguration` keeps them: the fixed names and labels, the notes the last change made,
/// why the last change was refused, and the algorithm hub's issues as `verisense_config_issue_count`
/// last found them.
pub struct ShimmerVerisenseConfig {
    pub(crate) config: OperationalConfig,
    pub(crate) names: HashMap<&'static str, CString>,
    pub(crate) notes: Vec<CString>,
    pub(crate) refusal: CString,
    pub(crate) issues: Vec<AlgorithmHubIssue>,
    pub(crate) poisoned: bool,
}

impl Handle for ShimmerVerisenseConfig {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerVerisenseConfig {
    pub(crate) fn name(&mut self, name: &'static str) -> *const c_char {
        self.names
            .entry(name)
            .or_insert_with(|| c_string(name))
            .as_ptr()
    }

    /// A change's outcome: SHIMMER_OK with its notes kept, or SHIMMER_ERROR_REFUSED with why kept
    /// for `verisense_config_refusal`.
    pub(crate) fn outcome(&mut self, result: Result<Vec<String>, String>) -> i32 {
        match result {
            Ok(notes) => {
                self.notes = notes.iter().map(|n| c_string(n)).collect();
                self.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                self.notes.clear();
                self.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    }
}

/// The request `request` names, built from the time or bytes it takes; None for no such request.
/// The BLE link's requests take the production configuration the device sent, whose firmware
/// decides: none, or bytes that are not one, leave the firmware not known.
fn verisense_request(request: i32, time_ms: i64, data: &[u8]) -> Option<Result<Vec<u8>, String>> {
    let firmware = || ProductionConfig::parse(data).ok().map(|p| p.firmware);
    Some(match request {
        SHIMMER_VERISENSE_REQUEST_READ_STATUS => Ok(message::read_status()),
        SHIMMER_VERISENSE_REQUEST_READ_STATUS2 => Ok(message::read_status2()),
        SHIMMER_VERISENSE_REQUEST_READ_PENDING_EVENTS => Ok(message::read_pending_events()),
        SHIMMER_VERISENSE_REQUEST_START_STREAMING => Ok(message::start_streaming()),
        SHIMMER_VERISENSE_REQUEST_STOP_STREAMING => Ok(message::stop_streaming()),
        SHIMMER_VERISENSE_REQUEST_WRITE_TIME => message::write_time(time_ms),
        SHIMMER_VERISENSE_REQUEST_READ_TIME => Ok(message::read_time()),
        SHIMMER_VERISENSE_REQUEST_READ_LOGGED_DATA => Ok(message::read_logged_data()),
        SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_ACK => Ok(message::write_logged_data_ack()),
        SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_NACK => Ok(message::write_logged_data_nack()),
        SHIMMER_VERISENSE_REQUEST_WRITE_PRODUCTION_CONFIG => message::write_production_config(data),
        SHIMMER_VERISENSE_REQUEST_READ_PRODUCTION_CONFIG => Ok(message::read_production_config()),
        SHIMMER_VERISENSE_REQUEST_READ_OPERATIONAL_CONFIG => Ok(message::read_operational_config()),
        SHIMMER_VERISENSE_REQUEST_WRITE_OPERATIONAL_CONFIG => {
            message::write_operational_config(data)
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_DISCONNECT_DEVICE_SIDE => {
            Ok(message::write_disconnect_device_side())
        }
        SHIMMER_VERISENSE_REQUEST_READ_RWC_SCHEDULE => Ok(message::read_rwc_schedule()),
        SHIMMER_VERISENSE_REQUEST_READ_FLASH_LOOKUP_TABLE => Ok(message::read_flash_lookup_table()),
        SHIMMER_VERISENSE_REQUEST_READ_SENSOR_EVENT_LOG => Ok(message::read_sensor_event_log()),
        SHIMMER_VERISENSE_REQUEST_READ_RECORD_BUFFER_DETAILS => {
            Ok(message::read_record_buffer_details())
        }
        SHIMMER_VERISENSE_REQUEST_READ_BLE_LINK_PARAMETERS => {
            message::read_ble_link_parameters(firmware())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_BLE_LINK_OPTIMISATION => {
            message::write_ble_link_optimisation(firmware())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_PRODUCTION_CONFIGURATION => {
            Ok(message::write_erase_production_configuration())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_OPERATIONAL_CONFIGURATION => {
            Ok(message::write_erase_operational_configuration())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_CLEAR_PENDING_EVENTS => {
            Ok(message::write_clear_pending_events())
        }
        SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_LOGGED_DATA => Ok(message::write_erase_logged_data()),
        SHIMMER_VERISENSE_REQUEST_WRITE_DFU_MODE => Ok(message::write_dfu_mode()),
        _ => return None,
    })
}

/// The payload `kind` names: SHIMMER_VERISENSE_PAYLOAD_STATUS is the first of `PayloadKind::ALL`.
fn payload_kind(kind: i32) -> Option<PayloadKind> {
    let i = usize::try_from(kind).ok()?.checked_sub(1)?;
    PayloadKind::ALL.get(i).copied()
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_new() -> *mut ShimmerVerisenseMessages {
    Box::into_raw(Box::new(ShimmerVerisenseMessages {
        assembler: MessageAssembler::new(),
        received: VecDeque::new(),
        current: None,
        request: Vec::new(),
        records: Vec::new(),
        refusal: CString::default(),
        text: CString::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `m` must come from `shimmer_host_core_verisense_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_free(m: *mut ShimmerVerisenseMessages) {
    if !m.is_null() {
        drop(Box::from_raw(m));
    }
}

/// Builds a request (`SHIMMER_VERISENSE_REQUEST_`), to write to the device as one write
/// (`verisense_request_bytes`). WRITE_TIME takes `time_ms`; WRITE_PRODUCTION_CONFIG and
/// WRITE_OPERATIONAL_CONFIG the configuration in `data`; READ_BLE_LINK_PARAMETERS and
/// WRITE_BLE_LINK_OPTIMISATION the production configuration the device sent in `data`, whose
/// firmware decides (none, or bytes that are not one: not known). The others take nothing. Refused,
/// with why in `verisense_refusal`, as the core refuses it: a time before 1970, a configuration of
/// a length the firmware does not take, the BLE link's requests before firmware v1.04.023 or
/// where it is not known. An unknown request is SHIMMER_ERROR_ARGUMENT, and nothing changes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_request(
    m: *mut ShimmerVerisenseMessages,
    request: i32,
    time_ms: i64,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        match verisense_request(request, time_ms, data) {
            None => SHIMMER_ERROR_ARGUMENT,
            Some(Ok(bytes)) => {
                m.request = bytes;
                m.refusal = CString::default();
                SHIMMER_OK
            }
            Some(Err(why)) => {
                m.request.clear();
                m.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// ABI 53: builds a production configuration to write (`ProductionConfig::from_fields`), all 56
/// bytes, which `verisense_request_bytes` then gives: for
/// `verisense_session_write_production_config`, or WRITE_PRODUCTION_CONFIG. The passkey ID (two
/// characters), the passkey (six digits) and the advertising name's prefix (up to 32 characters)
/// are not set where null or empty. Over BLE its DFU service is on at boot where `dfu_enabled` is
/// not 0. The device reports its own firmware version whatever is written. Refused, with why in
/// `verisense_refusal`: an ID that is not 12 hex digits, and a text that does not fit its field.
/// A version past what its field holds is SHIMMER_ERROR_ARGUMENT, as is text that is not UTF-8.
///
/// # Safety
/// Each text must be null or a null-terminated string.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn shimmer_host_core_verisense_build_production_config(
    m: *mut ShimmerVerisenseMessages,
    verisense_id: *const c_char,
    hardware_major: u32,
    hardware_minor: u32,
    hardware_internal: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
    passkey_id: *const c_char,
    passkey: *const c_char,
    advertising_name_prefix: *const c_char,
    dfu_enabled: i32,
) -> i32 {
    let optional = |t: *const c_char| if t.is_null() { Some("") } else { host_str(t) };
    let (Some(id), Some(passkey_id), Some(passkey), Some(prefix)) = (
        host_str(verisense_id),
        optional(passkey_id),
        optional(passkey),
        optional(advertising_name_prefix),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let (Ok(hw_major), Ok(hw_minor), Ok(hw_internal), Ok(major), Ok(minor), Ok(internal)) = (
        u8::try_from(hardware_major),
        u8::try_from(hardware_minor),
        u16::try_from(hardware_internal),
        u8::try_from(firmware_major),
        u8::try_from(firmware_minor),
        u16::try_from(firmware_internal),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        let built = ProductionConfig::from_fields(
            id,
            HardwareVersion {
                major: hw_major,
                minor: hw_minor,
            },
            hw_internal,
            FirmwareVersion {
                major,
                minor,
                internal,
            },
            passkey_id,
            passkey,
            prefix,
            dfu_enabled != 0,
        )
        .and_then(|config| config.bytes());
        match built {
            Ok(bytes) => {
                m.request = bytes;
                m.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                m.request.clear();
                m.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// The request last built, `len` bytes, or the production configuration
/// (`verisense_build_production_config`); null with `*len` 0 if the last was refused, or before
/// any. Valid until the next of either.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_request_bytes(
    m: *mut ShimmerVerisenseMessages,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(m, ptr::null(), |m| {
        if m.request.is_empty() {
            return ptr::null();
        }
        *len = m.request.len() as u32;
        m.request.as_ptr()
    })
}

/// One notification from the device (or a chunk from its USB serial port), as it arrived: the
/// messages it completes, and the bytes skipped before each, are then drained with
/// `verisense_next_received`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_receive(
    m: *mut ShimmerVerisenseMessages,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        let received = m.assembler.push(data);
        m.received.extend(received);
        SHIMMER_OK
    })
}

/// Drops the bytes of a message not yet finished, if any (`MessageAssembler::reset`): call it as
/// each request is written, so that a reply no longer awaited does not take the next reply's
/// bytes. What was already received and not drained stays.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_reset(m: *mut ShimmerVerisenseMessages) -> i32 {
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        m.assembler.reset();
        SHIMMER_OK
    })
}

/// Makes the next thing received current and returns its kind: SHIMMER_VERISENSE_RECEIVED_MESSAGE
/// (`verisense_received_header`, `verisense_received_payload`), SHIMMER_VERISENSE_RECEIVED_DROPPED
/// (`verisense_received_dropped`), or SHIMMER_VERISENSE_RECEIVED_NONE when there is none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_next_received(
    m: *mut ShimmerVerisenseMessages,
) -> i32 {
    with(m, SHIMMER_VERISENSE_RECEIVED_NONE, |m| {
        m.current = m.received.pop_front();
        match m.current {
            None => SHIMMER_VERISENSE_RECEIVED_NONE,
            Some(Received::Message(_)) => SHIMMER_VERISENSE_RECEIVED_MESSAGE,
            Some(Received::Dropped(_)) => SHIMMER_VERISENSE_RECEIVED_DROPPED,
        }
    })
}

/// The current message's header byte (its command in the high nibble, its property in the low);
/// -1 if the current is not a message.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_received_header(
    m: *mut ShimmerVerisenseMessages,
) -> i32 {
    with(m, -1, |m| match &m.current {
        Some(Received::Message(message)) => i32::from(message.header),
        _ => -1,
    })
}

/// The current message's payload, `len` bytes (0 for a message without one); null if the current
/// is not a message.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_received_payload(
    m: *mut ShimmerVerisenseMessages,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(m, ptr::null(), |m| match &m.current {
        Some(Received::Message(message)) => {
            *len = message.payload.len() as u32;
            message.payload.as_ptr()
        }
        _ => ptr::null(),
    })
}

/// How many bytes the current DROPPED skipped: bytes that could start no message the device
/// sends, or that started a stream message whose CRC failed. 0 if the current is not DROPPED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_received_dropped(
    m: *mut ShimmerVerisenseMessages,
) -> u32 {
    with(m, 0, |m| match m.current {
        Some(Received::Dropped(n)) => n as u32,
        _ => 0,
    })
}

/// Reads a payload of the kind given (`SHIMMER_VERISENSE_PAYLOAD_`) as records of fields
/// (`verisense::fields`): record 0 is the payload's own fields, each record after it one of its
/// entries. Refused, with why in `verisense_refusal`, where the core refuses the payload (too
/// short, or of a shape the firmware never sends), and then there are no records. An unknown kind
/// is SHIMMER_ERROR_ARGUMENT, and nothing changes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_parse_payload(
    m: *mut ShimmerVerisenseMessages,
    kind: i32,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let Some(kind) = payload_kind(kind) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        match fields::read(kind, data) {
            Ok(records) => {
                m.records = records.iter().map(c_record).collect();
                m.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                m.records.clear();
                m.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// How many records the payload last read has: 1 and one for each of its entries; 0 if it was
/// refused, or before any.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_record_count(
    m: *mut ShimmerVerisenseMessages,
) -> u32 {
    with(m, 0, |m| m.records.len() as u32)
}

/// How many fields record `record` has; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_field_count(
    m: *mut ShimmerVerisenseMessages,
    record: u32,
) -> u32 {
    with(m, 0, |m| {
        m.records.get(record as usize).map_or(0, |r| r.len() as u32)
    })
}

/// Field `i` of record `record`: its name (e.g. "battery_level_millivolts"), the same in every
/// release and binding; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_field_key(
    m: *mut ShimmerVerisenseMessages,
    record: u32,
    i: u32,
) -> *const c_char {
    with(m, ptr::null(), |m| {
        field_key(m.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_field_number(
    m: *mut ShimmerVerisenseMessages,
    record: u32,
    i: u32,
) -> f64 {
    with(m, f64::NAN, |m| {
        field_number(m.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_payload_field_text(
    m: *mut ShimmerVerisenseMessages,
    record: u32,
    i: u32,
) -> *const c_char {
    with(m, ptr::null(), |m| {
        field_text(m.records.get(record as usize), i)
    })
}

/// Why the last request or payload was refused (SHIMMER_ERROR_REFUSED); empty after one that was
/// not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_refusal(
    m: *mut ShimmerVerisenseMessages,
) -> *const c_char {
    with(m, ptr::null(), |m| m.refusal.as_ptr())
}

/// 1 if a data or stream payload's last two bytes are the CRC-16/CCITT of the bytes before them
/// (`message::crc_check`), else 0: a host answers a data response with WRITE_LOGGED_DATA_ACK, or
/// with WRITE_LOGGED_DATA_NACK when it fails. SHIMMER_ERROR_ARGUMENT for a null pointer with a
/// length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_crc_check(
    data: *const u8,
    len: u32,
) -> i32 {
    match bytes(data, len) {
        Some(payload) => i32::from(message::crc_check(payload)),
        None => SHIMMER_ERROR_ARGUMENT,
    }
}
