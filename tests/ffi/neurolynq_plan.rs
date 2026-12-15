//! A NeuroLynQ trial's plan and a serial port's probe through the C ABI (ABI 42), called as a C
//! host would: each answer the same as the library's own (`tests/neurolynq/plan.rs`,
//! `tests/neurolynq/probe.rs`), to the last bit; the codes the header gives are the library's; and
//! every function the header declares for them is the library's.

use std::collections::BTreeSet;
use std::ffi::CStr;
use std::fs;
use std::ptr;

use shimmer_host_core::ffi::*;
use shimmer_host_core::neurolynq::channels::{
    assign_channels, is_any_channel_rated, rank_channels, survey_channels, ChannelMetric,
    ChannelSelection, Spectrum, SpectrumAccumulator,
};
use shimmer_host_core::neurolynq::pairing::{plan_trial, PairingOptions};
use shimmer_host_core::neurolynq::probe::{ver_request, ProbeRole};
use shimmer_host_core::neurolynq::radio::{window_ms_from_ticks, SPECTRUM_POINTS};
use shimmer_host_core::neurolynq::slots::{infer_window_ms, SlotObservation};
use shimmer_host_core::verisense::message::{encode, read_status};

fn repo(path: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn header() -> String {
    fs::read_to_string(repo("include/shimmer_host_core.h")).unwrap()
}

fn unhex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect()
}

/// The 201 sweeps of `tests/data/neurolynq_channel_survey.txt`.
fn sweeps() -> Vec<Spectrum> {
    fs::read_to_string(repo("tests/data/neurolynq_channel_survey.txt"))
        .unwrap()
        .lines()
        .filter_map(|l| l.strip_prefix("sweep "))
        .map(|hex| Spectrum::from_payload(&unhex(hex)).unwrap())
        .collect()
}

/// A spectrum as it crosses the C ABI: 86 dBm, NaN for none.
fn doubles(s: &Spectrum) -> Vec<f64> {
    s.dbm_points()
        .iter()
        .map(|p| p.unwrap_or(f64::NAN))
        .collect()
}

fn same(a: f64, b: Option<f64>) -> bool {
    match b {
        Some(b) => a.to_bits() == b.to_bits(),
        None => a.is_nan(),
    }
}

unsafe fn values(p: *const f64, count: u32) -> Vec<f64> {
    if p.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(p, count as usize).to_vec()
}

