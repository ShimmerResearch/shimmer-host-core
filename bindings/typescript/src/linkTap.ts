/**
 * A tap on a link's bytes: what a session writes and what the device sends, each chunk with the
 * time it crossed, for a diagnostic view (DEV-1542, bindings/CAPTURE.md). `tapLink` wraps any
 * `Link` (`BleLink`, `SerialLink`, `UsbSerialLink`, `TraceSensor`'s) and changes nothing else: every
 * other member, its own extras included, is the link's. It is off until `tap.enabled = true`, and a
 * callback that throws costs the link nothing.
 *
 *     const link = tapLink(new BleLink(device), { onChunk: (c) => console.log(c.direction, c.bytes) });
 *     link.tap.enabled = true;
 *
 * `RawByteLines` turns chunks into log lines the way a person reads them: lowercase hex, every
 * byte, `TX` or `RX` first; streaming frames counted rather than printed unless asked for, and a
 * cap on lines a second, each with one summary line when it bites. A Shimmer3R at 1024 Hz sends a
 * packet a millisecond, which is a thousand log lines a second.
 */

import type { Link } from "./link.ts";

/** One chunk crossing the link: written by the session (TX) or sent by the device (RX). */
export interface TapChunk {
  readonly direction: "TX" | "RX";
  /** The host's time of day, milliseconds since 1970. */
  readonly atMs: number;
  readonly bytes: Uint8Array;
}

export interface LinkTapControl {
  /** Whether chunks are reported. Off to begin with. */
  enabled: boolean;
  /** Chunks reported and chunks written or read in all, since the link was wrapped. */
  readonly counts: { readonly reported: number; readonly written: number; readonly read: number };
}

/** A link with its tap's controls beside it. */
export type TappedLink<L extends Link = Link> = L & { readonly tap: LinkTapControl };

export interface LinkTapOptions {
  /** Called with each chunk while `tap.enabled`; before the write is made, so that a write that
   * never completes is in the record. */
  onChunk(chunk: TapChunk): void;
  /** Whether it is on to begin with. */
  enabled?: boolean;
}

/** Wraps `link` so that its bytes are reported to `onChunk`. Everything else delegates. */
export function tapLink<L extends Link>(link: L, options: LinkTapOptions): TappedLink<L> {
  const counts = { reported: 0, written: 0, read: 0 };
  const control: LinkTapControl = { enabled: options.enabled ?? false, counts };
  const report = (direction: "TX" | "RX", bytes: Uint8Array): void => {
    if (direction === "TX") counts.written++;
    else counts.read++;
    if (!control.enabled) return;
    counts.reported++;
    try {
      // A copy: a link may reuse its buffer, and the consumer may keep the chunk.
      options.onChunk({ direction, atMs: Date.now(), bytes: bytes.slice() });
    } catch {
      // A diagnostic never breaks the link it reports on.
    }
  };
  const overrides: Record<string | symbol, unknown> = {
    tap: control,
    open: (onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> =>
      link.open((bytes) => {
        report("RX", bytes);
        onBytes(bytes);
      }, onLost),
    write: (bytes: Uint8Array<ArrayBuffer>, withResponse?: boolean): Promise<void> => {
      report("TX", bytes);
      return withResponse === undefined ? link.write(bytes) : link.write(bytes, withResponse);
    },
  };
  const bound = new WeakMap<object, unknown>();
  // A Proxy rather than a forwarding object: a link carries more than the interface (a page reads
  // `device` or `port` off the concrete class), and the prototype stays the link's.
  return new Proxy(link, {
    get(target, prop) {
      if (Object.hasOwn(overrides, prop)) return overrides[prop];
      const value: unknown = Reflect.get(target, prop, target);
      if (typeof value !== "function") return value;
      if (!bound.has(value)) bound.set(value, value.bind(target));
      return bound.get(value);
    },
    has: (target, prop) => Object.hasOwn(overrides, prop) || Reflect.has(target, prop),
  }) as TappedLink<L>;
}

/** Lowercase hex, space separated, every byte (or `max`, ending `… +N of M`). */
export function formatHexLine(bytes: Uint8Array, max = Infinity): string {
  const n = Math.min(bytes.length, max);
  let out = "";
  for (let i = 0; i < n; i++) out += (i ? " " : "") + bytes[i]!.toString(16).padStart(2, "0");
  if (bytes.length > n) out += ` … +${bytes.length - n} of ${bytes.length}`;
  return out;
}

export interface RawByteLinesOptions {
  /** Print streaming frames too. Default: count them. */
  includeDataPackets?: boolean;
  /** Lines a second before the rest are counted. Default 100. */
  maxLinesPerSecond?: number;
  /** The first byte of a streaming frame. Default 0x00, LogAndStream's data packet. */
  dataPacketOpcode?: number;
}

/** The log lines for chunks, with the rules above. `add` gives the lines for one chunk (none, if it
 * is held back); `flush` the summaries of what a window held back. Driven by the chunks' own times,
 * so that an idle link needs no timer. */
export class RawByteLines {
  includeDataPackets: boolean;
  private readonly maxLines: number;
  private readonly dataOpcode: number;
  private windowStart = 0;
  private printed = 0;
  private data = 0;
  private readonly capped = { TX: 0, RX: 0 };

  constructor(options: RawByteLinesOptions = {}) {
    this.includeDataPackets = options.includeDataPackets ?? false;
    this.maxLines = options.maxLinesPerSecond ?? 100;
    this.dataOpcode = options.dataPacketOpcode ?? 0x00;
  }

  add(chunk: TapChunk): string[] {
    const lines: string[] = [];
    if (!this.windowStart) this.windowStart = chunk.atMs;
    else if (chunk.atMs - this.windowStart >= 1000) {
      lines.push(...this.flush());
      this.windowStart = chunk.atMs;
    }
    if (!this.includeDataPackets && chunk.direction === "RX" && chunk.bytes.length > 0 && chunk.bytes[0] === this.dataOpcode) {
      this.data++;
      return lines;
    }
    if (this.printed >= this.maxLines) {
      this.capped[chunk.direction]++;
      return lines;
    }
    this.printed++;
    lines.push(`${chunk.direction} ${formatHexLine(chunk.bytes)}`);
    return lines;
  }

  /** What the open window held back, as lines, and a fresh window. */
  flush(): string[] {
    const lines: string[] = [];
    if (this.data) {
      lines.push(`RX - ${this.data} data packet${this.data === 1 ? "" : "s"} not shown (tick "include data packets" to see them)`);
      this.data = 0;
    }
    for (const dir of ["TX", "RX"] as const) {
      const n = this.capped[dir];
      if (!n) continue;
      lines.push(`${dir} - raw byte logging capped: ${n} more chunk${n === 1 ? "" : "s"} in the last second ${n === 1 ? "is" : "are"} not shown`);
      this.capped[dir] = 0;
    }
    this.printed = 0;
    this.windowStart = 0;
    return lines;
  }
}
