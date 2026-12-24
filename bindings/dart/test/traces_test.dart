// Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
// Dart binding: each call made through LogAndStreamProtocol; for an SD trace through SdDataFile; a
// module update's through If820Update; a dock's through DockProtocol; a multi-slot base's through
// SmartDockProtocol (and a DockProtocol on its Shimmer's UART); an SD session's through SdSession;
// a factory report's through FactoryTestReport (a Verisense's with parseVerisense); a Verisense
// session's through VerisenseSession and VerisenseConnectRetry; a Verisense firmware update's through
// VerisenseDfu and VerisenseDfuAttempts; a file records trace's through FileRecords; a button mode
// trace's through Configuration's button mode calls; a reconnect trace's through Reconnector and
// planStreamResume; and a NeuroLynQ Span's through SpanProtocol. What it produced, written back in
// the trace's form, must be the trace's lines exactly. Values are compared as their IEEE bits.

import 'dart:convert';

import 'package:shimmer_host_core/if820.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/neurolynq.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:shimmer_host_core/smartdock.dart';
import 'package:shimmer_host_core/verisense.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const header = 'shimmer-host-core-trace\t1';
const sdHeader = 'shimmer-host-core-sd-trace\t1';
const if820Header = 'shimmer-host-core-if820-trace\t1';
const dockHeader = 'shimmer-host-core-dock-trace\t1';
const smartDockHeader = 'shimmer-host-core-smart-dock-trace\t1';
const sdSessionHeader = 'shimmer-host-core-sd-session-trace\t1';
const factoryReportHeader = 'shimmer-host-core-factory-report-trace\t1';
const verisenseSessionHeader = 'shimmer-host-core-verisense-session-trace\t1';
const verisenseDfuHeader = 'shimmer-host-core-verisense-dfu-trace\t1';
const fileRecordsHeader = 'shimmer-host-core-file-records-trace\t1';
const buttonModeHeader = 'shimmer-host-core-button-mode-trace\t1';
const reconnectHeader = 'shimmer-host-core-reconnect-trace\t1';
const spanHeader = 'shimmer-host-core-span-trace\t1';

void main() {
  final files = {for (final f in allTraceFiles()) f.uri.pathSegments.last: f};
  final names = files.keys.toList();

  test('there are traces, of every kind', () {
    expect(names.length, greaterThanOrEqualTo(20));
    expect(names.where((n) => n.startsWith('sd_')).length, greaterThanOrEqualTo(7));
    expect(names.where((n) => n.startsWith('verisense_session_')).length, greaterThanOrEqualTo(19));
    expect(names.where((n) => n.startsWith('span_')).length, greaterThanOrEqualTo(8));
    for (final prefix in [
      'dock_',
      'smart_dock_',
      'sd_session_',
      'factory_report_',
      'streaming_and_logging_',
      'verisense_session_',
      'verisense_dfu_',
      'factory_report_verisense_',
      'crc_mode_',
      'memory_',
      'older_configuration_',
      'event_channel_',
      'audio_',
      'file_records_',
      'button_mode_',
      'reconnect_',
    ]) {
      expect(names.where((n) => n.startsWith(prefix)), isNotEmpty, reason: prefix);
    }
  });

  for (final name in names) {
    test(name, () => replay(files[name]!.readAsLinesSync()));
  }
}

