//! Reconnecting after a lost link (DEV-1484): when to try, when to give up, and what to send once
//! the link is back. In the C ABI from ABI 33 (`ffi::reconnect`).
//!
//! A device that goes out of range, or is switched off, ends the link. Over BLE a host reconnects
//! by the platform's id for the device it already had, and over Bluetooth Classic by reopening the
//! same serial port, so neither needs the user to pick the device again. What a host needs from
//! the library is the policy around those attempts, the same in every binding:
//!
//! - **When.** [`reconnect_delay_ms`] and [`next_reconnect_delay_ms`]: 1 s before the first try,
//!   then 2, 4, 8 and at most 15 s between tries, until the host cancels or an optional limit on
//!   tries or time runs out.
//! - **The tries themselves.** [`Reconnector`], driven like the protocol: the host passes its
//!   monotonic time to every call, calls [`Reconnector::tick`] when [`Reconnector::next_deadline`]
//!   is due, and reports how each try it started ended. Each try has a deadline, because a BLE
//!   connect on Windows can stay pending forever (DEV-845); one that overruns is abandoned, and the
//!   host is told to release it.
//! - **What to send once back.** [`plan_stream_resume`]: the firmware stops the stream when the
//!   link drops and leaves an SD log running.
//!
//! No I/O and no clock, like the rest of the core: the host opens the link, runs the handshake, and
//! sends the commands.

use crate::model::DeviceStatus;

// ---------------------------------------------------------------------------------------------
// The policy
// ---------------------------------------------------------------------------------------------

/// When to try reconnecting, and when to stop. All times in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReconnectPolicy {
    /// Wait before the first try: a device that has just dropped the link takes a moment to
    /// advertise again (BLE) or to accept a new RFCOMM link.
    pub initial_delay_ms: u64,
    /// Wait before the second try. Each later wait is this times `backoff_factor`.
    pub retry_delay_ms: u64,
    /// How much longer each wait is than the one before. 1 keeps them equal.
    pub backoff_factor: f64,
    /// The longest wait between tries.
    pub max_delay_ms: u64,
    /// How long one try may take before it is abandoned.
    pub attempt_timeout_ms: u64,
    /// After abandoning a try, how long to wait for the host to report it over before the next one
    /// is due. A try that still holds the link would make the next fail.
    pub settle_ms: u64,
    /// Stop after this many tries. `None`: until cancelled.
    pub max_attempts: Option<u32>,
    /// Stop once the next try would start later than this after the link was lost. `None`: no
    /// limit.
    pub max_duration_ms: Option<u64>,
}

impl Default for ReconnectPolicy {
    /// Tries at 1 s, then 2, 4, 8 and every 15 s after that, each allowed 30 s, until cancelled.
    fn default() -> Self {
        ReconnectPolicy {
            initial_delay_ms: 1000,
            retry_delay_ms: 2000,
            backoff_factor: 2.0,
            max_delay_ms: 15000,
            attempt_timeout_ms: 30000,
            settle_ms: 5000,
            max_attempts: None,
            max_duration_ms: None,
        }
    }
}

impl ReconnectPolicy {
    /// This policy with what it cannot use replaced: a `backoff_factor` that is not finite or is
    /// below 1 (waits never shrink) and an `attempt_timeout_ms` of 0 take the default's; a
    /// `max_attempts` or `max_duration_ms` of 0 means no limit.
    pub fn sanitized(self) -> ReconnectPolicy {
        let d = ReconnectPolicy::default();
        ReconnectPolicy {
            backoff_factor: if self.backoff_factor.is_finite() && self.backoff_factor >= 1.0 {
                self.backoff_factor
            } else {
                d.backoff_factor
            },
            attempt_timeout_ms: if self.attempt_timeout_ms > 0 {
                self.attempt_timeout_ms
            } else {
                d.attempt_timeout_ms
            },
            max_attempts: self.max_attempts.filter(|&n| n > 0),
            max_duration_ms: self.max_duration_ms.filter(|&ms| ms > 0),
            ..self
        }
    }
}

