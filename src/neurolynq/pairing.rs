//! Pairing nodes to Spans and numbering them into slots: the other half of what the NeuroLynQ
//! desktop application does when a trial starts. `plan_trial` is the whole of it: the channels
//! from a survey (`channels`), then the nodes dealt across the Spans and numbered.
//!
//! A node's number is its radio address, and its address is its slot: address 1 answers a
//! broadcast at once, address 2 one window later (`slots`). The application's allocator is the
//! reference, ConsensysApi `managers/spanManager/SpanManager.java` on Shimmer-Advance-API's master:
//! - :1009-1039 `performAssignShimmerToBestSpan`: a Span chosen, the next free address on its
//!   channel taken, and written to the node.
//! - :1041-1071 `getSpanWithLeastSlaves`: the Span with the fewest nodes that has room; the first
//!   listed keeps a tie, which deals the nodes round-robin when the Spans start level.
//! - :1103-1119 `getNextAvailableRadioId`: the lowest address in 1 to 99 not in use **on the
//!   channel**.
//! - :117, :1588 `MAX_SHIMMERS_PER_SPAN = 1 / (polling rate x window)`: 50 at 5 Hz and 4 ms, 8 at
//!   25 ms.
//!
//! Two of its behaviours are kept as they are, since a plan exists to say what a trial will do:
//! - **Addresses belong to the channel, not the Span.** Two Spans on one channel share one set of
//!   addresses and so one set of slots, which is right on the air, where they would collide
//!   otherwise; and a Span's load is the addresses in use on its channel, those a trial already
//!   holds included.
//! - **A trial limit of N admits N + 1 nodes.** The application refuses a node once the count is
//!   already past the limit, checked before the node is added (:1043), so the node that reaches it
//!   is still placed.

use std::collections::{BTreeMap, BTreeSet};

use super::channels::{assign_channels, ChannelSelection, ChannelSurveyEntry, Spectrum};
use super::radio::{slot_index, window_ms_from_ticks, CHANNEL_MIN, WINDOW_TICKS_NEUROLYNQ};
use super::slots::sweep_duration_ms;

/// The first address the allocator gives, slot 0 (SpanManager.java:1107).
pub const FIRST_RADIO_ID: u16 = 1;
/// The last it tries; past it, a channel has no address free (:1107, `i < 100`).
pub const MAX_RADIO_ID: u16 = 99;
/// The polling rate a Span's capacity is worked out from (SpanManager.java `mSamplingFreq`).
pub const SAMPLING_HZ: f64 = 5.0;

/// How many nodes one Span polls: `1 / (polling rate x window)`, truncated. 50 at 5 Hz and a 4 ms
/// window, 8 at 25 ms; 0 for a rate or a window that is not positive.
pub fn max_nodes_per_span(sampling_hz: f64, window_ms: f64) -> u32 {
    if sampling_hz.is_nan() || window_ms.is_nan() || sampling_hz <= 0.0 || window_ms <= 0.0 {
        return 0;
    }
    (1.0 / (sampling_hz * (window_ms / 1000.0))) as u32
}

/// What a plan works to.
#[derive(Debug, Clone, PartialEq)]
pub struct PairingOptions {
    /// The window the nodes hold, in ticks: the NeuroLynQ 131 (4 ms) by default.
    pub window_ticks: u16,
    /// The polling rate the capacity is worked out from: 5 Hz by default.
    pub sampling_hz: f64,
    /// A limit on the trial's nodes, as the application's licence sets `MAX_SHIMMERS_ALLOWED`;
    /// None for none. A limit of N admits N + 1 (the module's header).
    pub max_nodes_in_trial: Option<u32>,
    /// The addresses already in use, by channel, so that a plan can extend a trial already part
    /// assigned.
    pub ids_in_use: BTreeMap<u8, BTreeSet<u16>>,
}

impl Default for PairingOptions {
    fn default() -> Self {
        PairingOptions {
            window_ticks: WINDOW_TICKS_NEUROLYNQ,
            sampling_hz: SAMPLING_HZ,
            max_nodes_in_trial: None,
            ids_in_use: BTreeMap::new(),
        }
    }
}

/// A node placed on a Span.
#[derive(Debug, Clone, PartialEq)]
pub struct PairedNode {
    /// The node's place in the list given.
    pub node: usize,
    /// The Span's place in the list given.
    pub span: usize,
    pub channel: u8,
    /// The address written to the node, 1 to 99.
    pub radio_address: u16,
    /// The address less one: the window it answers a broadcast in.
    pub slot_index: u8,
    /// When it answers a broadcast, in milliseconds after it.
    pub slot_offset_ms: f64,
}

/// Why a node was not placed; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnpairedReason {
    /// There is no Span in the trial.
    NoSpan = 0,
    /// The trial's limit was passed.
    TrialLimit = 1,
    /// Every Span holds as many nodes as it can poll.
    SpansFull = 2,
    /// The chosen Span's channel has no address free in 1 to 99.
    NoRadioId = 3,
}

/// A node not placed.
#[derive(Debug, Clone, PartialEq)]
pub struct UnpairedNode {
    pub node: usize,
    pub reason: UnpairedReason,
    /// What a person reads: "no Span in the trial", "trial limit of 4 nodes reached", "every Span
    /// is full (8 nodes each)", "no radio id free on channel 19".
    pub text: String,
}

