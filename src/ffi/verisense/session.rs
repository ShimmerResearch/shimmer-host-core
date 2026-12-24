//! A Verisense on one link, and its session's operations.

use crate::ffi::*;

// --- A Verisense on one link (ABI 20) ------------------------------------------------------------
//
// `verisense::session`: the bootstrap, streaming, the operational configuration's write and the
// logged data's transfer, fed and drained as a protocol is. Its events share the protocol's kinds
// where they are the same thing (STATE_CHANGED, ERROR, DISCARDED) and add five of their own; its
// states are the protocol's (the bootstrap CONNECTING, the transfer TRANSFERRING). `ConnectRetry`,
// which outlives a session, is a handle of its own.

/// The bootstrap's end: the production configuration (`verisense_session_production_field_*`) and
/// the operational configuration (`verisense_session_operational`) as the device holds them.
pub const SHIMMER_EVENT_VERISENSE_READY: i32 = 25;
/// A request's end: values `[request, complete]`, and the text.
pub const SHIMMER_EVENT_VERISENSE_RESULT: i32 = 26;
/// A stream payload, as the device sent it: its bytes.
pub const SHIMMER_EVENT_VERISENSE_STREAM: i32 = 27;
/// A data response taken in the transfer: values `[index]`, and its whole payload.
pub const SHIMMER_EVENT_VERISENSE_SYNC_DATA: i32 = 28;
/// The transfer's end: values `[complete, payloads]`, and the text.
pub const SHIMMER_EVENT_VERISENSE_SYNC_RESULT: i32 = 29;

/// A VERISENSE_RESULT's request, its first value.
pub const SHIMMER_VERISENSE_SESSION_START_STREAMING: i32 = 0;
pub const SHIMMER_VERISENSE_SESSION_STOP_STREAMING: i32 = 1;
pub const SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG: i32 = 2;

/// An ERROR's cause, its value, and what `verisense_connect_retry_failed` weighs.
pub const SHIMMER_VERISENSE_CAUSE_TIMEOUT: i32 = 0;
pub const SHIMMER_VERISENSE_CAUSE_LINK_LOST: i32 = 1;
pub const SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY: i32 = 2;
pub const SHIMMER_VERISENSE_CAUSE_REFUSED: i32 = 3;

/// What `verisense_connect_retry_failed` says to do.
pub const SHIMMER_VERISENSE_RETRY_GIVE_UP: i32 = 0;
pub const SHIMMER_VERISENSE_RETRY_AGAIN: i32 = 1;
pub const SHIMMER_VERISENSE_RETRY_CANCELLED: i32 = 2;
/// The retries a host makes by default (`session::CONNECT_RETRIES`).
pub const SHIMMER_VERISENSE_CONNECT_RETRIES: i32 = session::CONNECT_RETRIES as i32;

fn verisense_state_code(state: VState) -> i32 {
    match state {
        VState::Disconnected => state_code(State::Disconnected),
        VState::Bootstrapping => state_code(State::Connecting),
        VState::Ready => state_code(State::Ready),
        VState::Streaming => state_code(State::Streaming),
        VState::Syncing => state_code(State::Transferring),
        VState::Failed => state_code(State::Failed),
    }
}

fn cause_code(cause: Cause) -> i32 {
    match cause {
        Cause::Timeout => SHIMMER_VERISENSE_CAUSE_TIMEOUT,
        Cause::LinkLost => SHIMMER_VERISENSE_CAUSE_LINK_LOST,
        Cause::UnexpectedReply => SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY,
        Cause::Refused => SHIMMER_VERISENSE_CAUSE_REFUSED,
    }
}

/// What a session produced for the host to drain as an event: one of the session's own, one of an
/// operation's (ABI 23) or a query's end (ABI 51), in the order they came, an input call's events
/// before its operations' and its queries'.
enum SessionEvent {
    Session(VEvent),
    Operation(OperationEvent),
    Query(QueryResult),
}

/// One Verisense on one link, what it has produced but the host has not yet drained, and the
/// write and event made current.
pub struct ShimmerVerisenseSession {
    session: VerisenseSession,
    writes: VecDeque<VWrite>,
    current_write: Option<VWrite>,
    events: VecDeque<SessionEvent>,
    current_kind: i32,
    current_state: i32,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    current_bytes: Vec<u8>,
    /// The production configuration's fields, as the session last read it.
    production: CRecord,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseSession {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_new() -> *mut ShimmerVerisenseSession {
    Box::into_raw(Box::new(ShimmerVerisenseSession {
        session: VerisenseSession::new(),
        writes: VecDeque::new(),
        current_write: None,
        events: VecDeque::new(),
        current_kind: SHIMMER_EVENT_NONE,
        current_state: -1,
        current_text: None,
        current_values: Vec::new(),
        current_bytes: Vec::new(),
        production: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `s` must come from `shimmer_host_core_verisense_session_new` and not be used afterwards.
/// Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_free(
    s: *mut ShimmerVerisenseSession,
) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// For the session's input calls: queues the writes and events.
fn verisense_session_input(
    s: *mut ShimmerVerisenseSession,
    f: impl FnOnce(&mut VerisenseSession) -> VOutput,
) -> i32 {
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        let out = f(&mut s.session);
        s.writes.extend(out.writes);
        s.events
            .extend(out.events.into_iter().map(SessionEvent::Session));
        s.events
            .extend(out.operations.into_iter().map(SessionEvent::Operation));
        s.events
            .extend(out.queries.into_iter().map(SessionEvent::Query));
        s.production = s
            .session
            .production()
            .map_or_else(Vec::new, |p| c_record(&fields::production(p)));
        SHIMMER_OK
    })
}

/// The link is open: the bootstrap, the production configuration read, then the operational one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_connect(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.connect(monotonic_ms))
}

/// Bytes from the link, in order, in chunks of any size (each notification as it arrived).
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_receive(
    s: *mut ShimmerVerisenseSession,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.receive(data, monotonic_ms))
}

/// The time has come (`verisense_session_next_deadline`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_tick(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.tick(monotonic_ms))
}

/// The link went, not at the session's asking.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_link_lost(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.link_lost(monotonic_ms))
}

/// Starts the stream, from READY: its ACK makes it STREAMING.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_start_streaming(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.start_streaming(monotonic_ms))
}

/// Stops the stream: written with response, and READY at once, its ACK not waited for.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_stop_streaming(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.stop_streaming(monotonic_ms))
}

