/** A Verisense's firmware update, the buttonless entry into its bootloader, and the attempts a host
 * makes, run by the shimmer-host-core library through its C ABI. */

import { check, type Core, type Handle } from "../core.ts";
import type { HostCore } from "../library.ts";

/** The gap a BLE host leaves between an object's packet writes, by default. */
export const VERISENSE_DFU_BLE_PACKET_GAP_MS = 10;
/** The attempts a host makes, the first included, by default; and how long between them. */
export const VERISENSE_DFU_ATTEMPTS = 3;
export const VERISENSE_DFU_RETRY_DELAY_MS = 2000;

/** Where a write goes: the bootloader's USB port; its control point (with response); its packet
 * characteristic (without); or the application's buttonless DFU characteristic (with response). */
export type VerisenseDfuChannel = "serial" | "controlPoint" | "packet" | "buttonless";

/** How an attempt ended. One not complete is a result, not a failure: its message says why. */
export interface VerisenseDfuOutcome {
  /** The bootloader executed the image's last object (it now checks and activates it, and drops the
   * link); or, for the buttonless entry, the unit is rebooting into its bootloader. */
  readonly complete: boolean;
  /** The host stopped it. */
  readonly cancelled: boolean;
  /** Worth another attempt (`VerisenseDfuAttempts`): the link's trouble, not the bootloader's
   * refusal or a package it cannot take. */
  readonly transient: boolean;
  readonly message: string;
  /** The bootloader's result code, when it refused a request. */
  readonly result: number | null;
  /** Its extended error, when the result was 0x0B. */
  readonly extendedError: number | null;
  /** The image's bytes the bootloader has executed. */
  readonly firmwareBytes: number;
}

