// Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through
// the Dart binding: each call made through VerisenseMessages, VerisenseOperationalConfig,
// VerisenseDataStream, VerisenseDataFile, VerisenseCalibration or VerisenseUtilities, and what it
// gave written back in the vectors' form, must be the file's lines exactly. Numbers are compared as
// their IEEE bits.

import 'dart:io';
import 'dart:typed_data';

import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:shimmer_host_core/verisense.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

final vectors = Directory('../../conformance/verisense');
const verisenseHeader = 'shimmer-host-core-verisense-vectors\t1';

void main() {
  final names = vectors.listSync().map((f) => f.uri.pathSegments.last).where((n) => n.endsWith('.vectors')).toList()
    ..sort();

  test('there are Verisense vectors', () => expect(names.length, 9));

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

  /// The calibration a parse or seed last read (null after a refusal), and the one the files read
  /// with.
  VerisenseCalibration? calibration;
  VerisenseCalibration? filesCalibration;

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
      case 'ppgneedshub':
        return ['ppgneedshub	${config!.ppgNeedsAlgorithmHub ? 1 : 0}'];
      case 'hubissues':
        final issues = config!.algorithmHubIssues();
        return ['issues	${issues.length}', for (final i in issues) 'issue	${i.key}	${i.message}'];
      case 'stream':
        stream?.dispose();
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
        filesCalibration = null;
        return [];
      case 'read':
        files.add(bytes(call[2]));
        return fileLines(files.length - 1, VerisenseDataFile.read(files.last, calibration: filesCalibration));
      case 'recover':
        return [
          for (final (i, f) in VerisenseDataFile.recoverRtc(files, calibration: filesCalibration).indexed)
            ...fileLines(i, f),
        ];
      default:
        return runAbi20(call) ?? runAbi23(call) ?? fail('unknown call ${call[1]}');
    }
  }

  /// The C ABI 20 calls: the firmware update's way in and the calibration blob. Null for another.
  List<String>? runAbi20(List<String> call) {
    int n(int k) => int.parse(call[k]);
    switch (call[1]) {
      case 'usbdfurefused':
        return ['usbdfurefused\t${VerisenseDfu.usbDfuRefused(int.parse(call[2], radix: 16)) ? 1 : 0}'];
      case 'calibration':
        calibration = null;
        return [];
      case 'parsecalibration':
        calibration = null;
        try {
          final c = VerisenseCalibration(bytes(call[2]));
          calibration = c;
          return calibrationLines(c);
        } on Refused catch (e) {
          return ['refused\t${e.reason}'];
        }
      case 'seed':
        final c = VerisenseCalibration.seed(board(call));
        calibration = c;
        return calibrationLines(c);
      case 'imu':
        final imu = calibration?.imu(n(2), n(3));
        return [
          imu == null ? 'imu\tnone' : 'imu\t${allBits([...imu.bias, ...imu.sensitivity, ...imu.alignment])}',
        ];
      case 'calibrationcrc':
        return ['crc\t${VerisenseCalibration.crc(bytes(call[2]))}'];
      case 'calibrationsensors':
        return ['sensors\t${VerisenseCalibration.sensors(n(2), n(3)).join('\t')}'];
      case 'hasblob':
        return ['hasblob\t${VerisenseCalibration.firmwareHasBlob(n(2), n(3), n(4)) ? 1 : 0}'];
      case 'streamcalibration':
        stream!.setCalibration(call[2] == '1' ? calibration : null);
        return [];
      case 'filescalibration':
        filesCalibration = call[2] == '1' ? calibration : null;
        return [];
      default:
        return null;
    }
  }

  /// The C ABI 23 calls: a host's utilities, through VerisenseUtilities, each giving one line. Null
  /// for another.
  List<String>? runAbi23(List<String> call) {
    int n(int k) => int.parse(call[k]);
    // The text a call gave, or why the library refused it.
    String given(String what, String Function() text) {
      try {
        return '$what\t${text()}';
      } on Refused catch (e) {
        return 'refused\t${e.reason}';
      }
    }

    final String line;
    switch (call[1]) {
      case 'pairingpin':
        line = given('pin', () => VerisenseUtilities.pairingPin(call[2]));
      case 'defaultpasskey':
        line = 'passkey\t${VerisenseUtilities.defaultPasskeyForId(call[2]) ?? 'none'}';
      case 'parsename':
        final name = VerisenseUtilities.parseAdvertisedName(call[2]);
        line = name == null ? 'name\tnone' : 'name\t${name.prefix}\t${name.passkeyId}\t${name.uniqueId}';
      case 'buildname':
        line = 'name\t${VerisenseUtilities.buildAdvertisedName(call[2], call[3], call[4]) ?? 'none'}';
      case 'macid':
        line = 'macid\t${VerisenseUtilities.macIdFromName(call[2]) ?? 'none'}';
      case 'filetag':
        line = given('filetag', () => VerisenseUtilities.deviceFileTag(call[2]));
      case 'binaryfilename':
        line = given('filename', () => VerisenseUtilities.uploadBinaryFileName(n(2), n(3)));
      case 'calibrationfilename':
        line = given('filename', () => VerisenseUtilities.calibrationFileName(n(2), n(3)));
      case 'csvfilename':
        line = given('filename', () => VerisenseUtilities.parsedCsvFileName(n(2), call[3], n(4)));
      case 'folders':
        line = [
          'folders',
          VerisenseUtilities.binaryFiles,
          VerisenseUtilities.calibrationParameters,
          VerisenseUtilities.sensorCalibration,
        ].join('\t');
      case 'sensorfolders':
        line = given('segments', () => VerisenseUtilities.sensorFolderSegments(call[2], call[3], call[4]).join('\t'));
      case 'duplicate':
        line = given('filename', () => VerisenseUtilities.applyDuplicateSuffix(call[2], n(3)));
      case 'nextavailable':
        line = given('filename', () => VerisenseUtilities.nextAvailableDuplicateFileName(call[2], call.sublist(3)));
      case 'chargerstatus':
        line = 'charger\t${VerisenseUtilities.chargerStatusText(n(2), n(3), n(4), n(5))}';
      case 'firmwaretext':
        line = given('firmware', () => VerisenseUtilities.firmwareVersionText(n(2), n(3), n(4)));
      default:
        return null;
    }
    return [line];
  }
}

/// A calibration as the vectors write it: its bytes, its header's values, each block's values and
/// data.
List<String> calibrationLines(VerisenseCalibration c) {
  final h = c.header;
  final header = [
    h.formatVersion,
    h.board.hardwareMajor,
    h.board.hardwareMinor,
    h.board.firmwareMajor,
    h.board.firmwareMinor,
    h.board.firmwareInternal,
    h.reserved,
  ].map((v) => v.toDouble()).toList();
  return [
    'bytes\t${hex(c.bytes)}',
    'header\t${allBits(header)}',
    for (final (i, b) in c.blocks.indexed)
      'block\t$i\t${allBits([b.sensorId, b.range, b.quality, b.timeS].map((v) => v.toDouble()).toList())}\t${hex(b.data)}',
  ];
}
