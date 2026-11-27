//! The reconnect policy, the tries and the stream-resume rule (DEV-1484), against the same inputs
//! and results every host is held to.

mod common;

use common::TracedReconnect;
use shimmer_logandstream::model::DeviceStatus;
use shimmer_logandstream::reconnect::{
    next_reconnect_delay_ms, plan_stream_resume, reconnect_delay_ms, AbandonReason, ActivityAtDrop,
    ReconnectAction, ReconnectOutcome, ReconnectPolicy, Reconnector, StatusAfter,
    StreamResumeAction,
};

use ReconnectAction::*;

fn policy() -> ReconnectPolicy {
    ReconnectPolicy::default()
}

// ---- the policy -------------------------------------------------------------------------------

#[test]
fn default_policy() {
    assert_eq!(
        policy(),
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
    );
}

#[test]
fn sanitized_replaces_what_it_cannot_use() {
    let p = ReconnectPolicy {
        backoff_factor: 0.5,
        attempt_timeout_ms: 0,
        max_attempts: Some(0),
        max_duration_ms: Some(0),
        ..policy()
    }
    .sanitized();
    assert_eq!(p.backoff_factor, 2.0);
    assert_eq!(p.attempt_timeout_ms, 30000);
    assert_eq!(p.max_attempts, None);
    assert_eq!(p.max_duration_ms, None);
    assert_eq!(
        ReconnectPolicy {
            backoff_factor: f64::NAN,
            ..policy()
        }
        .sanitized()
        .backoff_factor,
        2.0
    );
    let kept = ReconnectPolicy {
        backoff_factor: 1.0,
        max_attempts: Some(3),
        ..policy()
    }
    .sanitized();
    assert_eq!(kept.backoff_factor, 1.0);
    assert_eq!(kept.max_attempts, Some(3));
}

#[test]
fn waits_grow_to_the_cap() {
    let p = policy();
    let waits: Vec<u64> = [1, 2, 3, 4, 5, 6, 20]
        .iter()
        .map(|&n| reconnect_delay_ms(&p, n))
        .collect();
    assert_eq!(waits, [1000, 2000, 4000, 8000, 15000, 15000, 15000]);
    assert_eq!(reconnect_delay_ms(&p, 0), 1000);
    assert_eq!(reconnect_delay_ms(&p, u32::MAX), 15000);
}

#[test]
fn a_factor_of_one_keeps_the_waits_equal() {
    let p = ReconnectPolicy {
        initial_delay_ms: 0,
        retry_delay_ms: 3000,
        backoff_factor: 1.0,
        ..policy()
    };
    let waits: Vec<u64> = (1..=4).map(|n| reconnect_delay_ms(&p, n)).collect();
    assert_eq!(waits, [0, 3000, 3000, 3000]);
}

#[test]
fn waits_round_to_the_millisecond() {
    let p = ReconnectPolicy {
        retry_delay_ms: 1000,
        backoff_factor: 1.5,
        max_delay_ms: 1_000_000_000,
        ..policy()
    };
    let waits: Vec<u64> = (2..=6).map(|n| reconnect_delay_ms(&p, n)).collect();
    assert_eq!(waits, [1000, 1500, 2250, 3375, 5063]); // 5062.5
}

#[test]
fn next_delay_and_giving_up() {
    let p = policy();
    assert_eq!(next_reconnect_delay_ms(&p, 1, 0), Some(2000));
    assert_eq!(next_reconnect_delay_ms(&p, 100, 1_000_000_000), Some(15000));

    let p = ReconnectPolicy {
        max_attempts: Some(3),
        ..policy()
    };
    assert_eq!(next_reconnect_delay_ms(&p, 2, 0), Some(4000));
    assert_eq!(next_reconnect_delay_ms(&p, 3, 0), None);

    let p = ReconnectPolicy {
        max_duration_ms: Some(10000),
        ..policy()
    };
    assert_eq!(next_reconnect_delay_ms(&p, 1, 8000), Some(2000)); // starts at exactly 10 s
    assert_eq!(next_reconnect_delay_ms(&p, 1, 8001), None);
}

// ---- the resume rule ----------------------------------------------------------------------------

