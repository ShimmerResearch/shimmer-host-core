//! A Verisense factory test report taken from the link, as
//! `VerisenseSession::run_factory_test_report` runs it: the report started, its text collected
//! however the link cuts it, its end, and when it is given up.
//!
//! The firmware is the reference: verisense-firmware `Data_payload_parse/asm_payload_parse.c`
//! (CMD_AR_TEST_MODE, and isReceivedCommandTestModeStop), `Test/shimmer_test.c`
//! (ShimFactoryTest_run), `Test/hal_factoryTest.c` (FactoryTest_runTests,
//! ShimFactoryTest_sendReportImpl) and VERISENSE_COMMUNICATION_PROTOCOL.md 7.9. The firmware ACKs
//! the test mode's write, then runs the suite from its main loop, which the test blocks until it
//! ends, and prints the report on the link the command came by as plain text, a line at a time,
//! with no framing and no checksum, from its `TEST START` banner to its `TEST END` banner. It
//! NACKs the write while any sensor is recording or streaming. A write of test mode 0x00
//! (TEST_EXIT) stops a report under way: the firmware takes it as it is received, not from the
//! blocked main loop, and answers nothing. The suite ends at its next group of tests, so the group
//! it is in runs on: the flash's health test alone can take 30 s, the start of it silent for 5.
//! Over BLE the device prints nothing more meanwhile; over USB the rest of the group and its
//! closing lines still come.
//!
//! Where the firmware leaves the host the choice:
//! - **A report is given up when the link has been quiet too long**, counted from the last bytes
//!   received (`REPORT_QUIET_MS` unless the host gives another), not from the start: a long report
//!   that keeps printing is never cut off, and one that stops is not waited for for ever.
//! - **A report is also given up past `REPORT_MAX_BYTES`** of text with no `TEST END` line, so
//!   that a device that never stops printing is not kept for ever either.
//! - **A report given up is stopped**: TEST_EXIT is written, so that the device does not run a
//!   suite on for a host no longer reading it. So is one whose start is never ACKed, since the
//!   ACK may be what was lost. The clock is asked for with it: the device answers that from its
//!   main loop, so its reply says the suite is over and the device free. What comes before the
//!   reply is swallowed, and only then is the result given and the link the session's messages'
//!   again. With no reply, that is `REPORT_DRAIN_MS` after the `TEST END` line, or after the stop
//!   once the device has been silent for `REPORT_SILENCE_MS` (or has never said anything).
//! - **The text** is every byte from the ACK on, each a character (the firmware prints its degree
//!   sign as the byte 0xB0 alone, which is no UTF-8), without the control bytes that are not
//!   TAB, CR or LF (the protocol document's 7.9, step 4). `factory_test_report` reads it.
//! - **The report ends** at the end of its `TEST END` line; the bytes after it are messages.

use crate::common::factory_test::FactoryTestOutcome;

/// How long the link may be quiet before a report is given up, unless the host gives another:
/// counted from the last bytes received, or from the start's ACK before any.
pub const REPORT_QUIET_MS: u64 = 120_000;

/// The shortest quiet period taken; a shorter one given is this.
pub const REPORT_QUIET_MIN_MS: u64 = 1000;

/// How long the device has, after a report given up was stopped, to answer the read of its clock,
/// where it is not known to be busy: its `TEST END` line has come, it has been silent for
/// `REPORT_SILENCE_MS` already, or it never said anything. The result is then given without it.
pub const REPORT_DRAIN_MS: u64 = 3000;

/// How long a device running a report can say nothing: longer than any one of the firmware's
/// groups of tests, through which a report stopped over BLE is silent.
pub const REPORT_SILENCE_MS: u64 = 60_000;

/// The start of the reply to a read of the clock: its header, and its length. The report's text
/// has no such bytes, as it has no control bytes but TAB, CR and LF.
const TIME_REPLY: [u8; 3] = [0x35, 0x07, 0x00];
/// The whole reply: the start, and the payload's 7 bytes.
const TIME_REPLY_LENGTH: usize = TIME_REPLY.len() + 7;

/// The most of a report's text kept, in bytes. A report is given up only once the link has been
/// quiet, so one that kept printing and never printed its `TEST END` line would be kept for ever.
/// A real report is a few kilobytes; one that passes this is given up as a quiet one is, with the
/// text up to it.
pub const REPORT_MAX_BYTES: usize = 1 << 20;

/// The report's closing banner (`Test/shimmer_test.c`, ShimFactoryTest_run).
const TEST_END: &[u8] = b"TEST END";

/// The longest line kept to look for the banner in: the firmware builds each line in a 128-byte
/// buffer, and the banner ends the line that carries it.
const MAX_LINE: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// The test mode written; its ACK is awaited as any request's is.
    Starting,
    /// ACKed: every byte is the report's, until the end of its `TEST END` line.
    Reporting,
    /// Given up and stopped: what still comes is swallowed, the result given after it.
    Draining,
}

/// What a run took from the device's bytes.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Taken {
    /// The report's text among them; none while what comes is swallowed.
    pub(crate) text: String,
    /// How many of the bytes were the run's, if it ended among them (the end of the `TEST END`
    /// line, or for one stopped, of the reply to the clock's read): the bytes after are not its
    /// own.
    pub(crate) ended: Option<usize>,
    /// The text reached `REPORT_MAX_BYTES` with more to come: the report is to be given up, and
    /// the rest of these bytes were not looked at.
    pub(crate) too_long: bool,
}

