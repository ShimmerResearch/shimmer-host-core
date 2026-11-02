/**
 * ShimmerSession, the host over a link, against TraceSensor answering from the recorded Shimmer3R
 * session (conformance/traces/shimmer3r_session.trace): the handshake, a stream, a stop, the
 * battery and status, the device's clock, a dropped link; and openBleLink over a stand-in for Web
 * Bluetooth.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  LogAndStream,
  ShimmerSession,
  State,
  TraceSensor,
  openBleLink,
  type BleDevice,
} from "../src/index.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
const lib = await LogAndStream.load(await readFile(wasm));
const trace = (name: string) => readFile(new URL(`conformance/traces/${name}.trace`, root), "utf8");
const sensor = async () =>
  new TraceSensor([await trace("shimmer3r_session"), await trace("status_read_on_demand_while_ready")]);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

test("the handshake against the recorded Shimmer3R, then a stream and a stop", async () => {
  let samples = 0;
  const s = new ShimmerSession(lib, await sensor(), { onSample: () => samples++ });
  try {
    await s.start();
    assert.equal(s.state, State.READY);
    assert.match(s.identity ?? "", /^Shimmer3R /);
    assert.ok(s.samplingRate > 0);
    assert.ok(s.battery !== null, "the handshake reads the battery");
    await s.startStreaming();
    await sleep(1500);
    assert.ok(samples > 30, `${samples} samples in 1.5 s at ${s.samplingRate} Hz`);
    await s.stopStreaming();
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("reads the battery and the status on request", async () => {
  const s = new ShimmerSession(lib, await sensor());
  try {
    await s.start();
    const battery = await s.readBattery();
    assert.ok(battery.volts > 3 && battery.volts < 4.5, `${battery.volts} V`);
    const status = await s.readStatus();
    assert.equal(typeof status.docked, "boolean");
    assert.equal(s.status, status);
  } finally {
    await s.close();
  }
});

test("reads the device's clock, and sets it", async () => {
  const link = new TraceSensor([await trace("shimmer3r_session"), await trace("clock_read_and_set")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    // As recorded: the device's clock read as 2026-10-02 12:00:00 UTC.
    assert.equal(await s.readRealTimeClock(), Date.UTC(2026, 9, 2, 12));
    await s.setRealTimeClock();
    assert.equal(link.writes.at(-1)![0], 0x8f, "SET_RWC");
    await sleep(50);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("starts and stops SD logging, and stays READY", async () => {
  const link = new TraceSensor([
    await trace("shimmer3r_session"),
    await trace("logging_started"),
    await trace("logging_stopped"),
  ]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const started = await s.startLogging();
    assert.ok(started.complete, started.message);
    assert.match(started.message, /^SD logging start: acknowledged/);
    assert.deepEqual(
      link.writes.slice(-2).map((w) => w[0]),
      [0x8f, 0x92],
      "the clock set, then the start",
    );
    assert.equal(s.state, State.READY);
    const stopped = await s.stopLogging();
    assert.deepEqual(stopped, { complete: true, message: "SD logging stop: acknowledged" });
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("runs the factory test, resolves with its report, and is READY again", async () => {
  // The chips suite, its report in 20-byte reads, then a status the device pushed.
  const link = new TraceSensor([await trace("factory_test_split_with_a_status_after_it")]);
  const states: number[] = [];
  const s = new ShimmerSession(lib, link, {
    onEvent: (e) => {
      if (e.type === EventType.STATE_CHANGED) states.push(e.state);
    },
  });
  try {
    await s.start();
    const result = await s.factoryTest(2);
    assert.equal(link.writes.at(-1)![0], 0xa8, "SET_FACTORY_TEST");
    assert.deepEqual(
      { ...result, report: undefined },
      {
        complete: true,
        outcome: FactoryTestOutcome.COMPLETE,
        suite: 2,
        verdict: FactoryTestVerdict.PASS,
        failureMask: 0,
        report: undefined,
      },
    );
    assert.match(result.report, /^\/\/\*+ TEST START \*+\/\/\r\n/);
    assert.match(result.report, /\r\nOverall Result = PASS\r\n\/\/\*+ TEST END \*+\/\/\r\n$/);
    assert.ok(states.includes(State.FACTORY_TESTING));
    assert.equal(s.state, State.READY);
    await sleep(50);
    assert.equal(s.status?.sdPresent, true, "the status pushed after the report");
  } finally {
    await s.close();
  }
});

test("a link that drops mid-stream ends the session, and what was awaited fails", async () => {
  const link = await sensor();
  let ended: string | null = null;
  const s = new ShimmerSession(lib, link, { onEnded: (why) => (ended = why) });
  await s.start();
  await s.startStreaming();
  const stopping = s.stopStreaming();
  link.drop("out of range");
  await assert.rejects(stopping, /out of range/);
  assert.equal(ended, "out of range");
  await assert.rejects(s.readBattery(), /out of range/);
  await s.close();
});

test("a closed session refuses further steps, and closes twice", async () => {
  const s = new ShimmerSession(lib, await sensor());
  await s.close();
  await s.close();
  await assert.rejects(s.start(), /closed/);
});

/** A stand-in for a Web Bluetooth device, failing its service discovery a given number of times. */
function fakeDevice(failures: number) {
  const listeners = new Map<string, Set<() => void>>();
  const on = (type: string, l: () => void) => (listeners.get(type) ?? listeners.set(type, new Set()).get(type)!).add(l);
  const off = (type: string, l: () => void) => listeners.get(type)?.delete(l);
  const written: number[][] = [];
  let connected = false;
  let attempts = 0;
  const characteristic = {
    value: null as DataView | null,
    startNotifications: async () => characteristic,
    writeValueWithoutResponse: async (v: Uint8Array) => void written.push([...v]),
    addEventListener: on,
    removeEventListener: off,
    notify(bytes: number[]) {
      characteristic.value = new DataView(new Uint8Array(bytes).buffer);
      for (const l of listeners.get("characteristicvaluechanged") ?? []) l();
    },
  };
  const server = {
    get connected() {
      return connected;
    },
    connect: async () => ((connected = true), server),
    disconnect: () => void (connected = false),
    async getPrimaryService(uuid: string) {
      attempts++;
      if (attempts <= failures) throw new Error("GATT Server is disconnected. Cannot retrieve services.");
      if (uuid !== "65333333-a115-11e2-9e9a-0800200ca100") {
        throw Object.assign(new Error("No Services matching UUID found in Device."), { name: "NotFoundError" });
      }
      return { getCharacteristic: async () => characteristic };
    },
  };
  const device: BleDevice & { drop(): void } = {
    id: "fake",
    name: "Shimmer3R-FAKE",
    gatt: server,
    addEventListener: on,
    removeEventListener: off,
    drop: () => {
      connected = false;
      for (const l of listeners.get("gattserverdisconnected") ?? []) l();
    },
  };
  return { device, characteristic, written, attempts: () => attempts };
}

test("openBleLink finds the Shimmer3R's service, retries a discovery that fails, and carries bytes both ways", async () => {
  const fake = fakeDevice(1);
  const retries: number[] = [];
  const link = await openBleLink(fake.device, { retryMs: 1, onRetry: (_e, n) => retries.push(n) });
  assert.deepEqual(retries, [1]);
  assert.equal(link.name, "Shimmer3R-FAKE");
  const got: number[][] = [];
  let closedWith: string | null = null;
  link.onBytes = (b) => got.push([...b]);
  link.onClosed = (why) => (closedWith = why);
  await link.write(new Uint8Array([0x3f]));
  fake.characteristic.notify([0x25, 0x0a]);
  assert.deepEqual(fake.written, [[0x3f]]);
  assert.deepEqual(got, [[0x25, 0x0a]]);
  fake.device.drop();
  assert.equal(closedWith, "the device disconnected");
});

test("openBleLink gives up after its attempts", async () => {
  const fake = fakeDevice(5);
  await assert.rejects(openBleLink(fake.device, { attempts: 2, retryMs: 1 }), /GATT Server is disconnected/);
});