/// Writes an operational configuration, from READY, with the comms interlock and the
/// Bluetooth-off guard applied to its bytes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_write_operational_config(
    s: *mut ShimmerVerisenseSession,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.write_operational_config(data, monotonic_ms))
}

/// Transfers the logged data, from READY: each data response handed over as it passes its CRC.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_sync(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.sync(monotonic_ms))
}

/// The session's state, a `SHIMMER_STATE_*`: DISCONNECTED, CONNECTING (the bootstrap), READY,
/// STREAMING, TRANSFERRING (the transfer) or FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_state(
    s: *mut ShimmerVerisenseSession,
) -> i32 {
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        verisense_state_code(s.session.state())
    })
}

/// When to tick, on the monotonic clock; -1 for no deadline.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_next_deadline(
    s: *mut ShimmerVerisenseSession,
) -> i64 {
    with(s, -1, |s| {
        s.session.next_deadline().map_or(-1, |d| d as i64)
    })
}

/// How many fields the production configuration the device reported has, read as
/// `verisense_parse_payload` reads one; 0 before the bootstrap has read it, or if it is erased.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_production_field_count(
    s: *mut ShimmerVerisenseSession,
) -> u32 {
    with(s, 0, |s| s.production.len() as u32)
}

/// Its field `i`'s name; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_production_field_key(
    s: *mut ShimmerVerisenseSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| field_key(Some(&s.production), i))
}

/// Its field `i`, a number; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_production_field_number(
    s: *mut ShimmerVerisenseSession,
    i: u32,
) -> f64 {
    with(s, f64::NAN, |s| field_number(Some(&s.production), i))
}

/// Its field `i`, text; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_production_field_text(
    s: *mut ShimmerVerisenseSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| field_text(Some(&s.production), i))
}

/// The operational configuration as last read or written, `len` bytes; null with `len` 0 before,
/// or if erased. Valid until the next input call.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_operational(
    s: *mut ShimmerVerisenseSession,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| match s.session.operational() {
        Some(bytes) => {
            *len = bytes.len() as u32;
            bytes.as_ptr()
        }
        None => ptr::null(),
    })
}

