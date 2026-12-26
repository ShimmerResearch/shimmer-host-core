/**
 * A connection that Chrome on Windows keeps hold of (src/gatt.ts): let go of, waited for until the
 * platform has ended it, and connected to again. On a stand-in for the browser that does what Chrome was
 * measured doing, and on time that the test moves on, so that a wait of a minute takes none.
 */

import assert from "node:assert/strict";
import { beforeEach, describe, mock, test } from "node:test";

import type { OpenOptions } from "../src/gatt.ts";
import { VERISENSE_GATT } from "../src/verisense.ts";
import { VerisenseBleLink, type BleDevice } from "../src/web.ts";

// The link times itself with performance.now(): the same time as its timers'.
mock.method(performance, "now", () => Date.now());
beforeEach(() => {
  mock.timers.reset();
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: 1_000_000 });
});

const settle = () => new Promise<void>((r) => setImmediate(r));
/** Moves the time on by `ms`, one at a time, what falls due done in between. */
async function pass(ms: number): Promise<void> {
  await settle();
  for (let n = 0; n < ms; n++) {
    mock.timers.tick(1);
    await settle();
  }
}
const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/** What became of `work` so far: null while it is pending. */
function watch(work: Promise<unknown>): () => string | null {
  let outcome: string | null = null;
  work.then(
    () => (outcome = "open"),
    (e: Error) => (outcome = e.message),
  );
  return () => outcome;
}

interface Settings {
  /** The page's connections that drop as they open, the first being 1. */
  dropping?: number[];
  /** How long `connect()` takes to make a link, read at each. One that is up is there at once. */
  connectMs?: number;
  /** How long a lookup takes on a good link, read at each. */
  findMs?: number;
  /** How long Windows takes to end a link once Chrome has let go of it, or closed it: 3.1 to 3.5 s on a device
   * that is not paired, and up to 58 s on one that is and that another program has open. */
  releaseMs?: number;
  /** How long `connect()` takes on a link that is about to end: 4 to 430 ms just after it was let go of. */
  endingConnectMs?: number;
  /** How long `connect()` takes on a link that Windows holds: none, as a rule, and 196 ms once. */
  heldConnectMs?: number;
  /** How long subscribing takes, read at each. */
  subscribeMs?: number;
  /** A platform that keeps no link up. */
  elsewhere?: boolean;
}

/**
 * A device in Chrome on Windows, as measured. A connection that drops as it opens, and now and then one that
 * drops once it is up, is opened again by Windows itself, which holds it: `connect()` is then there at once,
 * `getPrimaryService` never settles, and `disconnect()` does nothing, as the page was told of the drop. Once
 * the page is connected again and lets go, Windows takes `releaseMs` to end the link. Until then `connect()`
 * is still there at once, and a lookup is refused when the link ends. It keeps a good link that the page
 * closes for as long. A disconnect made as soon as a held link is up leaves Windows holding it.
 *
 * `calls` is what the page asked for: "found" is a lookup answered.
 */
