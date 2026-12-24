/**
 * A multi-slot dock through SmartDockSession, against the recorded base answering from
 * smart_dock_capture_view (bindings/CAPTURE.md): identified, a slot selected and settled, and every
 * slot released; and each of the base's codes as the header defines it, which the traces cannot
 * see (a code read into a name is written straight back).
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { EventType, State, TraceSensor } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { SMARTDOCK_SERIAL_REQUEST_OPTIONS } from "../src/web.ts";
import {
  SETTLE_WITHOUT_SD_CARD_MS,
  SETTLE_WITH_SD_CARD_MS,
  SlotAccess,
  SmartDockOutcome,
  SmartDockRequest,
  SmartDockSession,
} from "../src/smartdock.ts";
import { reportedErrors } from "./reportedErrors.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const recordedBase = async () =>
  new TraceSensor(lib, [await readFile(new URL("conformance/traces/smartdock/smart_dock_capture_view.trace", root), "utf8")], {
    name: "Base6 (recorded)",
  });

test("each of the base's codes is the header's", async () => {
  const header = await readFile(new URL("include/shimmer_host_core.h", root), "utf8");
  const defined = (name: string) => Number(header.match(new RegExp(`^#define ${name} (\\d+)`, "m"))?.[1]);
  const codes: [string, number][] = [
    ["SHIMMER_EVENT_SMARTDOCK_OCCUPANCY", EventType.OCCUPANCY],
    ["SHIMMER_EVENT_SMARTDOCK_ACTIVE_SLOT", EventType.ACTIVE_SLOT],
    ["SHIMMER_EVENT_SMARTDOCK_RESTARTED", EventType.SMARTDOCK_RESTARTED],
    ["SHIMMER_EVENT_SMARTDOCK_RESULT", EventType.SMARTDOCK_RESULT],
    ...Object.entries(SmartDockRequest).map(([k, v]): [string, number] => [`SHIMMER_SMARTDOCK_REQUEST_${k}`, v]),
    ...Object.entries(SmartDockOutcome).map(([k, v]): [string, number] => [`SHIMMER_SMARTDOCK_${k}`, v]),
    ...Object.entries(SlotAccess).map(([k, v]): [string, number] => [`SHIMMER_SMARTDOCK_SLOT_${k}`, v]),
  ];
  for (const [name, code] of codes) assert.equal(defined(name), code, name);
});

test("a base's ports are asked for by the FT4232H's USB ids", () => {
  assert.deepEqual(SMARTDOCK_SERIAL_REQUEST_OPTIONS.filters, [{ usbVendorId: 0x0403, usbProductId: 0x6011 }]);
});

test("the recorded base: identified, a slot selected once settled, then every slot released", async () => {
  const s = new SmartDockSession(lib, await recordedBase());
  try {
    await s.start();
    assert.equal(s.identity, "Base6, firmware 0.5.0 (identifier 3), 6 slots");
    assert.deepEqual(s.version, { hardware: 2, firmwareIdentifier: 3, major: 0, minor: 5, internal: 0 });
    assert.equal(s.slotCount, 6);
    assert.deepEqual(s.occupancy, [true, true, false, true, false, false]);
    assert.equal((await s.readActiveSlot()).message, "no slot routed");
    assert.equal(s.activeSlot, null);

    const asked = performance.now();
    const r = await s.selectSlot(1, SlotAccess.WITHOUT_SD_CARD);
    assert.ok(performance.now() - asked >= SETTLE_WITHOUT_SD_CARD_MS - 50, "not before it has settled");
    assert.deepEqual(
      [r.request, r.outcome, r.complete],
      [SmartDockRequest.SELECT_SLOT, SmartDockOutcome.COMPLETE, true],
    );
    assert.deepEqual(s.activeSlot, { slot: 1, access: SlotAccess.WITHOUT_SD_CARD });
    assert.equal(SETTLE_WITH_SD_CARD_MS, 6000);

    const released = await s.disconnectAllSlots();
    assert.ok(released.complete, released.message);
    assert.equal(s.activeSlot, null);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("a base's handler that throws at every event is reported, and every request still ends", async () => {
  const reported = reportedErrors();
  const base = await recordedBase();
  let heard = 0;
  const s = new SmartDockSession(lib, base, {
    onEvent: () => {
      heard++;
      throw new Error("a base handler's own");
    },
    onEnded: (reason) => {
      throw new Error(`a base's onEnded: ${reason}`);
    },
  });
  await s.start();
  for (let n = 0; n < 2; n++) {
    const read = await Promise.race([s.readActiveSlot(), sleep(3000).then(() => null)]);
    assert.equal(read?.request, SmartDockRequest.READ_ACTIVE_SLOT);
  }
  assert.ok(heard > 0);
  assert.equal(reported("a base handler's own").length, heard);
  base.drop("unplugged");
  await sleep(20);
  assert.deepEqual(reported("a base's onEnded"), ["a base's onEnded: unplugged"]);
  assert.throws(() => s.protocol.readActiveSlot(), /closed/);
});
