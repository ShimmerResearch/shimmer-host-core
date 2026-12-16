//! A factory test's suites, how one ended and its `Overall Result` line's verdict: the same
//! for a Shimmer3's or Shimmer3R's test over Bluetooth (`logandstream::factory_test`) and a
//! Verisense's, and the same codes in the C ABI.

/// The suites, the firmware's factory_test_t (`Test/shimmer_test.h`): everything; the LEDs; the
/// chips (ICs); the LEDs walked through the device's operating states.
pub const FACTORY_TEST_MAIN: u8 = 0;
pub const FACTORY_TEST_LEDS: u8 = 1;
pub const FACTORY_TEST_ICS: u8 = 2;
pub const FACTORY_TEST_LED_STATES: u8 = 3;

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
