/**
 * The recorded sensor (the core's, C ABI 25) through this binding: as a Verisense, the binding's
 * VerisenseSession over it; as a Shimmer3R, its ShimmerSession, with the state a replay cannot give.
 *
 * TraceSensor as a Verisense: the binding's VerisenseSession over it, answered from the recorded
 * Verisense's session traces (conformance/traces/verisense/verisense_session_*.trace, and the queries'
 * conformance/library-traces/, which the C ABI does not carry yet); a request answered in turn as
 * recorded and by its kind; a stream started and stopped after the message in flight; and the test
 * hooks (bindings/HOST.md), on a Verisense and on the recorded Shimmer3R.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { EventType, RecordedSensor, State, TraceSensor, monotonicMs } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { VerisenseSession, type VerisenseSessionEvent } from "../src/verisense.ts";
import { DeviceStatus, ShimmerSession } from "../src/logandstream.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string, dir = "traces") =>
  readFile(dir === "traces" ? traceUrl(name) : new URL(`conformance/${dir}/${name}.trace`, root), "utf8");
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const bytes = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (b) => parseInt(b, 16));
const hexOf = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");

/** What the recorded Verisense answers a host from: what a host does on connecting first, then the
 * bootstrap, the calibration read and the stream. */
const verisense = async () =>
  new RecordedSensor(lib, [
    await trace("verisense_session_host_view", "library-traces"),
    await trace("verisense_session_bootstrap"),
    await trace("verisense_session_calibration_read"),
    await trace("verisense_session_streaming"),
  ]);
const recorded = async () => (await verisense()).link();

/** Every chunk a sensor sends, as it comes. */
async function opened(sensor: TraceSensor): Promise<{ received: Uint8Array[]; lost: string[] }> {
  const received: Uint8Array[] = [];
  const lost: string[] = [];
  await sensor.open(
    (b) => received.push(b),
    (why) => lost.push(why),
  );
  return { received, lost };
}

/** A VerisenseSession over a sensor: every write the session makes is made on it, every chunk it
 * sends passed in, and its deadlines ticked. */
