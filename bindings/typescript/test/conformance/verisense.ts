/**
 * Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through
 * the TypeScript binding, on whatever engine `lib` has: each call made through VerisenseMessages,
 * VerisenseOperationalConfig, VerisenseDataStream, VerisenseCalibration, the library's file
 * reading or a host's VerisenseUtilities, and what it gave
 * written back in the vectors' form, must be the file's lines exactly. Numbers are compared as their
 * IEEE bits. The Node tests (test/verisenseVectors.test.ts) run it on the WebAssembly core, and the
 * React Native example app on the native one.
 */

import { type HostCore } from "../../src/index.ts";
import {
  VerisenseDataStream,
  VerisenseMessages,
  VerisenseOperationalConfig,
  VerisensePayloadKind,
  VerisenseRequest,
  VerisenseUtilities,
  parseVerisenseCalibration,
  readVerisenseFile,
  recoverVerisenseRtc,
  seedVerisenseCalibration,
  verisenseCalibrationCrc,
  verisenseCalibrationSensors,
  verisenseFirmwareHasCalibration,
  verisenseUsbDfuRefused,
  type VerisenseCalibration,
  type VerisenseDataBlock,
  type VerisenseDataFile,
  type VerisenseFields,
} from "../../src/verisense.ts";
import { bits, expectedAfter, fileLines as textLines, hex, unhex, type Equal } from "./common.ts";

const HEADER = "shimmer-host-core-verisense-vectors\t1";

const refused = (e: unknown): string => {
  if (e instanceof RangeError) return `refused\t${e.message}`;
  throw e;
};

/** A request by the name the vectors give it, through the method a host would call. */
function request(m: VerisenseMessages, name: string, timeMs: number, data: Uint8Array): Uint8Array {
  switch (name) {
    case "write_time":
      return m.writeTime(timeMs);
    case "write_production_config":
      return m.writeProductionConfig(data);
    case "write_operational_config":
      return m.writeOperationalConfig(data);
    case "read_ble_link_parameters":
      return m.readBleLinkParameters(data.length ? data : null);
    case "write_ble_link_optimisation":
      return m.writeBleLinkOptimisation(data.length ? data : null);
    default:
      return m.request(VerisenseRequest[name.toUpperCase() as keyof typeof VerisenseRequest]);
  }
}

/** A record's fields in the vectors' form. */
function fieldLines(fields: VerisenseFields): string[] {
  return Object.entries(fields).map(([key, value]) =>
    typeof value === "string" ? `text\t${key}\t${value}` : `number\t${key}\t${bits(value)}`,
  );
}

/** Doubles in the vectors' form, separated by spaces. */
const allBits = (values: Iterable<number>): string => Array.from(values, bits).join(" ");

/** A block in the vectors' form: its fields, its channels, its times, its values channel by channel. */
function blockLines(b: VerisenseDataBlock): string[] {
  return [
    ...fieldLines(b.fields),
    ...b.channels.map((c) => `channel\t${c.name}\t${c.units}\t${c.hasRaw ? 1 : 0}`),
    `times\t${allBits(b.times)}`,
    `calibrated\t${allBits(b.calibrated.flatMap((values) => Array.from(values)))}`,
    `raw\t${allBits(b.raw.flatMap((values) => Array.from(values)))}`,
  ];
}

/** A file in the vectors' form: each payload's fields and blocks, then each problem's fields. */
function fileLines(i: number, f: VerisenseDataFile): string[] {
  const lines = [`file\t${i}`];
  f.payloads.forEach((p, n) => {
    lines.push(`payload\t${n}`, ...fieldLines(p.fields));
    p.blocks.forEach((b, k) => lines.push(`block\t${k}`, ...blockLines(b)));
  });
  f.problems.forEach((p, k) => lines.push(`problem\t${k}`, ...fieldLines(p)));
  return lines;
}

/** A change's outcome in the vectors' form: ok and its notes, or why it was refused; the bytes. */
function changed(c: VerisenseOperationalConfig, change: () => string[]): string[] {
  let lines: string[];
  try {
    lines = ["ok", ...change().map((n) => `note\t${n}`)];
  } catch (e) {
    lines = [refused(e)];
  }
  return [...lines, `bytes\t${hex(c.bytes)}`];
}

/** A blob in the vectors' form: its bytes, its header's values, then each block's values and data. */
function calibrationLines(c: VerisenseCalibration): string[] {
  const h = c.header;
  const header = [
    h.formatVersion,
    h.hardwareMajor,
    h.hardwareMinor,
    h.firmwareMajor,
    h.firmwareMinor,
    h.firmwareInternal,
    h.reserved,
  ];
  return [
    `bytes\t${hex(c.bytes)}`,
    `header\t${allBits(header)}`,
    ...c.blocks.map((b, i) => `block\t${i}\t${allBits([b.sensorId, b.range, b.quality, b.timeS])}\t${hex(b.data)}`),
  ];
}

/** One file's objects: the messages for the whole file, a configuration from each config call to the
 * next, a stream from each stream call, the files read since each files call, and a calibration
 * blob from each calibration call (the one the files read with, a copy of it). */
