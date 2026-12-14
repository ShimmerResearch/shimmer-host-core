//! A NeuroLynQ trial's plan, in the C ABI (ABI 42): the slot arithmetic (`neurolynq_slot_*` and the
//! rest of `neurolynq::slots`), the window fitted from reply offsets (`neurolynq_slot_fit_*`), the
//! channels rated and ranked from a spectrum (`neurolynq_channel_*`), a survey of many sweeps
//! (`neurolynq_spectrum_survey_*`), and the nodes dealt across the Spans
//! (`neurolynq_trial_plan_*`).
//!
//! A spectrum crosses as 86 doubles, dBm from 2400 MHz in 1 MHz steps, NaN for a point not
//! measured: the values a NEUROLYNQ_SPECTRUM event gives, and those
//! `neurolynq_spectrum_survey_reduce` gives back. Channels a selection may use cross as a mask, bit
//! n for channel n.

use std::ffi::{c_char, CString};
use std::ptr;

use crate::ffi::{
    bytes, c_string, with, Handle, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL, SHIMMER_OK,
};
use crate::neurolynq::channels::{
    assign_channels, is_any_channel_rated, is_percentile, rank_channels, survey_channels,
    ChannelMetric, ChannelSelection, ChannelSurveyEntry, Spectrum, SpectrumAccumulator,
};
use crate::neurolynq::pairing::{
    max_nodes_per_span, plan_pairing, plan_trial, PairingOptions, PairingPlan,
};
use crate::neurolynq::radio::{CHANNEL_MAX, CHANNEL_MIN, SPECTRUM_POINTS};
use crate::neurolynq::slots::{
    addresses_collide, expected_slot_offset_ms, infer_window_ms, slot_index, sweep_duration_ms,
    ticks_from_window_ms, window_ms_from_ticks, SlotObservation,
};

/// Every channel, 11 to 26, as a mask.
pub const SHIMMER_NEUROLYNQ_CHANNELS_ALL: u32 = 0x07FF_F800;

pub const SHIMMER_NEUROLYNQ_CHANNEL_METRIC_OCCUPIED: i32 = ChannelMetric::Occupied as i32;
pub const SHIMMER_NEUROLYNQ_CHANNEL_METRIC_CENTRE: i32 = ChannelMetric::Centre as i32;

/// `neurolynq_channel_value`'s items.
pub const SHIMMER_NEUROLYNQ_CHANNEL_FREQUENCY_MHZ: i32 = 0;
pub const SHIMMER_NEUROLYNQ_CHANNEL_SCAN_INDEX: i32 = 1;
pub const SHIMMER_NEUROLYNQ_CHANNEL_RSSI_DBM: i32 = 2;
pub const SHIMMER_NEUROLYNQ_CHANNEL_RSSI_RAW: i32 = 3;
pub const SHIMMER_NEUROLYNQ_CHANNEL_OCCUPIED_DBM: i32 = 4;
/// The neighbourhood's five points, 2 MHz below the centre to 2 MHz above: this item to this + 4.
pub const SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM: i32 = 5;

/// The survey the application runs: 200 sweeps (more than this many) and the 99th percentile.
pub const SHIMMER_NEUROLYNQ_SURVEY_SAMPLES_TO_GET: u32 =
    crate::neurolynq::channels::SURVEY_SAMPLES_TO_GET;
pub const SHIMMER_NEUROLYNQ_SURVEY_PERCENTILE: u32 = 99;

/// `neurolynq_trial_plan_set`'s options.
pub const SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS: i32 = 0;
pub const SHIMMER_NEUROLYNQ_TRIAL_SAMPLING_HZ: i32 = 1;
pub const SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES: i32 = 2;

