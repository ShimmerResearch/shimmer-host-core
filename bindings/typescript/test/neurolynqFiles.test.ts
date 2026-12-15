/**
 * A NeuroLynQ node's files through the neurolynq module: a real ShimmerGQ file, the node firmware's golden
 * files (verisense-firmware `Tools/tests/nlq/golden/`) and node files built here from the storage
 * spec's section 3, checked and read; a download planned, each file verified and the refusals; and
 * the codes the header defines.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { loadWasm } from "../src/wasm.ts";
import {
  GQ_FILE,
  GQ_RECORD,
  NodeStorageError,
  backupStamp,
  checkGqFile,
  nodeRecords,
  nodeStorageRefusal,
  planNodeBackup,
  verifyNodeBackupFile,
  type NodeBackupSession,
} from "../src/neurolynq.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const data = (name: string) => readFile(new URL(`tests/data/neurolynq/${name}`, root));
const gq = new Uint8Array(await data("gq_sr56_test003_000.bin"));

interface NodeFileOptions {
  hw: 61 | 68;
  mask?: number;
  sync?: boolean;
  blocks: number;
  start?: number;
  period?: number;
  spacing?: (i: number) => number;
  mac?: string;
  configTime?: number;
  sessionNumber?: number;
}

/** A node's file as the storage spec lays it out: whole blocks; each record a GSR word of range 1
 * counting up, PPG counts of {channel + 1, 0, record} and a heart rate of 70; block 1's sync field,
 * where there is one, a SYNC. */
function nodeFile(o: NodeFileOptions): Uint8Array {
  const sr68 = o.hw === 68;
  const mask = o.mask ?? 0x01;
  const sync = o.sync ?? false;
  const period = o.period ?? 128;
  const h = new Uint8Array(256).fill(0xff);
  const view = new DataView(h.buffer);
  h.set([period & 0xff, period >> 8, 0], 0);
  h.set(sr68 ? [0x04, 0x40, 0x01] : [0x04, 0x00, 0x00], 3);
  h.set([0, 0, 0, 0, 0, 0x08, 0, 0, 0], 6);
  h[15] = sr68 ? mask : 0xff;
  h.set([sync ? 0x04 : 0, 0, 0, 0, 0, 0, 0, 0], 16);
  const mac = o.mac ?? "000666abcdef";
  for (let i = 0; i < 6; i++) h[24 + i] = parseInt(mac.slice(2 * i, 2 * i + 2), 16);
  h.set([0, o.hw, 0, 0, 0, 9, 0, 1, 0, 0], 30);
  h.set(sr68 ? [0x00, 0x80, 0x00] : [0, 0, 0], 40);
  view.setBigInt64(44, 0x100000n, false);
  view.setUint32(52, o.configTime ?? 1727000000, false);
  h.set([o.hw, 1, 0], 214);
  view.setUint16(249, o.sessionNumber ?? 5, false);
  h[251] = 0;
  view.setUint32(252, o.start ?? 1000, true);

  const channels = sr68 ? [0, 1, 2].filter((b) => mask & (1 << b)).length : 0;
  const s = 5 + 3 * channels + (sr68 ? 1 : 0);
  const syncBytes = sync ? 9 : 0;
  const perBlock = Math.floor((512 - syncBytes) / s);
  const blockBytes = syncBytes + perBlock * s;
  const body = new Uint8Array(o.blocks * blockBytes);
  let ts = o.start ?? 1000;
  let n = 0;
  for (let k = 0; k < o.blocks; k++) {
    let at = k * blockBytes;
    if (sync) {
      body.fill(0xff, at, at + 9);
      if (k === 1) body.set([1, 0x34, 0x12, 0, 0, 0, 0, 0, 0], at);
      at += 9;
    }
    for (let i = 0; i < perBlock; i++, n++, at += s) {
      body.set([ts & 0xff, (ts >> 8) & 0xff, (ts >> 16) & 0xff], at);
      body.set([n & 0xff, ((n >> 8) & 0x0f) | 0x40], at + 3);
      for (let c = 0; c < channels; c++) body.set([c + 1, 0, n & 0xff], at + 5 + 3 * c);
      if (sr68) body[at + 5 + 3 * channels] = 70;
      ts = (((ts + (o.spacing ? o.spacing(n) : period)) % 0x1000000) + 0x1000000) % 0x1000000;
    }
  }
  const out = new Uint8Array(h.length + body.length);
  out.set(h, 0);
  out.set(body, h.length);
  return out;
}