unsafe fn text(p: *const std::ffi::c_char) -> Option<String> {
    (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
}

fn mask(channels: &[u8]) -> u32 {
    channels.iter().fold(0, |m, c| m | (1 << c))
}

// --- Slots -------------------------------------------------------------------------------------

#[test]
fn the_slot_calls_answer_as_the_library_does() {
    assert_eq!(shimmer_host_core_neurolynq_slot_index(0x0001), 0);
    assert_eq!(shimmer_host_core_neurolynq_slot_index(0x0103), 2);
    assert_eq!(shimmer_host_core_neurolynq_slot_index(0x0000), -1);
    assert_eq!(shimmer_host_core_neurolynq_slot_index(0x1_0001), -1);
    assert_eq!(shimmer_host_core_neurolynq_addresses_collide(3, 0x0103), 1);
    assert_eq!(shimmer_host_core_neurolynq_addresses_collide(1, 2), 0);
    assert_eq!(
        shimmer_host_core_neurolynq_addresses_collide(1, 0x1_0000),
        -1
    );
    assert_eq!(
        shimmer_host_core_neurolynq_window_ms(131).to_bits(),
        window_ms_from_ticks(131).to_bits()
    );
    assert!(shimmer_host_core_neurolynq_window_ms(65536).is_nan());
    assert_eq!(shimmer_host_core_neurolynq_window_ticks(4.0), 131);
    assert_eq!(shimmer_host_core_neurolynq_window_ticks(25.0), 819);
    assert_eq!(shimmer_host_core_neurolynq_window_ticks(f64::NAN), 0);
    assert_eq!(shimmer_host_core_neurolynq_window_ticks(1e9), 65535);
    let w = window_ms_from_ticks(131);
    assert_eq!(shimmer_host_core_neurolynq_slot_offset_ms(4, w), 3.0 * w);
    assert!(shimmer_host_core_neurolynq_slot_offset_ms(0, w).is_nan());
    let addresses = [0x00, 0x01, 0x00, 0x02, 0x00, 0x05];
    unsafe {
        assert_eq!(
            shimmer_host_core_neurolynq_sweep_duration_ms(addresses.as_ptr(), 6, 4.0),
            20.0
        );
        assert!(shimmer_host_core_neurolynq_sweep_duration_ms(addresses.as_ptr(), 5, 4.0).is_nan());
        assert_eq!(
            shimmer_host_core_neurolynq_sweep_duration_ms(ptr::null(), 0, 4.0),
            0.0
        );
        assert!(shimmer_host_core_neurolynq_sweep_duration_ms(ptr::null(), 2, 4.0).is_nan());
    }
    assert_eq!(shimmer_host_core_neurolynq_max_nodes_per_span(5.0, 4.0), 50);
    assert_eq!(shimmer_host_core_neurolynq_max_nodes_per_span(5.0, 25.0), 8);
    assert_eq!(shimmer_host_core_neurolynq_max_nodes_per_span(0.0, 4.0), 0);
}

#[test]
fn the_slot_fit_is_the_librarys() {
    let offsets = [
        (3.548, 7.527),
        (3.758, 7.67),
        (3.256, 7.259),
        (3.922, 7.912),
    ];
    let observations: Vec<SlotObservation> = offsets
        .iter()
        .flat_map(|&(a, b)| {
            [
                SlotObservation {
                    address: 1,
                    offset_ms: a,
                },
                SlotObservation {
                    address: 2,
                    offset_ms: b,
                },
            ]
        })
        .collect();
    let expected = infer_window_ms(&observations).unwrap();
    let f = shimmer_host_core_neurolynq_slot_fit_new();
    let mut count = 99u32;
    unsafe {
        assert!(shimmer_host_core_neurolynq_slot_fit_values(f, &mut count).is_null());
        assert_eq!(count, 0);
        assert_eq!(
            shimmer_host_core_neurolynq_slot_fit_add(f, 1, 3.548),
            SHIMMER_OK
        );
        assert!(shimmer_host_core_neurolynq_slot_fit_values(f, &mut count).is_null());
        for o in &observations[1..] {
            assert_eq!(
                shimmer_host_core_neurolynq_slot_fit_add(f, u32::from(o.address), o.offset_ms),
                SHIMMER_OK
            );
        }
        assert_eq!(
            shimmer_host_core_neurolynq_slot_fit_add(f, 0x1_0000, 1.0),
            SHIMMER_ERROR_ARGUMENT
        );
        let fit = values(
            shimmer_host_core_neurolynq_slot_fit_values(f, &mut count),
            count,
        );
        let want = [
            expected.window_ms,
            expected.intercept_ms,
            expected.slots as f64,
            expected.residual_ms,
        ];
        assert_eq!(
            fit.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            want.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        shimmer_host_core_neurolynq_slot_fit_free(f);
        shimmer_host_core_neurolynq_slot_fit_free(ptr::null_mut());
        assert_eq!(
            shimmer_host_core_neurolynq_slot_fit_add(ptr::null_mut(), 1, 1.0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_neurolynq_slot_fit_values(ptr::null_mut(), &mut count).is_null());
    }
}

// --- Channels and the survey -------------------------------------------------------------------

/// The survey through the C ABI, and through the library: the same reduction, bit for bit.
fn reduced_both_ways() -> (Vec<f64>, Spectrum) {
    let sweeps = sweeps();
    let mut library = SpectrumAccumulator::default();
    let s = shimmer_host_core_neurolynq_spectrum_survey_new(
        SHIMMER_NEUROLYNQ_SURVEY_SAMPLES_TO_GET,
        f64::from(SHIMMER_NEUROLYNQ_SURVEY_PERCENTILE),
    );
    for (i, sweep) in sweeps.iter().enumerate() {
        library.add(sweep).unwrap();
        let d = doubles(sweep);
        unsafe {
            assert_eq!(
                shimmer_host_core_neurolynq_spectrum_survey_add(s, d.as_ptr()),
                SHIMMER_OK
            );
        }
        assert_eq!(
            shimmer_host_core_neurolynq_spectrum_survey_sweeps(s),
            i as u32 + 1
        );
        assert_eq!(
            shimmer_host_core_neurolynq_spectrum_survey_complete(s),
            i32::from(library.is_complete())
        );
        assert_eq!(
            shimmer_host_core_neurolynq_spectrum_survey_progress(s).to_bits(),
            library.progress().to_bits()
        );
    }
    let mut count = 0u32;
    let reduced = unsafe {
        values(
            shimmer_host_core_neurolynq_spectrum_survey_reduce(s, &mut count),
            count,
        )
    };
    unsafe { shimmer_host_core_neurolynq_spectrum_survey_free(s) };
    (reduced, library.reduce().unwrap())
}

#[test]
fn the_survey_reduces_as_the_library_does() {
    let (reduced, library) = reduced_both_ways();
    assert_eq!(reduced.len(), SPECTRUM_POINTS);
    for (i, &v) in reduced.iter().enumerate() {
        assert!(
            same(v, library.dbm(i)),
            "point {i}: {v} {:?}",
            library.dbm(i)
        );
    }
}

/// A percentile outside 0 to 100, or NaN, makes no survey.
#[test]
fn a_survey_of_a_percentile_outside_0_to_100_is_not_made() {
    for p in [f64::NAN, 0.0, -1.0, 100.5, f64::INFINITY] {
        assert!(
            shimmer_host_core_neurolynq_spectrum_survey_new(200, p).is_null(),
            "{p}"
        );
    }
    let s = shimmer_host_core_neurolynq_spectrum_survey_new(200, 100.0);
    assert!(!s.is_null());
    unsafe { shimmer_host_core_neurolynq_spectrum_survey_free(s) };
}

#[test]
fn a_survey_completes_after_its_threshold_and_reduces_nothing_before_a_sweep() {
    let s = shimmer_host_core_neurolynq_spectrum_survey_new(3, 99.0);
    let mut count = 7u32;
    unsafe {
        assert!(shimmer_host_core_neurolynq_spectrum_survey_reduce(s, &mut count).is_null());
        assert_eq!(count, 0);
        let flat = vec![-95.0; SPECTRUM_POINTS];
        for _ in 0..3 {
            shimmer_host_core_neurolynq_spectrum_survey_add(s, flat.as_ptr());
        }
        assert_eq!(shimmer_host_core_neurolynq_spectrum_survey_complete(s), 0);
        shimmer_host_core_neurolynq_spectrum_survey_add(s, flat.as_ptr());
        assert_eq!(shimmer_host_core_neurolynq_spectrum_survey_complete(s), 1);
        assert_eq!(shimmer_host_core_neurolynq_spectrum_survey_progress(s), 1.0);
        assert_eq!(
            shimmer_host_core_neurolynq_spectrum_survey_add(s, ptr::null()),
            SHIMMER_ERROR_ARGUMENT
        );
        shimmer_host_core_neurolynq_spectrum_survey_free(s);
        assert_eq!(
            shimmer_host_core_neurolynq_spectrum_survey_add(ptr::null_mut(), flat.as_ptr()),
            SHIMMER_ERROR_ARGUMENT
        );
    }
    assert_eq!(
        shimmer_host_core_neurolynq_spectrum_survey_sweeps(ptr::null_mut()),
        0
    );
    assert_eq!(
        shimmer_host_core_neurolynq_spectrum_survey_complete(ptr::null_mut()),
        0
    );
    assert!(shimmer_host_core_neurolynq_spectrum_survey_progress(ptr::null_mut()).is_nan());
}

#[test]
fn every_channel_value_is_the_librarys() {
    let (reduced, library) = reduced_both_ways();
    let first = sweeps().remove(0);
    for (d, s) in [(reduced, library), (doubles(&first), first)] {
        let survey = survey_channels(&s);
        for e in &survey {
            let value = |item| unsafe {
                shimmer_host_core_neurolynq_channel_value(d.as_ptr(), u32::from(e.channel), item)
            };
            assert_eq!(
                value(SHIMMER_NEUROLYNQ_CHANNEL_FREQUENCY_MHZ),
                f64::from(e.frequency_mhz)
            );
            assert_eq!(
                value(SHIMMER_NEUROLYNQ_CHANNEL_SCAN_INDEX),
                e.scan_index as f64
            );
            assert!(same(value(SHIMMER_NEUROLYNQ_CHANNEL_RSSI_DBM), e.rssi_dbm));
            assert!(same(
                value(SHIMMER_NEUROLYNQ_CHANNEL_OCCUPIED_DBM),
                e.occupied_dbm
            ));
            // The raw reading is the dBm less the offset.
            assert!(same(
                value(SHIMMER_NEUROLYNQ_CHANNEL_RSSI_RAW),
                e.rssi_dbm.map(|d| d + 45.0)
            ));
            for k in 0..5 {
                assert!(same(
                    value(SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM + k),
                    e.neighbourhood_dbm[k as usize]
                ));
            }
            assert!(value(SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM + 5).is_nan());
        }
        unsafe {
            assert!(shimmer_host_core_neurolynq_channel_value(d.as_ptr(), 10, 0).is_nan());
            assert!(shimmer_host_core_neurolynq_channel_value(d.as_ptr(), 27, 0).is_nan());
            assert!(shimmer_host_core_neurolynq_channel_value(ptr::null(), 11, 0).is_nan());
        }
    }
}

#[test]
fn the_ranking_and_the_assignment_are_the_librarys() {
    let (reduced, library) = reduced_both_ways();
    let selections = [
        (SHIMMER_NEUROLYNQ_CHANNELS_ALL, ChannelSelection::default()),
        (
            SHIMMER_NEUROLYNQ_CHANNELS_ALL,
            ChannelSelection {
                allowed: None,
                metric: ChannelMetric::Centre,
            },
        ),
        (
            mask(&[21, 22, 25]),
            ChannelSelection {
                allowed: Some(vec![21, 22, 25]),
                metric: ChannelMetric::Occupied,
            },
        ),
        (
            0,
            ChannelSelection {
                allowed: Some(vec![]),
                metric: ChannelMetric::Occupied,
            },
        ),
    ];
    for (allowed, selection) in &selections {
        let metric = selection.metric as i32;
        let ranked: Vec<i32> = (0..17)
            .map(|place| unsafe {
                shimmer_host_core_neurolynq_channel_ranked(
                    reduced.as_ptr(),
                    *allowed,
                    metric,
                    place,
                )
            })
            .take_while(|&c| c >= 0)
            .collect();
        let want: Vec<i32> = rank_channels(&library, selection)
            .iter()
            .map(|e| i32::from(e.channel))
            .collect();
        assert_eq!(ranked, want);
        let assigned: Vec<i32> = (0..4)
            .map(|span| unsafe {
                shimmer_host_core_neurolynq_channel_assigned(
                    reduced.as_ptr(),
                    *allowed,
                    metric,
                    span,
                )
            })
            .collect();
        let want: Vec<i32> = assign_channels(&library, 4, selection)
            .iter()
            .map(|e| e.as_ref().map_or(-1, |e| i32::from(e.channel)))
            .collect();
        assert_eq!(assigned, want);
    }
    unsafe {
        assert_eq!(
            shimmer_host_core_neurolynq_channel_rated(
                reduced.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNEL_METRIC_OCCUPIED
            ),
            i32::from(is_any_channel_rated(&library, ChannelMetric::Occupied))
        );
        assert_eq!(
            shimmer_host_core_neurolynq_channel_rated(reduced.as_ptr(), 2),
            -1
        );
        assert_eq!(
            shimmer_host_core_neurolynq_channel_ranked(
                reduced.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                2,
                0
            ),
            -1
        );
        // Channel 19 was the quietest in that room.
        assert_eq!(
            shimmer_host_core_neurolynq_channel_assigned(
                reduced.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                0,
                0
            ),
            19
        );
        let none = vec![f64::NAN; SPECTRUM_POINTS];
        assert_eq!(
            shimmer_host_core_neurolynq_channel_rated(none.as_ptr(), 0),
            0
        );
        assert_eq!(
            shimmer_host_core_neurolynq_channel_assigned(
                none.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                0,
                0
            ),
            -1
        );
        assert_eq!(
            shimmer_host_core_neurolynq_channel_ranked(
                none.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                0,
                0
            ),
            15
        );
    }
}

/// A Span past the 16 channels gets none, at once: no ranking as long as the Span's number is
/// made, and no sum that overflows a 32-bit `usize`, as in WebAssembly.
#[test]
fn a_span_past_the_sixteen_channels_is_assigned_none() {
    let flat = vec![-95.0; SPECTRUM_POINTS];
    unsafe {
        // Span 15 still gets the last of the 16.
        assert!(
            shimmer_host_core_neurolynq_channel_assigned(
                flat.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                0,
                15
            ) >= 11
        );
        for span in [16, 1000, u32::MAX] {
            assert_eq!(
                shimmer_host_core_neurolynq_channel_assigned(
                    flat.as_ptr(),
                    SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                    0,
                    span
                ),
                -1,
                "{span}"
            );
        }
    }
}

// --- The trial plan ----------------------------------------------------------------------------

fn node(p: *mut ShimmerNeuroLynqTrialPlan, n: u32, item: i32) -> f64 {
    shimmer_host_core_neurolynq_trial_plan_node(p, n, item)
}

/// More than 65535 nodes or Spans is refused before a plan that size is made: at `u32::MAX` it
/// would be billions of entries.
#[test]
fn a_plan_of_more_than_65535_nodes_or_spans_is_refused() {
    let p = shimmer_host_core_neurolynq_trial_plan_new();
    let channels = [11u8];
    let flat = vec![-95.0; SPECTRUM_POINTS];
    unsafe {
        for n in [65536, u32::MAX] {
            assert_eq!(
                shimmer_host_core_neurolynq_trial_plan_pair(p, channels.as_ptr(), 1, n),
                SHIMMER_ERROR_ARGUMENT
            );
            assert_eq!(
                shimmer_host_core_neurolynq_trial_plan_plan(
                    p,
                    flat.as_ptr(),
                    SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                    0,
                    n,
                    1
                ),
                SHIMMER_ERROR_ARGUMENT
            );
            assert_eq!(
                shimmer_host_core_neurolynq_trial_plan_plan(
                    p,
                    flat.as_ptr(),
                    SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                    0,
                    1,
                    n
                ),
                SHIMMER_ERROR_ARGUMENT
            );
        }
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_pair(p, channels.as_ptr(), 1, 65535),
            SHIMMER_OK
        );
        shimmer_host_core_neurolynq_trial_plan_free(p);
    }
}

#[test]
fn a_plan_deals_and_numbers_as_the_library_does() {
    let p = shimmer_host_core_neurolynq_trial_plan_new();
    assert!(shimmer_host_core_neurolynq_trial_plan_value(
        p,
        SHIMMER_NEUROLYNQ_TRIAL_PLAN_WINDOW_MS
    )
    .is_nan());
    let channels = [11u8, 12, 13];
    unsafe {
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_pair(p, channels.as_ptr(), 3, 6),
            SHIMMER_OK
        );
    }
    let spans: Vec<f64> = (0..6)
        .map(|n| node(p, n, SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN))
        .collect();
    assert_eq!(spans, vec![0.0, 1.0, 2.0, 0.0, 1.0, 2.0]);
    let addresses: Vec<f64> = (0..6)
        .map(|n| node(p, n, SHIMMER_NEUROLYNQ_TRIAL_NODE_RADIO_ADDRESS))
        .collect();
    assert_eq!(addresses, vec![1.0, 1.0, 1.0, 2.0, 2.0, 2.0]);
    let w = window_ms_from_ticks(131);
    assert_eq!(node(p, 3, SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_INDEX), 1.0);
    assert_eq!(node(p, 3, SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_OFFSET_MS), w);
    assert_eq!(node(p, 4, SHIMMER_NEUROLYNQ_TRIAL_NODE_CHANNEL), 12.0);
    assert!(node(p, 4, SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON).is_nan());
    assert!(node(p, 6, SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN).is_nan());
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_value(p, SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES_PER_SPAN),
        50.0
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_value(p, SHIMMER_NEUROLYNQ_TRIAL_PLAN_WINDOW_MS),
        w
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_value(p, SHIMMER_NEUROLYNQ_TRIAL_SWEEP_DURATION_MS),
        2.0 * w
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_value(p, SHIMMER_NEUROLYNQ_TRIAL_SPAN_COUNT),
        3.0
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_value(p, SHIMMER_NEUROLYNQ_TRIAL_NODE_COUNT),
        6.0
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_value(p, SHIMMER_NEUROLYNQ_TRIAL_PAIRED_COUNT),
        6.0
    );
    assert!(shimmer_host_core_neurolynq_trial_plan_value(p, 6).is_nan());
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_span(p, 1, SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL),
        12
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_span(p, 1, SHIMMER_NEUROLYNQ_TRIAL_SPAN_PLACED),
        1
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_span(p, 3, SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL),
        -1
    );
    assert!(unsafe { text(shimmer_host_core_neurolynq_trial_plan_node_text(p, 0)) }.is_none());

    // The legacy window holds 8 a Span.
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_set(p, SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS, 819.0),
        SHIMMER_OK
    );
    unsafe {
        shimmer_host_core_neurolynq_trial_plan_pair(p, channels.as_ptr(), 1, 10);
        assert_eq!(
            text(shimmer_host_core_neurolynq_trial_plan_node_text(p, 8)).as_deref(),
            Some("every Span is full (8 nodes each)")
        );
    }
    assert_eq!(
        node(p, 8, SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON),
        f64::from(SHIMMER_NEUROLYNQ_UNPAIRED_SPANS_FULL)
    );
    assert!(node(p, 8, SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN).is_nan());

    // A trial limit of 4 admits 5; -1 lifts it.
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_set(p, SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS, 131.0),
        SHIMMER_OK
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_set(p, SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES, 4.0),
        SHIMMER_OK
    );
    unsafe { shimmer_host_core_neurolynq_trial_plan_pair(p, channels.as_ptr(), 1, 10) };
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_value(p, SHIMMER_NEUROLYNQ_TRIAL_PAIRED_COUNT),
        5.0
    );
    assert_eq!(
        node(p, 5, SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON),
        f64::from(SHIMMER_NEUROLYNQ_UNPAIRED_TRIAL_LIMIT)
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_set(p, SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES, -1.0),
        SHIMMER_OK
    );

    // Addresses already in use make a Span look loaded.
    for id in 1..=3 {
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_add_id_in_use(p, 11, id),
            SHIMMER_OK
        );
    }
    unsafe { shimmer_host_core_neurolynq_trial_plan_pair(p, channels.as_ptr(), 2, 4) };
    let spans: Vec<f64> = (0..4)
        .map(|n| node(p, n, SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN))
        .collect();
    assert_eq!(spans, vec![1.0, 1.0, 1.0, 0.0]);
    assert_eq!(node(p, 3, SHIMMER_NEUROLYNQ_TRIAL_NODE_RADIO_ADDRESS), 4.0);

    // No Span at all.
    unsafe { shimmer_host_core_neurolynq_trial_plan_pair(p, ptr::null(), 0, 2) };
    assert_eq!(
        node(p, 1, SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON),
        f64::from(SHIMMER_NEUROLYNQ_UNPAIRED_NO_SPAN)
    );
    assert_eq!(
        unsafe { text(shimmer_host_core_neurolynq_trial_plan_node_text(p, 1)) }.as_deref(),
        Some("no Span in the trial")
    );

    // What a setting does not take.
    for (option, value) in [
        (SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS, 0.0),
        (SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS, 65536.0),
        (SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS, 131.5),
        (SHIMMER_NEUROLYNQ_TRIAL_SAMPLING_HZ, 0.0),
        (SHIMMER_NEUROLYNQ_TRIAL_SAMPLING_HZ, f64::NAN),
        (SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES, -2.0),
        (SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES, 1.5),
        (3, 1.0),
    ] {
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_set(p, option, value),
            SHIMMER_ERROR_ARGUMENT,
            "{option} {value}"
        );
    }
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_add_id_in_use(p, 256, 1),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_add_id_in_use(p, 11, 0x1_0000),
        SHIMMER_ERROR_ARGUMENT
    );
    unsafe { shimmer_host_core_neurolynq_trial_plan_free(p) };
}

