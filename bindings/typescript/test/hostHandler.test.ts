/**
 * What a host's handler throws goes where the platform reports an uncaught error, and not to the
 * connection or the session that called it. What each of those then does is in verisenseConnection.test.ts
 * and spanSession.test.ts.
 */

import assert from "node:assert/strict";
import { test } from "node:test";

import { callHost } from "../src/hostHandler.ts";
import { reportedErrors } from "./reportedErrors.ts";

test("a handler's error is reported as uncaught, and its caller carries on", () => {
  const reported = reportedErrors();
  let called = 0;
  callHost(() => called++);
  callHost(() => {
    throw new Error("the host's own fault");
  });
  assert.equal(called, 1);
  assert.deepEqual(reported("the host's own"), ["the host's own fault"]);
});

test("without the platform's reportError, it is thrown from a timer of its own", () => {
  const { reportError, setTimeout } = globalThis;
  const timers: (() => void)[] = [];
  try {
    Object.assign(globalThis, { reportError: undefined, setTimeout: (f: () => void) => timers.push(f) });
    callHost(() => {
      throw new Error("thrown by a handler");
    });
  } finally {
    Object.assign(globalThis, { reportError, setTimeout });
  }
  assert.equal(timers.length, 1);
  assert.throws(timers[0]!, /thrown by a handler/);
});
