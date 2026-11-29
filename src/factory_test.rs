//! The firmware's factory self-test over Bluetooth (SET_FACTORY_TEST), as
//! `LogAndStreamProtocol::start_factory_test` runs it: the suites, the report the firmware prints,
//! how that report is cut from the link, and the envelope read from it.
//!
//! The firmware is the reference: log-and-stream-common `Comms/shimmer_bt_uart.c`
//! (ShimBt_processCmd's SET_FACTORY_TEST) and `Test/shimmer_test.c` (ShimFactoryTest_run), with
//! each platform's `hal_FactoryTest.c` (hal_run_factory_test, ShimFactoryTest_sendReportImpl). The
//! firmware acknowledges the command, then runs the suite from its main loop, which the test
//! blocks until it ends, and prints the report on the link as plain text, a write at a time, with
//! no framing and no checksum: a `TEST START` banner, the firmware version, the tests, an
//! `Overall Result` line for the suites that have a verdict, and a `TEST END` banner. Only that
//! envelope is read here; the tests' own lines are left as the firmware printed them.

/// The suites, the firmware's factory_test_t (`Test/shimmer_test.h`): everything; the LEDs; the
/// chips (ICs); the LEDs walked through the device's operating states.
pub const FACTORY_TEST_MAIN: u8 = 0;
pub const FACTORY_TEST_LEDS: u8 = 1;
pub const FACTORY_TEST_ICS: u8 = 2;
pub const FACTORY_TEST_LED_STATES: u8 = 3;

/// How long each suite may run, from its command, before its report is given up as incomplete,
/// well past each suite's length: everything, the LEDs (nine steps of 2 s), the chips, the LED
/// states (fifteen of 5 s).
pub const FACTORY_TEST_LIMIT_MS: [u64; 4] = [90_000, 45_000, 60_000, 120_000];

/// How long the link must be quiet before a report that has started is taken to have ended
/// without its `TEST END` line, and, after a report given up, before the link is handed back:
/// longer than the firmware's quietest stretch, an LED state held for 5 s.
pub const FACTORY_TEST_QUIET_MS: u64 = 10_000;

/// The report's banners (`Test/shimmer_test.c`, ShimFactoryTest_run).
const TEST_START: &[u8] = b"TEST START";
const TEST_END: &[u8] = b"TEST END";

/// The longest line kept to look for a banner in: the firmware writes at most 128 bytes at a time
/// (MAX_TEST_REPORT_LENGTH), and a banner ends the line that carries it.
const MAX_LINE: usize = 512;

/// How a factory test ended; each code is the C ABI's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactoryTestOutcome {
    /// The report's `TEST END` line arrived.
    Complete = 0,
    /// The device refused the command (NACK): it does not run the test while it is sensing
    /// (streaming, or logging to its SD card), ShimBt_isCmdBlockedWhileSensing.
    Refused = 1,
    /// No ACK within `DEFAULT_TIMEOUT_MS`: the command did not land.
    Unanswered = 2,
    /// The report did not finish: it ran past its suite's `FACTORY_TEST_LIMIT_MS`, the link went
    /// quiet for `FACTORY_TEST_QUIET_MS` after it started, or the protocol failed first.
    Incomplete = 3,
    /// The link was lost before the report finished.
    LinkLost = 4,
}

/// The `Overall Result` line's verdict; each code is the C ABI's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactoryTestVerdict {
    /// No `Overall Result` line: the LED suites print none, nor does a report cut short.
    None = 0,
    Pass = 1,
    Fail = 2,
}

/// How a factory test ended, and what the device printed.
#[derive(Debug, Clone, PartialEq)]
pub struct FactoryTestReport {
    pub suite: u8,
    pub outcome: FactoryTestOutcome,
    pub verdict: FactoryTestVerdict,
    /// The firmware's result mask, as its `Overall Result = FAIL (0x...)` line prints it: one bit
    /// per test, bit n - 1 for test n (on a Shimmer3R, S3R_TEST_000n). 0 when the line prints
    /// none: a PASS, no verdict, or a Shimmer3R before LogAndStream v1.00.017, which printed FAIL
    /// alone. It is passed on raw, not read as tests: the firmware's own sum can set bits no test
    /// failed, as its SD test does (`testResult += ShimSd_test1() << 6` sets S3R_TEST_0007's bit,
    /// the reference voltage's, beside S3R_TEST_0013's when the SD card fails).
    pub failure_mask: u32,
    /// The report as the device printed it, from the start of its `TEST START` line to the end of
    /// its `TEST END` line (or as far as it came), without bytes that are not text (TAB, CR, LF and
    /// printable ASCII).
    pub text: String,
}