#[test]
fn a_trial_over_the_survey_is_the_librarys() {
    let (reduced, library) = reduced_both_ways();
    let p = shimmer_host_core_neurolynq_trial_plan_new();
    unsafe {
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_plan(
                p,
                reduced.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                0,
                2,
                4
            ),
            SHIMMER_OK
        );
    }
    let want = plan_trial(
        &library,
        2,
        4,
        &ChannelSelection::default(),
        &PairingOptions::default(),
    );
    for (i, s) in want.spans.iter().enumerate() {
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_span(
                p,
                i as u32,
                SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL
            ),
            i32::from(s.channel)
        );
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_span(
                p,
                i as u32,
                SHIMMER_NEUROLYNQ_TRIAL_SPAN_PLACED
            ),
            1
        );
    }
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_span(p, 0, SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL),
        19
    );
    for n in &want.pairing.paired {
        assert_eq!(
            node(p, n.node as u32, SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN),
            n.span as f64
        );
        assert_eq!(
            node(p, n.node as u32, SHIMMER_NEUROLYNQ_TRIAL_NODE_RADIO_ADDRESS),
            f64::from(n.radio_address)
        );
    }
    // Only channel 19 allowed: the second Span is left without one, on 11, and takes no nodes.
    unsafe {
        shimmer_host_core_neurolynq_trial_plan_plan(p, reduced.as_ptr(), mask(&[19]), 0, 2, 2);
    }
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_span(p, 1, SHIMMER_NEUROLYNQ_TRIAL_SPAN_PLACED),
        0
    );
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_span(p, 1, SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL),
        11
    );
    let spans: BTreeSet<u64> = (0..2)
        .map(|n| node(p, n, SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN) as u64)
        .collect();
    assert_eq!(spans, BTreeSet::from([0]));
    unsafe {
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_plan(
                p,
                reduced.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                2,
                2,
                2
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_plan(
                p,
                ptr::null(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                0,
                2,
                2
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_neurolynq_trial_plan_plan(
                ptr::null_mut(),
                reduced.as_ptr(),
                SHIMMER_NEUROLYNQ_CHANNELS_ALL,
                0,
                2,
                2
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        shimmer_host_core_neurolynq_trial_plan_free(p);
        shimmer_host_core_neurolynq_trial_plan_free(ptr::null_mut());
    }
    assert!(shimmer_host_core_neurolynq_trial_plan_value(ptr::null_mut(), 0).is_nan());
    assert_eq!(
        shimmer_host_core_neurolynq_trial_plan_span(ptr::null_mut(), 0, 0),
        -1
    );
    assert!(shimmer_host_core_neurolynq_trial_plan_node(ptr::null_mut(), 0, 0).is_nan());
    assert!(shimmer_host_core_neurolynq_trial_plan_node_text(ptr::null_mut(), 0).is_null());
}

// --- The probe ---------------------------------------------------------------------------------

/// Every frame the probe has queued.
fn drain(p: *mut ShimmerNeuroLynqPortProbe) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let mut len = 0u32;
        let w = unsafe { shimmer_host_core_neurolynq_port_probe_next_write(p, &mut len) };
        if w.is_null() {
            return out;
        }
        out.push(unsafe { std::slice::from_raw_parts(w, len as usize) }.to_vec());
    }
}

fn step(p: *mut ShimmerNeuroLynqPortProbe, s: u32, item: i32) -> Option<String> {
    unsafe { text(shimmer_host_core_neurolynq_port_probe_step_text(p, s, item)) }
}

#[test]
fn a_span_behind_a_bridge_is_probed_as_the_library_probes_it() {
    let p = shimmer_host_core_neurolynq_port_probe_new(0x0403, 0x6010, 0, -1);
    assert_eq!(shimmer_host_core_neurolynq_port_probe_role(p), -1);
    assert_eq!(shimmer_host_core_neurolynq_port_probe_next_deadline(p), -1);
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_start(p, 1000),
        SHIMMER_OK
    );
    assert_eq!(drain(p), vec![ver_request()]);
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_next_deadline(p),
        1000 + i64::from(SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS)
    );
    let reply = unhex("24 02 09 01 03 07 0B 00 02 00 01 00 33 FD");
    let (a, b) = reply.split_at(4);
    unsafe {
        assert_eq!(
            shimmer_host_core_neurolynq_port_probe_receive(p, a.as_ptr(), 4, 1005),
            SHIMMER_OK
        );
        assert_eq!(shimmer_host_core_neurolynq_port_probe_role(p), -1);
        shimmer_host_core_neurolynq_port_probe_receive(p, b.as_ptr(), b.len() as u32, 1006);
    }
    assert!(drain(p).is_empty());
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_role(p),
        SHIMMER_NEUROLYNQ_PROBE_SPAN
    );
    assert_eq!(shimmer_host_core_neurolynq_port_probe_next_deadline(p), -1);
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_version(p, SHIMMER_DEVICE_HARDWARE_VERSION),
        7
    );
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_version(p, SHIMMER_DEVICE_FIRMWARE_IDENTIFIER),
        11
    );
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_version(p, SHIMMER_DEVICE_FIRMWARE_MAJOR),
        2
    );
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_version(p, SHIMMER_DEVICE_FIRMWARE_MINOR),
        1
    );
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_version(p, SHIMMER_DEVICE_FIRMWARE_INTERNAL),
        0
    );
    assert_eq!(shimmer_host_core_neurolynq_port_probe_version(p, 0), -1);
    assert_eq!(shimmer_host_core_neurolynq_port_probe_step_count(p), 1);
    assert_eq!(
        step(p, 0, SHIMMER_NEUROLYNQ_PROBE_STEP_SENT).as_deref(),
        Some("24 03 02 01 03 CA DC")
    );
    assert_eq!(
        step(p, 0, SHIMMER_NEUROLYNQ_PROBE_STEP_RECEIVED).as_deref(),
        Some("24 02 09 01 03 07 0B 00 02 00 01 00 33 FD")
    );
    assert_eq!(
        step(p, 0, SHIMMER_NEUROLYNQ_PROBE_STEP_NOTE).as_deref(),
        Some("DEVICE_VER 7 (Span), FW id 11")
    );
    assert_eq!(step(p, 0, 3), None);
    assert_eq!(step(p, 1, SHIMMER_NEUROLYNQ_PROBE_STEP_NOTE), None);
    unsafe { shimmer_host_core_neurolynq_port_probe_free(p) };
}

