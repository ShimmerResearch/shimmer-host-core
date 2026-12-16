/**
 * A NeuroLynQ trial's plan through NeuroLynqPlanner and SpectrumAccumulator (C ABI 42): the slot
 * arithmetic and the window fitted from replies, the channels a spectrum rates and ranks, a survey of
 * 201 sweeps captured from a Span (tests/data/neurolynq_channel_survey.txt), and the nodes dealt
 * across the Spans; the same inputs and results as the library's own tests (tests/neurolynq_plan.rs);
 * and each code as the header defines it.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { loadWasm } from "../src/wasm.ts";
import {
  ChannelMetric,
  NeuroLynqPlanner,
  PAIRING_DEFAULTS,
  SPECTRUM_SURVEY_DEFAULTS,
  UnpairedReason,
  type ChannelSurveyEntry,
  type Spectrum,
} from "../src/neurolynq.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const planner = new NeuroLynqPlanner(lib);
const header = await readFile(new URL("include/shimmer_host_core.h", root), "utf8");

const POINTS = 86;
const scanIndex = (channel: number) => 5 + 5 * (channel - 11);

/** A flat floor, with some channels' centres set. */
function spectrumWith(loud: Record<number, number>, floorDbm = -95): (number | null)[] {
  const s = new Array<number | null>(POINTS).fill(floorDbm);
  for (const [channel, dbm] of Object.entries(loud)) s[scanIndex(Number(channel))] = dbm;
  return s;
}

/** The captured survey: its sweeps, as SPECTRUM events give them, and what was worked out on the
 * bench when it was captured. */
const capture = await (async () => {
  const text = await readFile(new URL("tests/data/neurolynq_channel_survey.txt", root), "utf8");
  const sweeps: Spectrum[] = [];
  const picks = new Map<string, [number, number]>();
  const busiest: [number, number, number][] = [];
  for (const line of text.split(/\r?\n/)) {
    const [kind, ...rest] = line.split(" ");
    if (kind === "sweep") {
      sweeps.push(
        Array.from(rest, (h) => {
          const raw = (parseInt(h, 16) << 24) >> 24;
          return raw === -128 ? null : raw - 45;
        }),
      );
    } else if (kind === "verdict") {
      picks.set(rest[0]!, [Number(rest[1]), Number(rest[2])]);
    } else if (kind === "busiest") {
      busiest.push([Number(rest[0]), Number(rest[1]), Number(rest[2])]);
    }
  }
  return { sweeps, surveyPick: picks.get("survey")!, firstSweepPick: picks.get("first_sweep")!, busiest };
})();

function reduced(): (number | null)[] {
  const survey = planner.spectrumAccumulator();
  try {
    for (const s of capture.sweeps) survey.add(s);
    return survey.reduce();
  } finally {
    survey.close();
  }
}

const entry = (s: Spectrum, channel: number): ChannelSurveyEntry =>
  planner.surveyChannels(s).find((e) => e.channel === channel)!;

// --- Slots -----------------------------------------------------------------------------------

test("a node's slot is its address's low byte less one, as the GQ firmware takes it", () => {
  assert.equal(planner.slotIndex(0x0001), 0);
  assert.equal(planner.slotIndex(0x0103), 2);
  assert.equal(planner.slotIndex(0x0000), null);
  assert.equal(planner.slotIndex(0x0100), null);
  assert.throws(() => planner.slotIndex(0x10000), RangeError);
  assert.equal(planner.addressesCollide(0x0003, 0x0103), true);
  assert.equal(planner.addressesCollide(1, 0x0100), true);
  assert.equal(planner.addressesCollide(1, 2), false);
});

test("a slot's offset is its index times the window, and ticks round-trip", () => {
  const w = planner.windowMsFromTicks(131);
  assert.ok(Math.abs(w - 3.998) < 0.001);
  assert.equal(planner.windowMsFromTicks(32768), 1000);
  assert.ok(Number.isNaN(planner.windowMsFromTicks(65536)));
  assert.equal(planner.expectedSlotOffsetMs(1, w), 0);
  assert.equal(planner.expectedSlotOffsetMs(4, w), 3 * w);
  assert.equal(planner.expectedSlotOffsetMs(0, w), null);
  assert.equal(planner.ticksFromWindowMs(4), 131);
  assert.equal(planner.ticksFromWindowMs(25), 819);
  assert.equal(planner.ticksFromWindowMs(planner.windowMsFromTicks(820)), 820);
  assert.equal(planner.ticksFromWindowMs(1e9), 65535);
  assert.equal(planner.sweepDurationMs([1, 2, 5], 4), 20);
  assert.equal(planner.sweepDurationMs([], 4), 0);
});

