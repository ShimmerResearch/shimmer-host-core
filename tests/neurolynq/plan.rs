//! A NeuroLynQ trial's plan (`neurolynq::slots`, `neurolynq::channels`, `neurolynq::pairing`): the
//! slot arithmetic and the window measured back from replies, the band surveyed and the channels
//! ranked, and the nodes dealt across the Spans and numbered.
//!
//! Three captures from real devices, never edited: a spectrum scan a Span (SR9, firmware 2.1.0)
//! answered on 18 Sep 2026 (also in `tests/neurolynq/span.rs`); 201 scans read back to back the
//! same day (`tests/data/neurolynq_channel_survey.txt`); and two runs of the same twenty
//! broadcasts to two ShimmerGQ nodes one slot apart, the second with the FT2232H's latency timer
//! at 1 ms rather than 16, each reply's offset after its broadcast as the host saw it (below). The
//! rest are built after the rules the NeuroLynQ desktop application's Java follows
//! (`SpanManager`, `SpectrumAnalyzerResultsDetails`), and each test says which.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use shimmer_host_core::neurolynq::channels::{
    assign_channels, channel_frequency_mhz, channel_scan_index, is_any_channel_rated,
    percentile_legacy, quietest_channel, rank_channels, survey_channels, ChannelMetric,
    ChannelSelection, Spectrum, SpectrumAccumulator, SURVEY_PERCENTILE, SURVEY_SAMPLES_TO_GET,
};
use shimmer_host_core::neurolynq::pairing::{
    max_nodes_per_span, plan_pairing, plan_trial, PairingOptions, UnpairedReason, FIRST_RADIO_ID,
};
use shimmer_host_core::neurolynq::radio::{
    channel_centre_mhz, CHANNEL_MAX, CHANNEL_MIN, SPECTRUM_POINTS, WINDOW_TICKS_CONSENSYS_GQ,
    WINDOW_TICKS_NEUROLYNQ,
};
use shimmer_host_core::neurolynq::slots::{
    addresses_collide, expected_slot_offset_ms, infer_window_ms, slot_index, sweep_duration_ms,
    ticks_from_window_ms, window_ms_from_ticks, SlotFit, SlotObservation,
};

fn unhex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect()
}

#[track_caller]
fn close(actual: f64, expected: f64, within: f64) {
    assert!(
        (actual - expected).abs() < within,
        "{actual} is not within {within} of {expected}"
    );
}

// --- Slots -------------------------------------------------------------------------------------

#[test]
fn a_slot_is_the_low_address_byte_less_one() {
    // SR56_GQ_802154/main.c:2929, my_addr = storedConfig[NV_RADIO_MYADDR_L].
    assert_eq!(slot_index(0x0001), Some(0));
    assert_eq!(slot_index(0x0003), Some(2));
    assert_eq!(slot_index(0x0103), Some(2));
    assert_eq!(slot_index(0x0000), None);
    assert_eq!(slot_index(0x0100), None);
}

#[test]
fn a_node_answers_its_slot_times_the_window_after_a_broadcast() {
    let w = window_ms_from_ticks(WINDOW_TICKS_NEUROLYNQ);
    close(expected_slot_offset_ms(1, w).unwrap(), 0.0, 1e-6);
    close(expected_slot_offset_ms(4, w).unwrap(), 3.0 * w, 1e-6);
    assert_eq!(expected_slot_offset_ms(0, w), None);
}

#[test]
fn windows_convert_between_ticks_and_milliseconds() {
    close(window_ms_from_ticks(131), 3.9978, 5e-4);
    close(window_ms_from_ticks(819), 24.994, 5e-4);
    assert_eq!(ticks_from_window_ms(4.0), 131);
    assert_eq!(ticks_from_window_ms(25.0), 819);
}

#[test]
fn a_sweep_runs_to_the_end_of_the_last_occupied_slot() {
    close(sweep_duration_ms(&[1, 2, 5], 4.0), 20.0, 1e-6);
    assert_eq!(sweep_duration_ms(&[], 4.0), 0.0);
    assert_eq!(sweep_duration_ms(&[0x0100], 4.0), 0.0);
}

fn observations(addresses: &[u16], offset: impl Fn(usize, u16) -> f64) -> Vec<SlotObservation> {
    addresses
        .iter()
        .enumerate()
        .map(|(i, &address)| SlotObservation {
            address,
            offset_ms: offset(i, address),
        })
        .collect()
}

#[test]
fn the_fit_recovers_the_window_and_the_pipeline_delay() {
    let o = observations(&[1, 2, 3, 4, 5], |_, a| 7.5 + f64::from(a - 1) * 4.0);
    let fit = infer_window_ms(&o).unwrap();
    close(fit.window_ms, 4.0, 1e-6);
    close(fit.intercept_ms, 7.5, 1e-6);
    assert_eq!(fit.slots, 5);
}

#[test]
fn the_fit_shrugs_off_jitter() {
    let jitter = [0.4, -0.3, 0.2, -0.5, 0.1];
    let o = observations(&[1, 2, 3, 4, 5], |i, a| {
        7.5 + f64::from(a - 1) * 25.0 + jitter[i]
    });
    close(infer_window_ms(&o).unwrap().window_ms, 25.0, 0.5);
}

#[test]
fn one_slot_cannot_be_fitted() {
    let one = [SlotObservation {
        address: 1,
        offset_ms: 7.5,
    }];
    assert_eq!(infer_window_ms(&one), None);
    let span = [SlotObservation {
        address: 0,
        offset_ms: 1.0,
    }];
    assert_eq!(infer_window_ms(&span), None);
}

#[test]
fn addresses_collide_in_a_shared_slot_or_the_spans_own() {
    assert!(addresses_collide(0x0003, 0x0103));
    assert!(!addresses_collide(0x0001, 0x0002));
    assert!(addresses_collide(0x0000, 0x0001));
}

