//! A NeuroLynQ node's C ABI (ABI 41): `neurolynq::node::NodeProtocol` behind a handle of its own,
//! fed and drained as the Span's is (`node_*`). Its events share the protocol's kinds where they
//! are the same thing (STATE_CHANGED, INITIALISED, ERROR, DISCARDED, LINK_LOST, BATTERY,
//! REAL_TIME_CLOCK) and the Span's power-on notice (POWER_ON_RESET), with the same values and
//! text, and add three: InfoMem read (NODE_INFOMEM), radio settings stored or live
//! (NODE_RADIO_SETTINGS), and how each request ended (NODE_RESULT), whose request and outcome are
//! `NodeRequest`'s and `NodeOutcome`'s fixed codes.

use std::collections::VecDeque;
use std::ffi::{c_char, CStr, CString};
use std::ptr;

use super::{
    bytes, c_string, state_code, with, Handle, SHIMMER_DEVICE_FIRMWARE_IDENTIFIER,
    SHIMMER_DEVICE_FIRMWARE_INTERNAL, SHIMMER_DEVICE_FIRMWARE_MAJOR, SHIMMER_DEVICE_FIRMWARE_MINOR,
    SHIMMER_DEVICE_HARDWARE_VERSION, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL,
    SHIMMER_EVENT_BATTERY, SHIMMER_EVENT_DISCARDED, SHIMMER_EVENT_ERROR, SHIMMER_EVENT_INITIALISED,
    SHIMMER_EVENT_LINK_LOST, SHIMMER_EVENT_NONE, SHIMMER_EVENT_POWER_ON_RESET,
    SHIMMER_EVENT_REAL_TIME_CLOCK, SHIMMER_EVENT_STATE_CHANGED, SHIMMER_OK,
    SHIMMER_SPAN_SETTING_ADDRESS, SHIMMER_SPAN_SETTING_CHANNEL, SHIMMER_SPAN_SETTING_GROUP,
    SHIMMER_SPAN_SETTING_WINDOW_TICKS,
};
use crate::neurolynq::node::{
    NodeEvent, NodeKind, NodeOutcome, NodeOutput, NodeProtocol, NodeRequest,
};
use crate::neurolynq::radio::RadioSettings;
use crate::protocol::Time;

/// InfoMem `read_infomem` read: event_values `[offset]`, node_event_bytes the bytes.
pub const SHIMMER_EVENT_NODE_INFOMEM: i32 = 50;
/// Radio settings: event_values `[channel, group, address, window_ticks, stored]`, stored 1 for
/// InfoMem's, 0 for the radio's own.
pub const SHIMMER_EVENT_NODE_RADIO_SETTINGS: i32 = 51;
/// How a request ended: event_values `[request, outcome]`, event_text.
pub const SHIMMER_EVENT_NODE_RESULT: i32 = 52;

pub const SHIMMER_NODE_KIND_SHIMMER_GQ: i32 = NodeKind::ShimmerGq as i32;
pub const SHIMMER_NODE_KIND_VERISENSE: i32 = NodeKind::VerisenseNode as i32;

pub const SHIMMER_NODE_REQUEST_READ_BATTERY: i32 = NodeRequest::ReadBattery as i32;
pub const SHIMMER_NODE_REQUEST_READ_REAL_TIME_CLOCK: i32 = NodeRequest::ReadRealTimeClock as i32;
pub const SHIMMER_NODE_REQUEST_SET_REAL_TIME_CLOCK: i32 = NodeRequest::SetRealTimeClock as i32;
pub const SHIMMER_NODE_REQUEST_READ_CLOCK_SET_TIME: i32 = NodeRequest::ReadClockSetTime as i32;
pub const SHIMMER_NODE_REQUEST_READ_INFOMEM: i32 = NodeRequest::ReadInfoMem as i32;
pub const SHIMMER_NODE_REQUEST_WRITE_INFOMEM: i32 = NodeRequest::WriteInfoMem as i32;
pub const SHIMMER_NODE_REQUEST_READ_RADIO_SETTINGS: i32 = NodeRequest::ReadRadioSettings as i32;
pub const SHIMMER_NODE_REQUEST_READ_LIVE_RADIO_SETTINGS: i32 =
    NodeRequest::ReadLiveRadioSettings as i32;