const IDLE: ActivityAtDrop = ActivityAtDrop {
    streaming: false,
    sd_logging: false,
};
const STREAMING: ActivityAtDrop = ActivityAtDrop {
    streaming: true,
    sd_logging: false,
};
const BOTH: ActivityAtDrop = ActivityAtDrop {
    streaming: true,
    sd_logging: true,
};
const LOG_ONLY: ActivityAtDrop = ActivityAtDrop {
    streaming: false,
    sd_logging: true,
};

fn after(streaming: Option<bool>, sd_logging: Option<bool>) -> Option<StatusAfter> {
    Some(StatusAfter {
        streaming,
        sd_logging,
    })
}

#[test]
fn nothing_comes_back_when_nothing_streamed() {
    assert_eq!(plan_stream_resume(IDLE, None), StreamResumeAction::None);
    assert_eq!(
        plan_stream_resume(LOG_ONLY, after(Some(false), Some(false))),
        StreamResumeAction::None
    );
    assert_eq!(
        plan_stream_resume(LOG_ONLY, after(Some(false), Some(true))),
        StreamResumeAction::None
    );
}

#[test]
fn nothing_is_sent_to_a_device_still_streaming() {
    assert_eq!(
        plan_stream_resume(STREAMING, after(Some(true), Some(false))),
        StreamResumeAction::None
    );
    assert_eq!(
        plan_stream_resume(BOTH, after(Some(true), Some(true))),
        StreamResumeAction::None
    );
}

#[test]
fn a_stream_without_a_log_restarts() {
    assert_eq!(
        plan_stream_resume(STREAMING, after(Some(false), Some(false))),
        StreamResumeAction::StartStreaming
    );
    assert_eq!(
        plan_stream_resume(STREAMING, None),
        StreamResumeAction::StartStreaming
    );
}

#[test]
fn only_the_stream_restarts_when_the_log_went_on() {
    assert_eq!(
        plan_stream_resume(BOTH, after(Some(false), Some(true))),
        StreamResumeAction::StartStreaming
    );
}

#[test]
fn both_restart_when_the_log_ended_too() {
    assert_eq!(
        plan_stream_resume(BOTH, after(Some(false), Some(false))),
        StreamResumeAction::StartStreamingAndLogging
    );
}

#[test]
fn a_second_log_is_never_started_on_a_guess() {
    assert_eq!(
        plan_stream_resume(BOTH, None),
        StreamResumeAction::StartStreaming
    );
    assert_eq!(
        plan_stream_resume(BOTH, after(Some(false), None)),
        StreamResumeAction::StartStreaming
    );
    assert_eq!(
        plan_stream_resume(BOTH, after(None, None)),
        StreamResumeAction::StartStreaming
    );
}

#[test]
fn a_device_status_reads_as_known() {
    let status = DeviceStatus {
        docked: false,
        sensing: true,
        rtc_set: true,
        sd_logging: true,
        streaming: false,
        sd_present: true,
        sd_error: false,
        red_led_on: false,
        usb_plugged_in: None,
        audio_recording: None,
        audio_fault: None,
    };
    assert_eq!(
        StatusAfter::from(&status),
        StatusAfter {
            streaming: Some(false),
            sd_logging: Some(true)
        }
    );
    assert_eq!(
        plan_stream_resume(BOTH, Some(StatusAfter::from(&status))),
        StreamResumeAction::StartStreaming
    );
}

// ---- the tries ----------------------------------------------------------------------------------

/// Drive a reconnect from a loss at 0 ms. Each try's result is decided by `answer(attempt, now)`;
/// `Some(true)` connects at once, `Some(false)` fails at once, `None` hangs until abandoned, then
/// unwinds at once if `hang_unwinds`. Returns the times each try started and every action.
fn drive(
    p: ReconnectPolicy,
    hang_unwinds: bool,
    mut answer: impl FnMut(u32) -> Option<bool>,
) -> (
    Vec<u64>,
    Vec<(u64, ReconnectAction)>,
    Option<ReconnectOutcome>,
) {
    let mut r = Reconnector::new(p, 0);
    let mut starts = Vec::new();
    let mut log = Vec::new();
    while let Some(now) = r.next_deadline() {
        let mut pending: Vec<ReconnectAction> = r.tick(now);
        while let Some(action) = pending.first().copied() {
            pending.remove(0);
            log.push((now, action));
            match action {
                StartAttempt { attempt } => {
                    starts.push(now);
                    match answer(attempt) {
                        Some(true) => pending.extend(r.attempt_succeeded(attempt, now)),
                        Some(false) => pending.extend(r.attempt_failed(attempt, now)),
                        None => {}
                    }
                }
                AbandonAttempt { attempt, .. } if hang_unwinds => {
                    pending.extend(r.attempt_failed(attempt, now));
                }
                _ => {}
            }
        }
        assert!(log.len() < 1000, "runaway reconnect");
    }
    (starts, log, r.outcome())
}