#[test]
fn a_verisense_that_answers_read_status_is_never_sent_a_dollar() {
    let p = shimmer_host_core_neurolynq_port_probe_new(0x1915, 0x520F, 0, 0);
    shimmer_host_core_neurolynq_port_probe_start(p, 0);
    let mut written = drain(p);
    assert_eq!(written, vec![read_status()]);
    let reply = encode(0x31, &[0; 8]);
    unsafe {
        shimmer_host_core_neurolynq_port_probe_receive(p, reply.as_ptr(), reply.len() as u32, 20)
    };
    written.extend(drain(p));
    shimmer_host_core_neurolynq_port_probe_tick(p, 10_000);
    written.extend(drain(p));
    assert!(!written.concat().contains(&0x24));
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_role(p),
        SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NATIVE
    );
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_version(p, SHIMMER_DEVICE_HARDWARE_VERSION),
        -1
    );
    unsafe { shimmer_host_core_neurolynq_port_probe_free(p) };
}

#[test]
fn a_silent_nordic_port_is_asked_read_status_then_ver() {
    let p = shimmer_host_core_neurolynq_port_probe_new(0x1915, 0x5210, 50, -1);
    shimmer_host_core_neurolynq_port_probe_start(p, 0);
    assert_eq!(drain(p), vec![read_status()]);
    // READ STATUS is given SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS at least, however short the wait
    // asked.
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_next_deadline(p),
        i64::from(SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS)
    );
    shimmer_host_core_neurolynq_port_probe_tick(p, 50);
    assert!(drain(p).is_empty());
    shimmer_host_core_neurolynq_port_probe_tick(p, 600);
    assert_eq!(drain(p), vec![ver_request()]);
    shimmer_host_core_neurolynq_port_probe_tick(p, 650);
    assert!(drain(p).is_empty());
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_role(p),
        SHIMMER_NEUROLYNQ_PROBE_SILENT
    );
    assert_eq!(shimmer_host_core_neurolynq_port_probe_step_count(p), 2);
    assert_eq!(
        step(p, 1, SHIMMER_NEUROLYNQ_PROBE_STEP_RECEIVED).as_deref(),
        Some("")
    );
    unsafe { shimmer_host_core_neurolynq_port_probe_free(p) };
}