/// What `plan_pairing` decided.
#[derive(Debug, Clone, PartialEq)]
pub struct PairingPlan {
    /// In the order the nodes were given.
    pub paired: Vec<PairedNode>,
    pub unpaired: Vec<UnpairedNode>,
    /// Each Span's capacity at this window and polling rate.
    pub max_nodes_per_span: u32,
    pub window_ms: f64,
    /// How long a broadcast's answers take on the slowest Span: the highest slot in use on its
    /// channel, plus one, times the window (`slots::sweep_duration_ms`), however many addresses
    /// below it are in use. The Spans poll in parallel, each on its own channel.
    pub sweep_duration_ms: f64,
}

/// Deals `node_count` nodes across Spans on these channels, in the order given, each to the Span
/// with the fewest nodes that has room, and numbers each with the lowest address free on that
/// Span's channel.
pub fn plan_pairing(
    node_count: usize,
    span_channels: &[u8],
    options: &PairingOptions,
) -> PairingPlan {
    let window_ms = window_ms_from_ticks(options.window_ticks);
    let per_span = max_nodes_per_span(options.sampling_hz, window_ms);
    let mut in_use = options.ids_in_use.clone();
    let load = |in_use: &BTreeMap<u8, BTreeSet<u16>>, channel: u8| {
        in_use.get(&channel).map_or(0, |ids| ids.len())
    };
    let mut paired = Vec::new();
    let mut unpaired = Vec::new();
    for node in 0..node_count {
        let refuse = |reason: UnpairedReason, text: String| UnpairedNode { node, reason, text };
        if span_channels.is_empty() {
            unpaired.push(refuse(
                UnpairedReason::NoSpan,
                "no Span in the trial".to_string(),
            ));
            continue;
        }
        if let Some(limit) = options.max_nodes_in_trial {
            if paired.len() > limit as usize {
                unpaired.push(refuse(
                    UnpairedReason::TrialLimit,
                    format!("trial limit of {} nodes reached", limit),
                ));
                continue;
            }
        }
        // The fewest, of those with room; the first listed keeps a tie.
        let mut best: Option<(usize, usize)> = None;
        for (span, &channel) in span_channels.iter().enumerate() {
            let count = load(&in_use, channel);
            if count >= per_span as usize {
                continue;
            }
            if best.is_none_or(|(_, fewest)| count < fewest) {
                best = Some((span, count));
            }
        }
        let Some((span, _)) = best else {
            unpaired.push(refuse(
                UnpairedReason::SpansFull,
                format!("every Span is full ({} nodes each)", per_span),
            ));
            continue;
        };
        let channel = span_channels[span];
        let used = in_use.entry(channel).or_default();
        let Some(radio_address) = (FIRST_RADIO_ID..=MAX_RADIO_ID).find(|id| !used.contains(id))
        else {
            unpaired.push(refuse(
                UnpairedReason::NoRadioId,
                format!("no radio id free on channel {}", channel),
            ));
            continue;
        };
        used.insert(radio_address);
        let slot = slot_index(radio_address).unwrap_or(0);
        paired.push(PairedNode {
            node,
            span,
            channel,
            radio_address,
            slot_index: slot,
            slot_offset_ms: f64::from(slot) * window_ms,
        });
    }
    let sweep_duration_ms = span_channels
        .iter()
        .map(|c| {
            let ids: Vec<u16> = in_use
                .get(c)
                .map_or(Vec::new(), |ids| ids.iter().copied().collect());
            sweep_duration_ms(&ids, window_ms)
        })
        .fold(0.0, f64::max);
    PairingPlan {
        paired,
        unpaired,
        max_nodes_per_span: per_span,
        window_ms,
        sweep_duration_ms,
    }
}

/// A Span as a trial plan places it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedSpan {
    /// Its channel; 11 when it got none.
    pub channel: u8,
    /// How the survey rated the channel it got; None when it got none.
    pub survey: Option<ChannelSurveyEntry>,
}

/// What `plan_trial` decided.
#[derive(Debug, Clone, PartialEq)]
pub struct TrialPlan {
    /// In the order the Spans were given.
    pub spans: Vec<PlannedSpan>,
    /// Each `PairedNode::span` is a place in `spans`.
    pub pairing: PairingPlan,
}

/// A trial's start, whole: each of `span_count` Spans given a channel from the spectrum
/// (`channels::assign_channels`), then `node_count` nodes dealt across the Spans that got one and
/// numbered. The spectrum should be a survey's (`SpectrumAccumulator::reduce`): a single sweep
/// can pick a measurably worse channel. A Span left without a channel takes no nodes.
pub fn plan_trial(
    spectrum: &Spectrum,
    span_count: usize,
    node_count: usize,
    selection: &ChannelSelection,
    options: &PairingOptions,
) -> TrialPlan {
    let spans: Vec<PlannedSpan> = assign_channels(spectrum, span_count, selection)
        .into_iter()
        .map(|survey| PlannedSpan {
            channel: survey.as_ref().map_or(CHANNEL_MIN, |e| e.channel),
            survey,
        })
        .collect();
    let placed: Vec<usize> = (0..spans.len())
        .filter(|&i| spans[i].survey.is_some())
        .collect();
    let channels: Vec<u8> = placed.iter().map(|&i| spans[i].channel).collect();
    let mut pairing = plan_pairing(node_count, &channels, options);
    for node in &mut pairing.paired {
        node.span = placed[node.span];
    }
    TrialPlan { spans, pairing }
}
