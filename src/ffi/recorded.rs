//! The recorded sensor's C ABI (ABI 25): `recorded::RecordedSensor` behind a handle, fed the
//! host's writes and the link's ends, and drained of what the device does as actions
//! (`recorded_next_action` and the `recorded_action_` accessors). Every binding's recorded sensor is
//! a wrapper over it that keeps time and moves bytes.

use std::collections::VecDeque;
use std::ffi::{c_char, CString};
use std::ptr;

use super::{bytes, c_string, host_str, with, Handle, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL};
use super::{SHIMMER_ERROR_REFUSED, SHIMMER_OK};
use crate::recorded::{Action, Answers, RecordedSensor, Setting};

pub const SHIMMER_RECORDED_LOGANDSTREAM: i32 = 1;
pub const SHIMMER_RECORDED_DOCK: i32 = 2;
pub const SHIMMER_RECORDED_SMART_DOCK: i32 = 3;
pub const SHIMMER_RECORDED_VERISENSE: i32 = 4;

pub const SHIMMER_RECORDED_ACTION_NONE: i32 = 0;
pub const SHIMMER_RECORDED_ACTION_SEND: i32 = 1;
pub const SHIMMER_RECORDED_ACTION_CANCEL: i32 = 2;
pub const SHIMMER_RECORDED_ACTION_LOST: i32 = 3;
pub const SHIMMER_RECORDED_ACTION_DROP_AFTER: i32 = 4;
pub const SHIMMER_RECORDED_ACTION_UPDATE_OPENED: i32 = 5;
pub const SHIMMER_RECORDED_ACTION_UPDATE_WRITTEN: i32 = 6;
pub const SHIMMER_RECORDED_ACTION_UPDATE_STATUS: i32 = 7;

pub const SHIMMER_RECORDED_MIN_REPLY_MS: i32 = 1;
pub const SHIMMER_RECORDED_UPDATE_STALL_ABOVE: i32 = 2;
pub const SHIMMER_RECORDED_UPDATE_BYTE_DELAY_MS: i32 = 3;
pub const SHIMMER_RECORDED_UPDATE_LATE_RESTART: i32 = 4;
pub const SHIMMER_RECORDED_UPDATE_REFUSE_VERIFY: i32 = 5;

/// What a link that drops for no reason given says.
const DROPPED: &str = "the link dropped";

pub struct ShimmerRecordedSensor {
    sensor: RecordedSensor,
    actions: VecDeque<Action>,
    current: Option<Action>,
    current_text: CString,
    poisoned: bool,
}

impl Handle for ShimmerRecordedSensor {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// Runs an input call: queues the actions it returns.
fn input(r: *mut ShimmerRecordedSensor, f: impl FnOnce(&mut RecordedSensor) -> Vec<Action>) -> i32 {
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        let out = f(&mut r.sensor);
        r.actions.extend(out);
        SHIMMER_OK
    })
}

