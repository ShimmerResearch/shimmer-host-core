/**
 * What the traces do not cover of the library, once it is loaded: a protocol before and after
 * close, a host reading the configuration and the device, the Bluetooth module's version from its
 * banner, an SD data file reader's sampling rate, a docked device's configuration to edit, an SD
 * session's files chosen and its rate, the factory test's report read, streaming and logging
 * together out of place; and a Verisense's session, connection retries, firmware update, attempts,
 * calibration blob and factory test report where the traces and vectors do not reach. Shared: test/api.test.ts runs these on the
 * WebAssembly core, and the React Native example app on the native one.
 */

import {
  EventType,
  Format,
  State,
  VerisenseCalibrationSensor,
  VerisenseCause,
  VerisenseRequest,
  type LogAndStream,
} from "../../src/index.ts";
import { handshakeUntilWrite, unhex, utf8, type Assert, type SharedTest, type Traces } from "./common.ts";

export function apiTests(lib: LogAndStream, traces: Traces, assert: Assert): SharedTest[] {
  return [
    [
      "a Verisense session out of place fails, saying so, and its retries say what to do",
      () => {
        const s = lib.verisenseSession();
        assert.equal(s.state, State.DISCONNECTED);
        assert.deepEqual([s.production, s.operational, s.nextDeadline], [null, null, null]);
        const out = s.startStreaming(1000);
        assert.deepEqual(out.writes, []);
        assert.deepEqual(out.events, [
          { type: "error", cause: VerisenseCause.REFUSED, message: "start_streaming() called in state Disconnected" },
          { type: "state", state: State.FAILED },
        ]);
        s.close();
        s.close();
        assert.throws(() => s.sync(), /closed/);
        const c = lib.verisenseSession();
        assert.deepEqual(c.connect(1000).writes, [{ bytes: unhex("130000"), withResponse: false }]);
        assert.equal(c.state, State.CONNECTING);
        c.close();
        const r = lib.verisenseConnectRetry();
        r.begin();
        assert.deepEqual(r.failed(VerisenseCause.TIMEOUT), { kind: "again", retry: 1, reason: "request-timeout" });
        assert.deepEqual(r.failed(null), { kind: "giveUp" });
        r.cancel();
        assert.deepEqual(r.failed(VerisenseCause.LINK_LOST), { kind: "cancelled" });
        r.close();
        assert.throws(() => lib.verisenseConnectRetry(-1), (e: unknown) => e instanceof RangeError);
      },
    ],
    [
      "a Verisense update refuses what it cannot take, the buttonless entry has no write size, and the attempts count",
      () => {
        const one = new Uint8Array(1);
        const range = (e: unknown): boolean => e instanceof RangeError;
        assert.throws(() => lib.verisenseDfu({ transport: { kind: "serial" }, init: one, image: one, pingId: 256 }), range);
        assert.throws(() => lib.verisenseDfu({ transport: { kind: "ble", writeSize: -1 }, init: one, image: one }), range);
        const d = lib.verisenseDfu({ transport: { kind: "ble", writeSize: 0 }, init: one, image: one });
        const [finished] = d.start(0);
        assert.equal(finished?.kind, "finished");
        assert.equal(d.nextDeadline, null);
        d.close();
        const b = lib.verisenseButtonlessEntry();
        assert.equal(b.writeSize, 0);
        assert.deepEqual(b.cancel(0), []);
        const [write] = b.start(0);
        assert.deepEqual(write, { kind: "write", id: 1, channel: "buttonless", bytes: unhex("01") });
        b.close();
        assert.throws(() => b.start(0), /closed/);
        const a = lib.verisenseDfuAttempts("transfer");
        assert.deepEqual([a.attempt, a.total], [1, 3]);
        assert.deepEqual(a.failed({ complete: false, cancelled: false, transient: true }), {
          attempt: 2,
          delayMs: 2000,
          status: "Reconnecting to bootloader (attempt 2 of 3)...",
        });
        assert.equal(a.failed({ complete: false, cancelled: false, transient: false }), null);
        a.close();
        const m = lib.verisenseMessages();
        assert.deepEqual(m.request(VerisenseRequest.WRITE_DFU_MODE), unhex("260000"));
        m.close();
        assert.equal(lib.verisenseUsbDfuRefused(0x76), true);
        assert.equal(lib.verisenseUsbDfuRefused(0x46), false);
      },
    ],
    [
      "a Verisense calibration blob reads back its bytes, and one the library refuses throws its reason",
      () => {
        const seed = lib.seedVerisenseCalibration({
          hardwareMajor: 68,
          hardwareMinor: 9,
          firmwareMajor: 2,
          firmwareMinor: 0,
          firmwareInternal: 4,
        });
        assert.equal(seed.blocks.length, 14);
        assert.equal(seed.bytes.length, 1020);
        assert.deepEqual(seed.header, {
          formatVersion: 2,
          hardwareMajor: 68,
          hardwareMinor: 9,
          firmwareMajor: 2,
          firmwareMinor: 0,
          firmwareInternal: 4,
          reserved: 0,
        });
        const read = lib.parseVerisenseCalibration(seed.bytes);
        assert.deepEqual(read.bytes, seed.bytes);
        assert.deepEqual(read.imu(VerisenseCalibrationSensor.LSM6DSV_ACCEL, 0)?.bias, [0, 0, 0]);
        assert.equal(read.imu(VerisenseCalibrationSensor.LSM6DS3_ACCEL, 0), null);
        assert.equal(lib.verisenseCalibrationCrc(seed.bytes), lib.verisenseCalibrationCrc(read.bytes));
        assert.deepEqual(lib.verisenseCalibrationSensors(68, 9), [37, 38, 39, 42]);
        assert.equal(lib.verisenseFirmwareHasCalibration(2, 0, 3), false);
        assert.equal(lib.verisenseFirmwareHasCalibration(2, 0, 4), true);
        assert.throws(() => lib.parseVerisenseCalibration(new Uint8Array(4)), /at least 12 bytes; this is 4/);
        seed.close();
        read.close();
        assert.throws(() => read.bytes, /closed/);
      },
    ],
    [
      "a Verisense's factory test report is read as a Shimmer's is",
      () => {
        const r = lib.parseVerisenseFactoryTestReport("hello");
        assert.equal(r.fields["board"], "VERISENSE");
        assert.equal(r.fields["started"], 0);
        assert.equal(r.fields["unread"], "hello");
        assert.deepEqual([r.tests, r.failed], [[], []]);
      },
    ],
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
      "the last small commands go from READY only, and nothing is read or set before the handshake",
      () => {
        type Protocol = ReturnType<LogAndStream["protocol"]>;
        const calls: [string, (p: Protocol) => ReturnType<Protocol["toggleLed"]>][] = [
          ["set_crc_mode", (p) => p.setCrcMode(0, 1010, 2010)],
          ["update_calibration_dump", (p) => p.updateCalibrationDump(1010, 2010)],
          ["read_configuration_memory", (p) => p.readConfigurationMemory(0, 4, 1010, 2010)],
          ["write_configuration_memory", (p) => p.writeConfigurationMemory(0, new Uint8Array([1]), 1010, 2010)],
          ["read_expansion_board_memory", (p) => p.readExpansionBoardMemory(0, 4, 1010, 2010)],
          ["write_expansion_board_memory", (p) => p.writeExpansionBoardMemory(0, new Uint8Array([1]), 1010, 2010)],
        ];
        for (const [name, call] of calls) {
          const p = lib.protocol();
          assert.deepEqual([p.crcMode, p.crcFailures, p.memoryRead, p.editOlderConfiguration()], [0, 0, null, null]);
          p.connect(1000, 2000);
          const out = call(p);
          assert.ok(out.events.some((e) => e.type === EventType.ERROR && e.message === `${name}() called in state Connecting`), name);
          assert.equal(p.state, State.FAILED);
          p.close();
        }
        const d = lib.dock();
        assert.equal(d.clockSetTime, null);
        d.close();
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
