/**
 * What the traces do not cover of the library, once it is loaded: a protocol before and after
 * close, a host reading the configuration and the device, the Bluetooth module's version from its
 * banner, and an SD data file reader's sampling rate. Shared: test/api.test.ts runs these on the
 * WebAssembly core, and the React Native example app on the native one.
 */

import { Format, State, type LogAndStream } from "../../src/index.ts";
import { handshakeUntilWrite, unhex, type Assert, type SharedTest, type Traces } from "./common.ts";

export function apiTests(lib: LogAndStream, traces: Traces, assert: Assert): SharedTest[] {
  return [
    [
      "the core says its version",
      () => {
        assert.match(lib.version, /^\d+\.\d+\.\d+/);
      },
    ],
    [
      "a protocol starts DISCONNECTED, with no channels and nothing due",
      () => {
        const p = lib.protocol();
        assert.equal(p.state, State.DISCONNECTED);
        assert.equal(p.nextDeadline, null);
        assert.ok(Number.isNaN(p.samplingRate));
        assert.deepEqual(p.channels, []);
        assert.throws(() => p.channelIndex("Timestamp", Format.RAW), /Timestamp \(raw\) is not a channel/);
        p.close();
      },
    ],
    [
      "connect asks for nothing until the link has been quiet, then the first tick starts the handshake",
      () => {
        const p = lib.protocol();
        const out = p.connect(1000, 1_700_000_000_000);
        assert.deepEqual(out.writes, []);
        assert.equal(p.state, State.CONNECTING);
        const due = p.nextDeadline;
        assert.ok(due !== null && due > 1000);
        assert.ok(p.tick(due!, 1_700_000_000_000 + due! - 1000).writes.length > 0);
        p.close();
      },
    ],
    [
      "a closed protocol or reader refuses every call, and closes twice",
      () => {
        const p = lib.protocol();
        p.close();
        p.close();
        assert.throws(() => p.tick(), /closed/);
        assert.throws(() => p.state, /closed/);
        const f = lib.sdDataFile();
        f.close();
        f.close();
        assert.throws(() => f.receive(new Uint8Array(4)), /closed/);
      },
    ],
    [
      "protocols made from one module are independent",
      () => {
        const a = lib.protocol();
        const b = lib.protocol();
        a.connect(0, 0);
        assert.equal(a.state, State.CONNECTING);
        assert.equal(b.state, State.DISCONNECTED);
        a.close();
        b.close();
      },
    ],
    [
      "a host reads the configuration and the device it came from",
      () => {
        // In this trace the device's configuration, as the handshake read it, is written back unchanged.
        const p = lib.protocol();
        assert.equal(p.configuration.length, 0);
        assert.equal(p.deviceIdentity, null);
        const written = handshakeUntilWrite(p, traces["config_bytes_unchanged.trace"]!);
        assert.equal(p.configuration.length, 384);
        assert.deepEqual(p.configuration, written);
        assert.deepEqual(p.deviceIdentity, {
          hardwareVersion: 10,
          firmwareIdentifier: 3,
          firmwareMajor: 1,
          firmwareMinor: 1,
          firmwareInternal: 16,
          expansionBoardId: 48,
          expansionBoardRevision: 8,
          expansionBoardSpecial: 1,
        });
        p.close();
      },
    ],
    [
      "the Bluetooth module's version, and whether an update is offered, from its banner",
      () => {
        // As tests/abi.rs has them: an IF820's banner, and an RN4678's, which is not offered one.
        const banner = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0103, hardware=0x00";
        const rn = "RN4678 V1.23";
        assert.equal(lib.if820UpdateAvailable(banner, "1.4.18.18"), true);
        assert.equal(lib.if820UpdateAvailable(rn, "1.4.18.18"), false);
        const p = lib.protocol();
        assert.equal(p.if820ModuleVersion(banner), "1.4.16.16");
        assert.equal(p.if820ModuleVersion(rn), null);
        p.close();
      },
    ],
    [
      "an SD data file reader's sampling rate is the header's, and NaN before it",
      () => {
        // The trace's INITIALISED: "Shimmer3 GSR+ (SR48-3-0), LogAndStream v1.01.005, 51.2 Hz, SD data file".
        const f = lib.sdDataFile();
        assert.ok(Number.isNaN(f.samplingRate));
        for (const line of traces["sd_a_record_reordered_after_a_wrap.trace"]!.split("\n")) {
          const [kind, op, arg = ""] = line.split("\t");
          if (kind === "call" && op === "receive") f.receive(unhex(arg));
        }
        assert.equal(f.samplingRate, 51.2);
        f.close();
      },
    ],
  ];
}