/** What the link is to do, or to say, in order. */
export type VerisenseDfuStep =
  /** Make the write, then report it with `written(id, ...)`; one at a time. */
  | {
      readonly kind: "write";
      readonly id: number;
      readonly channel: VerisenseDfuChannel;
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | { readonly kind: "progress"; readonly object: "init" | "firmware"; readonly sent: number; readonly total: number }
  /** For the person watching. */
  | { readonly kind: "status"; readonly text: string }
  /** Protocol detail (an object sent again, a frame ignored): not for the person watching. */
  | { readonly kind: "log"; readonly text: string }
  | { readonly kind: "finished"; readonly outcome: VerisenseDfuOutcome };

/** The link an attempt runs over: the v3 bootloader's USB port, or the bootloader's BLE service,
 * `writeSize` bytes a packet write (the ATT MTU less 3), `packetGapMs` apart. */
export type VerisenseDfuTransport =
  | { readonly kind: "serial" }
  | { readonly kind: "ble"; readonly writeSize: number; readonly packetGapMs?: number };

/** An attempt's package and settings (`VerisenseDfu`'s constructor). */
export interface VerisenseDfuOptions {
  readonly transport: VerisenseDfuTransport;
  /** The package's init packet and image: application-only, or the attempt finishes at its start. */
  readonly init: Uint8Array;
  readonly image: Uint8Array;
  /** The PING's id over USB, a byte (0 by default). */
  readonly pingId?: number;
  /** How often an object is sent before its CRC's failing ends the attempt (3 by default). */
  readonly objectAttempts?: number;
  /** How long a request may go unanswered (15000 ms by default). */
  readonly requestTimeoutMs?: number;
}

const STEP_WRITE = 1;
const STEP_PROGRESS = 2;
const STEP_STATUS = 3;
const STEP_LOG = 4;
const STEP_FINISHED = 5;
const CHANNELS: readonly VerisenseDfuChannel[] = ["serial", "controlPoint", "packet", "buttonless"];

/**
 * One attempt at updating a Verisense's firmware (Nordic's Secure DFU against its bootloader), or
 * the buttonless entry into the bootloader over BLE, as the library runs it: fed what the link
 * reports, it returns the steps the link is to take. No I/O and no timers of its own: the host
 * ticks it at `nextDeadline`. Only an application-only package is sent; one carrying a SoftDevice or
 * a bootloader finishes at its start, nothing sent. Made by its constructor, or
 * `VerisenseDfu.buttonlessEntry`. Close it when done.
 */
export class VerisenseDfu {
  private readonly core: Core;
  private d: Handle;

  /** The buttonless entry into a Verisense's bootloader over BLE, run as an update's attempt is.
   * Close it when done. */
  static buttonlessEntry(lib: HostCore): VerisenseDfu {
    return new VerisenseDfu(lib, null);
  }

  /** One attempt at updating a Verisense's firmware with an application-only package, over the
   * bootloader's USB port or its BLE service; with `options` null, the buttonless entry into its
   * bootloader over BLE (`VerisenseDfu.buttonlessEntry`). Close it when done. */
  constructor(lib: HostCore, options: VerisenseDfuOptions | null) {
    const core = lib.core;
    this.core = core;
    if (options === null) {
      this.d = core.verisenseDfuNewButtonless();
      return;
    }
    const t = options.transport;
    const whole = (n: number, what: string): number => {
      if (!Number.isInteger(n) || n < 0) throw new RangeError(`${what} of ${n} is not a whole positive number`);
      return n;
    };
    const ping = whole(options.pingId ?? 0, "a PING id");
    if (ping > 255) throw new RangeError(`a PING id of ${ping} is not a byte`);
    this.d = core.verisenseDfuNew(
      t.kind === "serial" ? 0 : 1,
      t.kind === "ble" ? whole(t.writeSize, "a write size") : 0,
      t.kind === "ble" ? whole(t.packetGapMs ?? VERISENSE_DFU_BLE_PACKET_GAP_MS, "a packet gap") : 0,
      options.init,
      options.image,
      ping,
      whole(options.objectAttempts ?? 0, "object attempts"),
      whole(options.requestTimeoutMs ?? 0, "a request timeout"),
    );
    if (!this.d) throw new Error("the shimmer-host-core library could not make the update");
  }

  /** The link is open: the attempt starts. */
  start(monotonicMs: number): VerisenseDfuStep[] {
    return this.call(this.core.verisenseDfuStart(this.handle(), monotonicMs));
  }

  /** Bytes from the link: over USB, the port's in any pieces; over BLE, one notification. */
  received(data: Uint8Array, monotonicMs: number): VerisenseDfuStep[] {
    return this.call(this.core.verisenseDfuReceived(this.handle(), data, monotonicMs));
  }

  /** The write `id` was made, or failed. */
  written(id: number, ok: boolean, monotonicMs: number): VerisenseDfuStep[] {
    return this.call(this.core.verisenseDfuWritten(this.handle(), id, ok ? 1 : 0, monotonicMs));
  }

  /** The link went, not at the update's asking. */
  linkLost(monotonicMs: number): VerisenseDfuStep[] {
    return this.call(this.core.verisenseDfuLinkLost(this.handle(), monotonicMs));
  }

  /** Stops the attempt; the bootloader keeps what it has executed. Nothing for a buttonless entry. */
  cancel(monotonicMs: number): VerisenseDfuStep[] {
    return this.call(this.core.verisenseDfuCancel(this.handle(), monotonicMs));
  }

  /** The deadline has come. */
  tick(monotonicMs: number): VerisenseDfuStep[] {
    return this.call(this.core.verisenseDfuTick(this.handle(), monotonicMs));
  }

  /** When to `tick`, on the monotonic clock; null for no deadline. */
  get nextDeadline(): number | null {
    const d = this.core.verisenseDfuNextDeadline(this.handle());
    return d < 0 ? null : d;
  }

  /** The most bytes in one write of an object's data: over BLE the transport's; over USB, once the
   * bootloader has given its MTU, what a frame of it holds. 0 before, and for a buttonless entry. */
  get writeSize(): number {
    return this.core.verisenseDfuWriteSize(this.handle());
  }

  /** Frees the core's update. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.d) {
      this.core.verisenseDfuFree(this.d);
      this.d = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  private handle(): Handle {
    if (!this.d) throw new Error("this VerisenseDfu is closed");
    return this.d;
  }

  private call(code: number): VerisenseDfuStep[] {
    check(code, "VerisenseDfu");
    const core = this.core;
    const d = this.d;
    const steps: VerisenseDfuStep[] = [];
    for (let kind = core.verisenseDfuNextStep(d); kind !== 0; kind = core.verisenseDfuNextStep(d)) {
      const values = core.verisenseDfuStepValues(d);
      const v = (i: number): number => values[i] ?? NaN;
      const text = (): string => core.verisenseDfuStepText(d) ?? "";
      if (kind === STEP_WRITE) {
        const bytes = core.verisenseDfuStepBytes(d) ?? new Uint8Array(0);
        steps.push({ kind: "write", id: v(0), channel: CHANNELS[v(1)]!, bytes });
      } else if (kind === STEP_PROGRESS) {
        steps.push({ kind: "progress", object: v(0) === 0 ? "init" : "firmware", sent: v(1), total: v(2) });
      } else if (kind === STEP_STATUS) steps.push({ kind: "status", text: text() });
      else if (kind === STEP_LOG) steps.push({ kind: "log", text: text() });
      else if (kind === STEP_FINISHED) {
        steps.push({
          kind: "finished",
          outcome: {
            complete: v(0) === 1,
            cancelled: v(1) === 1,
            transient: v(2) === 1,
            result: v(3) < 0 ? null : v(3),
            extendedError: v(4) < 0 ? null : v(4),
            firmwareBytes: v(5),
            message: text(),
          },
        });
      } else {
        throw new Error(`unknown DFU step ${kind} from the shimmer-host-core library`);
      }
    }
    return steps;
  }
}

/** Another attempt to make: which, after how long, and what a person watching is told. */
export interface VerisenseDfuRetry {
  readonly attempt: number;
  readonly delayMs: number;
  readonly status: string;
}

/**
 * Whether to make another attempt at entering DFU mode ("enterDfuMode": the host drops the link and
 * connects again first) or at the transfer ("transfer": it connects to the bootloader again, which
 * goes on from what it still holds), after one ends: only when it was worth one, and only `total` times in all,
 * the first included. Close it when done.
 */
export class VerisenseDfuAttempts {
  private readonly core: Core;
  private a: Handle;

  /** The attempts a host makes at entering DFU mode or at the transfer, `total` in all. Close it
   * when done. */
  constructor(lib: HostCore, stage: "enterDfuMode" | "transfer", total = VERISENSE_DFU_ATTEMPTS) {
    const core = lib.core;
    if (!Number.isInteger(total) || total < 0) throw new RangeError(`${total} attempts is not a whole number`);
    this.core = core;
    this.a = core.verisenseDfuAttemptsNew(stage === "enterDfuMode" ? 0 : 1, total);
  }

  /** The attempts in all, the first included (at least 1). */
  get total(): number {
    return this.core.verisenseDfuAttemptsTotal(this.handle());
  }

  /** The attempt being made: 1 at first. */
  get attempt(): number {
    return this.core.verisenseDfuAttemptsAttempt(this.handle());
  }

  /** The attempt just made ended so (its "finished" step): another to make, or null. */
  failed(outcome: Pick<VerisenseDfuOutcome, "complete" | "cancelled" | "transient">): VerisenseDfuRetry | null {
    const a = this.handle();
    const attempt = this.core.verisenseDfuAttemptsFailed(a, +outcome.complete, +outcome.cancelled, +outcome.transient);
    if (attempt === 0) return null;
    return { attempt, delayMs: VERISENSE_DFU_RETRY_DELAY_MS, status: this.core.verisenseDfuAttemptsStatus(a) ?? "" };
  }

  /** Frees the core's attempts. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.a) {
      this.core.verisenseDfuAttemptsFree(this.a);
      this.a = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  private handle(): Handle {
    if (!this.a) throw new Error("these VerisenseDfuAttempts are closed");
    return this.a;
  }
}

/** Whether this reply header to `VerisenseRequest.WRITE_DFU_MODE` over USB says the unit cannot
 * take its update there (its bootloader is v2): it goes over BLE instead. */
export function verisenseUsbDfuRefused(lib: HostCore, header: number): boolean {
  return lib.core.verisenseUsbDfuRefused(header) === 1;
}
