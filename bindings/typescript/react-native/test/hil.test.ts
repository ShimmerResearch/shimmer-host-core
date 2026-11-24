/**
 * The example app's HIL mode (example/src/hil) offline: its launch link, the Python HIL's stream
 * checks ported, the report and its log line, the host script's parsing, and the runner itself on
 * the recorded sensor (TraceSensor), which touches no hardware.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { TraceSensor } from "@shimmerresearch/logandstream";
import { loadWasm } from "@shimmerresearch/logandstream/wasm";

import {
  effectiveRateHz,
  failures,
  figures,
  newStream,
  timelineFaults,
  wraps,
  type Stream,
} from "../example/src/hil/checks.ts";
import { isHilLink, parseHilLink } from "../example/src/hil/options.ts";
import { MAX_LINE_BYTES, REPORT_PREFIX, Results, reportLine, utf8Length, type Report } from "../example/src/hil/report.ts";
import { Hil, ITEMS, NOT_COVERED } from "../example/src/hil/runner.ts";
// @ts-expect-error: a script, with no types
import { finish, findReport, outDir, parse, progressLines } from "../example/scripts/hil-android.mjs";

const root = new URL("../../../../", import.meta.url);

/** A stream at `rateHz` of `n` samples, a tick period apart, arriving on time, at rest. */
function steady(rateHz: number, n: number, start = 0): Stream {
  const s = newStream(rateHz);
  const period = Math.round(32768 / rateHz);
  for (let i = 0; i < n; i++) {
    s.ticks.push((start + i * period) % 2 ** 24);
    s.arrived.push(i / rateHz);
    s.accel.push([0, 0, 9.81]);
    s.calibratedMs.push(((start + i * period) * 1000) / 32768);
  }
  return s;
}

test("the launch link: the unit, the opt-ins, the items and the numbers", () => {
  assert.ok(isHilLink("logandstream://hil?unit=Shimmer3R-2F31"));
  assert.ok(isHilLink("logandstream://hil"));
  assert.ok(!isHilLink("logandstream://test"));
  assert.ok(!isHilLink("logandstream://hilly"));
  assert.ok(!isHilLink(null));
  assert.deepEqual(parseHilLink("logandstream://hil?unit=Shimmer3R-2F31"), {
    unit: "Shimmer3R-2F31",
    write: false,
    long: false,
    items: null,
    accelToleranceMs2: 1,
    settleS: 8,
  });
  const o = parseHilLink("logandstream://hil?unit=Shimmer3-3E36&write=1&long=true&items=stream.rest%2C%20smoke.quick&accel=1.5&settle=0");
  assert.equal(o.write, true);
  assert.equal(o.long, true);
  assert.deepEqual(o.items, ["stream.rest", "smoke.quick"]);
  assert.equal(o.accelToleranceMs2, 1.5);
  assert.equal(o.settleS, 0);
  assert.equal(parseHilLink("logandstream://hil?unit=X&write=0").write, false);
  assert.throws(() => parseHilLink("logandstream://hil"), /names no unit/);
  assert.throws(() => parseHilLink("logandstream://hil?unit=X&accel=lots"), /not a number/);
});

test("the rate a unit samples at: a Shimmer3R's odd divider samples a tick early (DEV-1238)", () => {
  assert.equal(effectiveRateHz("shimmer3", 51.2), 32768 / 640);
  assert.equal(effectiveRateHz("shimmer3r", 512), 32768 / 64);
  // 32768 / 100 = 327.68: divider 328, even on either.
  assert.equal(effectiveRateHz("shimmer3r", 100), 32768 / 328);
  // 32768 / 30 = 1092.3: divider 1092, even; 32768 / 10.24 = 3200; 32768 / 1000 = 33, odd.
  assert.equal(effectiveRateHz("shimmer3", 1000), 32768 / 33);
  assert.equal(effectiveRateHz("shimmer3r", 1000), 32768 / 32);
});

