/**
 * The recorded sensor: a Shimmer, a dock, a base or a Verisense that answers from conformance traces
 * (conformance/traces), for trying a host, a page or a test with no hardware on the desk. It is the
 * core's (C ABI 25, `recorded_*`, bindings/HOST.md): what it answers, and how, is the library's, the
 * same in every binding. This file only keeps time and moves bytes.
 *
 *     const sensor = new RecordedSensor(lib, [await (await fetch("traces/shimmer3r_session.trace")).text()]);
 *     const session = new ShimmerSession(lib, sensor.link());
 *     await session.start();          // opens it at once: it has nothing to connect to
 *
 * A `RecordedSensor` is one device, which lasts across the links a host opens to it: what was
 * written to its memory, its clock, its red LED and its test hooks stay; each link (`link()`, a
 * `TraceSensor`) starts its answers afresh, with no link checksum. `new TraceSensor(lib, traces)` is
 * a sensor and its one link, for a host that connects once.
 *
 * It is not a simulation. It answers what was recorded: each write as the first trace that recorded
 * it answered it, in turn, the last answer again after that, else as the first recorded write of its
 * kind, else not at all. The shimmer3r_session trace gives the whole handshake, then about 12 s of
 * stream after a start, from a real Shimmer3R (GSR+, LogAndStream v1.01.016, 51.2 Hz). Pass more
 * traces for more answers. What a replay cannot give, the device keeps: the link's checksum mode,
 * its memory read back as written, its clock, its red LED, and the module's version after an update.
 *
 * Its test hooks (bindings/HOST.md) hold the answers to the writes that match until released, answer
 * the next with a given reply, push bytes unasked, and drop the link, whatever the protocol.
 */

import {
  check,
  ERROR_REFUSED,
  RECORDED_ACTION_CANCEL,
  RECORDED_ACTION_DROP_AFTER,
  RECORDED_ACTION_LOST,
  RECORDED_ACTION_NONE,
  RECORDED_ACTION_SEND,
  RECORDED_ACTION_UPDATE_OPENED,
  RECORDED_ACTION_UPDATE_STATUS,
  RECORDED_ACTION_UPDATE_WRITTEN,
  RECORDED_DOCK,
  RECORDED_MIN_REPLY_MS,
  RECORDED_SMART_DOCK,
  RECORDED_UPDATE_BYTE_DELAY_MS,
  RECORDED_UPDATE_LATE_RESTART,
  RECORDED_UPDATE_REFUSE_VERIFY,
  RECORDED_UPDATE_STALL_ABOVE,
  RECORDED_VERISENSE,
  type Core,
  type Handle,
} from "./core.ts";
import type { UpdateService } from "./if820Update.ts";
import type { LogAndStream } from "./library.ts";
import type { Link, UpdateChannel } from "./link.ts";
import { monotonicMs } from "./types.ts";

/** Which writes a hook acts on: a byte, the write's first (a LogAndStream opcode, a Verisense
 * request's header), or the bytes it starts with. */
export type WriteMatch = number | ArrayLike<number>;

/** The writes a `holdReplies` holds. */
export interface HeldReplies {
  /** How many writes are held, not yet answered. */
  readonly held: number;
  /** Answers each held write, in order, as if it had just been made, on a link still open, and
   * holds no more. */
  release(): void;
}

/** What a recorded sensor answers, from its traces. */
export type RecordedProtocol = "LogAndStream" | "dock" | "smartDock" | "Verisense";

export interface RecordedSensorOptions {
  /** The device's name, for showing. */
  name?: string;
  /** The least time before a reply, so that none arrives inside the write that asked for it. 2 ms
   * by default. */
  minReplyMs?: number;
}

/** How the recorded Bluetooth module update channel behaves (a healthy IF820 by default). */
export interface RecordedUpdateOptions {
  /** A data write longer than this many bytes is never written, as on a link short of airtime. */
  stallAbove?: number;
  /** Each data byte takes this many milliseconds to write. */
  byteDelayMs?: number;
  /** After the module restarts, the device reports its old version for one more connection. */
  lateRestart?: boolean;
  /** The module refuses every VERIFY. */
  refuseVerify?: boolean;
}

const bytesOf = (match: WriteMatch): Uint8Array =>
  typeof match === "number" ? Uint8Array.of(match) : Uint8Array.from(match);

