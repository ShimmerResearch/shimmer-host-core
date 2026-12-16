/**
 * The example app's automatic reconnect (example/src/capture/reconnect.ts, device.ts and model.ts;
 * bindings/CAPTURE.md, "Reconnecting automatically"), on the WebAssembly core with the recorded
 * sensor, its files in memory (test/stubs): which drop is reconnected, the banner and the log's
 * lines, the setting as the app keeps it; then the model's own connect as each try, the tries
 * refused and the sensor back, the stream and the recording put back, Cancel, a try that overruns
 * released, the policy giving up, and the drops that are not reconnected (the setting off, a cable,
 * the module's update). The waits are the library's, shortened by its policy. Touches no hardware.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { registerHooks } from "node:module";
import { after, test } from "node:test";

import { RecordedSensor, type Link, type ReconnectPolicy } from "@shimmerresearch/host-core";
import { loadWasm } from "@shimmerresearch/host-core/wasm";
import { planStreamResume } from "@shimmerresearch/host-core/logandstream";
import { traceUrl } from "../../test/traceFiles.ts";

const root = new URL("../../../../", import.meta.url);
const example = new URL("../example/src/", import.meta.url).href;
const modules: Record<string, URL> = {
  "@dr.pogodin/react-native-fs": new URL("stubs/react-native-fs.ts", import.meta.url),
  "react-native": new URL("stubs/react-native.ts", import.meta.url),
  "@shimmerresearch/host-core/capture": new URL("../../src/capture.ts", import.meta.url),
  "@shimmerresearch/host-core-react-native": new URL("stubs/host-core-react-native.ts", import.meta.url),
};
// The app's own imports, as Metro resolves them: its modules by name without their extension, and
// the platform's modules by the stubs.
registerHooks({
  resolve(specifier, context, next) {
    const stub = modules[specifier];
    if (stub) return next(stub.href, context);
    if (/^\.\.?\//.test(specifier) && !/\.\w+$/.test(specifier) && context.parentURL?.startsWith(example)) {
      return next(`${specifier}.ts`, context);
    }
    return next(specifier, context);
  },
});

const rules = await import("../example/src/capture/reconnect.ts");
const { CaptureModel } = await import("../example/src/capture/model.ts");
const { Device } = await import("../example/src/capture/device.ts");
const { RECORDED_TRACES, RECORDED_USB_TRACES } = await import("../example/src/capture/recorded.ts");
const fs = await import("./stubs/react-native-fs.ts");

const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ?? new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const traces: Record<string, string> = Object.fromEntries(
  await Promise.all(
    [...RECORDED_TRACES, ...RECORDED_USB_TRACES].map(
      async (n: string) => [`${n}.trace`, await readFile(traceUrl(n), "utf8")] as const,
    ),
  ),
);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
async function eventually(ms: number, condition: () => boolean): Promise<boolean> {
  const until = Date.now() + ms;
  while (Date.now() < until) {
    if (condition()) return true;
    await sleep(10);
  }
  return condition();
}

/** The library's waits, shortened: every wait `ms`. */
const quick = (ms: number, more: ReconnectPolicy = {}): ReconnectPolicy => ({
  initialDelayMs: ms,
  retryDelayMs: ms,
  backoffFactor: 1,
  maxDelayMs: ms,
  ...more,
});

let folders = 0;
/** Every model made, ended with the file: a test that fails leaves no timer running. */
const made: { dispose(): void }[] = [];
after(() => made.forEach((m) => m.dispose()));
/** A model as the app makes one, its files in a folder of its own, and what it logged. */
function model(policy: ReconnectPolicy = quick(20)) {
  const folder = `/documents/Shimmer Capture/reconnect-${++folders}`;
  const m = new CaptureModel(lib, { traces, folder: () => folder, platform: "the test", reconnectPolicy: policy });
  made.push(m);
  const said = (): string[] => m.log.map((e: { text: string }) => e.text);
  const count = (start: string): number => said().filter((t) => t.startsWith(start)).length;
  return { m, folder, said, count };
}

// --- The rules ------------------------------------------------------------------------------------

