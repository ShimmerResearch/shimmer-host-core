/** The Shimmer LogAndStream protocol, from the shimmer-logandstream library through its C ABI. */

import { Configuration } from "./configuration.ts";
import { DEVICE_ITEMS, check, type LogAndStream } from "./library.ts";
import {
  EventType,
  Format,
  batteryFrom,
  dataRateFrom,
  deviceStatusFrom,
  monotonicMs,
  nameOf,
  wallMs,
  type Channel,
  type DeviceIdentity,
  type Event,
  type Output,
  type State,
} from "./types.ts";

type Times = [monotonicMs?: number, wallMs?: number];

/**
 * The Shimmer LogAndStream protocol (Shimmer3 from LogAndStream v1.01.003, and Shimmer3R) and the
 * device model behind it. Made by `LogAndStream.protocol()`.
 *
 * The host owns the transport and the clocks. It calls `connect()` once the link is open, passes
 * every received chunk to `receive()`, and calls `tick()` when `nextDeadline` is due. Each call
 * returns an `Output`: the bytes to write, then the events. Nothing here waits, starts a timer or
 * calls back into the host.
 *
 * Every call takes the time on two clocks: `monotonicMs`, which the timeouts use, and `wallMs`,
 * which sets the device's clock and stamps each sample. Both default to now.
 *
 * One object serves one link; close it when done (or `using` it).
 */
export class LogAndStreamProtocol {
  private readonly lib: LogAndStream;
  private p: number;
  private _channels: readonly Channel[] = [];

  /** @internal Use `LogAndStream.protocol()`. */
  constructor(lib: LogAndStream) {
    this.lib = lib;
    this.p = lib.x.shimmer_logandstream_new();
  }

  // --- Calls from the host -------------------------------------------------------------------

