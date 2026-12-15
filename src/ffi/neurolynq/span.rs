//! The NeuroLynQ Span's C ABI (ABI 41): `neurolynq::span::SpanProtocol` behind a handle of its own,
//! fed and drained as a protocol is (`neurolynq_span_*`). Its events share the protocol's kinds
//! where they are the same thing (STATE_CHANGED, INITIALISED, ERROR, DISCARDED, LINK_LOST), with
//! the same
//! text, and add seven: the Span's settings, a spectrum scan, a node's reading, a node's status,
//! any other radio frame, the Span's restart, and how each request ended (NEUROLYNQ_SPAN_RESULT),
//! whose request and outcome are `SpanRequest`'s and `SpanOutcome`'s fixed codes.

use std::collections::VecDeque;
use std::ffi::{c_char, CStr, CString};
use std::ptr;

use crate::common::time::Time;
use crate::ffi::{
    bytes, c_string, state_code, with, Handle, SHIMMER_DEVICE_FIRMWARE_IDENTIFIER,
    SHIMMER_DEVICE_FIRMWARE_INTERNAL, SHIMMER_DEVICE_FIRMWARE_MAJOR, SHIMMER_DEVICE_FIRMWARE_MINOR,
    SHIMMER_DEVICE_HARDWARE_VERSION, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL,
    SHIMMER_EVENT_DISCARDED, SHIMMER_EVENT_ERROR, SHIMMER_EVENT_INITIALISED,
    SHIMMER_EVENT_LINK_LOST, SHIMMER_EVENT_NONE, SHIMMER_EVENT_STATE_CHANGED, SHIMMER_OK,
};
use crate::neurolynq::radio::RadioSettings;
use crate::neurolynq::span::{
    Received, SpanEvent, SpanOutcome, SpanOutput, SpanProtocol, SpanRequest,
};

/// The Span's radio settings: values `[channel, group, address, window_ticks]`.
pub const SHIMMER_EVENT_NEUROLYNQ_SPAN_SETTINGS: i32 = 43;
/// A spectrum scan: 86 values, dBm from 2400 MHz in 1 MHz steps, NaN for a point not measured.
pub const SHIMMER_EVENT_NEUROLYNQ_SPECTRUM: i32 = 44;
/// A node's reading: the radio frame's values, then `[gsr_range, gsr_adc, heart_rate]`, the heart
/// rate -1 for none.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_DATA: i32 = 45;
/// A node's status: the radio frame's values, then `[status, battery_adc, charger, used_kib]`,
/// used_kib -1 when the node sent none.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STATUS: i32 = 46;
/// Any other radio frame addressed to the Span: values `[destination, source, am, rssi_raw,
/// rssi_dbm, monotonic_ms, wall_ms]`, the times when its last byte was passed to
/// `neurolynq_span_receive`. `neurolynq_span_event_bytes` gives its radio payload after the AM id,
/// for these three kinds.
pub const SHIMMER_EVENT_NEUROLYNQ_RADIO_FRAME: i32 = 47;
/// The Span restarted: no values.
pub const SHIMMER_EVENT_NEUROLYNQ_POWER_ON_RESET: i32 = 48;
/// How a Span request ended: values `[request, outcome]`, and the text.
pub const SHIMMER_EVENT_NEUROLYNQ_SPAN_RESULT: i32 = 49;

pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_READ_SETTINGS: i32 = SpanRequest::ReadSettings as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_WRITE_SETTINGS: i32 = SpanRequest::WriteSettings as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_SPECTRUM_SCAN: i32 = SpanRequest::SpectrumScan as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_SEND: i32 = SpanRequest::Send as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_REQUEST_DATA: i32 = SpanRequest::RequestData as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_REQUEST_STATUS: i32 = SpanRequest::RequestStatus as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_START_RECORDING: i32 = SpanRequest::StartRecording as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_STOP_RECORDING: i32 = SpanRequest::StopRecording as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_STOP_ALL: i32 = SpanRequest::StopAll as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_TEST_COMMAND: i32 = SpanRequest::TestCommand as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_REQUEST_SYNC: i32 = SpanRequest::Sync as i32;

