// Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through
// the Dart binding: each call made through VerisenseMessages, VerisenseOperationalConfig,
// VerisenseDataStream or VerisenseDataFile, and what it gave written back in the vectors' form,
// must be the file's lines exactly. Numbers are compared as their IEEE bits.

import 'dart:io';
import 'dart:typed_data';

import 'package:shimmer_logandstream/shimmer_logandstream.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

final vectors = Directory('../../conformance/verisense');
const verisenseHeader = 'shimmer-logandstream-verisense-vectors\t1';

void main() {
  // C ABI 19's vectors (the DFU-mode request's, firmware_update, and the calibration blob's,
  // calibration) wait for their calls in this binding, with the dock, and for lib/src/native.dart
  // regenerated from the header by tool/ffigen.dart.
  const toCome = ['firmware_update.vectors', 'calibration.vectors'];
  final names = vectors
      .listSync()
      .map((f) => f.uri.pathSegments.last)
      .where((n) => n.endsWith('.vectors') && !toCome.contains(n))
      .toList()
    ..sort();

  test('there are Verisense vectors', () => expect(names.length, 6));

  for (final name in names) {
    test(name, () {
      final lines = File('${vectors.path}/$name').readAsLinesSync();
      expect(lines.first, verisenseHeader);
      final replay = VerisenseReplay();
      var i = 1;
      while (i < lines.length) {
        final call = lines[i].split('\t');
        expect(call[0], 'call', reason: 'line ${i + 1}');
        final end = nextCall(lines, i);
        expect(replay.run(call), lines.sublist(i + 1, end), reason: 'the output of the call on line ${i + 1}');
        i = end;
      }
    });
  }
}

/// The camel-case name of a vector's snake-case one: `read_status2` is `readStatus2`.
String camelCase(String name) {
  final words = name.split('_');
  return words.first + words.skip(1).map((w) => w.isEmpty ? w : w[0].toUpperCase() + w.substring(1)).join();
}

/// A request by the name the vectors give it, through the method a host would call.
Uint8List verisenseRequest(VerisenseMessages m, String name, int timeMs, Uint8List data) => switch (name) {
  'write_time' => m.writeTime(timeMs),
  'write_production_config' => m.writeProductionConfig(data),
  'write_operational_config' => m.writeOperationalConfig(data),
  'read_ble_link_parameters' => m.readBleLinkParameters(data.isEmpty ? null : data),
  'write_ble_link_optimisation' => m.writeBleLinkOptimisation(data.isEmpty ? null : data),
  _ => m.request(VerisenseRequest.values.byName(camelCase(name))),
};

/// A record's fields as the vectors write them.
List<String> fieldLines(VerisenseRecord record) => [
  for (final f in record.fields) f.text != null ? 'text\t${f.key}\t${f.text}' : 'number\t${f.key}\t${bits(f.number!)}',
];

String allBits(List<double> values) => values.map(bits).join(' ');

/// A block as the vectors write it: its fields, its channels, its times, its values channel by
/// channel.
List<String> blockLines(VerisenseDataBlock b) => [
  ...fieldLines(b.fields),
  for (final c in b.channels) 'channel\t${c.name}\t${c.units}\t${c.hasRaw ? 1 : 0}',
  'times\t${allBits(b.times)}',
  'calibrated\t${allBits(b.calibrated.expand((v) => v).toList())}',
  'raw\t${allBits(b.raw.expand((v) => v).toList())}',
];

/// A file as the vectors write it: each payload's fields and blocks, then each problem's fields.
List<String> fileLines(int i, VerisenseDataFile f) => [
  'file\t$i',
  for (final (p, payload) in f.payloads.indexed) ...[
    'payload\t$p',
    ...fieldLines(payload.fields),
    for (final (n, block) in payload.blocks.indexed) ...['block\t$n', ...blockLines(block)],
  ],
  for (final (k, problem) in f.problems.indexed) ...['problem\t$k', ...fieldLines(problem)],
];

