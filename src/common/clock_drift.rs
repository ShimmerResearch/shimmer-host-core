//! How fast a device's clock runs against its host's (DEV-1833): readings of the device's clock
//! over a live link, the least-squares fit of their offsets, and the steps that would spoil it.
//! In the C ABI from ABI 50 (`ffi::clock_drift`).
//!
//! A host reads the device's clock every so often and gives each reading here, with its own clock
//! at the middle of the read's round trip. The fit is the slope of (device − host) against the
//! host's time. Both are seconds, so the slope times 1e6 is the crystal's error in ppm, and a
//! usable figure comes in hours, not the days two connections would need. A device's clock
//! resolves to 1/32768 s, so a reading's noise is the round trip's jitter, tens of milliseconds,
//! which the fit averages out.
//!
//! Two things break a fit, and [`ClockDriftMonitor`] tells them apart:
//!
//! - **The host's clock is set** while the series runs (NTP correcting it). The wall clock jumps,
//!   and to the fit it looks like the device drifting: a −1.4 s correction bent one fit from
//!   1,020 ppm to 1,077 (DEV-844). So each reading carries the host's monotonic clock too. Where
//!   the wall clock and the monotonic one disagree about the time since the last reading by more
//!   than the host threshold, the host's clock stepped: the fit starts again from that reading.
//! - **The device's clock steps** between readings. It is counted, and the reading stays in the
//!   series.
//!
//! A host that writes the device's clock calls [`ClockDriftMonitor::rebaseline`]: the write moves
//! the offset, so no earlier reading belongs in the fit. The step counts survive it, and
//! [`ClockDriftMonitor::reset`] clears them too.
//!
//! No I/O and no clock, like the rest of the core: the host owns the timer, the read and both of
//! its clocks.

/// The offset jump between two readings that counts as the device's clock stepping, in seconds.
pub const DEVICE_STEP_THRESHOLD_S: f64 = 1.0;

/// How far the host's wall clock and its monotonic clock may disagree about the time between two
/// readings before the wall clock is taken to have been set, in seconds.
pub const HOST_STEP_THRESHOLD_S: f64 = 0.5;

/// The first row of the readings as CSV ([`ClockDriftMonitor::csv_rows`]).
pub const CSV_HEADER: &str = "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s";

/// The device's clock read once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DriftReading {
    /// The host's wall clock at the middle of the read's round trip, in seconds since the Unix
    /// epoch: the middle bounds the link's latency to half the round trip either way.
    pub host_s: f64,
    /// The device's clock as read, in seconds since the Unix epoch.
    pub device_s: f64,
    /// The read's round trip, in milliseconds, kept so that an outlier can be explained.
    pub round_trip_ms: f64,
    /// The host's monotonic clock at the read, in milliseconds from any fixed start.
    pub monotonic_ms: f64,
}

impl DriftReading {
    /// The device's clock less the host's, in seconds.
    pub fn offset_s(&self) -> f64 {
        self.device_s - self.host_s
    }
}

/// What a reading showed when it was added ([`ClockDriftMonitor::add`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DriftEvent {
    /// One more reading in the series.
    Reading,
    /// The host's wall clock was set, by `step_s` seconds: the series starts again from this
    /// reading.
    HostStep { step_s: f64 },
    /// The device's clock stepped, by `delta_s` seconds. The reading is in the series.
    DeviceStep { delta_s: f64 },
}

/// The readings of one measurement, and what they show. See the module's own text.
#[derive(Debug, Clone, PartialEq)]
pub struct ClockDriftMonitor {
    readings: Vec<DriftReading>,
    device_steps: u32,
    host_steps: u32,
    device_step_threshold_s: f64,
    host_step_threshold_s: f64,
}

impl Default for ClockDriftMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl ClockDriftMonitor {
    /// A monitor with the usual thresholds ([`DEVICE_STEP_THRESHOLD_S`],
    /// [`HOST_STEP_THRESHOLD_S`]).
    pub fn new() -> Self {
        Self::with_thresholds(DEVICE_STEP_THRESHOLD_S, HOST_STEP_THRESHOLD_S)
    }

    /// A monitor with its own thresholds, both in seconds: the offset jump that is a device step,
    /// and the disagreement between the host's two clocks that is a host step.
    pub fn with_thresholds(device_step_s: f64, host_step_s: f64) -> Self {
        Self {
            readings: Vec::new(),
            device_steps: 0,
            host_steps: 0,
            device_step_threshold_s: device_step_s,
            host_step_threshold_s: host_step_s,
        }
    }

    /// The readings of the series under way, oldest first.
    pub fn readings(&self) -> &[DriftReading] {
        &self.readings
    }

