/**
 * ShimmerSession, the host over a link, against TraceSensor answering from the recorded Shimmer3R
 * session (conformance/traces/shimmer3r_session.trace): the handshake, a stream, a stop, the
 * battery and status, the device's clock, a dropped link, a link that does not open, and bytes a
 * byte at a time; the event markers and audio view against the recorded v1.01.026
 * (events_and_audio_view.trace); and BleLink over a stand-in for Web Bluetooth, to
 * bindings/HOST.md's rules.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  SdCommand,
  ShimmerSession,
  State,
  TraceSensor,
  type Link,
} from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { BleLink, type BleDevice } from "../src/web.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(new URL(`conformance/traces/${name}.trace`, root), "utf8");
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
      if (e.type === EventType.EVENT_RECORD) records.push(`${e.record.seq} ${e.record.message}`);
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
    for (const key of ["button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level"]) {
      assert.ok(keys.includes(key), key);
    }
    c.set("button_mode", 5);
    c.set("ttl_input", 1);
    c.set("audio_mode", 1);
    assert.equal(lib.audioModeRecordsSpeech(c.get("audio_mode")), false, "the fingerprint keeps no audio");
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
  await sensor.write(new Uint8Array([0x07]));
  await sleep(60);
  assert.equal(received.length, 1 + 20 * 5, "the ACK and 20 whole packets");
  await sensor.write(new Uint8Array([0x20]));
  await sleep(40);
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

test("streams and logs together, then stops both, against the recorded sensor", async () => {
  const link = new TraceSensor(lib, [
    await trace("shimmer3r_session"),
    await trace("streaming_and_logging_started_and_stopped"),
    await trace("streaming_and_logging_stopped_from_ready"),
  ]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    await s.startStreamingAndLogging();
    assert.equal(s.state, State.STREAMING);
    assert.equal(link.writes.at(-1)![0], 0x70, "START_SDBT");
    assert.equal(await s.stopStreamingAndLogging(), null, "a stop while streaming resolves with no logging result");
    assert.equal(s.state, State.READY);
    assert.equal(link.writes.at(-1)![0], 0x97, "STOP_SDBT");
    // From READY the same stop is a logging stop alone, and says how it ended.
    const stopped = await s.stopStreamingAndLogging();
    assert.ok(stopped !== null && typeof stopped.complete === "boolean", `from READY: ${JSON.stringify(stopped)}`);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("the SR number: the boards offered for the hardware, and one written and read back", async () => {
  const link = new TraceSensor(lib, [await trace("expansion_board_written")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    const hw = s.deviceIdentity!.hardwareVersion;
    const boards = s.srBoards();
    assert.deepEqual(boards, lib.srBoards(hw));
    assert.ok(boards.length > 0 && boards.every((b) => b.id > 0 && b.label.includes(`SR${b.id}`)), JSON.stringify(boards));
    const r = await s.writeExpansionBoard(48, 8, 1);
    assert.ok(r.complete, r.message);
    assert.ok(link.writes.some((w) => w[0] === 0x64), "SET_DAUGHTER_CARD_ID was sent");
    assert.equal(s.deviceIdentity!.expansionBoardId, 48, "the board read back is taken into the device");
    // A value that is not a byte is refused before anything is sent.
    const sent = link.writes.length;
    await assert.rejects(s.writeExpansionBoard(48, 300, 0), RangeError);
    assert.equal(link.writes.length, sent);
  } finally {
    await s.close();
  }
});

test("the link's checksum mode: set, read back, and refused for a mode the firmware does not take", async () => {
  const link = new TraceSensor(lib, [await trace("crc_mode_each_mode_sent_and_framed_after")]);
  const s = new ShimmerSession(lib, link);
  try {
    await s.start();
    assert.equal(s.crcMode, 1, "the handshake turns on one byte of checksum");
    for (const mode of [0, 2, 1]) {
      const r = await s.setCrcMode(mode);
      assert.ok(r.complete, r.message);
      assert.equal(s.crcMode, mode);
    }
    assert.equal(s.crcFailures, 0);
    const refused = await s.setCrcMode(3);
    assert.equal(refused.complete, false, "a mode of 3 is not a mode");
    assert.equal(s.crcMode, 1, "the mode in force is kept");
  } finally {
    await s.close();
  }
});
