// Replays every conformance trace through the core built as WebAssembly, calling its C ABI as a
// browser or Node host would (see README.md): the protocol's through a protocol, the SD data
// files' and sessions' through a reader, the Bluetooth module's updates through an update, the
// dock's through a dock, a multi-slot dock's through a base (and a dock on its Shimmer's UART), the
// factory test reports' through a report, the files written beside a data file through a file's
// records, the button mode in two parts through its calls, a reconnect through a reconnector (and
// what to send once back through plan_stream_resume), a Verisense's sessions and firmware updates
// through theirs, and a NeuroLynQ Span's through a Span; then the staged traces (a NeuroLynQ node's,
// through a node); then every
// Verisense vector, through a Verisense's messages (and a host's
// utilities on them), its operational configuration, a stream of its data, the files it logs and
// its calibration blob. Build first:
//
//   cargo build --release --target wasm32-unknown-unknown
//   node conformance/run_traces.mjs [path/to/shimmer_host_core.wasm]
//
// uint64_t and int64_t arguments and results are BigInts; pointers and uint32_t are numbers. Input
// bytes, doubles and strings are placed in the module's memory with
// shimmer_host_core_buffer_alloc.

import { readFile, readdir } from "node:fs/promises";

const here = new URL(".", import.meta.url);
const wasmPath =
  process.argv[2] ?? new URL("../target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", here);
const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {});
const x = instance.exports;

const HEADER = "shimmer-host-core-trace\t1";
const SD_HEADER = "shimmer-host-core-sd-trace\t1";
const IF820_HEADER = "shimmer-host-core-if820-trace\t1";
const RECONNECT_HEADER = "shimmer-host-core-reconnect-trace\t1";
const DOCK_HEADER = "shimmer-host-core-dock-trace\t1";
const SMART_DOCK_HEADER = "shimmer-host-core-smart-dock-trace\t1";
const SPAN_HEADER = "shimmer-host-core-span-trace\t1";
const NODE_HEADER = "shimmer-host-core-node-trace\t1";
const SD_SESSION_HEADER = "shimmer-host-core-sd-session-trace\t1";
const FACTORY_REPORT_HEADER = "shimmer-host-core-factory-report-trace\t1";
const FILE_RECORDS_HEADER = "shimmer-host-core-file-records-trace\t1";
const BUTTON_MODE_HEADER = "shimmer-host-core-button-mode-trace\t1";
const VERISENSE_HEADER = "shimmer-host-core-verisense-vectors\t1";
const STATES = ["DISCONNECTED", "CONNECTING", "READY", "STARTING", "STREAMING", "STOPPING", "FAILED", "TESTING", "CONFIGURING", "FACTORY_TESTING", "TRANSFERRING"];
const KINDS = { 4: "error", 5: "discarded", 6: "linklost" };
const REAL_TIME_CLOCK = 12;
const LOGGING_RESULT = 13;
const FACTORY_TEST_RESULT = 14;
const FACTORY_TEST_REPORT_TEXT = 42;
const COMMAND_RESULT = 15;
const SD_RESULT = 16;
const SD_DATA = 17;
const NAMES_RESULT = 18;
// The event channel's and audio recording's events (ABI 22): values, then text.
const EVENT_CHANNEL_EVENTS = {
  30: "eventstream",
  31: "eventrecord",
  32: "eventstatus",
  33: "audiosupport",
  34: "audiostatus",
};
// What shimmer_host_core_logandstream_device returns, in config_new's order.
const DEVICE_ITEMS = [1, 3, 4, 5, 6, 7, 8];
const encoder = new TextEncoder();
const decoder = new TextDecoder();

// Views are made afresh each time: the memory can grow during a call.
const memory = () => new Uint8Array(x.memory.buffer);
const view = () => new DataView(x.memory.buffer);
const scratch = x.shimmer_host_core_buffer_alloc(4); // for the length out-parameters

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
  const ptr = x.shimmer_host_core_buffer_alloc(bytes.length);
  memory().set(bytes, ptr);
  try {
    return f(ptr, bytes.length);
  } finally {
    x.shimmer_host_core_buffer_free(ptr, bytes.length);
  }
}

/** Copies a string into the module, NUL-terminated, runs f with its address, frees it. */
function withText(string, f) {
  return withBytes(encoder.encode(string + "\0"), (ptr) => f(ptr));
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
      return x.shimmer_host_core_logandstream_connect(p, mono, wall);
    case "receive":
      return withBytes(unhex(arg), (ptr, len) => x.shimmer_host_core_logandstream_receive(p, ptr, len, mono, wall));
    case "tick":
      return x.shimmer_host_core_logandstream_tick(p, mono, wall);
    case "start":
      return x.shimmer_host_core_logandstream_start_streaming(p, mono, wall);
    case "stop":
      return x.shimmer_host_core_logandstream_stop_streaming(p, mono, wall);
    case "ratetest":
      return x.shimmer_host_core_logandstream_start_data_rate_test(p, Number(arg), mono, wall);
    case "samplingrate":
      // The rate travels as its IEEE bits.
      return x.shimmer_host_core_logandstream_set_sampling_rate(p, fromBits(arg), mono, wall);
    case "writeconfig":
      return withBytes(unhex(arg), (ptr, len) => x.shimmer_host_core_logandstream_write_configuration(p, ptr, len, mono, wall));
    case "writeexg":
      return withBytes(unhex(arg), (ptr, len) => x.shimmer_host_core_logandstream_write_exg_registers(p, ptr, len, mono, wall));
    case "writecalibration": {
      // The sensor ID, the range, then 15 values as their IEEE bits: offset, sensitivity,
      // alignment by rows.
      const [range, values] = more;
      return withDoubles(values.split(" ").map(fromBits), (ptr) =>
        x.shimmer_host_core_logandstream_write_calibration(p, Number(arg), Number(range), ptr, ptr + 24, ptr + 48, mono, wall),
      );
    }
    case "readclock":
      return x.shimmer_host_core_logandstream_read_real_time_clock(p, mono, wall);
    case "setclock":
      return x.shimmer_host_core_logandstream_set_real_time_clock(p, mono, wall);
    case "setclockat":
      return x.shimmer_host_core_logandstream_set_real_time_clock_at(p, BigInt(arg), mono, wall);
    case "autoclock":
      return x.shimmer_host_core_logandstream_set_auto_clock(p, Number(arg));
    case "firststreamquiet": {
      // The first stream's wait (ABI 40); it sends nothing, and the setting reads back as set.
      const code = x.shimmer_host_core_logandstream_set_first_stream_quiet(p, Number(arg));
      if (x.shimmer_host_core_logandstream_first_stream_quiet(p) !== Number(arg)) throw new Error(`first_stream_quiet is not ${arg}`);
      return code;
    }
    case "streamkeepalive": {
      // The streaming keep-alive (ABI 39); it sends nothing, and the setting reads back as set.
      const code = x.shimmer_host_core_logandstream_set_stream_keep_alive(p, Number(arg));
      if (x.shimmer_host_core_logandstream_stream_keep_alive(p) !== Number(arg)) throw new Error(`stream_keep_alive is not ${arg}`);
      return code;
    }
    case "keepalive": {
      // The keep-alive (ABI 38); it sends nothing, and the setting reads back as set.
      const code = x.shimmer_host_core_logandstream_set_keep_alive(p, Number(arg));
      if (x.shimmer_host_core_logandstream_keep_alive(p) !== Number(arg)) throw new Error(`keep_alive is not ${arg}`);
      return code;
    }
    case "sensorclocktime": {
      // Whether a stream gets the RealTime channel (ABI 32); it sends nothing, and the setting
      // must then read back as set.
      const on = Number(arg);
      const rc = x.shimmer_host_core_logandstream_set_sensor_clock_time(p, on);
      const now = x.shimmer_host_core_logandstream_sensor_clock_time(p);
      if (now !== (on !== 0 ? 1 : 0)) throw new Error(`sensorclocktime ${on}: the setting reads back as ${now}`);
      return rc;
    }
    case "handshakecrc":
      return x.shimmer_host_core_logandstream_set_handshake_crc_mode(p, Number(arg));
    case "inquire":
      return x.shimmer_host_core_logandstream_inquire(p, mono, wall);
    case "readcalibdump":
      return x.shimmer_host_core_logandstream_read_calibration_dump(p, mono, wall);
    case "readbattery":
      return x.shimmer_host_core_logandstream_read_battery(p, mono, wall);
    case "readstatus":
      return x.shimmer_host_core_logandstream_read_status(p, mono, wall);
    case "startlogging":
      return x.shimmer_host_core_logandstream_start_logging(p, mono, wall);
    case "stoplogging":
      return x.shimmer_host_core_logandstream_stop_logging(p, mono, wall);
    case "startstreamingandlogging":
      return x.shimmer_host_core_logandstream_start_streaming_and_logging(p, mono, wall);
    case "stopstreamingandlogging":
      return x.shimmer_host_core_logandstream_stop_streaming_and_logging(p, mono, wall);
    case "factorytest":
      return x.shimmer_host_core_logandstream_start_factory_test(p, Number(arg), mono, wall);
    case "readbtversion":
      return x.shimmer_host_core_logandstream_read_bluetooth_module_version(p, mono, wall);
    case "toggleled":
      return x.shimmer_host_core_logandstream_toggle_led(p, mono, wall);
    case "updatesdlogconfig":
      return x.shimmer_host_core_logandstream_update_sd_log_config(p, mono, wall);
    case "crcmode":
      return x.shimmer_host_core_logandstream_set_crc_mode(p, Number(arg), mono, wall);
    case "updatecalibdump":
      return x.shimmer_host_core_logandstream_update_calibration_dump(p, mono, wall);
    case "readconfig":
      return x.shimmer_host_core_logandstream_read_configuration(p, mono, wall);
    case "writecalibdump":
      return withBytes(unhex(arg), (ptr, len) =>
        x.shimmer_host_core_logandstream_write_calibration_dump(p, ptr, len, mono, wall),
      );
    case "runsettings": {
      // The rate as its IEEE bits, the sensors as hex or "-", the GSR range and the internal
      // expansion power in decimal.
      const [sensors, gsr, power] = more;
      return withBytes(sensors === "-" ? new Uint8Array(0) : unhex(sensors), (ptr, len) =>
        x.shimmer_host_core_logandstream_write_running_settings(p, fromBits(arg), ptr, len, Number(gsr), Number(power), mono, wall));
    }
    case "readinfomem":
      return x.shimmer_host_core_logandstream_read_configuration_memory(p, Number(arg), Number(more[0]), mono, wall);
    case "writeinfomem":
      return withBytes(unhex(more[0]), (ptr, len) =>
        x.shimmer_host_core_logandstream_write_configuration_memory(p, Number(arg), ptr, len, mono, wall),
      );
    case "readcardmem":
      return x.shimmer_host_core_logandstream_read_expansion_board_memory(p, Number(arg), Number(more[0]), mono, wall);
    case "writecardmem":
      return withBytes(unhex(more[0]), (ptr, len) =>
        x.shimmer_host_core_logandstream_write_expansion_board_memory(p, Number(arg), ptr, len, mono, wall),
      );
    case "configure":
      return withBytes(unhex(arg), (ptr, len) => x.shimmer_host_core_logandstream_configure(p, ptr, len, mono, wall));
    case "writeboard":
      return x.shimmer_host_core_logandstream_write_expansion_board(p, Number(arg), Number(more[0]), Number(more[1]), mono, wall);
    case "probeevents":
      return x.shimmer_host_core_logandstream_probe_event_channel(p, mono, wall);
    case "eventstream":
      return x.shimmer_host_core_logandstream_set_event_stream(p, Number(arg), mono, wall);
    case "readeventstatus":
      return x.shimmer_host_core_logandstream_read_event_channel_status(p, mono, wall);
    case "probeaudio":
      return x.shimmer_host_core_logandstream_probe_audio(p, mono, wall);
    case "readaudiostatus":
      return x.shimmer_host_core_logandstream_read_audio_status(p, mono, wall);
    case "sdfreespace":
      return x.shimmer_host_core_logandstream_sd_free_space(p, mono, wall);
    case "sdlist":
      return withText(more[0], (path) => x.shimmer_host_core_logandstream_sd_list_directory(p, path, Number(arg), mono, wall));
    case "sdinfo":
      return withText(arg, (path) => x.shimmer_host_core_logandstream_sd_file_info(p, path, mono, wall));
    case "sddelete":
      return withText(arg, (path) => x.shimmer_host_core_logandstream_sd_delete(p, path, mono, wall));
    case "sddownload":
      return withText(more[0], (path) => x.shimmer_host_core_logandstream_sd_download(p, path, BigInt(arg), mono, wall));
    case "sdabort":
      return x.shimmer_host_core_logandstream_sd_abort(p, mono, wall);
    case "readnames":
      return x.shimmer_host_core_logandstream_read_names(p, mono, wall);
    case "writenames":
      return withText(arg, (c) =>
        withText(more[0], (b) =>
          withText(more[1], (u) => withText(more[2], (m) => x.shimmer_host_core_logandstream_write_names(p, c, b, u, m, mono, wall))),
        ),
      );
    case "restorestocknames":
      return x.shimmer_host_core_logandstream_restore_stock_names(p, mono, wall);
    case "rebootondisconnect":
      return x.shimmer_host_core_logandstream_set_reboot_on_disconnect(p, Number(arg), mono, wall);
    case "macaddress":
    case "rewrittenbytes":
    case "calibrations":
    case "calibrationwarnings":
    case "sdbackuppath":
    case "names":
    case "namecheck":
    case "if820unsupported":
    case "crc":
    case "memoryread":
    case "olderconfig":
    case "eventchannel":
    case "audio":
    case "firmwarerules":
    case "sensorunavailable":
    case "exgmodes":
    case "raterows":
    case "settinggate":
    case "calibdump":
    case "inquiry":
    case "statusbytes":
    case "timeline":
      return 0; // a query: its answer is the lines replay reads first
    case "linklost":
      return withBytes(encoder.encode(arg + "\0"), (ptr) => x.shimmer_host_core_logandstream_link_lost(p, ptr, mono, wall));
    default:
      throw new Error(`unknown call ${op}`);
  }
}

/**
 * A configuration of the connected device with a trace's `edits` made, and the view `op` asks of
 * it (see conformance/README.md): the answer line without its op.
 */
function configView(p, op, edits, more) {
  const c = x.shimmer_host_core_logandstream_config_new_from_device(p);
  if (!c) throw new Error("a configuration after the handshake");
  if (edits !== "-") {
    for (const edit of edits.split(",")) {
      const [name, value] = edit.split("=");
      let rc;
      if (name.startsWith("sensor:")) {
        rc = withText(name.slice(7), (k) => x.shimmer_host_core_logandstream_config_set_sensor_enabled(c, k, Number(value)));
      } else if (name === "exgmode") {
        rc = x.shimmer_host_core_logandstream_config_set_exg_mode(c, Number(value));
      } else if (name === "eventchannel") {
        rc = x.shimmer_host_core_logandstream_config_set_event_channel(c, Number(value));
      } else if (name === "audio") {
        rc = x.shimmer_host_core_logandstream_config_set_audio(c, Number(value));
      } else if (name === "sampling") {
        rc = x.shimmer_host_core_logandstream_config_set_sampling_rate(c, Number(value));
      } else {
        rc = withText(name, (k) => x.shimmer_host_core_logandstream_config_set(c, k, BigInt(value)));
      }
      if (rc !== 0) throw new Error(`edit ${edit} refused: ${rc}`);
    }
  }
  let answer;
  const reason = (ptr) => text(ptr) ?? "none";
  if (op === "sensorunavailable") {
    answer = `${more[0]}	${withText(more[0], (k) => reason(x.shimmer_host_core_logandstream_config_sensor_unavailable(c, k)))}`;
  } else if (op === "settinggate") {
    answer = `${more[0]}	${withText(more[0], (k) => reason(x.shimmer_host_core_logandstream_config_setting_gate(c, k)))}`;
  } else if (op === "exgmodes") {
    const labels = [];
    for (let i = 0; i < x.shimmer_host_core_logandstream_config_exg_mode_count(c); i++) {
      labels.push(text(x.shimmer_host_core_logandstream_config_exg_mode_label(c, i)));
    }
    const bytes = x.shimmer_host_core_logandstream_config_bytes(c, scratch);
    answer = [x.shimmer_host_core_logandstream_config_exg_mode(c), labels.length ? labels.join("|") : "none", hex(memory().slice(bytes, bytes + lengthOut()))].join("	");
  } else {
    const out = x.shimmer_host_core_buffer_alloc(32);
    const at = Math.ceil(out / 8) * 8;
    const rows = [];
    for (let i = 0; i < x.shimmer_host_core_logandstream_config_rate_row_count(c); i++) {
      const rc = x.shimmer_host_core_logandstream_config_rate_row(c, i, at, at + 8, at + 16);
      if (rc !== 0) throw new Error(`config_rate_row(${i}) failed: ${rc}`);
      const sensor = text(view().getUint32(at, true));
      const bits = view().getBigUint64(at + 8, true).toString(16).padStart(16, "0");
      rows.push(`${sensor}:${bits}:${view().getInt32(at + 16, true)}`);
    }
    x.shimmer_host_core_buffer_free(out, 32);
    const problems = [];
    for (let i = 0; i < x.shimmer_host_core_logandstream_config_problem_count(c); i++) {
      problems.push(text(x.shimmer_host_core_logandstream_config_problem(c, i)));
    }
    answer = [rows.length ? rows.join(" ") : "none", problems.length ? problems.join("|") : "none"].join("	");
  }
  x.shimmer_host_core_logandstream_config_free(c);
  return answer;
}