#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_new() -> *mut ShimmerRecordedSensor {
    Box::into_raw(Box::new(ShimmerRecordedSensor {
        sensor: RecordedSensor::new(),
        actions: VecDeque::new(),
        current: None,
        current_text: CString::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `r` must come from `shimmer_logandstream_recorded_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_free(r: *mut ShimmerRecordedSensor) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

/// Adds a trace, after those already added, which take precedence where two record a write.
/// SHIMMER_ERROR_ARGUMENT for text that is not a trace, or a Verisense's among a Shimmer's.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_add_trace(
    r: *mut ShimmerRecordedSensor,
    text: *const c_char,
) -> i32 {
    let Some(text) = host_str(text) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    with(r, SHIMMER_ERROR_INTERNAL, |r| match r.sensor.add_trace(text) {
        Ok(()) => SHIMMER_OK,
        Err(_) => SHIMMER_ERROR_ARGUMENT,
    })
}

/// What it answers: SHIMMER_RECORDED_LOGANDSTREAM to _VERISENSE, or 0 before a trace.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_answers(r: *mut ShimmerRecordedSensor) -> i32 {
    with(r, 0, |r| match r.sensor.answers() {
        None => 0,
        Some(Answers::LogAndStream) => SHIMMER_RECORDED_LOGANDSTREAM,
        Some(Answers::Dock) => SHIMMER_RECORDED_DOCK,
        Some(Answers::SmartDock) => SHIMMER_RECORDED_SMART_DOCK,
        Some(Answers::Verisense) => SHIMMER_RECORDED_VERISENSE,
    })
}

/// A SHIMMER_RECORDED_ setting: MIN_REPLY_MS, UPDATE_STALL_ABOVE, UPDATE_BYTE_DELAY_MS,
/// UPDATE_LATE_RESTART or UPDATE_REFUSE_VERIFY; SHIMMER_ERROR_ARGUMENT for another.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_set_option(
    r: *mut ShimmerRecordedSensor,
    option: i32,
    value: u64,
) -> i32 {
    let setting = match option {
        SHIMMER_RECORDED_MIN_REPLY_MS => Setting::MinReplyMs,
        SHIMMER_RECORDED_UPDATE_STALL_ABOVE => Setting::UpdateStallAbove,
        SHIMMER_RECORDED_UPDATE_BYTE_DELAY_MS => Setting::UpdateByteDelayMs,
        SHIMMER_RECORDED_UPDATE_LATE_RESTART => Setting::UpdateLateRestart,
        SHIMMER_RECORDED_UPDATE_REFUSE_VERIFY => Setting::UpdateRefuseVerify,
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        r.sensor.set(setting, value);
        SHIMMER_OK
    })
}

/// The Bluetooth module's version text once an update is verified and the module has restarted.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_set_version_after_update(
    r: *mut ShimmerRecordedSensor,
    text: *const c_char,
) -> i32 {
    let Some(text) = host_str(text) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        r.sensor.set_version_after_update(text);
        SHIMMER_OK
    })
}

/// A link opens.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_open(
    r: *mut ShimmerRecordedSensor,
    monotonic_ms: u64,
) -> i32 {
    input(r, |s| {
        s.open(monotonic_ms);
        Vec::new()
    })
}

/// 1 while a link is open, else 0.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_is_open(r: *mut ShimmerRecordedSensor) -> i32 {
    with(r, 0, |r| i32::from(r.sensor.is_open()))
}

/// The host wrote these bytes. SHIMMER_ERROR_REFUSED if no link is open.
///
/// # Safety
/// `data` must point at `len` readable bytes, or be null with a length of 0.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_write(
    r: *mut ShimmerRecordedSensor,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| match r.sensor.write(data, monotonic_ms) {
        Ok(out) => {
            r.actions.extend(out);
            SHIMMER_OK
        }
        Err(_) => SHIMMER_ERROR_REFUSED,
    })
}

/// The host delivered the SEND with this id.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_sent(r: *mut ShimmerRecordedSensor, id: u32) -> i32 {
    input(r, |s| {
        s.sent(id);
        Vec::new()
    })
}

/// The host closed the link: a CANCEL.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_close(r: *mut ShimmerRecordedSensor) -> i32 {
    input(r, RecordedSensor::close)
}

/// The link drops, as a device out of range would: a CANCEL and a LOST, or nothing if no link is
/// open. A null reason is "the link dropped".
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_drop(
    r: *mut ShimmerRecordedSensor,
    reason: *const c_char,
) -> i32 {
    let reason = host_str(reason).unwrap_or(DROPPED).to_string();
    input(r, |s| s.drop_link(&reason))
}

/// Holds the answers to every write that starts with `prefix` until released: the hold's id, from
/// 1, or 0 for a null handle or an empty prefix.
///
/// # Safety
/// `prefix` must point at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_hold(
    r: *mut ShimmerRecordedSensor,
    prefix: *const u8,
    len: u32,
) -> u32 {
    let Some(prefix) = bytes(prefix, len).filter(|p| !p.is_empty()) else {
        return 0;
    };
    with(r, 0, |r| r.sensor.hold(prefix))
}

/// How many writes a hold holds.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_held(r: *mut ShimmerRecordedSensor, hold: u32) -> u32 {
    with(r, 0, |r| r.sensor.held(hold) as u32)
}

/// Ends a hold: each write it held answered, as if just made, unless its link has ended.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_release(
    r: *mut ShimmerRecordedSensor,
    hold: u32,
    monotonic_ms: u64,
) -> i32 {
    input(r, |s| s.release(hold, monotonic_ms))
}

/// Answers the next write that starts with `prefix` with `reply` instead of its recording. On
/// LogAndStream the reply is framed as the link is.
///
/// # Safety
/// `prefix` and `reply` must point at their lengths of readable bytes.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_fail_next(
    r: *mut ShimmerRecordedSensor,
    prefix: *const u8,
    prefix_len: u32,
    reply: *const u8,
    reply_len: u32,
) -> i32 {
    let (Some(prefix), Some(reply)) = (bytes(prefix, prefix_len), bytes(reply, reply_len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if prefix.is_empty() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    input(r, |s| {
        s.fail_next(prefix, reply);
        Vec::new()
    })
}

/// The device sends these bytes now, unasked. On LogAndStream they are a frame without its checksum,
/// framed as the link is.
///
/// # Safety
/// `data` must point at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_push(
    r: *mut ShimmerRecordedSensor,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(r, |s| s.push(data, monotonic_ms))
}

/// The module update channel opens: an UPDATE_OPENED.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_update_open(
    r: *mut ShimmerRecordedSensor,
    monotonic_ms: u64,
) -> i32 {
    input(r, |s| s.update_open(monotonic_ms))
}

/// The module update channel opens again after a stall, its transfer kept: an UPDATE_OPENED.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_update_reconnect(
    r: *mut ShimmerRecordedSensor,
    monotonic_ms: u64,
) -> i32 {
    input(r, |s| s.update_reconnect(monotonic_ms))
}

/// A write to the module update channel: to its data characteristic (to_data 1) or its control
/// point (0).
///
/// # Safety
/// `data` must point at `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_update_write(
    r: *mut ShimmerRecordedSensor,
    to_data: i32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(r, |s| s.update_write(to_data != 0, data, monotonic_ms))
}

/// The module update channel closes.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_update_close(r: *mut ShimmerRecordedSensor) -> i32 {
    input(r, |s| {
        s.update_close();
        Vec::new()
    })
}

/// The next action, SHIMMER_RECORDED_ACTION_*: NONE when there is none.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_next_action(r: *mut ShimmerRecordedSensor) -> i32 {
    with(r, SHIMMER_RECORDED_ACTION_NONE, |r| {
        r.current = r.actions.pop_front();
        r.current_text = match &r.current {
            Some(Action::Lost { reason }) | Some(Action::DropAfter { reason, .. }) => c_string(reason),
            _ => CString::default(),
        };
        match &r.current {
            None => SHIMMER_RECORDED_ACTION_NONE,
            Some(Action::Send { .. }) => SHIMMER_RECORDED_ACTION_SEND,
            Some(Action::Cancel) => SHIMMER_RECORDED_ACTION_CANCEL,
            Some(Action::Lost { .. }) => SHIMMER_RECORDED_ACTION_LOST,
            Some(Action::DropAfter { .. }) => SHIMMER_RECORDED_ACTION_DROP_AFTER,
            Some(Action::UpdateOpened { .. }) => SHIMMER_RECORDED_ACTION_UPDATE_OPENED,
            Some(Action::UpdateWritten { .. }) => SHIMMER_RECORDED_ACTION_UPDATE_WRITTEN,
            Some(Action::UpdateStatus { .. }) => SHIMMER_RECORDED_ACTION_UPDATE_STATUS,
        }
    })
}

/// A SEND's id, which the host reports with recorded_sent once it delivers it; 0 for another.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_action_id(r: *mut ShimmerRecordedSensor) -> u32 {
    with(r, 0, |r| match &r.current {
        Some(Action::Send { id, .. }) => *id,
        _ => 0,
    })
}

