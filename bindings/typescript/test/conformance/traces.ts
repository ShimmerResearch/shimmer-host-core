/**
 * Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
 * TypeScript binding, on whatever engine `lib` has: each call made through LogAndStreamProtocol, or
 * for an SD trace through SdDataFile, for a module update's through If820Update, for a dock's
 * through DockProtocol, for a base's through SmartDockProtocol (and a DockProtocol on its Shimmer's
 * UART), for an SD session's through SdSession, for a factory report's through
 * `parseFactoryTestReport`, for a file records trace's through
 * `parseEventFile`, `parseAudioWavHeader` and `parseAudioFingerprintFile`, for a
 * button mode trace's through `splitButtonMode` and the rest of the button mode's
 * calls, for a Verisense session's through VerisenseSession (its operations among them), for a
 * Verisense DFU's through VerisenseDfu, or for a reconnect's through Reconnector and
 * `planStreamResume`, and what it produced written back in the trace's form, must be the trace's
 * lines exactly. Values are compared
 * as their IEEE bits. The Node tests (test/traces.test.ts) run it on the WebAssembly core, and the
 * React Native example app on the native one.
 */

import {
  EventType,
  FactoryTestReport,
  FileRecords,
  Reconnector,
  State,
  nameOf,
  type Event,
  type HostCore,
  type Output,
  type ReconnectAction,
} from "../../src/index.ts";
import { If820Update, type UpdateStep } from "../../src/if820.ts";
import type { RewrittenRange } from "../../src/logandstream/types.ts";
import {
  AudioStatus,
  AudioSupport,
  ButtonLogging,
  ButtonMode,
  Configuration,
  DeviceStatus,
  DockProtocol,
  DockResult,
  EventChannelStatus,
  EventRecord,
  EventStreamResult,
  Format,
  LogAndStreamProtocol,
  NamesResult,
  SdDataFile,
  SdDataFileError,
  SdResult,
  SdSession,
  buttonLoggingOptions,
  canRecordPressesWith,
  chooseSessionFiles,
  joinButtonMode,
  planStreamResume,
  splitButtonMode,
  withPressRecording,
  type Calibration,
  type CalibrationWarning,
  type Channel,
  type NameField,
  type StreamResume,
  type Timeline,
} from "../../src/logandstream.ts";
import {
  VerisenseConnectRetry,
  VerisenseDfu,
  VerisenseDfuAttempts,
  VerisenseSession,
  verisenseDebugCommandName,
  verisenseOperationName,
  verisensePpgLedTestFailureName,
  verisenseQueryName,
  type VerisenseDebugCommand,
  type VerisenseDfuStep,
  type VerisenseHardwareTest,
  type VerisenseLink,
  type VerisenseQuery,
  type VerisenseSessionOutput,
} from "../../src/verisense.ts";
import { ActiveSlot, SmartDockProtocol, SmartDockResult } from "../../src/smartdock.ts";
import {
  NodeData,
  NodeProtocol,
  NodeResult,
  NodeStatus,
  NodeStorageFile,
  NodeStorageProgress,
  NodeStorageSession,
  RadioFrame,
  SpanProtocol,
  SpanResult,
  SpanSettings,
  type NodeLed,
  type NodeStorageErase,
  type NodeStorageFormat,
  type SpanTest,
} from "../../src/neurolynq.ts";
import { bits, expectedAfter, fileLines, hex, unhex, utf8, type Equal } from "./common.ts";

const HEADER = "shimmer-host-core-trace\t1";
const SD_HEADER = "shimmer-host-core-sd-trace\t1";
const IF820_HEADER = "shimmer-host-core-if820-trace\t1";
const RECONNECT_HEADER = "shimmer-host-core-reconnect-trace\t1";
const DOCK_HEADER = "shimmer-host-core-dock-trace\t1";
const SMART_DOCK_HEADER = "shimmer-host-core-smart-dock-trace\t1";
/** A NeuroLynQ Span's (C ABI 41). */
const SPAN_HEADER = "shimmer-host-core-span-trace\t1";
const NODE_HEADER = "shimmer-host-core-node-trace\t1";
const SD_SESSION_HEADER = "shimmer-host-core-sd-session-trace\t1";
const FACTORY_REPORT_HEADER = "shimmer-host-core-factory-report-trace\t1";
const FILE_RECORDS_HEADER = "shimmer-host-core-file-records-trace\t1";
const BUTTON_MODE_HEADER = "shimmer-host-core-button-mode-trace\t1";
const VERISENSE_SESSION_HEADER = "shimmer-host-core-verisense-session-trace\t1";
const VERISENSE_DFU_HEADER = "shimmer-host-core-verisense-dfu-trace\t1";

function unknownCall(i: number, op: string | undefined): never {
  throw new Error(`line ${i + 1}: unknown call ${op}`);
}

const allBits = (values: Float64Array): string => Array.from(values, bits).join(" ");

/** A flag as the C ABI gives it: 1 or 0, or -1 where the binding has null. */
const flag = (value: boolean | null): number => (value === null ? -1 : value ? 1 : 0);

