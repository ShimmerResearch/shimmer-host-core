/**
 * What the conformance replays share, on any engine: Node with the WebAssembly core, or React Native
 * with the native one (bindings/typescript/react-native/example). Nothing here needs Node.
 */

import type { LogAndStreamProtocol } from "../../src/logandstream.ts";

/** How a replay compares a call's output with the lines the file gives for it: the Node tests pass
 * assert.deepEqual; an app passes one that reports the first line that differs. */
export type Equal = (got: readonly string[], expected: readonly string[], where: string) => void;

const HEX = "0123456789abcdef";

export function hex(bytes: Uint8Array): string {
  let out = "";
  for (const b of bytes) out += HEX[b >> 4]! + HEX[b & 15]!;
  return out;
}

export function unhex(text: string): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(text.length >> 1);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(text.slice(2 * i, 2 * i + 2), 16);
  return out;
}

/** UTF-8 bytes as text, without TextDecoder, which not every engine has (React Native's Hermes). */
export function utf8(bytes: Uint8Array): string {
  let out = "";
  for (let i = 0; i < bytes.length; ) {
    const b = bytes[i]!;
    const n = b < 0x80 ? 0 : b < 0xe0 ? 1 : b < 0xf0 ? 2 : 3;
    let c = n === 0 ? b : b & (0x3f >> n);
    for (let k = 1; k <= n; k++) c = (c << 6) | (bytes[i + k]! & 0x3f);
    out += String.fromCodePoint(c);
    i += n + 1;
  }
  return out;
}

/** The bits every NaN is written as: the quiet NaN the core gives (`f64::NAN`), and the only NaN
 * in the traces. */
export const NAN_BITS = "7ff8000000000000";

/** A double's IEEE bits as 16 hex digits, most significant first. A NaN is written as `NAN_BITS`:
 * JavaScript does not keep a NaN's bits, and `setFloat64` writes whichever NaN the engine chooses
 * (ECMAScript, NumericToRawBytes). V8 writes `7ff8…`, but Hermes, React Native's engine on iOS,
 * writes `fff8…`, with the sign bit set. */
export function bits(value: number): string {
  if (Number.isNaN(value)) return NAN_BITS;
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value);
  return view.getUint32(0).toString(16).padStart(8, "0") + view.getUint32(4).toString(16).padStart(8, "0");
}

/** A file's lines, without the empty one after its last newline. */
export function fileLines(text: string): string[] {
  const lines = text.split("\n");
  if (lines.length > 0 && lines[lines.length - 1] === "") lines.pop();
  return lines;
}

/** The lines from `i + 1` up to the next call. */
export function expectedAfter(lines: string[], i: number): [string[], number] {
  let end = i + 1;
  while (end < lines.length && !lines[end]!.startsWith("call\t")) end++;
  return [lines.slice(i + 1, end), end];
}

/** The assertions the shared tests make: node:assert/strict's, which the Node tests pass, or an app's
 * own with the same meaning (a RegExp for throws is tested against String(error)). */
export interface Assert {
  equal(actual: unknown, expected: unknown, message?: string): void;
  deepEqual(actual: unknown, expected: unknown, message?: string): void;
  notDeepEqual(actual: unknown, expected: unknown, message?: string): void;
  ok(value: unknown, message?: string): void;
  throws(fn: () => unknown, expected: RegExp | ((e: unknown) => boolean), message?: string): void;
  match(value: string, pattern: RegExp, message?: string): void;
}

/** A shared test: its name, and what it runs. */
export type SharedTest = [name: string, run: () => void];

/** The traces the shared tests read, by file name. */
export type Traces = Readonly<Record<string, string>>;

/** Replays a trace's handshake into `p`, up to its first configuration write: what it writes. */
export function handshakeUntilWrite(p: LogAndStreamProtocol, trace: string): Uint8Array<ArrayBuffer> {
  for (const line of trace.split("\n").filter((l) => l.startsWith("call\t"))) {
    const [, op, m, w, arg = ""] = line.split("\t");
    const [mono, wall] = [Number(m), Number(w)];
    if (op === "writeconfig") return unhex(arg);
    if (op === "connect") p.connect(mono, wall);
    else if (op === "receive") p.receive(unhex(arg), mono, wall);
    else if (op === "tick") p.tick(mono, wall);
  }
  throw new Error("the trace writes no configuration");
}
