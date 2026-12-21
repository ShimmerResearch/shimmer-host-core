/** A Shimmer3R's Bluetooth module updated over BLE, run by the shimmer-host-core library through
 * its C ABI. */

import { check, type Core, type Handle } from "../core.ts";
import type { HostCore } from "../library.ts";
import type { UpdateService } from "./gatt.ts";

/** How a module update ended. One not complete is a result, not a failure: its message says why. */
export interface ModuleUpdateResult {
  /** The module took the image (a good VERIFY) and is restarting on it. */
  complete: boolean;
  /** The host stopped it before VERIFY; the module keeps its firmware. */
  cancelled: boolean;
  /** Running it again could work: the link's or the stack's trouble, not the module's refusal. */
  transient: boolean;
  /** The module's status byte, when it refused. */
  status: number | null;
  message: string;
  bytes: number;
  crc32: number;
  /** The write size it ended at. */
  chunk: number;
  service: UpdateService | null;
  durationMs: number;
}

/** What the link is to do, in order (bindings/HOST.md, the update channel). */
export type UpdateStep =
  /** Find the update service, its two characteristics, and subscribe: then `opened` or `openFailed`
   * with this attempt. */
  | { kind: "open"; attempt: number }
  /** Connect to the same device again, then as "open". */
  | { kind: "reconnect"; attempt: number }
  /** Drop the link. */
  | { kind: "drop" }
  /** Write with response, to the data characteristic or else the control point: then `written`. */
  | { kind: "write"; id: number; toData: boolean; bytes: Uint8Array<ArrayBuffer> }
  | { kind: "progress"; sent: number; total: number }
  | { kind: "status"; text: string }
  | { kind: "finished"; result: ModuleUpdateResult };

const STEP_OPEN = 1;
const STEP_RECONNECT = 2;
const STEP_DROP = 3;
const STEP_WRITE = 4;
const STEP_PROGRESS = 5;
const STEP_STATUS = 6;
const STEP_FINISHED = 7;

/**
 * One update of a Shimmer3R's Bluetooth module (an IF820) with an image, as the library runs it: fed
 * what the link's update channel reports, it returns the steps the link is to take. No I/O and no
 * timers of its own: the host ticks it at `nextDeadline`.
 * `ShimmerSession.updateModule()` runs one over a link. Close it when done.
 */
export class If820Update {
  private readonly core: Core;
  private u: Handle;

  /** A Shimmer3R's Bluetooth module update with `image`, starting at `firstChunk` bytes a write
   * (512 if 0; 20 at the least). `ShimmerSession.updateModule()` runs one over a link. */
  constructor(lib: HostCore, image: Uint8Array, firstChunk = 0) {
    const core = lib.core;
    if (!Number.isInteger(firstChunk) || firstChunk < 0) {
      throw new RangeError(`a chunk size of ${firstChunk} bytes is not a whole positive number`);
    }
    this.core = core;
    this.u = core.if820UpdateNew(image, firstChunk);
  }

  /** Opens the service. An update of an empty image finishes here, saying so. */
  start(monotonicMs: number): UpdateStep[] {
    return this.call(this.core.if820UpdateStart(this.handle(), monotonicMs));
  }

  /** The channel is open for this attempt, on this service. */
  opened(attempt: number, service: UpdateService, monotonicMs: number): UpdateStep[] {
    const secure = service === "secure" ? 1 : 0;
    return this.call(this.core.if820UpdateOpened(this.handle(), attempt, secure, monotonicMs));
  }

  /** This attempt could not open the channel: `transient` for the link's trouble, not for a device
   * with no update service. */
  openFailed(attempt: number, why: string, transient: boolean, monotonicMs: number): UpdateStep[] {
    const u = this.handle();
    return this.call(this.core.if820UpdateOpenFailed(u, attempt, why, transient ? 1 : 0, monotonicMs));
  }

  /** The write `id` ended: taken, or failed. */
  written(id: number, ok: boolean, monotonicMs: number): UpdateStep[] {
    return this.call(this.core.if820UpdateWritten(this.handle(), id, ok ? 1 : 0, monotonicMs));
  }

  /** A status the control point notified. */
  status(status: number, monotonicMs: number): UpdateStep[] {
    return this.call(this.core.if820UpdateStatus(this.handle(), status, monotonicMs));
  }

  /** The link went, not at the update's asking. */
  linkLost(monotonicMs: number): UpdateStep[] {
    return this.call(this.core.if820UpdateLinkLost(this.handle(), monotonicMs));
  }

  /** Stops it before VERIFY (ABORT; the module keeps its firmware); after VERIFY it runs to its end. */
  cancel(monotonicMs: number): UpdateStep[] {
    return this.call(this.core.if820UpdateCancel(this.handle(), monotonicMs));
  }

  /** The deadline has come. */
  tick(monotonicMs: number): UpdateStep[] {
    return this.call(this.core.if820UpdateTick(this.handle(), monotonicMs));
  }

