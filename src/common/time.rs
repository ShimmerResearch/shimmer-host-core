//! The clocks a protocol is driven by (`Time`), and a device clock's 32768 Hz ticks: a
//! wall-clock time as the 8 bytes a device takes, and those bytes as milliseconds, as
//! UtilShimmer converts them.

/// When a call is made, on the two clocks the protocol needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    /// Milliseconds on a clock that never jumps (Rust's `Instant`, Java's `System.nanoTime`, the
    /// browser's `performance.now`), from any origin: what timeouts and `next_deadline` use.
    pub monotonic_ms: u64,
    /// Milliseconds since the Unix epoch: the time set on the device (SET_RWC), and each
    /// sample's PC timestamp.
    pub wall_ms: u64,
}

impl Time {
    pub fn new(monotonic_ms: u64, wall_ms: u64) -> Self {
        Time {
            monotonic_ms,
            wall_ms,
        }
    }

    /// Both clocks at the same reading, as when replaying a recording on a simulated clock.
    pub fn both(ms: u64) -> Self {
        Time::new(ms, ms)
    }
}

/// The device clock for a wall-clock time: 32768 Hz ticks, 8 bytes, LSB first.
pub fn rtc_bytes(wall_ms: u64) -> [u8; 8] {
    // As UtilShimmer: (long) (milliseconds * 32.768), so truncated.
    ((wall_ms as f64 * 32.768) as i64).to_le_bytes()
}

/// UtilShimmer.convertMilliSecondsToShimmerRtcDataBytesLSB: milliseconds to the device clock's
/// 32768 Hz ticks, `(long) (ms * 32.768)`, so truncated; 8 bytes, LSB first.
pub fn rtc_ticks_from_ms(ms: i64) -> [u8; 8] {
    ((ms as f64 * 32.768) as i64).to_le_bytes()
}

/// UtilShimmer.convertShimmerRtcDataBytesToMilliSecondsLSB: the device clock's 32768 Hz ticks (8
/// bytes, LSB first) to milliseconds, `(long) (ticks / 32.768)`, so truncated. Ticks to
/// milliseconds and back can lose up to 32 ticks, as in the Java.
pub fn rtc_ms_from_ticks(ticks: [u8; 8]) -> i64 {
    (i64::from_le_bytes(ticks) as f64 / 32.768) as i64
}
