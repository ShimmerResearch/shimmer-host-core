//! The clock-drift monitor in the C ABI (ABI 50): `clock_drift::ClockDriftMonitor` behind a handle.
//! The host gives it each reading of the device's clock (`clock_drift_add`), is told what the
//! reading showed, and asks for the fit, the counts, the readings and their CSV rows.

use std::ffi::{c_char, CString};

use crate::common::clock_drift::{csv_metadata_row, ClockDriftMonitor, DriftEvent, DriftReading};
use crate::ffi::{c_string, host_str, with, Handle, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL, SHIMMER_OK};

/// One more reading in the series.
pub const SHIMMER_CLOCK_DRIFT_READING: i32 = 1;
/// The host's wall clock was set: the series starts again from this reading.
pub const SHIMMER_CLOCK_DRIFT_HOST_STEP: i32 = 2;
/// The device's clock stepped. The reading is in the series.
pub const SHIMMER_CLOCK_DRIFT_DEVICE_STEP: i32 = 3;

pub struct ShimmerClockDrift {
    monitor: ClockDriftMonitor,
    last_step_s: f64,
    reading: [f64; 5],
    text: CString,
    poisoned: bool,
}

impl Handle for ShimmerClockDrift {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

fn new_monitor(monitor: ClockDriftMonitor) -> *mut ShimmerClockDrift {
    Box::into_raw(Box::new(ShimmerClockDrift {
        monitor,
        last_step_s: 0.0,
        reading: [0.0; 5],
        text: CString::default(),
        poisoned: false,
    }))
}

/// A monitor with the usual thresholds: an offset that jumps by more than 1 s is the device's
/// clock stepping, and the host's wall and monotonic clocks disagreeing by more than 0.5 s is the
/// host's clock being set. Free it with `clock_drift_free`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_new() -> *mut ShimmerClockDrift {
    new_monitor(ClockDriftMonitor::new())
}

/// A monitor with the host's own thresholds, both in seconds.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_new_with_thresholds(
    device_step_s: f64,
    host_step_s: f64,
) -> *mut ShimmerClockDrift {
    new_monitor(ClockDriftMonitor::with_thresholds(device_step_s, host_step_s))
}

/// # Safety
/// `m` must come from `shimmer_host_core_clock_drift_new` (or `_new_with_thresholds`) and not be
/// used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_clock_drift_free(m: *mut ShimmerClockDrift) {
    if !m.is_null() {
        drop(Box::from_raw(m));
    }
}

/// Adds a reading of the device's clock: the host's wall clock at the middle of the read's round
/// trip and the device's clock, both in seconds since the Unix epoch; the round trip in ms; and
/// the host's monotonic clock in ms. Gives what the reading showed, SHIMMER_CLOCK_DRIFT_*, and
/// `clock_drift_last_step_s` then gives the step's size.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_add(
    m: *mut ShimmerClockDrift,
    host_s: f64,
    device_s: f64,
    round_trip_ms: f64,
    monotonic_ms: f64,
) -> i32 {
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        let event = m.monitor.add(DriftReading { host_s, device_s, round_trip_ms, monotonic_ms });
        let (kind, step_s) = match event {
            DriftEvent::Reading => (SHIMMER_CLOCK_DRIFT_READING, 0.0),
            DriftEvent::HostStep { step_s } => (SHIMMER_CLOCK_DRIFT_HOST_STEP, step_s),
            DriftEvent::DeviceStep { delta_s } => (SHIMMER_CLOCK_DRIFT_DEVICE_STEP, delta_s),
        };
        m.last_step_s = step_s;
        kind
    })
}

/// The step the last reading added showed, in seconds: how far the host's clock was set, or how
/// far the device's stepped. 0 for a reading that showed none, and before any; NaN for a null
/// handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_last_step_s(m: *mut ShimmerClockDrift) -> f64 {
    with(m, f64::NAN, |m| m.last_step_s)
}

