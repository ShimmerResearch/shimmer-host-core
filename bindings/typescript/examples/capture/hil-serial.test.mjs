// The Web Serial HIL's offline parts: its arguments, its checks' arithmetic, its report, and the
// script that answers the page's port chooser. Nothing here opens a port or starts a browser.
//
//   node --test examples/capture/hil-serial.test.mjs        (from bindings/typescript)

import assert from "node:assert/strict";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

import {
  GREYED_OVER_USB,
  Results,
  SCHEMA,
  SERIAL_PICKS,
  baseProblems,
  benchChromeProblem,
  dockPickProblem,
  batteryProblem,
  buildReport,
  greyedOutProblems,
  notCoveredItems,
  outName,
  parseOptions,
  platformOf,
  reportedPath,
  slotToSelect,
  unitNameProblem,
  voltsOf,
} from "./hil-serial.mjs";

test("the arguments: a transport, and the flags only where they apply", () => {
  const usb = parseOptions(["--transport", "usb"]);
  assert.equal(usb.transport, "usb");
  assert.equal(usb.write, false);
  assert.equal(usb.cdp, 9355);
  assert.equal(usb.port, 8136);
  assert.equal(parseOptions(["--transport", "base"]).cdp, 9356);
  assert.equal(parseOptions(["--transport", "base", "--mock"]).cdp, 9357);
  assert.equal(parseOptions(["--transport", "base", "--slot", "4"]).slot, 4);
  assert.equal(parseOptions(["--transport", "usb", "--write", "--mock"]).write, true);
  assert.throws(() => parseOptions([]), /--transport must be usb or base/);
  assert.throws(() => parseOptions(["--transport", "ble"]), /--transport must be usb or base/);
  assert.throws(() => parseOptions(["--transport", "base", "--write"]), /--write is for --transport usb/);
  assert.throws(() => parseOptions(["--transport", "usb", "--slot", "1"]), /--slot is for --transport base/);
  assert.throws(() => parseOptions(["--transport", "base", "--slot", "0"]), /--slot must be 1 to 15/);
  assert.throws(() => parseOptions(["--transport", "usb", "--allow", "--mock"]), /--allow picks a real port/);
  assert.throws(() => parseOptions(["--transport", "usb", "--allow", "--write"]), /--allow only picks/);
  assert.throws(() => parseOptions(["--transport", "usb", "--long"]), /Unknown option/);
});

test("the battery: 3.0 to 4.5 V, read from what the page shows", () => {
  assert.equal(voltsOf("3.73 V, 32.7 %, fully charged"), 3.73);
  assert.ok(Number.isNaN(voltsOf("–")));
  assert.equal(batteryProblem(3.0), null);
  assert.equal(batteryProblem(4.5), null);
  assert.match(batteryProblem(2.99), /battery 2.99 V outside 3.0-4.5 V/);
  assert.match(batteryProblem(NaN), /battery unread V/);
});

test("greyed out over USB: disabled, and saying why", () => {
  const all = Object.fromEntries(GREYED_OVER_USB.map((id) => [id, { disabled: true, title: "not over USB: the dock protocol cannot stream" }]));
  all.btnModuleUpdate = { disabled: true, title: "only over BLE" };
  assert.deepEqual(greyedOutProblems(all), []);
  const wrong = { ...all, btnLed: { disabled: false, title: "" }, btnRate: { disabled: true, title: "" } };
  delete wrong.btnSdOpen;
  assert.deepEqual(greyedOutProblems(wrong), [
    "btnRate is disabled without saying why (\"\")",
    "btnSdOpen is not on the page",
    "btnLed is enabled",
  ]);
});

test("a base: its slots, and the slot to select", () => {
  const b = { state: "READY", identity: "Base6, firmware 0.5.0 (identifier 3), 6 slots", slotCount: 6, occupancy: [true, true, false, true, false, false] };
  assert.deepEqual(baseProblems(b), []);
  assert.deepEqual(baseProblems({ ...b, occupancy: [true] }), ["occupancy for 1 slots, not 6"]);
  assert.deepEqual(baseProblems({ ...b, state: "FAILED", identity: null }), ["the base is FAILED", "the base did not identify itself"]);
  assert.deepEqual(baseProblems(null), ["no base"]);
  assert.equal(slotToSelect(b.occupancy), 1);
  assert.equal(slotToSelect(b.occupancy, 4), 4);
  assert.equal(slotToSelect(b.occupancy, 3), null);
  assert.equal(slotToSelect([false, false]), null);
});

test("the platform, from the hardware shown", () => {
  assert.equal(platformOf("Shimmer3R GSR+ (SR48-8-1)"), "shimmer3r");
  assert.equal(platformOf("Shimmer3 GSR+ (SR48-4-2)"), "shimmer3");
  assert.equal(platformOf("–"), "unknown");
  assert.equal(platformOf(null), "unknown");
});

