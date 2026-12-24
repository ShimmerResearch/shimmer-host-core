/**
 * VerisenseConnection over a scripted Verisense, answering with the replies the recorded sessions
 * hold (conformance/traces/verisense): both configurations read, the status, the clock, the
 * calibration and a stream; requests queued, and one out of place refused without failing the
 * session; and connecting: a device that answers nothing until it has paired asked again over the
 * same link, any other failure on a new one, and close() ending it at any point.
 *
 * And the links it runs over: VerisenseBleLink over a stand-in for Web Bluetooth and VerisenseUsbLink
 * over one for a serial port, with their choosers; and what the shared link (gatt.ts) does for a
 * device that takes each write as a whole request.
 *
 * A request waits 3 s for its reply, so the tests that need one unanswered take that long: they run
 * side by side.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { describe, test } from "node:test";

import { State, tapLink, type Link } from "../src/index.ts";
import { GattLink, type GattCharacteristic, type GattDevice, type OpenOptions } from "../src/gatt.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  VERISENSE_REQUEST_OPTIONS,
  VERISENSE_SERIAL_REQUEST_OPTIONS,
  VerisenseBleLink,
  VerisenseUsbLink,
  allowedVerisensePorts,
  requestVerisense,
  requestVerisensePort,
  type BleDevice,
  type SerialPortLike,
} from "../src/web.ts";
import {
  VERISENSE_DFU_SERVICE,
  VERISENSE_GATT,
  VERISENSE_THROUGHPUT_MAX_DURATION_MS,
  VerisenseConnection,
  VerisenseHardwareTest,
  VerisenseQuery,
  type VerisenseConnectionOptions,
  type VerisenseConnectionRetry,
  type VerisenseSessionEvent,
} from "../src/verisense.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));

const unhex = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

// The requests, as the traces write them.
const READ_PRODUCTION = "130000";
const READ_OPERATIONAL = "140000";
const READ_STATUS2 = "1c0000";
const READ_TIME = "150000";
const READ_CALIBRATION = "1d0000";
const START = "2a010001";
const STOP = "2a010002";
const DISCONNECT = "2b0000";
/** The device's: no more logged data. */
const END_OF_DATA = "420000";

/** Each request of a recorded session, with the notifications that first answered it. */
async function repliesOf(name: string): Promise<Map<string, string[]>> {
  const replies = new Map<string, string[]>();
  let to: string[] | null = null;
  for (const line of (await readFile(traceUrl(name), "utf8")).split(/\r?\n/)) {
    const [kind, a, , c] = line.split("\t");
    if (kind === "write") {
      const request = line.split("\t")[2]!;
      to = replies.has(request) ? null : [];
      if (to) replies.set(request, to);
    } else if (kind === "call" && a === "receive") to?.push(c!);
  }
  return replies;
}

/** A recorded session's first call of `op`: its fields, and the notifications that came until it ended. */
async function callOf(name: string, op: string): Promise<{ fields: string[]; notifications: string[] }> {
  const lines = (await readFile(traceUrl(name), "utf8")).split(/\r?\n/).map((line) => line.split("\t"));
  const from = lines.findIndex(([kind, call]) => kind === "call" && call === op);
  const end = lines.findIndex(([kind, event], i) => i > from && kind === "event" && event === "operation");
  const received = lines.slice(from, end).filter(([kind, call]) => kind === "call" && call === "receive");
  return { fields: lines[from]!, notifications: received.map((line) => line[3]!) };
}

const REPLIES = new Map<string, string[]>();
for (const name of ["bootstrap", "status_read", "clock_read_and_set", "calibration_read", "streaming"]) {
  for (const [request, reply] of await repliesOf(`verisense_session_${name}`)) {
    if (!REPLIES.has(request)) REPLIES.set(request, reply);
  }
}

interface Script {
  /** BLE, or USB. */
  ble?: boolean;
  /** Answers nothing before this many ms from the link's opening, as a device that has not paired. */
  silentMs?: number;
  /** Once it does answer, answers what it was asked meanwhile too. */
  answersBacklog?: boolean;
  /** Never answers these. */
  ignores?: readonly string[];
  /** Fails to open, saying this. */
  openFails?: string;
  /** Opens only when this resolves. */
  opens?: Promise<void>;
  /** Drops as soon as it is written to. */
  dropsOnWrite?: string;
  /** Writes are never taken from this one on. */
  holds?: string;
}

/** A Verisense on a link, answering as the recorded ones did. */
class ScriptedVerisense implements Link {
  readonly name = "Verisense-00-E12345672F31";
  readonly description: string;
  readonly isBle: boolean;
  readonly written: string[] = [];
  readonly withResponse: string[] = [];
  closes = 0;
  onLost: (reason: string) => void = () => {};
  private onBytes: (bytes: Uint8Array) => void = () => {};
  private readonly script: Script;
  private answersFrom = 0;
  private readonly unanswered: string[] = [];

