/**
 * Reconnecting after a lost link (C ABI 33): the `Reconnector` and `planStreamResume` through the
 * library, and `ReconnectingSession` against the recorded Shimmer3R (a `RecordedSensor`, which
 * lasts across the links a host opens to it): the link dropped mid-stream, a new link and session,
 * the stream put back as the status after says; tries that fail, overrun, are cancelled or run out;
 * the tries timed by the library's default policy on a test's clock; and a BLE link closed while it
 * connects ending that connect.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  DEFAULT_RECONNECT_POLICY,
  Reconnector,
  RecordedSensor,
  State,
  type Link,
  type ReconnectClock,
} from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { BleLink, bleLinkFactory, type BleDevice } from "../src/web.ts";
import {
  planStreamResume,
  ReconnectingSession,
  type ActivityAtDrop,
  type Reconnected,
  type ReconnectingSessionOptions,
  type StatusAfter,
} from "../src/logandstream.ts";
import { reportedErrors } from "./reportedErrors.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
/** Waits until `done` holds, checking every 20 ms, for up to `ms`: the recorded sensor's first
 * samples come about 300 ms after a stream starts, so a fixed wait of that length is a race. */
const until = async (done: () => boolean, ms = 5000) => {
  for (const end = Date.now() + ms; !done() && Date.now() < end; ) await sleep(20);
};

/** The recorded Shimmer3R: its handshake and stream, a status read, and streaming and logging. */
const device = async () =>
  new RecordedSensor(lib, [
    await trace("shimmer3r_session"),
    await trace("status_read_on_demand_while_ready"),
    await trace("streaming_and_logging_started_and_stopped"),
  ]);

/** Tries that come quickly, for a test on the platform's clock. */
const QUICK = { initialDelayMs: 20, retryDelayMs: 20, backoffFactor: 1, attemptTimeoutMs: 5000, settleMs: 100 };

/** A status frame for `failNext` (the ACK, then STATUS_RESPONSE and the Shimmer3R's two bytes):
 * RTC set and SD card present, and logging if asked. */
const status = (logging: boolean) => [0xff, 0x8a, 0x71, 0x24 | (logging ? 0x08 : 0), 0x00];

/** A link that never opens: its open() waits until close(), then rejects, as a pending connect ended
 * by a disconnect does. */
function pendingLink() {
  let closed = false;
  let fail = (_e: Error): void => {};
  const link: Link & { readonly closed: boolean } = {
    name: "pending",
    description: "Test",
    get closed() {
      return closed;
    },
    open: () => new Promise<void>((_resolve, reject) => (fail = reject)),
    write: () => Promise.reject(new Error("not open")),
    close: async () => {
      closed = true;
      fail(new Error("the connect was ended"));
    },
  };
  return link;
}

/** A link that fails to open at once. */
const refusingLink = (why = "out of range"): Link => ({
  name: "refusing",
  description: "Test",
  open: () => Promise.reject(new Error(why)),
  write: () => Promise.reject(new Error("not open")),
  close: async () => {},
});

/** What a ReconnectingSession told its hooks, and a promise for its next reconnect. */
function watch(options: ReconnectingSessionOptions = {}) {
  const seen: string[] = [];
  let reconnected: (r: Reconnected) => void = () => {};
  let next = new Promise<Reconnected>((r) => (reconnected = r));
  let ended: (why: string) => void = () => {};
  const over = new Promise<string>((r) => (ended = r));
  let samples = 0;
  const hooks: ReconnectingSessionOptions = {
    policy: QUICK,
    ...options,
    onSample: () => samples++,
    onDisconnected: (why) => seen.push(`disconnected ${why}`),
    onReconnecting: (attempt) => {
      seen.push(`reconnecting ${attempt}`);
      options.onReconnecting?.(attempt);
    },
    onAttemptFailed: (attempt, why) => seen.push(`failed ${attempt} ${why}`),
    onReconnected: (r) => {
      seen.push(`reconnected ${r.attempt} ${r.resume}`);
      const done = reconnected;
      next = new Promise<Reconnected>((res) => (reconnected = res));
      done(r);
    },
    onGaveUp: (why) => seen.push(`gave up ${why}`),
    onEnded: (why) => {
      seen.push(`ended ${why}`);
      ended(why);
    },
  };
  return {
    hooks,
    seen,
    next: () => next,
    over,
    samples: () => samples,
  };
}

