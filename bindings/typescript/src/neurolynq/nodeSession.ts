/**
 * A NeuroLynQ node on its port, run as bindings/HOST.md's node link says: the port's bytes to
 * `NodeProtocol.receive`, its writes to the port in order, `tick` at its deadlines, and the port's
 * loss reported. Each command resolves with its result and what it read, as `SpanSession`'s do.
 *
 *     const node = new NodeSession(lib, new NodeSerialLink(lib, port));
 *     await node.start();                         // its version, MAC, board and stored settings
 *     const { battery } = await node.readBattery();
 *     const image = (await node.readInfoMem(0, 384)).infoMem;
 *     const { downloaded, result } = await node.downloadStorage("2026-12-10_14.05.00");
 *
 * A ShimmerGQ is reached in its dock (the dock's second port); a Verisense node over its USB port.
 */

import { callHost } from "../hostHandler.ts";
import type { HostCore } from "../library.ts";
import type { Link } from "../link.ts";
import { NODE_REPLY_TIMEOUT_MS, NodeProtocol, type NodeBoard } from "./node.ts";
import {
  NodeResult,
  NodeStorageFile,
  NodeStorageInfo,
  NodeStorageSession,
  NodeStorageWindow,
  SpanSettings,
  type NodeKind,
  type NodeLed,
  type NodeStorageErase,
  type NodeStorageFormat,
  type SpanVersion,
} from "./types.ts";
import { EventType, State, monotonicMs, nameOf, type Battery, type Event, type Output } from "../types.ts";

/** A session a listing found, and its files. */
export interface NodeListedSession {
  readonly session: NodeStorageSession;
  readonly files: readonly NodeStorageFile[];
}

/** A download's file, read whole and checked: where it goes below the Backup root, and its bytes. */
export interface NodeDownloadedFile {
  readonly index: number;
  readonly handle: number;
  readonly file: number;
  /** `<stamp>/<mac>/data/<trial>/<session>/<NNN>`. */
  readonly path: string;
  readonly bytes: Uint8Array;
}

/** How a command to the node ended, and what it read. */
export interface NodeReply {
  /** Its request, its outcome and what was done, or why not. */
  readonly result: NodeResult;
  /** A battery read's battery. */
  readonly battery: Battery | null;
  /** A clock read's clock, in ms since 1970. */
  readonly realTimeClockMs: number | null;
  /** An InfoMem read's bytes. */
  readonly infoMem: Uint8Array | null;
  /** A radio settings read's or write's settings: InfoMem's (stored) or the radio's own. */
  readonly settings: SpanSettings | null;
  readonly stored: boolean | null;
  /** A storage call's last INFO (a format's, once it is done). */
  readonly storage: NodeStorageInfo | null;
  /** The sessions a listing or a download found, each with its files; a session read's, alone. */
  readonly sessions: readonly NodeListedSession[];
  /** A files read's files. */
  readonly files: readonly NodeStorageFile[] | null;
  /** A window read's window, and the bytes that came in order. */
  readonly window: { readonly window: NodeStorageWindow; readonly bytes: Uint8Array } | null;
  /** A file read's bytes. */
  readonly data: Uint8Array | null;
  /** A download's plan: its files, its bytes, and `<stamp>/<mac>` below the Backup root. */
  readonly plan: { readonly files: number; readonly bytes: number; readonly root: string } | null;
  /** A download's files, in order. Publish them only if `result.complete`. A host that would
   * rather stage each as it comes takes NODE_STORAGE_FILE events from `onEvent`. */
  readonly downloaded: readonly NodeDownloadedFile[];
}

/** What a handler throws is reported as an uncaught error, and the session carries on as if it had
 * returned. */
export interface NodeSessionHandlers {
  /** Every event, as it happens; the node's power-on notice (POWER_ON_RESET) among them. */
  onEvent?: (event: Event, session: NodeSession) => void;
  /** The session ended without close(): the port went, stopped taking writes, or the device was
   * not a node. A command under way when the port went has resolved first, UNFINISHED. */
  onEnded?: (reason: string, session: NodeSession) => void;
}

/** How long `start()` waits for the node to be identified: four requests of up to 500 ms each. */
const CONNECT_MS = 5000;

/** How long the port may take a write before the session ends: a dock's or a node's port takes a
 * frame at once. */
const WRITE_MS = 2000;

/** `promise`, or a rejection with `why` once `ms` have passed. */
function within<T>(promise: Promise<T>, ms: number, why: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(why)), ms);
  });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}

