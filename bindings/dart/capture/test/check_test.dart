// The check bindings/CAPTURE.md asks for, against the recorded sensor: every command driven, and
// failing on any error, the event markers and audio view before any other configuration write. And
// the recorded sensor's traces, which must be the conformance traces.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:shimmer_capture/kit/check.dart';
import 'package:shimmer_capture/kit/device.dart';
import 'package:shimmer_capture/kit/recorded.dart';

import 'conformance_traces.dart';

Future<String> loadTrace(String name) => File('assets/traces/$name.trace').readAsString();

void main() {
  test("the recorded sensor's traces are the conformance traces", () {
    for (final name in recordedTraces) {
      expect(
        File('assets/traces/$name.trace').readAsStringSync(),
        conformanceTrace(name).readAsStringSync(),
        reason: '$name: copy it again from conformance/traces',
      );
    }
  });

  test('every command against the recorded sensor', () async {
    final folder = Directory.systemTemp.createTempSync('shimmer-capture-check');
    final target = Target('recorded', 'Shimmer3R (recorded)', Transport.recorded, () => recordedSensor(loadTrace));
    final List<String> lines = [];
    const void Function(Object? line) show = print;
    final problems = await runCheck(
      target,
      folder,
      say: (String line) {
        show(line);
        lines.add(line);
      },
    );
    expect(problems, isEmpty);
    // The event markers and audio view's step, each part passed, and before the sampling rate's write.
    int at(String start) => lines.indexWhere((String l) => l.startsWith(start));
    final List<int> steps = [
      at('ok   event markers and audio: the firmware has event markers yes, audio recording yes'),
      at('ok   event markers and audio: Button Mode, Record TTL Input and Audio Recording written (2 bytes'),
      at('ok   event markers on: '),
      at('ok   event status: '),
      at('ok   audio status: '),
      at('ok   event markers off: '),
      at('ok   write the sampling rate'),
    ];
    expect(steps.every((int i) => i >= 0), isTrue, reason: '$steps');
    expect(steps, orderedEquals([...steps]..sort()));
    // The platform that wrote the name record; the module by the library's label, in the event log
    // once, with its own text after it; the module image chosen, with its CRC-32.
    for (final String start in [
      'ok   names: Written by: Shimmer3R',
      'ok   Bluetooth module: IF820 v',
      'ok   the module image chosen: if820.bin, 1.3 KB, CRC-32 5d8caf24',
    ]) {
      expect(at(start), greaterThanOrEqualTo(0), reason: start);
    }
    final List<String> module = lines.where((String l) => l.contains('CYW20820')).toList();
    expect(module, hasLength(1), reason: '$module');
    expect(module.single, allOf(contains('Bluetooth module: IF820 v'), contains(' (CYW20820 ')));
    folder.deleteSync(recursive: true);
  }, timeout: const Timeout(Duration(minutes: 3)));
}