/// Twenty broadcasts (15 GET_STATUS, 5 GET_DATA) to two ShimmerGQ nodes at addresses 1 and 2,
/// window 131 ticks, through a Span's FT2232H with its latency timer at 16 ms: each reply's offset
/// after its broadcast, node 1's then node 2's, as the host saw them.
const TWO_NODES_LATENCY_16MS: [(f64, f64); 20] = [
    (26.47, 26.47),
    (6.548, 22.549),
    (13.25, 14.009),
    (16.97, 17.541),
    (4.211, 20.181),
    (7.466, 8.137),
    (13.655, 14.64),
    (3.475, 19.499),
    (9.408, 10.423),
    (14.42, 15.209),
    (16.988, 16.988),
    (7.769, 8.777),
    (11.836, 11.836),
    (16.006, 16.623),
    (16.117, 17.085),
    (4.851, 20.77),
    (6.772, 22.767),
    (11.029, 12.123),
    (15.369, 15.369),
    (5.458, 21.391),
];

/// The same broadcasts with the latency timer at 1 ms; the first GET_STATUS was not kept.
const TWO_NODES_LATENCY_1MS: [(f64, f64); 19] = [
    (3.548, 7.527),
    (3.758, 7.67),
    (3.256, 7.259),
    (3.922, 7.912),
    (3.437, 7.396),
    (3.286, 7.276),
    (2.985, 7.005),
    (3.853, 7.788),
    (3.144, 7.194),
    (4.014, 7.876),
    (3.971, 7.965),
    (4.101, 7.91),
    (3.46, 7.434),
    (4.018, 7.89),
    (3.541, 7.553),
    (3.607, 7.655),
    (3.278, 7.406),
    (3.07, 7.069),
    (3.621, 7.615),
];

fn two_node_observations(polls: &[(f64, f64)]) -> Vec<SlotObservation> {
    polls
        .iter()
        .flat_map(|&(one, two)| {
            [
                SlotObservation {
                    address: 1,
                    offset_ms: one,
                },
                SlotObservation {
                    address: 2,
                    offset_ms: two,
                },
            ]
        })
        .collect()
}

fn gaps(polls: &[(f64, f64)]) -> Vec<f64> {
    polls.iter().map(|&(one, two)| two - one).collect()
}

fn fit_of(polls: &[(f64, f64)]) -> SlotFit {
    infer_window_ms(&two_node_observations(polls)).unwrap()
}

#[test]
fn the_nodes_answered_in_slot_order_on_every_broadcast() {
    // Order is a fact of the protocol, which no buffering on the way can change.
    for polls in [&TWO_NODES_LATENCY_16MS[..], &TWO_NODES_LATENCY_1MS[..]] {
        for &(one, two) in polls {
            assert!(one <= two, "{one} {two}");
        }
    }
}

#[test]
fn at_16_ms_not_one_gap_is_near_the_window_and_the_fit_says_so() {
    let window = window_ms_from_ticks(WINDOW_TICKS_NEUROLYNQ);
    let g = gaps(&TWO_NODES_LATENCY_16MS);
    // Rounded to the microsecond the capture holds.
    let g: Vec<f64> = g.iter().map(|x| (x * 1000.0).round() / 1000.0).collect();
    assert_eq!(g.iter().filter(|x| (*x - window).abs() < 1.0).count(), 0);
    let coalesced = g.iter().filter(|&&x| x == 0.0).count();
    let short = g.iter().filter(|&&x| x > 0.0 && x < 2.0).count();
    let one_timer_period = g.iter().filter(|&&x| (x - 16.0).abs() < 1.0).count();
    assert_eq!((coalesced, short, one_timer_period), (4, 10, 6));

    // A least-squares fit answers anyway; its residual is what gives it away.
    let fit = fit_of(&TWO_NODES_LATENCY_16MS);
    assert_eq!(fit.slots, 2);
    assert!((fit.window_ms - window).abs() > 1.0);
    assert!(fit.residual_ms > window);
    close(fit.window_ms, 5.216, 5e-4);
    close(fit.residual_ms, 5.240, 5e-4);
}

#[test]
fn at_1_ms_the_fit_measures_the_window() {
    let window = window_ms_from_ticks(WINDOW_TICKS_NEUROLYNQ);
    let g = gaps(&TWO_NODES_LATENCY_1MS);
    assert!(g.iter().all(|x| (x - window).abs() < 1.0));
    let fit = fit_of(&TWO_NODES_LATENCY_1MS);
    assert!((fit.window_ms - window).abs() / window < 0.01);
    assert!(fit.intercept_ms > 1.0 && fit.intercept_ms < 10.0);
    assert!(fit.residual_ms < window / 2.0);
    // As measured when the capture was taken.
    close(fit.window_ms, 3.975, 5e-4);
    close(fit.intercept_ms, 3.572, 5e-4);
    close(fit.residual_ms, 0.315, 5e-4);
    // An order of magnitude between the two residuals, from one driver setting.
    assert!(fit_of(&TWO_NODES_LATENCY_16MS).residual_ms / fit.residual_ms > 10.0);
    // The nodes' window, not the Span's: the Span held 820 ticks (25.024 ms) throughout.
    assert!((fit.window_ms - window_ms_from_ticks(820)).abs() > 15.0);
}

// --- Channels ----------------------------------------------------------------------------------

/// A spectrum scan a Span answered (the capture `tests/neurolynq/span.rs` holds as RX_SPECTRUM).
const RX_SPECTRUM: &str = "24 02 58 09 07 D4 D3 D3 D2 D2 D2 D2 D2 D2 D2 D1 D1 D0 D0 D0 D2 D1 D1 \
     CE CF CF CF CF D1 CF CF CF CF CE CF D1 D0 D0 D0 E0 D0 D2 D3 D0 CF D0 D0 D0 D1 D0 CF CF D1 D0 \
     D0 CF CF CF CF CF D3 D0 D0 CF D4 CF CF CF CF F3 F1 CE CE CF CF CF CF CF CF CF CF D3 D2 CF CF \
     D0 CF CF CF CF CF C1 10";

fn captured() -> Spectrum {
    let frame = unhex(RX_SPECTRUM);
    Spectrum::from_payload(&frame[5..frame.len() - 2]).unwrap()
}

