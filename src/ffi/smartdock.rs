//! The C ABI of the Consensys Base6's and Base15's own protocol.

use crate::ffi::*;

// --- A multi-slot dock's own protocol (ABI 18) ---------------------------------------------------
//
// A Base6 or a Base15 through its command port (`smart_dock`): a handle of its own, fed and
// drained as a protocol is. Its events share the protocol's kinds where they are the same thing
// (STATE_CHANGED, INITIALISED, ERROR, DISCARDED, LINK_LOST), with the same text, and add four: the
// slots that hold a Shimmer, the slot routed to the Shimmer's UART, the base's restart, and how
// each request ended (SMARTDOCK_RESULT), whose request and outcome are `SmartDockRequest`'s and
// `SmartDockOutcome`'s fixed codes. The slot's Shimmer is then a dock's (`dock_*`), on the base's
// other port.

/// Which slots hold a Shimmer: values one per slot, slot 1 first, each 1 or 0.
pub const SHIMMER_EVENT_SMARTDOCK_OCCUPANCY: i32 = 21;
/// The slot routed to the Shimmer's UART: values `[slot, access]`, `[0, -1]` for none.
pub const SHIMMER_EVENT_SMARTDOCK_ACTIVE_SLOT: i32 = 22;
/// The base restarted, and routes no slot.
pub const SHIMMER_EVENT_SMARTDOCK_RESTARTED: i32 = 23;
/// How a base request ended: values `[request, outcome]`, and the text.
pub const SHIMMER_EVENT_SMARTDOCK_RESULT: i32 = 24;

pub const SHIMMER_SMARTDOCK_REQUEST_READ_OCCUPANCY: i32 = SmartDockRequest::ReadOccupancy as i32;
pub const SHIMMER_SMARTDOCK_REQUEST_READ_ACTIVE_SLOT: i32 = SmartDockRequest::ReadActiveSlot as i32;
pub const SHIMMER_SMARTDOCK_REQUEST_SELECT_SLOT: i32 = SmartDockRequest::SelectSlot as i32;
pub const SHIMMER_SMARTDOCK_REQUEST_DISCONNECT_ALL_SLOTS: i32 =
    SmartDockRequest::DisconnectAllSlots as i32;

pub const SHIMMER_SMARTDOCK_COMPLETE: i32 = SmartDockOutcome::Complete as i32;
pub const SHIMMER_SMARTDOCK_REFUSED: i32 = SmartDockOutcome::Refused as i32;
pub const SHIMMER_SMARTDOCK_UNANSWERED: i32 = SmartDockOutcome::Unanswered as i32;
pub const SHIMMER_SMARTDOCK_MALFORMED_REPLY: i32 = SmartDockOutcome::MalformedReply as i32;
pub const SHIMMER_SMARTDOCK_OTHER_SLOT: i32 = SmartDockOutcome::OtherSlot as i32;
pub const SHIMMER_SMARTDOCK_UNFINISHED: i32 = SmartDockOutcome::Unfinished as i32;

/// How a slot is routed: without its SD card, or with it.
pub const SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD: i32 = SlotAccess::WithoutSdCard as i32;
pub const SHIMMER_SMARTDOCK_SLOT_WITH_SD_CARD: i32 = SlotAccess::WithSdCard as i32;

