//! Reconnecting after a lost link, in the C ABI (ABI 33): `reconnect::Reconnector` behind a handle,
//! driven like the protocol (the host's monotonic time to every call, `reconnector_tick` when
//! `reconnector_next_deadline` is due, how each try it started ended), and drained of what the
//! host does next as actions (`reconnector_next_action`, `reconnector_action_values`). And
//! `plan_stream_resume`: what to send once the link is back.

use std::collections::VecDeque;

use crate::common::reconnect::{
    AbandonReason, ReconnectAction, ReconnectOutcome, ReconnectPolicy, Reconnector,
};
use crate::ffi::{with, Handle, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL, SHIMMER_OK};
use crate::logandstream::stream_resume::{
    plan_stream_resume, ActivityAtDrop, StatusAfter, StreamResumeAction,
};

pub const SHIMMER_RECONNECT_ACTION_NONE: i32 = 0;
/// Start try `attempt` (the action's first value): open a new link to the same device and run the
/// handshake, then report it with `reconnector_attempt_succeeded` or `_attempt_failed`.
pub const SHIMMER_RECONNECT_ACTION_START_ATTEMPT: i32 = 1;
/// Stop try `attempt` and release what it holds; report it over with `_attempt_failed` once it has
/// unwound. The second value is why: SHIMMER_RECONNECT_ABANDONED_*.
pub const SHIMMER_RECONNECT_ACTION_ABANDON_ATTEMPT: i32 = 2;
/// Try `attempt` failed: the second value 1 if it timed out, the third how long until the next try
/// in ms, -1 when giving up.
pub const SHIMMER_RECONNECT_ACTION_ATTEMPT_FAILED: i32 = 3;
/// Try `attempt`, already abandoned, connected anyway: close that link.
pub const SHIMMER_RECONNECT_ACTION_CLOSE_LATE_LINK: i32 = 4;
/// The reconnect is over: the second value is how, SHIMMER_RECONNECT_OUTCOME_*.
pub const SHIMMER_RECONNECT_ACTION_FINISHED: i32 = 5;

pub const SHIMMER_RECONNECT_ABANDONED_TIMEOUT: i32 = 1;
pub const SHIMMER_RECONNECT_ABANDONED_CANCELLED: i32 = 2;

pub const SHIMMER_RECONNECT_OUTCOME_CONNECTED: i32 = 1;
pub const SHIMMER_RECONNECT_OUTCOME_CANCELLED: i32 = 2;
pub const SHIMMER_RECONNECT_OUTCOME_GAVE_UP: i32 = 3;

pub const SHIMMER_LOGANDSTREAM_STREAM_RESUME_NONE: i32 = 0;
pub const SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING: i32 = 1;
pub const SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING_AND_LOGGING: i32 = 2;

pub struct ShimmerReconnector {
    reconnector: Reconnector,
    actions: VecDeque<ReconnectAction>,
    current: Option<ReconnectAction>,
    current_values: [f64; 3],
    poisoned: bool,
}

impl Handle for ShimmerReconnector {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

fn new_reconnector(policy: ReconnectPolicy, now_ms: u64) -> *mut ShimmerReconnector {
    Box::into_raw(Box::new(ShimmerReconnector {
        reconnector: Reconnector::new(policy, now_ms),
        actions: VecDeque::new(),
        current: None,
        current_values: [0.0; 3],
        poisoned: false,
    }))
}

/// A reconnect with the default policy, created when the link is lost at `now_ms` (monotonic):
/// tries at 1 s, then 2, 4, 8 and every 15 s after that, each allowed 30 s, a 5 s settle after an
/// abandoned try, until cancelled (`ReconnectPolicy::default`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_reconnector_new(now_ms: u64) -> *mut ShimmerReconnector {
    new_reconnector(ReconnectPolicy::default(), now_ms)
}

/// A reconnect with the host's policy (`ReconnectPolicy`, sanitized as `Reconnector::new` takes
/// it): the waits in ms, the backoff factor, and the limits on tries and on time since the loss,
/// each -1 (any negative value) for none.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub extern "C" fn shimmer_host_core_reconnector_new_with_policy(
    initial_delay_ms: u64,
    retry_delay_ms: u64,
    backoff_factor: f64,
    max_delay_ms: u64,
    attempt_timeout_ms: u64,
    settle_ms: u64,
    max_attempts: i64,
    max_duration_ms: i64,
    now_ms: u64,
) -> *mut ShimmerReconnector {
    let policy = ReconnectPolicy {
        initial_delay_ms,
        retry_delay_ms,
        backoff_factor,
        max_delay_ms,
        attempt_timeout_ms,
        settle_ms,
        max_attempts: u32::try_from(max_attempts).ok(),
        max_duration_ms: u64::try_from(max_duration_ms).ok(),
    };
    new_reconnector(policy, now_ms)
}

/// # Safety
/// `r` must come from `shimmer_host_core_reconnector_new` (or `_new_with_policy`) and not be
/// used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_reconnector_free(r: *mut ShimmerReconnector) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

/// Runs an input call: queues the actions it returns.
fn input(
    r: *mut ShimmerReconnector,
    f: impl FnOnce(&mut Reconnector) -> Vec<ReconnectAction>,
) -> i32 {
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        let out = f(&mut r.reconnector);
        r.actions.extend(out);
        SHIMMER_OK
    })
}

/// When the host should next call `reconnector_tick`, on the monotonic clock; -1 if nothing is
/// due (a try under way that has not overrun, or the reconnect over), and for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_reconnector_next_deadline(
    r: *mut ShimmerReconnector,
) -> i64 {
    with(r, -1, |r| {
        r.reconnector
            .next_deadline()
            .map_or(-1, |t| i64::try_from(t).unwrap_or(i64::MAX))
    })
}