/// A flat band at `floor_dbm`, with the centres of `loud` channels set.
fn points_with(loud: &[(u8, f64)], floor_dbm: f64) -> Vec<Option<f64>> {
    let mut points = vec![Some(floor_dbm); SPECTRUM_POINTS];
    for &(channel, dbm) in loud {
        points[channel_scan_index(channel)] = Some(dbm);
    }
    points
}

fn scan_with(loud: &[(u8, f64)], floor_dbm: f64) -> Spectrum {
    Spectrum::from_dbm(&points_with(loud, floor_dbm)).unwrap()
}

/// A flat band with single points set by index.
fn scan_at(floor_dbm: f64, hot: &[(usize, f64)]) -> Spectrum {
    let mut points = vec![Some(floor_dbm); SPECTRUM_POINTS];
    for &(i, dbm) in hot {
        points[i] = Some(dbm);
    }
    Spectrum::from_dbm(&points).unwrap()
}

/// As the nRF52840 Span sends a point it could not measure: raw -128, which would read -173 dBm.
const NO_READING_DBM: f64 = -173.0;

fn entry(
    spectrum: &Spectrum,
    channel: u8,
) -> shimmer_host_core::neurolynq::channels::ChannelSurveyEntry {
    survey_channels(spectrum)
        .into_iter()
        .find(|e| e.channel == channel)
        .unwrap()
}

fn all() -> ChannelSelection {
    ChannelSelection::default()
}

fn allowing(channels: &[u8]) -> ChannelSelection {
    ChannelSelection {
        allowed: Some(channels.to_vec()),
        metric: ChannelMetric::Occupied,
    }
}

fn by_centre() -> ChannelSelection {
    ChannelSelection {
        allowed: None,
        metric: ChannelMetric::Centre,
    }
}

fn channels_of(entries: &[shimmer_host_core::neurolynq::channels::ChannelSurveyEntry]) -> Vec<u8> {
    entries.iter().map(|e| e.channel).collect()
}

#[test]
fn the_sixteen_channels_sit_5_mhz_apart_from_2405() {
    assert_eq!(channel_frequency_mhz(11), 2405);
    assert_eq!(channel_frequency_mhz(26), 2480);
    for ch in CHANNEL_MIN..=CHANNEL_MAX {
        assert_eq!(channel_frequency_mhz(ch), channel_centre_mhz(ch));
    }
    assert_eq!(channel_scan_index(11), 5);
    assert_eq!(channel_scan_index(26), 80);
}

#[test]
fn a_channel_is_rated_across_its_occupied_bandwidth() {
    // The quietest centre with loud points 1 MHz either side, inside the channel, is loud.
    let mut points = points_with(&[(15, -95.0)], -90.0);
    points[channel_scan_index(15) - 1] = Some(-40.0);
    points[channel_scan_index(15) + 1] = Some(-40.0);
    let scan = Spectrum::from_dbm(&points).unwrap();
    let e = entry(&scan, 15);
    assert_eq!(e.rssi_dbm, Some(-95.0));
    assert_eq!(e.occupied_dbm, Some(-40.0));
    assert!(e.neighbourhood_dbm.contains(&Some(-40.0)));
    assert_eq!(rank_channels(&scan, &all()).last().unwrap().channel, 15);
    // Rated by the centre alone, as the application did before, it would have been picked.
    assert_eq!(quietest_channel(&scan, &by_centre()).unwrap().channel, 15);
}

#[test]
fn a_point_not_measured_is_no_reading() {
    // Raw -128 would otherwise be -173 dBm, the quietest channel there is.
    let mut points = points_with(&[], -90.0);
    points[channel_scan_index(12)] = Some(NO_READING_DBM);
    let scan = Spectrum::from_dbm(&points).unwrap();
    let e = entry(&scan, 12);
    assert_eq!((e.rssi_dbm, e.rssi_raw, e.occupied_dbm), (None, None, None));
    assert_eq!(rank_channels(&scan, &all()).last().unwrap().channel, 12);
    // A point beside the centre leaves the channel unrated too.
    let mut beside = points_with(&[], -90.0);
    beside[channel_scan_index(20) + 1] = None;
    assert_eq!(
        entry(&Spectrum::from_dbm(&beside).unwrap(), 20).occupied_dbm,
        None
    );
    // And from the bytes themselves.
    let mut payload = vec![0xD0u8; SPECTRUM_POINTS];
    payload[channel_scan_index(12)] = 0x80;
    assert_eq!(
        entry(&Spectrum::from_payload(&payload).unwrap(), 12).rssi_raw,
        None
    );
}

#[test]
fn every_channel_is_surveyed_once_in_order() {
    let survey = survey_channels(&captured());
    assert_eq!(survey.len(), 16);
    assert_eq!(survey[0].channel, CHANNEL_MIN);
    assert_eq!(survey.last().unwrap().channel, CHANNEL_MAX);
    for e in &survey {
        assert_eq!(e.neighbourhood_dbm.len(), 5);
    }
}

#[test]
fn a_short_spectrum_is_refused() {
    assert!(Spectrum::from_dbm(&[Some(-90.0)])
        .unwrap_err()
        .contains("too short"));
    assert_eq!(Spectrum::from_payload(&[0xD0; 85]), None);
}

#[test]
fn the_quietest_ranks_first() {
    let ranked = rank_channels(
        &scan_with(&[(11, -40.0), (12, -60.0), (13, -95.0)], -95.0),
        &all(),
    );
    assert!(ranked[0].occupied_dbm <= ranked[1].occupied_dbm);
    assert_eq!(ranked.last().unwrap().channel, 11);
}

#[test]
fn a_tie_goes_between_the_wifi_channels_then_to_the_lower() {
    // SpectrumAnalyzerResultsDetails.getTieBreakOrder, CHANNELS_PREFERRED_ON_A_TIE.
    assert_eq!(
        channels_of(&rank_channels(&scan_with(&[], -95.0), &all())),
        vec![15, 20, 25, 26, 11, 12, 13, 14, 16, 17, 18, 19, 21, 22, 23, 24]
    );
}