/// How long to wait before try `attempt` (1 for the first).
///
/// The first waits `initial_delay_ms`. Try n (n ≥ 2) waits
/// `retry_delay_ms × backoff_factor^(n−2)`, rounded to the millisecond, and never more than
/// `max_delay_ms`. With the default policy: 1000, 2000, 4000, 8000, 15000, 15000, …
pub fn reconnect_delay_ms(policy: &ReconnectPolicy, attempt: u32) -> u64 {
    if attempt <= 1 {
        return policy.initial_delay_ms;
    }
    let exponent = (attempt - 2).min(i32::MAX as u32) as i32;
    let grown = policy.retry_delay_ms as f64 * policy.backoff_factor.powi(exponent);
    let capped = grown.min(policy.max_delay_ms as f64);
    capped.round() as u64
}

/// After a try fails, how long to wait before the next, or `None` to give up.
///
/// Gives up once `failed_attempts` reaches `max_attempts`, or when the next try would start
/// after `max_duration_ms` (counted, like `elapsed_ms`, from when the link was lost).
pub fn next_reconnect_delay_ms(
    policy: &ReconnectPolicy,
    failed_attempts: u32,
    elapsed_ms: u64,
) -> Option<u64> {
    if policy
        .max_attempts
        .is_some_and(|max| failed_attempts >= max)
    {
        return None;
    }
    let delay = reconnect_delay_ms(policy, failed_attempts.saturating_add(1));
    match policy.max_duration_ms {
        Some(max) if elapsed_ms.saturating_add(delay) > max => None,
        _ => Some(delay),
    }
}

// ---------------------------------------------------------------------------------------------
// Resuming what was running
// ---------------------------------------------------------------------------------------------

/// What the device was doing for the host when the link was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivityAtDrop {
    /// Streaming to this host.
    pub streaming: bool,
    /// Logging to its SD card.
    pub sd_logging: bool,
}

/// What the device says once the link is back, as far as it says: `None` for what is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatusAfter {
    pub streaming: Option<bool>,
    pub sd_logging: Option<bool>,
}

impl From<&DeviceStatus> for StatusAfter {
    fn from(status: &DeviceStatus) -> Self {
        StatusAfter {
            streaming: Some(status.streaming),
            sd_logging: Some(status.sd_logging),
        }
    }
}

/// What to send once the link is back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamResumeAction {
    None,
    StartStreaming,
    StartStreamingAndLogging,
}

/// What to send to a Shimmer3 or Shimmer3R, once reconnected, to put back what was running when
/// the link was lost.
///
/// The firmware's rule on a lost link (log-and-stream-common `Comms/shimmer_bt_uart.c`, the "BT is
/// disconnected" branch): it stops the stream (`ShimTask_setStopStreaming`) and leaves an SD log
/// running, because `ShimSens_stopSensing` closes the log only when the log itself was told to
/// stop (`Sensing/shimmer_sensing.c`). So:
///
/// | Before | Status after | Send |
/// |---|---|---|
/// | not streaming | anything | nothing |
/// | streaming | streaming | nothing: it never stopped |
/// | streaming, no log | not streaming | start streaming |
/// | streaming and logging | logging | start streaming: the log went on |
/// | streaming and logging | not logging | start streaming and logging: the log ended too |
/// | streaming and logging | unknown | start streaming |
///
/// Only a stream is put back. A log running on its own goes on without the link, and one that
/// ended is not restarted. Without a status, a second log is never started on a guess. A Verisense
/// has no SD log in this sense: pass `sd_logging: false`.
pub fn plan_stream_resume(
    before: ActivityAtDrop,
    after: Option<StatusAfter>,
) -> StreamResumeAction {
    if !before.streaming {
        return StreamResumeAction::None;
    }
    let after = after.unwrap_or_default();
    if after.streaming == Some(true) {
        return StreamResumeAction::None;
    }
    if before.sd_logging && after.sd_logging == Some(false) {
        return StreamResumeAction::StartStreamingAndLogging;
    }
    StreamResumeAction::StartStreaming
}