function chromeOnWindows(settings: Settings = {}) {
  const calls: string[] = [];
  const listeners = new Set<() => void>();
  let connects = 0;
  /** The connection whose services Chrome knows: it looks for them once in each. */
  let knownOn = 0;
  let connected = false;
  let held = false;
  /** Lookups never settle: from a drop until the page has disconnected. */
  let deaf = false;
  let upAt = 0;
  let goneAt = 0;
  let inRange = true;
  let back: (() => void)[] = [];
  const refusals: { afterMs: number; why: string }[] = [];
  const lost = () =>
    Object.assign(new Error("GATT Server is disconnected. Cannot retrieve services."), { name: "NetworkError" });
  const down = () => {
    if (!connected) return;
    connected = false;
    for (const l of [...listeners]) l();
  };
  const lookups = new Set<(e: Error) => void>();
  /** The link itself ends, and with it the page's connection and every lookup pending. */
  const linkEnds = () => {
    down();
    for (const refuse of lookups) refuse(lost());
    lookups.clear();
  };
  const characteristic = async () => ({
    startNotifications: async () => {
      if (settings.subscribeMs) await sleep(settings.subscribeMs);
    },
    addEventListener() {},
    removeEventListener() {},
  });
  const server = {
    get connected() {
      return connected;
    },
    async connect() {
      calls.push("connect");
      if (!inRange) await new Promise<void>((r) => back.push(r));
      const refusal = refusals.shift();
      if (refusal) {
        if (refusal.afterMs) await sleep(refusal.afterMs);
        throw Object.assign(new Error(refusal.why), { name: "NetworkError" });
      }
      if (connected) return server;
      const ending = Date.now() < goneAt;
      const takes = ending ? settings.endingConnectMs : held ? settings.heldConnectMs : settings.connectMs;
      if (takes) await sleep(takes);
      if (connected) return server; // another connect() was waiting too
      connected = true;
      upAt = Date.now();
      connects++;
      if (settings.dropping?.includes(connects)) {
        setTimeout(() => {
          held = deaf = inRange;
          linkEnds();
        }, 5);
      }
      return server;
    },
    disconnect() {
      calls.push(connected ? "disconnect" : "disconnect, ignored");
      if (!connected) return;
      deaf = false;
      // One that is ending already ends no later for being closed again.
      const good = !held && goneAt <= Date.now() && !settings.elsewhere;
      if (good || (held && Date.now() - upAt >= 100)) {
        const at = Date.now() + (settings.releaseMs ?? 3500);
        goneAt = at;
        held = false;
        setTimeout(() => {
          if (goneAt === at) linkEnds();
        }, at - Date.now());
      }
      down();
      if (settings.elsewhere) linkEnds();
    },
    async getPrimaryService(uuid: string) {
      if (!connected) throw lost();
      const n = connects;
      // Refused as the link ends. Until then it stays pending, on one that is ending or held, and after the
      // page has closed its own side.
      await new Promise<void>((found, refuse) => {
        lookups.add(refuse);
        if (deaf || Date.now() < goneAt || (settings.dropping?.includes(n) && !held)) return;
        const looked = settings.findMs && n !== knownOn ? sleep(settings.findMs) : Promise.resolve();
        void looked.then(() => {
          if (!connected || n !== connects || !lookups.delete(refuse)) return;
          knownOn = n;
          found();
        });
      });
      calls.push("found");
      assert.equal(uuid, VERISENSE_GATT.service);
      return { getCharacteristic: characteristic };
    },
  };
  const device = {
    id: "fake",
    name: "Verisense-00-FAKE",
    gatt: server,
    addEventListener: (_type: string, l: () => void) => void listeners.add(l),
    removeEventListener: (_type: string, l: () => void) => void listeners.delete(l),
  };
  return {
    device: device as unknown as BleDevice,
    calls,
    held: () => held,
    /** The link drops, having been up. With `held`, Windows opens it again and holds it, and lookups on it
     * never settle unless it `answers`. */
    drop(after: { held?: boolean; answers?: boolean } = {}) {
      held = after.held ?? false;
      deaf = held && !after.answers;
      goneAt = 0;
      linkEnds();
    },
    /** Out of reach: `connect()` stays pending until it is back. */
    leave() {
      inRange = false;
      held = deaf = false;
      goneAt = 0;
      linkEnds();
    },
    /** Chrome refuses the next connection, at once where the device missed the start of a new link, and after
     * some 8 s where it is not there. */
    refuse(afterMs = 0, why = "Connection attempt failed.") {
      refusals.push({ afterMs, why });
    },
    comeBack() {
      inRange = true;
      for (const r of back.splice(0)) r();
    },
  };
}

/** What `make` makes where the browser says it runs on `platform`. */
function on<T>(platform: string, make: () => T): T {
  const own = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", { value: { userAgentData: { platform } }, configurable: true });
  try {
    return make();
  } finally {
    if (own) Object.defineProperty(globalThis, "navigator", own);
    else delete (globalThis as { navigator?: unknown }).navigator;
  }
}

/** A new link to `device`, opening, and what has become of it. */
function opening(device: BleDevice, options: OpenOptions = {}, platform = "Windows") {
  const failed: string[] = [];
  const losses: string[] = [];
  const onRetry = (e: unknown) => void failed.push((e as Error).message);
  const link = on(platform, () => new VerisenseBleLink(device, { retryMs: 1, onRetry, ...options }));
  const outcome = watch(link.open(() => {}, (why) => losses.push(why)));
  return { link, outcome, failed, losses };
}

/** A device connected to as a real one is: 100 ms to make the link, 500 ms to find its service. */
async function up(settings: Settings = {}, platform = "Windows") {
  Object.assign(settings, { connectMs: 100, findMs: 500, elsewhere: platform !== "Windows", ...settings });
  const fake = chromeOnWindows(settings);
  const first = opening(fake.device, {}, platform);
  await pass(600);
  assert.equal(first.outcome(), "open");
  fake.calls.length = 0;
  return { ...fake, first, settings };
}

/** From a held link's end to the next one's service: the pause, then as `up`. */
const REOPEN_MS = 50 + 100 + 500;

/** From a connection that drops as it opens to the end of the link that Windows then holds: 5 ms after it is
 * up, a pause, 4 s, and the 3.1 s that Windows takes. */
const DROPPED_MS = 100 + 5 + 50 + 4000 + 3100;