/** One device answering from recordings, across the links a host opens to it. */
export class RecordedSensor {
  readonly name: string;
  /** What it answers. */
  readonly protocol: RecordedProtocol;
  /** It answers a Verisense's requests: it was given Verisense session traces. */
  readonly verisense: boolean;
  /** Every write any of its links made, in order. */
  readonly writes: Uint8Array[] = [];

  /** @internal */
  readonly core: Core;
  /** @internal */
  handle: Handle;
  private open: TraceSensor | null = null;
  private update: RecordedUpdateChannel | null = null;

  /** @param traces the text of each trace, the first taking precedence where two record a write */
  constructor(lib: LogAndStream | Core, traces: string[], options: RecordedSensorOptions = {}) {
    this.core = "core" in lib ? lib.core : lib;
    this.handle = this.core.recordedNew();
    if (!this.handle) throw new Error("the shimmer-host-core library could not make a recorded sensor");
    for (const trace of traces) {
      if (this.core.recordedAddTrace(this.handle, trace) < 0) {
        throw new Error(`not a trace the recorded sensor answers from: ${trace.split("\n", 1)[0]}`);
      }
    }
    const answers = this.core.recordedAnswers(this.handle);
    this.protocol =
      answers === RECORDED_VERISENSE
        ? "Verisense"
        : answers === RECORDED_DOCK
          ? "dock"
          : answers === RECORDED_SMART_DOCK
            ? "smartDock"
            : "LogAndStream";
    this.verisense = this.protocol === "Verisense";
    this.name = options.name ?? (this.verisense ? "Verisense (recorded)" : "Shimmer3R (recorded)");
    if (options.minReplyMs !== undefined) {
      check(this.core.recordedSetOption(this.handle, RECORDED_MIN_REPLY_MS, options.minReplyMs), "recorded sensor");
    }
  }

  /** A link for one connection: answered afresh, the device's state kept. */
  link(): TraceSensor {
    return new TraceSensor(this);
  }

  /** Holds the answers to every write matching `match` from now until released, whichever link
   * makes it: the write is taken, and answered only on `release()`, if its link is still open. */
  holdReplies(match: WriteMatch): HeldReplies {
    const core = this.core;
    const handle = this.handle;
    const id = core.recordedHold(handle, bytesOf(match));
    return {
      get held() {
        return core.recordedHeld(handle, id);
      },
      release: () => {
        check(core.recordedRelease(handle, id, monotonicMs()), "recorded sensor");
        this.carryOut();
      },
    };
  }

  /** Answers the next write matching `match` with `reply` instead of its recording, which is left
   * for the write after it: a NACK, a reply cut short, another property's. Once. On LogAndStream the
   * reply is a frame given without the link's checksum, which the device adds. */
  failNext(match: WriteMatch, reply: ArrayLike<number>): void {
    check(this.core.recordedFailNext(this.handle, bytesOf(match), Uint8Array.from(reply)), "recorded sensor");
  }

  /** The device sends these bytes now, unasked: a status push, an event record. On LogAndStream they
   * are a frame without the link's checksum, which the device adds. Nothing if no link is open. */
  push(bytes: ArrayLike<number>): void {
    check(this.core.recordedPush(this.handle, Uint8Array.from(bytes), monotonicMs()), "recorded sensor");
    this.carryOut();
  }

  /** Drops the open link, as a device going out of range would; false if none is open. */
  drop(reason = "the link dropped"): boolean {
    if (!this.open) return false;
    check(this.core.recordedDrop(this.handle, reason), "recorded sensor");
    this.carryOut();
    return true;
  }

  /** What the Bluetooth module reports after an update has been verified and it has restarted. */
  setVersionAfterUpdate(text: string): void {
    check(this.core.recordedSetVersionAfterUpdate(this.handle, text), "recorded sensor");
  }

  /** How the module update channel behaves. */
  setUpdateOptions(options: RecordedUpdateOptions): void {
    const set = (option: number, value: number | boolean | undefined) => {
      if (value !== undefined) check(this.core.recordedSetOption(this.handle, option, Number(value)), "recorded sensor");
    };
    set(RECORDED_UPDATE_STALL_ABOVE, options.stallAbove);
    set(RECORDED_UPDATE_BYTE_DELAY_MS, options.byteDelayMs);
    set(RECORDED_UPDATE_LATE_RESTART, options.lateRestart);
    set(RECORDED_UPDATE_REFUSE_VERIFY, options.refuseVerify);
  }

