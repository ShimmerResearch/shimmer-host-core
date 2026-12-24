// The calls of C ABI 23 through the Dart binding, beyond what the traces and vectors replay: a
// Verisense session's operations, what they refuse and their events read as fields; the button
// mode in two parts; and a host's Verisense utilities, what they refuse and the library's reasons.
// The same checks as the library's own tests of its C ABI.

import 'dart:io';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:shimmer_host_core/verisense.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const traces = '../../conformance/traces';

/// The calls of a Verisense session trace on one session, up to its first `new`: the session, and
/// every event.
(VerisenseSession, List<Event>) afterVerisenseTrace(String name) {
  final s = VerisenseSession();
  final events = <Event>[];
  for (final line in File('$traces/$name').readAsLinesSync()) {
    final call = line.split('\t');
    if (call[0] != 'call') continue;
    if (call[1] == 'new') break;
    final t = int.parse(call[2]);
    int n(int k) => int.parse(call[k]);
    final out = switch (call[1]) {
      'connect' => s.connect(monotonicMs: t),
      'receive' => s.receive(bytes(call[3]), monotonicMs: t),
      'tick' => s.tick(monotonicMs: t),
      'linklost' => s.linkLost(monotonicMs: t),
      'readcalibration' => s.readCalibration(monotonicMs: t),
      'ppgledtest' => s.max86xxxLedTest(n(3) != 0, monotonicMs: t),
      'debugcommand' => () {
        // [header][length, 2 bytes][mode][arguments]: the arguments LSB first.
        final request = bytes(call[3]);
        final command = VerisenseDebugCommand.values.firstWhere((c) => c.code == request[3]);
        final args = request.sublist(4);
        int le(Iterable<int> b) => b.toList().reversed.fold(0, (v, x) => (v << 8) | x);
        final split = args.length < 2 ? args.length : 2;
        return s.debugCommand(command, arg0: le(args.take(split)), arg1: le(args.skip(split)), monotonicMs: t);
      }(),
      'factorytestreport' => s.runFactoryTestReport(n(3), n(4), n(5), n(6), quietMs: n(7), monotonicMs: t),
      _ => fail('$name calls ${call[1]}'),
    };
    events.addAll(out.events);
  }
  return (s, events);
}

/// An operation's result as a record, to compare whole.
(VerisenseOperation, VerisenseDebugCommand?, bool, String) resultOf(VerisenseOperationResult r) =>
    (r.operation, r.command, r.complete, r.message);

Matcher invalid(String what) => throwsA(isA<InvalidArgument>().having((e) => e.what, 'what', what));

Matcher refused(String why) => throwsA(isA<Refused>().having((e) => e.reason, 'reason', why));