#[test]
fn channels_not_allowed_are_left_out() {
    let scan = scan_with(&[(11, -99.0)], -95.0);
    let mut ranked = channels_of(&rank_channels(&scan, &allowing(&[15, 16, 17])));
    ranked.sort();
    assert_eq!(ranked, vec![15, 16, 17]);
    assert_ne!(
        quietest_channel(&scan, &allowing(&[15, 16, 17]))
            .unwrap()
            .channel,
        11
    );
    assert_eq!(
        quietest_channel(&scan_with(&[], -95.0), &allowing(&[])),
        None
    );
}

#[test]
fn nothing_is_rated_or_picked_when_no_reading_came_back() {
    // The nRF52840 Span sends every point unmeasured when it had to abort a scan.
    let scan = Spectrum::from_dbm(&vec![Some(NO_READING_DBM); SPECTRUM_POINTS]).unwrap();
    assert!(!is_any_channel_rated(&scan, ChannelMetric::Occupied));
    assert!(!is_any_channel_rated(&scan, ChannelMetric::Centre));
    assert_eq!(quietest_channel(&scan, &all()), None);
    assert_eq!(assign_channels(&scan, 2, &all()), vec![None, None]);
}

#[test]
fn each_span_gets_a_different_channel_best_first() {
    let scan = scan_with(&[(11, -30.0), (12, -40.0), (13, -50.0)], -95.0);
    let channels: Vec<u8> = assign_channels(&scan, 3, &all())
        .into_iter()
        .map(|e| e.unwrap().channel)
        .collect();
    assert_eq!(channels.iter().collect::<BTreeSet<_>>().len(), 3);
    assert!(!channels.contains(&11));
    let restricted: Vec<u8> = assign_channels(&scan_with(&[], -95.0), 2, &allowing(&[20, 25]))
        .into_iter()
        .map(|e| e.unwrap().channel)
        .collect();
    assert_eq!(restricted, vec![20, 25]);
    let short = assign_channels(&scan_with(&[], -95.0), 3, &allowing(&[11, 12]));
    assert!(short[0].is_some());
    assert_eq!(short[2], None);
}

/// Past the rated channels, a Span gets one the survey could not rate, as the application walks
/// its whole ranking (SpanManager.internalAssignBestChannelsToSpans); its entry says so, with no
/// rating. Only a spectrum that rates no channel at all leaves every Span without one.
#[test]
fn past_the_rated_channels_a_span_gets_an_unrated_one() {
    // Only channel 15's centre (2425 MHz) and the points 1 MHz either side were measured.
    let mut points = vec![None; SPECTRUM_POINTS];
    points[24..=26].fill(Some(-90.0));
    let scan = Spectrum::from_dbm(&points).unwrap();
    let got = assign_channels(&scan, 2, &all());
    let first = got[0].as_ref().unwrap();
    assert_eq!((first.channel, first.occupied_dbm.is_some()), (15, true));
    let second = got[1].as_ref().unwrap();
    assert_ne!(second.channel, 15);
    assert_eq!(second.occupied_dbm, None);
}

#[test]
fn the_captured_scan_rates_every_channel_and_avoids_its_interferer() {
    let scan = captured();
    for e in survey_channels(&scan) {
        let dbm = e.rssi_dbm.unwrap();
        assert!(dbm < 0.0 && dbm > -120.0, "{e:?}");
    }
    let ranked = rank_channels(&scan, &all());
    let loudest = ranked.last().unwrap();
    let best = quietest_channel(&scan, &all()).unwrap();
    assert!(best.rssi_dbm < loudest.rssi_dbm);
    assert_ne!(best.channel, loudest.channel);
    // Straight from the bytes, against the survey's.
    let e = entry(&scan, 20);
    assert_eq!(e.rssi_dbm, scan.dbm(channel_scan_index(20)));
    assert_eq!(usize::from(e.frequency_mhz), 2400 + channel_scan_index(20));
}

#[test]
fn the_percentile_is_apache_commons_maths_legacy_one() {
    // n = 5, p = 99: pos 5.94 >= n, the greatest.
    assert_eq!(percentile_legacy(&[1.0, 2.0, 3.0, 4.0, 5.0], 99.0), 5.0);
    // n = 5, p = 50: pos 3.0, exactly the third.
    assert_eq!(percentile_legacy(&[1.0, 2.0, 3.0, 4.0, 5.0], 50.0), 3.0);
    // n = 4, p = 50: pos 2.5, half way between the second and third.
    assert_eq!(percentile_legacy(&[1.0, 2.0, 3.0, 4.0], 50.0), 2.5);
    // pos < 1: the least.
    assert_eq!(percentile_legacy(&[10.0, 20.0, 30.0], 1.0), 10.0);
    assert_eq!(
        percentile_legacy(&[5.0, 1.0, 3.0], 50.0),
        percentile_legacy(&[1.0, 3.0, 5.0], 50.0)
    );
    assert_eq!(percentile_legacy(&[7.0], 99.0), 7.0);
    assert!(percentile_legacy(&[], 99.0).is_nan());
}

/// A percentile Commons Math refuses (outside 0 to 100, 0 itself, or NaN) gives NaN, and never
/// panics: a panic is a trap in WebAssembly.
#[test]
fn a_percentile_outside_0_to_100_gives_nan() {
    let values = [1.0, 2.0, 3.0, 4.0, 5.0];
    for p in [f64::NAN, 0.0, -1.0, 100.5, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(percentile_legacy(&values, p).is_nan(), "{p}");
        assert!(
            percentile_legacy(&values[..1], p).is_nan(),
            "{p}, one value"
        );
    }
    assert_eq!(percentile_legacy(&values, 100.0), 5.0);
}

