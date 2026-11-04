/**
 * Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
 * TypeScript binding: each call made through LogAndStreamProtocol, or for an SD trace through
 * SdDataFile, a module update's through If820Update and a dock's through DockProtocol, and what it
 * produced written back in the trace's form, must be the trace's lines exactly. Values are compared as their IEEE bits.
 *
 * The module is target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm (cargo build
 * --release --target wasm32-unknown-unknown), or the file SHIMMER_LOGANDSTREAM_WASM names.
 */

import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { test } from "node:test";

import {
  type DockProtocol,
  EventType,
  Format,
  If820Update,
  type LogAndStream,
  SdDataFile,
  SdDataFileError,
  State,
  nameOf,
  type Channel,
  type Event,
  type LogAndStreamProtocol,
  type NameField,
  type Output,
  type UpdateStep,
} from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";

const root = new URL("../../../", import.meta.url);
const TRACES = new URL("conformance/traces/", root);
const HEADER = "shimmer-logandstream-trace\t1";
const SD_HEADER = "shimmer-logandstream-sd-trace\t1";
const IF820_HEADER = "shimmer-logandstream-if820-trace\t1";
const DOCK_HEADER = "shimmer-logandstream-dock-trace\t1";

export async function loadLibrary(): Promise<LogAndStream> {
  const path =
    process.env.SHIMMER_LOGANDSTREAM_WASM ??
    new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
  return loadWasm(await readFile(path));
}

const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString("hex");
const unhex = (text: string): Uint8Array => new Uint8Array(Buffer.from(text, "hex"));

function bits(value: number): string {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
}

const allBits = (values: Float64Array): string => Array.from(values, bits).join(" ");