  constructor(script: Script = {}) {
    this.script = script;
    this.isBle = script.ble ?? true;
    this.description = this.isBle ? "BLE" : "USB";
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.script.opens) await Promise.race([this.script.opens, this.closedWhileOpening]);
    if (this.closes) throw new Error("the link was closed while it opened");
    if (this.script.openFails) throw new Error(this.script.openFails);
    this.onBytes = onBytes;
    this.onLost = onLost;
    const silent = this.script.silentMs ?? 0;
    this.answersFrom = performance.now() + silent;
    if (this.script.answersBacklog) {
      setTimeout(() => {
        for (const request of this.unanswered.splice(0)) this.answer(request);
      }, silent);
    }
  }

  async write(bytes: Uint8Array<ArrayBuffer>, withResponse = false): Promise<void> {
    const request = hex(bytes);
    this.written.push(request);
    if (withResponse) this.withResponse.push(request);
    if (request === this.script.holds) return new Promise(() => {});
    if (this.script.dropsOnWrite) {
      setTimeout(() => this.onLost(this.script.dropsOnWrite!), 5);
      return;
    }
    if (performance.now() < this.answersFrom) this.unanswered.push(request);
    else this.answer(request);
  }

  async close(): Promise<void> {
    this.closes++;
    this.letGo();
  }

  /** Sends bytes the host did not ask for. */
  send(notification: string): void {
    this.onBytes(unhex(notification));
  }

  private letGo = (): void => {};
  private readonly closedWhileOpening = new Promise<void>((r) => (this.letGo = r));

  private answer(request: string): void {
    if (this.script.ignores?.includes(request)) return;
    for (const reply of REPLIES.get(request) ?? []) setTimeout(() => this.onBytes(unhex(reply)), 2);
  }
}

/** A connection over the links scripted, one an attempt (the last for any more), and what it said. */
function connection(scripts: Script[], options: VerisenseConnectionOptions = {}) {
  const links: ScriptedVerisense[] = [];
  const events: VerisenseSessionEvent[] = [];
  const retries: VerisenseConnectionRetry[] = [];
  const ended: string[] = [];
  const c = new VerisenseConnection(
    lib,
    () => {
      const link = new ScriptedVerisense(scripts[Math.min(links.length, scripts.length - 1)]);
      links.push(link);
      return link;
    },
    {
      onEvent: (e) => events.push(e),
      onRetry: (r) => retries.push(r),
      onEnded: (why) => ended.push(why),
    },
    options,
  );
  const states = () => events.flatMap((e) => (e.type === "state" ? [e.state] : []));
  return { c, links, events, retries, ended, states };
}