/// A factory test report, from its start until the link is handed back.
pub(crate) struct ReportRun {
    pub(crate) phase: Phase,
    /// TEST_EXIT for this run's board, written if it is given up.
    pub(crate) stop: Vec<u8>,
    quiet_ms: u64,
    /// When the last bytes came, or the ACK; None before any.
    last_rx_at: Option<u64>,
    /// When it was given up.
    stopped_at: u64,
    /// Its `TEST END` line has come since.
    over: bool,
    /// What has come since of the reply to the read of the clock.
    reply: Vec<u8>,
    /// The line so far, to look for the banner in.
    line: Vec<u8>,
    text: String,
    /// How many of the report's bytes its text holds (a byte above 0x7F is two in the `String`).
    kept: usize,
    /// The result held while what still comes is swallowed.
    held: Option<(FactoryTestOutcome, String)>,
}

impl ReportRun {
    pub(crate) fn new(stop: Vec<u8>, quiet_ms: u64) -> Self {
        ReportRun {
            phase: Phase::Starting,
            stop,
            quiet_ms: quiet_ms.max(REPORT_QUIET_MIN_MS),
            last_rx_at: None,
            stopped_at: 0,
            over: false,
            reply: Vec::new(),
            line: Vec::new(),
            text: String::new(),
            kept: 0,
            held: None,
        }
    }

    pub(crate) fn quiet_ms(&self) -> u64 {
        self.quiet_ms
    }

    /// The ACK came: the device's bytes are the report's, and the quiet period runs from now.
    pub(crate) fn acknowledged(&mut self, now: u64) {
        self.phase = Phase::Reporting;
        self.last_rx_at = Some(now);
    }

    /// Past the ACK: the device's bytes are the run's, not messages.
    pub(crate) fn takes_bytes(&self) -> bool {
        self.phase != Phase::Starting
    }

    /// When the run is next due, past its ACK: the quiet period's end, counted from the last
    /// bytes received, or once stopped, when the reply to the clock's read is given up.
    pub(crate) fn deadline(&self) -> Option<u64> {
        let last = self.last_rx_at.unwrap_or(self.stopped_at);
        match self.phase {
            Phase::Starting => None,
            Phase::Reporting => Some(last + self.quiet_ms),
            Phase::Draining if self.over => Some(last + REPORT_DRAIN_MS),
            Phase::Draining => {
                let stopped = self.stopped_at + REPORT_DRAIN_MS;
                let silent = self.last_rx_at.map_or(0, |at| at + REPORT_SILENCE_MS);
                Some(stopped.max(silent))
            }
        }
    }

    /// Takes the device's bytes, any of which puts the quiet period off.
    pub(crate) fn receive(&mut self, bytes: &[u8], now: u64) -> Taken {
        let mut taken = Taken::default();
        if bytes.is_empty() {
            return taken;
        }
        self.last_rx_at = Some(now);
        let draining = self.phase == Phase::Draining;
        for (i, &b) in bytes.iter().enumerate() {
            if draining && self.clock_answered(b) {
                taken.ended = Some(i + 1);
                break;
            }
            if !is_report_byte(b) {
                continue;
            }
            if !draining {
                if self.kept == REPORT_MAX_BYTES {
                    taken.too_long = true;
                    break;
                }
                taken.text.push(b as char);
                self.kept += 1;
            }
            self.line.push(b);
            if self.line.len() > MAX_LINE {
                self.line.drain(..self.line.len() - MAX_LINE);
            }
            if b != b'\n' {
                continue;
            }
            let line = std::mem::take(&mut self.line);
            if line.windows(TEST_END.len()).any(|w| w == TEST_END) {
                if draining {
                    // The reply to the clock's read is still to come.
                    self.over = true;
                    continue;
                }
                taken.ended = Some(i + 1);
                break;
            }
        }
        self.text.push_str(&taken.text);
        taken
    }

    /// Whether this byte is the last of the reply to the read of the clock.
    fn clock_answered(&mut self, b: u8) -> bool {
        self.reply.push(b);
        while !self
            .reply
            .iter()
            .zip(&TIME_REPLY)
            .all(|(have, want)| have == want)
        {
            self.reply.remove(0);
        }
        self.reply.len() == TIME_REPLY_LENGTH
    }

    /// Given up: the result is held, and what still comes is swallowed until the device answers the
    /// read of its clock written with the stop, or `deadline`.
    pub(crate) fn drain(&mut self, outcome: FactoryTestOutcome, message: String, now: u64) {
        self.phase = Phase::Draining;
        self.stopped_at = now;
        self.line.clear();
        self.held = Some((outcome, message));
    }

    /// The result held by `drain`.
    pub(crate) fn held(&mut self) -> Option<(FactoryTestOutcome, String)> {
        self.held.take()
    }

    /// The report as far as it came.
    pub(crate) fn text(&mut self) -> String {
        std::mem::take(&mut self.text)
    }
}

/// The bytes the report's text keeps: all but the control bytes that are not TAB, LF or CR.
fn is_report_byte(b: u8) -> bool {
    !matches!(b, 0x00..=0x08 | 0x0B | 0x0C | 0x0E..=0x1F | 0x7F)
}
