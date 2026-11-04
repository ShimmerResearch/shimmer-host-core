/**
 * Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through
 * the TypeScript binding: each call made through VerisenseMessages, VerisenseOperationalConfig,
 * VerisenseDataStream or the library's file reading, and what it gave written back in the vectors'
 * form, must be the file's lines exactly. Numbers are compared as their IEEE bits.
 */

import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { test } from "node:test";

import {
  type LogAndStream,
  VerisensePayloadKind,
  VerisenseRequest,
  type VerisenseDataBlock,
  type VerisenseDataFile,
  type VerisenseDataStream,
  type VerisenseFields,
  type VerisenseMessages,
  type VerisenseOperationalConfig,
} from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
const VECTORS = new URL("conformance/verisense/", root);
const HEADER = "shimmer-logandstream-verisense-vectors\t1";

const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString("hex");
const unhex = (text: string): Uint8Array => new Uint8Array(Buffer.from(text, "hex"));

function bits(value: number): string {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
}

const refused = (e: unknown): string => {
  if (e instanceof RangeError) return `refused\t${e.message}`;
  throw e;
};

/** A request by the name the vectors give it, through the method a host would call. */
function request(m: VerisenseMessages, name: string, timeMs: number, data: Uint8Array): Uint8Array {
  switch (name) {
    case "write_time":
      return m.writeTime(timeMs);
    case "write_production_config":
      return m.writeProductionConfig(data);
    case "write_operational_config":
      return m.writeOperationalConfig(data);
    case "read_ble_link_parameters":
      return m.readBleLinkParameters(data.length ? data : null);
    case "write_ble_link_optimisation":
      return m.writeBleLinkOptimisation(data.length ? data : null);
    default:
      return m.request(VerisenseRequest[name.toUpperCase() as keyof typeof VerisenseRequest]);
  }
}

/** A record's fields in the vectors' form. */
function fieldLines(fields: VerisenseFields): string[] {
  return Object.entries(fields).map(([key, value]) =>
    typeof value === "string" ? `text\t${key}\t${value}` : `number\t${key}\t${bits(value)}`,
  );
}

/** Doubles in the vectors' form, separated by spaces. */
const allBits = (values: Iterable<number>): string => Array.from(values, bits).join(" ");

/** A block in the vectors' form: its fields, its channels, its times, its values channel by channel. */
function blockLines(b: VerisenseDataBlock): string[] {
  return [
    ...fieldLines(b.fields),
    ...b.channels.map((c) => `channel\t${c.name}\t${c.units}\t${c.hasRaw ? 1 : 0}`),
    `times\t${allBits(b.times)}`,
    `calibrated\t${allBits(b.calibrated.flatMap((values) => Array.from(values)))}`,
    `raw\t${allBits(b.raw.flatMap((values) => Array.from(values)))}`,
  ];
}

/** A file in the vectors' form: each payload's fields and blocks, then each problem's fields. */
function fileLines(i: number, f: VerisenseDataFile): string[] {
  const lines = [`file\t${i}`];
  f.payloads.forEach((p, n) => {
    lines.push(`payload\t${n}`, ...fieldLines(p.fields));
    p.blocks.forEach((b, k) => lines.push(`block\t${k}`, ...blockLines(b)));
  });
  f.problems.forEach((p, k) => lines.push(`problem\t${k}`, ...fieldLines(p)));
  return lines;
}

/** A change's outcome in the vectors' form: ok and its notes, or why it was refused; the bytes. */
function changed(c: VerisenseOperationalConfig, change: () => string[]): string[] {
  let lines: string[];
  try {
    lines = ["ok", ...change().map((n) => `note\t${n}`)];
  } catch (e) {
    lines = [refused(e)];
  }
  return [...lines, `bytes\t${hex(c.bytes)}`];
}

/** One file's objects: the messages for the whole file, a configuration from each config call to the
 * next, a stream from each stream call, and the files read since each files call. */
class Replay {
  private readonly lib: LogAndStream;
  readonly m: VerisenseMessages;
  c: VerisenseOperationalConfig | null = null;
  stream: VerisenseDataStream | null = null;
  files: Uint8Array[] = [];

  constructor(lib: LogAndStream) {
    this.lib = lib;
    this.m = lib.verisenseMessages();
  }

  close(): void {
    this.m.close();
    this.c?.close();
    this.stream?.close();
  }