    /// How many times the device's clock stepped, over the whole measurement.
    pub fn device_steps(&self) -> u32 {
        self.device_steps
    }

    /// How many times the host's clock was set, over the whole measurement. Each one started the
    /// series again.
    pub fn host_steps(&self) -> u32 {
        self.host_steps
    }

    /// Drops the readings and both step counts: a new measurement.
    pub fn reset(&mut self) {
        self.readings.clear();
        self.device_steps = 0;
        self.host_steps = 0;
    }

    /// Drops the readings and keeps the step counts. For when the device's clock is written: the
    /// write moves the offset, so the fit must not run across it.
    pub fn rebaseline(&mut self) {
        self.readings.clear();
    }

    /// Adds a reading, and says what it showed. A step is looked for against the reading before
    /// it, the host's first: the wall clock's time since that reading, less the monotonic clock's,
    /// is how far the wall clock was set. Past the host threshold the series starts again from
    /// this reading. Otherwise an offset that moved by more than the device threshold is a device
    /// step, counted, and the reading joins the series.
    pub fn add(&mut self, reading: DriftReading) -> DriftEvent {
        let Some(previous) = self.readings.last().copied() else {
            self.readings.push(reading);
            return DriftEvent::Reading;
        };
        let step_s = reading.host_s
            - previous.host_s
            - (reading.monotonic_ms - previous.monotonic_ms) / 1000.0;
        if step_s.abs() > self.host_step_threshold_s {
            self.host_steps += 1;
            self.readings.clear();
            self.readings.push(reading);
            return DriftEvent::HostStep { step_s };
        }
        let delta_s = reading.offset_s() - previous.offset_s();
        self.readings.push(reading);
        if delta_s.abs() > self.device_step_threshold_s {
            self.device_steps += 1;
            return DriftEvent::DeviceStep { delta_s };
        }
        DriftEvent::Reading
    }

    /// The drift in ppm: the least-squares slope of offset against the host's time, times 1e6.
    /// None until the series has two readings at different times.
    pub fn ppm(&self) -> Option<f64> {
        let first = self.readings.first()?;
        if self.readings.len() < 2 {
            return None;
        }
        let (t0, y0) = (first.host_s, first.offset_s());
        let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
        for r in &self.readings {
            let x = r.host_s - t0;
            let y = r.offset_s() - y0;
            sx += x;
            sy += y;
            sxx += x * x;
            sxy += x * y;
        }
        let n = self.readings.len() as f64;
        let denominator = n * sxx - sx * sx;
        if denominator == 0.0 {
            return None;
        }
        Some((n * sxy - sx * sy) / denominator * 1e6)
    }

    /// How long the series under way spans, in minutes: 0 with fewer than two readings.
    pub fn elapsed_minutes(&self) -> f64 {
        match (self.readings.first(), self.readings.last()) {
            (Some(first), Some(last)) if self.readings.len() >= 2 => {
                (last.host_s - first.host_s) / 60.0
            }
            _ => 0.0,
        }
    }

    /// The series under way as the rows of a CSV file, without line endings.
    ///
    /// - `metadata` comes first, a `# name: value` row each in the order given, so that a saved
    ///   file says what it came from (the device, the link, the fit). A value's line breaks become
    ///   one space and its ends are trimmed, so each stays one row.
    /// - Then [`CSV_HEADER`].
    /// - Then a row per reading: the host's time as ISO 8601 in UTC to the millisecond; the host's
    ///   and the device's clocks in seconds, to 3 and 5 places; the offset in seconds, to 3; the
    ///   round trip in milliseconds; and the monotonic clock in seconds, to 3.
    pub fn csv_rows(&self, metadata: &[(&str, &str)]) -> Vec<String> {
        let mut rows = Vec::with_capacity(metadata.len() + 1 + self.readings.len());
        for (name, value) in metadata {
            rows.push(csv_metadata_row(name, value));
        }
        rows.extend((0..=self.readings.len()).filter_map(|i| self.csv_row(i)));
        rows
    }

    /// One row of the series under way as CSV, without the rows that open a file: row 0 is
    /// [`CSV_HEADER`], then a row per reading, oldest first. None past the last reading.
    pub fn csv_row(&self, index: usize) -> Option<String> {
        if index == 0 {
            return Some(CSV_HEADER.to_string());
        }
        let r = self.readings.get(index - 1)?;
        Some(format!(
            "{},{},{},{},{},{}",
            iso_utc(r.host_s * 1000.0),
            fixed(r.host_s, 3),
            fixed(r.device_s, 5),
            fixed(r.offset_s(), 3),
            r.round_trip_ms,
            fixed(r.monotonic_ms / 1000.0, 3),
        ))
    }
}