/** The current event's values, as the 16 hex digits of their IEEE bits, separated by spaces. */
function valueBits(p, eventValues = x.shimmer_host_core_logandstream_event_values) {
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
  for (let w = x.shimmer_host_core_logandstream_next_write(p, scratch); w; w = x.shimmer_host_core_logandstream_next_write(p, scratch)) {
    lines.push(`write\t${hex(memory().slice(w, w + lengthOut()))}`);
  }
  for (let kind = x.shimmer_host_core_logandstream_next_event(p); kind !== 0; kind = x.shimmer_host_core_logandstream_next_event(p)) {
    if (kind === 1) {
      lines.push(`event\tstate\t${STATES[x.shimmer_host_core_logandstream_event_state(p)]}`);
    } else if (kind === 2) {
      lines.push(`event\tinitialised\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
      const count = x.shimmer_host_core_logandstream_channel_count(p);
      for (let i = 0; i < count; i++) {
        const format = x.shimmer_host_core_logandstream_channel_format(p, i) === 0 ? "CAL" : "UNCAL";
        const units = text(x.shimmer_host_core_logandstream_channel_units(p, i));
        lines.push(`channel\t${format}\t${units}\t${text(x.shimmer_host_core_logandstream_channel_name(p, i))}`);
      }
    } else if (kind === 3) {
      const bits = valueBits(p);
      const packet = x.shimmer_host_core_logandstream_event_packet(p, scratch);
      lines.push(`event\tsample\t${hex(memory().slice(packet, packet + lengthOut()))}\t${bits}`);
    } else if (kind === 7) {
      lines.push(`event\trateprogress\t${valueBits(p)}`);
    } else if (kind === 8) {
      lines.push(`event\trateresult\t${valueBits(p)}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
    } else if (kind === 9) {
      lines.push(`event\tconfigresult\t${valueBits(p)}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
    } else if (kind === 10 || kind === 11) {
      const name = kind === 10 ? "battery" : "status";
      lines.push(`event\t${name}\t${valueBits(p)}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
    } else if (kind === REAL_TIME_CLOCK) {
      lines.push(`event\tclock\t${valueBits(p)}`);
    } else if (kind === LOGGING_RESULT) {
      lines.push(`event\tloggingresult\t${valueBits(p)}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
    } else if (kind === FACTORY_TEST_RESULT) {
      const report = hex(encoder.encode(text(x.shimmer_host_core_logandstream_event_text(p))));
      lines.push(`event\tfactorytest\t${valueBits(p)}\t${report}`);
    } else if (kind === FACTORY_TEST_REPORT_TEXT) {
      const part = hex(encoder.encode(text(x.shimmer_host_core_logandstream_event_text(p))));
      lines.push(`event\tfactorytestreporttext\t${part}`);
    } else if (kind === SD_RESULT) {
      lines.push(`event\tsdresult\t${valueBits(p)}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
      for (let e = 0; e < x.shimmer_host_core_logandstream_sd_entry_count(p); e++) {
        const bits = valueBits(p, (p, out) => x.shimmer_host_core_logandstream_sd_entry_values(p, e, out));
        lines.push(`sdentry\t${bits}\t${text(x.shimmer_host_core_logandstream_sd_entry_name(p, e))}`);
      }
    } else if (kind === NAMES_RESULT) {
      lines.push(`event\tnamesresult\t${valueBits(p)}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
    } else if (kind === SD_DATA) {
      const bits = valueBits(p);
      const bytes = x.shimmer_host_core_logandstream_event_packet(p, scratch);
      lines.push(`event\tsddata\t${bits}\t${hex(memory().slice(bytes, bytes + lengthOut()))}`);
    } else if (kind === COMMAND_RESULT) {
      lines.push(`event\tcommandresult\t${valueBits(p)}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
    } else if (EVENT_CHANNEL_EVENTS[kind]) {
      const name = EVENT_CHANNEL_EVENTS[kind];
      lines.push(`event\t${name}\t${valueBits(p)}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
    } else if (KINDS[kind]) {
      lines.push(`event\t${KINDS[kind]}\t${text(x.shimmer_host_core_logandstream_event_text(p))}`);
    } else {
      throw new Error(`unknown event kind ${kind}`);
    }
  }
  const deadline = x.shimmer_host_core_logandstream_next_deadline(p);
  lines.push(deadline === -1n ? "deadline\tnone" : `deadline\t${deadline}`);
  return lines;
}

function replay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== HEADER) throw new Error(`${name}: not a version 1 trace`);
  const p = x.shimmer_host_core_logandstream_new();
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
        const mac = x.shimmer_host_core_logandstream_mac_address(p);
        got.push(`macaddress\t${mac ? text(mac) : "none"}`);
      }
      if (op === "rewrittenbytes") {
        const ranges = [];
        for (let r = 0; r < x.shimmer_host_core_logandstream_config_rewritten_range_count(p); r++) {
          const mask = x.shimmer_host_core_logandstream_config_rewritten_range_mask(p, r).toString(16).padStart(2, "0");
          ranges.push(
            `${x.shimmer_host_core_logandstream_config_rewritten_range_start(p, r)}+${x.shimmer_host_core_logandstream_config_rewritten_range_length(p, r)}/${mask}`,
          );
        }
        got.push(`rewrittenbytes	${ranges.length ? ranges.join(" ") : "none"}`);
      }
      if (op === "if820unsupported") {
        const why = x.shimmer_host_core_if820_unsupported(p);
        got.push(`if820unsupported\t${why ? text(why) : "none"}`);
      }
      if (op === "crc") {
        got.push(`crc\t${x.shimmer_host_core_logandstream_crc_mode(p)}\t${x.shimmer_host_core_logandstream_crc_failures(p)}`);
      }
      if (op === "memoryread") {
        const bytes = x.shimmer_host_core_logandstream_memory_read(p, scratch);
        const read = memory().slice(bytes, bytes + lengthOut());
        const at = x.shimmer_host_core_logandstream_memory_read_values(p, scratch);
        const values = Array.from({ length: lengthOut() }, (_, k) => view().getFloat64(at + 8 * k, true));
        got.push(bytes ? `memoryread\t${values[0]}\t${values[1]}\t${hex(read)}` : "memoryread\tnone");
      }
      if (op === "calibdump") {
        const dump = x.shimmer_host_core_logandstream_calibration_dump(p, scratch);
        got.push(dump ? `calibdump\t${hex(memory().slice(dump, dump + lengthOut()))}` : "calibdump\tnone");
      }
      if (op === "inquiry") {
        const bytes = x.shimmer_host_core_logandstream_inquiry_response(p, scratch);
        const reply = memory().slice(bytes, bytes + lengthOut());
        const at = x.shimmer_host_core_logandstream_inquiry_channel_ids(p, scratch);
        const ids = memory().slice(at, at + lengthOut());
        got.push(bytes ? `inquiry\t${hex(reply)}\t${hex(ids)}` : "inquiry\tnone");
      }
      if (op === "statusbytes") {
        const bytes = x.shimmer_host_core_logandstream_status_bytes(p, scratch);
        const status = memory().slice(bytes, bytes + lengthOut());
        const pushed = x.shimmer_host_core_logandstream_status_pushed(p);
        got.push(bytes ? `statusbytes\t${hex(status)}\t${pushed}` : "statusbytes\tnone");
      }
      if (op === "olderconfig") {
        const c = x.shimmer_host_core_logandstream_config_new_from_older_device(p);
        if (c) {
          const bytes = x.shimmer_host_core_logandstream_config_bytes(c, scratch);
          got.push(`olderconfig\t${hex(memory().slice(bytes, bytes + lengthOut()))}`);
          x.shimmer_host_core_logandstream_config_free(c);
        } else {
          got.push("olderconfig\tnone");
        }
      }
      if (op === "eventchannel") {
        got.push(`eventchannel\t${x.shimmer_host_core_logandstream_event_channel(p)}`);
      }
      if (op === "audio") {
        got.push(`audio\t${x.shimmer_host_core_logandstream_audio(p)}`);
      }
      if (op === "firmwarerules") {
        // A configuration of the trace's bytes for the connected device, then the firmware's
        // checks made on it for that device.
        const device = DEVICE_ITEMS.map((item) => x.shimmer_host_core_logandstream_device(p, item));
        const c = withBytes(unhex(arg), (ptr, len) => x.shimmer_host_core_logandstream_config_new(...device, ptr, len));
        if (c) {
          const changed = x.shimmer_host_core_logandstream_config_apply_firmware_rules(p, c);
          const bytes = x.shimmer_host_core_logandstream_config_bytes(c, scratch);
          got.push(`firmwarerules\t${changed}\t${hex(memory().slice(bytes, bytes + lengthOut()))}`);
          x.shimmer_host_core_logandstream_config_free(c);
        } else {
          got.push("firmwarerules\tnone");
        }
      }
      if (["sensorunavailable", "exgmodes", "raterows", "settinggate"].includes(op)) {
        got.push(`${op}	${configView(p, op, arg, more)}`);
      }
      if (op === "names") {
        const valid = x.shimmer_host_core_logandstream_names_valid(p);
        const field = (f) => text(x.shimmer_host_core_logandstream_names(p, f));
        got.push(valid === -1 ? "names\tnone" : ["names", valid, field(0), field(1), field(2), field(3)].join("\t"));
      }
      if (op === "namecheck") {
        const field = Number(arg);
        const limit = x.shimmer_host_core_logandstream_name_limit(p, field);
        const problem = withText(more[0], (t) => text(x.shimmer_host_core_logandstream_name_problem(p, field, t))) ?? "none";
        const preview = withText(more[0], (t) => text(x.shimmer_host_core_logandstream_name_preview(p, field, t)));
        const stock = text(x.shimmer_host_core_logandstream_stock_name(p, field));
        got.push(["namecheck", limit, problem, preview, stock].join("\t"));
      }
      if (op === "sdbackuppath") {
        const path = withText(more[0], (card) =>
          withText(arg, (stamp) => text(x.shimmer_host_core_logandstream_sd_backup_path(p, card, stamp))),
        );
        // Null for a path that would leave the host's folder: an empty line, as the bindings give it.
        got.push(`sdbackuppath\t${path ?? ""}`);
      }
      if (op === "calibrations") {
        for (let c = 0; c < x.shimmer_host_core_logandstream_calibration_count(p); c++) {
          const at = x.shimmer_host_core_logandstream_calibration_values(p, c, scratch);
          const values = Array.from({ length: lengthOut() }, (_, k) =>
            view().getBigUint64(at + 8 * k, true).toString(16).padStart(16, "0"),
          );
          got.push(
            [
              "calibration",
              x.shimmer_host_core_logandstream_calibration_sensor_id(p, c),
              x.shimmer_host_core_logandstream_calibration_range(p, c),
              text(x.shimmer_host_core_logandstream_calibration_sensor_key(p, c)),
              text(x.shimmer_host_core_logandstream_calibration_range_label(p, c)),
              values.join(" "),
            ].join("\t"),
          );
        }
      }
      if (op === "timeline") {
        // How the stream's RealTime values were placed (ABI 32): its 5 values, as their IEEE bits.
        const values = valueBits(p, x.shimmer_host_core_logandstream_timeline_values);
        if (lengthOut() !== 6) throw new Error(`${name} line ${i + 1}: timeline_values gave ${lengthOut()} values`);
        got.push(`timeline\t${values}`);
      }
      if (op === "calibrationwarnings") {
        got.push(
          ...calibrationWarningLines(x.shimmer_host_core_logandstream_calibration_warning_count(p), (k) => [
            x.shimmer_host_core_logandstream_calibration_warning_key(p, k),
            x.shimmer_host_core_logandstream_calibration_warning(p, k),
          ]),
        );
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
    x.shimmer_host_core_logandstream_free(p);
  }
}

/** Calibration warnings as a trace writes them, a line each (C ABI 30): `count` of them, each one's
 * key and message as `at(k)` gives them; past the last, both must be null. */
function calibrationWarningLines(count, at) {
  const lines = [];
  for (let k = 0; k < count; k++) {
    const [key, message] = at(k);
    lines.push(`calibrationwarning\t${text(key)}\t${text(message)}`);
  }
  const [key, message] = at(count);
  if (key || message) throw new Error(`calibration warning ${count}, past the last, is not null`);
  return lines;
}

/** What one call into an SD data file's reader produced: its events, then the records so far. */
function sdDrain(f) {
  const lines = [];
  for (let kind = x.shimmer_host_core_logandstream_sd_data_file_next_event(f); kind !== 0; kind = x.shimmer_host_core_logandstream_sd_data_file_next_event(f)) {
    if (kind === 2) {
      lines.push(`event\tinitialised\t${text(x.shimmer_host_core_logandstream_sd_data_file_event_text(f))}`);
      const count = x.shimmer_host_core_logandstream_sd_data_file_channel_count(f);
      for (let i = 0; i < count; i++) {
        const format = x.shimmer_host_core_logandstream_sd_data_file_channel_format(f, i) === 0 ? "CAL" : "UNCAL";
        const units = text(x.shimmer_host_core_logandstream_sd_data_file_channel_units(f, i));
        lines.push(`channel\t${format}\t${units}\t${text(x.shimmer_host_core_logandstream_sd_data_file_channel_name(f, i))}`);
      }
    } else if (kind === 3) {
      const bits = valueBits(f, x.shimmer_host_core_logandstream_sd_data_file_event_values);
      const record = x.shimmer_host_core_logandstream_sd_data_file_event_packet(f, scratch);
      lines.push(`event\tsample\t${hex(memory().slice(record, record + lengthOut()))}\t${bits}`);
    } else if (kind === 4 || kind === 5) {
      lines.push(`event\t${KINDS[kind]}\t${text(x.shimmer_host_core_logandstream_sd_data_file_event_text(f))}`);
    } else {
      throw new Error(`an SD data file has no event kind ${kind}`);
    }
  }
  const records = x.shimmer_host_core_logandstream_sd_data_file_records(f);
  const dropped = x.shimmer_host_core_logandstream_sd_data_file_dropped_records(f);
  lines.push(`records\t${records}\t${dropped}`);
  return lines;
}

function sdReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== SD_HEADER) throw new Error(`${name}: not a version 1 SD trace`);
  const f = x.shimmer_host_core_logandstream_sd_data_file_new();
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, arg] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      let rc = 0;
      if (op === "receive") {
        rc = withBytes(unhex(arg), (ptr, len) => x.shimmer_host_core_logandstream_sd_data_file_receive(f, ptr, len));
      } else if (op === "finish") {
        rc = x.shimmer_host_core_logandstream_sd_data_file_finish(f);
      } else if (op !== "calibrationwarnings") {
        throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
      }
      if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      // A query of the header's calibration warnings: its lines alone, no events or records.
      const got =
        op === "calibrationwarnings"
          ? calibrationWarningLines(x.shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f), (k) => [
              x.shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f, k),
              x.shimmer_host_core_logandstream_sd_data_file_calibration_warning(f, k),
            ])
          : sdDrain(f);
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
    x.shimmer_host_core_logandstream_sd_data_file_free(f);
  }
}

// --- SD sessions --------------------------------------------------------------------------------

/** What one call into an SD session's reader produced: its events, then the records so far. */
function sdSessionDrain(s) {
  const lines = [];
  for (let kind = x.shimmer_host_core_logandstream_sd_session_next_event(s); kind !== 0; kind = x.shimmer_host_core_logandstream_sd_session_next_event(s)) {
    if (kind === 2) {
      lines.push(`event\tinitialised\t${text(x.shimmer_host_core_logandstream_sd_session_event_text(s))}`);
      const count = x.shimmer_host_core_logandstream_sd_session_channel_count(s);
      for (let i = 0; i < count; i++) {
        const format = x.shimmer_host_core_logandstream_sd_session_channel_format(s, i) === 0 ? "CAL" : "UNCAL";
        const units = text(x.shimmer_host_core_logandstream_sd_session_channel_units(s, i));
        lines.push(`channel\t${format}\t${units}\t${text(x.shimmer_host_core_logandstream_sd_session_channel_name(s, i))}`);
      }
    } else if (kind === 3) {
      const bits = valueBits(s, x.shimmer_host_core_logandstream_sd_session_event_values);
      const record = x.shimmer_host_core_logandstream_sd_session_event_packet(s, scratch);
      lines.push(`event\tsample\t${hex(memory().slice(record, record + lengthOut()))}\t${bits}`);
    } else if (kind === 4 || kind === 5) {
      lines.push(`event\t${KINDS[kind]}\t${text(x.shimmer_host_core_logandstream_sd_session_event_text(s))}`);
    } else {
      throw new Error(`an SD session has no event kind ${kind}`);
    }
  }
  const records = x.shimmer_host_core_logandstream_sd_session_records(s);
  const dropped = x.shimmer_host_core_logandstream_sd_session_dropped_records(s);
  lines.push(`records\t${records}\t${dropped}`);
  return lines;
}

/** sd_session_choose_files of the names, one per line: its answer line. */
function sdSessionChoose(s, names) {
  const rc = withText(names.join("\n"), (ptr) => x.shimmer_host_core_logandstream_sd_session_choose_files(s, ptr));
  if (rc === -3) return `refused\t${text(x.shimmer_host_core_logandstream_sd_session_refusal(s))}`;
  if (rc < 0) throw new Error(`choose_files returned ${rc}`);
  const files = Array.from({ length: rc }, (_, i) => text(x.shimmer_host_core_logandstream_sd_session_file_name(s, i)));
  return ["files", files.join("\t")].join("\t");
}

function sdSessionReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== SD_SESSION_HEADER) throw new Error(`${name}: not a version 1 SD session trace`);
  const s = x.shimmer_host_core_logandstream_sd_session_new();
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      let got;
      if (op === "choosefiles") {
        got = [sdSessionChoose(s, args)];
      } else {
        let rc;
        if (op === "startfile") {
          rc = withText(args[0], (ptr) => x.shimmer_host_core_logandstream_sd_session_start_file(s, ptr));
        } else if (op === "receive") {
          rc = withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_logandstream_sd_session_receive(s, ptr, len));
        } else if (op === "finishfile") {
          rc = x.shimmer_host_core_logandstream_sd_session_finish_file(s);
        } else if (op === "finish") {
          rc = x.shimmer_host_core_logandstream_sd_session_finish(s);
        } else {
          throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
        }
        if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
        got = sdSessionDrain(s);
      }
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      compare(name, i, got, lines.slice(i + 1, end));
      i = end;
    }
  } finally {
    x.shimmer_host_core_logandstream_sd_session_free(s);
  }
}

// --- The factory test report ---------------------------------------------------------------------

/** A report's records and failed bits, as the trace writes them; text fields as hex. */
function reportLines(r) {
  const lines = [];
  const records = x.shimmer_host_core_factory_test_report_record_count(r);
  for (let record = 0; record < records; record++) {
    lines.push(`record\t${record}`);
    const count = x.shimmer_host_core_factory_test_report_field_count(r, record);
    for (let i = 0; i < count; i++) {
      const key = text(x.shimmer_host_core_factory_test_report_field_key(r, record, i));
      const t = x.shimmer_host_core_factory_test_report_field_text(r, record, i);
      if (t) {
        lines.push(`text\t${key}\t${hex(encoder.encode(text(t)))}`);
      } else {
        const number = x.shimmer_host_core_factory_test_report_field_number(r, record, i);
        const bits = new DataView(new ArrayBuffer(8));
        bits.setFloat64(0, number);
        lines.push(`number\t${key}\t${bits.getBigUint64(0).toString(16).padStart(16, "0")}`);
      }
    }
  }
  const failed = x.shimmer_host_core_factory_test_report_failed_count(r);
  for (let i = 0; i < failed; i++) {
    const test = x.shimmer_host_core_factory_test_report_failed_test(r, i);
    lines.push(`failed\t${x.shimmer_host_core_factory_test_report_failed_number(r, i)}\t${test ? text(test) : "none"}`);
  }
  return lines;
}

function factoryReportReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== FACTORY_REPORT_HEADER) throw new Error(`${name}: not a version 1 factory report trace`);
  for (let i = 1; i < lines.length; ) {
    const [kind, op, arg] = lines[i].split("\t");
    if (kind !== "call" || (op !== "parse" && op !== "verisenseparse")) {
      throw new Error(`${name} line ${i + 1}: expected a parse`);
    }
    const parse =
      op === "parse"
        ? x.shimmer_host_core_logandstream_factory_test_report_parse
        : x.shimmer_host_core_verisense_factory_test_report_parse;
    const r = withText(decoder.decode(unhex(arg)), (ptr) => parse(ptr));
    if (!r) throw new Error(`${name} line ${i + 1}: no report`);
    let got;
    try {
      got = reportLines(r);
    } finally {
      x.shimmer_host_core_factory_test_report_free(r);
    }
    let end = i + 1;
    while (end < lines.length && !lines[end].startsWith("call\t")) end++;
    compare(name, i, got, lines.slice(i + 1, end));
    i = end;
  }
}

// --- The files written beside a data file (ABI 22) ----------------------------------------------

/** What a file read holds, in the trace's form: why it does not read, or each record's fields. */
function fileRecordsLines(r) {
  const refusal = x.shimmer_host_core_file_records_refusal(r);
  if (refusal) return [`refused\t${text(refusal)}`];
  const lines = [];
  const records = x.shimmer_host_core_file_records_record_count(r);
  for (let record = 0; record < records; record++) {
    lines.push(`record\t${record}`);
    const count = x.shimmer_host_core_file_records_field_count(r, record);
    for (let i = 0; i < count; i++) {
      const key = text(x.shimmer_host_core_file_records_field_key(r, record, i));
      const t = x.shimmer_host_core_file_records_field_text(r, record, i);
      if (t) {
        lines.push(`text\t${key}\t${hex(encoder.encode(text(t)))}`);
      } else {
        const number = x.shimmer_host_core_file_records_field_number(r, record, i);
        const bits = new DataView(new ArrayBuffer(8));
        bits.setFloat64(0, number);
        lines.push(`number\t${key}\t${bits.getBigUint64(0).toString(16).padStart(16, "0")}`);
      }
    }
  }
  return lines;
}

function fileRecordsReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== FILE_RECORDS_HEADER) throw new Error(`${name}: not a version 1 file records trace`);
  for (let i = 1; i < lines.length; ) {
    const [kind, op, ...args] = lines[i].split("\t");
    if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
    let r;
    if (op === "eventfile") {
      r = withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_logandstream_event_file_parse(ptr, len));
    } else if (op === "audiowav") {
      // The file's length, a uint64_t, then the bytes.
      r = withBytes(unhex(args[1]), (ptr, len) =>
        x.shimmer_host_core_logandstream_audio_wav_header_parse(ptr, len, BigInt(args[0])),
      );
    } else if (op === "audiofingerprint") {
      r = withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_logandstream_audio_fingerprint_file_parse(ptr, len));
    } else {
      throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
    }
    if (!r) throw new Error(`${name} line ${i + 1}: no handle`);
    let got;
    try {
      got = fileRecordsLines(r);
    } finally {
      x.shimmer_host_core_file_records_free(r);
    }
    let end = i + 1;
    while (end < lines.length && !lines[end].startsWith("call\t")) end++;
    compare(name, i, got, lines.slice(i + 1, end));
    i = end;
  }
}

/** Throws at the first line the replay gave that differs from the trace's. */
function compare(name, i, got, expected) {
  for (let j = 0; j < Math.max(got.length, expected.length); j++) {
    if (got[j] !== expected[j]) {
      throw new Error(
        `${name}: the output of the call on line ${i + 1} differs at line ${i + 2 + j}:\n` +
          `  expected ${JSON.stringify(expected[j])}\n  got      ${JSON.stringify(got[j])}`,
      );
    }
  }
}

// --- The Bluetooth module's update -------------------------------------------------------------

const STEP = { NONE: 0, OPEN: 1, RECONNECT: 2, DROP: 3, WRITE: 4, PROGRESS: 5, STATUS: 6, FINISHED: 7 };

/** The update's steps as trace lines, then its deadline. */
function if820Drain(u) {
  const lines = [];
  for (;;) {
    const kind = x.shimmer_host_core_if820_update_next_step(u);
    if (kind === STEP.NONE) break;
    const at = x.shimmer_host_core_if820_update_step_values(u, scratch);
    const values = Array.from({ length: lengthOut() }, (_, i) => view().getFloat64(at + 8 * i, true));
    const stepText = () => text(x.shimmer_host_core_if820_update_step_text(u));
    if (kind === STEP.OPEN) lines.push(`step\topen\t${values[0]}`);
    else if (kind === STEP.RECONNECT) lines.push(`step\treconnect\t${values[0]}`);
    else if (kind === STEP.DROP) lines.push("step\tdrop");
    else if (kind === STEP.WRITE) {
      const ptr = x.shimmer_host_core_if820_update_step_bytes(u, scratch);
      const bytes = memory().slice(ptr, ptr + lengthOut());
      lines.push(`step\twrite\t${values[0]}\t${values[1]}\t${hex(bytes)}`);
    } else if (kind === STEP.PROGRESS) lines.push(`step\tprogress\t${values[0]}\t${values[1]}`);
    else if (kind === STEP.STATUS) lines.push(`step\tstatus\t${stepText()}`);
    else if (kind === STEP.FINISHED) lines.push(`step\tfinished\t${values.join("\t")}\t${stepText()}`);
    else throw new Error(`unknown step ${kind}`);
  }
  const deadline = x.shimmer_host_core_if820_update_next_deadline(u);
  lines.push(`deadline\t${deadline < 0n ? "none" : deadline}`);
  return lines;
}

function if820Replay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== IF820_HEADER) throw new Error(`${name}: not a version 1 module update trace`);
  const [, image, chunk] = lines[1].split("\t");
  const u = withBytes(unhex(image), (ptr, len) => x.shimmer_host_core_if820_update_new(ptr, len, Number(chunk)));
  try {
    for (let i = 2; i < lines.length; ) {
      const [kind, op, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const n = (k) => Number(args[k]);
      const t = (k) => BigInt(args[k]);
      let rc;
      if (op === "start") rc = x.shimmer_host_core_if820_update_start(u, t(0));
      else if (op === "opened") rc = x.shimmer_host_core_if820_update_opened(u, n(0), n(1), t(2));
      else if (op === "openfailed") {
        rc = withText(args[3], (why) => x.shimmer_host_core_if820_update_open_failed(u, n(0), why, n(1), t(2)));
      } else if (op === "written") rc = x.shimmer_host_core_if820_update_written(u, n(0), n(1), t(2));
      else if (op === "status") rc = x.shimmer_host_core_if820_update_status(u, n(0), t(1));
      else if (op === "linklost") rc = x.shimmer_host_core_if820_update_link_lost(u, t(0));
      else if (op === "cancel") rc = x.shimmer_host_core_if820_update_cancel(u, t(0));
      else if (op === "tick") rc = x.shimmer_host_core_if820_update_tick(u, t(0));
      else throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
      if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      const got = if820Drain(u);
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
    x.shimmer_host_core_if820_update_free(u);
  }
}

// --- The dock protocol ----------------------------------------------------------------------------

const EXPANSION_BOARD_MEMORY = 19;
const DOCK_RESULT = 20;

/** Everything one dock call produced, in the trace's form: writes, events, the next deadline. */
function dockDrain(d) {
  const lines = [];
  for (let w = x.shimmer_host_core_logandstream_dock_next_write(d, scratch); w; w = x.shimmer_host_core_logandstream_dock_next_write(d, scratch)) {
    lines.push(`write\t${hex(memory().slice(w, w + lengthOut()))}`);
  }
  const eventText = () => text(x.shimmer_host_core_logandstream_dock_event_text(d));
  const bits = () => valueBits(d, x.shimmer_host_core_logandstream_dock_event_values);
  for (let kind = x.shimmer_host_core_logandstream_dock_next_event(d); kind !== 0; kind = x.shimmer_host_core_logandstream_dock_next_event(d)) {
    if (kind === 1) lines.push(`event\tstate\t${STATES[x.shimmer_host_core_logandstream_dock_event_state(d)]}`);
    else if (kind === 2) lines.push(`event\tinitialised\t${eventText()}`);
    else if (kind === 10) lines.push(`event\tbattery\t${bits()}\t${eventText()}`);
    else if (kind === REAL_TIME_CLOCK) lines.push(`event\tclock\t${bits()}`);
    else if (kind === EXPANSION_BOARD_MEMORY) {
      const offset = bits();
      const ptr = x.shimmer_host_core_logandstream_dock_event_bytes(d, scratch);
      lines.push(`event\tmemory\t${offset}\t${hex(memory().slice(ptr, ptr + lengthOut()))}`);
    } else if (kind === DOCK_RESULT) lines.push(`event\tdockresult\t${bits()}\t${eventText()}`);
    else if (kind === FACTORY_TEST_RESULT) {
      lines.push(`event\tfactorytest\t${bits()}\t${hex(encoder.encode(eventText()))}`);
    } else if (KINDS[kind]) lines.push(`event\t${KINDS[kind]}\t${eventText()}`);
    else throw new Error(`a dock has no event kind ${kind}`);
  }
  const deadline = x.shimmer_host_core_logandstream_dock_next_deadline(d);
  lines.push(deadline === -1n ? "deadline\tnone" : `deadline\t${deadline}`);
  return lines;
}

/** A query's answer, the trace's lines before the deadline. */
function dockAnswer(d, op, args) {
  const maybe = (ptr) => text(ptr) ?? "none";
  if (op === "identity") {
    const device = [1, 2, 3, 4, 5, 6, 7, 8].map((item) => x.shimmer_host_core_logandstream_dock_device(d, item));
    const config = x.shimmer_host_core_logandstream_dock_configuration(d, scratch);
    return [
      `identity\t${maybe(x.shimmer_host_core_logandstream_dock_mac_address(d))}\t${device[0] === -1 ? "none" : device.join("\t")}`,
      `configuration\t${config ? hex(memory().slice(config, config + lengthOut())) : "none"}`,
    ];
  }
  if (op === "clocksettime") {
    const ms = x.shimmer_host_core_logandstream_dock_clock_set_time(d);
    return [`clocksettime\t${Number.isNaN(ms) ? "none" : doubleBits(ms)}`];
  }
  if (op === "namesunsupported") return [`namesunsupported\t${maybe(x.shimmer_host_core_logandstream_dock_names_unsupported(d))}`];
  if (op === "readnames") {
    const valid = withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_logandstream_dock_read_names(d, ptr, len));
    const names = [0, 1, 2, 3].map((f) => text(x.shimmer_host_core_logandstream_dock_names(d, f)));
    return [`names\t${valid}\t${names.join("\t")}\t${maybe(x.shimmer_host_core_logandstream_dock_names_problem(d))}`];
  }
  if (op === "buildnames") {
    const [c, b, u, m] = args;
    const record = withText(c, (cp) =>
      withText(b, (bp) =>
        withText(u, (up) =>
          withText(m, (mp) => {
            const ptr = x.shimmer_host_core_logandstream_dock_build_names(d, cp, bp, up, mp, scratch);
            return ptr ? hex(memory().slice(ptr, ptr + lengthOut())) : "none";
          }),
        ),
      ),
    );
    return [`record\t${record}`];
  }
  if (op === "namecheck") {
    const field = Number(args[0]);
    const limit = x.shimmer_host_core_logandstream_dock_name_limit(d, field);
    const problem = withText(args[1], (t) => maybe(x.shimmer_host_core_logandstream_dock_name_problem(d, field, t)));
    const preview = withText(args[1], (t) => text(x.shimmer_host_core_logandstream_dock_name_preview(d, field, t)));
    const stock = text(x.shimmer_host_core_logandstream_dock_stock_name(d, field));
    return [`namecheck\t${limit}\t${problem}\t${preview}\t${stock}`];
  }
  // ABI 36: the docked device's calibrations, their warnings and the rewritten bytes.
  if (op === "calibrations") {
    const lines = [];
    for (let c = 0; c < x.shimmer_host_core_logandstream_dock_calibration_count(d); c++) {
      const at = x.shimmer_host_core_logandstream_dock_calibration_values(d, c, scratch);
      const values = Array.from({ length: lengthOut() }, (_, k) =>
        view().getBigUint64(at + 8 * k, true).toString(16).padStart(16, "0"),
      );
      lines.push(
        [
          "calibration",
          x.shimmer_host_core_logandstream_dock_calibration_sensor_id(d, c),
          x.shimmer_host_core_logandstream_dock_calibration_range(d, c),
          text(x.shimmer_host_core_logandstream_dock_calibration_sensor_key(d, c)),
          text(x.shimmer_host_core_logandstream_dock_calibration_range_label(d, c)),
          values.join(" "),
        ].join("\t"),
      );
    }
    return lines;
  }
  if (op === "calibrationwarnings") {
    return calibrationWarningLines(x.shimmer_host_core_logandstream_dock_calibration_warning_count(d), (k) => [
      x.shimmer_host_core_logandstream_dock_calibration_warning_key(d, k),
      x.shimmer_host_core_logandstream_dock_calibration_warning(d, k),
    ]);
  }
  // ABI 49: a configuration of the docked device given the card's calibration file, then edits.
  if (op === "hostcalibrations") {
    const c = x.shimmer_host_core_logandstream_config_new_from_dock(d);
    if (!c) throw new Error("a configuration once the dock has read it");
    try {
      const file = args[0] === "-" ? new Uint8Array(0) : unhex(args[0]);
      const taken = withBytes(file, (ptr, len) => x.shimmer_host_core_logandstream_config_apply_calibration_dump(c, ptr, len));
      if (taken < 0) throw new Error(`config_apply_calibration_dump returned ${taken}`);
      for (const edit of args[1].split(",").filter((e) => e !== "-")) {
        const [name, value] = edit.split("=");
        let rc;
        if (name.startsWith("calibration:")) {
          const [sensor, range, time] = name.slice("calibration:".length).split(":");
          const v = value.split(";").map(Number);
          rc = withDoubles(v.slice(0, 3), (o) =>
            withDoubles(v.slice(3, 6), (s) =>
              withDoubles(v.slice(6, 15), (a) =>
                x.shimmer_host_core_logandstream_config_set_calibration_for_range(c, Number(sensor), Number(range), o, s, a, BigInt(time)),
              ),
            ),
          );
        } else {
          rc = withText(name, (k) => x.shimmer_host_core_logandstream_config_set(c, k, BigInt(value)));
        }
        if (rc !== 0) throw new Error(`hostcalibrations edit ${edit} refused: ${rc}`);
      }
      const bytes = x.shimmer_host_core_logandstream_config_bytes(c, scratch);
      const held = hex(memory().slice(bytes, bytes + lengthOut()));
      const dump = x.shimmer_host_core_logandstream_config_calibration_dump(c, scratch);
      const back = dump ? hex(memory().slice(dump, dump + lengthOut())) : "none";
      return [`hostcalibrations\t${taken}\t${held}\t${back}`];
    } finally {
      x.shimmer_host_core_logandstream_config_free(c);
    }
  }
  if (op === "rewrittenbytes") {
    const ranges = [];
    for (let r = 0; r < x.shimmer_host_core_logandstream_dock_config_rewritten_range_count(d); r++) {
      const mask = x.shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d, r).toString(16).padStart(2, "0");
      ranges.push(
        `${x.shimmer_host_core_logandstream_dock_config_rewritten_range_start(d, r)}+${x.shimmer_host_core_logandstream_dock_config_rewritten_range_length(d, r)}/${mask}`,
      );
    }
    return [`rewrittenbytes\t${ranges.length ? ranges.join(" ") : "none"}`];
  }
  return [];
}

/** Makes one dock trace call through the module; a query makes none. */
function dockCall(d, op, mono, wall, args) {
  switch (op) {
    case "connect":
      return x.shimmer_host_core_logandstream_dock_connect(d, mono, wall);
    case "receive":
      return withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_logandstream_dock_receive(d, ptr, len, mono, wall));
    case "tick":
      return x.shimmer_host_core_logandstream_dock_tick(d, mono, wall);
    case "linklost":
      return withText(args[0] ?? "", (reason) => x.shimmer_host_core_logandstream_dock_link_lost(d, reason, mono, wall));
    case "readbattery":
      return x.shimmer_host_core_logandstream_dock_read_battery(d, mono, wall);
    case "readclock":
      return x.shimmer_host_core_logandstream_dock_read_real_time_clock(d, mono, wall);
    case "setclock":
      return x.shimmer_host_core_logandstream_dock_set_real_time_clock(d, mono, wall);
    case "readconfig":
      return x.shimmer_host_core_logandstream_dock_read_configuration(d, mono, wall);
    case "clockwithconfig": {
      // Whether a configuration write sets the clock first (ABI 31); it sends nothing, and the
      // setting must then read back as set.
      const on = Number(args[0]);
      const rc = x.shimmer_host_core_logandstream_dock_set_clock_with_configuration(d, on);
      const now = x.shimmer_host_core_logandstream_dock_clock_with_configuration(d);
      if (now !== on) throw new Error(`clockwithconfig ${on}: the setting reads back as ${now}`);
      return rc;
    }
    case "writeconfig":
      return withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_logandstream_dock_write_configuration(d, ptr, len, mono, wall));
    case "readmemory":
      return x.shimmer_host_core_logandstream_dock_read_expansion_board_memory(d, Number(args[0]), Number(args[1]), mono, wall);
    case "writememory":
      return withBytes(unhex(args[1]), (ptr, len) =>
        x.shimmer_host_core_logandstream_dock_write_expansion_board_memory(d, Number(args[0]), ptr, len, mono, wall),
      );
    case "readbtversion":
      return x.shimmer_host_core_logandstream_dock_read_bluetooth_module_version(d, mono, wall);
    case "factorytest":
      return x.shimmer_host_core_logandstream_dock_start_factory_test(d, Number(args[0]), mono, wall);
    case "readclocksettime":
      return x.shimmer_host_core_logandstream_dock_read_clock_set_time(d, mono, wall);
    case "writeboardid":
      return withBytes(unhex(args[1]), (ptr, len) =>
        x.shimmer_host_core_logandstream_dock_write_expansion_board_id(d, Number(args[0]), ptr, len, mono, wall),
      );
    case "enterbootloader":
      return x.shimmer_host_core_logandstream_dock_enter_bootloader(d, Number(args[0]), mono, wall);
    case "writeboard":
      return x.shimmer_host_core_logandstream_dock_write_expansion_board(d, Number(args[0]), Number(args[1]), Number(args[2]), mono, wall);
    case "clocksettime":
    case "identity":
    case "namesunsupported":
    case "readnames":
    case "buildnames":
    case "namecheck":
    case "calibrations":
    case "calibrationwarnings":
    case "rewrittenbytes":
    case "hostcalibrations":
      return 0;
    default:
      throw new Error(`unknown dock call ${op}`);
  }
}

function dockReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== DOCK_HEADER) throw new Error(`${name}: not a version 1 dock trace`);
  const d = x.shimmer_host_core_logandstream_dock_new();
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, mono, wall, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const rc = dockCall(d, op, BigInt(mono), BigInt(wall), args);
      if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      const got = [...dockAnswer(d, op, args), ...dockDrain(d)];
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
    x.shimmer_host_core_logandstream_dock_free(d);
  }
}

// --- A multi-slot dock's own protocol ------------------------------------------------------------

const OCCUPANCY = 21;
const ACTIVE_SLOT = 22;
const SMARTDOCK_RESTARTED = 23;
const SMARTDOCK_RESULT = 24;

/** Everything one base call produced, in the trace's form: writes, events, the next deadline. */
function smartDockDrain(b) {
  const lines = [];
  for (let w = x.shimmer_host_core_smartdock_next_write(b, scratch); w; w = x.shimmer_host_core_smartdock_next_write(b, scratch)) {
    lines.push(`write\t${hex(memory().slice(w, w + lengthOut()))}`);
  }
  const eventText = () => text(x.shimmer_host_core_smartdock_event_text(b));
  const bits = () => valueBits(b, x.shimmer_host_core_smartdock_event_values);
  for (let kind = x.shimmer_host_core_smartdock_next_event(b); kind !== 0; kind = x.shimmer_host_core_smartdock_next_event(b)) {
    if (kind === 1) lines.push(`event\tstate\t${STATES[x.shimmer_host_core_smartdock_event_state(b)]}`);
    else if (kind === 2) lines.push(`event\tinitialised\t${eventText()}`);
    else if (kind === OCCUPANCY) lines.push(`event\toccupancy\t${bits()}`);
    else if (kind === ACTIVE_SLOT) lines.push(`event\tactiveslot\t${bits()}`);
    else if (kind === SMARTDOCK_RESTARTED) lines.push("event\trestarted");
    else if (kind === SMARTDOCK_RESULT) lines.push(`event\tbaseresult\t${bits()}\t${eventText()}`);
    else if (KINDS[kind]) lines.push(`event\t${KINDS[kind]}\t${eventText()}`);
    else throw new Error(`a base has no event kind ${kind}`);
  }
  const deadline = x.shimmer_host_core_smartdock_next_deadline(b);
  lines.push(deadline === -1n ? "deadline\tnone" : `deadline\t${deadline}`);
  return lines;
}

/** Makes one base call through the module; a query makes none. */
function smartDockCall(b, op, mono, wall, args) {
  switch (op) {
    case "connect":
      return x.shimmer_host_core_smartdock_connect(b, mono, wall);
    case "receive":
      return withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_smartdock_receive(b, ptr, len, mono, wall));
    case "tick":
      return x.shimmer_host_core_smartdock_tick(b, mono, wall);
    case "linklost":
      return withText(args[0] ?? "", (reason) => x.shimmer_host_core_smartdock_link_lost(b, reason, mono, wall));
    case "readoccupancy":
      return x.shimmer_host_core_smartdock_read_occupancy(b, mono, wall);
    case "readactiveslot":
      return x.shimmer_host_core_smartdock_read_active_slot(b, mono, wall);
    case "selectslot":
      return x.shimmer_host_core_smartdock_select_slot(b, Number(args[0]), Number(args[1]), mono, wall);
    case "disconnectall":
      return x.shimmer_host_core_smartdock_disconnect_all_slots(b, mono, wall);
    case "base":
      return 0;
    default:
      throw new Error(`unknown base call ${op}`);
  }
}

/** A query's answer, the trace's lines before the deadline. */
function smartDockAnswer(b, op) {
  if (op !== "base") return [];
  const version = [1, 2, 3, 4, 5].map((item) => x.shimmer_host_core_smartdock_base(b, item));
  const slots = x.shimmer_host_core_smartdock_slot_count(b);
  return [`base\t${version[0] === -1 ? "none" : version.join("\t")}\t${slots}`];
}

/** A base's trace, and a dock for its Shimmer's UART: a new one at each `uartconnect`. */
function smartDockReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== SMART_DOCK_HEADER) throw new Error(`${name}: not a version 1 smart dock trace`);
  const b = x.shimmer_host_core_smartdock_new();
  let uart = 0;
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, mono, wall, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      let got;
      if (op.startsWith("uart")) {
        const dockOp = op.slice("uart".length);
        if (dockOp === "connect") {
          if (uart) x.shimmer_host_core_logandstream_dock_free(uart);
          uart = x.shimmer_host_core_logandstream_dock_new();
        }
        const rc = dockCall(uart, dockOp, BigInt(mono), BigInt(wall), args);
        if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
        got = dockDrain(uart);
      } else {
        const rc = smartDockCall(b, op, BigInt(mono), BigInt(wall), args);
        if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
        got = [...smartDockAnswer(b, op), ...smartDockDrain(b)];
      }
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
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
    if (uart) x.shimmer_host_core_logandstream_dock_free(uart);
    x.shimmer_host_core_smartdock_free(b);
  }
}

// --- The Verisense vectors ----------------------------------------------------------------------

/** The requests as the vectors name them, in the order of their SHIMMER_VERISENSE_REQUEST_ codes. */
const VERISENSE_REQUESTS = [
  "read_status", "read_status2", "read_pending_events", "start_streaming", "stop_streaming",
  "write_time", "read_time", "read_logged_data", "write_logged_data_ack", "write_logged_data_nack",
  "write_production_config", "read_production_config", "read_operational_config",
  "write_operational_config", "write_disconnect_device_side", "read_rwc_schedule",
  "read_flash_lookup_table", "read_sensor_event_log", "read_record_buffer_details",
  "read_ble_link_parameters", "write_ble_link_optimisation", "write_erase_production_configuration",
  "write_erase_operational_configuration", "write_clear_pending_events", "write_erase_logged_data",
  "write_dfu_mode",
];
/** The payloads as the vectors name them, in the order of their SHIMMER_VERISENSE_PAYLOAD_ codes. */
const VERISENSE_PAYLOADS = [
  "status", "production_config", "time", "pending_events", "rwc_schedule", "record_buffer_details",
  "event_log", "flash_lookup_table", "crc_error_bank_indexes", "ble_link_parameters",
];
const REFUSED = -3;

const codeOf = (names, name) => {
  const i = names.indexOf(name);
  if (i < 0) throw new Error(`unknown name ${name}`);
  return i + 1;
};
// A NaN is written as the core's quiet NaN, `f64::NAN`: JavaScript does not keep a NaN's bits, and
// setFloat64 writes whichever NaN the engine chooses (ECMAScript, NumericToRawBytes).
const doubleBits = (value) => {
  if (Number.isNaN(value)) return "7ff8000000000000";
  const bits = new DataView(new ArrayBuffer(8));
  bits.setFloat64(0, value);
  return bits.getBigUint64(0).toString(16).padStart(16, "0");
};

/** A string's key passed NUL-terminated to f. */
const withKey = (key, f) => withBytes(encoder.encode(key + "\0"), (ptr) => f(ptr));

function configBytes(c) {
  const ptr = x.shimmer_host_core_verisense_config_bytes(c, scratch);
  return hex(memory().slice(ptr, ptr + lengthOut()));
}

/** What a change to an operational configuration gave, as the vectors write it. */
function changed(c, rc) {
  const lines = [];
  if (rc === 0) lines.push("ok");
  else if (rc === REFUSED) lines.push(`refused\t${text(x.shimmer_host_core_verisense_config_refusal(c))}`);
  else throw new Error(`a change returned ${rc}`);
  for (let i = 0, n = x.shimmer_host_core_verisense_config_note_count(c); i < n; i++) {
    lines.push(`note\t${text(x.shimmer_host_core_verisense_config_note(c, i))}`);
  }
  lines.push(`bytes\t${configBytes(c)}`);
  return lines;
}

/** A config_get's return code and value. */
function configGet(c, keyPtr) {
  return withBytes(new Uint8Array(15), (ptr) => {
    const at = Math.ceil(ptr / 8) * 8;
    const rc = x.shimmer_host_core_verisense_config_get(c, keyPtr, at);
    return [rc, view().getBigInt64(at, true)];
  });
}

/** A record's fields, by its accessors, as the vectors write them. */
function fieldLines(count, key, number, textOf) {
  const lines = [];
  for (let i = 0; i < count; i++) {
    const t = text(textOf(i));
    lines.push(t !== null ? `text\t${text(key(i))}\t${t}` : `number\t${text(key(i))}\t${doubleBits(number(i))}`);
  }
  return lines;
}

/** A block's doubles, as the 16 hex digits of their IEEE bits, separated by spaces. */
function blockBits(b, doubles) {
  const ptr = doubles(b, scratch);
  const count = lengthOut();
  const bits = [];
  for (let i = 0; i < count; i++) {
    bits.push(view().getBigUint64(ptr + 8 * i, true).toString(16).padStart(16, "0"));
  }
  return bits.join(" ");
}

/** A block as the vectors write it: its fields, its channels, its times, its values. */
function blockLines(b) {
  const lines = fieldLines(
    x.shimmer_host_core_verisense_block_field_count(b),
    (i) => x.shimmer_host_core_verisense_block_field_key(b, i),
    (i) => x.shimmer_host_core_verisense_block_field_number(b, i),
    (i) => x.shimmer_host_core_verisense_block_field_text(b, i),
  );
  for (let i = 0, n = x.shimmer_host_core_verisense_block_channel_count(b); i < n; i++) {
    const name = text(x.shimmer_host_core_verisense_block_channel_name(b, i));
    const units = text(x.shimmer_host_core_verisense_block_channel_units(b, i));
    lines.push(`channel\t${name}\t${units}\t${x.shimmer_host_core_verisense_block_channel_has_raw(b, i)}`);
  }
  lines.push(`times\t${blockBits(b, x.shimmer_host_core_verisense_block_times)}`);
  lines.push(`calibrated\t${blockBits(b, x.shimmer_host_core_verisense_block_calibrated)}`);
  lines.push(`raw\t${blockBits(b, x.shimmer_host_core_verisense_block_raw)}`);
  return lines;
}

/** File `i` of a files handle as the vectors write it. */
function fileLines(f, i) {
  const lines = [`file\t${i}`];
  for (let p = 0, n = x.shimmer_host_core_verisense_files_payload_count(f, i); p < n; p++) {
    lines.push(`payload\t${p}`);
    lines.push(
      ...fieldLines(
        x.shimmer_host_core_verisense_files_payload_field_count(f, i, p),
        (k) => x.shimmer_host_core_verisense_files_payload_field_key(f, i, p, k),
        (k) => x.shimmer_host_core_verisense_files_payload_field_number(f, i, p, k),
        (k) => x.shimmer_host_core_verisense_files_payload_field_text(f, i, p, k),
      ),
    );
    for (let b = 0, k = x.shimmer_host_core_verisense_files_block_count(f, i, p); b < k; b++) {
      lines.push(`block\t${b}`, ...blockLines(x.shimmer_host_core_verisense_files_block(f, i, p, b)));
    }
  }
  for (let k = 0, n = x.shimmer_host_core_verisense_files_problem_count(f, i); k < n; k++) {
    lines.push(`problem\t${k}`);
    lines.push(
      ...fieldLines(
        x.shimmer_host_core_verisense_files_problem_field_count(f, i, k),
        (j) => x.shimmer_host_core_verisense_files_problem_field_key(f, i, k, j),
        (j) => x.shimmer_host_core_verisense_files_problem_field_number(f, i, k, j),
        (j) => x.shimmer_host_core_verisense_files_problem_field_text(f, i, k, j),
      ),
    );
  }
  return lines;
}

/** Makes one vector call (split at the tabs); what it gave, as the vectors write it. */
function verisenseCall(m, state, call) {
  const lines = [];
  switch (call[1]) {
    case "request": {
      const rc = withBytes(unhex(call[4]), (ptr, len) =>
        x.shimmer_host_core_verisense_request(m, codeOf(VERISENSE_REQUESTS, call[2]), BigInt(call[3]), ptr, len),
      );
      if (rc === 0) {
        const ptr = x.shimmer_host_core_verisense_request_bytes(m, scratch);
        lines.push(`request\t${hex(memory().slice(ptr, ptr + lengthOut()))}`);
      } else if (rc === REFUSED) {
        lines.push(`refused\t${text(x.shimmer_host_core_verisense_refusal(m))}`);
      } else {
        throw new Error(`request returned ${rc}`);
      }
      break;
    }
    case "receive": {
      const rc = withBytes(unhex(call[2]), (ptr, len) => x.shimmer_host_core_verisense_receive(m, ptr, len));
      if (rc !== 0) throw new Error(`receive returned ${rc}`);
      for (let kind = x.shimmer_host_core_verisense_next_received(m); kind !== 0; kind = x.shimmer_host_core_verisense_next_received(m)) {
        if (kind === 1) {
          const header = x.shimmer_host_core_verisense_received_header(m).toString(16).padStart(2, "0");
          const ptr = x.shimmer_host_core_verisense_received_payload(m, scratch);
          lines.push(`message\t${header}\t${hex(memory().slice(ptr, ptr + lengthOut()))}`);
        } else if (kind === 2) {
          lines.push(`dropped\t${x.shimmer_host_core_verisense_received_dropped(m)}`);
        } else {
          throw new Error(`unknown kind received ${kind}`);
        }
      }
      break;
    }
    case "reset":
      if (x.shimmer_host_core_verisense_reset(m) !== 0) throw new Error("reset failed");
      break;
    case "payload": {
      const rc = withBytes(unhex(call[3]), (ptr, len) =>
        x.shimmer_host_core_verisense_parse_payload(m, codeOf(VERISENSE_PAYLOADS, call[2]), ptr, len),
      );
      if (rc === REFUSED) {
        lines.push(`refused\t${text(x.shimmer_host_core_verisense_refusal(m))}`);
        break;
      }
      if (rc !== 0) throw new Error(`payload returned ${rc}`);
      for (let r = 0, records = x.shimmer_host_core_verisense_payload_record_count(m); r < records; r++) {
        lines.push(`record\t${r}`);
        for (let i = 0, n = x.shimmer_host_core_verisense_payload_field_count(m, r); i < n; i++) {
          const key = text(x.shimmer_host_core_verisense_payload_field_key(m, r, i));
          const t = text(x.shimmer_host_core_verisense_payload_field_text(m, r, i));
          lines.push(
            t === null
              ? `number\t${key}\t${doubleBits(x.shimmer_host_core_verisense_payload_field_number(m, r, i))}`
              : `text\t${key}\t${t}`,
          );
        }
      }
      break;
    }
    case "crccheck":
      lines.push(`crccheck\t${withBytes(unhex(call[2]), (ptr, len) => x.shimmer_host_core_verisense_crc_check(ptr, len))}`);
      break;
    case "config": {
      x.shimmer_host_core_verisense_config_free(state.config);
      const [major, minor, fwMajor, fwMinor, fwInternal] = call.slice(2, 7).map(Number);
      state.config = withBytes(unhex(call[7]), (ptr, len) =>
        x.shimmer_host_core_verisense_config_new(major, minor, fwMajor, fwMinor, fwInternal, ptr, len),
      );
      const c = state.config;
      if (!c) {
        lines.push("config\tnone");
        break;
      }
      lines.push(`bytes\t${configBytes(c)}`);
      for (let i = 0, n = x.shimmer_host_core_verisense_config_setting_count(c); i < n; i++) {
        const keyPtr = x.shimmer_host_core_verisense_config_setting_key(c, i);
        const [rc, value] = configGet(c, keyPtr);
        if (rc !== 0) throw new Error(`get returned ${rc}`);
        lines.push(`setting\t${text(keyPtr)}\t${text(x.shimmer_host_core_verisense_config_setting_label(c, i))}\t${value}`);
        for (let j = 0, k = x.shimmer_host_core_verisense_config_setting_option_count(c, i); j < k; j++) {
          const v = x.shimmer_host_core_verisense_config_setting_option_value(c, i, j);
          lines.push(`option\t${v}\t${text(x.shimmer_host_core_verisense_config_setting_option_label(c, i, j))}`);
        }
      }
      for (let i = 0, n = x.shimmer_host_core_verisense_config_sensor_count(c); i < n; i++) {
        const keyPtr = x.shimmer_host_core_verisense_config_sensor_key(c, i);
        lines.push(`sensor\t${text(keyPtr)}\t${x.shimmer_host_core_verisense_config_sensor_enabled(c, keyPtr)}`);
      }
      break;
    }
    case "set": {
      const c = state.config;
      const rc = withKey(call[2], (k) => x.shimmer_host_core_verisense_config_set(c, k, BigInt(call[3])));
      lines.push(...changed(c, rc));
      break;
    }
    case "get": {
      const c = state.config;
      const [rc, value] = withKey(call[2], (k) => configGet(c, k));
      lines.push(rc === 0 ? `value\t${value}` : `refused\t${text(x.shimmer_host_core_verisense_config_refusal(c))}`);
      break;
    }
    case "sensor": {
      const c = state.config;
      const rc = withKey(call[2], (k) => x.shimmer_host_core_verisense_config_set_sensor_enabled(c, k, Number(call[3])));
      lines.push(...changed(c, rc));
      break;
    }
    case "ppgneedshub":
      lines.push(`ppgneedshub\t${x.shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(state.config)}`);
      break;
    case "hubissues": {
      const c = state.config;
      const count = x.shimmer_host_core_verisense_config_issue_count(c);
      lines.push(`issues\t${count}`);
      for (let i = 0; i < count; i++) {
        lines.push(
          `issue\t${text(x.shimmer_host_core_verisense_config_issue_key(c, i))}\t${text(x.shimmer_host_core_verisense_config_issue(c, i))}`,
        );
      }
      break;
    }
    case "stream": {
      x.shimmer_host_core_verisense_stream_free(state.stream);
      const [major, minor, fwMajor, fwMinor, fwInternal] = call.slice(2, 7).map(Number);
      const c = withBytes(unhex(call[7]), (ptr, len) =>
        x.shimmer_host_core_verisense_config_new(major, minor, fwMajor, fwMinor, fwInternal, ptr, len),
      );
      if (!c) throw new Error("no operational configuration for the stream");
      state.stream = x.shimmer_host_core_verisense_stream_new(c);
      x.shimmer_host_core_verisense_config_free(c);
      break;
    }
    case "decode": {
      const s = state.stream;
      const rc = withBytes(unhex(call[2]), (ptr, len) => x.shimmer_host_core_verisense_stream_decode(s, ptr, len));
      if (rc === 0) lines.push(...blockLines(x.shimmer_host_core_verisense_stream_block(s)));
      else if (rc === REFUSED) lines.push(`refused\t${text(x.shimmer_host_core_verisense_stream_refusal(s))}`);
      else throw new Error(`decode returned ${rc}`);
      break;
    }
    case "files":
      x.shimmer_host_core_verisense_files_free(state.files);
      state.files = x.shimmer_host_core_verisense_files_new();
      break;
    case "read": {
      const f = state.files;
      const rc = withBytes(unhex(call[2]), (ptr, len) => x.shimmer_host_core_verisense_files_read(f, ptr, len));
      if (rc !== 0) throw new Error(`read returned ${rc}`);
      lines.push(...fileLines(f, x.shimmer_host_core_verisense_files_count(f) - 1));
      break;
    }
    case "recover": {
      const f = state.files;
      if (x.shimmer_host_core_verisense_files_recover_rtc(f) !== 0) throw new Error("recover failed");
      for (let i = 0, n = x.shimmer_host_core_verisense_files_count(f); i < n; i++) lines.push(...fileLines(f, i));
      break;
    }
    default: {
      const more = verisenseCallAbi19(state, call) ?? verisenseUtilityCall(m, call);
      if (more === null) throw new Error(`unknown call ${call[1]}`);
      lines.push(...more);
    }
  }
  return lines;
}

function verisenseReplay(name, vectors) {
  const lines = vectors.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== VERISENSE_HEADER) throw new Error(`${name}: not version 1 Verisense vectors`);
  const m = x.shimmer_host_core_verisense_new();
  const state = { config: 0, stream: 0, files: 0, calibration: 0 };
  try {
    for (let i = 1; i < lines.length; ) {
      const call = lines[i].split("\t");
      if (call[0] !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      const got = verisenseCall(m, state, call);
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
    x.shimmer_host_core_verisense_config_free(state.config);
    x.shimmer_host_core_verisense_stream_free(state.stream);
    x.shimmer_host_core_verisense_files_free(state.files);
    x.shimmer_host_core_verisense_calibration_free(state.calibration);
    x.shimmer_host_core_verisense_free(m);
  }
}

// --- A Verisense on one link, and its firmware update (ABI 20) ------------------------------------

const VERISENSE_SESSION_HEADER = "shimmer-host-core-verisense-session-trace\t1";
const VERISENSE_DFU_HEADER = "shimmer-host-core-verisense-dfu-trace\t1";
const VERISENSE_CAUSES = ["timeout", "linklost", "unexpectedreply", "refused"];
const VERISENSE_SESSION_REQUESTS = ["start_streaming", "stop_streaming", "write_operational_config"];
const VERISENSE_EVENT = {
  READY: 25,
  RESULT: 26,
  STREAM: 27,
  SYNC_DATA: 28,
  SYNC_RESULT: 29,
  // The session's operations (ABI 23).
  CALIBRATION: 35,
  PPG_LED_TEST_FAILED: 36,
  DEBUG_REPLY: 37,
  PAYLOAD_CRC_ERRORS: 38,
  FACTORY_TEST_REPORT_TEXT: 39,
  FACTORY_TEST_REPORT: 40,
  OPERATION_RESULT: 41,
  // The session's queries (ABI 51).
  QUERY_RESULT: 62,
  // The session's operations for production and service (ABI 53).
  THROUGHPUT: 63,
  HUB_FIRMWARE_PROGRESS: 64,
  HUB_FIRMWARE_VERSION: 65,
};
// An operation by its code, as the traces name it; a debug command by its own name instead.
const VERISENSE_OPERATIONS = [
  "read_calibration",
  "write_calibration",
  "start_ppg_led_test",
  "stop_ppg_led_test",
  "debug_command",
  "factory_test_report",
  "write_production_config",
  "hardware_test",
  "enter_dfu_mode",
  "throughput_test",
  "upload_hub_firmware",
];
const VERISENSE_OPERATION_HARDWARE_TEST = 7;
const VERISENSE_OPERATION_DEBUG_COMMAND = 4;
// A query by its code, as the traces name it.
const VERISENSE_QUERIES = [
  "status",
  "status2",
  "time",
  "set_time",
  "ble_link_parameters",
  "ble_link_optimisation",
  "pending_events",
  "event_log",
  "record_buffer_details",
  "rwc_schedule",
  "flash_lookup_table",
  "production_config",
  "operational_config",
];
const PPG_LED_TEST_FAILURES = ["ppg-comms", "not-supported", "no-response", "unknown"];
// A debug command's name by its code, the firmware's debug mode.
const DEBUG_COMMANDS = {
  0x02: "erase_flash_lookup_table",
  0x04: "erase_long_term_flash",
  0x05: "erase_short_term_flash_1",
  0x06: "erase_short_term_flash_2",
  0x07: "erase_operational_config",
  0x08: "erase_production_config",
  0x09: "clear_pending_events",
  0x0a: "erase_logged_data",
  0x0c: "load_test_lookup_table",
  0x0d: "led_test",
  0x0f: "check_payload_crc_errors",
  0x11: "power_profiler",
  0x13: "system_reset",
  0x14: "ic_power_consumption_test",
  0x15: "delete_all_bonds",
  0x19: "retire_flash_block",
};

/** A trace's debug command request bytes as the call's arguments: the debug mode after the header
 * and the length, then the first argument (one byte, or two LSB first) and the second (two). */
function debugCommandArguments(request) {
  const le = (bytes) => bytes.reduceRight((n, b) => n * 256 + b, 0);
  const args = request.subarray(4);
  const first = Math.min(2, args.length);
  return [request[3], le(args.subarray(0, first)), le(args.subarray(first))];
}
const RETRY = { GIVE_UP: 0, AGAIN: 1, CANCELLED: 2 };
const DFU_STEP = { NONE: 0, WRITE: 1, PROGRESS: 2, STATUS: 3, LOG: 4, FINISHED: 5 };
const DFU_CHANNELS = ["serial", "controlpoint", "packet", "buttonless"];
const DFU_OBJECTS = ["init", "firmware"];
const DFU_RETRY_DELAY_MS = 2000;

/** The doubles a values call left at `at`, `lengthOut()` of them. */
const doublesAt = (at) => Array.from({ length: lengthOut() }, (_, i) => view().getFloat64(at + 8 * i, true));
/** The bytes a buffer call left at `ptr`, `lengthOut()` of them. */
const bytesAt = (ptr) => (ptr ? memory().slice(ptr, ptr + lengthOut()) : new Uint8Array(0));

/** A session's writes and events as trace lines, then its deadline. */
function verisenseSessionDrain(s) {
  const lines = [];
  for (;;) {
    const ptr = x.shimmer_host_core_verisense_session_next_write(s, scratch);
    if (!ptr) break;
    const bytes = bytesAt(ptr);
    lines.push(`write\t${x.shimmer_host_core_verisense_session_write_with_response(s)}\t${hex(bytes)}`);
  }
  for (;;) {
    const kind = x.shimmer_host_core_verisense_session_next_event(s);
    if (kind === 0) break;
    const values = doublesAt(x.shimmer_host_core_verisense_session_event_values(s, scratch));
    const eventText = () => text(x.shimmer_host_core_verisense_session_event_text(s));
    const bytes = () => hex(bytesAt(x.shimmer_host_core_verisense_session_event_bytes(s, scratch)));
    if (kind === 1) lines.push(`event\tstate\t${STATES[x.shimmer_host_core_verisense_session_event_state(s)]}`);
    else if (kind === VERISENSE_EVENT.READY) {
      lines.push("event\tready");
      const n = x.shimmer_host_core_verisense_session_production_field_count(s);
      lines.push(`production\t${n}`);
      lines.push(
        ...fieldLines(
          n,
          (i) => x.shimmer_host_core_verisense_session_production_field_key(s, i),
          (i) => x.shimmer_host_core_verisense_session_production_field_number(s, i),
          (i) => x.shimmer_host_core_verisense_session_production_field_text(s, i),
        ),
      );
      const op = x.shimmer_host_core_verisense_session_operational(s, scratch);
      lines.push(op ? `operational\t${hex(bytesAt(op))}` : "operational\tnone");
    } else if (kind === VERISENSE_EVENT.RESULT) {
      lines.push(`event\tresult\t${VERISENSE_SESSION_REQUESTS[values[0]]}\t${values[1]}\t${eventText()}`);
    } else if (kind === VERISENSE_EVENT.STREAM) lines.push(`event\tstream\t${bytes()}`);
    else if (kind === VERISENSE_EVENT.SYNC_DATA) lines.push(`event\tsyncdata\t${values[0]}\t${bytes()}`);
    else if (kind === VERISENSE_EVENT.SYNC_RESULT) {
      lines.push(`event\tsyncresult\t${values[0]}\t${values[1]}\t${eventText()}`);
    } else if (kind === 5) lines.push(`event\tdiscarded\t${eventText()}`);
    else if (kind === 4) lines.push(`event\terror\t${VERISENSE_CAUSES[values[0]]}\t${eventText()}`);
    else if (kind === VERISENSE_EVENT.CALIBRATION) {
      lines.push(`event\tcalibration\t${values[0] < 0 ? "none" : values[0]}\t${bytes()}`);
    } else if (kind === VERISENSE_EVENT.PPG_LED_TEST_FAILED) {
      const support = values[1] < 0 ? "unknown" : values[1];
      lines.push(`event\tppgledtestfailed\t${PPG_LED_TEST_FAILURES[values[0]]}\t${support}`);
    } else if (kind === VERISENSE_EVENT.DEBUG_REPLY) {
      lines.push(`event\tdebugreply\t${DEBUG_COMMANDS[values[0]]}\t${bytes()}`);
    } else if (kind === VERISENSE_EVENT.PAYLOAD_CRC_ERRORS) {
      lines.push(`event\tpayloadcrcerrors\t${values.length}\t${values.join(",")}`);
    } else if (kind === VERISENSE_EVENT.FACTORY_TEST_REPORT_TEXT) {
      lines.push(`event\tfactorytestreporttext\t${hex(encoder.encode(eventText()))}`);
    } else if (kind === VERISENSE_EVENT.FACTORY_TEST_REPORT) {
      lines.push(`event\tfactorytestreport\t${values[0]}\t${hex(encoder.encode(eventText()))}`);
    } else if (kind === VERISENSE_EVENT.OPERATION_RESULT) {
      let operation = VERISENSE_OPERATIONS[values[0]];
      if (values[0] === VERISENSE_OPERATION_DEBUG_COMMAND) operation = DEBUG_COMMANDS[values[2]];
      if (values[0] === VERISENSE_OPERATION_HARDWARE_TEST) operation += `_${values[2]}`;
      lines.push(`event\toperation\t${operation}\t${values[1]}\t${eventText()}`);
    } else if (kind === VERISENSE_EVENT.QUERY_RESULT) {
      // Null where the device gave no payload, and only then.
      const ptr = x.shimmer_host_core_verisense_session_event_bytes(s, scratch);
      if ((ptr === 0) !== (values[2] === 0)) throw new Error(`a query's bytes at ${ptr}, answered ${values[2]}`);
      const payload = ptr ? hex(bytesAt(ptr)) : "none";
      lines.push(`event\tquery\t${VERISENSE_QUERIES[values[0]]}\t${values[1]}\t${payload}\t${eventText()}`);
    } else if (kind === VERISENSE_EVENT.THROUGHPUT) lines.push(`event\tthroughput\t${values.map(doubleBits).join(" ")}`);
    else if (kind === VERISENSE_EVENT.HUB_FIRMWARE_PROGRESS) {
      lines.push(`event\thubfirmwareprogress\t${values[0]}\t${values[1]}`);
    } else if (kind === VERISENSE_EVENT.HUB_FIRMWARE_VERSION) lines.push(`event\thubfirmwareversion\t${eventText()}`);
    else throw new Error(`unknown event ${kind}`);
  }
  const deadline = x.shimmer_host_core_verisense_session_next_deadline(s);
  lines.push(`deadline\t${deadline < 0n ? "none" : deadline}`);
  return lines;
}

function verisenseSessionReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== VERISENSE_SESSION_HEADER) throw new Error(`${name}: not a version 1 Verisense session trace`);
  let s = x.shimmer_host_core_verisense_session_new();
  let r = 0;
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const t = () => BigInt(args[0]);
      const input = (rc) => {
        if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
        return verisenseSessionDrain(s);
      };
      let got = [];
      if (op === "connect") got = input(x.shimmer_host_core_verisense_session_connect(s, t()));
      else if (op === "receive") {
        got = input(withBytes(unhex(args[1]), (p, n) => x.shimmer_host_core_verisense_session_receive(s, p, n, t())));
      } else if (op === "tick") got = input(x.shimmer_host_core_verisense_session_tick(s, t()));
      else if (op === "linklost") got = input(x.shimmer_host_core_verisense_session_link_lost(s, t()));
      else if (op === "start") got = input(x.shimmer_host_core_verisense_session_start_streaming(s, t()));
      else if (op === "stop") got = input(x.shimmer_host_core_verisense_session_stop_streaming(s, t()));
      else if (op === "writeconfig") {
        got = input(
          withBytes(unhex(args[1]), (p, n) => x.shimmer_host_core_verisense_session_write_operational_config(s, p, n, t())),
        );
      } else if (op === "sync") got = input(x.shimmer_host_core_verisense_session_sync(s, t()));
      else if (op === "readcalibration") got = input(x.shimmer_host_core_verisense_session_read_calibration(s, t()));
      else if (op === "writecalibration") {
        got = input(
          withBytes(unhex(args[1]), (p, n) => x.shimmer_host_core_verisense_session_write_calibration(s, p, n, t())),
        );
      } else if (op === "ppgledtest") {
        got = input(x.shimmer_host_core_verisense_session_max86xxx_led_test(s, Number(args[1]), t()));
      } else if (op === "debugcommand") {
        const [command, arg0, arg1] = debugCommandArguments(unhex(args[1]));
        got = input(x.shimmer_host_core_verisense_session_debug_command(s, command, arg0, arg1, t()));
      } else if (op === "factorytestreport") {
        const [major, minor, internal, suite] = args.slice(1, 5).map(Number);
        got = input(
          x.shimmer_host_core_verisense_session_run_factory_test_report(
            s,
            major,
            minor,
            internal,
            suite,
            BigInt(args[5]),
            t(),
          ),
        );
      } else if (op === "query") {
        const query = VERISENSE_QUERIES.indexOf(args[1]);
        got = input(x.shimmer_host_core_verisense_session_query(s, query, BigInt(args[2] ?? 0), t()));
      } else if (op === "stopfactorytestreport") {
        got = input(x.shimmer_host_core_verisense_session_stop_factory_test_report(s, t()));
      } else if (op === "writeproductionconfig") {
        got = input(
          withBytes(unhex(args[1]), (p, n) => x.shimmer_host_core_verisense_session_write_production_config(s, p, n, t())),
        );
      } else if (op === "hardwaretest") {
        const [test, major, minor, internal] = args.slice(1, 5).map(Number);
        got = input(x.shimmer_host_core_verisense_session_run_hardware_test(s, test, major, minor, internal, t()));
      } else if (op === "enterdfumode") {
        got = input(x.shimmer_host_core_verisense_session_enter_dfu_mode(s, Number(args[1]), t()));
      } else if (op === "throughputtest") {
        got = input(x.shimmer_host_core_verisense_session_run_throughput_test(s, Number(args[1]), t()));
      } else if (op === "uploadhubfirmware") {
        got = input(
          withBytes(unhex(args[2]), (p, n) =>
            x.shimmer_host_core_verisense_session_upload_hub_firmware(s, p, n, Number(args[1]), t()),
          ),
        );
      } else if (op === "new") {
        x.shimmer_host_core_verisense_session_free(s);
        s = x.shimmer_host_core_verisense_session_new();
      } else if (op === "retry") {
        x.shimmer_host_core_verisense_connect_retry_free(r);
        r = x.shimmer_host_core_verisense_connect_retry_new(Number(args[0]));
      } else if (op === "retrybegin") x.shimmer_host_core_verisense_connect_retry_begin(r);
      else if (op === "retrycancel") x.shimmer_host_core_verisense_connect_retry_cancel(r);
      else if (op === "retryfailed") {
        const cause = args[0] === "other" ? -1 : VERISENSE_CAUSES.indexOf(args[0]);
        const retry = x.shimmer_host_core_verisense_connect_retry_failed(r, cause);
        if (retry === RETRY.AGAIN) {
          const reason = text(x.shimmer_host_core_verisense_connect_retry_reason(r));
          got = [`again\t${x.shimmer_host_core_verisense_connect_retry_again(r)}\t${reason}`];
        } else if (retry === RETRY.CANCELLED) got = ["cancelled"];
        else if (retry === RETRY.GIVE_UP) got = ["giveup"];
        else throw new Error(`${name} line ${i + 1}: retryfailed returned ${retry}`);
      } else throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      compare(name, i, got, lines.slice(i + 1, end));
      i = end;
    }
  } finally {
    x.shimmer_host_core_verisense_session_free(s);
    x.shimmer_host_core_verisense_connect_retry_free(r);
  }
}

/** A DFU's steps as trace lines, then its deadline. */
function verisenseDfuDrain(d) {
  const lines = [];
  for (;;) {
    const kind = x.shimmer_host_core_verisense_dfu_next_step(d);
    if (kind === DFU_STEP.NONE) break;
    const v = doublesAt(x.shimmer_host_core_verisense_dfu_step_values(d, scratch));
    const stepText = () => text(x.shimmer_host_core_verisense_dfu_step_text(d));
    if (kind === DFU_STEP.WRITE) {
      const bytes = bytesAt(x.shimmer_host_core_verisense_dfu_step_bytes(d, scratch));
      lines.push(`step\twrite\t${v[0]}\t${DFU_CHANNELS[v[1]]}\t${hex(bytes)}`);
    } else if (kind === DFU_STEP.PROGRESS) lines.push(`step\tprogress\t${DFU_OBJECTS[v[0]]}\t${v[1]}\t${v[2]}`);
    else if (kind === DFU_STEP.STATUS) lines.push(`step\tstatus\t${stepText()}`);
    else if (kind === DFU_STEP.LOG) lines.push(`step\tlog\t${stepText()}`);
    else if (kind === DFU_STEP.FINISHED) lines.push(`step\tfinished\t${v.join("\t")}\t${stepText()}`);
    else throw new Error(`unknown step ${kind}`);
  }
  const deadline = x.shimmer_host_core_verisense_dfu_next_deadline(d);
  lines.push(`deadline\t${deadline < 0n ? "none" : deadline}`);
  return lines;
}

function verisenseDfuReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== VERISENSE_DFU_HEADER) throw new Error(`${name}: not a version 1 Verisense DFU trace`);
  let d = 0;
  let a = 0;
  const attempt = () =>
    `attempt\t${x.shimmer_host_core_verisense_dfu_attempts_attempt(a)}\t${x.shimmer_host_core_verisense_dfu_attempts_total(a)}`;
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const n = (k) => Number(args[k]);
      const t = (k) => BigInt(args[k]);
      const input = (rc) => {
        if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
        return verisenseDfuDrain(d);
      };
      let got = [];
      if (op === "secure") {
        x.shimmer_host_core_verisense_dfu_free(d);
        const transport = args[0] === "serial" ? 0 : 1;
        d = withBytes(unhex(args[6]), (ip, il) =>
          withBytes(unhex(args[7]), (mp, ml) =>
            x.shimmer_host_core_verisense_dfu_new(transport, n(1), n(2), ip, il, mp, ml, n(3), n(4), n(5)),
          ),
        );
        if (!d) throw new Error(`${name} line ${i + 1}: no DFU`);
      } else if (op === "buttonless") {
        x.shimmer_host_core_verisense_dfu_free(d);
        d = x.shimmer_host_core_verisense_dfu_new_buttonless();
      } else if (op === "start") got = input(x.shimmer_host_core_verisense_dfu_start(d, t(0)));
      else if (op === "received") {
        got = input(withBytes(unhex(args[1]), (p, len) => x.shimmer_host_core_verisense_dfu_received(d, p, len, t(0))));
      } else if (op === "written") got = input(x.shimmer_host_core_verisense_dfu_written(d, n(0), n(1), t(2)));
      else if (op === "linklost") got = input(x.shimmer_host_core_verisense_dfu_link_lost(d, t(0)));
      else if (op === "cancel") got = input(x.shimmer_host_core_verisense_dfu_cancel(d, t(0)));
      else if (op === "tick") got = input(x.shimmer_host_core_verisense_dfu_tick(d, t(0)));
      else if (op === "writesize") got = [`writesize\t${x.shimmer_host_core_verisense_dfu_write_size(d)}`];
      else if (op === "attempts") {
        x.shimmer_host_core_verisense_dfu_attempts_free(a);
        a = x.shimmer_host_core_verisense_dfu_attempts_new(args[0] === "enterdfumode" ? 0 : 1, n(1));
        got = [attempt()];
      } else if (op === "attemptfailed") {
        const next = x.shimmer_host_core_verisense_dfu_attempts_failed(a, n(0), n(1), n(2));
        const status = text(x.shimmer_host_core_verisense_dfu_attempts_status(a));
        got = [next === 0 ? "retry\tnone" : `retry\t${next}\t${DFU_RETRY_DELAY_MS}\t${status}`, attempt()];
      } else throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      compare(name, i, got, lines.slice(i + 1, end));
      i = end;
    }
  } finally {
    x.shimmer_host_core_verisense_dfu_free(d);
    x.shimmer_host_core_verisense_dfu_attempts_free(a);
  }
}

