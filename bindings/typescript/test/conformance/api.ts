/**
 * What the traces do not cover of the library, once it is loaded: a protocol before and after
 * close, a host reading the configuration and the device, the Bluetooth module's version from its
 * banner, an SD data file reader's sampling rate, a docked device's configuration to edit, an SD
 * session's files chosen and its rate, the factory test's report read, streaming and logging
 * together out of place; the event channel's and audio recording's calls out of place, their
 * settings in a configuration and the firmware's checks on one, the modes that record speech, the
 * files written beside a data file paired and read, and an SD header's two bytes; the calibration
 * warnings of a connection and of an SD file, before, after and once closed; the button mode's
 * calls given what they cannot take; and a Verisense's session (its operations given numbers out
 * of range), connection retries, firmware update, attempts, calibration blob, factory test report
 * and a host's utilities where the traces and vectors do not reach; and a reconnect on the library's
 * default policy, which the reconnect traces do not use; and the clock drift, which has no trace.
 * Shared: test/api.test.ts runs these on the WebAssembly core, and the React Native example app on
 * the native one.
 */

import {
  ClockDriftEventKind,
  ClockDriftMonitor,
  DEFAULT_RECONNECT_POLICY,
  EventType,
  FactoryTestReport,
  FileRecords,
  Reconnector,
  State,
  type HostCore,
} from "../../src/index.ts";
import {
  If820Unsupported,
  if820Crc32,
  if820UpdateAvailable,
  if820UpdateInstalled,
  if820UpdateOffered,
} from "../../src/if820.ts";
import {
  VERISENSE_PAYLOAD_CRC_CHECK_MOST,
  VERISENSE_REPORT_QUIET_MIN_MS,
  VERISENSE_REPORT_QUIET_MS,
  VERISENSE_THROUGHPUT_MAX_DURATION_MS,
  VerisenseCalibrationSensor,
  VerisenseCause,
  VerisenseConnectRetry,
  VerisenseDebugCommand,
  VerisenseDfu,
  VerisenseDfuAttempts,
  VerisenseHardwareTest,
  VerisenseMessages,
  VerisenseOperation,
  VerisensePayloadKind,
  VerisensePpgLedTestFailure,
  VerisenseQuery,
  VerisenseRequest,
  VerisenseSession,
  VerisenseUtilities,
  parseVerisenseCalibration,
  seedVerisenseCalibration,
  verisenseCalibrationCrc,
  verisenseCalibrationSensors,
  verisenseDebugCommandName,
  verisenseFirmwareHasCalibration,
  verisenseHardwareTestName,
  verisenseOperationName,
  verisensePpgLedTestFailureName,
  verisenseQueryName,
  verisenseUsbDfuRefused,
  type VerisenseLink,
} from "../../src/verisense.ts";
import {
  ButtonLogging,
  ButtonMode,
  Configuration,
  DockProtocol,
  Format,
  LogAndStreamProtocol,
  NamePlatform,
  SdDataFile,
  SdSession,
  audioModeRecordsSpeech,
  soundLevelSupportedByReadback,
  buttonLoggingOptions,
  canRecordPressesWith,
  chooseSessionFiles,
  joinButtonMode,
  planStreamResume,
  sdCompanionKinds,
  splitButtonMode,
  srBoards,
  withPressRecording,
  Imu,
  calibrationDefaults,
  calibrationDumpBytes,
  calibrationRecord,
  defaultCalibration,
  parseCalibrationDump,
  parseCalibrationRecord,
} from "../../src/logandstream.ts";
import { handshakeUntilWrite, unhex, utf8, type Assert, type SharedTest, type Traces } from "./common.ts";

type Protocol = LogAndStreamProtocol;

/** A protocol that has made a protocol trace's calls into a link, its probes of the event channel
 * and of audio recording among them; the trace's queries are left out. */
function afterProbes(lib: HostCore, trace: string): Protocol {
  const p = new LogAndStreamProtocol(lib);
  for (const line of trace.split("\n")) {
    const [kind, op, m, w, arg = ""] = line.split("\t");
    if (kind !== "call") continue;
    const [mono, wall] = [Number(m), Number(w)];
    if (op === "connect") p.connect(mono, wall);
    else if (op === "receive") p.receive(unhex(arg), mono, wall);
    else if (op === "tick") p.tick(mono, wall);
    else if (op === "probeevents") p.probeEventChannel(mono, wall);
    else if (op === "probeaudio") p.probeAudio(mono, wall);
  }
  return p;
}

/** Configuration byte 232's settings, then byte 233's. */
const EVENT_AND_AUDIO_SETTINGS = ["button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level"];

