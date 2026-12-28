//! The LSL stream's description and clock, in the C ABI: a description behind a handle, the
//! `StreamClock` behind another, and the outlet over liblsl in a build with the `lsl-outlet`
//! feature. liblsl itself stays in each host; these give it the stream and the stamps, the same in
//! every binding. A device's family makes the description (`shimmer_host_core_logandstream_stream_describe`).

use std::ffi::{c_char, CString};
use std::ptr;

use super::super::{c_string, with, Handle};
use crate::common::lsl::{StreamClock, StreamClockParams, StreamDescription};

/// A stream's description, as a family's `*_stream_describe` makes it. It does not depend on the
/// protocol afterwards.
pub struct ShimmerStreamDescription {
    description: StreamDescription,
    name: CString,
    stream_type: CString,
    source_id: CString,
    /// Each channel's label, unit and type.
    channels: Vec<[CString; 3]>,
    /// Each `desc/acquisition` field's key and value.
    acquisition: Vec<[CString; 2]>,
    poisoned: bool,
}

impl ShimmerStreamDescription {
    /// A handle for a description, to hand to the host.
    pub(crate) fn boxed(description: StreamDescription) -> *mut ShimmerStreamDescription {
        Box::into_raw(Box::new(ShimmerStreamDescription {
            name: c_string(&description.name),
            stream_type: c_string(&description.stream_type),
            source_id: c_string(&description.source_id),
            channels: description
                .channels
                .iter()
                .map(|c| {
                    [
                        c_string(c.label),
                        c_string(c.unit),
                        c_string(c.channel_type),
                    ]
                })
                .collect(),
            acquisition: description
                .acquisition
                .iter()
                .map(|(k, v)| [c_string(k), c_string(v)])
                .collect(),
            description,
            poisoned: false,
        }))
    }
}

impl Handle for ShimmerStreamDescription {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// # Safety
/// `d` must come from `shimmer_host_core_logandstream_stream_describe` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_stream_description_free(
    d: *mut ShimmerStreamDescription,
) {
    if !d.is_null() {
        drop(Box::from_raw(d));
    }
}

/// The stream's name, e.g. "Shimmer_2F31". Valid until the description is freed; null for a null
/// handle. So are the other strings of a description.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_name(
    d: *mut ShimmerStreamDescription,
) -> *const c_char {
    with(d, ptr::null(), |d| d.name.as_ptr())
}

/// The stream's type, "Sensor_Data" unless `stream_describe` was given another.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_type(
    d: *mut ShimmerStreamDescription,
) -> *const c_char {
    with(d, ptr::null(), |d| d.stream_type.as_ptr())
}

/// The stream's `source_id`: the device's MAC address, as 12 upper-case hex digits (the stream's
/// name where the device has none), so that a consumer finds the stream again after a reconnect.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_source_id(
    d: *mut ShimmerStreamDescription,
) -> *const c_char {
    with(d, ptr::null(), |d| d.source_id.as_ptr())
}

/// The stream's nominal rate in Hz; NaN for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_nominal_rate(
    d: *mut ShimmerStreamDescription,
) -> f64 {
    with(d, f64::NAN, |d| d.description.nominal_rate)
}

/// How many channels the stream has.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_channel_count(
    d: *mut ShimmerStreamDescription,
) -> u32 {
    with(d, 0, |d| d.channels.len() as u32)
}

/// Where stream channel `i`'s value is in each sample's values (`shimmer_host_core_channel_name`
/// and the sample event's values): -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_channel_index(
    d: *mut ShimmerStreamDescription,
    i: u32,
) -> i32 {
    with(d, -1, |d| {
        d.description
            .channels
            .get(i as usize)
            .map_or(-1, |c| c.index as i32)
    })
}

fn channel_text(d: *mut ShimmerStreamDescription, i: u32, field: usize) -> *const c_char {
    with(d, ptr::null(), |d| {
        d.channels
            .get(i as usize)
            .map_or(ptr::null(), |c| c[field].as_ptr())
    })
}