describe("a connection that drops before its services are found, in Chrome on Windows", () => {
  test("is let go of, and the next attempt opens the link once the old one has ended", async () => {
    const { device, calls } = chromeOnWindows({ dropping: [1] });
    const { outcome, failed, losses } = opening(device);
    await pass(4200);
    assert.equal(outcome(), "open");
    assert.deepEqual(failed, ["GATT Server is disconnected. Cannot retrieve services."]);
    assert.deepEqual(calls.slice(0, 4), ["connect", "connect", "disconnect", "connect"]);
    assert.equal(calls.filter((c) => c === "disconnect").length, 1);
    assert.deepEqual(losses, []);
  });

  test("is let go of on the last attempt too, so that the device can be found again", async () => {
    const { device, calls, held } = chromeOnWindows({ dropping: [1] });
    const { outcome } = opening(device, { attempts: 1 });
    await pass(20);
    assert.match(outcome()!, /GATT Server is disconnected/);
    await pass(10_000);
    assert.deepEqual([calls, held()], [["connect", "connect", "disconnect"], false]);
  });

  test("is let go of by another connection where the one made for it drops too", async () => {
    const { device, calls, held } = chromeOnWindows({ dropping: [1, 2] });
    opening(device, { attempts: 1 });
    await pass(10_000);
    assert.deepEqual([calls, held()], [["connect", "connect", "connect", "disconnect"], false]);
  });

  test("is let go of though the link is closed meanwhile, and connected to no more", async () => {
    const { device, calls, held } = chromeOnWindows({ dropping: [1] });
    const { link, outcome } = opening(device);
    await pass(60);
    await link.close();
    await pass(10_000);
    assert.match(outcome()!, /closed/);
    assert.equal(held(), false);
    assert.equal(device.gatt!.connected, false);
    // The connection made to let go is not cut short, so it takes one.
    assert.equal(calls.filter((c) => c === "connect").length, 2);
  });

  test("is let go of though the link that failed on it is closed at once, as an update does", async () => {
    const { device, calls, held } = chromeOnWindows({ dropping: [1] });
    const { link, outcome } = opening(device, { attempts: 1 });
    await pass(12);
    assert.match(outcome()!, /GATT Server is disconnected/);
    await link.close();
    await pass(10_000);
    assert.equal(held(), false);
    assert.equal(device.gatt!.connected, false);
    assert.deepEqual(calls.slice(0, 3), ["connect", "connect", "disconnect"]);
  });

  test("and whose connection made to let go stays pending, is asked for no longer once the link is closed", async () => {
    const { device, leave, calls } = chromeOnWindows({ dropping: [1], connectMs: 100 });
    const { link } = opening(device, { attempts: 1 });
    await pass(103);
    leave();
    await pass(20);
    await link.close();
    assert.equal(calls.some((c) => c.startsWith("disconnect")), false);
    await pass(2000);
    assert.equal(calls.at(-1), "disconnect, ignored"); // which is what ends a pending connect()
  });

  test("is not mistaken for a close() while they are being found, which connects no more", async () => {
    const { device, calls } = chromeOnWindows({ findMs: 1000 });
    const { link, outcome } = opening(device);
    await pass(5);
    await link.close();
    await pass(10_000);
    assert.notEqual(outcome(), "open");
    assert.deepEqual(calls, ["connect", "disconnect"]);
  });

  test("elsewhere is only tried again", async () => {
    const { device, calls } = chromeOnWindows({ dropping: [1] });
    const { outcome } = opening(device, { attempts: 2, openTimeoutMs: 50 }, "macOS");
    await pass(200);
    assert.match(outcome()!, /did not open/);
    assert.deepEqual(calls, ["connect", "connect", "disconnect"]);
  });
});

describe("a link that drops once it is up, in Chrome on Windows", () => {
  test("and is held, is given up on after 3 s and let go of, and the next attempt opens it", async () => {
    const { device, calls, drop, held, first } = await up();
    drop({ held: true });
    const { outcome, failed } = opening(device);
    await pass(3001);
    assert.deepEqual(failed, ["the device's services were not found within 3 s"]);
    await pass(3500 + REOPEN_MS + 10);
    assert.equal(outcome(), "open");
    assert.equal(held(), false);
    assert.deepEqual(first.losses, ["the device disconnected"]);
    assert.deepEqual(calls, ["connect", "disconnect", "connect", "connect", "found", "connect", "found"]);
  });

  test("and is not held, has its full time to find its services again", async () => {
    const { device, calls, drop, settings } = await up();
    drop();
    settings.findMs = 19_000;
    const { outcome, failed } = opening(device);
    await pass(19_100);
    assert.deepEqual([outcome(), failed, calls], ["open", [], ["connect", "found"]]);
  });

  test("and is held but answers, is used as it is", async () => {
    const { device, calls, drop } = await up();
    drop({ held: true, answers: true });
    const { outcome, failed } = opening(device);
    await pass(500);
    assert.deepEqual([outcome(), failed, calls], ["open", [], ["connect", "found"]]);
  });

  test("is given up on early only once: the attempt after has its full time", async () => {
    const { device, drop, settings } = await up();
    drop({ held: true, answers: true });
    settings.findMs = 19_000;
    const { outcome, failed } = opening(device);
    await pass(3000 + 3500 + 50 + 100 + 19_010);
    assert.equal(outcome(), "open");
    assert.deepEqual(failed, ["the device's services were not found within 3 s"]);
  });

  test("and is found again, then closed, is let go of after 4 s, and then has its full time", async () => {
    const { device, drop, settings } = await up();
    drop();
    const second = opening(device);
    await pass(600);
    await second.link.close();
    drop({ held: true, answers: true }); // with no link of the page's to drop
    settings.findMs = 19_800; // there at once, and slow, so it looks like one to let go of
    const { outcome, failed } = opening(device);
    await pass(4000 + 50 + 3500 + 50 + 100 + 19_800);
    assert.deepEqual([outcome(), failed], ["open", []]);
  });

  test("elsewhere has its full time", async () => {
    const { device, drop } = await up({}, "macOS");
    drop({ held: true });
    const { outcome } = opening(device, { attempts: 1 }, "macOS");
    await pass(19_999);
    assert.equal(outcome(), null);
    await pass(1);
    assert.match(outcome()!, /did not open within 20 s/);
  });

  test("whose services are never found is let go of, where no drop came before", async () => {
    const { device, drop } = chromeOnWindows({ connectMs: 100, findMs: 500 });
    drop({ held: true }); // from before this page looked
    const { outcome, failed } = opening(device);
    await pass(20_000 + 3500 + REOPEN_MS + 10);
    assert.equal(outcome(), "open");
    assert.deepEqual(failed, ["the link did not open within 20 s"]);
  });
});