// --- The Reconnector and planStreamResume ------------------------------------------------------

test("a Reconnector's first try is due after the policy's initial delay; its times are checked, and a closed one throws", () => {
  const r = new Reconnector(lib, 500);
  assert.equal(r.nextDeadline, 500 + DEFAULT_RECONNECT_POLICY.initialDelayMs);
  assert.deepEqual(r.tick(1499), [], "not yet due");
  assert.deepEqual(r.tick(1500), [{ kind: "start", attempt: 1 }]);
  assert.equal(r.nextDeadline, 1500 + DEFAULT_RECONNECT_POLICY.attemptTimeoutMs);
  assert.deepEqual(r.attemptFailed(1, 2000), [{ kind: "failed", attempt: 1, timedOut: false, nextDelayMs: 2000 }]);
  assert.deepEqual(r.cancel(), [{ kind: "finished", outcome: "cancelled" }]);
  assert.equal(r.nextDeadline, null);
  assert.throws(() => r.tick(1.5), RangeError);
  r.close();
  r.close();
  assert.throws(() => r.tick(5000), /closed/);
  assert.throws(() => new Reconnector(lib, 0, { initialDelayMs: -1 }), RangeError);
  assert.throws(() => new Reconnector(lib, 0, { maxAttempts: 1.5 }), RangeError);
});

test("a policy's limit on tries gives up; what it leaves out is the default's", () => {
  const r = new Reconnector(lib, 0, { initialDelayMs: 10, maxAttempts: 1 });
  assert.equal(r.nextDeadline, 10);
  r.tick(10);
  assert.deepEqual(r.attemptFailed(1, 20), [
    { kind: "failed", attempt: 1, timedOut: false, nextDelayMs: null },
    { kind: "finished", outcome: "gaveUp" },
  ]);
  r.close();
});

test("planStreamResume puts back a stream, and a log only when the status after says it ended", () => {
  const plan = (before: ActivityAtDrop, after: StatusAfter | null) => planStreamResume(lib, before, after);
  assert.equal(plan({ streaming: false, sdLogging: true }, { streaming: false, sdLogging: false }), "none");
  assert.equal(plan({ streaming: true, sdLogging: false }, { streaming: false, sdLogging: false }), "startStreaming");
  assert.equal(plan({ streaming: true, sdLogging: true }, { streaming: false, sdLogging: true }), "startStreaming");
  assert.equal(plan({ streaming: true, sdLogging: true }, { streaming: false, sdLogging: false }), "startStreamingAndLogging");
  assert.equal(plan({ streaming: true, sdLogging: true }, null), "startStreaming", "never a second log on a guess");
  assert.equal(plan({ streaming: true, sdLogging: false }, { streaming: true, sdLogging: null }), "none", "it never stopped");
});

// --- ReconnectingSession -----------------------------------------------------------------------

test("a link dropped mid-stream is reconnected on a new link, and the stream comes back", async () => {
  const sensor = await device();
  const links: Link[] = [];
  const w = watch();
  const rs = new ReconnectingSession(lib, () => (links.push(sensor.link()), links.at(-1)!), w.hooks);
  try {
    await rs.start();
    const first = rs.session!;
    await first.startStreaming();
    await until(() => w.samples() > 0);
    assert.ok(w.samples() > 0);
    sensor.drop("out of range");
    assert.equal(rs.session, null, "no session while reconnecting");
    assert.ok(rs.reconnecting);
    const back = await w.next();
    assert.equal(back.attempt, 1);
    assert.deepEqual(back.before, { streaming: true, sdLogging: false });
    assert.equal(back.resume, "startStreaming");
    assert.equal(back.resumeError, null);
    assert.equal(rs.session, back.session);
    assert.notEqual(back.session, first);
    assert.equal(back.session.state, State.STREAMING);
    assert.equal(links.length, 2, "a new link for the try");
    const before = w.samples();
    await until(() => w.samples() > before);
    assert.ok(w.samples() > before, "samples again");
    assert.deepEqual(w.seen, ["disconnected out of range", "reconnecting 1", "reconnected 1 startStreaming"]);
    assert.equal(rs.reconnecting, false);
  } finally {
    await rs.close();
  }
  assert.equal(rs.ended, "the session was closed");
});