/// The next write to make, `len` bytes, in order; null when there are none. Valid until the next
/// call to this function.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_next_write(
    s: *mut ShimmerVerisenseSession,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| {
        s.current_write = s.writes.pop_front();
        match &s.current_write {
            Some(w) => {
                *len = w.bytes.len() as u32;
                w.bytes.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// 1 if the write `verisense_session_next_write` last gave is to be made with response (a
/// stream's stop; from ABI 53 the algorithm hub's firmware), 0 without; -1 after it gave none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_write_with_response(
    s: *mut ShimmerVerisenseSession,
) -> i32 {
    with(s, -1, |s| {
        s.current_write
            .as_ref()
            .map_or(-1, |w| i32::from(w.with_response))
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_*`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_next_event(
    s: *mut ShimmerVerisenseSession,
) -> i32 {
    with(s, SHIMMER_EVENT_NONE, |s| {
        s.current_state = -1;
        s.current_text = None;
        s.current_values.clear();
        s.current_bytes.clear();
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        let event = match s.events.pop_front() {
            None => {
                s.current_kind = SHIMMER_EVENT_NONE;
                return s.current_kind;
            }
            Some(SessionEvent::Operation(event)) => {
                s.current_kind = verisense_operation_event(s, event);
                return s.current_kind;
            }
            Some(SessionEvent::Query(result)) => {
                s.current_kind = verisense_query_result(s, result);
                return s.current_kind;
            }
            Some(SessionEvent::Session(event)) => event,
        };
        s.current_kind = match event {
            VEvent::State(state) => {
                s.current_state = verisense_state_code(state);
                SHIMMER_EVENT_STATE_CHANGED
            }
            VEvent::Ready { .. } => SHIMMER_EVENT_VERISENSE_READY,
            VEvent::Result {
                request,
                complete,
                message,
            } => {
                let request = match request {
                    VRequest::StartStreaming => SHIMMER_VERISENSE_SESSION_START_STREAMING,
                    VRequest::StopStreaming => SHIMMER_VERISENSE_SESSION_STOP_STREAMING,
                    VRequest::WriteOperationalConfig => {
                        SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG
                    }
                };
                s.current_values = vec![f64::from(request), flag(complete)];
                s.current_text = Some(c_string(&message));
                SHIMMER_EVENT_VERISENSE_RESULT
            }
            VEvent::StreamPayload(payload) => {
                s.current_bytes = payload;
                SHIMMER_EVENT_VERISENSE_STREAM
            }
            VEvent::SyncPayload { index, payload } => {
                s.current_values = vec![f64::from(index)];
                s.current_bytes = payload;
                SHIMMER_EVENT_VERISENSE_SYNC_DATA
            }
            VEvent::SyncResult {
                complete,
                payloads,
                message,
            } => {
                s.current_values = vec![flag(complete), f64::from(payloads)];
                s.current_text = Some(c_string(&message));
                SHIMMER_EVENT_VERISENSE_SYNC_RESULT
            }
            VEvent::Discarded(what) => {
                s.current_text = Some(c_string(&what));
                SHIMMER_EVENT_DISCARDED
            }
            VEvent::Error { cause, message } => {
                s.current_values = vec![f64::from(cause_code(cause))];
                s.current_text = Some(c_string(&message));
                SHIMMER_EVENT_ERROR
            }
        };
        s.current_kind
    })
}

/// The current STATE_CHANGED's state; -1 for another event.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_event_state(
    s: *mut ShimmerVerisenseSession,
) -> i32 {
    with(s, -1, |s| s.current_state)
}

/// The current event's text, UTF-8; null for none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_event_text(
    s: *mut ShimmerVerisenseSession,
) -> *const c_char {
    with(s, ptr::null(), |s| {
        s.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them (see each kind); null for none.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_event_values(
    s: *mut ShimmerVerisenseSession,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(s, ptr::null(), |s| doubles(&s.current_values, count))
}

/// The current VERISENSE_STREAM's or VERISENSE_SYNC_DATA's payload, `len` bytes; from ABI 23 also
/// VERISENSE_CALIBRATION's blob and VERISENSE_DEBUG_REPLY's reply; from ABI 51 a
/// VERISENSE_QUERY_RESULT's reply, where the device gave one; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_event_bytes(
    s: *mut ShimmerVerisenseSession,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| {
        let has_bytes = match s.current_kind {
            SHIMMER_EVENT_VERISENSE_STREAM
            | SHIMMER_EVENT_VERISENSE_SYNC_DATA
            | SHIMMER_EVENT_VERISENSE_CALIBRATION
            | SHIMMER_EVENT_VERISENSE_DEBUG_REPLY => true,
            // Its third value: whether the device answered with a payload.
            SHIMMER_EVENT_VERISENSE_QUERY_RESULT => s.current_values[2] == 1.0,
            _ => false,
        };
        if !has_bytes {
            return ptr::null();
        }
        *len = s.current_bytes.len() as u32;
        // A payload may be empty: a valid pointer all the same.
        s.current_bytes.as_ptr()
    })
}

// --- A Verisense session's operations (ABI 23) -------------------------------------------------
//
// What a host asks of a Verisense from READY beside streaming and the transfer (`verisense::session`
// has the rules): its calibration blob read and written over the link, the MAX86xxx PPG LED test,
// the debug commands, and the factory test report's run. Each ends with one
// VERISENSE_OPERATION_RESULT, the state left as it was; its other events come before it, in the
// session's event queue, after the session's own events of the same call.

/// ABI 23: the calibration read: `event_values` `[blocks]`, the blob's block count, or -1 where
/// the bytes do not read as a blob (the result says why); `verisense_session_event_bytes` the blob
/// as the device sent it, to read with `verisense_calibration_parse`. Before the read's result.
pub const SHIMMER_EVENT_VERISENSE_CALIBRATION: i32 = 35;
/// ABI 23: the PPG LED test did not pass: `event_values` `[failure, support]`, the failure a
/// `SHIMMER_VERISENSE_PPG_LED_TEST_*` and whether the board has a MAX86xxx, 1, 0 or -1 where it is
/// not known. Before the test's result.
pub const SHIMMER_EVENT_VERISENSE_PPG_LED_TEST_FAILED: i32 = 36;
/// ABI 23: an answered debug command's reply: `event_values` `[command]`, its
/// `SHIMMER_VERISENSE_DEBUG_*`; `verisense_session_event_bytes` the reply's payload. Before its
/// result.
pub const SHIMMER_EVENT_VERISENSE_DEBUG_REPLY: i32 = 37;
/// ABI 23: the payload CRC check's bank indexes, those whose payload fails its CRC, as
/// `event_values` (none if every one passes; at most `SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST`,
/// the firmware's limit, so a full list may leave some out). After its DEBUG_REPLY, before its
/// result.
pub const SHIMMER_EVENT_VERISENSE_PAYLOAD_CRC_ERRORS: i32 = 38;
/// ABI 23: the factory test report's text as it came, the next part of it: `event_text`.
pub const SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT: i32 = 39;
/// ABI 23: the factory test report's end: `event_values` `[outcome]`, a `SHIMMER_FACTORY_TEST_*`
/// outcome; `event_text` the report as far as it came, every FACTORY_TEST_REPORT_TEXT joined, to
/// read with `verisense_factory_test_report_parse`. Before the run's result.
pub const SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT: i32 = 40;
/// ABI 23: an operation's end: `event_values` `[operation, complete, command]`, the operation a
/// `SHIMMER_VERISENSE_OPERATION_*` and for a debug command its `SHIMMER_VERISENSE_DEBUG_*`, for a
/// hardware test its `SHIMMER_VERISENSE_HARDWARE_TEST_*` (-1 for the others); `event_text` what
/// happened, or why not.
pub const SHIMMER_EVENT_VERISENSE_OPERATION_RESULT: i32 = 41;

/// ABI 23: a VERISENSE_OPERATION_RESULT's operation, its first value.
pub const SHIMMER_VERISENSE_OPERATION_READ_CALIBRATION: i32 = 0;
pub const SHIMMER_VERISENSE_OPERATION_WRITE_CALIBRATION: i32 = 1;
pub const SHIMMER_VERISENSE_OPERATION_START_PPG_LED_TEST: i32 = 2;
pub const SHIMMER_VERISENSE_OPERATION_STOP_PPG_LED_TEST: i32 = 3;
pub const SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND: i32 = 4;
pub const SHIMMER_VERISENSE_OPERATION_FACTORY_TEST_REPORT: i32 = 5;
/// ABI 53: the production configuration written (`verisense_session_write_production_config`).
pub const SHIMMER_VERISENSE_OPERATION_WRITE_PRODUCTION_CONFIG: i32 = 6;
/// ABI 53: a single hardware test (`verisense_session_run_hardware_test`), complete if it passed;
/// the result's third value is the test's `SHIMMER_VERISENSE_HARDWARE_TEST_*`.
pub const SHIMMER_VERISENSE_OPERATION_HARDWARE_TEST: i32 = 7;
/// ABI 53: DFU mode asked for (`verisense_session_enter_dfu_mode`).
pub const SHIMMER_VERISENSE_OPERATION_ENTER_DFU_MODE: i32 = 8;
/// ABI 53: the link's throughput measured (`verisense_session_run_throughput_test`).
pub const SHIMMER_VERISENSE_OPERATION_THROUGHPUT_TEST: i32 = 9;
/// ABI 53: the algorithm hub's firmware sent (`verisense_session_upload_hub_firmware`).
pub const SHIMMER_VERISENSE_OPERATION_UPLOAD_HUB_FIRMWARE: i32 = 10;

/// ABI 23: why the PPG LED test did not pass (`PpgLedTestFailure`), a
/// VERISENSE_PPG_LED_TEST_FAILED's first value. Refused on a board with a MAX86xxx: the PPG did
/// not answer; its LEDs are not known to be dead.
pub const SHIMMER_VERISENSE_PPG_LED_TEST_PPG_COMMS: i32 = 0;
/// Refused on a board without a MAX86xxx: the test never ran. Not a fault.
pub const SHIMMER_VERISENSE_PPG_LED_TEST_NOT_SUPPORTED: i32 = 1;
/// No reply in time: the link's problem, no verdict on the PPG.
pub const SHIMMER_VERISENSE_PPG_LED_TEST_NO_RESPONSE: i32 = 2;
/// The link lost, or refused on a board not known: no verdict on the PPG.
pub const SHIMMER_VERISENSE_PPG_LED_TEST_UNKNOWN: i32 = 3;

/// ABI 23: the debug commands `verisense_session_debug_command` sends (`DebugCommand`), each the
/// firmware's own debug mode (`message::debug_mode`). The flash lookup table's erase, refused by
/// the firmware: its handler is disabled.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE: i32 = 0x02;
/// Refused by the firmware: its handler is disabled. ERASE_LOGGED_DATA is the erase it runs.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH: i32 = 0x04;
/// Refused by the firmware: it has no handler.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1: i32 = 0x05;
/// Refused by the firmware: it has no handler.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2: i32 = 0x06;
/// ABI 53: the operational configuration erased: the device records nothing until one is written.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_OPERATIONAL_CONFIG: i32 = 0x07;
/// ABI 53: the production configuration erased: the device's ID, its board's version, its Bluetooth
/// name and its passkey, until they are written again. It resets when the link next closes.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_PRODUCTION_CONFIG: i32 = 0x08;
/// ABI 53: the pending events cleared.
pub const SHIMMER_VERISENSE_DEBUG_CLEAR_PENDING_EVENTS: i32 = 0x09;
/// ABI 53: all the logged data erased, for good. ACKed once it is done, and waited for 60 s.
pub const SHIMMER_VERISENSE_DEBUG_ERASE_LOGGED_DATA: i32 = 0x0A;
/// Erases all the logged data, and is answered with the test lookup table; only firmware built
/// with the table runs it.
pub const SHIMMER_VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE: i32 = 0x0C;
/// The status LED at `arg0` lit, the others off; 0xFF all off.
pub const SHIMMER_VERISENSE_DEBUG_LED_TEST: i32 = 0x0D;
/// Answered with the bank indexes whose payload fails its CRC, and waited for 5 minutes: the device
/// reads every logged payload back first.
pub const SHIMMER_VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS: i32 = 0x0F;
/// Run once the link closes.
pub const SHIMMER_VERISENSE_DEBUG_POWER_PROFILER: i32 = 0x11;
/// ACKed at once; the device resets when the link next closes.
pub const SHIMMER_VERISENSE_DEBUG_SYSTEM_RESET: i32 = 0x13;
/// `arg0` loops of its stages, each `arg1` ms long.
pub const SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST: i32 = 0x14;
/// Every BLE bond deleted: every bonded host must pair again.
pub const SHIMMER_VERISENSE_DEBUG_DELETE_ALL_BONDS: i32 = 0x15;
/// ABI 53: the block of the logged data's flash that holds bank `arg0` taken out of use, for good,
/// and what is logged in it erased.
pub const SHIMMER_VERISENSE_DEBUG_RETIRE_FLASH_BLOCK: i32 = 0x19;

/// ABI 23: the most bank indexes a payload CRC check's reply holds (`PAYLOAD_CRC_CHECK_MOST`).
pub const SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST: i32 = session::PAYLOAD_CRC_CHECK_MOST as i32;
/// ABI 23: the quiet period a factory test report run is given unless the host has another
/// (`factory_test_run::REPORT_QUIET_MS`), and the shortest it takes.
pub const SHIMMER_VERISENSE_REPORT_QUIET_MS: u64 = factory_test_run::REPORT_QUIET_MS;
pub const SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS: u64 = factory_test_run::REPORT_QUIET_MIN_MS;

/// A debug command's `SHIMMER_VERISENSE_DEBUG_*`: the firmware's debug mode, which every debug
/// write carries first, after its header and length (`[header][length, 2 bytes][mode]...`).
fn debug_command_code(command: DebugCommand) -> i32 {
    i32::from(command.request()[3])
}

/// The debug command a host asks for: its code and its arguments; None for a code that is not a
/// command the session sends, or an argument its field cannot hold.
fn debug_command(command: u32, arg0: u32, arg1: u32) -> Option<DebugCommand> {
    use crate::verisense::message::debug_mode as mode;
    Some(match u8::try_from(command).ok()? {
        mode::FLASH_LOOKUP_TABLE_ERASE => DebugCommand::EraseFlashLookupTable,
        mode::ERASE_LONG_TERM_FLASH => DebugCommand::EraseLongTermFlash,
        mode::ERASE_SHORT_TERM_FLASH_1 => DebugCommand::EraseShortTermFlash1,
        mode::ERASE_SHORT_TERM_FLASH_2 => DebugCommand::EraseShortTermFlash2,
        mode::ERASE_OPERATIONAL_CONFIG => DebugCommand::EraseOperationalConfig,
        mode::ERASE_PRODUCTION_CONFIG => DebugCommand::EraseProductionConfig,
        mode::CLEAR_PENDING_EVENTS => DebugCommand::ClearPendingEvents,
        mode::ERASE_FLASH_AND_LOOKUP => DebugCommand::EraseLoggedData,
        mode::LOAD_TEST_LOOKUP_TABLE => DebugCommand::LoadTestLookupTable,
        mode::LED_TEST => DebugCommand::LedTest(u8::try_from(arg0).ok()?),
        mode::CHECK_PAYLOADS_FOR_CRC_ERRORS => DebugCommand::CheckPayloadCrcErrors,
        mode::POWER_PROFILER => DebugCommand::PowerProfiler,
        mode::SYSTEM_RESET => DebugCommand::SystemReset,
        mode::IC_POWER_CONSUMPTION_TEST => DebugCommand::IcPowerConsumptionTest {
            loops: u16::try_from(arg0).ok()?,
            stage_interval_ms: u16::try_from(arg1).ok()?,
        },
        mode::DELETE_ALL_BONDS => DebugCommand::DeleteAllBonds,
        mode::RETIRE_FLASH_BLOCK => DebugCommand::RetireFlashBlock {
            bank_index: u16::try_from(arg0).ok()?,
        },
        _ => return None,
    })
}

fn ppg_led_test_failure_code(failure: PpgLedTestFailure) -> i32 {
    match failure {
        PpgLedTestFailure::PpgComms => SHIMMER_VERISENSE_PPG_LED_TEST_PPG_COMMS,
        PpgLedTestFailure::NotSupported => SHIMMER_VERISENSE_PPG_LED_TEST_NOT_SUPPORTED,
        PpgLedTestFailure::NoResponse => SHIMMER_VERISENSE_PPG_LED_TEST_NO_RESPONSE,
        PpgLedTestFailure::Unknown => SHIMMER_VERISENSE_PPG_LED_TEST_UNKNOWN,
    }
}

/// Makes an operation's event current, and gives its kind.
fn verisense_operation_event(s: &mut ShimmerVerisenseSession, event: OperationEvent) -> i32 {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    match event {
        OperationEvent::Calibration { bytes, blob } => {
            s.current_values = vec![blob.map_or(-1.0, |b| b.blocks.len() as f64)];
            s.current_bytes = bytes;
            SHIMMER_EVENT_VERISENSE_CALIBRATION
        }
        OperationEvent::PpgLedTestFailed {
            failure,
            hardware_ppg_support,
        } => {
            s.current_values = vec![
                f64::from(ppg_led_test_failure_code(failure)),
                hardware_ppg_support.map_or(-1.0, flag),
            ];
            SHIMMER_EVENT_VERISENSE_PPG_LED_TEST_FAILED
        }
        OperationEvent::DebugReply { command, payload } => {
            s.current_values = vec![f64::from(debug_command_code(command))];
            s.current_bytes = payload;
            SHIMMER_EVENT_VERISENSE_DEBUG_REPLY
        }
        OperationEvent::PayloadCrcErrors { bank_indexes } => {
            s.current_values = bank_indexes.into_iter().map(f64::from).collect();
            SHIMMER_EVENT_VERISENSE_PAYLOAD_CRC_ERRORS
        }
        OperationEvent::FactoryTestReportText(text) => {
            s.current_text = Some(c_string(&text));
            SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT
        }
        OperationEvent::FactoryTestReport { outcome, text } => {
            s.current_values = vec![f64::from(outcome as u8)];
            s.current_text = Some(c_string(&text));
            SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT
        }
        OperationEvent::Throughput(t) => {
            s.current_values = vec![
                t.bytes as f64,
                f64::from(t.chunks),
                t.elapsed_ms as f64,
                t.bytes_per_second(),
            ];
            SHIMMER_EVENT_VERISENSE_THROUGHPUT
        }
        OperationEvent::HubFirmwareProgress { page, pages } => {
            s.current_values = vec![f64::from(page), f64::from(pages)];
            SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS
        }
        OperationEvent::HubFirmwareVersion(version) => {
            s.current_text = Some(c_string(&version));
            SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_VERSION
        }
        OperationEvent::Result {
            operation,
            complete,
            message,
        } => {
            let (operation, command) = match operation {
                Operation::ReadCalibration => (SHIMMER_VERISENSE_OPERATION_READ_CALIBRATION, -1),
                Operation::WriteCalibration => (SHIMMER_VERISENSE_OPERATION_WRITE_CALIBRATION, -1),
                Operation::StartPpgLedTest => (SHIMMER_VERISENSE_OPERATION_START_PPG_LED_TEST, -1),
                Operation::StopPpgLedTest => (SHIMMER_VERISENSE_OPERATION_STOP_PPG_LED_TEST, -1),
                Operation::Debug(command) => (
                    SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND,
                    debug_command_code(command),
                ),
                Operation::FactoryTestReport => {
                    (SHIMMER_VERISENSE_OPERATION_FACTORY_TEST_REPORT, -1)
                }
                Operation::WriteProductionConfig => {
                    (SHIMMER_VERISENSE_OPERATION_WRITE_PRODUCTION_CONFIG, -1)
                }
                Operation::HardwareTest(test) => (
                    SHIMMER_VERISENSE_OPERATION_HARDWARE_TEST,
                    i32::from(test.id()),
                ),
                Operation::EnterDfuMode => (SHIMMER_VERISENSE_OPERATION_ENTER_DFU_MODE, -1),
                Operation::ThroughputTest => (SHIMMER_VERISENSE_OPERATION_THROUGHPUT_TEST, -1),
                Operation::UploadHubFirmware => {
                    (SHIMMER_VERISENSE_OPERATION_UPLOAD_HUB_FIRMWARE, -1)
                }
            };
            s.current_values = vec![f64::from(operation), flag(complete), f64::from(command)];
            s.current_text = Some(c_string(&message));
            SHIMMER_EVENT_VERISENSE_OPERATION_RESULT
        }
    }
}

/// Reads the calibration blob, from READY (firmware v2.00.004 on; earlier firmware NACKs it): a
/// VERISENSE_CALIBRATION, then the result. The whole blob is waited for 8 s.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_read_calibration(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.read_calibration(monotonic_ms))
}

/// Writes a calibration blob, from READY: in chunks of 128 bytes, each once the device has ACKed
/// the one before, each waited for 3 s. A NACK or a chunk unanswered ends it, the device then
/// holding a part-written blob until it is written again or restarts. Not sent, the result saying
/// why: unless the device reports firmware v2.00.006 or later; and a blob that does not read as
/// one, is in a format other than version 2, or is over the firmware's 1280 bytes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_write_calibration(
    s: *mut ShimmerVerisenseSession,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.write_calibration(data, monotonic_ms))
}

/// Starts the MAX86xxx PPG LED test (`start` non-zero), which lights the PPG's LEDs, or stops it,
/// from READY: the result complete on the device's ACK, else a VERISENSE_PPG_LED_TEST_FAILED
/// first, the board deciding what a NACK means.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_max86xxx_led_test(
    s: *mut ShimmerVerisenseSession,
    start: u32,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.max86xxx_led_test(start != 0, monotonic_ms))
}

/// Sends a debug command, a `SHIMMER_VERISENSE_DEBUG_*`, from READY: `arg0` the LED test's index
/// (0 to 255), the power-consumption test's loops or a bank of the block to retire (0 to 65535
/// each), `arg1` that power test's stage interval in ms (0 to 65535); the others take none and ignore them. The result complete on its
/// ACK, or for one the device answers, on its reply, a VERISENSE_DEBUG_REPLY first. A code that
/// is not one of these, or an argument out of its range, is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_debug_command(
    s: *mut ShimmerVerisenseSession,
    command: u32,
    arg0: u32,
    arg1: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(command) = debug_command(command, arg0, arg1) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.debug_command(command, monotonic_ms))
}

/// Runs the factory test report, from READY: test mode 0xFE with the board's hardware version,
/// the device's own as its production configuration reports it (the firmware takes the board from
/// it), and the suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED states; another is not
/// sent, the result saying why). The text comes as VERISENSE_FACTORY_TEST_REPORT_TEXT while it
/// runs; VERISENSE_FACTORY_TEST_REPORT, then the result, end it. Given up once nothing has come
/// for `quiet_ms` since the last bytes received (`SHIMMER_VERISENSE_REPORT_QUIET_MS` unless the
/// host has another; at least `_MIN_MS`), the device then told to stop. A hardware major or minor
/// over 255, an internal version over 65535 or a suite over 255 is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_run_factory_test_report(
    s: *mut ShimmerVerisenseSession,
    hardware_major: u32,
    hardware_minor: u32,
    hardware_internal: u32,
    suite: u32,
    quiet_ms: u64,
    monotonic_ms: u64,
) -> i32 {
    let (Ok(major), Ok(minor), Ok(internal), Ok(suite)) = (
        u8::try_from(hardware_major),
        u8::try_from(hardware_minor),
        u16::try_from(hardware_internal),
        u8::try_from(suite),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let hardware = HardwareVersion { major, minor };
    verisense_session_input(s, |v| {
        v.run_factory_test_report(hardware, internal, suite, quiet_ms, monotonic_ms)
    })
}

// --- A Verisense session's operations for production and service (ABI 53) -----------------------
//
// The operations a bench or a service tool needs beside those of ABI 23: the production
// configuration written, a hardware test, DFU mode, the link's throughput, the algorithm hub's
// firmware, and a factory test report stopped. Each ends with one VERISENSE_OPERATION_RESULT.

/// ABI 53: what a throughput test counted: `event_values` `[bytes, chunks, elapsed ms, bytes a
/// second]`, the chunks as the link gave them, the time from the first to the last. Before its
/// result.
pub const SHIMMER_EVENT_VERISENSE_THROUGHPUT: i32 = 63;
/// ABI 53: the algorithm hub has taken this many of its image's pages: `event_values`
/// `[page, pages]`.
pub const SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS: i32 = 64;
/// ABI 53: the algorithm hub runs its new firmware: `event_text` its version. Before the upload's
/// result.
pub const SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_VERSION: i32 = 65;

/// ABI 53: the link a session runs over, for the requests that need it.
pub const SHIMMER_VERISENSE_LINK_BLE: i32 = 0;
pub const SHIMMER_VERISENSE_LINK_USB: i32 = 1;

/// ABI 53: the single hardware tests, by the firmware's own numbers (`message::HardwareTest`).
/// The first short-term flash chip, on the boards with one, then the second.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_SHORT_TERM_FLASH_1: i32 = 0x01;
pub const SHIMMER_VERISENSE_HARDWARE_TEST_SHORT_TERM_FLASH_2: i32 = 0x02;
/// The NAND flash the logged data is kept in: **it erases a block of that data**.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_LONG_TERM_FLASH: i32 = 0x03;
pub const SHIMMER_VERISENSE_HARDWARE_TEST_EEPROM: i32 = 0x04;
/// The LIS2DW12.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_ACCEL1: i32 = 0x05;
/// The battery's voltage, in its range.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_BATTERY_VOLTAGE: i32 = 0x06;
/// Fails on a device not plugged in.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_USB_POWER: i32 = 0x07;
/// The LSM6DS3.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_GYRO_ACCEL2: i32 = 0x08;
/// The MAX86xxx.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_PPG: i32 = 0x09;
/// The MAX30002.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_BIOZ: i32 = 0x0B;
/// Every one the board has, up to the first that fails, LONG_TERM_FLASH among them.
pub const SHIMMER_VERISENSE_HARDWARE_TEST_ALL: i32 = 0xFF;

/// ABI 53: the longest a throughput test runs (`throughput_test::MAX_DURATION_MS`).
pub const SHIMMER_VERISENSE_THROUGHPUT_MAX_DURATION_MS: i32 =
    throughput_test::MAX_DURATION_MS as i32;

fn verisense_link(link: u32) -> Option<VLink> {
    match i32::try_from(link).ok()? {
        SHIMMER_VERISENSE_LINK_BLE => Some(VLink::Ble),
        SHIMMER_VERISENSE_LINK_USB => Some(VLink::Usb),
        _ => None,
    }
}

/// Stops the factory test report under way: the device told to stop, then, once it is free
/// again (which can take it half a minute), the report as far as it came (INCOMPLETE) and the
/// result, not complete. Nothing is done where no report is under way, as one can end of itself just before a host stops it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_stop_factory_test_report(
    s: *mut ShimmerVerisenseSession,
    monotonic_ms: u64,
) -> i32 {
    verisense_session_input(s, |v| v.stop_factory_test_report(monotonic_ms))
}

/// Writes a production configuration, from READY: 11 to 56 bytes, as
/// `verisense_build_production_config` builds one. The device resets when the link next closes. Not
/// sent, the result saying why: bytes that do not read as one, and a passkey that is not six
/// digits. A configuration read gives a passkey that is set as six zero bytes, so one read and
/// written back is refused until it holds the passkey, or 0xFF for none.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_write_production_config(
    s: *mut ShimmerVerisenseSession,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.write_production_config(data, monotonic_ms))
}

/// Runs a single hardware test, a `SHIMMER_VERISENSE_HARDWARE_TEST_*`, from READY, for the board
/// whose hardware version is given, the device's own as its production configuration reports it:
/// the result complete if it passed. Waited for 30 s. A test the firmware has no code for (it
/// would answer that one as passed), a hardware major or minor over 255 or an internal version
/// over 65535 is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_run_hardware_test(
    s: *mut ShimmerVerisenseSession,
    test: u32,
    hardware_major: u32,
    hardware_minor: u32,
    hardware_internal: u32,
    monotonic_ms: u64,
) -> i32 {
    let (Some(test), Ok(major), Ok(minor), Ok(internal)) = (
        u8::try_from(test).ok().and_then(HardwareTest::of_id),
        u8::try_from(hardware_major),
        u8::try_from(hardware_minor),
        u16::try_from(hardware_internal),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let hardware = HardwareVersion { major, minor };
    verisense_session_input(s, |v| {
        v.run_hardware_test(test, hardware, internal, monotonic_ms)
    })
}

/// Asks the device to take a firmware update, from READY, over `link`, a
/// `SHIMMER_VERISENSE_LINK_*`: the result complete on its ACK. Over BLE its DFU service is there
/// from the next connection; over USB it restarts in its bootloader about 300 ms later, as another
/// USB device, and this link goes. The update itself is a `verisense_dfu`'s. Another link is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_enter_dfu_mode(
    s: *mut ShimmerVerisenseSession,
    link: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(link) = verisense_link(link) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.enter_dfu_mode(link, monotonic_ms))
}

/// Measures the link's throughput, from READY: the device sends dummy data for `duration_ms`, 1 to
/// `SHIMMER_VERISENSE_THROUGHPUT_MAX_DURATION_MS` (another up to 65535 is not sent, the result
/// saying why; past it is SHIMMER_ERROR_ARGUMENT). A VERISENSE_THROUGHPUT, then the result, once
/// the link has been quiet for a second after it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_run_throughput_test(
    s: *mut ShimmerVerisenseSession,
    duration_ms: u32,
    monotonic_ms: u64,
) -> i32 {
    let Ok(duration_ms) = u16::try_from(duration_ms) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.run_throughput_test(duration_ms, monotonic_ms))
}