// --- A real GQ file ---------------------------------------------------------------------------

test("a real ShimmerGQ file has the header the product wrote and checks clean at 13-byte records", () => {
  const c = checkGqFile(lib, gq, { recordBytes: 13, mac: "AABBCCDD0196" });
  const h = c.header;
  assert.equal(h.periodTicks, 128);
  assert.equal(h.rateHz, 256);
  assert.equal(h.sensors, 0x004014);
  assert.equal(h.gsrRange, 4);
  assert.equal(h.ppgMask, 0xff);
  assert.equal(h.timeSync, true);
  assert.equal(h.mac, "aabbccdd0196");
  assert.equal(h.hardwareId, GQ_FILE.HW_ID.GQ_802154_NR);
  assert.equal(h.firmwareId, GQ_FILE.FW_ID);
  assert.deepEqual(h.firmwareVersion, { major: 1, minor: 1, internal: 0 });
  assert.equal(h.derivedChannels, GQ_FILE.DERIVED_ECG_TO_HR);
  assert.equal(h.configTime, 1537865364);
  assert.deepEqual(h.daughterCard, { id: 57, revision: 2, special: 0 });
  assert.equal(h.sessionNumber, 1);
  assert.equal(h.initialTimestamp, 0x06a98e70);
  assert.equal(c.isNodeFile, false);
  assert.deepEqual(c.problems, []);
  assert.deepEqual(c.layout, { recordBytes: 13, syncBytes: 9, recordsPerBlock: 38, blockBytes: 503 });
  assert.equal(c.blocks, 2023);
  assert.equal(c.records, 76874);
  assert.equal(c.syncedBlocks, 10);
  assert.equal(c.wraps, 1);
  assert.equal(c.firstTimestamp, 0xa98ee9);
  assert.equal(c.firstTimestamp! - (h.initialTimestamp % 2 ** 24), 121);
  assert.equal(c.minSpacingTicks, 127);
  assert.equal(c.maxSpacingTicks, 132);
});