impl FactoryTestReport {
    /// The `TEST END` line arrived.
    pub fn complete(&self) -> bool {
        self.outcome == FactoryTestOutcome::Complete
    }

    /// As the C ABI gives them, in this order: complete (1 or 0), the outcome, the suite, the
    /// verdict and the failure mask (codes as `FactoryTestOutcome` and `FactoryTestVerdict`).
    pub fn values(&self) -> [f64; 5] {
        [
            if self.complete() { 1.0 } else { 0.0 },
            self.outcome as u8 as f64,
            self.suite as f64,
            self.verdict as u8 as f64,
            self.failure_mask as f64,
        ]
    }
}

/// The report's `Overall Result` line, `Overall Result = PASS` or `Overall Result = FAIL
/// (0x%08X)` (ShimFactoryTest_run): its verdict and mask. None and 0 without one.
pub fn overall_result(text: &str) -> (FactoryTestVerdict, u32) {
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("Overall Result") else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        if rest.starts_with("PASS") {
            return (FactoryTestVerdict::Pass, 0);
        }
        if let Some(rest) = rest.strip_prefix("FAIL") {
            let mask = rest
                .trim_start()
                .strip_prefix("(0x")
                .and_then(|hex| hex.split(')').next())
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .unwrap_or(0);
            return (FactoryTestVerdict::Fail, mask);
        }
    }
    (FactoryTestVerdict::None, 0)
}

/// The bytes the report is made of: TAB, LF, CR and printable ASCII.
fn is_report_byte(b: u8) -> bool {
    matches!(b, b'\t' | b'\n' | b'\r' | 0x20..=0x7E)
}