#[test]
fn interference_needs_two_of_201_sweeps_to_register() {
    // pos = 99 x 202 / 100 = 199.98: one loud sweep sits at 201 and never reaches the result.
    let mut one = vec![-95.0; 200];
    one.push(-40.0);
    assert_eq!(percentile_legacy(&one, 99.0), -95.0);
    let mut two = vec![-95.0; 199];
    two.extend([-40.0, -40.0]);
    assert!(percentile_legacy(&two, 99.0) > -50.0);
    // A fifth of the sweeps barely moves the mean, and takes the 99th percentile to the
    // interferer.
    let mut fifth = vec![-95.0; 160];
    fifth.extend(vec![-40.0; 41]);
    assert!(fifth.iter().sum::<f64>() / fifth.len() as f64 > -84.0);
    assert_eq!(percentile_legacy(&fifth, 99.0), -40.0);
}

#[test]
fn a_survey_completes_one_sweep_after_its_threshold() {
    // SpanManager tests the count > samplesToGet.
    let mut survey = SpectrumAccumulator::new(3, SURVEY_PERCENTILE);
    for _ in 0..3 {
        survey.add(&scan_with(&[], -95.0)).unwrap();
    }
    assert_eq!(survey.sweeps(), 3);
    assert!(!survey.is_complete());
    survey.add(&scan_with(&[], -95.0)).unwrap();
    assert!(survey.is_complete());
}

#[test]
fn a_survey_defaults_to_200_sweeps_and_the_99th_percentile() {
    let survey = SpectrumAccumulator::default();
    assert_eq!(survey.samples_to_get(), SURVEY_SAMPLES_TO_GET);
    assert_eq!(survey.samples_to_get(), 200);
    assert_eq!(survey.percentile(), 99.0);
}

#[test]
fn a_survey_reports_its_progress() {
    let mut survey = SpectrumAccumulator::new(9, SURVEY_PERCENTILE);
    assert_eq!(survey.progress(), 0.0);
    for _ in 0..5 {
        survey.add(&scan_with(&[], -90.0)).unwrap();
    }
    close(survey.progress(), 0.5, 0.05);
    for _ in 0..5 {
        survey.add(&scan_with(&[], -90.0)).unwrap();
    }
    assert_eq!(survey.progress(), 1.0);
}

#[test]
fn a_sometimes_busy_channel_ranks_below_a_quiet_one() {
    let mut survey = SpectrumAccumulator::default();
    for _ in 0..191 {
        survey.add(&scan_with(&[], -95.0)).unwrap();
    }
    for _ in 0..10 {
        survey.add(&scan_with(&[(18, -35.0)], -95.0)).unwrap();
    }
    assert!(survey.is_complete());
    let reduced = survey.reduce().unwrap();
    assert!(entry(&reduced, 18).rssi_dbm > entry(&reduced, 11).rssi_dbm);
    assert_ne!(quietest_channel(&reduced, &all()).unwrap().channel, 18);
    // One sweep at a quiet moment would have rated it level with the best.
    let quiet = scan_with(&[], -95.0);
    assert_eq!(
        rank_channels(&quiet, &all())[0].rssi_dbm,
        entry(&quiet, 18).rssi_dbm
    );
}

#[test]
fn a_point_never_measured_is_left_out_of_the_survey() {
    let mut survey = SpectrumAccumulator::default();
    let mut points = points_with(&[], -90.0);
    points[channel_scan_index(12)] = Some(NO_READING_DBM);
    let sweep = Spectrum::from_dbm(&points).unwrap();
    for _ in 0..201 {
        survey.add(&sweep).unwrap();
    }
    assert!(survey.is_complete());
    let reduced = survey.reduce().unwrap();
    assert_eq!(reduced.dbm(channel_scan_index(12)), None);
    assert_eq!(rank_channels(&reduced, &all()).last().unwrap().channel, 12);
}

#[test]
fn a_point_measured_in_fewer_than_half_the_sweeps_has_no_rating() {
    let mut survey = SpectrumAccumulator::default();
    let mut unmeasured = points_with(&[], -90.0);
    unmeasured[channel_scan_index(20)] = None;
    let unmeasured = Spectrum::from_dbm(&unmeasured).unwrap();
    for i in 0..201 {
        if i % 3 == 0 {
            survey.add(&scan_with(&[], -90.0)).unwrap();
        } else {
            survey.add(&unmeasured).unwrap();
        }
    }
    assert_eq!(survey.reduce().unwrap().dbm(channel_scan_index(20)), None);
}

#[test]
fn a_survey_refuses_sweeps_of_another_length_and_reducing_nothing() {
    let mut survey = SpectrumAccumulator::new(2, SURVEY_PERCENTILE);
    survey.add(&scan_with(&[], -90.0)).unwrap();
    let mut longer = points_with(&[], -90.0);
    longer.push(Some(-90.0));
    let err = survey
        .add(&Spectrum::from_dbm(&longer).unwrap())
        .unwrap_err();
    assert!(err.contains("earlier sweeps"), "{err}");
    assert_eq!(survey.sweeps(), 1);
    assert!(SpectrumAccumulator::default()
        .reduce()
        .unwrap_err()
        .contains("no sweeps"));
}

#[test]
fn one_sweep_reduces_to_itself() {
    let mut survey = SpectrumAccumulator::default();
    survey.add(&captured()).unwrap();
    let reduced = survey.reduce().unwrap();
    assert_eq!(reduced.dbm_points(), captured().dbm_points());
    assert_eq!(
        channels_of(&rank_channels(&reduced, &all())),
        channels_of(&rank_channels(&captured(), &all()))
    );
}

#[test]
fn an_interferer_1_mhz_off_centre_is_invisible_to_the_centre_alone() {
    // Measured: channel 26's centre at -88 dBm, -19 dBm at 2479 MHz, 1 MHz below and in band.
    let centre = channel_scan_index(26);
    let e = entry(&scan_at(-88.0, &[(centre - 1, -19.0)]), 26);
    assert_eq!(e.rssi_dbm, Some(-88.0));
    assert_eq!(e.occupied_dbm, Some(-19.0));
    // The loudest point, not the mean (-65 dBm, which reads as unremarkable).
    assert!(e.occupied_dbm.unwrap() > -65.0);
}

