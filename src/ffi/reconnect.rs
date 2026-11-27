//! The reconnect policy's C ABI (ABI 26): `reconnect::Reconnector` behind a handle, fed the host's
//! monotonic time and how each try ended, and drained of what to do next as steps
//! (`reconnect_next_step` and the `reconnect_step_` accessors). And `reconnect_plan_resume`, what
//! to send once the link is back. The host opens the links; nothing here does I/O or keeps time.

use std::collections::VecDeque;

use super::{with, Handle, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL, SHIMMER_OK};
use crate::reconnect::{
    plan_stream_resume, AbandonReason, ActivityAtDrop, ReconnectAction, ReconnectOutcome,
    ReconnectPolicy, Reconnector, StatusAfter, StreamResumeAction,
};

pub const SHIMMER_RECONNECT_STEP_NONE: i32 = 0;
/// Open a new link to the same device and run the handshake: then `attempt_succeeded` or
/// `attempt_failed`. `step_attempt`.
pub const SHIMMER_RECONNECT_STEP_START: i32 = 1;
/// Stop this try and release what it holds, then report it with `attempt_failed`. `step_attempt`;
/// `step_code` is a `SHIMMER_RECONNECT_ABANDON_*`.
pub const SHIMMER_RECONNECT_STEP_ABANDON: i32 = 2;
/// This try failed. `step_attempt`; `step_code` 1 if it timed out, else 0; `step_delay_ms` the wait
/// until the next, -1 when giving up.
pub const SHIMMER_RECONNECT_STEP_FAILED: i32 = 3;
/// This try, already abandoned, connected anyway: close that link. `step_attempt`.
pub const SHIMMER_RECONNECT_STEP_CLOSE_LATE_LINK: i32 = 4;
/// The reconnect is over. `step_code` is a `SHIMMER_RECONNECT_OUTCOME_*`.
pub const SHIMMER_RECONNECT_STEP_FINISHED: i32 = 5;

pub const SHIMMER_RECONNECT_ABANDON_TIMEOUT: i32 = 0;
pub const SHIMMER_RECONNECT_ABANDON_CANCELLED: i32 = 1;

pub const SHIMMER_RECONNECT_OUTCOME_CONNECTED: i32 = 0;
pub const SHIMMER_RECONNECT_OUTCOME_CANCELLED: i32 = 1;
pub const SHIMMER_RECONNECT_OUTCOME_GAVE_UP: i32 = 2;

pub const SHIMMER_RECONNECT_RESUME_NONE: i32 = 0;
pub const SHIMMER_RECONNECT_RESUME_START_STREAMING: i32 = 1;
pub const SHIMMER_RECONNECT_RESUME_START_STREAMING_AND_LOGGING: i32 = 2;

/// The defaults, as `ReconnectPolicy::default()` has them (a test holds the two together).
pub const SHIMMER_RECONNECT_DEFAULT_INITIAL_DELAY_MS: u64 = 1000;
pub const SHIMMER_RECONNECT_DEFAULT_RETRY_DELAY_MS: u64 = 2000;
pub const SHIMMER_RECONNECT_DEFAULT_BACKOFF_FACTOR: f64 = 2.0;
pub const SHIMMER_RECONNECT_DEFAULT_MAX_DELAY_MS: u64 = 15000;
pub const SHIMMER_RECONNECT_DEFAULT_ATTEMPT_TIMEOUT_MS: u64 = 30000;
pub const SHIMMER_RECONNECT_DEFAULT_SETTLE_MS: u64 = 5000;

pub struct ShimmerReconnect {
    reconnector: Reconnector,
    steps: VecDeque<ReconnectAction>,
    current: Option<ReconnectAction>,
    poisoned: bool,
}