#[test]
fn connects_on_the_first_try_after_the_initial_wait() {
    let mut r = Reconnector::new(policy(), 0);
    assert_eq!(r.next_deadline(), Some(1000));
    assert!(r.tick(999).is_empty());
    assert_eq!(r.tick(1000), [StartAttempt { attempt: 1 }]);
    assert_eq!(r.next_deadline(), Some(31000));
    assert_eq!(
        r.attempt_succeeded(1, 1000),
        [Finished(ReconnectOutcome::Connected)]
    );
    assert!(!r.is_active());
    assert_eq!(r.outcome(), Some(ReconnectOutcome::Connected));
    assert_eq!(r.attempts(), 1);
    assert_eq!(r.next_deadline(), None);
}

#[test]
fn waits_longer_after_each_failure_up_to_the_cap() {
    let (starts, log, outcome) = drive(policy(), true, |n| Some(n >= 6));
    assert_eq!(starts, [1000, 3000, 7000, 15000, 30000, 45000]);
    assert_eq!(outcome, Some(ReconnectOutcome::Connected));
    let next: Vec<Option<u64>> = log
        .iter()
        .filter_map(|(_, a)| match a {
            AttemptFailed {
                timed_out: false,
                next_delay_ms,
                ..
            } => Some(*next_delay_ms),
            _ => None,
        })
        .collect();
    assert_eq!(
        next,
        [Some(2000), Some(4000), Some(8000), Some(15000), Some(15000)]
    );
}

#[test]
fn a_try_that_overruns_is_abandoned_and_the_next_follows() {
    let p = ReconnectPolicy {
        attempt_timeout_ms: 10000,
        ..policy()
    };
    let (starts, log, outcome) = drive(p, true, |n| if n == 1 { None } else { Some(true) });
    assert_eq!(starts, [1000, 13000]);
    assert_eq!(outcome, Some(ReconnectOutcome::Connected));
    assert!(log.contains(&(
        11000,
        AbandonAttempt {
            attempt: 1,
            reason: AbandonReason::Timeout
        }
    )));
    assert!(log.contains(&(
        11000,
        AttemptFailed {
            attempt: 1,
            timed_out: true,
            next_delay_ms: Some(2000)
        }
    )));
}

#[test]
fn an_abandoned_try_that_never_reports_back_is_given_settle_ms() {
    let p = ReconnectPolicy {
        attempt_timeout_ms: 10000,
        settle_ms: 5000,
        ..policy()
    };
    let (starts, log, _) = drive(p, false, |n| if n == 1 { None } else { Some(true) });
    // abandoned at 11 s, settle 5 s, then the 2 s wait
    assert_eq!(starts, [1000, 18000]);
    assert!(log.contains(&(
        16000,
        AttemptFailed {
            attempt: 1,
            timed_out: true,
            next_delay_ms: Some(2000)
        }
    )));
}

#[test]
fn a_late_success_is_closed() {
    let p = ReconnectPolicy {
        attempt_timeout_ms: 10000,
        settle_ms: 1000,
        max_attempts: Some(1),
        ..policy()
    };
    let mut r = Reconnector::new(p, 0);
    assert_eq!(r.tick(1000), [StartAttempt { attempt: 1 }]);
    assert_eq!(
        r.tick(11000),
        [AbandonAttempt {
            attempt: 1,
            reason: AbandonReason::Timeout
        }]
    );
    assert_eq!(
        r.tick(12000),
        [
            AttemptFailed {
                attempt: 1,
                timed_out: true,
                next_delay_ms: None
            },
            Finished(ReconnectOutcome::GaveUp)
        ]
    );
    // It connects anyway: that link is to be closed, and the outcome stands.
    assert_eq!(
        r.attempt_succeeded(1, 12500),
        [CloseLateLink { attempt: 1 }]
    );
    assert_eq!(r.outcome(), Some(ReconnectOutcome::GaveUp));
    // Reported once only.
    assert!(r.attempt_succeeded(1, 12600).is_empty());
}

