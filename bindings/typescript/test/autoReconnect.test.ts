/**
 * `startAutoReconnect`: a reconnect run over timers for a host that makes its own tries, timed by
 * the library's `Reconnector` on a test's clock: the default policy's waits, a try that connects, one
 * that overruns and is abandoned, one that connects after it was given up on (also after another
 * reconnected), cancelling, a policy that gives up, and a host's handlers that throw.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { startAutoReconnect, type ReconnectClock } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));

const settle = async () => {
  for (let i = 0; i < 10; i++) await new Promise((r) => setImmediate(r));
};

/** A clock a test moves: timers run in order of their time. */
class TestClock implements ReconnectClock {
  time = 10000;
  private timers: { at: number; run: () => void; id: number }[] = [];
  private nextId = 1;
  now = (): number => this.time;
  setTimeout = (run: () => void, ms: number): unknown => {
    const id = this.nextId++;
    this.timers.push({ at: this.time + ms, run, id });
    return id;
  };
  clearTimeout = (timer: unknown): void => {
    this.timers = this.timers.filter((t) => t.id !== timer);
  };
  get next(): number | null {
    return this.timers.length === 0 ? null : Math.min(...this.timers.map((t) => t.at));
  }
  /** Moves to the next timer and runs it, then lets the promises it started settle. Returns the
   * time since the loss. */
  async step(): Promise<number> {
    const at = this.next;
    if (at === null) throw new Error("no timer");
    const t = this.timers.find((x) => x.at === at)!;
    this.timers = this.timers.filter((x) => x !== t);
    this.time = at;
    t.run();
    await settle();
    return at - 10000;
  }
}

/** A try the test ends by hand. */
function gate() {
  let resolve = (): void => {};
  let reject = (_e: unknown): void => {};
  const wait = new Promise<void>((res, rej) => ((resolve = res), (reject = rej)));
  return { wait, resolve, reject };
}

test("the tries follow the library's default policy, 1 s after the loss then 2, 4, 8 and 15 s apart, until one connects", async () => {
  const clock = new TestClock();
  const tries: number[] = [];
  const failed: string[] = [];
  const run = startAutoReconnect(lib, {
    clock,
    attempt: async ({ attempt }) => {
      tries.push(clock.time - 10000);
      if (attempt < 6) throw new Error(`out of range ${attempt}`);
    },
    onAttemptFailed: ({ attempt, error, timedOut, nextDelayMs }) =>
      failed.push(`${attempt} ${(error as Error).message} ${timedOut} ${nextDelayMs}`),
  });
  for (let i = 0; i < 6; i++) await clock.step();
  assert.deepEqual(tries, [1000, 3000, 7000, 15000, 30000, 45000]);
  assert.deepEqual(failed, [
    "1 out of range 1 false 2000",
    "2 out of range 2 false 4000",
    "3 out of range 3 false 8000",
    "4 out of range 4 false 15000",
    "5 out of range 5 false 15000",
  ]);
  const result = await run.done;
  assert.equal(result.outcome, "connected");
  assert.equal(result.attempts, 6);
  assert.equal(result.elapsedMs, 45000);
  assert.equal((result.lastError as Error).message, "out of range 5");
  assert.equal(clock.next, null, "no timer left");
});

test("a try that overruns is abandoned, reported as timed out, and another follows", async () => {
  const clock = new TestClock();
  const seen: string[] = [];
  const first = gate();
  const run = startAutoReconnect(lib, {
    clock,
    policy: { attemptTimeoutMs: 500, settleMs: 100, retryDelayMs: 50, backoffFactor: 1 },
    attempt: ({ attempt }) => {
      seen.push(`start ${attempt} at ${clock.time - 10000}`);
      return attempt === 1 ? first.wait : Promise.resolve();
    },
    abandon: ({ attempt, reason, late }) => {
      seen.push(`abandon ${attempt} ${reason} late=${late}`);
      // Stopping the try makes its connect reject, as a closed link does.
      if (!late) first.reject(new Error("the connect was ended"));
    },
    onAttemptFailed: ({ attempt, error, timedOut }) => seen.push(`failed ${attempt} timedOut=${timedOut} error=${error}`),
  });
  await clock.step(); // the first try, at 1 s
  await clock.step(); // its timeout, 500 ms on
  assert.deepEqual(seen.slice(0, 2), ["start 1 at 1000", "abandon 1 timeout late=false"]);
  while (clock.next !== null) await clock.step();
  const result = await run.done;
  assert.ok(seen.includes("failed 1 timedOut=true error=null"), seen.join("; "));
  assert.equal(result.outcome, "connected");
  assert.equal(result.attempts, 2);
  assert.equal(result.lastError, undefined, "a try that overran left no error of its own");
  assert.ok(seen.some((s) => s.startsWith("start 2 at ")), seen.join("; "));
});

