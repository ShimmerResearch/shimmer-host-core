//! What an LSL outlet needs from the library that no family decides, the same in every binding:
//! the clock that stamps a stream's samples, and the data a stream's description carries.
//!
//! liblsl is a C++ networking library, so the outlet itself (the stream's sockets and its pushes)
//! stays in each host. The rule for how a sample's time on the device's clock becomes a time on the
//! host's is here, so that a Python, a Java and a C# outlet stamp a stream the same way. No I/O
//! and no clock: [`StreamClock::stamp`] is given the host's time of arrival.
//!
//! - **The stamps.** [`StreamClock`]: each sample's time on the device's clock, mapped to the
//!   host's by the lower envelope of the arrival delays, with the device's drift fitted from blocks
//!   at least 10 s apart once they span 30 s. A stamp is never after its sample arrived.
//! - **The description.** [`StreamDescription`]: a stream's name, type, channels and metadata. A
//!   family makes one for its device (`logandstream::lsl::describe`).

use std::collections::VecDeque;

/// One channel of the stream: where its value is in each sample, and its LSL metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamChannel {
    /// Where its value is in each sample's values (`DeviceModel::channels`).
    pub index: usize,
    pub label: &'static str,
    pub unit: &'static str,
    pub channel_type: &'static str,
}

/// What an outlet tells LSL of the stream: everything but the samples.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamDescription {
    pub name: String,
    pub stream_type: String,
    pub source_id: String,
    pub nominal_rate: f64,
    pub channels: Vec<StreamChannel>,
    /// `desc/acquisition`'s fields, the XDF metadata's, in order: manufacturer, model,
    /// serial_number, firmware (each but the first only where known).
    pub acquisition: Vec<(&'static str, String)>,
}

/// The step back in a device's time (seconds) that is a restart, from the highest time stamped since the
/// last reset: a device whose clock goes back by more starts a new stream, so the clock starts afresh; a smaller step is a sample repeated or out of
/// order and is stamped on the line as it is.
const RESTART_STEP_S: f64 = 1.0;

/// The most an LSL clock offset can be (seconds): a link's constant delay is milliseconds, and an
/// offset of more than this is a unit mistake.
pub const MAX_LATENCY_S: f64 = 10.0;

/// The check [`StreamClock::set_latency`] makes.
pub fn check_latency(seconds: f64) -> Result<(), &'static str> {
    if seconds.is_finite() && (0.0..=MAX_LATENCY_S).contains(&seconds) {
        Ok(())
    } else {
        Err("an LSL clock offset is a finite number of seconds from 0 to 10")
    }
}

/// How many blocks must be kept before the line ignores one block alone for being the lowest.
const LONE_LOW_BLOCKS: usize = 5;

/// How [`StreamClock`] fits the line. [`StreamClockParams::default`] is what the bench runs used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamClockParams {
    /// How much device time the blocks kept cover (seconds).
    pub window_s: f64,
    /// The device time each block covers.
    pub block_s: f64,
    /// The least device time between two blocks a slope is taken from.
    pub min_baseline_s: f64,
    /// The slope stays 0 until the blocks span this: a device drifts by tens of ppm, a millisecond
    /// in 30 s, while a slope from a few blocks could be wrong by hundreds.
    pub fit_span_s: f64,
    /// The largest drift followed, as a fraction (500e-6 is 500 ppm).
    pub max_drift: f64,
    /// The fastest the line rises (seconds per second of device time).
    pub slew: f64,
    /// How much device time a host holds a stream's first samples for (0: none): a link delivers in
    /// bursts, and until the clock has seen the fastest of them live stamps come out late by up to
    /// a burst. See [`StreamClock::warmed_up`].
    pub warmup_s: f64,
}

/// The most blocks a window may hold: the fit compares every pair of them each time a block closes,
/// so a block of a microsecond in a window of a minute would never finish.
pub const MAX_WINDOW_BLOCKS: f64 = 1000.0;

impl StreamClockParams {
    /// Whether the settings make a clock that can fit: every one finite; the four times positive
    /// and `max_drift`, `slew` and `warmup_s` not negative; a block no longer than the window, the
    /// blocks a slope is taken from (`min_baseline_s`) no further apart than the span that has to
    /// be kept before one is (`fit_span_s`), and that span and two blocks more no longer than the
    /// window (the window drops what is older than it before a fit looks, and a block runs on to the
    /// first sample after its end, so closed blocks never span all of it, and the slope would stay 0
    /// for ever); at most [`MAX_WINDOW_BLOCKS`] blocks in the window; and a
    /// `max_drift` below 1. The error says which. The check cannot see the device's sample interval,
    /// and the window the fit needs is the span, two blocks and two sample intervals: a host with
    /// sparse samples (a sample every half second or more) widens its window to match.
    pub fn check(&self) -> Result<(), &'static str> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let not_negative = |v: f64| v.is_finite() && v >= 0.0;
        if !(positive(self.window_s)
            && positive(self.block_s)
            && positive(self.min_baseline_s)
            && positive(self.fit_span_s))
            || !(not_negative(self.max_drift)
                && not_negative(self.slew)
                && not_negative(self.warmup_s))
        {
            return Err(
                "a clock's settings are positive numbers (drift, slew and warm-up may be 0)",
            );
        }
        if self.block_s > self.window_s {
            return Err("a block is no longer than the window");
        }
        if self.window_s / self.block_s > MAX_WINDOW_BLOCKS {
            return Err("a window holds at most 1000 blocks");
        }
        if self.fit_span_s + 2.0 * self.block_s > self.window_s {
            return Err("the window holds the span before a fit and two blocks more");
        }
        if self.min_baseline_s > self.fit_span_s {
            return Err("the least baseline is no longer than the span before a fit");
        }
        if self.max_drift >= 1.0 {
            return Err("the largest drift is a fraction below 1");
        }
        Ok(())
    }
}