class Replay {
  private readonly lib: HostCore;
  readonly m: VerisenseMessages;
  c: VerisenseOperationalConfig | null = null;
  stream: VerisenseDataStream | null = null;
  files: Uint8Array[] = [];
  /** The calibration call's: none until a parse or seed. */
  calibration: VerisenseCalibration | null = null;
  filesCalibration: VerisenseCalibration | null = null;

  constructor(lib: HostCore) {
    this.lib = lib;
    this.m = new VerisenseMessages(lib);
  }

  close(): void {
    this.m.close();
    this.c?.close();
    this.stream?.close();
    this.calibration?.close();
    this.filesCalibration?.close();
  }

  call(call: string[]): string[] {
    const m = this.m;
    const [, op, a = "", b = "", c3 = ""] = call;
    switch (op) {
      case "request":
        try {
          return [`request\t${hex(request(m, a, Number(b), unhex(c3)))}`];
        } catch (e) {
          return [refused(e)];
        }
      case "receive":
        return m
          .receive(unhex(a))
          .map((r) =>
            r.type === "message" ? `message\t${r.header.toString(16).padStart(2, "0")}\t${hex(r.payload)}` : `dropped\t${r.dropped}`,
          );
      case "reset":
        m.reset();
        return [];
      case "payload": {
        let p;
        try {
          p = m.parsePayload(VerisensePayloadKind[a.toUpperCase() as keyof typeof VerisensePayloadKind], unhex(b));
        } catch (e) {
          return [refused(e)];
        }
        const lines: string[] = [];
        [p.fields, ...p.entries].forEach((record, i) => {
          lines.push(`record\t${i}`);
          for (const [key, value] of Object.entries(record)) {
            lines.push(typeof value === "string" ? `text\t${key}\t${value}` : `number\t${key}\t${bits(value)}`);
          }
        });
        return lines;
      }
      case "crccheck":
        return [`crccheck\t${m.crcCheck(unhex(a)) ? 1 : 0}`];
      case "config": {
        this.c?.close();
        this.c = null;
        const [hardwareMajor, hardwareMinor, firmwareMajor, firmwareMinor, firmwareInternal] = call
          .slice(2, 7)
          .map(Number) as [number, number, number, number, number];
        try {
          this.c = VerisenseOperationalConfig.fromBytes(this.lib, unhex(call[7] ?? ""), {
            hardwareMajor,
            hardwareMinor,
            firmwareMajor,
            firmwareMinor,
            firmwareInternal,
          });
        } catch (e) {
          if (e instanceof RangeError) return ["config\tnone"];
          throw e;
        }
        const c = this.c;
        const lines = [`bytes\t${hex(c.bytes)}`];
        for (const s of c.settings) {
          lines.push(`setting\t${s.key}\t${s.label}\t${c.get(s.key)}`);
          for (const o of s.options) lines.push(`option\t${o.value}\t${o.label}`);
        }
        for (const key of c.sensors) lines.push(`sensor\t${key}\t${c.sensorEnabled(key) ? 1 : 0}`);
        return lines;
      }
      case "set": {
        const c = this.c!;
        return changed(c, () => c.set(a, Number(b)));
      }
      case "get":
        try {
          return [`value\t${this.c!.get(a)}`];
        } catch (e) {
          return [refused(e)];
        }
      case "sensor": {
        const c = this.c!;
        return changed(c, () => c.setSensorEnabled(a, b === "1"));
      }
      case "ppgneedshub":
        return [`ppgneedshub\t${this.c!.ppgNeedsAlgorithmHub ? 1 : 0}`];
      case "hubissues": {
        const issues = this.c!.algorithmHubIssues();
        return [`issues\t${issues.length}`, ...issues.map((i) => `issue\t${i.key}\t${i.message}`)];
      }
      case "stream": {
        this.stream?.close();
        const [hardwareMajor, hardwareMinor, firmwareMajor, firmwareMinor, firmwareInternal] = call
          .slice(2, 7)
          .map(Number) as [number, number, number, number, number];
        const config = VerisenseOperationalConfig.fromBytes(this.lib, unhex(call[7] ?? ""), {
          hardwareMajor,
          hardwareMinor,
          firmwareMajor,
          firmwareMinor,
          firmwareInternal,
        });
        try {
          this.stream = new VerisenseDataStream(this.lib, config);
        } finally {
          config.close();
        }
        return [];
      }
      case "decode":
        try {
          return blockLines(this.stream!.decode(unhex(a)));
        } catch (e) {
          return [refused(e)];
        }
      case "files":
        this.files = [];
        this.filesCalibration?.close();
        this.filesCalibration = null;
        return [];
      case "read": {
        this.files.push(unhex(a));
        const file = readVerisenseFile(this.lib, this.files[this.files.length - 1]!, this.filesCalibration);
        return fileLines(this.files.length - 1, file);
      }
      case "recover":
        return recoverVerisenseRtc(this.lib, this.files, this.filesCalibration).flatMap((f, i) => fileLines(i, f));
      case "usbdfurefused":
        return [`usbdfurefused\t${verisenseUsbDfuRefused(this.lib, parseInt(a, 16)) ? 1 : 0}`];
      case "calibration":
        this.calibration?.close();
        this.calibration = null;
        return [];
      case "parsecalibration":
        this.calibration?.close();
        this.calibration = null;
        try {
          this.calibration = parseVerisenseCalibration(this.lib, unhex(a));
        } catch (e) {
          return [refused(e)];
        }
        return calibrationLines(this.calibration);
      case "seed": {
        this.calibration?.close();
        const [hardwareMajor, hardwareMinor, firmwareMajor, firmwareMinor, firmwareInternal] = call
          .slice(2, 7)
          .map(Number) as [number, number, number, number, number];
        this.calibration = seedVerisenseCalibration(this.lib, {
          hardwareMajor,
          hardwareMinor,
          firmwareMajor,
          firmwareMinor,
          firmwareInternal,
        });
        return calibrationLines(this.calibration);
      }
      case "imu": {
        const imu = this.calibration?.imu(Number(a), Number(b)) ?? null;
        return [imu ? `imu\t${allBits([...imu.bias, ...imu.sensitivity, ...imu.alignment])}` : "imu\tnone"];
      }
      case "calibrationcrc":
        return [`crc\t${verisenseCalibrationCrc(this.lib, unhex(a))}`];
      case "calibrationsensors":
        return [["sensors", ...verisenseCalibrationSensors(this.lib, Number(a), Number(b))].join("\t")];
      case "hasblob":
        return [`hasblob\t${verisenseFirmwareHasCalibration(this.lib, Number(a), Number(b), Number(c3)) ? 1 : 0}`];
      case "streamcalibration":
        this.stream!.setCalibration(a === "1" ? this.calibration : null);
        return [];
      case "filescalibration":
        // The files take a copy: a later parse does not reach them.
        this.filesCalibration?.close();
        this.filesCalibration =
          a === "1" && this.calibration ? parseVerisenseCalibration(this.lib, this.calibration.bytes) : null;
        return [];
      default:
        return this.utility(call);
    }
  }