describe("a good link that is closed, in Chrome on Windows", () => {
  for (const releaseMs of [3100, 54_100]) {
    test(`and kept up for ${releaseMs} ms more, is waited for by the next link, which does not fail`, async () => {
      const { device, first, calls } = await up({ releaseMs });
      await first.link.close();
      await pass(1000);
      calls.length = 0;
      const next = opening(device, { attempts: 1 });
      await pass(releaseMs - 1000 + REOPEN_MS - 1);
      assert.equal(next.outcome(), null);
      await pass(1);
      assert.equal(next.outcome(), "open");
      // One that is up for 4 s more might be held, and is let go of, once.
      const letGo = releaseMs > 5000 ? ["connect", "disconnect"] : [];
      assert.deepEqual(calls, [...letGo, "connect", "connect", "found", "connect", "found"]);
    });
  }

  test("and that has ended by the next link, costs it a lookup", async () => {
    const { device, first, calls } = await up();
    await first.link.close();
    await pass(10_000);
    calls.length = 0;
    const next = opening(device, { attempts: 1 });
    await pass(1100);
    assert.equal(next.outcome(), "open");
    assert.equal(calls.includes("disconnect"), false);
  });

  test("leaves the next link its full time, as a passkey needs", async () => {
    const { device, first, settings } = await up({ releaseMs: 11_000 });
    await first.link.close();
    settings.findMs = 19_800;
    const next = opening(device, { attempts: 1 });
    await pass(11_000 + 50 + 100 + 19_800);
    assert.equal(next.outcome(), "open");
  });

  test("and that Windows opens again and holds, is let go of after 4 s", async () => {
    const { device, first, calls, drop } = await up(); // a Verisense ends the link as the page closes it
    await first.link.close();
    drop({ held: true });
    await pass(1000);
    calls.length = 0;
    const next = opening(device, { attempts: 1 });
    await pass(4000 + 50 + 3500 - 50 + REOPEN_MS - 1);
    assert.equal(next.outcome(), null);
    await pass(1);
    assert.equal(next.outcome(), "open");
    assert.deepEqual(calls, ["connect", "disconnect", "connect", "connect", "found", "connect", "found"]);
  });

  test("and that Windows holds, but is not there at once, is let go of after the attempt's 20 s", async () => {
    const { device, first, drop } = await up({ heldConnectMs: 196 }); // it could be a new link, and a passkey typed
    await first.link.close();
    drop({ held: true });
    await pass(1000);
    const next = opening(device, { attempts: 1 });
    await pass(196 + 20_000 + 3500 + REOPEN_MS - 1);
    assert.equal(next.outcome(), null);
    await pass(1);
    assert.equal(next.outcome(), "open");
  });

  test("and that Windows still holds minutes later, is let go of after 4 s", async () => {
    const { device, first, drop } = await up();
    await first.link.close();
    drop({ held: true });
    await pass(100_000);
    const next = opening(device, { attempts: 1 });
    await pass(4000 + 3500 + REOPEN_MS - 1);
    assert.equal(next.outcome(), null);
    await pass(1);
    assert.equal(next.outcome(), "open");
  });

  test("and that has ended, cuts a new one that is quick to open short no more than once", async () => {
    const { device, first, settings, calls } = await up();
    await first.link.close();
    await pass(60_000);
    Object.assign(settings, { connectMs: 20, findMs: 19_800 });
    calls.length = 0;
    const next = opening(device, { attempts: 1 });
    await pass(20 + 4000 + 3500 + 50 + 20 + 19_800);
    assert.equal(next.outcome(), "open");
    assert.equal(calls.filter((c) => c === "disconnect").length, 1);
  });

  test("is waited for though not there at once, and a refusal after it does not fail the attempt", async () => {
    const { device, first, refuse } = await up({ releaseMs: 3100, endingConnectMs: 46 });
    await first.link.close();
    const next = opening(device, { attempts: 1 });
    await pass(3100);
    refuse();
    await pass(50 + REOPEN_MS);
    assert.equal(next.outcome(), "open");
  });

  test("and that has ended, is not connected to again for a link closed as the connection is refused", async () => {
    const { device, first, calls, leave, refuse, comeBack } = await up();
    await first.link.close();
    await pass(10_000);
    leave();
    calls.length = 0;
    const next = opening(device, { attempts: 1 });
    await pass(1000);
    refuse();
    comeBack();
    await pass(10); // in the pause before the one more connection
    await next.link.close();
    await pass(5000);
    assert.match(next.outcome()!, /closed while it opened/);
    assert.equal(calls.filter((c) => c === "connect").length, 1);
  });

  // Found at once, found before the older one gives up, and found after.
  for (const findMs of [0, 500, 5000]) {
    test(`and that has ended, is opened by a later link, which the older one leaves alone (${findMs} ms to find)`, async () => {
      const { device, first, settings, leave, comeBack } = await up();
      await first.link.close();
      await pass(10_000);
      leave();
      settings.findMs = findMs;
      const older = opening(device, { attempts: 3, openTimeoutMs: 3000 });
      await pass(500);
      const next = opening(device, { attempts: 1 });
      await pass(500);
      comeBack();
      await pass(100 + findMs + 1000);
      assert.match(older.outcome()!, /another link to Verisense-00-FAKE has begun to open/);
      assert.equal(next.outcome(), "open");
      await older.link.close(); // as a host does with one that failed
      await pass(100);
      assert.equal(device.gatt!.connected, true);
      assert.deepEqual(next.losses, []);
      await next.link.close(); // still the later one's to close
      assert.equal(device.gatt!.connected, false);
    });
  }

  test("is waited for, and a refusal of the connection after it does not fail the attempt", async () => {
    const { device, first, refuse } = await up({ releaseMs: 3100 });
    await first.link.close();
    const next = opening(device, { attempts: 1 });
    await pass(3100);
    refuse();
    await pass(50 + REOPEN_MS - 1);
    assert.equal(next.outcome(), null);
    await pass(1);
    assert.equal(next.outcome(), "open");
  });

  test("is followed by no more than one more connection if that is refused too", async () => {
    const { device, first, refuse, calls } = await up();
    await first.link.close();
    await pass(10_000);
    calls.length = 0;
    refuse();
    refuse();
    const next = opening(device, { attempts: 1 });
    await pass(100);
    assert.equal(next.outcome(), "Connection attempt failed.");
    assert.deepEqual(calls, ["connect", "connect"]);
  });

  // 86 to 325 ms where the device missed the start of the link, and 7.7 to 8.0 s where it was not there.
  for (const [afterMs, again] of [[325, true], [1999, true], [2000, false], [7700, false]] as const) {
    test(`and that has ended, is ${again ? "" : "not "}connected to again after a refusal that took ${afterMs} ms`, async () => {
      const { device, first, refuse, calls } = await up();
      await first.link.close();
      await pass(10_000);
      calls.length = 0;
      refuse(afterMs);
      const next = opening(device, { attempts: 1 });
      await pass(afterMs + REOPEN_MS);
      assert.equal(next.outcome(), again ? "open" : "Connection attempt failed.");
      if (!again) assert.deepEqual(calls, ["connect"]);
    });
  }

  test("and that has ended, is followed by no other connection where the host cancels one itself", async () => {
    const { device, first, refuse, calls } = await up();
    await first.link.close();
    await pass(10_000);
    calls.length = 0;
    refuse(100, "The GATT connect attempt was cancelled.");
    const next = opening(device, { attempts: 1 });
    await pass(100 + REOPEN_MS);
    assert.equal(next.outcome(), "The GATT connect attempt was cancelled.");
    assert.deepEqual(calls, ["connect"]);
  });

  test("elsewhere is not waited for", async () => {
    const { device, first, calls } = await up({}, "macOS");
    await first.link.close();
    calls.length = 0;
    const next = opening(device, { attempts: 1 }, "macOS");
    await pass(600);
    assert.equal(next.outcome(), "open");
    assert.deepEqual(calls, ["connect", "found"]);
  });
});