impl Handle for ShimmerReconnect {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A reconnect that starts now: the link was lost at `now_ms` (monotonic). The policy's fields are
/// `ReconnectPolicy`'s (`SHIMMER_RECONNECT_DEFAULT_*` are the defaults); 0 for `max_attempts` or
/// `max_duration_ms` is no limit, and a `backoff_factor` below 1 or not a number, or an
/// `attempt_timeout_ms` of 0, takes the default's.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_new(
    now_ms: u64,
    initial_delay_ms: u64,
    retry_delay_ms: u64,
    backoff_factor: f64,
    max_delay_ms: u64,
    attempt_timeout_ms: u64,
    settle_ms: u64,
    max_attempts: u32,
    max_duration_ms: u64,
) -> *mut ShimmerReconnect {
    let policy = ReconnectPolicy {
        initial_delay_ms,
        retry_delay_ms,
        backoff_factor,
        max_delay_ms,
        attempt_timeout_ms,
        settle_ms,
        max_attempts: Some(max_attempts),
        max_duration_ms: Some(max_duration_ms),
    };
    Box::into_raw(Box::new(ShimmerReconnect {
        reconnector: Reconnector::new(policy, now_ms),
        steps: VecDeque::new(),
        current: None,
        poisoned: false,
    }))
}

/// # Safety
/// `r` must come from `shimmer_logandstream_reconnect_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_reconnect_free(r: *mut ShimmerReconnect) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

fn input(r: *mut ShimmerReconnect, f: impl FnOnce(&mut Reconnector) -> Vec<ReconnectAction>) -> i32 {
    if r.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(r, SHIMMER_ERROR_INTERNAL, |r| {
        let actions = f(&mut r.reconnector);
        r.steps.extend(actions);
        SHIMMER_OK
    })
}

/// The time has come (`reconnect_next_deadline`).
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_tick(r: *mut ShimmerReconnect, now_ms: u64) -> i32 {
    input(r, |c| c.tick(now_ms))
}

/// Try `attempt` connected and its handshake is done.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_attempt_succeeded(
    r: *mut ShimmerReconnect,
    attempt: u32,
    now_ms: u64,
) -> i32 {
    input(r, |c| c.attempt_succeeded(attempt, now_ms))
}

/// Try `attempt` failed, or an abandoned try has unwound.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_attempt_failed(
    r: *mut ShimmerReconnect,
    attempt: u32,
    now_ms: u64,
) -> i32 {
    input(r, |c| c.attempt_failed(attempt, now_ms))
}

/// Stop now: a try in progress is abandoned, and the host releases it.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_cancel(r: *mut ShimmerReconnect) -> i32 {
    input(r, |c| c.cancel())
}

/// When to tick, on the monotonic clock; -1 once the reconnect has ended.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_next_deadline(r: *mut ShimmerReconnect) -> i64 {
    with(r, -1, |r| r.reconnector.next_deadline().map_or(-1, |d| d as i64))
}

/// Tries started so far.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_attempts(r: *mut ShimmerReconnect) -> u32 {
    with(r, 0, |r| r.reconnector.attempts())
}

/// How it ended (`SHIMMER_RECONNECT_OUTCOME_*`); -1 while it is active.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_outcome(r: *mut ShimmerReconnect) -> i32 {
    with(r, -1, |r| r.reconnector.outcome().map_or(-1, outcome_code))
}

fn outcome_code(outcome: ReconnectOutcome) -> i32 {
    match outcome {
        ReconnectOutcome::Connected => SHIMMER_RECONNECT_OUTCOME_CONNECTED,
        ReconnectOutcome::Cancelled => SHIMMER_RECONNECT_OUTCOME_CANCELLED,
        ReconnectOutcome::GaveUp => SHIMMER_RECONNECT_OUTCOME_GAVE_UP,
    }
}

