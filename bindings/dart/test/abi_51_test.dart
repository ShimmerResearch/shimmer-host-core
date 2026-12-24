// The calls of C ABI 51 through the Dart binding: a Verisense session's queries, as a host uses
// them: their codes and names, the reply read as fields, the clock set, and what each refuses. Every
// query is replayed by traces_test.dart.

import 'dart:io';

import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:shimmer_host_core/verisense.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

/// A session through its bootstrap, READY, with the clock trace's unit.
VerisenseSession readySession() {
  final s = VerisenseSession()..connect(monotonicMs: 1000);
  final received = File('../../conformance/traces/verisense/verisense_session_clock_read_and_set.trace')
      .readAsLinesSync()
      .where((line) => line.startsWith('call\treceive\t'))
      .take(2);
  for (final line in received) {
    final call = line.split('\t');
    s.receive(bytes(call[3]), monotonicMs: int.parse(call[2]));
  }
  expect(s.state, State.ready);
  return s;
}

void main() {
  group('C ABI 51', () {
    test("the queries' codes and names are the library's", () {
      final header = File('../../include/shimmer_host_core.h').readAsStringSync();
      int defined(String name) => int.parse(RegExp('^#define $name (\\d+)', multiLine: true).firstMatch(header)![1]!);
      expect(defined('SHIMMER_HOST_CORE_ABI_VERSION'), 53);
      expect(bindingAbiVersion, 53);
      expect(EventType.verisenseQueryResult.code, defined('SHIMMER_EVENT_VERISENSE_QUERY_RESULT'));
      expect(VerisenseQuery.values.map((q) => q.libraryName), [
        'status',
        'status2',
        'time',
        'set_time',
        'ble_link_parameters',
        'ble_link_optimisation',
        // from C ABI 53
        'pending_events',
        'event_log',
        'record_buffer_details',
        'rwc_schedule',
        'flash_lookup_table',
        'production_config',
        'operational_config',
      ]);
      for (final q in VerisenseQuery.values) {
        expect(q.code, defined('SHIMMER_VERISENSE_QUERY_${q.libraryName.toUpperCase()}'), reason: q.name);
      }
    });

    test("a query's reply is read as fields", () {
      final s = readySession();
      expect(s.query(VerisenseQuery.time, monotonicMs: 1040).writes.map((w) => hex(w.bytes)), ['150000']);
      final events = s.receive(bytes('350700f888c801ae0700'), monotonicMs: 1060).events;
      expect(events.map((e) => e.type), [EventType.verisenseQueryResult]);
      final result = events.single.verisenseQueryResult!;
      expect((result.query, result.complete), (VerisenseQuery.time, true));
      final clock = VerisenseMessages().parsePayload(VerisensePayloadKind.time, result.payload!);
      expect((clock.fields.number('minutes'), clock.fields.number('ticks')), (29919480, 1966));
      expect(s.state, State.ready);
    });

    test('the clock is set, and a time before 1970 is not sent', () {
      final s = readySession();
      expect(s.setTime(1795172400000, monotonicMs: 1040).writes.map((w) => hex(w.bytes)), ['2507003489c801000000']);
      final set = s.receive(bytes('450000'), monotonicMs: 1060).events.single.verisenseQueryResult!;
      expect((set.query, set.complete, set.payload, set.message), (VerisenseQuery.setTime, true, null, 'the clock set'));
      final out = s.setTime(-1, monotonicMs: 1080);
      expect(out.writes, isEmpty);
      final refused = out.events.single.verisenseQueryResult!;
      expect((refused.query, refused.complete, refused.payload), (VerisenseQuery.setTime, false, null));
      expect(s.state, State.ready);
    });

    test('what a query refuses leaves the session as it was', () {
      final s = VerisenseSession();
      expect(() => s.query(VerisenseQuery.setTime, monotonicMs: 0), throwsA(isA<InvalidArgument>()));
      expect(s.state, State.disconnected);
      // Before the bootstrap a query is out of place: the session fails, as for any call.
      expect(s.query(VerisenseQuery.status2, monotonicMs: 0).events.first.verisenseCause, VerisenseCause.refused);
      expect(s.state, State.failed);
    });
  });
}