test("the fit recovers the window and the pipeline's delay, and needs two slots", () => {
  const observations = [1, 2, 3, 4, 5].flatMap((address) => [
    { address, offsetMs: 7 + 4 * (address - 1) + 0.1 },
    { address, offsetMs: 7 + 4 * (address - 1) - 0.1 },
  ]);
  const fit = planner.inferWindowMs(observations)!;
  assert.ok(Math.abs(fit.windowMs - 4) < 1e-9);
  assert.ok(Math.abs(fit.interceptMs - 7) < 1e-9);
  assert.equal(fit.slots, 5);
  assert.ok(Math.abs(fit.residualMs - 0.1) < 1e-9);
  assert.equal(planner.inferWindowMs([{ address: 1, offsetMs: 3 }, { address: 0x0101, offsetMs: 4 }]), null);
  assert.equal(planner.inferWindowMs([]), null);
});

/** Twenty broadcasts to two ShimmerGQ nodes at addresses 1 and 2, window 131 ticks, through a
 * Span's FT2232H: each reply's offset after its broadcast, node 1's then node 2's, with the latency
 * timer at 16 ms, then at 1 ms (the first not kept). */
const LATENCY_16MS = [
  [26.47, 26.47], [6.548, 22.549], [13.25, 14.009], [16.97, 17.541], [4.211, 20.181],
  [7.466, 8.137], [13.655, 14.64], [3.475, 19.499], [9.408, 10.423], [14.42, 15.209],
  [16.988, 16.988], [7.769, 8.777], [11.836, 11.836], [16.006, 16.623], [16.117, 17.085],
  [4.851, 20.77], [6.772, 22.767], [11.029, 12.123], [15.369, 15.369], [5.458, 21.391],
] as const;
const LATENCY_1MS = [
  [3.548, 7.527], [3.758, 7.67], [3.256, 7.259], [3.922, 7.912], [3.437, 7.396],
  [3.286, 7.276], [2.985, 7.005], [3.853, 7.788], [3.144, 7.194], [4.014, 7.876],
  [3.971, 7.965], [4.101, 7.91], [3.46, 7.434], [4.018, 7.89], [3.541, 7.553],
  [3.607, 7.655], [3.278, 7.406], [3.07, 7.069], [3.621, 7.615],
] as const;
const fitOf = (polls: readonly (readonly [number, number])[]) =>
  planner.inferWindowMs(
    polls.flatMap(([one, two]) => [
      { address: 1, offsetMs: one },
      { address: 2, offsetMs: two },
    ]),
  )!;

test("through a bridge's 16 ms latency timer the fit's residual is larger than its window; at 1 ms it is the window", () => {
  const close = (a: number, b: number) => assert.ok(Math.abs(a - b) < 5e-4, `${a} is not ${b}`);
  const coarse = fitOf(LATENCY_16MS);
  close(coarse.windowMs, 5.216);
  close(coarse.residualMs, 5.24);
  const fine = fitOf(LATENCY_1MS);
  close(fine.windowMs, 3.975);
  close(fine.interceptMs, 3.572);
  close(fine.residualMs, 0.315);
  assert.equal(fine.slots, 2);
});

// --- Channels --------------------------------------------------------------------------------

test("the sixteen channels sit 5 MHz apart from 2405, each on its point of the spectrum", () => {
  assert.equal(planner.channelFrequencyMHz(11), 2405);
  assert.equal(planner.channelFrequencyMHz(26), 2480);
  assert.equal(planner.channelScanIndex(11), 5);
  assert.equal(planner.channelScanIndex(26), 80);
  assert.ok(Number.isNaN(planner.channelFrequencyMHz(10)));
  const survey = planner.surveyChannels(spectrumWith({}));
  assert.deepEqual(
    survey.map((e) => e.channel),
    Array.from({ length: 16 }, (_, i) => 11 + i),
  );
});

test("a channel is rated across its occupied bandwidth, not its centre alone", () => {
  const s = spectrumWith({ 15: -95 }, -90);
  s[scanIndex(15) - 1] = -40;
  s[scanIndex(15) + 1] = -40;
  const e = entry(s, 15);
  assert.equal(e.rssiDbm, -95);
  assert.equal(e.rssiRaw, -50);
  assert.equal(e.occupiedDbm, -40);
  assert.deepEqual(e.neighbourhoodDbm, [-90, -40, -95, -40, -90]);
  assert.equal(planner.rankChannels(s).at(-1)!.channel, 15);
  assert.equal(planner.quietestChannel(s, { metric: "centre" })!.channel, 15);
});