test("streaming and logging when lost, and the log ended too: both are started again", async () => {
  const sensor = await device();
  sensor.failNext(0x72, status(true)); // the handshake's status: logging
  const w = watch();
  const rs = new ReconnectingSession(lib, () => sensor.link(), w.hooks);
  try {
    await rs.start();
    assert.equal(rs.session!.status?.sdLogging, true);
    await rs.session!.startStreaming();
    sensor.drop();
    // The status after: the recorded one, which says the log has ended.
    const back = await w.next();
    assert.deepEqual(back.before, { streaming: true, sdLogging: true });
    assert.equal(back.resume, "startStreamingAndLogging");
    assert.equal(sensor.writes.at(-1)![0], 0x70, "START_SDBT");
    assert.equal(back.session.state, State.STREAMING);
  } finally {
    await rs.close();
  }
});

test("streaming and logging when lost, and the log went on: only the stream is started", async () => {
  const sensor = await device();
  sensor.failNext(0x72, status(true));
  let sessions = 0;
  const w = watch();
  const rs = new ReconnectingSession(
    lib,
    () => {
      // The reconnect's handshake and its status read both say the log runs on.
      if (++sessions === 2) {
        sensor.failNext(0x72, status(true));
        sensor.failNext(0x72, status(true));
      }
      return sensor.link();
    },
    w.hooks,
  );
  try {
    await rs.start();
    await rs.session!.startStreaming();
    sensor.drop();
    const back = await w.next();
    assert.equal(back.resume, "startStreaming");
    assert.equal(sensor.writes.at(-1)![0], 0x07, "START_STREAMING, not START_SDBT");
    assert.equal(back.session.status?.sdLogging, true);
  } finally {
    await rs.close();
  }
});

test("a session that was not streaming comes back READY, and nothing is sent to put anything back", async () => {
  const sensor = await device();
  const w = watch();
  const rs = new ReconnectingSession(lib, () => sensor.link(), w.hooks);
  try {
    await rs.start();
    await rs.session!.startStreaming();
    await rs.session!.stopStreaming();
    sensor.drop();
    const back = await w.next();
    assert.equal(back.resume, "none");
    assert.equal(back.session.state, State.READY);
  } finally {
    await rs.close();
  }
});

test("tries that fail are retried as the policy says, and it gives up after its last", async () => {
  const sensor = await device();
  let opened = 0;
  const w = watch({ policy: { ...QUICK, maxAttempts: 3 } });
  const rs = new ReconnectingSession(lib, () => (++opened === 1 ? sensor.link() : refusingLink()), w.hooks);
  await rs.start();
  sensor.drop("switched off");
  const why = await w.over;
  assert.match(why, /^gave up reconnecting after 3 tries: the link did not open: out of range$/);
  assert.deepEqual(w.seen, [
    "disconnected switched off",
    "reconnecting 1",
    "failed 1 the link did not open: out of range",
    "reconnecting 2",
    "failed 2 the link did not open: out of range",
    "reconnecting 3",
    "failed 3 the link did not open: out of range",
    `gave up ${why}`,
    `ended ${why}`,
  ]);
  assert.equal(rs.session, null);
  assert.equal(rs.ended, why);
  assert.equal(rs.reconnecting, false);
  await rs.close();
});

test("a try that overruns is abandoned and its link closed, and the next connects", async () => {
  const sensor = await device();
  const pending = pendingLink();
  let opened = 0;
  // Longer than the recorded handshake (about 2.6 s), which the next try runs.
  const w = watch({ policy: { ...QUICK, attemptTimeoutMs: 4000 } });
  const rs = new ReconnectingSession(
    lib,
    () => {
      opened++;
      return opened === 2 ? pending : sensor.link();
    },
    w.hooks,
  );
  try {
    await rs.start();
    await rs.session!.startStreaming();
    sensor.drop();
    const back = await w.next();
    assert.ok(pending.closed, "the overrun try's link was closed");
    assert.equal(back.attempt, 2);
    assert.equal(back.resume, "startStreaming");
    assert.deepEqual(w.seen, [
      "disconnected the link dropped",
      "reconnecting 1",
      "failed 1 try 1 took too long, and was abandoned",
      "reconnecting 2",
      "reconnected 2 startStreaming",
    ]);
  } finally {
    await rs.close();
  }
});