interface Pending {
  readonly resolve: (reply: NodeReply) => void;
  readonly reject: (e: Error) => void;
  battery: Battery | null;
  realTimeClockMs: number | null;
  infoMem: Uint8Array | null;
  settings: SpanSettings | null;
  stored: boolean | null;
  storage: NodeStorageInfo | null;
  sessions: NodeListedSession[];
  files: NodeStorageFile[] | null;
  window: { window: NodeStorageWindow; bytes: Uint8Array } | null;
  data: Uint8Array | null;
  plan: { files: number; bytes: number; root: string } | null;
  downloaded: NodeDownloadedFile[];
}

/** A node on its port, through its own protocol (`NodeProtocol`). */
export class NodeSession {
  readonly link: Link;
  readonly protocol: NodeProtocol;
  /** What connecting said of the node, e.g. "ShimmerGQ, hardware 57, firmware 1.1.1, MAC ...". */
  identity: string | null = null;
  private readonly handlers: NodeSessionHandlers;
  private readonly pending: Pending[] = [];
  private connected: { resolve: () => void; reject: (e: Error) => void } | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private writing: Promise<void> = Promise.resolve();
  private ended: string | null = null;
  private started = false;
  private closed = false;

  /** A session over `link`, which `start()` opens. */
  constructor(lib: HostCore, link: Link, handlers: NodeSessionHandlers = {}) {
    this.link = link;
    this.handlers = handlers;
    this.protocol = new NodeProtocol(lib);
  }

  get state(): State {
    return this.protocol.state;
  }

  /** Which kind of node answered; null before. */
  get kind(): NodeKind | null {
    return this.protocol.kind;
  }

  get version(): SpanVersion | null {
    return this.protocol.nodeVersion;
  }

  get mac(): string | null {
    return this.protocol.mac;
  }

  get board(): NodeBoard | null {
    return this.protocol.board;
  }

  /** The radio settings InfoMem holds, as last read. */
  get storedSettings(): SpanSettings | null {
    return this.protocol.storedSettings;
  }

  get clockSetTimeMs(): number | null {
    return this.protocol.clockSetTimeMs;
  }

  /** Opens the port, then identifies the node and reads its stored radio settings: resolves once
   * READY. Rejects if the port does not open (a `NodeSerialLink` refuses any port its probe does not
   * find a node on, a stock Verisense's among them), the protocol fails (another device answered, or
   * none did), or not READY within 5 s; then the port is closed and the session over. */
  async start(): Promise<void> {
    if (this.ended !== null) throw new Error(this.ended);
    if (this.closed || this.started) throw new Error("a session is started once");
    this.started = true;
    try {
      await this.link.open(
        (bytes) => {
          if (!this.closed) this.apply(this.protocol.receive(bytes));
        },
        (reason) => {
          if (!this.closed) this.apply(this.protocol.linkLost(reason));
        },
      );
    } catch (e) {
      this.ended = `the port did not open: ${e instanceof Error ? e.message : String(e)}`;
      this.closed = true;
      this.protocol.close();
      throw new Error(this.ended, { cause: e });
    }
    const ready = new Promise<void>((resolve, reject) => {
      const timeout = setTimeout(() => {
        this.connected = null;
        reject(new Error(`the node was not identified within ${CONNECT_MS / 1000} s (the protocol is ${nameOf(State, this.state)})`));
      }, CONNECT_MS);
      this.connected = {
        resolve: () => (clearTimeout(timeout), resolve()),
        reject: (e) => (clearTimeout(timeout), reject(e)),
      };
    });
    this.apply(this.protocol.connect());
    try {
      await ready;
    } catch (e) {
      // Not started: the port is closed and the protocol freed, whatever ended it.
      await this.close();
      throw e;
    }
  }

  readBattery(): Promise<NodeReply> {
    return this.request(() => this.protocol.readBattery());
  }

  readRealTimeClock(): Promise<NodeReply> {
    return this.request(() => this.protocol.readRealTimeClock());
  }

  /** Sets the node's clock to this computer's, as the request is sent. */
  setRealTimeClock(): Promise<NodeReply> {
    return this.request(() => this.protocol.setRealTimeClock());
  }

  /** When the node's clock was set, into `clockSetTimeMs`. */
  readClockSetTime(): Promise<NodeReply> {
    return this.request(() => this.protocol.readClockSetTime());
  }