/// Stream channel `i`'s label, the Java driver's name for it (e.g. "Accel_LN_X"); null if out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_channel_label(
    d: *mut ShimmerStreamDescription,
    i: u32,
) -> *const c_char {
    channel_text(d, i, 0)
}

/// Stream channel `i`'s unit (e.g. "m/(s^2)"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_channel_unit(
    d: *mut ShimmerStreamDescription,
    i: u32,
) -> *const c_char {
    channel_text(d, i, 1)
}

/// Stream channel `i`'s type: its sensor's GUI label (e.g. "Low-Noise Accelerometer"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_channel_type(
    d: *mut ShimmerStreamDescription,
    i: u32,
) -> *const c_char {
    channel_text(d, i, 2)
}

/// How many `desc/acquisition` fields the stream has.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_acquisition_count(
    d: *mut ShimmerStreamDescription,
) -> u32 {
    with(d, 0, |d| d.acquisition.len() as u32)
}

fn acquisition_text(d: *mut ShimmerStreamDescription, i: u32, field: usize) -> *const c_char {
    with(d, ptr::null(), |d| {
        d.acquisition
            .get(i as usize)
            .map_or(ptr::null(), |a| a[field].as_ptr())
    })
}

/// `desc/acquisition` field `i`'s element name, in order: "manufacturer", then "model",
/// "serial_number" and "firmware" where known; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_acquisition_key(
    d: *mut ShimmerStreamDescription,
    i: u32,
) -> *const c_char {
    acquisition_text(d, i, 0)
}

/// `desc/acquisition` field `i`'s text; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_description_acquisition_value(
    d: *mut ShimmerStreamDescription,
    i: u32,
) -> *const c_char {
    acquisition_text(d, i, 1)
}

// --- The clock ----------------------------------------------------------------------------------

/// A stream's clock (`lsl::StreamClock`).
pub struct ShimmerStreamClock {
    clock: StreamClock,
    poisoned: bool,
}

impl Handle for ShimmerStreamClock {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

fn new_clock(params: StreamClockParams) -> *mut ShimmerStreamClock {
    Box::into_raw(Box::new(ShimmerStreamClock {
        clock: StreamClock::new(params),
        poisoned: false,
    }))
}

/// A clock with the settings the bench runs used: blocks of 1 s, a window of 60 s, drift fitted
/// from blocks at least 10 s apart once they span 30 s and never beyond 500 ppm, and a line that
/// rises at most 1 ms a second. One per stream.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_new() -> *mut ShimmerStreamClock {
    new_clock(StreamClockParams::default())
}

/// A clock with the host's settings: `window_s`, `block_s`, `min_baseline_s` and `fit_span_s` in
/// seconds, `max_drift` as a fraction (500e-6 is 500 ppm), `slew` in seconds per second and
/// `warmup_s` the device time a host holds a stream's first samples for. Null if the settings
/// fail `StreamClockParams::check` (a time not positive and finite, `max_drift`, `slew` or `warmup_s`
/// negative, a block longer than the window or more than 1000 to it, a fit span longer than the
/// window, a least baseline longer than the fit span, a `max_drift` of 1 or more).
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_new_with_params(
    window_s: f64,
    block_s: f64,
    min_baseline_s: f64,
    fit_span_s: f64,
    max_drift: f64,
    slew: f64,
    warmup_s: f64,
) -> *mut ShimmerStreamClock {
    let params = StreamClockParams {
        window_s,
        block_s,
        min_baseline_s,
        fit_span_s,
        max_drift,
        slew,
        warmup_s,
    };
    if params.check().is_err() {
        return ptr::null_mut();
    }
    new_clock(params)
}

/// # Safety
/// `c` must come from `shimmer_host_core_stream_clock_new` (or `_new_with_params`) and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_stream_clock_free(c: *mut ShimmerStreamClock) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// A sample's time on the host's clock, in seconds: `device_s` its time on the device's clock
/// (the sample's `Timestamp`, in seconds), `arrival_s` when it arrived, on the host's clock. Never
/// after `arrival_s`. A device time more than a second before the highest stamped since the last reset (so small steps back add up) starts the clock afresh (a
/// smaller step back is a repeated packet, stamped as it is). NaN for a null handle, or where either
/// time is not finite, or the two are too far apart for a `double` to keep the delay between them
/// (1e20 and -1): nothing is learned from it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_stamp(
    c: *mut ShimmerStreamClock,
    device_s: f64,
    arrival_s: f64,
) -> f64 {
    if !(device_s.is_finite() && arrival_s.is_finite()) {
        return f64::NAN;
    }
    with(c, f64::NAN, |c| c.clock.stamp(device_s, arrival_s))
}

