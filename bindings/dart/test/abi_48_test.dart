// The calls of C ABI 48 through the Dart binding: the docked calibration, the unit's flag and the
// image in its RAM, read and cleared over the dock. On the Shimmer3R the
// dock_calibration_dump_shimmer3r trace connects, with the frames the dock protocol's document
// gives. The same checks as the library's own tests of its C ABI.

import 'dart:io';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const mono = 1000;
const wall = 1790960000000;

/// The trace's calls: each one's name, its clocks and its argument.
List<(String, int, int, String)> calls(String trace) => [
  for (final line in traceFile(trace).readAsLinesSync())
    if (line.split('\t') case ['call', final op, final m, final w, ...final rest])
      (op, int.parse(m), int.parse(w), rest.isEmpty ? '' : rest.first),
];

/// A dock connected to the Shimmer3R the trace records: its connect and the replies it read, up to
/// its first other call.
DockProtocol docked() {
  final d = DockProtocol();
  for (final (op, m, w, arg) in calls('dock_calibration_dump_shimmer3r')) {
    if (op == 'connect') {
      d.connect(monotonicMs: m, wallMs: w);
    } else if (op == 'receive') {
      d.receive(bytes(arg), monotonicMs: m, wallMs: w);
    } else {
      break;
    }
  }
  expect(d.state, State.ready);
  return d;
}