#[test]
fn a_late_success_while_settling_ends_the_settle() {
    let p = ReconnectPolicy {
        attempt_timeout_ms: 10000,
        ..policy()
    };
    let mut r = Reconnector::new(p, 0);
    r.tick(1000);
    r.tick(11000);
    assert_eq!(
        r.attempt_succeeded(1, 11500),
        [
            CloseLateLink { attempt: 1 },
            AttemptFailed {
                attempt: 1,
                timed_out: true,
                next_delay_ms: Some(2000)
            }
        ]
    );
    assert_eq!(r.next_deadline(), Some(13500));
}

#[test]
fn cancel_during_the_initial_wait_starts_nothing() {
    let mut r = Reconnector::new(policy(), 0);
    assert!(r.tick(500).is_empty());
    assert_eq!(r.cancel(), [Finished(ReconnectOutcome::Cancelled)]);
    assert_eq!(r.attempts(), 0);
    assert!(r.tick(10000).is_empty());
    assert_eq!(r.next_deadline(), None);
}

#[test]
fn cancel_abandons_a_try_in_progress() {
    let mut r = Reconnector::new(policy(), 0);
    r.tick(1000);
    assert_eq!(
        r.cancel(),
        [
            AbandonAttempt {
                attempt: 1,
                reason: AbandonReason::Cancelled
            },
            Finished(ReconnectOutcome::Cancelled)
        ]
    );
    assert_eq!(r.attempts(), 1);
    // It connects anyway: close it; the outcome stands.
    assert_eq!(r.attempt_succeeded(1, 1500), [CloseLateLink { attempt: 1 }]);
    assert_eq!(r.outcome(), Some(ReconnectOutcome::Cancelled));
    assert!(r.cancel().is_empty());
}

#[test]
fn cancel_during_the_wait_after_a_failure() {
    let mut r = Reconnector::new(policy(), 0);
    r.tick(1000);
    r.attempt_failed(1, 1000);
    assert_eq!(r.cancel(), [Finished(ReconnectOutcome::Cancelled)]);
    assert!(r.tick(60000).is_empty());
    assert_eq!(r.attempts(), 1);
}

#[test]
fn cancel_after_it_ended_does_nothing() {
    let mut r = Reconnector::new(policy(), 0);
    r.tick(1000);
    r.attempt_succeeded(1, 1000);
    assert!(r.cancel().is_empty());
    assert_eq!(r.outcome(), Some(ReconnectOutcome::Connected));
}

#[test]
fn gives_up_after_max_attempts() {
    let p = ReconnectPolicy {
        max_attempts: Some(3),
        ..policy()
    };
    let (starts, log, outcome) = drive(p, true, |_| Some(false));
    assert_eq!(starts.len(), 3);
    assert_eq!(outcome, Some(ReconnectOutcome::GaveUp));
    let next: Vec<Option<u64>> = log
        .iter()
        .filter_map(|(_, a)| match a {
            AttemptFailed { next_delay_ms, .. } => Some(*next_delay_ms),
            _ => None,
        })
        .collect();
    assert_eq!(next, [Some(2000), Some(4000), None]);
    assert_eq!(
        log.last().map(|(_, a)| *a),
        Some(Finished(ReconnectOutcome::GaveUp))
    );
}

#[test]
fn gives_up_once_the_next_try_would_start_after_max_duration() {
    let p = ReconnectPolicy {
        max_duration_ms: Some(8000),
        ..policy()
    };
    let (starts, log, outcome) = drive(p, true, |_| Some(false));
    // 1 s, 3 s, 7 s; the next would be at 15 s
    assert_eq!(starts, [1000, 3000, 7000]);
    assert_eq!(outcome, Some(ReconnectOutcome::GaveUp));
    assert_eq!(
        log.last(),
        Some(&(7000, Finished(ReconnectOutcome::GaveUp)))
    );
}

#[test]
fn reports_about_other_tries_are_ignored() {
    let mut r = Reconnector::new(policy(), 0);
    r.tick(1000);
    assert!(r.attempt_failed(5, 1000).is_empty());
    assert!(r.attempt_succeeded(5, 1000).is_empty());
    assert_eq!(r.next_deadline(), Some(31000));
}