/// What the last stamp added to the device's time, in seconds; NaN before the first stamp.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_offset(c: *mut ShimmerStreamClock) -> f64 {
    with(c, f64::NAN, |c| c.clock.offset().unwrap_or(f64::NAN))
}

/// The device's clock against the host's, as fitted, in parts per million (positive when the
/// device's runs slow); 0 until the fit; NaN for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_drift_ppm(c: *mut ShimmerStreamClock) -> f64 {
    with(c, f64::NAN, |c| c.clock.drift_ppm())
}

/// Whether the stream's warm-up has passed: 1 once `warmup_s` of device time (1 s by default) has
/// been stamped since the first sample or the last reset, always 1 for a `warmup_s` of 0; 0 before;
/// -1 for a null handle. A host's outlet holds each sample while this is 0 after its stamp, and the
/// stamp that makes it 1 releases every sample held, that one included, each at the lesser of its
/// device time plus `shimmer_host_core_stream_clock_offset` as it is then and its own arrival time
/// (the host keeps each held sample's arrival: the offset can have risen since).
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_warmed_up(c: *mut ShimmerStreamClock) -> i32 {
    with(c, -1, |c| i32::from(c.clock.warmed_up()))
}

/// The user's LSL clock offset in seconds: every stamp is this much earlier than the clock's own
/// (0 by default), to take out a link's constant delay found by measuring against a reference.
/// It stays through a reset. 0 on success; -1 for a null handle; -2 for a value that is not
/// finite or not from 0 to 10.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_set_latency(
    c: *mut ShimmerStreamClock,
    seconds: f64,
) -> i32 {
    with(c, -1, |c| match c.clock.set_latency(seconds) {
        Ok(()) => 0,
        Err(_) => -2,
    })
}

/// The user's LSL clock offset in seconds; NaN for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_latency(c: *mut ShimmerStreamClock) -> f64 {
    with(c, f64::NAN, |c| c.clock.latency())
}

/// Forgets every sample: the next starts the clock.
#[no_mangle]
pub extern "C" fn shimmer_host_core_stream_clock_reset(c: *mut ShimmerStreamClock) {
    with(c, (), |c| c.clock.reset())
}

// --- The outlet ---------------------------------------------------------------------------------
//
// One liblsl outlet per stream, built from a description, behind the `lsl-outlet` cargo feature.
// The calls exist in every build so that the ABI is one: without the feature `_available` is 0 and
// `_open` returns null.

/// An open LSL outlet (`shimmer_host_core_lsl_outlet_open`).
pub struct ShimmerLslOutlet {
    #[cfg(feature = "lsl-outlet")]
    outlet: shimmer_lsl_outlet::Outlet,
    poisoned: bool,
}