/** Events in the trace's form; INITIALISED is followed by the channel list. */
function eventLines(events: readonly Event[], channels: readonly Channel[]): string[] {
  const lines: string[] = [];
  for (const e of events) {
    switch (e.type) {
      case EventType.STATE_CHANGED:
        lines.push(`event\tstate\t${nameOf(State, e.state)}`);
        break;
      case EventType.INITIALISED:
        lines.push(`event\tinitialised\t${e.message}`);
        for (const c of channels) {
          lines.push(`channel\t${c.format === Format.CALIBRATED ? "CAL" : "UNCAL"}\t${c.units}\t${c.name}`);
        }
        break;
      case EventType.SAMPLE:
        lines.push(`event\tsample\t${hex(e.packet)}\t${allBits(e.values)}`);
        break;
      case EventType.DATA_RATE_PROGRESS:
        lines.push(`event\trateprogress\t${allBits(e.values)}`);
        break;
      case EventType.DATA_RATE_RESULT:
        lines.push(`event\trateresult\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.CONFIGURATION_RESULT:
        lines.push(`event\tconfigresult\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.BATTERY:
        lines.push(`event\tbattery\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.STATUS: {
        // From the typed status, so that its reading of the eleven values is checked too.
        const s = DeviceStatus.of(e);
        const values = [
          s.docked,
          s.sensing,
          s.rtcSet,
          s.sdLogging,
          s.streaming,
          s.sdPresent,
          s.sdError,
          s.redLedOn,
          s.usbPluggedIn,
          s.audioRecording,
          s.audioFault,
        ];
        lines.push(`event\tstatus\t${values.map((v) => bits(flag(v))).join(" ")}\t${e.message}`);
        break;
      }
      case EventType.REAL_TIME_CLOCK:
        lines.push(`event\tclock\t${allBits(e.values)}`);
        break;
      case EventType.LOGGING_RESULT:
        lines.push(`event\tloggingresult\t${allBits(e.values)}\t${e.message}`);
        break;
      case EventType.FACTORY_TEST_RESULT:
        lines.push(`event\tfactorytest\t${allBits(e.values)}\t${hex(new TextEncoder().encode(e.message))}`);
        break;
      case EventType.FACTORY_TEST_REPORT_TEXT:
        lines.push(`event\tfactorytestreporttext\t${hex(new TextEncoder().encode(e.message))}`);
        break;
      case EventType.COMMAND_RESULT:
        lines.push(`event\tcommandresult\t${allBits(e.values)}\t${e.message}`);
        break;
      // The event channel's and audio recording's, each from its typed fields.
      case EventType.EVENT_STREAM_RESULT: {
        const r = EventStreamResult.of(e);
        lines.push(`event\teventstream\t${[flag(r.complete), flag(r.enabled)].map(bits).join(" ")}\t${r.message}`);
        break;
      }
      case EventType.EVENT_RECORD: {
        const r = EventRecord.of(e);
        const values = [r.kind, r.flags, r.seq, r.ticks, r.channel, r.state, r.dropped];
        lines.push(`event\teventrecord\t${values.map(bits).join(" ")}\t${r.message}`);
        break;
      }
      case EventType.EVENT_CHANNEL_STATUS: {
        const s = EventChannelStatus.of(e);
        const values = [
          s.inputsEnabled,
          flag(s.streaming),
          flag(s.fileOpen),
          flag(s.fileError),
          flag(s.ttlArmed),
          flag(s.ttlThrottled),
          s.state,
          s.nextSeq,
          s.sessionDropped,
          s.linkLost,
        ];
        lines.push(`event\teventstatus\t${values.map(bits).join(" ")}\t${s.message}`);
        break;
      }
      case EventType.AUDIO_SUPPORT:
        lines.push(`event\taudiosupport\t${bits(flag(AudioSupport.of(e).supported))}\t${AudioSupport.of(e).message}`);
        break;
      case EventType.AUDIO_STATUS: {
        const s = AudioStatus.of(e);
        const values = [
          s.version,
          s.mode,
          s.state,
          s.fault,
          s.seconds,
          s.silenceSamples,
          s.escapeDrains,
          s.writeErrors,
          s.adfErrors,
          s.adfSaturation,
          s.fingerprintChunks,
          s.fingerprintChunksSkipped,
        ];
        lines.push(`event\taudiostatus\t${values.map(bits).join(" ")}\t${s.message}`);
        break;
      }
      case EventType.SD_RESULT: {
        // From the typed result, so that its reading of the values is checked too.
        const r = SdResult.of(e);
        const values = [r.complete ? 1 : 0, r.command, r.status ?? -1, ...r.figures];
        lines.push(`event\tsdresult\t${values.map(bits).join(" ")}\t${r.message}`);
        for (const entry of r.entries) {
          const v = [entry.directory ? 1 : 0, entry.nameTruncated ? 1 : 0, entry.size, entry.modifiedMs];
          lines.push(`sdentry\t${v.map(bits).join(" ")}\t${entry.name}`);
        }
        break;
      }
      case EventType.NAMES_RESULT: {
        const n = NamesResult.of(e);
        const values = [n.complete ? 1 : 0, n.command, n.valid === null ? -1 : n.valid ? 1 : 0];
        lines.push(`event\tnamesresult\t${values.map(bits).join(" ")}\t${n.message}`);
        break;
      }
      case EventType.SD_DATA:
        lines.push(`event\tsddata\t${bits(e.offset)}\t${hex(e.bytes)}`);
        break;
      case EventType.EXPANSION_BOARD_MEMORY:
        lines.push(`event\tmemory\t${bits(e.offset)}\t${hex(e.bytes)}`);
        break;
      case EventType.DOCK_RESULT:
        // From the typed result, so that its reading of the codes is checked too.
        lines.push(`event\tdockresult\t${bits(DockResult.of(e).request)} ${bits(DockResult.of(e).outcome)}\t${DockResult.of(e).message}`);
        break;
      // A base's, from the typed fields too.
      case EventType.OCCUPANCY:
        lines.push(`event\toccupancy\t${e.occupancy.map((held) => bits(held ? 1 : 0)).join(" ")}`);
        break;
      case EventType.ACTIVE_SLOT: {
        const a = ActiveSlot.of(e);
        lines.push(`event\tactiveslot\t${a === null ? `${bits(0)} ${bits(-1)}` : `${bits(a.slot)} ${bits(a.access)}`}`);
        break;
      }
      case EventType.SMARTDOCK_RESTARTED:
        lines.push("event\trestarted");
        break;
      case EventType.SMARTDOCK_RESULT: {
        // The trace format names it baseresult.
        const r = SmartDockResult.of(e);
        lines.push(`event\tbaseresult\t${bits(r.request)} ${bits(r.outcome)}\t${r.message}`);
        break;
      }
      // A Span's, from the typed fields too.
      case EventType.SPAN_SETTINGS: {
        const st = SpanSettings.of(e);
        lines.push(`event\tspansettings\t${[st.channel, st.group, st.address, st.windowTicks].map(bits).join(" ")}`);
        break;
      }
      case EventType.SPECTRUM:
        lines.push(`event\tspectrum\t${e.spectrum.map((v) => bits(v ?? Number.NaN)).join(" ")}`);
        break;
      case EventType.NODE_DATA: {
        const d = NodeData.of(e);
        const values = [...frameValues(RadioFrame.of(e)), d.gsrRange, d.gsrAdc, d.heartRate ?? -1];
        lines.push(`event\tnodedata\t${values.map(bits).join(" ")}\t${hex(RadioFrame.of(e).payload)}`);
        break;
      }
      case EventType.NODE_STATUS: {
        const st = NodeStatus.of(e);
        const values = [...frameValues(RadioFrame.of(e)), st.status, st.batteryAdc, st.charger, st.usedKib ?? -1];
        lines.push(`event\tnodestatus\t${values.map(bits).join(" ")}\t${hex(RadioFrame.of(e).payload)}`);
        break;
      }
      case EventType.RADIO_FRAME:
        lines.push(`event\tradioframe\t${frameValues(RadioFrame.of(e)).map(bits).join(" ")}\t${hex(RadioFrame.of(e).payload)}`);
        break;
      case EventType.POWER_ON_RESET:
        lines.push("event\tpoweronreset");
        break;
      case EventType.SPAN_RESULT:
        lines.push(`event\tspanresult\t${bits(SpanResult.of(e).request)} ${bits(SpanResult.of(e).outcome)}\t${SpanResult.of(e).message}`);
        break;
      case EventType.NODE_INFOMEM:
        lines.push(`event\tnodeinfomem\t${allBits(e.values)}\t${hex(e.bytes)}`);
        break;
      case EventType.NODE_RADIO_SETTINGS:
        lines.push(`event\tnoderadiosettings\t${allBits(e.values)}`);
        break;
      case EventType.NODE_RESULT:
        lines.push(`event\tnoderesult\t${bits(NodeResult.of(e).request)} ${bits(NodeResult.of(e).outcome)}\t${NodeResult.of(e).message}`);
        break;
      case EventType.NODE_STORAGE_INFO:
        lines.push(`event\tnodestorageinfo\t${allBits(e.values)}`);
        break;
      case EventType.NODE_STORAGE_SESSION:
        lines.push(`event\tnodestoragesession\t${allBits(e.values)}\t${NodeStorageSession.of(e).trialFolder}/${NodeStorageSession.of(e).sessionFolder}`);
        break;
      case EventType.NODE_STORAGE_FILES:
        lines.push(`event\tnodestoragefiles\t${[e.handle, ...NodeStorageFile.of(e).flatMap((f) => [f.file, f.size])].map(bits).join(" ")}`);
        break;
      case EventType.NODE_STORAGE_WINDOW:
        lines.push(`event\tnodestoragewindow\t${allBits(e.values)}\t${hex(e.bytes)}`);
        break;
      case EventType.NODE_STORAGE_PROGRESS: {
        const p = NodeStorageProgress.of(e);
        lines.push(`event\tnodestorageprogress\t${[p.handle, p.file, p.fileBytes, p.fileSize, p.bytes, p.total].map(bits).join(" ")}`);
        break;
      }
      case EventType.NODE_STORAGE_PLAN:
        lines.push(`event\tnodestorageplan\t${bits(e.files)} ${bits(e.bytes)}\t${e.message}`);
        break;
      case EventType.NODE_STORAGE_DATA:
        lines.push(`event\tnodestoragedata\t${bits(e.handle)} ${bits(e.file)}\t${hex(e.bytes)}`);
        break;
      case EventType.NODE_STORAGE_FILE:
        lines.push(`event\tnodestoragefile\t${[e.index, e.handle, e.file, e.bytes.length].map(bits).join(" ")}\t${e.path}\t${hex(e.bytes)}`);
        break;
      case EventType.ERROR:
        lines.push(`event\terror\t${e.message}`);
        break;
      case EventType.DISCARDED:
        lines.push(`event\tdiscarded\t${e.message}`);
        break;
      case EventType.LINK_LOST:
        lines.push(`event\tlinklost\t${e.message}`);
        break;
    }
  }
  return lines;
}

/** A call's output in the trace's form: writes, events, the next deadline. */
function traceLines(out: Output, p: LogAndStreamProtocol): string[] {
  const lines = out.writes.map((w) => `write\t${hex(w)}`);
  lines.push(...eventLines(out.events, p.channels));
  const deadline = p.nextDeadline;
  lines.push(deadline === null ? "deadline\tnone" : `deadline\t${deadline}`);
  return lines;
}

type Call = (p: LogAndStreamProtocol, mono: number, wall: number, arg: string, ...more: string[]) => Output;

/** A double from the 16 hex digits of its IEEE bits, as the trace writes it. */
const fromBits = (hexBits: string): number => new DataView(unhex(hexBits).buffer).getFloat64(0);

const CALLS: Record<string, Call> = {
  connect: (p, m, w) => p.connect(m, w),
  receive: (p, m, w, arg) => p.receive(unhex(arg), m, w),
  tick: (p, m, w) => p.tick(m, w),
  start: (p, m, w) => p.startStreaming(m, w),
  stop: (p, m, w) => p.stopStreaming(m, w),
  ratetest: (p, m, w, arg) => p.startDataRateTest(Number(arg), m, w),
  // The rate travels as its IEEE bits, big-endian.
  samplingrate: (p, m, w, arg) => p.setSamplingRate(fromBits(arg), m, w),
  writeconfig: (p, m, w, arg) => p.writeConfiguration(unhex(arg), m, w),
  writeexg: (p, m, w, arg) => p.writeExgRegisters(unhex(arg), m, w),
  writecalibdump: (p, m, w, arg) => p.writeCalibrationDump(unhex(arg), m, w),
  // The sensor ID, the range, then 15 values as their IEEE bits: offset, sensitivity, alignment.
  writecalibration: (p, m, w, sensorId, range = "", values = "") => {
    const v = values.split(" ").map(fromBits);
    return p.writeCalibration(Number(sensorId), Number(range), v.slice(0, 3), v.slice(3, 6), v.slice(6, 15), m, w);
  },
  readclock: (p, m, w) => p.readRealTimeClock(m, w),
  setclock: (p, m, w) => p.setRealTimeClock(m, w),
  setclockat: (p, m, w, at) => p.setRealTimeClockAt(Number(at), m, w),
  autoclock: (p, _m, _w, on) => {
    p.setAutoClock(on === "1");
    return { writes: [], events: [] };
  },
  // The first command's wait (C ABI 40): it sends nothing, and the setting must then read back as
  // set.
  firststreamquiet: (p, _m, _w, on) => {
    p.setFirstStreamQuiet(on === "1");
    if (p.firstStreamQuiet !== (on === "1")) throw new Error(`firstStreamQuiet reads ${p.firstStreamQuiet} after firststreamquiet ${on}`);
    return { writes: [], events: [] };
  },
  // The streaming keep-alive (C ABI 39): it sends nothing, and the setting must then read back as set.
  streamkeepalive: (p, _m, _w, on) => {
    p.setStreamKeepAlive(on === "1");
    if (p.streamKeepAlive !== (on === "1")) throw new Error(`streamKeepAlive reads ${p.streamKeepAlive} after streamkeepalive ${on}`);
    return { writes: [], events: [] };
  },
  // The keep-alive (C ABI 38): it sends nothing, and the setting must then read back as set.
  keepalive: (p, _m, _w, on) => {
    p.setKeepAlive(on === "1");
    if (p.keepAlive !== (on === "1")) throw new Error(`keepAlive reads ${p.keepAlive} after keepalive ${on}`);
    return { writes: [], events: [] };
  },
  // Whether a stream gets the RealTime channel (C ABI 32): it sends nothing, and the setting must
  // then read back as set.
  sensorclocktime: (p, _m, _w, on) => {
    const wanted = Number(on) !== 0;
    p.setSensorClockTime(wanted);
    if (p.sensorClockTime !== wanted) throw new Error(`sensorclocktime ${on}: the setting reads back as ${p.sensorClockTime}`);
    return { writes: [], events: [] };
  },
  handshakecrc: (p, _m, _w, mode) => {
    p.setHandshakeCrcMode(Number(mode));
    return { writes: [], events: [] };
  },
  inquire: (p, m, w) => p.inquire(m, w),
  readcalibdump: (p, m, w) => p.readCalibrationDump(m, w),
  startlogging: (p, m, w) => p.startLogging(m, w),
  stoplogging: (p, m, w) => p.stopLogging(m, w),
  startstreamingandlogging: (p, m, w) => p.startStreamingAndLogging(m, w),
  stopstreamingandlogging: (p, m, w) => p.stopStreamingAndLogging(m, w),
  factorytest: (p, m, w, arg) => p.startFactoryTest(Number(arg), m, w),
  readbtversion: (p, m, w) => p.readBluetoothModuleVersion(m, w),
  toggleled: (p, m, w) => p.toggleLed(m, w),
  updatesdlogconfig: (p, m, w) => p.updateSdLogConfig(m, w),
  crcmode: (p, m, w, mode) => p.setCrcMode(Number(mode), m, w),
  updatecalibdump: (p, m, w) => p.updateCalibrationDump(m, w),
  readconfig: (p, m, w) => p.readConfiguration(m, w),
  runsettings: (p, m, w, rate, sensors, gsr, power) =>
    p.writeRunningSettings(
      {
        rateHz: fromBits(rate),
        sensors: sensors === "-" ? undefined : unhex(sensors),
        gsrRange: Number(gsr),
        internalExpPower: Number(power) < 0 ? undefined : Number(power) === 1,
      },
      m,
      w,
    ),
  readinfomem: (p, m, w, offset, length = "") => p.readConfigurationMemory(Number(offset), Number(length), m, w),
  writeinfomem: (p, m, w, offset, data = "") => p.writeConfigurationMemory(Number(offset), unhex(data), m, w),
  readcardmem: (p, m, w, offset, length = "") => p.readExpansionBoardMemory(Number(offset), Number(length), m, w),
  writecardmem: (p, m, w, offset, data = "") => p.writeExpansionBoardMemory(Number(offset), unhex(data), m, w),
  configure: (p, m, w, data) => p.configure(unhex(data), m, w),
  writeboard: (p, m, w, id = "", rev = "", special = "") =>
    p.writeExpansionBoard(Number(id), Number(rev), Number(special), m, w),
  probeevents: (p, m, w) => p.probeEventChannel(m, w),
  eventstream: (p, m, w, enabled) => p.setEventStream(enabled === "1", m, w),
  readeventstatus: (p, m, w) => p.readEventChannelStatus(m, w),
  probeaudio: (p, m, w) => p.probeAudio(m, w),
  readaudiostatus: (p, m, w) => p.readAudioStatus(m, w),
  sdfreespace: (p, m, w) => p.sdFreeSpace(m, w),
  sdlist: (p, m, w, start, path = "") => p.sdListDirectory(path, Number(start), m, w),
  sdinfo: (p, m, w, path) => p.sdFileInfo(path, m, w),
  sddelete: (p, m, w, path) => p.sdDelete(path, m, w),
  sddownload: (p, m, w, offset, path = "") => p.sdDownload(path, Number(offset), m, w),
  sdabort: (p, m, w) => p.sdAbort(m, w),
  readnames: (p, m, w) => p.readNames(m, w),
  writenames: (p, m, w, btClassic, ble = "", usbProduct = "", usbManufacturer = "") =>
    p.writeNames({ btClassic, ble, usbProduct, usbManufacturer }, m, w),
  restorestocknames: (p, m, w) => p.restoreStockNames(m, w),
  rebootondisconnect: (p, m, w, arm) => p.setRebootOnDisconnect(arm === "1", m, w),
  // A query: its answer comes first, then the deadline.
  macaddress: () => ({ writes: [], events: [] }),
  rewrittenbytes: () => ({ writes: [], events: [] }),
  calibrations: () => ({ writes: [], events: [] }),
  calibrationwarnings: () => ({ writes: [], events: [] }),
  sdbackuppath: () => ({ writes: [], events: [] }),
  names: () => ({ writes: [], events: [] }),
  namecheck: () => ({ writes: [], events: [] }),
  if820unsupported: () => ({ writes: [], events: [] }),
  crc: () => ({ writes: [], events: [] }),
  memoryread: () => ({ writes: [], events: [] }),
  olderconfig: () => ({ writes: [], events: [] }),
  eventchannel: () => ({ writes: [], events: [] }),
  audio: () => ({ writes: [], events: [] }),
  firmwarerules: () => ({ writes: [], events: [] }),
  calibdump: () => ({ writes: [], events: [] }),
  inquiry: () => ({ writes: [], events: [] }),
  statusbytes: () => ({ writes: [], events: [] }),
  timeline: () => ({ writes: [], events: [] }),
  sensorunavailable: () => ({ writes: [], events: [] }),
  exgmodes: () => ({ writes: [], events: [] }),
  raterows: () => ({ writes: [], events: [] }),
  settinggate: () => ({ writes: [], events: [] }),
  readbattery: (p, m, w) => p.readBattery(m, w),
  readstatus: (p, m, w) => p.readStatus(m, w),
  linklost: (p, m, w, arg) => p.linkLost(arg, m, w),
};

/** A `firmwarerules` query's answer: a configuration of the trace's bytes for the connected device,
 * the firmware's checks made on it, and its bytes afterwards; none where the bytes make no
 * configuration. */
function firmwareRules(lib: HostCore, p: LogAndStreamProtocol, bytes: Uint8Array): string {
  const device = p.deviceIdentity;
  if (device === null) return "firmwarerules\tnone";
  let c;
  try {
    c = Configuration.fromBytes(lib, bytes, device);
  } catch (e) {
    if (!(e instanceof RangeError)) throw e;
    return "firmwarerules\tnone";
  }
  try {
    const changed = c.applyFirmwareRules(p);
    return `firmwarerules\t${changed}\t${hex(c.bytes)}`;
  } finally {
    c.close();
  }
}

/** A double as the 16 hex digits of its IEEE bits, as the trace writes it; `none` for NaN. */
const bitsOf = (v: number): string => {
  if (Number.isNaN(v)) return "none";
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, v);
  return view.getBigUint64(0).toString(16).padStart(16, "0");
};

/** The connected device's configuration with a trace's `edits` made, and the view `op` asks of it
 * (conformance/README.md): the answer line without its op. */
function configView(p: LogAndStreamProtocol, op: string, edits: string, key: string): string {
  const c = p.editConfiguration();
  if (c === null) throw new Error("a configuration after the handshake");
  try {
    if (edits !== "-") {
      for (const edit of edits.split(",")) {
        const [name = "", value = ""] = edit.split("=");
        if (name.startsWith("sensor:")) c.setSensorEnabled(name.slice(7), value !== "0");
        else if (name === "exgmode") c.setExgMode(Number(value));
        else if (name === "eventchannel") c.setEventChannel(value !== "0");
        else if (name === "audio") c.setAudio(value !== "0");
        else if (name === "sampling") c.setSamplingRate(Number(value));
        else c.set(name, Number(value));
      }
    }
    if (op === "sensorunavailable") return `${key}\t${c.sensorUnavailable(key) ?? "none"}`;
    if (op === "settinggate") return `${key}\t${c.settingGate(key) ?? "none"}`;
    if (op === "exgmodes") {
      const labels = c.exgModes.map((m) => m.label);
      return [c.exgMode, labels.length ? labels.join("|") : "none", hex(c.bytes)].join("\t");
    }
    const rows = c.rateRows.map((r) => `${r.sensor}:${bitsOf(r.hz)}:${r.covers ? 1 : 0}`);
    const problems = c.problems;
    return [rows.length ? rows.join(" ") : "none", problems.length ? problems.join("|") : "none"].join("\t");
  } finally {
    c.close();
  }
}

function replay(lib: HostCore, p: LogAndStreamProtocol, lines: string[], equal: Equal): void {
  equal([lines[0]!], [HEADER], "the header");
  for (let i = 1; i < lines.length; ) {
    const [kind, op, mono, wall, arg = "", ...more] = lines[i]!.split("\t");
    equal([kind!], ["call"], `line ${i + 1}`);
    const call = CALLS[op!];
    if (!call) throw new Error(`line ${i + 1}: unknown call ${op}`);
    // Times fit a double exactly: they are milliseconds.
    const out = call(p, Number(mono), Number(wall), arg, ...more);
    const [expected, end] = expectedAfter(lines, i);
    const got = op === "macaddress" ? [`macaddress\t${p.macAddress ?? "none"}`] : [];
    if (op === "rewrittenbytes") got.push(rewrittenBytesLine(p.configRewrittenRanges));
    if (op === "sdbackuppath") got.push(`sdbackuppath\t${p.sdBackupPath(more[0] ?? "", arg)}`);
    if (op === "if820unsupported") got.push(`if820unsupported\t${p.if820Unsupported() ?? "none"}`);
    if (op === "crc") got.push(`crc\t${p.crcMode}\t${p.crcFailures}`);
    if (op === "memoryread") {
      const r = p.memoryRead;
      got.push(r === null ? "memoryread\tnone" : `memoryread\t${r.command}\t${r.offset}\t${hex(r.bytes)}`);
    }
    if (op === "olderconfig") {
      const c = p.editOlderConfiguration();
      got.push(c === null ? "olderconfig\tnone" : `olderconfig\t${hex(c.bytes)}`);
      c?.close();
    }
    if (op === "calibdump") {
      const dump = p.calibrationDump;
      got.push(dump === null ? "calibdump\tnone" : `calibdump\t${hex(dump)}`);
    }
    if (op === "inquiry") {
      const reply = p.inquiryResponse;
      const ids = p.inquiryChannelIds;
      got.push(reply === null || ids === null ? "inquiry\tnone" : `inquiry\t${hex(reply)}\t${hex(Uint8Array.from(ids))}`);
    }
    if (op === "statusbytes") {
      const status = p.statusBytes;
      got.push(status === null ? "statusbytes\tnone" : `statusbytes\t${hex(status)}\t${p.statusPushed ? 1 : 0}`);
    }
    if (op === "eventchannel") got.push(`eventchannel\t${flag(p.eventChannel)}`);
    if (op === "audio") got.push(`audio\t${flag(p.audio)}`);
    if (op === "firmwarerules") got.push(firmwareRules(lib, p, unhex(arg)));
    if (["sensorunavailable", "exgmodes", "raterows", "settinggate"].includes(op!)) {
      got.push(`${op}\t${configView(p, op!, arg, more[0] ?? "")}`);
    }
    if (op === "names") {
      const r = p.names;
      got.push(r === null ? "names\tnone" : ["names", r.valid ? 1 : 0, r.btClassic, r.ble, r.usbProduct, r.usbManufacturer].join("\t"));
    }
    if (op === "namecheck") {
      const field = Number(arg) as NameField;
      const text = more[0] ?? "";
      got.push(["namecheck", p.nameLimit(field), p.nameProblem(field, text) ?? "none", p.namePreview(field, text), p.stockName(field)].join("\t"));
    }
    if (op === "calibrations") got.push(...calibrationLines(p.calibrations));
    if (op === "timeline") got.push(timelineLine(p.timeline));
    if (op === "calibrationwarnings") got.push(...calibrationWarningLines(p.calibrationWarnings));
    got.push(...traceLines(out, p));
    equal(got, expected, `the output of the call on line ${i + 1}`);
    i = end;
  }
}

/** A `timeline` query's answer (C ABI 32): timeline_values' 6 values (C ABI 37), as a trace writes
 * them. Null, not placed yet, is the C ABI's source 0, with NaN for the times and 0 wraps. */
function timelineLine(t: Timeline | null): string {
  const values =
    t === null
      ? [0, NaN, NaN, 0, NaN, NaN]
      : [t.source, t.firstSampleMs, t.uncertaintyMs, t.recoveredWraps, t.wrapMarginMs, t.skewMs];
  return `timeline\t${values.map(bits).join(" ")}`;
}

/** Calibration warnings as a trace writes them, a line each (C ABI 30). */
function calibrationWarningLines(warnings: readonly CalibrationWarning[]): string[] {
  return warnings.map((w) => `calibrationwarning\t${w.key}\t${w.message}`);
}

/** Calibrations as a trace writes them, a line each with the 33 values (C ABI 13). */
function calibrationLines(calibrations: readonly Calibration[]): string[] {
  return calibrations.map((c) => {
    const values = [
      ...c.inForce.offset,
      ...c.inForce.sensitivity,
      ...c.inForce.alignment,
      ...c.defaults.offset,
      ...c.defaults.sensitivity,
      ...c.defaults.alignment,
      c.own ? 1 : 0,
      c.source,
      c.calibratedAtMs,
    ];
    return ["calibration", c.sensorId, c.range, c.sensor, c.rangeLabel, values.map(bits).join(" ")].join("\t");
  });
}

/** A `rewrittenbytes` query's answer (C ABI 34): `start+length/mask` each, the mask in hex, or none. */
function rewrittenBytesLine(ranges: readonly RewrittenRange[]): string {
  const text = ranges.map((r) => `${r.start}+${r.length}/${r.mask.toString(16).padStart(2, "0")}`);
  return `rewrittenbytes\t${text.length === 0 ? "none" : text.join(" ")}`;
}

/** An SD trace through SdDataFile. An ERROR is thrown as SdDataFileError, and written back as the
 * trace's error line. A `calibrationwarnings` query answers with its lines alone. */
function replaySdDataFile(f: SdDataFile, lines: string[], equal: Equal): void {
  for (let i = 1; i < lines.length; ) {
    const [kind, op, arg = ""] = lines[i]!.split("\t");
    equal([kind!], ["call"], `line ${i + 1}`);
    if (op === "calibrationwarnings") {
      const [expected, end] = expectedAfter(lines, i);
      equal(calibrationWarningLines(f.calibrationWarnings), expected, `the output of the call on line ${i + 1}`);
      i = end;
      continue;
    }
    if (op !== "receive" && op !== "finish") unknownCall(i, op);
    let events: Event[];
    let error: string | null = null;
    try {
      events = op === "receive" ? f.receive(unhex(arg)) : f.finish();
    } catch (e) {
      if (!(e instanceof SdDataFileError)) throw e;
      events = e.eventsBefore;
      error = e.message;
    }
    const got = eventLines(events, f.channels);
    if (error !== null) got.push(`event\terror\t${error}`);
    got.push(`records\t${f.records}\t${f.droppedRecords}`);
    const [expected, end] = expectedAfter(lines, i);
    equal(got, expected, `the output of the call on line ${i + 1}`);
    i = end;
  }
}

/** An update's steps, as trace lines. */
function stepLines(steps: readonly UpdateStep[]): string[] {
  return steps.map((s) => {
    switch (s.kind) {
      case "open":
      case "reconnect":
        return `step\t${s.kind}\t${s.attempt}`;
      case "drop":
        return "step\tdrop";
      case "write":
        return `step\twrite\t${s.id}\t${s.toData ? 1 : 0}\t${hex(s.bytes)}`;
      case "progress":
        return `step\tprogress\t${s.sent}\t${s.total}`;
      case "status":
        return `step\tstatus\t${s.text}`;
      case "finished": {
        const r = s.result;
        const service = r.service === null ? -1 : r.service === "secure" ? 1 : 0;
        const values = [+r.complete, +r.cancelled, +r.transient, r.status ?? -1, r.bytes, r.crc32, r.chunk, service, r.durationMs];
        return `step\tfinished\t${values.join("\t")}\t${r.message}`;
      }
    }
  });
}

/** A module update's trace through If820Update. */
function replayIf820Update(lib: HostCore, lines: string[], equal: Equal): void {
  const [, image = "", chunk = "0"] = lines[1]!.split("\t");
  const u = new If820Update(lib, unhex(image), Number(chunk));
  try {
    for (let i = 2; i < lines.length; ) {
      const [kind, op, ...a] = lines[i]!.split("\t");
      equal([kind!], ["call"], `line ${i + 1}`);
      const n = (k: number): number => Number(a[k]);
      const steps =
        op === "start" ? u.start(n(0))
        : op === "opened" ? u.opened(n(0), n(1) === 1 ? "secure" : "plain", n(2))
        : op === "openfailed" ? u.openFailed(n(0), a[3] ?? "", n(1) === 1, n(2))
        : op === "written" ? u.written(n(0), n(1) === 1, n(2))
        : op === "status" ? u.status(n(0), n(1))
        : op === "linklost" ? u.linkLost(n(0))
        : op === "cancel" ? u.cancel(n(0))
        : op === "tick" ? u.tick(n(0))
        : unknownCall(i, op);
      const got = stepLines(steps);
      got.push(`deadline\t${u.nextDeadline ?? "none"}`);
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    u.close();
  }
}

/** A dock's call, from its trace line's fields after the times. */
type DockCall = (d: DockProtocol, mono: number, wall: number, args: string[]) => Output;

const DOCK_CALLS: Record<string, DockCall> = {
  connect: (d, m, w) => d.connect(m, w),
  receive: (d, m, w, a) => d.receive(unhex(a[0]!), m, w),
  tick: (d, m, w) => d.tick(m, w),
  linklost: (d, m, w, a) => d.linkLost(a[0] ?? "", m, w),
  readbattery: (d, m, w) => d.readBattery(m, w),
  readclock: (d, m, w) => d.readRealTimeClock(m, w),
  setclock: (d, m, w) => d.setRealTimeClock(m, w),
  readconfig: (d, m, w) => d.readConfiguration(m, w),
  // Whether a configuration write sets the clock first (C ABI 31): it sends nothing, and the
  // setting must then read back as set.
  clockwithconfig: (d, _m, _w, a) => {
    const on = Number(a[0]) !== 0;
    d.setClockWithConfiguration(on);
    if (d.clockWithConfiguration !== on) {
      throw new Error(`clockwithconfig ${a[0]}: the setting reads back as ${d.clockWithConfiguration}`);
    }
    return { writes: [], events: [] };
  },
  writeconfig: (d, m, w, a) => d.writeConfiguration(unhex(a[0]!), m, w),
  readmemory: (d, m, w, a) => d.readExpansionBoardMemory(Number(a[0]), Number(a[1]), m, w),
  writememory: (d, m, w, a) => d.writeExpansionBoardMemory(Number(a[0]), unhex(a[1]!), m, w),
  readbtversion: (d, m, w) => d.readBluetoothModuleVersion(m, w),
  factorytest: (d, m, w, a) => d.startFactoryTest(Number(a[0]), m, w),
  readclocksettime: (d, m, w) => d.readClockSetTime(m, w),
  writeboardid: (d, m, w, a) => d.writeExpansionBoardId(Number(a[0]), unhex(a[1]!), m, w),
  enterbootloader: (d, m, w, a) => d.enterBootloader(Number(a[0]), m, w),
  writeboard: (d, m, w, a) => d.writeExpansionBoard(Number(a[0]), Number(a[1]), Number(a[2]), m, w),
};

/** A dock query's answer, the trace's lines before the deadline. */
function dockAnswer(d: DockProtocol, op: string, args: string[]): string[] {
  switch (op) {
    case "identity": {
      const i = d.deviceIdentity;
      const device = i === null ? "none" : Object.values(i).join("\t");
      const config = d.configuration;
      return [`identity\t${d.macAddress ?? "none"}\t${device}`, `configuration\t${config.length ? hex(config) : "none"}`];
    }
    case "namesunsupported":
      return [`namesunsupported\t${d.namesUnsupported() ?? "none"}`];
    // C ABI 36: the docked device's calibrations, their warnings and the rewritten bytes.
    case "calibrations":
      return calibrationLines(d.calibrations);
    case "calibrationwarnings":
      return calibrationWarningLines(d.calibrationWarnings);
    case "rewrittenbytes":
      return [rewrittenBytesLine(d.configRewrittenRanges)];
    // C ABI 49: a configuration of the docked device given the card's calibration file, then edits.
    case "hostcalibrations":
      return [hostCalibrationsLine(d, args[0]!, args[1]!)];
    case "clocksettime": {
      const ms = d.clockSetTime;
      return [`clocksettime\t${ms === null ? "none" : bits(ms)}`];
    }
    case "readnames": {
      const valid = d.readNames(unhex(args[0]!));
      const n = d.names!;
      return [["names", valid ? 1 : 0, n.btClassic, n.ble, n.usbProduct, n.usbManufacturer, d.namesProblem ?? "none"].join("\t")];
    }
    case "buildnames": {
      const [btClassic = "", ble = "", usbProduct = "", usbManufacturer = ""] = args;
      const record = d.buildNames({ btClassic, ble, usbProduct, usbManufacturer });
      return [`record\t${record ? hex(record) : "none"}`];
    }
    case "namecheck": {
      const field = Number(args[0]) as NameField;
      const text = args[1] ?? "";
      return [["namecheck", d.nameLimit(field), d.nameProblem(field, text) ?? "none", d.namePreview(field, text), d.stockName(field)].join("\t")];
    }
    default:
      return [];
  }
}

/** A `hostcalibrations` query's answer (C ABI 49): a new configuration of the docked device,
 * given the file (`-` for none), then each edit in order (`key=n`, or
 * `calibration:<sensor>:<range>:<time ms>=<15 values joined by ;>`); the records taken, the bytes
 * and the dump to write back. */
function hostCalibrationsLine(d: DockProtocol, file: string, edits: string): string {
  const c = d.editConfiguration();
  if (c === null) throw new Error("hostcalibrations: a configuration once the dock has read it");
  try {
    const taken = c.applyCalibrationDump(file === "-" ? new Uint8Array(0) : unhex(file));
    for (const edit of edits.split(",").filter((e) => e !== "-")) {
      const [name = "", value = ""] = edit.split("=");
      if (name.startsWith("calibration:")) {
        const [sensor, range, time] = name.slice("calibration:".length).split(":");
        const v = value.split(";").map(Number);
        c.setCalibrationForRange(Number(sensor), Number(range), v.slice(0, 3), v.slice(3, 6), v.slice(6, 15), Number(time));
      } else {
        c.set(name, Number(value));
      }
    }
    const dump = c.calibrationDump();
    return `hostcalibrations\t${taken}\t${hex(c.bytes)}\t${dump === null ? "none" : hex(dump)}`;
  } finally {
    c.close();
  }
}

/** A dock trace through one DockProtocol. Its state at the end is the last the trace reported. */
function replayDock(lib: HostCore, lines: string[], equal: Equal): void {
  const d = new DockProtocol(lib);
  let last = "DISCONNECTED";
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op = "", mono = "", wall = "", ...args] = lines[i]!.split("\t");
      equal([kind!], ["call"], `line ${i + 1}`);
      const got = dockAnswer(d, op, args);
      const call = DOCK_CALLS[op];
      const out = call ? call(d, Number(mono), Number(wall), args) : { writes: [], events: [] };
      got.push(...out.writes.map((w) => `write\t${hex(w)}`), ...eventLines(out.events, []));
      const deadline = d.nextDeadline;
      got.push(deadline === null ? "deadline\tnone" : `deadline\t${deadline}`);
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      for (const line of expected) if (line.startsWith("event\tstate\t")) last = line.slice("event\tstate\t".length);
      i = end;
    }
    equal([nameOf(State, d.state)], [last], "the state at the end");
  } finally {
    d.close();
  }
}

/** A base's call, from its trace line's fields after the times. */
type SmartDockCall = (b: SmartDockProtocol, mono: number, wall: number, args: string[]) => Output;

const SMART_DOCK_CALLS: Record<string, SmartDockCall> = {
  connect: (b, m, w) => b.connect(m, w),
  receive: (b, m, w, a) => b.receive(unhex(a[0]!), m, w),
  tick: (b, m, w) => b.tick(m, w),
  linklost: (b, m, w, a) => b.linkLost(a[0] ?? "", m, w),
  readoccupancy: (b, m, w) => b.readOccupancy(m, w),
  readactiveslot: (b, m, w) => b.readActiveSlot(m, w),
  selectslot: (b, m, w, a) => b.selectSlot(Number(a[0]), Number(a[1]) as 0 | 1, m, w),
  disconnectall: (b, m, w) => b.disconnectAllSlots(m, w),
};

/** A base's query's answer, the trace's lines before the deadline. */
function smartDockAnswer(b: SmartDockProtocol, op: string): string[] {
  if (op !== "base") return [];
  const v = b.smartDockVersion;
  const version = v === null ? "none" : [v.hardware, v.firmwareIdentifier, v.major, v.minor, v.internal].join("\t");
  return [`base\t${version}\t${b.slotCount}`];
}

/** A smart dock trace through one SmartDockProtocol, and a DockProtocol for its Shimmer's UART: a
 * new one at each `uartconnect`, as a host makes one per slot. */
function replaySmartDock(lib: HostCore, lines: string[], equal: Equal): void {
  const b = new SmartDockProtocol(lib);
  let uart: DockProtocol | null = null;
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op = "", mono = "", wall = "", ...args] = lines[i]!.split("\t");
      equal([kind!], ["call"], `line ${i + 1}`);
      const got: string[] = [];
      let deadline: number | null;
      if (op.startsWith("uart")) {
        const dockOp = op.slice("uart".length);
        if (dockOp === "connect") {
          uart?.close();
          uart = new DockProtocol(lib);
        }
        const call = DOCK_CALLS[dockOp] ?? unknownCall(i, op);
        const out = call(uart!, Number(mono), Number(wall), args);
        got.push(...out.writes.map((w) => `write\t${hex(w)}`), ...eventLines(out.events, []));
        deadline = uart!.nextDeadline;
      } else {
        got.push(...smartDockAnswer(b, op));
        const call = SMART_DOCK_CALLS[op];
        if (!call && op !== "base") unknownCall(i, op);
        const out = call ? call(b, Number(mono), Number(wall), args) : { writes: [], events: [] };
        got.push(...out.writes.map((w) => `write\t${hex(w)}`), ...eventLines(out.events, []));
        deadline = b.nextDeadline;
      }
      got.push(deadline === null ? "deadline\tnone" : `deadline\t${deadline}`);
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    uart?.close();
    b.close();
  }
}

/** A radio frame's seven values, in a trace's order. */
function frameValues(f: RadioFrame): number[] {
  return [f.destination, f.source, f.am, f.rssiRaw, f.rssiDbm, f.monotonicMs, f.wallMs];
}

/** A Span's call, from its trace line's fields after the times. */
type SpanCall = (s: SpanProtocol, mono: number, wall: number, args: string[]) => Output;

const n = (a: string[], i: number) => Number(a[i]);

const SPAN_CALLS: Record<string, SpanCall> = {
  connect: (s, m, w) => s.connect(m, w),
  receive: (s, m, w, a) => s.receive(unhex(a[0]!), m, w),
  tick: (s, m, w) => s.tick(m, w),
  linklost: (s, m, w, a) => s.linkLost(a[0] ?? "", m, w),
  readsettings: (s, m, w) => s.readSettings(m, w),
  writesettings: (s, m, w, a) =>
    s.writeSettings({ channel: n(a, 0), group: n(a, 1), address: n(a, 2), windowTicks: n(a, 3) }, m, w),
  spectrumscan: (s, m, w) => s.spectrumScan(m, w),
  send: (s, m, w, a) => s.send(n(a, 0), unhex(a[1] ?? ""), m, w),
  requestdata: (s, m, w, a) => s.requestData(n(a, 0), m, w),
  requeststatus: (s, m, w, a) => s.requestStatus(n(a, 0), m, w),
  startrecording: (s, m, w, a) => s.startRecording(n(a, 0), n(a, 1), m, w),
  stoprecording: (s, m, w, a) => s.stopRecording(n(a, 0), m, w),
  stopall: (s, m, w, a) => s.stopAll(n(a, 0), m, w),
  testcommand: (s, m, w, a) => s.testCommand(n(a, 0), n(a, 1) as SpanTest, n(a, 2), m, w),
  sync: (s, m, w, a) => s.sync(n(a, 0), m, w),
  sweep: (s, _m, _w, a) => {
    s.setSweep(n(a, 0), n(a, 1));
    return { writes: [], events: [] };
  },
};

/** A Span's query's answer, the trace's lines before the deadline. */
function spanAnswer(s: SpanProtocol, op: string): string[] {
  if (op !== "span") return [];
  const v = s.spanVersion;
  const version = v === null ? "none" : [v.hardware, v.firmwareIdentifier, v.major, v.minor, v.internal].join("\t");
  const st = s.settings;
  const settings = st === null ? "none" : [st.channel, st.group, st.address, st.windowTicks].join("\t");
  return [`span\t${version}\t${settings}`];
}

/** A Span trace through one SpanProtocol. */
function replaySpan(lib: HostCore, lines: string[], equal: Equal): void {
  const s = new SpanProtocol(lib);
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op = "", mono = "", wall = "", ...args] = lines[i]!.split("\t");
      equal([kind!], ["call"], `line ${i + 1}`);
      const got = spanAnswer(s, op);
      const call = SPAN_CALLS[op];
      if (!call && op !== "span") unknownCall(i, op);
      const out = call ? call(s, Number(mono), Number(wall), args) : { writes: [], events: [] };
      got.push(...out.writes.map((w) => `write\t${hex(w)}`), ...eventLines(out.events, []));
      const deadline = s.nextDeadline;
      got.push(deadline === null ? "deadline\tnone" : `deadline\t${deadline}`);
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    s.close();
  }
}

/** A node's call, from its trace line's fields after the times. */
type NodeCall = (p: NodeProtocol, mono: number, wall: number, args: string[]) => Output;

const NODE_CALLS: Record<string, NodeCall> = {
  connect: (p, m, w) => p.connect(m, w),
  receive: (p, m, w, a) => p.receive(unhex(a[0]!), m, w),
  tick: (p, m, w) => p.tick(m, w),
  linklost: (p, m, w, a) => p.linkLost(a[0] ?? "", m, w),
  readbattery: (p, m, w) => p.readBattery(m, w),
  readclock: (p, m, w) => p.readRealTimeClock(m, w),
  setclock: (p, m, w) => p.setRealTimeClock(m, w),
  readclocksettime: (p, m, w) => p.readClockSetTime(m, w),
  readinfomem: (p, m, w, a) => p.readInfoMem(n(a, 0), n(a, 1), m, w),
  writeinfomem: (p, m, w, a) => p.writeInfoMem(n(a, 0), unhex(a[1] ?? ""), m, w),
  readradiosettings: (p, m, w) => p.readRadioSettings(m, w),
  readliveradiosettings: (p, m, w) => p.readLiveRadioSettings(m, w),
  writeradiosettings: (p, m, w, a) =>
    p.writeRadioSettings({ channel: n(a, 0), group: n(a, 1), address: n(a, 2), windowTicks: n(a, 3) }, m, w),
  setled: (p, m, w, a) => p.setLed(n(a, 0) as NodeLed, m, w),
  enterbootloader: (p, m, w, a) => p.enterBootloader(n(a, 0), m, w),
  readstorageinfo: (p, m, w) => p.readStorageInfo(m, w),
  readstoragesession: (p, m, w, a) => p.readStorageSession(n(a, 0), m, w),
  readstoragefiles: (p, m, w, a) => p.readStorageFiles(n(a, 0), m, w),
  liststorage: (p, m, w) => p.listStorage(m, w),
  readstoragewindow: (p, m, w, a) => p.readStorageWindow(n(a, 0), n(a, 1), n(a, 2), n(a, 3), m, w),
  readstoragefile: (p, m, w, a) => p.readStorageFile(n(a, 0), n(a, 1), n(a, 2), m, w),
  downloadstorage: (p, m, w, a) => p.downloadStorage(a[0] ?? "", m, w),
  erasestorage: (p, m, w, a) => p.eraseStorage(n(a, 0) as NodeStorageErase, n(a, 1), m, w),
  formatstorage: (p, m, w, a) => p.formatStorage(n(a, 0) as NodeStorageFormat, m, w),
};

/** A node's query's answer, the trace's lines before the deadline. */
function nodeAnswer(p: NodeProtocol, op: string): string[] {
  if (op !== "node") return [];
  const v = p.nodeVersion;
  const version = v === null ? "none" : [v.hardware, v.firmwareIdentifier, v.major, v.minor, v.internal].join("\t");
  const b = p.board;
  const board = b === null ? "none" : [b.id, b.revision, b.specialRevision].join("\t");
  const st = p.storedSettings;
  const settings = st === null ? "none" : [st.channel, st.group, st.address, st.windowTicks].join("\t");
  const clock = p.clockSetTimeMs ?? "none";
  return [`node\t${p.kind ?? "none"}\t${version}\t${p.mac ?? "none"}\t${board}\t${settings}\t${clock}`];
}

/** A node trace through one NodeProtocol. */
function replayNode(lib: HostCore, lines: string[], equal: Equal): void {
  const p = new NodeProtocol(lib);
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op = "", mono = "", wall = "", ...args] = lines[i]!.split("\t");
      equal([kind!], ["call"], `line ${i + 1}`);
      const got = nodeAnswer(p, op);
      const call = NODE_CALLS[op];
      if (!call && op !== "node") unknownCall(i, op);
      const out = call ? call(p, Number(mono), Number(wall), args) : { writes: [], events: [] };
      got.push(...out.writes.map((w) => `write\t${hex(w)}`), ...eventLines(out.events, []));
      const deadline = p.nextDeadline;
      got.push(deadline === null ? "deadline\tnone" : `deadline\t${deadline}`);
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    p.close();
  }
}

/** An SD session's trace through one SdSession; the files chosen through the library. */
function replaySdSession(lib: HostCore, lines: string[], equal: Equal): void {
  const s: SdSession = new SdSession(lib);
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, ...args] = lines[i]!.split("\t");
      equal([kind!], ["call"], `line ${i + 1}`);
      let got: string[];
      if (op === "choosefiles") {
        try {
          got = [["files", ...chooseSessionFiles(lib, args)].join("\t")];
        } catch (e) {
          got = [`refused\t${(e as Error).message}`];
        }
      } else {
        const events =
          op === "startfile" ? s.startFile(args[0] ?? "")
          : op === "receive" ? s.receive(unhex(args[0] ?? ""))
          : op === "finishfile" ? s.finishFile()
          : op === "finish" ? s.finish()
          : unknownCall(i, op);
        got = eventLines(events, s.channels);
        got.push(`records\t${s.records}\t${s.droppedRecords}`);
      }
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    s.close();
  }
}

/** A report's records and failed tests in the trace's form, from the typed report: its fields, then
 * each test's, then each failure. Text as the hex of its UTF-8. */
function reportLines(r: FactoryTestReport): string[] {
  const encoder = new TextEncoder();
  const lines: string[] = [];
  [r.fields, ...r.tests.map((t) => t.fields)].forEach((fields, i) => {
    lines.push(`record\t${i}`);
    for (const [key, value] of Object.entries(fields)) {
      lines.push(typeof value === "number" ? `number\t${key}\t${bits(value)}` : `text\t${key}\t${hex(encoder.encode(value))}`);
    }
  });
  for (const f of r.failed) lines.push(`failed\t${f.number}\t${f.test ?? "none"}`);
  return lines;
}

/** A factory report trace: each text read through `parseFactoryTestReport`, each test's
 * own members checked against its fields. */
function replayFactoryReports(lib: HostCore, lines: string[], equal: Equal): void {
  for (let i = 1; i < lines.length; ) {
    const [kind, op, arg = ""] = lines[i]!.split("\t");
    equal([kind!], ["call"], `line ${i + 1}`);
    const text = utf8(unhex(arg));
    const r =
      op === "parse" ? FactoryTestReport.parse(lib, text)
      : op === "verisenseparse" ? FactoryTestReport.parseVerisense(lib, text)
      : unknownCall(i, op);
    for (const t of r.tests) {
      equal(
        [String(t.number), String(t.test), t.verdict, t.detail.join("\n")],
        [String(t.fields["number"]), String(t.fields["test"]), String(t.fields["verdict"]), String(t.fields["detail"])],
        `a test of the report on line ${i + 1}`,
      );
    }
    const [expected, end] = expectedAfter(lines, i);
    equal(reportLines(r), expected, `the output of the call on line ${i + 1}`);
    i = end;
  }
}

/** What a file read holds, in the trace's form: why it does not read, or each record's fields. Text
 * as the hex of its UTF-8. */
function fileRecordsLines(r: FileRecords): string[] {
  if (r.refusal !== null) return [`refused\t${r.refusal}`];
  const encoder = new TextEncoder();
  const lines: string[] = [];
  r.records.forEach((fields, i) => {
    lines.push(`record\t${i}`);
    for (const [key, value] of Object.entries(fields)) {
      lines.push(typeof value === "number" ? `number\t${key}\t${bits(value)}` : `text\t${key}\t${hex(encoder.encode(value))}`);
    }
  });
  return lines;
}

/** A file records trace: each file's bytes read through `parseEventFile`,
 * `parseAudioWavHeader` or `parseAudioFingerprintFile`. A file that does not read has no records. */
function replayFileRecords(lib: HostCore, lines: string[], equal: Equal): void {
  for (let i = 1; i < lines.length; ) {
    const [kind, op, ...args] = lines[i]!.split("\t");
    equal([kind!], ["call"], `line ${i + 1}`);
    const r =
      op === "eventfile" ? FileRecords.parseEventFile(lib, unhex(args[0] ?? ""))
      : op === "audiowav" ? FileRecords.parseAudioWavHeader(lib, unhex(args[1] ?? ""), Number(args[0]))
      : op === "audiofingerprint" ? FileRecords.parseAudioFingerprintFile(lib, unhex(args[0] ?? ""))
      : unknownCall(i, op);
    if (r.refusal !== null) equal([String(r.records.length)], ["0"], `the records of the file refused on line ${i + 1}`);
    const [expected, end] = expectedAfter(lines, i);
    equal(fileRecordsLines(r), expected, `the output of the call on line ${i + 1}`);
    i = end;
  }
}

/** The C ABI's codes, which the trace writes, by the binding's names (SHIMMER_BUTTON_LOGGING_*,
 * SHIMMER_BUTTON_MODE_*): each converted to and from the binding's own, so that a wrong one fails. */
const BUTTON_LOGGING_CODES = ["AS_BEFORE", "NONE", "SINGLE_PRESS", "DOUBLE_PRESS"] as const;
const BUTTON_MODE_CODES = ["LEGACY", "DISABLED", "SINGLE_PRESS", "DOUBLE_PRESS", "DOUBLE_RECORDED", "RECORDED"] as const;
const toLogging = (code: number): ButtonLogging => ButtonLogging[BUTTON_LOGGING_CODES[code]!];
const loggingCode = (logging: ButtonLogging): number =>
  BUTTON_LOGGING_CODES.indexOf(nameOf(ButtonLogging, logging) as (typeof BUTTON_LOGGING_CODES)[number]);
const modeCode = (mode: ButtonMode): number =>
  BUTTON_MODE_CODES.indexOf(nameOf(ButtonMode, mode) as (typeof BUTTON_MODE_CODES)[number]);

/** A button mode trace: each call through the library's button mode calls. */
function replayButtonMode(lib: HostCore, lines: string[], equal: Equal): void {
  for (let i = 1; i < lines.length; ) {
    const [kind, op, ...args] = lines[i]!.split("\t");
    equal([kind!], ["call"], `line ${i + 1}`);
    const n = (k: number): number => Number(args[k]);
    let got: string[];
    if (op === "split") {
      const parts = splitButtonMode(lib, n(0));
      got = [`split\t${parts.recordsPresses ? 1 : 0}\t${loggingCode(parts.logging)}`];
    } else if (op === "join") {
      const mode = joinButtonMode(lib, n(0) === 1, toLogging(n(1)));
      got = [`join\t${mode === null ? "none" : modeCode(mode)}`];
    } else if (op === "canrecord") got = [`canrecord\t${canRecordPressesWith(lib, toLogging(n(0))) ? 1 : 0}`];
    else if (op === "withrecording") got = [`withrecording\t${withPressRecording(lib, n(0), n(1) === 1)}`];
    else if (op === "options") got = buttonLoggingOptions(lib).map((o) => `option\t${loggingCode(o.value)}\t${o.label}`);
    else unknownCall(i, op);
    const [expected, end] = expectedAfter(lines, i);
    equal(got, expected, `the output of the call on line ${i + 1}`);
    i = end;
  }
}

const CAUSES = ["timeout", "linklost", "unexpectedreply", "refused"];
const SESSION_REQUESTS = ["start_streaming", "stop_streaming", "write_operational_config"];
/** A session's queries (C ABI 51) by their codes: the test's own table, not the binding's names. */
const QUERIES = [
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
];

/** A trace's debug command request bytes as the call's arguments: the debug mode after the header
 * and the length, then the first argument (one byte, or two LSB first) and the second (two). */
function debugCommandArguments(request: Uint8Array): [VerisenseDebugCommand, number, number] {
  const le = (bytes: Uint8Array): number => bytes.reduceRight((n, b) => n * 256 + b, 0);
  const args = request.subarray(4);
  const first = Math.min(2, args.length);
  return [request[3]! as VerisenseDebugCommand, le(args.subarray(0, first)), le(args.subarray(first))];
}

/** A Verisense session's output in the trace's form: writes, events, then the deadline. A report's
 * text as the hex of its UTF-8. */
function verisenseSessionLines(out: VerisenseSessionOutput, s: VerisenseSession): string[] {
  const encoder = new TextEncoder();
  const lines = out.writes.map((w) => `write\t${w.withResponse ? 1 : 0}\t${hex(w.bytes)}`);
  for (const e of out.events) {
    switch (e.type) {
      case "state":
        lines.push(`event\tstate\t${nameOf(State, e.state)}`);
        break;
      case "ready": {
        const fields = Object.entries(e.production ?? {});
        lines.push("event\tready", `production\t${fields.length}`);
        for (const [key, value] of fields) {
          lines.push(typeof value === "number" ? `number\t${key}\t${bits(value)}` : `text\t${key}\t${value}`);
        }
        lines.push(`operational\t${e.operational ? hex(e.operational) : "none"}`);
        break;
      }
      case "result":
        lines.push(`event\tresult\t${SESSION_REQUESTS[e.request]}\t${e.complete ? 1 : 0}\t${e.message}`);
        break;
      case "stream":
        lines.push(`event\tstream\t${hex(e.payload)}`);
        break;
      case "syncData":
        lines.push(`event\tsyncdata\t${e.index}\t${hex(e.payload)}`);
        break;
      case "syncResult":
        lines.push(`event\tsyncresult\t${e.complete ? 1 : 0}\t${e.payloads}\t${e.message}`);
        break;
      case "discarded":
        lines.push(`event\tdiscarded\t${e.message}`);
        break;
      case "error":
        lines.push(`event\terror\t${CAUSES[e.cause]}\t${e.message}`);
        break;
      case "calibration":
        lines.push(`event\tcalibration\t${e.blocks ?? "none"}\t${hex(e.bytes)}`);
        break;
      case "ppgLedTestFailed": {
        const support = e.hasMax86xxx === null ? "unknown" : e.hasMax86xxx ? 1 : 0;
        lines.push(`event\tppgledtestfailed\t${verisensePpgLedTestFailureName(e.failure)}\t${support}`);
        break;
      }
      case "debugReply":
        lines.push(`event\tdebugreply\t${verisenseDebugCommandName(e.command)}\t${hex(e.bytes)}`);
        break;
      case "payloadCrcErrors":
        lines.push(`event\tpayloadcrcerrors\t${e.bankIndexes.length}\t${e.bankIndexes.join(",")}`);
        break;
      case "factoryTestReportText":
        lines.push(`event\tfactorytestreporttext\t${hex(encoder.encode(e.text))}`);
        break;
      case "factoryTestReport":
        lines.push(`event\tfactorytestreport\t${e.outcome}\t${hex(encoder.encode(e.report))}`);
        break;
      case "operationResult": {
        // A debug command by its own name, and a hardware test by its number.
        const name =
          e.command !== null ? verisenseDebugCommandName(e.command)
          : e.test !== null ? `${verisenseOperationName(e.operation)}_${e.test}`
          : verisenseOperationName(e.operation);
        lines.push(`event\toperation\t${name}\t${e.complete ? 1 : 0}\t${e.message}`);
        break;
      }
      case "queryResult": {
        const name = QUERIES[e.query];
        if (name !== verisenseQueryName(e.query)) throw new Error(`query ${e.query} is named ${verisenseQueryName(e.query)}`);
        lines.push(`event\tquery\t${name}\t${e.complete ? 1 : 0}\t${e.payload ? hex(e.payload) : "none"}\t${e.message}`);
        break;
      }
      case "throughput":
        lines.push(`event\tthroughput\t${[e.bytes, e.chunks, e.elapsedMs, e.bytesPerSecond].map(bits).join(" ")}`);
        break;
      case "hubFirmwareProgress":
        lines.push(`event\thubfirmwareprogress\t${e.page}\t${e.pages}`);
        break;
      case "hubFirmwareVersion":
        lines.push(`event\thubfirmwareversion\t${e.version}`);
        break;
    }
  }
  lines.push(`deadline\t${s.nextDeadline ?? "none"}`);
  return lines;
}

/** A Verisense session trace: a session (made afresh at each `new`) and a connection's retries. */
function replayVerisenseSession(lib: HostCore, lines: string[], equal: Equal): void {
  let s: VerisenseSession = new VerisenseSession(lib);
  let r: VerisenseConnectRetry | null = null;
  try {
    for (let i = 1; i < lines.length; ) {
      const fields = lines[i]!.split("\t");
      const [kind, op, t = "", arg = ""] = fields;
      equal([kind!], ["call"], `line ${i + 1}`);
      const ms = Number(t);
      const n = (k: number): number => Number(fields[k]);
      const output = (out: VerisenseSessionOutput): string[] => verisenseSessionLines(out, s);
      let got: string[] = [];
      if (op === "connect") got = output(s.connect(ms));
      else if (op === "receive") got = output(s.receive(unhex(arg), ms));
      else if (op === "tick") got = output(s.tick(ms));
      else if (op === "linklost") got = output(s.linkLost(ms));
      else if (op === "start") got = output(s.startStreaming(ms));
      else if (op === "stop") got = output(s.stopStreaming(ms));
      else if (op === "writeconfig") got = output(s.writeOperationalConfig(unhex(arg), ms));
      else if (op === "sync") got = output(s.sync(ms));
      else if (op === "readcalibration") got = output(s.readCalibration(ms));
      else if (op === "writecalibration") got = output(s.writeCalibration(unhex(arg), ms));
      else if (op === "ppgledtest") got = output(s.max86xxxLedTest(arg === "1", ms));
      else if (op === "debugcommand") {
        const [command, arg0, arg1] = debugCommandArguments(unhex(arg));
        got = output(s.debugCommand(command, arg0, arg1, ms));
      } else if (op === "factorytestreport") got = output(s.runFactoryTestReport(n(3), n(4), n(5), n(6), n(7), ms));
      else if (op === "query") {
        got = output(arg === "set_time" ? s.setTime(n(4), ms) : s.query(QUERIES.indexOf(arg) as VerisenseQuery, ms));
      } else if (op === "stopfactorytestreport") got = output(s.stopFactoryTestReport(ms));
      else if (op === "writeproductionconfig") got = output(s.writeProductionConfig(unhex(arg), ms));
      else if (op === "hardwaretest") {
        got = output(s.runHardwareTest(n(3) as VerisenseHardwareTest, n(4), n(5), n(6), ms));
      } else if (op === "enterdfumode") got = output(s.enterDfuMode(n(3) as VerisenseLink, ms));
      else if (op === "throughputtest") got = output(s.runThroughputTest(n(3), ms));
      else if (op === "uploadhubfirmware") got = output(s.uploadHubFirmware(unhex(fields[4] ?? ""), n(3) as VerisenseLink, ms));
      else if (op === "new") {
        s.close();
        s = new VerisenseSession(lib);
      } else if (op === "retry") {
        r?.close();
        r = new VerisenseConnectRetry(lib, Number(t));
      } else if (op === "retrybegin") r!.begin();
      else if (op === "retrycancel") r!.cancel();
      else if (op === "retryfailed") {
        const retry = r!.failed(t === "other" ? null : (CAUSES.indexOf(t) as 0 | 1 | 2 | 3));
        got = [
          retry.kind === "again" ? `again\t${retry.retry}\t${retry.reason}`
          : retry.kind === "cancelled" ? "cancelled"
          : "giveup",
        ];
      } else unknownCall(i, op);
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    s.close();
    r?.close();
  }
}

/** A Verisense DFU's steps in the trace's form. */
function verisenseDfuLines(steps: readonly VerisenseDfuStep[]): string[] {
  return steps.map((s) => {
    switch (s.kind) {
      case "write":
        return `step\twrite\t${s.id}\t${s.channel.toLowerCase()}\t${hex(s.bytes)}`;
      case "progress":
        return `step\tprogress\t${s.object}\t${s.sent}\t${s.total}`;
      case "status":
      case "log":
        return `step\t${s.kind}\t${s.text}`;
      case "finished": {
        const o = s.outcome;
        const values = [+o.complete, +o.cancelled, +o.transient, o.result ?? -1, o.extendedError ?? -1, o.firmwareBytes];
        return `step\tfinished\t${values.join("\t")}\t${o.message}`;
      }
    }
  });
}

/** A Verisense DFU trace: an attempt or buttonless entry (each made afresh at its call) and a run
 * of attempts. */
function replayVerisenseDfu(lib: HostCore, lines: string[], equal: Equal): void {
  let d: VerisenseDfu | null = null;
  let a: VerisenseDfuAttempts | null = null;
  try {
    for (let i = 1; i < lines.length; ) {
      const [kind, op, ...args] = lines[i]!.split("\t");
      equal([kind!], ["call"], `line ${i + 1}`);
      const n = (k: number): number => Number(args[k]);
      const steps = (s: VerisenseDfuStep[]): string[] => [
        ...verisenseDfuLines(s),
        `deadline\t${d!.nextDeadline ?? "none"}`,
      ];
      const attempt = (): string => `attempt\t${a!.attempt}\t${a!.total}`;
      let got: string[] = [];
      if (op === "secure") {
        d?.close();
        d = new VerisenseDfu(lib, {
          transport: args[0] === "serial" ? { kind: "serial" } : { kind: "ble", writeSize: n(1), packetGapMs: n(2) },
          pingId: n(3),
          objectAttempts: n(4),
          requestTimeoutMs: n(5),
          init: unhex(args[6] ?? ""),
          image: unhex(args[7] ?? ""),
        });
      } else if (op === "buttonless") {
        d?.close();
        d = VerisenseDfu.buttonlessEntry(lib);
      } else if (op === "start") got = steps(d!.start(n(0)));
      else if (op === "received") got = steps(d!.received(unhex(args[1] ?? ""), n(0)));
      else if (op === "written") got = steps(d!.written(n(0), n(1) === 1, n(2)));
      else if (op === "linklost") got = steps(d!.linkLost(n(0)));
      else if (op === "cancel") got = steps(d!.cancel(n(0)));
      else if (op === "tick") got = steps(d!.tick(n(0)));
      else if (op === "writesize") got = [`writesize\t${d!.writeSize}`];
      else if (op === "attempts") {
        a?.close();
        a = new VerisenseDfuAttempts(lib, args[0] === "enterdfumode" ? "enterDfuMode" : "transfer", n(1));
        got = [attempt()];
      } else if (op === "attemptfailed") {
        const retry = a!.failed({ complete: n(0) === 1, cancelled: n(1) === 1, transient: n(2) === 1 });
        got = [retry ? `retry\t${retry.attempt}\t${retry.delayMs}\t${retry.status}` : "retry\tnone", attempt()];
      } else unknownCall(i, op);
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    d?.close();
    a?.close();
  }
}

/** A reconnector's actions in the trace's form. */
function reconnectLines(actions: readonly ReconnectAction[]): string[] {
  return actions.map((a) => {
    switch (a.kind) {
      case "start":
      case "closeLate":
        return `action\t${a.kind.toLowerCase()}\t${a.attempt}`;
      case "abandon":
        return `action\tabandon\t${a.attempt}\t${a.reason}`;
      case "failed":
        return `action\tfailed\t${a.attempt}\t${a.timedOut ? 1 : 0}\t${a.nextDelayMs ?? "none"}`;
      case "finished":
        return `action\tfinished\t${a.outcome.toLowerCase()}`;
    }
  });
}

const RESUME_WORDS: Record<StreamResume, string> = {
  none: "none",
  startStreaming: "start",
  startStreamingAndLogging: "startandlog",
};

/** A reconnect trace (C ABI 33): its calls through a Reconnector made with the trace's policy, and
 * what to send once back through `planStreamResume`. */
function replayReconnect(lib: HostCore, lines: string[], equal: Equal): void {
  const [kind, ...p] = lines[1]!.split("\t");
  equal([kind!], ["new"], "line 2");
  const n = (k: number): number => Number(p[k]);
  const limit = (k: number): number | null => (n(k) < 0 ? null : n(k));
  const r = new Reconnector(lib, n(8), {
    initialDelayMs: n(0),
    retryDelayMs: n(1),
    backoffFactor: n(2),
    maxDelayMs: n(3),
    attemptTimeoutMs: n(4),
    settleMs: n(5),
    maxAttempts: limit(6),
    maxDurationMs: limit(7),
  });
  try {
    for (let i = 2; i < lines.length; ) {
      const [kind, op, ...a] = lines[i]!.split("\t");
      equal([kind!], ["call"], `line ${i + 1}`);
      const v = (k: number): number => Number(a[k]);
      let got: string[];
      if (op === "resume") {
        const known = (k: number): boolean | null => (v(k) < 0 ? null : v(k) === 1);
        const after = v(2) < 0 && v(3) < 0 ? null : { streaming: known(2), sdLogging: known(3) };
        got = [`resume\t${RESUME_WORDS[planStreamResume(lib, { streaming: v(0) === 1, sdLogging: v(1) === 1 }, after)]}`];
      } else {
        const actions =
          op === "tick" ? r.tick(v(0))
          : op === "succeeded" ? r.attemptSucceeded(v(0), v(1))
          : op === "failed" ? r.attemptFailed(v(0), v(1))
          : op === "cancel" ? r.cancel()
          : unknownCall(i, op);
        got = [...reconnectLines(actions), `deadline\t${r.nextDeadline ?? "none"}`];
      }
      const [expected, end] = expectedAfter(lines, i);
      equal(got, expected, `the output of the call on line ${i + 1}`);
      i = end;
    }
  } finally {
    r.close();
  }
}

/** Replays one trace's text; `equal` compares each call's output with the trace's. */
export function replayTrace(lib: HostCore, text: string, equal: Equal): void {
  const lines = fileLines(text);
  if (lines[0] === IF820_HEADER) return replayIf820Update(lib, lines, equal);
  if (lines[0] === RECONNECT_HEADER) return replayReconnect(lib, lines, equal);
  if (lines[0] === DOCK_HEADER) return replayDock(lib, lines, equal);
  if (lines[0] === SMART_DOCK_HEADER) return replaySmartDock(lib, lines, equal);
  if (lines[0] === SPAN_HEADER) return replaySpan(lib, lines, equal);
  if (lines[0] === NODE_HEADER) return replayNode(lib, lines, equal);
  if (lines[0] === SD_SESSION_HEADER) return replaySdSession(lib, lines, equal);
  if (lines[0] === FACTORY_REPORT_HEADER) return replayFactoryReports(lib, lines, equal);
  if (lines[0] === FILE_RECORDS_HEADER) return replayFileRecords(lib, lines, equal);
  if (lines[0] === BUTTON_MODE_HEADER) return replayButtonMode(lib, lines, equal);
  if (lines[0] === VERISENSE_SESSION_HEADER) return replayVerisenseSession(lib, lines, equal);
  if (lines[0] === VERISENSE_DFU_HEADER) return replayVerisenseDfu(lib, lines, equal);
  // One protocol serves the whole trace; for an SD trace, one reader.
  const handle = lines[0] === SD_HEADER ? new SdDataFile(lib) : new LogAndStreamProtocol(lib);
  try {
    if (handle instanceof SdDataFile) replaySdDataFile(handle, lines, equal);
    else replay(lib, handle, lines, equal);
  } finally {
    handle.close();
  }
}