fn contains(line: &[u8], banner: &[u8]) -> bool {
    line.windows(banner.len()).any(|w| w == banner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// SET_FACTORY_TEST queued or sent; its ACK is awaited as any command's is.
    Starting,
    /// Acknowledged: every byte is the report's, until its `TEST END` line.
    Reporting,
    /// The result given (the report ran out of time), the rest of the report still swallowed.
    Draining,
}

/// A factory test, from its command until the link is handed back.
pub(crate) struct FactoryTest {
    pub(crate) suite: u8,
    pub(crate) phase: Phase,
    sent_at: u64,
    drain_from: u64,
    last_rx_at: u64,
    /// The line so far, to look for a banner in.
    line: Vec<u8>,
    /// The `TEST START` line has come: the report runs from it.
    started: bool,
    text: String,
    /// How much of `text` has gone out as `Event::FactoryTestReportText` (`new_text`).
    told: usize,
    /// Bytes that are not text, and lines before `TEST START`.
    dropped: usize,
    /// Bytes swallowed after the result was given.
    drained: usize,
    /// The result has been given.
    pub(crate) reported: bool,
}

impl FactoryTest {
    pub(crate) fn new(suite: u8) -> Self {
        FactoryTest {
            suite,
            phase: Phase::Starting,
            sent_at: 0,
            drain_from: 0,
            last_rx_at: 0,
            line: Vec::new(),
            started: false,
            text: String::new(),
            told: 0,
            dropped: 0,
            drained: 0,
            reported: false,
        }
    }

    /// The command was sent: the suite's time runs from now.
    pub(crate) fn sent(&mut self, now_ms: u64) {
        self.sent_at = now_ms;
    }

    /// The ACK came: the device's bytes are the report's.
    pub(crate) fn acknowledged(&mut self, now_ms: u64) {
        self.phase = Phase::Reporting;
        self.last_rx_at = now_ms;
    }

    /// Past the ACK: the device's bytes are the test's, not replies.
    pub(crate) fn is_running(&self) -> bool {
        self.phase != Phase::Starting
    }

    fn limit_ms(&self) -> u64 {
        FACTORY_TEST_LIMIT_MS[self.suite as usize]
    }

    pub(crate) fn deadline(&self) -> Option<u64> {
        match self.phase {
            Phase::Starting => None,
            Phase::Reporting => {
                let limit = self.sent_at + self.limit_ms();
                Some(if self.started {
                    limit.min(self.last_rx_at + FACTORY_TEST_QUIET_MS)
                } else {
                    limit
                })
            }
            Phase::Draining => Some(
                (self.last_rx_at + FACTORY_TEST_QUIET_MS).min(self.drain_from + self.limit_ms()),
            ),
        }
    }

    /// Takes the device's bytes: how many, if the report ended (the end of its `TEST END` line)
    /// among them; the bytes after it are not the report's.
    pub(crate) fn receive(&mut self, bytes: &[u8], now_ms: u64) -> Option<usize> {
        self.last_rx_at = now_ms;
        let draining = self.phase == Phase::Draining;
        for (i, &b) in bytes.iter().enumerate() {
            if draining {
                self.drained += 1;
            }
            if !is_report_byte(b) {
                self.dropped += usize::from(!draining);
                continue;
            }
            if self.started && !draining {
                self.text.push(b as char);
            }
            self.line.push(b);
            if self.line.len() > MAX_LINE {
                self.line.drain(..self.line.len() - MAX_LINE);
            }
            if b != b'\n' {
                continue;
            }
            let line = std::mem::take(&mut self.line);
            if !self.started && !draining {
                if contains(&line, TEST_START) {
                    self.started = true;
                    self.text.extend(line.iter().map(|&b| b as char));
                } else {
                    self.dropped += line.len();
                }
            } else if contains(&line, TEST_END) {
                return Some(i + 1);
            }
        }
        None
    }

    /// What a tick at `now_ms` does: the report ends incomplete (`hand_back` if the link is
    /// quiet; otherwise the rest is drained), or the drain ends.
    pub(crate) fn due(&self, now_ms: u64) -> Option<Due> {
        let quiet = now_ms >= self.last_rx_at + FACTORY_TEST_QUIET_MS;
        match self.phase {
            Phase::Starting => None,
            Phase::Reporting if self.started && quiet => Some(Due::Incomplete { hand_back: true }),
            Phase::Reporting if now_ms >= self.sent_at + self.limit_ms() => {
                Some(Due::Incomplete { hand_back: false })
            }
            Phase::Reporting => None,
            Phase::Draining if quiet || now_ms >= self.drain_from + self.limit_ms() => {
                Some(Due::Drained)
            }
            Phase::Draining => None,
        }
    }

    /// The result is given; the rest of the report is swallowed until it ends, the link has been
    /// quiet for `FACTORY_TEST_QUIET_MS` from now on, or the suite's time runs out again.
    pub(crate) fn drain(&mut self, now_ms: u64) {
        self.phase = Phase::Draining;
        self.drain_from = now_ms;
        self.last_rx_at = now_ms;
        self.line.clear();
    }

    /// The report's text collected since this was last asked, for an
    /// `Event::FactoryTestReportText`; None if there is none. The `TEST START` line comes whole,
    /// once its line has ended, and the rest as it arrives, so the pieces given, joined in order,
    /// are the report's text (`FactoryTestReport::text`) as far as it has come.
    pub(crate) fn new_text(&mut self) -> Option<String> {
        if self.text.len() == self.told {
            return None;
        }
        // The text is ASCII (`is_report_byte`), so any byte offset is a character boundary.
        let piece = self.text[self.told..].to_string();
        self.told = self.text.len();
        Some(piece)
    }

    /// Bytes dropped from the report, and swallowed after its result.
    pub(crate) fn dropped(&self) -> (usize, usize) {
        (self.dropped, self.drained)
    }

    /// The result, which is given once.
    pub(crate) fn report(&mut self, outcome: FactoryTestOutcome) -> FactoryTestReport {
        self.reported = true;
        let (verdict, failure_mask) = overall_result(&self.text);
        FactoryTestReport {
            suite: self.suite,
            outcome,
            verdict,
            failure_mask,
            text: self.text.clone(),
        }
    }
}

/// What a tick finds due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Due {
    Incomplete { hand_back: bool },
    Drained,
}
