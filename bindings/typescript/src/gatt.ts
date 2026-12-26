/**
 * A Shimmer's BLE link and its Bluetooth module's update channel, as bindings/HOST.md defines them,
 * over any platform's Bluetooth API. The rules are here once: the serial service found by its UUID,
 * an attempt to open that fails undone and tried again, `onLost` once and never after `close()`, a
 * write cut to what the radio carries and the pieces of two writes never interleaved, the update's
 * statuses in order with none from a dropped connection reaching a later one, and one update at a
 * time per device, including any reconnect still settling that it gave up on.
 *
 * Each platform gives a `GattDevice`: Web Bluetooth's is `BleLink`'s (the package's /web), React
 * Native's is react-native-ble-plx's (@shimmerresearch/host-core-react-native).
 *
 * This is the package's `/gatt`: a transport, outside what every family shares. It finds a Shimmer3's
 * or Shimmer3R's serial service (`SHIMMER3R_GATT`, `SHIMMER3_GATT`, from `/logandstream`) unless it is
 * given another's to look for (`OpenOptions.profiles`: a Verisense's, `VERISENSE_GATT`, from
 * `/verisense`), and the Shimmer3R's module update services (`IF820_UPDATE_GATT`, from `/if820`).
 */

import { IF820_UPDATE_GATT, type UpdateService } from "./if820/gatt.ts";
import { type GattProfile, type Link, type UpdateChannel, UpdateChannelError } from "./link.ts";
import { SHIMMER3_GATT, SHIMMER3R_GATT } from "./logandstream/gatt.ts";

