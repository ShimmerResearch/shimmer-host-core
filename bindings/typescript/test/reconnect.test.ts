/**
 * Reconnecting after a lost link (bindings/HOST.md): the library's `Reconnector` and the timers
 * that run it (`autoReconnect`), and a session on the recorded Shimmer3R that loses its link and is
 * put back. What the policy decides is the library's, and tests/reconnect.rs and the reconnect
 * traces hold it to its rules; these hold the binding to them: the policy it passes, the steps it
 * returns, a closed handle, and the timers.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { describe, test } from "node:test";

import {
  DEFAULT_RECONNECT_POLICY,
  RecordedSensor,
  ShimmerSession,
  autoReconnect,
  planStreamResume,
  type ReconnectStep,
} from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";

const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("../../../target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", import.meta.url);
const lib = await loadWasm(await readFile(wasm));
const TRACES = new URL("../../../conformance/traces/", import.meta.url);

describe("Reconnector", () => {
  test("runs the default policy: 1 s, then 2, 4, 8, 15", () => {
    const r = lib.reconnector({}, 1000);
    const waits: number[] = [];
    let now = 1000;
    for (let attempt = 1; attempt <= 6; attempt++) {
      const due = r.nextDeadline!;
      waits.push(due - now);
      now = due;
      assert.deepEqual(r.tick(now), [{ kind: "start", attempt }]);
      const steps = r.attemptFailed(attempt, now);
      assert.equal(steps[0]!.kind, "failed");
    }
    assert.deepEqual(waits, [1000, 2000, 4000, 8000, 15000, 15000]);
    assert.equal(r.attempts, 6);
    assert.equal(r.outcome, null);
    r.close();
  });

  test("the defaults are the library's", () => {
    assert.deepEqual(DEFAULT_RECONNECT_POLICY, {
      initialDelayMs: 1000,
      retryDelayMs: 2000,
      backoffFactor: 2,
      maxDelayMs: 15000,
      attemptTimeoutMs: 30000,
      settleMs: 5000,
    });
  });

  test("gives up after maxAttempts, and says so", () => {
    const r = lib.reconnector({ maxAttempts: 1, initialDelayMs: 0 }, 0);
    assert.deepEqual(r.tick(0), [{ kind: "start", attempt: 1 }]);
    const steps: ReconnectStep[] = r.attemptFailed(1, 10);
    assert.deepEqual(steps, [
      { kind: "failed", attempt: 1, timedOut: false, nextDelayMs: null },
      { kind: "finished", outcome: "gaveUp" },
    ]);
    assert.equal(r.outcome, "gaveUp");
    assert.equal(r.nextDeadline, null);
    r.close();
  });

  test("abandons a try that overruns, closes one that connects after", () => {
    const r = lib.reconnector({ initialDelayMs: 0, attemptTimeoutMs: 100, settleMs: 50 }, 0);
    r.tick(0);
    assert.deepEqual(r.tick(100), [{ kind: "abandon", attempt: 1, reason: "timeout" }]);
    const late = r.attemptSucceeded(1, 120);
    assert.equal(late[0]!.kind, "closeLateLink");
    r.close();
  });

  test("cancel abandons the try in progress", () => {
    const r = lib.reconnector({ initialDelayMs: 0 }, 0);
    r.tick(0);
    assert.deepEqual(r.cancel(), [
      { kind: "abandon", attempt: 1, reason: "cancelled" },
      { kind: "finished", outcome: "cancelled" },
    ]);
    assert.equal(r.outcome, "cancelled");
    r.close();
  });

  test("refuses a policy it cannot use, and a closed handle", () => {
    assert.throws(() => lib.reconnector({ initialDelayMs: -1 }), RangeError);
    assert.throws(() => lib.reconnector({ backoffFactor: Number.NaN }), RangeError);
    assert.throws(() => lib.reconnector({ maxAttempts: 1.5 }), RangeError);
    const r = lib.reconnector();
    r.close();
    r.close();
    assert.throws(() => r.tick(0), /closed/);
  });
});

describe("planStreamResume", () => {
  const status = (streaming: boolean, sdLogging: boolean) => ({ streaming, sdLogging });
  test("puts back the stream, and the log only if it ended", () => {
    assert.equal(lib.planStreamResume({ streaming: false, sdLogging: false }, status(false, false)), "none");
    assert.equal(lib.planStreamResume({ streaming: true, sdLogging: false }, status(true, false)), "none");
    assert.equal(lib.planStreamResume({ streaming: true, sdLogging: false }, status(false, false)), "startStreaming");
    assert.equal(lib.planStreamResume({ streaming: true, sdLogging: true }, status(false, true)), "startStreaming");
    assert.equal(
      lib.planStreamResume({ streaming: true, sdLogging: true }, status(false, false)),
      "startStreamingAndLogging",
    );
    assert.equal(lib.planStreamResume({ streaming: true, sdLogging: true }, null), "startStreaming");
    assert.equal(planStreamResume(lib, { streaming: true, sdLogging: false }, { streaming: null, sdLogging: null }), "startStreaming");
  });
});

describe("autoReconnect", () => {
  const fast = { initialDelayMs: 5, retryDelayMs: 5, backoffFactor: 1, maxDelayMs: 5 };

  test("tries again until a try connects", async () => {
    const tries: number[] = [];
    const failures: string[] = [];
    const run = autoReconnect(lib, {
      policy: fast,
      attempt: async ({ attempt }) => {
        tries.push(attempt);
        if (attempt < 3) throw new Error(`out of range ${attempt}`);
      },
      onAttemptFailed: ({ attempt, error, nextDelayMs }) =>
        failures.push(`${attempt}:${(error as Error).message}:${nextDelayMs}`),
    });
    const result = await run.done;
    assert.equal(result.outcome, "connected");
    assert.equal(result.attempts, 3);
    assert.deepEqual(tries, [1, 2, 3]);
    assert.deepEqual(failures, ["1:out of range 1:5", "2:out of range 2:5"]);
    assert.ok(result.elapsedMs >= 10);
  });

  test("gives up at the policy's limit, with the last error", async () => {
    const run = autoReconnect(lib, {
      policy: { ...fast, maxAttempts: 2 },
      attempt: async () => {
        throw new Error("no");
      },
    });
    const result = await run.done;
    assert.equal(result.outcome, "gaveUp");
    assert.equal(result.attempts, 2);
    assert.equal((result.lastError as Error).message, "no");
  });

  test("cancel releases the try in progress, and closes it if it connects after", async () => {
    const released: string[] = [];
    let finishTry!: () => void;
    const run = autoReconnect(lib, {
      policy: fast,
      attempt: () => new Promise<void>((resolve) => (finishTry = resolve)),
      abandon: ({ attempt, reason, late }) => released.push(`${attempt}:${reason}:${late}`),
    });
    while (!finishTry) await new Promise((r) => setTimeout(r, 2));
    run.cancel();
    const result = await run.done;
    assert.equal(result.outcome, "cancelled");
    finishTry();
    await new Promise((r) => setTimeout(r, 5));
    assert.deepEqual(released, ["1:cancelled:false", "1:cancelled:true"]);
  });

  test("a try that overruns is abandoned, and the next one is made", async () => {
    const released: string[] = [];
    const tries: number[] = [];
    const run = autoReconnect(lib, {
      policy: { ...fast, attemptTimeoutMs: 20, settleMs: 5 },
      attempt: ({ attempt }) => {
        tries.push(attempt);
        return attempt === 1 ? new Promise<void>(() => {}) : Promise.resolve();
      },
      abandon: ({ attempt, reason, late }) => released.push(`${attempt}:${reason}:${late}`),
    });
    const result = await run.done;
    assert.equal(result.outcome, "connected");
    assert.deepEqual(tries, [1, 2]);
    assert.deepEqual(released, ["1:timeout:false"]);
  });
});

describe("a session that loses its link", () => {
  test("is put back over a new link to the same recorded sensor", async () => {
    const trace = await readFile(new URL("shimmer3r_session.trace", TRACES), "utf8");
    const sensor = new RecordedSensor(lib, [trace]);
    try {
      let endedWith: string | null = null;
      const first = new ShimmerSession(lib, sensor.link(), {
        onEnded: (reason) => (endedWith = reason),
      });
      await first.start();
      await first.startStreaming();
      assert.equal(sensor.drop("out of range"), true);
      assert.ok(endedWith, "the session heard that its link was lost");
      await first.close();

      // The reconnect's try: a new link, the handshake again, then what the library plans.
      const again = new ShimmerSession(lib, sensor.link());
      await again.start();
      const status = await again.readStatus();
      const plan = lib.planStreamResume({ streaming: true, sdLogging: false }, status);
      assert.equal(plan, "startStreaming");
      await again.startStreaming();
      assert.equal(again.state, 4);
      await again.stopStreaming();
      await again.close();
    } finally {
      sensor.free();
    }
  });
});
