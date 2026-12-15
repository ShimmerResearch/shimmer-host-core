// The traces' and vectors' forms: lines up to the next call, bytes as hex, doubles as their bits.

import 'dart:io';
import 'dart:typed_data';

import 'package:shimmer_host_core/shimmer_host_core.dart' show VerisenseRecord;

/// The checkout's conformance traces, a folder for each product family (conformance/README.md); `dart test` runs
/// from the package's root, bindings/dart.
const tracesPath = '../../conformance/traces';

/// Every trace's file, through the family folders, in the order of their names.
List<File> allTraceFiles() =>
    Directory(tracesPath)
        .listSync()
        .whereType<Directory>()
        .expand((d) => d.listSync().whereType<File>().where((f) => f.path.endsWith('.trace')))
        .toList()
      ..sort((a, b) => a.uri.pathSegments.last.compareTo(b.uri.pathSegments.last));

/// A trace's file by its name alone, with or without `.trace`, from whichever family's folder holds it.
File traceFile(String name) {
  final file = name.endsWith('.trace') ? name : '$name.trace';
  return allTraceFiles().firstWhere(
    (f) => f.uri.pathSegments.last == file,
    orElse: () => throw StateError('no trace $name in $tracesPath'),
  );
}

/// Where the next call's line is: the end of what the call on line [i] produced.
int nextCall(List<String> lines, int i) {
  var end = i + 1;
  while (end < lines.length && !lines[end].startsWith('call\t')) {
    end++;
  }
  return end;
}

String hex(Uint8List data) => data.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

Uint8List bytes(String hex) =>
    Uint8List.fromList([for (var i = 0; i < hex.length; i += 2) int.parse(hex.substring(i, i + 2), radix: 16)]);

String bits(double value) {
  // In two halves: a Dart int is signed, so the top bit cannot pass through one.
  final b = ByteData(8)..setFloat64(0, value);
  return b.getUint32(0).toRadixString(16).padLeft(8, '0') + b.getUint32(4).toRadixString(16).padLeft(8, '0');
}

double double_(String bits) {
  final b = ByteData(8)
    ..setUint32(0, int.parse(bits.substring(0, 8), radix: 16))
    ..setUint32(4, int.parse(bits.substring(8), radix: 16));
  return b.getFloat64(0);
}

/// A record's fields as the vectors and traces write them.
List<String> fieldLines(VerisenseRecord record) => [
  for (final f in record.fields) f.text != null ? 'text\t${f.key}\t${f.text}' : 'number\t${f.key}\t${bits(f.number!)}',
];
