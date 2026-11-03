/**
 * Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through
 * the TypeScript binding: each call made through VerisenseMessages or VerisenseOperationalConfig,
 * and what it gave written back in the vectors' form, must be the file's lines exactly. Numbers are
 * compared as their IEEE bits.
 */

import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { test } from "node:test";

import {
  LogAndStream,
  VerisensePayloadKind,
  VerisenseRequest,
  type VerisenseMessages,
  type VerisenseOperationalConfig,
} from "../src/index.ts";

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
 * next. */
class Replay {
  private readonly lib: LogAndStream;
  readonly m: VerisenseMessages;
  c: VerisenseOperationalConfig | null = null;

  constructor(lib: LogAndStream) {
    this.lib = lib;
    this.m = lib.verisenseMessages();
  }

  close(): void {
    this.m.close();
    this.c?.close();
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
      default:
        throw new Error(`unknown call ${op}`);
    }
  }
}

const lib = await LogAndStream.load(await readFile(wasm));
const names = (await readdir(VECTORS)).filter((n) => n.endsWith(".vectors")).sort();

test("there are Verisense vectors", () => {
  assert.equal(names.length, 4);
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