// ---------------------------------------------------------------------------------------------
// The tries
// ---------------------------------------------------------------------------------------------

/// Why a try was abandoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbandonReason {
    /// It overran `attempt_timeout_ms`.
    Timeout,
    /// The host cancelled the reconnect.
    Cancelled,
}

/// How a reconnect ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconnectOutcome {
    Connected,
    Cancelled,
    GaveUp,
}

/// What the host does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconnectAction {
    /// Start try `attempt`: open a new link to the same device and run the handshake, then report
    /// [`Reconnector::attempt_succeeded`] or [`Reconnector::attempt_failed`].
    StartAttempt { attempt: u32 },
    /// Stop try `attempt` and release what it holds (for BLE, disconnect the device, which ends a
    /// connect that is still pending). Report it over with `attempt_failed` once it has unwound.
    AbandonAttempt { attempt: u32, reason: AbandonReason },
    /// Try `attempt` failed. `next_delay_ms` is how long until the next, `None` when giving up.
    AttemptFailed {
        attempt: u32,
        timed_out: bool,
        next_delay_ms: Option<u64>,
    },
    /// Try `attempt`, already abandoned, connected anyway: close that link.
    CloseLateLink { attempt: u32 },
    /// The reconnect is over.
    Finished(ReconnectOutcome),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting { until_ms: u64 },
    Trying { attempt: u32, deadline_ms: u64 },
    Settling { attempt: u32, until_ms: u64 },
    Done(ReconnectOutcome),
}

/// One reconnect, from the lost link to its outcome.
///
/// Created when the link is lost. Its first try is due `initial_delay_ms` later. The host passes
/// its monotonic time (milliseconds) to every call, and acts on the actions each returns, in order.
/// A report about a try that is not the current one is ignored, except that one abandoned try
/// connecting anyway is answered with [`ReconnectAction::CloseLateLink`].
#[derive(Debug, Clone)]
pub struct Reconnector {
    policy: ReconnectPolicy,
    started_ms: u64,
    attempts: u32,
    state: State,
    /// Tries abandoned and not yet reported over: one that connects anyway is closed.
    abandoned: Vec<u32>,
}

impl Reconnector {
    /// The link was lost at `now_ms`.
    pub fn new(policy: ReconnectPolicy, now_ms: u64) -> Reconnector {
        let policy = policy.sanitized();
        let until_ms = now_ms.saturating_add(reconnect_delay_ms(&policy, 1));
        Reconnector {
            policy,
            started_ms: now_ms,
            attempts: 0,
            state: State::Waiting { until_ms },
            abandoned: Vec::new(),
        }
    }

    pub fn policy(&self) -> &ReconnectPolicy {
        &self.policy
    }