/** Events in the trace's form; INITIALISED is followed by the channel list. */
function eventLines(events: readonly Event[], channels: readonly Channel[]): string[] {
  const lines: string[] = [];
  for (const e of events) {
    switch (e.type) {
      case EventType.STATE_CHANGED:
        lines.push(`event\tstate\t${nameOf(State, e.state)}`);
        break;
      case EventType.INITIALISED:
        lines.push(`event\tinitialised\t${e.message}`);
        for (const c of channels) {
          lines.push(`channel\t${c.format === Format.CALIBRATED ? "CAL" : "UNCAL"}\t${c.units}\t${c.name}`);
        }
        break;
      case EventType.SAMPLE:
        lines.push(`event\tsample\t${hex(e.packet)}\t${allBits(e.values)}`);
        break;
      case EventType.DATA_RATE_PROGRESS:
        lines.push(`event\trateprogress\t${allBits(e.values)}`);
        break;
      case EventType.DATA_RATE_RESULT:
        lines.push(`event\trateresult\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.CONFIGURATION_RESULT:
        lines.push(`event\tconfigresult\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.BATTERY:
        lines.push(`event\tbattery\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.STATUS:
        lines.push(`event\tstatus\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.REAL_TIME_CLOCK:
        lines.push(`event\tclock\t${allBits(e.values)}`);
        break;
      case EventType.LOGGING_RESULT:
        lines.push(`event\tloggingresult\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.FACTORY_TEST_RESULT:
        lines.push(`event\tfactorytest\t${allBits(e.values)}\t${hex(new TextEncoder().encode(e.message))}`);
        break;
      case EventType.COMMAND_RESULT:
        lines.push(`event\tcommandresult\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.SD_RESULT: {
        // From the typed result, so that its reading of the values is checked too.
        const r = e.sd;
        const values = [r.complete ? 1 : 0, r.command, r.status ?? -1, ...r.figures];
        lines.push(`event\tsdresult\t${values.map(bits).join(" ")}\t${r.message}`);
        for (const entry of r.entries) {
          const v = [entry.directory ? 1 : 0, entry.nameTruncated ? 1 : 0, entry.size, entry.modifiedMs];
          lines.push(`sdentry\t${v.map(bits).join(" ")}\t${entry.name}`);
        }
        break;
      }
      case EventType.NAMES_RESULT: {
        const n = e.names;
        const values = [n.complete ? 1 : 0, n.command, n.valid === null ? -1 : n.valid ? 1 : 0];
        lines.push(`event\tnamesresult\t${values.map(bits).join(" ")}\t${n.message}`);
        break;
      }
      case EventType.SD_DATA:
        lines.push(`event\tsddata\t${bits(e.offset)}\t${hex(e.bytes)}`);
        break;
      case EventType.ERROR:
        lines.push(`event\terror\t${e.message}`);
        break;
      case EventType.DISCARDED:
        lines.push(`event\tdiscarded\t${e.message}`);
        break;
      case EventType.LINK_LOST:
        lines.push(`event\tlinklost\t${e.message}`);
        break;
    }
  }
  return lines;
}

/** A call's output in the trace's form: writes, events, the next deadline. */
function traceLines(out: Output, p: LogAndStreamProtocol): string[] {
  const lines = out.writes.map((w) => `write\t${hex(w)}`);
  lines.push(...eventLines(out.events, p.channels));
  const deadline = p.nextDeadline;
  lines.push(deadline === null ? "deadline\tnone" : `deadline\t${deadline}`);
  return lines;
}

type Call = (p: LogAndStreamProtocol, mono: number, wall: number, arg: string, ...more: string[]) => Output;

/** A double from the 16 hex digits of its IEEE bits, as the trace writes it. */
const fromBits = (hexBits: string): number => new DataView(unhex(hexBits).buffer).getFloat64(0);

const CALLS: Record<string, Call> = {
  connect: (p, m, w) => p.connect(m, w),
  receive: (p, m, w, arg) => p.receive(unhex(arg), m, w),
  tick: (p, m, w) => p.tick(m, w),
  start: (p, m, w) => p.startStreaming(m, w),
  stop: (p, m, w) => p.stopStreaming(m, w),
  ratetest: (p, m, w, arg) => p.startDataRateTest(Number(arg), m, w),
  // The rate travels as its IEEE bits, big-endian.
  samplingrate: (p, m, w, arg) => p.setSamplingRate(fromBits(arg), m, w),
  writeconfig: (p, m, w, arg) => p.writeConfiguration(unhex(arg), m, w),
  writeexg: (p, m, w, arg) => p.writeExgRegisters(unhex(arg), m, w),
  // The sensor ID, the range, then 15 values as their IEEE bits: offset, sensitivity, alignment.
  writecalibration: (p, m, w, sensorId, range = "", values = "") => {
    const v = values.split(" ").map(fromBits);
    return p.writeCalibration(Number(sensorId), Number(range), v.slice(0, 3), v.slice(3, 6), v.slice(6, 15), m, w);
  },
  readclock: (p, m, w) => p.readRealTimeClock(m, w),
  setclock: (p, m, w) => p.setRealTimeClock(m, w),
  startlogging: (p, m, w) => p.startLogging(m, w),
  stoplogging: (p, m, w) => p.stopLogging(m, w),
  factorytest: (p, m, w, arg) => p.startFactoryTest(Number(arg), m, w),
  readbtversion: (p, m, w) => p.readBluetoothModuleVersion(m, w),
  toggleled: (p, m, w) => p.toggleLed(m, w),
  updatesdlogconfig: (p, m, w) => p.updateSdLogConfig(m, w),
  sdfreespace: (p, m, w) => p.sdFreeSpace(m, w),
  sdlist: (p, m, w, start, path = "") => p.sdListDirectory(path, Number(start), m, w),
  sdinfo: (p, m, w, path) => p.sdFileInfo(path, m, w),
  sddelete: (p, m, w, path) => p.sdDelete(path, m, w),
  sddownload: (p, m, w, offset, path = "") => p.sdDownload(path, Number(offset), m, w),
  sdabort: (p, m, w) => p.sdAbort(m, w),
  readnames: (p, m, w) => p.readNames(m, w),
  writenames: (p, m, w, btClassic, ble = "", usbProduct = "", usbManufacturer = "") =>
    p.writeNames({ btClassic, ble, usbProduct, usbManufacturer }, m, w),
  restorestocknames: (p, m, w) => p.restoreStockNames(m, w),
  rebootondisconnect: (p, m, w, arm) => p.setRebootOnDisconnect(arm === "1", m, w),
  // A query: its answer comes first, then the deadline.
  macaddress: () => ({ writes: [], events: [] }),
  calibrations: () => ({ writes: [], events: [] }),
  sdbackuppath: () => ({ writes: [], events: [] }),
  names: () => ({ writes: [], events: [] }),
  namecheck: () => ({ writes: [], events: [] }),
  if820unsupported: () => ({ writes: [], events: [] }),
  readbattery: (p, m, w) => p.readBattery(m, w),
  readstatus: (p, m, w) => p.readStatus(m, w),
  linklost: (p, m, w, arg) => p.linkLost(arg, m, w),
};

/** The lines from `i + 1` up to the next call. */
function expectedAfter(lines: string[], i: number): [string[], number] {
  let end = i + 1;
  while (end < lines.length && !lines[end]!.startsWith("call\t")) end++;
  return [lines.slice(i + 1, end), end];
}

function replay(p: LogAndStreamProtocol, lines: string[]): void {
  assert.equal(lines[0], HEADER);
  for (let i = 1; i < lines.length; ) {
    const [kind, op, mono, wall, arg = "", ...more] = lines[i]!.split("\t");
    assert.equal(kind, "call", `line ${i + 1}`);
    const call = CALLS[op!];
    assert.ok(call, `line ${i + 1}: unknown call ${op}`);
    // Times fit a double exactly: they are milliseconds.
    const out = call(p, Number(mono), Number(wall), arg, ...more);
    const [expected, end] = expectedAfter(lines, i);
    const got = op === "macaddress" ? [`macaddress\t${p.macAddress ?? "none"}`] : [];
    if (op === "sdbackuppath") got.push(`sdbackuppath\t${p.sdBackupPath(more[0] ?? "", arg)}`);
    if (op === "if820unsupported") got.push(`if820unsupported\t${p.if820Unsupported() ?? "none"}`);
    if (op === "names") {
      const r = p.names;
      got.push(r === null ? "names\tnone" : ["names", r.valid ? 1 : 0, r.btClassic, r.ble, r.usbProduct, r.usbManufacturer].join("\t"));
    }
    if (op === "namecheck") {
      const field = Number(arg) as NameField;
      const text = more[0] ?? "";
      got.push(["namecheck", p.nameLimit(field), p.nameProblem(field, text) ?? "none", p.namePreview(field, text), p.stockName(field)].join("\t"));
    }
    if (op === "calibrations") {
      for (const c of p.calibrations) {
        const values = [
          ...c.inForce.offset,
          ...c.inForce.sensitivity,
          ...c.inForce.alignment,
          ...c.defaults.offset,
          ...c.defaults.sensitivity,
          ...c.defaults.alignment,
          c.own ? 1 : 0,
          c.source,
          c.calibratedAtMs,
        ];
        got.push(["calibration", c.sensorId, c.range, c.sensor, c.rangeLabel, values.map(bits).join(" ")].join("\t"));
      }
    }
    got.push(...traceLines(out, p));
    assert.deepEqual(got, expected, `the output of the call on line ${i + 1}`);
    i = end;
  }
}

/** An SD trace through SdDataFile. An ERROR is thrown as SdDataFileError, and written back as the
 * trace's error line. */
function replaySdDataFile(f: SdDataFile, lines: string[]): void {
  for (let i = 1; i < lines.length; ) {
    const [kind, op, arg = ""] = lines[i]!.split("\t");
    assert.equal(kind, "call", `line ${i + 1}`);
    let events: Event[];
    let error: string | null = null;
    try {
      events = op === "receive" ? f.receive(unhex(arg)) : f.finish();
    } catch (e) {
      if (!(e instanceof SdDataFileError)) throw e;
      events = e.eventsBefore;
      error = e.message;
    }
    const got = eventLines(events, f.channels);
    if (error !== null) got.push(`event\terror\t${error}`);
    got.push(`records\t${f.records}\t${f.droppedRecords}`);
    const [expected, end] = expectedAfter(lines, i);
    assert.deepEqual(got, expected, `the output of the call on line ${i + 1}`);
    i = end;
  }
}

/** An update's steps, as trace lines. */
function stepLines(steps: readonly UpdateStep[]): string[] {
  return steps.map((s) => {
    switch (s.kind) {
      case "open":
      case "reconnect":
        return `step\t${s.kind}\t${s.attempt}`;
      case "drop":
        return "step\tdrop";
      case "write":
        return `step\twrite\t${s.id}\t${s.toData ? 1 : 0}\t${hex(s.bytes)}`;
      case "progress":
        return `step\tprogress\t${s.sent}\t${s.total}`;
      case "status":
        return `step\tstatus\t${s.text}`;
      case "finished": {
        const r = s.result;
        const service = r.service === null ? -1 : r.service === "secure" ? 1 : 0;
        const values = [+r.complete, +r.cancelled, +r.transient, r.status ?? -1, r.bytes, r.crc32, r.chunk, service, r.durationMs];
        return `step\tfinished\t${values.join("\t")}\t${r.message}`;
      }
    }
  });
}

/** A module update's trace through If820Update. */
function replayIf820Update(lines: string[]): void {
  const [, image = "", chunk = "0"] = lines[1]!.split("\t");
  const u = lib.if820Update(unhex(image), Number(chunk));
  try {
    for (let i = 2; i < lines.length; ) {
      const [kind, op, ...a] = lines[i]!.split("\t");
      assert.equal(kind, "call", `line ${i + 1}`);
      const n = (k: number): number => Number(a[k]);
      const steps =
        op === "start" ? u.start(n(0))
        : op === "opened" ? u.opened(n(0), n(1) === 1 ? "secure" : "plain", n(2))
        : op === "openfailed" ? u.openFailed(n(0), a[3] ?? "", n(1) === 1, n(2))
        : op === "written" ? u.written(n(0), n(1) === 1, n(2))
        : op === "status" ? u.status(n(0), n(1))
        : op === "linklost" ? u.linkLost(n(0))
        : op === "cancel" ? u.cancel(n(0))
        : op === "tick" ? u.tick(n(0))
        : assert.fail(`line ${i + 1}: unknown call ${op}`);
      const got = stepLines(steps);
      got.push(`deadline\t${u.nextDeadline ?? "none"}`);
      const [expected, end] = expectedAfter(lines, i);
      assert.deepEqual(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    u.close();
  }
}

/** A dock's call, from its trace line's fields after the times. */
type DockCall = (d: DockProtocol, mono: number, wall: number, args: string[]) => Output;

const DOCK_CALLS: Record<string, DockCall> = {
  connect: (d, m, w) => d.connect(m, w),
  receive: (d, m, w, a) => d.receive(unhex(a[0]!), m, w),
  tick: (d, m, w) => d.tick(m, w),
  linklost: (d, m, w, a) => d.linkLost(a[0] ?? "", m, w),
  readbattery: (d, m, w) => d.readBattery(m, w),
  readclock: (d, m, w) => d.readRealTimeClock(m, w),
  setclock: (d, m, w) => d.setRealTimeClock(m, w),
  readconfig: (d, m, w) => d.readConfiguration(m, w),
  writeconfig: (d, m, w, a) => d.writeConfiguration(unhex(a[0]!), m, w),
  readmemory: (d, m, w, a) => d.readExpansionBoardMemory(Number(a[0]), Number(a[1]), m, w),
  writememory: (d, m, w, a) => d.writeExpansionBoardMemory(Number(a[0]), unhex(a[1]!), m, w),
  readbtversion: (d, m, w) => d.readBluetoothModuleVersion(m, w),
  factorytest: (d, m, w, a) => d.startFactoryTest(Number(a[0]), m, w),
};

/** A dock query's answer, the trace's lines before the deadline. */
function dockAnswer(d: DockProtocol, op: string, args: string[]): string[] {
  switch (op) {
    case "identity": {
      const i = d.deviceIdentity;
      const device = i === null ? "none" : Object.values(i).join("\t");
      const config = d.configuration;
      return [`identity\t${d.macAddress ?? "none"}\t${device}`, `configuration\t${config.length ? hex(config) : "none"}`];
    }
    case "namesunsupported":
      return [`namesunsupported\t${d.namesUnsupported() ?? "none"}`];
    case "readnames": {
      const valid = d.readNames(unhex(args[0]!));
      const n = d.names!;
      return [["names", valid ? 1 : 0, n.btClassic, n.ble, n.usbProduct, n.usbManufacturer, d.namesProblem ?? "none"].join("\t")];
    }
    case "buildnames": {
      const [btClassic = "", ble = "", usbProduct = "", usbManufacturer = ""] = args;
      const record = d.buildNames({ btClassic, ble, usbProduct, usbManufacturer });
      return [`record\t${record ? hex(record) : "none"}`];
    }
    case "namecheck": {
      const field = Number(args[0]) as NameField;
      const text = args[1] ?? "";
      return [["namecheck", d.nameLimit(field), d.nameProblem(field, text) ?? "none", d.namePreview(field, text), d.stockName(field)].join("\t")];
    }
    default:
      return [];
  }
}

/** A dock's events in the trace's form: the protocol's, and its own two from their typed results. */
function dockEventLines(events: readonly Event[]): string[] {
  return events.flatMap((e) => {
    if (e.type === EventType.EXPANSION_BOARD_MEMORY) return [`event\tmemory\t${bits(e.offset)}\t${hex(e.bytes)}`];
    if (e.type === EventType.DOCK_RESULT) {
      return [`event\tdockresult\t${bits(e.dock.request)} ${bits(e.dock.outcome)}\t${e.dock.message}`];
    }
    return eventLines([e], []);
  });
}

/** A dock trace through one DockProtocol. */
function replayDock(lines: string[]): void {
  const d = lib.dock();
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op = "", mono = "", wall = "", ...args] = lines[i]!.split("\t");
      assert.equal(kind, "call", `line ${i + 1}`);
      const got = dockAnswer(d, op, args);
      const call = DOCK_CALLS[op];
      const out = call ? call(d, Number(mono), Number(wall), args) : { writes: [], events: [] };
      got.push(...out.writes.map((w) => `write\t${hex(w)}`), ...dockEventLines(out.events));
      const deadline = d.nextDeadline;
      got.push(deadline === null ? "deadline\tnone" : `deadline\t${deadline}`);
      const [expected, end] = expectedAfter(lines, i);
      assert.deepEqual(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    d.close();
  }
}

const lib = await loadLibrary();
const names = (await readdir(TRACES)).filter((n) => n.endsWith(".trace")).sort();

test("there are traces", () => {
  assert.ok(names.length >= 20);
  assert.ok(names.filter((n) => n.startsWith("sd_")).length >= 7);
  assert.ok(names.filter((n) => n.startsWith("if820_")).length >= 10);
  assert.ok(names.filter((n) => n.startsWith("dock_")).length >= 20);
});

test("a chunk size that is not a whole positive number is refused before anything", () => {
  for (const bad of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY]) {
    assert.throws(() => lib.if820Update(new Uint8Array(4), bad), RangeError);
  }
  assert.ok(lib.if820Update(new Uint8Array(4), 0) instanceof If820Update);
});

for (const name of names) {
  test(name.replace(/\.trace$/, ""), async () => {
    const text = await readFile(new URL(name, TRACES), "utf8");
    const lines = text.split("\n");
    if (lines.at(-1) === "") lines.pop();
    if (lines[0] === IF820_HEADER) return replayIf820Update(lines);
    if (lines[0] === DOCK_HEADER) return replayDock(lines);
    // One protocol serves the whole trace; for an SD trace, one reader.
    const handle = lines[0] === SD_HEADER ? lib.sdDataFile() : lib.protocol();
    try {
      if (handle instanceof SdDataFile) replaySdDataFile(handle, lines);
      else replay(handle, lines);
    } finally {
      handle.close();
    }
  });
}
