/** The NeuroLynQ Span (C ABI 41), from the shimmer-host-core library through its C ABI. */

import { check, type Core, type Handle } from "../core.ts";
import {
  EventType,
  monotonicMs,
  wallMs,
  type BaseVersion,
  type Event,
  type Output,
  type State,
} from "../types.ts";
import type { HostCore } from "../library.ts";
import {
  nodeDataFrom,
  nodeStatusFrom,
  radioFrameFrom,
  spanResultFrom,
  spanSettingsFrom,
  type SpanSettings,
} from "./types.ts";

type Times = [monotonicMs?: number, wallMs?: number];

/** How long a request to the Span waits for its reply, and a command to one node for the node's
 * answer, as the NeuroLynQ application waits. */
export const SPAN_REPLY_TIMEOUT_MS = 2000;
/** How many times more a request to the Span is sent, unanswered or refused. */
export const SPAN_RETRIES = 3;
/** The window each node's slot lasts by default, in ticks of 32768 Hz (4 ms), and the highest
 * address a broadcast waits for by default: a sweep of 200 ms. */
export const SPAN_DEFAULT_WINDOW_TICKS = 131;
export const SPAN_DEFAULT_HIGHEST_ADDRESS = 50;
/** The test commands' sub-commands (`testCommand`). */
export const SpanTest = {
  /** Start the SD card and LED test. */
  SD_AND_LED: 1,
  /** Stop the SD card test. */
  STOP: 2,
  /** The LED test. */
  LEDS: 3,
  /** Reset the heart rate algorithm. */
  HEART_RATE_RESET: 4,
  /** Set the LED: `led` follows. */
  SET_LED: 5,
} as const;
export type SpanTest = (typeof SpanTest)[keyof typeof SpanTest];

/**
 * The NeuroLynQ Span: the USB dongle that polls NeuroLynQ's nodes (ShimmerGQ and Verisense
 * NeuroLynQ) over an 802.15.4 radio, as the NeuroLynQ application's Span driver speaks to it. The
 * dock protocol's '$' frames, at 230400 baud, 8N1, RTS on and DTR off.
 *
 * Driven as `DockProtocol` is: the host opens the Span's port (on an SR9, the FT2232H's second port;
 * on the nRF52840 Span, its one port), calls `connect()`, passes every chunk it reads to
 * `receive()`, calls `tick()` when `nextDeadline` is due, writes each of `Output.writes` as one
 * write, and calls `linkLost()` when the port goes. Both clocks default to now.
 *
 * Every call but `connect` ends with one SPAN_RESULT (`span`), in the order made; calls made while
 * one is under way wait their turn. A call before READY, or with an argument the Span or the nodes
 * do not take, ends NOT_SENT and sends nothing: at once if no call is under way, otherwise in its
 * turn. The nodes' answers, and every radio frame
 * the Span receives addressed to it, are events as they come: NODE_DATA, NODE_STATUS, RADIO_FRAME.
 *
 * A radio command goes to one node (its address) or to every node (`SPAN_BROADCAST`). To one node
 * it ends with the node's answer, or UNANSWERED 2000 ms on, and is never sent again; to every node
 * it ends once the nodes' slots are over (`setSweep`), its message counting the nodes that answered.
 *
 * One object serves one Span; close it when done (or `using` it).
 */
export class SpanProtocol {
  private readonly core: Core;
  private s: Handle;

  /** The NeuroLynQ Span, for its port: the USB dongle that polls NeuroLynQ's nodes over an
   * 802.15.4 radio. Close it when done. */
  constructor(lib: HostCore) {
    const core = lib.core;
    this.core = core;
    this.s = core.neurolynqSpanNew();
  }

  // --- Calls from the host -------------------------------------------------------------------