#[test]
fn the_policy_is_sanitized_on_the_way_in() {
    let r = Reconnector::new(
        ReconnectPolicy {
            attempt_timeout_ms: 0,
            ..policy()
        },
        0,
    );
    assert_eq!(r.policy().attempt_timeout_ms, 30000);
}

// ---- the conformance traces (`reconnect_*`), replayed by every binding ---------------------------

#[test]
fn trace_the_first_try_connects() {
    let mut r = TracedReconnect::new("reconnect_first_try_connects", policy(), 1000);
    assert!(r.tick(1999).is_empty());
    assert_eq!(r.tick(2000), [StartAttempt { attempt: 1 }]);
    assert_eq!(
        r.succeeded(1, 2400),
        [Finished(ReconnectOutcome::Connected)]
    );
    assert!(r.tick(60000).is_empty());
}

#[test]
fn trace_waits_grow_between_failed_tries() {
    let mut r = TracedReconnect::new("reconnect_waits_grow_between_failed_tries", policy(), 0);
    r.tick(1000);
    assert_eq!(
        r.failed(1, 1200),
        [AttemptFailed {
            attempt: 1,
            timed_out: false,
            next_delay_ms: Some(2000)
        }]
    );
    assert!(r.tick(3199).is_empty());
    r.tick(3200);
    r.failed(2, 3300);
    r.tick(7300);
    r.failed(3, 7400);
    r.tick(15400);
    r.failed(4, 15500);
    r.tick(30500);
    r.failed(5, 30600);
    r.tick(45600);
    assert_eq!(r.succeeded(6, 45900), [Finished(ReconnectOutcome::Connected)]);
}

#[test]
fn trace_a_try_that_overruns_is_abandoned() {
    let mut r = TracedReconnect::new("reconnect_a_try_that_overruns_is_abandoned", policy(), 0);
    r.tick(1000);
    assert!(r.tick(30999).is_empty());
    assert_eq!(
        r.tick(31000),
        [AbandonAttempt {
            attempt: 1,
            reason: AbandonReason::Timeout
        }]
    );
    // The host releases it and says so: the next try is waited for from there.
    assert_eq!(
        r.failed(1, 31200),
        [AttemptFailed {
            attempt: 1,
            timed_out: true,
            next_delay_ms: Some(2000)
        }]
    );
    r.tick(33200);
    assert_eq!(r.succeeded(2, 33500), [Finished(ReconnectOutcome::Connected)]);
}

#[test]
fn trace_an_abandoned_try_that_never_reports_is_moved_on_from() {
    let mut r = TracedReconnect::new("reconnect_an_abandoned_try_never_reports", policy(), 0);
    r.tick(1000);
    r.tick(31000);
    assert!(r.tick(35999).is_empty());
    assert_eq!(
        r.tick(36000),
        [AttemptFailed {
            attempt: 1,
            timed_out: true,
            next_delay_ms: Some(2000)
        }]
    );
}

#[test]
fn trace_an_abandoned_try_that_connects_anyway_is_closed() {
    let mut r = TracedReconnect::new("reconnect_an_abandoned_try_connects_late", policy(), 0);
    r.tick(1000);
    r.tick(31000);
    assert_eq!(
        r.succeeded(1, 32000),
        [
            CloseLateLink { attempt: 1 },
            AttemptFailed {
                attempt: 1,
                timed_out: true,
                next_delay_ms: Some(2000)
            }
        ]
    );
    // A second report of the same try is nothing.
    assert!(r.succeeded(1, 32100).is_empty());
}

#[test]
fn trace_cancelled_while_waiting() {
    let mut r = TracedReconnect::new("reconnect_cancelled_while_waiting", policy(), 0);
    assert_eq!(r.cancel(), [Finished(ReconnectOutcome::Cancelled)]);
    assert!(r.cancel().is_empty());
    assert!(r.tick(5000).is_empty());
}

#[test]
fn trace_cancelled_during_a_try() {
    let mut r = TracedReconnect::new("reconnect_cancelled_during_a_try", policy(), 0);
    r.tick(1000);
    assert_eq!(
        r.cancel(),
        [
            AbandonAttempt {
                attempt: 1,
                reason: AbandonReason::Cancelled
            },
            Finished(ReconnectOutcome::Cancelled)
        ]
    );
    // The abandoned try unwinds, and connects anyway: its link is closed.
    assert_eq!(r.succeeded(1, 1500), [CloseLateLink { attempt: 1 }]);
}