describe("a Verisense connected", { concurrency: true }, () => {
  test("both configurations read, then the status, the clock and the calibration", async () => {
    const { c, links, events, retries, ended, states } = connection([{}]);
    assert.equal(c.state, State.DISCONNECTED);
    const connecting = c.connect();
    assert.equal(c.state, State.CONNECTING);
    const ready = await connecting;
    assert.equal(ready.production?.verisense_id, "E12345672F31");
    assert.equal(ready.operational?.[0], 0x5a);
    assert.deepEqual(c.production, ready.production);
    assert.deepEqual(c.operational, ready.operational);
    assert.deepEqual(states(), [State.CONNECTING, State.READY]);
    assert.deepEqual(retries, []);
    assert.equal(events.at(-1)?.type, "ready");

    const status = await c.query(VerisenseQuery.STATUS2);
    assert.equal(status.result.complete, true);
    assert.equal(status.payload?.fields.battery_level_millivolts, 0x0f69);
    const time = await c.query(VerisenseQuery.TIME);
    assert.equal(time.payload?.fields.minutes, 29919480);
    const set = await c.setTime(1795172400000);
    assert.equal(set.result.complete, true);
    const calibration = await c.readCalibration();
    assert.equal(calibration.result.complete, true);
    assert.deepEqual(
      calibration.events.map((e) => (e.type === "calibration" ? e.blocks : e.type)),
      [14],
    );

    await c.close();
    await c.close();
    const link = links[0]!;
    assert.deepEqual(link.written.slice(0, 5), [READ_PRODUCTION, READ_OPERATIONAL, READ_STATUS2, READ_TIME, "2507003489c801000000"]);
    assert.equal(link.written.at(-1), DISCONNECT, "the device is told");
    assert.equal(link.closes, 1);
    assert.equal(c.state, State.DISCONNECTED);
    assert.equal(c.production, null);
    assert.deepEqual(ended, [], "close() is not an end it reports");
    await assert.rejects(c.query(VerisenseQuery.STATUS), /was closed/);
    await assert.rejects(c.connect(), /was closed/);
  });

  test("a stream: its payloads as events, its stop written with response, nothing asked meanwhile", async () => {
    const { c, links, events, states } = connection([{ ble: false, ignores: [START] }]);
    await c.connect();
    const starting = c.startStreaming();
    // Made while the start is under way: it waits its turn, and finds the device streaming.
    const early = c.query(VerisenseQuery.STATUS2);
    early.catch(() => {});
    await sleep(5);
    const [ack, ...payload] = REPLIES.get(START)!;
    links[0]!.send(ack!);
    assert.equal((await starting).result.complete, true);
    assert.equal(c.state, State.STREAMING);
    await assert.rejects(early, /the device is STREAMING/);
    for (const part of payload.slice(0, 4)) links[0]!.send(part);
    assert.equal(events.filter((e) => e.type === "stream").length, 1);
    const stopped = await c.stopStreaming();
    assert.equal(stopped.result.complete, true);
    assert.deepEqual(stopped.events, []);
    assert.deepEqual(links[0]!.withResponse, [STOP]);
    await assert.rejects(c.stopStreaming(), /the device is READY/);
    assert.equal((await c.query(VerisenseQuery.STATUS2)).result.complete, true, "the session goes on");
    assert.deepEqual(states(), [State.CONNECTING, State.READY, State.STREAMING, State.READY]);
    await c.close();
    assert.ok(!links[0]!.written.includes(DISCONNECT), "over USB it would drop another host's BLE link");
  });

  test("closed while streaming, the stream is stopped and the device told, in that order", async () => {
    const { c, links } = connection([{}]);
    await c.connect();
    await c.startStreaming();
    await c.close();
    assert.deepEqual(links[0]!.written.slice(-2), [STOP, DISCONNECT]);
    assert.equal(links[0]!.closes, 1);
  });

  test("closed from inside an event, it stays closed, whatever came with that event", async () => {
    // A transfer's end gives its result and then READY, in one call's output.
    for (const at of ["ready", "syncResult"] as const) {
      const link = new ScriptedVerisense();
      const heard: string[] = [];
      const it = new VerisenseConnection(lib, () => link, {
        onEvent: (e, on) => {
          heard.push(e.type);
          if (e.type === at) void on.close();
        },
      });
      const connecting = it.connect();
      if (at === "ready") await assert.rejects(connecting, /the connection was closed/);
      else {
        await connecting;
        const transfer = it.sync();
        await sleep(5);
        link.send(END_OF_DATA);
        await transfer.catch(() => {});
      }
      await it.close();
      assert.equal(it.state, State.DISCONNECTED, at);
      assert.equal(heard.at(-1), at, "nothing is heard after it");
      assert.equal(link.closes, 1);
    }
  });

  test("an argument the library refuses rejects, and what follows runs", async () => {
    const { c } = connection([{}]);
    await c.connect();
    await assert.rejects(c.query(VerisenseQuery.SET_TIME), RangeError);
    await assert.rejects(c.setTime(1.5), RangeError);
    assert.equal((await c.query(VerisenseQuery.TIME)).result.complete, true);
    await c.close();
  });

  test("a hardware test and DFU mode are asked for as the board and the link need", async () => {
    for (const ble of [true, false]) {
      const { c, links } = connection([{ ble }]);
      await c.connect();
      const link = links[0]!;
      const testing = c.runHardwareTest(VerisenseHardwareTest.EEPROM);
      await sleep(5);
      link.send("780000"); // NACK
      const { result } = await testing;
      assert.deepEqual([result.test, result.complete], [VerisenseHardwareTest.EEPROM, false]);
      // The board's hardware version goes with a test.
      const board = c.production!;
      assert.equal(link.written[2]!.slice(0, 12), `28050004${hex(Uint8Array.of(Number(board["hardware_major"]), Number(board["hardware_minor"])))}`);
      // Refused, what it says depends on the link: a unit that takes no update over USB takes one over BLE.
      const refused = c.enterDfuMode();
      await sleep(5);
      link.send("760000");
      assert.equal(/send it over Bluetooth/.test((await refused).result.message), !ble);
      const entering = c.enterDfuMode();
      await sleep(5);
      link.send("460000");
      assert.equal((await entering).result.complete, true);
      await c.close();
    }
  });

  test("the link's throughput is counted, among the reply's events", async () => {
    const { c, links } = connection([{}]);
    await c.connect();
    const testing = c.runThroughputTest(50);
    await sleep(5);
    links[0]!.send("490000");
    for (let i = 0; i < 3; i++) {
      await sleep(10);
      links[0]!.send("40".repeat(100));
    }
    const { result, events } = await testing;
    assert.equal(result.complete, true, result.message);
    const [counted] = events;
    assert.ok(counted?.type === "throughput");
    assert.deepEqual([counted.bytes, counted.chunks, events.length], [300, 3, 1]);
    await assert.rejects(c.runThroughputTest(65536), RangeError);
    assert.equal((await c.runThroughputTest(VERISENSE_THROUGHPUT_MAX_DURATION_MS + 1)).result.complete, false);
    await c.close();
  });

  test("the algorithm hub's firmware: its progress as it comes, its version with the reply", async () => {
    const { fields, notifications } = await callOf("verisense_session_hub_firmware", "uploadhubfirmware");
    const file = unhex(fields[4]!);
    const { c, links, events } = connection([{}]);
    await c.connect();
    const uploading = c.uploadHubFirmware(file);
    for (const notification of notifications) {
      await sleep(10);
      links[0]!.send(notification);
    }
    const reply = await uploading;
    assert.equal(reply.result.complete, true, reply.result.message);
    assert.deepEqual(reply.events.map((e) => e.type), ["hubFirmwareVersion"]);
    assert.ok(events.filter((e) => e.type === "hubFirmwareProgress").length > 1);
    // Every write of it with response, so that none is dropped on the way.
    assert.deepEqual(links[0]!.withResponse, links[0]!.written.slice(2));
    await c.close();
  });

  test("a factory test report is stopped while it runs, without waiting its turn", async () => {
    const { c, links } = connection([{}]);
    await c.connect();
    c.stopFactoryTestReport(); // Nothing under way: nothing sent.
    const reporting = c.runFactoryTestReport(0);
    await sleep(5);
    links[0]!.send("480000");
    await sleep(5);
    links[0]!.send(hex(new TextEncoder().encode("\r\n//**** TEST START ****//\r\nEEPROM\t- PASS\r\n")));
    c.stopFactoryTestReport();
    await sleep(5);
    links[0]!.send(hex(new TextEncoder().encode("//***************************** TEST END *****************************//\r\n")));
    const { result, events } = await reporting;
    assert.equal(result.complete, false);
    const [report] = events;
    assert.ok(report?.type === "factoryTestReport" && report.report.includes("EEPROM\t- PASS"));
    assert.equal(links[0]!.written.filter((w) => w.startsWith("28")).length, 2, "the start and the stop");
    await c.close();
    c.stopFactoryTestReport(); // Nor once closed.
  });

  test("a link lost ends the request under way, not complete, then the connection", async () => {
    const { c, links, ended } = connection([{ ignores: [READ_STATUS2] }]);
    await c.connect();
    const asked = c.query(VerisenseQuery.STATUS2);
    const queued = c.query(VerisenseQuery.TIME);
    queued.catch(() => {});
    await sleep(5);
    links[0]!.onLost("the device disconnected");
    const reply = await asked;
    assert.equal(reply.result.complete, false);
    assert.equal(reply.payload, null);
    await assert.rejects(queued, /the device disconnected/);
    assert.deepEqual(ended, ["the device disconnected"]);
    assert.equal(c.state, State.DISCONNECTED);
    await c.close();
    assert.equal(links.length, 1, "it does not reconnect");
  });

  test("a query unanswered is not complete, and the next one runs", async () => {
    const { c } = connection([{ ignores: [READ_STATUS2] }]);
    await c.connect();
    const reply = await c.query(VerisenseQuery.STATUS2);
    assert.equal(reply.result.complete, false);
    assert.match(reply.result.message, /no reply within 3000 ms/);
    assert.equal((await c.query(VerisenseQuery.TIME)).result.complete, true);
    await c.close();
  });

  test("a link that stops taking writes ends the connection", async () => {
    const { c, links, ended } = connection([{ ble: false, holds: READ_CALIBRATION }]);
    await c.connect();
    const reply = await c.readCalibration();
    assert.equal(reply.result.complete, false);
    assert.match(ended[0] ?? "", /a write failed: the link did not take it within 5 s/);
    await c.close();
    assert.equal(links[0]!.closes, 1);
  });
});

