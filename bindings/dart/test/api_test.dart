// The Dart binding's own behaviour, beyond what the traces cover: as the Swift binding's
// APITests.swift and the Python binding's tests check it.

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const mono = 1000;
const wall = 1790960000000;

/// Replays a trace's handshake into [p], up to its first [stop] call; that call's argument.
String? handshake(LogAndStreamProtocol p, String trace, String stop) {
  for (final line in File('../../conformance/traces/$trace').readAsLinesSync()) {
    final call = line.split('\t');
    if (call[0] != 'call') continue;
    final m = int.parse(call[2]), w = int.parse(call[3]);
    switch (call[1]) {
      case final op when op == stop:
        return call.length > 4 ? call[4] : null;
      case 'connect':
        p.connect(monotonicMs: m, wallMs: w);
      case 'receive':
        p.receive(bytes(call[4]), monotonicMs: m, wallMs: w);
      case 'tick':
        p.tick(monotonicMs: m, wallMs: w);
      default:
        fail('the handshake of $trace calls ${call[1]}');
    }
  }
  fail('$trace never calls $stop');
}

void main() {
  group('protocol', () {
    test('the library is the version this binding was built for', () {
      expect(libraryVersion(), '0.1.0');
      // The ABI this binding covers: a new one needs the binding brought up to it.
      expect(libraryAbiVersion(), 50);
    });

    test('the sensor clock time is off until turned on, and nothing is placed before a stream', () {
      // C ABI 32: off by default; setting it sends nothing.
      final p = LogAndStreamProtocol();
      expect(p.sensorClockTime, isFalse);
      expect(p.timeline, isNull);
      p.sensorClockTime = true;
      expect(p.sensorClockTime, isTrue);
      expect(p.nextDeadline, isNull, reason: 'setting it sends nothing');
      expect(p.timeline, isNull);
      p.sensorClockTime = false;
      expect(p.sensorClockTime, isFalse);
    });

    test('a new protocol is disconnected with nothing pending', () {
      final p = LogAndStreamProtocol();
      expect(p.state, State.disconnected);
      expect(p.nextDeadline, isNull);
      expect(p.samplingRate, isNaN);
      expect(p.channels, isEmpty);
      expect(p.configuration, isEmpty);
      expect(p.deviceIdentity, isNull);
      expect(p.macAddress, isNull);
      expect(p.editConfiguration(), isNull);
    });

    test('the handshake starts on the monotonic clock', () {
      final p = LogAndStreamProtocol();
      expect(p.connect(monotonicMs: mono, wallMs: wall).writes, isEmpty);
      expect(p.nextDeadline, mono + 300);
      // A day on the wall clock is not 300 ms on the monotonic one.
      expect(p.tick(monotonicMs: mono + 299, wallMs: wall + 86400000).isEmpty, isTrue);
      expect(p.tick(monotonicMs: mono + 300, wallMs: wall).writes, [
        [0x3F],
      ]);
    });

    test('the clocks default to now', () {
      final p = LogAndStreamProtocol();
      final before = monotonicMs();
      p.connect();
      final deadline = p.nextDeadline!;
      expect(deadline, inInclusiveRange(before + 300, monotonicMs() + 300));
      expect((wallMs() - DateTime.now().millisecondsSinceEpoch).abs(), lessThan(1000));
    });

    test('a link-lost reason comes back as given', () {
      final p = LogAndStreamProtocol();
      p.connect(monotonicMs: mono, wallMs: wall);
      const reason = 'the peripheral disconnected — Gerät außer Reichweite';
      final out = p.linkLost(reason, monotonicMs: mono + 10, wallMs: wall + 10);
      expect(out.events.first.type, EventType.linkLost);
      expect(out.events.first.message, reason);
      expect(p.state, State.disconnected);
    });

    test('logging asked for before the handshake is refused unsent', () {
      final p = LogAndStreamProtocol();
      p.connect(monotonicMs: mono, wallMs: wall);
      final out = p.stopLogging(monotonicMs: mono + 10, wallMs: wall + 10);
      expect(out.writes, isEmpty);
      expect(out.events.first.type, EventType.discarded);
      expect(out.events.first.message, 'stop_logging() not sent; called in state Connecting');
      expect(p.state, State.connecting);
    });

    test('a factory test ends with its report', () {
      // The chips suite after the recorded handshake: the result, its outcome and the report.
      final p = LogAndStreamProtocol();
      handshake(p, 'logandstream/factory_test_chips_pass.trace', 'factorytest');
      // The device's status is read first (C ABI 19); an idle device is then sent the test.
      expect(p.startFactoryTest(2, monotonicMs: 4000, wallMs: 1790960003000).writes, [
        [0x72],
      ]);
      expect(p.state, State.factoryTesting);
      expect(p.receive([0xFF, 0x8A, 0x71, 0x24, 0x00, 0xBC], monotonicMs: 4000, wallMs: 1790960003000).writes, [
        [0xA8, 0x02],
      ]);
      const report =
          '//**************************** TEST START ************************************//\r\n'
          '\r\nOverall Result = PASS\r\n'
          '//***************************** TEST END *************************************//\r\n';
      final out = p.receive([0xFF, 0xF4, ...utf8.encode(report)], monotonicMs: 4030, wallMs: 1790960003030);
      final result = out.events.firstWhere((e) => e.type == EventType.factoryTestResult).factoryTest!;
      expect(result.report, report);
      expect(result.complete, isTrue);
      expect(result.outcome, FactoryTestOutcome.complete);
      expect(result.suite, 2);
      expect(result.verdict, FactoryTestVerdict.pass);
      expect(result.failureMask, 0);
      expect(p.state, State.ready);
    });

    test('a host reads the MAC address after the handshake', () {
      final p = LogAndStreamProtocol();
      handshake(p, 'logandstream/bt_version_read.trace', 'readbtversion');
      expect(p.macAddress, 'E747AA7D2F31');
    });

    test('a calibration of the wrong size is not passed on', () {
      final p = LogAndStreamProtocol();
      expect(
        () =>
            p.writeCalibration(sensorId: 2, range: 0, offset: [0, 0, 0], sensitivity: [1, 1, 1], alignment: [1, 0, 0]),
        throwsA(isA<InvalidArgument>().having((e) => e.what, 'what', "a calibration's alignment is 9 values, not 3")),
      );
    });

    test('a host reads the configuration and the device it came from', () {
      // In this trace, the handshake's configuration is then written back unchanged.
      final p = LogAndStreamProtocol();
      final written = handshake(p, 'logandstream/config_bytes_unchanged.trace', 'writeconfig')!;
      expect(p.configuration.length, 384);
      expect(p.configuration, bytes(written));
      expect(p.deviceIdentity.toString(), 'hardware 10, firmware 3 v1.01.016, expansion board SR48-8-1');
      expect(p.samplingRate, 51.2);
      expect(p.channelIndex('Timestamp', format: Format.raw), isNotNull);
      expect(p.channelIndex('No such channel'), isNull);
    });

    test('a disposed protocol says so', () {
      final p = LogAndStreamProtocol()..dispose();
      p.dispose(); // twice does nothing
      expect(() => p.connect(), throwsStateError);
    });
  });

  group('configuration', () {
    late LogAndStreamProtocol p;
    late Uint8List held;
    late Configuration config;

    setUp(() {
      p = LogAndStreamProtocol();
      held = bytes(handshake(p, 'logandstream/config_bytes_unchanged.trace', 'writeconfig')!);
      config = p.editConfiguration()!;
    });

    test("a connected device's configuration is the bytes it holds", () {
      expect(config.bytes, held);
      expect(config.samplingRate, 51.2);
      expect(config.problems, isEmpty);
    });

    test('a range set reads back', () {
      final gsrRange = config.settings.firstWhere((s) => s.key == 'gsr_range');
      expect(gsrRange.label, 'GSR Range');
      expect(gsrRange.isText, isFalse);
      expect(gsrRange.readOnly, isNull);
      // The Java driver's labels, with the ohm sign (U+2126).
      expect(gsrRange.options.map((o) => o.value), [0, 1, 2, 3, 4]);
      expect(gsrRange.options.map((o) => o.label), [
        '8kΩ to 63kΩ',
        '63kΩ to 220kΩ',
        '220kΩ to 680kΩ',
        '680kΩ to 4.7MΩ',
        'Auto Range',
      ]);
      expect(config.get('gsr_range'), 4);
      config.set('gsr_range', 1);
      expect(config.get('gsr_range'), 1);
      expect(config.bytes, isNot(held));
      expect(config.bytes.length, 384);
    });

    test('a refused change says why and changes nothing', () {
      expect(
        () => config.set('no_such_setting', 1),
        throwsA(isA<Refused>().having((e) => e.reason, 'reason', isNotEmpty)),
      );
      expect(() => config.sensorEnabled('no_such_sensor'), throwsA(isA<Refused>()));
      expect(config.bytes, held);
    });

    test("a sensor turned on follows the driver's rules", () {
      expect(config.sensors, contains('gsr'));
      expect(config.sensorEnabled('gsr'), isFalse);
      config.setSensorEnabled('gsr', true);
      expect(config.sensorEnabled('gsr'), isTrue);
      expect(config.bytes, isNot(held));
    });

    test('bytes read some other way are edited the same', () {
      final identity = p.deviceIdentity!;
      final copy = Configuration(held, identity);
      expect(copy.bytes, held);
      expect(copy.samplingRate, 51.2);
      expect(() => Configuration([1, 2, 3], identity), throwsA(isA<InvalidArgument>()));
    });
  });

  group('SD data file', () {
    const sd = '../../tests/data/sd';

    test('a whole recording is read in chunks', () {
      final f = SdDataFile();
      final file = File('$sd/shimmer3_imu_gsr_bmp280_15min.bin').readAsBytesSync();
      var samples = 0;
      int? ticks;
      double? first;
      for (var start = 0; start < file.length; start += 1 << 16) {
        final end = start + (1 << 16) < file.length ? start + (1 << 16) : file.length;
        for (final e in f.receive(Uint8List.sublistView(file, start, end))) {
          if (e.type == EventType.initialised) {
            expect(e.message, startsWith('Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.005, 102.4 Hz'));
            ticks = f.channelIndex('Timestamp', format: Format.raw);
          } else if (e.type == EventType.sample) {
            first ??= e.values[ticks!];
            samples++;
          }
        }
      }
      expect(f.finish(), isEmpty);
      expect(samples, 93994);
      expect(f.records, 93994);
      expect(f.droppedRecords, 0);
      expect(f.samplingRate, 102.4);
      // Its clock was never set: no real-time channel.
      expect(f.channelIndex('RealTime'), isNull);
      // The first record on its own counter time (DEV-1095): 1814 ticks before the header's.
      expect(first, 1422600 - 1814);
    });

    test('a file logged with SD sync throws and points to Consensys', () {
      final data = File('$sd/shimmer3_gsr_ppg.bin').readAsBytesSync();
      data[16] |= 0x04; // SDH_TIME_SYNC
      final f = SdDataFile();
      expect(
        () => f.receive(data),
        throwsA(
          isA<SdDataFileException>()
              .having((e) => e.message, 'message', allOf(contains('SD sync'), contains('import it with Consensys')))
              .having((e) => e.eventsBefore, 'eventsBefore', isEmpty),
        ),
      );
      expect(f.receive(data), isEmpty, reason: 'nothing more is read after the error');
      expect(f.channels, isEmpty);
    });
  });

  group('reconnecting after a lost link (C ABI 33)', () {
    test('the default policy tries 1 s after the loss, allows a try 30 s, and waits 2 s after it', () {
      // The traces make every reconnect with a policy; this is the core's default one.
      final r = Reconnector(0);
      expect(r.nextDeadline, 1000);
      expect(r.tick(999), isEmpty);
      final start = r.tick(1000);
      expect(start, hasLength(1));
      expect((start.single as ReconnectStartAttempt).attempt, 1);
      expect(r.nextDeadline, 31000);
      final failed = r.attemptFailed(1, 1500).single as ReconnectAttemptFailed;
      expect([failed.attempt, failed.timedOut, failed.nextDelayMs], [1, false, 2000]);
      expect(r.nextDeadline, 3500);
      final cancelled = r.cancel().single as ReconnectFinished;
      expect(cancelled.outcome, ReconnectOutcome.cancelled);
      expect(r.nextDeadline, isNull);
      expect(r.cancel(), isEmpty, reason: 'it is over');
      r.dispose();
      expect(() => r.tick(5000), throwsStateError);
    });

    test('with no status read after the reconnect, a stream comes back without a second log', () {
      expect(planStreamResume(streamingBefore: true, sdLoggingBefore: true), StreamResumeAction.startStreaming);
      expect(planStreamResume(streamingBefore: false, sdLoggingBefore: true), StreamResumeAction.none);
    });
  });
}