// --- A Verisense's calibration blob (ABI 20), in the vectors -----------------------------------

/** The blob a calibration handle holds, as the vectors write it. */
function calibrationLines(b) {
  const bytes = bytesAt(x.shimmer_host_core_verisense_calibration_bytes(b, scratch));
  const bits = (at) => doublesAt(at).map(doubleBits).join(" ");
  const lines = [`bytes\t${hex(bytes)}`, `header\t${bits(x.shimmer_host_core_verisense_calibration_values(b, scratch))}`];
  for (let i = 0, n = x.shimmer_host_core_verisense_calibration_block_count(b); i < n; i++) {
    const values = bits(x.shimmer_host_core_verisense_calibration_block_values(b, i, scratch));
    const data = bytesAt(x.shimmer_host_core_verisense_calibration_block_data(b, i, scratch));
    lines.push(`block\t${i}\t${values}\t${hex(data)}`);
  }
  return lines;
}

/** The ABI 20 vector calls: the DFU-mode request's NACK and the calibration blob; null for another. */
function verisenseCallAbi19(state, call) {
  const n = (k) => Number(call[k]);
  switch (call[1]) {
    case "usbdfurefused":
      return [`usbdfurefused\t${x.shimmer_host_core_verisense_usb_dfu_refused(parseInt(call[2], 16))}`];
    case "calibration":
      x.shimmer_host_core_verisense_calibration_free(state.calibration);
      state.calibration = x.shimmer_host_core_verisense_calibration_new();
      return [];
    case "parsecalibration": {
      const b = state.calibration;
      const rc = withBytes(unhex(call[2]), (p, len) => x.shimmer_host_core_verisense_calibration_parse(b, p, len));
      if (rc === 0) return calibrationLines(b);
      if (rc === REFUSED) return [`refused\t${text(x.shimmer_host_core_verisense_calibration_refusal(b))}`];
      throw new Error(`parsecalibration returned ${rc}`);
    }
    case "seed": {
      const rc = x.shimmer_host_core_verisense_calibration_seed(state.calibration, n(2), n(3), n(4), n(5), n(6));
      if (rc !== 0) throw new Error(`seed returned ${rc}`);
      return calibrationLines(state.calibration);
    }
    case "imu": {
      const at = x.shimmer_host_core_verisense_calibration_imu(state.calibration, n(2), n(3), scratch);
      return [at ? `imu\t${doublesAt(at).map(doubleBits).join(" ")}` : "imu\tnone"];
    }
    case "calibrationcrc":
      return [`crc\t${withBytes(unhex(call[2]), (p, len) => x.shimmer_host_core_verisense_calibration_crc(p, len))}`];
    case "calibrationsensors": {
      const count = x.shimmer_host_core_verisense_calibration_sensor_count(n(2), n(3));
      const ids = Array.from({ length: count }, (_, i) => x.shimmer_host_core_verisense_calibration_sensor(n(2), n(3), i));
      return [["sensors", ids.join("\t")].join("\t")];
    }
    case "hasblob":
      return [`hasblob\t${x.shimmer_host_core_verisense_calibration_firmware_has_blob(n(2), n(3), n(4))}`];
    case "streamcalibration":
      if (x.shimmer_host_core_verisense_stream_set_calibration(state.stream, n(2) === 1 ? state.calibration : 0) !== 0) {
        throw new Error("streamcalibration failed");
      }
      return [];
    case "filescalibration":
      if (x.shimmer_host_core_verisense_files_set_calibration(state.files, n(2) === 1 ? state.calibration : 0) !== 0) {
        throw new Error("filescalibration failed");
      }
      return [];
    default:
      return null;
  }
}

