/** A NeuroLynQ node over its own link (C ABI 42), from the shimmer-host-core library through its C
 * ABI. */

import { check, type Core, type Handle } from "../core.ts";
import {
  EventType,
  batteryFrom,
  monotonicMs,
  wallMs,
  type BaseVersion,
  type Event,
  type Output,
  type State,
} from "../types.ts";
import type { HostCore } from "../library.ts";
import {
  nodeResultFrom,
  nodeStorageInfoFrom,
  nodeStorageSessionFrom,
  nodeStorageWindowFrom,
  spanSettingsFrom,
  type NodeKind,
  type NodeLed,
  type NodeStorageErase,
  type NodeStorageFile,
  type NodeStorageFormat,
  type SpanSettings,
} from "./types.ts";

type Times = [monotonicMs?: number, wallMs?: number];

/** How long a request waits for the node's reply, as the dock protocol waits. */
export const NODE_REPLY_TIMEOUT_MS = 500;

/** The most InfoMem one request reads or writes; a call over more is cut into requests of this. */
export const NODE_INFOMEM_CHUNK = 128;

/** The InfoMem a request reaches: offsets 0 to 511. */
export const NODE_INFOMEM_SIZE = 512;

/** Where InfoMem holds the node's MAC (six bytes, which a write never changes) and its radio
 * settings (seven, laid out as the radio's own). */
export const NODE_INFOMEM = { MAC: 0x00e0, RADIO_SETTINGS: 0x0100 } as const;

/** A node's identity page: the board's ID, revision and special revision. */
export interface NodeBoard {
  readonly id: number;
  readonly revision: number;
  readonly specialRevision: number;
}

/**
 * A NeuroLynQ node over its own link: a ShimmerGQ in its dock (the dock's FT2232H, second port, at
 * 115200 baud, 8N1, DTR and RTS on), or a Verisense running NeuroLynQ's node firmware over its USB
 * port. Both answer the dock protocol's '$' frames with one command set.
 *
 * Driven as `SpanProtocol` is: the host opens the port, calls `connect()`, passes every chunk it
 * reads to `receive()`, calls `tick()` when `nextDeadline` is due, writes each of `Output.writes` as
 * one write, and calls `linkLost()` when the port goes. Both clocks default to now.
 *
 * Every call but `connect` ends with one NODE_RESULT (`node`), in the order made; calls made while
 * one is under way wait their turn. A call before READY, or with an argument the node does not take,
 * ends NOT_SENT and sends nothing. A request waits 500 ms for its reply and is never sent again.
 *
 * Where a ShimmerGQ and a Verisense node differ, the result says so: a GQ runs on its old radio
 * settings until it next starts, reads its live settings as zero until its radio first starts,
 * answers a LED write with two bytes (CA B0) rather than ACK, and has no bootloader entry.
 *
 * One object serves one connection; close it when done (or `using` it).
 */
export class NodeProtocol {
  private readonly core: Core;
  private n: Handle;

  /** A NeuroLynQ node over its own link: a ShimmerGQ in its dock, or a Verisense running
   * NeuroLynQ's node firmware over USB. Close it when done. */
  constructor(lib: HostCore) {
    const core = lib.core;
    this.core = core;
    this.n = core.neurolynqNodeNew();
  }

  // --- Calls from the host -------------------------------------------------------------------