/** A characteristic, as a platform reaches it. */
export interface GattCharacteristic {
  startNotifications(): Promise<unknown>;
  /** Best effort. */
  stopNotifications(): Promise<unknown>;
  /** Each value notified, as its own copy; returns the listener's removal. */
  onValue(listener: (bytes: Uint8Array) => void): () => void;
  writeWithoutResponse(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
  writeWithResponse(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
}

/** A service, as a platform reaches it. */
export interface GattService {
  /** Rejects if the service has no such characteristic. */
  characteristic(uuid: string): Promise<GattCharacteristic>;
}

/** One BLE device, as a platform's Bluetooth API reaches it: all `GattLink` needs. */
export interface GattDevice {
  /** Its name, for showing; its id if it gave none. */
  readonly name: string;
  /** Why the device cannot be reached at all, or null. */
  readonly unavailable: string | null;
  /** What one update at a time is held by: the same object for every `GattDevice` of one device. */
  readonly lease: object;
  readonly connected: boolean;
  connect(): Promise<void>;
  disconnect(): void;
  /** Calls `listener` each time the device disconnects, as asked or not; returns its removal. */
  onDisconnected(listener: () => void): () => void;
  /** The service, or null if the device does not offer it. Rejects with an `UpdateChannelError` if
   * the app may not reach it, and with anything else for the link's trouble. */
  service(uuid: string): Promise<GattService | null>;
  /** The most bytes one write without response carries, where the platform says; else null. */
  readonly maxWriteWithoutResponse: number | null;
  /** What the Link figure shows (bindings/CAPTURE.md): "BLE", or "BLE, MTU 247". */
  readonly description: string;
  /** Whether the host is a Mac, where a Shimmer3R's first command waits for the link's quiet spell
   * (`Link.firstStreamQuiet`); absent where the platform cannot say, which is taken as not. */
  readonly firstStreamQuiet?: boolean;
  /** Set where the platform can keep a connection up after it drops or is closed, as Chrome on Windows
   * does (`webGatt`): the longest it may take to end one that it has been made to let go of, in ms. A link
   * whose services could not be found is then let go of, and the next attempt waits for the end of that
   * one, or of one that was closed. Absent where neither leaves anything up. */
  readonly letGoMs?: number;
}

export interface OpenOptions {
  /** Attempts to open the link before giving up. */
  attempts?: number;
  /** Between attempts. */
  retryMs?: number;
  /** How long one attempt may take before it is abandoned and the next begins. Default 20 s: Windows can
   * leave a connect pending for far longer than the device needs, and a pending connect never retries.
   * Waiting for the last link to end, where the platform keeps it up (`GattDevice.letGoMs`), comes
   * before it, and is not counted. */
  openTimeoutMs?: number;
  /** Each failed attempt, for a log. */
  onRetry?: (error: unknown, attempt: number) => void;
  /** Subscribes to the Shimmer3R's RX flow characteristic as well, best effort (bindings/HOST.md). */
  rxFlow?: boolean;
  /** The serial services to look for, in order: the Shimmer3R's, then the Shimmer3's, if not given. */
  profiles?: readonly GattProfile[];
}

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/** How long the connection made to let go of a device may take (`GattDevice.letGoMs`), its hold
 * included: where the platform holds the link it is there at once. */
const LET_GO_CONNECT_MS = 2000;
/** How long that connection is held. One disconnected within 6 ms of the link coming up left Windows
 * holding the link in 2 of 4 tries, and one held for this long in none of 14. */
const LET_GO_HOLD_MS = 500;
/** How many are made: such a connection can drop too. */
const LET_GO_TRIES = 3;
/** Between a held link's end and the next connection, so that links which end as they open are not asked
 * for without a pause. */
const LINK_ENDED_PAUSE_MS = 50;
/** How long a link that was closed may stay up before it is let go of, as one the platform holds needs.
 * One that is ending does so 3.0 to 3.4 s after it was closed, or later where another program has the
 * device open, and is none the worse for it. Only once in an attempt, until a new link is lost: a new
 * one is seldom there at once (1 of 590 on the bench), and has as long as any other the next time. */
const STILL_UP_MS = 4000;

/** A connection refused within this was to a device that missed the start of it: 86 to 325 ms, 33 times of
 * 33. One to a device that was off, or in its bootloader, was refused in the same words after 7.7 to 8.0 s,
 * 22 times of 22. All in Chrome on Windows. */
const REFUSED_SOON_MS = 2000;
/** Those words. Chrome has others for a connection that the host cancelled by disconnecting the device. */
const REFUSED = /connection attempt failed/i;

/** A new link that is lost within this dropped as it opened. Those took about 100 ms. */
const DROPS_AS_IT_OPENS_MS = 250;
/** How many new links an attempt may lose, soon or late, before it fails. */
const LOST_LIMIT = 3;

/** A connection made in less than this was up already. After a drop, one the platform held took 0 to
 * 21 ms, 51 times in 51, and one it had to make took 57 ms or more, 190 times, but for two of 23 and
 * 29 ms. One asked for within 0.2 s of the drop can be held and still coming up: it has an attempt's full
 * time. */
const AT_ONCE_MS = 30;
/** How long such a connection has to find its services: a good one took 0.5 to 0.71 s, 117 times. */
const FIND_IF_HELD_MS = 3000;
/** How long a link waits, as it opens, for one to the same device that is about to close: longer than
 * `VerisenseConnection.close()` gives its last writes. */
const CLOSING_LIMIT_MS = 2500;

/** What is known of a device's link, whichever `GattLink` found it out. */
interface HeldLink {
  /** The link that last began an attempt: another's late connection is not its to close. */
  user: GattLink | null;
  /** That one has given up, so a late connection of an older one is nobody's. Of two asked for at once,
   * Chrome can refuse the one and make the other. */
  userGone: boolean;
  /** The platform is being made to let go of the device: an attempt waits, or it would be closed too. */
  lettingGo: Promise<void> | null;
  /** An open link is about to close (`Link.willClose`): an attempt waits, or it would lose that connection. */
  closing: Promise<void> | null;
  /** The link dropped once it was up, and no services have been found since. The platform may be holding
   * it, and mostly is not. Letting go costs seconds, so it is done only for a connection that is there at
   * once and does not find its services. */
  dropped: boolean;
  /** The connection there is now looks like one that the platform held after such a drop. */
  maybeHeld: boolean;
  /** The platform has been made to let go of a link, or another was closed or lost, and no good one is known
   * to have been made since. */
  ending: "letGo" | "closed" | null;
  /** When it was last made to let go of one. */
  letGoAt: number;
  /** The connection there is now was not there at once: the platform may have made a new link. */
  made: boolean;
}

/** By `GattDevice.lease`. */
const heldLinks = new WeakMap<object, HeldLink>();

function heldLink(gatt: GattDevice): HeldLink {
  let link = heldLinks.get(gatt.lease);
  if (!link) {
    link = {
      user: null,
      userGone: false,
      lettingGo: null,
      closing: null,
      dropped: false,
      maybeHeld: false,
      ending: null,
      letGoAt: -Infinity,
      made: false,
    };
    heldLinks.set(gatt.lease, link);
  }
  return link;
}

/** Closes the host's side of the link, if it is up. The link itself can stay up in the platform for
 * seconds more, or be opened again by it: the next attempt waits for its end (`untilLinkEnds`). */
function closeLink(gatt: GattDevice, how: "letGo" | "closed" = "closed"): void {
  if (!gatt.connected) return;
  if (gatt.letGoMs !== undefined) {
    const link = heldLink(gatt);
    link.ending = how;
    if (how === "letGo") link.letGoAt = performance.now();
  }
  gatt.disconnect();
}

/** What a link closed now leaves: one that was let go of ends by itself, and a newer one may be held. */
const endingIfClosed = (link: HeldLink): "letGo" | "closed" =>
  link.ending === "letGo" && !link.made ? "letGo" : "closed";

/** The services were not found in time: the connection is up, as far as the platform says. */
class NotFoundInTime extends Error {}

/** The host disconnected the device itself while a link to it was opening: it wants no other attempt. */
class ClosedByHost extends Error {}

/** `work`, or a rejection with `why` once `ms` have passed. */
async function within<T>(work: Promise<T>, ms: number, why: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new NotFoundInTime(why)), ms);
  });
  try {
    return await Promise.race([work, late]);
  } finally {
    clearTimeout(timer);
  }
}

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/**
 * The device's serial service, as a `Link`: whichever of the Shimmer3R's and the Shimmer3's it
 * offers (or of `OpenOptions.profiles`), found by the service rather than the name, which a host is
 * not always given.
 *
 * An attempt to open it that fails is closed and tried again. A link reopened soon after the
 * previous one closed can fail its service discovery ("GATT Server is disconnected"): Web
 * Bluetooth's disconnect returns before the link is down, and on Windows a Shimmer3R took about
 * 7 s after a disconnect to take the next link.
 */