  /** A host's utilities (C ABI 23), each one line: what it gave, or why the library refused. */
  utility(call: string[]): string[] {
    const u = new VerisenseUtilities(this.lib);
    const [, op, a = "", b = "", c3 = ""] = call;
    const n = (k: number): number => Number(call[k]);
    const given = (what: string, f: () => string): string => {
      try {
        return `${what}\t${f()}`;
      } catch (e) {
        return refused(e);
      }
    };
    switch (op) {
      case "pairingpin":
        return [given("pin", () => u.pairingPin(a))];
      case "defaultpasskey":
        return [`passkey\t${u.defaultPasskeyForId(a) ?? "none"}`];
      case "parsename": {
        const name = u.parseAdvertisedName(a);
        return [name ? `name\t${name.prefix}\t${name.passkeyId}\t${name.uniqueId}` : "name\tnone"];
      }
      case "buildname":
        return [`name\t${u.buildAdvertisedName(a, b, c3) ?? "none"}`];
      case "macid":
        return [`macid\t${u.macIdFromName(a) ?? "none"}`];
      case "filetag":
        return [`filetag\t${u.deviceFileTag(a)}`];
      case "binaryfilename":
        return [given("filename", () => u.uploadBinaryFileName(n(2), n(3)))];
      case "calibrationfilename":
        return [given("filename", () => u.calibrationFileName(n(2), n(3)))];
      case "csvfilename":
        return [given("filename", () => u.parsedCsvFileName(n(2), b, n(4)))];
      case "folders":
        return [
          `folders\t${VerisenseUtilities.BINARY_FILES}\t${VerisenseUtilities.CALIBRATION_PARAMETERS}\t${VerisenseUtilities.SENSOR_CALIBRATION}`,
        ];
      case "sensorfolders":
        return [given("segments", () => u.sensorFolderSegments(a, b, c3).join("\t"))];
      case "duplicate":
        return [given("filename", () => u.applyDuplicateSuffix(a, n(3)))];
      case "nextavailable":
        return [given("filename", () => u.nextAvailableDuplicateFileName(a, call.slice(3)))];
      case "chargerstatus":
        return [`charger\t${u.chargerStatusText(n(2), n(3), n(4), n(5))}`];
      case "firmwaretext":
        return [given("firmware", () => u.firmwareVersionText(n(2), n(3), n(4)))];
      default:
        throw new Error(`unknown call ${op}`);
    }
  }
}

/** Replays one vector file's text; `equal` compares each call's output with the file's. */
export function replayVerisenseVectors(lib: HostCore, text: string, equal: Equal): void {
  const lines = textLines(text);
  equal([lines[0]!], [HEADER], "the header");
  const replay = new Replay(lib);
  try {
    for (let i = 1; i < lines.length; ) {
      const call = lines[i]!.split("\t");
      equal([call[0]!], ["call"], `line ${i + 1}`);
      const [expected, end] = expectedAfter(lines, i);
      equal(replay.call(call), expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    replay.close();
  }
}