test("which drop is reconnected: a Bluetooth link's, with the setting on, once connected; not a cable's, a module update's or a cancelled one's", () => {
  const dropped = { setting: true, transport: "BLE", established: true, moduleUpdate: false, cancelled: false };
  assert.equal(rules.reconnectRefusal(dropped), null);
  assert.equal(rules.reconnectRefusal({ ...dropped, transport: "Recorded" }), null);
  assert.equal(rules.reconnectRefusal({ ...dropped, setting: false }), "Reconnect automatically is off");
  assert.equal(rules.reconnectRefusal({ ...dropped, transport: "USB" }), "a cable does not go out of range");
  assert.equal(rules.reconnectRefusal({ ...dropped, established: false }), "it had not connected");
  assert.equal(rules.reconnectRefusal({ ...dropped, moduleUpdate: true }), "the Bluetooth module's update dropped the link itself");
  assert.equal(rules.reconnectRefusal({ ...dropped, cancelled: true }), "the reconnect was cancelled");
});

test("the banner: the link named, the try counted, and the next wait after a failed try", () => {
  assert.equal(rules.reconnectLabel("BLE"), "BLE");
  assert.equal(rules.reconnectLabel("Recorded"), "the recorded sensor");
  assert.equal(rules.reconnectBanner("BLE"), "The link dropped. Reconnecting over BLE…");
  assert.equal(rules.reconnectBanner("BLE", 2), "The link dropped. Reconnecting over BLE (try 2)…");
  assert.equal(rules.reconnectWaitBanner(2, false, 4000), "The link dropped. Try 2 failed; trying again in 4 s…");
  assert.equal(rules.reconnectWaitBanner(3, true, 15000), "The link dropped. Try 3 took too long; trying again in 15 s…");
});

test("the log's lines: a failed try with why and the next wait, and the sensor back", () => {
  assert.equal(rules.reconnectFailedLine(1, new Error("out of range"), false, 2000), "reconnect try 1 failed: out of range; next in 2 s");
  assert.equal(rules.reconnectFailedLine(4, null, true, 15000), "reconnect try 4 took too long; next in 15 s");
  assert.equal(rules.reconnectFailedLine(5, "refused", false, null), "reconnect try 5 failed: refused");
  assert.equal(rules.reconnectedLine(1, 1040), "reconnected after 1 try, 1.0 s after the drop");
  assert.equal(rules.reconnectedLine(3, 7260), "reconnected after 3 tries, 7.3 s after the drop");
});

test("what is put back, said from the library's plan: the stream, the log only if it ended with the link, a stream still running not started twice", () => {
  const before = { streaming: true, sdLogging: true, recording: false };
  const plan = (after: { streaming: boolean; sdLogging: boolean } | null, b = before) => rules.resumeLine(planStreamResume(lib, b, after), b);
  assert.deepEqual(plan({ streaming: false, sdLogging: false }), { text: "restarting the stream and the SD log, which ended with the link", warn: false });
  assert.deepEqual(plan({ streaming: false, sdLogging: true }), { text: "restarting the stream; the SD log went on through the drop", warn: false });
  assert.deepEqual(plan({ streaming: true, sdLogging: true }), { text: "the sensor reports it is still streaming, so no start was sent", warn: true });
  // With no status read, a second log is never started.
  assert.equal(plan(null).text, "restarting the stream; the SD log went on through the drop");
  const stream = { streaming: true, sdLogging: false, recording: false };
  assert.equal(plan({ streaming: false, sdLogging: false }, stream).text, "restarting the stream");
  // A log that was running on its own goes on, and nothing is started.
  const idle = { streaming: false, sdLogging: true, recording: false };
  assert.deepEqual(plan({ streaming: false, sdLogging: true }, idle), { text: "nothing was streaming when the link dropped, so nothing is restarted", warn: false });
  assert.equal(rules.recordingResumeLine(true).warn, false);
  assert.match(rules.recordingResumeLine(true).text, /its file saved; recording goes on in a new file$/);
  assert.equal(rules.recordingResumeLine(false).warn, true);
});

