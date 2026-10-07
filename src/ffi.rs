//! The C ABI: the one interface every language binds (Java, Python, C#, Swift, JavaScript through
//! WebAssembly). `include/shimmer_logandstream.h` declares it and is the reference for binding
//! authors; keep the two in step, and raise `ABI_VERSION` on any change a binding would notice.
//!
//! The host creates one protocol per link, feeds it with the input calls, and after each call
//! drains what it produced: every write (`shimmer_logandstream_next_write`), then every event
//! (`shimmer_logandstream_next_event` and the `event_` accessors). Nothing calls back into the host,
//! and nothing here blocks or keeps time. A protocol is not thread-safe: one thread at a time.
//!
//! Lengths, counts and indices are u32 (uint32_t), the same width on every platform.
//!
//! Pointers returned to the host stay valid until the next call that replaces them (the next
//! `next_write` for a write, the next `next_event` for an event's text, values and packet) or
//! until the protocol is freed. A panic inside the core never crosses into the host: the call
//! returns `SHIMMER_ERROR_INTERNAL` (or null), and the protocol refuses all further calls.

use std::collections::VecDeque;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use crate::model::Format;
use crate::protocol::{Event, LogAndStreamProtocol, Output, State, Time};

/// Raised whenever the interface changes in a way a binding would notice. 2: the data-rate test.
pub const ABI_VERSION: u32 = 2;

pub const SHIMMER_OK: i32 = 0;
/// A null protocol or pointer.
pub const SHIMMER_ERROR_ARGUMENT: i32 = -1;
/// A bug in the core: this protocol can no longer be used.
pub const SHIMMER_ERROR_INTERNAL: i32 = -2;

pub const SHIMMER_EVENT_NONE: i32 = 0;
pub const SHIMMER_EVENT_STATE_CHANGED: i32 = 1;
pub const SHIMMER_EVENT_INITIALISED: i32 = 2;
pub const SHIMMER_EVENT_SAMPLE: i32 = 3;
pub const SHIMMER_EVENT_ERROR: i32 = 4;
pub const SHIMMER_EVENT_DISCARDED: i32 = 5;
pub const SHIMMER_EVENT_LINK_LOST: i32 = 6;
pub const SHIMMER_EVENT_DATA_RATE_PROGRESS: i32 = 7;
pub const SHIMMER_EVENT_DATA_RATE_RESULT: i32 = 8;

/// One link's protocol, and what it has produced but the host has not yet drained.
pub struct ShimmerLogAndStream {
    protocol: LogAndStreamProtocol,
    writes: VecDeque<Vec<u8>>,
    events: VecDeque<Event>,
    current_write: Vec<u8>,
    current_event: Option<Event>,
    current_text: Option<CString>,
    /// A data-rate event's figures, as `DataRate::values`.
    current_rate: [f64; 7],
    /// The channels' names and units, NUL-terminated.
    channel_strings: Vec<(CString, CString)>,
    poisoned: bool,
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', " ")).expect("no NUL left")
}

fn state_code(state: State) -> i32 {
    match state {
        State::Disconnected => 0,
        State::Connecting => 1,
        State::Ready => 2,
        State::Starting => 3,
        State::Streaming => 4,
        State::Stopping => 5,
        State::Failed => 6,
        State::Testing => 7,
    }
}

impl ShimmerLogAndStream {
    fn queue(&mut self, out: Output) {
        self.writes.extend(out.writes);
        self.events.extend(out.events);
        let channels = self.protocol.channels();
        if self.channel_strings.len() != channels.len() {
            self.channel_strings = channels
                .iter()
                .map(|c| (c_string(c.name), c_string(c.units)))
                .collect();
        }
    }
}

/// Runs `f` on a protocol that is usable, turning a panic into `on_error` and poisoning it.
fn with<R>(
    p: *mut ShimmerLogAndStream,
    on_error: R,
    f: impl FnOnce(&mut ShimmerLogAndStream) -> R,
) -> R {
    // SAFETY: the host passes a pointer from shimmer_logandstream_new that it has not freed, and
    // calls on one thread at a time, as the header requires.
    let Some(p) = (unsafe { p.as_mut() }) else {
        return on_error;
    };
    if p.poisoned {
        return on_error;
    }
    match catch_unwind(AssertUnwindSafe(|| f(p))) {
        Ok(r) => r,
        Err(_) => {
            p.poisoned = true;
            on_error
        }
    }
}