describe("a held link that was let go of, until Windows ends it", () => {
  /** A device's link is held, and a link of one attempt has given up on it and let go. */
  async function letGo(releaseMs: number, settings: Settings = {}) {
    const fake = await up({ releaseMs, ...settings });
    fake.drop({ held: true });
    const { outcome } = opening(fake.device, { attempts: 1 });
    await pass(3000);
    assert.match(outcome()!, /services were not found within 3 s/);
    fake.calls.length = 0;
    return fake;
  }

  // As measured: a device that is not paired, and three times a paired one. The last two are longer than an
  // attempt may take to open, and than all three of one link's.
  for (const releaseMs of [3100, 5200, 19_900, 57_400]) {
    test(`after ${releaseMs} ms, is connected to as soon as it has ended, in one attempt`, async () => {
      const { device, calls } = await letGo(releaseMs);
      const { outcome, losses } = opening(device, { attempts: 1 });
      await pass(releaseMs + REOPEN_MS - 1);
      assert.equal(outcome(), null);
      await pass(1);
      assert.equal(outcome(), "open");
      assert.deepEqual(calls, ["connect", "connect", "found", "connect", "found"]);
      assert.deepEqual(losses, [], "the old link's end is no loss of this one");
    });
  }

  test("by the time of the next attempt, costs it a lookup", async () => {
    const { device, calls } = await letGo(3100);
    await pass(4000);
    const { outcome } = opening(device, { attempts: 1 });
    await pass(1100);
    assert.equal(outcome(), "open");
    assert.deepEqual(calls, ["connect", "found", "connect", "found"]);
  });

  test("is waited for even where the page is not connected to it at once", async () => {
    const { device, calls } = await letGo(3100, { endingConnectMs: 46 });
    const { outcome } = opening(device, { attempts: 1 });
    await pass(3100 + REOPEN_MS - 1);
    assert.equal(outcome(), null);
    await pass(1);
    assert.equal(outcome(), "open");
    assert.equal(calls.includes("disconnect"), false, "not let go of a second time");
  });

  test("is followed by a connection that drops as it opens, which is let go of in turn", async () => {
    // The page's connections: 1 the link that was up, 2 the one given up on, 3 the new one.
    const { device, calls } = await letGo(3100, { dropping: [3] });
    await pass(4000);
    const { outcome } = opening(device, { attempts: 1 });
    await pass(DROPPED_MS + REOPEN_MS - 1);
    assert.equal(outcome(), null);
    await pass(1);
    assert.equal(outcome(), "open", "in the one attempt");
    assert.equal(calls.filter((c) => c === "disconnect").length, 1);
  });

  // Just after the drop, one that Windows held took 161 ms to connect to on the bench.
  for (const heldConnectMs of [0, 161]) {
    test(`is followed by two that drop as they open, each let go of after 4 s (${heldConnectMs} ms to connect)`, async () => {
      const { device, settings } = await letGo(3100, { dropping: [3, 6] });
      settings.heldConnectMs = heldConnectMs;
      await pass(4000);
      const { outcome } = opening(device, { attempts: 1 });
      await pass(2 * (DROPPED_MS + heldConnectMs) + 50 + REOPEN_MS - 1);
      assert.equal(outcome(), null);
      await pass(1);
      assert.equal(outcome(), "open");
    });
  }

  test("fails the attempt at the third that drops as it opens, which is let go of as well", async () => {
    const { device, held } = await letGo(3100, { dropping: [3, 6, 9] });
    await pass(4000);
    const { outcome, failed } = opening(device, { attempts: 2 });
    await pass(2 * (DROPPED_MS + 50) + 105);
    assert.deepEqual(failed, ["GATT Server is disconnected. Cannot retrieve services."]);
    await pass(500);
    assert.equal(held(), false);
    await pass(3100 + REOPEN_MS);
    assert.equal(outcome(), "open");
  });

  test("and on the last attempt too, so that the device can be found again, and has its full time", async () => {
    const { device, settings, held, calls } = await letGo(3100, { dropping: [3, 6, 9] });
    await pass(4000);
    const { outcome } = opening(device, { attempts: 1 });
    await pass(30_000);
    assert.match(outcome()!, /GATT Server is disconnected/);
    assert.deepEqual([held(), device.gatt!.connected], [false, false]);
    settings.findMs = 15_000;
    calls.length = 0;
    const next = opening(device, { attempts: 1 });
    await pass(100 + 15_000);
    assert.equal(next.outcome(), "open");
    assert.equal(calls.includes("disconnect"), false);
  });

  // As one can be whose passkey is cancelled, say.
  for (const lostAfterMs of [260, 6000]) {
    test(`fails the attempt at the third that is lost after ${lostAfterMs} ms, its services not found`, async () => {
      const { device, settings, calls, drop, first } = await up({ releaseMs: 3100 });
      await first.link.close();
      await pass(10_000);
      settings.findMs = 15_000;
      calls.length = 0;
      const { outcome } = opening(device, { attempts: 1 });
      for (let n = 1; n <= 3; n++) {
        await pass(100 + lostAfterMs);
        assert.equal(outcome(), null);
        drop();
        await pass(n < 3 ? 50 : 0);
      }
      assert.match(outcome()!, /GATT Server is disconnected/);
      assert.equal(calls.filter((c) => c === "connect").length, 4, "the letting go's too");
    });
  }

  test("that was let go of over 75 s ago is let go of again after 4 s, if there is one", async () => {
    const { device, drop } = await letGo(3100);
    await pass(76_000);
    drop({ held: true }); // Windows has opened another by itself since
    const { outcome } = opening(device, { attempts: 1 });
    await pass(4000 + 3100 + REOPEN_MS + 50);
    assert.equal(outcome(), "open");
  });

  test("is let go of after 3 s by a second link too, which began while the first looked", async () => {
    const { device, drop } = await up({ releaseMs: 3100 });
    drop({ held: true });
    await pass(1000);
    const older = opening(device, { attempts: 1 });
    await pass(1000);
    const newer = opening(device);
    await pass(3000);
    assert.match(older.outcome()!, /services were not found within 3 s/);
    assert.deepEqual(newer.failed, ["the device's services were not found within 3 s"]);
    await pass(500 + 3100 + REOPEN_MS);
    assert.equal(newer.outcome(), "open");
  });

  test("and an older link closed while it subscribes leaves the connection to the later one", async () => {
    const { device, settings, drop } = await up();
    drop();
    await pass(1000);
    settings.subscribeMs = 2000;
    const older = opening(device, { attempts: 1 });
    await pass(1000);
    settings.subscribeMs = 0;
    const newer = opening(device, { attempts: 1 });
    await pass(500);
    assert.deepEqual([older.outcome(), newer.outcome()], [null, "open"]);
    await older.link.close();
    await pass(3000);
    assert.notEqual(older.outcome(), "open");
    assert.deepEqual(newer.losses, []);
    assert.equal(device.gatt!.connected, true);
    await newer.link.close();
    assert.equal(device.gatt!.connected, false);
  });

  test("leaves the attempt after it its full time, as a passkey needs", async () => {
    const { device, settings } = await letGo(30_000);
    settings.findMs = 55_000;
    const { outcome } = opening(device, { attempts: 1, openTimeoutMs: 60_000 });
    await pass(30_000 + 50 + 100 + 55_000);
    assert.equal(outcome(), "open");
  });

  test("fails the attempt after 75 s, and the next goes on waiting", async () => {
    const { device } = await letGo(100_000);
    const { outcome, failed } = opening(device, { attempts: 2 });
    await pass(74_999);
    assert.deepEqual(failed, []);
    await pass(2);
    assert.deepEqual(failed, ["the computer still holds the last connection to Verisense-00-FAKE, after 75 s"]);
    await pass(25_000 + REOPEN_MS);
    assert.equal(outcome(), "open");
  });

  test("on a device out of reach, fails each attempt as it always does, and opens it once it is back", async () => {
    const { device, leave, comeBack } = await letGo(3100);
    await pass(4000);
    leave();
    const away = opening(device, { attempts: 2 });
    await pass(40_010);
    assert.match(away.outcome()!, /did not open within 20 s/);
    const { outcome } = opening(device);
    await pass(1000);
    comeBack();
    await pass(1300);
    assert.equal(outcome(), "open");
  });

  test("close() ends the wait at once, and the next link goes on with it", async () => {
    const { device } = await letGo(11_000);
    const { link, outcome } = opening(device);
    await pass(1000);
    await link.close();
    await pass(0);
    assert.match(outcome()!, /closed while it opened/);
    assert.equal(device.gatt!.connected, false);
    const next = opening(device, { attempts: 1 });
    await pass(10_000 + REOPEN_MS - 1);
    assert.equal(next.outcome(), null);
    await pass(1);
    assert.equal(next.outcome(), "open");
  });

  // Just after the page had closed its side, a connection took 4 to 430 ms.
  for (const endingConnectMs of [0, 46, 430]) {
    test(`is not taken to have ended when the page closes its own side, which ends the link (${endingConnectMs} ms to connect)`, async () => {
      const { device, calls } = await letGo(57_400, { endingConnectMs });
      const given = opening(device);
      await pass(30_000);
      device.gatt!.disconnect(); // as a host does that gives up on it
      calls.length = 0;
      await pass(50);
      assert.equal(given.outcome(), "Verisense-00-FAKE was disconnected while the link opened");
      assert.deepEqual(given.failed, [], "it is not tried again");
      await pass(1000);
      assert.deepEqual(calls, []);
      const next = opening(device, { attempts: 1 });
      await pass(27_400 - 1050 + REOPEN_MS - 1);
      assert.equal(next.outcome(), null);
      await pass(1);
      assert.equal(next.outcome(), "open");
    });
  }

  test("leaves a later link the time that a passkey needs, on the connection the older one made", async () => {
    const { device, settings, calls } = await letGo(3100);
    settings.findMs = 15_000;
    const older = opening(device);
    await pass(8000); // the new link is up at 3.25 s
    const next = opening(device, { attempts: 1 });
    calls.length = 0;
    await pass(15_000);
    assert.match(older.outcome()!, /another link to Verisense-00-FAKE has begun to open/);
    assert.equal(next.outcome(), "open");
    assert.equal(calls.includes("disconnect"), false);
  });

  test("and the late connection made to let go never closes the link of another", async () => {
    const { device, leave, comeBack, calls } = chromeOnWindows({ dropping: [1], connectMs: 100, findMs: 500 });
    opening(device, { attempts: 1 });
    await pass(103);
    leave(); // before the drop is known: the connection made to let go stays pending
    await pass(20);
    const next = opening(device, { attempts: 1 });
    await pass(2100);
    comeBack();
    await pass(1300);
    assert.equal(next.outcome(), "open");
    assert.equal(calls.some((c) => c.startsWith("disconnect")), false);
  });
});