pub const SHIMMER_NODE_REQUEST_WRITE_RADIO_SETTINGS: i32 = NodeRequest::WriteRadioSettings as i32;
pub const SHIMMER_NODE_REQUEST_SET_LED: i32 = NodeRequest::SetLed as i32;
pub const SHIMMER_NODE_REQUEST_ENTER_BOOTLOADER: i32 = NodeRequest::EnterBootloader as i32;

pub const SHIMMER_NODE_COMPLETE: i32 = NodeOutcome::Complete as i32;
pub const SHIMMER_NODE_BAD_COMMAND: i32 = NodeOutcome::BadCommand as i32;
pub const SHIMMER_NODE_BAD_ARGUMENT: i32 = NodeOutcome::BadArgument as i32;
pub const SHIMMER_NODE_BAD_CRC: i32 = NodeOutcome::BadCrc as i32;
pub const SHIMMER_NODE_UNANSWERED: i32 = NodeOutcome::Unanswered as i32;
pub const SHIMMER_NODE_DAMAGED_REPLY: i32 = NodeOutcome::DamagedReply as i32;
pub const SHIMMER_NODE_MALFORMED_REPLY: i32 = NodeOutcome::MalformedReply as i32;
pub const SHIMMER_NODE_UNFINISHED: i32 = NodeOutcome::Unfinished as i32;
pub const SHIMMER_NODE_NOT_SENT: i32 = NodeOutcome::NotSent as i32;
pub const SHIMMER_NODE_NOT_STORED: i32 = NodeOutcome::NotStored as i32;

/// node_set_led's states: bit 1 the host holds the LED, bit 0 its state.
pub const SHIMMER_NODE_LED_RELEASE: i32 = crate::neurolynq::node::LED_RELEASE as i32;
pub const SHIMMER_NODE_LED_HOLD_OFF: i32 = crate::neurolynq::node::LED_HOLD_OFF as i32;
pub const SHIMMER_NODE_LED_HOLD_ON: i32 = crate::neurolynq::node::LED_HOLD_ON as i32;

/// node_board's items: the identity page's first three bytes.
pub const SHIMMER_NODE_BOARD_ID: i32 = 0;
pub const SHIMMER_NODE_BOARD_REVISION: i32 = 1;
pub const SHIMMER_NODE_BOARD_SPECIAL_REVISION: i32 = 2;

/// One node's port, and what it has produced but the host has not yet drained.
pub struct ShimmerNode {
    node: NodeProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    events: VecDeque<NodeEvent>,
    current: Option<NodeEvent>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    current_mac: CString,
    poisoned: bool,
}

impl Handle for ShimmerNode {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

fn settings_values(s: &RadioSettings, stored: bool) -> Vec<f64> {
    vec![
        f64::from(s.channel),
        f64::from(s.group),
        f64::from(s.address),
        f64::from(s.window_ticks),
        if stored { 1.0 } else { 0.0 },
    ]
}

impl ShimmerNode {
    fn queue(&mut self, out: NodeOutput) {
        self.writes.extend(out.writes);
        self.events.extend(out.events);
    }