test("cancelReconnect() abandons the try under way and ends it; close() is never reconnected", async () => {
  const sensor = await device();
  const pending = pendingLink();
  let opened = 0;
  let rs: ReconnectingSession | null = null;
  const w = watch({ onReconnecting: () => setTimeout(() => rs!.cancelReconnect(), 10) });
  rs = new ReconnectingSession(lib, () => (++opened === 1 ? sensor.link() : pending), w.hooks);
  await rs.start();
  sensor.drop();
  await sleep(150);
  assert.ok(pending.closed, "the try's link was closed");
  assert.equal(rs.reconnecting, false);
  assert.equal(rs.session, null);
  assert.equal(rs.ended, "the reconnect was cancelled");
  assert.deepEqual(w.seen, ["disconnected the link dropped", "reconnecting 1"], "no onEnded for a cancel");
  await rs.close();

  // Closed while connected: no loss, no try.
  const quiet = watch();
  let made = 0;
  const other = await device();
  const closing = new ReconnectingSession(lib, () => (made++, other.link()), quiet.hooks);
  await closing.start();
  await closing.close();
  await sleep(100);
  assert.equal(made, 1);
  assert.deepEqual(quiet.seen, []);
  await assert.rejects(closing.start(), /closed/);
});

test("with reconnecting off, a loss ends it as a ShimmerSession's would", async () => {
  const sensor = await device();
  const w = watch();
  let made = 0;
  const rs = new ReconnectingSession(lib, () => (made++, sensor.link()), w.hooks);
  await rs.start();
  rs.enabled = false;
  sensor.drop("rebooting");
  assert.equal(await w.over, "rebooting");
  assert.deepEqual(w.seen, ["disconnected rebooting", "ended rebooting"]);
  assert.equal(made, 1);
  assert.equal(rs.reconnecting, false);
  await rs.close();
});

test("a first link that does not open rejects start(), and nothing is reconnected", async () => {
  const w = watch();
  let made = 0;
  const rs = new ReconnectingSession(lib, () => (made++, refusingLink("no such device")), w.hooks);
  await assert.rejects(rs.start(), /the link did not open: no such device/);
  await sleep(100);
  assert.equal(made, 1);
  assert.deepEqual(w.seen, []);
  await rs.close();
});

/** A clock a test moves: timers run in order of their time as `advance` passes it. */
class TestClock implements ReconnectClock {
  time = 0;
  private timers: { at: number; run: () => void; id: number }[] = [];
  private nextId = 1;

  now(): number {
    return this.time;
  }

  setTimeout(run: () => void, ms: number): unknown {
    const id = this.nextId++;
    this.timers.push({ at: this.time + ms, run, id });
    return id;
  }

  clearTimeout(timer: unknown): void {
    this.timers = this.timers.filter((t) => t.id !== timer);
  }

  /** The time of the next timer, or null. */
  get next(): number | null {
    return this.timers.length === 0 ? null : Math.min(...this.timers.map((t) => t.at));
  }

  /** Moves to the next timer and runs it, then lets the promises it started settle. */
  async step(): Promise<number> {
    const at = this.next;
    if (at === null) throw new Error("no timer");
    const t = this.timers.find((x) => x.at === at)!;
    this.timers = this.timers.filter((x) => x !== t);
    this.time = at;
    t.run();
    for (let i = 0; i < 10; i++) await new Promise((r) => setImmediate(r));
    return at;
  }
}