  call(call: string[]): string[] {
    const m = this.m;
    const [, op, a = "", b = "", c3 = ""] = call;
    switch (op) {
      case "request":
        try {
          return [`request\t${hex(request(m, a, Number(b), unhex(c3)))}`];
        } catch (e) {
          return [refused(e)];
        }
      case "receive":
        return m
          .receive(unhex(a))
          .map((r) =>
            r.type === "message" ? `message\t${r.header.toString(16).padStart(2, "0")}\t${hex(r.payload)}` : `dropped\t${r.dropped}`,
          );
      case "reset":
        m.reset();
        return [];
      case "payload": {
        let p;
        try {
          p = m.parsePayload(VerisensePayloadKind[a.toUpperCase() as keyof typeof VerisensePayloadKind], unhex(b));
        } catch (e) {
          return [refused(e)];
        }
        const lines: string[] = [];
        [p.fields, ...p.entries].forEach((record, i) => {
          lines.push(`record\t${i}`);
          for (const [key, value] of Object.entries(record)) {
            lines.push(typeof value === "string" ? `text\t${key}\t${value}` : `number\t${key}\t${bits(value)}`);
          }
        });
        return lines;
      }
      case "crccheck":
        return [`crccheck\t${m.crcCheck(unhex(a)) ? 1 : 0}`];
      case "config": {
        this.c?.close();
        this.c = null;
        const [hardwareMajor, hardwareMinor, firmwareMajor, firmwareMinor, firmwareInternal] = call
          .slice(2, 7)
          .map(Number) as [number, number, number, number, number];
        try {
          this.c = this.lib.verisenseOperationalConfig(unhex(call[7] ?? ""), {
            hardwareMajor,
            hardwareMinor,
            firmwareMajor,
            firmwareMinor,
            firmwareInternal,
          });
        } catch (e) {
          if (e instanceof RangeError) return ["config\tnone"];
          throw e;
        }
        const c = this.c;
        const lines = [`bytes\t${hex(c.bytes)}`];
        for (const s of c.settings) {
          lines.push(`setting\t${s.key}\t${s.label}\t${c.get(s.key)}`);
          for (const o of s.options) lines.push(`option\t${o.value}\t${o.label}`);
        }
        for (const key of c.sensors) lines.push(`sensor\t${key}\t${c.sensorEnabled(key) ? 1 : 0}`);
        return lines;
      }
      case "set": {
        const c = this.c!;
        return changed(c, () => c.set(a, Number(b)));
      }
      case "get":
        try {
          return [`value\t${this.c!.get(a)}`];
        } catch (e) {
          return [refused(e)];
        }
      case "sensor": {
        const c = this.c!;
        return changed(c, () => c.setSensorEnabled(a, b === "1"));
      }
      case "stream": {
        this.stream?.close();
        const [hardwareMajor, hardwareMinor, firmwareMajor, firmwareMinor, firmwareInternal] = call
          .slice(2, 7)
          .map(Number) as [number, number, number, number, number];
        const config = this.lib.verisenseOperationalConfig(unhex(call[7] ?? ""), {
          hardwareMajor,
          hardwareMinor,
          firmwareMajor,
          firmwareMinor,
          firmwareInternal,
        });
        try {
          this.stream = this.lib.verisenseDataStream(config);
        } finally {
          config.close();
        }
        return [];
      }
      case "decode":
        try {
          return blockLines(this.stream!.decode(unhex(a)));
        } catch (e) {
          return [refused(e)];
        }
      case "files":
        this.files = [];
        return [];
      case "read": {
        this.files.push(unhex(a));
        return fileLines(this.files.length - 1, this.lib.readVerisenseFile(this.files.at(-1)!));
      }
      case "recover":
        return this.lib.recoverVerisenseRtc(this.files).flatMap((f, i) => fileLines(i, f));
      default:
        throw new Error(`unknown call ${op}`);
    }
  }
}

const lib = await loadWasm(await readFile(wasm));
const names = (await readdir(VECTORS)).filter((n) => n.endsWith(".vectors")).sort();

test("there are Verisense vectors", () => {
  assert.equal(names.length, 6);
});

for (const name of names) {
  test(`${name} replays identically`, async () => {
    const lines = (await readFile(new URL(name, VECTORS), "utf8")).split("\n");
    if (lines.at(-1) === "") lines.pop();
    assert.equal(lines[0], HEADER);
    const replay = new Replay(lib);
    try {
      for (let i = 1; i < lines.length; ) {
        const call = lines[i]!.split("\t");
        assert.equal(call[0], "call", `line ${i + 1}`);
        let end = i + 1;
        while (end < lines.length && !lines[end]!.startsWith("call\t")) end++;
        assert.deepEqual(replay.call(call), lines.slice(i + 1, end), `the output of the call on line ${i + 1}`);
        i = end;
      }
    } finally {
      replay.close();
    }
  });
}