function drive(session: VerisenseSession, sensor: TraceSensor) {
  const events: VerisenseSessionEvent[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;
  const take = (out: { writes: readonly { bytes: Uint8Array<ArrayBuffer> }[]; events: readonly VerisenseSessionEvent[] }) => {
    events.push(...out.events);
    for (const w of out.writes) void sensor.write(w.bytes);
    if (timer) clearTimeout(timer);
    const due = session.nextDeadline;
    if (due !== null) timer = setTimeout(() => take(session.tick(due)), Math.max(0, due - monotonicMs()));
  };
  const ready = sensor.open(
    (b) => take(session.receive(b)),
    () => take(session.linkLost()),
  );
  return {
    events,
    take,
    stop: () => timer && clearTimeout(timer),
    ready,
    until: async (what: (e: VerisenseSessionEvent) => boolean, ms = 2000) => {
      for (let waited = 0; waited < ms; waited += 10) {
        const found = events.find(what);
        if (found) return found;
        await sleep(10);
      }
      assert.fail(`not seen in ${ms} ms: ${JSON.stringify(events.map((e) => e.type))}`);
    },
  };
}

test("the binding's Verisense session runs its bootstrap and a calibration read against the recorded Verisense", async () => {
  const sensor = await recorded();
  assert.equal(sensor.verisense, true);
  assert.equal(sensor.name, "Verisense (recorded)");
  const session = new VerisenseSession(lib);
  const d = drive(session, sensor);
  try {
    await d.ready;
    d.take(session.connect());
    const ready = await d.until((e) => e.type === "ready");
    assert.ok(ready.type === "ready" && ready.production !== null);
    assert.equal(ready.production!["mac_id_short"], "2F31");
    assert.equal(session.state, State.READY);

    d.take(session.readCalibration());
    const result = await d.until((e) => e.type === "operationResult");
    assert.ok(result.type === "operationResult" && result.complete, JSON.stringify(result));
    const blob = d.events.find((e) => e.type === "calibration");
    assert.ok(blob?.type === "calibration" && blob.blocks === 14);
    // What the session wrote: the two configurations' reads and the calibration's.
    assert.deepEqual(sensor.writes.map(hexOf), ["130000", "140000", "1d0000"]);
  } finally {
    d.stop();
    session.close();
    await sensor.close();
  }
});

test("a request is answered as the recorded Verisense answered it each time, then by its header", async () => {
  const sensor = await recorded();
  const { received } = await opened(sensor);
  // STATUS2, as a host's connection read it three times: the battery 3950, 3945 and 3940 mV.
  const battery = async () => {
    const before = received.length;
    await sensor.write(bytes("1c0000"));
    await sleep(60);
    assert.equal(received.length, before + 1);
    const reply = received[before]!;
    assert.equal(reply[0], 0x3c);
    return reply[13]! | (reply[14]! << 8);
  };
  assert.deepEqual([await battery(), await battery(), await battery(), await battery()], [3950, 3945, 3940, 3940]);

  // A clock set is never recorded exactly: its header answers it, with the recorded ACK.
  received.length = 0;
  await sensor.write(bytes("2507001122334455667788"));
  await sleep(60);
  assert.deepEqual(received.map(hexOf), ["450000"]);

  // A debug command by its header and its mode: the BLE link's read and its optimisation.
  received.length = 0;
  await sensor.write(bytes("29010016"));
  await sleep(60);
  await sensor.write(bytes("29010017"));
  await sleep(60);
  assert.deepEqual(received.map((r) => hexOf(r).slice(0, 2)), ["39", "39"]);
  assert.equal(received[1]![3 + 8], 0x07, "the optimisation's result");
  await sensor.close();
});

test("a Verisense stream is sent cut to whole messages, and a stop ends it after the message in flight", async () => {
  const sensor = await recorded();
  const { received } = await opened(sensor);
  await sensor.write(bytes("2a010001"));
  await sleep(100);
  const stream = received.map(hexOf).join("");
  // Its ACK, then two whole stream messages of 0x40 bytes, nothing cut.
  assert.ok(stream.startsWith("4a00003a4000"));
  assert.equal(stream.length / 2, 3 + 2 * (3 + 0x40));

  // A stop as the first message's first chunk arrives: the rest of that message, then what the
  // recording sent after the stop, and nothing more of the stream.
  const late = new TraceSensor(lib, [await trace("verisense_session_streaming")]);
  const got: Uint8Array[] = [];
  await late.open(
    (b) => {
      got.push(b);
      if (b[0] === 0x3a && got.length === 2) void late.write(bytes("2a010002"));
    },
    () => {},
  );
  await late.write(bytes("2a010001"));
  await sleep(150);
  const all = got.map(hexOf).join("");
  const message = all.slice(6, 6 + 2 * (3 + 0x40));
  assert.ok(message.startsWith("3a4000") && message.length === 2 * (3 + 0x40), "the message in flight, whole");
  const after = all.slice(6 + message.length);
  assert.ok(after.startsWith("3a2c00") && after.endsWith("4a0000"), after);
  await sensor.close();
  await late.close();
});

test("the hooks hold a request's answers until released, fail the next of a kind once, and drop the link", async () => {
  const device = await verisense();
  const sensor = device.link();
  const { received, lost } = await opened(sensor);

  const hold = sensor.holdReplies(0x1c);
  await sensor.write(bytes("1c0000"));
  await sleep(60);
  assert.equal(hold.held, 1);
  assert.equal(received.length, 0, "held");
  // Other requests are answered meanwhile.
  await sensor.write(bytes("150000"));
  await sleep(60);
  assert.deepEqual(received.map((r) => hexOf(r).slice(0, 2)), ["35"]);
  hold.release();
  assert.equal(hold.held, 0);
  await sleep(60);
  assert.deepEqual(received.map((r) => hexOf(r).slice(0, 2)), ["35", "3c"]);

  // The next calibration read NACKed; the one after it answered as recorded.
  received.length = 0;
  device.failNext([0x1d, 0x00, 0x00], [0x7d, 0x00, 0x00]);
  await sensor.write(bytes("1d0000"));
  await sleep(30);
  await sensor.write(bytes("1d0000"));
  await sleep(60);
  assert.equal(hexOf(received[0]!), "7d0000");
  assert.equal(received[1]![0], 0x3d);

  assert.equal(device.drop("out of range"), true);
  assert.deepEqual(lost, ["out of range"]);
  await assert.rejects(sensor.write(bytes("1c0000")));
  assert.equal(device.drop(), false, "none open");
});

test("a hold set before a connection holds that connection's writes; a released write on a link since closed is not answered", async () => {
  const device = await verisense();
  const hold = device.holdReplies(0x13);
  const first = device.link();
  const { received } = await opened(first);
  await first.write(bytes("130000"));
  await first.close();
  const second = device.link();
  const again = await opened(second);
  await second.write(bytes("130000"));
  assert.equal(hold.held, 2);
  hold.release();
  await sleep(60);
  assert.equal(received.length, 0, "the closed link's write unanswered");
  assert.equal(again.received[0]![0], 0x33);
  await second.close();
});

test("the hooks act on the recorded Shimmer3R as well: a held battery read, and a drop the session reports", async () => {
  const device = new RecordedSensor(lib, [await trace("shimmer3r_session"), await trace("status_read_on_demand_while_ready")]);
  const link = device.link();
  const ended: string[] = [];
  const s = new ShimmerSession(lib, link, { onEnded: (why) => ended.push(why) });
  try {
    await s.start();
    assert.equal(s.state, State.READY);
    // GET_VBATT (0x95) held: the read waits until it is released.
    const hold = link.holdReplies(0x95);
    let read = false;
    const battery = s.readBattery().then(() => (read = true));
    await sleep(200);
    assert.equal(hold.held, 1);
    assert.equal(read, false);
    hold.release();
    await battery;
    assert.equal(read, true);

    assert.equal(device.drop("switched off"), true);
    await sleep(50);
    assert.equal(ended.length, 1, JSON.stringify(ended));
  } finally {
    await s.close();
  }
});

test("writes are answered in the order they were made, each in turn as the reply before it is reported sent", async () => {
  // GET_SHIMMER_VERSION twice, then GET_FW_VERSION, all made before a reply has come: answered in
  // that order, as a device answers, though GET_FW_VERSION's reply was recorded sooner after its
  // write (DEV-1741). The later two come from reporting the sends before them.
  const link = new RecordedSensor(lib, [await trace("shimmer3r_session")]).link();
  const { received } = await opened(link);
  try {
    for (const w of ["3f", "3f", "2e"]) await link.write(bytes(w));
    const expected = "ff250a" + "ff250a" + "ff2f030001000110";
    const joined = () => received.map(hexOf).join("");
    for (let waited = 0; joined().length < expected.length && waited < 5000; waited += 10) await sleep(10);
    assert.equal(joined(), expected);
  } finally {
    await link.close();
  }
});

test("what a replay cannot give, the device keeps: its red LED, a status it pushes, and a configuration read back as written, across links", async () => {
  const device = new RecordedSensor(lib, [
    await trace("shimmer3r_session"),
    await trace("status_read_on_demand_while_ready"),
    await trace("red_led_toggled"),
    await trace("config_bytes_written"),
  ]);
  const statuses: boolean[] = [];
  let written = -1;
  const s = new ShimmerSession(lib, device.link(), {
    onEvent: (e) => {
      if (e.type === EventType.STATUS) statuses.push(DeviceStatus.of(e).redLedOn);
    },
  });
  try {
    await s.start();
    assert.equal((await s.readStatus()).redLedOn, false);
    await s.toggleLed();
    assert.equal((await s.readStatus()).redLedOn, true, "the toggled LED, in the status");
    // A status the device pushes, framed for the link (the handshake's 1-byte checksum), reaches the session.
    const pushed = statuses.length;
    device.push([0x8a, 0x71, 0x25 | 0x80, 0x00]);
    await sleep(50);
    assert.ok(statuses.length > pushed, "the pushed status");

    // A configuration written reads back as written: a byte the recordings never wrote.
    const config = s.configuration.slice();
    config[3] = config[3]! ^ 0x04;
    const result = await s.writeConfiguration(config);
    assert.ok(result.complete, JSON.stringify(result));
    assert.equal(s.configuration[3], config[3]);
    written = config[3]!;
  } finally {
    await s.close();
  }
  // The device keeps its state across links: the LED stays on, the configuration as written.
  const again = new ShimmerSession(lib, device.link());
  try {
    await again.start();
    assert.equal((await again.readStatus()).redLedOn, true);
    assert.equal(again.configuration[3], written);
  } finally {
    await again.close();
  }
});

test("the module update channel: a stalled write reconnects and the update finishes, then the device reports the new version", async () => {
  const device = new RecordedSensor(lib, [await trace("if820_shimmer3r_v1_01_022"), await trace("bt_version_read")]);
  device.setUpdateOptions({ stallAbove: 200 });
  device.setVersionAfterUpdate("CYW20820 app=v01.04.18.18, stack=0x00000000, protocol=0x0104, hardware=0xf1");
  const s = new ShimmerSession(lib, device.link());
  await s.start();
  const image = Uint8Array.from({ length: 1300 }, (_, i) => (i * 7 + 3) & 0xff);
  const r = await s.updateModule(image);
  assert.equal(r.complete, true, r.message);
  await s.close();
  // The module restarts after its VERIFY, dropping whatever link is open then: wait for it, as a
  // host does, then a new link reads the version the update installed.
  await sleep(200);
  const again = new ShimmerSession(lib, device.link());
  try {
    await again.start();
    assert.match(await again.readBluetoothModuleVersion(), /v01\.04\.18\.18/);
  } finally {
    await again.close();
  }
});