test("a steady stream at rest passes every check", () => {
  const f = figures(steady(51.2, 1024), "shimmer3r");
  assert.equal(f.samples, 1024);
  assert.equal(f.missing, 0);
  assert.equal(f.repeated, 0);
  assert.ok(Math.abs(f.measuredHz - 51.2) < 1e-9);
  assert.ok(Math.abs(f.accelMs2! - 9.81) < 1e-9);
  assert.deepEqual(failures(f), []);
});

test("loss, repeats, rate, silence and accel are each failed in words", () => {
  const s = steady(51.2, 200);
  // 10 samples dropped: one gap of 11 periods.
  s.ticks.splice(100, 10);
  s.arrived.splice(100, 10);
  s.ticks.push(s.ticks.at(-1)!); // a repeat
  s.arrived.push(s.arrived.at(-1)! + 1.5); // and 1.5 s of silence
  s.accel = s.accel.map(() => [0, 0, 7.5]);
  const f = figures(s, "shimmer3");
  assert.equal(f.missing, 10);
  assert.equal(f.repeated, 1);
  const p = failures(f);
  assert.equal(p.length, 4);
  assert.match(p[0]!, /^10 samples missing \(4\.\d\d %, over 1 %\)$/);
  assert.match(p[1]!, /a timestamp repeated 1 time/);
  assert.match(p[2]!, /went silent for 1\.5 s/);
  assert.match(p[3]!, /accel at rest is 7\.50 m\/s\^2, more than 1 from 9\.81/);
  // The smoke's limits: 20 % loss, 2 s silence, no accel check.
  assert.deepEqual(failures(f, { maxLossPercent: 20, maxSilenceS: 2, accelToleranceMs2: null }), [p[1]]);
  // A stream at the wrong rate.
  // Samples 51.2 Hz apart from a unit configured for 100 Hz.
  const wrongRate = failures(figures({ ...steady(51.2, 100), rateHz: 100 }, "shimmer3"));
  assert.ok(wrongRate.includes("the rate is 51.200 Hz, not 99.902"), wrongRate.join("; "));
  assert.deepEqual(failures(figures(newStream(51.2), "shimmer3")), ["only 0 sample(s) arrived"]);
});

test("the 3-byte counter's wrap: no loss across it, counted, and the library's unwrap compared", () => {
  // Off the wrap by half a period, so that no tick is 0 (which reads as unstamped).
  const s = steady(512, 2000, 2 ** 24 - 64 * 1000 + 32);
  assert.equal(wraps(s.ticks), 1);
  assert.equal(figures(s, "shimmer3r").missing, 0);
  // calibratedMs here steps straight through the wrap, as an unwrap should.
  assert.deepEqual(timelineFaults(s), []);
  // An unwrap that leaps 512 s back at the wrap.
  const wrong = { ...s, calibratedMs: s.ticks.map((t) => (t * 1000) / 32768) };
  const faults = timelineFaults(wrong);
  assert.equal(faults.length, 1);
  assert.match(faults[0]!, /^sample 1000: the timeline stepped -511998\.047 ms where the ticks stepped 1\.953 ms$/);
  // A tick of 0, never stamped, is held at the last time: not a fault.
  const unstamped = steady(512, 10, 64);
  unstamped.ticks[5] = 0;
  unstamped.calibratedMs[5] = unstamped.calibratedMs[4]!;
  assert.deepEqual(timelineFaults(unstamped), []);
});

test("an item is the worst of its runs: fail, then not_covered, then pass", () => {
  const r = new Results();
  r.record("b", "pass", "one");
  r.record("b", "not_covered", "two");
  r.record("a", "fail", "x");
  r.record("a", "pass", "y");
  r.record("c", "pass", "");
  assert.deepEqual(r.list(), [
    { id: "a", status: "fail", runs: 2, note: "x; y" },
    { id: "b", status: "not_covered", runs: 2, note: "one; two" },
    { id: "c", status: "pass", runs: 1, note: "" },
  ]);
  assert.equal(r.failed, true);
});

