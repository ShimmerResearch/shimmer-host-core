/**
 * A BLE link's writes (bindings/HOST.md, "Writes out"): each cut to the least of what the platform
 * carries in one write and what the device's module takes in one, the pieces in order, and the
 * pieces of two writes never interleaved. The Shimmer3R's IF820 takes at most SHIMMER3R_MAX_WRITE
 * bytes at once: its module firmware v1.4.16.16 never answers a write of 64 bytes or more. Web
 * Bluetooth gives no figure of its own, so there the module's is the only limit.
 */

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  GattLink,
  SHIMMER3R_GATT,
  SHIMMER3R_MAX_WRITE,
  SHIMMER3_GATT,
  type GattCharacteristic,
  type GattDevice,
  type GattProfile,
} from "../src/index.ts";

/** A device offering one serial service, recording every write without response. */
function fakeDevice(profile: GattProfile, maxWriteWithoutResponse: number | null) {
  const writes: number[][] = [];
  let inFlight = 0;
  let mostInFlight = 0;
  const characteristic: GattCharacteristic = {
    startNotifications: async () => undefined,
    stopNotifications: async () => undefined,
    onValue: () => () => {},
    async writeWithoutResponse(bytes) {
      writes.push([...bytes]);
      inFlight++;
      mostInFlight = Math.max(mostInFlight, inFlight);
      await new Promise((r) => setTimeout(r, 1));
      inFlight--;
    },
    writeWithResponse: async () => undefined,
  };
  let connected = false;
  const device: GattDevice = {
    name: "Shimmer3R-5307-BLE",
    unavailable: null,
    lease: {},
    get connected() {
      return connected;
    },
    async connect() {
      connected = true;
    },
    disconnect() {
      connected = false;
    },
    onDisconnected: () => () => {},
    async service(uuid) {
      return uuid === profile.service ? { characteristic: async () => characteristic } : null;
    },
    maxWriteWithoutResponse,
    description: "BLE",
  };
  return { device, writes, mostInFlight: () => mostInFlight };
}

async function opened(profile: GattProfile, maxWriteWithoutResponse: number | null) {
  const fake = fakeDevice(profile, maxWriteWithoutResponse);
  const link = new GattLink(fake.device);
  await link.open(() => {}, () => {});
  return { link, ...fake };
}

/** A SET_INFOMEM of a whole page: the opcode, the length, the address, then 128 bytes. */
function setInfomem(): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(132);
  bytes.set([0x8c, 128, 0, 0]);
  for (let i = 4; i < bytes.length; i++) bytes[i] = i & 0xff;
  return bytes;
}

test("the Shimmer3R's module takes fewer than 64 bytes in one write", () => {
  assert.ok(SHIMMER3R_MAX_WRITE < 64);
  assert.equal(SHIMMER3R_GATT.maxWrite, SHIMMER3R_MAX_WRITE);
  assert.equal(SHIMMER3_GATT.maxWrite, undefined);
});

test("over Web Bluetooth, which gives no figure, a Shimmer3R's 132-byte write goes in pieces of 20", async () => {
  const { link, writes } = await opened(SHIMMER3R_GATT, null);
  const bytes = setInfomem();
  await link.write(bytes);
  assert.deepEqual(writes.map((w) => w.length), [20, 20, 20, 20, 20, 20, 12]);
  assert.deepEqual(writes.flat(), [...bytes]);
});

test("where the platform carries more (MTU 517), the Shimmer3R's module still sets the size", async () => {
  const { link, writes } = await opened(SHIMMER3R_GATT, 514);
  await link.write(setInfomem());
  assert.equal(Math.max(...writes.map((w) => w.length)), SHIMMER3R_MAX_WRITE);
  assert.equal(writes.length, 7);
});

test("where the platform carries less than the module takes, the platform sets the size", async () => {
  const { link, writes } = await opened(SHIMMER3R_GATT, 18);
  await link.write(setInfomem());
  assert.equal(Math.max(...writes.map((w) => w.length)), 18);
  assert.deepEqual(writes.flat(), [...setInfomem()]);
});

test("a Shimmer3's writes are cut only to what the platform carries", async () => {
  const shimmer3 = await opened(SHIMMER3_GATT, 157);
  await shimmer3.link.write(setInfomem());
  assert.deepEqual(shimmer3.writes.map((w) => w.length), [132]);

  const web = await opened(SHIMMER3_GATT, null);
  await web.link.write(setInfomem());
  assert.deepEqual(web.writes.map((w) => w.length), [132]);
});

test("the pieces of two writes made at once never interleave", async () => {
  const { link, writes, mostInFlight } = await opened(SHIMMER3R_GATT, null);
  const first = setInfomem();
  const second = new Uint8Array(45).fill(0xaa);
  await Promise.all([link.write(first), link.write(second)]);
  assert.deepEqual(writes.map((w) => w.length), [20, 20, 20, 20, 20, 20, 12, 20, 20, 5]);
  assert.deepEqual(writes.flat(), [...first, ...second]);
  assert.equal(mostInFlight(), 1);
});