#[test]
fn the_centre_alone_picked_the_channel_to_avoid_and_the_occupied_bandwidth_does_not() {
    // Channel 26's centre strictly the quietest point, with the spike beside it.
    let centre = channel_scan_index(26);
    let scan = scan_at(-80.0, &[(centre, -88.0), (centre - 1, -19.0)]);
    assert_eq!(rank_channels(&scan, &by_centre())[0].channel, 26);
    assert_ne!(rank_channels(&scan, &all())[0].channel, 26);
    assert_eq!(
        rank_channels(&scan, &all()),
        rank_channels(
            &scan,
            &ChannelSelection {
                allowed: None,
                metric: ChannelMetric::Occupied
            }
        )
    );
}

#[test]
fn the_next_channels_skirt_2_mhz_out_is_left_out_of_the_rating() {
    let e = entry(&scan_at(-88.0, &[(channel_scan_index(26) - 2, -19.0)]), 26);
    assert_eq!(e.occupied_dbm, Some(-88.0));
    assert!(e.neighbourhood_dbm.contains(&Some(-19.0)));
}

#[test]
fn either_metric_keeps_to_the_allowed_channels() {
    let scan = scan_at(-88.0, &[]);
    for metric in [ChannelMetric::Centre, ChannelMetric::Occupied] {
        let selection = ChannelSelection {
            allowed: Some(vec![15, 16]),
            metric,
        };
        let mut ranked = channels_of(&rank_channels(&scan, &selection));
        ranked.sort();
        assert_eq!(ranked, vec![15, 16]);
    }
    for e in survey_channels(&scan) {
        assert!(e.occupied_dbm.is_some());
    }
}

// --- The 201-sweep survey ----------------------------------------------------------------------

struct Survey {
    sweeps: Vec<Spectrum>,
    /// (channel, centre dBm) the 201 sweeps picked, and the first sweep alone.
    survey_pick: (u8, f64),
    first_sweep_pick: (u8, f64),
    /// (channel, centre dBm at the 99th percentile, centre dBm in the first sweep).
    busiest: Vec<(u8, f64, f64)>,
}

fn survey_capture() -> Survey {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/neurolynq_channel_survey.txt");
    let text = fs::read_to_string(path).unwrap();
    let mut s = Survey {
        sweeps: Vec::new(),
        survey_pick: (0, 0.0),
        first_sweep_pick: (0, 0.0),
        busiest: Vec::new(),
    };
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let (kind, rest) = line.split_once(' ').unwrap();
        let fields: Vec<&str> = rest.split_whitespace().collect();
        match kind {
            "sweep" => s.sweeps.push(Spectrum::from_payload(&unhex(rest)).unwrap()),
            "verdict" => {
                let pick = (fields[1].parse().unwrap(), fields[2].parse().unwrap());
                match fields[0] {
                    "survey" => s.survey_pick = pick,
                    _ => s.first_sweep_pick = pick,
                }
            }
            "busiest" => s.busiest.push((
                fields[0].parse().unwrap(),
                fields[1].parse().unwrap(),
                fields[2].parse().unwrap(),
            )),
            other => panic!("{other}"),
        }
    }
    s
}

fn accumulated(s: &Survey) -> SpectrumAccumulator {
    let mut survey = SpectrumAccumulator::default();
    for sweep in &s.sweeps {
        survey.add(sweep).unwrap();
    }
    survey
}

fn spread(values: impl Iterator<Item = f64>) -> f64 {
    let v: Vec<f64> = values.collect();
    v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
}

#[test]
fn the_capture_is_enough_sweeps_to_rank_on() {
    let s = survey_capture();
    assert_eq!(s.sweeps.len(), 201);
    let survey = accumulated(&s);
    assert_eq!(survey.sweeps(), 201);
    assert!(survey.is_complete());
}

#[test]
fn one_sweep_is_a_flat_floor_and_201_the_real_band() {
    let s = survey_capture();
    let first = survey_channels(&s.sweeps[0]);
    assert!(spread(first.iter().map(|e| e.rssi_dbm.unwrap())) < 5.0);
    let reduced = survey_channels(&accumulated(&s).reduce().unwrap());
    assert!(spread(reduced.iter().map(|e| e.rssi_dbm.unwrap())) > 20.0);
}

#[test]
fn the_survey_finds_busy_channels_one_sweep_called_quiet() {
    let s = survey_capture();
    let reduced = accumulated(&s).reduce().unwrap();
    for &(channel, p99, first) in &s.busiest {
        let e = entry(&reduced, channel);
        close(e.rssi_dbm.unwrap(), p99, 0.5);
        let glanced = entry(&s.sweeps[0], channel).rssi_dbm.unwrap();
        assert_eq!(glanced, first);
        assert!(glanced < -90.0);
        assert!(e.rssi_dbm.unwrap() - glanced > 25.0);
    }
}

#[test]
fn the_survey_picks_another_and_quieter_channel_than_one_sweep() {
    let s = survey_capture();
    let reduced = accumulated(&s).reduce().unwrap();
    let from_survey = quietest_channel(&reduced, &all()).unwrap();
    assert_eq!(from_survey.channel, s.survey_pick.0);
    close(from_survey.rssi_dbm.unwrap(), s.survey_pick.1, 0.05);
    // The first sweep is nearly flat, so its pick falls to the tie-break: 14 under the
    // lower-channel tie-break of the capture, 25 under the application's since.
    let from_one = quietest_channel(&s.sweeps[0], &all()).unwrap();
    assert_eq!(from_one.channel, 25);
    assert_eq!(
        entry(&s.sweeps[0], s.first_sweep_pick.0).rssi_dbm,
        Some(s.first_sweep_pick.1)
    );
    // Both picks of one sweep are measurably worse by the survey.
    let survey_rating = |channel| entry(&reduced, channel);
    assert!(
        survey_rating(s.first_sweep_pick.0).rssi_dbm.unwrap()
            - survey_rating(from_survey.channel).rssi_dbm.unwrap()
            > 5.0
    );
    assert!(
        survey_rating(25).occupied_dbm.unwrap()
            - survey_rating(from_survey.channel).occupied_dbm.unwrap()
            > 20.0
    );
}