/// Sends a Pulse+'s algorithm hub new firmware, from READY: `data` a `.msbl` file, over `link`, a
/// `SHIMMER_VERISENSE_LINK_*` (another is SHIMMER_ERROR_ARGUMENT). A
/// VERISENSE_HUB_FIRMWARE_PROGRESS as it takes each page, a VERISENSE_HUB_FIRMWARE_VERSION once it
/// runs, then the result. **The hub's application is erased at the start**: an upload that does
/// not finish leaves the hub without PPG and heart rate until one does. Not sent, the result
/// saying why: an image that is not the hub's, a board known to have no hub, and over USB unless
/// the device reports firmware v2.02.001 or later. Its writes are to be made with response
/// (`verisense_session_write_with_response`), in order: over BLE nothing else paces them.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_session_upload_hub_firmware(
    s: *mut ShimmerVerisenseSession,
    data: *const u8,
    len: u32,
    link: u32,
    monotonic_ms: u64,
) -> i32 {
    let (Some(data), Some(link)) = (bytes(data, len), verisense_link(link)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.upload_hub_firmware(data, link, monotonic_ms))
}

// --- A Verisense session's queries (ABI 51) ----------------------------------------------------
//
// What a host asks a Verisense from READY that the device answers at once (`session::Query`): its
// status, its clock read or set, its BLE link's parameters read or its optimisation asked for. Each
// ends with one VERISENSE_QUERY_RESULT, the state left as it was.

