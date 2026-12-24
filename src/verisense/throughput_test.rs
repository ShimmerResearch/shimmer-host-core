//! The link's own throughput measured, as `VerisenseSession::run_throughput_test` runs it: the
//! device sends dummy data as fast as the link takes it, and what arrives is counted.
//!
//! The firmware is the reference (asm_payload_parse.c, DEBUG_TRANSFER_LOOP): it ACKs the request,
//! then sends 244-byte packets, which are no messages, for the time asked for, 60 s at most, and
//! says nothing at the end. So the end is the link's silence: `QUIET_MS` with nothing, counted
//! from the later of the time asked for and the last bytes.

/// The longest a test runs; the firmware cuts a longer one to it.
pub const MAX_DURATION_MS: u16 = 60_000;
/// How long the link must be quiet, the time asked for over, before the test is ended.
pub const QUIET_MS: u64 = 1000;
/// How long after the time asked for a test ends whatever still comes.
pub const OVERRUN_MS: u64 = 10_000;

/// What a throughput test counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Throughput {
    /// The bytes received after the ACK.
    pub bytes: u64,
    /// The pieces the link gave them in: over BLE, its notifications.
    pub chunks: u32,
    /// From the first piece to the last; the time asked for where one piece alone came.
    pub elapsed_ms: u64,
}

impl Throughput {
    /// Bytes a second over `elapsed_ms`; 0 where none came.
    pub fn bytes_per_second(&self) -> f64 {
        if self.elapsed_ms == 0 {
            return 0.0;
        }
        self.bytes as f64 * 1000.0 / self.elapsed_ms as f64
    }
}

/// A test under way.
#[derive(Debug, Clone)]
pub(crate) struct ThroughputRun {
    duration_ms: u64,
    acknowledged_at: Option<u64>,
    first_at: Option<u64>,
    last_at: u64,
    bytes: u64,
    chunks: u32,
}

impl ThroughputRun {
    pub(crate) fn new(duration_ms: u16) -> Self {
        ThroughputRun {
            duration_ms: u64::from(duration_ms),
            acknowledged_at: None,
            first_at: None,
            last_at: 0,
            bytes: 0,
            chunks: 0,
        }
    }

    /// The ACK came: what follows is the test's.
    pub(crate) fn acknowledged(&mut self, now: u64) {
        self.acknowledged_at = Some(now);
    }

    /// Past the ACK: the device's bytes are counted, not read as messages.
    pub(crate) fn takes_bytes(&self) -> bool {
        self.acknowledged_at.is_some()
    }

    pub(crate) fn receive(&mut self, bytes: &[u8], now: u64) {
        self.first_at.get_or_insert(now);
        self.last_at = now;
        self.bytes += bytes.len() as u64;
        self.chunks += 1;
    }

    /// When the test is over unless more comes, past its ACK.
    pub(crate) fn deadline(&self) -> Option<u64> {
        let end = self.acknowledged_at? + self.duration_ms;
        Some((end.max(self.last_at) + QUIET_MS).min(end + OVERRUN_MS))
    }

    /// What it counted; None if nothing came.
    pub(crate) fn result(&self) -> Option<Throughput> {
        let first = self.first_at?;
        Some(Throughput {
            bytes: self.bytes,
            chunks: self.chunks,
            elapsed_ms: match self.last_at - first {
                0 => self.duration_ms,
                elapsed => elapsed,
            },
        })
    }
}
