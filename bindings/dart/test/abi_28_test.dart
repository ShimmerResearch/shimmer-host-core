// The calls of C ABI 30 through the Dart binding, beyond what the traces replay: the stream's time
// axis and the host views of a configuration, on the recorded Shimmer3R (GSR+, LogAndStream
// v1.01.016) the config_host_views_gsr trace's handshake leaves.

import 'dart:io';

import 'package:shimmer_logandstream/shimmer_logandstream.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const traces = '../../conformance/traces';

void main() {
  test('the timeline is none before the handshake', () {
    final p = LogAndStreamProtocol();
    final t = p.streamTimeline;
    expect(t.source, TimelineSource.none);
    expect(t.skewMs.isNaN && t.uncertaintyMs.isNaN, isTrue);
  });

  test('the host views answer for the GSR+ board', () {
    final bytesHex = File('$traces/config_host_views_gsr.trace')
        .readAsLinesSync()
        .firstWhere((l) => l.startsWith('exgmodes\t'))
        .split('\t')[3];
    final c = Configuration(bytes(bytesHex), const DeviceIdentity(
      hardwareVersion: 10,
      firmwareIdentifier: 3,
      firmwareMajor: 1,
      firmwareMinor: 1,
      firmwareInternal: 16,
      expansionBoardId: 48,
      expansionBoardRevision: 8,
      expansionBoardSpecial: 1,
    ));
    expect(c.sensorUnavailable('ecg'), contains('GSR+ (SR48)'));
    expect(c.sensorUnavailable('gsr'), isNull);
    expect(c.exgModes, isEmpty);
    expect(c.exgMode, -1);
    expect(() => c.setExgMode(0), throwsA(isA<Refused>()));
    expect(c.setExgMode(-1), isEmpty);
    final gyro = c.rateRows.singleWhere((r) => r.sensor == 'gyro');
    expect(gyro.hz, 60.0);
    expect(gyro.covers, isTrue);
    expect(c.settingGate('tcxo'), contains('firmware clears'));
    expect(c.settingGate('gyro_range'), isNull);
    c.dispose();
  });
}
