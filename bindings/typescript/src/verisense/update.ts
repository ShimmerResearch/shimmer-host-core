/**
 * A Verisense's firmware update run over a link to its bootloader, as bindings/HOST.md says: each
 * attempt (`VerisenseDfu`) over a link of its own, its writes made one at a time and reported, and
 * another attempt made where `VerisenseDfuAttempts` says it is worth one, which goes on from what the
 * bootloader still holds.
 *
 *     // Before the unit is touched: is this a package it can take?
 *     const why = verisensePackageRefusal(lib, { init, image, manifest });
 *
 *     // Over USB, a unit on bootloader v3. The connection goes as the unit restarts.
 *     await verisense.enterDfuMode();
 *     const port = await requestVerisenseBootloaderPort();                    // the browser's chooser
 *     await updateVerisenseFirmware(lib, () => new VerisenseBootloaderUsbLink(port), { init, image });
 *
 *     // Over BLE, any unit: its application is asked twice, over two connections.
 *     await verisense.enterDfuMode();
 *     await verisense.close();
 *     await enterVerisenseBootloader(lib, () => new VerisenseButtonlessBleLink(device));
 *     const bootloader = await requestVerisenseBootloader();                  // the browser's chooser
 *     await updateVerisenseFirmware(lib, () => new VerisenseBootloaderBleLink(bootloader), { init, image });
 *
 * A bootloader left alone for 2 minutes restarts in the application it has, and one interrupted keeps
 * what it took, so an update that did not finish leaves the unit able to take another.
 */

import type { HostCore } from "../library.ts";
import { UpdateChannelError, type Link } from "../link.ts";
import { monotonicMs } from "../types.ts";
import { VerisenseDfu, VerisenseDfuAttempts, type VerisenseDfuOutcome, type VerisenseDfuStep } from "./dfu.ts";

/** A link to a Verisense's bootloader, or to its application's buttonless characteristic: over USB any
 * `Link` on the bootloader's port, over BLE a `GattLink` given `VERISENSE_BOOTLOADER_GATT` or
 * `VERISENSE_BUTTONLESS_GATT`. */
export interface VerisenseBootloaderLink extends Link {
  /** Over BLE, writes without response to the bootloader's packet characteristic. */
  writePacket?(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
  /** The most such a write carries, where the platform says; else null, or absent. */
  readonly packetSize?: number | null;
}

/** What a DFU package's zip holds for the application: the `.dat` file and the `.bin` its manifest
 * names. */
export interface VerisenseFirmwarePackage {
  readonly init: Uint8Array;
  readonly image: Uint8Array;
  /** The package's `manifest.json`, parsed. The two files say nothing of what else the zip holds, so with
   * it a package that also carries a SoftDevice or a bootloader is refused, and not sent in part. */
  readonly manifest?: unknown;
}

export interface VerisenseBootloaderEntryOptions {
  /** Attempts in all, the first included: `VERISENSE_DFU_ATTEMPTS` if not given. */
  attempts?: number;
  /** What it is doing, to show. */
  onStatus?: (text: string) => void;
  /** Detail for a log: an object sent again, why an attempt ended. */
  onLog?: (text: string) => void;
  /** Stops it. */
  signal?: AbortSignal;
}

export interface VerisenseFirmwareUpdateOptions extends VerisenseBootloaderEntryOptions {
  /** Bytes of the init packet, then of the image, written to the bootloader, of the whole. Another
   * attempt starts from what the bootloader still holds. */
  onProgress?: (object: "init" | "firmware", sent: number, total: number) => void;
  /** Bytes in one packet write over BLE. If not given, what the link carries where the platform says,
   * and 20, which any link carries, where it does not, as in a browser. */
  packetSize?: number;
  /** Between two packet writes over BLE: `VERISENSE_DFU_BLE_PACKET_GAP_MS` if not given. */
  packetGapMs?: number;
}

/** What every BLE link carries in one write, and the most the bootloader takes in one. */
const SMALLEST_PACKET = 20;
const LARGEST_PACKET = 244;
/** How long a unit that is done is given to drop the link itself, as it does when it restarts. */
const RESTART_MS = 5000;
/** How long a link may take to close. */
const CLOSE_MS = 2000;

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** `work`, or nothing once `ms` have passed. Never rejects. */
async function atMost(work: Promise<unknown>, ms: number): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<void>((resolve) => (timer = setTimeout(resolve, ms)));
  await Promise.race([work.catch(() => {}), late]);
  clearTimeout(timer);
}