  /** Call once the port is open: READ VER, which must name a Span, then READ SETTINGS; a
   * SPAN_SETTINGS, INITIALISED naming the firmware and the settings, and READY; or an ERROR and
   * FAILED. */
  connect(...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanConnect(s, m, w), t);
  }

  /** Bytes read from the port, in the order they arrived. */
  receive(data: Uint8Array, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanReceive(s, data, m, w), t);
  }

  /** Call when `nextDeadline` is due: a reply or a node's answer not come, or a sweep over. */
  tick(...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanTick(s, m, w), t);
  }

  /** The port went: every request not yet ended ends UNFINISHED; DISCONNECTED for good. */
  linkLost(reason: string, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanLinkLost(s, reason, m, w), t);
  }

  /** READ SETTINGS: a SPAN_SETTINGS, then its result. */
  readSettings(...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanReadSettings(s, m, w), t);
  }

  /** WRITE SETTINGS, which the Span applies at once and stores, then READ SETTINGS: a SPAN_SETTINGS
   * of what was read back, then its result, NOT_APPLIED if that differs. A channel outside 11 to 26
   * is not sent. */
  writeSettings(settings: SpanSettings, ...t: Times): Output {
    const { channel, group, address, windowTicks } = settings;
    return this.call((s, m, w) => this.core.neurolynqSpanWriteSettings(s, channel, group, address, windowTicks, m, w), t);
  }

  /** READ SPECTRUM_SCAN: a SPECTRUM, then its result. */
  spectrumScan(...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanSpectrumScan(s, m, w), t);
  }

  /** Any radio payload, its AM id first, 1 to 116 bytes, to `destination`. To one node it ends once
   * written; to every node, with the sweep. */
  send(destination: number, payload: Uint8Array, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanSend(s, destination, payload, m, w), t);
  }

  /** GET_DATA: a node answers with its reading (NODE_DATA), or with its status (NODE_STATUS) while it
   * starts sensing, which an idle node does on its first GET_DATA. */
  requestData(destination: number, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanRequestData(s, destination, m, w), t);
  }

  /** GET_STATUS, answered with the node's status (NODE_STATUS). */
  requestStatus(destination: number, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanRequestStatus(s, destination, m, w), t);
  }

  /** STARTSTOP, recording `session` (1 to 65535; 0 is not sent), answered with the node's status. */
  startRecording(destination: number, session: number, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanStartRecording(s, destination, session, m, w), t);
  }

  /** STARTSTOP, recording stopped (the node keeps sensing), answered with the node's status. */
  stopRecording(destination: number, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanStopRecording(s, destination, m, w), t);
  }

  /** STARTSTOP, sensing, recording and streaming stopped, answered with the node's status. */
  stopAll(destination: number, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanStopAll(s, destination, m, w), t);
  }

  /** TEST_COMMAND, `sub` one of `SpanTest` (another is not sent), `led` sent after SET_LED only;
   * answered with the node's status. */
  testCommand(destination: number, sub: SpanTest, led = 0, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanTestCommand(s, destination, sub, led, m, w), t);
  }

  /** SYNC: the host's time as ticks of 32768 Hz since 1970, stamped with the wall clock of the call
   * that sends it. A node answers only while recording with time sync on. */
  sync(destination: number, ...t: Times): Output {
    return this.call((s, m, w) => this.core.neurolynqSpanSync(s, destination, m, w), t);
  }

  /** The window each node's slot lasts, in ticks of 32768 Hz, and the highest node address: how
   * long a command to every node waits for the nodes' answers. Sends nothing. */
  setSweep(windowTicks: number, highestAddress: number): void {
    check(this.core.neurolynqSpanSetSweep(this.handle(), windowTicks, highestAddress), "Span");
  }

  // --- Queries -------------------------------------------------------------------------------

  /** DISCONNECTED, CONNECTING, READY or FAILED. */
  get state(): State {
    const code = this.core.neurolynqSpanState(this.handle());
    check(code, "Span");
    return code as State;
  }

  /** When to call `tick()` next, on the monotonic clock; null if nothing is pending. */
  get nextDeadline(): number | null {
    const deadline = this.core.neurolynqSpanNextDeadline(this.handle());
    return deadline < 0 ? null : deadline;
  }

  /** The Span's version as READ VER gave it (hardware 7, firmware identifier 11); null until a Span
   * has answered it. */
  get spanVersion(): BaseVersion | null {
    const s = this.handle();
    const items: number[] = [];
    for (let item = 1; item <= 5; item++) items.push(this.core.neurolynqSpanVersion(s, item));
    if (items.some((v) => v < 0)) return null;
    const [hardware, firmwareIdentifier, major, minor, internal] = items;
    return { hardware: hardware!, firmwareIdentifier: firmwareIdentifier!, major: major!, minor: minor!, internal: internal! };
  }

  /** The Span's radio settings as last read; null before. */
  get settings(): SpanSettings | null {
    const s = this.handle();
    const items = [0, 1, 2, 3].map((item) => this.core.neurolynqSpanSettings(s, item));
    return items.some((v) => v < 0) ? null : spanSettingsFrom(items);
  }

  /** Frees the core's Span. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.s) {
      this.core.neurolynqSpanFree(this.s);
      this.s = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): Handle {
    if (!this.s) throw new Error("this SpanProtocol is closed");
    return this.s;
  }

  private call(f: (s: Handle, mono: number, wall: number) => number, [mono, wall]: Times): Output {
    const s = this.handle();
    const m = Math.floor(mono ?? monotonicMs());
    const w = Math.floor(wall ?? wallMs());
    check(f(s, m, w), "Span");
    return this.drain(s);
  }

  /** Everything the last call produced: every write, then every event. */
  private drain(s: Handle): Output {
    const writes: Uint8Array<ArrayBuffer>[] = [];
    for (let w = this.core.neurolynqSpanNextWrite(s); w; w = this.core.neurolynqSpanNextWrite(s)) writes.push(w);
    const events: Event[] = [];
    for (let kind = this.core.neurolynqSpanNextEvent(s); kind !== 0; kind = this.core.neurolynqSpanNextEvent(s)) {
      events.push(this.event(s, kind));
    }
    return { writes, events };
  }

  private event(s: Handle, kind: number): Event {
    const message = this.core.neurolynqSpanEventText(s) ?? "";
    const values = this.core.neurolynqSpanEventValues(s);
    const frame = () => radioFrameFrom(values, this.core.neurolynqSpanEventBytes(s) ?? new Uint8Array(0));
    switch (kind) {
      case EventType.STATE_CHANGED:
        return { type: kind, state: this.core.neurolynqSpanEventState(s) as State };
      case EventType.SPAN_SETTINGS:
        return { type: kind, values, settings: spanSettingsFrom(values) };
      case EventType.SPECTRUM:
        return { type: kind, values, spectrum: Array.from(values, (v) => (Number.isNaN(v) ? null : v)) };
      case EventType.NODE_DATA:
        return { type: kind, values, frame: frame(), nodeData: nodeDataFrom(values) };
      case EventType.NODE_STATUS:
        return { type: kind, values, frame: frame(), nodeStatus: nodeStatusFrom(values) };
      case EventType.RADIO_FRAME:
        return { type: kind, values, frame: frame() };
      case EventType.POWER_ON_RESET:
        return { type: kind };
      case EventType.SPAN_RESULT:
        return { type: kind, values, span: spanResultFrom(values, message), message };
      case EventType.INITIALISED:
      case EventType.ERROR:
      case EventType.DISCARDED:
      case EventType.LINK_LOST:
        return { type: kind, message };
      default:
        throw new Error(`unknown Span event kind ${kind} from the shimmer-host-core library`);
    }
  }
}