impl Handle for ShimmerLslOutlet {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// Whether this build can open an outlet: 1 if built with the `lsl-outlet` feature, else 0.
#[no_mangle]
pub extern "C" fn shimmer_host_core_lsl_outlet_available() -> i32 {
    cfg!(feature = "lsl-outlet") as i32
}

/// Opens the outlet for a stream's description: float32 channels with each one's label, unit (left
/// out for `no_units`, as Consensys does) and type, and the `desc/acquisition` fields. The stream
/// is announced on the network from here. Null for a null description, in a build without the
/// `lsl-outlet` feature, or if liblsl refuses it. Free it with `shimmer_host_core_lsl_outlet_free`.
///
/// # Safety
/// `d` must be null or from `shimmer_host_core_logandstream_stream_describe` and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_lsl_outlet_open(
    d: *mut ShimmerStreamDescription,
) -> *mut ShimmerLslOutlet {
    #[cfg(feature = "lsl-outlet")]
    {
        with(d, ptr::null_mut(), |d| {
            let s = &d.description;
            let channels: Vec<(&str, &str, &str)> = s
                .channels
                .iter()
                .map(|c| {
                    let unit = if c.unit == "no_units" { "" } else { c.unit };
                    (c.label, unit, c.channel_type)
                })
                .collect();
            let acquisition: Vec<(&str, &str)> = s
                .acquisition
                .iter()
                .map(|(k, v)| (*k, v.as_str()))
                .collect();
            match shimmer_lsl_outlet::Outlet::open(&shimmer_lsl_outlet::Description {
                name: &s.name,
                stream_type: &s.stream_type,
                source_id: &s.source_id,
                nominal_rate: s.nominal_rate,
                channels: &channels,
                acquisition: &acquisition,
            }) {
                Ok(outlet) => Box::into_raw(Box::new(ShimmerLslOutlet {
                    outlet,
                    poisoned: false,
                })),
                Err(_) => ptr::null_mut(),
            }
        })
    }
    #[cfg(not(feature = "lsl-outlet"))]
    {
        let _ = d;
        ptr::null_mut()
    }
}

/// Closes the stream.
///
/// # Safety
/// `o` must come from `shimmer_host_core_lsl_outlet_open` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_lsl_outlet_free(o: *mut ShimmerLslOutlet) {
    if !o.is_null() {
        drop(Box::from_raw(o));
    }
}

/// Pushes one sample: `count` values, one per channel of the stream, stamped `timestamp_s` on
/// liblsl's clock (`shimmer_host_core_lsl_local_clock`), or 0 for "now". 0 on success; -1 for a
/// null handle or values, or a timestamp that is not finite or is -1 (liblsl reads -1 as "deduced from the last sample" and would replace it); -2 if `count` is not the stream's channel count; -3 if liblsl refuses it.
///
/// # Safety
/// `values` must point to `count` doubles.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_lsl_outlet_push(
    o: *mut ShimmerLslOutlet,
    values: *const f64,
    count: u32,
    timestamp_s: f64,
) -> i32 {
    if o.is_null() || values.is_null() || !timestamp_s.is_finite() || timestamp_s == -1.0 {
        return -1;
    }
    #[cfg(feature = "lsl-outlet")]
    {
        // The count is checked before the buffer is read: a wrong one is -2, not an overread.
        with(o, -1, |o| {
            if count as usize != o.outlet.channel_count() {
                return -2;
            }
            let sample: Vec<f32> = std::slice::from_raw_parts(values, count as usize)
                .iter()
                .map(|&v| v as f32)
                .collect();
            match o.outlet.push(&sample, timestamp_s) {
                Ok(()) => 0,
                Err(shimmer_lsl_outlet::Error::Length { .. }) => -2,
                Err(_) => -3,
            }
        })
    }
    #[cfg(not(feature = "lsl-outlet"))]
    {
        let _ = (count, timestamp_s);
        -1
    }
}

/// 1 if an inlet is connected to the stream, else 0 (also for a null handle).
#[no_mangle]
pub extern "C" fn shimmer_host_core_lsl_outlet_has_consumers(o: *mut ShimmerLslOutlet) -> i32 {
    #[cfg(feature = "lsl-outlet")]
    {
        with(o, 0, |o| o.outlet.has_consumers() as i32)
    }
    #[cfg(not(feature = "lsl-outlet"))]
    {
        let _ = o;
        0
    }
}

/// liblsl's clock in seconds, the one `shimmer_host_core_lsl_outlet_push`'s timestamps are on:
/// a host reads it as a sample arrives and gives that as the arrival time to the stream clock's stamp, which is then on this clock and goes to the push as it is. NaN in a build
/// without the `lsl-outlet` feature.
#[no_mangle]
pub extern "C" fn shimmer_host_core_lsl_local_clock() -> f64 {
    #[cfg(feature = "lsl-outlet")]
    {
        shimmer_lsl_outlet::local_clock()
    }
    #[cfg(not(feature = "lsl-outlet"))]
    {
        f64::NAN
    }
}

