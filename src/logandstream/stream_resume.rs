//! What to send once a lost link is back (DEV-1484): the LogAndStream firmware stops the
//! stream when the link drops and leaves an SD log running. The policy around reconnecting
//! is `common::reconnect`'s.

use crate::logandstream::model::DeviceStatus;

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