export class GattLink implements Link {
  readonly name: string;
  /** BLE does not slow when it is left quiet: a session runs it without the keep-alive. */
  readonly keepAlive = false;
  readonly isBle = true;
  /** On a Mac, a Shimmer3R's first command waits for the link's quiet spell: macOS reads the
   * device's name by itself, and a Shimmer3R that is busy then (streaming hard, sending an SD
   * file, just after a logging start) often never answers it. */
  get firstStreamQuiet(): boolean {
    return this.gatt.firstStreamQuiet ?? false;
  }

  private readonly gatt: GattDevice;
  private readonly options: OpenOptions;
  private writeChar: GattCharacteristic | null = null;
  /** `GattProfile.packet`'s. */
  private packetChar: GattCharacteristic | null = null;
  /** The device takes each write whole (`GattProfile.wholeWrites`). */
  private wholeWrites = false;
  /** The writes, one after another: the pieces of two never interleave. */
  private writing: Promise<unknown> = Promise.resolve();
  /** Undoes an attempt to open: the listeners removed, the link disconnected. */
  private teardown: (() => void) | null = null;
  private opened = false;
  private isOpen = false;
  private closed = false;
  /** `willClose` was called: ends the wait of a link that opens meanwhile. */
  private left: (() => void) | null = null;
  /** Whether another link has begun to open since `willClose`, having waited as long as one does. */
  private overtaken = (): boolean => false;
  /** Counts attempts: one abandoned for time must not finish later and attach to the link. */
  private attemptNo = 0;
  /** Set once open() has given up: no later attempt will use the device, so one that connects late must let it go. */
  private gaveUp = false;
  /** An attempt has connected and not yet found the device's service. */
  private finding = false;

  constructor(gatt: GattDevice, options: OpenOptions = {}) {
    this.gatt = gatt;
    this.options = options;
    this.name = gatt.name;
  }