/// For the input calls: queues the output, and reports what happened.
fn input(p: *mut ShimmerLogAndStream, f: impl FnOnce(&mut LogAndStreamProtocol) -> Output) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let out = f(&mut p.protocol);
        p.queue(out);
        SHIMMER_OK
    })
}

// --- The library ------------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_logandstream_abi_version() -> u32 {
    ABI_VERSION
}

/// The core's version, e.g. "0.1.0".
#[no_mangle]
pub extern "C" fn shimmer_logandstream_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

/// A buffer of `len` bytes in the library's memory, for hosts that must place input there
/// (WebAssembly). Free it with `shimmer_logandstream_buffer_free` and the same length.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_buffer_alloc(len: u32) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity((len as usize).max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must come from one `shimmer_logandstream_buffer_alloc` call, freed once.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_buffer_free(ptr: *mut u8, len: u32) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, 0, (len as usize).max(1)));
    }
}

// --- A protocol's life ------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_logandstream_new() -> *mut ShimmerLogAndStream {
    Box::into_raw(Box::new(ShimmerLogAndStream {
        protocol: LogAndStreamProtocol::new(),
        writes: VecDeque::new(),
        events: VecDeque::new(),
        current_write: Vec::new(),
        current_event: None,
        current_text: None,
        current_rate: [0.0; 7],
        channel_strings: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `p` must come from `shimmer_logandstream_new` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_free(p: *mut ShimmerLogAndStream) {
    if !p.is_null() {
        drop(Box::from_raw(p));
    }
}

// --- Input: each takes the time on both clocks (see Time) --------------------------------------

/// Call once the link is open.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_connect(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the device, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_receive(
    p: *mut ShimmerLogAndStream,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    if data.is_null() && len > 0 {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let bytes = if len == 0 {
        &[][..]
    } else {
        std::slice::from_raw_parts(data, len as usize)
    };
    input(p, |p| p.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_logandstream_next_deadline` is due (it does no harm to call it more often).
#[no_mangle]
pub extern "C" fn shimmer_logandstream_tick(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.tick(Time::new(monotonic_ms, wall_ms)))
}

#[no_mangle]
pub extern "C" fn shimmer_logandstream_start_streaming(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.start_streaming(Time::new(monotonic_ms, wall_ms)))
}

#[no_mangle]
pub extern "C" fn shimmer_logandstream_stop_streaming(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.stop_streaming(Time::new(monotonic_ms, wall_ms)))
}

/// Runs the firmware's data-rate test for `duration_ms`, from READY: DATA_RATE_PROGRESS events
/// while it runs, then one DATA_RATE_RESULT, and READY again.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_start_data_rate_test(
    p: *mut ShimmerLogAndStream,
    duration_ms: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.start_data_rate_test(duration_ms as u64, Time::new(monotonic_ms, wall_ms))
    })
}

/// The host lost the link; `reason` is UTF-8 (null for none). The protocol stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_link_lost(
    p: *mut ShimmerLogAndStream,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    input(p, |p| {
        p.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

// --- Queries ----------------------------------------------------------------------------------

/// DISCONNECTED 0, CONNECTING 1, READY 2, STARTING 3, STREAMING 4, STOPPING 5, FAILED 6, TESTING 7;
/// or an error code.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_state(p: *mut ShimmerLogAndStream) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        state_code(p.protocol.state())
    })
}

/// When to call `tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_next_deadline(p: *mut ShimmerLogAndStream) -> i64 {
    with(p, -1, |p| {
        p.protocol.next_deadline().map_or(-1, |d| d as i64)
    })
}

/// The sampling rate in Hz, from the handshake; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sampling_rate(p: *mut ShimmerLogAndStream) -> f64 {
    with(p, f64::NAN, |p| p.protocol.sampling_rate())
}

/// How many values each sample has; 0 until the handshake has read the channel list.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_channel_count(p: *mut ShimmerLogAndStream) -> u32 {
    with(p, 0, |p| p.protocol.channels().len() as u32)
}

/// Channel `i`'s name, e.g. "Accel_LN_X"; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_channel_name(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        p.channel_strings
            .get(i as usize)
            .map_or(ptr::null(), |(name, _)| name.as_ptr())
    })
}