/// The monotonic time has reached `next_deadline`: a try due starts, one that overran is abandoned.
#[no_mangle]
pub extern "C" fn shimmer_host_core_reconnector_tick(
    r: *mut ShimmerReconnector,
    now_ms: u64,
) -> i32 {
    input(r, |r| r.tick(now_ms))
}

/// Try `attempt` connected and finished its handshake.
#[no_mangle]
pub extern "C" fn shimmer_host_core_reconnector_attempt_succeeded(
    r: *mut ShimmerReconnector,
    attempt: u32,
    now_ms: u64,
) -> i32 {
    input(r, |r| r.attempt_succeeded(attempt, now_ms))
}

/// Try `attempt` failed, or, once abandoned, has unwound.
#[no_mangle]
pub extern "C" fn shimmer_host_core_reconnector_attempt_failed(
    r: *mut ShimmerReconnector,
    attempt: u32,
    now_ms: u64,
) -> i32 {
    input(r, |r| r.attempt_failed(attempt, now_ms))
}

/// The host stops reconnecting: a try under way is abandoned, and the reconnect ends cancelled.
#[no_mangle]
pub extern "C" fn shimmer_host_core_reconnector_cancel(r: *mut ShimmerReconnector) -> i32 {
    input(r, |r| r.cancel())
}

/// The next action, in order: SHIMMER_RECONNECT_ACTION_*; NONE when there are no more (and for a
/// null handle). Its values are then `reconnector_action_values`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_reconnector_next_action(r: *mut ShimmerReconnector) -> i32 {
    with(r, SHIMMER_RECONNECT_ACTION_NONE, |r| {
        r.current = r.actions.pop_front();
        let none = -1.0;
        let (kind, values) = match r.current {
            None => (SHIMMER_RECONNECT_ACTION_NONE, [0.0, 0.0, none]),
            Some(ReconnectAction::StartAttempt { attempt }) => {
                (SHIMMER_RECONNECT_ACTION_START_ATTEMPT, [f64::from(attempt), 0.0, none])
            }
            Some(ReconnectAction::AbandonAttempt { attempt, reason }) => {
                let why = match reason {
                    AbandonReason::Timeout => SHIMMER_RECONNECT_ABANDONED_TIMEOUT,
                    AbandonReason::Cancelled => SHIMMER_RECONNECT_ABANDONED_CANCELLED,
                };
                (
                    SHIMMER_RECONNECT_ACTION_ABANDON_ATTEMPT,
                    [f64::from(attempt), f64::from(why), none],
                )
            }
            Some(ReconnectAction::AttemptFailed {
                attempt,
                timed_out,
                next_delay_ms,
            }) => (
                SHIMMER_RECONNECT_ACTION_ATTEMPT_FAILED,
                [
                    f64::from(attempt),
                    f64::from(u8::from(timed_out)),
                    next_delay_ms.map_or(none, |ms| ms as f64),
                ],
            ),
            Some(ReconnectAction::CloseLateLink { attempt }) => {
                (SHIMMER_RECONNECT_ACTION_CLOSE_LATE_LINK, [f64::from(attempt), 0.0, none])
            }
            Some(ReconnectAction::Finished(outcome)) => {
                let how = match outcome {
                    ReconnectOutcome::Connected => SHIMMER_RECONNECT_OUTCOME_CONNECTED,
                    ReconnectOutcome::Cancelled => SHIMMER_RECONNECT_OUTCOME_CANCELLED,
                    ReconnectOutcome::GaveUp => SHIMMER_RECONNECT_OUTCOME_GAVE_UP,
                };
                (SHIMMER_RECONNECT_ACTION_FINISHED, [0.0, f64::from(how), none])
            }
        };
        r.current_values = values;
        kind
    })
}

/// The current action's 3 values (see SHIMMER_RECONNECT_ACTION_*): the attempt, the detail (why it
/// was abandoned, whether it timed out, or how the reconnect ended), and the delay to the next try
/// in ms (-1 for none). `count` gets 3. Valid until the next call to `reconnector_next_action`;
/// null for a null handle.
///
/// # Safety
/// `count` must be null or point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_reconnector_action_values(
    r: *mut ShimmerReconnector,
    count: *mut u32,
) -> *const f64 {
    let values = with(r, None, |r| Some(r.current_values.as_ptr()));
    if !count.is_null() {
        *count = if values.is_some() { 3 } else { 0 };
    }
    values.unwrap_or(std::ptr::null())
}

/// What to send to a Shimmer3 or Shimmer3R once reconnected, to put back what was running when the
/// link was lost (`reconnect::plan_stream_resume`): SHIMMER_STREAM_RESUME_*. Before: whether it was
/// streaming to this host and logging to its SD card (0 or not). After, as the status read once the
/// link is back says: 1, 0, or -1 for unknown (both -1: no status).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_plan_stream_resume(
    streaming_before: i32,
    sd_logging_before: i32,
    streaming_after: i32,
    sd_logging_after: i32,
) -> i32 {
    let known = |v: i32| (v >= 0).then_some(v != 0);
    let after = if streaming_after < 0 && sd_logging_after < 0 {
        None
    } else {
        Some(StatusAfter {
            streaming: known(streaming_after),
            sd_logging: known(sd_logging_after),
        })
    };
    let before = ActivityAtDrop {
        streaming: streaming_before != 0,
        sd_logging: sd_logging_before != 0,
    };
    match plan_stream_resume(before, after) {
        StreamResumeAction::None => SHIMMER_LOGANDSTREAM_STREAM_RESUME_NONE,
        StreamResumeAction::StartStreaming => SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING,
        StreamResumeAction::StartStreamingAndLogging => {
            SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING_AND_LOGGING
        }
    }
}