describe("connecting to a Verisense", { concurrency: true }, () => {
  for (const answersBacklog of [false, true]) {
    const after = answersBacklog ? ", then answers everything it was asked" : "";
    test(`a device silent until it has paired is asked again over the same link${after}`, async () => {
      const { c, links, retries, states } = connection([{ silentMs: 3500, answersBacklog }]);
      const ready = await c.connect();
      assert.equal(ready.production?.verisense_id, "E12345672F31");
      assert.equal(links.length, 1, "the link the person is pairing on is kept");
      assert.equal(links[0]!.closes, 0);
      assert.deepEqual(retries.map((r) => r.kind), ["pairing"]);
      assert.deepEqual(states(), [State.CONNECTING, State.READY], "no failed attempt is heard of");
      assert.equal((await c.query(VerisenseQuery.STATUS2)).payload?.fields.battery_level_millivolts, 0x0f69);
      await c.close();
    });
  }

  test("a device that never answers is given up once its pairing time and its retries have gone", async () => {
    const { c, links, retries, states } = connection([{ silentMs: 1e9 }], { retries: 1, pairingMs: 200 });
    const began = performance.now();
    await assert.rejects(c.connect(), /no reply to the read of the production configuration/);
    const took = performance.now() - began;
    // Two over the first link, one over the second: the pairing time is spent once.
    assert.ok(took > 8900 && took < 11000, `${Math.round(took)} ms`);
    assert.deepEqual(links.map((l) => [l.written.length, l.closes]), [[2, 1], [1, 1]]);
    assert.deepEqual(
      retries.map((r) => (r.kind === "again" ? [r.kind, r.retry, r.reason] : [r.kind])),
      [["pairing"], ["again", 1, "request-timeout"]],
    );
    assert.deepEqual(states(), [State.CONNECTING, State.DISCONNECTED]);
  });

  test("over USB, which does not pair, a device that does not answer is tried on a new link", async () => {
    const { c, links, retries } = connection([{ ble: false, silentMs: 1e9 }, { ble: false }]);
    await c.connect();
    assert.deepEqual(links.map((l) => l.closes), [1, 0]);
    assert.deepEqual(retries.map((r) => r.kind), ["again"]);
    await c.close();
  });

  test("a link lost before the configurations are read is tried again, as often as the retries say", async () => {
    const { c, links, retries } = connection([{ dropsOnWrite: "the device disconnected" }]);
    await assert.rejects(c.connect(), /the device disconnected/);
    assert.equal(links.length, 3);
    assert.deepEqual(
      retries.map((r) => (r.kind === "again" ? r.reason : r.kind)),
      ["gatt-disconnected", "gatt-disconnected"],
    );
    assert.ok(links.every((l) => l.closes === 1));
  });

  test("a link that does not open is not tried again: it has made its own attempts", async () => {
    const { c, links, retries } = connection([{ openFails: "GATT Server is disconnected" }]);
    await assert.rejects(c.connect(), /GATT Server is disconnected/);
    assert.equal(links.length, 1);
    assert.equal(links[0]!.closes, 1);
    assert.deepEqual(retries, []);
    await assert.rejects(c.connect(), /was closed/);
  });

  test("close() ends connecting while the link opens, and while the device is asked", async () => {
    for (const script of [{ opens: new Promise<void>(() => {}) }, { silentMs: 1e9 }]) {
      const { c, links, retries, ended } = connection([script]);
      const connecting = c.connect();
      connecting.catch(() => {});
      await sleep(20);
      await c.close();
      await assert.rejects(connecting, /the connection was closed/);
      assert.equal(links.length, 1);
      assert.ok(links[0]!.closes >= 1);
      assert.ok(!links[0]!.written.includes(DISCONNECT));
      assert.deepEqual([retries, ended], [[], []]);
    }
  });

  test("close() between attempts makes no other, and connect() is called once", async () => {
    const { c, links, retries } = connection([{ dropsOnWrite: "gone" }]);
    const connecting = c.connect();
    connecting.catch(() => {});
    await assert.rejects(c.connect(), /made once/);
    while (retries.length === 0) await sleep(5);
    await c.close();
    await assert.rejects(connecting, /the connection was closed/);
    await sleep(300);
    assert.equal(links.length, 1);
  });
});