#[test]
fn trace_gives_up_after_the_tries_it_may_make() {
    let custom = ReconnectPolicy {
        initial_delay_ms: 500,
        retry_delay_ms: 1000,
        backoff_factor: 1.5,
        max_delay_ms: 20000,
        attempt_timeout_ms: 10000,
        settle_ms: 1000,
        max_attempts: Some(2),
        max_duration_ms: None,
    };
    let mut r = TracedReconnect::new("reconnect_gives_up_after_its_tries", custom, 100);
    r.tick(600);
    r.failed(1, 700);
    r.tick(1700);
    assert_eq!(
        r.failed(2, 1800),
        [
            AttemptFailed {
                attempt: 2,
                timed_out: false,
                next_delay_ms: None
            },
            Finished(ReconnectOutcome::GaveUp)
        ]
    );
}

#[test]
fn trace_gives_up_when_the_next_try_would_start_too_late() {
    let custom = ReconnectPolicy {
        max_duration_ms: Some(10000),
        ..policy()
    };
    let mut r = TracedReconnect::new("reconnect_gives_up_after_its_time", custom, 0);
    r.tick(1000);
    r.failed(1, 1000);
    r.tick(3000);
    r.failed(2, 3000);
    r.tick(7000);
    assert_eq!(
        r.failed(3, 7000),
        [
            AttemptFailed {
                attempt: 3,
                timed_out: false,
                next_delay_ms: None
            },
            Finished(ReconnectOutcome::GaveUp)
        ]
    );
}

#[test]
fn trace_a_policy_the_library_repairs() {
    let bad = ReconnectPolicy {
        backoff_factor: 0.5,
        attempt_timeout_ms: 0,
        max_attempts: Some(0),
        max_duration_ms: Some(0),
        ..policy()
    };
    let mut r = TracedReconnect::new("reconnect_a_policy_the_library_repairs", bad, 0);
    r.tick(1000);
    r.failed(1, 1000);
    r.tick(3000);
    r.failed(2, 3000);
    r.tick(7000);
    // 30 s, the default's attempt timeout, not 0.
    assert!(r.tick(36999).is_empty());
}

#[test]
fn trace_reports_about_other_tries_are_ignored() {
    let mut r = TracedReconnect::new("reconnect_reports_about_other_tries_are_ignored", policy(), 0);
    assert!(r.failed(1, 10).is_empty());
    assert!(r.succeeded(1, 20).is_empty());
    r.tick(1000);
    assert!(r.failed(2, 1100).is_empty());
    assert!(r.succeeded(0, 1200).is_empty());
    assert_eq!(r.succeeded(1, 1300), [Finished(ReconnectOutcome::Connected)]);
}

#[test]
fn trace_what_to_send_once_back() {
    let mut r = TracedReconnect::new("reconnect_what_to_send_once_back", policy(), 0);
    let none = StatusAfter::default();
    let status = |streaming, sd_logging| StatusAfter {
        streaming: Some(streaming),
        sd_logging: Some(sd_logging),
    };
    assert_eq!(r.plan(IDLE, status(false, false)), StreamResumeAction::None);
    assert_eq!(r.plan(LOG_ONLY, status(false, false)), StreamResumeAction::None);
    assert_eq!(r.plan(STREAMING, status(true, false)), StreamResumeAction::None);
    assert_eq!(
        r.plan(STREAMING, status(false, false)),
        StreamResumeAction::StartStreaming
    );
    assert_eq!(r.plan(STREAMING, none), StreamResumeAction::StartStreaming);
    assert_eq!(
        r.plan(BOTH, status(false, true)),
        StreamResumeAction::StartStreaming
    );
    assert_eq!(
        r.plan(BOTH, status(false, false)),
        StreamResumeAction::StartStreamingAndLogging
    );
    assert_eq!(r.plan(BOTH, none), StreamResumeAction::StartStreaming);
    assert_eq!(
        r.plan(
            BOTH,
            StatusAfter {
                streaming: Some(false),
                sd_logging: None
            }
        ),
        StreamResumeAction::StartStreaming
    );
}
