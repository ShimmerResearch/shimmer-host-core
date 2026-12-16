/**
 * The link tap (src/linkTap.ts): a wrapper that reports the bytes crossing a link, off until asked,
 * and the lines it makes of them. Tested on a plain fake link and on a session over the recorded
 * Shimmer3R, which must behave as it does untapped.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { RawByteLines, TraceSensor, formatHexLine, tapLink, type Link, type TapChunk } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { ShimmerSession } from "../src/logandstream.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));

/** A link that records its writes and lets a test push bytes in, with an extra a page might read. */
class FakeLink implements Link {
  readonly name = "fake";
  readonly description = "Fake";
  readonly port = { id: "port 1" };
  written: Uint8Array[] = [];
  onBytes: (b: Uint8Array) => void = () => {};
  lost: (r: string) => void = () => {};
  closed = 0;
  async open(onBytes: (b: Uint8Array) => void, onLost: (r: string) => void): Promise<void> {
    this.onBytes = onBytes;
    this.lost = onLost;
  }
  async write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    this.written.push(bytes);
  }
  async close(): Promise<void> {
    this.closed++;
  }
  /** A member that reads the link's own state: it must see the real link as `this`. */
  describe(): string {
    return `${this.name}:${this.written.length}`;
  }
}

test("a tapped link reports nothing until it is enabled, and passes every byte on either way", async () => {
  const fake = new FakeLink();
  const chunks: TapChunk[] = [];
  const link = tapLink(fake, { onChunk: (c) => chunks.push(c) });
  const heard: number[][] = [];
  await link.open((b) => heard.push([...b]), () => {});
  await link.write(Uint8Array.from([1, 2]));
  fake.onBytes(Uint8Array.from([9]));
  assert.equal(chunks.length, 0, "off by default");
  assert.deepEqual(heard, [[9]]);
  assert.deepEqual(fake.written.map((w) => [...w]), [[1, 2]]);

  link.tap.enabled = true;
  const before = Date.now();
  await link.write(Uint8Array.from([0xa5, 0x01]));
  fake.onBytes(Uint8Array.from([0xff, 0x00, 0x10]));
  assert.deepEqual(chunks.map((c) => [c.direction, [...c.bytes]]), [["TX", [0xa5, 1]], ["RX", [0xff, 0, 0x10]]]);
  assert.ok(chunks.every((c) => c.atMs >= before && c.atMs <= Date.now()), "each with the time it crossed");
  assert.deepEqual(heard, [[9], [0xff, 0, 0x10]], "the device's bytes still reach the session");
  assert.deepEqual({ ...link.tap.counts }, { reported: 2, written: 2, read: 2 });

  link.tap.enabled = false;
  await link.write(Uint8Array.from([3]));
  assert.equal(chunks.length, 2);
});

test("a tapped link is the link: its name, extras, methods on itself, close and lost reports", async () => {
  const fake = new FakeLink();
  const link = tapLink(fake, { onChunk: () => {} });
  assert.equal(link.name, "fake");
  assert.equal(link.description, "Fake");
  assert.equal(link.port.id, "port 1");
  assert.ok(link instanceof FakeLink);
  assert.equal(link.describe(), "fake:0");
  let reason = "";
  await link.open(() => {}, (r) => (reason = r));
  fake.lost("out of range");
  assert.equal(reason, "out of range");
  await link.close();
  assert.equal(fake.closed, 1);
  assert.equal("tap" in link, true);
});

test("a chunk is copied, a throwing consumer costs the link nothing, and a write is reported before it is made", async () => {
  const fake = new FakeLink();
  const order: string[] = [];
  const link = tapLink(fake, {
    enabled: true,
    onChunk: (c) => {
      order.push(`tap ${c.direction}`);
      throw new Error("a consumer's bug");
    },
  });
  await link.open(() => {}, () => {});
  const buffer = Uint8Array.from([1, 2, 3]);
  const original = fake.write.bind(fake);
  fake.write = async (b) => {
    order.push("write");
    return original(b);
  };
  await link.write(buffer);
  assert.deepEqual(order, ["tap TX", "write"]);
  assert.equal(fake.written.length, 1);
  const chunks: TapChunk[] = [];
  const copying = tapLink(new FakeLink(), { enabled: true, onChunk: (c) => chunks.push(c) });
  await copying.write(buffer);
  buffer[0] = 99;
  assert.equal(chunks[0]!.bytes[0], 1, "the chunk is a copy");
});