/** A stand-in for a Verisense under Web Bluetooth. */
function fakeDevice(services: readonly string[] = [VERISENSE_GATT.service]) {
  const listeners = new Map<string, () => void>();
  const asked: string[] = [];
  const written: [string, string][] = [];
  let connected = false;
  const characteristic = (uuid: string) => ({
    value: null as DataView | null,
    startNotifications: async () => void asked.push(`notify ${uuid}`),
    writeValueWithoutResponse: async (v: Uint8Array) => void written.push(["without", hex(v)]),
    writeValueWithResponse: async (v: Uint8Array) => void written.push(["with", hex(v)]),
    addEventListener(_type: string, l: () => void) {
      listeners.set(uuid, l);
    },
    removeEventListener() {
      listeners.delete(uuid);
    },
  });
  const made = new Map<string, ReturnType<typeof characteristic>>();
  const server = {
    get connected() {
      return connected;
    },
    connect: async () => ((connected = true), server),
    disconnect: () => void (connected = false),
    async getPrimaryService(uuid: string) {
      asked.push(uuid);
      if (!services.includes(uuid)) throw Object.assign(new Error("No Services matching UUID found in Device."), { name: "NotFoundError" });
      return {
        getCharacteristic: async (c: string) => made.get(c) ?? made.set(c, characteristic(c)).get(c)!,
      };
    },
  };
  const device: BleDevice = {
    id: "fake",
    name: "Verisense-00-E12345672F31",
    gatt: server,
    addEventListener() {},
    removeEventListener() {},
  };
  const notify = (bytes: number[]) => {
    made.get(VERISENSE_GATT.notify)!.value = new DataView(Uint8Array.from(bytes).buffer);
    listeners.get(VERISENSE_GATT.notify)?.();
  };
  return { device, asked, written, notify };
}

/** Chrome on Windows with a device that misses the start of its first connection, as measured on an
 * SR61-6. Chrome keeps hold of a connection that drops before its services are found: Windows opens the
 * link again by itself, `connect()` resolves at once and `getPrimaryService` never settles.
 * `disconnect()` does nothing while the page is told it is disconnected. Made as soon as the link is up
 * it can leave Windows holding it, and lookups then work. Later than that, Windows takes 3.1 to 3.5 s to
 * let the link go. `dropping` numbers the page's connections that drop, the first being 1.
 *
 * Windows sometimes does the same with a link that had been up: `drop`, 19 times in 156 on that sensor. A
 * connection it holds is there at once, and one it has to make takes `connectMs`. `findMs` is how long a
 * lookup takes on a good link, read at each. */