test("an attempt that waits for the last link's end makes no connection once another has come and gone", async () => {
  // That one ends after 3.5 s, and the attempt connects again 50 ms later.
  for (const at of [3490, 3500, 3520, 3540]) {
    const { device, first, calls } = await up();
    await first.link.close();
    const next = opening(device, { attempts: 1 });
    await pass(at);
    calls.length = 0;
    const other = opening(device, { attempts: 1 });
    await pass(1);
    await other.link.close();
    await pass(100_000);
    assert.match(next.outcome()!, /another link .* has begun to open/, `${at} ms`);
    assert.equal(calls.filter((c) => c === "connect").length, 1, `the other's alone, at ${at} ms`);
    assert.equal(device.gatt!.connected, false, `${at} ms`);
  }
});

describe("a link opened while an older one is about to close", () => {
  for (const platform of ["Windows", "macOS"]) {
    for (const after of [0, 5, 400, 2000]) {
      test(`waits for that, and keeps its connection (${after} ms, on ${platform})`, async () => {
        const { device, first } = await up({}, platform);
        first.link.willClose!();
        const next = opening(device, { attempts: 1 }, platform);
        await pass(after);
        assert.equal(next.outcome(), null);
        await first.link.close();
        await pass(15_000);
        assert.equal(next.outcome(), "open");
        assert.deepEqual(next.losses, []);
        assert.equal(device.gatt!.connected, true);
        assert.deepEqual(first.losses, []);
      });
    }
  }

  test("waits no longer than 2.5 s, and has the connection from then on", async () => {
    const { device, first } = await up();
    first.link.willClose!();
    const next = opening(device, { attempts: 1 });
    await pass(2499);
    assert.equal(next.outcome(), null);
    await pass(1);
    assert.equal(next.outcome(), "open");
    await first.link.close();
    await pass(1000);
    assert.deepEqual(next.losses, []);
    assert.equal(device.gatt!.connected, true);
  });

  test("goes on at once where that one drops first", async () => {
    const { device, first, drop } = await up();
    first.link.willClose!();
    const next = opening(device, { attempts: 1 });
    await pass(100);
    drop();
    await pass(600);
    assert.equal(next.outcome(), "open");
    assert.deepEqual(next.losses, []);
  });

  test("and closed as it waits, never connects", async () => {
    const { device, first, calls } = await up();
    first.link.willClose!();
    const next = opening(device);
    await pass(100);
    await next.link.close();
    await first.link.close();
    calls.length = 0;
    await pass(10_000);
    assert.match(next.outcome()!, /closed while it opened/);
    assert.deepEqual(calls, []);
  });

  test("which one that was open before it does not keep up", async () => {
    const { device, first } = await up();
    const next = opening(device);
    await pass(600);
    assert.equal(next.outcome(), "open");
    first.link.willClose!();
    await first.link.close();
    assert.equal(device.gatt!.connected, false);
    assert.deepEqual(next.losses, ["the device disconnected"]);
  });
});