/// A row that says what a CSV file came from, `# name: value`, to go before [`CSV_HEADER`]. The
/// value's line breaks become one space and its ends are trimmed, so it stays one row.
pub fn csv_metadata_row(name: &str, value: &str) -> String {
    format!("# {}: {}", name, one_line(value))
}

/// A value on one row: each run of line breaks one space, and the ends trimmed.
fn one_line(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut in_break = false;
    for c in value.chars() {
        if c == '\r' || c == '\n' {
            if !in_break {
                out.push(' ');
            }
            in_break = true;
        } else {
            out.push(c);
            in_break = false;
        }
    }
    out.trim().to_string()
}

/// A number to `places` decimal places, a half rounded away from zero, and zero never signed.
///
/// `format!` rounds an exact half to the even digit (0.0625 to 3 places is "0.062"), where a
/// spreadsheet and every other host's fixed-point print give "0.063". A half at `places` is exact
/// only when the number times 2^(places+1) is an odd integer, so that case is found and rounded
/// up by hand; every other number has one nearest value, which `format!` gives.
fn fixed(x: f64, places: usize) -> String {
    if x == 0.0 {
        return format!("{:.*}", places, 0.0);
    }
    let q = x.abs() * (1u64 << (places + 1)) as f64;
    let half = q.fract() == 0.0 && q < 9.0e15 && (q as u64) % 2 == 1;
    if !half {
        return format!("{:.*}", places, x);
    }
    // |x| * 10^places = q * 5^places / 2, a whole number and a half: up to the next whole number.
    let scale = 10u128.pow(places as u32);
    let n = (q as u128 * 5u128.pow(places as u32)).div_ceil(2);
    let sign = if x < 0.0 { "-" } else { "" };
    if places == 0 {
        return format!("{}{}", sign, n);
    }
    format!("{}{}.{:0width$}", sign, n / scale, n % scale, width = places)
}

/// Milliseconds since the Unix epoch as ISO 8601 in UTC, to the millisecond
/// ("2025-06-15T15:06:40.000Z"); a part of a millisecond is dropped. Empty for a time that is not
/// a number, or is more than 100,000,000 days from the epoch.
fn iso_utc(ms: f64) -> String {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return String::new();
    }
    let ms = ms.trunc() as i64;
    let days = ms.div_euclid(86_400_000);
    let of_day = ms.rem_euclid(86_400_000);
    // The proleptic Gregorian date of a day since 1970, by 400-year eras that start on 1 March.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let date = if (0..=9999).contains(&year) {
        format!("{:04}", year)
    } else {
        format!("{}{:06}", if year < 0 { '-' } else { '+' }, year.abs())
    };
    format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        date,
        month,
        day,
        of_day / 3_600_000,
        of_day / 60_000 % 60,
        of_day / 1000 % 60,
        of_day % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::{fixed, iso_utc, one_line};

    #[test]
    fn a_half_rounds_away_from_zero_and_zero_is_unsigned() {
        assert_eq!(fixed(0.0625, 3), "0.063");
        assert_eq!(fixed(-0.0625, 3), "-0.063");
        assert_eq!(fixed(0.5, 0), "1");
        assert_eq!(fixed(2.5, 0), "3");
        assert_eq!(fixed(1.005, 2), "1.00"); // just under a half, as the double holds it
        assert_eq!(fixed(1_750_000_000.0, 3), "1750000000.000");
        assert_eq!(fixed(1_750_000_300.029_64, 5), "1750000300.02964");
        assert_eq!(fixed(-0.0, 3), "0.000");
        assert_eq!(fixed(-0.0001, 3), "-0.000");
        assert_eq!(fixed(-1.4, 3), "-1.400");
    }

    #[test]
    fn a_time_is_written_as_iso_8601_in_utc() {
        assert_eq!(iso_utc(0.0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_utc(1_750_000_000_000.0), "2025-06-15T15:06:40.000Z");
        assert_eq!(iso_utc(1_750_000_300_029.9), "2025-06-15T15:11:40.029Z");
        assert_eq!(iso_utc(951_782_400_000.0), "2000-02-29T00:00:00.000Z");
        assert_eq!(iso_utc(-1.0), "1969-12-31T23:59:59.999Z");
        assert_eq!(iso_utc(-0.5), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_utc(f64::NAN), "");
    }

    #[test]
    fn a_value_stays_on_one_row() {
        assert_eq!(one_line("  line1\r\nline2  "), "line1 line2");
        assert_eq!(one_line("a\n\n\nb"), "a b");
        assert_eq!(one_line("plain"), "plain");
    }
}
