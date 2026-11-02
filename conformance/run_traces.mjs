// Replays every conformance trace through the core built as WebAssembly, calling its C ABI as a
// browser or Node host would (see README.md): the protocol's through a protocol, and the SD data
// files' through a reader. Build first:
//
//   cargo build --release --target wasm32-unknown-unknown
//   node conformance/run_traces.mjs [path/to/shimmer_logandstream.wasm]
//
// uint64_t arguments are BigInts; pointers and uint32_t are numbers. Input bytes, doubles and
// strings are placed in the module's memory with shimmer_logandstream_buffer_alloc.

import { readFile, readdir } from "node:fs/promises";

const here = new URL(".", import.meta.url);
const wasmPath =
  process.argv[2] ?? new URL("../target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", here);
const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {});
const x = instance.exports;

const HEADER = "shimmer-logandstream-trace\t1";
const SD_HEADER = "shimmer-logandstream-sd-trace\t1";
const STATES = ["DISCONNECTED", "CONNECTING", "READY", "STARTING", "STREAMING", "STOPPING", "FAILED", "TESTING", "CONFIGURING", "FACTORY_TESTING"];
const KINDS = { 4: "error", 5: "discarded", 6: "linklost" };
const REAL_TIME_CLOCK = 12;
const LOGGING_RESULT = 13;
const FACTORY_TEST_RESULT = 14;
const COMMAND_RESULT = 15;
const encoder = new TextEncoder();
const decoder = new TextDecoder();

// Views are made afresh each time: the memory can grow during a call.
const memory = () => new Uint8Array(x.memory.buffer);
const view = () => new DataView(x.memory.buffer);
const scratch = x.shimmer_logandstream_buffer_alloc(4); // for the length out-parameters

const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const unhex = (text) => Uint8Array.from(text.match(/../g) ?? [], (h) => parseInt(h, 16));
const lengthOut = () => view().getUint32(scratch, true);

/** A double from the 16 hex digits of its IEEE bits, as the trace writes it. */
function fromBits(text) {
  const bits = new DataView(new ArrayBuffer(8));
  bits.setBigUint64(0, BigInt("0x" + text));
  return bits.getFloat64(0);
}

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

/** Copies doubles into the module, 8-byte aligned, runs f with their address, frees them. */
function withDoubles(values, f) {
  return withBytes(new Uint8Array(8 * values.length + 7), (ptr) => {
    const at = Math.ceil(ptr / 8) * 8;
    values.forEach((v, i) => view().setFloat64(at + 8 * i, v, true));
    return f(at);
  });
}

function call(p, op, mono, wall, arg, more) {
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
    case "samplingrate":
      // The rate travels as its IEEE bits.
      return x.shimmer_logandstream_set_sampling_rate(p, fromBits(arg), mono, wall);
    case "writeconfig":
      return withBytes(unhex(arg), (ptr, len) => x.shimmer_logandstream_write_configuration(p, ptr, len, mono, wall));
    case "writeexg":
      return withBytes(unhex(arg), (ptr, len) => x.shimmer_logandstream_write_exg_registers(p, ptr, len, mono, wall));
    case "writecalibration": {
      // The sensor ID, the range, then 15 values as their IEEE bits: offset, sensitivity,
      // alignment by rows.
      const [range, values] = more;
      return withDoubles(values.split(" ").map(fromBits), (ptr) =>
        x.shimmer_logandstream_write_calibration(p, Number(arg), Number(range), ptr, ptr + 24, ptr + 48, mono, wall),
      );
    }
    case "readclock":
      return x.shimmer_logandstream_read_real_time_clock(p, mono, wall);
    case "setclock":
      return x.shimmer_logandstream_set_real_time_clock(p, mono, wall);
    case "readbattery":
      return x.shimmer_logandstream_read_battery(p, mono, wall);
    case "readstatus":
      return x.shimmer_logandstream_read_status(p, mono, wall);
    case "startlogging":
      return x.shimmer_logandstream_start_logging(p, mono, wall);
    case "stoplogging":
      return x.shimmer_logandstream_stop_logging(p, mono, wall);
    case "factorytest":
      return x.shimmer_logandstream_start_factory_test(p, Number(arg), mono, wall);
    case "readbtversion":
      return x.shimmer_logandstream_read_bluetooth_module_version(p, mono, wall);
    case "toggleled":
      return x.shimmer_logandstream_toggle_led(p, mono, wall);
    case "updatesdlogconfig":
      return x.shimmer_logandstream_update_sd_log_config(p, mono, wall);
    case "macaddress":
      return 0; // a query: its answer is the line replay reads first
    case "linklost":
      return withBytes(encoder.encode(arg + "\0"), (ptr) => x.shimmer_logandstream_link_lost(p, ptr, mono, wall));
    default:
      throw new Error(`unknown call ${op}`);
  }
}