#[test]
fn the_occupied_bandwidth_is_never_quieter_than_the_centre_and_often_louder() {
    let s = survey_capture();
    let reduced = accumulated(&s).reduce().unwrap();
    let entries = survey_channels(&reduced);
    for e in &entries {
        assert!(e.occupied_dbm >= e.rssi_dbm);
    }
    let blind: Vec<f64> = entries
        .iter()
        .map(|e| e.occupied_dbm.unwrap() - e.rssi_dbm.unwrap())
        .collect();
    assert!(blind.iter().cloned().fold(f64::MIN, f64::max) > 10.0);
    assert!(blind.iter().filter(|&&b| b > 10.0).count() >= 3);
    // Where the centre does stand for the band, both metrics pick the same channel.
    assert_eq!(
        rank_channels(&reduced, &all())[0].channel,
        rank_channels(&reduced, &by_centre())[0].channel
    );
}

#[test]
fn three_spans_get_three_quiet_channels_and_a_restricted_list_is_kept_to() {
    let s = survey_capture();
    let reduced = accumulated(&s).reduce().unwrap();
    let channels: Vec<u8> = assign_channels(&reduced, 3, &all())
        .into_iter()
        .map(|e| e.unwrap().channel)
        .collect();
    assert_eq!(channels.iter().collect::<BTreeSet<_>>().len(), 3);
    for &(busy, _, _) in &s.busiest {
        assert!(!channels.contains(&busy));
    }
    let busy: Vec<u8> = s.busiest.iter().map(|b| b.0).collect();
    let best = quietest_channel(&reduced, &allowing(&busy)).unwrap();
    assert!(busy.contains(&best.channel));
    let least = rank_channels(&reduced, &allowing(&busy))
        .iter()
        .map(|e| e.occupied_dbm.unwrap())
        .fold(f64::MAX, f64::min);
    assert_eq!(best.occupied_dbm, Some(least));
}

// --- Pairing -----------------------------------------------------------------------------------

fn spans(n: u8) -> Vec<u8> {
    (0..n).map(|i| 11 + i).collect()
}

fn legacy() -> PairingOptions {
    PairingOptions {
        window_ticks: WINDOW_TICKS_CONSENSYS_GQ,
        ..PairingOptions::default()
    }
}

#[test]
fn a_span_polls_one_over_the_rate_times_the_window() {
    // SpanManager.java:1588, "5Hz*4ms=50 max Shimmers per SPAN".
    assert_eq!(max_nodes_per_span(5.0, 4.0), 50);
    assert_eq!(max_nodes_per_span(5.0, 25.0), 8);
    assert_eq!(max_nodes_per_span(5.0, 20.0), 10);
    assert_eq!(max_nodes_per_span(0.0, 4.0), 0);
    assert_eq!(max_nodes_per_span(5.0, 0.0), 0);
}

#[test]
fn numbering_starts_at_address_1_slot_0() {
    let plan = plan_pairing(2, &spans(1), &PairingOptions::default());
    assert_eq!(plan.paired[0].radio_address, FIRST_RADIO_ID);
    assert_eq!(plan.paired[0].slot_index, 0);
    assert_eq!(plan.paired[0].slot_offset_ms, 0.0);
    assert_eq!(plan.paired[1].radio_address, 2);
    assert_eq!(plan.paired[1].slot_index, 1);
    close(plan.paired[1].slot_offset_ms, plan.window_ms, 1e-6);
    for node in &plan_pairing(6, &spans(1), &PairingOptions::default()).paired {
        assert_eq!(Some(node.slot_index), slot_index(node.radio_address));
    }
}

#[test]
fn no_two_nodes_on_a_channel_share_a_slot() {
    let plan = plan_pairing(12, &spans(2), &PairingOptions::default());
    for a in &plan.paired {
        for b in &plan.paired {
            if a.node < b.node && a.channel == b.channel {
                assert!(!addresses_collide(a.radio_address, b.radio_address));
            }
        }
    }
}

#[test]
fn the_window_is_4_ms_by_default_and_another_is_honoured() {
    close(
        plan_pairing(1, &spans(1), &PairingOptions::default()).window_ms,
        3.998,
        5e-4,
    );
    let plan = plan_pairing(1, &spans(1), &legacy());
    close(plan.window_ms, 24.994, 5e-4);
    assert_eq!(plan.max_nodes_per_span, 8);
}

#[test]
fn level_spans_are_dealt_round_robin() {
    let plan = plan_pairing(6, &spans(3), &PairingOptions::default());
    let dealt: Vec<usize> = plan.paired.iter().map(|n| n.span).collect();
    assert_eq!(dealt, vec![0, 1, 2, 0, 1, 2]);
}

#[test]
fn each_channel_numbers_from_1() {
    let plan = plan_pairing(4, &spans(2), &PairingOptions::default());
    let on = |span: usize| -> Vec<u16> {
        plan.paired
            .iter()
            .filter(|n| n.span == span)
            .map(|n| n.radio_address)
            .collect()
    };
    assert_eq!(on(0), vec![1, 2]);
    assert_eq!(on(1), vec![1, 2]);
}

#[test]
fn spans_sharing_a_channel_share_its_addresses() {
    let plan = plan_pairing(4, &[15, 15], &PairingOptions::default());
    let mut addresses: Vec<u16> = plan.paired.iter().map(|n| n.radio_address).collect();
    addresses.sort();
    assert_eq!(addresses, vec![1, 2, 3, 4]);
}

#[test]
fn addresses_already_in_use_count_against_the_span_on_that_channel() {
    let options = PairingOptions {
        ids_in_use: BTreeMap::from([(11, BTreeSet::from([1, 2, 3]))]),
        ..PairingOptions::default()
    };
    let plan = plan_pairing(4, &spans(2), &options);
    let dealt: Vec<usize> = plan.paired.iter().map(|n| n.span).collect();
    assert_eq!(dealt, vec![1, 1, 1, 0]);
    let addresses: Vec<u16> = plan.paired.iter().map(|n| n.radio_address).collect();
    assert_eq!(addresses, vec![1, 2, 3, 4]);
}