function chromeOnWindows(options: { dropping?: number[]; connectMs?: number; findMs?: number } = {}) {
  const { dropping = [1], connectMs = 0 } = options;
  const { device } = fakeDevice();
  const whole = device.gatt!;
  const calls: string[] = [];
  let connects = 0;
  let connected = false;
  let held = false;
  /** Lookups never settle: from a drop until the page has disconnected. */
  let deaf = false;
  let upAt = 0;
  let goneAt = 0;
  const listeners = new Set<() => void>();
  const lost = () => Object.assign(new Error("GATT Server is disconnected. Cannot retrieve services."), { name: "NetworkError" });
  const server = {
    get connected() {
      return connected;
    },
    async connect() {
      calls.push("connect");
      if (connectMs && !held && !connected) await sleep(connectMs);
      connected = true;
      upAt = performance.now();
      if (dropping.includes(++connects)) setTimeout(() => ([connected, held, deaf] = [false, true, true]), 5);
      return server;
    },
    disconnect() {
      calls.push(connected ? "disconnect" : "disconnect, ignored");
      if (!connected) return;
      connected = deaf = false;
      if (held && performance.now() - upAt < 100) return;
      goneAt = performance.now() + 3500;
      held = false;
    },
    async getPrimaryService(uuid: string) {
      if (connects === 1) await sleep(10);
      if (!connected) throw lost();
      if (deaf) return new Promise<never>(() => {});
      const left = goneAt - performance.now();
      if (left > 0) {
        await sleep(left);
        connected = false;
        throw lost();
      }
      if (options.findMs) await sleep(options.findMs);
      calls.push("found");
      return whole.getPrimaryService(uuid);
    },
  };
  /** The link drops, having been up. With `held`, Windows opens it again and holds it, and lookups on it
   * never settle unless it `answers`. */
  const drop = (after: { held?: boolean; answers?: boolean } = {}) => {
    [connected, held, deaf] = [false, after.held ?? false, (after.held ?? false) && !after.answers];
    goneAt = 0;
    for (const l of [...listeners]) l();
  };
  const own = {
    ...device,
    gatt: server,
    addEventListener: (_type: string, l: () => void) => void listeners.add(l),
    removeEventListener: (_type: string, l: () => void) => void listeners.delete(l),
  };
  return { device: own as BleDevice, calls, held: () => held, drop };
}

/** What `make` makes where the browser says it runs on `platform`. */
function on<T>(platform: string, make: () => T): T {
  const own = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", { value: { userAgentData: { platform } }, configurable: true });
  try {
    return make();
  } finally {
    if (own) Object.defineProperty(globalThis, "navigator", own);
    else delete (globalThis as { navigator?: unknown }).navigator;
  }
}

describe("a connection that drops before its services are found, in Chrome on Windows", { concurrency: true }, () => {
  test("is let go of, and the next attempt opens the link", async () => {
    const { device, calls } = chromeOnWindows();
    const link = on("Windows", () => new VerisenseBleLink(device, { retryMs: 1, openTimeoutMs: 1000 }));
    await link.open(() => {}, () => {});
    assert.deepEqual(calls, ["connect", "connect", "disconnect", "connect", "found"]);
    await link.close();
  });

  test("is let go of on the last attempt too, so that the device can be found again", async () => {
    const { device, calls, held } = chromeOnWindows();
    const link = on("Windows", () => new VerisenseBleLink(device, { attempts: 1 }));
    await assert.rejects(link.open(() => {}, () => {}), /GATT Server is disconnected/);
    await sleep(700);
    assert.deepEqual([calls, held()], [["connect", "connect", "disconnect"], false]);
  });

  test("is let go of by another connection where the one made for it drops too", async () => {
    const { device, calls, held } = chromeOnWindows({ dropping: [1, 2] });
    const link = on("Windows", () => new VerisenseBleLink(device, { attempts: 1 }));
    await assert.rejects(link.open(() => {}, () => {}), /GATT Server is disconnected/);
    await sleep(1300);
    assert.deepEqual([calls, held()], [["connect", "connect", "connect", "disconnect"], false]);
  });

  test("is let go of though the link is closed meanwhile", async () => {
    const { device, calls, held } = chromeOnWindows();
    const link = on("Windows", () => new VerisenseBleLink(device));
    const opening = link.open(() => {}, () => {});
    opening.catch(() => {});
    await sleep(60);
    await link.close();
    await assert.rejects(opening, /closed/);
    assert.deepEqual([calls, held()], [["connect", "connect", "disconnect", "connect", "disconnect"], false]);
  });

  test("is let go of before a new link to the device opens, which it would close", async () => {
    const { device, calls } = chromeOnWindows();
    const first = on("Windows", () => new VerisenseBleLink(device, { attempts: 1 }));
    await assert.rejects(first.open(() => {}, () => {}), /GATT Server is disconnected/);
    const next = on("Windows", () => new VerisenseBleLink(device, { attempts: 1 }));
    await next.open(() => {}, () => {});
    assert.deepEqual(calls, ["connect", "connect", "disconnect", "connect", "found"]);
    await next.close();
  });

  test("is not mistaken for a close() while they are being found, which connects no more", async () => {
    const { device, calls } = chromeOnWindows({ dropping: [] });
    const link = on("Windows", () => new VerisenseBleLink(device));
    const opening = link.open(() => {}, () => {});
    opening.catch(() => {});
    await sleep(5);
    await link.close();
    await assert.rejects(opening);
    await sleep(20);
    assert.deepEqual(calls, ["connect", "disconnect"]);
  });

  test("elsewhere is only tried again", async () => {
    const { device, calls } = chromeOnWindows();
    const link = on("macOS", () => new VerisenseBleLink(device, { attempts: 2, retryMs: 1, openTimeoutMs: 50 }));
    await assert.rejects(link.open(() => {}, () => {}), /did not open/);
    assert.deepEqual(calls, ["connect", "connect", "disconnect"]);
  });
});