/** The current event's values, as the 16 hex digits of their IEEE bits, separated by spaces. */
function valueBits(p, eventValues = x.shimmer_logandstream_event_values) {
  const values = eventValues(p, scratch);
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
    } else if (kind === 9) {
      lines.push(`event\tconfigresult\t${valueBits(p)}\t${text(x.shimmer_logandstream_event_text(p))}`);
    } else if (kind === 10 || kind === 11) {
      const name = kind === 10 ? "battery" : "status";
      lines.push(`event\t${name}\t${valueBits(p)}\t${text(x.shimmer_logandstream_event_text(p))}`);
    } else if (kind === REAL_TIME_CLOCK) {
      lines.push(`event\tclock\t${valueBits(p)}`);
    } else if (kind === LOGGING_RESULT) {
      lines.push(`event\tloggingresult\t${valueBits(p)}\t${text(x.shimmer_logandstream_event_text(p))}`);
    } else if (kind === FACTORY_TEST_RESULT) {
      const report = hex(encoder.encode(text(x.shimmer_logandstream_event_text(p))));
      lines.push(`event\tfactorytest\t${valueBits(p)}\t${report}`);
    } else if (kind === COMMAND_RESULT) {
      lines.push(`event\tcommandresult\t${valueBits(p)}\t${text(x.shimmer_logandstream_event_text(p))}`);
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
      const [kind, op, mono, wall, arg, ...more] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const rc = call(p, op, BigInt(mono), BigInt(wall), arg, more);
      if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      const got = [];
      if (op === "macaddress") {
        const mac = x.shimmer_logandstream_mac_address(p);
        got.push(`macaddress\t${mac ? text(mac) : "none"}`);
      }
      got.push(...drain(p));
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

/** What one call into an SD data file's reader produced: its events, then the records so far. */
function sdDrain(f) {
  const lines = [];
  for (let kind = x.shimmer_logandstream_sd_data_file_next_event(f); kind !== 0; kind = x.shimmer_logandstream_sd_data_file_next_event(f)) {
    if (kind === 2) {
      lines.push(`event\tinitialised\t${text(x.shimmer_logandstream_sd_data_file_event_text(f))}`);
      const count = x.shimmer_logandstream_sd_data_file_channel_count(f);
      for (let i = 0; i < count; i++) {
        const format = x.shimmer_logandstream_sd_data_file_channel_format(f, i) === 0 ? "CAL" : "UNCAL";
        const units = text(x.shimmer_logandstream_sd_data_file_channel_units(f, i));
        lines.push(`channel\t${format}\t${units}\t${text(x.shimmer_logandstream_sd_data_file_channel_name(f, i))}`);
      }
    } else if (kind === 3) {
      const bits = valueBits(f, x.shimmer_logandstream_sd_data_file_event_values);
      const record = x.shimmer_logandstream_sd_data_file_event_packet(f, scratch);
      lines.push(`event\tsample\t${hex(memory().slice(record, record + lengthOut()))}\t${bits}`);
    } else if (kind === 4 || kind === 5) {
      lines.push(`event\t${KINDS[kind]}\t${text(x.shimmer_logandstream_sd_data_file_event_text(f))}`);
    } else {
      throw new Error(`an SD data file has no event kind ${kind}`);
    }
  }
  const records = x.shimmer_logandstream_sd_data_file_records(f);
  const dropped = x.shimmer_logandstream_sd_data_file_dropped_records(f);
  lines.push(`records\t${records}\t${dropped}`);
  return lines;
}

function sdReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== SD_HEADER) throw new Error(`${name}: not a version 1 SD trace`);
  const f = x.shimmer_logandstream_sd_data_file_new();
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, arg] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      let rc;
      if (op === "receive") {
        rc = withBytes(unhex(arg), (ptr, len) => x.shimmer_logandstream_sd_data_file_receive(f, ptr, len));
      } else if (op === "finish") {
        rc = x.shimmer_logandstream_sd_data_file_finish(f);
      } else {
        throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
      }
      if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      const got = sdDrain(f);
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
    x.shimmer_logandstream_sd_data_file_free(f);
  }
}

const dir = new URL("traces/", here);
const names = (await readdir(dir)).filter((n) => n.endsWith(".trace")).sort();
let failed = 0;
for (const name of names) {
  try {
    const trace = await readFile(new URL(name, dir), "utf8");
    (trace.startsWith(SD_HEADER) ? sdReplay : replay)(name, trace);
  } catch (e) {
    failed++;
    console.error(`FAIL ${e.message}`);
  }
}
console.log(`WebAssembly: ${names.length - failed} of ${names.length} traces replayed identically (ABI ${x.shimmer_logandstream_abi_version()})`);
process.exit(failed === 0 && names.length > 0 ? 0 : 1);