#[test]
fn a_bootloader_is_sent_nothing_and_ids_say_what_they_can() {
    let p = shimmer_host_core_neurolynq_port_probe_new(0x1915, 0x521F, 0, 1);
    shimmer_host_core_neurolynq_port_probe_start(p, 0);
    assert!(drain(p).is_empty());
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_role(p),
        SHIMMER_NEUROLYNQ_PROBE_VERISENSE_DFU
    );
    assert_eq!(
        step(p, 0, SHIMMER_NEUROLYNQ_PROBE_STEP_SENT).as_deref(),
        Some("")
    );
    unsafe { shimmer_host_core_neurolynq_port_probe_free(p) };

    assert_eq!(
        shimmer_host_core_neurolynq_usb_port_kind(0x0403, 0x6010),
        SHIMMER_NEUROLYNQ_USB_PORT_SHIMMER_BRIDGE
    );
    assert_eq!(
        shimmer_host_core_neurolynq_usb_port_kind(0x0403, 0x6011),
        SHIMMER_NEUROLYNQ_USB_PORT_SHIMMER_BRIDGE
    );
    assert_eq!(
        shimmer_host_core_neurolynq_usb_port_kind(0x1915, 0x521F),
        SHIMMER_NEUROLYNQ_USB_PORT_VERISENSE_DFU
    );
    assert_eq!(
        shimmer_host_core_neurolynq_usb_port_kind(0x1915, 0x520F),
        SHIMMER_NEUROLYNQ_USB_PORT_NORDIC
    );
    assert_eq!(
        shimmer_host_core_neurolynq_usb_port_kind(0x1915, 0x5210),
        SHIMMER_NEUROLYNQ_USB_PORT_NORDIC
    );
    assert_eq!(
        shimmer_host_core_neurolynq_usb_port_kind(0, 0),
        SHIMMER_NEUROLYNQ_USB_PORT_UNKNOWN
    );
    assert_eq!(
        shimmer_host_core_neurolynq_usb_port_kind(0x1_0403, 0x6010),
        SHIMMER_NEUROLYNQ_USB_PORT_UNKNOWN
    );
}