/// `neurolynq_trial_plan_value`'s items.
pub const SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES_PER_SPAN: i32 = 0;
pub const SHIMMER_NEUROLYNQ_TRIAL_PLAN_WINDOW_MS: i32 = 1;
pub const SHIMMER_NEUROLYNQ_TRIAL_SWEEP_DURATION_MS: i32 = 2;
pub const SHIMMER_NEUROLYNQ_TRIAL_SPAN_COUNT: i32 = 3;
pub const SHIMMER_NEUROLYNQ_TRIAL_NODE_COUNT: i32 = 4;
pub const SHIMMER_NEUROLYNQ_TRIAL_PAIRED_COUNT: i32 = 5;

/// `neurolynq_trial_plan_span`'s items.
pub const SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL: i32 = 0;
pub const SHIMMER_NEUROLYNQ_TRIAL_SPAN_PLACED: i32 = 1;

/// `neurolynq_trial_plan_node`'s items.
pub const SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN: i32 = 0;
pub const SHIMMER_NEUROLYNQ_TRIAL_NODE_CHANNEL: i32 = 1;
pub const SHIMMER_NEUROLYNQ_TRIAL_NODE_RADIO_ADDRESS: i32 = 2;
pub const SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_INDEX: i32 = 3;
pub const SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_OFFSET_MS: i32 = 4;
pub const SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON: i32 = 5;

/// Why a node was not placed: `neurolynq_trial_plan_node`'s UNPAIRED_REASON.
pub const SHIMMER_NEUROLYNQ_UNPAIRED_NO_SPAN: i32 = 0;
pub const SHIMMER_NEUROLYNQ_UNPAIRED_TRIAL_LIMIT: i32 = 1;
pub const SHIMMER_NEUROLYNQ_UNPAIRED_SPANS_FULL: i32 = 2;
pub const SHIMMER_NEUROLYNQ_UNPAIRED_NO_RADIO_ID: i32 = 3;

/// A radio address from the host, or None for one over 0xFFFF.
fn address(a: u32) -> Option<u16> {
    u16::try_from(a).ok()
}

/// The 86 dBm at `p`, NaN for a point not measured.
///
/// # Safety
/// `p` must be null or point at `SPECTRUM_POINTS` readable, aligned doubles.
unsafe fn spectrum(p: *const f64) -> Option<Spectrum> {
    if p.is_null() {
        return None;
    }
    let points: Vec<Option<f64>> = std::slice::from_raw_parts(p, SPECTRUM_POINTS)
        .iter()
        .map(|&d| (!d.is_nan()).then_some(d))
        .collect();
    Spectrum::from_dbm(&points).ok()
}

/// The channels a mask names, and the metric a code names.
fn selection(allowed: u32, metric: i32) -> Option<ChannelSelection> {
    let metric = ChannelMetric::of_code(metric)?;
    let allowed = if allowed & SHIMMER_NEUROLYNQ_CHANNELS_ALL == SHIMMER_NEUROLYNQ_CHANNELS_ALL {
        None
    } else {
        Some((0..32u8).filter(|c| allowed & (1 << c) != 0).collect())
    };
    Some(ChannelSelection { allowed, metric })
}

fn or_nan(v: Option<f64>) -> f64 {
    v.unwrap_or(f64::NAN)
}

// --- Slots -------------------------------------------------------------------------------------

/// The slot a node answers a broadcast in: its address's low byte less one; -1 for a low byte of
/// 0 (the Span's), or an address over 0xFFFF.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_slot_index(address: u32) -> i32 {
    address
        .try_into()
        .ok()
        .and_then(slot_index)
        .map_or(-1, i32::from)
}

/// 1 if two nodes would answer a broadcast in the same slot, or either has none; 0 if not; -1 for
/// an address over 0xFFFF.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_addresses_collide(a: u32, b: u32) -> i32 {
    match (address(a), address(b)) {
        (Some(a), Some(b)) => i32::from(addresses_collide(a, b)),
        _ => -1,
    }
}

/// A window in milliseconds, from ticks of the 32768 Hz slot clock; NaN past 65535.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_window_ms(ticks: u32) -> f64 {
    u16::try_from(ticks).map_or(f64::NAN, window_ms_from_ticks)
}