/// Makes the next step current and returns its kind (`SHIMMER_RECONNECT_STEP_*`); NONE if there is
/// none.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_next_step(r: *mut ShimmerReconnect) -> i32 {
    with(r, SHIMMER_RECONNECT_STEP_NONE, |r| {
        r.current = r.steps.pop_front();
        match r.current {
            None => SHIMMER_RECONNECT_STEP_NONE,
            Some(ReconnectAction::StartAttempt { .. }) => SHIMMER_RECONNECT_STEP_START,
            Some(ReconnectAction::AbandonAttempt { .. }) => SHIMMER_RECONNECT_STEP_ABANDON,
            Some(ReconnectAction::AttemptFailed { .. }) => SHIMMER_RECONNECT_STEP_FAILED,
            Some(ReconnectAction::CloseLateLink { .. }) => SHIMMER_RECONNECT_STEP_CLOSE_LATE_LINK,
            Some(ReconnectAction::Finished(_)) => SHIMMER_RECONNECT_STEP_FINISHED,
        }
    })
}

/// The current step's try; 0 for FINISHED and after none.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_step_attempt(r: *mut ShimmerReconnect) -> u32 {
    with(r, 0, |r| match r.current {
        Some(
            ReconnectAction::StartAttempt { attempt }
            | ReconnectAction::AbandonAttempt { attempt, .. }
            | ReconnectAction::AttemptFailed { attempt, .. }
            | ReconnectAction::CloseLateLink { attempt },
        ) => attempt,
        _ => 0,
    })
}

/// The current step's code: an ABANDON's reason, a FAILED's timed-out flag, a FINISHED's outcome;
/// 0 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_step_code(r: *mut ShimmerReconnect) -> i32 {
    with(r, 0, |r| match r.current {
        Some(ReconnectAction::AbandonAttempt { reason, .. }) => match reason {
            AbandonReason::Timeout => SHIMMER_RECONNECT_ABANDON_TIMEOUT,
            AbandonReason::Cancelled => SHIMMER_RECONNECT_ABANDON_CANCELLED,
        },
        Some(ReconnectAction::AttemptFailed { timed_out, .. }) => timed_out as i32,
        Some(ReconnectAction::Finished(outcome)) => outcome_code(outcome),
        _ => 0,
    })
}

/// A FAILED step's wait until the next try, in milliseconds; -1 when giving up and for any other
/// step.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_step_delay_ms(r: *mut ShimmerReconnect) -> i64 {
    with(r, -1, |r| match r.current {
        Some(ReconnectAction::AttemptFailed {
            next_delay_ms: Some(ms),
            ..
        }) => ms as i64,
        _ => -1,
    })
}

/// What to send once the link is back (`SHIMMER_RECONNECT_RESUME_*`), from what the device was
/// doing for the host when the link was lost (`was_*`, 0 or 1) and what it says now (`now_*`: 1
/// yes, 0 no, -1 not known). SHIMMER_ERROR_ARGUMENT for any other value.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_reconnect_plan_resume(
    was_streaming: i32,
    was_sd_logging: i32,
    now_streaming: i32,
    now_sd_logging: i32,
) -> i32 {
    let flag = |v: i32| match v {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    let (Some(streaming), Some(sd_logging)) = (flag(was_streaming), flag(was_sd_logging)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let after = |v: i32| match v {
        -1 => Ok(None),
        0 | 1 => Ok(Some(v == 1)),
        _ => Err(()),
    };
    let (Ok(s), Ok(l)) = (after(now_streaming), after(now_sd_logging)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let status = (s.is_some() || l.is_some()).then_some(StatusAfter {
        streaming: s,
        sd_logging: l,
    });
    match plan_stream_resume(
        ActivityAtDrop {
            streaming,
            sd_logging,
        },
        status,
    ) {
        StreamResumeAction::None => SHIMMER_RECONNECT_RESUME_NONE,
        StreamResumeAction::StartStreaming => SHIMMER_RECONNECT_RESUME_START_STREAMING,
        StreamResumeAction::StartStreamingAndLogging => {
            SHIMMER_RECONNECT_RESUME_START_STREAMING_AND_LOGGING
        }
    }
}