test("a point not measured is no reading, and leaves its channel unrated and last", () => {
  const s = spectrumWith({}, -90);
  s[scanIndex(12)] = null;
  const e = entry(s, 12);
  assert.equal(e.rssiDbm, null);
  assert.equal(e.rssiRaw, null);
  assert.equal(e.occupiedDbm, null);
  assert.equal(planner.rankChannels(s).at(-1)!.channel, 12);
  const beside = spectrumWith({}, -90);
  beside[scanIndex(20) + 1] = null;
  assert.equal(entry(beside, 20).occupiedDbm, null);
  assert.throws(() => planner.surveyChannels([-90]), RangeError);
});

test("the quietest goes first, a tie to 15, 20, 25 or 26 and then the lower channel", () => {
  assert.deepEqual(
    planner.rankChannels(spectrumWith({})).map((e) => e.channel),
    [15, 20, 25, 26, 11, 12, 13, 14, 16, 17, 18, 19, 21, 22, 23, 24],
  );
  const s = spectrumWith({ 11: -40, 12: -60 });
  const ranked = planner.rankChannels(s).map((e) => e.channel);
  assert.deepEqual([ranked[0], ranked.at(-2), ranked.at(-1)], [15, 12, 11]);
  assert.deepEqual(
    planner.rankChannels(s, { allowed: [11, 12, 27] }).map((e) => e.channel),
    [12, 11],
  );
  assert.equal(planner.quietestChannel(s, { allowed: [] }), null);
  assert.throws(() => planner.rankChannels(s, { metric: "loudest" as "centre" }), RangeError);
});

test("no reading at all rates nothing, picks nothing and assigns nothing", () => {
  const none = new Array<number | null>(POINTS).fill(null);
  assert.equal(planner.isAnyChannelRated(none), false);
  assert.equal(planner.quietestChannel(none), null);
  assert.deepEqual([...planner.assignChannelsToSpans(none, ["a", "b"]).values()], [null, null]);
  assert.equal(planner.isAnyChannelRated(spectrumWith({})), true);
});

test("each Span gets a different channel, quietest first, and null once they run out", () => {
  const s = spectrumWith({ 11: -40, 12: -60 });
  const assigned = planner.assignChannelsToSpans(s, ["a", "b", "c"], { allowed: [11, 12, 13, 14] });
  assert.deepEqual(
    [...assigned].map(([id, e]) => [id, e?.channel ?? null]),
    [
      ["a", 13],
      ["b", 14],
      ["c", 12],
    ],
  );
  const few = planner.assignChannelsToSpans(s, ["a", "b", "c"], { allowed: [13, 14] });
  assert.equal(few.get("c"), null);
});

// --- The survey ------------------------------------------------------------------------------

test("a survey of a percentile outside 0 to 100, or NaN, is refused before the core is asked", () => {
  for (const percentile of [NaN, 0, -1, 100.5, Infinity]) {
    assert.throws(() => planner.spectrumAccumulator({ percentile }), RangeError, String(percentile));
  }
  planner.spectrumAccumulator({ percentile: 100 }).close();
});

test("a survey completes one sweep after its threshold, not on it, and reports its progress", () => {
  const survey = planner.spectrumAccumulator({ samplesToGet: 3 });
  try {
    assert.equal(survey.samplesToGet, 3);
    assert.equal(survey.percentile, SPECTRUM_SURVEY_DEFAULTS.PERCENTILE);
    assert.throws(() => survey.reduce(), /no sweeps accumulated/);
    for (let i = 0; i < 3; i++) survey.add(spectrumWith({}));
    assert.equal(survey.complete, false);
    assert.equal(survey.progress, 0.75);
    survey.add(spectrumWith({}));
    assert.equal(survey.complete, true);
    assert.equal(survey.progress, 1);
    assert.equal(survey.sweeps, 4);
    assert.throws(() => survey.add([-90, -90]), RangeError);
  } finally {
    survey.close();
  }
});