  get description(): string {
    return this.gatt.description;
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.opened) throw new Error("a link is opened once");
    this.opened = true;
    const attempts = this.options.attempts ?? 3;
    const retryMs = this.options.retryMs ?? 3000;
    const openTimeoutMs = this.options.openTimeoutMs ?? 20000;
    const link = heldLink(this.gatt);
    let failure: unknown;
    for (let attempt = 1; ; attempt++) {
      while (link.lettingGo || link.closing) await Promise.all([link.lettingGo, link.closing]);
      if (this.closed) throw new Error("the link was closed while it opened");
      // Another link has begun to open since the last attempt failed: the device is that one's.
      if (attempt > 1 && link.user !== this) {
        this.gaveUp = true;
        throw failure;
      }
      try {
        const attemptNo = ++this.attemptNo;
        link.user = this;
        link.userGone = false;
        const why = `the link did not open within ${openTimeoutMs / 1000} s`;
        if (link.ending) await this.untilLinkEnds(attemptNo, openTimeoutMs, why);
        await within(this.openOnce(onBytes, onLost, attemptNo), openTimeoutMs, why);
      } catch (e) {
        this.attemptNo++;
        this.teardown?.();
        this.teardown = null;
        // Dropped while its services were looked for, or still up and they were not found in time.
        const held = this.finding && !this.closed && (!this.gatt.connected || e instanceof NotFoundInTime);
        this.finding = false;
        // Another link that has since begun to open is using the connection: it is left alone.
        const superseded = link.user !== this;
        const last = attempt >= attempts || this.closed || superseded || e instanceof ClosedByHost;
        if (last) this.gaveUp = true;
        if (last && !superseded) link.userGone = true;
        // On the last attempt too, not waited for: the device is out of reach while it is held.
        if (!superseded) {
          if (held && this.gatt.letGoMs !== undefined) this.letGo();
          else closeLink(this.gatt);
        }
        if (last) throw e;
        failure = e;
        try {
          this.options.onRetry?.(e, attempt);
        } catch (retryError) {
          this.gaveUp = true;
          throw retryError;
        }
        await sleep(retryMs);
        continue;
      }
      if (this.closed || !this.gatt.connected) {
        this.teardown?.();
        this.teardown = null;
        throw new Error(this.closed ? "the link was closed while it opened" : "the device disconnected while opening");
      }
      this.isOpen = true;
      return;
    }
  }

  write(bytes: Uint8Array<ArrayBuffer>, withResponse = false): Promise<void> {
    if (this.closed) return Promise.reject(new Error("the link is closed"));
    const c = this.writeChar;
    if (!c) return Promise.reject(new Error("the link is not open"));
    const max = this.gatt.maxWriteWithoutResponse;
    if (this.wholeWrites && max !== null && bytes.length > max) {
      const why = `a request of ${bytes.length} bytes does not fit the link, which carries ${max} a write, and ${this.name} takes each write as a whole request`;
      return Promise.reject(new Error(why));
    }
    const one = (piece: Uint8Array<ArrayBuffer>): Promise<void> =>
      withResponse ? c.writeWithResponse(piece) : c.writeWithoutResponse(piece);
    return this.inTurn(async () => {
      if (max === null || bytes.length <= max) return one(bytes);
      for (let at = 0; at < bytes.length; at += max) await one(bytes.slice(at, at + max));
    });
  }

  /** The most bytes one write without response carries, where the platform says; else null. */
  get packetSize(): number | null {
    return this.gatt.maxWriteWithoutResponse;
  }

  /** Writes to the profile's packet characteristic (`GattProfile.packet`), without response, in turn
   * with the other writes. */
  writePacket(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (this.closed) return Promise.reject(new Error("the link is closed"));
    const c = this.packetChar;
    if (!c) return Promise.reject(new Error("the link is not open, or has no packet characteristic"));
    return this.inTurn(() => c.writeWithoutResponse(bytes));
  }

  private inTurn(send: () => Promise<void>): Promise<void> {
    const done = this.writing.then(send, send);
    this.writing = done.catch(() => {});
    return done;
  }

  willClose(): void {
    if (!this.isOpen || this.closed || this.left) return;
    const link = heldLink(this.gatt);
    const { user } = link;
    this.overtaken = () => link.user !== user;
    const left = new Promise<void>((r) => (this.left = r));
    const closing = within(left, CLOSING_LIMIT_MS, "").catch(() => {}).then(() => {
      if (link.closing === closing) link.closing = null;
    });
    link.closing = closing;
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.attemptNo++;
    if (this.isOpen || this.teardown) {
      this.teardown?.();
      this.teardown = null;
      this.left?.();
    // Still opening: the attempt sees `closed` and undoes itself, and a connect still pending is
    // ended, which a platform can otherwise hold forever (a reconnect's try, abandoned). Not the one
    // made to let go of the device, until that is over: cut short, it leaves the link held.
    } else if (this.opened) {
      const { gatt } = this;
      const link = heldLink(gatt);
      const end = (): void => {
        if (link.user !== this) return;
        if (gatt.connected) closeLink(gatt, endingIfClosed(link));
        else gatt.disconnect();
      };
      if (link.lettingGo) void link.lettingGo.then(end);
      else end();
    }
  }

  /** The Bluetooth module's update channel on this device. */
  moduleUpdate(): UpdateChannel {
    return new GattUpdateChannel(this.gatt);
  }

  /** Has the platform let go of a connection whose services were not found: it takes a disconnect only
   * while connected, so connects first if that dropped. The link ends some time after: the next attempt
   * waits for that (`untilLinkEnds`), and with none to come nothing connects to the device again. */
  private letGo(): void {
    const { gatt, attemptNo } = this;
    const link = heldLink(gatt);
    link.dropped = false; // the next connection has its full time, whatever comes of this
    link.maybeHeld = false;
    link.made = false;
    // One that connects late is let go too, unless a later attempt has come to use it.
    const unused = (): boolean =>
      link.user === this && (attemptNo === this.attemptNo || this.closed || this.gaveUp);
    const disconnected = (async () => {
      for (let n = 0; n < LET_GO_TRIES && !gatt.connected && unused(); n++) {
        await gatt.connect();
        await sleep(LET_GO_HOLD_MS);
      }
      if (unused()) closeLink(gatt, "letGo");
    })().catch(() => {});
    link.lettingGo = Promise.race([disconnected, sleep(LET_GO_CONNECT_MS)]).then(() => {
      link.lettingGo = null;
    });
  }

  /** Waits for the end of a link that was closed or let go of, which only the platform can end, once every
   * program on the computer has let go of the device. Windows took 3.1 to 3.5 s on a device that is not
   * paired, and up to 58 s on one that is, with another program holding it.
   *
   * Until then `connect()` is there at once, on the old link, and good for one thing: a lookup on it is
   * refused when that link ends. It keeps nothing open, as Chrome takes no handle of its own for it.
   *
   * A link that was closed can also have been opened again by Windows, as a Verisense ends its own side
   * when it is told of the disconnect: in 21 of 135 cycles on one that is paired, and 3 of 26 on one that is
   * not. Such a link looks the same, and some do not end by themselves, so one still up after
   * `STILL_UP_MS` is let go of.
   *
   * Only the service shows that a link is good. A lookup fails when the old link ends, and when a new one
   * is lost, which an attempt puts up with `LOST_LIMIT` times. Nor does the time a connection takes tell a new
   * link from the old one, which took 4 to 430 ms just after the host had closed its side.
   *
   * A host can also give up by disconnecting the device itself, as one does with a reconnect's try that
   * overran. The link then fails, and leaves the wait to the next one: to go on would make a connection that
   * nobody wants. The lookup tells that from a drop. It failed within 7 ms of a drop, 57 times of 57. After
   * the host's own disconnect it was still pending 0.7 s later, 88 times of 88, until the link ended. */
  private async untilLinkEnds(attemptNo: number, connectTimeoutMs: number, why: string): Promise<void> {
    const { gatt } = this;
    const link = heldLink(gatt);
    const limitMs = gatt.letGoMs ?? 0;
    const [profile] = this.options.profiles ?? [SHIMMER3R_GATT];
    // From when the device is connected to: one out of reach fails the attempt as it always does.
    let until = 0;
    let refused = false;
    let cutShort = false;
    let droppedAsItOpened = false;
    let lost = 0;
    for (;;) {
      const had = gatt.connected;
      const asked = performance.now();
      let made: boolean;
      try {
        made = await within(this.connect(attemptNo), connectTimeoutMs, why);
      } catch (e) {
        // The old link has ended, and the device missed the start of the new one before the platform
        // could say it was connected. The next one was good: once is no failure. A device that is not there is.
        const over = this.closed || attemptNo !== this.attemptNo || link.user !== this;
        const missed = performance.now() - asked < REFUSED_SOON_MS && REFUSED.test(message(e));
        if (refused || over || !missed) throw e;
        refused = true;
        await sleep(LINK_ENDED_PAUSE_MS);
        if (this.closed) throw new Error("the link was closed while it opened");
        if (link.user !== this) throw e;
        continue;
      }
      const now = performance.now();
      until ||= now + limitMs;
      // Where the device was connected already, an earlier link's attempt made this connection.
      if (!had) link.made = made;
      // One that had to be made can be a new link, with someone typing a passkey: it has as long as any other.
      let waitMs = connectTimeoutMs;
      // One let go of so long ago has ended, and the platform can have opened another since.
      if (now - link.letGoAt > limitMs) link.ending = "closed";
      if (link.ending === "letGo") {
        waitMs = link.made ? Math.max(until - now, connectTimeoutMs) : until - now;
      } else if (droppedAsItOpened) {
        waitMs = STILL_UP_MS; // held, however long it took: one took 161 ms
      } else if (!link.made && !cutShort) {
        waitMs = STILL_UP_MS;
        cutShort = true;
      }
      const timers: ReturnType<typeof setTimeout>[] = [];
      const after = <T>(ms: number, what: T): Promise<T> =>
        new Promise((r) => timers.push(setTimeout(() => r(what), ms)));
      let heard = (): void => {};
      // A drop refuses the lookup well within the pause. close() disconnects too, and need not wait for it.
      const closedByHost = new Promise<"closed by the host">((r) => {
        heard = gatt.onDisconnected(() => {
          if (this.closed) r("closed by the host");
          else
            void after(LINK_ENDED_PAUSE_MS, "closed by the host" as const).then((what) => {
              if (!gatt.connected || link.user !== this) r(what);
            });
        });
      });
      let failure: unknown;
      const looked = gatt.service(profile!.service).then(
        () => "answered" as const,
        (e: unknown) => {
          failure = e;
          return "answered" as const;
        },
      );
      const outcome = await Promise.race([looked, after(waitMs, "not answered" as const), closedByHost]);
      for (const timer of timers) clearTimeout(timer);
      heard();
      if (this.closed) throw new Error("the link was closed while it opened");
      if (link.user !== this) throw new Error(`another link to ${this.name} has begun to open`);
      if (outcome === "closed by the host") {
        link.ending = endingIfClosed(link);
        throw new ClosedByHost(`${this.name} was disconnected while the link opened`);
      }
      if (outcome === "answered" && gatt.connected) break; // the service was found: a good link
      droppedAsItOpened = false;
      if (outcome === "not answered") {
        closeLink(gatt, "letGo");
      } else {
        // The old link has ended, or a new one is lost. The next one there at once can be one that the
        // platform opened by itself and holds.
        droppedAsItOpened = link.made && performance.now() - now < DROPS_AS_IT_OPENS_MS;
        // One that was let go of can take a while to join, and is no new one.
        if (droppedAsItOpened || (link.made && link.ending === "closed")) {
          cutShort = false;
          lost++;
        }
        link.ending = "closed";
        // Then the platform may be holding the link, and open() has it let go of that.
        this.finding = lost === LOST_LIMIT || performance.now() >= until;
        if (lost === LOST_LIMIT) throw failure;
      }
      if (performance.now() >= until) {
        throw new Error(`the computer still holds the last connection to ${this.name}, after ${limitMs / 1000} s`);
      }
      await sleep(LINK_ENDED_PAUSE_MS);
      if (this.closed) throw new Error("the link was closed while it opened");
      // One can have begun, and be over already, in that pause.
      if (link.user !== this) throw new Error(`another link to ${this.name} has begun to open`);
    }
    link.dropped = false;
    link.maybeHeld = false;
    link.ending = null;
  }

  /** Connects, and says whether the connection had to be made, or was there at once. */
  private async connect(attemptNo: number): Promise<boolean> {
    const { gatt } = this;
    const asked = performance.now();
    await gatt.connect();
    const made = performance.now() - asked >= AT_ONCE_MS;
    if (attemptNo === this.attemptNo) return made;
    // Connected after it was abandoned: with no later attempt to use the connection, let it go.
    const link = heldLink(gatt);
    const unused = link.user === this || (link.userGone && !link.lettingGo);
    if ((this.closed || this.gaveUp) && unused) closeLink(gatt);
    throw new Error("this attempt was abandoned");
  }

  private async openOnce(
    onBytes: (bytes: Uint8Array) => void,
    onLost: (reason: string) => void,
    attemptNo: number,
  ): Promise<void> {
    const stale = (): void => {
      if (attemptNo !== this.attemptNo) throw new Error("this attempt was abandoned");
    };
    const gatt = this.gatt;
    if (gatt.unavailable) throw new Error(gatt.unavailable);
    const link = heldLink(gatt);
    // Where the device is connected already, by an earlier link's attempt, that one's connection is meant.
    const had = gatt.connected;
    const suspect = gatt.letGoMs !== undefined && link.dropped;
    const made = await this.connect(attemptNo);
    if (!had) link.maybeHeld = suspect && !made;
    const { maybeHeld } = link;
    this.finding = true;
    // Not this device's service: try the other. Anything else (a link still settling) is the
    // attempt's failure, and open() retries it.
    const find = async (): Promise<{ profile: GattProfile; service: GattService } | null> => {
      for (const profile of this.options.profiles ?? [SHIMMER3R_GATT, SHIMMER3_GATT]) {
        const service = await gatt.service(profile.service);
        stale();
        if (service) return { profile, service };
      }
      return null;
    };
    const why = `the device's services were not found within ${FIND_IF_HELD_MS / 1000} s`;
    const found = await (maybeHeld ? within(find(), FIND_IF_HELD_MS, why) : find());
    stale();
    this.finding = false;
    link.dropped = false;
    link.maybeHeld = false;
    link.ending = null;
    if (!found) {
      const asked = this.options.profiles?.map((p) => p.service).join(" or ");
      throw new Error(
        asked === undefined
          ? `${this.name} offers neither the Shimmer3R's nor the Shimmer3's serial service`
          : `${this.name} does not offer the service ${asked}`,
      );
    }
    const { profile, service } = found;
    const writeChar = await service.characteristic(profile.write);
    const notifyChar = profile.notify === profile.write ? writeChar : await service.characteristic(profile.notify);
    const packetChar = profile.packet === undefined ? null : await service.characteristic(profile.packet);

    stale();
    let removeDisconnected = (): void => {};
    const removeValue = notifyChar.onValue((bytes) => {
      if (!this.closed) onBytes(bytes);
    });
    const detach = (): void => {
      removeValue();
      removeDisconnected();
    };
    // Lost only once open: a disconnect while opening fails the attempt instead.
    removeDisconnected = gatt.onDisconnected(() => {
      if (this.closed) return;
      link.dropped = true;
      if (!this.isOpen) return;
      this.closed = true;
      this.left?.();
      detach();
      onLost("the device disconnected");
    });
    this.teardown = () => {
      detach();
      // Until it is open, a link that has since begun to open has the connection.
      if ((this.isOpen && !this.overtaken()) || link.user === this) closeLink(gatt);
    };
    await notifyChar.startNotifications();
    stale();
    if (this.options.rxFlow && profile.rxFlow) {
      try {
        await (await service.characteristic(profile.rxFlow)).startNotifications();
      } catch {
        // Best effort: a module that does not offer it carries bytes without it.
      }
    }
    try {
      stale();
    } catch (e) {
      // Abandoned while it awaited the RX-flow characteristic: undo this attempt's listeners only, and
      // leave `writeChar` to the attempt that has taken over.
      detach();
      throw e;
    }
    this.wholeWrites = profile.wholeWrites ?? false;
    this.packetChar = packetChar;
    this.writeChar = writeChar;
  }
}