  /** Call once the port is open: READ VER, which must name a node, then MAC, CARD_ID and the stored
   * radio settings; a NODE_RADIO_SETTINGS (stored), INITIALISED naming the node, and READY; or an
   * ERROR and FAILED. */
  connect(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeConnect(n, m, w), t);
  }

  /** Bytes read from the port, in the order they arrived. */
  receive(data: Uint8Array, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReceive(n, data, m, w), t);
  }

  /** Call when `nextDeadline` is due: a reply not come. */
  tick(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeTick(n, m, w), t);
  }

  /** The port went: every request not yet ended ends UNFINISHED; DISCONNECTED for good. */
  linkLost(reason: string, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeLinkLost(n, reason, m, w), t);
  }

  /** The battery: a BATTERY, then its result. */
  readBattery(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadBattery(n, m, w), t);
  }

  /** The node's clock: a REAL_TIME_CLOCK, then its result. */
  readRealTimeClock(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadRealTimeClock(n, m, w), t);
  }

  /** Sets the node's clock to the wall clock of the call that sends it. */
  setRealTimeClock(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeSetRealTimeClock(n, m, w), t);
  }

  /** When the node's clock was set, into `clockSetTimeMs`. */
  readClockSetTime(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadClockSetTime(n, m, w), t);
  }

  /** `length` bytes of InfoMem from `offset`, in requests of up to 128: a NODE_INFOMEM, then its
   * result. A range of no bytes, or past 512, is not sent. */
  readInfoMem(offset: number, length: number, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadInfomem(n, offset, length, m, w), t);
  }

  /** `bytes` into InfoMem at `offset`, in requests of up to 128. The node keeps its own MAC whatever
   * is written there. A range of no bytes, or past 512, is not sent. */
  writeInfoMem(offset: number, bytes: Uint8Array, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeWriteInfomem(n, offset, bytes, m, w), t);
  }

  /** The radio settings InfoMem holds, what the node is set to: a NODE_RADIO_SETTINGS (stored),
   * then its result. */
  readRadioSettings(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadRadioSettings(n, m, w), t);
  }

  /** The radio's own settings: a NODE_RADIO_SETTINGS (live), then its result. A ShimmerGQ's are
   * zero until its radio first starts, and its old ones after a write. */
  readLiveRadioSettings(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadLiveRadioSettings(n, m, w), t);
  }

  /** Writes the node's radio settings, then reads InfoMem back: a NODE_RADIO_SETTINGS of what was
   * read back, then its result, NOT_STORED if that differs. A node applies them at once; a
   * ShimmerGQ runs on its old ones until it next starts. A channel outside 11 to 26, and address
   * 0x0000 or 0xFFFF, are not sent. */
  writeRadioSettings(settings: SpanSettings, ...t: Times): Output {
    const { channel, group, address, windowTicks } = settings;
    return this.call(
      (n, m, w) => this.core.neurolynqNodeWriteRadioSettings(n, channel, group, address, windowTicks, m, w),
      t,
    );
  }

  /** Holds the node's LED on or off, or hands it back (`NodeLed`), then reads it back: NOT_STORED if
   * that differs. */
  setLed(state: NodeLed, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeSetLed(n, state, m, w), t);
  }

  /** Restarts a Verisense node into its bootloader after `seconds` (0: at once); the link goes with
   * it. Not sent to a ShimmerGQ. */
  enterBootloader(seconds = 0, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeEnterBootloader(n, seconds, m, w), t);
  }

  // --- A Verisense node's storage: NOT_SENT to a ShimmerGQ, whose sessions are on its SD card ---

  /** The store's state, geometry and contents: a NODE_STORAGE_INFO, then its result. */
  readStorageInfo(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadStorageInfo(n, m, w), t);
  }

  /** Session `index`, oldest first: a NODE_STORAGE_SESSION, then its result; BAD_ARGUMENT past the
   * last. */
  readStorageSession(index: number, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadStorageSession(n, index, m, w), t);
  }

  /** Session `handle`'s files, asked for 40 at a time: a NODE_STORAGE_FILES, then its result. */
  readStorageFiles(handle: number, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadStorageFiles(n, handle, m, w), t);
  }

  /** INFO, then every session and its files: a NODE_STORAGE_INFO, a NODE_STORAGE_SESSION and a
   * NODE_STORAGE_FILES for each session, then its result. */
  listStorage(...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeListStorage(n, m, w), t);
  }

  /** One READ: `length` bytes of a session's file from `offset`, as far as they come in order: a
   * NODE_STORAGE_WINDOW, then its result. What a burst can lose does not fail it; a refusal does. */
  readStorageWindow(handle: number, file: number, offset: number, length: number, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadStorageWindow(n, handle, file, offset, length, m, w), t);
  }

  /** A session's file of `size` bytes, whole: a NODE_STORAGE_PROGRESS after each window, then a
   * NODE_STORAGE_DATA and its result; READ_FAILED if it cannot be read whole. */
  readStorageFile(handle: number, file: number, size: number, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeReadStorageFile(n, handle, file, size, m, w), t);
  }

  /** Every session the node holds, read whole, checked and laid out in NeuroLynQ's Backup tree under
   * `stamp` (the host's local time, `yyyy-MM-dd_HH.mm.ss`): the listing's events, a
   * NODE_STORAGE_PLAN, then a NODE_STORAGE_PROGRESS after each window and a NODE_STORAGE_FILE for
   * each file, then its result. Stage each file and publish them all on COMPLETE alone; REFUSED
   * says why not. Erasing is the host's, after it has published. */
  downloadStorage(stamp: string, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeDownloadStorage(n, stamp, m, w), t);
  }

  /** Removes sessions from the node's directory (`NodeStorageErase`): its result. The node refuses
   * (BAD_ARGUMENT) a session open for logging. */
  eraseStorage(scope: NodeStorageErase, handle: number, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeEraseStorage(n, scope, handle, m, w), t);
  }

  /** Formats the store (`NodeStorageFormat`), then polls INFO every 250 ms until it is done, a
   * NODE_STORAGE_INFO each time, for up to 120 s: its result. On a node holding stock Verisense data
   * no host has fetched, this destroys that data. */
  formatStorage(mode: NodeStorageFormat, ...t: Times): Output {
    return this.call((n, m, w) => this.core.neurolynqNodeFormatStorage(n, mode, m, w), t);
  }

  // --- Queries -------------------------------------------------------------------------------

  /** DISCONNECTED, CONNECTING, READY or FAILED. */
  get state(): State {
    const code = this.core.neurolynqNodeState(this.handle());
    check(code, "node");
    return code as State;
  }

  /** When to call `tick()` next, on the monotonic clock; null if nothing is pending. */
  get nextDeadline(): number | null {
    const deadline = this.core.neurolynqNodeNextDeadline(this.handle());
    return deadline < 0 ? null : deadline;
  }

  /** Which kind of node answered; null until one has. */
  get kind(): NodeKind | null {
    const kind = this.core.neurolynqNodeKind(this.handle());
    return kind < 0 ? null : (kind as NodeKind);
  }

  /** The node's version as READ VER gave it; null until a node has answered it. */
  get nodeVersion(): BaseVersion | null {
    const n = this.handle();
    const items: number[] = [];
    for (let item = 1; item <= 5; item++) items.push(this.core.neurolynqNodeVersion(n, item));
    if (items.some((v) => v < 0)) return null;
    const [hardware, firmwareIdentifier, major, minor, internal] = items;
    return { hardware: hardware!, firmwareIdentifier: firmwareIdentifier!, major: major!, minor: minor!, internal: internal! };
  }

  /** The node's MAC, twelve hex digits in capitals; null before it is read. */
  get mac(): string | null {
    return this.core.neurolynqNodeMac(this.handle());
  }

  /** The board its identity page names; null before it is read. */
  get board(): NodeBoard | null {
    const n = this.handle();
    const [id, revision, specialRevision] = [0, 1, 2].map((item) => this.core.neurolynqNodeBoard(n, item));
    return id! < 0 ? null : { id: id!, revision: revision!, specialRevision: specialRevision! };
  }

  /** The radio settings InfoMem holds, as last read; null before. */
  get storedSettings(): SpanSettings | null {
    const n = this.handle();
    const items = [0, 1, 2, 3].map((item) => this.core.neurolynqNodeStoredSettings(n, item));
    return items.some((v) => v < 0) ? null : spanSettingsFrom(items);
  }

  /** When the node's clock was set, in ms since 1970 (0: not since it started), as
   * `readClockSetTime` last read it; null before. */
  get clockSetTimeMs(): number | null {
    const ms = this.core.neurolynqNodeClockSetTime(this.handle());
    return ms < 0 ? null : ms;
  }

  /** Frees the core's node. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.n) {
      this.core.neurolynqNodeFree(this.n);
      this.n = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): Handle {
    if (!this.n) throw new Error("this NodeProtocol is closed");
    return this.n;
  }

  private call(f: (n: Handle, mono: number, wall: number) => number, [mono, wall]: Times): Output {
    const n = this.handle();
    const m = Math.floor(mono ?? monotonicMs());
    const w = Math.floor(wall ?? wallMs());
    check(f(n, m, w), "node");
    return this.drain(n);
  }

  /** Everything the last call produced: every write, then every event. */
  private drain(n: Handle): Output {
    const writes: Uint8Array<ArrayBuffer>[] = [];
    for (let w = this.core.neurolynqNodeNextWrite(n); w; w = this.core.neurolynqNodeNextWrite(n)) writes.push(w);
    const events: Event[] = [];
    for (let kind = this.core.neurolynqNodeNextEvent(n); kind !== 0; kind = this.core.neurolynqNodeNextEvent(n)) {
      events.push(this.event(n, kind));
    }
    return { writes, events };
  }

  private bytes(n: Handle): Uint8Array<ArrayBuffer> {
    return this.core.neurolynqNodeEventBytes(n) ?? new Uint8Array(0);
  }

  private event(n: Handle, kind: number): Event {
    const message = this.core.neurolynqNodeEventText(n) ?? "";
    const values = this.core.neurolynqNodeEventValues(n);
    switch (kind) {
      case EventType.STATE_CHANGED:
        return { type: kind, state: this.core.neurolynqNodeEventState(n) as State };
      case EventType.BATTERY:
        return { type: kind, values, battery: batteryFrom(values), message };
      case EventType.REAL_TIME_CLOCK:
        return { type: kind, values, realTimeClockMs: values[0]! };
      case EventType.NODE_INFOMEM:
        return { type: kind, values, offset: values[0]!, bytes: this.core.neurolynqNodeEventBytes(n) ?? new Uint8Array(0) };
      case EventType.NODE_RADIO_SETTINGS:
        return { type: kind, values, settings: spanSettingsFrom(values), stored: values[4] === 1 };
      case EventType.POWER_ON_RESET:
        return { type: kind };
      case EventType.NODE_RESULT:
        return { type: kind, values, node: nodeResultFrom(values, message), message };
      case EventType.NODE_STORAGE_INFO:
        return { type: kind, values, storage: nodeStorageInfoFrom(values) };
      case EventType.NODE_STORAGE_SESSION:
        return { type: kind, values, session: nodeStorageSessionFrom(values, message), message };
      case EventType.NODE_STORAGE_FILES: {
        const files: NodeStorageFile[] = [];
        for (let i = 1; i + 1 < values.length; i += 2) files.push({ file: values[i]!, size: values[i + 1]! });
        return { type: kind, values, handle: values[0]!, files };
      }
      case EventType.NODE_STORAGE_WINDOW:
        return { type: kind, values, window: nodeStorageWindowFrom(values), bytes: this.bytes(n) };
      case EventType.NODE_STORAGE_PROGRESS: {
        const [handle, file, fileBytes, fileSize, bytes, total] = Array.from(values);
        return {
          type: kind,
          values,
          progress: { handle: handle!, file: file!, fileBytes: fileBytes!, fileSize: fileSize!, bytes: bytes!, total: total! },
        };
      }
      case EventType.NODE_STORAGE_PLAN:
        return { type: kind, values, files: values[0]!, bytes: values[1]!, message };
      case EventType.NODE_STORAGE_DATA:
        return { type: kind, values, handle: values[0]!, file: values[1]!, bytes: this.bytes(n) };
      case EventType.NODE_STORAGE_FILE:
        return {
          type: kind,
          values,
          index: values[0]!,
          handle: values[1]!,
          file: values[2]!,
          path: message,
          bytes: this.bytes(n),
        };
      case EventType.INITIALISED:
      case EventType.ERROR:
      case EventType.DISCARDED:
      case EventType.LINK_LOST:
        return { type: kind, message };
      default:
        throw new Error(`unknown node event kind ${kind} from the shimmer-host-core library`);
    }
  }
}