/// ABI 51: a query's end: `event_values` `[query, complete, answered]`, the query a
/// `SHIMMER_VERISENSE_QUERY_*` and whether the device answered with a payload (a clock set is only
/// ACKed); `event_text` what was read, or why not; `verisense_session_event_bytes` the payload, to
/// read with `verisense_parse_payload`: null where it gave none. 61 is another change's.
pub const SHIMMER_EVENT_VERISENSE_QUERY_RESULT: i32 = 62;

/// ABI 51: STATUS: the battery as measured once this connection, repeated on every later read. Its
/// payload is a `SHIMMER_VERISENSE_PAYLOAD_STATUS`.
pub const SHIMMER_VERISENSE_QUERY_STATUS: i32 = 0;
/// STATUS2: the same status, the battery measured afresh.
pub const SHIMMER_VERISENSE_QUERY_STATUS2: i32 = 1;
/// The device's clock: a `SHIMMER_VERISENSE_PAYLOAD_TIME`.
pub const SHIMMER_VERISENSE_QUERY_TIME: i32 = 2;
/// Sets the device's clock to `time_ms`. ACKed, with no payload; not sent before 1970.
pub const SHIMMER_VERISENSE_QUERY_SET_TIME: i32 = 3;
/// The BLE link's parameters: a `SHIMMER_VERISENSE_PAYLOAD_BLE_LINK_PARAMETERS`. Not sent before
/// firmware v1.04.023, or with none known.
pub const SHIMMER_VERISENSE_QUERY_BLE_LINK_PARAMETERS: i32 = 4;
/// Asks the device to speed the BLE link up: answered with the parameters as they still are, and
/// what was asked for. From firmware v1.04.023, as the read.
pub const SHIMMER_VERISENSE_QUERY_BLE_LINK_OPTIMISATION: i32 = 5;
/// ABI 53: which properties the device has news of: a `SHIMMER_VERISENSE_PAYLOAD_PENDING_EVENTS`.
pub const SHIMMER_VERISENSE_QUERY_PENDING_EVENTS: i32 = 6;
/// ABI 53: the event log: a `SHIMMER_VERISENSE_PAYLOAD_EVENT_LOG`. Reading it empties it on the
/// device.
pub const SHIMMER_VERISENSE_QUERY_EVENT_LOG: i32 = 7;
/// ABI 53: the record buffers: a `SHIMMER_VERISENSE_PAYLOAD_RECORD_BUFFER_DETAILS`.
pub const SHIMMER_VERISENSE_QUERY_RECORD_BUFFER_DETAILS: i32 = 8;
/// ABI 53: the clock and its scheduled wake-ups: a `SHIMMER_VERISENSE_PAYLOAD_RWC_SCHEDULE`.
pub const SHIMMER_VERISENSE_QUERY_RWC_SCHEDULE: i32 = 9;
/// ABI 53: the flash's banks: a `SHIMMER_VERISENSE_PAYLOAD_FLASH_LOOKUP_TABLE`, up to 50 KB,
/// waited for 30 s.
pub const SHIMMER_VERISENSE_QUERY_FLASH_LOOKUP_TABLE: i32 = 10;
/// ABI 53: the production configuration read again: a `SHIMMER_VERISENSE_PAYLOAD_PRODUCTION_CONFIG`,
/// which the session's own fields then are. Complete for one that is erased too, its text saying so.
pub const SHIMMER_VERISENSE_QUERY_PRODUCTION_CONFIG: i32 = 11;
/// ABI 53: the operational configuration read again, its bytes the payload, which
/// `verisense_session_operational` then gives. Complete for one that is erased too.
pub const SHIMMER_VERISENSE_QUERY_OPERATIONAL_CONFIG: i32 = 12;