  /** When to `tick`, on the monotonic clock; null for no deadline. */
  get nextDeadline(): number | null {
    const d = this.core.if820UpdateNextDeadline(this.handle());
    return d < 0 ? null : d;
  }

  /** Frees the core's update. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.u) {
      this.core.if820UpdateFree(this.u);
      this.u = 0;
    }
  }

  private handle(): Handle {
    if (!this.u) throw new Error("this If820Update is closed");
    return this.u;
  }

  private call(code: number): UpdateStep[] {
    check(code, "If820Update");
    const core = this.core;
    const u = this.u;
    const steps: UpdateStep[] = [];
    for (let kind = core.if820UpdateNextStep(u); kind !== 0; kind = core.if820UpdateNextStep(u)) {
      const values = core.if820UpdateStepValues(u);
      const v = (i: number): number => values[i] ?? NaN;
      if (kind === STEP_OPEN) steps.push({ kind: "open", attempt: v(0) });
      else if (kind === STEP_RECONNECT) steps.push({ kind: "reconnect", attempt: v(0) });
      else if (kind === STEP_DROP) steps.push({ kind: "drop" });
      else if (kind === STEP_WRITE) {
        const bytes = core.if820UpdateStepBytes(u) ?? new Uint8Array(0);
        steps.push({ kind: "write", id: v(0), toData: v(1) === 1, bytes });
      } else if (kind === STEP_PROGRESS) steps.push({ kind: "progress", sent: v(0), total: v(1) });
      else if (kind === STEP_STATUS) steps.push({ kind: "status", text: core.if820UpdateStepText(u) ?? "" });
      else if (kind === STEP_FINISHED) {
        steps.push({
          kind: "finished",
          result: {
            complete: v(0) === 1,
            cancelled: v(1) === 1,
            transient: v(2) === 1,
            status: v(3) < 0 ? null : v(3),
            message: core.if820UpdateStepText(u) ?? "",
            bytes: v(4),
            crc32: v(5),
            chunk: v(6),
            service: v(7) < 0 ? null : v(7) === 1 ? "secure" : "plain",
            durationMs: v(8),
          },
        });
      } else {
        throw new Error(`unknown update step ${kind} from the shimmer-host-core library`);
      }
    }
    return steps;
  }
}

/** Whether an image of version `latest` is an update for the module whose banner this is
 * (`ShimmerSession.readBluetoothModuleVersion()`): only for an IF820 on an older version. */
export function if820UpdateAvailable(lib: HostCore, banner: string, latest: string): boolean {
  return lib.core.if820UpdateAvailable(banner, latest) === 1;
}

/** Whether an image is an update for the module whose banner this is (C ABI 48). The image is
 * EZ-Serial `version`; `build` is its test build's name, null for a public release; `replaces` are
 * the builds of its own version it replaces, "release" for the public one. An older version is
 * always offered it and a newer one never. The same version is offered it only when the build the
 * module runs is listed and is not the image's own: Infineon's test builds all report the same
 * version, and their names can't be put in order. */
export function if820UpdateOffered(
  lib: HostCore,
  banner: string,
  version: string,
  build: string | null = null,
  replaces: readonly string[] = [],
): boolean {
  return lib.core.if820UpdateOffered(banner, version, build ?? "", replaces.join(",")) === 1;
}

/** Whether the module whose banner this is now runs the image of `version` and `build` (null for a
 * public release) (C ABI 48): what a host checks once an update has run. A newer version counts;
 * the same version only with the same build. */
export function if820UpdateInstalled(lib: HostCore, banner: string, version: string, build: string | null = null): boolean {
  return lib.core.if820UpdateInstalled(banner, version, build ?? "") === 1;
}

/** The CRC-32 (IEEE) of `data`, unsigned: the one the update's VERIFY carries (C ABI 47). A host
 * checks a downloaded image against the CRC its source gives before it sends it. */
export function if820Crc32(lib: HostCore, data: Uint8Array): number {
  return lib.core.if820Crc32(data);
}

/** Why a device's module may not be updated, as `LogAndStreamProtocol.if820UnsupportedReason()`
 * gives it (C ABI 47). A firmware update mends `NOT_LOGANDSTREAM`, `FIRMWARE_TOO_OLD` and
 * `BUILD_NOT_REPORTED`; the update was never for a device that is `NOT_SHIMMER3R`. */
export const If820Unsupported = {
  /** The module may be updated. */
  NONE: 0,
  /** The device's hardware and firmware versions are not known (before the handshake). */
  UNKNOWN: 1,
  NOT_SHIMMER3R: 2,
  /** A Shimmer3R on firmware other than LogAndStream. */
  NOT_LOGANDSTREAM: 3,
  /** A Shimmer3R on LogAndStream before v1.01.022. */
  FIRMWARE_TOO_OLD: 4,
  /** An image that is a test build, and a Shimmer3R on LogAndStream before v1.01.027, which does
   * not name the build its module runs (C ABI 48). */
  BUILD_NOT_REPORTED: 5,
} as const;
export type If820Unsupported = (typeof If820Unsupported)[keyof typeof If820Unsupported];