/** One device's update, and the link work it has given up on but which has not yet settled. */
interface Lease {
  readonly pending: Set<Promise<unknown>>;
  ended: boolean;
  readonly idle: Promise<void>;
  release(): void;
}

/** The leases, by the device's lease object: one update at a time per device, however many objects
 * wrap it. */
const leases = new WeakMap<object, Lease>();

/** Resolves once no update holds the device with this lease object: none is running, and none has
 * link work still settling. */
export function whenGattIdle(lease: object): Promise<void> {
  return leases.get(lease)?.idle ?? Promise.resolve();
}

/**
 * The update channel. Each open or reconnect is numbered: one that finishes after a later one
 * began, or after the channel was dropped or closed, leaves nothing behind (no listener, no
 * subscription), so no status from it reaches the update.
 */
class GattUpdateChannel implements UpdateChannel {
  private readonly gatt: GattDevice;
  private readonly name: string;
  private lease: Lease | null = null;
  private generation = 0;
  private control: GattCharacteristic | null = null;
  private data: GattCharacteristic | null = null;
  private detach: (() => void) | null = null;
  private onStatus: ((status: number) => void) | null = null;
  private onLost: (() => void) | null = null;
  private closed = false;

  constructor(gatt: GattDevice) {
    this.gatt = gatt;
    this.name = gatt.name;
  }