test("a survey takes the 99th percentile, and leaves out a point read in fewer than half the sweeps", () => {
  const survey = planner.spectrumAccumulator({ samplesToGet: 9 });
  try {
    for (let i = 0; i < 10; i++) {
      const s = spectrumWith({ 20: -95 + i });
      if (i < 6) s[scanIndex(12)] = null;
      survey.add(s);
    }
    const r = survey.reduce();
    assert.equal(r[scanIndex(12)], null);
    // The legacy estimate at 99 of ten samples: the position 10.89, past the last, so the largest.
    assert.equal(r[scanIndex(20)], -86);
    assert.equal(r[scanIndex(11)], -95);
  } finally {
    survey.close();
  }
});

test("the captured survey ranks on 201 sweeps, and finds busy channels one sweep called quiet", () => {
  assert.equal(capture.sweeps.length, 201);
  const r = reduced();
  for (const [channel, p99, first] of capture.busiest) {
    assert.ok(Math.abs(entry(r, channel).rssiDbm! - p99) <= 0.5, `channel ${channel}`);
    assert.equal(entry(capture.sweeps[0]!, channel).rssiDbm, first);
  }
  const best = planner.quietestChannel(r)!;
  assert.equal(best.channel, capture.surveyPick[0]);
  assert.ok(Math.abs(best.rssiDbm! - capture.surveyPick[1]) <= 0.05);
  // One sweep is nearly flat, so its pick falls to the tie-break.
  assert.equal(planner.quietestChannel(capture.sweeps[0]!)!.channel, 25);
  assert.equal(entry(capture.sweeps[0]!, capture.firstSweepPick[0]).rssiDbm, capture.firstSweepPick[1]);
  const channels = [...planner.assignChannelsToSpans(r, ["a", "b", "c"]).values()].map((e) => e!.channel);
  assert.equal(new Set(channels).size, 3);
  for (const [busy] of capture.busiest) assert.ok(!channels.includes(busy));
});

// --- Pairing ---------------------------------------------------------------------------------

const ids = (n: number, prefix = "n") => Array.from({ length: n }, (_, i) => `${prefix}${i}`);

test("one Span polls 1 / (rate x window) nodes, and none for nonsense", () => {
  assert.equal(planner.maxNodesPerSpan(5, 4), 50);
  assert.equal(planner.maxNodesPerSpan(5, planner.windowMsFromTicks(819)), 8);
  assert.equal(planner.maxNodesPerSpan(0, 4), 0);
  assert.equal(planner.maxNodesPerSpan(5, -1), 0);
  assert.equal(PAIRING_DEFAULTS.MAX_RADIO_ID, 99);
});

test("nodes are dealt round-robin, numbered per channel from 1, each in its own slot", () => {
  const spans = [
    { spanId: "a", channel: 15 },
    { spanId: "b", channel: 20 },
  ];
  const plan = planner.planPairing(ids(4), spans);
  assert.deepEqual(
    plan.paired.map((n) => [n.nodeId, n.spanId, n.channel, n.radioAddress, n.slotIndex]),
    [
      ["n0", "a", 15, 1, 0],
      ["n1", "b", 20, 1, 0],
      ["n2", "a", 15, 2, 1],
      ["n3", "b", 20, 2, 1],
    ],
  );
  assert.equal(plan.paired[2]!.slotOffsetMs, plan.windowMs);
  assert.equal(plan.maxNodesPerSpan, 50);
  assert.equal(plan.sweepDurationMs, 2 * plan.windowMs);
  // Two Spans on one channel share its addresses.
  const shared = planner.planPairing(ids(2), [
    { spanId: "a", channel: 15 },
    { spanId: "b", channel: 15 },
  ]);
  assert.deepEqual(
    shared.paired.map((n) => n.radioAddress),
    [1, 2],
  );
});

test("addresses in use, a full Span, a trial limit and no Span are each said, not dropped", () => {
  const used = planner.planPairing(ids(2), [{ spanId: "a", channel: 15 }], {
    idsInUseByChannel: new Map([[15, new Set([1, 2, 4])]]),
  });
  assert.deepEqual(
    used.paired.map((n) => n.radioAddress),
    [3, 5],
  );
  const full = planner.planPairing(ids(10), [{ spanId: "a", channel: 15 }], { responseWindowTicks: 819 });
  assert.equal(full.paired.length, 8);
  assert.deepEqual(full.unpaired[0], {
    nodeId: "n8",
    reason: "every Span is full (8 nodes each)",
    code: UnpairedReason.SPANS_FULL,
  });
  const limited = planner.planPairing(ids(10), [{ spanId: "a", channel: 15 }], { maxNodesInTrial: 4 });
  assert.equal(limited.paired.length, 5);
  assert.equal(limited.unpaired[0]!.code, UnpairedReason.TRIAL_LIMIT);
  assert.equal(limited.unpaired[0]!.reason, "trial limit of 4 nodes reached");
  const none = planner.planPairing(ids(1), []);
  assert.deepEqual(none.unpaired, [{ nodeId: "n0", reason: "no Span in the trial", code: UnpairedReason.NO_SPAN }]);
  assert.throws(() => planner.planPairing(ids(1), [{ spanId: "a", channel: 15 }], { samplingHz: 0 }), RangeError);
  assert.throws(() => planner.planPairing(ids(1), [{ spanId: "a", channel: 300 }]), RangeError);
});