  /** Frees the core's sensor; it answers nothing more. */
  free(): void {
    if (this.handle) this.core.recordedFree(this.handle);
    this.handle = 0;
  }

  /** @internal A link opens. */
  opened(link: TraceSensor): void {
    if (this.open && this.open !== link) this.open.ended();
    this.open = link;
    check(this.core.recordedOpen(this.handle, monotonicMs()), "recorded sensor");
  }

  /** @internal A link writes. */
  written(link: TraceSensor, bytes: Uint8Array<ArrayBuffer>): void {
    if (this.open !== link) throw new Error("the link is closed");
    this.writes.push(bytes.slice());
    const code = this.core.recordedWrite(this.handle, bytes, monotonicMs());
    if (code === ERROR_REFUSED) throw new Error("the link is closed");
    check(code, "recorded sensor");
    this.carryOut();
  }

  /** @internal A link closes. */
  closed(link: TraceSensor): void {
    if (this.open !== link) return;
    this.open = null;
    check(this.core.recordedClose(this.handle), "recorded sensor");
    this.carryOut();
  }

  /** @internal The module update channel opens on this device. */
  updateChannel(channel: RecordedUpdateChannel): void {
    this.update = channel;
  }

  /** @internal Carries out what the device does, in order. */
  carryOut(): void {
    const core = this.core;
    const h = this.handle;
    for (let kind = core.recordedNextAction(h); kind !== RECORDED_ACTION_NONE; kind = core.recordedNextAction(h)) {
      const after = core.recordedActionAfterMs(h);
      switch (kind) {
        case RECORDED_ACTION_SEND: {
          const id = core.recordedActionId(h);
          const bytes = core.recordedActionBytes(h) ?? new Uint8Array(0);
          // Reported sent as it goes, before the host has it: a STOP made in answer then finds the
          // stream where it got to. Reporting it hands over the answers to writes made while it was
          // on its way, as a device answers in the order it is written to.
          this.open?.schedule(after, () => {
            core.recordedSent(h, id);
            this.carryOut();
            return bytes;
          });
          break;
        }
        case RECORDED_ACTION_CANCEL:
          this.open?.cancel();
          break;
        case RECORDED_ACTION_LOST: {
          const reason = core.recordedActionText(h) || "the link dropped";
          const link = this.open;
          this.open = null;
          link?.lost(reason);
          break;
        }
        case RECORDED_ACTION_DROP_AFTER: {
          const reason = core.recordedActionText(h) || "the link dropped";
          setTimeout(() => this.drop(reason), after);
          break;
        }
        // Each is the answer to the update channel's call being made now: tied to that call, so
        // that a write the module never takes (a stall) holds up no later one.
        case RECORDED_ACTION_UPDATE_OPENED: {
          const opened = this.update?.takeCall();
          setTimeout(() => opened?.(), after);
          break;
        }
        case RECORDED_ACTION_UPDATE_WRITTEN: {
          const written = this.update?.takeCall();
          setTimeout(() => written?.(), after);
          break;
        }
        case RECORDED_ACTION_UPDATE_STATUS: {
          const channel = this.update;
          const status = core.recordedActionStatus(h);
          setTimeout(() => channel?.status(status), after);
          break;
        }
      }
    }
  }
}

/**
 * A link to a recorded sensor, for one connection (bindings/HOST.md, the Recorded link). Made by
 * `RecordedSensor.link()`, or as a sensor of its own: `new TraceSensor(lib, traces, options)`.
 */
export class TraceSensor implements Link {
  readonly name: string;
  readonly description = "Recorded";
  /** Every write the host made on this link, in order. */
  readonly writes: Uint8Array[] = [];
  /** The device it is a link to. */
  readonly sensor: RecordedSensor;
  /** It answers a Verisense's requests. */
  readonly verisense: boolean;

  private onBytes: ((bytes: Uint8Array) => void) | null = null;
  private onLost: ((reason: string) => void) | null = null;
  private timers = new Set<ReturnType<typeof setTimeout>>();
  private isClosed = false;