  open(onStatus: (status: number) => void, onLost: () => void): Promise<UpdateService> {
    if (this.closed) return Promise.reject(new UpdateChannelError("the update channel is closed", false));
    if (this.gatt.unavailable) return Promise.reject(new UpdateChannelError(this.gatt.unavailable, false));
    if (!this.lease) {
      if (leases.has(this.gatt.lease)) {
        const why = "another update of this device's Bluetooth module is running, or still settling";
        return Promise.reject(new UpdateChannelError(why, false));
      }
      let release = (): void => {};
      const idle = new Promise<void>((r) => (release = r));
      this.lease = { pending: new Set(), ended: false, idle, release };
      leases.set(this.gatt.lease, this.lease);
    }
    this.onStatus = onStatus;
    this.onLost = onLost;
    return this.track(this.attach(++this.generation, false));
  }

  reconnect(): Promise<UpdateService> {
    if (this.closed || this.gatt.unavailable) {
      return Promise.reject(new UpdateChannelError("the update channel is closed", false));
    }
    return this.track(this.attach(++this.generation, true));
  }

  write(toData: boolean, bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    const c = toData ? this.data : this.control;
    if (this.closed || !c) return Promise.reject(new Error("the update channel is not open"));
    return this.track(c.writeWithResponse(bytes));
  }