describe("a link that drops once it is up, in Chrome on Windows", { concurrency: true }, () => {
  /** A device connected as a real one is, and its link's losses. */
  async function up(platform = "Windows") {
    const options = { dropping: [], connectMs: 100, findMs: 0 };
    const fake = chromeOnWindows(options);
    const losses: string[] = [];
    const link = on(platform, () => new VerisenseBleLink(fake.device));
    await link.open(() => {}, (why) => losses.push(why));
    fake.calls.length = 0;
    /** A new link to it, as a host makes after a loss, and why each attempt failed. */
    const again = async (open: OpenOptions = {}) => {
      const failed: string[] = [];
      const onRetry = (e: unknown) => void failed.push((e as Error).message);
      const next = on(platform, () => new VerisenseBleLink(fake.device, { retryMs: 1, onRetry, ...open }));
      const t0 = performance.now();
      await next.open(() => {}, () => {});
      return { next, failed, ms: performance.now() - t0 };
    };
    return { ...fake, options, losses, again };
  }

  test("and is held, is given up on after 3 s and let go of, and the next attempt opens it", async () => {
    const { calls, drop, held, again, losses } = await up();
    drop({ held: true });
    const { failed, ms } = await again();
    assert.deepEqual(failed, ["the device's services were not found within 3 s"]);
    assert.deepEqual(calls, ["connect", "disconnect", "connect", "found"]);
    assert.ok(ms > 7900 && ms < 11_000, `${ms} ms: 3 s, then 5 s to let go`);
    assert.deepEqual([held(), losses], [false, ["the device disconnected"]]);
  });

  test("and is held, is let go of before the next link opens where each has one attempt", async () => {
    const { calls, drop, again } = await up();
    drop({ held: true });
    await assert.rejects(again({ attempts: 1 }), /services were not found within 3 s/);
    await again({ attempts: 1 });
    assert.deepEqual(calls, ["connect", "disconnect", "connect", "found"]);
  });

  test("and is not held, has its full time to find its services again", async () => {
    const { calls, drop, again, options } = await up();
    drop();
    options.findMs = 3500;
    assert.deepEqual((await again()).failed, []);
    assert.deepEqual(calls, ["connect", "found"]);
  });

  test("and is held but answers, is used as it is", async () => {
    const { calls, drop, again } = await up();
    drop({ held: true, answers: true });
    assert.deepEqual((await again()).failed, []);
    assert.deepEqual(calls, ["connect", "found"]);
  });

  test("is given up on early only once: the attempt after has its full time", async () => {
    const { drop, again, options } = await up();
    drop({ held: true, answers: true });
    options.findMs = 3500;
    // Held again by the time it has been let go of, so that connection is there at once too.
    setTimeout(() => drop({ held: true, answers: true }), 7000);
    assert.deepEqual((await again()).failed, ["the device's services were not found within 3 s"]);
  });

  test("and is found again, has its full time after that", async () => {
    const { drop, again, options } = await up();
    drop();
    await (await again()).next.close();
    drop({ held: true, answers: true }); // with no link of the page's to drop
    options.findMs = 3500;
    assert.deepEqual((await again()).failed, []);
  });

  test("elsewhere has its full time", async () => {
    const { drop, again } = await up("macOS");
    drop({ held: true });
    await assert.rejects(again({ attempts: 1, openTimeoutMs: 3500 }), /did not open within 3.5 s/);
  });
});

test("a connection whose services are never found is let go of before the next attempt", async () => {
  const { device, calls, drop } = chromeOnWindows({ dropping: [] });
  drop({ held: true }); // from before this page looked
  const link = on("Windows", () => new VerisenseBleLink(device, { retryMs: 1, openTimeoutMs: 300 }));
  await link.open(() => {}, () => {});
  assert.deepEqual(calls, ["connect", "disconnect", "connect", "found"]);
  await link.close();
});

test("VerisenseBleLink finds the Verisense's service alone, and writes with response when asked", async () => {
  const fake = fakeDevice();
  const link = new VerisenseBleLink(fake.device);
  assert.equal(link.isBle, true);
  const got: string[] = [];
  await link.open((b) => got.push(hex(b)), () => {});
  assert.deepEqual(fake.asked, [VERISENSE_GATT.service, `notify ${VERISENSE_GATT.notify}`]);
  await link.write(unhex(READ_STATUS2));
  await link.write(unhex(STOP), true);
  await link.write(unhex(READ_TIME), false);
  assert.deepEqual(fake.written, [["without", READ_STATUS2], ["with", STOP], ["without", READ_TIME]]);
  fake.notify([0x4a, 0, 0]);
  assert.deepEqual(got, ["4a0000"]);
  await link.close();
  assert.equal(fake.device.gatt?.connected, false);

  const other = fakeDevice(["49535343-fe7d-4ae5-8fa9-9fafd205e455"]);
  await assert.rejects(
    new VerisenseBleLink(other.device, { attempts: 1 }).open(() => {}, () => {}),
    /does not offer the serial service 6e400001-/,
  );
});