export function apiTests(lib: HostCore, traces: Traces, assert: Assert): SharedTest[] {
  return [
    [
      "the event channel's and audio recording's calls go from READY only, and neither is known before the device is asked",
      () => {
        const calls: [string, (p: Protocol) => ReturnType<Protocol["toggleLed"]>][] = [
          ["probe_event_channel", (p) => p.probeEventChannel(1010, 2010)],
          ["set_event_stream", (p) => p.setEventStream(true, 1010, 2010)],
          ["read_event_channel_status", (p) => p.readEventChannelStatus(1010, 2010)],
          ["probe_audio", (p) => p.probeAudio(1010, 2010)],
          ["read_audio_status", (p) => p.readAudioStatus(1010, 2010)],
        ];
        for (const [name, call] of calls) {
          const p = new LogAndStreamProtocol(lib);
          assert.deepEqual([p.eventChannel, p.audio], [null, null]);
          p.connect(1000, 2000);
          const out = call(p);
          assert.ok(out.events.some((e) => e.type === EventType.DISCARDED && e.message === `${name}() not sent; called in state Connecting`), name);
          assert.equal(p.state, State.CONNECTING);
          assert.deepEqual([p.eventChannel, p.audio], [null, null]);
          p.close();
          assert.throws(() => p.eventChannel, /closed/);
          assert.throws(() => p.audio, /closed/);
        }
      },
    ],
    [
      "a configuration has bytes 232 and 233's settings where the device has said it has them, and bytes read some other way once the host says so",
      () => {
        const has = (keys: readonly string[]): boolean[] => EVENT_AND_AUDIO_SETTINGS.map((k) => keys.includes(k));
        const cases: [string, [boolean | null, boolean | null], boolean[]][] = [
          // The event channel found, audio never asked about; then audio found, the event channel never asked about.
          // The device's button mode is "As before", so its log triggers are held, not offered (settingGate).
          ["event_channel_probe_answered.trace", [true, null], [true, false, true, false, false]],
          ["audio_probe_answered.trace", [null, true], [false, false, false, true, true]],
        ];
        for (const [name, answers, settings] of cases) {
          const p = afterProbes(lib, traces[name]!);
          assert.deepEqual([p.eventChannel, p.audio], answers, name);
          const c = p.editConfiguration()!;
          assert.deepEqual(has(c.settings.map((s) => s.key)), settings, name);
          // The same bytes read some other way: neither byte's settings until the host says so, and
          // then the rest as they were.
          const other = Configuration.fromBytes(lib, c.bytes, p.deviceIdentity!);
          const plain = other.settings.map((s) => s.key);
          assert.deepEqual(has(plain), [false, false, false, false, false], name);
          other.setEventChannel(true);
          assert.deepEqual(has(other.settings.map((s) => s.key)), [true, false, true, false, false], name);
          assert.match(other.settingGate("log_triggers")!, /As before/, name);
          other.setAudio(true);
          const all = other.settings.map((s) => s.key);
          assert.deepEqual(has(all), [true, false, true, true, true], name);
          assert.equal(all.length, plain.length + 4, "and nothing else changed");
          other.setEventChannel(false);
          other.setAudio(false);
          assert.deepEqual(other.settings.map((s) => s.key), plain, name);
          other.close();
          assert.throws(() => other.setAudio(true), /closed/);
          c.close();
          p.close();
        }
      },
    ],
    [
      "the firmware's checks are made on a configuration for the connected device, and before a device is read only the TCXO goes",
      () => {
        const p = afterProbes(lib, traces["event_channel_probe_answered.trace"]!);
        const c = p.editConfiguration()!;
        // The device's own configuration needs no correcting twice.
        c.applyFirmwareRules(p);
        assert.equal(c.applyFirmwareRules(p), 0);
        // Every press recorded and an undock start: a press cannot start logging, so the firmware
        // holds Start Logging On Button Press off, and the check does it first.
        c.set("button_mode", 5);
        c.set("log_triggers", 1);
        c.set("button_start", 1);
        assert.equal(c.applyFirmwareRules(p), 1);
        assert.deepEqual([c.get("button_start"), c.get("button_mode")], [0, 5]);
        assert.equal(c.applyFirmwareRules(p), 0);
        // A protocol that has read no device: only the TCXO rule, whatever the bytes hold.
        const bytes = c.bytes;
        bytes[218]! |= 0x10;
        bytes[232] = 0xff;
        bytes[233] = 0xff;
        const other = Configuration.fromBytes(lib, bytes, p.deviceIdentity!);
        const fresh = new LogAndStreamProtocol(lib);
        assert.equal(other.applyFirmwareRules(fresh), 1);
        const after = other.bytes;
        assert.deepEqual([after[218]! & 0x10, after[232], after[233]], [0, 0xff, 0xff]);
        fresh.close();
        assert.throws(() => other.applyFirmwareRules(fresh), /closed/);
        other.close();
        c.close();
        assert.throws(() => c.applyFirmwareRules(p), /closed/);
        p.close();
      },
    ],
    [
      "a host asks what a configuration's device does with bytes 232 and 233, its default names and whether the bytes were written (C ABI 45)",
      () => {
        const p = afterProbes(lib, traces["event_channel_probe_answered.trace"]!);
        const c = p.editConfiguration()!;
        const id = p.deviceIdentity!;
        assert.deepEqual(c.boardSupport, { recordsPresses: true, ttlInput: true });
        // A Shimmer3R with an SR48-6-0 board has neither input; a Shimmer3's board of that number has both.
        const onBoard = (hardwareVersion: number, bytes: Uint8Array) =>
          Configuration.fromBytes(lib, bytes, {
            ...id,
            hardwareVersion,
            expansionBoardId: 48,
            expansionBoardRevision: 6,
            expansionBoardSpecial: 0,
          });
        const sr48 = onBoard(10, c.bytes);
        assert.deepEqual(sr48.boardSupport, { recordsPresses: false, ttlInput: false });
        const shimmer3 = onBoard(3, c.bytes);
        assert.deepEqual(shimmer3.boardSupport, { recordsPresses: true, ttlInput: true });
        sr48.close();
        shimmer3.close();

        // Byte 232 as the firmware reads it, with Start Logging On Button Press (byte 217 bit 5).
        const none = {
          pressTogglesLogging: false,
          doublePress: false,
          recordsPresses: false,
          undockStartsLogging: false,
          loggingDisabled: false,
          buttonDisabled: false,
        };
        const cases: [number, boolean, Partial<typeof none>][] = [
          [0x00, false, { undockStartsLogging: true }], // legacy: Start Logging On Button Press decides
          [0x00, true, { pressTogglesLogging: true }],
          [0x01, false, { buttonDisabled: true }],
          [0x02, false, { pressTogglesLogging: true }],
          [0x0b, false, { pressTogglesLogging: true, doublePress: true, undockStartsLogging: true }],
          [0x05, false, { recordsPresses: true }],
          [0x12, false, { pressTogglesLogging: true, loggingDisabled: true }],
        ];
        for (const [raw, buttonStart, holds] of cases) {
          const bytes = c.bytes;
          bytes[232] = raw;
          bytes[217] = buttonStart ? bytes[217]! | 0x20 : bytes[217]! & ~0x20;
          const e = Configuration.fromBytes(lib, bytes, id);
          assert.equal(e.buttonLogModeBehaviour, null, "without the event channel");
          e.setEventChannel(true);
          assert.deepEqual(e.buttonLogModeBehaviour, { ...none, ...holds }, `0x${raw.toString(16)}, button start ${buttonStart}`);
          e.close();
        }

        // The sound level read back: bit 4 kept, cleared, or never asked.
        assert.equal(soundLevelSupportedByReadback(lib, 0x11, 0x11), true);
        assert.equal(soundLevelSupportedByReadback(lib, 0x11, 0x01), false);
        assert.equal(soundLevelSupportedByReadback(lib, 0x01, 0x11), null);
        assert.throws(() => soundLevelSupportedByReadback(lib, 256, 0), (e: unknown) => e instanceof RangeError);

        // The default names, from the bytes' MAC address, and what an empty name is set to.
        const mac = c.bytes.slice(224, 230);
        const hex = (b: number) => b.toString(16).toUpperCase().padStart(2, "0");
        const deviceName = `Shimmer_${hex(mac[4]!)}${hex(mac[5]!)}`;
        assert.equal(c.defaultText("device_name"), deviceName);
        assert.equal(c.defaultText("trial_name"), "DefaultTrial");
        assert.throws(() => c.defaultText("gsr_range"), (e: unknown) => e instanceof RangeError);
        c.setText("device_name", "");
        assert.equal(c.getText("device_name"), deviceName);

        // Blank bytes, as erased memory reads them; the device's own were written.
        assert.equal(c.blank, false);
        const erased = c.bytes;
        erased.fill(0xff, 0, 6);
        const blank = Configuration.fromBytes(lib, erased, id);
        assert.equal(blank.blank, true);
        blank.close();
        c.close();
        assert.throws(() => c.blank, /closed/);
        p.close();
      },
    ],
    [
      "a host reads and builds a calibration dump, its 21-byte records and each sensor's defaults with no device (C ABI 46)",
      () => {
        const identity = [1, 0, 0, 0, 1, 0, 0, 0, 1] as const;
        const kionix = calibrationRecord(lib, {
          offset: [2047, 2047, 2047],
          sensitivity: [83, 83, 83],
          alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1],
        });
        assert.deepEqual(
          Array.from(kionix),
          [7, 0xff, 7, 0xff, 7, 0xff, 0, 83, 0, 83, 0, 83, 0, 0x9c, 0, 0x9c, 0, 0, 0, 0, 0x9c],
        );

        // A two-record dump goes round unchanged.
        const version = { hardwareVersion: 10, firmwareIdentifier: 3, firmwareMajor: 1, firmwareMinor: 0, firmwareInternal: 22 };
        const records = [
          { sensorId: 0x0100, range: 0, time: new Uint8Array(8), bytes: kionix },
          { sensorId: 0x0200, range: 2, time: new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]), bytes: kionix },
        ];
        const dump = calibrationDumpBytes(lib, version, records);
        const parsed = parseCalibrationDump(lib, dump);
        assert.equal(parsed.statedLength, dump.length - 2);
        assert.deepEqual(parsed.version, version);
        assert.equal(parsed.records.length, 2);
        assert.deepEqual(
          parsed.records.map((r) => [r.sensorId, r.range, Array.from(r.time), Array.from(r.bytes)]),
          records.map((r) => [r.sensorId, r.range, Array.from(r.time), Array.from(r.bytes)]),
        );
        assert.deepEqual(Array.from(calibrationDumpBytes(lib, parsed.version, parsed.records)), Array.from(dump));
        const inside = parseCalibrationRecord(lib, parsed.records[1]!.bytes)!;
        assert.deepEqual(inside.offset, [2047, 2047, 2047]);
        assert.deepEqual(inside.sensitivity, [83, 83, 83]);
        // An all-zero dump holds no records; a record cut short is dropped.
        assert.equal(parseCalibrationDump(lib, new Uint8Array(64)).records.length, 0);
        assert.equal(parseCalibrationDump(lib, dump.subarray(0, dump.length - 5)).records.length, 1);
        // What a dump cannot hold.
        const bad = { sensorId: 37, range: 0, time: new Uint8Array(7), bytes: kionix };
        assert.throws(() => calibrationDumpBytes(lib, version, [bad]), (e: unknown) => e instanceof RangeError);
        assert.throws(
          () => calibrationDumpBytes(lib, { ...version, firmwareMinor: 256 }, []),
          (e: unknown) => e instanceof RangeError,
        );

        // The 21-byte record: big-endian, alignment in hundredths, a gyro's sensitivity over 100.
        const record = new Uint8Array([
          0x00, 0x64, 0x00, 0xc8, 0xff, 0xce, 0x03, 0xe8, 0x03, 0xe8, 0x03, 0xe8, 100, 0, 0, 0, 100, 0, 0, 0, 100,
        ]);
        assert.deepEqual(parseCalibrationRecord(lib, record), {
          offset: [100, 200, -50],
          sensitivity: [1000, 1000, 1000],
          alignment: [...identity],
        });
        const gyro = new Uint8Array([0, 0, 0, 0, 0, 0, 0x33, 0x2c, 0x33, 0x2c, 0x33, 0x2c, 100, 0, 0, 0, 100, 0, 0, 0, 100]);
        assert.deepEqual(parseCalibrationRecord(lib, gyro, 100)!.sensitivity, [131, 131, 131]);
        assert.equal(parseCalibrationRecord(lib, new Uint8Array(21).fill(0xff)), null);
        assert.equal(parseCalibrationRecord(lib, new Uint8Array(21)), null);
        assert.equal(parseCalibrationRecord(lib, new Uint8Array(20).fill(0x11)), null);
        assert.equal(parseCalibrationRecord(lib, record, 0), null, "a scale that is not a positive number");
        const roundTrip = calibrationRecord(lib, {
          offset: [2047, -5, 100],
          sensitivity: [83, 84, 85],
          alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1],
        });
        assert.deepEqual(parseCalibrationRecord(lib, roundTrip), {
          offset: [2047, -5, 100],
          sensitivity: [83, 84, 85],
          alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1],
        });
        const truncated = calibrationRecord(lib, { offset: [2.9, -2.9, 100.4], sensitivity: [1, 1, 1], alignment: [...identity] });
        assert.deepEqual(parseCalibrationRecord(lib, truncated)!.offset, [2, -2, 100], "offsets truncated toward zero");
        const scaled = calibrationRecord(lib, { offset: [0, 0, 0], sensitivity: [131, 65.5, 32.8], alignment: [...identity] }, 100);
        assert.deepEqual(parseCalibrationRecord(lib, scaled, 100)!.sensitivity, [131, 65.5, 32.8]);
        assert.throws(
          () => calibrationRecord(lib, { offset: [0, 0, 0], sensitivity: [1, 1, 1], alignment: [...identity] }, 0),
          (e: unknown) => e instanceof RangeError,
        );

        // Each sensor's defaults, by IMU, sensor ID and range.
        const s = (imu: Imu, id: number, r: number) => defaultCalibration(lib, imu, id, r)!.values.sensitivity;
        assert.deepEqual([0, 1, 2, 3].map((r) => s(Imu.SHIMMER3, 31, r)), [
          [1631, 1631, 1631],
          [815, 815, 815],
          [408, 408, 408],
          [135, 135, 135],
        ]);
        assert.deepEqual([0, 2, 3, 1].map((r) => s(Imu.SHIMMER3_NEW_IMU, 31, r)[0]), [1671, 836, 418, 209]);
        assert.deepEqual(s(Imu.SHIMMER3R, 37, 0), [1672, 1672, 1672]);
        assert.deepEqual(s(Imu.SHIMMER3R, 38, 5), [7, 7, 7]);
        assert.deepEqual(calibrationDefaults(lib, Imu.SHIMMER3R, 38), {
          unit: "deg/s",
          sensitivityScale: 100,
          ranges: [0, 1, 2, 3, 4, 5],
          defaultRange: 0,
        });
        assert.deepEqual([0, 1, 2, 3].map((r) => s(Imu.SHIMMER3R, 41, r)[0]), [6842, 3421, 2281, 1711]);
        assert.deepEqual(defaultCalibration(lib, Imu.SHIMMER3R, 40, 0)!.values.offset, [10, 10, 10]);
        // A Shimmer3's LSM303DLHC mag has no range 0: range 1's defaults.
        const mag = defaultCalibration(lib, Imu.SHIMMER3, 32, 0)!;
        assert.equal(mag.range, 1);
        assert.deepEqual(mag.values.sensitivity, [1100, 1100, 980]);
        assert.equal(mag.unit, "local_flux");
        assert.equal(calibrationDefaults(lib, Imu.SHIMMER3, 32)!.defaultRange, 1);
        assert.equal(defaultCalibration(lib, Imu.SHIMMER3R, 39, 0)!.unit, "m/(s^2)");
        // A sensor the IMU does not have.
        assert.equal(defaultCalibration(lib, Imu.SHIMMER3, 40, 0), null);
        assert.equal(calibrationDefaults(lib, Imu.SHIMMER3, 41), null);
      },
    ],
    [
      "the audio modes that keep raw audio record speech, whatever else the byte holds",
      () => {
        for (let value = 0; value <= 255; value++) {
          assert.equal(audioModeRecordsSpeech(lib, value), (value & 3) >= 2, `0x${value.toString(16)}`);
        }
        assert.throws(() => audioModeRecordsSpeech(lib, 256), (e: unknown) => e instanceof RangeError);
      },
    ],
    [
      "a host pairs the files written beside a data file, by kind and extension, and back",
      () => {
        assert.deepEqual(sdCompanionKinds(lib), [
          { name: "events", extensions: [] },
          { name: "audio", extensions: [".WAV", ".AFP"] },
        ]);
        // No link is needed: a protocol only holds the answer.
        const p = new LogAndStreamProtocol(lib);
        const file = "data/T_1/S-000/001";
        assert.equal(p.sdCompanionPath(file, 0), "events/T_1/S-000/001");
        assert.equal(p.sdCompanionPath(file, 0, null), "events/T_1/S-000/001");
        assert.equal(p.sdCompanionPath(file, 1, 0), "audio/T_1/S-000/001.WAV");
        assert.equal(p.sdCompanionPath(file, 1, 1), "audio/T_1/S-000/001.AFP");
        assert.equal(p.sdCompanionPath("data/T_1/S-000", 1), "audio/T_1/S-000");
        assert.equal(p.sdCompanionPath("data", 0), "events");
        // An extension the kind has not, a kind there is not, a path outside data/.
        const none = [
          p.sdCompanionPath(file, 0, 0),
          p.sdCompanionPath(file, 1, 2),
          p.sdCompanionPath(file, 1, -2),
          p.sdCompanionPath(file, 2),
          p.sdCompanionPath("events/T_1/S-000/001", 0),
          p.sdCompanionPath("other/T_1", 0),
          p.sdCompanionPath("", 0),
        ];
        assert.deepEqual(none, [null, null, null, null, null, null, null]);
        assert.equal(p.sdDataPathForCompanion("events/T_1/S-000/001"), file);
        assert.equal(p.sdDataPathForCompanion("audio/T_1/S-000/001.WAV"), file);
        assert.equal(p.sdDataPathForCompanion("AUDIO/T_1/S-000/001.afp"), file);
        assert.equal(p.sdDataPathForCompanion("audio/T_1/S-000"), "data/T_1/S-000");
        assert.deepEqual(
          [p.sdDataPathForCompanion(file), p.sdDataPathForCompanion("audiox/T_1"), p.sdDataPathForCompanion("")],
          [null, null, null],
        );
        p.close();
        assert.throws(() => p.sdCompanionPath(file, 0), /closed/);
        assert.throws(() => p.sdDataPathForCompanion(file), /closed/);
      },
    ],
    [
      "an SD header's button log mode and audio mode are its bytes 225 and 226, the second only a Shimmer3R's",
      () => {
        // A Shimmer3R's file, from firmware before either field (0xFF), and a Shimmer3's.
        const files: [string, number, number | null][] = [
          ["sd_shimmer3r_imu_gsr_bmp390.trace", 0xff, 0xff],
          ["sd_a_record_reordered_after_a_wrap.trace", 0, null],
        ];
        for (const [name, buttonLogMode, audioMode] of files) {
          const f = new SdDataFile(lib);
          assert.deepEqual([f.buttonLogMode, f.audioMode], [null, null], name);
          let header: Uint8Array | null = null;
          for (const line of traces[name]!.split("\n")) {
            const [kind, op, arg = ""] = line.split("\t");
            if (kind !== "call" || op !== "receive") continue;
            header ??= unhex(arg);
            f.receive(unhex(arg));
          }
          assert.deepEqual([f.buttonLogMode, f.audioMode], [buttonLogMode, audioMode], name);
          assert.equal(header![225], buttonLogMode, name);
          f.close();
          assert.throws(() => f.buttonLogMode, /closed/);
          assert.throws(() => f.audioMode, /closed/);
        }
        // A session's are its last accepted file's: here a Shimmer3's.
        const s = new SdSession(lib);
        assert.deepEqual([s.buttonLogMode, s.audioMode], [null, null]);
        for (const line of traces["sd_session_a_file_refused.trace"]!.split("\n")) {
          const [kind, op, arg = ""] = line.split("\t");
          if (kind !== "call") continue;
          if (op === "startfile") s.startFile(arg);
          else if (op === "receive") s.receive(unhex(arg));
          else if (op === "finishfile") s.finishFile();
          else if (op === "finish") s.finish();
        }
        assert.deepEqual([s.buttonLogMode, s.audioMode], [0, null]);
        s.close();
        assert.throws(() => s.buttonLogMode, /closed/);
        assert.throws(() => s.audioMode, /closed/);
      },
    ],
    [
      "a Shimmer3 whose low-noise accel calibration is the pre-2025 default is warned of, by a connection and by its SD file, and the record stays in force",
      () => {
        // The warning as the traces have it: its key, then its message.
        const line = traces["calibration_warning_stale_ln_accel_default.trace"]!
          .split("\n")
          .find((l) => l.startsWith("calibrationwarning\t"))!;
        const [, key, message] = line.split("\t");
        assert.equal(key, "stale_ln_accel_default");
        assert.match(message!, /offset 2253, sensitivity 92/);
        const stale = [{ key, message }];

        const fresh = new LogAndStreamProtocol(lib);
        assert.deepEqual(fresh.calibrationWarnings, [], "none before the handshake");
        fresh.close();
        const p = afterProbes(lib, traces["calibration_warning_stale_ln_accel_default.trace"]!);
        assert.deepEqual(p.calibrationWarnings, stale);
        assert.deepEqual(p.calibrationWarnings, stale, "found afresh, the same again");
        // Only warned of: the device's own record is the one in force.
        const ln = p.calibrations.find((c) => c.sensor === "accel_ln")!;
        assert.deepEqual([ln.inForce.offset, ln.inForce.sensitivity, ln.own], [[2253, 2253, 2253], [92, 92, 92], true]);
        p.close();
        assert.throws(() => p.calibrationWarnings, /closed/);

        // A device with calibrations of its own: nothing to warn of.
        const own = afterProbes(lib, traces["calibration_warning_none.trace"]!);
        assert.ok(own.calibrations.length > 0);
        assert.deepEqual(own.calibrationWarnings, []);
        own.close();

        // A Shimmer3's SD file with that record in its header: the same warning.
        const f = new SdDataFile(lib);
        assert.deepEqual(f.calibrationWarnings, [], "none before the header");
        for (const l of traces["sd_calibration_warning_stale_ln_accel_default.trace"]!.split("\n")) {
          const [kind, op, arg = ""] = l.split("\t");
          if (kind === "call" && op === "receive") f.receive(unhex(arg));
        }
        assert.deepEqual(f.calibrationWarnings, stale);
        f.close();
        assert.throws(() => f.calibrationWarnings, /closed/);
      },
    ],
    [
      "the files beside a data file are read into records by key, and one that does not read says why",
      () => {
        assert.deepEqual(FileRecords.parseEventFile(lib, new Uint8Array(0)), { refusal: "too short to be an event file", records: [] });
        assert.deepEqual(FileRecords.parseAudioWavHeader(lib, new Uint8Array(0)), {
          refusal: "an audio WAV's header is 512 bytes; got 0",
          records: [],
        });
        assert.deepEqual(FileRecords.parseAudioFingerprintFile(lib, new Uint8Array(4)), {
          refusal: "too short to be a fingerprint file",
          records: [],
        });
        // A header and one record, the file's last: record 0 and record 1.
        const file = new Uint8Array(64 + 16);
        file.set([0x53, 0x45, 0x56, 0x54, 0x01, 0x40, 0x10, 0x0a]);
        file[64] = 3;
        file[65] = 0x80;
        file[76] = 0xff;
        const r = FileRecords.parseEventFile(lib, file);
        assert.equal(r.refusal, null);
        assert.equal(r.records.length, 2);
        const [header, record] = r.records;
        assert.deepEqual(
          [header!["version"], header!["header_length"], header!["record_length"], header!["hardware_version"], header!["complete"]],
          [1, 64, 16, 10, 1],
        );
        assert.deepEqual(record, {
          kind: 3,
          flags: 0x80,
          seq: 0,
          ticks: 0,
          channel: 255,
          state: 0,
          dropped: 0,
          describe: "End of file",
        });
        assert.equal(Object.keys(record!)[7], "describe", "the fields in the file's order");
        // A WAV's whole length is a whole number of bytes.
        for (const bad of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY]) {
          assert.throws(() => FileRecords.parseAudioWavHeader(lib, file, bad), (e: unknown) => e instanceof RangeError);
        }
      },
    ],
    [
      "a Verisense session out of place fails, saying so, and its retries say what to do",
      () => {
        const s = new VerisenseSession(lib);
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
        const c = new VerisenseSession(lib);
        assert.deepEqual(c.connect(1000).writes, [{ bytes: unhex("130000"), withResponse: false }]);
        assert.equal(c.state, State.CONNECTING);
        c.close();
        const r = new VerisenseConnectRetry(lib);
        r.begin();
        assert.deepEqual(r.failed(VerisenseCause.TIMEOUT), { kind: "again", retry: 1, reason: "request-timeout" });
        assert.deepEqual(r.failed(null), { kind: "giveUp" });
        r.cancel();
        assert.deepEqual(r.failed(VerisenseCause.LINK_LOST), { kind: "cancelled" });
        r.close();
        assert.throws(() => new VerisenseConnectRetry(lib, -1), (e: unknown) => e instanceof RangeError);
      },
    ],
    [
      "a Verisense update refuses what it cannot take, the buttonless entry has no write size, and the attempts count",
      () => {
        const one = new Uint8Array(1);
        const range = (e: unknown): boolean => e instanceof RangeError;
        assert.throws(() => new VerisenseDfu(lib, { transport: { kind: "serial" }, init: one, image: one, pingId: 256 }), range);
        assert.throws(() => new VerisenseDfu(lib, { transport: { kind: "ble", writeSize: -1 }, init: one, image: one }), range);
        const d = new VerisenseDfu(lib, { transport: { kind: "ble", writeSize: 0 }, init: one, image: one });
        const [finished] = d.start(0);
        assert.equal(finished?.kind, "finished");
        assert.equal(d.nextDeadline, null);
        d.close();
        const b = VerisenseDfu.buttonlessEntry(lib);
        assert.equal(b.writeSize, 0);
        assert.deepEqual(b.cancel(0), []);
        const [write] = b.start(0);
        assert.deepEqual(write, { kind: "write", id: 1, channel: "buttonless", bytes: unhex("01") });
        b.close();
        assert.throws(() => b.start(0), /closed/);
        const a = new VerisenseDfuAttempts(lib, "transfer");
        assert.deepEqual([a.attempt, a.total], [1, 3]);
        assert.deepEqual(a.failed({ complete: false, cancelled: false, transient: true }), {
          attempt: 2,
          delayMs: 2000,
          status: "Reconnecting to bootloader (attempt 2 of 3)...",
        });
        assert.equal(a.failed({ complete: false, cancelled: false, transient: false }), null);
        a.close();
        const m = new VerisenseMessages(lib);
        assert.deepEqual(m.request(VerisenseRequest.WRITE_DFU_MODE), unhex("260000"));
        m.close();
        assert.equal(verisenseUsbDfuRefused(lib, 0x76), true);
        assert.equal(verisenseUsbDfuRefused(lib, 0x46), false);
      },
    ],
    [
      "a Verisense calibration blob reads back its bytes, and one the library refuses throws its reason",
      () => {
        const seed = seedVerisenseCalibration(lib, {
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
        const read = parseVerisenseCalibration(lib, seed.bytes);
        assert.deepEqual(read.bytes, seed.bytes);
        assert.deepEqual(read.imu(VerisenseCalibrationSensor.LSM6DSV_ACCEL, 0)?.bias, [0, 0, 0]);
        assert.equal(read.imu(VerisenseCalibrationSensor.LSM6DS3_ACCEL, 0), null);
        assert.equal(verisenseCalibrationCrc(lib, seed.bytes), verisenseCalibrationCrc(lib, read.bytes));
        assert.deepEqual(verisenseCalibrationSensors(lib, 68, 9), [37, 38, 39, 42]);
        assert.equal(verisenseFirmwareHasCalibration(lib, 2, 0, 3), false);
        assert.equal(verisenseFirmwareHasCalibration(lib, 2, 0, 4), true);
        assert.throws(() => parseVerisenseCalibration(lib, new Uint8Array(4)), /at least 12 bytes; this is 4/);
        seed.close();
        read.close();
        assert.throws(() => read.bytes, /closed/);
      },
    ],
    [
      "a Verisense's factory test report is read as a Shimmer's is",
      () => {
        const r = FactoryTestReport.parseVerisense(lib, "hello");
        assert.equal(r.fields["board"], "VERISENSE");
        assert.equal(r.fields["started"], 0);
        assert.equal(r.fields["unread"], "hello");
        assert.deepEqual([r.tests, r.failed], [[], []]);
      },
    ],
    [
      "a Verisense session's operations refuse a number out of its range, leaving the session as it was; out of place, they fail it",
      () => {
        const range = (e: unknown): boolean => e instanceof RangeError;
        const s = new VerisenseSession(lib);
        const debug: [number, number, number][] = [
          [VerisenseDebugCommand.LED_TEST, 256, 0],
          [VerisenseDebugCommand.IC_POWER_CONSUMPTION_TEST, 65536, 0],
          [VerisenseDebugCommand.IC_POWER_CONSUMPTION_TEST, 0, 65536],
          // The PPG LED test is a call of its own; the transfer loop, a request alone.
          [0x0e, 1, 0],
          [0x0b, 0, 0],
          [0x100 | VerisenseDebugCommand.SYSTEM_RESET, 0, 0],
        ];
        for (const [command, arg0, arg1] of debug) {
          assert.throws(() => s.debugCommand(command as VerisenseDebugCommand, arg0, arg1, 0), range, `0x${command.toString(16)}`);
        }
        for (const [major, minor, internal, suite] of [
          [256, 9, 0, 0],
          [68, 256, 0, 0],
          [68, 9, 65536, 0],
          [68, 9, 0, 256],
        ] as const) {
          assert.throws(() => s.runFactoryTestReport(major, minor, internal, suite, VERISENSE_REPORT_QUIET_MS, 0), range);
        }
        // Nothing happened: the session is as it was made.
        assert.deepEqual([s.state, s.nextDeadline], [State.DISCONNECTED, null]);
        // Before the bootstrap, an operation is out of place: the session fails.
        assert.deepEqual(s.readCalibration(0).events, [
          { type: "error", cause: VerisenseCause.REFUSED, message: "read_calibration() called in state Disconnected" },
          { type: "state", state: State.FAILED },
        ]);
        s.close();
        assert.throws(() => s.max86xxxLedTest(true, 0), /closed/);
        // The names the library gives each, as the traces write them.
        assert.equal(verisenseDebugCommandName(VerisenseDebugCommand.LED_TEST), "led_test");
        assert.equal(verisenseDebugCommandName(VerisenseDebugCommand.ERASE_SHORT_TERM_FLASH_1), "erase_short_term_flash_1");
        assert.equal(verisenseOperationName(VerisenseOperation.FACTORY_TEST_REPORT), "factory_test_report");
        assert.equal(verisensePpgLedTestFailureName(VerisensePpgLedTestFailure.PPG_COMMS), "ppg-comms");
        assert.deepEqual(
          [VERISENSE_PAYLOAD_CRC_CHECK_MOST, VERISENSE_REPORT_QUIET_MS, VERISENSE_REPORT_QUIET_MIN_MS],
          [4, 120000, 1000],
        );
      },
    ],
    [
      "a Verisense session's queries: the reply read as fields, the clock set, and what each refuses",
      () => {
        // C ABI 51. Every query is replayed from the traces.
        const range = (e: unknown): boolean => e instanceof RangeError;
        const s = new VerisenseSession(lib);
        for (const refused of [
          () => s.query(VerisenseQuery.SET_TIME, 0), // It takes a time.
          () => s.query(13 as VerisenseQuery, 0),
          () => s.query(-1 as VerisenseQuery, 0),
          () => s.setTime(1.5, 0),
          () => s.setTime(Number.NaN, 0),
          () => s.setTime(2 ** 53, 0),
        ]) {
          assert.throws(refused, range);
        }
        assert.deepEqual([s.state, s.nextDeadline], [State.DISCONNECTED, null]);
        // The clock trace's unit, through its bootstrap.
        const received = traces["verisense_session_clock_read_and_set.trace"]!
          .split("\n")
          .map((line) => line.split("\t"))
          .filter(([kind, op]) => kind === "call" && op === "receive");
        s.connect(1000);
        for (const [, , t, data] of received.slice(0, 2)) s.receive(unhex(data!), Number(t));
        assert.equal(s.state, State.READY);
        assert.deepEqual(s.query(VerisenseQuery.TIME, 1040).writes.map((w) => w.bytes), [unhex("150000")]);
        const [read] = s.receive(unhex("350700f888c801ae0700"), 1060).events;
        if (read?.type !== "queryResult") throw new Error(`the clock's read ended with ${read?.type}`);
        assert.deepEqual([read.query, read.complete], [VerisenseQuery.TIME, true]);
        const m = new VerisenseMessages(lib);
        const clock = m.parsePayload(VerisensePayloadKind.TIME, read.payload!);
        assert.deepEqual([clock.fields["minutes"], clock.fields["ticks"]], [29919480, 1966]);
        m.close();
        assert.deepEqual(s.setTime(1795172400000, 1080).writes.map((w) => w.bytes), [unhex("2507003489c801000000")]);
        assert.deepEqual(s.receive(unhex("450000"), 1100).events, [
          { type: "queryResult", query: VerisenseQuery.SET_TIME, complete: true, payload: null, message: "the clock set" },
        ]);
        const early = s.setTime(-1, 1120);
        assert.deepEqual([early.writes.length, early.events.length, s.state], [0, 1, State.READY]);
        s.close();
        assert.deepEqual(Object.values(VerisenseQuery).map(verisenseQueryName), [
          "status",
          "status2",
          "time",
          "set_time",
          "ble_link_parameters",
          "ble_link_optimisation",
          "pending_events",
          "event_log",
          "record_buffer_details",
          "rwc_schedule",
          "flash_lookup_table",
          "production_config",
          "operational_config",
        ]);
        // Before the bootstrap a query is out of place: the session fails, as for any call.
        const fresh = new VerisenseSession(lib);
        assert.deepEqual(fresh.query(VerisenseQuery.STATUS2, 0).events, [
          { type: "error", cause: VerisenseCause.REFUSED, message: "query() called in state Disconnected" },
          { type: "state", state: State.FAILED },
        ]);
        fresh.close();
      },
    ],
    [
      "a Verisense's production configuration is built from its fields, and refused by the field that is not right",
      () => {
        // C ABI 53.
        const m = new VerisenseMessages(lib);
        const fields = {
          verisenseId: "E12345672F31",
          hardwareMajor: 68,
          hardwareMinor: 10,
          hardwareInternal: 1,
          firmwareMajor: 2,
          firmwareMinor: 2,
          firmwareInternal: 1,
        };
        const config = m.buildProductionConfig({
          ...fields,
          passkeyId: "01",
          passkey: "123456",
          advertisingNamePrefix: "Trial",
          dfuEnabled: false,
        });
        assert.equal(config.length, 56);
        assert.equal(new TextDecoder().decode(config.slice(15, 28)), "01123456Trial");
        assert.equal(config[55], 0);
        // What is not given is not set, and the DFU service is on.
        const plain = m.buildProductionConfig(fields);
        assert.deepEqual([...new Set(plain.slice(15, 55)), plain[55]], [0xff, 1]);
        const read = m.parsePayload(VerisensePayloadKind.PRODUCTION_CONFIG, config).fields;
        assert.deepEqual([read["verisense_id"], read["hardware_minor"]], ["E12345672F31", 10]);
        const why = (pattern: RegExp) => (e: unknown): boolean => e instanceof RangeError && pattern.test(e.message);
        assert.throws(() => m.buildProductionConfig({ ...fields, passkey: "12345" }), why(/the passkey is not six digits/));
        assert.throws(() => m.buildProductionConfig({ ...fields, hardwareMajor: 256 }), why(/a version out of its range/));
        assert.throws(() => m.buildProductionConfig({ ...fields, firmwareInternal: 65536 }), why(/a version out of its range/));
        m.close();
      },
    ],
    [
      "a Verisense session's operations for production and service: what each refuses, and what a result names",
      () => {
        // C ABI 53. Each operation is replayed from the traces.
        const range = (e: unknown): boolean => e instanceof RangeError;
        const s = new VerisenseSession(lib);
        for (const refused of [
          // The firmware has no code for 0x0A, 0x0C and 0x0D, and answers them as passed.
          ...[0, 0x0a, 0x0c, 0x0d, 0x100].map((test) => () => s.runHardwareTest(test as VerisenseHardwareTest, 68, 10, 1, 0)),
          () => s.runHardwareTest(VerisenseHardwareTest.PPG, 256, 10, 1, 0),
          () => s.runHardwareTest(VerisenseHardwareTest.PPG, 68, 10, 65536, 0),
          () => s.enterDfuMode(2 as VerisenseLink, 0),
          () => s.runThroughputTest(65536, 0),
          () => s.uploadHubFirmware(new Uint8Array(0), 2 as VerisenseLink, 0),
        ]) {
          assert.throws(refused, range);
        }
        assert.deepEqual([s.state, s.nextDeadline], [State.DISCONNECTED, null]);
        const received = traces["verisense_session_clock_read_and_set.trace"]!
          .split("\n")
          .map((line) => line.split("\t"))
          .filter(([kind, op]) => kind === "call" && op === "receive");
        s.connect(1000);
        for (const [, , t, data] of received.slice(0, 2)) s.receive(unhex(data!), Number(t));
        assert.equal(s.state, State.READY);
        // A test's result names it, and no debug command; a command's the other way about.
        const tested = s.runHardwareTest(VerisenseHardwareTest.EEPROM, 68, 10, 1, 1040);
        assert.equal(tested.writes.length, 1);
        const [result] = s.receive(unhex("480000"), 1060).events;
        if (result?.type !== "operationResult") throw new Error(`the test ended with ${result?.type}`);
        assert.deepEqual(
          [result.operation, result.test, result.command, result.complete],
          [VerisenseOperation.HARDWARE_TEST, VerisenseHardwareTest.EEPROM, null, true],
        );
        s.debugCommand(VerisenseDebugCommand.CLEAR_PENDING_EVENTS, 0, 0, 1080);
        const [cleared] = s.receive(unhex("490000"), 1100).events;
        if (cleared?.type !== "operationResult") throw new Error(`the command ended with ${cleared?.type}`);
        assert.deepEqual([cleared.test, cleared.command], [null, VerisenseDebugCommand.CLEAR_PENDING_EVENTS]);
        // Not sent, and nothing to stop: the session goes on.
        const long = s.runThroughputTest(VERISENSE_THROUGHPUT_MAX_DURATION_MS + 1, 1120);
        assert.deepEqual([long.writes.length, long.events.length], [0, 1]);
        const idle = s.stopFactoryTestReport(1140);
        assert.deepEqual([idle.writes.length, idle.events.length, s.state], [0, 0, State.READY]);
        s.close();
        assert.deepEqual(Object.values(VerisenseHardwareTest).map(verisenseHardwareTestName), [
          "short_term_flash_1",
          "short_term_flash_2",
          "long_term_flash",
          "eeprom",
          "accel1",
          "battery_voltage",
          "usb_power",
          "gyro_accel2",
          "ppg",
          "bioz",
          "all",
        ]);
      },
    ],
    [
      "the button mode's calls refuse a value that is not a byte and a logging that is not one, and offer the four choices",
      () => {
        const range = (e: unknown): boolean => e instanceof RangeError;
        assert.throws(() => splitButtonMode(lib, 256), range);
        assert.throws(() => withPressRecording(lib, 256, false), range);
        for (const logging of [-1, 4]) {
          assert.throws(() => joinButtonMode(lib, false, logging as ButtonLogging), range);
          assert.throws(() => canRecordPressesWith(lib, logging as ButtonLogging), range);
        }
        assert.deepEqual(
          buttonLoggingOptions(lib).map((o) => o.value),
          [ButtonLogging.AS_BEFORE, ButtonLogging.NONE, ButtonLogging.SINGLE_PRESS, ButtonLogging.DOUBLE_PRESS],
        );
        // Presses recorded with a double press, and not with a single press, which has no mode.
        assert.equal(joinButtonMode(lib, true, ButtonLogging.DOUBLE_PRESS), ButtonMode.DOUBLE_RECORDED);
        assert.equal(joinButtonMode(lib, true, ButtonLogging.SINGLE_PRESS), null);
        assert.deepEqual(splitButtonMode(lib, ButtonMode.RECORDED), { recordsPresses: true, logging: ButtonLogging.NONE });
      },
    ],
    [
      "a host's Verisense utilities throw the library's words where it refused, and a number out of its range is refused here",
      () => {
        const u = new VerisenseUtilities(lib);
        for (const call of [
          () => u.uploadBinaryFileName(0, 65536),
          () => u.calibrationFileName(0, 65536),
          () => u.firmwareVersionText(256, 0, 0),
          () => u.firmwareVersionText(0, 0, 65536),
          () => u.chargerStatusText(68, 9, 0, 256),
          () => u.chargerStatusText(68, 9, 65536, 2),
        ]) {
          assert.throws(call, /RangeError: .* out of range/);
        }
        assert.throws(() => u.pairingPin(""), /^RangeError: the ID "" is not a Verisense ID: at least 8 hex digits$/);
        // Each call stands alone: the refusal before is not this one's.
        assert.equal(u.pairingPin("2107150342A9"), "175169");
        assert.equal(u.nextAvailableDuplicateFileName("a.csv", ["a.csv"]), "a (2).csv");
        assert.equal(u.nextAvailableDuplicateFileName("a.csv", []), "a.csv");
        assert.throws(() => u.nextAvailableDuplicateFileName("a.csv", ["a\0b"]), (e: unknown) => e instanceof RangeError);
        assert.deepEqual(u.parseAdvertisedName("Verisense-01-2107150342A9"), {
          prefix: "Verisense",
          passkeyId: "01",
          uniqueId: "2107150342A9",
        });
        assert.deepEqual(
          [VerisenseUtilities.BINARY_FILES, VerisenseUtilities.CALIBRATION_PARAMETERS, VerisenseUtilities.SENSOR_CALIBRATION],
          ["BinaryFiles", "CalibrationParameters", "SensorCalibration"],
        );
      },
    ],
    [
      "an SD session's files are chosen by number, and a list the library refuses throws its reason",
      () => {
        assert.deepEqual(chooseSessionFiles(lib, ["1000", "999", "Calib.ini"]), ["999", "1000"]);
        assert.throws(() => chooseSessionFiles(lib, []), /no data file/);
        assert.throws(() => chooseSessionFiles(lib, ["000", "0"]), /file 0 is given twice/);
        assert.throws(() => chooseSessionFiles(lib, ["000", "notes"]), /"notes" is not a data file's name/);
      },
    ],
    [
      "an SD session's rate and channels are its headers', a refused file an ERROR event, and it closes",
      () => {
        const s = new SdSession(lib);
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
        const r = FactoryTestReport.parse(lib, utf8(unhex(line.split("\t")[3]!)));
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
        const empty = FactoryTestReport.parse(lib, "hello");
        assert.equal(empty.fields["started"], 0);
        assert.deepEqual([empty.tests, empty.failed], [[], []]);
      },
    ],
    [
      "streaming and logging together go from READY only: before it, either is refused unsent",
      () => {
        for (const call of ["startStreamingAndLogging", "stopStreamingAndLogging"] as const) {
          const p = new LogAndStreamProtocol(lib);
          p.connect(1000, 2000);
          const out = p[call](1010, 2010);
          const name = call === "startStreamingAndLogging" ? "start_streaming_and_logging" : "stop_streaming_and_logging";
          assert.ok(
            out.events.some((e) => e.type === EventType.DISCARDED && e.message === `${name}() not sent; called in state Connecting`),
            name,
          );
          assert.equal(p.state, State.CONNECTING);
          p.close();
        }
      },
    ],
    [
      "the last small commands go from READY only, and nothing is read or set before the handshake",
      () => {
        const calls: [string, (p: Protocol) => ReturnType<Protocol["toggleLed"]>][] = [
          ["set_crc_mode", (p) => p.setCrcMode(0, 1010, 2010)],
          ["update_calibration_dump", (p) => p.updateCalibrationDump(1010, 2010)],
          ["read_configuration", (p) => p.readConfiguration(1010, 2010)],
          ["set_real_time_clock_at", (p) => p.setRealTimeClockAt(1767225600000, 1010, 2010)],
          ["inquire", (p) => p.inquire(1010, 2010)],
          ["read_calibration_dump", (p) => p.readCalibrationDump(1010, 2010)],
          ["read_configuration_memory", (p) => p.readConfigurationMemory(0, 4, 1010, 2010)],
          ["write_configuration_memory", (p) => p.writeConfigurationMemory(0, new Uint8Array([1]), 1010, 2010)],
          ["read_expansion_board_memory", (p) => p.readExpansionBoardMemory(0, 4, 1010, 2010)],
          ["write_expansion_board_memory", (p) => p.writeExpansionBoardMemory(0, new Uint8Array([1]), 1010, 2010)],
        ];
        for (const [name, call] of calls) {
          const p = new LogAndStreamProtocol(lib);
          assert.deepEqual([p.crcMode, p.crcFailures, p.memoryRead, p.editOlderConfiguration()], [0, 0, null, null]);
          p.connect(1000, 2000);
          const out = call(p);
          assert.ok(out.events.some((e) => e.type === EventType.DISCARDED && e.message === `${name}() not sent; called in state Connecting`), name);
          assert.equal(p.state, State.CONNECTING);
          p.close();
        }
        const d = new DockProtocol(lib);
        assert.equal(d.clockSetTime, null);
        d.close();
      },
    ],
    [
      "the SR number's writes go from READY only and refuse a value that is not a byte, and the boards are offered per hardware",
      () => {
        const p = new LogAndStreamProtocol(lib);
        p.connect(1000, 2000);
        const out = p.writeExpansionBoard(47, 8, 1, 1010, 2010);
        assert.ok(
          out.events.some(
            (e) => e.type === EventType.DISCARDED && e.message === "write_expansion_board() not sent; called in state Connecting",
          ),
        );
        assert.equal(p.state, State.CONNECTING);
        p.close();
        const range = (e: unknown): boolean => e instanceof RangeError;
        const q = new LogAndStreamProtocol(lib);
        assert.throws(() => q.writeExpansionBoard(256, 8, 1, 1000, 2000), range);
        q.close();
        const d = new DockProtocol(lib);
        assert.throws(() => d.writeExpansionBoard(47, 8, -1, 1000, 2000), range);
        d.close();
        assert.deepEqual(
          srBoards(lib, 10).map((b) => b.id),
          [31, 38, 47, 48, 49],
        );
        assert.deepEqual(srBoards(lib, 10)[2], { id: 47, name: "ECG/EMG/Resp", label: "ECG/EMG/Resp (SR47)" });
        assert.deepEqual(
          srBoards(lib, 3).map((b) => b.id),
          [8, 14, 31, 36, 37, 38, 44, 46, 47, 48, 49, 55],
        );
        assert.deepEqual(srBoards(lib, 0), srBoards(lib, 3));
      },
    ],
    [
      "a docked device's configuration, as the dock read it, is edited as a connected device's",
      () => {
        const d = new DockProtocol(lib);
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
        const p = new LogAndStreamProtocol(lib);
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
        const p = new LogAndStreamProtocol(lib);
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
        const p = new LogAndStreamProtocol(lib);
        p.close();
        p.close();
        assert.throws(() => p.tick(), /closed/);
        assert.throws(() => p.state, /closed/);
        const f = new SdDataFile(lib);
        f.close();
        f.close();
        assert.throws(() => f.receive(new Uint8Array(4)), /closed/);
      },
    ],
    [
      "protocols made from one module are independent",
      () => {
        const a = new LogAndStreamProtocol(lib);
        const b = new LogAndStreamProtocol(lib);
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
        const p = new LogAndStreamProtocol(lib);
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
        // As tests/ffi/abi.rs has them: an IF820's banner, and an RN4678's, which is not offered
        // one.
        const banner = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0103, hardware=0x00";
        const rn = "RN4678 V1.23";
        assert.equal(if820UpdateAvailable(lib, banner, "1.4.18.18"), true);
        assert.equal(if820UpdateAvailable(lib, rn, "1.4.18.18"), false);
        const p = new LogAndStreamProtocol(lib);
        assert.equal(p.if820ModuleVersion(banner), "1.4.16.16");
        assert.equal(p.if820ModuleVersion(rn), null);
        p.close();
      },
    ],
    [
      "an image is checked against its CRC, and why a module may not be updated is a code",
      () => {
        // C ABI 47. The CRC-32 the update's VERIFY carries, of the standard check string.
        assert.equal(if820Crc32(lib, Uint8Array.from("123456789", (c) => c.charCodeAt(0))), 0xcbf43926);
        assert.equal(if820Crc32(lib, new Uint8Array(0)), 0);
        const before = new LogAndStreamProtocol(lib);
        assert.equal(before.if820UnsupportedReason(), If820Unsupported.UNKNOWN, "before the handshake");
        before.close();
        for (const [name, reason] of [
          ["if820_shimmer3r_v1_01_022.trace", If820Unsupported.NONE],
          ["if820_refused_on_shimmer3.trace", If820Unsupported.NOT_SHIMMER3R],
          ["if820_refused_before_v1_01_022.trace", If820Unsupported.FIRMWARE_TOO_OLD],
        ] as const) {
          const p = afterProbes(lib, traces[name]!);
          assert.equal(p.if820UnsupportedReason(), reason, name);
          assert.equal(p.if820Unsupported() === null, reason === If820Unsupported.NONE, name);
          p.close();
        }
        assert.deepEqual(Object.values(If820Unsupported), [0, 1, 2, 3, 4, 5]);
      },
    ],
    [
      "a test build's image and the module's label",
      () => {
        // C ABI 48.
        const v16 = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1";
        const v18 = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50";
        const t254 = `${v18}, build=test_254`;
        const t249 = `${v18}, build=test_249`;
        const rn = "RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc";
        const p = new LogAndStreamProtocol(lib);
        assert.equal(p.bluetoothModuleLabel(t249), "IF820 v1.4.18.18 test_249");
        assert.equal(p.bluetoothModuleLabel(v16), "IF820 v1.4.16.16");
        assert.equal(p.bluetoothModuleLabel(rn), "RN4678 v1.23");
        assert.equal(p.bluetoothModuleLabel("RN4678 V1.24\r\n(c)Someone\0\0"), "RN4678 V1.24 (c)Someone");
        assert.equal(p.bluetoothModuleLabel(""), null);
        assert.equal(p.if820ModuleBuild(t249), "test_249");
        assert.equal(p.if820ModuleBuild(v18), null);
        assert.equal(p.if820UnsupportedReasonFor(true), If820Unsupported.UNKNOWN, "before the handshake");
        p.close();
        const d = new DockProtocol(lib);
        assert.equal(d.bluetoothModuleLabel(v18), "IF820 v1.4.18.18");
        assert.equal(d.bluetoothModuleLabel("\0\0\0"), null);
        d.close();

        const replaces = ["release", "test_254"];
        assert.equal(if820UpdateOffered(lib, v16, "1.4.18.18", "test_249", replaces), true, "older");
        assert.equal(if820UpdateOffered(lib, v18, "1.4.18.18", "test_249", replaces), true, "the public release");
        assert.equal(if820UpdateOffered(lib, t254, "1.4.18.18", "test_249", replaces), true, "test_254");
        assert.equal(if820UpdateOffered(lib, t249, "1.4.18.18", "test_249", replaces), false, "its own build");
        assert.equal(if820UpdateOffered(lib, v18, "1.4.18.18", "test_249"), false, "not listed");
        assert.equal(if820UpdateOffered(lib, rn, "1.4.18.18", "test_249", replaces), false, "another module");
        assert.equal(if820UpdateOffered(lib, t254, "1.4.18.18", null, ["test_254"]), true);
        assert.equal(if820UpdateInstalled(lib, t249, "1.4.18.18", "test_249"), true);
        assert.equal(if820UpdateInstalled(lib, t254, "1.4.18.18", "test_249"), false);
        assert.equal(if820UpdateInstalled(lib, v18, "1.4.18.18"), true);
        assert.equal(if820UpdateInstalled(lib, v16, "1.4.18.18"), false);

        // The recorded Shimmer3R is on v1.01.022: a public release's image, not a test build's.
        const s3r = afterProbes(lib, traces["if820_shimmer3r_v1_01_022.trace"]!);
        assert.equal(s3r.if820UnsupportedReasonFor(false), If820Unsupported.NONE);
        assert.equal(s3r.if820UnsupportedFor(false), null);
        assert.equal(s3r.if820UnsupportedReasonFor(true), If820Unsupported.BUILD_NOT_REPORTED);
        assert.equal(
          s3r.if820UnsupportedFor(true),
          "the module update needs LogAndStream v1.01.027 or later on the sensor, the first that names the module's test build",
        );
        s3r.close();
      },
    ],
    [
      "a name record says which platform wrote it",
      () => {
        // C ABI 47.
        const p = new LogAndStreamProtocol(lib);
        assert.equal(p.namesPlatform, null, "no record read");
        p.close();
        const d = new DockProtocol(lib);
        for (const line of traces["dock_connect_shimmer3r.trace"]!.split("\n")) {
          const [kind, op, m, w, arg = ""] = line.split("\t");
          if (kind !== "call") continue;
          if (op === "connect") d.connect(Number(m), Number(w));
          else if (op === "receive") d.receive(unhex(arg), Number(m), Number(w));
        }
        assert.equal(d.namesPlatform, null, "no record read");
        const record = d.buildNames({ btClassic: "Acme", ble: "Acme", usbProduct: "Acme", usbManufacturer: "Acme" })!;
        assert.equal(d.readNames(record), true);
        assert.equal(d.namesPlatform, NamePlatform.SHIMMER3R);
        // The flags' bits 1-2, read whether the record is valid or not: a Shimmer3's, its CRC now wrong.
        record[3] = NamePlatform.SHIMMER3 << 1;
        assert.equal(d.readNames(record), false);
        assert.equal(d.namesPlatform, NamePlatform.SHIMMER3);
        d.close();
        assert.deepEqual(Object.values(NamePlatform), [0, 1, 2, 3]);
      },
    ],
    [
      "a docked configuration is given the card's calibration file",
      () => {
        // C ABI 49. The recorded Shimmer3 in its dock: its configuration and no calibration dump.
        const d = new DockProtocol(lib);
        for (const line of traces["dock_connect_shimmer3.trace"]!.split("\n")) {
          const [kind, op, m, w, arg = ""] = line.split("\t");
          if (kind !== "call") continue;
          if (op === "connect") d.connect(Number(m), Number(w));
          else if (op === "receive") d.receive(unhex(arg), Number(m), Number(w));
        }
        // The card's file: the one the range change trace gives.
        const given = traces["dock_range_change_with_the_cards_calibration_file.trace"]!
          .split("\n")
          .map((line) => line.split("\t"))
          .find((f) => f[0] === "call" && f[1] === "hostcalibrations" && f[4] !== "-")!;
        const file = unhex(given[4]!);
        const c = d.editConfiguration()!;
        const before = c.bytes;
        assert.equal(c.calibrationDump(), null, "no file given");
        const [offset, sensitivity] = [[1, -2, 3], [14.5, 14.5, 14.5]];
        const alignment = [0, -1, 0, -1, 0, 0, 0, 0, -1];
        const gyro = 30; // the MPU9X50 gyro
        assert.throws(() => c.setCalibrationForRange(gyro, 99, offset, sensitivity, alignment, 0), /at range 99/);
        assert.throws(() => c.setCalibrationForRange(gyro, 0, offset, sensitivity, alignment, -1), /before 1970/);
        assert.throws(() => c.setCalibrationForRange(gyro, 0, offset, sensitivity, alignment.slice(1), 0), /not 3, 3 and 8/);
        assert.throws(() => c.setCalibrationForRange(gyro, -1, offset, sensitivity, alignment, 0), /at range -1/);
        assert.throws(() => c.setCalibrationForRange(gyro, 0, offset, sensitivity, alignment, 0.5), /whole milliseconds/);
        assert.deepEqual(c.bytes, before, "a refusal changes nothing");
        assert.equal(c.applyCalibrationDump(new Uint8Array(0)), 0);
        assert.equal(c.calibrationDump(), null, "nothing taken");

        const other = c.get("gyro_range") === 0 ? 1 : 0;
        c.setCalibrationForRange(gyro, other, offset, sensitivity, alignment, 1797000000000);
        assert.deepEqual(c.bytes, before, "a range not in use: no byte changes");
        const taken = c.applyCalibrationDump(file);
        assert.ok(taken >= 8, `${taken} records`);
        assert.deepEqual(c.bytes, before, "the file changes no byte");
        const written = c.calibrationDump()!;
        assert.deepEqual(Array.from(written.slice(2, 4)), [3, 0], "a Shimmer3's");
        c.set("gyro_range", other);
        assert.deepEqual(Array.from(c.bytes.slice(55, 61)), [0, 1, 0xff, 0xfe, 0, 3], "the typed offsets");
        c.close();
        d.close();
      },
    ],
    [
      "an SD data file reader's sampling rate is the header's, and NaN before it",
      () => {
        // The trace's INITIALISED: "Shimmer3 GSR+ (SR48-3-0), LogAndStream v1.01.005, 51.2 Hz, SD data file".
        const f = new SdDataFile(lib);
        assert.ok(Number.isNaN(f.samplingRate));
        for (const line of traces["sd_a_record_reordered_after_a_wrap.trace"]!.split("\n")) {
          const [kind, op, arg = ""] = line.split("\t");
          if (kind === "call" && op === "receive") f.receive(unhex(arg));
        }
        assert.equal(f.samplingRate, 51.2);
        f.close();
      },
    ],
    [
      "a reconnect on the library's default policy times its tries as DEFAULT_RECONNECT_POLICY says (C ABI 33)",
      () => {
        // The traces give a policy; this is reconnector_new's, and the same written out.
        const own = new Reconnector(lib, 500);
        const written = new Reconnector(lib, 500, { ...DEFAULT_RECONNECT_POLICY });
        try {
          for (const r of [own, written]) {
            assert.equal(r.nextDeadline, 1500);
            assert.deepEqual(r.tick(1500), [{ kind: "start", attempt: 1 }]);
            assert.equal(r.nextDeadline, 31500, "30 s for the try");
            assert.deepEqual(r.tick(31500), [{ kind: "abandon", attempt: 1, reason: "timeout" }]);
            assert.equal(r.nextDeadline, 36500, "5 s to unwind");
            assert.deepEqual(r.attemptFailed(1, 32000), [{ kind: "failed", attempt: 1, timedOut: true, nextDelayMs: 2000 }]);
          }
        } finally {
          own.close();
          written.close();
        }
        assert.equal(
          planStreamResume(lib, { streaming: true, sdLogging: true }, { streaming: false }),
          "startStreaming",
          "the log's state after unknown: no second log",
        );
      },
    ],
    [
      "the clock drift: the fit, each clock's step, the readings and their CSV rows (C ABI 50)",
      () => {
        const t0 = 1_750_000_000; // 2025-06-15T15:06:40Z
        const names = "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s";
        const drift = new ClockDriftMonitor(lib);
        const own = new ClockDriftMonitor(lib, { deviceStepS: 0.25, hostStepS: 0.125 });
        try {
          assert.equal(drift.ppm, null);
          assert.equal(drift.elapsedMinutes, 0);
          assert.deepEqual(drift.csvRows(), [names]);
          // A device 100 ppm fast, read every 300 s.
          for (let i = 0; i < 3; i++) {
            const since = i * 300;
            assert.deepEqual(drift.add(t0 + since, t0 + since + (100 / 1e6) * since, 40, since * 1000), {
              kind: ClockDriftEventKind.READING,
              stepS: 0,
            });
          }
          assert.ok(Math.abs(drift.ppm! - 100) < 0.0005, `${drift.ppm} ppm`);
          assert.equal(drift.elapsedMinutes, 10);
          assert.deepEqual(drift.readings[0], { hostS: t0, deviceS: t0, roundTripMs: 40, monotonicMs: 0, offsetS: 0 });
          assert.deepEqual(drift.csvRows({ transport: "ble", ppm_fit: 42.1, note: "  line1\r\nline2  " }).slice(0, 6), [
            "# transport: ble",
            "# ppm_fit: 42.1",
            "# note: line1 line2",
            names,
            "2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000",
            "2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000",
          ]);
          // The device's clock steps 2.5 s; then this host's is set back 1.4 s, and the series
          // starts again.
          const last = drift.readings[2]!;
          let event = drift.add(last.hostS + 300, last.deviceS + 302.5, 40, last.monotonicMs + 300_000);
          assert.equal(event.kind, ClockDriftEventKind.DEVICE_STEP);
          assert.ok(Math.abs(event.stepS - 2.5) < 1e-6, `${event.stepS} s`);
          assert.equal(drift.readings.length, 4);
          event = drift.add(last.hostS + 600 - 1.4, last.deviceS + 602.5, 40, last.monotonicMs + 600_000);
          assert.equal(event.kind, ClockDriftEventKind.HOST_STEP);
          assert.ok(Math.abs(event.stepS + 1.4) < 1e-6, `${event.stepS} s`);
          assert.deepEqual([drift.deviceSteps, drift.hostSteps, drift.readings.length], [1, 1, 1]);
          drift.rebaseline();
          assert.deepEqual([drift.deviceSteps, drift.hostSteps, drift.readings.length], [1, 1, 0]);
          drift.reset();
          assert.deepEqual([drift.deviceSteps, drift.hostSteps], [0, 0]);

          // A host's own thresholds: half a second is a step of the device's clock.
          own.add(1024, 1024, 40, 0);
          assert.equal(own.add(1088, 1088.5, 40, 64_000).kind, ClockDriftEventKind.DEVICE_STEP);
          assert.throws(() => new ClockDriftMonitor(lib, { deviceStepS: 0.25 }), /both thresholds/);
        } finally {
          drift.close();
          own.close();
        }
        assert.throws(() => drift.ppm, /closed/);
      },
    ],
  ];
}
