/** The core built as WebAssembly, and its C ABI (include/shimmer_logandstream.h) as the module exports it. */

import { Configuration } from "./configuration.ts";
import { LogAndStreamProtocol } from "./protocol.ts";
import { SdDataFile } from "./sdDataFile.ts";
import type { DeviceIdentity } from "./types.ts";

/** The ABI version this binding is written for: SHIMMER_LOGANDSTREAM_ABI_VERSION. */
export const ABI_VERSION = 9;

/** What `shimmer_logandstream_device` returns: SHIMMER_DEVICE_HARDWARE_VERSION to
 * SHIMMER_DEVICE_EXPANSION_BOARD_SPECIAL, 1 to 8 in this order. */
export const DEVICE_ITEMS = 8;

export const OK = 0;
/** A bug in the core: the handle can no longer be used. */
export const ERROR_INTERNAL = -2;
/** A configuration change refused: `shimmer_logandstream_config_message` says why. */
export const ERROR_REFUSED = -3;

type Ptr = number;
type Handle = number;
/** uint64_t arguments and int64_t results are BigInts; pointers and 32-bit values are numbers. */
type Time = bigint;

/** The module's exports: the C ABI, one to one. */
export interface Exports {
  readonly memory: WebAssembly.Memory;
  shimmer_logandstream_abi_version(): number;
  shimmer_logandstream_version(): Ptr;
  shimmer_logandstream_buffer_alloc(len: number): Ptr;
  shimmer_logandstream_buffer_free(buffer: Ptr, len: number): void;