// --- A host's Verisense utilities (ABI 23), in the vectors ------------------------------------------

/** The ABI 23 vector calls, a host's utilities, each one line; null for another. */
function verisenseUtilityCall(m, call) {
  const n = (k) => Number(call[k]);
  const ms = (k) => BigInt(call[k]);
  // The text a call gave, or why it was refused.
  const given = (what, ptr) => {
    const refusal = text(x.shimmer_host_core_verisense_refusal(m));
    if (!ptr) return `refused\t${refusal}`;
    if (refusal !== "") throw new Error(`${call[1]} gave text and a refusal`);
    return `${what}\t${text(ptr)}`;
  };
  // The text a call gave, or none.
  const maybe = (what, ptr) => `${what}\t${ptr ? text(ptr) : "none"}`;
  const texts = (strings, f) => {
    const ptrs = [];
    try {
      for (const s of strings) {
        const bytes = encoder.encode(s + "\0");
        const ptr = x.shimmer_host_core_buffer_alloc(bytes.length);
        memory().set(bytes, ptr);
        ptrs.push([ptr, bytes.length]);
      }
      return f(...ptrs.map(([ptr]) => ptr));
    } finally {
      for (const [ptr, len] of ptrs) x.shimmer_host_core_buffer_free(ptr, len);
    }
  };
  switch (call[1]) {
    case "pairingpin":
      return [withText(call[2], (p) => given("pin", x.shimmer_host_core_verisense_pairing_pin(m, p)))];
    case "defaultpasskey":
      return [withText(call[2], (p) => maybe("passkey", x.shimmer_host_core_verisense_default_passkey(p)))];
    case "parsename":
      return [
        withText(call[2], (p) => {
          const parts = [0, 1, 2].map((i) => text(x.shimmer_host_core_verisense_advertised_name_part(m, p, i)));
          return parts[0] === null ? "name\tnone" : `name\t${parts.join("\t")}`;
        }),
      ];
    case "buildname":
      return [
        texts(call.slice(2, 5), (a, b, c) => maybe("name", x.shimmer_host_core_verisense_build_advertised_name(m, a, b, c))),
      ];
    case "macid":
      return [withText(call[2], (p) => maybe("macid", x.shimmer_host_core_verisense_mac_id_from_name(m, p)))];
    case "filetag":
      return [withText(call[2], (p) => given("filetag", x.shimmer_host_core_verisense_device_file_tag(m, p)))];
    case "binaryfilename":
      return [given("filename", x.shimmer_host_core_verisense_binary_file_name(m, ms(2), n(3)))];
    case "calibrationfilename":
      return [given("filename", x.shimmer_host_core_verisense_calibration_file_name(m, ms(2), n(3)))];
    case "csvfilename":
      return [
        withText(call[3], (p) => given("filename", x.shimmer_host_core_verisense_parsed_csv_file_name(m, ms(2), p, n(4)))),
      ];
    case "folders":
      return ["folders\tBinaryFiles\tCalibrationParameters\tSensorCalibration"];
    case "sensorfolders":
      return [
        texts(call.slice(2, 5), (a, b, c) => {
          const folder = (i) => x.shimmer_host_core_verisense_sensor_folder(m, a, b, c, i);
          const first = folder(0);
          if (!first) return given("segments", first);
          return `segments\t${[0, 1, 2].map((i) => text(folder(i))).join("\t")}`;
        }),
      ];
    case "duplicate":
      return [withText(call[2], (p) => given("filename", x.shimmer_host_core_verisense_duplicate_file_name(m, p, n(3))))];
    case "nextavailable": {
      const existing = encoder.encode(call.slice(3).map((name) => name + "\0").join(""));
      return [
        withText(call[2], (p) =>
          withBytes(existing, (e, len) => given("filename", x.shimmer_host_core_verisense_next_available_file_name(m, p, e, len))),
        ),
      ];
    }
    case "chargerstatus":
      return [maybe("charger", x.shimmer_host_core_verisense_charger_status_text(n(2), n(3), n(4), n(5)))];
    case "firmwaretext":
      return [given("firmware", x.shimmer_host_core_verisense_firmware_version_text(m, n(2), n(3), n(4)))];
    default:
      return null;
  }
}

