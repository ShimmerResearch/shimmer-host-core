/**
 * A Shimmer or a Verisense that answers from conformance traces (conformance/traces): for trying a
 * host, a page or a test with no hardware on the desk.
 *
 * A trace records a real device's side of a session: after each write the protocol made, the
 * bytes the device sent back, with their times. TraceSensor is a `Link` that does the same: when
 * the host writes, it finds that write in the traces and sends back what the device sent after
 * it, at the pace it was sent. A write made more than once is answered as the first trace that
 * recorded it answered it each time, in turn, the last answer again after that. A write it has no
 * record of goes unanswered, as a real device would leave a command it did not understand.
 *
 *     const sensor = new TraceSensor([await (await fetch("traces/shimmer3r_session.trace")).text()]);
 *     const session = new ShimmerSession(lib, sensor);
 *     await session.start();          // opens it at once: it has nothing to connect to
 *
 * It is not a simulation. It answers what was recorded: the shimmer3r_session trace gives the
 * whole handshake, then about 12 s of stream after a start, from a real Shimmer3R (GSR+, LogAndStream
 * v1.01.016, 51.2 Hz). Pass more traces for more answers. A STOP it has no record of is answered
 * with the ACK a Shimmer3R sends under the 1-byte link CRC the recorded handshake asks for. A
 * stream is sent cut to whole packets, so that a STOP after all of it is acknowledged too.
 *
 * Given dock traces (`dock_capture_view`), it is a sensor on a USB port that answers the dock
 * protocol (bindings/HOST.md, the USB link) the same way: a frame it has no exact record of (a clock
 * set, a configuration chunk the host edited) is answered as the first recorded frame of the same
 * command, length, component and property.
 *
 * Given smart dock traces (`smart_dock_capture_view`), it is a base's command port, answering each
 * ASCII command (SDV$, SDQ$, SDP,NN$, ...) as the recorded base answered it. A base's commands are
 * recorded exactly, so one it has no record of (a slot not selected in the recording) goes
 * unanswered.
 *
 * Given Verisense session traces (`verisense_session_*`, and `library-traces/`' for the requests
 * the C ABI does not carry yet), it is a Verisense on BLE: each request answered as the recorded
 * Verisense answered it, and a request it has no exact record of (a clock set, an operational
 * configuration the host edited) as the first recorded request of the same header, or for a debug
 * command, the same header and debug mode. A stream's start is answered with its ACK and the
 * recorded stream, cut to whole messages; a stop ends it after the message in flight.
 *
 * Its test hooks (`RecordedSensorHooks`, bindings/HOST.md) hold the answers to a request until
 * released, answer the next request of a kind with a given reply, such as a NACK, and drop the
 * link, whatever the protocol.
 */

import type { Link, UpdateChannel } from "./link.ts";
import type { UpdateService } from "./if820Update.ts";

interface Reply {
  readonly bytes: Uint8Array<ArrayBuffer>;
  /** After the write, on the trace's clock. */
  readonly afterMs: number;
}

interface Exchange {
  readonly write: string;
  readonly replies: Reply[];
}