/// Drops the readings and keeps the step counts, for when the device's clock is written.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_rebaseline(m: *mut ShimmerClockDrift) -> i32 {
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        m.monitor.rebaseline();
        m.last_step_s = 0.0;
        SHIMMER_OK
    })
}

/// Drops the readings and both step counts: a new measurement.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_reset(m: *mut ShimmerClockDrift) -> i32 {
    if m.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(m, SHIMMER_ERROR_INTERNAL, |m| {
        m.monitor.reset();
        m.last_step_s = 0.0;
        SHIMMER_OK
    })
}

/// The drift in ppm, the device's clock against the host's: positive for a device that runs
/// fast. NaN until the series has two readings at different times, and for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_ppm(m: *mut ShimmerClockDrift) -> f64 {
    with(m, f64::NAN, |m| m.monitor.ppm().unwrap_or(f64::NAN))
}

/// How long the series under way spans, in minutes; 0 with fewer than two readings, and for a
/// null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_elapsed_minutes(m: *mut ShimmerClockDrift) -> f64 {
    with(m, 0.0, |m| m.monitor.elapsed_minutes())
}

/// How many times the device's clock stepped, over the whole measurement.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_device_steps(m: *mut ShimmerClockDrift) -> u32 {
    with(m, 0, |m| m.monitor.device_steps())
}

/// How many times the host's clock was set, over the whole measurement.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_host_steps(m: *mut ShimmerClockDrift) -> u32 {
    with(m, 0, |m| m.monitor.host_steps())
}

/// How many readings the series under way holds.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_reading_count(m: *mut ShimmerClockDrift) -> u32 {
    with(m, 0, |m| u32::try_from(m.monitor.readings().len()).unwrap_or(u32::MAX))
}

/// Reading `index` of the series under way, oldest first, as 5 values: the host's clock and the
/// device's in seconds, the round trip in ms, the monotonic clock in ms, and the offset (device
/// less host) in seconds. `count` gets 5. Valid until the next `clock_drift_reading`; null, with a
/// count of 0, past the last reading and for a null handle.
///
/// # Safety
/// `count` must be null or point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_clock_drift_reading(
    m: *mut ShimmerClockDrift,
    index: u32,
    count: *mut u32,
) -> *const f64 {
    let values = with(m, None, |m| {
        let r = *m.monitor.readings().get(index as usize)?;
        m.reading = [r.host_s, r.device_s, r.round_trip_ms, r.monotonic_ms, r.offset_s()];
        Some(m.reading.as_ptr())
    });
    if !count.is_null() {
        *count = if values.is_some() { 5 } else { 0 };
    }
    values.unwrap_or(std::ptr::null())
}

/// Row `index` of the series under way as CSV, without a line ending: row 0 is the names
/// ("host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s"), then a row per
/// reading, oldest first. Valid until the next call that gives text on this handle; null past the
/// last reading and for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_clock_drift_csv_row(
    m: *mut ShimmerClockDrift,
    index: u32,
) -> *const c_char {
    with(m, std::ptr::null(), |m| match m.monitor.csv_row(index as usize) {
        Some(row) => {
            m.text = c_string(&row);
            m.text.as_ptr()
        }
        None => std::ptr::null(),
    })
}

/// A row that says what a CSV file came from, "# name: value", to go before the names: the
/// value's line breaks become one space and its ends are trimmed. Valid until the next call that
/// gives text on this handle; null for a null handle, name or value, or one that is not UTF-8.
///
/// # Safety
/// `name` and `value` must each be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_clock_drift_csv_metadata_row(
    m: *mut ShimmerClockDrift,
    name: *const c_char,
    value: *const c_char,
) -> *const c_char {
    let (Some(name), Some(value)) = (host_str(name), host_str(value)) else {
        return std::ptr::null();
    };
    with(m, std::ptr::null(), |m| {
        m.text = c_string(&csv_metadata_row(name, value));
        m.text.as_ptr()
    })
}
