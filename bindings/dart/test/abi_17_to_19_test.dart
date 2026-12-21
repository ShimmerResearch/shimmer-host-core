// The calls of C ABI 17 to 19 through the Dart binding, beyond what the traces replay: the dock
// (17), a multi-slot base (18), and SD sessions and factory test reports (19). The same checks as
// the Swift binding's.

import 'dart:convert';
import 'dart:io';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:shimmer_host_core/smartdock.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

List<String> traceLines(String name) => File('../../conformance/traces/$name').readAsLinesSync();

void main() {
  test('the library is the C ABI version this binding was built for', () {
    expect(bindingAbiVersion, 46);
    expect(libraryAbiVersion(), bindingAbiVersion);
  });

  group('the dock (C ABI 17)', () {
    test('before connect, it knows nothing of the device', () {
      final d = DockProtocol();
      expect(d.state, State.disconnected);
      expect(d.macAddress, isNull);
      expect(d.configuration, isEmpty);
      expect(d.deviceIdentity, isNull);
      expect(d.names, isNull);
      expect(d.nextDeadline, isNull);
      expect(DockProtocol.nameRecordOffset, 1936);
      expect(DockProtocol.nameRecordSize, 80);
      d.dispose();
    });

    test("a DOCK_RESULT's values read as its request and outcome", () {
      final r = DockResult.fromValues([5, 4], 'no reply');
      expect(r?.request, DockRequest.readExpansionBoardMemory);
      expect(r?.outcome, DockOutcome.unanswered);
      expect(r?.complete, isFalse);
      expect(r?.values, [5.0, 4.0]);
      expect(DockResult.fromValues([99, 0], ''), isNull, reason: 'a request this binding does not know');
    });

    test('a configuration write sets the clock unless turned off (C ABI 31)', () {
      final d = DockProtocol();
      expect(d.clockWithConfiguration, isTrue);
      d.clockWithConfiguration = false;
      expect(d.clockWithConfiguration, isFalse);
      expect(d.nextDeadline, isNull, reason: 'setting it sends nothing');
      d.clockWithConfiguration = true;
      expect(d.clockWithConfiguration, isTrue);
      d.dispose();
    });
  });

  group('a multi-slot base (C ABI 18)', () {
    test('before connect, it has no version and no slots', () {
      final b = SmartDockProtocol();
      expect(b.state, State.disconnected);
      expect(b.smartDockVersion, isNull);
      expect(b.slotCount, 0);
      b.dispose();
    });

    test("an ACTIVE_SLOT reads as the slot and how it is routed, or none", () {
      expect(Event(EventType.activeSlot, values: [3, 1]).activeSlot, const ActiveSlot(3, SlotAccess.withSdCard));
      expect(Event(EventType.activeSlot, values: [0, -1]).activeSlot, isNull);
      expect(Event(EventType.occupancy, values: [1, 0, 1]).occupancy, [true, false, true]);
      expect(SmartDockResult.fromValues([2, 4], 'slot 4')?.outcome, SmartDockOutcome.otherSlot);
    });
  });

  group('SD sessions (C ABI 19)', () {
    test('the files are chosen by number, and any other name is refused', () {
      expect(SdSession.chooseFiles(['1000', '999', 'Calib.ini']), ['999', '1000']);
      expect(
        () => SdSession.chooseFiles(['000', '0']),
        throwsA(isA<Refused>().having((e) => e.reason, 'reason', 'file 0 is given twice, as "0" and "000"')),
      );
      expect(
        () => SdSession.chooseFiles([]),
        throwsA(
          isA<Refused>().having(
            (e) => e.reason,
            'reason',
            "no data file: a session's files are named by their numbers, 000, 001, ...",
          ),
        ),
      );
      expect(() => SdSession.chooseFiles(['00\n1']), throwsA(isA<InvalidArgument>()));
    });

    test('a refused file is an ERROR event, and the session goes on', () {
      final s = SdSession();
      final events = <Event>[];
      for (final line in traceLines('logandstream/sd_session_a_file_refused.trace')) {
        final call = line.split('\t');
        if (call[0] != 'call') continue;
        events.addAll(switch (call[1]) {
          'startfile' => s.startFile(call[2]),
          'receive' => s.receive(bytes(call[2])),
          'finishfile' => s.finishFile(),
          'finish' => s.finish(),
          _ => throw ArgumentError('unexpected call ${call[1]}'),
        });
      }
      expect(events.where((e) => e.type == EventType.error).map((e) => e.message), [
        "file 001 refused: its trial ID (2) is not the first file's (1)",
      ]);
      expect(events.where((e) => e.type == EventType.sample).length, 4);
      expect(s.samplingRate, 51.2);
      expect(s.records, 4);
      s.dispose();
    });
  });

  group('factory test reports (C ABI 19)', () {
    test("the factory test's report is read test by test", () {
      final line = traceLines(
        'logandstream/factory_test_everything_fail.trace',
      ).firstWhere((l) => l.startsWith('event\tfactorytest\t'));
      final report = FactoryTestReport.parse(utf8.decode(bytes(line.split('\t')[3])));
      expect(report.verdict, 'FAIL');
      expect(report.fields.text('board'), 'SHIMMER3R');
      expect(report.fields.number('failure_mask'), 0x00801040);
      expect(report.fields.number('failure_mask_meant'), 0x00801000);
      expect(report.failed, [const FactoryTestFailedTest(13, 'SD_CARD'), const FactoryTestFailedTest(24, 'I2C4')]);
      final vref = report.tests.firstWhere((t) => t.test == 'VREF');
      expect(vref.number, 7);
      expect(vref.verdict, 'PASS');
      expect(vref.fields.number('vref_mv'), 3002);
    });

    test('text that is no report reads as one not started', () {
      final report = FactoryTestReport.parse('hello');
      expect(report.fields.number('started'), 0);
      expect(report.tests, isEmpty);
      expect(report.failed, isEmpty);
      expect(report.verdict, isNull);
    });
  });
}