test("--unit: a name with the MAC's last four hex digits, or no such digits at all", () => {
  const mac = "E7E04EC1EB67";
  assert.equal(unitNameProblem("Shimmer3R-EB67", mac), null);
  assert.equal(unitNameProblem("Shimmer3R-EB67-BLE", mac), null);
  assert.equal(unitNameProblem("s3r-eb67", mac), null);
  assert.equal(unitNameProblem("Shimmer_EB67", mac), null);
  assert.equal(unitNameProblem(undefined, mac), null);
  assert.equal(unitNameProblem("bench unit", mac), null);
  assert.equal(unitNameProblem("Shimmer3R-3B67", mac), "--unit Shimmer3R-3B67 is not this unit: its MAC is E7E04EC1EB67, so its name ends EB67");
  assert.match(unitNameProblem("Shimmer3-BE69", "00066680be6a"), /its MAC is 00066680BE6A, so its name ends BE6A/);
  // No MAC read: usb.connect fails on that already.
  assert.equal(unitNameProblem("Shimmer3R-3B67", null), null);
});

test("the results: the worst of an item's runs, as the Python HIL ranks them", () => {
  const r = new Results();
  r.record("usb.reads", "pass", "a");
  r.record("usb.reads", "fail", "b");
  r.record("usb.reads", "not_covered", "c");
  r.record("base.connect", "not_covered", "d");
  r.record("base.connect", "pass", "e");
  assert.equal(r.failed, 1);
  assert.ok(r.has("base.connect", "not_covered"));
  assert.deepEqual(r.toJSON(), [
    { id: "base.connect", status: "not_covered", runs: 2, note: "d; e" },
    { id: "usb.reads", status: "fail", runs: 3, note: "a; b; c" },
  ]);
  assert.throws(() => r.record("x", "passed", ""), /status passed/);
});

test("the report: the Python HIL's schema, in hil/out/<time>-web-serial", () => {
  const results = new Results();
  for (const [id, why] of notCoveredItems("usb")) results.record(id, "not_covered", why);
  const now = new Date("2026-11-06T08:17:41.512Z");
  const report = buildReport({
    transport: "usb",
    mock: false,
    commit: "abc",
    library: { version: "0.1.0", abi: 19, path: "x.wasm" },
    browser: "Chrome/157",
    os: "Windows_NT 10.0.26200",
    started: now.getTime() - 4600,
    now,
    units: [{ name: "Shimmer3R-2F31", platform: "shimmer3r", transports: ["usb"], identity: "Shimmer3R" }],
    results,
  });
  assert.equal(report.schema, SCHEMA);
  assert.equal(report.kind, "automated");
  assert.equal(report.created, "2026-11-06T08:17:41Z");
  assert.equal(report.duration_s, 5);
  assert.match(report.subject, /Web Serial, USB\)$/);
  assert.deepEqual(Object.keys(report), ["schema", "kind", "binding", "subject", "commit", "library", "browser", "os", "bench", "operator", "created", "duration_s", "units", "results"]);
  assert.equal(report.binding, "web");
  assert.equal(report.os, "Windows_NT 10.0.26200");
  assert.equal(report.bench, "unnamed");
  assert.equal(report.operator, "");
  for (const id of ["smoke.quick", "stream.rest", "link.reconnect_loop", "stream.in_stream", "classic.idle_start"]) {
    assert.equal(report.results.find((r) => r.id === id)?.status, "not_covered", id);
  }
  assert.ok(report.results.every((r) => r.note.length > 0));
  assert.equal(outName(now, false), "20261106-081741-web-serial");
  assert.equal(outName(now, true), "20261106-081741-web-serial-mock");
});

test("a reported path names no user: relative to the checkout, else under ~", () => {
  const root = join(tmpdir(), "checkout");
  const home = join(tmpdir(), "home");
  assert.equal(reportedPath(null, root, home), null);
  assert.equal(reportedPath(join(root, "target", "x.wasm"), root, home), "target/x.wasm");
  assert.equal(reportedPath(join(home, "build", "x.wasm"), root, home), "~/build/x.wasm");
  assert.equal(reportedPath(join(tmpdir(), "elsewhere.wasm"), root, home), join(tmpdir(), "elsewhere.wasm"));
});

/** SERIAL_PICKS run against a stand-in for navigator.serial. */
function picker(allowed, chosen) {
  const serial = {
    getPorts: async () => allowed,
    requestPort: async () => chosen,
  };
  const context = { navigator: { serial } };
  context.globalThis = context;
  runInNewContext(SERIAL_PICKS, context);
  return { serial, hil: context.hilSerial };
}