/// A window in ticks, from milliseconds, truncated; it saturates at 65535, and is 0 for a window
/// that is negative or NaN.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_window_ticks(window_ms: f64) -> u32 {
    u32::from(ticks_from_window_ms(window_ms))
}

/// When a node answers a broadcast, in milliseconds after it; NaN for an address with no slot or
/// over 0xFFFF.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_slot_offset_ms(address: u32, window_ms: f64) -> f64 {
    or_nan(self::address(address).and_then(|a| expected_slot_offset_ms(a, window_ms)))
}

/// How long a broadcast's answers from these nodes take, in milliseconds: the addresses as two
/// bytes each, big-endian, as on the air. NaN for an odd length.
///
/// # Safety
/// `addresses` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_sweep_duration_ms(
    addresses: *const u8,
    len: u32,
    window_ms: f64,
) -> f64 {
    let Some(data) = bytes(addresses, len) else {
        return f64::NAN;
    };
    let (pairs, []) = data.as_chunks::<2>() else {
        return f64::NAN;
    };
    let addresses: Vec<u16> = pairs.iter().map(|&b| u16::from_be_bytes(b)).collect();
    sweep_duration_ms(&addresses, window_ms)
}

/// How many nodes one Span polls at this rate and window; 0 for either not positive.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_max_nodes_per_span(
    sampling_hz: f64,
    window_ms: f64,
) -> u32 {
    max_nodes_per_span(sampling_hz, window_ms)
}