  constructor(sensor: RecordedSensor);
  constructor(lib: LogAndStream | Core, traces: string[], options?: RecordedSensorOptions);
  constructor(lib: RecordedSensor | LogAndStream | Core, traces?: string[], options?: RecordedSensorOptions) {
    this.sensor = lib instanceof RecordedSensor ? lib : new RecordedSensor(lib, traces ?? [], options);
    this.name = this.sensor.name;
    this.verisense = this.sensor.verisense;
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.onBytes) throw new Error("a link is opened once");
    if (this.isClosed) throw new Error("the link is closed");
    this.onBytes = onBytes;
    this.onLost = onLost;
    this.sensor.opened(this);
  }

  async write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (this.isClosed || !this.onBytes) throw new Error("the link is closed");
    this.writes.push(bytes.slice());
    this.sensor.written(this, bytes);
  }

  async close(): Promise<void> {
    if (this.isClosed) return;
    this.isClosed = true;
    this.cancel();
    this.sensor.closed(this);
  }

  /** Holds the answers to the writes matching `match` until released (`RecordedSensor`). */
  holdReplies(match: WriteMatch): HeldReplies {
    return this.sensor.holdReplies(match);
  }

  /** Answers the next write matching `match` with `reply` (`RecordedSensor`). */
  failNext(match: WriteMatch, reply: ArrayLike<number>): void {
    this.sensor.failNext(match, reply);
  }

  /** The link drops, as a device going out of range would. */
  drop(reason = "the link dropped"): void {
    if (!this.isClosed) this.sensor.drop(reason);
  }

  /** A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
   * any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
   * which drops the link. `RecordedSensor.setUpdateOptions` makes it less healthy. */
  moduleUpdate(): UpdateChannel {
    return new RecordedUpdateChannel(this.sensor);
  }

  /** @internal Sends what `bytes` gives after `afterMs`, unless cancelled or the link has ended. */
  schedule(afterMs: number, bytes: () => Uint8Array): void {
    const timer = setTimeout(() => {
      this.timers.delete(timer);
      if (this.isClosed) return;
      this.onBytes?.(bytes());
    }, afterMs);
    this.timers.add(timer);
  }

  /** @internal Cancels every send not yet made. */
  cancel(): void {
    for (const t of this.timers) clearTimeout(t);
    this.timers.clear();
  }

  /** @internal The device dropped the link. */
  lost(reason: string): void {
    if (this.isClosed) return;
    this.isClosed = true;
    this.cancel();
    this.onLost?.(reason);
  }

  /** @internal Another link to the device opened: this one is over. */
  ended(): void {
    this.isClosed = true;
    this.cancel();
  }
}

/** The recorded sensor's update channel: the core's module, on the timers here. */
class RecordedUpdateChannel implements UpdateChannel {
  private readonly sensor: RecordedSensor;
  private onStatus: ((status: number) => void) | null = null;
  /** What completes the call being made: an open, a reconnect or a write. */
  private call: (() => void) | null = null;
  private isClosed = false;

  constructor(sensor: RecordedSensor) {
    this.sensor = sensor;
  }

  open(onStatus: (status: number) => void): Promise<UpdateService> {
    this.onStatus = onStatus;
    this.sensor.updateChannel(this);
    return this.opening((core, h) => core.recordedUpdateOpen(h, monotonicMs()));
  }

  reconnect(): Promise<UpdateService> {
    this.sensor.updateChannel(this);
    return this.opening((core, h) => core.recordedUpdateReconnect(h, monotonicMs()));
  }

  write(toData: boolean, bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    return new Promise((resolve) => {
      this.call = resolve;
      const { core, handle } = this.sensor;
      check(core.recordedUpdateWrite(handle, toData ? 1 : 0, bytes, monotonicMs()), "recorded sensor");
      this.sensor.carryOut();
      this.call = null;
    });
  }

  drop(): void {
    this.sensor.drop("the link was dropped for the Bluetooth module's update");
  }

  async close(): Promise<void> {
    this.isClosed = true;
    this.sensor.core.recordedUpdateClose(this.sensor.handle);
  }

  /** @internal What completes the call being made; once. */
  takeCall(): (() => void) | null {
    const call = this.call;
    this.call = null;
    return call;
  }

  /** @internal A status from the module; none once the channel is closed. */
  status(status: number): void {
    if (!this.isClosed) this.onStatus?.(status);
  }

  private opening(call: (core: Core, handle: Handle) => number): Promise<UpdateService> {
    return new Promise((resolve) => {
      this.call = () => resolve("plain");
      check(call(this.sensor.core, this.sensor.handle), "recorded sensor");
      this.sensor.carryOut();
      this.call = null;
    });
  }
}