test("hex lines: lowercase, every byte, and a cap only if asked", () => {
  assert.equal(formatHexLine(Uint8Array.from([0, 0xab, 0x0f])), "00 ab 0f");
  assert.equal(formatHexLine(new Uint8Array(0)), "");
  assert.equal(formatHexLine(new Uint8Array(133).fill(0xee)).split(" ").length, 133, "a long reply is not cut");
  assert.equal(formatHexLine(Uint8Array.from([1, 2, 3, 4]), 2), "01 02 … +2 of 4");
});

test("streaming frames are counted, not printed, and the line cap says what it held back", () => {
  const at = 1_000_000;
  const chunk = (direction: "TX" | "RX", first: number, atMs: number): TapChunk => ({ direction, atMs, bytes: Uint8Array.from([first, 1]) });
  const lines = new RawByteLines({ maxLinesPerSecond: 3 });
  assert.deepEqual(lines.add(chunk("TX", 0x00, at)), ["TX 00 01"], "a write that starts like a frame is still a write");
  assert.deepEqual(lines.add(chunk("RX", 0x00, at + 1)), [], "a streaming frame is counted");
  assert.deepEqual(lines.add(chunk("RX", 0x00, at + 2)), []);
  assert.deepEqual(lines.add(chunk("RX", 0xff, at + 3)), ["RX ff 01"]);
  assert.deepEqual(lines.add(chunk("TX", 0x07, at + 4)), ["TX 07 01"]);
  assert.deepEqual(lines.add(chunk("TX", 0x08, at + 5)), [], "the cap of three lines a second has been reached");
  assert.deepEqual(lines.add(chunk("RX", 0xfe, at + 6)), []);
  const rolled = lines.add(chunk("RX", 0xff, at + 1500));
  assert.equal(rolled[0], 'RX - 2 data packets not shown (tick "include data packets" to see them)');
  assert.equal(rolled[1], "TX - raw byte logging capped: 1 more chunk in the last second is not shown");
  assert.equal(rolled[2], "RX - raw byte logging capped: 1 more chunk in the last second is not shown");
  assert.equal(rolled[3], "RX ff 01");
  const all = new RawByteLines({ includeDataPackets: true });
  assert.deepEqual(all.add(chunk("RX", 0x00, at)), ["RX 00 01"]);
});

test("a session over the recorded Shimmer3R runs the same tapped as untapped, and the tap sees its handshake", async () => {
  const trace = await readFile(new URL("conformance/traces/logandstream/shimmer3r_session.trace", root), "utf8");
  const seen: TapChunk[] = [];
  const tapped = tapLink(new TraceSensor(lib, [trace]), { enabled: true, onChunk: (c) => seen.push(c) });
  const session = new ShimmerSession(lib, tapped);
  const plain = new ShimmerSession(lib, new TraceSensor(lib, [trace]));
  try {
    await session.start();
    await plain.start();
    assert.equal(session.identity, plain.identity);
    assert.equal(session.macAddress, plain.macAddress);
    const tx = seen.filter((c) => c.direction === "TX");
    const rx = seen.filter((c) => c.direction === "RX");
    assert.ok(tx.length > 3 && rx.length > 3, `the handshake crossed the tap: ${tx.length} written, ${rx.length} read`);
    assert.equal(tapped.tap.counts.reported, seen.length);
    // The device answers a command with an ACK (0xff) first.
    assert.equal(rx[0]!.bytes[0], 0xff);
    for (let i = 1; i < seen.length; i++) assert.ok(seen[i]!.atMs >= seen[i - 1]!.atMs, "in time order");
  } finally {
    await session.close();
    await plain.close();
  }
});