#[test]
fn a_null_probe_answers_none() {
    let n = ptr::null_mut();
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_start(n, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_port_probe_tick(n, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        unsafe { shimmer_host_core_neurolynq_port_probe_receive(n, ptr::null(), 0, 0) },
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(shimmer_host_core_neurolynq_port_probe_role(n), -1);
    assert_eq!(shimmer_host_core_neurolynq_port_probe_next_deadline(n), -1);
    assert_eq!(shimmer_host_core_neurolynq_port_probe_version(n, 1), -1);
    assert_eq!(shimmer_host_core_neurolynq_port_probe_step_count(n), 0);
    assert!(shimmer_host_core_neurolynq_port_probe_step_text(n, 0, 0).is_null());
    let mut len = 5u32;
    assert!(unsafe { shimmer_host_core_neurolynq_port_probe_next_write(n, &mut len) }.is_null());
    assert_eq!(len, 0);
    unsafe { shimmer_host_core_neurolynq_port_probe_free(n) };
}

// --- The header --------------------------------------------------------------------------------

/// Every code the header gives the plan and the probe is the library's.
#[test]
fn the_header_gives_the_plan_and_probe_codes_the_library_uses() {
    let header = header();
    let defined = |name: &str| -> i64 {
        let line = header
            .lines()
            .find(|l| l.starts_with("#define") && l.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("the header does not define {name}"));
        let value = line.split_whitespace().nth(2).unwrap();
        match value.strip_prefix("0x") {
            Some(hex) => i64::from_str_radix(hex, 16).unwrap(),
            None => value.parse().unwrap(),
        }
    };
    let codes: [(&str, i64); 50] = [
        (
            "SHIMMER_NEUROLYNQ_CHANNELS_ALL",
            SHIMMER_NEUROLYNQ_CHANNELS_ALL.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_METRIC_OCCUPIED",
            SHIMMER_NEUROLYNQ_CHANNEL_METRIC_OCCUPIED.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_METRIC_CENTRE",
            SHIMMER_NEUROLYNQ_CHANNEL_METRIC_CENTRE.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_FREQUENCY_MHZ",
            SHIMMER_NEUROLYNQ_CHANNEL_FREQUENCY_MHZ.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_SCAN_INDEX",
            SHIMMER_NEUROLYNQ_CHANNEL_SCAN_INDEX.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_RSSI_DBM",
            SHIMMER_NEUROLYNQ_CHANNEL_RSSI_DBM.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_RSSI_RAW",
            SHIMMER_NEUROLYNQ_CHANNEL_RSSI_RAW.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_OCCUPIED_DBM",
            SHIMMER_NEUROLYNQ_CHANNEL_OCCUPIED_DBM.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM",
            SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_SURVEY_SAMPLES_TO_GET",
            SHIMMER_NEUROLYNQ_SURVEY_SAMPLES_TO_GET.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_SURVEY_PERCENTILE",
            SHIMMER_NEUROLYNQ_SURVEY_PERCENTILE.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS",
            SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_SAMPLING_HZ",
            SHIMMER_NEUROLYNQ_TRIAL_SAMPLING_HZ.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES",
            SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES_PER_SPAN",
            SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES_PER_SPAN.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_PLAN_WINDOW_MS",
            SHIMMER_NEUROLYNQ_TRIAL_PLAN_WINDOW_MS.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_SWEEP_DURATION_MS",
            SHIMMER_NEUROLYNQ_TRIAL_SWEEP_DURATION_MS.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_SPAN_COUNT",
            SHIMMER_NEUROLYNQ_TRIAL_SPAN_COUNT.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_NODE_COUNT",
            SHIMMER_NEUROLYNQ_TRIAL_NODE_COUNT.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_PAIRED_COUNT",
            SHIMMER_NEUROLYNQ_TRIAL_PAIRED_COUNT.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL",
            SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_SPAN_PLACED",
            SHIMMER_NEUROLYNQ_TRIAL_SPAN_PLACED.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN",
            SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_NODE_CHANNEL",
            SHIMMER_NEUROLYNQ_TRIAL_NODE_CHANNEL.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_NODE_RADIO_ADDRESS",
            SHIMMER_NEUROLYNQ_TRIAL_NODE_RADIO_ADDRESS.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_INDEX",
            SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_INDEX.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_OFFSET_MS",
            SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_OFFSET_MS.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON",
            SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_UNPAIRED_NO_SPAN",
            SHIMMER_NEUROLYNQ_UNPAIRED_NO_SPAN.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_UNPAIRED_TRIAL_LIMIT",
            SHIMMER_NEUROLYNQ_UNPAIRED_TRIAL_LIMIT.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_UNPAIRED_SPANS_FULL",
            SHIMMER_NEUROLYNQ_UNPAIRED_SPANS_FULL.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_UNPAIRED_NO_RADIO_ID",
            SHIMMER_NEUROLYNQ_UNPAIRED_NO_RADIO_ID.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_USB_PORT_UNKNOWN",
            SHIMMER_NEUROLYNQ_USB_PORT_UNKNOWN.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_USB_PORT_SHIMMER_BRIDGE",
            SHIMMER_NEUROLYNQ_USB_PORT_SHIMMER_BRIDGE.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_USB_PORT_VERISENSE_DFU",
            SHIMMER_NEUROLYNQ_USB_PORT_VERISENSE_DFU.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_USB_PORT_NORDIC",
            SHIMMER_NEUROLYNQ_USB_PORT_NORDIC.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_SPAN",
            SHIMMER_NEUROLYNQ_PROBE_SPAN.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_GQ",
            SHIMMER_NEUROLYNQ_PROBE_GQ.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NEUROLYNQ",
            SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NEUROLYNQ.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_UNKNOWN",
            SHIMMER_NEUROLYNQ_PROBE_UNKNOWN.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NATIVE",
            SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NATIVE.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_VERISENSE_DFU",
            SHIMMER_NEUROLYNQ_PROBE_VERISENSE_DFU.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_SILENT",
            SHIMMER_NEUROLYNQ_PROBE_SILENT.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS",
            SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_STEP_SENT",
            SHIMMER_NEUROLYNQ_PROBE_STEP_SENT.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_STEP_RECEIVED",
            SHIMMER_NEUROLYNQ_PROBE_STEP_RECEIVED.into(),
        ),
        (
            "SHIMMER_NEUROLYNQ_PROBE_STEP_NOTE",
            SHIMMER_NEUROLYNQ_PROBE_STEP_NOTE.into(),
        ),
        ("SHIMMER_NEUROLYNQ_PROBE_SPAN", ProbeRole::Span as i64),
        ("SHIMMER_NEUROLYNQ_PROBE_SILENT", ProbeRole::Silent as i64),
        (
            "SHIMMER_NEUROLYNQ_CHANNEL_METRIC_CENTRE",
            ChannelMetric::Centre as i64,
        ),
    ];
    for (name, value) in codes {
        assert_eq!(defined(name), value, "{name}");
    }
}

/// The header declares the plan's and the probe's calls the library exports, and no others: each
/// name the header declares with these prefixes is one in `src/ffi/neurolynq/plan.rs` or
/// `src/ffi/neurolynq/port_probe.rs`, and each exported there is declared. Every NeuroLynQ call is
/// `neurolynq_`, so the prefixes name the plan's and the probe's own.
#[test]
fn the_header_declares_every_plan_and_probe_call() {
    let header = header();
    let mut source = fs::read_to_string(repo("src/ffi/neurolynq/plan.rs")).unwrap();
    source.push_str(&fs::read_to_string(repo("src/ffi/neurolynq/port_probe.rs")).unwrap());
    let prefixes = [
        "neurolynq_addresses_",
        "neurolynq_channel_",
        "neurolynq_max_",
        "neurolynq_slot_index",
        "neurolynq_slot_offset_",
        "neurolynq_sweep_",
        "neurolynq_window_",
        "neurolynq_slot_fit_",
        "neurolynq_spectrum_survey_",
        "neurolynq_trial_plan_",
        "neurolynq_port_probe_",
        "neurolynq_usb_port_kind",
    ];
    let names = |text: &str, before: &str| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for prefix in prefixes {
            let marker = format!("{before}shimmer_host_core_{prefix}");
            for rest in text.split(&marker).skip(1) {
                let tail: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                out.push(format!("shimmer_host_core_{prefix}{tail}"));
            }
        }
        out.sort();
        out.dedup();
        out
    };
    let declared = names(&header, "");
    let exported = names(&source, "fn ");
    assert_eq!(declared, exported);
    assert_eq!(exported.len(), 44);
}