/// Channel `i`'s units, e.g. "m/(s^2)"; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_channel_units(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        p.channel_strings
            .get(i as usize)
            .map_or(ptr::null(), |(_, units)| units.as_ptr())
    })
}

/// Channel `i`'s format: 0 calibrated, 1 raw (as the device sent it); -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_channel_format(p: *mut ShimmerLogAndStream, i: u32) -> i32 {
    with(p, -1, |p| {
        match p.protocol.channels().get(i as usize).map(|c| c.format) {
            Some(Format::Calibrated) => 0,
            Some(Format::Raw) => 1,
            None => -1,
        }
    })
}

// --- Output -----------------------------------------------------------------------------------

/// The next write to send to the device, as one write, or null if there is none; its length in
/// `len`. Writes come in the order they must be sent.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_next_write(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(p, ptr::null(), |p| match p.writes.pop_front() {
        Some(w) => {
            p.current_write = w;
            *len = p.current_write.len() as u32;
            p.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or
/// `SHIMMER_EVENT_NONE` if there is none.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_next_event(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, SHIMMER_EVENT_NONE, |p| {
        p.current_event = p.events.pop_front();
        p.current_text = match &p.current_event {
            Some(
                Event::Initialised(t)
                | Event::Error(t)
                | Event::Discarded(t)
                | Event::LinkLost(t)
                | Event::DataRateResult { message: t, .. },
            ) => Some(c_string(t)),
            _ => None,
        };
        match &p.current_event {
            Some(Event::DataRateProgress(rate)) => p.current_rate = rate.values(false),
            Some(Event::DataRateResult { rate, complete, .. }) => {
                p.current_rate = rate.values(*complete)
            }
            _ => {}
        }
        match &p.current_event {
            None => SHIMMER_EVENT_NONE,
            Some(Event::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(Event::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(Event::Sample(_)) => SHIMMER_EVENT_SAMPLE,
            Some(Event::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(Event::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(Event::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(Event::DataRateProgress(_)) => SHIMMER_EVENT_DATA_RATE_PROGRESS,
            Some(Event::DataRateResult { .. }) => SHIMMER_EVENT_DATA_RATE_RESULT,
        }
    })
}

/// The current STATE_CHANGED event's new state (as `shimmer_logandstream_state`); -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_event_state(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| match &p.current_event {
        Some(Event::StateChanged(s)) => state_code(*s),
        _ => -1,
    })
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message,
/// LINK_LOST's reason, DATA_RATE_RESULT's figures or why the test ended early. Null for other
/// events.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_event_text(p: *mut ShimmerLogAndStream) -> *const c_char {
    with(p, ptr::null(), |p| {
        p.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them; null for events without. A SAMPLE's are one per
/// channel, in channel order. DATA_RATE_PROGRESS's and DATA_RATE_RESULT's are seven: bytes, elapsed
/// ms, KiB/s, packets, missing packets, dropped bytes, and complete (1 or 0; always 0 in progress).
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_event_values(
    p: *mut ShimmerLogAndStream,
    count: *mut u32,
) -> *const f64 {
    if count.is_null() {
        return ptr::null();
    }
    *count = 0;
    with(p, ptr::null(), |p| match &p.current_event {
        Some(Event::Sample(s)) => {
            *count = s.values.len() as u32;
            s.values.as_ptr()
        }
        Some(Event::DataRateProgress(_) | Event::DataRateResult { .. }) => {
            *count = p.current_rate.len() as u32;
            p.current_rate.as_ptr()
        }
        _ => ptr::null(),
    })
}

/// The current SAMPLE event's data packet as received (without its header and checksum), `len`
/// bytes; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_event_packet(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(p, ptr::null(), |p| match &p.current_event {
        Some(Event::Sample(s)) => {
            *len = s.packet.len() as u32;
            s.packet.as_ptr()
        }
        _ => ptr::null(),
    })
}