/// Reply offsets gathered for `infer_window_ms`.
pub struct ShimmerNeuroLynqSlotFit {
    observations: Vec<SlotObservation>,
    values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerNeuroLynqSlotFit {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_slot_fit_new() -> *mut ShimmerNeuroLynqSlotFit {
    Box::into_raw(Box::new(ShimmerNeuroLynqSlotFit {
        observations: Vec::new(),
        values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety `f` must come from `shimmer_host_core_neurolynq_slot_fit_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_slot_fit_free(
    f: *mut ShimmerNeuroLynqSlotFit,
) {
    if !f.is_null() {
        drop(Box::from_raw(f));
    }
}

/// One reply: the node's address, and how long after the request it came, in milliseconds.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_slot_fit_add(
    f: *mut ShimmerNeuroLynqSlotFit,
    address: u32,
    offset_ms: f64,
) -> i32 {
    if f.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let Some(address) = self::address(address) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    with(f, SHIMMER_ERROR_INTERNAL, |f| {
        f.observations.push(SlotObservation { address, offset_ms });
        SHIMMER_OK
    })
}

/// The fit of every reply added: `[window_ms, intercept_ms, slots, residual_ms]`; null, with a
/// count of 0, while fewer than two slots have replied.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_slot_fit_values(
    f: *mut ShimmerNeuroLynqSlotFit,
    count: *mut u32,
) -> *const f64 {
    if count.is_null() {
        return ptr::null();
    }
    *count = 0;
    with(f, ptr::null(), |f| match infer_window_ms(&f.observations) {
        Some(fit) => {
            f.values = vec![
                fit.window_ms,
                fit.intercept_ms,
                fit.slots as f64,
                fit.residual_ms,
            ];
            *count = f.values.len() as u32;
            f.values.as_ptr()
        }
        None => ptr::null(),
    })
}

// --- Channels ----------------------------------------------------------------------------------

fn entry_value(e: &ChannelSurveyEntry, item: i32) -> f64 {
    match item {
        SHIMMER_NEUROLYNQ_CHANNEL_FREQUENCY_MHZ => f64::from(e.frequency_mhz),
        SHIMMER_NEUROLYNQ_CHANNEL_SCAN_INDEX => e.scan_index as f64,
        SHIMMER_NEUROLYNQ_CHANNEL_RSSI_DBM => or_nan(e.rssi_dbm),
        SHIMMER_NEUROLYNQ_CHANNEL_RSSI_RAW => or_nan(e.rssi_raw),
        SHIMMER_NEUROLYNQ_CHANNEL_OCCUPIED_DBM => or_nan(e.occupied_dbm),
        i if (SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM
            ..SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM + 5)
            .contains(&i) =>
        {
            let k = (i - SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM) as usize;
            or_nan(e.neighbourhood_dbm.get(k).copied().flatten())
        }
        _ => f64::NAN,
    }
}

/// A SHIMMER_NEUROLYNQ_CHANNEL_ item of how the spectrum rates a channel; NaN for a reading not
/// there, a channel outside 11 to 26, or another item.
///
/// # Safety
/// `spectrum` must point at 86 readable doubles.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_channel_value(
    spectrum: *const f64,
    channel: u32,
    item: i32,
) -> f64 {
    let Some(s) = self::spectrum(spectrum) else {
        return f64::NAN;
    };
    survey_channels(&s)
        .iter()
        .find(|e| u32::from(e.channel) == channel)
        .map_or(f64::NAN, |e| entry_value(e, item))
}

/// The channel at `place` (from 0) in the ranking of those `allowed` allows, quietest first; -1
/// past its end, or for a metric that is not a SHIMMER_NEUROLYNQ_CHANNEL_METRIC_.
///
/// # Safety
/// `spectrum` must point at 86 readable doubles.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_channel_ranked(
    spectrum: *const f64,
    allowed: u32,
    metric: i32,
    place: u32,
) -> i32 {
    let (Some(s), Some(selection)) = (self::spectrum(spectrum), selection(allowed, metric)) else {
        return -1;
    };
    rank_channels(&s, &selection)
        .get(place as usize)
        .map_or(-1, |e| i32::from(e.channel))
}

/// 1 if the spectrum rates any channel by `metric`, 0 if none (no real reading came back); -1 for
/// another metric.
///
/// # Safety
/// `spectrum` must point at 86 readable doubles.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_channel_rated(
    spectrum: *const f64,
    metric: i32,
) -> i32 {
    match (self::spectrum(spectrum), ChannelMetric::of_code(metric)) {
        (Some(s), Some(metric)) => i32::from(is_any_channel_rated(&s, metric)),
        _ => -1,
    }
}

/// The channel the Span at `span` (from 0) gets when Spans pick in turn, each the next of the
/// ranking: -1 once it runs out (from span 16 at the latest, as there are 16 channels), for every
/// Span when the spectrum rates no channel, and for a metric that is not a
/// SHIMMER_NEUROLYNQ_CHANNEL_METRIC_. Span 0's is the quietest channel.
///
/// # Safety
/// `spectrum` must point at 86 readable doubles.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_channel_assigned(
    spectrum: *const f64,
    allowed: u32,
    metric: i32,
    span: u32,
) -> i32 {
    let (Some(s), Some(selection)) = (self::spectrum(spectrum), selection(allowed, metric)) else {
        return -1;
    };
    // Past the channels, before a ranking that long is made.
    let channels = usize::from(CHANNEL_MAX - CHANNEL_MIN + 1);
    let Some(span) = usize::try_from(span).ok().filter(|&s| s < channels) else {
        return -1;
    };
    assign_channels(&s, span + 1, &selection)
        .pop()
        .flatten()
        .map_or(-1, |e| i32::from(e.channel))
}

// --- The survey --------------------------------------------------------------------------------

/// Sweeps gathered for a survey (`SpectrumAccumulator`).
pub struct ShimmerNeuroLynqSpectrumSurvey {
    survey: SpectrumAccumulator,
    values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerNeuroLynqSpectrumSurvey {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A survey that completes after more than `samples_to_get` sweeps and reduces each frequency to
/// its `percentile`: SHIMMER_NEUROLYNQ_SURVEY_SAMPLES_TO_GET and
/// SHIMMER_NEUROLYNQ_SURVEY_PERCENTILE for the application's. Null for a percentile not above 0 and
/// at most 100, NaN included.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_spectrum_survey_new(
    samples_to_get: u32,
    percentile: f64,
) -> *mut ShimmerNeuroLynqSpectrumSurvey {
    if !is_percentile(percentile) {
        return std::ptr::null_mut();
    }
    Box::into_raw(Box::new(ShimmerNeuroLynqSpectrumSurvey {
        survey: SpectrumAccumulator::new(samples_to_get, percentile),
        values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety `s` must come from `shimmer_host_core_neurolynq_spectrum_survey_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_spectrum_survey_free(
    s: *mut ShimmerNeuroLynqSpectrumSurvey,
) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// One sweep: a NEUROLYNQ_SPECTRUM event's 86 values.
///
/// # Safety
/// `spectrum` must point at 86 readable doubles.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_spectrum_survey_add(
    s: *mut ShimmerNeuroLynqSpectrumSurvey,
    spectrum: *const f64,
) -> i32 {
    let Some(sweep) = self::spectrum(spectrum) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| match s.survey.add(&sweep) {
        Ok(()) => SHIMMER_OK,
        Err(_) => SHIMMER_ERROR_ARGUMENT,
    })
}

/// The sweeps added so far.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_spectrum_survey_sweeps(
    s: *mut ShimmerNeuroLynqSpectrumSurvey,
) -> u32 {
    with(s, 0, |s| s.survey.sweeps())
}

/// 1 once there are more than `samples_to_get` sweeps, else 0.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_spectrum_survey_complete(
    s: *mut ShimmerNeuroLynqSpectrumSurvey,
) -> i32 {
    with(s, 0, |s| i32::from(s.survey.is_complete()))
}

/// How far along it is, 0 to 1.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_spectrum_survey_progress(
    s: *mut ShimmerNeuroLynqSpectrumSurvey,
) -> f64 {
    with(s, f64::NAN, |s| s.survey.progress())
}

/// Each frequency reduced to its percentile: 86 dBm, NaN for one read in fewer than half the
/// sweeps, which every `neurolynq_channel_` and `neurolynq_trial_plan_plan` take; null, with a
/// count of 0, before the first sweep. Valid until the next call on the handle.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_spectrum_survey_reduce(
    s: *mut ShimmerNeuroLynqSpectrumSurvey,
    count: *mut u32,
) -> *const f64 {
    if count.is_null() {
        return ptr::null();
    }
    *count = 0;
    with(s, ptr::null(), |s| match s.survey.reduce() {
        Ok(reduced) => {
            s.values = reduced.dbm_points().iter().map(|&p| or_nan(p)).collect();
            *count = s.values.len() as u32;
            s.values.as_ptr()
        }
        Err(_) => ptr::null(),
    })
}