function report(results: Report["results"]): Report {
  return {
    schema: "shimmer-logandstream-hil-report/1",
    kind: "automated",
    binding: "react-native",
    subject: "test",
    commit: "unknown",
    library: { version: "0.1.0", abi: 19, path: null },
    os: "Android 15",
    bench: "unnamed",
    operator: "",
    created: "2026-01-01T00:00:00Z",
    duration_s: 1,
    units: [{ name: "Shimmer3R-0000", platform: "shimmer3r", mac: "", radio: "", transports: ["ble"], identity: null }],
    results,
  };
}

test("the report line fits a log entry: the longest notes are cut, and it parses back", () => {
  const short = report([{ id: "stream.rest", status: "pass", runs: 1, note: "fine" }]);
  assert.equal(reportLine(short), REPORT_PREFIX + JSON.stringify(short));
  const long = report(
    ["a", "b", "c", "d"].map((id) => ({ id, status: "fail" as const, runs: 1, note: `é${"x".repeat(1999)}` })),
  );
  const line = reportLine(long);
  assert.ok(utf8Length(line) <= MAX_LINE_BYTES, `${utf8Length(line)} bytes`);
  const back = findReport(`11-06 10:00:00.000  1234  5678 I ReactNativeJS: ${line}`);
  assert.equal(back.results.length, 4);
  assert.ok(back.results.every((r: { note: string }) => r.note.startsWith("éx") && r.note.endsWith("...")));
  assert.equal(utf8Length("é€😀"), 2 + 3 + 4);
});

test("the host script: its arguments as a launch link, the report and progress found in logcat, and the report finished", () => {
  const a = parse(["--unit", "Shimmer3R-2F31"]);
  assert.equal(a.url, "logandstream://hil?unit=Shimmer3R-2F31");
  assert.equal(a.timeoutMs, 10 * 60000);
  const b = parse(["--unit", "Shimmer3-3E36", "--write", "--long", "--items", "stream.rest", "--accel-tolerance", "1.5", "--settle", "8"]);
  assert.equal(b.url, "logandstream://hil?unit=Shimmer3-3E36&write=1&long=1&items=stream.rest&accel=1.5&settle=8");
  assert.deepEqual(parseHilLink(b.url), {
    unit: "Shimmer3-3E36",
    write: true,
    long: true,
    items: ["stream.rest"],
    accelToleranceMs2: 1.5,
    settleS: 8,
  });
  assert.ok(b.timeoutMs > a.timeoutMs);
  assert.throws(() => parse([]), /usage/);

  const logcat = [
    "--------- beginning of main",
    "11-06 10:00:00.000  1 2 I ReactNativeJS: SHIMMER-HIL-LOG scanning for Shimmer3R-2F31",
    "11-06 10:00:01.000  1 2 I ReactNativeJS: SHIMMER-HIL-LOG PASS smoke.quick: fine",
  ].join("\r\n");
  assert.equal(findReport(logcat), null);
  assert.deepEqual(progressLines(logcat), ["scanning for Shimmer3R-2F31", "PASS smoke.quick: fine"]);
  const r = report([{ id: "smoke.quick", status: "pass", runs: 1, note: "fine" }]);
  const found = findReport(`${logcat}\n11-06 10:00:02.000  1 2 I ReactNativeJS: ${reportLine(r)}\n`);
  assert.deepEqual(found, r);

  const done = finish({ ...found, bench: "a-bench", operator: "someone" }, { commit: "abc+dirty", os: "Android 14" });
  assert.deepEqual(Object.keys(done), [
    "schema", "kind", "binding", "subject", "commit", "library", "os", "bench", "operator", "created", "duration_s", "units", "results",
  ]);
  assert.equal(done.binding, "react-native");
  assert.equal(done.commit, "abc+dirty");
  assert.equal(done.os, "Android 14");
  assert.equal(done.bench, "unnamed");
  assert.equal(done.operator, "");
  assert.equal(finish(found, { commit: "c", os: "" }).os, "Android 15");
  assert.match(outDir("R", new Date("2026-11-06T09:08:07Z")).replace(/\\/g, "/"), /^R\/hil\/out\/20261106-090807-react-native$/);
});