  readInfoMem(offset: number, length: number): Promise<NodeReply> {
    return this.request(() => this.protocol.readInfoMem(offset, length));
  }

  writeInfoMem(offset: number, bytes: Uint8Array): Promise<NodeReply> {
    return this.request(() => this.protocol.writeInfoMem(offset, bytes));
  }

  /** The settings InfoMem holds: what the node is set to. */
  readRadioSettings(): Promise<NodeReply> {
    return this.request(() => this.protocol.readRadioSettings());
  }

  /** The radio's own settings (a ShimmerGQ's are zero until its radio first starts). */
  readLiveRadioSettings(): Promise<NodeReply> {
    return this.request(() => this.protocol.readLiveRadioSettings());
  }

  /** Writes the radio settings and reads InfoMem back: NOT_STORED if it differs. */
  writeRadioSettings(settings: SpanSettings): Promise<NodeReply> {
    return this.request(() => this.protocol.writeRadioSettings(settings));
  }

  setLed(state: NodeLed): Promise<NodeReply> {
    return this.request(() => this.protocol.setLed(state));
  }

  /** A Verisense node restarts into its bootloader; the port goes with it. */
  enterBootloader(seconds = 0): Promise<NodeReply> {
    return this.request(() => this.protocol.enterBootloader(seconds));
  }

  // A Verisense node's storage. A ShimmerGQ keeps its sessions on its SD card: NOT_SENT to one.

  /** The store's state, geometry and contents, into `storage`. */
  readStorageInfo(): Promise<NodeReply> {
    return this.request(() => this.protocol.readStorageInfo());
  }

  /** Session `index`, oldest first, into `sessions` (its files not read). */
  readStorageSession(index: number): Promise<NodeReply> {
    return this.request(() => this.protocol.readStorageSession(index));
  }

  /** Session `handle`'s files, into `files`. */
  readStorageFiles(handle: number): Promise<NodeReply> {
    return this.request(() => this.protocol.readStorageFiles(handle));
  }

  /** INFO, then every session and its files, into `storage` and `sessions`. */
  listStorage(): Promise<NodeReply> {
    return this.request(() => this.protocol.listStorage());
  }

  /** One READ window, into `window`: what a burst can lose does not fail it. */
  readStorageWindow(handle: number, file: number, offset: number, length: number): Promise<NodeReply> {
    return this.request(() => this.protocol.readStorageWindow(handle, file, offset, length));
  }

  /** A session's file of `size` bytes, whole, into `data`; READ_FAILED if it cannot be. */
  readStorageFile(handle: number, file: number, size: number): Promise<NodeReply> {
    return this.request(() => this.protocol.readStorageFile(handle, file, size));
  }

  /** Every session, read whole and checked, laid out in NeuroLynQ's Backup tree under `stamp` (this
   * computer's local time, `yyyy-MM-dd_HH.mm.ss`), into `plan` and `downloaded`. Publish only on
   * COMPLETE; then erase each session in `sessions` (`eraseStorage`, ONE). */
  downloadStorage(stamp: string): Promise<NodeReply> {
    return this.request(() => this.protocol.downloadStorage(stamp));
  }

  /** Removes sessions from the node's directory. */
  eraseStorage(scope: NodeStorageErase, handle: number): Promise<NodeReply> {
    return this.request(() => this.protocol.eraseStorage(scope, handle));
  }

  /** Formats the store and waits, up to 120 s, until it is done, into `storage`; NOT_STORED unless
   * the store is then READY. */
  formatStorage(mode: NodeStorageFormat): Promise<NodeReply> {
    return this.request(() => this.protocol.formatStorage(mode));
  }

  /** Ends the session and the port, once the writes already made have gone (for up to 2 s). */
  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    clearTimeout(this.timer);
    this.fail(new Error("the session was closed"));
    this.apply(this.protocol.linkLost("the session was closed"));
    if (this.ended === null) await within(this.writing, WRITE_MS, "").catch(() => {});
    await this.link.close();
    this.protocol.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private request(call: () => Output): Promise<NodeReply> {
    if (this.ended !== null) return Promise.reject(new Error(this.ended));
    if (this.closed) return Promise.reject(new Error("the session is closed"));
    // The call first: one that throws (an argument the library refuses) has nothing awaiting its
    // result, so the results after it stay with their own calls.
    let out: Output;
    try {
      out = call();
    } catch (e) {
      return Promise.reject(e instanceof Error ? e : new Error(String(e)));
    }
    const reply = new Promise<NodeReply>((resolve, reject) =>
      this.pending.push({
        resolve,
        reject,
        battery: null,
        realTimeClockMs: null,
        infoMem: null,
        settings: null,
        stored: null,
        storage: null,
        sessions: [],
        files: null,
        window: null,
        data: null,
        plan: null,
        downloaded: [],
      }),
    );
    this.apply(out);
    return reply;
  }