// --- The button mode in two parts (ABI 23) ---------------------------------------------------------

const REFUSED_JOIN = -3;

function buttonModeReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== BUTTON_MODE_HEADER) throw new Error(`${name}: not a version 1 button mode trace`);
  for (let i = 1; i < lines.length; ) {
    const [kind, op, ...args] = lines[i].split("\t");
    if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
    const a = args.map(Number);
    let got;
    if (op === "split") {
      got = [
        `split\t${x.shimmer_host_core_logandstream_button_mode_records_presses(a[0])}\t${x.shimmer_host_core_logandstream_button_mode_logging(a[0])}`,
      ];
    } else if (op === "join") {
      const mode = x.shimmer_host_core_logandstream_join_button_mode(a[0], a[1]);
      got = [mode === REFUSED_JOIN ? "join\tnone" : `join\t${mode}`];
    } else if (op === "canrecord") got = [`canrecord\t${x.shimmer_host_core_logandstream_can_record_presses_with(a[0])}`];
    else if (op === "withrecording") got = [`withrecording\t${x.shimmer_host_core_logandstream_with_press_recording(a[0], a[1])}`];
    else if (op === "options") {
      got = Array.from({ length: x.shimmer_host_core_logandstream_button_logging_option_count() }, (_, j) => {
        const value = x.shimmer_host_core_logandstream_button_logging_option_value(j);
        return `option\t${value}\t${text(x.shimmer_host_core_logandstream_button_logging_option_label(j))}`;
      });
    } else throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
    let end = i + 1;
    while (end < lines.length && !lines[end].startsWith("call\t")) end++;
    compare(name, i, got, lines.slice(i + 1, end));
    i = end;
  }
}