    /// Tries started so far.
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// True until the reconnect ends.
    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Done(_))
    }

    /// How it ended, once it has.
    pub fn outcome(&self) -> Option<ReconnectOutcome> {
        match self.state {
            State::Done(outcome) => Some(outcome),
            _ => None,
        }
    }

    /// When to call [`tick`](Self::tick) next, or `None` once it has ended.
    pub fn next_deadline(&self) -> Option<u64> {
        match self.state {
            State::Waiting { until_ms } => Some(until_ms),
            State::Trying { deadline_ms, .. } => Some(deadline_ms),
            State::Settling { until_ms, .. } => Some(until_ms),
            State::Done(_) => None,
        }
    }

    /// Advance to `now_ms`: start a try that is due, abandon one that overran, or move on from an
    /// abandoned try that never reported back.
    pub fn tick(&mut self, now_ms: u64) -> Vec<ReconnectAction> {
        match self.state {
            State::Waiting { until_ms } if now_ms >= until_ms => {
                self.attempts += 1;
                let attempt = self.attempts;
                self.state = State::Trying {
                    attempt,
                    deadline_ms: now_ms.saturating_add(self.policy.attempt_timeout_ms),
                };
                vec![ReconnectAction::StartAttempt { attempt }]
            }
            State::Trying {
                attempt,
                deadline_ms,
            } if now_ms >= deadline_ms => {
                self.abandoned.push(attempt);
                self.state = State::Settling {
                    attempt,
                    until_ms: now_ms.saturating_add(self.policy.settle_ms),
                };
                vec![ReconnectAction::AbandonAttempt {
                    attempt,
                    reason: AbandonReason::Timeout,
                }]
            }
            State::Settling { attempt, until_ms } if now_ms >= until_ms => {
                self.failed(attempt, true, now_ms)
            }
            _ => Vec::new(),
        }
    }

    /// Try `attempt` connected, and the handshake is done.
    pub fn attempt_succeeded(&mut self, attempt: u32, now_ms: u64) -> Vec<ReconnectAction> {
        match self.state {
            State::Trying {
                attempt: current, ..
            } if current == attempt => {
                self.state = State::Done(ReconnectOutcome::Connected);
                vec![ReconnectAction::Finished(ReconnectOutcome::Connected)]
            }
            _ => {
                if !self.forget_abandoned(attempt) {
                    return Vec::new();
                }
                let mut actions = vec![ReconnectAction::CloseLateLink { attempt }];
                if let State::Settling {
                    attempt: settling, ..
                } = self.state
                {
                    if settling == attempt {
                        actions.extend(self.failed(attempt, true, now_ms));
                    }
                }
                actions
            }
        }
    }

    /// Try `attempt` failed, or an abandoned try has unwound.
    pub fn attempt_failed(&mut self, attempt: u32, now_ms: u64) -> Vec<ReconnectAction> {
        self.forget_abandoned(attempt);
        match self.state {
            State::Trying {
                attempt: current, ..
            } if current == attempt => self.failed(attempt, false, now_ms),
            State::Settling {
                attempt: current, ..
            } if current == attempt => self.failed(attempt, true, now_ms),
            _ => Vec::new(),
        }
    }

    /// Stop now. A try in progress is abandoned; the host releases it.
    pub fn cancel(&mut self) -> Vec<ReconnectAction> {
        let mut actions = Vec::new();
        match self.state {
            State::Done(_) => return actions,
            State::Trying { attempt, .. } => {
                self.abandoned.push(attempt);
                actions.push(ReconnectAction::AbandonAttempt {
                    attempt,
                    reason: AbandonReason::Cancelled,
                });
            }
            _ => {}
        }
        self.state = State::Done(ReconnectOutcome::Cancelled);
        actions.push(ReconnectAction::Finished(ReconnectOutcome::Cancelled));
        actions
    }

    fn forget_abandoned(&mut self, attempt: u32) -> bool {
        match self.abandoned.iter().position(|&a| a == attempt) {
            Some(i) => {
                self.abandoned.remove(i);
                true
            }
            None => false,
        }
    }

    fn failed(&mut self, attempt: u32, timed_out: bool, now_ms: u64) -> Vec<ReconnectAction> {
        let elapsed = now_ms.saturating_sub(self.started_ms);
        let next = next_reconnect_delay_ms(&self.policy, self.attempts, elapsed);
        let mut actions = vec![ReconnectAction::AttemptFailed {
            attempt,
            timed_out,
            next_delay_ms: next,
        }];
        match next {
            Some(delay) => {
                self.state = State::Waiting {
                    until_ms: now_ms.saturating_add(delay),
                };
            }
            None => {
                self.state = State::Done(ReconnectOutcome::GaveUp);
                actions.push(ReconnectAction::Finished(ReconnectOutcome::GaveUp));
            }
        }
        actions
    }
}