  private apply(out: Output): void {
    for (const w of out.writes) {
      this.writing = this.writing
        .then(() =>
          within(this.link.write(w), WRITE_MS, `the port did not take it within ${WRITE_MS / 1000} s`),
        )
        .catch((e: unknown) => this.end(`a write failed: ${e instanceof Error ? e.message : String(e)}`));
    }
    for (const e of out.events) this.onEvent(e);
    if (this.connected && this.protocol.state === State.READY) {
      this.connected.resolve();
      this.connected = null;
    }
    this.schedule();
  }

  private onEvent(e: Event): void {
    // The protocol runs one request at a time, in the order made: the first is the one under way.
    const p = this.pending[0];
    switch (e.type) {
      case EventType.INITIALISED:
        this.identity = e.message;
        break;
      case EventType.BATTERY:
        if (p) p.battery = e.battery;
        break;
      case EventType.REAL_TIME_CLOCK:
        if (p) p.realTimeClockMs = e.realTimeClockMs;
        break;
      case EventType.NODE_INFOMEM:
        if (p) p.infoMem = e.bytes;
        break;
      case EventType.NODE_RADIO_SETTINGS:
        if (p) (p.settings = SpanSettings.of(e)), (p.stored = e.stored);
        break;
      case EventType.NODE_STORAGE_INFO:
        if (p) p.storage = NodeStorageInfo.of(e);
        break;
      case EventType.NODE_STORAGE_SESSION:
        if (p) p.sessions.push({ session: NodeStorageSession.of(e), files: [] });
        break;
      case EventType.NODE_STORAGE_FILES:
        if (p) {
          const files = NodeStorageFile.of(e);
          const last = p.sessions[p.sessions.length - 1];
          if (last && last.session.handle === e.handle && last.files.length === 0) {
            p.sessions[p.sessions.length - 1] = { session: last.session, files };
          }
          p.files = [...files];
        }
        break;
      case EventType.NODE_STORAGE_WINDOW:
        if (p) p.window = { window: NodeStorageWindow.of(e), bytes: e.bytes };
        break;
      case EventType.NODE_STORAGE_PLAN:
        if (p) p.plan = { files: e.files, bytes: e.bytes, root: e.message };
        break;
      case EventType.NODE_STORAGE_DATA:
        if (p) p.data = e.bytes;
        break;
      case EventType.NODE_STORAGE_FILE:
        if (p) p.downloaded.push({ index: e.index, handle: e.handle, file: e.file, path: e.path, bytes: e.bytes });
        break;
    }
    // Nothing is heard of a session once it is closed.
    if (!this.closed) callHost(() => this.handlers.onEvent?.(e, this));
    switch (e.type) {
      case EventType.NODE_RESULT: {
        const done = this.pending.shift();
        done?.resolve({
          result: NodeResult.of(e),
          battery: done.battery,
          realTimeClockMs: done.realTimeClockMs,
          infoMem: done.infoMem,
          settings: done.settings,
          stored: done.stored,
          storage: done.storage,
          sessions: done.sessions,
          files: done.files,
          window: done.window,
          data: done.data,
          plan: done.plan,
          downloaded: done.downloaded,
        });
        break;
      }
      case EventType.ERROR:
      case EventType.LINK_LOST:
        this.end(e.message);
        break;
    }
  }

  private schedule(): void {
    clearTimeout(this.timer);
    if (this.closed) return;
    const deadline = this.protocol.nextDeadline;
    if (deadline === null) return;
    this.timer = setTimeout(() => {
      if (!this.closed) this.apply(this.protocol.tick());
    }, Math.max(0, deadline - monotonicMs()));
  }

  private end(reason: string): void {
    if (this.ended !== null || this.closed) return;
    this.ended = reason;
    this.fail(new Error(reason));
    callHost(() => this.handlers.onEnded?.(reason, this));
    void this.close();
  }

  private fail(error: Error): void {
    this.connected?.reject(error);
    this.connected = null;
    for (const p of this.pending.splice(0)) p.reject(error);
  }
}

/** How long a request waits for the node's reply. */
export { NODE_REPLY_TIMEOUT_MS };