/// How long after the call that produced it the action is carried out, in ms: a SEND,
/// DROP_AFTER or UPDATE_ action's; 0 for another.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_action_after_ms(r: *mut ShimmerRecordedSensor) -> u64 {
    with(r, 0, |r| match &r.current {
        Some(
            Action::Send { after_ms, .. }
            | Action::DropAfter { after_ms, .. }
            | Action::UpdateOpened { after_ms }
            | Action::UpdateWritten { after_ms }
            | Action::UpdateStatus { after_ms, .. },
        ) => *after_ms,
        _ => 0,
    })
}

/// A SEND's bytes; NULL with a length of 0 for another action.
///
/// # Safety
/// `len` must be null or point at a writable uint32_t.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_recorded_action_bytes(
    r: *mut ShimmerRecordedSensor,
    len: *mut u32,
) -> *const u8 {
    let (p, n) = with(r, (ptr::null(), 0), |r| match &r.current {
        Some(Action::Send { bytes, .. }) => (bytes.as_ptr(), bytes.len() as u32),
        _ => (ptr::null(), 0),
    });
    if !len.is_null() {
        *len = n;
    }
    p
}

/// A LOST's or DROP_AFTER's reason; empty for another action.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_action_text(r: *mut ShimmerRecordedSensor) -> *const c_char {
    with(r, ptr::null(), |r| r.current_text.as_ptr())
}

/// An UPDATE_STATUS's status: 0 done, 3 a VERIFY refused; -1 for another action.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_recorded_action_status(r: *mut ShimmerRecordedSensor) -> i32 {
    with(r, -1, |r| match &r.current {
        Some(Action::UpdateStatus { status, .. }) => i32::from(*status),
        _ => -1,
    })
}
