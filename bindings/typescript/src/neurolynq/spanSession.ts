/**
 * A NeuroLynQ Span on its port, run as bindings/HOST.md's Span link says: the port's bytes to
 * `SpanProtocol.receive`, its writes to the port in order, `tick` at its deadlines (a reply or a
 * node's answer not come, or a sweep over), and the port's loss reported. Each command resolves with
 * its result, as `SmartDockSession`'s do, and with the radio frames that came while it was under
 * way: for a command to every node, the nodes' answers in its sweep.
 *
 *     const span = new SpanSession(lib, new SpanSerialLink(await requestSpanPort()));
 *     await span.start();                                  // the Span's version, then its settings
 *     span.setSweep(SPAN_DEFAULT_WINDOW_TICKS, 2);          // two nodes: an 8 ms sweep
 *     const polled = await span.requestStatus(SPAN_BROADCAST);
 *     for (const f of polled.frames) console.log(f.frame.source, f.frame.monotonicMs - polled.sentMs!);
 *
 * Every radio frame is also an event as it comes (`onEvent`), whether a command is under way or not.
 */

import { callHost } from "../hostHandler.ts";
import type { HostCore } from "../library.ts";
import type { Link } from "../link.ts";
import { SPAN_REPLY_TIMEOUT_MS, SpanProtocol, type SpanTest } from "./span.ts";
import { SpanResult, type SpanSettings, type SpanVersion } from "./types.ts";
import { EventType, State, monotonicMs, nameOf, type Event, type Output } from "../types.ts";

/** A radio frame the Span received: a node's reading, a node's status, or any other frame. */
export type SpanFrameEvent = Extract<
  Event,
  { type: typeof EventType.NODE_DATA | typeof EventType.NODE_STATUS | typeof EventType.RADIO_FRAME }
>;

/** How a command to the Span or to its nodes ended. */
export interface SpanReply {
  /** Its request, its outcome and what was done, or why not. */
  readonly result: SpanResult;
  /** The radio frames received while it was under way, in the order they came, each with the
   * monotonic and wall times of the read that ended it: for a command to every node, the nodes'
   * answers in its sweep; for one to a node, its answer. Empty if none came. */
  readonly frames: readonly SpanFrameEvent[];
  /** When the port took its write, on the monotonic clock (the last write, for a request to the
   * Span sent again): the time a node's slot is measured from. Null if nothing was sent. */
  readonly sentMs: number | null;
}

/** What `onEvent` or `onEnded` throws is reported as an uncaught error, and the session carries on as
 * if it had returned. */
export interface SpanSessionHandlers {
  /** Every event, as it happens: each radio frame (NODE_DATA, NODE_STATUS, RADIO_FRAME) among them,
   * and the Span's restart (POWER_ON_RESET). */
  onEvent?: (event: Event, session: SpanSession) => void;
  /** The session ended without close(): the port went, the port stopped taking writes (the Span is
   * no longer reading it), or the Span was not identified. A command under way or waiting when the
   * port went has resolved first, UNFINISHED; when it stopped taking writes, or after, a call rejects. */
  onEnded?: (reason: string, session: SpanSession) => void;
}

/** How long `start()` waits for the Span to be identified and its settings read: READ VER, then
 * READ SETTINGS, each sent up to four times by the protocol, 2 s apart, so up to 8 s each. */
const CONNECT_MS = 20000;

/** How long the port may take a write: the Span's own reply time. A Span's port takes a frame at
 * once; one that has not after this is no longer being read, as a Span whose firmware has stopped,
 * and a write to it may never end. The session ends then, and `close()` waits no longer for it. */
const WRITE_MS = SPAN_REPLY_TIMEOUT_MS;

/** `promise`, or a rejection with `why` once `ms` have passed. */
function within<T>(promise: Promise<T>, ms: number, why: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(why)), ms);
  });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}

interface Pending {
  readonly resolve: (reply: SpanReply) => void;
  readonly reject: (e: Error) => void;
  readonly frames: SpanFrameEvent[];
  sentMs: number | null;
}

/** A Span on its port, through its own protocol (`SpanProtocol`). */
export class SpanSession {
  readonly link: Link;
  readonly protocol: SpanProtocol;
  /** What connecting said of the Span, e.g. "Span, firmware 2.1.0, channel 19, ...". */
  identity: string | null = null;
  /** The band as the last spectrum scan read it: dBm on each MHz from 2400, null for a point not
   * measured; null before a scan. */
  spectrum: (number | null)[] | null = null;
  private readonly handlers: SpanSessionHandlers;
  private readonly pending: Pending[] = [];
  private connected: { resolve: () => void; reject: (e: Error) => void } | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private writing: Promise<void> = Promise.resolve();
  private ended: string | null = null;
  private started = false;
  private closed = false;

  /** A session over `link`, which `start()` opens. */
  constructor(lib: HostCore, link: Link, handlers: SpanSessionHandlers = {}) {
    this.link = link;
    this.handlers = handlers;
    this.protocol = new SpanProtocol(lib);
  }

  get state(): State {
    return this.protocol.state;
  }

  /** The Span's version (hardware 7, firmware identifier 11); null until a Span has answered. */
  get version(): SpanVersion | null {
    return this.protocol.spanVersion;
  }

  /** The Span's radio settings as last read; null before. */
  get settings(): SpanSettings | null {
    return this.protocol.settings;
  }

  /** Opens the port, then identifies the Span and reads its settings: resolves once READY. Rejects
   * if the port does not open, the protocol fails (another device answered, or none did), or not
   * READY within 20 s; then the port is closed and the session over. */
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
        reject(new Error(`the Span was not identified within ${CONNECT_MS / 1000} s (the protocol is ${nameOf(State, this.state)})`));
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