/// A change's outcome as the vectors write it: ok and its notes, or why it was refused; the bytes.
List<String> changedLines(VerisenseOperationalConfig c, List<String> Function() change) {
  List<String> lines;
  try {
    lines = ['ok', ...change().map((n) => 'note\t$n')];
  } on Refused catch (e) {
    lines = ['refused\t${e.reason}'];
  }
  return [...lines, 'bytes\t${hex(c.bytes)}'];
}

VerisenseBoard board(List<String> call) {
  final n = call.sublist(2, 7).map(int.parse).toList();
  return VerisenseBoard(
    hardwareMajor: n[0],
    hardwareMinor: n[1],
    firmwareMajor: n[2],
    firmwareMinor: n[3],
    firmwareInternal: n[4],
  );
}

/// One file's objects: the messages for the whole file, a configuration from each config call to
/// the next, a stream from each stream call, and the files read since each files call.
final class VerisenseReplay {
  final m = VerisenseMessages();
  VerisenseOperationalConfig? config;
  VerisenseDataStream? stream;
  List<Uint8List> files = [];

  List<String> run(List<String> call) {
    switch (call[1]) {
      case 'request':
        try {
          return ['request\t${hex(verisenseRequest(m, call[2], int.parse(call[3]), bytes(call[4])))}'];
        } on Refused catch (e) {
          return ['refused\t${e.reason}'];
        }
      case 'receive':
        return [
          for (final r in m.receive(bytes(call[2])))
            switch (r) {
              VerisenseMessage(:final header, :final payload) =>
                'message\t${header.toRadixString(16).padLeft(2, '0')}\t${hex(payload)}',
              VerisenseDropped(:final count) => 'dropped\t$count',
            },
        ];
      case 'reset':
        m.reset();
        return [];
      case 'payload':
        final VerisensePayload p;
        try {
          p = m.parsePayload(VerisensePayloadKind.values.byName(camelCase(call[2])), bytes(call[3]));
        } on Refused catch (e) {
          return ['refused\t${e.reason}'];
        }
        return [
          for (final (i, record) in [p.fields, ...p.entries].indexed) ...['record\t$i', ...fieldLines(record)],
        ];
      case 'crccheck':
        return ['crccheck\t${VerisenseMessages.crcCheck(bytes(call[2])) ? 1 : 0}'];
      case 'config':
        config = null;
        final VerisenseOperationalConfig c;
        try {
          c = VerisenseOperationalConfig(bytes(call[7]), board(call));
        } on InvalidArgument {
          return ['config\tnone'];
        }
        config = c;
        return [
          'bytes\t${hex(c.bytes)}',
          for (final s in c.settings) ...[
            'setting\t${s.key}\t${s.label}\t${c.get(s.key)}',
            for (final o in s.options) 'option\t${o.value}\t${o.label}',
          ],
          for (final key in c.sensors) 'sensor\t$key\t${c.sensorEnabled(key) ? 1 : 0}',
        ];
      case 'set':
        final c = config!;
        return changedLines(c, () => c.set(call[2], int.parse(call[3])));
      case 'get':
        try {
          return ['value\t${config!.get(call[2])}'];
        } on Refused catch (e) {
          return ['refused\t${e.reason}'];
        }
      case 'sensor':
        final c = config!;
        return changedLines(c, () => c.setSensorEnabled(call[2], call[3] == '1'));
      case 'stream':
        final made = VerisenseOperationalConfig(bytes(call[7]), board(call));
        stream = VerisenseDataStream(made);
        made.dispose();
        return [];
      case 'decode':
        try {
          return blockLines(stream!.decode(bytes(call[2])));
        } on Refused catch (e) {
          return ['refused\t${e.reason}'];
        }
      case 'files':
        files = [];
        return [];
      case 'read':
        files.add(bytes(call[2]));
        return fileLines(files.length - 1, VerisenseDataFile.read(files.last));
      case 'recover':
        return [for (final (i, f) in VerisenseDataFile.recoverRtc(files).indexed) ...fileLines(i, f)];
      default:
        fail('unknown call ${call[1]}');
    }
  }
}