test("the plan: the quick items run, the opt-ins and what this runner lacks are not_covered, saying why", () => {
  const plan = (link: string) =>
    new Hil(parseHilLink(link), { lib: null as never, link: () => { throw new Error("no link"); }, log: () => undefined, os: "" }).plan();
  const quick = plan("logandstream://hil?unit=X");
  const ran = quick.filter((p) => p.run !== null).map((p) => p.id);
  assert.deepEqual(ran, ["smoke.quick", "stream.rest", "stream.in_stream", "link.data_rate", "link.reconnect_loop"]);
  const why = Object.fromEntries(quick.filter((p) => p.run === null).map((p) => [p.id, p.why]));
  assert.match(why["config.sampling_rate"]!, /--write/);
  assert.match(why["stream.rollover"]!, /--long/);
  assert.match(why["classic.idle_start"]!, /Bluetooth Classic/);
  for (const id of Object.keys(NOT_COVERED)) assert.ok(id in why, id);
  assert.equal(quick.length, ITEMS.length + Object.keys(NOT_COVERED).length);

  const all = plan("logandstream://hil?unit=X&write=1&long=1");
  assert.ok(all.find((p) => p.id === "config.sampling_rate")!.run);
  assert.ok(all.find((p) => p.id === "stream.rollover")!.run);

  const chosen = plan("logandstream://hil?unit=X&items=stream.rest,classic.idle_start,nonsense");
  assert.deepEqual(chosen.map((p) => [p.id, p.run !== null]), [
    ["stream.rest", true],
    ["classic.idle_start", false],
    ["nonsense", false],
  ]);
});

test("the runner on the recorded sensor: smoke.quick passes through ShimmerSession, and the report says so", async () => {
  const wasm =
    process.env.SHIMMER_LOGANDSTREAM_WASM ??
    new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
  const lib = await loadWasm(await readFile(wasm));
  const traces = await Promise.all(
    ["shimmer3r_session", "battery_read_on_demand_while_ready"].map((n) =>
      readFile(new URL(`conformance/traces/${n}.trace`, root), "utf8"),
    ),
  );
  const lines: string[] = [];
  const hil = new Hil(parseHilLink("logandstream://hil?unit=Shimmer3R&items=smoke.quick,classic.idle_start&settle=0"), {
    lib,
    link: () => new TraceSensor(lib, traces),
    log: (line) => lines.push(line),
    os: "Node",
  });
  const r = await hil.run();
  const smoke = r.results.find((x) => x.id === "smoke.quick")!;
  assert.equal(smoke.status, "pass", `${smoke.note}\n${lines.join("\n")}`);
  assert.match(smoke.note, /^Shimmer3R ble: .*stream 1: \d+ samples, 0 missing .*stream 2: /);
  assert.equal(r.results.find((x) => x.id === "classic.idle_start")!.status, "not_covered");
  assert.equal(r.units[0]!.platform, "shimmer3r");
  assert.ok(r.units[0]!.identity);
  assert.equal(r.library.abi, lib.abiVersion);
  assert.equal(r.binding, "react-native");
  assert.equal(r.os, "Node");
  assert.equal(r.bench, "unnamed");
  assert.equal(r.operator, "");

  const none = new Hil(parseHilLink("logandstream://hil?unit=Shimmer3R&items=stream.rest"), {
    lib,
    link: () => new TraceSensor(lib, traces),
    log: () => undefined,
    os: "Node",
  }).notCovered("not found over BLE");
  assert.deepEqual(none.results, [{ id: "stream.rest", status: "not_covered", runs: 1, note: "Shimmer3R ble: not found over BLE" }]);
});
