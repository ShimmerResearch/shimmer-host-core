/**
 * What the traces do not cover of the library, once it is loaded: a protocol before and after
 * close, a host reading the configuration and the device, the Bluetooth module's version from its
 * banner, an SD data file reader's sampling rate, a docked device's configuration to edit, an SD
 * session's files chosen and its rate, the factory test's report read, and streaming and logging
 * together out of place. Shared: test/api.test.ts runs these on the
 * WebAssembly core, and the React Native example app on the native one.
 */

import { EventType, Format, State, type LogAndStream } from "../../src/index.ts";
import { handshakeUntilWrite, unhex, utf8, type Assert, type SharedTest, type Traces } from "./common.ts";

export function apiTests(lib: LogAndStream, traces: Traces, assert: Assert): SharedTest[] {
  return [
    [
      "an SD session's files are chosen by number, and a list the library refuses throws its reason",
      () => {
        assert.deepEqual(lib.chooseSessionFiles(["1000", "999", "Calib.ini"]), ["999", "1000"]);
        assert.throws(() => lib.chooseSessionFiles([]), /no data file/);
        assert.throws(() => lib.chooseSessionFiles(["000", "0"]), /file 0 is given twice/);
        assert.throws(() => lib.chooseSessionFiles(["000", "notes"]), /"notes" is not a data file's name/);
      },
    ],
    [
      "an SD session's rate and channels are its headers', a refused file an ERROR event, and it closes",
      () => {
        const s = lib.sdSession();
        assert.ok(Number.isNaN(s.samplingRate));
        let errors = 0;
        for (const line of traces["sd_session_a_file_refused.trace"]!.split("\n")) {
          const [kind, op, arg = ""] = line.split("\t");
          if (kind !== "call") continue;
          const events =
            op === "startfile" ? s.startFile(arg)
            : op === "receive" ? s.receive(unhex(arg))
            : op === "finishfile" ? s.finishFile()
            : op === "finish" ? s.finish()
            : [];
          errors += events.filter((e) => e.type === EventType.ERROR).length;
        }
        assert.equal(errors, 1, "the refused file's, returned and not thrown");
        assert.equal(s.samplingRate, 51.2);
        assert.equal(s.records, 4);
        assert.equal(s.droppedRecords, 0);
        assert.ok(s.channelIndex("Timestamp", Format.RAW) >= 0);
        s.close();
        s.close();
        assert.throws(() => s.finish(), /closed/);
      },
    ],
    [
      "the factory test's report is read test by test, its failed tests named",
      () => {
        const line = traces["factory_test_everything_fail.trace"]!.split("\n").find((l) => l.startsWith("event\tfactorytest\t"))!;
        const r = lib.parseFactoryTestReport(utf8(unhex(line.split("\t")[3]!)));
        assert.equal(r.fields["board"], "SHIMMER3R");
        assert.equal(r.fields["verdict"], "FAIL");
        assert.equal(r.fields["failure_mask"], 0x0080_1040);
        assert.equal(r.fields["failure_mask_meant"], 0x0080_1000);
        assert.deepEqual(r.failed, [
          { number: 13, test: "SD_CARD" },
          { number: 24, test: "I2C4" },
        ]);
        const sd = r.tests.find((t) => t.test === "SD_CARD")!;
        assert.equal(sd.number, 13);
        assert.equal(sd.verdict, "FAIL");
        assert.ok(sd.detail.length > 0);
        const empty = lib.parseFactoryTestReport("hello");
        assert.equal(empty.fields["started"], 0);
        assert.deepEqual([empty.tests, empty.failed], [[], []]);
      },
    ],
    [
      "streaming and logging together go from READY only: before it, either fails the protocol",
      () => {
        for (const call of ["startStreamingAndLogging", "stopStreamingAndLogging"] as const) {
          const p = lib.protocol();
          p.connect(1000, 2000);
          const out = p[call](1010, 2010);
          const name = call === "startStreamingAndLogging" ? "start_streaming_and_logging" : "stop_streaming_and_logging";
          assert.ok(
            out.events.some((e) => e.type === EventType.ERROR && e.message === `${name}() called in state Connecting`),
            name,
          );
          assert.equal(p.state, State.FAILED);
          p.close();
        }
      },
    ],
    [
      "a docked device's configuration, as the dock read it, is edited as a connected device's",
      () => {
        const d = lib.dock();
        assert.equal(d.editConfiguration(), null, "nothing before the dock has read it");
        for (const line of traces["dock_connect_shimmer3r.trace"]!.split("\n")) {
          const [kind, op, m, w, arg = ""] = line.split("\t");
          if (kind !== "call") continue;
          if (op === "connect") d.connect(Number(m), Number(w));
          else if (op === "receive") d.receive(unhex(arg), Number(m), Number(w));
        }
        assert.equal(d.state, State.READY);
        const c = d.editConfiguration()!;
        assert.deepEqual(c.bytes, d.configuration);
        c.set("gyro_range", 2);
        assert.equal(c.get("gyro_range"), 2);
        assert.notDeepEqual(c.bytes, d.configuration);
        c.close();
        d.close();
        assert.throws(() => d.state, /closed/);
      },
    ],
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