test("a trial's plan gives each Span its own quiet channel, then deals the nodes", () => {
  const r = reduced();
  const plan = planner.planTrial(r, ["a", "b"], ids(4));
  assert.equal(plan.spans[0]!.channel, capture.surveyPick[0]);
  assert.equal(plan.spans[0]!.survey!.channel, plan.spans[0]!.channel);
  assert.notEqual(plan.spans[1]!.channel, plan.spans[0]!.channel);
  assert.deepEqual(
    plan.pairing.paired.map((n) => [n.spanId, n.radioAddress]),
    [
      ["a", 1],
      ["b", 1],
      ["a", 2],
      ["b", 2],
    ],
  );
  // Only one channel allowed: the second Span is left on 11 without one, and takes no nodes.
  const one = planner.planTrial(r, ["a", "b"], ids(2), { allowed: [19] });
  assert.equal(one.spans[1]!.survey, null);
  assert.equal(one.spans[1]!.channel, 11);
  assert.deepEqual(new Set(one.pairing.paired.map((n) => n.spanId)), new Set(["a"]));
  // No reading at all: no Span is placed.
  const blind = planner.planTrial(new Array(POINTS).fill(null), ["a"], ids(1));
  assert.equal(blind.spans[0]!.survey, null);
  assert.equal(blind.pairing.unpaired[0]!.code, UnpairedReason.NO_SPAN);
});

// --- The header ------------------------------------------------------------------------------

test("each code is the header's", () => {
  const defined = (name: string) => {
    const m = header.match(new RegExp(`^#define ${name} (0x[0-9A-Fa-f]+|\\d+)`, "m"));
    assert.ok(m, `the header defines ${name}`);
    return Number(m[1]);
  };
  assert.equal(defined("SHIMMER_NEUROLYNQ_CHANNEL_METRIC_OCCUPIED"), ChannelMetric.OCCUPIED);
  assert.equal(defined("SHIMMER_NEUROLYNQ_CHANNEL_METRIC_CENTRE"), ChannelMetric.CENTRE);
  for (const [name, code] of Object.entries(UnpairedReason)) assert.equal(defined(`SHIMMER_NEUROLYNQ_UNPAIRED_${name}`), code);
  assert.equal(defined("SHIMMER_NEUROLYNQ_SURVEY_SAMPLES_TO_GET"), SPECTRUM_SURVEY_DEFAULTS.SAMPLES_TO_GET);
  assert.equal(defined("SHIMMER_NEUROLYNQ_SURVEY_PERCENTILE"), SPECTRUM_SURVEY_DEFAULTS.PERCENTILE);
  assert.equal(defined("SHIMMER_NEUROLYNQ_CHANNELS_ALL"), 0x07fff800);
  const items = { FREQUENCY_MHZ: 0, SCAN_INDEX: 1, RSSI_DBM: 2, RSSI_RAW: 3, OCCUPIED_DBM: 4, NEIGHBOURHOOD_DBM: 5 };
  for (const [name, code] of Object.entries(items)) assert.equal(defined(`SHIMMER_NEUROLYNQ_CHANNEL_${name}`), code);
  const trial = {
    WINDOW_TICKS: 0,
    SAMPLING_HZ: 1,
    MAX_NODES: 2,
    MAX_NODES_PER_SPAN: 0,
    PLAN_WINDOW_MS: 1,
    SWEEP_DURATION_MS: 2,
    SPAN_CHANNEL: 0,
    SPAN_PLACED: 1,
    NODE_SPAN: 0,
    NODE_CHANNEL: 1,
    NODE_RADIO_ADDRESS: 2,
    NODE_SLOT_INDEX: 3,
    NODE_SLOT_OFFSET_MS: 4,
    NODE_UNPAIRED_REASON: 5,
  };
  for (const [name, code] of Object.entries(trial)) assert.equal(defined(`SHIMMER_NEUROLYNQ_TRIAL_${name}`), code);
});