/** An attempt that ended without the library's own word: its link did not open, or the host stopped it. */
function ended(message: string, how: { cancelled?: boolean; transient?: boolean }): VerisenseDfuOutcome {
  const { cancelled = false, transient = false } = how;
  return { complete: false, cancelled, transient, message, result: null, extendedError: null, firmwareBytes: 0 };
}

const cancelled = (): VerisenseDfuOutcome => ended("cancelled", { cancelled: true });

/**
 * Why a Verisense's bootloader is not to be given this package, or null if it may be: it must hold an
 * application and nothing else. One with a SoftDevice or a bootloader in it can stop a unit starting for
 * good, so no attempt sends one. Ask it before the unit is restarted in its bootloader.
 */
export function verisensePackageRefusal(lib: HostCore, firmware: VerisenseFirmwarePackage): string | null {
  const { init, image, manifest } = firmware;
  const why = manifest === undefined ? null : manifestRefusal(manifest);
  if (why) return why;
  const dfu = new VerisenseDfu(lib, { transport: { kind: "serial" }, init, image });
  try {
    for (const step of dfu.start(0)) if (step.kind === "finished") return step.outcome.message;
    return null;
  } finally {
    dfu.close();
  }
}

/** Why a package whose manifest is this is not sent: it names more than an application, or none. */
function manifestRefusal(manifest: unknown): string | null {
  const parts = (manifest as { manifest?: unknown } | null)?.manifest;
  if (typeof parts !== "object" || parts === null) return "refused: the package's manifest is not a DFU package's";
  const names = Object.keys(parts).filter((name) => name !== "dfu_version");
  const others = names.filter((name) => name !== "application");
  if (others.length > 0) {
    return `refused: the package holds more than an application (${others.join(", ")}), and only an application on its own is sent`;
  }
  return names.length > 0 ? null : "refused: the package holds no application";
}

/** One attempt over one link. */
async function attempt(
  link: VerisenseBootloaderLink,
  make: (link: VerisenseBootloaderLink) => VerisenseDfu,
  options: VerisenseFirmwareUpdateOptions,
): Promise<VerisenseDfuOutcome> {
  const { signal } = options;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let dfu: VerisenseDfu | null = null;
  let isLost = false;
  let goneBy = (): void => {};
  const gone = new Promise<void>((resolve) => (goneBy = resolve));
  let finish: (outcome: VerisenseDfuOutcome) => void = () => {};
  const finished = new Promise<VerisenseDfuOutcome>((resolve) => (finish = resolve));

  const write = (step: Extract<VerisenseDfuStep, { kind: "write" }>): Promise<void> => {
    if (step.channel !== "packet") return link.write(step.bytes, step.channel !== "serial");
    return link.writePacket?.(step.bytes) ?? Promise.reject(new Error("the link has no packet characteristic"));
  };
  /** The attempt's next steps, unless it has ended: a link's late news reaches nothing. */
  const feed = (next: (dfu: VerisenseDfu) => VerisenseDfuStep[]): void => {
    if (!dfu) return;
    for (const step of next(dfu)) {
      if (step.kind === "write") {
        const { id } = step;
        write(step).then(
          () => feed((d) => d.written(id, true, monotonicMs())),
          (e: unknown) => {
            options.onLog?.(`a write failed: ${message(e)}`);
            feed((d) => d.written(id, false, monotonicMs()));
          },
        );
      } else if (step.kind === "progress") options.onProgress?.(step.object, step.sent, step.total);
      else if (step.kind === "status") options.onStatus?.(step.text);
      else if (step.kind === "log") options.onLog?.(step.text);
      else {
        dfu.close();
        dfu = null;
        finish(step.outcome);
        break;
      }
    }
    clearTimeout(timer);
    const deadline = dfu?.nextDeadline ?? null;
    if (deadline !== null) {
      timer = setTimeout(() => feed((d) => d.tick(monotonicMs())), Math.max(0, deadline - monotonicMs()));
    }
  };
  /** A buttonless entry has no cancel of its own, so this ends the attempt either way. */
  const stop = (): void => {
    feed((d) => d.cancel(monotonicMs()));
    finish(cancelled());
  };

  signal?.addEventListener("abort", stop, { once: true });
  try {
    const opening = link.open(
      (bytes) => feed((d) => d.received(bytes, monotonicMs())),
      () => {
        isLost = true;
        goneBy();
        feed((d) => d.linkLost(monotonicMs()));
      },
    );
    const opened = opening.then(
      () => null,
      (e: unknown) => ended(message(e), { transient: !(e instanceof UpdateChannelError) || e.transient }),
    );
    const notOpened = await Promise.race([opened, finished]);
    if (notOpened) return notOpened;
    if (isLost) return ended("the link was lost as it opened", { transient: true });
    dfu = make(link);
    feed((d) => d.start(monotonicMs()));
    const outcome = await finished;
    if (outcome.complete && !isLost) await atMost(gone, RESTART_MS);
    return outcome;
  } finally {
    signal?.removeEventListener("abort", stop);
    clearTimeout(timer);
    dfu?.close();
    dfu = null;
    await atMost(link.close(), CLOSE_MS);
  }
}