void replay(List<String> lines) {
  if (lines.first == sdHeader) return replaySdDataFile(lines);
  if (lines.first == if820Header) return replayIf820Update(lines);
  if (lines.first == dockHeader) return replayDock(lines);
  if (lines.first == smartDockHeader) return replaySmartDock(lines);
  if (lines.first == sdSessionHeader) return replaySdSession(lines);
  if (lines.first == factoryReportHeader) return replayFactoryReports(lines);
  if (lines.first == verisenseSessionHeader) return replayVerisenseSession(lines);
  if (lines.first == verisenseDfuHeader) return replayVerisenseDfu(lines);
  if (lines.first == fileRecordsHeader) return replayFileRecords(lines);
  if (lines.first == buttonModeHeader) return replayButtonMode(lines);
  if (lines.first == reconnectHeader) return replayReconnect(lines);
  if (lines.first == spanHeader) return replaySpan(lines);
  expect(lines.first, header);
  final p = LogAndStreamProtocol();
  String deadline() => 'deadline\t${p.nextDeadline ?? 'none'}';
  var i = 1;
  while (i < lines.length) {
    final fields = lines[i].split('\t');
    expect(fields[0], 'call', reason: 'line ${i + 1}');
    final args = fields.length > 4 ? fields.sublist(4) : [''];
    final List<String> got;
    switch (fields[1]) {
      // Queries: the answer first, then the deadline.
      case 'macaddress':
        got = ['macaddress\t${p.macAddress ?? 'none'}', deadline()];
      case 'rewrittenbytes':
        final ranges = p.configRewrittenRanges
            .map((r) => '${r.start}+${r.length}/${r.mask.toRadixString(16).padLeft(2, '0')}')
            .join(' ');
        got = ['rewrittenbytes\t${ranges.isEmpty ? 'none' : ranges}', deadline()];
      case 'sensorunavailable' || 'exgmodes' || 'raterows' || 'settinggate':
        got = ['${fields[1]}\t${configView(p, fields[1], args)}', deadline()];
      case 'if820unsupported':
        got = ['if820unsupported\t${p.if820Unsupported ?? 'none'}', deadline()];
      case 'sdbackuppath':
        got = ['sdbackuppath\t${p.sdBackupPath(args.length > 1 ? args[1] : '', importStamp: args[0])}', deadline()];
      case 'names':
        final r = p.names;
        got = [
          r == null
              ? 'names\tnone'
              : 'names\t${r.valid ? 1 : 0}\t${r.names.btClassic}\t${r.names.ble}\t'
                    '${r.names.usbProduct}\t${r.names.usbManufacturer}',
          deadline(),
        ];
      case 'namecheck':
        final field = NameField.values[int.parse(args[0])];
        final text = args.length > 1 ? args[1] : '';
        got = [
          'namecheck\t${p.nameLimit(field)}\t${p.nameProblem(field, text) ?? 'none'}\t'
              '${p.namePreview(field, text)}\t${p.stockName(field)}',
          deadline(),
        ];
      case 'calibrations':
        got = [
          for (final c in p.calibrations)
            'calibration\t${c.sensorId}\t${c.range}\t${c.sensor}\t${c.rangeLabel}\t${[...c.inForce.values, ...c.defaults.values, c.own ? 1.0 : 0.0, c.source.code.toDouble(), c.calibratedAtMs].map(bits).join(' ')}',
          deadline(),
        ];
      case 'calibrationwarnings':
        // C ABI 30: a line per warning, none when there are none.
        got = [for (final c in p.calibrationWarnings) 'calibrationwarning\t${c.key}\t${c.message}', deadline()];
      case 'timeline':
        // C ABI 32: its six values (ABI 37) as their IEEE bits. Null is the core's source 0, whose
        // other values are NaN, NaN, 0, NaN and NaN.
        final t = p.timeline;
        final nan = double_('7ff8000000000000');
        final values = t == null
            ? [0.0, nan, nan, 0.0, nan, nan]
            : [
                t.source.code.toDouble(),
                t.firstSampleMs,
                t.uncertaintyMs,
                t.recoveredWraps.toDouble(),
                t.wrapMarginMs,
                t.skewMs,
              ];
        got = ['timeline\t${values.map(bits).join(' ')}', deadline()];
      case 'crc':
        got = ['crc\t${p.crcMode}\t${p.crcFailures}', deadline()];
      case 'memoryread':
        final r = p.memoryRead;
        got = [r == null ? 'memoryread\tnone' : 'memoryread\t${r.command}\t${r.offset}\t${hex(r.bytes)}', deadline()];
      case 'olderconfig':
        final c = p.editOlderConfiguration();
        got = [c == null ? 'olderconfig\tnone' : 'olderconfig\t${hex(c.bytes)}', deadline()];
        c?.dispose();
      case 'eventchannel':
        got = ['eventchannel\t${answer(p.eventChannel)}', deadline()];
      case 'audio':
        got = ['audio\t${answer(p.audio)}', deadline()];
      case 'calibdump':
        final dump = p.calibrationDump;
        got = [dump == null ? 'calibdump\tnone' : 'calibdump\t${hex(dump)}', deadline()];
      case 'inquiry':
        final reply = p.inquiryResponse;
        final ids = p.inquiryChannelIds;
        got = [reply == null || ids == null ? 'inquiry\tnone' : 'inquiry\t${hex(reply)}\t${hex(ids)}', deadline()];
      case 'statusbytes':
        final status = p.statusBytes;
        final pushed = p.statusPushed;
        got = [
          status == null || pushed == null ? 'statusbytes\tnone' : 'statusbytes\t${hex(status)}\t${pushed ? 1 : 0}',
          deadline(),
        ];
      case 'firmwarerules':
        // The argument's bytes as a configuration of the connected device, then the firmware's
        // checks made on it; none where the bytes make no configuration.
        final device = p.deviceIdentity;
        Configuration? c;
        try {
          c = device == null ? null : Configuration(bytes(args[0]), device);
        } on InvalidArgument {
          c = null;
        }
        got = [
          c == null ? 'firmwarerules\tnone' : 'firmwarerules\t${c.applyFirmwareRules(p)}\t${hex(c.bytes)}',
          deadline(),
        ];
        c?.dispose();
      default:
        final out = call(p, fields[1], int.parse(fields[2]), int.parse(fields[3]), args);
        got = [for (final w in out.writes) 'write\t${hex(w)}', ...eventLines(out.events, p.channels), deadline()];
    }
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  p.dispose();
}

/// A probe's answer as the trace writes it: 1, 0, or -1 for not known.
int answer(bool? known) => known == null ? -1 : (known ? 1 : 0);

Output call(LogAndStreamProtocol p, String op, int m, int w, List<String> args) {
  final arg = args[0];
  return switch (op) {
    'connect' => p.connect(monotonicMs: m, wallMs: w),
    'receive' => p.receive(bytes(arg), monotonicMs: m, wallMs: w),
    'tick' => p.tick(monotonicMs: m, wallMs: w),
    'start' => p.startStreaming(monotonicMs: m, wallMs: w),
    'stop' => p.stopStreaming(monotonicMs: m, wallMs: w),
    'ratetest' => p.startDataRateTest(int.parse(arg), monotonicMs: m, wallMs: w),
    'samplingrate' => p.setSamplingRate(double_(arg), monotonicMs: m, wallMs: w),
    'writeconfig' => p.writeConfiguration(bytes(arg), monotonicMs: m, wallMs: w),
    'writeexg' => p.writeExgRegisters(bytes(arg), monotonicMs: m, wallMs: w),
    'writecalibration' => () {
      // The sensor ID, the range, then 15 values as their IEEE bits: offset, sensitivity, alignment.
      final v = args[2].split(' ').map(double_).toList();
      return p.writeCalibration(
        sensorId: int.parse(args[0]),
        range: int.parse(args[1]),
        offset: v.sublist(0, 3),
        sensitivity: v.sublist(3, 6),
        alignment: v.sublist(6, 15),
        monotonicMs: m,
        wallMs: w,
      );
    }(),
    'readclock' => p.readRealTimeClock(monotonicMs: m, wallMs: w),
    'setclock' => p.setRealTimeClock(monotonicMs: m, wallMs: w),
    'setclockat' => p.setRealTimeClockAt(int.parse(arg), monotonicMs: m, wallMs: w),
    'autoclock' => () {
      p.autoClock = arg == '1';
      return Output(const [], const []);
    }(),
    // A setting that sends nothing (C ABI 40), and the setting read back.
    'firststreamquiet' => () {
      p.firstStreamQuiet = arg == '1';
      expect(p.firstStreamQuiet, arg == '1');
      return Output(const [], const []);
    }(),
    // A setting that sends nothing (C ABI 39), and the setting read back.
    'streamkeepalive' => () {
      p.streamKeepAlive = arg == '1';
      expect(p.streamKeepAlive, arg == '1');
      return Output(const [], const []);
    }(),
    // A setting that sends nothing (C ABI 38), and the setting read back.
    'keepalive' => () {
      p.keepAlive = arg == '1';
      expect(p.keepAlive, arg == '1');
      return Output(const [], const []);
    }(),
    // A setting that sends nothing (C ABI 32), and the setting read back.
    'sensorclocktime' => () {
      final on = int.parse(arg) != 0;
      p.sensorClockTime = on;
      expect(p.sensorClockTime, on, reason: 'the setting read back');
      return Output(const [], const []);
    }(),
    'handshakecrc' => () {
      p.handshakeCrcMode = int.parse(arg);
      return Output(const [], const []);
    }(),
    'inquire' => p.inquire(monotonicMs: m, wallMs: w),
    'readcalibdump' => p.readCalibrationDump(monotonicMs: m, wallMs: w),
    'startlogging' => p.startLogging(monotonicMs: m, wallMs: w),
    'stoplogging' => p.stopLogging(monotonicMs: m, wallMs: w),
    'startstreamingandlogging' => p.startStreamingAndLogging(monotonicMs: m, wallMs: w),
    'stopstreamingandlogging' => p.stopStreamingAndLogging(monotonicMs: m, wallMs: w),
    'factorytest' => p.startFactoryTest(int.parse(arg), monotonicMs: m, wallMs: w),
    'readbtversion' => p.readBluetoothModuleVersion(monotonicMs: m, wallMs: w),
    'toggleled' => p.toggleLed(monotonicMs: m, wallMs: w),
    'updatesdlogconfig' => p.updateSdLogConfig(monotonicMs: m, wallMs: w),
    'sdfreespace' => p.sdFreeSpace(monotonicMs: m, wallMs: w),
    'sdlist' => p.sdListDirectory(args[1], start: int.parse(arg), monotonicMs: m, wallMs: w),
    'sdinfo' => p.sdFileInfo(arg, monotonicMs: m, wallMs: w),
    'sddelete' => p.sdDelete(arg, monotonicMs: m, wallMs: w),
    'sddownload' => p.sdDownload(args[1], offset: int.parse(arg), monotonicMs: m, wallMs: w),
    'sdabort' => p.sdAbort(monotonicMs: m, wallMs: w),
    'readnames' => p.readNames(monotonicMs: m, wallMs: w),
    'writenames' => p.writeNames(
      Names(btClassic: args[0], ble: args[1], usbProduct: args[2], usbManufacturer: args[3]),
      monotonicMs: m,
      wallMs: w,
    ),
    'restorestocknames' => p.restoreStockNames(monotonicMs: m, wallMs: w),
    'rebootondisconnect' => p.setRebootOnDisconnect(arg == '1', monotonicMs: m, wallMs: w),
    'crcmode' => p.setCrcMode(int.parse(arg), monotonicMs: m, wallMs: w),
    'updatecalibdump' => p.updateCalibrationDump(monotonicMs: m, wallMs: w),
    'readconfig' => p.readConfiguration(monotonicMs: m, wallMs: w),
    'runsettings' => p.writeRunningSettings(
      double_(arg),
      args[1] == '-' ? null : bytes(args[1]),
      int.parse(args[2]) < 0 ? null : int.parse(args[2]),
      int.parse(args[3]) < 0 ? null : int.parse(args[3]) == 1,
      monotonicMs: m,
      wallMs: w,
    ),
    'writecalibdump' => p.writeCalibrationDump(bytes(arg), monotonicMs: m, wallMs: w),
    'readinfomem' => p.readConfigurationMemory(int.parse(arg), int.parse(args[1]), monotonicMs: m, wallMs: w),
    'writeinfomem' => p.writeConfigurationMemory(int.parse(arg), bytes(args[1]), monotonicMs: m, wallMs: w),
    'readcardmem' => p.readExpansionBoardMemory(int.parse(arg), int.parse(args[1]), monotonicMs: m, wallMs: w),
    'writecardmem' => p.writeExpansionBoardMemory(int.parse(arg), bytes(args[1]), monotonicMs: m, wallMs: w),
    'configure' => p.configure(bytes(arg), monotonicMs: m, wallMs: w),
    'writeboard' => p.writeExpansionBoard(
      int.parse(arg),
      int.parse(args[1]),
      int.parse(args[2]),
      monotonicMs: m,
      wallMs: w,
    ),
    'probeevents' => p.probeEventChannel(monotonicMs: m, wallMs: w),
    'eventstream' => p.setEventStream(arg == '1', monotonicMs: m, wallMs: w),
    'readeventstatus' => p.readEventChannelStatus(monotonicMs: m, wallMs: w),
    'probeaudio' => p.probeAudio(monotonicMs: m, wallMs: w),
    'readaudiostatus' => p.readAudioStatus(monotonicMs: m, wallMs: w),
    'readbattery' => p.readBattery(monotonicMs: m, wallMs: w),
    'readstatus' => p.readStatus(monotonicMs: m, wallMs: w),
    'linklost' => p.linkLost(arg, monotonicMs: m, wallMs: w),
    _ => throw ArgumentError('unknown call $op'),
  };
}

/// An SD trace through SdDataFile. An ERROR is thrown as SdDataFileException, and written back as
/// the trace's error line.
void replaySdDataFile(List<String> lines) {
  final f = SdDataFile();
  var i = 1;
  while (i < lines.length) {
    final fields = lines[i].split('\t');
    expect(fields[0], 'call', reason: 'line ${i + 1}');
    List<String> got;
    if (fields[1] == 'calibrationwarnings') {
      // A query (C ABI 30): its answer is the warnings alone, no events and no records line.
      got = [for (final c in f.calibrationWarnings) 'calibrationwarning\t${c.key}\t${c.message}'];
    } else {
      try {
        final events = fields[1] == 'receive' ? f.receive(bytes(fields[2])) : f.finish();
        got = eventLines(events, f.channels);
      } on SdDataFileException catch (e) {
        got = [...eventLines(e.eventsBefore, f.channels), 'event\terror\t${e.message}'];
      }
      got.add('records\t${f.records}\t${f.droppedRecords}');
    }
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  f.dispose();
}

/// A dock query's answer, the trace's lines before the deadline.
List<String> dockAnswer(DockProtocol d, String op, List<String> args) {
  switch (op) {
    case 'identity':
      final i = d.deviceIdentity;
      final device = i == null
          ? 'none'
          : [
              i.hardwareVersion,
              i.firmwareIdentifier,
              i.firmwareMajor,
              i.firmwareMinor,
              i.firmwareInternal,
              i.expansionBoardId,
              i.expansionBoardRevision,
              i.expansionBoardSpecial,
            ].join('\t');
      final config = d.configuration;
      return [
        'identity\t${d.macAddress ?? 'none'}\t$device',
        'configuration\t${config.isEmpty ? 'none' : hex(config)}',
      ];
    case 'clocksettime':
      final t = d.clockSetTime;
      return ['clocksettime\t${t == null ? 'none' : bits(t.toDouble())}'];
    case 'namesunsupported':
      return ['namesunsupported\t${d.namesUnsupported ?? 'none'}'];
    case 'readnames':
      final valid = d.readNames(bytes(args[0]));
      final r = d.names!;
      expect(r.valid, valid);
      final names = [for (final f in NameField.values) r.names[f]].join('\t');
      return ['names\t${valid ? 1 : 0}\t$names\t${d.namesProblem ?? 'none'}'];
    case 'buildnames':
      final record = d.buildNames(
        Names(btClassic: args[0], ble: args[1], usbProduct: args[2], usbManufacturer: args[3]),
      );
      return ['record\t${record == null ? 'none' : hex(record)}'];
    case 'namecheck':
      final field = NameField.values[int.parse(args[0])];
      final text = args.length > 1 ? args[1] : '';
      return [
        'namecheck\t${d.nameLimit(field)}\t${d.nameProblem(field, text) ?? 'none'}\t'
            '${d.namePreview(field, text)}\t${d.stockName(field)}',
      ];
    // C ABI 36: the docked device's calibrations, their warnings and the rewritten bytes.
    case 'calibrations':
      return [
        for (final c in d.calibrations)
          'calibration\t${c.sensorId}\t${c.range}\t${c.sensor}\t${c.rangeLabel}\t${[...c.inForce.values, ...c.defaults.values, c.own ? 1.0 : 0.0, c.source.code.toDouble(), c.calibratedAtMs].map(bits).join(' ')}',
      ];
    case 'calibrationwarnings':
      return [for (final c in d.calibrationWarnings) 'calibrationwarning\t${c.key}\t${c.message}'];
    case 'rewrittenbytes':
      final ranges = d.configRewrittenRanges
          .map((r) => '${r.start}+${r.length}/${r.mask.toRadixString(16).padLeft(2, '0')}')
          .join(' ');
      return ['rewrittenbytes\t${ranges.isEmpty ? 'none' : ranges}'];
    // C ABI 49: a configuration of the docked device given the card's calibration file, then edits.
    case 'hostcalibrations':
      final c = d.editConfiguration()!;
      try {
        final taken = c.applyCalibrationDump(args[0] == '-' ? const <int>[] : bytes(args[0]));
        if (args[1] != '-') {
          for (final edit in args[1].split(',')) {
            final at = edit.indexOf('=');
            final (name, value) = (edit.substring(0, at), edit.substring(at + 1));
            if (name.startsWith('calibration:')) {
              final f = name.substring('calibration:'.length).split(':');
              final v = [for (final x in value.split(';')) double.parse(x)];
              c.setCalibrationForRange(
                sensorId: int.parse(f[0]),
                range: int.parse(f[1]),
                offset: v.sublist(0, 3),
                sensitivity: v.sublist(3, 6),
                alignment: v.sublist(6, 15),
                calibTimeMs: int.parse(f[2]),
              );
            } else {
              c.set(name, int.parse(value));
            }
          }
        }
        final dump = c.calibrationDump;
        return ['hostcalibrations\t$taken\t${hex(c.bytes)}\t${dump == null ? 'none' : hex(dump)}'];
      } finally {
        c.dispose();
      }
    default:
      return const [];
  }
}

/// Makes one dock trace call; null for a query, which makes none.
Output? dockCall(DockProtocol d, String op, int m, int w, List<String> args) => switch (op) {
  'connect' => d.connect(monotonicMs: m, wallMs: w),
  'receive' => d.receive(bytes(args[0]), monotonicMs: m, wallMs: w),
  'tick' => d.tick(monotonicMs: m, wallMs: w),
  'linklost' => d.linkLost(args.isEmpty ? '' : args[0], monotonicMs: m, wallMs: w),
  'readbattery' => d.readBattery(monotonicMs: m, wallMs: w),
  'readclock' => d.readRealTimeClock(monotonicMs: m, wallMs: w),
  'setclock' => d.setRealTimeClock(monotonicMs: m, wallMs: w),
  'readconfig' => d.readConfiguration(monotonicMs: m, wallMs: w),
  // A setting that sends nothing (C ABI 31), and the setting read back.
  'clockwithconfig' => () {
    final on = int.parse(args[0]) != 0;
    d.clockWithConfiguration = on;
    expect(d.clockWithConfiguration, on, reason: 'the setting read back');
    return Output(const [], const []);
  }(),
  'writeconfig' => d.writeConfiguration(bytes(args[0]), monotonicMs: m, wallMs: w),
  'readmemory' => d.readExpansionBoardMemory(int.parse(args[0]), int.parse(args[1]), monotonicMs: m, wallMs: w),
  'writememory' => d.writeExpansionBoardMemory(int.parse(args[0]), bytes(args[1]), monotonicMs: m, wallMs: w),
  'readbtversion' => d.readBluetoothModuleVersion(monotonicMs: m, wallMs: w),
  'factorytest' => d.startFactoryTest(int.parse(args[0]), monotonicMs: m, wallMs: w),
  'readclocksettime' => d.readClockSetTime(monotonicMs: m, wallMs: w),
  'writeboardid' => d.writeExpansionBoardId(int.parse(args[0]), bytes(args[1]), monotonicMs: m, wallMs: w),
  'enterbootloader' => d.enterBootloader(int.parse(args[0]), monotonicMs: m, wallMs: w),
  'writeboard' => d.writeExpansionBoard(
    int.parse(args[0]),
    int.parse(args[1]),
    int.parse(args[2]),
    monotonicMs: m,
    wallMs: w,
  ),
  _ => null,
};

/// A call's writes, events and deadline, as trace lines.
List<String> outputLines(Output? out, int? deadline) => [
  for (final w in out?.writes ?? const []) 'write\t${hex(w)}',
  ...eventLines(out?.events ?? const [], const []),
  'deadline\t${deadline ?? 'none'}',
];

/// A dock trace through one DockProtocol.
void replayDock(List<String> lines) {
  final d = DockProtocol();
  var i = 1;
  while (i < lines.length) {
    final fields = lines[i].split('\t');
    expect(fields[0], 'call', reason: 'line ${i + 1}');
    final args = fields.sublist(4);
    final got = [...dockAnswer(d, fields[1], args)];
    final out = dockCall(d, fields[1], int.parse(fields[2]), int.parse(fields[3]), args);
    got.addAll(outputLines(out, d.nextDeadline));
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  d.dispose();
}

Output? smartDockCall(SmartDockProtocol b, String op, int m, int w, List<String> args) => switch (op) {
  'connect' => b.connect(monotonicMs: m, wallMs: w),
  'receive' => b.receive(bytes(args[0]), monotonicMs: m, wallMs: w),
  'tick' => b.tick(monotonicMs: m, wallMs: w),
  'linklost' => b.linkLost(args.isEmpty ? '' : args[0], monotonicMs: m, wallMs: w),
  'readoccupancy' => b.readOccupancy(monotonicMs: m, wallMs: w),
  'readactiveslot' => b.readActiveSlot(monotonicMs: m, wallMs: w),
  'selectslot' => b.selectSlot(
    int.parse(args[0]),
    access: SlotAccess.fromCode(int.parse(args[1]))!,
    monotonicMs: m,
    wallMs: w,
  ),
  'disconnectall' => b.disconnectAllSlots(monotonicMs: m, wallMs: w),
  _ => null,
};

/// A smart dock trace through one SmartDockProtocol, and a DockProtocol for its Shimmer's UART: a
/// new one at each `uartconnect`.
void replaySmartDock(List<String> lines) {
  final b = SmartDockProtocol();
  DockProtocol? uart;
  var i = 1;
  while (i < lines.length) {
    final fields = lines[i].split('\t');
    expect(fields[0], 'call', reason: 'line ${i + 1}');
    final args = fields.sublist(4);
    final m = int.parse(fields[2]);
    final w = int.parse(fields[3]);
    final got = <String>[];
    if (fields[1].startsWith('uart')) {
      final op = fields[1].substring('uart'.length);
      if (op == 'connect') {
        uart?.dispose();
        uart = DockProtocol();
      }
      final d = uart ?? (throw StateError("line ${i + 1}: the Shimmer's UART before uartconnect"));
      got.addAll(outputLines(dockCall(d, op, m, w, args), d.nextDeadline));
    } else {
      if (fields[1] == 'base') {
        final v = b.smartDockVersion;
        final version = v == null
            ? 'none'
            : '${v.hardware}\t${v.firmwareIdentifier}\t${v.major}\t${v.minor}\t${v.internalVersion}';
        got.add('base\t$version\t${b.slotCount}');
      }
      got.addAll(outputLines(smartDockCall(b, fields[1], m, w, args), b.nextDeadline));
    }
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  uart?.dispose();
  b.dispose();
}

/// An SD session's trace through one SdSession: its ERROR events are events, as the trace's.
void replaySdSession(List<String> lines) {
  final s = SdSession();
  var i = 1;
  while (i < lines.length) {
    final fields = lines[i].split('\t');
    expect(fields[0], 'call', reason: 'line ${i + 1}');
    List<String> got;
    if (fields[1] == 'choosefiles') {
      try {
        got = [
          ['files', ...SdSession.chooseFiles(fields.sublist(2))].join('\t'),
        ];
      } on Refused catch (e) {
        got = ['refused\t${e.reason}'];
      }
    } else {
      final events = switch (fields[1]) {
        'startfile' => s.startFile(fields[2]),
        'receive' => s.receive(bytes(fields[2])),
        'finishfile' => s.finishFile(),
        'finish' => s.finish(),
        _ => throw ArgumentError('unknown call ${fields[1]}'),
      };
      got = [...eventLines(events, s.channels), 'records\t${s.records}\t${s.droppedRecords}'];
    }
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  s.dispose();
}

/// A factory report trace: each text read through FactoryTestReport, its records written back,
/// text as the hex of its UTF-8. Each test's own members must be its fields'.
void replayFactoryReports(List<String> lines) {
  var i = 1;
  while (i < lines.length) {
    final fields = lines[i].split('\t');
    expect(fields[0] == 'call' && ['parse', 'verisenseparse'].contains(fields[1]), isTrue, reason: 'line ${i + 1}');
    final text = utf8.decode(bytes(fields[2]));
    final report = fields[1] == 'parse' ? FactoryTestReport.parse(text) : FactoryTestReport.parseVerisense(text);
    final got = <String>[];
    final records = [report.fields, for (final t in report.tests) t.fields];
    for (var n = 0; n < records.length; n++) {
      got.add('record\t$n');
      for (final f in records[n].fields) {
        got.add(
          f.text != null ? 'text\t${f.key}\t${hex(utf8.encode(f.text!))}' : 'number\t${f.key}\t${bits(f.number!)}',
        );
      }
    }
    for (final t in report.tests) {
      expect(t.number?.toDouble(), t.fields.number('number'));
      expect(t.test, t.fields.text('test'));
      expect(t.verdict, t.fields.text('verdict'));
      expect(t.detail.join('\n'), t.fields.text('detail') ?? '');
    }
    got.addAll([for (final f in report.failed) 'failed\t${f.number}\t${f.test ?? 'none'}']);
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
}

/// The trace's logging codes (SHIMMER_BUTTON_LOGGING_*, C ABI 23), each the test's own reading, so
/// that a code wrong in the binding fails the replay.
const buttonLoggings = [
  ButtonLogging.asBefore,
  ButtonLogging.none,
  ButtonLogging.singlePress,
  ButtonLogging.doublePress,
];

/// A button mode trace (C ABI 23) through Configuration's button mode calls: the trace's logging
/// codes passed as ButtonLogging and the binding's ButtonLogging written back as codes.
void replayButtonMode(List<String> lines) {
  var i = 1;
  while (i < lines.length) {
    final f = lines[i].split('\t');
    expect(f[0], 'call', reason: 'line ${i + 1}');
    int n(int k) => int.parse(f[k]);
    String code(ButtonLogging logging) => '${buttonLoggings.indexOf(logging)}';
    final List<String> got;
    switch (f[1]) {
      case 'split':
        final parts = Configuration.splitButtonMode(n(2));
        got = ['split\t${parts.recordsPresses ? 1 : 0}\t${code(parts.logging)}'];
      case 'join':
        final mode = Configuration.joinButtonMode(n(2) != 0, buttonLoggings[n(3)]);
        got = ['join\t${mode ?? 'none'}'];
      case 'canrecord':
        got = ['canrecord\t${Configuration.canRecordPressesWith(buttonLoggings[n(2)]) ? 1 : 0}'];
      case 'withrecording':
        got = ['withrecording\t${Configuration.withPressRecording(n(2), n(3) != 0)}'];
      case 'options':
        got = [for (final o in Configuration.buttonLoggingOptions()) 'option\t${code(o.logging)}\t${o.label}'];
      default:
        fail('unknown call ${f[1]}');
    }
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
}

/// A file records trace: each file's bytes read through FileRecords, its records written back, text
/// as the hex of its UTF-8; for a file that does not read, the refusal it throws.
void replayFileRecords(List<String> lines) {
  var i = 1;
  while (i < lines.length) {
    final fields = lines[i].split('\t');
    expect(fields[0], 'call', reason: 'line ${i + 1}');
    // The bytes are the last field, and may be none.
    List<int> data(int k) => bytes(fields.length > k ? fields[k] : '');
    var got = <String>[];
    try {
      final file = switch (fields[1]) {
        'eventfile' => FileRecords.parseEventFile(data(2)),
        'audiowav' => FileRecords.parseAudioWavHeader(data(3), fileLength: int.parse(fields[2])),
        'audiofingerprint' => FileRecords.parseAudioFingerprintFile(data(2)),
        _ => throw ArgumentError('unknown call ${fields[1]}'),
      };
      for (final (n, record) in file.records.indexed) {
        got.add('record\t$n');
        for (final f in record.fields) {
          got.add(
            f.text != null ? 'text\t${f.key}\t${hex(utf8.encode(f.text!))}' : 'number\t${f.key}\t${bits(f.number!)}',
          );
        }
      }
    } on Refused catch (e) {
      got = ['refused\t${e.reason}'];
    }
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
}

/// A module update's trace through If820Update.
void replayIf820Update(List<String> lines) {
  final created = lines[1].split('\t');
  final u = If820Update(bytes(created[1]), firstChunk: int.parse(created[2]));
  var i = 2;
  while (i < lines.length) {
    final f = lines[i].split('\t');
    expect(f[0], 'call', reason: 'line ${i + 1}');
    int n(int k) => int.parse(f[k + 2]);
    final steps = switch (f[1]) {
      'start' => u.start(n(0)),
      'opened' => u.opened(n(0), n(1) == 1 ? If820Service.secure : If820Service.plain, n(2)),
      'openfailed' => u.openFailed(n(0), f[5], transient: n(1) == 1, monotonicMs: n(2)),
      'written' => u.written(n(0), n(1) == 1, n(2)),
      'status' => u.status(n(0), n(1)),
      'linklost' => u.linkLost(n(0)),
      'cancel' => u.cancel(n(0)),
      'tick' => u.tick(n(0)),
      _ => throw ArgumentError('unknown call ${f[1]}'),
    };
    final got = [...stepLines(steps), 'deadline\t${u.nextDeadline ?? 'none'}'];
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  u.dispose();
}

/// An update's steps, as trace lines.
List<String> stepLines(List<If820Step> steps) => [
  for (final step in steps)
    switch (step) {
      If820Open(:final attempt) => 'step\topen\t$attempt',
      If820Reconnect(:final attempt) => 'step\treconnect\t$attempt',
      If820Drop() => 'step\tdrop',
      If820Write(:final id, :final toData, :final bytes) => 'step\twrite\t$id\t${toData ? 1 : 0}\t${hex(bytes)}',
      If820Progress(:final sent, :final total) => 'step\tprogress\t$sent\t$total',
      If820Status(:final text) => 'step\tstatus\t$text',
      If820Finished(:final result) =>
        'step\tfinished\t${[result.complete ? 1 : 0, result.cancelled ? 1 : 0, result.transient ? 1 : 0, result.status ?? -1, result.bytes, result.crc32, result.chunk, switch (result.service) {
          null => -1,
          If820Service.secure => 1,
          If820Service.plain => 0,
        }, result.durationMs].join('\t')}\t${result.message}',
    },
];

// Reconnecting after a lost link (C ABI 33): the test's own words for each reason, outcome and
// resume, so that a code wrong in the binding fails the replay.

const reconnectAbandonReasons = {
  ReconnectAbandonReason.timeout: 'timeout',
  ReconnectAbandonReason.cancelled: 'cancelled',
};
const reconnectOutcomes = {
  ReconnectOutcome.connected: 'connected',
  ReconnectOutcome.cancelled: 'cancelled',
  ReconnectOutcome.gaveUp: 'gaveup',
};
const streamResumeActions = {
  StreamResumeAction.none: 'none',
  StreamResumeAction.startStreaming: 'start',
  StreamResumeAction.startStreamingAndLogging: 'startandlog',
};

/// A reconnect trace through Reconnector (made with the trace's policy), and its `resume` calls
/// through planStreamResume.
void replayReconnect(List<String> lines) {
  final p = lines[1].split('\t');
  expect(p[0], 'new', reason: 'line 2');
  int? limit(String v) => int.parse(v) < 0 ? null : int.parse(v);
  final r = Reconnector.withPolicy(
    ReconnectPolicy(
      initialDelayMs: int.parse(p[1]),
      retryDelayMs: int.parse(p[2]),
      backoffFactor: double.parse(p[3]),
      maxDelayMs: int.parse(p[4]),
      attemptTimeoutMs: int.parse(p[5]),
      settleMs: int.parse(p[6]),
      maxAttempts: limit(p[7]),
      maxDurationMs: limit(p[8]),
    ),
    int.parse(p[9]),
  );
  var i = 2;
  while (i < lines.length) {
    final f = lines[i].split('\t');
    expect(f[0], 'call', reason: 'line ${i + 1}');
    int n(int k) => int.parse(f[k + 2]);
    final List<String> got;
    if (f[1] == 'resume') {
      bool? known(int v) => v < 0 ? null : v != 0;
      final action = planStreamResume(
        streamingBefore: n(0) != 0,
        sdLoggingBefore: n(1) != 0,
        streamingAfter: known(n(2)),
        sdLoggingAfter: known(n(3)),
      );
      got = ['resume\t${streamResumeActions[action]}'];
    } else {
      final actions = switch (f[1]) {
        'tick' => r.tick(n(0)),
        'succeeded' => r.attemptSucceeded(n(0), n(1)),
        'failed' => r.attemptFailed(n(0), n(1)),
        'cancel' => r.cancel(),
        _ => throw ArgumentError('unknown call ${f[1]}'),
      };
      got = [...reconnectActionLines(actions), 'deadline\t${r.nextDeadline ?? 'none'}'];
    }
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  r.dispose();
}

/// A reconnect's actions, as trace lines.
List<String> reconnectActionLines(List<ReconnectAction> actions) => [
  for (final action in actions)
    switch (action) {
      ReconnectStartAttempt(:final attempt) => 'action\tstart\t$attempt',
      ReconnectAbandonAttempt(:final attempt, :final reason) =>
        'action\tabandon\t$attempt\t${reconnectAbandonReasons[reason]}',
      ReconnectAttemptFailed(:final attempt, :final timedOut, :final nextDelayMs) =>
        'action\tfailed\t$attempt\t${timedOut ? 1 : 0}\t${nextDelayMs ?? 'none'}',
      ReconnectCloseLateLink(:final attempt) => 'action\tcloselate\t$attempt',
      ReconnectFinished(:final outcome) => 'action\tfinished\t${reconnectOutcomes[outcome]}',
    },
];

/// Events in the trace's form; INITIALISED is followed by the channel list.
List<String> eventLines(List<Event> events, List<Channel> channels) {
  final lines = <String>[];
  for (final e in events) {
    final values = e.values.map(bits).join(' ');
    final message = e.message ?? '';
    switch (e.type) {
      case EventType.stateChanged:
        lines.add('event\tstate\t${stateName(e.state!)}');
      case EventType.initialised:
        lines.add('event\tinitialised\t$message');
        for (final c in channels) {
          lines.add('channel\t${c.format == Format.calibrated ? 'CAL' : 'UNCAL'}\t${c.units}\t${c.name}');
        }
      case EventType.sample:
        lines.add('event\tsample\t${hex(e.packet!)}\t$values');
      case EventType.dataRateProgress:
        lines.add('event\trateprogress\t$values');
      case EventType.dataRateResult:
        lines.add('event\trateresult\t$values\t$message');
      case EventType.configurationResult:
        lines.add('event\tconfigresult\t$values\t$message');
      case EventType.battery:
        lines.add('event\tbattery\t$values\t$message');
      case EventType.status:
        lines.add('event\tstatus\t$values\t$message');
        // Its last two values are the typed status's audio flags (C ABI 22): null where -1.
        final s = e.status!;
        expect([answer(s.audioRecording), answer(s.audioFault)], e.values.sublist(9, 11));
      case EventType.realTimeClock:
        lines.add('event\tclock\t$values');
      case EventType.loggingResult:
        lines.add('event\tloggingresult\t$values\t$message');
      case EventType.factoryTestResult:
        lines.add('event\tfactorytest\t$values\t${hex(utf8.encode(message))}');
      case EventType.factoryTestReportText:
        lines.add('event\tfactorytestreporttext\t${hex(utf8.encode(e.factoryTestReportText!))}');
      case EventType.commandResult:
        lines.add('event\tcommandresult\t$values\t$message');
      case EventType.sdResult:
        // From the typed result, so that its reading of the values is checked too.
        final r = e.sd!;
        lines.add('event\tsdresult\t${r.values.map(bits).join(' ')}\t${r.message}');
        for (final entry in r.entries) {
          lines.add('sdentry\t${entry.values.map(bits).join(' ')}\t${entry.name}');
        }
      case EventType.namesResult:
        final n = e.names!;
        final v = [n.complete ? 1.0 : 0.0, n.command.toDouble(), n.valid == null ? -1.0 : (n.valid! ? 1.0 : 0.0)];
        lines.add('event\tnamesresult\t${v.map(bits).join(' ')}\t${n.message}');
      case EventType.sdData:
        lines.add('event\tsddata\t${bits(e.sdOffset!.toDouble())}\t${hex(e.packet!)}');
      case EventType.error:
        lines.add('event\terror\t$message');
      case EventType.discarded:
        lines.add('event\tdiscarded\t$message');
      case EventType.linkLost:
        lines.add('event\tlinklost\t$message');
      case EventType.expansionBoardMemory:
        lines.add('event\tmemory\t${bits(e.memoryOffset!.toDouble())}\t${hex(e.packet!)}');
      case EventType.dockResult:
        // From the typed result, so that its reading of the codes is checked too.
        final r = e.dock!;
        lines.add('event\tdockresult\t${r.values.map(bits).join(' ')}\t${r.message}');
      case EventType.occupancy:
        // From the typed fields, so that their reading of the values is checked too.
        lines.add('event\toccupancy\t${e.occupancy!.map((o) => bits(o ? 1 : 0)).join(' ')}');
      case EventType.activeSlot:
        final slot = e.activeSlot;
        final v = slot == null ? [0.0, -1.0] : [slot.slot.toDouble(), slot.access.code.toDouble()];
        lines.add('event\tactiveslot\t${v.map(bits).join(' ')}');
      case EventType.smartDockRestarted:
        lines.add('event\trestarted');
      case EventType.smartDockResult:
        final r = e.smartDock!;
        lines.add('event\tbaseresult\t${r.values.map(bits).join(' ')}\t${r.message}');
      // The event channel's and the audio recorder's (C ABI 22), each from its typed result, so
      // that its reading of the values is checked too.
      case EventType.eventStreamResult:
        final r = e.eventStream!;
        lines.add('event\teventstream\t${typed([r.complete ? 1 : 0, r.enabled ? 1 : 0])}\t${r.message}');
      case EventType.eventRecord:
        final r = e.eventRecord!;
        final v = [r.kind, r.flags, r.seq, r.ticks, r.channel, r.state, r.dropped];
        lines.add('event\teventrecord\t${typed(v)}\t${r.message}');
      case EventType.eventChannelStatus:
        final s = e.eventChannelStatus!;
        final v = [
          s.inputsEnabled,
          s.streaming ? 1 : 0,
          s.fileOpen ? 1 : 0,
          s.fileError ? 1 : 0,
          s.ttlArmed ? 1 : 0,
          s.ttlThrottled ? 1 : 0,
          s.state,
          s.nextSeq,
          s.sessionDropped,
          s.linkLost,
        ];
        lines.add('event\teventstatus\t${typed(v)}\t${s.message}');
      case EventType.audioSupport:
        final r = e.audioSupport!;
        lines.add('event\taudiosupport\t${typed([answer(r.supported)])}\t${r.message}');
      case EventType.audioStatus:
        final s = e.audioStatus!;
        final v = [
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
        lines.add('event\taudiostatus\t${typed(v)}\t${s.message}');
      case EventType.verisenseReady ||
          EventType.verisenseResult ||
          EventType.verisenseStream ||
          EventType.verisenseSyncData ||
          EventType.verisenseSyncResult ||
          EventType.verisenseCalibration ||
          EventType.verisensePpgLedTestFailed ||
          EventType.verisenseDebugReply ||
          EventType.verisensePayloadCrcErrors ||
          EventType.verisenseFactoryTestReportText ||
          EventType.verisenseFactoryTestReport ||
          EventType.verisenseOperationResult ||
          EventType.verisenseQueryResult ||
          EventType.verisenseThroughput ||
          EventType.verisenseHubFirmwareProgress ||
          EventType.verisenseHubFirmwareVersion:
        fail("a Verisense session's event from a LogAndStream protocol: ${e.type}");
      // A Span's (C ABI 41), each from its typed fields, so that their reading is checked too.
      case EventType.spanSettings:
        lines.add('event\tspansettings\t${e.spanSettings!.values.map(bits).join(' ')}');
      case EventType.spectrum:
        lines.add('event\tspectrum\t${e.spectrum!.map((v) => bits(v ?? quietNaN)).join(' ')}');
      case EventType.nodeData:
        final d = e.nodeData!;
        final v = [...e.frame!.values, d.gsrRange.toDouble(), d.gsrAdc.toDouble(), (d.heartRate ?? -1).toDouble()];
        lines.add('event\tnodedata\t${v.map(bits).join(' ')}\t${hex(e.frame!.payload)}');
      case EventType.nodeStatus:
        final st = e.nodeStatus!;
        final v = [
          ...e.frame!.values,
          st.status.toDouble(),
          st.batteryAdc.toDouble(),
          st.charger.toDouble(),
          (st.usedKib ?? -1).toDouble(),
        ];
        lines.add('event\tnodestatus\t${v.map(bits).join(' ')}\t${hex(e.frame!.payload)}');
      case EventType.radioFrame:
        lines.add('event\tradioframe\t${e.frame!.values.map(bits).join(' ')}\t${hex(e.frame!.payload)}');
      case EventType.powerOnReset:
        lines.add('event\tpoweronreset');
      case EventType.spanResult:
        final r = e.span!;
        lines.add('event\tspanresult\t${r.values.map(bits).join(' ')}\t${r.message}');
    }
  }
  return lines;
}

/// The core's quiet NaN, as a trace writes a spectrum's point not measured.
final quietNaN = double_('7ff8000000000000');

// The NeuroLynQ Span (C ABI 41)

Output? spanCall(SpanProtocol s, String op, int m, int w, List<String> a) {
  int n(int i) => int.parse(a[i]);
  return switch (op) {
    'connect' => s.connect(monotonicMs: m, wallMs: w),
    'receive' => s.receive(bytes(a[0]), monotonicMs: m, wallMs: w),
    'tick' => s.tick(monotonicMs: m, wallMs: w),
    'linklost' => s.linkLost(a.isEmpty ? '' : a[0], monotonicMs: m, wallMs: w),
    'readsettings' => s.readSettings(monotonicMs: m, wallMs: w),
    'writesettings' => s.writeSettings(
      SpanSettings(channel: n(0), group: n(1), address: n(2), windowTicks: n(3)),
      monotonicMs: m,
      wallMs: w,
    ),
    'spectrumscan' => s.spectrumScan(monotonicMs: m, wallMs: w),
    'send' => s.send(n(0), bytes(a[1]), monotonicMs: m, wallMs: w),
    'requestdata' => s.requestData(n(0), monotonicMs: m, wallMs: w),
    'requeststatus' => s.requestStatus(n(0), monotonicMs: m, wallMs: w),
    'startrecording' => s.startRecording(n(0), n(1), monotonicMs: m, wallMs: w),
    'stoprecording' => s.stopRecording(n(0), monotonicMs: m, wallMs: w),
    'stopall' => s.stopAll(n(0), monotonicMs: m, wallMs: w),
    // The trace's code, which may be one the core refuses.
    'testcommand' => s.testCommand(n(0), SpanTest.sdAndLed, subCode: n(1), led: n(2), monotonicMs: m, wallMs: w),
    'sync' => s.sync(n(0), monotonicMs: m, wallMs: w),
    // Sends nothing; its times are only the line's.
    'sweep' => (() {
      s.setSweep(n(0), n(1));
      return null;
    })(),
    // A query: its answer comes first, below.
    'span' => null,
    _ => throw StateError('unknown Span call $op'),
  };
}

/// A Span query's answer, the trace's line before the call's output.
List<String> spanAnswer(SpanProtocol s, String op) {
  if (op != 'span') return const [];
  final v = s.spanVersion;
  final version = v == null
      ? 'none'
      : '${v.hardware}\t${v.firmwareIdentifier}\t${v.major}\t${v.minor}\t${v.internalVersion}';
  final st = s.settings;
  final settings = st == null ? 'none' : '${st.channel}\t${st.group}\t${st.address}\t${st.windowTicks}';
  return ['span\t$version\t$settings'];
}

/// A Span trace through one SpanProtocol.
void replaySpan(List<String> lines) {
  final s = SpanProtocol();
  var i = 1;
  while (i < lines.length) {
    final fields = lines[i].split('\t');
    expect(fields[0], 'call', reason: 'line ${i + 1}');
    final args = fields.sublist(4);
    final got = [...spanAnswer(s, fields[1])];
    final out = spanCall(s, fields[1], int.parse(fields[2]), int.parse(fields[3]), args);
    got.addAll(outputLines(out, s.nextDeadline));
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  s.dispose();
}

/// A typed result's whole numbers, as a sample's values are written.
String typed(List<int> values) => values.map((v) => bits(v.toDouble())).join(' ');

/// A state as the trace names it: `factoryTesting` is FACTORY_TESTING.
String stateName(State state) => state.name.replaceAllMapped(RegExp('[A-Z]'), (m) => '_${m[0]}').toUpperCase();

// A Verisense on one link, and its firmware update (C ABI 20)

const verisenseCauses = {
  VerisenseCause.timeout: 'timeout',
  VerisenseCause.linkLost: 'linklost',
  VerisenseCause.unexpectedReply: 'unexpectedreply',
  VerisenseCause.refused: 'refused',
};
const verisenseSessionRequests = {
  VerisenseSessionRequest.startStreaming: 'start_streaming',
  VerisenseSessionRequest.stopStreaming: 'stop_streaming',
  VerisenseSessionRequest.writeOperationalConfig: 'write_operational_config',
};

// A Verisense session's operations (C ABI 23): the test's own codes and names, so that a code or a
// name wrong in the binding fails the replay.

/// An operation's name, as the traces give it; a debug command by its own name instead, and a hardware
/// test's with its number after.
const verisenseOperations = {
  VerisenseOperation.readCalibration: 'read_calibration',
  VerisenseOperation.writeCalibration: 'write_calibration',
  VerisenseOperation.startPpgLedTest: 'start_ppg_led_test',
  VerisenseOperation.stopPpgLedTest: 'stop_ppg_led_test',
  VerisenseOperation.debugCommand: 'debug_command',
  VerisenseOperation.factoryTestReport: 'factory_test_report',
  // from C ABI 53
  VerisenseOperation.writeProductionConfig: 'write_production_config',
  VerisenseOperation.hardwareTest: 'hardware_test',
  VerisenseOperation.enterDfuMode: 'enter_dfu_mode',
  VerisenseOperation.throughputTest: 'throughput_test',
  VerisenseOperation.uploadHubFirmware: 'upload_hub_firmware',
};

/// The debug commands: each one's code, the firmware's debug mode, and its name.
const verisenseDebugCommands = {
  VerisenseDebugCommand.eraseFlashLookupTable: (0x02, 'erase_flash_lookup_table'),
  VerisenseDebugCommand.eraseLongTermFlash: (0x04, 'erase_long_term_flash'),
  VerisenseDebugCommand.eraseShortTermFlash1: (0x05, 'erase_short_term_flash_1'),
  VerisenseDebugCommand.eraseShortTermFlash2: (0x06, 'erase_short_term_flash_2'),
  VerisenseDebugCommand.eraseOperationalConfig: (0x07, 'erase_operational_config'),
  VerisenseDebugCommand.eraseProductionConfig: (0x08, 'erase_production_config'),
  VerisenseDebugCommand.clearPendingEvents: (0x09, 'clear_pending_events'),
  VerisenseDebugCommand.eraseLoggedData: (0x0A, 'erase_logged_data'),
  VerisenseDebugCommand.loadTestLookupTable: (0x0C, 'load_test_lookup_table'),
  VerisenseDebugCommand.ledTest: (0x0D, 'led_test'),
  VerisenseDebugCommand.checkPayloadCrcErrors: (0x0F, 'check_payload_crc_errors'),
  VerisenseDebugCommand.powerProfiler: (0x11, 'power_profiler'),
  VerisenseDebugCommand.systemReset: (0x13, 'system_reset'),
  VerisenseDebugCommand.icPowerConsumptionTest: (0x14, 'ic_power_consumption_test'),
  VerisenseDebugCommand.deleteAllBonds: (0x15, 'delete_all_bonds'),
  VerisenseDebugCommand.retireFlashBlock: (0x19, 'retire_flash_block'),
};

/// A session's queries (C ABI 51) by the traces' names: the test's own table, not the binding's names.
const verisenseQueries = {
  'status': VerisenseQuery.status,
  'status2': VerisenseQuery.status2,
  'time': VerisenseQuery.time,
  'set_time': VerisenseQuery.setTime,
  'ble_link_parameters': VerisenseQuery.bleLinkParameters,
  'ble_link_optimisation': VerisenseQuery.bleLinkOptimisation,
  // from C ABI 53
  'pending_events': VerisenseQuery.pendingEvents,
  'event_log': VerisenseQuery.eventLog,
  'record_buffer_details': VerisenseQuery.recordBufferDetails,
  'rwc_schedule': VerisenseQuery.rwcSchedule,
  'flash_lookup_table': VerisenseQuery.flashLookupTable,
  'production_config': VerisenseQuery.productionConfig,
  'operational_config': VerisenseQuery.operationalConfig,
};

/// The links by their codes in the traces (C ABI 53).
const verisenseLinks = {'0': VerisenseLink.ble, '1': VerisenseLink.usb};

const ppgLedTestFailures = {
  VerisensePpgLedTestFailure.ppgComms: 'ppg-comms',
  VerisensePpgLedTestFailure.notSupported: 'not-supported',
  VerisensePpgLedTestFailure.noResponse: 'no-response',
  VerisensePpgLedTestFailure.unknown: 'unknown',
};

/// The factory test outcomes by their codes (SHIMMER_FACTORY_TEST_*).
const factoryTestOutcomes = [
  FactoryTestOutcome.complete,
  FactoryTestOutcome.refused,
  FactoryTestOutcome.unanswered,
  FactoryTestOutcome.incomplete,
  FactoryTestOutcome.linkLost,
];

/// A debug command's name as the traces give it, which must be the binding's own.
String debugCommandName(VerisenseDebugCommand command) {
  final name = verisenseDebugCommands[command]!.$2;
  expect(command.libraryName, name);
  return name;
}

/// A trace's `debugcommand` request bytes ([header][length, 2 bytes][mode][arguments]) as the
/// call's arguments: the command by its debug mode, then the first argument (one byte, or two LSB
/// first) and the second (the bytes after, LSB first); 0 where absent.
(VerisenseDebugCommand, int, int) debugCommandArguments(List<int> request) {
  int le(Iterable<int> bytes) => bytes.toList().reversed.fold(0, (n, b) => (n << 8) | b);
  final command = verisenseDebugCommands.entries
      .firstWhere((c) => c.value.$1 == request[3], orElse: () => fail('no debug command ${request[3]}'))
      .key;
  final args = request.sublist(4);
  final split = args.length < 2 ? args.length : 2;
  return (command, le(args.take(split)), le(args.skip(split)));
}

/// A Verisense session's event in the trace's form; READY's production and operational
/// configurations read from the session, which holds them until its next call.
List<String> verisenseEventLines(Event e, VerisenseSession s) {
  final message = e.message ?? '';
  switch (e.type) {
    case EventType.verisenseReady:
      final production = s.production ?? const FieldRecord([]);
      final operational = s.operational;
      return [
        'event\tready',
        'production\t${production.fields.length}',
        ...fieldLines(production),
        'operational\t${operational == null ? 'none' : hex(operational)}',
      ];
    case EventType.verisenseResult:
      final r = e.verisenseResult!;
      return ['event\tresult\t${verisenseSessionRequests[r.request]}\t${r.complete ? 1 : 0}\t${r.message}'];
    case EventType.verisenseStream:
      return ['event\tstream\t${hex(e.packet!)}'];
    case EventType.verisenseSyncData:
      return ['event\tsyncdata\t${e.verisenseSyncIndex}\t${hex(e.packet!)}'];
    case EventType.verisenseSyncResult:
      final r = e.verisenseSyncResult!;
      return ['event\tsyncresult\t${r.complete ? 1 : 0}\t${r.payloads}\t${r.message}'];
    case EventType.stateChanged:
      return ['event\tstate\t${stateName(e.state!)}'];
    case EventType.discarded:
      return ['event\tdiscarded\t$message'];
    case EventType.error:
      return ['event\terror\t${verisenseCauses[e.verisenseCause!]}\t$message'];
    // The operations' events (C ABI 23), each from its typed result, so that its reading of the
    // values is checked too.
    case EventType.verisenseCalibration:
      final c = e.verisenseCalibration!;
      return ['event\tcalibration\t${c.blocks ?? 'none'}\t${hex(c.bytes)}'];
    case EventType.verisensePpgLedTestFailed:
      final f = e.verisensePpgLedTestFailed!;
      final support = f.hasMax86xxx == null ? 'unknown' : (f.hasMax86xxx! ? '1' : '0');
      return ['event\tppgledtestfailed\t${ppgLedTestFailures[f.failure]}\t$support'];
    case EventType.verisenseDebugReply:
      final r = e.verisenseDebugReply!;
      return ['event\tdebugreply\t${debugCommandName(r.command)}\t${hex(r.bytes)}'];
    case EventType.verisensePayloadCrcErrors:
      final banks = e.verisensePayloadCrcErrors!;
      return ['event\tpayloadcrcerrors\t${banks.length}\t${banks.join(',')}'];
    case EventType.verisenseFactoryTestReportText:
      return ['event\tfactorytestreporttext\t${hex(utf8.encode(e.verisenseFactoryTestReportText!))}'];
    case EventType.verisenseFactoryTestReport:
      final r = e.verisenseFactoryTestReport!;
      final outcome = factoryTestOutcomes.indexOf(r.outcome);
      return ['event\tfactorytestreport\t$outcome\t${hex(utf8.encode(r.text))}'];
    case EventType.verisenseOperationResult:
      final r = e.verisenseOperationResult!;
      final String name;
      if (r.operation == VerisenseOperation.debugCommand) {
        name = debugCommandName(r.command!);
      } else {
        expect(r.command, isNull);
        name = verisenseOperations[r.operation]!;
      }
      if (r.operation == VerisenseOperation.hardwareTest) {
        return ['event\toperation\t${name}_${r.test!.code}\t${r.complete ? 1 : 0}\t${r.message}'];
      }
      expect(r.test, isNull);
      return ['event\toperation\t$name\t${r.complete ? 1 : 0}\t${r.message}'];
    // The three of C ABI 53.
    case EventType.verisenseThroughput:
      final t = e.verisenseThroughput!;
      final v = [t.bytes.toDouble(), t.chunks.toDouble(), t.elapsedMs.toDouble(), t.bytesPerSecond];
      return ['event\tthroughput\t${v.map(bits).join(' ')}'];
    case EventType.verisenseHubFirmwareProgress:
      final p = e.verisenseHubFirmwareProgress!;
      return ['event\thubfirmwareprogress\t${p.page}\t${p.pages}'];
    case EventType.verisenseHubFirmwareVersion:
      return ['event\thubfirmwareversion\t${e.verisenseHubFirmwareVersion}'];
    case EventType.verisenseQueryResult:
      final r = e.verisenseQueryResult!;
      expect(verisenseQueries[r.query.libraryName], r.query);
      final payload = r.payload == null ? 'none' : hex(r.payload!);
      return ['event\tquery\t${r.query.libraryName}\t${r.complete ? 1 : 0}\t$payload\t${r.message}'];
    default:
      return ['event\t${e.type.name}\t$message'];
  }
}

/// A Verisense session trace through VerisenseSession, made afresh at each `new`, and a
/// VerisenseConnectRetry.
void replayVerisenseSession(List<String> lines) {
  var s = VerisenseSession();
  VerisenseConnectRetry? retry;
  var i = 1;
  while (i < lines.length) {
    final f = lines[i].split('\t');
    expect(f[0], 'call', reason: 'line ${i + 1}');
    int t() => int.parse(f[2]);
    VerisenseOutput? out;
    var got = <String>[];
    switch (f[1]) {
      case 'connect':
        out = s.connect(monotonicMs: t());
      case 'receive':
        out = s.receive(bytes(f[3]), monotonicMs: t());
      case 'tick':
        out = s.tick(monotonicMs: t());
      case 'linklost':
        out = s.linkLost(monotonicMs: t());
      case 'start':
        out = s.startStreaming(monotonicMs: t());
      case 'stop':
        out = s.stopStreaming(monotonicMs: t());
      case 'writeconfig':
        out = s.writeOperationalConfig(bytes(f[3]), monotonicMs: t());
      case 'sync':
        out = s.sync(monotonicMs: t());
      case 'readcalibration':
        out = s.readCalibration(monotonicMs: t());
      case 'writecalibration':
        out = s.writeCalibration(bytes(f[3]), monotonicMs: t());
      case 'ppgledtest':
        out = s.max86xxxLedTest(int.parse(f[3]) != 0, monotonicMs: t());
      case 'debugcommand':
        final (command, arg0, arg1) = debugCommandArguments(bytes(f[3]));
        out = s.debugCommand(command, arg0: arg0, arg1: arg1, monotonicMs: t());
      case 'factorytestreport':
        int n(int k) => int.parse(f[k]);
        out = s.runFactoryTestReport(n(3), n(4), n(5), n(6), quietMs: n(7), monotonicMs: t());
      case 'stopfactorytestreport':
        out = s.stopFactoryTestReport(monotonicMs: t());
      case 'writeproductionconfig':
        out = s.writeProductionConfig(bytes(f[3]), monotonicMs: t());
      case 'hardwaretest':
        int n(int k) => int.parse(f[k]);
        out = s.runHardwareTest(VerisenseHardwareTest.fromCode(n(3))!, n(4), n(5), n(6), monotonicMs: t());
      case 'enterdfumode':
        out = s.enterDfuMode(verisenseLinks[f[3]]!, monotonicMs: t());
      case 'throughputtest':
        out = s.runThroughputTest(int.parse(f[3]), monotonicMs: t());
      case 'uploadhubfirmware':
        out = s.uploadHubFirmware(bytes(f[4]), verisenseLinks[f[3]]!, monotonicMs: t());
      case 'query':
        out = f[3] == 'set_time'
            ? s.setTime(int.parse(f[4]), monotonicMs: t())
            : s.query(verisenseQueries[f[3]]!, monotonicMs: t());
      case 'new':
        s.dispose();
        s = VerisenseSession();
      case 'retry':
        retry?.dispose();
        retry = VerisenseConnectRetry(retries: int.parse(f[2]));
      case 'retrybegin':
        retry!.begin();
      case 'retrycancel':
        retry!.cancel();
      case 'retryfailed':
        final cause = verisenseCauses.entries.where((c) => c.value == f[2]).firstOrNull?.key;
        got = [
          switch (retry!.failed(cause)) {
            VerisenseRetryAgain(:final retry, :final reason) => 'again\t$retry\t$reason',
            VerisenseRetryCancelled() => 'cancelled',
            VerisenseRetryGiveUp() => 'giveup',
          },
        ];
      default:
        fail('unknown call ${f[1]}');
    }
    if (out != null) {
      got = [
        for (final w in out.writes) 'write\t${w.withResponse ? 1 : 0}\t${hex(w.bytes)}',
        for (final e in out.events) ...verisenseEventLines(e, s),
        'deadline\t${s.nextDeadline ?? 'none'}',
      ];
    }
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  retry?.dispose();
  s.dispose();
}

const dfuChannels = {
  VerisenseDfuChannel.serial: 'serial',
  VerisenseDfuChannel.controlPoint: 'controlpoint',
  VerisenseDfuChannel.packet: 'packet',
  VerisenseDfuChannel.buttonless: 'buttonless',
};

/// A DFU's steps, as trace lines.
List<String> dfuStepLines(List<VerisenseDfuStep> steps) => [
  for (final step in steps)
    switch (step) {
      VerisenseDfuWrite(:final id, :final channel, :final bytes) =>
        'step\twrite\t$id\t${dfuChannels[channel]}\t${hex(bytes)}',
      VerisenseDfuProgress(:final object, :final sent, :final total) =>
        'step\tprogress\t${object == VerisenseDfuObject.initPacket ? 'init' : 'firmware'}\t$sent\t$total',
      VerisenseDfuStatus(:final text) => 'step\tstatus\t$text',
      VerisenseDfuLog(:final text) => 'step\tlog\t$text',
      VerisenseDfuFinished(outcome: final o) =>
        'step\tfinished\t${[o.complete ? 1 : 0, o.cancelled ? 1 : 0, o.transient ? 1 : 0, o.result ?? -1, o.extendedError ?? -1, o.firmwareBytes].join('\t')}\t${o.message}',
    },
];

/// A Verisense DFU trace through VerisenseDfu, made afresh at each `secure` or `buttonless`, and
/// VerisenseDfuAttempts.
void replayVerisenseDfu(List<String> lines) {
  VerisenseDfu? d;
  VerisenseDfuAttempts? attempts;
  var i = 1;
  while (i < lines.length) {
    final f = lines[i].split('\t');
    expect(f[0], 'call', reason: 'line ${i + 1}');
    int n(int k) => int.parse(f[k + 2]);
    String attemptLine() => 'attempt\t${attempts!.attempt}\t${attempts.total}';
    var got = <String>[];
    List<VerisenseDfuStep>? steps;
    switch (f[1]) {
      case 'secure':
        d?.dispose();
        d = VerisenseDfu(
          f[2] == 'serial' ? const VerisenseDfuSerial() : VerisenseDfuBle(n(1), packetGapMs: n(2)),
          initPacket: bytes(f[8]),
          image: bytes(f[9]),
          pingId: n(3),
          objectAttempts: n(4),
          requestTimeoutMs: n(5),
        );
      case 'buttonless':
        d?.dispose();
        d = VerisenseDfu.buttonless();
      case 'start':
        steps = d!.start(n(0));
      case 'received':
        steps = d!.received(bytes(f[3]), n(0));
      case 'written':
        steps = d!.written(n(0), ok: n(1) == 1, monotonicMs: n(2));
      case 'linklost':
        steps = d!.linkLost(n(0));
      case 'cancel':
        steps = d!.cancel(n(0));
      case 'tick':
        steps = d!.tick(n(0));
      case 'writesize':
        got = ['writesize\t${d!.writeSize}'];
      case 'attempts':
        attempts?.dispose();
        attempts = VerisenseDfuAttempts(
          f[2] == 'enterdfumode' ? VerisenseDfuStage.enterDfuMode : VerisenseDfuStage.transfer,
          total: n(1),
        );
        got = [attemptLine()];
      case 'attemptfailed':
        final retry = attempts!.failed(
          VerisenseDfuOutcome(complete: n(0) == 1, cancelled: n(1) == 1, transient: n(2) == 1),
        );
        got = [
          retry == null ? 'retry\tnone' : 'retry\t${retry.attempt}\t${retry.delayMs}\t${retry.status}',
          attemptLine(),
        ];
      default:
        fail('unknown call ${f[1]}');
    }
    if (steps != null) got = [...dfuStepLines(steps), 'deadline\t${d!.nextDeadline ?? 'none'}'];
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  attempts?.dispose();
  d?.dispose();
}

/// A configuration of the connected device with a trace's edits made, and the view [op] asks of it:
/// the answer line without its op.
String configView(LogAndStreamProtocol p, String op, List<String> args) {
  final c = p.editConfiguration()!;
  try {
    final edits = args[0];
    if (edits != '-') {
      for (final edit in edits.split(',')) {
        final eq = edit.indexOf('=');
        final name = edit.substring(0, eq), value = edit.substring(eq + 1);
        if (name.startsWith('sensor:')) {
          c.setSensorEnabled(name.substring(7), value != '0');
        } else if (name == 'exgmode') {
          c.setExgMode(int.parse(value));
        } else if (name == 'eventchannel') {
          c.setEventChannel(value != '0');
        } else if (name == 'audio') {
          c.setAudio(value != '0');
        } else if (name == 'sampling') {
          c.setSamplingRate(double.parse(value));
        } else {
          c.set(name, int.parse(value));
        }
      }
    }
    String join(Iterable<String> parts, String sep) {
      final j = parts.join(sep);
      return j.isEmpty ? 'none' : j;
    }

    return switch (op) {
      'sensorunavailable' => '${args[1]}\t${c.sensorUnavailable(args[1]) ?? 'none'}',
      'settinggate' => '${args[1]}\t${c.settingGate(args[1]) ?? 'none'}',
      'exgmodes' => '${c.exgMode}\t${join(c.exgModes.map((m) => m.label), '|')}\t${hex(c.bytes)}',
      _ =>
        '${join(c.rateRows.map((r) => '${r.sensor}:${bits(r.hz)}:${r.covers ? 1 : 0}'), ' ')}\t${join(c.problems, '|')}',
    };
  } finally {
    c.dispose();
  }
}