    /// Makes the next event current; its kind.
    fn next_event(&mut self) -> i32 {
        self.current = self.events.pop_front();
        self.current_text = match &self.current {
            Some(
                NodeEvent::Initialised(t)
                | NodeEvent::Error(t)
                | NodeEvent::Discarded(t)
                | NodeEvent::LinkLost(t)
                | NodeEvent::RequestResult { text: t, .. },
            ) => Some(c_string(t)),
            Some(NodeEvent::Battery(b)) => Some(c_string(&b.summary())),
            _ => None,
        };
        self.current_values = match &self.current {
            Some(NodeEvent::Battery(b)) => b.values().to_vec(),
            Some(NodeEvent::RealTimeClock(ms)) => vec![*ms as f64],
            Some(NodeEvent::InfoMem { offset, .. }) => vec![f64::from(*offset)],
            Some(NodeEvent::RadioSettings { settings, stored }) => {
                settings_values(settings, *stored)
            }
            Some(NodeEvent::RequestResult {
                request, outcome, ..
            }) => vec![*request as i32 as f64, *outcome as i32 as f64],
            _ => Vec::new(),
        };
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(NodeEvent::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(NodeEvent::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(NodeEvent::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(NodeEvent::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(NodeEvent::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(NodeEvent::Battery(_)) => SHIMMER_EVENT_BATTERY,
            Some(NodeEvent::RealTimeClock(_)) => SHIMMER_EVENT_REAL_TIME_CLOCK,
            Some(NodeEvent::InfoMem { .. }) => SHIMMER_EVENT_NODE_INFOMEM,
            Some(NodeEvent::RadioSettings { .. }) => SHIMMER_EVENT_NODE_RADIO_SETTINGS,
            Some(NodeEvent::PowerOnReset) => SHIMMER_EVENT_POWER_ON_RESET,
            Some(NodeEvent::RequestResult { .. }) => SHIMMER_EVENT_NODE_RESULT,
        }
    }
}

/// For the node's input calls: queues the output, and reports what happened.
fn node_input(n: *mut ShimmerNode, f: impl FnOnce(&mut NodeProtocol) -> NodeOutput) -> i32 {
    if n.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(n, SHIMMER_ERROR_INTERNAL, |n| {
        let out = f(&mut n.node);
        n.queue(out);
        SHIMMER_OK
    })
}

/// A call with an argument from the host that must fit `T`: SHIMMER_ERROR_ARGUMENT if it does not.
fn node_input_with<T: TryFrom<u32>>(
    n: *mut ShimmerNode,
    value: u32,
    f: impl FnOnce(&mut NodeProtocol, T) -> NodeOutput,
) -> i32 {
    match T::try_from(value) {
        Ok(v) => node_input(n, |p| f(p, v)),
        Err(_) => SHIMMER_ERROR_ARGUMENT,
    }
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_node_new() -> *mut ShimmerNode {
    Box::into_raw(Box::new(ShimmerNode {
        node: NodeProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        events: VecDeque::new(),
        current: None,
        current_text: None,
        current_values: Vec::new(),
        current_mac: CString::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `n` must come from `shimmer_host_core_node_new` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_node_free(n: *mut ShimmerNode) {
    if !n.is_null() {
        drop(Box::from_raw(n));
    }
}

/// Call once the port is open: READ VER, which must name a node, then MAC, CARD_ID and the stored
/// radio settings; then NODE_RADIO_SETTINGS (stored), INITIALISED and READY, or an ERROR and
/// FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_connect(
    n: *mut ShimmerNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| p.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the node, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_node_receive(
    n: *mut ShimmerNode,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| p.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_host_core_node_next_deadline` is due: a reply not come.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_tick(
    n: *mut ShimmerNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| p.tick(Time::new(monotonic_ms, wall_ms)))
}

/// The port went away; `reason` is UTF-8 (null for none). Every request not yet ended ends
/// UNFINISHED (or NOT_SENT, if it was not to be sent), and the handle stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_node_link_lost(
    n: *mut ShimmerNode,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    node_input(n, |p| {
        p.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ BAT VALUE: a BATTERY, then a NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_read_battery(
    n: *mut ShimmerNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| p.read_battery(Time::new(monotonic_ms, wall_ms)))
}

/// READ CURR_LOCAL_TIME: a REAL_TIME_CLOCK, then a NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_read_real_time_clock(
    n: *mut ShimmerNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.read_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE RTC_CFG_TIME, stamped with `wall_ms` of the call that sends it: a NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_set_real_time_clock(
    n: *mut ShimmerNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.set_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// READ RTC_CFG_TIME: a NODE_RESULT; node_clock_set_time from then on.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_read_clock_set_time(
    n: *mut ShimmerNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.read_clock_set_time(Time::new(monotonic_ms, wall_ms))
    })
}

/// InfoMem from `offset`, `len` bytes, in requests of up to 128: a NODE_INFOMEM, then a
/// NODE_RESULT. A range of no bytes or past 512 ends NOT_SENT; either value past 65535 is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_read_infomem(
    n: *mut ShimmerNode,
    offset: u32,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(offset), Ok(len)) = (u16::try_from(offset), u16::try_from(len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| {
        p.read_infomem(offset, len, Time::new(monotonic_ms, wall_ms))
    })
}

/// `len` bytes into InfoMem at `offset`, in requests of up to 128, each ACKed: a NODE_RESULT. The
/// node keeps its own MAC (224 to 229). A range of no bytes or past 512 ends NOT_SENT; an offset
/// past 65535 is SHIMMER_ERROR_ARGUMENT.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_node_write_infomem(
    n: *mut ShimmerNode,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let Ok(offset) = u16::try_from(offset) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| {
        p.write_infomem(offset, data, Time::new(monotonic_ms, wall_ms))
    })
}

/// The settings InfoMem holds (0x0100): a NODE_RADIO_SETTINGS (stored), then a NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_read_radio_settings(
    n: *mut ShimmerNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.read_radio_settings(Time::new(monotonic_ms, wall_ms))
    })
}

/// The radio's own settings (READ RADIO_802154 SETTINGS): a NODE_RADIO_SETTINGS (live), then a
/// NODE_RESULT. A ShimmerGQ's are zero until its radio first starts, and stale after a write.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_read_live_radio_settings(
    n: *mut ShimmerNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.read_live_radio_settings(Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE RADIO_802154 SETTINGS, then InfoMem read back: a NODE_RADIO_SETTINGS (stored) of what
/// was read back, then a NODE_RESULT, NOT_STORED if it differs. A channel outside 11 to 26, and
/// address 0 or 0xFFFF, end NOT_SENT; a value that does not fit its field (a channel over 255,
/// the others over 65535) is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_write_radio_settings(
    n: *mut ShimmerNode,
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
    node_input(n, |p| {
        p.write_radio_settings(settings, Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE TOGGLE_LED0 with SHIMMER_NODE_LED_ `state`, then read back: a NODE_RESULT, NOT_STORED if
/// it differs. Another state up to 255 ends NOT_SENT; past 255 is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_set_led(
    n: *mut ShimmerNode,
    state: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input_with(n, state, |p, s: u8| {
        p.set_led(s, Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE ENTER_BOOTLOADER after `seconds` (0: at once): a NODE_RESULT; the node then restarts, and
/// the link goes with it. NOT_SENT to a ShimmerGQ; past 255 is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_enter_bootloader(
    n: *mut ShimmerNode,
    seconds: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input_with(n, seconds, |p, s: u8| {
        p.enter_bootloader(s, Time::new(monotonic_ms, wall_ms))
    })
}

/// The state, as `shimmer_host_core_state` gives a protocol's; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_state(n: *mut ShimmerNode) -> i32 {
    if n.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(n, SHIMMER_ERROR_INTERNAL, |n| state_code(n.node.state()))
}

/// When to call `node_tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_next_deadline(n: *mut ShimmerNode) -> i64 {
    with(n, -1, |n| n.node.next_deadline().map_or(-1, |t| t as i64))
}

/// SHIMMER_NODE_KIND_SHIMMER_GQ or _VERISENSE once READ VER named a node; -1 before, and for
/// another device.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_kind(n: *mut ShimmerNode) -> i32 {
    with(n, -1, |n| n.node.kind().map_or(-1, |k| k as i32))
}

/// The node's version, as READ VER gave it: SHIMMER_DEVICE_HARDWARE_VERSION to
/// _FIRMWARE_INTERNAL; -1 until a node has answered READ VER (another device's answer is not
/// kept), or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_version(n: *mut ShimmerNode, item: i32) -> i32 {
    with(n, -1, |n| match n.node.version() {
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

/// The node's MAC, twelve hex digits in capitals; null before READ MAC answered. Valid until the
/// next call on this handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_mac(n: *mut ShimmerNode) -> *const c_char {
    with(n, ptr::null(), |n| match n.node.mac() {
        None => ptr::null(),
        Some(mac) => {
            n.current_mac = c_string(mac);
            n.current_mac.as_ptr()
        }
    })
}

/// A SHIMMER_NODE_BOARD_ item of its identity page; -1 before READ CARD_ID answered, or for
/// another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_board(n: *mut ShimmerNode, item: i32) -> i32 {
    with(n, -1, |n| match (n.node.board(), usize::try_from(item)) {
        (Some(board), Ok(i)) if i < board.len() => i32::from(board[i]),
        _ => -1,
    })
}

/// A SHIMMER_SPAN_SETTING_ item of the radio settings InfoMem holds, as last read; -1 before, or
/// for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_stored_settings(n: *mut ShimmerNode, item: i32) -> i32 {
    with(n, -1, |n| match n.node.stored_settings() {
        None => -1,
        Some(v) => match item {
            SHIMMER_SPAN_SETTING_CHANNEL => i32::from(v.channel),
            SHIMMER_SPAN_SETTING_GROUP => i32::from(v.group),
            SHIMMER_SPAN_SETTING_ADDRESS => i32::from(v.address),
            SHIMMER_SPAN_SETTING_WINDOW_TICKS => i32::from(v.window_ticks),
            _ => -1,
        },
    })
}

/// When the node's clock was set, in ms since 1970, as `node_read_clock_set_time` last read it
/// (0: not set since the node started); -1 before.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_clock_set_time(n: *mut ShimmerNode) -> i64 {
    with(n, -1, |n| n.node.clock_set_time().unwrap_or(-1))
}

/// The next write to send to the node, as one write, or null if there is none.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_node_next_write(
    n: *mut ShimmerNode,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(n, ptr::null(), |n| match n.writes.pop_front() {
        Some(w) => {
            n.current_write = w;
            *len = n.current_write.len() as u32;
            n.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_next_event(n: *mut ShimmerNode) -> i32 {
    with(n, SHIMMER_EVENT_NONE, |n| n.next_event())
}

/// The current STATE_CHANGED event's new state; -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_event_state(n: *mut ShimmerNode) -> i32 {
    with(n, -1, |n| match &n.current {
        Some(NodeEvent::StateChanged(state)) => state_code(*state),
        _ => -1,
    })
}

/// The current event's text: INITIALISED's summary, ERROR's and DISCARDED's message, LINK_LOST's
/// reason, BATTERY's summary and NODE_RESULT's text. Null for others.
#[no_mangle]
pub extern "C" fn shimmer_host_core_node_event_text(n: *mut ShimmerNode) -> *const c_char {
    with(n, ptr::null(), |n| {
        n.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them (each event kind says which). Null for events
/// without.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_node_event_values(
    n: *mut ShimmerNode,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(n, ptr::null(), |n| {
        if n.current_values.is_empty() {
            return ptr::null();
        }
        *count = n.current_values.len() as u32;
        n.current_values.as_ptr()
    })
}

/// The current NODE_INFOMEM's bytes, `len` of them; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_node_event_bytes(
    n: *mut ShimmerNode,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(n, ptr::null(), |n| match &n.current {
        Some(NodeEvent::InfoMem { bytes, .. }) if !bytes.is_empty() => {
            *len = bytes.len() as u32;
            bytes.as_ptr()
        }
        _ => ptr::null(),
    })
}