#[test]
fn a_node_that_cannot_be_placed_is_reported_not_dropped() {
    let plan = plan_pairing(3, &[], &PairingOptions::default());
    assert!(plan.paired.is_empty());
    let nodes: Vec<usize> = plan.unpaired.iter().map(|u| u.node).collect();
    assert_eq!(nodes, vec![0, 1, 2]);
    assert_eq!(plan.unpaired[0].reason, UnpairedReason::NoSpan);
    assert_eq!(plan.unpaired[0].text, "no Span in the trial");
}

#[test]
fn placing_stops_when_every_span_is_full() {
    let plan = plan_pairing(10, &spans(1), &legacy());
    assert_eq!(plan.paired.len(), 8);
    assert_eq!(plan.unpaired.len(), 2);
    assert_eq!(plan.unpaired[0].reason, UnpairedReason::SpansFull);
    assert_eq!(plan.unpaired[0].text, "every Span is full (8 nodes each)");
}

#[test]
fn a_channel_runs_out_of_addresses_past_99() {
    // At 0.5 Hz a Span could poll 500, but a channel holds 99 addresses.
    let options = PairingOptions {
        sampling_hz: 0.5,
        ids_in_use: BTreeMap::from([(19, (1..=98).collect())]),
        ..PairingOptions::default()
    };
    let plan = plan_pairing(2, &[19], &options);
    assert_eq!(plan.paired[0].radio_address, 99);
    assert_eq!(plan.unpaired[0].reason, UnpairedReason::NoRadioId);
    assert_eq!(plan.unpaired[0].text, "no radio id free on channel 19");
}

#[test]
fn a_trial_limit_admits_one_node_past_itself() {
    // SpanManager.java:1043 refuses when paired > MAX_SHIMMERS_ALLOWED, before adding.
    let options = PairingOptions {
        max_nodes_in_trial: Some(4),
        ..PairingOptions::default()
    };
    let plan = plan_pairing(10, &spans(1), &options);
    assert_eq!(plan.paired.len(), 5);
    assert_eq!(plan.unpaired[0].reason, UnpairedReason::TrialLimit);
    assert_eq!(plan.unpaired[0].text, "trial limit of 4 nodes reached");
    assert_eq!(
        plan_pairing(20, &spans(1), &PairingOptions::default())
            .paired
            .len(),
        20
    );
}

#[test]
fn a_sweep_lasts_as_long_as_the_busiest_span_takes() {
    let plan = plan_pairing(9, &spans(3), &PairingOptions::default());
    assert_eq!(plan.paired.len(), 9);
    close(plan.sweep_duration_ms, 3.0 * plan.window_ms, 1e-6);
}

/// The sweep runs to the highest slot in use, not the count of addresses: with address 50 in use
/// and one node more at address 1, node 50 answers 49 windows after the broadcast.
#[test]
fn a_sweep_runs_to_the_highest_address_in_use_not_the_count_of_them() {
    let channel = spans(1)[0];
    let options = PairingOptions {
        ids_in_use: BTreeMap::from([(channel, BTreeSet::from([50u16]))]),
        ..PairingOptions::default()
    };
    let plan = plan_pairing(1, &[channel], &options);
    assert_eq!(plan.paired[0].radio_address, 1);
    close(plan.sweep_duration_ms, 50.0 * plan.window_ms, 1e-6);
}

#[test]
fn a_trial_over_the_survey_gives_each_span_a_quiet_channel_then_deals_the_nodes() {
    let reduced = accumulated(&survey_capture()).reduce().unwrap();
    let options = PairingOptions::default();
    let plan = plan_trial(&reduced, 2, 4, &all(), &options);
    let channels: Vec<u8> = plan.spans.iter().map(|s| s.channel).collect();
    assert_ne!(channels[0], channels[1]);
    assert_eq!(channels[0], 19);
    let dealt: Vec<usize> = plan.pairing.paired.iter().map(|n| n.span).collect();
    assert_eq!(dealt, vec![0, 1, 0, 1]);
    let addresses: Vec<u16> = plan
        .pairing
        .paired
        .iter()
        .map(|n| n.radio_address)
        .collect();
    assert_eq!(addresses, vec![1, 1, 2, 2]);

    let restricted = plan_trial(&reduced, 1, 1, &allowing(&[21, 22]), &options);
    assert!([21, 22].contains(&restricted.spans[0].channel));

    let short = plan_trial(&reduced, 2, 2, &allowing(&[19]), &options);
    assert!(short.spans[0].survey.is_some());
    assert_eq!(short.spans[1].survey, None);
    assert_eq!(short.spans[1].channel, CHANNEL_MIN);
    assert!(short.pairing.paired.iter().all(|n| n.span == 0));
}

#[test]
fn a_trial_ranks_by_the_metric_it_is_given() {
    // Channel 26's centre the quietest, with a spike beside it: by the centre, the Span gets 26.
    let centre = channel_scan_index(26);
    let scan = scan_at(-80.0, &[(centre, -88.0), (centre - 1, -19.0)]);
    let options = PairingOptions::default();
    assert_eq!(
        plan_trial(&scan, 1, 1, &by_centre(), &options).spans[0].channel,
        26
    );
    assert_ne!(
        plan_trial(&scan, 1, 1, &all(), &options).spans[0].channel,
        26
    );
}

#[test]
fn a_trial_with_no_reading_places_no_span_and_no_node() {
    // The application leaves the channels as they are after a scan that rated nothing
    // (SpanManager's spectrum handler, isAnyChannelRated, mIsSpectrumScanFailed).
    let scan = Spectrum::from_dbm(&vec![None; SPECTRUM_POINTS]).unwrap();
    let plan = plan_trial(&scan, 2, 3, &all(), &PairingOptions::default());
    assert!(plan.spans.iter().all(|s| s.survey.is_none()));
    assert!(plan.pairing.paired.is_empty());
    assert!(plan
        .pairing
        .unpaired
        .iter()
        .all(|u| u.reason == UnpairedReason::NoSpan));
}