/** Attempts until one completes, or is not worth another. */
async function run(
  attempts: VerisenseDfuAttempts,
  link: () => VerisenseBootloaderLink | Promise<VerisenseBootloaderLink>,
  make: (link: VerisenseBootloaderLink) => VerisenseDfu,
  options: VerisenseFirmwareUpdateOptions,
): Promise<VerisenseDfuOutcome> {
  const { signal } = options;
  const one = async (): Promise<VerisenseDfuOutcome> => {
    if (signal?.aborted) return cancelled();
    let made: VerisenseBootloaderLink;
    try {
      made = await link();
    } catch (e) {
      return ended(message(e), { transient: true });
    }
    return signal?.aborted ? cancelled() : attempt(made, make, options);
  };
  try {
    for (;;) {
      const outcome = await one();
      const retry = attempts.failed(outcome);
      if (!retry) return outcome;
      options.onLog?.(`attempt ${retry.attempt - 1} ended: ${outcome.message}`);
      options.onStatus?.(retry.status);
      let wake = (): void => {};
      const stopped = new Promise<void>((resolve) => (wake = resolve));
      signal?.addEventListener("abort", wake, { once: true });
      await atMost(stopped, retry.delayMs);
      signal?.removeEventListener("abort", wake);
    }
  } finally {
    attempts.close();
  }
}

/**
 * Restarts a Verisense in its bootloader over BLE, through its application's buttonless characteristic,
 * and resolves with how that ended: complete once the unit has answered or gone. `link` makes a link for
 * each attempt, a `VerisenseButtonlessBleLink` in a browser.
 *
 * The unit offers the characteristic once it has been asked for DFU mode
 * (`VerisenseConnection.enterDfuMode()`) and that connection has ended. It then advertises under one of
 * `VERISENSE_BOOTLOADER_NAME_PREFIXES`, as another device. Over USB there is no such step.
 */
export function enterVerisenseBootloader(
  lib: HostCore,
  link: () => VerisenseBootloaderLink | Promise<VerisenseBootloaderLink>,
  options: VerisenseBootloaderEntryOptions = {},
): Promise<VerisenseDfuOutcome> {
  const attempts = new VerisenseDfuAttempts(lib, "enterDfuMode", options.attempts);
  return run(attempts, link, () => VerisenseDfu.buttonlessEntry(lib), options);
}

/**
 * Updates a Verisense that is in its bootloader, and resolves with how that ended. `link` makes a link
 * for each attempt: in a browser a `VerisenseBootloaderUsbLink` or a `VerisenseBootloaderBleLink`.
 *
 * Complete means the bootloader has the whole image, checked: the unit then installs it and restarts,
 * which takes some seconds more, and the version its application reports says it is running it. A
 * package that `verisensePackageRefusal` refuses is not sent, and no link is made for it. A page's
 * timers are slowed while its tab is hidden, and the update over BLE with them, so keep it in front.
 */
export function updateVerisenseFirmware(
  lib: HostCore,
  link: () => VerisenseBootloaderLink | Promise<VerisenseBootloaderLink>,
  firmware: VerisenseFirmwarePackage,
  options: VerisenseFirmwareUpdateOptions = {},
): Promise<VerisenseDfuOutcome> {
  const init = Uint8Array.from(firmware.init);
  const image = Uint8Array.from(firmware.image);
  const refused = verisensePackageRefusal(lib, { ...firmware, init, image });
  if (refused !== null) return Promise.resolve(ended(refused, {}));
  const attempts = new VerisenseDfuAttempts(lib, "transfer", options.attempts);
  const make = (over: VerisenseBootloaderLink): VerisenseDfu => {
    const writeSize = options.packetSize ?? Math.min(over.packetSize ?? SMALLEST_PACKET, LARGEST_PACKET);
    const { packetGapMs } = options;
    const transport = over.isBle
      ? ({ kind: "ble", writeSize, ...(packetGapMs === undefined ? {} : { packetGapMs }) } as const)
      : ({ kind: "serial" } as const);
    // A random PING, so that a reply left in the port from an attempt before is not taken for this one's.
    return new VerisenseDfu(lib, { transport, init, image, pingId: Math.floor(Math.random() * 256) });
  };
  return run(attempts, link, make, options);
}