impl Default for StreamClockParams {
    fn default() -> Self {
        StreamClockParams {
            window_s: 60.0,
            block_s: 1.0,
            min_baseline_s: 10.0,
            fit_span_s: 30.0,
            max_drift: 500e-6,
            slew: 1e-3,
            warmup_s: 1.0,
        }
    }
}

/// Maps each sample's time on the device's clock to the host's, from the times the samples
/// arrived: the lower envelope of the arrival delays, a line fitted again at each `block_s` of
/// device time through the least delay of each block in the last `window_s`. Its slope (the
/// device's drift against the host) is the median of the slopes between blocks at least
/// `min_baseline_s` apart, so that a block whose every sample came late does not tilt it.
/// [`StreamClock::stamp`] gives each sample its device time plus that line, so that its stamp is
/// never after it arrived: the line drops at once to a sample that arrives sooner than it, and
/// rises no faster than `slew`, so that a stream's stamps do not jump forward when the window lets
/// go of its fastest sample.
///
/// The line is the least of the blocks' least delays, except that once [`LONE_LOW_BLOCKS`] are
/// kept a block alone that is lower than all the rest is left out (the second least is used), so
/// that one early packet does not hold the stamps early for a whole window.
///
/// The one delay it cannot see is the link's shortest: every stamp is late by it. A device clock
/// that goes back by more than a second from its highest time (a new stream) starts the clock afresh.
#[derive(Debug, Clone)]
pub struct StreamClock {
    params: StreamClockParams,
    /// The user's LSL clock offset, in seconds; kept by [`StreamClock::reset`].
    latency: f64,
    /// (device time, least delay) of each closed block.
    blocks: VecDeque<(f64, f64)>,
    /// The open block: [its start, the device time of its least delay, that delay].
    block: Option<[f64; 3]>,
    slope: f64,
    reference: f64,
    intercept: f64,
    applied: Option<f64>,
    last: Option<f64>,
    /// The device time of the stream's first sample (since the last reset).
    first: Option<f64>,
}

impl Default for StreamClock {
    fn default() -> Self {
        StreamClock::new(StreamClockParams::default())
    }
}

