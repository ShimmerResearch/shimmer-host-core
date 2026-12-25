/**
 * ShimmerSession, the host over a link, against TraceSensor answering from the recorded Shimmer3R
 * session (conformance/traces/logandstream/shimmer3r_session.trace): the handshake, a stream, a stop, the
 * battery and status, the device's clock, a dropped link, a link that does not open, and bytes a
 * byte at a time; the event markers and audio view against the recorded v1.01.026
 * (logandstream/events_and_audio_view.trace); and BleLink over a stand-in for Web Bluetooth, to
 * bindings/HOST.md's rules.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  State,
  TraceSensor,
  type Link,
} from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { BleLink, type BleDevice } from "../src/web.ts";
import { EventRecord, SdCommand, ShimmerSession, TimelineSource, audioModeRecordsSpeech } from "../src/logandstream.ts";
import { reportedErrors } from "./reportedErrors.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");
const sensor = async () =>
  new TraceSensor(lib, [await trace("shimmer3r_session"), await trace("status_read_on_demand_while_ready")]);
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

test("the event markers and audio view against the recorded v1.01.026: the probes, the settings checked and written, the records, both statuses", async () => {
  const view = await trace("events_and_audio_view");
  const records: string[] = [];
  const s = new ShimmerSession(lib, new TraceSensor(lib, [view]), {
    onEvent: (e) => {
      if (e.type === EventType.EVENT_RECORD) records.push(`${EventRecord.of(e).seq} ${EventRecord.of(e).message}`);
    },
  });
  try {
    await s.start();
    assert.deepEqual([s.eventChannel, s.audio], [null, null], "not asked yet");
    // LogAndStream v1.01.026 records audio by its version: nothing is sent.
    const audio = await s.probeAudio();
    assert.equal(audio.supported, true);
    assert.match(audio.message, /^audio recording: not asked; /);
    const events = await s.probeEventChannel();
    assert.deepEqual([events.complete, events.enabled], [true, false]);
    assert.deepEqual([s.eventChannel, s.audio], [true, true]);

    // The configuration taken afresh has both bytes' settings; the recorded edit, checked, is what
    // the recording wrote.
    const c = s.editConfiguration()!;
    const keys = c.settings.map((setting) => setting.key);
    for (const key of ["button_mode", "ttl_input", "audio_mode", "sound_level"]) {
      assert.ok(keys.includes(key), key);
    }
    // Its button mode is "As before": the log triggers are held, not offered, until the mode leaves it.
    assert.ok(!keys.includes("log_triggers"));
    assert.match(c.settingGate("log_triggers")!, /As before/);
    c.set("button_mode", 5);
    assert.ok(c.settings.some((setting) => setting.key === "log_triggers"));
    c.set("ttl_input", 1);
    c.set("audio_mode", 1);
    assert.equal(audioModeRecordsSpeech(lib, c.get("audio_mode")), false, "the fingerprint keeps no audio");
    c.applyFirmwareRules(s.protocol);
    assert.equal(c.applyFirmwareRules(s.protocol), 0, "nothing left to correct");
    const written = view.split("\n").find((line) => line.startsWith("call\twriteconfig\t"))!.split("\t")[4]!;
    assert.equal(Buffer.from(c.bytes).toString("hex"), written);
    const result = await s.writeConfiguration(c.bytes);
    c.close();
    assert.equal(result.complete, true, result.message);

    // The markers on: the inputs' state first, then the recorded press and release.
    const on = await s.setEventStream(true);
    assert.deepEqual([on.complete, on.enabled], [true, true]);
    await sleep(2000);
    assert.deepEqual(records, ["0 Initial state", "1 Button pressed", "2 Button released"]);
    const status = await s.readEventChannelStatus();
    assert.deepEqual(
      [status.inputsEnabled, status.streaming, status.ttlArmed, status.nextSeq, status.linkLost],
      [3, true, true, 3, 0],
    );
    assert.match(status.message, /^inputs 0x03, streaming, TTL armed/);
    const recorder = await s.readAudioStatus();
    assert.deepEqual([recorder.version, recorder.mode, recorder.state, recorder.fault], [1, 1, 0, 0]);
    const off = await s.setEventStream(false);
    assert.deepEqual([off.complete, off.enabled], [true, false]);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("a status read the device has not said it has is refused in the library's words, and nothing is sent", async () => {
  const link = await sensor();
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const sent = link.writes.length;
    await assert.rejects(s.readEventChannelStatus(), /^Error: read_event_channel_status\(\) not sent; the device has not said whether it has the event channel/);
    // LogAndStream v1.01.016 is older than audio recording: its version answers, no.
    const audio = await s.probeAudio();
    assert.equal(audio.supported, false);
    assert.equal(s.audio, false);
    await assert.rejects(s.readAudioStatus(), /^Error: read_audio_status\(\) not sent; /);
    assert.equal(link.writes.length, sent, "nothing went to the device");
    assert.equal(s.state, State.READY);
    assert.equal((await s.readStatus()).audioFault, false, "the session goes on");
  } finally {
    await s.close();
  }
});

test("reads the device's clock, and sets it", async () => {
  const link = new TraceSensor(lib, [await trace("shimmer3r_session"), await trace("clock_read_and_set")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    // The handshake set the device's clock from this host's, and it has run since: it reads this
    // host's time, not the time the recording read.
    const read = await s.readRealTimeClock();
    assert.ok(Math.abs(read - Date.now()) < 2000, `${new Date(read).toISOString()}`);
    await s.setRealTimeClock();
    assert.equal(link.writes.at(-1)![0], 0x8f, "SET_RWC");
    assert.ok(Math.abs((await s.readRealTimeClock()) - Date.now()) < 2000);
    await sleep(50);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("starts and stops SD logging, and stays READY", async () => {
  const link = new TraceSensor(lib, [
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

test("the recorded sensor sends a stream in whole packets, so a stop after all of it is acknowledged", async () => {
  // A start answered with an ACK and 20 five-byte packets, then 3 bytes of a 21st, as a recording
  // cut inside a packet ends.
  const packet = (n: number) => `00${n.toString(16).padStart(2, "0")}aabbcc`;
  const stream = Array.from({ length: 20 }, (_, n) => packet(n)).join("") + "00ffaa";
  const recorded = ["write\t07", "call\treceive\t10\t0\tff", `call\treceive\t20\t0\t${stream}`].join("\n");
  const sensor = new TraceSensor(lib, [recorded]);
  const received: number[] = [];
  await sensor.open((bytes) => received.push(...bytes), () => {});
  // Waits for the bytes, however slow the machine, then a little longer for any that should not come.
  const arrived = async (count: number) => {
    for (let waited = 0; received.length < count && waited < 5000; waited += 20) await sleep(20);
    await sleep(40);
  };
  await sensor.write(new Uint8Array([0x07]));
  await arrived(1 + 20 * 5);
  assert.equal(received.length, 1 + 20 * 5, "the ACK and 20 whole packets");
  await sensor.write(new Uint8Array([0x20]));
  await arrived(1 + 20 * 5 + 1);
  // The STOP's ACK, not the rest of a packet; with no checksum asked for on this link, a bare ACK.
  assert.deepEqual(received.slice(1 + 20 * 5), [0xff], "the STOP's ACK, not the rest of a packet");
  await sensor.close();
});

test("runs the factory test, resolves with its report, and is READY again", async () => {
  // The chips suite, its report in 20-byte reads, then a status the device pushed.
  const link = new TraceSensor(lib, [await trace("factory_test_split_with_a_status_after_it")]);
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

test("reads the Bluetooth module's version and the MAC address, and toggles the red LED", async () => {
  const link = new TraceSensor(lib, [await trace("bt_version_read"), await trace("red_led_toggled")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    assert.equal(s.macAddress, "E747AA7D2F31");
    assert.equal(
      await s.readBluetoothModuleVersion(),
      "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1",
    );
    assert.deepEqual(await s.toggleLed(), {
      complete: true,
      message: "red LED toggle: acknowledged; the device's status says whether it is on",
    });
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("reads the SD card's free space, lists a directory whole, and downloads a file in order", async () => {
  const link = new TraceSensor(lib, [
    await trace("sd_free_space"),
    await trace("sd_list_directory_paged"),
    await trace("sd_download_two_windows"),
  ]);
  const states: number[] = [];
  const s = new ShimmerSession(lib, link, {
    onEvent: (e) => {
      if (e.type === EventType.STATE_CHANGED) states.push(e.state);
    },
  });
  try {
    await s.start();
    const free = await s.sdFreeSpace();
    assert.equal(free.command, SdCommand.FREE_SPACE);
    assert.deepEqual(free.figures, [15558144, 15558656]);
    const entries = await s.sdListAll("data");
    assert.equal(entries.length, 19);
    assert.equal(entries[0]!.name, "DefaultTrial_1790927000");
    assert.equal(entries.at(-1)!.name, "Trial_16");

    const path = "data/DefaultTrial_1790927000/Shimmer_2F31-000/002";
    const chunks: [number, Uint8Array][] = [];
    const result = await s.sdDownload(path, { onData: (offset, bytes) => chunks.push([offset, bytes]) });
    assert.equal(result.complete, true);
    assert.deepEqual(result.figures, [132072, 2, 0, 0]);
    let at = 0;
    for (const [offset, bytes] of chunks) {
      assert.equal(offset, at, "in order, with no gap");
      for (let i = 0; i < bytes.length; i++) assert.equal(bytes[i], ((at + i) * 7) % 251);
      at += bytes.length;
    }
    assert.equal(at, 132072);
    assert.ok(states.includes(State.TRANSFERRING));
    assert.equal(s.state, State.READY);
    assert.equal(
      s.protocol.sdBackupPath(path, "2026-11-03_14.25.01"),
      `2026-11-03_14.25.01/e747aa7d2f31/${path}`,
    );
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

test("start() opens the link, once; a link that does not open fails start(), and then every step", async () => {
  const link = await sensor();
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    await assert.rejects(s.start(), /started already/);
    await assert.rejects(link.open(() => {}, () => {}), /opened once/);
  } finally {
    await s.close();
  }
  const refusing: Link = {
    name: "Shimmer3R-OFF",
    description: "BLE",
    open: async () => {
      throw new Error("the device is out of range");
    },
    write: async () => {},
    close: async () => {},
  };
  const failed = new ShimmerSession(lib, refusing);
  await assert.rejects(failed.start(), /out of range/);
  await assert.rejects(failed.readBattery(), /the link did not open: the device is out of range/);
  await failed.close();
});

test("the handshake and a stream over a link that delivers a byte at a time", async () => {
  const inner = await sensor();
  // HOST.md: how the bytes are cut into chunks does not matter.
  const bytewise: Link = {
    name: inner.name,
    description: inner.description,
    open: (onBytes, onLost) => inner.open((bytes) => bytes.forEach((b) => onBytes(Uint8Array.of(b))), onLost),
    write: (bytes) => inner.write(bytes),
    close: () => inner.close(),
  };
  let samples = 0;
  const s = new ShimmerSession(lib, bytewise, { onSample: () => samples++ });
  try {
    await s.start();
    assert.equal(s.state, State.READY);
    await s.startStreaming();
    await sleep(1000);
    assert.ok(samples > 20, `${samples} samples in 1 s at ${s.samplingRate} Hz`);
    await s.stopStreaming();
  } finally {
    await s.close();
  }
});

test("close() tells the link before the writes under way have gone, and closes it after them", async () => {
  const inner = await sensor();
  const order: string[] = [];
  let gone = (): void => {};
  let slow = false;
  const link: Link = {
    name: inner.name,
    description: inner.description,
    open: (onBytes, onLost) => inner.open(onBytes, onLost),
    write: async (bytes) => {
      if (slow) await new Promise<void>((r) => (gone = r));
      order.push("written");
      return inner.write(bytes);
    },
    willClose: () => void order.push("will close"),
    close: () => {
      order.push("closed");
      return inner.close();
    },
  };
  const s = new ShimmerSession(lib, link, {});
  await s.start();
  order.length = 0;
  slow = true;
  const asked = s.stopStreaming().catch(() => {});
  const starting = s.startStreaming().catch(() => {});
  await sleep(5);
  const closing = s.close();
  await sleep(5);
  assert.deepEqual(order, ["will close"]);
  slow = false;
  gone();
  await closing;
  await Promise.all([asked, starting]);
  assert.equal(order[0], "will close");
  assert.ok(order.includes("written"));
  assert.equal(order.at(-1), "closed");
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

test("BleLink finds the Shimmer3R's service, retries a discovery that fails, and carries bytes both ways", async () => {
  const fake = fakeDevice(1);
  const retries: number[] = [];
  const link = new BleLink(fake.device, { retryMs: 1, onRetry: (_e, n) => retries.push(n) });
  assert.equal(link.name, "Shimmer3R-FAKE");
  assert.equal(link.description, "BLE");
  await assert.rejects(link.write(new Uint8Array([0x3f])), /not open/);
  const got: number[][] = [];
  const lost: string[] = [];
  await link.open((b) => got.push([...b]), (why) => lost.push(why));
  assert.deepEqual(retries, [1]);
  await link.write(new Uint8Array([0x3f]));
  fake.characteristic.notify([0x25, 0x0a]);
  assert.deepEqual(fake.written, [[0x3f]]);
  assert.deepEqual(got, [[0x25, 0x0a]]);
  fake.device.drop();
  fake.device.drop();
  assert.deepEqual(lost, ["the device disconnected"], "onLost once");
  await assert.rejects(link.open(() => {}, () => {}), /opened once/);
});

test("BleLink abandons an attempt whose connect never returns, and tries again", async () => {
  const fake = fakeDevice(0);
  const server = fake.device.gatt!;
  const connect = server.connect.bind(server);
  let calls = 0;
  server.connect = (() => (++calls === 1 ? new Promise(() => {}) : connect())) as typeof server.connect;
  const retries: string[] = [];
  const link = new BleLink(fake.device, { retryMs: 1, openTimeoutMs: 20, onRetry: (e) => retries.push(String(e instanceof Error ? e.message : e)) });
  await link.open(() => {}, () => {});
  assert.equal(calls, 2);
  assert.match(retries[0] ?? "", /did not open within/);
});

test("BleLink lets go of a connection that lands after it gave up", async () => {
  const fake = fakeDevice(0);
  const server = fake.device.gatt!;
  const connect = server.connect.bind(server);
  server.connect = (() => new Promise((r) => setTimeout(() => r(connect()), 60))) as typeof server.connect;
  const link = new BleLink(fake.device, { attempts: 1, openTimeoutMs: 20 });
  await assert.rejects(link.open(() => {}, () => {}), /did not open within/);
  assert.equal(server.connected, false);
  await new Promise((r) => setTimeout(r, 120));
  assert.equal(server.connected, false, "the late connect was not left attached");
});

test("BleLink gives up after its attempts", async () => {
  const fake = fakeDevice(5);
  await assert.rejects(new BleLink(fake.device, { attempts: 2, retryMs: 1 }).open(() => {}, () => {}), /GATT Server is disconnected/);
});

test("BleLink's close() disconnects, and onLost is never called after it", async () => {
  const fake = fakeDevice(0);
  const link = new BleLink(fake.device);
  const lost: string[] = [];
  const got: number[][] = [];
  await link.open((b) => got.push([...b]), (why) => lost.push(why));
  await link.close();
  await link.close();
  assert.equal(fake.device.gatt?.connected, false);
  fake.characteristic.notify([0x25]);
  fake.device.drop();
  assert.deepEqual(got, []);
  assert.deepEqual(lost, []);
  await assert.rejects(link.write(new Uint8Array([0x3f])), /closed/);
});

// --- The session's promises for the calibration dump, the checksum mode, streaming and logging
// together, memory by address and the SR number ---------------------------------------------------

const hexOf = (bytes: ArrayLike<number>) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const unhexOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (h) => parseInt(h, 16));

test("the calibration dump: the handshake's, written and read back, and a write the device refuses", async () => {
  // The dump the recorded handshake read, as the core's trace of the same handshake has it.
  const recorded = (await trace("calibration_dump_written"))
    .split("\n")
    .find((l) => l.startsWith("calibdump\t") && l !== "calibdump\tnone")!
    .split("\t")[1]!;
  const link = await sensor();
  const s = new ShimmerSession(lib, link);
  try {
    assert.equal(s.calibrationDump, null, "before the handshake");
    await s.start();
    const before = s.calibrationDump!;
    assert.equal(hexOf(before), recorded);
    assert.equal(before.length, (before[0]! | (before[1]! << 8)) + 2, "its length's two bytes first");
    before[2] = before[2]! ^ 0xff;
    assert.equal(hexOf(s.calibrationDump!), recorded, "a copy");

    // A byte of its first record's time stamp changed, written, and read back as written.
    const dump = unhexOf(recorded);
    dump[20] = dump[20]! ^ 0x01;
    const sent = link.writes.length;
    const result = await s.writeCalibrationDump(dump);
    assert.deepEqual(result, {
      complete: true,
      samplingRate: s.samplingRate,
      message: `calibration dump: ${Math.ceil(dump.length / 128)} chunk(s) written and read back`,
    });
    const chunks = link.writes.slice(sent).filter((w) => w[0] === 0x98);
    assert.equal(chunks.length, Math.ceil(dump.length / 128), "SET_CALIB_DUMP in chunks of 128");
    assert.deepEqual(s.calibrationDump, dump);
    assert.deepEqual(s.protocol.calibrationDump, dump);
    assert.equal(s.state, State.READY);

    // Refused (NACK), as a device logging to its SD card refuses it: not complete, and what it
    // holds is read back.
    link.failNext(0x98, [0xfe]);
    const refused = await s.writeCalibrationDump(unhexOf(recorded));
    assert.equal(refused.complete, false);
    assert.match(refused.message, /^calibration dump: refused \(NACK\)/);
    assert.deepEqual(s.calibrationDump, dump, "the device kept what it held");
  } finally {
    await s.close();
  }
});

test("the inquiry and the status bytes, from the handshake and a pushed status", async () => {
  const link = await sensor();
  const s = new ShimmerSession(lib, link);
  try {
    assert.equal(s.protocol.inquiryResponse, null);
    assert.equal(s.protocol.inquiryChannelIds, null);
    assert.equal(s.protocol.statusBytes, null);
    assert.equal(s.protocol.statusPushed, null);
    await s.start();
    const inquiry = s.protocol.inquiryResponse!;
    // The divider, 7 configuration bytes, the channel count, the buffer size, the channel IDs.
    const count = inquiry[9]!;
    assert.equal(inquiry.length, 11 + count);
    assert.deepEqual(s.protocol.inquiryChannelIds, Array.from(inquiry.slice(11)));
    assert.equal(s.protocol.statusBytes!.length, 2, "a Shimmer3R's two status bytes");
    assert.equal(s.protocol.statusPushed, false, "the handshake's read");
    link.sensor.push([0x8a, 0x71, 0x24, 0x00]);
    await sleep(50);
    assert.deepEqual(Array.from(s.protocol.statusBytes!), [0x24, 0x00]);
    assert.equal(s.protocol.statusPushed, true);
    await s.readStatus();
    assert.equal(s.protocol.statusPushed, false, "read on request");
  } finally {
    await s.close();
  }
});

test("setCrcMode resolves with its result: a mode set and framed after, and one refused unsent", async () => {
  const link = await sensor();
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    assert.equal(s.protocol.crcMode, 1, "the handshake's");
    const off = await s.setCrcMode(0);
    assert.equal(off.complete, true, off.message);
    assert.equal(s.protocol.crcMode, 0);
    assert.equal(typeof (await s.readStatus()).docked, "boolean", "a status framed without one");
    const two = await s.setCrcMode(2);
    assert.equal(two.complete, true, two.message);
    assert.equal(s.protocol.crcMode, 2);
    assert.equal(typeof (await s.readStatus()).docked, "boolean", "a status framed with two");
    const sent = link.writes.length;
    const refused = await s.setCrcMode(3);
    assert.equal(refused.complete, false);
    assert.match(refused.message, /not sent/);
    assert.equal(link.writes.length, sent, "nothing sent");
    assert.equal(s.protocol.crcMode, 2);
    assert.equal(s.state, State.READY, "the session goes on");
  } finally {
    await s.close();
  }
});

test("streams and logs together, then stops; stops logging alone from READY; and a refused start rejects at once", async () => {
  let samples = 0;
  const link = new TraceSensor(lib, [
    await trace("shimmer3r_session"),
    await trace("streaming_and_logging_started_and_stopped"),
    await trace("streaming_and_logging_stopped_from_ready"),
  ]);
  const s = new ShimmerSession(lib, link, { onSample: () => samples++ });
  try {
    await s.start();
    await s.startStreamingAndLogging();
    assert.equal(s.state, State.STREAMING);
    assert.equal(link.writes.at(-1)![0], 0x70, "START_SDBT");
    await sleep(300);
    assert.ok(samples > 0, `${samples} samples`);
    await s.stopStreamingAndLogging();
    assert.equal(s.state, State.READY);
    assert.equal(link.writes.at(-1)![0], 0x97, "STOP_SDBT");

    // From READY, STOP_SDBT stops logging alone: resolves once acknowledged.
    await s.stopStreamingAndLogging();
    assert.equal(link.writes.at(-1)![0], 0x97);
    assert.equal(s.state, State.READY);

    // Refused (NACK), as firmware that cannot log refuses it: back to READY, rejected at once.
    link.failNext(0x70, [0xfe]);
    const asked = Date.now();
    await assert.rejects(
      s.startStreamingAndLogging(),
      /^Error: SD logging start: refused \(NACK\); .*and started nothing, not even the stream$/,
    );
    assert.ok(Date.now() - asked < 2000, "no timeout waited out");
    assert.equal(s.state, State.READY);
    assert.equal(typeof (await s.readStatus()).docked, "boolean", "the session goes on");
  } finally {
    await s.close();
  }
});

test("a start of the two together that the library refuses unsent rejects at once, in its words", async () => {
  // No release the library connects to lacks START_SDBT (it came with LogAndStream v0.1.0, the
  // first it takes), so the core's refusal is stood in for: the call answers as it does for
  // firmware without it, a DISCARDED saying why, nothing sent, and the state READY.
  const link = await sensor();
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const why =
      "start_streaming_and_logging() not sent; LogAndStream v0.00.255 has no streaming and logging together commands; it came with v0.01.000";
    s.protocol.startStreamingAndLogging = () => ({
      writes: [],
      events: [{ type: EventType.DISCARDED, message: why }],
    });
    const sent = link.writes.length;
    const asked = Date.now();
    await assert.rejects(s.startStreamingAndLogging(), { message: why });
    assert.ok(Date.now() - asked < 2000, "no timeout waited out");
    assert.equal(link.writes.length, sent, "nothing sent");
    assert.equal(s.state, State.READY);
    assert.equal(typeof (await s.readStatus()).docked, "boolean", "the session goes on");
  } finally {
    await s.close();
  }
});

test("the configuration memory written by address: the bytes put in, the whole configuration written and read back", async () => {
  const s = new ShimmerSession(lib, await sensor());
  try {
    await s.start();
    const before = s.configuration.slice();
    // A byte the recordings never wrote, as the configuration write's own test changes it.
    const changed = Uint8Array.of(before[3]! ^ 0x04);
    const result = await s.writeConfigurationMemory(3, changed);
    assert.equal(result.complete, true, result.message);
    assert.equal(result.samplingRate, s.samplingRate);
    const expected = before.slice();
    expected[3] = changed[0]!;
    assert.deepEqual(s.configuration, expected, "only that byte changed");
    assert.deepEqual(await s.readConfigurationMemory(0, expected.length), expected, "as the device holds it");
    assert.equal(s.state, State.READY);

    // Bytes that run past the configuration's end fail the protocol, as a configuration of another
    // length does: nothing is written, and the session ends.
    await assert.rejects(
      s.writeConfigurationMemory(expected.length - 1, Uint8Array.of(1, 2)),
      new RegExp(`given 2 byte\\(s\\) at offset ${expected.length - 1}; the configuration is offsets 0 to ${expected.length - 1}`),
    );
  } finally {
    await s.close();
  }
});

test("memory by address: the configuration memory and the expansion board's read and written, and the SR number", async () => {
  const link = await sensor();
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const config = await s.readConfigurationMemory(0, 200);
    assert.deepEqual(config, s.configuration.slice(0, 200), "as the handshake read it");
    assert.deepEqual(
      link.writes
        .filter((w) => w[0] === 0x8e)
        .slice(-2)
        .map((w) => w[1]),
      [128, 72],
      "in chunks of 128",
    );

    const data = Uint8Array.from({ length: 150 }, (_, i) => i);
    const written = await s.writeExpansionBoardMemory(16, data);
    assert.equal(written.complete, true, written.message);
    assert.deepEqual(await s.readExpansionBoardMemory(16, 150), data);

    const board = await s.writeExpansionBoard(47, 8, 1);
    assert.equal(board.complete, true, board.message);
    assert.equal(s.deviceIdentity?.expansionBoardId, 47);
    const none = await s.writeExpansionBoard(0, 0, 0);
    assert.equal(none.complete, false);
    assert.match(none.message, /not sent/);
    // A value that is not a byte throws before anything is sent or awaited, and the session goes on.
    const sent = link.writes.length;
    assert.throws(() => s.writeExpansionBoard(256, 8, 1), RangeError);
    assert.equal(link.writes.length, sent);
    assert.equal(typeof (await s.readStatus()).docked, "boolean");
  } finally {
    await s.close();
  }
});

test("a read by address that is not complete rejects with its result's message", async () => {
  // LogAndStream v0.5.3: older than the configuration memory (v0.5.4) and the expansion board's
  // memory commands (v1.00.003), so neither read is sent.
  const link = new TraceSensor(lib, [await trace("older_shimmer3_v0_5_3_handshake_and_stream")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const sent = link.writes.length;
    await assert.rejects(s.readConfigurationMemory(0, 16), /^Error: configuration memory read: not sent; LogAndStream v0\.05\.003 has no configuration memory/);
    await assert.rejects(s.readExpansionBoardMemory(0, 16), /^Error: expansion board memory read: not sent; .* it came with v1\.00\.003$/);
    assert.equal(link.writes.length, sent, "nothing sent");
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

// --- C ABI 27 ----------------------------------------------------------------------------------

test("the factory test's report comes as it is collected, the parts making the result's report", async () => {
  const link = new TraceSensor(lib, [await trace("factory_test_split_with_a_status_after_it")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const parts: string[] = [];
    const result = await s.factoryTest(2, { onText: (text) => parts.push(text) });
    assert.ok(parts.length > 1, `${parts.length} parts`);
    assert.match(parts[0]!, /^\/\/\*+ TEST START \*+\/\/\r\n/, "from the TEST START line, whole");
    assert.equal(parts.join(""), result.report);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("a factory test whose wait is aborted rejects at once; the session is READY once the report ends", async () => {
  const link = new TraceSensor(lib, [await trace("factory_test_split_with_a_status_after_it")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    await s.whenFactoryTestIdle();
    const stop = new AbortController();
    const parts: string[] = [];
    const run = s.factoryTest(2, { onText: (text) => parts.push(text), signal: stop.signal });
    assert.equal(s.state, State.FACTORY_TESTING);
    stop.abort();
    await assert.rejects(run, (e: unknown) => e instanceof Error && e.name === "AbortError");
    assert.deepEqual(parts, [], "nothing after the abort");
    await s.whenFactoryTestIdle();
    assert.equal(s.state, State.READY, "the report swallowed to its end by the library");
    assert.equal(link.writes.filter((w) => w[0] === 0xa8).length, 1, "SET_FACTORY_TEST, once");
    await assert.rejects(
      s.factoryTest(2, { signal: AbortSignal.abort() }),
      (e: unknown) => e instanceof Error && e.name === "AbortError",
      "an aborted signal sends nothing",
    );
    assert.equal(link.writes.filter((w) => w[0] === 0xa8).length, 1);
  } finally {
    await s.close();
  }
});

test("sets the device's clock to a given time, and refuses one that is not a whole number from 0", async () => {
  const link = new TraceSensor(lib, [await trace("shimmer3r_session"), await trace("clock_set_to_a_given_time")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const at = 1767225600123;
    await s.setRealTimeClock(at);
    const ticks = BigInt(Math.trunc(at * 32.768));
    const le = Array.from({ length: 8 }, (_, i) => Number((ticks >> BigInt(8 * i)) & 0xffn));
    assert.deepEqual(Array.from(link.writes.at(-1)!), [0x8f, ...le], "SET_RWC with that time");
    const read = await s.readRealTimeClock();
    // Read back from 1 ms early: each way truncates, as the Java driver converts the two.
    assert.ok(read - at >= -1 && read - at < 2000, `${new Date(read).toISOString()}`);
    const sent = link.writes.length;
    await assert.rejects(s.setRealTimeClock(-1), RangeError);
    await assert.rejects(s.setRealTimeClock(1.5), RangeError);
    assert.equal(link.writes.length, sent, "nothing sent");
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("the library leaves the device's clock alone with autoClock off: no SET_RWC at the handshake or a log start", async () => {
  const link = new TraceSensor(lib, [
    await trace("shimmer3r_session"),
    await trace("logging_started"),
    await trace("auto_clock_off"),
  ]);
  const s = new ShimmerSession(lib, link, { autoClock: false });
  try {
    assert.equal(s.protocol.autoClock, false);
    await s.start();
    assert.ok(!link.writes.some((w) => w[0] === 0x8f), "no SET_RWC in the handshake");
    const started = await s.startLogging();
    assert.ok(started.complete, started.message);
    assert.deepEqual(link.writes.at(-1), new Uint8Array([0x92]), "START_LOGGING_ONLY alone");
    assert.ok(!link.writes.some((w) => w[0] === 0x8f));
    await s.setRealTimeClock();
    assert.equal(link.writes.at(-1)![0], 0x8f, "the host's own clock set");
  } finally {
    await s.close();
  }
  const on = new ShimmerSession(lib, await sensor());
  try {
    assert.equal(on.protocol.autoClock, true, "on by default");
  } finally {
    await on.close();
  }
});

test("handshakeCrcMode chooses the checksum mode the handshake turns on: SET_CRC once, with 2 or with 0", async () => {
  for (const [mode, name] of [
    [2, "handshake_crc_two_bytes"],
    [0, "handshake_crc_off"],
  ] as const) {
    const link = new TraceSensor(lib, [await trace("shimmer3r_session"), await trace(name)]);
    const s = new ShimmerSession(lib, link, { handshakeCrcMode: mode });
    try {
      assert.equal(s.protocol.handshakeCrcMode, mode);
      await s.start();
      const sent = link.writes.filter((w) => w[0] === 0x8b).map((w) => [...w]);
      assert.deepEqual(sent, [[0x8b, mode]], `mode ${mode}`);
      assert.equal(s.protocol.crcMode, mode);
      assert.equal(s.protocol.crcFailures, 0);
      assert.equal(s.state, State.READY);
    } finally {
      await s.close();
    }
  }
  const s = new ShimmerSession(lib, await sensor());
  try {
    assert.equal(s.protocol.handshakeCrcMode, 1, "one byte by default");
    assert.throws(() => s.protocol.setHandshakeCrcMode(3), RangeError);
    assert.equal(s.protocol.handshakeCrcMode, 1);
  } finally {
    await s.close();
  }
});

test("sensorClockTime gives the stream a RealTime channel, last, placed exactly on a Shimmer3R's clock after a read", async () => {
  const firsts: number[] = [];
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("timeline_shimmer3r_exact")]), {
    sensorClockTime: true,
    onSample: (values) => {
      if (firsts.length === 0) firsts.push(values[values.length - 1]!);
    },
  });
  try {
    assert.equal(s.protocol.sensorClockTime, true, "set before the handshake");
    await s.start();
    const last = s.channels.at(-1)!;
    assert.deepEqual([last.name, last.units], ["RealTime", "ms"]);
    const before = s.timeline;
    assert.equal(before, null, "nothing placed before a stream");
    const read = await s.readRealTimeClock();
    await s.startStreaming();
    await sleep(500);
    await s.stopStreaming();
    const t = s.timeline;
    assert.ok(t !== null && firsts.length === 1, "the first sample placed");
    assert.equal(t.source, TimelineSource.EXACT);
    assert.equal(t.uncertaintyMs, 0);
    assert.equal(t.recoveredWraps, 0);
    assert.ok(t.wrapMarginMs > 0, `wrap margin ${t.wrapMarginMs} ms`);
    assert.ok(Number.isFinite(t.skewMs), `skew ${t.skewMs} ms, from the read`);
    assert.equal(firsts[0], t.firstSampleMs, "the first sample's RealTime is the timeline's");
    // The recorded packets carry the recording's counter while the sensor's clock is this host's,
    // so only the wrap's choice holds: the value nearest the read, within half the 24-bit
    // counter's 512 s period.
    assert.ok(Math.abs(t.firstSampleMs - read) <= 257000, `${t.firstSampleMs - read} ms after the read`);
  } finally {
    await s.close();
  }
  const off = new ShimmerSession(lib, await sensor());
  try {
    assert.equal(off.protocol.sensorClockTime, false, "off by default");
    await off.start();
    assert.ok(!off.channels.some((c) => c.name === "RealTime"));
    assert.equal(off.timeline, null);
  } finally {
    await off.close();
  }
});

test("inquire and readCalibrationDump read again on their own and resolve with what they read", async () => {
  const link = await sensor();
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const inquiry = s.protocol.inquiryResponse!;
    const dump = s.calibrationDump!;
    let sent = link.writes.length;
    const again = await s.inquire();
    assert.deepEqual(again, inquiry);
    assert.deepEqual(link.writes.slice(sent).map((w) => w[0]), [0x01], "INQUIRY alone");
    assert.equal(s.state, State.READY);

    sent = link.writes.length;
    const read = await s.readCalibrationDump();
    assert.deepEqual(read, dump);
    const pages = link.writes.slice(sent);
    assert.ok(pages.length > 0 && pages.every((w) => w[0] === 0x9a), "GET_CALIB_DUMP's pages alone");
    assert.equal(pages.length, Math.ceil(dump.length / 128));
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("BleLink tears down if closed while opening and stops if onRetry throws", async () => {
  let retries = 0;
  let rejectRetryConnect!: (e: Error) => void;
  const fakeDevice = {
    name: "Shimmer3R-TEST",
    gatt: {
      connected: false,
      connect: () => new Promise<void>((_, reject) => (rejectRetryConnect = reject)),
      disconnect: () => {},
    },
  } as unknown as BleDevice;
  const link = new BleLink(fakeDevice, {
    attempts: 3,
    retryMs: 5,
    onRetry: () => {
      retries++;
      throw new Error("retry aborted");
    },
  });
  const opening = link.open(
    () => {},
    () => {},
  );
  rejectRetryConnect(new Error("connect failed"));
  await assert.rejects(opening, /retry aborted/);
  assert.equal(retries, 1);

  let closedEarly = false;
  const slowDevice = {
    name: "Shimmer3R-SLOW",
    gatt: {
      connected: true,
      connect: () => new Promise<void>(() => {}),
      disconnect: () => {
        closedEarly = true;
      },
    },
  } as unknown as BleDevice;
  const slow = new BleLink(slowDevice, { attempts: 1, openTimeoutMs: 5000 });
  const slowOpen = slow.open(
    () => {},
    () => {},
  );
  await slow.close();
  assert.equal(closedEarly, true);
  void slowOpen.catch(() => {});
});

// --- What a host's handlers throw --------------------------------------------------------------

test("a session's handlers that throw every time are reported, and every step still ends", async () => {
  const reported = reportedErrors();
  const link = await sensor();
  let heard = 0;
  let samples = 0;
  const s = new ShimmerSession(lib, link, {
    onEvent: () => {
      heard++;
      throw new Error("a session handler's own");
    },
    onSample: () => {
      samples++;
      throw new Error("a sample handler's own");
    },
    onEnded: (reason) => {
      throw new Error(`a session's onEnded: ${reason}`);
    },
  });
  const within = <T>(work: Promise<T>) => Promise.race([work, sleep(5000).then(() => null)]);
  assert.notEqual(await within(s.start()), null);
  assert.equal(s.state, State.READY);
  assert.match(s.identity ?? "", /^Shimmer3R /);
  for (let n = 0; n < 2; n++) assert.ok((await within(s.readBattery()))!.volts > 3);
  assert.notEqual(await within(s.startStreaming()), null);
  await sleep(1000);
  assert.ok(samples > 20, `${samples} samples`);
  assert.equal(reported("a session handler's own").length, heard);
  assert.equal(reported("a sample handler's own").length, samples);
  link.drop("out of range");
  assert.deepEqual(reported("a session's onEnded"), ["a session's onEnded: out of range"]);
  await sleep(5);
  assert.throws(() => s.protocol.readBattery(), /closed/);
});

test("what a factory test's onText throws rejects the test, once the device has ended it", async () => {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("factory_test_split_with_a_status_after_it")]));
  try {
    await s.start();
    let called = 0;
    const run = s.factoryTest(2, {
      onText: () => {
        called++;
        throw new Error("nowhere to show it");
      },
    });
    await assert.rejects(Promise.race([run, sleep(5000)]), /nowhere to show it/);
    assert.equal(called, 1);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("what a download's onData throws stops the download and rejects it, and the session goes on", async () => {
  const link = new TraceSensor(lib, [await trace("sd_download_two_windows"), await trace("sd_free_space")]);
  const s = new ShimmerSession(lib, link);
  const path = "data/DefaultTrial_1790927000/Shimmer_2F31-000/002";
  try {
    await s.start();
    let called = 0;
    const run = s.sdDownload(path, {
      onData: () => {
        called++;
        throw new Error("the disk is full");
      },
    });
    await assert.rejects(Promise.race([run, sleep(5000)]), /the disk is full/);
    assert.equal(called, 1);
    assert.equal(s.state, State.READY);
    assert.equal(link.writes.filter((w) => w[0] === 0xc7).length, 1, "SD_TRANSFER_ABORT, once");
    assert.equal((await s.sdFreeSpace()).complete, true);
  } finally {
    await s.close();
  }
});