void main() {
  group('C ABI 48', () {
    test('the header gives the codes the binding uses', () {
      final header = File('../../include/shimmer_host_core.h').readAsStringSync();
      int defined(String name) => int.parse(RegExp('^#define $name (\\d+)', multiLine: true).firstMatch(header)![1]!);
      expect(defined('SHIMMER_HOST_CORE_ABI_VERSION'), 48);
      expect(bindingAbiVersion, 48);
      expect(libraryAbiVersion(), 48);
      expect(EventType.calibrationDump.code, defined('SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP'));
      expect(EventType.fromCode(61), EventType.calibrationDump);
      expect(
        [
          DockRequest.readCalibrationFlags,
          DockRequest.readCalibrationDump,
          DockRequest.clearCalibrationFlag,
        ].map((r) => r.code),
        [
          defined('SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_FLAGS'),
          defined('SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_DUMP'),
          defined('SHIMMER_LOGANDSTREAM_DOCK_REQUEST_CLEAR_CALIBRATION_FLAG'),
        ],
      );
      expect(DockOutcome.changedDuringRead.code, defined('SHIMMER_LOGANDSTREAM_DOCK_CHANGED_DURING_READ'));
      expect(DockProtocol.calibrationRamNewer, defined('SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER'));
      expect(DockProtocol.calibrationRamSize, defined('SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_SIZE'));
      expect([DockProtocol.calibrationRamNewer, DockProtocol.calibrationRamSize], [1, 1024]);

      final r = DockResult.fromValues([12, 8], 'changed')!;
      expect([r.request, r.outcome], [DockRequest.readCalibrationDump, DockOutcome.changedDuringRead]);
      expect(r.values, [12, 8]);
    });

    test('a CALIBRATION_DUMP reads as its flags, count and image, and no other event does', () {
      final flags = Event(EventType.calibrationDump, values: [1, 255]).calibrationDump!;
      expect([flags.flags, flags.count, flags.image, flags.ramNewer], [1, 255, isEmpty, isTrue]);
      expect(Event(EventType.calibrationDump, values: [2, 0]).calibrationDump!.ramNewer, isFalse);
      expect(Event(EventType.calibrationDump).calibrationDump, isNull, reason: 'no values');
      expect(Event(EventType.dockResult, values: [11, 0]).calibrationDump, isNull);
      expect(Event(EventType.expansionBoardMemory, values: [0], packet: bytes('0102')).calibrationDump, isNull);
      expect(Event(EventType.calibrationDump, values: [0, 7]).dock, isNull);
    });

    final refused = <String, Output Function(DockProtocol)>{
      'read_calibration_flags': (d) => d.readCalibrationFlags(monotonicMs: mono, wallMs: wall),
      'read_calibration_dump': (d) => d.readCalibrationDump(monotonicMs: mono, wallMs: wall),
      'clear_calibration_flag': (d) => d.clearCalibrationFlag(monotonicMs: mono, wallMs: wall),
      // The dock's other calls, for the same answer.
      'enter_bootloader': (d) => d.enterBootloader(0, monotonicMs: mono, wallMs: wall),
    };
    for (final MapEntry(key: name, value: call) in refused.entries) {
      test('$name before connect sends nothing and fails the dock; after dispose it throws', () {
        final d = DockProtocol();
        final out = call(d);
        expect(out.writes, isEmpty);
        expect(out.events.map((e) => e.type), [EventType.error, EventType.stateChanged]);
        expect(out.events.first.message, '$name() called in state Disconnected');
        expect(out.events.last.state, State.failed);
        expect(d.state, State.failed);
        d.dispose();
        expect(() => call(d), throwsStateError);
      });
    }

    test('the flags read: READ CALIB_DUMP with length 0, then the flags and the count', () {
      final d = docked();
      var out = d.readCalibrationFlags(monotonicMs: mono, wallMs: wall);
      expect(out.writes.map(hex), ['240305010d0000005742']);
      expect(out.events, isEmpty);
      expect(d.nextDeadline, mono + 500);

      // The flag clear, the count 7.
      out = d.receive(bytes('240204010d00070126'), monotonicMs: mono, wallMs: wall);
      expect(out.writes, isEmpty);
      expect(out.events.map((e) => e.type), [EventType.calibrationDump, EventType.dockResult]);
      expect(out.events.first.packet, isEmpty, reason: 'no image: empty, not null');
      final clear = out.events.first.calibrationDump!;
      expect([clear.flags, clear.count, clear.image, clear.ramNewer], [0, 7, isEmpty, isFalse]);
      final r = out.events.last.dock!;
      expect([r.request, r.outcome], [DockRequest.readCalibrationFlags, DockOutcome.complete]);
      expect(r.message, contains('the flag is clear'));
      expect(d.nextDeadline, isNull);

      // The flag set, the count 9.
      expect(d.readCalibrationFlags(monotonicMs: mono, wallMs: wall).writes.map(hex), ['240305010d0000005742']);
      out = d.receive(bytes('240204010d01093e32'), monotonicMs: mono, wallMs: wall);
      final set = out.events.first.calibrationDump!;
      expect([set.flags, set.count, set.image, set.ramNewer], [1, 9, isEmpty, isTrue]);
      expect(out.events.last.dock!.message, contains('the flag is set'));
      expect(d.state, State.ready);
      d.dispose();
    });

    test('the image read whole, in pages of 128, read again when its count moves', () {
      final d = docked();
      var out = d.readCalibrationDump(monotonicMs: mono, wallMs: wall);
      expect(out.writes.map(hex), ['240305010d8000000d79'], reason: 'the first page, 128 bytes at 0');
      final events = <Event>[];
      // The trace's replies to it: the count moves from 7 to 8 at the third page.
      final trace = calls('dock_calibration_dump_shimmer3r');
      final replies = trace
          .skip(trace.indexWhere((c) => c.$1 == 'readcalibrationdump') + 1)
          .takeWhile((c) => c.$1 == 'receive');
      for (final (_, m, w, arg) in replies) {
        events.addAll(d.receive(bytes(arg), monotonicMs: m, wallMs: w).events);
      }
      expect(events.map((e) => e.type), [EventType.discarded, EventType.calibrationDump, EventType.dockResult]);
      expect(events.first.message, contains('from 7 to 8'));
      final dump = events[1].calibrationDump!;
      expect([dump.flags, dump.count, dump.ramNewer], [1, 8, isTrue]);
      expect(dump.image, hasLength(505));
      expect(dump.image[0] | dump.image[1] << 8, 503, reason: 'its two length bytes, which do not count themselves');
      expect(dump.image.length, lessThanOrEqualTo(2 + DockProtocol.calibrationRamSize));
      final r = events.last.dock!;
      expect([r.request, r.outcome], [DockRequest.readCalibrationDump, DockOutcome.complete]);
      expect(r.message, startsWith('505 byte(s)'));

      // A calibration dump as the card's file holds one: the Shimmer3R's, LogAndStream v1.01.016.
      final parsed = CalibrationCodecs.parseDump(dump.image);
      expect(parsed.statedLength, 503);
      expect(
        parsed.version,
        const CalibrationDumpVersion(
          hardwareVersion: 10,
          firmwareIdentifier: 3,
          firmwareMajor: 1,
          firmwareMinor: 1,
          firmwareInternal: 16,
        ),
      );
      expect(parsed.records, isNotEmpty);
      d.dispose();
    });

    test('the flag cleared: WRITE CALIB_DUMP 0, complete on the ACK', () {
      final d = docked();
      var out = d.clearCalibrationFlag(monotonicMs: mono, wallMs: wall);
      expect(out.writes.map(hex), ['240103010d00f2cd']);
      expect(out.events, isEmpty);
      out = d.receive(bytes('24ffd9b2'), monotonicMs: mono, wallMs: wall);
      expect(out.events.map((e) => e.type), [EventType.dockResult]);
      final r = out.events.single.dock!;
      expect([r.request, r.outcome], [DockRequest.clearCalibrationFlag, DockOutcome.complete]);
      expect(d.state, State.ready);
      d.dispose();
    });

    test('firmware without the property answers BAD_CMD: not supported, and the dock stays READY', () {
      final d = docked();
      expect(d.readCalibrationFlags(monotonicMs: mono, wallMs: wall).writes.map(hex), ['240305010d0000005742']);
      final out = d.receive(bytes('24fcba82'), monotonicMs: mono, wallMs: wall);
      expect(out.events.map((e) => e.type), [EventType.dockResult]);
      final r = out.events.single.dock!;
      expect([r.request, r.outcome], [DockRequest.readCalibrationFlags, DockOutcome.badCommand]);
      expect(r.message, contains('not supported'));
      expect(d.state, State.ready);
      expect(d.nextDeadline, isNull);
      d.dispose();
    });
  });
}