// --- The trial plan ----------------------------------------------------------------------------

/// A trial's plan: its options, then the plan `neurolynq_trial_plan_pair` or
///   `neurolynq_trial_plan_plan` made.
pub struct ShimmerNeuroLynqTrialPlan {
    options: PairingOptions,
    /// Each Span's channel, and whether it got one.
    spans: Vec<(u8, bool)>,
    plan: Option<PairingPlan>,
    node_count: usize,
    texts: Vec<Option<CString>>,
    poisoned: bool,
}

impl Handle for ShimmerNeuroLynqTrialPlan {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerNeuroLynqTrialPlan {
    fn keep(&mut self, spans: Vec<(u8, bool)>, plan: PairingPlan, node_count: usize) {
        let mut texts = vec![None; node_count];
        for u in &plan.unpaired {
            texts[u.node] = Some(c_string(&u.text));
        }
        self.texts = texts;
        self.spans = spans;
        self.plan = Some(plan);
        self.node_count = node_count;
    }
}

/// A plan with the application's options: a window of 131 ticks, 5 Hz polling, no trial limit,
/// no address in use.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_trial_plan_new() -> *mut ShimmerNeuroLynqTrialPlan {
    Box::into_raw(Box::new(ShimmerNeuroLynqTrialPlan {
        options: PairingOptions::default(),
        spans: Vec::new(),
        plan: None,
        node_count: 0,
        texts: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety `p` must come from `shimmer_host_core_neurolynq_trial_plan_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_trial_plan_free(
    p: *mut ShimmerNeuroLynqTrialPlan,
) {
    if !p.is_null() {
        drop(Box::from_raw(p));
    }
}

/// Sets a SHIMMER_NEUROLYNQ_TRIAL_ option for the plans made after: WINDOW_TICKS a whole 1 to
/// 65535, SAMPLING_HZ a rate above 0, MAX_NODES a whole limit of 0 or more, or -1 for none (a limit
/// of N admits N + 1). Another value, or another option, is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_trial_plan_set(
    p: *mut ShimmerNeuroLynqTrialPlan,
    option: i32,
    value: f64,
) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let whole = value.is_finite() && value.fract() == 0.0;
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        match option {
            SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS if whole && (1.0..=65535.0).contains(&value) => {
                p.options.window_ticks = value as u16
            }
            SHIMMER_NEUROLYNQ_TRIAL_SAMPLING_HZ if value.is_finite() && value > 0.0 => {
                p.options.sampling_hz = value
            }
            SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES if value == -1.0 => {
                p.options.max_nodes_in_trial = None
            }
            SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES
                if whole && (0.0..=f64::from(u32::MAX)).contains(&value) =>
            {
                p.options.max_nodes_in_trial = Some(value as u32)
            }
            _ => return SHIMMER_ERROR_ARGUMENT,
        }
        SHIMMER_OK
    })
}

/// An address already in use on a channel, for the plans made after: a trial already part
/// assigned. A channel over 255 or an address over 0xFFFF is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_trial_plan_add_id_in_use(
    p: *mut ShimmerNeuroLynqTrialPlan,
    channel: u32,
    id: u32,
) -> i32 {
    let (Ok(channel), Some(id)) = (u8::try_from(channel), address(id)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        p.options.ids_in_use.entry(channel).or_default().insert(id);
        SHIMMER_OK
    })
}

/// The most nodes or Spans a plan takes: a plan has an entry for each, so a count near `u32::MAX`
/// would be billions of them.
const PLAN_COUNT_MAX: u32 = 0xFFFF;

/// Deals `nodes` nodes across Spans on these channels, one byte each, in order (`plan_pairing`).
/// More than 65535 nodes is SHIMMER_ERROR_ARGUMENT.
///
/// # Safety
/// `channels` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_trial_plan_pair(
    p: *mut ShimmerNeuroLynqTrialPlan,
    channels: *const u8,
    len: u32,
    nodes: u32,
) -> i32 {
    let Some(channels) = bytes(channels, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if p.is_null() || nodes > PLAN_COUNT_MAX {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let plan = plan_pairing(nodes as usize, channels, &p.options);
        let spans = channels.iter().map(|&channel| (channel, true)).collect();
        p.keep(spans, plan, nodes as usize);
        SHIMMER_OK
    })
}

/// A trial's start, whole (`plan_trial`): each of `spans` Spans given a channel from the spectrum,
/// the allowed channels ranked by `metric`, then `nodes` nodes dealt across those that got one. A
/// metric that is not a SHIMMER_NEUROLYNQ_CHANNEL_METRIC_, or more than 65535 Spans or nodes, is
/// SHIMMER_ERROR_ARGUMENT.
///
/// # Safety
/// `spectrum` must point at 86 readable doubles.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_trial_plan_plan(
    p: *mut ShimmerNeuroLynqTrialPlan,
    spectrum: *const f64,
    allowed: u32,
    metric: i32,
    spans: u32,
    nodes: u32,
) -> i32 {
    let (Some(s), Some(selection)) = (self::spectrum(spectrum), selection(allowed, metric)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if p.is_null() || spans > PLAN_COUNT_MAX || nodes > PLAN_COUNT_MAX {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let trial = plan_trial(&s, spans as usize, nodes as usize, &selection, &p.options);
        let spans = trial
            .spans
            .iter()
            .map(|s| (s.channel, s.survey.is_some()))
            .collect();
        p.keep(spans, trial.pairing, nodes as usize);
        SHIMMER_OK
    })
}

/// A SHIMMER_NEUROLYNQ_TRIAL_ item of the last plan: MAX_NODES_PER_SPAN, PLAN_WINDOW_MS,
/// SWEEP_DURATION_MS (the slowest Span's), SPAN_COUNT, NODE_COUNT, PAIRED_COUNT; NaN before a plan,
/// or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_trial_plan_value(
    p: *mut ShimmerNeuroLynqTrialPlan,
    item: i32,
) -> f64 {
    with(p, f64::NAN, |p| {
        let Some(plan) = &p.plan else {
            return f64::NAN;
        };
        match item {
            SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES_PER_SPAN => f64::from(plan.max_nodes_per_span),
            SHIMMER_NEUROLYNQ_TRIAL_PLAN_WINDOW_MS => plan.window_ms,
            SHIMMER_NEUROLYNQ_TRIAL_SWEEP_DURATION_MS => plan.sweep_duration_ms,
            SHIMMER_NEUROLYNQ_TRIAL_SPAN_COUNT => p.spans.len() as f64,
            SHIMMER_NEUROLYNQ_TRIAL_NODE_COUNT => p.node_count as f64,
            SHIMMER_NEUROLYNQ_TRIAL_PAIRED_COUNT => plan.paired.len() as f64,
            _ => f64::NAN,
        }
    })
}

/// A Span of the last plan, from 0: CHANNEL (11 for a Span `neurolynq_trial_plan_plan` gave none)
/// or PLACED (1 if it got a channel, 0 if not; `neurolynq_trial_plan_pair`'s Spans are all placed).
/// -1 for a Span or an item not there.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_trial_plan_span(
    p: *mut ShimmerNeuroLynqTrialPlan,
    span: u32,
    item: i32,
) -> i32 {
    with(p, -1, |p| {
        let Some(&(channel, placed)) = p.spans.get(span as usize) else {
            return -1;
        };
        match item {
            SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL => i32::from(channel),
            SHIMMER_NEUROLYNQ_TRIAL_SPAN_PLACED => i32::from(placed),
            _ => -1,
        }
    })
}

/// A node of the last plan, from 0, in the order given: SPAN (from 0), CHANNEL, RADIO_ADDRESS,
/// SLOT_INDEX and SLOT_OFFSET_MS for a node placed, NaN for one not; UNPAIRED_REASON
/// (SHIMMER_NEUROLYNQ_UNPAIRED_) for a node not placed, NaN for one placed. NaN for a node or an
/// item not there.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_trial_plan_node(
    p: *mut ShimmerNeuroLynqTrialPlan,
    node: u32,
    item: i32,
) -> f64 {
    with(p, f64::NAN, |p| {
        let Some(plan) = &p.plan else {
            return f64::NAN;
        };
        let node = node as usize;
        if let Some(n) = plan.paired.iter().find(|n| n.node == node) {
            return match item {
                SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN => n.span as f64,
                SHIMMER_NEUROLYNQ_TRIAL_NODE_CHANNEL => f64::from(n.channel),
                SHIMMER_NEUROLYNQ_TRIAL_NODE_RADIO_ADDRESS => f64::from(n.radio_address),
                SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_INDEX => f64::from(n.slot_index),
                SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_OFFSET_MS => n.slot_offset_ms,
                _ => f64::NAN,
            };
        }
        match plan.unpaired.iter().find(|u| u.node == node) {
            Some(u) if item == SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON => {
                u.reason as i32 as f64
            }
            _ => f64::NAN,
        }
    })
}

/// Why a node of the last plan was not placed, for a person to read; null for a node placed, or
/// not there. Valid until the next plan.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_trial_plan_node_text(
    p: *mut ShimmerNeuroLynqTrialPlan,
    node: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        p.texts
            .get(node as usize)
            .and_then(|t| t.as_ref())
            .map_or(ptr::null(), |t| t.as_ptr())
    })
}