test("the Bluetooth chooser lists Verisense devices, and is granted both their services", async () => {
  const asked: unknown[] = [];
  const { device } = fakeDevice();
  const bluetooth = { requestDevice: async (o: unknown) => (asked.push(o), device) };
  assert.equal(await requestVerisense(undefined, bluetooth), device);
  await requestVerisense("Clinic-", bluetooth);
  assert.deepEqual(asked[0], VERISENSE_REQUEST_OPTIONS);
  assert.deepEqual(VERISENSE_REQUEST_OPTIONS.filters, [
    { namePrefix: "Verisense" },
    { services: [VERISENSE_GATT.service, VERISENSE_DFU_SERVICE] },
  ]);
  assert.deepEqual(asked[1], { ...VERISENSE_REQUEST_OPTIONS, filters: [{ namePrefix: "Clinic-" }] });
  await assert.rejects(requestVerisense(undefined, undefined), /no Web Bluetooth/);
});

test("a write longer than the radio carries is refused whole to a Verisense, and cut for a byte stream", async () => {
  const written: number[] = [];
  const c: GattCharacteristic = {
    startNotifications: async () => {},
    stopNotifications: async () => {},
    onValue: () => () => {},
    writeWithoutResponse: async (b) => void written.push(b.length),
    writeWithResponse: async (b) => void written.push(-b.length),
  };
  const gatt: GattDevice = {
    name: "Verisense-00-E12345672F31",
    unavailable: null,
    lease: {},
    connected: true,
    connect: async () => {},
    disconnect: () => {},
    onDisconnected: () => () => {},
    service: async () => ({ characteristic: async () => c }),
    maxWriteWithoutResponse: 20,
    description: "BLE, MTU 23",
  };
  const verisense = new GattLink(gatt, { profiles: [VERISENSE_GATT] });
  await verisense.open(() => {}, () => {});
  await assert.rejects(verisense.write(new Uint8Array(21)), /21 bytes does not fit the link, which carries 20/);
  await verisense.write(new Uint8Array(20));
  assert.deepEqual(written.splice(0), [20], "nothing of the first was sent");
  const shimmer = new GattLink(gatt);
  await shimmer.open(() => {}, () => {});
  await shimmer.write(new Uint8Array(45));
  await shimmer.write(new Uint8Array(21), true);
  assert.deepEqual(written, [20, 20, 5, -20, -1]);
});

test("a tapped link passes on whether a write is with response", async () => {
  const link = new ScriptedVerisense();
  const tapped = tapLink(link, { onChunk: () => {} });
  await tapped.write(unhex(STOP), true);
  await tapped.write(unhex(READ_TIME));
  assert.deepEqual(link.withResponse, [STOP]);
  assert.equal(tapped.isBle, true);
});

/** A stand-in for a serial port with these USB ids. */
function fakePort(info: { usbVendorId?: number; usbProductId?: number } = {}) {
  const opened: { options?: unknown; signals?: unknown } = {};
  const port: SerialPortLike = {
    readable: new ReadableStream<Uint8Array>(),
    writable: new WritableStream<Uint8Array>(),
    async open(options) {
      opened.options = options;
    },
    async close() {},
    async setSignals(signals) {
      opened.signals = signals;
    },
    getInfo: () => info,
  };
  return { port, opened };
}

test("VerisenseUsbLink opens a Verisense's port with DTR asserted, and refuses any other unopened", async () => {
  const { port, opened } = fakePort({ usbVendorId: 0x1915, usbProductId: 0x520f });
  const link: Link = new VerisenseUsbLink(port);
  await link.open(() => {}, () => {});
  assert.deepEqual(opened.options, { baudRate: 115200, dataBits: 8, stopBits: 1, parity: "none", flowControl: "none" });
  assert.deepEqual(opened.signals, { dataTerminalReady: true, requestToSend: true });
  assert.equal(link.description, "USB");
  assert.ok(!link.isBle);
  await link.close();
  for (const [info, why] of [
    [{ usbVendorId: 0x1915, usbProductId: 0x521f }, /in its bootloader, which takes only a firmware update/],
    [{ usbVendorId: 0x0403, usbProductId: 0x6010 }, /not a Verisense's/],
    [{}, /not a Verisense's/],
  ] as const) {
    const refused = fakePort(info);
    await assert.rejects(new VerisenseUsbLink(refused.port).open(() => {}, () => {}), why);
    assert.equal(refused.opened.options, undefined, "never opened");
  }
});

test("the serial chooser lists a Verisense's port, and those allowed before are its alone", async () => {
  const [app, boot, span] = [0x520f, 0x521f, 0x5210].map((p) => fakePort({ usbVendorId: 0x1915, usbProductId: p }).port);
  const asked: unknown[] = [];
  const serial = { requestPort: async (o?: unknown) => (asked.push(o), app!), getPorts: async () => [boot!, app!, span!] };
  assert.equal(await requestVerisensePort(serial), app);
  assert.deepEqual(asked, [VERISENSE_SERIAL_REQUEST_OPTIONS]);
  assert.deepEqual(await allowedVerisensePorts(serial), [app]);
  assert.deepEqual(await allowedVerisensePorts(undefined), []);
});