  /** Reads the Span's radio settings into `settings`. */
  readSettings(): Promise<SpanReply> {
    return this.request(() => this.protocol.readSettings());
  }

  /** Writes the Span's radio settings, which it applies at once and stores, then reads them back
   * into `settings`: NOT_APPLIED if what was read differs. */
  writeSettings(settings: SpanSettings): Promise<SpanReply> {
    return this.request(() => this.protocol.writeSettings(settings));
  }

  /** Scans the band into `spectrum`. */
  spectrumScan(): Promise<SpanReply> {
    return this.request(() => this.protocol.spectrumScan());
  }

  /** Any radio payload, its AM id first, 1 to 116 bytes, to a node or to every node. */
  send(destination: number, payload: Uint8Array): Promise<SpanReply> {
    return this.request(() => this.protocol.send(destination, payload));
  }

  /** GET_DATA: each node addressed answers with its reading, or with its status while it starts
   * sensing. */
  requestData(destination: number): Promise<SpanReply> {
    return this.request(() => this.protocol.requestData(destination));
  }

  /** GET_STATUS: each node addressed answers with its status. */
  requestStatus(destination: number): Promise<SpanReply> {
    return this.request(() => this.protocol.requestStatus(destination));
  }

  /** STARTSTOP, recording `session` (1 to 65535). */
  startRecording(destination: number, session: number): Promise<SpanReply> {
    return this.request(() => this.protocol.startRecording(destination, session));
  }

  /** STARTSTOP, recording stopped; the nodes keep sensing. */
  stopRecording(destination: number): Promise<SpanReply> {
    return this.request(() => this.protocol.stopRecording(destination));
  }

  /** STARTSTOP, sensing, recording and streaming stopped. */
  stopAll(destination: number): Promise<SpanReply> {
    return this.request(() => this.protocol.stopAll(destination));
  }

  /** TEST_COMMAND, `led` sent after SET_LED only. */
  testCommand(destination: number, sub: SpanTest, led = 0): Promise<SpanReply> {
    return this.request(() => this.protocol.testCommand(destination, sub, led));
  }

  /** SYNC: the host's time, to the nodes recording with time sync on. */
  sync(destination: number): Promise<SpanReply> {
    return this.request(() => this.protocol.sync(destination));
  }

  /** The window each node's slot lasts, in ticks of 32768 Hz, and the highest node address: how
   * long a command to every node waits for the nodes' answers. Throws for a value out of range. */
  setSweep(windowTicks: number, highestAddress: number): void {
    this.protocol.setSweep(windowTicks, highestAddress);
  }

  /** Ends the session and the port, once the writes already made have gone (for up to 2 s). Anything
   * still awaited is rejected. */
  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    clearTimeout(this.timer);
    this.fail(new Error("the session was closed"));
    this.apply(this.protocol.linkLost("the session was closed"));
    // Writes made before close() go out first; after the port went, or stopped taking them, none can.
    if (this.ended === null) await within(this.writing, WRITE_MS, "").catch(() => {});
    await this.link.close();
    this.protocol.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private request(call: () => Output): Promise<SpanReply> {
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
    const reply = new Promise<SpanReply>((resolve, reject) =>
      this.pending.push({ resolve, reject, frames: [], sentMs: null }),
    );
    this.apply(out);
    return reply;
  }

  /** One call's output: its writes queued, its events handled, the next tick scheduled. A write
   * belongs to the request under way once the events are handled: the protocol sends a request's
   * writes only while it is the one under way, and the output that ends one request may hold the
   * next one's first write. */
  private apply(out: Output): void {
    const owner: { pending?: Pending } = {};
    for (const w of out.writes) {
      this.writing = this.writing
        .then(() =>
          within(
            this.link.write(w),
            WRITE_MS,
            `the port did not take it within ${WRITE_MS / 1000} s: the Span is not reading its port`,
          ),
        )
        .then(() => {
          if (owner.pending) owner.pending.sentMs = monotonicMs();
        })
        .catch((e: unknown) => this.end(`a write failed: ${e instanceof Error ? e.message : String(e)}`));
    }
    for (const e of out.events) this.onEvent(e);
    if (out.writes.length > 0) owner.pending = this.pending[0];
    if (this.connected && this.protocol.state === State.READY) {
      this.connected.resolve();
      this.connected = null;
    }
    this.schedule();
  }

  private onEvent(e: Event): void {
    switch (e.type) {
      case EventType.INITIALISED:
        this.identity = e.message;
        break;
      case EventType.SPECTRUM:
        this.spectrum = e.spectrum;
        break;
      case EventType.NODE_DATA:
      case EventType.NODE_STATUS:
      case EventType.RADIO_FRAME:
        // The protocol runs one request at a time, in the order made: the first is the one under way.
        this.pending[0]?.frames.push(e);
        break;
      case EventType.SPAN_RESULT: {
        // Before the handler hears of it: a command made there is then the one under way.
        const p = this.pending.shift();
        p?.resolve({ result: SpanResult.of(e), frames: p.frames, sentMs: p.sentMs });
        break;
      }
    }
    // Nothing is heard of a session once it is closed.
    if (!this.closed) callHost(() => this.handlers.onEvent?.(e, this));
    if (e.type === EventType.ERROR || e.type === EventType.LINK_LOST) this.end(e.message);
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

  /** The session cannot go on: every wait fails, and onEnded hears why. */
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