/// The query a host asks for by its code; None for a code that is not one.
fn verisense_query(query: u32, time_ms: i64) -> Option<Query> {
    Some(match i32::try_from(query).ok()? {
        SHIMMER_VERISENSE_QUERY_STATUS => Query::Status,
        SHIMMER_VERISENSE_QUERY_STATUS2 => Query::Status2,
        SHIMMER_VERISENSE_QUERY_TIME => Query::Time,
        SHIMMER_VERISENSE_QUERY_SET_TIME => Query::SetTime(time_ms),
        SHIMMER_VERISENSE_QUERY_BLE_LINK_PARAMETERS => Query::BleLinkParameters,
        SHIMMER_VERISENSE_QUERY_BLE_LINK_OPTIMISATION => Query::BleLinkOptimisation,
        SHIMMER_VERISENSE_QUERY_PENDING_EVENTS => Query::PendingEvents,
        SHIMMER_VERISENSE_QUERY_EVENT_LOG => Query::EventLog,
        SHIMMER_VERISENSE_QUERY_RECORD_BUFFER_DETAILS => Query::RecordBufferDetails,
        SHIMMER_VERISENSE_QUERY_RWC_SCHEDULE => Query::RwcSchedule,
        SHIMMER_VERISENSE_QUERY_FLASH_LOOKUP_TABLE => Query::FlashLookupTable,
        SHIMMER_VERISENSE_QUERY_PRODUCTION_CONFIG => Query::ProductionConfig,
        SHIMMER_VERISENSE_QUERY_OPERATIONAL_CONFIG => Query::OperationalConfig,
        _ => return None,
    })
}