test("a try that connects after it was given up on is handed back to be closed", async () => {
  const clock = new TestClock();
  const seen: string[] = [];
  const first = gate();
  const second = gate();
  let started = 0;
  const run = startAutoReconnect(lib, {
    clock,
    policy: { attemptTimeoutMs: 500, settleMs: 100, retryDelayMs: 50, backoffFactor: 1 },
    attempt: ({ attempt }) => {
      started = attempt;
      return attempt === 1 ? first.wait : second.wait;
    },
    abandon: ({ attempt, reason, late }) => seen.push(`abandon ${attempt} ${reason} late=${late}`),
  });
  await clock.step();
  await clock.step(); // the first try times out; this host does not stop it
  assert.deepEqual(seen, ["abandon 1 timeout late=false"]);
  // It connects after all, once given up on.
  first.resolve();
  await settle();
  assert.deepEqual(seen, ["abandon 1 timeout late=false", "abandon 1 timeout late=true"]);
  while (started < 2) await clock.step();
  second.resolve();
  await settle();
  const result = await run.done;
  assert.equal(result.outcome, "connected");
  assert.equal(result.attempts, 2);
});

test("cancel abandons the try under way and ends it; a try that connects afterwards is handed back", async () => {
  const clock = new TestClock();
  const seen: string[] = [];
  const first = gate();
  const run = startAutoReconnect(lib, {
    clock,
    attempt: () => first.wait,
    abandon: ({ attempt, reason, late }) => seen.push(`abandon ${attempt} ${reason} late=${late}`),
  });
  await clock.step();
  run.cancel();
  const result = await run.done;
  assert.equal(result.outcome, "cancelled");
  assert.equal(result.attempts, 1);
  assert.deepEqual(seen, ["abandon 1 cancelled late=false"]);
  assert.equal(clock.next, null, "no timer left");
  first.resolve();
  await settle();
  assert.deepEqual(seen, ["abandon 1 cancelled late=false", "abandon 1 cancelled late=true"]);
  run.cancel(); // again: nothing
});

test("a try given up on that connects after another reconnected is handed back as timed out, not cancelled", async () => {
  const clock = new TestClock();
  const seen: string[] = [];
  const first = gate();
  let started = 0;
  const run = startAutoReconnect(lib, {
    clock,
    policy: { attemptTimeoutMs: 500, settleMs: 100, retryDelayMs: 50, backoffFactor: 1 },
    attempt: async ({ attempt }) => {
      started = attempt;
      if (attempt === 1) return first.wait;
    },
    abandon: ({ attempt, reason, late }) => seen.push(`abandon ${attempt} ${reason} late=${late}`),
  });
  while (started < 2) await clock.step();
  const result = await run.done;
  assert.equal(result.outcome, "connected");
  // The first try, given up on for its time, connects once the second has reconnected: the host
  // is told why it was given up on, so it can tell it from a try the user cancelled.
  first.resolve();
  await settle();
  assert.deepEqual(seen, ["abandon 1 timeout late=false", "abandon 1 timeout late=true"]);
});

test("a host's handler that throws, or rejects, does not stop the reconnect", async () => {
  const clock = new TestClock();
  const failed: number[] = [];
  const unhandled: unknown[] = [];
  const onUnhandled = (e: unknown): void => void unhandled.push(e);
  process.on("unhandledRejection", onUnhandled);
  try {
    const hung = gate();
    let started = 0;
    const run = startAutoReconnect(lib, {
      clock,
      policy: { attemptTimeoutMs: 500, settleMs: 100, retryDelayMs: 50, backoffFactor: 1 },
      attempt: async ({ attempt }) => {
        started = attempt;
        if (attempt === 1) throw new Error("refused");
        if (attempt === 2) return hung.wait;
      },
      abandon: async () => {
        throw new Error("the host's abandon rejected");
      },
      onAttemptFailed: ({ attempt }) => {
        failed.push(attempt);
        throw new Error("the host's onAttemptFailed threw");
      },
    });
    while (started < 3) await clock.step();
    const result = await run.done;
    assert.equal(result.outcome, "connected");
    assert.equal(result.attempts, 3);
    assert.deepEqual(failed, [1, 2]);
    await settle();
    assert.deepEqual(unhandled, []);
  } finally {
    process.off("unhandledRejection", onUnhandled);
  }
});

test("cancelled before the first try, it starts none", async () => {
  const clock = new TestClock();
  let started = 0;
  const run = startAutoReconnect(lib, { clock, attempt: async () => void started++ });
  run.cancel();
  assert.deepEqual(await run.done, { outcome: "cancelled", attempts: 0, elapsedMs: 0, lastError: undefined });
  assert.equal(started, 0);
  assert.equal(clock.next, null);
});

test("a policy with a limit gives up after its tries, with the last error", async () => {
  const clock = new TestClock();
  const delays: (number | null)[] = [];
  const run = startAutoReconnect(lib, {
    clock,
    policy: { maxAttempts: 2 },
    attempt: ({ attempt }) => {
      if (attempt === 2) throw new Error("thrown, not rejected"); // a try that throws at once fails too
      return Promise.reject(new Error("refused"));
    },
    onAttemptFailed: ({ nextDelayMs }) => delays.push(nextDelayMs),
  });
  while (clock.next !== null) await clock.step();
  const result = await run.done;
  assert.equal(result.outcome, "gaveUp");
  assert.equal(result.attempts, 2);
  assert.equal((result.lastError as Error).message, "thrown, not rejected");
  assert.deepEqual(delays, [2000, null]);
});