pub const SHIMMER_NEUROLYNQ_SPAN_COMPLETE: i32 = SpanOutcome::Complete as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_BAD_COMMAND: i32 = SpanOutcome::BadCommand as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_BAD_ARGUMENT: i32 = SpanOutcome::BadArgument as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_BAD_CRC: i32 = SpanOutcome::BadCrc as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_UNANSWERED: i32 = SpanOutcome::Unanswered as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_DAMAGED_REPLY: i32 = SpanOutcome::DamagedReply as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_MALFORMED_REPLY: i32 = SpanOutcome::MalformedReply as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_UNFINISHED: i32 = SpanOutcome::Unfinished as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_NOT_SENT: i32 = SpanOutcome::NotSent as i32;
pub const SHIMMER_NEUROLYNQ_SPAN_NOT_APPLIED: i32 = SpanOutcome::NotApplied as i32;

/// `neurolynq_span_settings`'s items.
pub const SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL: i32 = 0;
pub const SHIMMER_NEUROLYNQ_SPAN_SETTING_GROUP: i32 = 1;
pub const SHIMMER_NEUROLYNQ_SPAN_SETTING_ADDRESS: i32 = 2;
pub const SHIMMER_NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS: i32 = 3;

/// One Span's port, and what it has produced but the host has not yet drained.
pub struct ShimmerNeuroLynqSpan {
    span: SpanProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    events: VecDeque<SpanEvent>,
    current: Option<SpanEvent>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerNeuroLynqSpan {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A radio frame's values, as every radio event starts with them.
fn frame_values(r: &Received) -> Vec<f64> {
    let f = &r.frame;
    vec![
        f64::from(f.destination),
        f64::from(f.source),
        f64::from(f.am),
        f64::from(f.rssi_raw),
        f64::from(f.rssi_dbm()),
        r.at.monotonic_ms as f64,
        r.at.wall_ms as f64,
    ]
}

fn settings_values(s: &RadioSettings) -> Vec<f64> {
    vec![
        f64::from(s.channel),
        f64::from(s.group),
        f64::from(s.address),
        f64::from(s.window_ticks),
    ]
}

impl ShimmerNeuroLynqSpan {
    fn queue(&mut self, out: SpanOutput) {
        self.writes.extend(out.writes);
        self.events.extend(out.events);
    }

    /// Makes the next event current; its kind.
    fn next_event(&mut self) -> i32 {
        self.current = self.events.pop_front();
        self.current_text = match &self.current {
            Some(
                SpanEvent::Initialised(t)
                | SpanEvent::Error(t)
                | SpanEvent::Discarded(t)
                | SpanEvent::LinkLost(t)
                | SpanEvent::RequestResult { text: t, .. },
            ) => Some(c_string(t)),
            _ => None,
        };
        self.current_values = match &self.current {
            Some(SpanEvent::Settings(s)) => settings_values(s),
            Some(SpanEvent::Spectrum(points)) => points
                .iter()
                .map(|p| p.map_or(f64::NAN, f64::from))
                .collect(),
            Some(SpanEvent::NodeData { received, data }) => {
                let mut v = frame_values(received);
                v.push(f64::from(data.gsr_range));
                v.push(f64::from(data.gsr_adc));
                v.push(data.heart_rate.map_or(-1.0, f64::from));
                v
            }
            Some(SpanEvent::NodeStatus { received, status }) => {
                let mut v = frame_values(received);
                v.push(f64::from(status.status));
                v.push(f64::from(status.battery_adc));
                v.push(f64::from(status.charger));
                v.push(status.used_kib.map_or(-1.0, f64::from));
                v
            }
            Some(SpanEvent::RadioFrame(received)) => frame_values(received),
            Some(SpanEvent::RequestResult {
                request, outcome, ..
            }) => vec![*request as i32 as f64, *outcome as i32 as f64],
            _ => Vec::new(),
        };
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(SpanEvent::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(SpanEvent::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(SpanEvent::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(SpanEvent::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(SpanEvent::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(SpanEvent::Settings(_)) => SHIMMER_EVENT_NEUROLYNQ_SPAN_SETTINGS,
            Some(SpanEvent::Spectrum(_)) => SHIMMER_EVENT_NEUROLYNQ_SPECTRUM,
            Some(SpanEvent::NodeData { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_DATA,
            Some(SpanEvent::NodeStatus { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_STATUS,
            Some(SpanEvent::RadioFrame(_)) => SHIMMER_EVENT_NEUROLYNQ_RADIO_FRAME,
            Some(SpanEvent::PowerOnReset) => SHIMMER_EVENT_NEUROLYNQ_POWER_ON_RESET,
            Some(SpanEvent::RequestResult { .. }) => SHIMMER_EVENT_NEUROLYNQ_SPAN_RESULT,
        }
    }
}

/// For the Span's input calls: queues the output, and reports what happened.
fn span_input(
    s: *mut ShimmerNeuroLynqSpan,
    f: impl FnOnce(&mut SpanProtocol) -> SpanOutput,
) -> i32 {
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        let out = f(&mut s.span);
        s.queue(out);
        SHIMMER_OK
    })
}

/// A radio address from the host, or None for one over 0xFFFF.
fn address(a: u32) -> Option<u16> {
    u16::try_from(a).ok()
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_new() -> *mut ShimmerNeuroLynqSpan {
    Box::into_raw(Box::new(ShimmerNeuroLynqSpan {
        span: SpanProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        events: VecDeque::new(),
        current: None,
        current_text: None,
        current_values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety `s` must come from `shimmer_host_core_neurolynq_span_new` and not be used afterwards.
/// Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_span_free(s: *mut ShimmerNeuroLynqSpan) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// Call once the port is open: READ VER, which must name a Span, then READ SETTINGS; then
/// NEUROLYNQ_SPAN_SETTINGS, INITIALISED and READY, or an ERROR and FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_connect(
    s: *mut ShimmerNeuroLynqSpan,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    span_input(s, |s| s.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the Span, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_span_receive(
    s: *mut ShimmerNeuroLynqSpan,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    span_input(s, |s| s.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_host_core_neurolynq_span_next_deadline` is due: a reply or a node's answer
/// not come, or a broadcast's sweep over.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_tick(
    s: *mut ShimmerNeuroLynqSpan,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    span_input(s, |s| s.tick(Time::new(monotonic_ms, wall_ms)))
}

/// The port went away; `reason` is UTF-8 (null for none). Every request not yet ended ends
/// UNFINISHED, and the handle stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_span_link_lost(
    s: *mut ShimmerNeuroLynqSpan,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    span_input(s, |s| {
        s.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ SETTINGS: a NEUROLYNQ_SPAN_SETTINGS, then a NEUROLYNQ_SPAN_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_read_settings(
    s: *mut ShimmerNeuroLynqSpan,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    span_input(s, |s| s.read_settings(Time::new(monotonic_ms, wall_ms)))
}

/// WRITE SETTINGS and read them back: a NEUROLYNQ_SPAN_SETTINGS of what was read back, then a
/// NEUROLYNQ_SPAN_RESULT, NOT_APPLIED if it differs. A channel outside 11 to 26 ends NOT_SENT; a
/// value that does not fit its field (a channel over 255, the others over 65535) is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_write_settings(
    s: *mut ShimmerNeuroLynqSpan,
    channel: u32,
    group: u32,
    address: u32,
    window_ticks: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(channel), Ok(group), Ok(address), Ok(window_ticks)) = (
        u8::try_from(channel),
        u16::try_from(group),
        u16::try_from(address),
        u16::try_from(window_ticks),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let settings = RadioSettings {
        channel,
        group,
        address,
        window_ticks,
    };
    span_input(s, |s| {
        s.write_settings(settings, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ SPECTRUM_SCAN: a NEUROLYNQ_SPECTRUM, then a NEUROLYNQ_SPAN_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_spectrum_scan(
    s: *mut ShimmerNeuroLynqSpan,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    span_input(s, |s| s.spectrum_scan(Time::new(monotonic_ms, wall_ms)))
}

/// Sends a radio payload, AM id first, to `destination` (0xFFFF every node): a
/// NEUROLYNQ_SPAN_RESULT once written, or for a broadcast once its sweep is over. A payload empty
/// or over 116 bytes ends NOT_SENT. An address over 0xFFFF is SHIMMER_ERROR_ARGUMENT.
///
/// # Safety
/// `payload` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_span_send(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    payload: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Some(destination), Some(payload)) = (address(destination), bytes(payload, len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    span_input(s, |s| {
        s.send(destination, payload, Time::new(monotonic_ms, wall_ms))
    })
}

/// A radio command to `destination` (0xFFFF every node), which ends with the node's answer, or
/// for a broadcast with its sweep; an address over 0xFFFF is SHIMMER_ERROR_ARGUMENT.
fn radio_command(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    f: impl FnOnce(&mut SpanProtocol, u16) -> SpanOutput,
) -> i32 {
    let Some(destination) = address(destination) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    span_input(s, |s| f(s, destination))
}

/// GET_DATA: a node answers RSP_DATA (NEUROLYNQ_NODE_DATA), or RSP_STATUS while it starts sensing.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_request_data(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    radio_command(s, destination, |s, d| {
        s.request_data(d, Time::new(monotonic_ms, wall_ms))
    })
}

/// GET_STATUS: a node answers RSP_STATUS (NEUROLYNQ_NODE_STATUS).
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_request_status(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    radio_command(s, destination, |s, d| {
        s.request_status(d, Time::new(monotonic_ms, wall_ms))
    })
}

/// STARTSTOP, starting recording session `session` (1 to 65535; 0 ends NOT_SENT, over 65535 is
/// SHIMMER_ERROR_ARGUMENT).
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_start_recording(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    session: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(session) = u16::try_from(session) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    radio_command(s, destination, |s, d| {
        s.start_recording(d, session, Time::new(monotonic_ms, wall_ms))
    })
}

/// STARTSTOP, stopping recording and leaving the node sensing.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_stop_recording(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    radio_command(s, destination, |s, d| {
        s.stop_recording(d, Time::new(monotonic_ms, wall_ms))
    })
}

/// STARTSTOP, stopping sensing, recording and streaming.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_stop_all(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    radio_command(s, destination, |s, d| {
        s.stop_all(d, Time::new(monotonic_ms, wall_ms))
    })
}

/// TEST_COMMAND `sub` (1 to 5, another ends NOT_SENT), with `led` after SET_LED (5). A `sub` or
/// `led` over 255 is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_test_command(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    sub: u32,
    led: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(sub), Ok(led)) = (u8::try_from(sub), u8::try_from(led)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    radio_command(s, destination, |s, d| {
        s.test_command(d, sub, led, Time::new(monotonic_ms, wall_ms))
    })
}

/// SYNC, stamped with the wall clock of the call that sends it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_sync(
    s: *mut ShimmerNeuroLynqSpan,
    destination: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    radio_command(s, destination, |s, d| {
        s.sync(d, Time::new(monotonic_ms, wall_ms))
    })
}

/// Times a broadcast's sweep for nodes up to `highest_address` answering in windows of
/// `window_ticks`; 131 and 50 by default. Values over 65535 are SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_set_sweep(
    s: *mut ShimmerNeuroLynqSpan,
    window_ticks: u32,
    highest_address: u32,
) -> i32 {
    let (Ok(window_ticks), Ok(highest_address)) =
        (u16::try_from(window_ticks), u16::try_from(highest_address))
    else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        s.span.set_sweep(window_ticks, highest_address);
        SHIMMER_OK
    })
}

/// The state, as `shimmer_host_core_logandstream_state` gives a protocol's; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_state(s: *mut ShimmerNeuroLynqSpan) -> i32 {
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| state_code(s.span.state()))
}

/// When to call `neurolynq_span_tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_next_deadline(
    s: *mut ShimmerNeuroLynqSpan,
) -> i64 {
    with(s, -1, |s| s.span.next_deadline().map_or(-1, |t| t as i64))
}

/// The Span's version, as READ VER gave it: SHIMMER_DEVICE_HARDWARE_VERSION (7),
/// _FIRMWARE_IDENTIFIER (11), _FIRMWARE_MAJOR, _FIRMWARE_MINOR or _FIRMWARE_INTERNAL; -1 until a
/// Span has answered READ VER (another device's answer is not kept), or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_version(
    s: *mut ShimmerNeuroLynqSpan,
    item: i32,
) -> i32 {
    with(s, -1, |s| match s.span.version() {
        None => -1,
        Some(v) => match item {
            SHIMMER_DEVICE_HARDWARE_VERSION => i32::from(v.hardware),
            SHIMMER_DEVICE_FIRMWARE_IDENTIFIER => i32::from(v.firmware_id),
            SHIMMER_DEVICE_FIRMWARE_MAJOR => i32::from(v.major),
            SHIMMER_DEVICE_FIRMWARE_MINOR => i32::from(v.minor),
            SHIMMER_DEVICE_FIRMWARE_INTERNAL => i32::from(v.internal),
            _ => -1,
        },
    })
}

/// The Span's settings as last read: SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL, _GROUP, _ADDRESS or
/// _WINDOW_TICKS; -1 before they are read, or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_settings(
    s: *mut ShimmerNeuroLynqSpan,
    item: i32,
) -> i32 {
    with(s, -1, |s| match s.span.settings() {
        None => -1,
        Some(v) => match item {
            SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL => i32::from(v.channel),
            SHIMMER_NEUROLYNQ_SPAN_SETTING_GROUP => i32::from(v.group),
            SHIMMER_NEUROLYNQ_SPAN_SETTING_ADDRESS => i32::from(v.address),
            SHIMMER_NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS => i32::from(v.window_ticks),
            _ => -1,
        },
    })
}

/// The next write to send to the Span, as one write, or null if there is none.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_span_next_write(
    s: *mut ShimmerNeuroLynqSpan,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(s, ptr::null(), |s| match s.writes.pop_front() {
        Some(w) => {
            s.current_write = w;
            *len = s.current_write.len() as u32;
            s.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_next_event(s: *mut ShimmerNeuroLynqSpan) -> i32 {
    with(s, SHIMMER_EVENT_NONE, |s| s.next_event())
}

/// The current STATE_CHANGED event's new state; -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_event_state(
    s: *mut ShimmerNeuroLynqSpan,
) -> i32 {
    with(s, -1, |s| match &s.current {
        Some(SpanEvent::StateChanged(state)) => state_code(*state),
        _ => -1,
    })
}

/// The current event's text: INITIALISED's summary, ERROR's and DISCARDED's message, LINK_LOST's
/// reason and NEUROLYNQ_SPAN_RESULT's text. Null for others.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_span_event_text(
    s: *mut ShimmerNeuroLynqSpan,
) -> *const c_char {
    with(s, ptr::null(), |s| {
        s.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them (each event kind says which). Null for events
/// without.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_span_event_values(
    s: *mut ShimmerNeuroLynqSpan,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(s, ptr::null(), |s| {
        if s.current_values.is_empty() {
            return ptr::null();
        }
        *count = s.current_values.len() as u32;
        s.current_values.as_ptr()
    })
}

/// The current NEUROLYNQ_NODE_DATA's, NEUROLYNQ_NODE_STATUS's or NEUROLYNQ_RADIO_FRAME's radio
/// payload after its AM id, `len` bytes; null for other events, and for a frame with nothing after
/// its AM id.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_span_event_bytes(
    s: *mut ShimmerNeuroLynqSpan,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| {
        let data = match &s.current {
            Some(
                SpanEvent::NodeData { received, .. }
                | SpanEvent::NodeStatus { received, .. }
                | SpanEvent::RadioFrame(received),
            ) => &received.frame.data,
            _ => return ptr::null(),
        };
        if data.is_empty() {
            return ptr::null();
        }
        *len = data.len() as u32;
        data.as_ptr()
    })
}
