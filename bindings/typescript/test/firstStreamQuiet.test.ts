/**
 * Which BLE links have a Shimmer3R's first command wait for the link's quiet spell (C ABI 40,
 * bindings/HOST.md): those on a Mac, which the browser's platform says.
 */

import assert from "node:assert/strict";
import { test } from "node:test";

import { onMac } from "../src/ble.ts";

test("a Mac is told by the browser's platform, userAgentData first", () => {
  assert.equal(onMac({ userAgentData: { platform: "macOS" }, platform: "MacIntel" }), true);
  assert.equal(onMac({ platform: "MacIntel" }), true);
  assert.equal(onMac({ userAgentData: { platform: "Windows" }, platform: "MacIntel" }), false);
  assert.equal(onMac({ userAgentData: { platform: "Windows" } }), false);
  assert.equal(onMac({ platform: "Win32" }), false);
  assert.equal(onMac({ platform: "Linux x86_64" }), false);
  assert.equal(onMac({ userAgentData: { platform: "Android" }, platform: "Linux armv81" }), false);
});

test("an iPad's browser, which says MacIntel with a touch screen, is not a Mac", () => {
  assert.equal(onMac({ platform: "MacIntel", maxTouchPoints: 5 }), false);
  assert.equal(onMac({ platform: "MacIntel", maxTouchPoints: 0 }), true);
});

test("no navigator, or one that says nothing, is not a Mac", () => {
  // null, not undefined: left out, the function asks the runtime's own navigator.
  assert.equal(onMac(null), false);
  assert.equal(onMac({}), false);
});