impl StreamClock {
    /// A clock with these settings, or the error [`StreamClockParams::check`] gives.
    pub fn try_new(params: StreamClockParams) -> Result<StreamClock, &'static str> {
        params.check()?;
        Ok(StreamClock::new(params))
    }

    /// A clock with these settings. They are not checked here: use [`StreamClock::try_new`] for
    /// settings a person supplied (the C ABI does). Unchecked ones can make a clock that never fits,
    /// or one that spends its time comparing blocks.
    pub fn new(params: StreamClockParams) -> StreamClock {
        StreamClock {
            params,
            latency: 0.0,
            blocks: VecDeque::new(),
            block: None,
            slope: 0.0,
            reference: 0.0,
            intercept: 0.0,
            applied: None,
            last: None,
            first: None,
        }
    }

    /// Forgets every sample: the next starts the clock.
    pub fn reset(&mut self) {
        let latency = self.latency;
        *self = StreamClock::new(self.params);
        self.latency = latency;
    }

    /// The user's LSL clock offset (seconds): every stamp is this much earlier than the clock's own,
    /// to take out a link's constant delay, which the clock cannot see (the device's own latency,
    /// found by measuring it against a reference). 0 by default. It moves stamps earlier only, so a
    /// stamp is still never after its sample arrived; it must be finite and within
    /// `0..=`[`MAX_LATENCY_S`]. It stays through [`StreamClock::reset`], and changes the next stamp
    /// on: the clock's fit is unchanged.
    pub fn set_latency(&mut self, seconds: f64) -> Result<(), &'static str> {
        check_latency(seconds)?;
        self.latency = seconds;
        Ok(())
    }

    /// The user's LSL clock offset (seconds); 0 until set.
    pub fn latency(&self) -> f64 {
        self.latency
    }

    /// What the last stamp added to the device's time (seconds), the user's offset taken off;
    /// `None` before the first. Read it straight after the stamp: it uses the latency set now, so
    /// `set_latency` in between changes it.
    pub fn offset(&self) -> Option<f64> {
        self.applied.map(|a| a - self.latency)
    }

    /// Whether the stream's first `warmup_s` of device time has passed (always, for a `warmup_s` of
    /// 0). **The warm-up rule, for a host's outlet:** while this is false after a stamp, hold the
    /// sample (its values, device time and arrival) instead of pushing it. The stamp that makes it
    /// true releases every sample held, that one included, each at the lesser of its device time plus
    /// [`StreamClock::offset`] as it is then and its own arrival time. The clamp matters because the
    /// offset can have risen since a sample arrived (a gap longer than the window, or a `warmup_s` of
    /// about five seconds or more, where the fit leaves a lone low block out), and a stamp after the
    /// arrival is not a time the sample could have had. After that, push
    /// each sample at its own stamp. A device clock that goes back by more than a second starts
    /// the clock afresh, and the warm-up with it; a smaller step back (a packet repeated) does not.
    /// A stream that ends sooner releases what it holds the same way.
    pub fn warmed_up(&self) -> bool {
        self.params.warmup_s <= 0.0
            || matches!((self.first, self.last), (Some(f), Some(l)) if l - f >= self.params.warmup_s)
    }

    /// The device's clock against the host's, as fitted: parts per million, positive when the
    /// device's runs slow.
    pub fn drift_ppm(&self) -> f64 {
        self.slope * 1e6
    }

    /// The sample's time on the host's clock (seconds): `device_s` its time on the device's clock in
    /// seconds (the calibrated `Timestamp` channel is in milliseconds: divide by 1000), `arrival_s`
    /// when it arrived, on the host's.
    pub fn stamp(&mut self, device_s: f64, arrival_s: f64) -> f64 {
        // Two finite times can still differ by more than a float holds, or by a delay that
        // rounding has eaten (1e20 and -1): that is not a delay to learn from, and one such sample
        // would put the line out of reach for good. A delay that does not give the arrival back
        // from the device time is refused. Real times (seconds of a clock since it started) always do.
        let delay = arrival_s - device_s;
        if !delay.is_finite() || (device_s + delay - arrival_s).abs() > 1e-6 {
            return f64::NAN;
        }
        if matches!(self.last, Some(last) if last - device_s > RESTART_STEP_S) {
            self.reset();
        }
        self.first.get_or_insert(device_s);
        match self.block {
            None => {
                self.block = Some([device_s, device_s, delay]);
                self.reference = device_s;
                self.intercept = delay;
            }
            Some(block) if device_s - block[0] >= self.params.block_s => {
                self.blocks.push_back((block[1], block[2]));
                while matches!(self.blocks.front(), Some(f) if device_s - f.0 > self.params.window_s)
                {
                    self.blocks.pop_front();
                }
                self.block = Some([device_s, device_s, delay]);
                self.fit();
            }
            Some(block) if delay < block[2] => {
                self.block = Some([block[0], device_s, delay]);
            }
            Some(_) => {}
        }

        let mut floor = self.intercept + self.slope * (device_s - self.reference);
        if delay < floor {
            // Sooner than the line: lower it to this sample.
            self.intercept -= floor - delay;
            floor = delay;
        }
        let applied = match (self.applied, self.last) {
            (Some(applied), Some(last)) if floor > applied => {
                floor.min(applied + self.params.slew * (device_s - last).max(0.0))
            }
            _ => floor,
        };
        self.applied = Some(applied);
        // A small step back (a packet repeated or out of order) is stamped on the line as it is and
        // does not move the clock's present back.
        self.last = Some(self.last.map_or(device_s, |last| last.max(device_s)));
        device_s + applied - self.latency
    }

    fn fit(&mut self) {
        // The slope from closed blocks only (the open one holds a sample or two), and from pairs at
        // least min_baseline_s apart: a block's least delay is uncertain by about a millisecond,
        // which two blocks a second apart would make a slope of 1000 ppm.
        let closed: Vec<(f64, f64)> = self.blocks.iter().copied().collect();
        let mut slopes = Vec::new();
        if let (Some(first), Some(last)) = (closed.first(), closed.last()) {
            if last.0 - first.0 >= self.params.fit_span_s {
                for (i, a) in closed.iter().enumerate() {
                    for b in &closed[i + 1..] {
                        if b.0 - a.0 >= self.params.min_baseline_s {
                            slopes.push((b.1 - a.1) / (b.0 - a.0));
                        }
                    }
                }
            }
        }
        if !slopes.is_empty() {
            self.slope = median(&mut slopes).clamp(-self.params.max_drift, self.params.max_drift);
        }
        let mut points = closed;
        if let Some(b) = self.block {
            points.push((b[1], b[2]));
        }
        let last = points[points.len() - 1];
        self.reference = last.0;
        let mut lows: Vec<f64> = points
            .iter()
            .map(|&(t, d)| d - self.slope * (t - self.reference))
            .collect();
        lows.sort_by(f64::total_cmp);
        // The least of them, unless that is one block alone: a link's one early packet (the bench's
        // units had one 14 ms ahead of every other in a minute) would hold every stamp that early
        // until the window let it go. With a few blocks kept, the second least stands in.
        self.intercept = if lows.len() >= LONE_LOW_BLOCKS {
            lows[1]
        } else {
            lows[0]
        };
    }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    }
}

