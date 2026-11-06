// Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
// Dart binding: each call made through LogAndStreamProtocol, or for an SD trace through
// SdDataFile, or for a module update trace through If820Update, and what it produced written back
// in the trace's form, must be the trace's lines exactly. Values are compared as their IEEE bits.

import 'dart:convert';
import 'dart:io';

import 'package:shimmer_logandstream/shimmer_logandstream.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

/// The checkout's traces; `dart test` runs from the package's root, bindings/dart.
final traces = Directory('../../conformance/traces');
const header = 'shimmer-logandstream-trace\t1';
const sdHeader = 'shimmer-logandstream-sd-trace\t1';
const if820Header = 'shimmer-logandstream-if820-trace\t1';

void main() {
  // The dock's traces (dock_*, C ABI 17) and the bases' (smart_dock_*, C ABI 18) wait for the dock in
  // this binding; C ABI 19's (the SD sessions', sd_session_*; the factory test reports',
  // factory_report_*; and streaming and logging together, streaming_and_logging_*) and C ABI 20's (a
  // Verisense's sessions', verisense_session_*, and firmware updates', verisense_dfu_*) wait for their
  // calls; and all for lib/src/native.dart regenerated from the header by tool/ffigen.dart.
  const toCome = [
    'dock_',
    'smart_dock_',
    'sd_session_',
    'factory_report_',
    'streaming_and_logging_',
    'verisense_session_',
    'verisense_dfu_',
  ];
  final names = traces
      .listSync()
      .map((f) => f.uri.pathSegments.last)
      .where((n) => n.endsWith('.trace') && !toCome.any(n.startsWith))
      .toList()
    ..sort();

  test('there are traces', () {
    expect(names.length, greaterThanOrEqualTo(20));
    expect(names.where((n) => n.startsWith('sd_')).length, greaterThanOrEqualTo(7));
  });

  for (final name in names) {
    test(name, () => replay(File('${traces.path}/$name').readAsLinesSync()));
  }
}

void replay(List<String> lines) {
  if (lines.first == sdHeader) return replaySdDataFile(lines);
  if (lines.first == if820Header) return replayIf820Update(lines);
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
    'startlogging' => p.startLogging(monotonicMs: m, wallMs: w),
    'stoplogging' => p.stopLogging(monotonicMs: m, wallMs: w),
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
    try {
      final events = fields[1] == 'receive' ? f.receive(bytes(fields[2])) : f.finish();
      got = eventLines(events, f.channels);
    } on SdDataFileException catch (e) {
      got = [...eventLines(e.eventsBefore, f.channels), 'event\terror\t${e.message}'];
    }
    got.add('records\t${f.records}\t${f.droppedRecords}');
    final end = nextCall(lines, i);
    expect(got, lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
    i = end;
  }
  f.dispose();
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
      case EventType.realTimeClock:
        lines.add('event\tclock\t$values');
      case EventType.loggingResult:
        lines.add('event\tloggingresult\t$values\t$message');
      case EventType.factoryTestResult:
        lines.add('event\tfactorytest\t$values\t${hex(utf8.encode(message))}');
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
    }
  }
  return lines;
}

/// A state as the trace names it: `factoryTesting` is FACTORY_TESTING.
String stateName(State state) => state.name.replaceAllMapped(RegExp('[A-Z]'), (m) => '_${m[0]}').toUpperCase();