// --- Reconnecting after a lost link (ABI 33) -----------------------------------------------------

const RECONNECT_ACTION = { NONE: 0, START: 1, ABANDON: 2, FAILED: 3, CLOSE_LATE: 4, FINISHED: 5 };
const ABANDONED = { 1: "timeout", 2: "cancelled" };
const OUTCOMES = { 1: "connected", 2: "cancelled", 3: "gaveup" };
const RESUMES = { 0: "none", 1: "start", 2: "startandlog" };

/** A reconnector's actions as trace lines, then its deadline. */
function reconnectDrain(r) {
  const lines = [];
  for (;;) {
    const kind = x.shimmer_host_core_reconnector_next_action(r);
    if (kind === RECONNECT_ACTION.NONE) break;
    const at = x.shimmer_host_core_reconnector_action_values(r, scratch);
    const count = lengthOut();
    if (count !== 3) throw new Error(`an action with ${count} values, not 3`);
    const [attempt, detail, delay] = Array.from({ length: count }, (_, i) => view().getFloat64(at + 8 * i, true));
    const named = (table, value) => {
      const name = table[value];
      if (name === undefined) throw new Error(`action ${kind}: no name for ${value}`);
      return name;
    };
    if (kind === RECONNECT_ACTION.START) lines.push(`action\tstart\t${attempt}`);
    else if (kind === RECONNECT_ACTION.ABANDON) lines.push(`action\tabandon\t${attempt}\t${named(ABANDONED, detail)}`);
    else if (kind === RECONNECT_ACTION.FAILED) {
      lines.push(`action\tfailed\t${attempt}\t${detail}\t${delay < 0 ? "none" : delay}`);
    } else if (kind === RECONNECT_ACTION.CLOSE_LATE) lines.push(`action\tcloselate\t${attempt}`);
    else if (kind === RECONNECT_ACTION.FINISHED) lines.push(`action\tfinished\t${named(OUTCOMES, detail)}`);
    else throw new Error(`unknown action ${kind}`);
  }
  const deadline = x.shimmer_host_core_reconnector_next_deadline(r);
  lines.push(`deadline\t${deadline < 0n ? "none" : deadline}`);
  return lines;
}

function reconnectReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== RECONNECT_HEADER) throw new Error(`${name}: not a version 1 reconnect trace`);
  const [kind, ...p] = lines[1].split("\t");
  if (kind !== "new") throw new Error(`${name} line 2: expected the policy`);
  // The waits, the factor (a double), the try timeout and the settle as uint64_t; the limits as
  // int64_t, -1 for none; then the time of the loss.
  const t = (k) => BigInt(p[k]);
  const r = x.shimmer_host_core_reconnector_new_with_policy(t(0), t(1), Number(p[2]), t(3), t(4), t(5), t(6), t(7), t(8));
  if (!r) throw new Error(`${name}: no reconnector`);
  try {
    for (let i = 2; i < lines.length; ) {
      const [kind, op, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const n = (k) => Number(args[k]);
      const input = (rc) => {
        if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
        return reconnectDrain(r);
      };
      let got;
      if (op === "tick") got = input(x.shimmer_host_core_reconnector_tick(r, BigInt(args[0])));
      else if (op === "succeeded") got = input(x.shimmer_host_core_reconnector_attempt_succeeded(r, n(0), BigInt(args[1])));
      else if (op === "failed") got = input(x.shimmer_host_core_reconnector_attempt_failed(r, n(0), BigInt(args[1])));
      else if (op === "cancel") got = input(x.shimmer_host_core_reconnector_cancel(r));
      else if (op === "resume") {
        const resume = x.shimmer_host_core_logandstream_plan_stream_resume(n(0), n(1), n(2), n(3));
        if (RESUMES[resume] === undefined) throw new Error(`${name} line ${i + 1}: no resume ${resume}`);
        got = [`resume\t${RESUMES[resume]}`];
      } else throw new Error(`${name} line ${i + 1}: unknown call ${op}`);
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      compare(name, i, got, lines.slice(i + 1, end));
      i = end;
    }
  } finally {
    x.shimmer_host_core_reconnector_free(r);
  }
}

// --- The NeuroLynQ Span (C ABI 41) -------------------------------------------------------------

const SPAN_EVENTS = {
  43: "spansettings",
  44: "spectrum",
  45: "nodedata",
  46: "nodestatus",
  47: "radioframe",
};
const POWER_ON_RESET = 48;
const SPAN_RESULT = 49;

/** Everything one Span call produced, in the trace's form: writes, events, the next deadline. */
function spanDrain(s) {
  const lines = [];
  for (let w = x.shimmer_host_core_neurolynq_span_next_write(s, scratch); w; w = x.shimmer_host_core_neurolynq_span_next_write(s, scratch)) {
    lines.push(`write\t${hex(memory().slice(w, w + lengthOut()))}`);
  }
  const eventText = () => text(x.shimmer_host_core_neurolynq_span_event_text(s));
  const bits = () => valueBits(s, x.shimmer_host_core_neurolynq_span_event_values);
  const bytes = () => {
    const ptr = x.shimmer_host_core_neurolynq_span_event_bytes(s, scratch);
    return ptr ? hex(memory().slice(ptr, ptr + lengthOut())) : "";
  };
  for (let kind = x.shimmer_host_core_neurolynq_span_next_event(s); kind !== 0; kind = x.shimmer_host_core_neurolynq_span_next_event(s)) {
    if (kind === 1) lines.push(`event\tstate\t${STATES[x.shimmer_host_core_neurolynq_span_event_state(s)]}`);
    else if (kind === 2) lines.push(`event\tinitialised\t${eventText()}`);
    else if (kind === 43 || kind === 44) lines.push(`event\t${SPAN_EVENTS[kind]}\t${bits()}`);
    else if (SPAN_EVENTS[kind]) lines.push(`event\t${SPAN_EVENTS[kind]}\t${bits()}\t${bytes()}`);
    else if (kind === POWER_ON_RESET) lines.push("event\tpoweronreset");
    else if (kind === SPAN_RESULT) lines.push(`event\tspanresult\t${bits()}\t${eventText()}`);
    else if (KINDS[kind]) lines.push(`event\t${KINDS[kind]}\t${eventText()}`);
    else throw new Error(`a Span has no event kind ${kind}`);
  }
  const deadline = x.shimmer_host_core_neurolynq_span_next_deadline(s);
  lines.push(deadline === -1n ? "deadline\tnone" : `deadline\t${deadline}`);
  return lines;
}