const unhex = (text: string): Uint8Array<ArrayBuffer> => {
  const out = new Uint8Array(text.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(text.slice(2 * i, 2 * i + 2), 16);
  return out;
};
const hex = (bytes: Uint8Array): string => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

const START_STREAMING = 0x07;
const STOP_STREAMING = 0x20;
const ACK = 0xff;
const DATA_PACKET = 0x00;
/** ACK, then the low byte of its CRC-16: the Shimmer3R's reply to a STOP under a 1-byte link CRC. */
const STOP_REPLY = "fff4";
const STOP = STOP_STREAMING.toString(16);
/** A dock frame starts with `$`; its command, length, component and property follow. */
const DOCK_FRAME = "24";

/** A Verisense session trace's first line. */
const VERISENSE_SESSION_TRACE = "shimmer-logandstream-verisense-session-trace";
/** A Verisense session trace's calls that carry no time. */
const UNTIMED_VERISENSE_CALLS = new Set(["new", "retry", "retrybegin", "retrycancel", "retryfailed"]);
/** A Verisense's stream started and stopped: WRITE of STREAMING, 1 and 2. */
const VERISENSE_STREAM_START = "2a010001";
const VERISENSE_STREAM_STOP = "2a010002";

/** What a write is answered by when no recording holds it exactly: its opcode, or for a dock frame
 * its first five bytes. */
function kindOf(write: string): string {
  return write.startsWith(DOCK_FRAME) && write.length >= 10 ? write.slice(0, 10) : write.slice(0, 2);
}

/** A Verisense request's kind: its header, and for a debug command (property 9, FW_DEBUG) its debug
 * mode, the payload's first byte after the two of its length. */
function verisenseKindOf(write: string): string {
  return write[1] === "9" && write.length >= 8 ? write.slice(0, 2) + write.slice(6, 8) : write.slice(0, 2);
}

function isVerisenseTrace(trace: string): boolean {
  return trace.startsWith(VERISENSE_SESSION_TRACE);
}

/** Every write in a trace, with what the device sent after it until the next write. A protocol
 * trace has `write <bytes>` and `call receive <monotonic> <wall> <bytes>`; a Verisense session
 * trace `write <with response> <bytes>` and `call receive <monotonic> <bytes>`, and a session made
 * afresh at each `call new`. */
function exchangesOf(trace: string): Exchange[] {
  const verisense = isVerisenseTrace(trace);
  const exchanges: Exchange[] = [];
  let current: { write: string; replies: Reply[]; atMs: number } | null = null;
  let callMs = 0;
  for (const line of trace.split("\n")) {
    const fields = line.replace(/\r$/, "").split("\t");
    if (fields[0] === "call") {
      if (verisense && fields[1] === "new") current = null;
      if (verisense && UNTIMED_VERISENSE_CALLS.has(fields[1]!)) continue;
      callMs = Number(fields[2]);
      const received = verisense ? fields[3] : fields[4];
      if (fields[1] === "receive" && current && received) {
        current.replies.push({ bytes: unhex(received), afterMs: callMs - current.atMs });
      }
    } else if (fields[0] === "write") {
      const write = verisense ? fields[2] : fields[1];
      if (write) {
        current = { write, replies: [], atMs: callMs };
        exchanges.push(current);
      }
    }
  }
  return exchanges;
}

/** The replies' bytes, joined. */
function joined(replies: Reply[]): Uint8Array {
  const data = new Uint8Array(replies.reduce((n, r) => n + r.bytes.length, 0));
  let at = 0;
  for (const r of replies) {
    data.set(r.bytes, at);
    at += r.bytes.length;
  }
  return data;
}

/**
 * The length on the wire of the data packets that follow a start: the period at which they begin
 * with DATA_PACKET. The recording's chunks are the link's, and do not line up with packets.
 */
function packetLength(replies: Reply[]): number | null {
  const lead = replies[0]?.bytes[0] === ACK ? 1 : 0;
  const data = joined(replies.slice(lead));
  for (let length = 4; length <= 256; length++) {
    const packets = Math.floor(data.length / length);
    if (packets < 20) break;
    let aligned = true;
    for (let k = 0; k < Math.min(packets, 200) && aligned; k++) aligned = data[k * length] === DATA_PACKET;
    if (aligned) return length;
  }
  return null;
}

/** Where each whole Verisense message in the replies ends, as byte counts from their start: a
 * message is its header, its length (2 bytes, LSB first) and that many bytes. */
function verisenseMessageEnds(replies: Reply[]): number[] {
  const data = joined(replies);
  const ends: number[] = [];
  let at = 0;
  while (at + 3 <= data.length) {
    const end = at + 3 + (data[at + 1]! | (data[at + 2]! << 8));
    if (end > data.length) break;
    ends.push(end);
    at = end;
  }
  return ends;
}

/** Replies cut to their first `keep` bytes after `lead` replies. */
function cutTo(replies: Reply[], lead: number, keep: number): Reply[] {
  let excess = replies.slice(lead).reduce((n, r) => n + r.bytes.length, 0) - keep;
  const out = replies.slice();
  while (excess > 0 && out.length > lead) {
    const last = out.pop()!;
    if (last.bytes.length > excess) out.push({ ...last, bytes: last.bytes.slice(0, last.bytes.length - excess) });
    excess -= Math.min(excess, last.bytes.length);
  }
  return out;
}

/**
 * A stream's replies cut to a whole number of packets. A recording ends where it was cut, usually
 * inside a packet; a STOP sent once all of it has gone would have its ACK taken for the rest of
 * that packet, and the stop would never be acknowledged.
 */
function wholePackets(replies: Reply[], lead: number, packetBytes: number | null): Reply[] {
  if (!packetBytes) return replies;
  const total = replies.slice(lead).reduce((n, r) => n + r.bytes.length, 0);
  return cutTo(replies, lead, total - (total % packetBytes));
}

/** A start's stream, while its replies are being sent. */
interface Stream {
  readonly replies: Reply[];
  /** The leading ACK, which is not stream data. */
  readonly lead: number;
  /** How many bytes are left of the packet, or message, in flight once `sent` stream bytes have
   * gone. */
  readonly leftOf: (sent: number) => number;
  /** The next reply not yet sent. */
  next: number;
  /** Stream bytes sent so far. */
  sent: number;
}

/** Which writes a hook acts on: a byte, the write's first (a LogAndStream opcode, a Verisense
 * request's header), or the bytes it starts with. */
export type WriteMatch = number | ArrayLike<number>;

function matches(match: WriteMatch, bytes: Uint8Array): boolean {
  if (typeof match === "number") return bytes[0] === match;
  if (bytes.length < match.length) return false;
  for (let i = 0; i < match.length; i++) if (bytes[i] !== match[i]) return false;
  return true;
}

/** The writes a `holdReplies` holds. */
export interface HeldReplies {
  /** How many writes are held, not yet answered. */
  readonly held: number;
  /** Answers each held write, in order, as if it had just been made, on a link still open, and
   * holds no more. */
  release(): void;
}

/**
 * The recorded sensor's test hooks (bindings/HOST.md), for any protocol it answers. Shared by every
 * TraceSensor made with them (`TraceSensorOptions.hooks`), so that a page which makes a sensor for
 * each connection keeps them across its reconnects: a hold set before a connection holds that
 * connection's writes, and `drop` drops whichever is open.
 */
export class RecordedSensorHooks {
  private readonly holds: { match: WriteMatch; queue: { sensor: TraceSensor; bytes: Uint8Array<ArrayBuffer> }[] }[] = [];
  private readonly failures: { match: WriteMatch; reply: Uint8Array<ArrayBuffer> }[] = [];
  private open: TraceSensor | null = null;

  /** Holds the answers to every write matching `match` from now until released: the write is
   * taken, and answered only on `release()`. */
  holdReplies(match: WriteMatch): HeldReplies {
    const hold = { match, queue: [] as { sensor: TraceSensor; bytes: Uint8Array<ArrayBuffer> }[] };
    this.holds.push(hold);
    return {
      get held() {
        return hold.queue.length;
      },
      release: () => {
        const at = this.holds.indexOf(hold);
        if (at >= 0) this.holds.splice(at, 1);
        for (const { sensor, bytes } of hold.queue.splice(0)) sensor.answerLater(bytes);
      },
    };
  }

  /** Answers the next write matching `match` with `reply` instead of its recording, which is left
   * for the write after it: a NACK, a reply cut short, another property's. Once. */
  failNext(match: WriteMatch, reply: ArrayLike<number>): void {
    this.failures.push({ match, reply: Uint8Array.from(reply) });
  }

  /** Drops the open sensor's link, as a device going out of range would; false if none is open. */
  drop(reason = "the link dropped"): boolean {
    const open = this.open;
    if (!open) return false;
    open.drop(reason);
    return true;
  }

  /** @internal Whether a hold took the write. */
  hold(sensor: TraceSensor, bytes: Uint8Array<ArrayBuffer>): boolean {
    const hold = this.holds.find((h) => matches(h.match, bytes));
    if (!hold) return false;
    hold.queue.push({ sensor, bytes: bytes.slice() });
    return true;
  }

  /** @internal The reply a failure gives the write, taken. */
  failure(bytes: Uint8Array): Uint8Array<ArrayBuffer> | null {
    const at = this.failures.findIndex((f) => matches(f.match, bytes));
    if (at < 0) return null;
    return this.failures.splice(at, 1)[0]!.reply;
  }

  /** @internal */
  opened(sensor: TraceSensor): void {
    this.open = sensor;
  }

  /** @internal */
  ended(sensor: TraceSensor): void {
    if (this.open === sensor) this.open = null;
  }
}

export interface TraceSensorOptions {
  /** The device's name, for showing. */
  name?: string;
  /** The least time before a reply, so that none arrives inside the write that asked for it. */
  minReplyMs?: number;
  /** Test hooks shared with other sensors; its own otherwise. */
  hooks?: RecordedSensorHooks;
}

export class TraceSensor implements Link {
  readonly name: string;
  readonly description = "Recorded";
  /** Every write the host made, in order. */
  readonly writes: Uint8Array[] = [];
  /** Its test hooks: `holdReplies`, `failNext` and `drop` are theirs. */
  readonly hooks: RecordedSensorHooks;
  /** It answers a Verisense's requests: it was given Verisense session traces. */
  readonly verisense: boolean;

  private onBytes: ((bytes: Uint8Array) => void) | null = null;
  private onLost: ((reason: string) => void) | null = null;
  private readonly byWrite = new Map<string, Exchange[]>();
  private readonly byKind = new Map<string, Exchange[]>();
  /** How many times each write (by its hex, or by its kind) has been answered. */
  private readonly answered = new Map<string, number>();
  private readonly minReplyMs: number;
  private timers = new Set<ReturnType<typeof setTimeout>>();
  private stream: Stream | null = null;
  private closed = false;

  /** @param traces the text of each trace, the first taking precedence where two record a write */
  constructor(traces: string[], options: TraceSensorOptions = {}) {
    this.verisense = traces.some(isVerisenseTrace);
    this.name = options.name ?? (this.verisense ? "Verisense (recorded)" : "Shimmer3R (recorded)");
    this.minReplyMs = options.minReplyMs ?? 2;
    this.hooks = options.hooks ?? new RecordedSensorHooks();
    for (const trace of traces) {
      const own = new Map<string, Exchange[]>();
      const ownByKind = new Map<string, Exchange[]>();
      for (const e of exchangesOf(trace)) {
        own.set(e.write, [...(own.get(e.write) ?? []), e]);
        const kind = this.kindOf(e.write);
        ownByKind.set(kind, [...(ownByKind.get(kind) ?? []), e]);
      }
      for (const [write, answers] of own) if (!this.byWrite.has(write)) this.byWrite.set(write, answers);
      for (const [kind, answers] of ownByKind) if (!this.byKind.has(kind)) this.byKind.set(kind, answers);
    }
    if (!this.verisense && !this.byKind.has(kindOf(STOP))) {
      const stop = { write: STOP, replies: [{ bytes: unhex(STOP_REPLY), afterMs: 10 }] };
      this.byKind.set(kindOf(STOP), [stop]);
    }
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.onBytes) throw new Error("a link is opened once");
    if (this.closed) throw new Error("the link is closed");
    this.onBytes = onBytes;
    this.onLost = onLost;
    this.hooks.opened(this);
  }

  async write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (this.closed) throw new Error("the link is closed");
    this.writes.push(bytes.slice());
    if (this.hooks.hold(this, bytes)) return;
    const failed = this.hooks.failure(bytes);
    if (failed) {
      this.send(failed, 0);
      return;
    }
    this.answer(bytes);
  }

  /** Answers the hooks' held write, as if it had just been made, unless the link has ended. */
  answerLater(bytes: Uint8Array<ArrayBuffer>): void {
    if (!this.closed) this.answer(bytes);
  }

  /** Holds the answers to the writes matching `match` until released (`RecordedSensorHooks`). */
  holdReplies(match: WriteMatch): HeldReplies {
    return this.hooks.holdReplies(match);
  }

  /** Answers the next write matching `match` with `reply` (`RecordedSensorHooks`). */
  failNext(match: WriteMatch, reply: ArrayLike<number>): void {
    this.hooks.failNext(match, reply);
  }

  private kindOf(write: string): string {
    return this.verisense ? verisenseKindOf(write) : kindOf(write);
  }

  private isStart(written: string): boolean {
    return this.verisense ? written === VERISENSE_STREAM_START : written.startsWith(START_STREAMING.toString(16).padStart(2, "0"));
  }

  private isStop(written: string): boolean {
    return this.verisense ? written === VERISENSE_STREAM_STOP : written.startsWith(STOP);
  }

  private answer(bytes: Uint8Array<ArrayBuffer>): void {
    // A write with the time in it (SET_RWC, a dock's RTC_CFG_TIME, a Verisense's clock set) never
    // matches a recording exactly: then its kind does.
    const written = hex(bytes);
    const kind = this.kindOf(written);
    const exchange = this.next(this.byWrite.get(written), written) ?? this.next(this.byKind.get(kind), `kind ${kind}`);
    // A stop ends the stream being sent, after the packet or message in flight, as the firmware
    // does: one cut short would swallow the stop's ACK.
    const tail = this.isStop(written) ? this.endStream() : null;
    if (tail) this.send(tail, 0);
    if (!exchange) return;
    let stream: Stream | null = null;
    let replies = exchange.replies;
    if (this.isStart(written)) {
      if (this.verisense) {
        const ends = verisenseMessageEnds(replies);
        replies = cutTo(replies, 0, ends[ends.length - 1] ?? 0);
        const leftOf = (sent: number) => (ends.find((e) => e >= sent) ?? sent) - sent;
        stream = { replies, lead: 0, leftOf, next: 0, sent: 0 };
      } else {
        const lead = replies[0]?.bytes[0] === ACK ? 1 : 0;
        const packetBytes = packetLength(replies);
        replies = wholePackets(replies, lead, packetBytes);
        const leftOf = (sent: number) => (packetBytes ? (packetBytes - (sent % packetBytes)) % packetBytes : 0);
        stream = { replies, lead, leftOf, next: 0, sent: 0 };
      }
      this.stream = stream;
    }
    replies.forEach((reply, i) => {
      this.send(reply.bytes, reply.afterMs + (tail ? 1 : 0), () => {
        if (stream && this.stream === stream) {
          stream.next = i + 1;
          if (i >= stream.lead) stream.sent += reply.bytes.length;
        }
      });
    });
  }

  /** The next of a write's recorded answers, in turn, the last again after that. */
  private next(answers: Exchange[] | undefined, key: string): Exchange | undefined {
    if (!answers?.length) return undefined;
    const n = this.answered.get(key) ?? 0;
    this.answered.set(key, n + 1);
    return answers[Math.min(n, answers.length - 1)];
  }

  private send(bytes: Uint8Array, afterMs: number, then?: () => void): void {
    const timer = setTimeout(() => {
      this.timers.delete(timer);
      if (this.closed) return;
      then?.();
      this.onBytes?.(bytes.slice());
    }, Math.max(this.minReplyMs, afterMs));
    this.timers.add(timer);
  }

  /** Stops the stream being sent; returns what is left of the packet or message in flight. */
  private endStream(): Uint8Array | null {
    const s = this.stream;
    this.stream = null;
    this.cancelReplies();
    if (!s) return null;
    let remaining = s.leftOf(s.sent);
    const tail: number[] = [];
    for (let i = s.next; i < s.replies.length && remaining > 0; i++) {
      const b = s.replies[i]!.bytes.subarray(0, remaining);
      tail.push(...b);
      remaining -= b.length;
    }
    return tail.length ? new Uint8Array(tail) : null;
  }

  async close(): Promise<void> {
    this.closed = true;
    this.cancelReplies();
    this.hooks.ended(this);
  }

  /** A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
   * any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
   * which drops the link. */
  moduleUpdate(): UpdateChannel {
    return new RecordedUpdateChannel(this);
  }

  /** The link drops, as a device going out of range would. */
  drop(reason = "the link dropped"): void {
    if (this.closed) return;
    this.closed = true;
    this.cancelReplies();
    this.hooks.ended(this);
    this.onLost?.(reason);
  }

  private cancelReplies(): void {
    for (const t of this.timers) clearTimeout(t);
    this.timers.clear();
  }
}