test("the port picks: recorded at --allow, then answered with no chooser", async () => {
  const port = (name, usbVendorId, usbProductId) => ({ name, getInfo: () => ({ usbVendorId, usbProductId }) });
  const command = port("command", 0x0403, 0x6011);
  const uart = port("uart", 0x0403, 0x6011);
  const ports = [command, uart];
  const allow = picker(ports, uart);
  assert.equal(await allow.serial.requestPort({}), uart);
  assert.deepEqual([...allow.hil.picked], [1]); // an array of the script's own realm
  assert.deepEqual(JSON.parse(JSON.stringify(allow.hil.info)), [{ usbVendorId: 0x0403, usbProductId: 0x6011 }]);

  const ftdi = { usbVendorId: 0x0403, usbProductId: 0x6011 };
  const run = picker(ports, "never the chooser");
  run.hil.plan = [0, 1];
  run.hil.ids = [ftdi, ftdi];
  assert.equal(await run.serial.requestPort({}), command);
  assert.equal(await run.serial.requestPort({}), uart);
  await assert.rejects(run.serial.requestPort({}), /pick 3 is not among the 2 ports this profile allows/);

  const lost = picker([command], null);
  lost.hil.plan = [0, 1];
  lost.hil.ids = [ftdi, ftdi];
  await lost.serial.requestPort({});
  await assert.rejects(lost.serial.requestPort({}), /run with --allow again/);
});

test("the port picks: a USB plan's one pick answers every connect, so a reconnect opens the same port", async () => {
  const dock = { getInfo: () => ({ usbVendorId: 0x0403, usbProductId: 0x6010 }) };
  const run = picker([dock], "never the chooser");
  run.hil.plan = [0];
  run.hil.ids = [{ usbVendorId: 0x0403, usbProductId: 0x6010 }];
  for (let i = 0; i < 3; i++) assert.equal(await run.serial.requestPort({}), dock);
  assert.deepEqual([...run.hil.picked], [0, 0, 0]);
});

test("the port picks: a port whose USB IDs differ from --allow's is refused, as is a plan without them", async () => {
  const dock = { getInfo: () => ({ usbVendorId: 0x0403, usbProductId: 0x6010 }) };
  const usbC = { getInfo: () => ({ usbVendorId: 0x0483, usbProductId: 0x5740 }) };
  // The profile allowed the USB-C port alone; with a dock it also allows now, place 0 is the dock.
  const moved = picker([dock, usbC], "never the chooser");
  moved.hil.plan = [0];
  moved.hil.ids = [{ usbVendorId: 0x0483, usbProductId: 0x5740 }];
  await assert.rejects(moved.serial.requestPort({}), /port 0 of 2, USB \{"usbVendorId":1027,"usbProductId":24592\}, not the USB .*run with --allow again/);

  const old = picker([usbC], "never the chooser");
  old.hil.plan = [0];
  await assert.rejects(old.serial.requestPort({}), /not the port --allow recorded: run with --allow again/);
});

test("the bench Chrome: reused only if this runner started it with this profile", () => {
  const browser = { webSocketDebuggerUrl: "ws://127.0.0.1:9355/devtools/browser/a" };
  assert.equal(benchChromeProblem({ cdp: 9355, browser: browser.webSocketDebuggerUrl }, browser, 9355), null);
  assert.match(benchChromeProblem({ cdp: 9355, browser: "ws://127.0.0.1:9355/devtools/browser/b" }, browser, 9355), /not this profile's bench Chrome/);
  assert.match(benchChromeProblem(null, browser, 9355), /Close that Chrome, or pass another --cdp/);
});

test("a dock's pick: replayed only in the bench Chrome --allow made it in", () => {
  const ftdi = { usbVendorId: 0x0403, usbProductId: 0x6010 };
  const usbC = { usbVendorId: 0x0483, usbProductId: 0x5710 };
  const here = "ws://127.0.0.1:9355/devtools/browser/a";
  const dock = { picks: [1], ids: [ftdi], chrome: here };
  // A dock's two ports carry the same IDs: the pick holds in the Chrome that made it, and no other.
  assert.equal(dockPickProblem(dock, [ftdi, ftdi], here), null);
  assert.match(dockPickProblem(dock, [ftdi, ftdi], "ws://127.0.0.1:9355/devtools/browser/b"), /not the one --allow picked them in/);
  assert.match(dockPickProblem({ picks: [1], ids: [ftdi] }, [ftdi, ftdi], here), /Run with --allow again/);
  // A port no other allowed port shares IDs with is told apart by them: any Chrome may replay it.
  assert.equal(dockPickProblem({ picks: [0], ids: [usbC] }, [usbC], "ws://elsewhere"), null);
  assert.equal(dockPickProblem({ picks: [1], ids: [usbC] }, [ftdi, usbC], "ws://elsewhere"), null);
  // A base's picks (B and D of one FTDI chip) share IDs too.
  const ft4232 = { usbVendorId: 0x0403, usbProductId: 0x6011 };
  const base = { picks: [1, 3], ids: [ft4232, ft4232], chrome: here };
  assert.equal(dockPickProblem(base, [ft4232, ft4232, ft4232, ft4232], here), null);
  assert.match(dockPickProblem(base, [ft4232, ft4232, ft4232, ft4232], "ws://elsewhere"), /could open the wrong one/);
});