test("a real ShimmerGQ file needs a record size, and is refused cut mid-block or from another device", () => {
  const none = checkGqFile(lib, gq);
  assert.equal(none.layout, null);
  assert.equal(none.firstTimestamp, null);
  assert.deepEqual(none.problems, ["no record size for hardware 57, firmware 9: pass one"]);
  assert.deepEqual(checkGqFile(lib, gq.subarray(0, gq.length - 100), { recordBytes: 13 }).problems, [
    "403 bytes past the last whole block of 503",
  ]);
  assert.deepEqual(checkGqFile(lib, gq, { recordBytes: 13, mac: "000666abcdef" }).problems, [
    "the header's MAC is AABBCCDD0196, the device's 000666ABCDEF",
  ]);
  assert.throws(() => nodeRecords(lib, gq, { recordBytes: 13 }), /not a node's file/);
});

// --- Node files built from the spec -------------------------------------------------------------

test("node files are cut into blocks as the spec says", () => {
  const cases: [61 | 68, number, boolean, number, number, number][] = [
    [61, 0, true, 5, 100, 509],
    [68, 0b001, true, 9, 55, 504],
    [68, 0b011, true, 12, 41, 501],
    [68, 0b111, true, 15, 33, 504],
    [61, 0, false, 5, 102, 510],
    [68, 0b101, false, 12, 42, 504],
  ];
  for (const [hw, mask, sync, s, n, block] of cases) {
    const c = checkGqFile(lib, nodeFile({ hw, mask, sync, blocks: 3 }), { mac: "000666ABCDEF" });
    const name = `SR${hw} mask ${mask} sync ${sync}`;
    assert.deepEqual(c.problems, [], name);
    assert.equal(c.isNodeFile, true, name);
    assert.deepEqual(c.layout, { recordBytes: s, syncBytes: sync ? 9 : 0, recordsPerBlock: n, blockBytes: block }, name);
    assert.equal(c.blocks, 3, name);
    assert.equal(c.records, 3 * n, name);
    assert.equal(c.syncedBlocks, sync ? 1 : 0, name);
  }
});

test("a node's records decode as they are stored", () => {
  const records = nodeRecords(lib, nodeFile({ hw: 68, mask: 0b101, sync: true, blocks: 2, start: 5 }));
  assert.equal(records.length, 82);
  assert.deepEqual(records[1], { timestamp: 133, gsr: 0x4001, ppg: [0x010001, 0x010002], heartRate: 70 });
  assert.deepEqual(nodeRecords(lib, nodeFile({ hw: 61, blocks: 1 }))[0], {
    timestamp: 1000,
    gsr: 0x4000,
    ppg: [],
    heartRate: null,
  });
});

test("a wrap passes; a timestamp that steps back or repeats is refused", () => {
  const wrap = checkGqFile(lib, nodeFile({ hw: 61, blocks: 2, start: 0xffffc0 }));
  assert.equal(wrap.wraps, 1);
  assert.deepEqual(wrap.problems, []);
  assert.deepEqual(checkGqFile(lib, nodeFile({ hw: 61, blocks: 2, spacing: (i) => (i === 150 ? -3 : 128) })).problems, [
    "record 151: 16777213 ticks after the one before - a step back",
  ]);
  assert.deepEqual(checkGqFile(lib, nodeFile({ hw: 61, blocks: 2, spacing: (i) => (i === 7 ? 0 : 128) })).problems, [
    "record 8: the same timestamp as the one before",
  ]);
});

test("a node header that contradicts itself, or no block after it, is refused", () => {
  assert.ok(checkGqFile(lib, nodeFile({ hw: 68, mask: 0, blocks: 1 })).problems.includes("PPG mask 0x0 on an SR68"));
  const sr61 = nodeFile({ hw: 61, blocks: 1 });
  sr61[15] = 0x01;
  sr61[41] = 0x80;
  assert.deepEqual(checkGqFile(lib, sr61).problems, ["byte 15 is 0x1 on an SR61", "the heart-rate bit is set on an SR61"]);
  const stranger = nodeFile({ hw: 68, blocks: 1 });
  stranger[5] = 0;
  assert.equal(checkGqFile(lib, stranger).problems[0], "sensors 0x4004 on an SR68, not 0x14004");
  assert.deepEqual(checkGqFile(lib, nodeFile({ hw: 61, blocks: 0 })).problems, ["no complete block"]);
});

test("a file shorter than its header, or a record size no block holds, throws", () => {
  const file = nodeFile({ hw: 61, blocks: 1 });
  assert.throws(() => checkGqFile(lib, file.subarray(0, 255)), /GQ file: 255 bytes, shorter than its header/);
  assert.throws(() => checkGqFile(lib, file, { recordBytes: 3 }), /cannot hold a timestamp and a sample/);
  assert.throws(() => checkGqFile(lib, file, { recordBytes: 1.5 }), RangeError);
});

// --- The firmware's golden node files -----------------------------------------------------------

const GOLDEN = [
  { name: "node_sr61_gsr", hw: 61, mask: 0xff, sync: false, records: 306, perBlock: 102, bytes: 5 },
  { name: "node_sr68_green_sync", hw: 68, mask: 0x01, sync: true, records: 165, perBlock: 55, bytes: 9 },
  { name: "node_sr68_ir_red", hw: 68, mask: 0x06, sync: false, records: 126, perBlock: 42, bytes: 12 },
  { name: "node_sr68_all", hw: 68, mask: 0x07, sync: false, records: 102, perBlock: 34, bytes: 15 },
] as const;

test("each golden file checks clean and decodes to every record its CSV lists", async () => {
  for (const g of GOLDEN) {
    const bytes = new Uint8Array(await data(`${g.name}.bin`));
    const c = checkGqFile(lib, bytes, { mac: "000666ABCDEF" });
    assert.deepEqual(c.problems, [], g.name);
    assert.equal(c.header.hardwareId, g.hw, g.name);
    assert.equal(c.header.ppgMask, g.mask, g.name);
    assert.equal(c.header.timeSync, g.sync, g.name);
    assert.deepEqual(c.header.firmwareVersion, { major: 2, minor: 1, internal: 1 }, g.name);
    assert.equal(c.header.configTime, 1727000000, g.name);
    assert.equal(c.header.sessionNumber, 7, g.name);
    assert.equal(c.header.initialTimestamp, 0xfffe00, g.name);
    assert.equal(c.layout?.recordBytes, g.bytes, g.name);
    assert.equal(c.layout?.recordsPerBlock, g.perBlock, g.name);
    assert.equal(c.blocks, 3, g.name);
    assert.equal(c.records, g.records, g.name);
    assert.equal(c.wraps, 1, g.name);
    assert.deepEqual([c.minSpacingTicks, c.maxSpacingTicks], [127, 129], g.name);

    const csv = (await readFile(new URL(`tests/data/neurolynq/${g.name}.csv`, root), "utf8")).trim().split("\n");
    const head = csv[0]!.split(",");
    const col = (key: string) => head.indexOf(key);
    const rows = csv.slice(1).map((l) => l.split(","));
    const records = nodeRecords(lib, bytes);
    assert.equal(records.length, rows.length, g.name);
    const channels = ["ppg_green", "ppg_ir", "ppg_red"].filter((_, bit) => g.hw === 68 && g.mask & (1 << bit));
    records.forEach((r, i) => {
      const row = rows[i]!;
      assert.equal(r.timestamp, Number(row[col("timestamp_24")]), `${g.name} ${i}`);
      assert.equal(r.gsr, Number(row[col("gsr_word")]), `${g.name} ${i}`);
      assert.deepEqual(r.ppg, channels.map((k) => Number(row[col(k)])), `${g.name} ${i}`);
      assert.equal(r.heartRate, g.hw === 68 ? Number(row[col("heart_rate")]) : null, `${g.name} ${i}`);
    });
  }
});

// --- A download's plan --------------------------------------------------------------------------

const STAMP = "2026-09-25_09.30.00";
const session = (trialFolder: string, sessionFolder: string, dbSession = 5): NodeBackupSession => ({
  handle: 3,
  dbSession,
  trialFolder,
  sessionFolder,
});

test("a plan lays each file out as NeuroLynQ imports it", () => {
  const s = session("trial1_1727000000", "Shimmer_ABCD-003");
  const plan = planNodeBackup(lib, "000666ABCDEF", [{ session: s, files: [{ file: 0, size: 509 }, { file: 1, size: 100 }] }], STAMP);
  assert.equal(plan.mac, "000666abcdef");
  assert.equal(plan.stamp, STAMP);
  assert.equal(plan.bytes, 609);
  assert.deepEqual(plan.sessions, [s]);
  assert.deepEqual(
    plan.files.map((f) => f.segments.join("/")),
    [
      "2026-09-25_09.30.00/000666abcdef/data/trial1_1727000000/Shimmer_ABCD-003/000",
      "2026-09-25_09.30.00/000666abcdef/data/trial1_1727000000/Shimmer_ABCD-003/001",
    ],
  );
  assert.equal(plan.files[1]!.session, s);
  assert.deepEqual([plan.files[1]!.sessionIndex, plan.files[1]!.file, plan.files[1]!.size], [0, 1, 100]);
  assert.match(planNodeBackup(lib, "00:06:66:ab:cd:ef", []).stamp, /^\d{4}-\d\d-\d\d_\d\d\.\d\d\.\d\d$/);
  assert.equal(backupStamp(new Date(2026, 8, 25, 9, 30, 0).getTime()), STAMP);
});

test("a plan refuses a folder name that could climb out of the Backup tree or is not a GQ's, and a MAC", () => {
  for (const [trial, folder] of [
    ["..", "Shimmer_ABCD-003"],
    ["trial1_1727000000", "../../Windows-000"],
    ["trial1_1727000000", "a\\b-001"],
    ["C:_1", "Shimmer_ABCD-003"],
    ["trial1", "Shimmer_ABCD-003"],
    ["trial1_1727000000", "Shimmer_ABCD"],
  ] as const) {
    assert.throws(
      () => planNodeBackup(lib, "000666abcdef", [{ session: session(trial, folder), files: [{ file: 0, size: 1 }] }], STAMP),
      NodeStorageError,
      `${trial} / ${folder}`,
    );
  }
  assert.throws(() => planNodeBackup(lib, "0006", [], STAMP), {
    name: "NodeStorageError",
    message: '"0006" is not a MAC a Backup folder can be named by',
  });
  assert.throws(() => planNodeBackup(lib, "000666abcdef", [{ session: session("..", "S-003"), files: [] }], STAMP), {
    message: 'the node named a trial folder "..", not a folder name',
  });
});

test("each downloaded file is verified against the plan before it is published", () => {
  const file = nodeFile({ hw: 68, blocks: 3, sync: true });
  const listed = [{ session: session("trial1_1727000000", "Shimmer_ABCD-004"), files: [{ file: 0, size: file.length }] }];
  const plan = planNodeBackup(lib, "000666ABCDEF", listed, STAMP);
  verifyNodeBackupFile(lib, plan, 0, file, "00:06:66:AB:CD:EF");
  assert.throws(() => verifyNodeBackupFile(lib, plan, 0, nodeFile({ hw: 68, blocks: 1, mac: "aabbccdd0196" }), "000666ABCDEF"), {
    name: "NodeStorageError",
    message: "data/trial1_1727000000/Shimmer_ABCD-004/000: the header's MAC is AABBCCDD0196, the device's 000666ABCDEF",
  });
  assert.throws(
    () => verifyNodeBackupFile(lib, plan, 0, nodeFile({ hw: 68, blocks: 1, configTime: 1727000001 }), "000666abcdef"),
    /the header's config time is 1727000001, the folder's 1727000000$/,
  );
  assert.throws(
    () => verifyNodeBackupFile(lib, plan, 0, nodeFile({ hw: 68, blocks: 1, sessionNumber: 6 }), "000666abcdef"),
    /the header's session number is 6, the listing's 5$/,
  );
  assert.throws(() => verifyNodeBackupFile(lib, plan, 1, file, "000666abcdef"), RangeError);
});

test("a download runs only on storage that is ready or holds nothing", () => {
  assert.equal(nodeStorageRefusal(lib, 2, 0x04), null);
  assert.equal(nodeStorageRefusal(lib, 0, 0), null);
  assert.equal(
    nodeStorageRefusal(lib, 0, 0x10),
    "the node has lost its session directory over data it wrote: nothing can be listed until it is formatted, which destroys that data",
  );
  assert.equal(nodeStorageRefusal(lib, 1, 0), "the node holds stock Verisense data no host has fetched; formatting it destroys that data");
  assert.equal(nodeStorageRefusal(lib, 3, 1), "the node is logging");
  assert.equal(nodeStorageRefusal(lib, 4, 0), "the node is busy: try again when INFO says READY");
  assert.equal(nodeStorageRefusal(lib, 6, 0), "the node is busy: try again when INFO says READY");
  assert.equal(nodeStorageRefusal(lib, 5, 0), "the node's storage is in state 5");
});

test("the record columns are the header's", async () => {
  const header = await readFile(new URL("include/shimmer_host_core.h", root), "utf8");
  const defined = (name: string) => {
    const line = header.split(/\r?\n/).find((l) => l.startsWith("#define") && l.split(/\s+/)[1] === name);
    assert.ok(line, `the header does not define ${name}`);
    return Number(line.split(/\s+/)[2]);
  };
  assert.equal(defined("SHIMMER_NEUROLYNQ_GQ_RECORD_TIMESTAMP"), GQ_RECORD.TIMESTAMP);
  assert.equal(defined("SHIMMER_NEUROLYNQ_GQ_RECORD_GSR"), GQ_RECORD.GSR);
  assert.equal(defined("SHIMMER_NEUROLYNQ_GQ_RECORD_HEART_RATE"), GQ_RECORD.HEART_RATE);
  assert.equal(defined("SHIMMER_NEUROLYNQ_GQ_RECORD_PPG"), GQ_RECORD.PPG);
});