test("the tries follow the library's default policy on the reconnect's clock: 1 s, then 2, 4, 8, 15 s apart", async () => {
  const sensor = await device();
  const clock = new TestClock();
  clock.time = 10000;
  let opened = 0;
  const tries: number[] = [];
  const w = watch({ policy: undefined, clock, onReconnecting: () => tries.push(clock.time) });
  const rs = new ReconnectingSession(lib, () => (++opened === 1 ? sensor.link() : refusingLink()), w.hooks);
  await rs.start();
  sensor.drop();
  for (let i = 0; i < 6; i++) await clock.step();
  assert.deepEqual(
    tries.map((t) => t - 10000),
    [1000, 3000, 7000, 15000, 30000, 45000],
  );
  assert.ok(rs.reconnecting, "until cancelled");
  rs.cancelReconnect();
  assert.equal(clock.next, null, "no timer left");
  await rs.close();
});

/** A stand-in for a Web Bluetooth device whose connect waits until a disconnect ends it. */
function slowDevice() {
  let disconnects = 0;
  let endConnect = (): void => {};
  const device: BleDevice = {
    id: "slow",
    name: "Shimmer3R-SLOW",
    gatt: {
      connected: false,
      connect: () =>
        new Promise((_resolve, reject) => {
          endConnect = () => reject(Object.assign(new Error("Connection attempt aborted"), { name: "AbortError" }));
        }),
      disconnect: () => {
        disconnects++;
        endConnect();
      },
      getPrimaryService: () => Promise.reject(new Error("not connected")),
    },
    addEventListener: () => {},
    removeEventListener: () => {},
  };
  return { device, disconnects: () => disconnects };
}

test("a BLE link closed while it connects ends the connect, and its open() rejects", async () => {
  const slow = slowDevice();
  const make = bleLinkFactory(slow.device, { attempts: 1 });
  const link = await make();
  assert.ok(link instanceof BleLink);
  assert.notEqual(await make(), link, "a new link each time");
  const opening = link.open(
    () => {},
    () => {},
  );
  await sleep(10);
  await link.close();
  await assert.rejects(opening, /aborted|closed while it opened/);
  assert.equal(slow.disconnects(), 1);
});

// --- What a host's handlers throw --------------------------------------------------------------

/** Handlers that note each call, then throw. */
function throwing(name: string, seen: string[]): ReconnectingSessionOptions {
  const fail = (what: string) => {
    seen.push(what);
    throw new Error(`${name}: ${what}`);
  };
  return {
    onDisconnected: () => fail("disconnected"),
    onReconnecting: (attempt) => fail(`reconnecting ${attempt}`),
    onAttemptFailed: (attempt) => fail(`failed ${attempt}`),
    onReconnected: () => fail("reconnected"),
    onGaveUp: () => fail("gave up"),
    onEnded: () => fail("ended"),
  };
}

test("a reconnect whose handlers throw every time is reported, and still connects", async () => {
  const reported = reportedErrors();
  const sensor = await device();
  const seen: string[] = [];
  let opened = 0;
  const rs = new ReconnectingSession(lib, () => (++opened === 2 ? refusingLink() : sensor.link()), {
    ...throwing("reconnecting", seen),
    policy: QUICK,
  });
  try {
    await rs.start();
    sensor.drop("out of range");
    await until(() => seen.includes("reconnected"));
    const told = ["disconnected", "reconnecting 1", "failed 1", "reconnecting 2", "reconnected"];
    assert.deepEqual(seen, told);
    assert.deepEqual(reported("reconnecting: "), told.map((what) => `reconnecting: ${what}`));
    assert.equal(rs.session?.state, State.READY);
  } finally {
    await rs.close();
  }
});

test("a reconnect that gives up says that it ended, though onGaveUp throws", async () => {
  const reported = reportedErrors();
  const sensor = await device();
  const seen: string[] = [];
  let opened = 0;
  const rs = new ReconnectingSession(lib, () => (++opened === 1 ? sensor.link() : refusingLink()), {
    ...throwing("giving up", seen),
    policy: { ...QUICK, maxAttempts: 1 },
  });
  await rs.start();
  sensor.drop("switched off");
  await until(() => seen.includes("ended"));
  assert.deepEqual(seen, ["disconnected", "reconnecting 1", "failed 1", "gave up", "ended"]);
  assert.equal(reported("giving up: ").length, 5);
  assert.match(rs.ended ?? "", /^gave up reconnecting after 1 try/);
  await rs.close();
});