fn verisense_query_code(query: Query) -> i32 {
    match query {
        Query::Status => SHIMMER_VERISENSE_QUERY_STATUS,
        Query::Status2 => SHIMMER_VERISENSE_QUERY_STATUS2,
        Query::Time => SHIMMER_VERISENSE_QUERY_TIME,
        Query::SetTime(_) => SHIMMER_VERISENSE_QUERY_SET_TIME,
        Query::BleLinkParameters => SHIMMER_VERISENSE_QUERY_BLE_LINK_PARAMETERS,
        Query::BleLinkOptimisation => SHIMMER_VERISENSE_QUERY_BLE_LINK_OPTIMISATION,
        Query::PendingEvents => SHIMMER_VERISENSE_QUERY_PENDING_EVENTS,
        Query::EventLog => SHIMMER_VERISENSE_QUERY_EVENT_LOG,
        Query::RecordBufferDetails => SHIMMER_VERISENSE_QUERY_RECORD_BUFFER_DETAILS,
        Query::RwcSchedule => SHIMMER_VERISENSE_QUERY_RWC_SCHEDULE,
        Query::FlashLookupTable => SHIMMER_VERISENSE_QUERY_FLASH_LOOKUP_TABLE,
        Query::ProductionConfig => SHIMMER_VERISENSE_QUERY_PRODUCTION_CONFIG,
        Query::OperationalConfig => SHIMMER_VERISENSE_QUERY_OPERATIONAL_CONFIG,
    }
}

