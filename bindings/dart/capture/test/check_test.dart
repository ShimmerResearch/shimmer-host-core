// The check bindings/CAPTURE.md asks for, against the recorded sensor: every command driven, and
// failing on any error. And the recorded sensor's traces, which must be the conformance traces.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:shimmer_capture/kit/check.dart';
import 'package:shimmer_capture/kit/device.dart';
import 'package:shimmer_capture/kit/recorded.dart';

Future<String> loadTrace(String name) => File('assets/traces/$name.trace').readAsString();

void main() {
  test("the recorded sensor's traces are the conformance traces", () {
    for (final name in recordedTraces) {
      expect(
        File('assets/traces/$name.trace').readAsStringSync(),
        File('../../../conformance/traces/$name.trace').readAsStringSync(),
        reason: '$name: copy it again from conformance/traces',
      );
    }
  });

  test('every command against the recorded sensor', () async {
    final folder = Directory.systemTemp.createTempSync('shimmer-capture-check');
    final target = Target('recorded', 'Shimmer3R (recorded)', Transport.recorded, () => recordedSensor(loadTrace));
    final problems = await runCheck(target, folder, say: print);
    expect(problems, isEmpty);
    folder.deleteSync(recursive: true);
  }, timeout: const Timeout(Duration(minutes: 3)));
}