/** Makes one Span call through the module; a query makes none. */
function spanCall(s, op, mono, wall, args) {
  const n = (i) => Number(args[i]);
  switch (op) {
    case "connect":
      return x.shimmer_host_core_neurolynq_span_connect(s, mono, wall);
    case "receive":
      return withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_neurolynq_span_receive(s, ptr, len, mono, wall));
    case "tick":
      return x.shimmer_host_core_neurolynq_span_tick(s, mono, wall);
    case "linklost":
      return withText(args[0] ?? "", (reason) => x.shimmer_host_core_neurolynq_span_link_lost(s, reason, mono, wall));
    case "readsettings":
      return x.shimmer_host_core_neurolynq_span_read_settings(s, mono, wall);
    case "writesettings":
      return x.shimmer_host_core_neurolynq_span_write_settings(s, n(0), n(1), n(2), n(3), mono, wall);
    case "spectrumscan":
      return x.shimmer_host_core_neurolynq_span_spectrum_scan(s, mono, wall);
    case "send":
      return withBytes(unhex(args[1] ?? ""), (ptr, len) => x.shimmer_host_core_neurolynq_span_send(s, n(0), ptr, len, mono, wall));
    case "requestdata":
      return x.shimmer_host_core_neurolynq_span_request_data(s, n(0), mono, wall);
    case "requeststatus":
      return x.shimmer_host_core_neurolynq_span_request_status(s, n(0), mono, wall);
    case "startrecording":
      return x.shimmer_host_core_neurolynq_span_start_recording(s, n(0), n(1), mono, wall);
    case "stoprecording":
      return x.shimmer_host_core_neurolynq_span_stop_recording(s, n(0), mono, wall);
    case "stopall":
      return x.shimmer_host_core_neurolynq_span_stop_all(s, n(0), mono, wall);
    case "testcommand":
      return x.shimmer_host_core_neurolynq_span_test_command(s, n(0), n(1), n(2), mono, wall);
    case "sync":
      return x.shimmer_host_core_neurolynq_span_sync(s, n(0), mono, wall);
    case "sweep":
      return x.shimmer_host_core_neurolynq_span_set_sweep(s, n(0), n(1));
    case "span":
      return 0;
    default:
      throw new Error(`unknown Span call ${op}`);
  }
}

/** A query's answer, the trace's lines before the deadline. */
function spanAnswer(s, op) {
  if (op !== "span") return [];
  const version = [1, 2, 3, 4, 5].map((item) => x.shimmer_host_core_neurolynq_span_version(s, item));
  const settings = [0, 1, 2, 3].map((item) => x.shimmer_host_core_neurolynq_span_settings(s, item));
  const v = version[0] === -1 ? "none" : version.join("\t");
  const st = settings[0] === -1 ? "none" : settings.join("\t");
  return [`span\t${v}\t${st}`];
}

/** A Span's trace through one Span handle. */
function spanReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== SPAN_HEADER) throw new Error(`${name}: not a version 1 Span trace`);
  const s = x.shimmer_host_core_neurolynq_span_new();
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, mono, wall, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const rc = spanCall(s, op, BigInt(mono), BigInt(wall), args);
      if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
      const got = [...spanAnswer(s, op), ...spanDrain(s)];
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      compare(name, i, got, lines.slice(i + 1, end));
      i = end;
    }
  } finally {
    x.shimmer_host_core_neurolynq_span_free(s);
  }
}

// --- A NeuroLynQ node over its own link (C ABI 42), in staged-traces/node/ ----------------------

const NODE_EVENTS = {
  50: "nodeinfomem",
  51: "noderadiosettings",
  52: "noderesult",
  53: "nodestorageinfo",
  54: "nodestoragesession",
  55: "nodestoragefiles",
  56: "nodestoragewindow",
  57: "nodestorageprogress",
  58: "nodestorageplan",
  59: "nodestoragedata",
  60: "nodestoragefile",
};

/** Everything one node call produced, in the trace's form: writes, events, the next deadline. */
function nodeDrain(n) {
  const lines = [];
  for (let w = x.shimmer_host_core_neurolynq_node_next_write(n, scratch); w; w = x.shimmer_host_core_neurolynq_node_next_write(n, scratch)) {
    lines.push(`write\t${hex(memory().slice(w, w + lengthOut()))}`);
  }
  const eventText = () => text(x.shimmer_host_core_neurolynq_node_event_text(n));
  const bits = () => valueBits(n, x.shimmer_host_core_neurolynq_node_event_values);
  const bytes = () => {
    const ptr = x.shimmer_host_core_neurolynq_node_event_bytes(n, scratch);
    return ptr ? hex(memory().slice(ptr, ptr + lengthOut())) : "";
  };
  for (let kind = x.shimmer_host_core_neurolynq_node_next_event(n); kind !== 0; kind = x.shimmer_host_core_neurolynq_node_next_event(n)) {
    if (kind === 1) lines.push(`event\tstate\t${STATES[x.shimmer_host_core_neurolynq_node_event_state(n)]}`);
    else if (kind === 2) lines.push(`event\tinitialised\t${eventText()}`);
    else if (kind === 10) lines.push(`event\tbattery\t${bits()}\t${eventText()}`);
    else if (kind === 12) lines.push(`event\tclock\t${bits()}`);
    else if (kind === 50) lines.push(`event\tnodeinfomem\t${bits()}\t${bytes()}`);
    else if (kind === 51) lines.push(`event\tnoderadiosettings\t${bits()}`);
    else if (kind === 52) lines.push(`event\tnoderesult\t${bits()}\t${eventText()}`);
    else if (kind === 53 || kind === 55 || kind === 57) lines.push(`event\t${NODE_EVENTS[kind]}\t${bits()}`);
    else if (kind === 54 || kind === 58) lines.push(`event\t${NODE_EVENTS[kind]}\t${bits()}\t${eventText()}`);
    else if (kind === 56 || kind === 59) lines.push(`event\t${NODE_EVENTS[kind]}\t${bits()}\t${bytes()}`);
    else if (kind === 60) lines.push(`event\tnodestoragefile\t${bits()}\t${eventText()}\t${bytes()}`);
    else if (kind === POWER_ON_RESET) lines.push("event\tpoweronreset");
    else if (KINDS[kind]) lines.push(`event\t${KINDS[kind]}\t${eventText()}`);
    else throw new Error(`a node has no event kind ${kind}`);
  }
  const deadline = x.shimmer_host_core_neurolynq_node_next_deadline(n);
  lines.push(deadline === -1n ? "deadline\tnone" : `deadline\t${deadline}`);
  return lines;
}

/** Makes one node call through the module; a query makes none. */
function nodeCall(n, op, mono, wall, args) {
  const u = (i) => Number(args[i]);
  switch (op) {
    case "connect":
      return x.shimmer_host_core_neurolynq_node_connect(n, mono, wall);
    case "receive":
      return withBytes(unhex(args[0]), (ptr, len) => x.shimmer_host_core_neurolynq_node_receive(n, ptr, len, mono, wall));
    case "tick":
      return x.shimmer_host_core_neurolynq_node_tick(n, mono, wall);
    case "linklost":
      return withText(args[0] ?? "", (reason) => x.shimmer_host_core_neurolynq_node_link_lost(n, reason, mono, wall));
    case "readbattery":
      return x.shimmer_host_core_neurolynq_node_read_battery(n, mono, wall);
    case "readclock":
      return x.shimmer_host_core_neurolynq_node_read_real_time_clock(n, mono, wall);
    case "setclock":
      return x.shimmer_host_core_neurolynq_node_set_real_time_clock(n, mono, wall);
    case "readclocksettime":
      return x.shimmer_host_core_neurolynq_node_read_clock_set_time(n, mono, wall);
    case "readinfomem":
      return x.shimmer_host_core_neurolynq_node_read_infomem(n, u(0), u(1), mono, wall);
    case "writeinfomem":
      return withBytes(unhex(args[1] ?? ""), (ptr, len) => x.shimmer_host_core_neurolynq_node_write_infomem(n, u(0), ptr, len, mono, wall));
    case "readradiosettings":
      return x.shimmer_host_core_neurolynq_node_read_radio_settings(n, mono, wall);
    case "readliveradiosettings":
      return x.shimmer_host_core_neurolynq_node_read_live_radio_settings(n, mono, wall);
    case "writeradiosettings":
      return x.shimmer_host_core_neurolynq_node_write_radio_settings(n, u(0), u(1), u(2), u(3), mono, wall);
    case "setled":
      return x.shimmer_host_core_neurolynq_node_set_led(n, u(0), mono, wall);
    case "enterbootloader":
      return x.shimmer_host_core_neurolynq_node_enter_bootloader(n, u(0), mono, wall);
    case "readstorageinfo":
      return x.shimmer_host_core_neurolynq_node_read_storage_info(n, mono, wall);
    case "readstoragesession":
      return x.shimmer_host_core_neurolynq_node_read_storage_session(n, u(0), mono, wall);
    case "readstoragefiles":
      return x.shimmer_host_core_neurolynq_node_read_storage_files(n, u(0), mono, wall);
    case "liststorage":
      return x.shimmer_host_core_neurolynq_node_list_storage(n, mono, wall);
    case "readstoragewindow":
      return x.shimmer_host_core_neurolynq_node_read_storage_window(n, u(0), u(1), u(2), u(3), mono, wall);
    case "readstoragefile":
      return x.shimmer_host_core_neurolynq_node_read_storage_file(n, u(0), u(1), u(2), mono, wall);
    case "downloadstorage":
      return withText(args[0] ?? "", (stamp) => x.shimmer_host_core_neurolynq_node_download_storage(n, stamp, mono, wall));
    case "erasestorage":
      return x.shimmer_host_core_neurolynq_node_erase_storage(n, u(0), u(1), mono, wall);
    case "formatstorage":
      return x.shimmer_host_core_neurolynq_node_format_storage(n, u(0), mono, wall);
    case "node":
      return 0;
    default:
      throw new Error(`unknown node call ${op}`);
  }
}

/** A node query's answer, the trace's lines before the deadline. */
function nodeAnswer(n, op) {
  if (op !== "node") return [];
  const noneOr = (v) => (Number(v[0]) === -1 ? "none" : v.join("\t"));
  const kind = noneOr([x.shimmer_host_core_neurolynq_node_kind(n)]);
  const version = noneOr([1, 2, 3, 4, 5].map((item) => x.shimmer_host_core_neurolynq_node_version(n, item)));
  const macPtr = x.shimmer_host_core_neurolynq_node_mac(n);
  const mac = macPtr ? text(macPtr) : "none";
  const board = noneOr([0, 1, 2].map((item) => x.shimmer_host_core_neurolynq_node_board(n, item)));
  const settings = noneOr([0, 1, 2, 3].map((item) => x.shimmer_host_core_neurolynq_node_stored_settings(n, item)));
  const clock = noneOr([x.shimmer_host_core_neurolynq_node_clock_set_time(n)]);
  return [`node\t${kind}\t${version}\t${mac}\t${board}\t${settings}\t${clock}`];
}

/** A node's trace through one node handle. */
function nodeReplay(name, trace) {
  const lines = trace.split("\n").filter((l, i, all) => l !== "" || i < all.length - 1);
  if (lines[0] !== NODE_HEADER) throw new Error(`${name}: not a version 1 node trace`);
  const n = x.shimmer_host_core_neurolynq_node_new();
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, mono, wall, ...args] = lines[i].split("\t");
      if (kind !== "call") throw new Error(`${name} line ${i + 1}: expected a call`);
      const rc = nodeCall(n, op, BigInt(mono), BigInt(wall), args);
      if (rc !== 0) throw new Error(`${name} line ${i + 1}: ${op} returned ${rc}`);
      const got = [...nodeAnswer(n, op), ...nodeDrain(n)];
      let end = i + 1;
      while (end < lines.length && !lines[end].startsWith("call\t")) end++;
      compare(name, i, got, lines.slice(i + 1, end));
      i = end;
    }
  } finally {
    x.shimmer_host_core_neurolynq_node_free(n);
  }
}

// A folder for each product family (README.md): each trace by its file name, in name order.
const dir = new URL("traces/", here);
const files = new Map();
for (const family of (await readdir(dir, { withFileTypes: true })).filter((d) => d.isDirectory())) {
  for (const n of await readdir(new URL(`${family.name}/`, dir))) {
    if (n.endsWith(".trace")) files.set(n, new URL(`${family.name}/${n}`, dir));
  }
}
const names = [...files.keys()].sort();
let failed = 0;
for (const name of names) {
  try {
    const trace = await readFile(files.get(name), "utf8");
    const replayer = trace.startsWith(SD_HEADER)
      ? sdReplay
      : trace.startsWith(IF820_HEADER)
        ? if820Replay
        : trace.startsWith(DOCK_HEADER)
          ? dockReplay
          : trace.startsWith(SMART_DOCK_HEADER)
            ? smartDockReplay
            : trace.startsWith(SD_SESSION_HEADER)
              ? sdSessionReplay
              : trace.startsWith(FACTORY_REPORT_HEADER)
                ? factoryReportReplay
                : trace.startsWith(VERISENSE_SESSION_HEADER)
                  ? verisenseSessionReplay
                  : trace.startsWith(VERISENSE_DFU_HEADER)
                    ? verisenseDfuReplay
                    : trace.startsWith(FILE_RECORDS_HEADER)
                      ? fileRecordsReplay
                      : trace.startsWith(BUTTON_MODE_HEADER)
                        ? buttonModeReplay
                        : trace.startsWith(RECONNECT_HEADER)
                          ? reconnectReplay
                          : trace.startsWith(SPAN_HEADER)
                            ? spanReplay
                            : replay;
    replayer(name, trace);
  } catch (e) {
    failed++;
    console.error(`FAIL ${e.message}`);
  }
}
// The staged traces: calls the C ABI carries that not every binding has yet (docs/TESTING.md), today a
// NeuroLynQ node's, in their own folder.
const nodeDir = new URL("staged-traces/node/", here);
const nodeNames = (await readdir(nodeDir)).filter((n) => n.endsWith(".trace")).sort();
let stagedFailed = 0;
for (const name of nodeNames) {
  try {
    nodeReplay(`node/${name}`, await readFile(new URL(name, nodeDir), "utf8"));
  } catch (e) {
    stagedFailed++;
    console.error(`FAIL ${e.message}`);
  }
}
const stagedCount = nodeNames.length;
const verisenseDir = new URL("verisense/", here);
const vectorNames = (await readdir(verisenseDir)).filter((n) => n.endsWith(".vectors")).sort();
let vectorsFailed = 0;
for (const name of vectorNames) {
  try {
    verisenseReplay(name, await readFile(new URL(name, verisenseDir), "utf8"));
  } catch (e) {
    vectorsFailed++;
    console.error(`FAIL ${e.message}`);
  }
}
console.log(`WebAssembly: ${names.length - failed} of ${names.length} traces replayed identically (ABI ${x.shimmer_host_core_abi_version()})`);
console.log(`WebAssembly: ${stagedCount - stagedFailed} of ${stagedCount} staged traces replayed identically`);
console.log(`WebAssembly: ${vectorNames.length - vectorsFailed} of ${vectorNames.length} Verisense vector files replayed identically`);
process.exit(
  failed === 0 && names.length > 0 && stagedFailed === 0 && vectorsFailed === 0 && vectorNames.length > 0 ? 0 : 1,
);