test("of two links closed as they open, one refused and the other connected, neither stays up", async () => {
  // Seen in Chrome: the second refused after 95 ms, and the first connected after 101 ms.
  for (const nth of [1, 2]) {
    for (const refusedMs of [60, 95, 105, 140]) {
      const { device } = chromeOnWindows({ connectMs: 101, findMs: 500 });
      const gatt = device.gatt!;
      const connect = gatt.connect.bind(gatt);
      let calls = 0;
      gatt.connect = async () => {
        if (++calls !== nth) return connect();
        await sleep(refusedMs);
        throw new Error("Connection Error: Connection attempt failed.");
      };
      const [one, two] = [opening(device, { attempts: 1 }), opening(device, { attempts: 1 })];
      await pass(20);
      await one.link.close();
      await two.link.close();
      await pass(1000);
      assert.ok(one.outcome() && two.outcome());
      assert.equal(gatt.connected, false, `number ${nth} refused after ${refusedMs} ms`);
    }
  }
});

describe("a link between two attempts to open", () => {
  for (const platform of ["Windows", "macOS"]) {
    test(`leaves the device to another that begins to open meanwhile, on ${platform}`, async () => {
      const { device, refuse, calls } = chromeOnWindows({ connectMs: 100, findMs: 500, elsewhere: platform !== "Windows" });
      refuse();
      const older = opening(device, { retryMs: 3000 }, platform);
      await pass(1000);
      assert.deepEqual(older.failed, ["Connection attempt failed."]);
      const later = opening(device, { attempts: 1 }, platform);
      await pass(600);
      assert.equal(later.outcome(), "open");
      await pass(5000);
      assert.equal(older.outcome(), "Connection attempt failed.");
      await older.link.close(); // as a host does with one that failed
      await pass(100);
      assert.equal(device.gatt!.connected, true);
      assert.deepEqual(later.losses, []);
      assert.equal(calls.filter((c) => c === "connect").length, 2);
      await later.link.close();
      assert.equal(device.gatt!.connected, false);
    });
  }

  test("tries again where the one that began meanwhile was on another device", async () => {
    const one = chromeOnWindows({ connectMs: 100, findMs: 500 });
    const two = chromeOnWindows({ connectMs: 100, findMs: 500 });
    one.refuse();
    const older = opening(one.device, { retryMs: 3000 });
    await pass(1000);
    const other = opening(two.device, { attempts: 1 });
    await pass(2000 + 600);
    assert.deepEqual([older.outcome(), other.outcome()], ["open", "open"]);
  });
});