void main() {
  group("a Verisense session's operations (C ABI 23)", () {
    test("their codes, names and limits are the library's", () {
      expect(VerisenseSession.payloadCrcCheckMost, 4);
      expect(VerisenseSession.reportQuietMs, 120000);
      expect(VerisenseSession.reportQuietMinMs, 1000);
      expect(VerisenseOperation.values.map((o) => (o.code, o.libraryName)), [
        (0, 'read_calibration'),
        (1, 'write_calibration'),
        (2, 'start_ppg_led_test'),
        (3, 'stop_ppg_led_test'),
        (4, 'debug_command'),
        (5, 'factory_test_report'),
        // from C ABI 53
        (6, 'write_production_config'),
        (7, 'hardware_test'),
        (8, 'enter_dfu_mode'),
        (9, 'throughput_test'),
        (10, 'upload_hub_firmware'),
      ]);
      expect(VerisensePpgLedTestFailure.values.map((f) => (f.code, f.libraryName)), [
        (0, 'ppg-comms'),
        (1, 'not-supported'),
        (2, 'no-response'),
        (3, 'unknown'),
      ]);
      expect(VerisenseDebugCommand.ledTest.code, 0x0D);
      expect(VerisenseDebugCommand.ledTest.libraryName, 'led_test');
    });

    test('they refuse what they cannot take, and leave the session as it was', () {
      final s = VerisenseSession();
      const led = "led_test's arguments out of their range: 256 and 0";
      expect(() => s.debugCommand(VerisenseDebugCommand.ledTest, arg0: 256, monotonicMs: 0), invalid(led));
      for (final (arg0, arg1) in [(65536, 0), (0, 65536), (-1, 0), (0, 1 << 32)]) {
        expect(
          () => s.debugCommand(VerisenseDebugCommand.icPowerConsumptionTest, arg0: arg0, arg1: arg1, monotonicMs: 0),
          throwsA(isA<InvalidArgument>()),
          reason: '$arg0, $arg1',
        );
      }
      const versions = [(256, 9, 0, 0), (68, 256, 0, 0), (68, 9, 65536, 0), (68, 9, 0, 256)];
      for (final (major, minor, internal, suite) in versions) {
        expect(
          () => s.runFactoryTestReport(major, minor, internal, suite, monotonicMs: 0),
          throwsA(isA<InvalidArgument>()),
          reason: '$major, $minor, $internal, $suite',
        );
      }
      expect(() => s.runFactoryTestReport(68, 9, 0, 0, quietMs: -1, monotonicMs: 0), throwsA(isA<InvalidArgument>()));
      // Nothing happened: the session is as it was made.
      expect(s.state, State.disconnected);
      expect(s.nextDeadline, isNull);
      // Before the bootstrap, an operation is out of place: the session fails.
      s.readCalibration(monotonicMs: 0);
      expect(s.state, State.failed);
      s.dispose();
      expect(() => s.readCalibration(monotonicMs: 0), throwsStateError, reason: 'a disposed session says so');
    });

    test('a calibration read gives the blob, to read as one', () {
      final (s, events) = afterVerisenseTrace('verisense/verisense_session_calibration_read.trace');
      final read = events.firstWhere((e) => e.type == EventType.verisenseCalibration).verisenseCalibration!;
      expect(read.blocks, 14);
      expect(read.bytes, hasLength(1020));
      final blob = VerisenseCalibration(read.bytes);
      expect(blob.blocks, hasLength(14));
      expect(blob.bytes, read.bytes);
      blob.dispose();
      final results = events.map((e) => e.verisenseOperationResult).nonNulls.map(resultOf);
      expect(results.first, (
        VerisenseOperation.readCalibration,
        null,
        true,
        'the calibration read: 1020 bytes, 14 blocks',
      ));
      // An event of another kind has none of them.
      expect(events.first.verisenseCalibration, isNull);
      expect(events.first.verisenseOperationResult, isNull);
      s.dispose();
    });

    test('a PPG LED test refused on a board without a MAX86xxx says it is not a fault', () {
      final (s, events) = afterVerisenseTrace('verisense/verisense_session_ppg_led_test_by_board.trace');
      final failed = events.map((e) => e.verisensePpgLedTestFailed).nonNulls.single;
      expect((failed.failure, failed.hasMax86xxx), (VerisensePpgLedTestFailure.notSupported, false));
      final result = events.map((e) => e.verisenseOperationResult).nonNulls.single;
      expect(resultOf(result), (
        VerisenseOperation.startPpgLedTest,
        null,
        false,
        'the PPG LED test was refused: this board has no MAX86xxx, so the firmware never ran it; '
            'not a fault of the unit',
      ));
      s.dispose();
    });

    test('the debug commands end with their results, and the CRC check with its bank indexes', () {
      final (s, events) = afterVerisenseTrace('verisense/verisense_session_debug_commands.trace');
      final results = events.map((e) => e.verisenseOperationResult).nonNulls.take(11).toList();
      expect(results.map((r) => r.operation).toSet(), {VerisenseOperation.debugCommand});
      expect(results.map((r) => (r.command, r.complete)), [
        (VerisenseDebugCommand.ledTest, true),
        (VerisenseDebugCommand.ledTest, true),
        (VerisenseDebugCommand.powerProfiler, true),
        (VerisenseDebugCommand.icPowerConsumptionTest, true),
        (VerisenseDebugCommand.deleteAllBonds, true),
        (VerisenseDebugCommand.checkPayloadCrcErrors, true),
        (VerisenseDebugCommand.loadTestLookupTable, true),
        (VerisenseDebugCommand.eraseLongTermFlash, false),
        (VerisenseDebugCommand.ledTest, false),
        (VerisenseDebugCommand.powerProfiler, false),
        (VerisenseDebugCommand.systemReset, true),
      ]);
      final replies = events.map((e) => e.verisenseDebugReply).nonNulls.toList();
      expect(replies.map((r) => (r.command, hex(r.bytes))), [
        (VerisenseDebugCommand.checkPayloadCrcErrors, '03000201'),
        (VerisenseDebugCommand.loadTestLookupTable, '00000200010000010100'),
      ]);
      expect(events.map((e) => e.verisensePayloadCrcErrors).nonNulls.single, [3, 258]);
      expect(results[5].message, '2 payloads fail their CRC');
      s.dispose();
    });

    test("the factory test report's text comes as it is printed, then whole", () {
      final (s, events) = afterVerisenseTrace('verisense/verisense_session_factory_test_report.trace');
      final reports = events.map((e) => e.verisenseFactoryTestReport).nonNulls.toList();
      expect(reports.map((r) => r.outcome), [FactoryTestOutcome.complete, FactoryTestOutcome.refused]);
      // The first run's parts, joined, are its report; the degree sign the firmware prints is one
      // character.
      final first = events.indexWhere((e) => e.type == EventType.verisenseFactoryTestReport);
      final parts = events.take(first).map((e) => e.verisenseFactoryTestReportText).nonNulls;
      expect(parts.join(), reports.first.text);
      expect(reports.first.text, contains('Temperature = 25\u00b0 C'));
      expect(reports.first.text, contains('Overall Result = PASS'));
      expect(reports.last.text, '');
      final results = events.map((e) => e.verisenseOperationResult).nonNulls.map(resultOf).toList();
      expect(results, [
        (VerisenseOperation.factoryTestReport, null, true, 'the factory test report complete'),
        (
          VerisenseOperation.factoryTestReport,
          null,
          false,
          'not sent: the firmware has factory test suites 0 to 3; this is 4',
        ),
        (
          VerisenseOperation.factoryTestReport,
          null,
          false,
          'the device refused the factory test report: the firmware runs none while a sensor is recording or '
              'streaming',
        ),
      ]);
      s.dispose();
    });
  });

  group('the button mode in two parts (C ABI 23)', () {
    test('a mode splits into its two settings, and they join back', () {
      expect(
        [ButtonMode.legacy, ButtonMode.disabled, ButtonMode.singlePress, ButtonMode.doublePress],
        [0, 1, 2, 3],
      );
      expect([ButtonMode.doubleRecorded, ButtonMode.recorded], [4, 5]);
      expect(ButtonLogging.values.map((l) => l.code), [0, 1, 2, 3]);
      const parts = [
        ButtonModeParts(false, ButtonLogging.asBefore),
        ButtonModeParts(false, ButtonLogging.none),
        ButtonModeParts(false, ButtonLogging.singlePress),
        ButtonModeParts(false, ButtonLogging.doublePress),
        ButtonModeParts(true, ButtonLogging.doublePress),
        ButtonModeParts(true, ButtonLogging.none),
      ];
      for (var mode = 0; mode < parts.length; mode++) {
        expect(Configuration.splitButtonMode(mode), parts[mode], reason: '$mode');
        expect(Configuration.joinButtonMode(parts[mode].recordsPresses, parts[mode].logging), mode, reason: '$mode');
      }
      // Presses are recorded only with no press or a double press.
      expect(Configuration.joinButtonMode(true, ButtonLogging.asBefore), isNull);
      expect(Configuration.joinButtonMode(true, ButtonLogging.singlePress), isNull);
      expect(ButtonLogging.values.map(Configuration.canRecordPressesWith), [false, true, false, true]);
    });

    test('press recording turned on keeps what Start Logging On Button Press made of as before', () {
      expect(Configuration.withPressRecording(0, false), 13);
      expect(Configuration.withPressRecording(0, true), 4);
      expect(Configuration.withPressRecording(1, false), 5);
    });

    test('the choices of what a press does are offered with their labels', () {
      expect(Configuration.buttonLoggingOptions().map((o) => (o.logging, o.label)), [
        (ButtonLogging.asBefore, 'As before (Start Logging On Button Press decides)'),
        (ButtonLogging.none, 'No'),
        (ButtonLogging.singlePress, 'Single press'),
        (ButtonLogging.doublePress, 'Double press'),
      ]);
    });

    test('a value that is not a byte is refused', () {
      expect(() => Configuration.splitButtonMode(256), invalid('a button mode is a byte, not 256'));
      expect(() => Configuration.splitButtonMode(-1), invalid('a button mode is a byte, not -1'));
      expect(() => Configuration.withPressRecording(256, false), invalid('a button mode is a byte, not 256'));
    });
  });

  group("a host's Verisense utilities (C ABI 23)", () {
    test("they give the library's text", () {
      expect(VerisenseUtilities.pairingPin('2107150342A9'), '175169');
      expect(VerisenseUtilities.defaultPasskeyForId('01'), '123456');
      expect(VerisenseUtilities.defaultPasskeyForId('02'), isNull);
      expect(
        VerisenseUtilities.parseAdvertisedName('Verisense-01-2107150342A9'),
        const VerisenseAdvertisedName('Verisense', '01', '2107150342A9'),
      );
      expect(VerisenseUtilities.parseAdvertisedName('no-tokens'), isNull);
      expect(VerisenseUtilities.buildAdvertisedName('Verisense', '01', ''), isNull);
      expect(VerisenseUtilities.macIdFromName('Verisense-01-2107150342a9'), '42A9');
      expect(VerisenseUtilities.firmwareVersionText(2, 1, 3), '2.1.3');
      expect(VerisenseUtilities.nextAvailableDuplicateFileName('a.csv', ['a.csv']), 'a (2).csv');
      expect(VerisenseUtilities.nextAvailableDuplicateFileName('a.csv', []), 'a.csv');
      expect(
        [
          VerisenseUtilities.binaryFiles,
          VerisenseUtilities.calibrationParameters,
          VerisenseUtilities.sensorCalibration,
        ],
        ['BinaryFiles', 'CalibrationParameters', 'SensorCalibration'],
      );
    });

    test("a refusal says the library's reason", () {
      expect(
        () => VerisenseUtilities.pairingPin(''),
        refused('the ID "" is not a Verisense ID: at least 8 hex digits'),
      );
      expect(
        () => VerisenseUtilities.applyDuplicateSuffix('a.csv', 1),
        refused("a duplicate's index is 2 or more, not 1"),
      );
      expect(
        () => VerisenseUtilities.parsedCsvFileName(0, ' ', 0),
        refused("a parsed file's data source must not be empty"),
      );
      expect(
        () => VerisenseUtilities.sensorFolderSegments('', 'p', 's'),
        refused('the trial ID must not be empty'),
      );
    });

    test('a number past its field, or a name holding a NUL, is an argument it cannot take', () {
      expect(
        () => VerisenseUtilities.uploadBinaryFileName(0, 65536),
        invalid('a first payload index of 0 to 65535, not 65536'),
      );
      expect(() => VerisenseUtilities.calibrationFileName(0, 65536), throwsA(isA<InvalidArgument>()));
      expect(() => VerisenseUtilities.parsedCsvFileName(0, 'a', 1 << 32), throwsA(isA<InvalidArgument>()));
      expect(() => VerisenseUtilities.firmwareVersionText(256, 0, 0), throwsA(isA<InvalidArgument>()));
      expect(() => VerisenseUtilities.firmwareVersionText(0, 0, 65536), throwsA(isA<InvalidArgument>()));
      expect(() => VerisenseUtilities.firmwareVersionText(-1, 0, 0), throwsA(isA<InvalidArgument>()));
      expect(() => VerisenseUtilities.chargerStatusText(68, 9, 0, 256), throwsA(isA<InvalidArgument>()));
      expect(() => VerisenseUtilities.chargerStatusText(68, 9, 65536, 2), throwsA(isA<InvalidArgument>()));
      expect(() => VerisenseUtilities.applyDuplicateSuffix('a.csv', -2), throwsA(isA<InvalidArgument>()));
      expect(
        () => VerisenseUtilities.nextAvailableDuplicateFileName('a.csv', ['a\u0000b']),
        invalid('a file name holds a NUL'),
      );
    });
  });
}