/// Makes a query's end current, and gives its kind.
fn verisense_query_result(s: &mut ShimmerVerisenseSession, result: QueryResult) -> i32 {
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    s.current_values = vec![
        f64::from(verisense_query_code(result.query)),
        flag(result.complete),
        flag(result.payload.is_some()),
    ];
    s.current_text = Some(c_string(&result.message));
    s.current_bytes = result.payload.unwrap_or_default();
    SHIMMER_EVENT_VERISENSE_QUERY_RESULT
}

/// Asks the device, from READY, for what it answers at once, a `SHIMMER_VERISENSE_QUERY_*`:
/// `time_ms` the time SET_TIME sets, milliseconds since 1970 on the clock the host means the device
/// to keep; the others ignore it. One VERISENSE_QUERY_RESULT ends it: on the reply, a NACK, or
/// nothing for 3 s (30 s for the flash's lookup table). A code that is not one of these is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_session_query(
    s: *mut ShimmerVerisenseSession,
    query: u32,
    time_ms: i64,
    monotonic_ms: u64,
) -> i32 {
    let Some(query) = verisense_query(query, time_ms) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    verisense_session_input(s, |v| v.query(query, monotonic_ms))
}

/// Whether a host tries a Verisense connection again (`ConnectRetry`), across the sessions of each
/// attempt, and what the last AGAIN said.
pub struct ShimmerVerisenseConnectRetry {
    retry: ConnectRetry,
    again: u32,
    reason: Option<CString>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseConnectRetry {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// `retries` retries after the first attempt (`CONNECT_RETRIES`, 2, is the hosts' default).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_new(
    retries: u32,
) -> *mut ShimmerVerisenseConnectRetry {
    Box::into_raw(Box::new(ShimmerVerisenseConnectRetry {
        retry: ConnectRetry::new(retries),
        again: 0,
        reason: None,
        poisoned: false,
    }))
}

/// # Safety
/// `r` must come from `shimmer_host_core_verisense_connect_retry_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_connect_retry_free(
    r: *mut ShimmerVerisenseConnectRetry,
) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

/// A fresh round of attempts: what came before, a cancel among it, is forgotten.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_begin(
    r: *mut ShimmerVerisenseConnectRetry,
) -> i32 {
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        r.retry.begin();
        SHIMMER_OK
    })
}

/// The host disconnected: the attempt under way is the last.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_cancel(
    r: *mut ShimmerVerisenseConnectRetry,
) -> i32 {
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        r.retry.cancel();
        SHIMMER_OK
    })
}

/// The attempt failed: the session's ERROR cause (`SHIMMER_VERISENSE_CAUSE_*`), or -1 for anything
/// else (the link did not open, Bluetooth is off). What to do, a `SHIMMER_VERISENSE_RETRY_*`; after
/// AGAIN, `verisense_connect_retry_again` and `_reason` say which retry and why.
/// SHIMMER_ERROR_ARGUMENT for another cause.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_failed(
    r: *mut ShimmerVerisenseConnectRetry,
    cause: i32,
) -> i32 {
    let end = match cause {
        -1 => AttemptEnd::Other,
        SHIMMER_VERISENSE_CAUSE_TIMEOUT => AttemptEnd::Failed(Cause::Timeout),
        SHIMMER_VERISENSE_CAUSE_LINK_LOST => AttemptEnd::Failed(Cause::LinkLost),
        SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY => AttemptEnd::Failed(Cause::UnexpectedReply),
        SHIMMER_VERISENSE_CAUSE_REFUSED => AttemptEnd::Failed(Cause::Refused),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        r.again = 0;
        r.reason = None;
        match r.retry.failed(end) {
            VRetry::Again { retry, reason, .. } => {
                r.again = retry;
                r.reason = Some(c_string(reason));
                SHIMMER_VERISENSE_RETRY_AGAIN
            }
            VRetry::Cancelled => SHIMMER_VERISENSE_RETRY_CANCELLED,
            VRetry::GiveUp => SHIMMER_VERISENSE_RETRY_GIVE_UP,
        }
    })
}

/// After AGAIN, the retry about to be made, from 1; 0 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_again(
    r: *mut ShimmerVerisenseConnectRetry,
) -> u32 {
    with(r, 0, |r| r.again)
}

/// After AGAIN, why: "request-timeout", "gatt-disconnected" or "unexpected-response-property"; null
/// otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_connect_retry_reason(
    r: *mut ShimmerVerisenseConnectRetry,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        r.reason.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}