  shimmer_logandstream_new(): Handle;
  shimmer_logandstream_free(p: Handle): void;
  shimmer_logandstream_connect(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_receive(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_logandstream_tick(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_start_streaming(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_stop_streaming(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_start_data_rate_test(p: Handle, durationMs: number, mono: Time, wall: Time): number;
  shimmer_logandstream_set_sampling_rate(p: Handle, rateHz: number, mono: Time, wall: Time): number;
  shimmer_logandstream_read_battery(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_read_status(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_link_lost(p: Handle, reason: Ptr, mono: Time, wall: Time): number;

  shimmer_logandstream_state(p: Handle): number;
  shimmer_logandstream_next_deadline(p: Handle): bigint;
  shimmer_logandstream_sampling_rate(p: Handle): number;
  shimmer_logandstream_channel_count(p: Handle): number;
  shimmer_logandstream_channel_name(p: Handle, i: number): Ptr;
  shimmer_logandstream_channel_units(p: Handle, i: number): Ptr;
  shimmer_logandstream_channel_format(p: Handle, i: number): number;

  shimmer_logandstream_next_write(p: Handle, len: Ptr): Ptr;
  shimmer_logandstream_next_event(p: Handle): number;
  shimmer_logandstream_event_state(p: Handle): number;
  shimmer_logandstream_event_text(p: Handle): Ptr;
  shimmer_logandstream_event_values(p: Handle, count: Ptr): Ptr;
  shimmer_logandstream_event_packet(p: Handle, len: Ptr): Ptr;

  shimmer_logandstream_write_configuration(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_logandstream_configuration(p: Handle, len: Ptr): Ptr;
  shimmer_logandstream_device(p: Handle, item: number): number;

  shimmer_logandstream_write_exg_registers(p: Handle, data: Ptr, len: number, mono: Time, wall: Time): number;
  shimmer_logandstream_write_calibration(
    p: Handle,
    sensorId: number,
    range: number,
    offset: Ptr,
    sensitivity: Ptr,
    alignment: Ptr,
    mono: Time,
    wall: Time,
  ): number;
  shimmer_logandstream_read_real_time_clock(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_set_real_time_clock(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_start_logging(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_stop_logging(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_read_bluetooth_module_version(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_toggle_led(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_update_sd_log_config(p: Handle, mono: Time, wall: Time): number;
  shimmer_logandstream_mac_address(p: Handle): Ptr;

  shimmer_logandstream_config_new_from_device(p: Handle): Handle;
  shimmer_logandstream_config_new(
    hardware: number,
    firmwareMajor: number,
    firmwareMinor: number,
    firmwareInternal: number,
    boardId: number,
    boardRevision: number,
    boardSpecial: number,
    data: Ptr,
    len: number,
  ): Handle;
  shimmer_logandstream_config_free(c: Handle): void;
  shimmer_logandstream_config_bytes(c: Handle, len: Ptr): Ptr;
  shimmer_logandstream_config_sampling_rate(c: Handle): number;
  shimmer_logandstream_config_set_sampling_rate(c: Handle, rateHz: number): number;
  shimmer_logandstream_config_setting_count(c: Handle): number;
  shimmer_logandstream_config_setting_key(c: Handle, i: number): Ptr;
  shimmer_logandstream_config_setting_label(c: Handle, i: number): Ptr;
  shimmer_logandstream_config_setting_is_text(c: Handle, i: number): number;
  shimmer_logandstream_config_setting_read_only(c: Handle, i: number): Ptr;
  shimmer_logandstream_config_setting_option_count(c: Handle, i: number): number;
  shimmer_logandstream_config_setting_option_value(c: Handle, i: number, j: number): bigint;
  shimmer_logandstream_config_setting_option_label(c: Handle, i: number, j: number): Ptr;
  shimmer_logandstream_config_get(c: Handle, key: Ptr, value: Ptr): number;
  shimmer_logandstream_config_set(c: Handle, key: Ptr, value: bigint): number;
  shimmer_logandstream_config_get_text(c: Handle, key: Ptr): Ptr;
  shimmer_logandstream_config_set_text(c: Handle, key: Ptr, text: Ptr): number;
  shimmer_logandstream_config_sensor_count(c: Handle): number;
  shimmer_logandstream_config_sensor_key(c: Handle, i: number): Ptr;
  shimmer_logandstream_config_sensor_enabled(c: Handle, key: Ptr): number;
  shimmer_logandstream_config_set_sensor_enabled(c: Handle, key: Ptr, on: number): number;
  shimmer_logandstream_config_note_count(c: Handle): number;
  shimmer_logandstream_config_note(c: Handle, i: number): Ptr;
  shimmer_logandstream_config_problem_count(c: Handle): number;
  shimmer_logandstream_config_problem(c: Handle, i: number): Ptr;
  shimmer_logandstream_config_message(c: Handle): Ptr;

  shimmer_logandstream_sd_data_file_new(): Handle;
  shimmer_logandstream_sd_data_file_free(f: Handle): void;
  shimmer_logandstream_sd_data_file_receive(f: Handle, data: Ptr, len: number): number;
  shimmer_logandstream_sd_data_file_finish(f: Handle): number;
  shimmer_logandstream_sd_data_file_sampling_rate(f: Handle): number;
  shimmer_logandstream_sd_data_file_records(f: Handle): number;
  shimmer_logandstream_sd_data_file_dropped_records(f: Handle): number;
  shimmer_logandstream_sd_data_file_channel_count(f: Handle): number;
  shimmer_logandstream_sd_data_file_channel_name(f: Handle, i: number): Ptr;
  shimmer_logandstream_sd_data_file_channel_units(f: Handle, i: number): Ptr;
  shimmer_logandstream_sd_data_file_channel_format(f: Handle, i: number): number;
  shimmer_logandstream_sd_data_file_next_event(f: Handle): number;
  shimmer_logandstream_sd_data_file_event_text(f: Handle): Ptr;
  shimmer_logandstream_sd_data_file_event_values(f: Handle, count: Ptr): Ptr;
  shimmer_logandstream_sd_data_file_event_packet(f: Handle, len: Ptr): Ptr;
}

/** Where the module comes from: its bytes, a compiled module, or a fetch of the .wasm file. */
export type WasmSource = BufferSource | WebAssembly.Module | Response | PromiseLike<Response>;

const decoder = new TextDecoder();
const encoder = new TextEncoder();

/**
 * The shimmer-logandstream library, loaded: the one implementation of the Shimmer LogAndStream
 * protocol and device model every platform uses, here built as WebAssembly. It needs no imports,
 * so it runs the same in a browser, a worker and Node.
 *
 *     const lib = await LogAndStream.load(fetch("shimmer_logandstream.wasm"));   // a browser
 *     const lib = await LogAndStream.load(await readFile(path));                 // Node
 *     const p = lib.protocol();
 *
 * Every protocol, SD data file reader and configuration made from one LogAndStream shares its
 * memory; each is independent of the others.
 */
export class LogAndStream {
  /** The C ABI, for the classes in this package. */
  readonly x: Exports;
  /** A uint32_t in the module's memory, for the length out-parameters. */
  readonly scratch: Ptr;

  private constructor(x: Exports) {
    this.x = x;
    this.scratch = x.shimmer_logandstream_buffer_alloc(4);
  }

  /** Loads the module, and checks it has the ABI version this binding is written for. */
  static async load(source: WasmSource): Promise<LogAndStream> {
    const resolved = await source;
    let instance: WebAssembly.Instance;
    if (resolved instanceof WebAssembly.Module) {
      instance = await WebAssembly.instantiate(resolved, {});
    } else if (typeof Response !== "undefined" && resolved instanceof Response) {
      if (!resolved.ok) throw new Error(`the module could not be fetched: ${resolved.status} ${resolved.statusText}`);
      instance = (await WebAssembly.instantiate(await resolved.arrayBuffer(), {})).instance;
    } else {
      instance = (await WebAssembly.instantiate(resolved as BufferSource, {})).instance;
    }
    const x = instance.exports as unknown as Exports;
    const abi = x.shimmer_logandstream_abi_version();
    if (abi !== ABI_VERSION) {
      throw new Error(`the module has ABI version ${abi}; this binding needs ${ABI_VERSION}`);
    }
    return new LogAndStream(x);
  }

  /** The ABI version of the module loaded. */
  get abiVersion(): number {
    return this.x.shimmer_logandstream_abi_version();
  }

  /** The core library's version, e.g. "0.1.0". */
  get version(): string {
    return this.text(this.x.shimmer_logandstream_version()) ?? "";
  }

  /** A protocol for one link. Close it when done. */
  protocol(): LogAndStreamProtocol {
    return new LogAndStreamProtocol(this);
  }

  /** A reader for one SD data file. Close it when done. */
  sdDataFile(): SdDataFile {
    return new SdDataFile(this);
  }

  /**
   * Configuration bytes read some other way (a docked device's, a file's), to edit: from a
   * LogAndStream device with this hardware version, firmware version and expansion board (a
   * `DeviceIdentity` will do). Throws for bytes too short to be a configuration, or hardware or
   * firmware this library does not support. A connected device's is `protocol.editConfiguration()`.
   * Close it when done.
   */
  configuration(data: Uint8Array, device: Omit<DeviceIdentity, "firmwareIdentifier">): Configuration {
    const c = this.withBytes(data, (ptr, len) =>
      this.x.shimmer_logandstream_config_new(
        device.hardwareVersion,
        device.firmwareMajor,
        device.firmwareMinor,
        device.firmwareInternal,
        device.expansionBoardId,
        device.expansionBoardRevision,
        device.expansionBoardSpecial,
        ptr,
        len,
      ),
    );
    if (!c) {
      throw new RangeError("bytes too short to be a configuration, or hardware or firmware this library does not support");
    }
    return new Configuration(this, c);
  }

  // --- Memory, for the classes in this package. Views are made afresh each time: the memory can
  // grow during a call. ---------------------------------------------------------------------

  /** The length a call wrote to `scratch`. */
  lengthOut(): number {
    return new DataView(this.x.memory.buffer).getUint32(this.scratch, true);
  }

  /** A copy of `len` bytes at `ptr`. */
  bytes(ptr: Ptr, len: number): Uint8Array<ArrayBuffer> {
    return new Uint8Array(this.x.memory.buffer).slice(ptr, ptr + len);
  }

  /** A copy of `count` doubles at `ptr`. */
  doubles(ptr: Ptr, count: number): Float64Array {
    const view = new DataView(this.x.memory.buffer);
    const out = new Float64Array(count);
    for (let i = 0; i < count; i++) out[i] = view.getFloat64(ptr + 8 * i, true);
    return out;
  }

  /** The NUL-terminated UTF-8 string at `ptr`, or null for NULL. */
  text(ptr: Ptr): string | null {
    if (!ptr) return null;
    const m = new Uint8Array(this.x.memory.buffer);
    let end = ptr;
    while (m[end] !== 0) end++;
    return decoder.decode(m.subarray(ptr, end));
  }

  /** Copies `data` into the module, runs `f` with its address and length, and frees it. */
  withBytes<T>(data: Uint8Array, f: (ptr: Ptr, len: number) => T): T {
    const ptr = this.x.shimmer_logandstream_buffer_alloc(data.length);
    new Uint8Array(this.x.memory.buffer).set(data, ptr);
    try {
      return f(ptr, data.length);
    } finally {
      this.x.shimmer_logandstream_buffer_free(ptr, data.length);
    }
  }

  /** As `withBytes`, for a string passed NUL-terminated. */
  withText<T>(text: string, f: (ptr: Ptr) => T): T {
    return this.withBytes(encoder.encode(text + "\0"), (ptr) => f(ptr));
  }

  /** `len` zeroed bytes in the module, aligned for a double or an int64, for `f`; freed after. */
  withBuffer<T>(len: number, f: (ptr: Ptr) => T): T {
    return this.withBytes(new Uint8Array(len + 7), (ptr) => f(Math.ceil(ptr / 8) * 8));
  }

  /** As `withBytes`, for doubles: `f` gets their address. */
  withDoubles<T>(values: ArrayLike<number>, f: (ptr: Ptr) => T): T {
    return this.withBuffer(8 * values.length, (ptr) => {
      const view = new DataView(this.x.memory.buffer);
      for (let i = 0; i < values.length; i++) view.setFloat64(ptr + 8 * i, values[i]!, true);
      return f(ptr);
    });
  }
}

/** Throws for a negative return code. */
export function check(code: number, what: string): void {
  if (code === ERROR_INTERNAL) {
    throw new Error(`the shimmer-logandstream library failed internally; this ${what} can no longer be used`);
  }
  if (code < 0) throw new Error(`the shimmer-logandstream library refused the call (${code})`);
}