test("the setting as the app keeps it: on by default, and for a file that says nothing of it", () => {
  assert.equal(rules.DEFAULT_SETTINGS.autoReconnect, true);
  assert.deepEqual(rules.settingsFrom(null), { autoReconnect: true });
  assert.deepEqual(rules.settingsFrom(rules.settingsText({ autoReconnect: false })), { autoReconnect: false });
  assert.deepEqual(rules.settingsFrom(rules.settingsText({ autoReconnect: true })), { autoReconnect: true });
  for (const text of ["", "not json", "null", "[]", "{}", '{"autoReconnect":"off"}']) assert.deepEqual(rules.settingsFrom(text), { autoReconnect: true }, text);
});

test("a link that never opens, as a device out of range", async () => {
  const link: Link = rules.refusingLink("Shimmer3R (recorded)");
  await assert.rejects(link.open(() => undefined, () => undefined), /out of range/);
  await assert.rejects(link.write(new Uint8Array(1)), /the link is closed/);
  await link.close();
});

// --- The app, on the recorded sensor ----------------------------------------------------------------

test("a drop while READY: the same row reconnects by the app's own connect, the banner up meanwhile, and nothing is restarted", async () => {
  const { m, said, count } = model(quick(150));
  const d = m.connect(m.recorded);
  assert.ok(await eventually(30000, () => d.ready), d.f.lastError ?? d.f.state);
  assert.equal(m.autoReconnect, true, "on by default");
  assert.equal(d.reconnectRefusal, null);
  const connects = count("connecting over");

  assert.equal(m.dropRecorded(), true);
  assert.ok(d.reconnecting, said().slice(-4).join("; "));
  assert.equal(d.f.reconnect, "The link dropped. Reconnecting over the recorded sensor…");
  assert.equal(d.f.state, "RECONNECTING");
  assert.equal(d.f.linkLost, 1);
  // The connect buttons are held: connecting it only chooses its row, which a clean-up keeps.
  assert.equal(m.connect(m.recorded), d);
  m.removeEnded();
  assert.deepEqual(m.devices, [d]);

  assert.ok(await eventually(30000, () => !d.reconnecting && d.ready), said().slice(-6).join("; "));
  assert.equal(d.f.reconnect, null, "the banner is down");
  assert.equal(count("connecting over") - connects, 1, "one try");
  assert.equal(count("reconnected after 1 try,"), 1);
  await eventually(5000, () => d.f.busy === null);
  assert.ok(said().includes("nothing was streaming when the link dropped, so nothing is restarted"), said().slice(-6).join("; "));
  assert.equal(d.streaming, false);
  assert.equal(m.devices.length, 1);
  // The link that came back is reconnected in its turn.
  assert.equal(d.reconnectRefusal, null);
  m.dispose();
});

test("a drop while streaming and recording, the next two tries refused: the banner counts them, then the stream is back and the recording goes on in a new file", async () => {
  // Waits long enough for the new file's name, stamped to the second, to differ from the first's.
  const { m, said, count } = model(quick(450));
  const d = m.connect(m.recorded);
  assert.ok(await eventually(30000, () => d.ready));
  await d.startStreaming();
  d.startRecording();
  assert.ok(await eventually(10000, () => d.f.recordedRows > 10));
  const first = d.f.recording!;
  assert.ok(first);

  const banners: string[] = [];
  const stop = m.subscribe(() => d.f.reconnect !== null && banners.at(-1) !== d.f.reconnect && banners.push(d.f.reconnect));
  m.refuseRecordedTries(2);
  assert.equal(m.dropRecorded(), true);
  assert.ok(d.reconnecting);
  assert.ok(await eventually(30000, () => !d.reconnecting && d.streaming && d.f.recording !== null), said().slice(-8).join("; "));
  stop();

  assert.equal(count("reconnect try 1 failed: the link did not open: the recorded sensor is out of range; next in 0 s"), 1, said().join("\n"));
  assert.equal(count("reconnect try 2 failed:"), 1);
  assert.equal(count("reconnected after 3 tries,"), 1);
  assert.ok(said().includes("restarting the stream"));
  assert.ok(said().some((t) => t.endsWith("recording goes on in a new file")));
  assert.ok(banners.includes("The link dropped. Try 2 failed; trying again in 0 s…") || banners.some((b) => b.includes("(try 3)")), banners.join(" | "));
  // The first file was saved when the link dropped, whole; the second is a new one.
  const second = d.f.recording!;
  assert.notEqual(second, first);
  assert.ok(await eventually(10000, () => d.f.recordedRows > 5));
  const path = await d.stopRecording();
  const text = (name: string): string => new TextDecoder().decode(fs.files.get(`${m.folder()}/${name}`));
  for (const name of [first, second]) {
    const lines = text(name).split("\r\n");
    assert.ok(lines.length > 4 && lines.at(-1) === "", `${name}: ${lines.length} lines, whole`);
    assert.ok(lines.slice(2, -1).every((l) => l.split(",").length === lines[0]!.split(",").length), `${name}: every row whole`);
  }
  assert.ok(path?.endsWith(second));
  await d.stopStreaming();
  m.dispose();
});

