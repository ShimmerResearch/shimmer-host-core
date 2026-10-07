// Replays every conformance trace through the core built as WebAssembly, calling its C ABI as a
// browser or Node host would (see README.md). Build first:
//
//   cargo build --release --target wasm32-unknown-unknown
//   node conformance/run_traces.mjs [path/to/shimmer_logandstream.wasm]
//
// uint64_t arguments are BigInts; pointers and uint32_t are numbers. Input bytes and strings are
// placed in the module's memory with shimmer_logandstream_buffer_alloc.

import { readFile, readdir } from "node:fs/promises";

const here = new URL(".", import.meta.url);
const wasmPath =
  process.argv[2] ?? new URL("../target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", here);
const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {});
const x = instance.exports;

const HEADER = "shimmer-logandstream-trace\t1";
const STATES = ["DISCONNECTED", "CONNECTING", "READY", "STARTING", "STREAMING", "STOPPING", "FAILED", "TESTING"];
const KINDS = { 4: "error", 5: "discarded", 6: "linklost" };
const encoder = new TextEncoder();
const decoder = new TextDecoder();

// Views are made afresh each time: the memory can grow during a call.
const memory = () => new Uint8Array(x.memory.buffer);
const view = () => new DataView(x.memory.buffer);
const scratch = x.shimmer_logandstream_buffer_alloc(4); // for the length out-parameters

const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const unhex = (text) => Uint8Array.from(text.match(/../g) ?? [], (h) => parseInt(h, 16));
const lengthOut = () => view().getUint32(scratch, true);

function text(ptr) {
  if (!ptr) return null;
  const m = memory();
  let end = ptr;
  while (m[end] !== 0) end++;
  return decoder.decode(m.subarray(ptr, end));
}

/** Copies bytes into the module, runs f with their address and length, frees them. */
function withBytes(bytes, f) {
  const ptr = x.shimmer_logandstream_buffer_alloc(bytes.length);
  memory().set(bytes, ptr);
  try {
    return f(ptr, bytes.length);
  } finally {
    x.shimmer_logandstream_buffer_free(ptr, bytes.length);
  }
}

function call(p, op, mono, wall, arg) {
  switch (op) {
    case "connect":
      return x.shimmer_logandstream_connect(p, mono, wall);
    case "receive":
      return withBytes(unhex(arg), (ptr, len) => x.shimmer_logandstream_receive(p, ptr, len, mono, wall));
    case "tick":
      return x.shimmer_logandstream_tick(p, mono, wall);
    case "start":
      return x.shimmer_logandstream_start_streaming(p, mono, wall);
    case "stop":
      return x.shimmer_logandstream_stop_streaming(p, mono, wall);
    case "ratetest":
      return x.shimmer_logandstream_start_data_rate_test(p, Number(arg), mono, wall);
    case "linklost":
      return withBytes(encoder.encode(arg + "\0"), (ptr) => x.shimmer_logandstream_link_lost(p, ptr, mono, wall));
    default:
      throw new Error(`unknown call ${op}`);
  }
}

/** The current event's values, as the 16 hex digits of their IEEE bits, separated by spaces. */
function valueBits(p) {
  const values = x.shimmer_logandstream_event_values(p, scratch);
  const count = lengthOut();
  const bits = [];
  for (let i = 0; i < count; i++) {
    bits.push(view().getBigUint64(values + 8 * i, true).toString(16).padStart(16, "0"));
  }
  return bits.join(" ");
}

/** Everything one call produced, in the trace's form: writes, events, the next deadline. */
function drain(p) {
  const lines = [];
  for (let w = x.shimmer_logandstream_next_write(p, scratch); w; w = x.shimmer_logandstream_next_write(p, scratch)) {
    lines.push(`write\t${hex(memory().slice(w, w + lengthOut()))}`);
  }
  for (let kind = x.shimmer_logandstream_next_event(p); kind !== 0; kind = x.shimmer_logandstream_next_event(p)) {
    if (kind === 1) {
      lines.push(`event\tstate\t${STATES[x.shimmer_logandstream_event_state(p)]}`);
    } else if (kind === 2) {
      lines.push(`event\tinitialised\t${text(x.shimmer_logandstream_event_text(p))}`);
      const count = x.shimmer_logandstream_channel_count(p);
      for (let i = 0; i < count; i++) {
        const format = x.shimmer_logandstream_channel_format(p, i) === 0 ? "CAL" : "UNCAL";
        const units = text(x.shimmer_logandstream_channel_units(p, i));
        lines.push(`channel\t${format}\t${units}\t${text(x.shimmer_logandstream_channel_name(p, i))}`);
      }
    } else if (kind === 3) {
      const bits = valueBits(p);
      const packet = x.shimmer_logandstream_event_packet(p, scratch);
      lines.push(`event\tsample\t${hex(memory().slice(packet, packet + lengthOut()))}\t${bits}`);
    } else if (kind === 7) {
      lines.push(`event\trateprogress\t${valueBits(p)}`);
    } else if (kind === 8) {
      lines.push(`event\trateresult\t${valueBits(p)}\t${text(x.shimmer_logandstream_event_text(p))}`);
    } else if (KINDS[kind]) {
      lines.push(`event\t${KINDS[kind]}\t${text(x.shimmer_logandstream_event_text(p))}`);
    } else {
      throw new Error(`unknown event kind ${kind}`);
    }
  }
  const deadline = x.shimmer_logandstream_next_deadline(p);
  lines.push(deadline === -1n ? "deadline\tnone" : `deadline\t${deadline}`);
  return lines;
}

function replay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== HEADER) throw new Error(`${name}: not a version 1 trace`);
  const p = x.shimmer_logandstream_new();
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, mono, wall, arg] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const rc = call(p, op, BigInt(mono), BigInt(wall), arg);
      if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      const got = drain(p);
      const expected = lines.slice(i + 1, end);
      for (let j = 0; j < Math.max(got.length, expected.length); j++) {
        if (got[j] !== expected[j]) {
          throw new Error(
            `${name}: the output of the call on line ${i + 1} differs at line ${i + 2 + j}:\n` +
              `  expected ${JSON.stringify(expected[j])}\n  got      ${JSON.stringify(got[j])}`,
          );
        }
      }
      i = end;
    }
  } finally {
    x.shimmer_logandstream_free(p);
  }
}

const dir = new URL("traces/", here);
const names = (await readdir(dir)).filter((n) => n.endsWith(".trace")).sort();
let failed = 0;
for (const name of names) {
  try {
    replay(name, await readFile(new URL(name, dir), "utf8"));
  } catch (e) {
    failed++;
    console.error(`FAIL ${e.message}`);
  }
}
console.log(`WebAssembly: ${names.length - failed} of ${names.length} traces replayed identically (ABI ${x.shimmer_logandstream_abi_version()})`);
process.exit(failed === 0 && names.length > 0 ? 0 : 1);