  drop(): void {
    this.generation++;
    this.detach?.();
    this.detach = null;
    this.control = this.data = null;
    closeLink(this.gatt);
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.generation++;
    this.detach?.();
    this.detach = null;
    const control = this.control;
    this.control = this.data = null;
    if (control && this.gatt.connected) await control.stopNotifications().catch(() => {});
    if (this.lease) {
      this.lease.ended = true;
      this.settle();
    }
  }

  /** Keeps the lease until `work` settles, even once the update has given up on it. */
  private track<T>(work: Promise<T>): Promise<T> {
    const lease = this.lease;
    if (lease) {
      lease.pending.add(work);
      const done = (): void => {
        lease.pending.delete(work);
        this.settle();
      };
      work.then(done, done);
    }
    return work;
  }

  private settle(): void {
    const lease = this.lease;
    if (!lease || !lease.ended || lease.pending.size > 0) return;
    if (leases.get(this.gatt.lease) === lease) leases.delete(this.gatt.lease);
    lease.release();
  }

  private async attach(generation: number, reconnect: boolean): Promise<UpdateService> {
    const gatt = this.gatt;
    const current = (): boolean => generation === this.generation && !this.closed;
    const stale = (): UpdateChannelError => new UpdateChannelError("given up: a later attempt, or the update ended", true);
    try {
      if (reconnect || !gatt.connected) await gatt.connect();
    } catch (e) {
      throw new UpdateChannelError(`connecting: ${message(e)}`, true);
    }
    if (!current()) throw stale();
    let found: { service: GattService; kind: UpdateService } | null = null;
    for (const [uuid, kind] of [
      [IF820_UPDATE_GATT.service, "plain"],
      [IF820_UPDATE_GATT.secureService, "secure"],
    ] as const) {
      let service: GattService | null;
      try {
        service = await gatt.service(uuid);
      } catch (e) {
        if (e instanceof UpdateChannelError) throw e;
        throw new UpdateChannelError(`finding the update service: ${message(e)}`, true);
      }
      if (service) {
        found = { service, kind };
        break;
      }
    }
    if (!found) throw new UpdateChannelError(`${this.name} has no Bluetooth module update service`, false);
    let control: GattCharacteristic;
    let data: GattCharacteristic;
    try {
      control = await found.service.characteristic(IF820_UPDATE_GATT.controlPoint);
      data = await found.service.characteristic(IF820_UPDATE_GATT.data);
      if (!current()) throw stale();
      await control.startNotifications();
    } catch (e) {
      if (e instanceof UpdateChannelError) throw e;
      throw new UpdateChannelError(`opening the update characteristics: ${message(e)}`, true);
    }
    if (!current()) {
      // Subscribed for an attempt given up on: undone, and nothing listens.
      if (gatt.connected) void control.stopNotifications().catch(() => {});
      throw stale();
    }
    // The listener goes on only now, for the current attempt; nothing comes before a command.
    this.detach?.();
    const removeValue = control.onValue((bytes) => {
      if (bytes.length > 0 && current()) this.onStatus?.(bytes[0]!);
    });
    const removeDisconnected = gatt.onDisconnected(() => {
      if (current()) {
        this.detach?.();
        this.detach = null;
        this.onLost?.();
      }
    });
    this.detach = () => {
      removeValue();
      removeDisconnected();
    };
    this.control = control;
    this.data = data;
    return found.kind;
  }
}