test("Cancel ends it for good: Disconnect is the reconnect's Cancel, no try follows, and the next connect is the user's", async () => {
  const { m, said, count } = model(quick(100));
  const d = m.connect(m.recorded);
  assert.ok(await eventually(30000, () => d.ready));
  m.refuseRecordedTries(1000);
  m.dropRecorded();
  assert.ok(await eventually(10000, () => count("reconnect try 2 failed:") === 1), said().slice(-5).join("; "));
  assert.ok(d.reconnecting);
  // Disconnect all cancels a reconnect too.
  m.disconnectAll();
  assert.ok(await eventually(5000, () => !d.reconnecting));
  assert.equal(count("automatic reconnect cancelled"), 1);
  assert.equal(d.f.reconnect, null);
  assert.equal(d.f.ended, true);
  assert.equal(d.f.state, "DISCONNECTED");
  const tries = count("connecting over");
  await sleep(400);
  assert.equal(count("connecting over"), tries, "no try after Cancel");

  // The user's own connect, in the row's place; its link is reconnected again when it drops.
  m.refuseRecordedTries(0);
  const again = m.connect(m.recorded);
  assert.notEqual(again, d);
  assert.ok(await eventually(30000, () => again.ready));
  assert.equal(m.devices.length, 1);
  assert.equal(again.reconnectRefusal, null);
  // A disconnect the user asks for is not a drop.
  await again.disconnect();
  await sleep(300);
  assert.equal(again.reconnecting, false);
  assert.equal(count("the link dropped ("), 1, "only the first drop started a reconnect");
  m.dispose();
});

test("Cancel during a try: the link the cancelled try makes is closed", async () => {
  const { m, said, count } = model(quick(50));
  const d = m.connect(m.recorded);
  assert.ok(await eventually(30000, () => d.ready));
  m.dropRecorded();
  // The try is under way once it says it connects.
  const connects = count("connecting over");
  assert.ok(await eventually(5000, () => count("connecting over") > connects));
  d.cancelReconnect();
  assert.ok(await eventually(5000, () => !d.reconnecting));
  await sleep(300);
  assert.equal(d.f.ended, true, said().slice(-5).join("; "));
  assert.equal(d.connected, false);
  assert.equal(d.f.state, "DISCONNECTED");
  assert.equal(m.dropRecorded(), false, "no link is left open");
  m.dispose();
});

test("the policy's limit runs out: it says the sensor did not come back, and leaves connecting to the user", async () => {
  const { m, said, count } = model(quick(20, { maxAttempts: 2 }));
  const d = m.connect(m.recorded);
  assert.ok(await eventually(30000, () => d.ready));
  m.refuseRecordedTries(1000);
  m.dropRecorded();
  assert.ok(await eventually(10000, () => !d.reconnecting), said().slice(-5).join("; "));
  assert.equal(count("reconnect try 2 failed:"), 1);
  assert.equal(count("reconnect try 3"), 0);
  assert.ok(said().some((t) => t.startsWith("automatic reconnect gave up") && t.endsWith("The sensor did not come back: connect again by hand")), said().slice(-3).join("; "));
  assert.equal(d.f.ended, true);
  assert.equal(d.f.reconnect, null);
  assert.equal(d.f.state, "DISCONNECTED");
  m.dispose();
});