/** CRC-32/IEEE, which VERIFY carries. */
function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const b of bytes) {
    crc ^= b;
    for (let k = 0; k < 8; k++) crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/** The recorded sensor's update channel: a healthy module, answering after a few milliseconds. */
class RecordedUpdateChannel implements UpdateChannel {
  private readonly sensor: TraceSensor;
  private onStatus: ((status: number) => void) | null = null;
  private received: number[] = [];
  private size = 0;
  private closed = false;

  constructor(sensor: TraceSensor) {
    this.sensor = sensor;
  }

  open(onStatus: (status: number) => void): Promise<UpdateService> {
    this.onStatus = onStatus;
    return this.after(30, () => "plain" as const);
  }

  reconnect(): Promise<UpdateService> {
    return this.after(30, () => "plain" as const);
  }

  write(toData: boolean, bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (toData) {
      this.received.push(...bytes);
      return this.after(5, () => undefined);
    }
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const command = bytes[0];
    let status: number | null = 0;
    if (command === 2) {
      this.size = view.getUint32(1, true);
      this.received = [];
    } else if (command === 3) {
      const image = Uint8Array.from(this.received);
      status = image.length === this.size && crc32(image) === view.getUint32(1, true) ? 0 : 3;
    } else if (command === 7) {
      status = null;
    }
    return this.after(5, () => {
      if (status === null) return;
      setTimeout(() => {
        if (this.closed && command !== 3) return;
        this.onStatus?.(status);
        // The module restarts on its new image, dropping the link.
        if (command === 3 && status === 0) setTimeout(() => this.sensor.drop("the Bluetooth module restarted on its new firmware"), 50);
      }, 10);
    });
  }

  drop(): void {
    this.sensor.drop("the link was dropped for the Bluetooth module's update");
  }

  async close(): Promise<void> {
    this.closed = true;
  }

  private after<T>(ms: number, value: () => T): Promise<T> {
    return new Promise((resolve) => setTimeout(() => resolve(value()), ms));
  }
}