/// One base's command port, and what it has produced but the host has not yet drained.
pub struct ShimmerSmartDock {
    base: SmartDockProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    events: VecDeque<SmartDockEvent>,
    current: Option<SmartDockEvent>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerSmartDock {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerSmartDock {
    fn queue(&mut self, out: SmartDockOutput) {
        self.writes.extend(out.writes);
        self.events.extend(out.events);
    }

    /// Makes the next event current; its kind.
    fn next_event(&mut self) -> i32 {
        self.current = self.events.pop_front();
        self.current_text = match &self.current {
            Some(
                SmartDockEvent::Initialised(t)
                | SmartDockEvent::Error(t)
                | SmartDockEvent::Discarded(t)
                | SmartDockEvent::LinkLost(t)
                | SmartDockEvent::RequestResult { text: t, .. },
            ) => Some(c_string(t)),
            _ => None,
        };
        self.current_values = match &self.current {
            Some(SmartDockEvent::Occupancy(slots)) => slots
                .iter()
                .map(|&held| f64::from(u8::from(held)))
                .collect(),
            Some(SmartDockEvent::ActiveSlot(Some(active))) => {
                vec![f64::from(active.slot), f64::from(active.access as i32)]
            }
            Some(SmartDockEvent::ActiveSlot(None)) => vec![0.0, -1.0],
            Some(SmartDockEvent::RequestResult {
                request, outcome, ..
            }) => vec![*request as i32 as f64, *outcome as i32 as f64],
            _ => Vec::new(),
        };
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(SmartDockEvent::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(SmartDockEvent::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(SmartDockEvent::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(SmartDockEvent::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(SmartDockEvent::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(SmartDockEvent::Occupancy(_)) => SHIMMER_EVENT_SMARTDOCK_OCCUPANCY,
            Some(SmartDockEvent::ActiveSlot(_)) => SHIMMER_EVENT_SMARTDOCK_ACTIVE_SLOT,
            Some(SmartDockEvent::Restarted) => SHIMMER_EVENT_SMARTDOCK_RESTARTED,
            Some(SmartDockEvent::RequestResult { .. }) => SHIMMER_EVENT_SMARTDOCK_RESULT,
        }
    }
}

/// For the base's input calls: queues the output, and reports what happened.
fn smart_dock_input(
    b: *mut ShimmerSmartDock,
    f: impl FnOnce(&mut SmartDockProtocol) -> SmartDockOutput,
) -> i32 {
    if b.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(b, SHIMMER_ERROR_INTERNAL, |b| {
        let out = f(&mut b.base);
        b.queue(out);
        SHIMMER_OK
    })
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_new() -> *mut ShimmerSmartDock {
    Box::into_raw(Box::new(ShimmerSmartDock {
        base: SmartDockProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        events: VecDeque::new(),
        current: None,
        current_text: None,
        current_values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `b` must come from `shimmer_host_core_smartdock_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smartdock_free(b: *mut ShimmerSmartDock) {
    if !b.is_null() {
        drop(Box::from_raw(b));
    }
}

/// Call once the command port is open: SDV$ (the base's hardware must be a Base15's or a
/// Base6's), then SDQ$. An OCCUPANCY, READY and INITIALISED, its text naming the base; or an
/// ERROR and FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_connect(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| b.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the command port, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smartdock_receive(
    b: *mut ShimmerSmartDock,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    smart_dock_input(b, |b| b.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_host_core_smartdock_next_deadline` is due: a command unanswered, a
/// command to send again, or a slot settled.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_tick(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| b.tick(Time::new(monotonic_ms, wall_ms)))
}

/// The command port went away; `reason` is UTF-8 (null for none). Every request not yet ended
/// ends UNFINISHED, and the handle stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smartdock_link_lost(
    b: *mut ShimmerSmartDock,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    smart_dock_input(b, |b| {
        b.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

/// SDQ$: an OCCUPANCY, then a SMARTDOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_read_occupancy(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| b.read_occupancy(Time::new(monotonic_ms, wall_ms)))
}

/// SDP$: an ACTIVE_SLOT, then a SMARTDOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_read_active_slot(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| b.read_active_slot(Time::new(monotonic_ms, wall_ms)))
}

/// Routes `slot` (from 1) to the Shimmer's UART, `access` SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD (SDP,NN$)
/// or SHIMMER_SMARTDOCK_SLOT_WITH_SD_CARD (SDC,NN$). Once the base confirms it and it has settled (1500 ms
/// without the SD card, 6000 ms with it), an ACTIVE_SLOT and a SMARTDOCK_RESULT. A slot the base does
/// not have fails the protocol; a slot that is not a byte, or another access, is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_select_slot(
    b: *mut ShimmerSmartDock,
    slot: u32,
    access: i32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let access = match access {
        SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD => SlotAccess::WithoutSdCard,
        SHIMMER_SMARTDOCK_SLOT_WITH_SD_CARD => SlotAccess::WithSdCard,
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    let Ok(slot) = u8::try_from(slot) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    smart_dock_input(b, |b| {
        b.select_slot(slot, access, Time::new(monotonic_ms, wall_ms))
    })
}

/// SDD$, routing no slot: an ACTIVE_SLOT of none, then a SMARTDOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_disconnect_all_slots(
    b: *mut ShimmerSmartDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    smart_dock_input(b, |b| {
        b.disconnect_all_slots(Time::new(monotonic_ms, wall_ms))
    })
}

/// The state, as `shimmer_host_core_logandstream_state` gives a protocol's; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_state(b: *mut ShimmerSmartDock) -> i32 {
    if b.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(b, SHIMMER_ERROR_INTERNAL, |b| state_code(b.base.state()))
}

/// When to call `smartdock_tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_next_deadline(b: *mut ShimmerSmartDock) -> i64 {
    with(b, -1, |b| b.base.next_deadline().map_or(-1, |t| t as i64))
}

/// The base's version, as SDV$ gave it: SHIMMER_DEVICE_HARDWARE_VERSION (1 a Base15, 2 a Base6),
/// _FIRMWARE_IDENTIFIER, _FIRMWARE_MAJOR, _FIRMWARE_MINOR or _FIRMWARE_INTERNAL; -1 before it is
/// read, or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_base(b: *mut ShimmerSmartDock, item: i32) -> i32 {
    with(b, -1, |b| match b.base.version() {
        None => -1,
        Some(v) => match item {
            SHIMMER_DEVICE_HARDWARE_VERSION => i32::from(v.hardware),
            SHIMMER_DEVICE_FIRMWARE_IDENTIFIER => i32::from(v.firmware_identifier),
            SHIMMER_DEVICE_FIRMWARE_MAJOR => i32::from(v.major),
            SHIMMER_DEVICE_FIRMWARE_MINOR => i32::from(v.minor),
            SHIMMER_DEVICE_FIRMWARE_INTERNAL => i32::from(v.internal),
            _ => -1,
        },
    })
}

/// How many slots the base has: 15 or 6 once identified, else 0; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_slot_count(b: *mut ShimmerSmartDock) -> i32 {
    if b.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(b, SHIMMER_ERROR_INTERNAL, |b| {
        i32::from(b.base.slot_count())
    })
}

/// The next write to send to the command port, as one write, or null if there is none.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smartdock_next_write(
    b: *mut ShimmerSmartDock,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(b, ptr::null(), |b| match b.writes.pop_front() {
        Some(w) => {
            b.current_write = w;
            *len = b.current_write.len() as u32;
            b.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_next_event(b: *mut ShimmerSmartDock) -> i32 {
    with(b, SHIMMER_EVENT_NONE, |b| b.next_event())
}

/// The current STATE_CHANGED event's new state; -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_event_state(b: *mut ShimmerSmartDock) -> i32 {
    with(b, -1, |b| match &b.current {
        Some(SmartDockEvent::StateChanged(s)) => state_code(*s),
        _ => -1,
    })
}

/// The current event's text: INITIALISED's summary, ERROR's and DISCARDED's message, LINK_LOST's
/// reason and SMARTDOCK_RESULT's text. Null for others.
#[no_mangle]
pub extern "C" fn shimmer_host_core_smartdock_event_text(
    b: *mut ShimmerSmartDock,
) -> *const c_char {
    with(b, ptr::null(), |b| {
        b.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them: OCCUPANCY's one per slot, ACTIVE_SLOT's slot and
/// access, SMARTDOCK_RESULT's request and outcome. Null for events without.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_smartdock_event_values(
    b: *mut ShimmerSmartDock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(b, ptr::null(), |b| {
        if b.current_values.is_empty() {
            return ptr::null();
        }
        *count = b.current_values.len() as u32;
        b.current_values.as_ptr()
    })
}