test("a try that overruns is released and the next one made; what it opens after that is closed", async () => {
  const sensor = new RecordedSensor(lib, RECORDED_TRACES.map((n: string) => traces[`${n}.trace`]!), { name: "Shimmer3R (recorded)" });
  // The second link's open never settles, as a BLE connect out of range, until the test lets it.
  let links = 0;
  let openLate = (): void => {};
  let closed = 0;
  const hanging = (): Link => {
    const real = sensor.link();
    return {
      name: real.name,
      description: real.description,
      open: (onBytes, onLost) => new Promise<void>((resolve, reject) => (openLate = () => void real.open(onBytes, onLost).then(resolve, reject))),
      write: (bytes) => real.write(bytes),
      close: () => (closed++, real.close()),
    };
  };
  const log: string[] = [];
  const d = new Device(
    lib,
    { id: "recorded", name: "Shimmer3R (recorded)", transport: "Recorded", makeLink: () => (++links === 2 ? hanging() : sensor.link()) },
    {
      onChange: () => undefined,
      onLog: (e: { text: string }) => log.push(e.text),
      folder: () => "/documents/Shimmer Capture/reconnect-overrun",
      // A try is allowed 5 s: the recorded handshake takes about one.
      reconnectPolicy: quick(30, { attemptTimeoutMs: 5000, settleMs: 50 }),
    },
  );
  await d.connect();
  sensor.drop();
  assert.ok(await eventually(20000, () => log.includes("reconnect try 1 took too long; releasing it")), log.slice(-5).join("; "));
  assert.equal(closed, 1, "the try's link was closed");
  assert.ok(await eventually(30000, () => !d.reconnecting && d.ready), log.slice(-6).join("; "));
  assert.equal(links, 3);
  assert.ok(log.some((t) => t.startsWith("reconnect try 1 took too long")));
  assert.ok(log.some((t) => t.startsWith("reconnected after 2 tries,")));
  // The try given up on opens after all: it is not this device's, and the session in use goes on.
  const s = d.session;
  openLate();
  await sleep(300);
  assert.equal(d.session, s);
  assert.ok(d.ready, d.f.state);
  await d.readBattery();
  assert.ok(Number.isFinite(d.f.battery));
  await d.disconnect();
  sensor.free();
});

test("not reconnected: the setting off, which the app remembers; a cable; the link the module's update drops", async () => {
  const { m, folder, said, count } = model(quick(20));
  await m.setAutoReconnect(false);
  assert.equal(new TextDecoder().decode(fs.files.get(`${folder}/${rules.SETTINGS_FILE}`)), '{"autoReconnect":false}\n');
  const d = m.connect(m.recorded);
  assert.ok(await eventually(30000, () => d.ready));
  assert.equal(d.reconnectRefusal, "Reconnect automatically is off");
  m.dropRecorded();
  await sleep(300);
  assert.equal(d.reconnecting, false);
  assert.equal(d.f.ended, true);
  assert.equal(count("the link dropped ("), 0, said().slice(-4).join("; "));
  m.dispose();

  // A new run of the app in the same folder takes the setting it saved.
  const next = new CaptureModel(lib, { traces, folder: () => folder, platform: "the test", reconnectPolicy: quick(20) });
  assert.ok(await eventually(5000, () => next.autoReconnect === false));
  await next.setAutoReconnect(true);

  // A cable does not go out of range.
  const u = next.connect(next.recordedUsb);
  assert.ok(await eventually(30000, () => u.ready), u.f.lastError ?? u.f.state);
  assert.equal(u.reconnectRefusal, "a cable does not go out of range");
  (u.session!.link as unknown as { sensor: RecordedSensor }).sensor.drop("the cable was pulled");
  assert.ok(await eventually(5000, () => u.f.ended));
  await sleep(200);
  assert.equal(u.reconnecting, false);

  // The module's update: once it has taken the image the module restarts, which drops the link.
  const b = next.connect(next.recorded);
  assert.ok(await eventually(30000, () => b.ready));
  assert.equal(b.moduleUpdateBlocked, null);
  const r = await b.updateModule(Uint8Array.from({ length: 1300 }, (_, i) => (i * 7 + 3) & 0xff));
  assert.ok(r?.complete, r?.message);
  assert.ok(await eventually(5000, () => b.f.ended));
  await sleep(300);
  assert.equal(b.reconnecting, false);
  assert.equal(next.log.filter((e: { text: string }) => e.text.startsWith("the link dropped (")).length, 0);
  next.dispose();
});