  /** Call once the link is open. The handshake starts from `tick()` once it is quiet. */
  connect(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_connect(p, m, w), t);
  }

  /** Bytes received from the device, in the order they arrived. */
  receive(data: Uint8Array, ...t: Times): Output {
    return this.call(
      (p, m, w) => this.lib.withBytes(data, (ptr, len) => this.lib.x.shimmer_logandstream_receive(p, ptr, len, m, w)),
      t,
    );
  }

  /** Starts the handshake once the link is quiet, and fires a command timeout if one is due. */
  tick(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_tick(p, m, w), t);
  }

  startStreaming(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_start_streaming(p, m, w), t);
  }

  stopStreaming(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_stop_streaming(p, m, w), t);
  }

  /**
   * Runs the firmware's data-rate test for `durationMs`, from READY: the device sends test packets
   * as fast as the link carries them, and the core counts what arrives, to measure the link
   * itself. The state is TESTING meanwhile. DATA_RATE_PROGRESS events come every 250 ms, then
   * exactly one DATA_RATE_RESULT, and the state is READY again. The device refuses the test while
   * it is logging to its SD card: a result that is not complete.
   */
  startDataRateTest(durationMs: number, ...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_start_data_rate_test(p, durationMs, m, w), t);
  }

  /**
   * Sets the sampling rate, from READY, as the Java driver's writeShimmerAndSensorsSamplingRate
   * does: corrected to a rate the device's clock divides to, with every sensor's own rate
   * re-derived so that each enabled sensor keeps up. The changed configuration is written, read
   * back and taken in, the state CONFIGURING meanwhile; then an INITIALISED (the channels may have
   * changed: see `channels`), exactly one CONFIGURATION_RESULT, and READY again. The device refuses
   * a configuration while it is logging to its SD card: a result that is not complete.
   */
  setSamplingRate(rateHz: number, ...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_set_sampling_rate(p, rateHz, m, w), t);
  }

  /**
   * Writes configuration bytes the host built, from READY, as the Java driver's writeConfigBytes
   * does: the device's whole configuration (`configuration`) with the host's changes in it. Written,
   * read back and reported as `setSamplingRate`. Bytes of another length than the device's
   * configuration fail the protocol, as a call in the wrong state does.
   */
  writeConfiguration(data: Uint8Array, ...t: Times): Output {
    return this.call(
      (p, m, w) =>
        this.lib.withBytes(data, (ptr, len) => this.lib.x.shimmer_logandstream_write_configuration(p, ptr, len, m, w)),
      t,
    );
  }

  /**
   * Writes the two ExG chips' registers, from READY, as the Java driver's writeEXGConfiguration
   * does: 20 bytes, chip 1's ten then chip 2's (configuration bytes 10-29, as a `Configuration`
   * edits them). Each chip that differs from the device's is sent, then the configuration is read
   * back and reported as `setSamplingRate`. Another length fails the protocol, as a call in the
   * wrong state does.
   */
  writeExgRegisters(registers: Uint8Array, ...t: Times): Output {
    return this.call(
      (p, m, w) =>
        this.lib.withBytes(registers, (ptr, len) => this.lib.x.shimmer_logandstream_write_exg_registers(p, ptr, len, m, w)),
      t,
    );
  }

  /**
   * Writes one sensor's calibration at one range, from READY, as the Java driver writes one: its
   * sensor ID and range, then the offset (3 values), sensitivity (3) and alignment (9, by rows). The
   * device's whole calibration dump, with that one set, is written, read back and reported as
   * `setSamplingRate`. A calibration the device has no place for, or a value that is not a number,
   * ends with a CONFIGURATION_RESULT that is not complete, and nothing is written. Throws a
   * RangeError if the values are not 3, 3 and 9.
   */
  writeCalibration(
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    ...t: Times
  ): Output {
    if (offset.length !== 3 || sensitivity.length !== 3 || alignment.length !== 9) {
      throw new RangeError(
        `a calibration is 3 offsets, 3 sensitivities and 9 alignment values, not ${offset.length}, ${sensitivity.length} and ${alignment.length}`,
      );
    }
    const values = [...Array.from(offset), ...Array.from(sensitivity), ...Array.from(alignment)];
    return this.call(
      (p, m, w) =>
        this.lib.withDoubles(values, (ptr) =>
          this.lib.x.shimmer_logandstream_write_calibration(p, sensorId, range, ptr, ptr + 24, ptr + 48, m, w),
        ),
      t,
    );
  }

  /** Reads the device's clock, from READY, as the Java driver's readRealTimeClock: a
   * REAL_TIME_CLOCK event when the reply comes. */
  readRealTimeClock(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_read_real_time_clock(p, m, w), t);
  }

  /** Sets the device's clock to the wall clock, from READY, as the handshake does (the Java
   * driver's writeRealTimeClock). */
  setRealTimeClock(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_set_real_time_clock(p, m, w), t);
  }

  /** Starts logging to the device's SD card, from READY, as the Java driver's startSDLogging: the
   * device's clock set first, unless the device is known to be logging, then START_LOGGING_ONLY.
   * The device then logs on its own, and the state stays READY. It ends with one LOGGING_RESULT; an
   * acknowledged start does not say the device logs (it does only if it can: an SD card in and
   * usable, not docked), so read its status (`readStatus`). A start the device does not
   * acknowledge ends not complete, and the link is kept. */
  startLogging(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_start_logging(p, m, w), t);
  }

  /** Stops logging to the device's SD card, from READY, as the Java driver's stopSDLogging
   * (STOP_LOGGING_ONLY); it ends as `startLogging` ends. */
  stopLogging(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_stop_logging(p, m, w), t);
  }

  /** Reads the Bluetooth module's version, from READY, as the Java driver's readBtFwVersion
   * (GET_BT_VERSION_STR). It ends with one COMMAND_RESULT, whose message, if complete, is the
   * module's own text, whole (an RN4678's ends in CR LF), or empty if the firmware has none.
   * Unanswered, the protocol fails. */
  readBluetoothModuleVersion(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_read_bluetooth_module_version(p, m, w), t);
  }

  /** Flips the red LED, from READY or while streaming, as the Java driver's toggleLed (TOGGLE_LED).
   * It ends with one COMMAND_RESULT. The device's STATUS says whether the LED is on: to set it, read
   * the status and toggle if it differs. Unanswered, the protocol fails from READY; while
   * streaming, the result is not complete after 2 s and the stream carries on. */
  toggleLed(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_toggle_led(p, m, w), t);
  }

  /** Has the device rewrite the configuration file on its SD card, from READY (UPD_SDLOG_CFG): it
   * does if its configuration has changed since the file was written, it has an SD card in and it
   * is not docked. It ends with one COMMAND_RESULT, not complete if the device refuses it (it does
   * while logging to its SD card). Unanswered, the protocol fails. */
  updateSdLogConfig(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_update_sd_log_config(p, m, w), t);
  }

  /**
   * Reads the battery now, as the Java driver's readBattery: a BATTERY event when the reply comes.
   * While streaming, it comes among the packets; in another state than READY or STREAMING, it is
   * read once the device is READY or streaming again. A read already on its way is not asked for
   * twice.
   */
  readBattery(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_read_battery(p, m, w), t);
  }

  /** Reads the device's status now, as the Java driver's readStatusLogAndStream: a STATUS event
   * when the reply comes. As `readBattery`. */
  readStatus(...t: Times): Output {
    return this.call((p, m, w) => this.lib.x.shimmer_logandstream_read_status(p, m, w), t);
  }

  /** The host lost the link. The protocol then stays DISCONNECTED. */
  linkLost(reason: string, ...t: Times): Output {
    return this.call(
      (p, m, w) => this.lib.withText(reason, (ptr) => this.lib.x.shimmer_logandstream_link_lost(p, ptr, m, w)),
      t,
    );
  }

  // --- Queries -------------------------------------------------------------------------------

  get state(): State {
    const code = this.lib.x.shimmer_logandstream_state(this.handle());
    check(code, "protocol");
    return code as State;
  }

  /** When to call `tick()` next, on the monotonic clock; null if nothing is pending. */
  get nextDeadline(): number | null {
    const deadline = this.lib.x.shimmer_logandstream_next_deadline(this.handle());
    return deadline < 0n ? null : Number(deadline);
  }

  /** The sampling rate in Hz, from the handshake; NaN before. */
  get samplingRate(): number {
    return this.lib.x.shimmer_logandstream_sampling_rate(this.handle());
  }

  /** The columns of every sample, in the order of a SAMPLE's `values`: known from the INITIALISED
   * event on, until the next INITIALISED. Empty before. */
  get channels(): readonly Channel[] {
    return this._channels;
  }

  /** The configuration bytes the device holds, as the handshake or the last write read them back;
   * empty before. See `writeConfiguration`. */
  get configuration(): Uint8Array<ArrayBuffer> {
    const ptr = this.lib.x.shimmer_logandstream_configuration(this.handle(), this.lib.scratch);
    return ptr ? this.lib.bytes(ptr, this.lib.lengthOut()) : new Uint8Array(0);
  }

  /** The device's Bluetooth MAC address from its configuration, as the Java driver gives it: 12
   * upper-case hex digits, e.g. "E747AA7D2F31". Null before the handshake has read the
   * configuration, and for a unit not provisioned (all 0xFF). */
  get macAddress(): string | null {
    return this.lib.text(this.lib.x.shimmer_logandstream_mac_address(this.handle()));
  }

  /** The device's hardware, firmware and expansion board; null before the handshake has read them. */
  get deviceIdentity(): DeviceIdentity | null {
    const p = this.handle();
    const items: number[] = [];
    for (let item = 1; item <= DEVICE_ITEMS; item++) items.push(this.lib.x.shimmer_logandstream_device(p, item));
    if (items.some((v) => v < 0)) return null;
    const [hardwareVersion, firmwareIdentifier, firmwareMajor, firmwareMinor, firmwareInternal, ...board] = items;
    return {
      hardwareVersion: hardwareVersion!,
      firmwareIdentifier: firmwareIdentifier!,
      firmwareMajor: firmwareMajor!,
      firmwareMinor: firmwareMinor!,
      firmwareInternal: firmwareInternal!,
      expansionBoardId: board[0]!,
      expansionBoardRevision: board[1]!,
      expansionBoardSpecial: board[2]!,
    };
  }

  /** The configuration the device holds (`configuration`), to edit as the Java driver changes it;
   * null before the handshake has read it. It does not depend on this protocol afterwards; write its
   * bytes with `writeConfiguration`, and close it when done. */
  editConfiguration(): Configuration | null {
    const c = this.lib.x.shimmer_logandstream_config_new_from_device(this.handle());
    return c ? new Configuration(this.lib, c) : null;
  }

  /** Where a channel is in a SAMPLE's `values`; throws if there is none. */
  channelIndex(name: string, format: Format = Format.CALIBRATED): number {
    const i = this._channels.findIndex((c) => c.name === name && c.format === format);
    if (i < 0) throw new RangeError(`${name} (${nameOf(Format, format).toLowerCase()}) is not a channel`);
    return i;
  }

  /** Frees the core's protocol. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.p) {
      this.lib.x.shimmer_logandstream_free(this.p);
      this.p = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): number {
    if (!this.p) throw new Error("this LogAndStreamProtocol is closed");
    return this.p;
  }

  private call(f: (p: number, mono: bigint, wall: bigint) => number, [mono, wall]: Times): Output {
    const p = this.handle();
    const m = BigInt(Math.floor(mono ?? monotonicMs()));
    const w = BigInt(Math.floor(wall ?? wallMs()));
    check(f(p, m, w), "protocol");
    return this.drain(p);
  }

  /** Everything the last call produced: every write, then every event. */
  private drain(p: number): Output {
    const { x, scratch } = this.lib;
    const writes: Uint8Array<ArrayBuffer>[] = [];
    for (let w = x.shimmer_logandstream_next_write(p, scratch); w; w = x.shimmer_logandstream_next_write(p, scratch)) {
      writes.push(this.lib.bytes(w, this.lib.lengthOut()));
    }
    const events: Event[] = [];
    for (let kind = x.shimmer_logandstream_next_event(p); kind !== 0; kind = x.shimmer_logandstream_next_event(p)) {
      events.push(this.event(p, kind));
    }
    return { writes, events };
  }

  private values(p: number): Float64Array {
    const ptr = this.lib.x.shimmer_logandstream_event_values(p, this.lib.scratch);
    return this.lib.doubles(ptr, this.lib.lengthOut());
  }

  private message(p: number): string {
    return this.lib.text(this.lib.x.shimmer_logandstream_event_text(p)) ?? "";
  }

  private event(p: number, kind: number): Event {
    const x = this.lib.x;
    switch (kind) {
      case EventType.STATE_CHANGED:
        return { type: kind, state: x.shimmer_logandstream_event_state(p) as State };
      case EventType.SAMPLE: {
        const values = this.values(p);
        const packet = x.shimmer_logandstream_event_packet(p, this.lib.scratch);
        return { type: kind, values, packet: this.lib.bytes(packet, this.lib.lengthOut()) };
      }
      case EventType.DATA_RATE_PROGRESS: {
        const values = this.values(p);
        return { type: kind, values, dataRate: dataRateFrom(values) };
      }
      case EventType.DATA_RATE_RESULT: {
        const values = this.values(p);
        return { type: kind, values, dataRate: dataRateFrom(values), message: this.message(p) };
      }
      case EventType.CONFIGURATION_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.LOGGING_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.COMMAND_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.BATTERY: {
        const values = this.values(p);
        return { type: kind, values, battery: batteryFrom(values), message: this.message(p) };
      }
      case EventType.STATUS: {
        const values = this.values(p);
        return { type: kind, values, status: deviceStatusFrom(values), message: this.message(p) };
      }
      case EventType.REAL_TIME_CLOCK: {
        const values = this.values(p);
        return { type: kind, values, realTimeClockMs: values[0]! };
      }
      case EventType.INITIALISED:
        this._channels = this.readChannels(p);
        return { type: kind, message: this.message(p) };
      case EventType.ERROR:
      case EventType.DISCARDED:
      case EventType.LINK_LOST:
        return { type: kind, message: this.message(p) };
      default:
        throw new Error(`unknown event kind ${kind} from the shimmer-logandstream library`);
    }
  }

  private readChannels(p: number): Channel[] {
    const x = this.lib.x;
    const channels: Channel[] = [];
    for (let i = 0, n = x.shimmer_logandstream_channel_count(p); i < n; i++) {
      channels.push({
        name: this.lib.text(x.shimmer_logandstream_channel_name(p, i)) ?? "",
        format: x.shimmer_logandstream_channel_format(p, i) as Format,
        units: this.lib.text(x.shimmer_logandstream_channel_units(p, i)) ?? "",
      });
    }
    return channels;
  }
}
