// The calls of C ABI 53 through the Dart binding: a Verisense session's operations for production and
// service, as a host uses them: their codes and names, a production configuration built, a hardware
// test's result, an algorithm hub's firmware sent, and what each refuses. Every operation is replayed
// by traces_test.dart.

import 'dart:convert';
import 'dart:io';

import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:shimmer_host_core/verisense.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

/// The hub firmware trace's calls, each in its fields: the unit an SR68-10 on firmware v2.02.001.
List<List<String>> hubCalls() => [
  for (final line in File('../../conformance/traces/verisense/verisense_session_hub_firmware.trace').readAsLinesSync())
    if (line.startsWith('call\t')) line.split('\t'),
];

/// A session through its bootstrap, READY, with the hub firmware trace's unit.
VerisenseSession readySession() {
  final s = VerisenseSession()..connect(monotonicMs: 1000);
  for (final call in hubCalls().skip(1).take(2)) {
    s.receive(bytes(call[3]), monotonicMs: int.parse(call[2]));
  }
  expect(s.state, State.ready);
  return s;
}

void main() {
  group('C ABI 53', () {
    test("the operations' codes and names are the library's", () {
      final header = File('../../include/shimmer_host_core.h').readAsStringSync();
      final define = RegExp(r'^#define SHIMMER_(\w+) (0x[0-9A-F]+|\d+)\b', multiLine: true);
      final defined = {for (final m in define.allMatches(header)) m[1]!: int.parse(m[2]!)};
      expect(defined['HOST_CORE_ABI_VERSION'], 53);
      expect(bindingAbiVersion, 53);
      // Every one of a kind the header has, by the library's name, and no other.
      Map<String, int> kind(String prefix) => {
        for (final d in defined.entries)
          if (d.key.startsWith(prefix)) d.key.substring(prefix.length).toLowerCase(): d.value,
      };
      expect({for (final o in VerisenseOperation.values) o.libraryName: o.code}, kind('VERISENSE_OPERATION_'));
      expect({for (final t in VerisenseHardwareTest.values) t.libraryName: t.code}, kind('VERISENSE_HARDWARE_TEST_'));
      expect({for (final c in VerisenseDebugCommand.values) c.libraryName: c.code}, kind('VERISENSE_DEBUG_'));
      expect({for (final q in VerisenseQuery.values) q.libraryName: q.code}, kind('VERISENSE_QUERY_'));
      expect({for (final l in VerisenseLink.values) l.name: l.code}, kind('VERISENSE_LINK_'));
      expect(EventType.verisenseThroughput.code, defined['EVENT_VERISENSE_THROUGHPUT']);
      expect(EventType.verisenseHubFirmwareProgress.code, defined['EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS']);
      expect(EventType.verisenseHubFirmwareVersion.code, defined['EVENT_VERISENSE_HUB_FIRMWARE_VERSION']);
      expect(VerisenseSession.throughputMaxDurationMs, defined['VERISENSE_THROUGHPUT_MAX_DURATION_MS']);
    });

    test('a production configuration is built from its fields, or refused', () {
      final messages = VerisenseMessages();
      List<int> build(
        String id, {
        List<int> hardware = const [68, 10, 1],
        List<int> firmware = const [2, 2, 1],
        String? passkeyId,
        String? passkey,
        String? prefix,
        bool dfuEnabled = true,
      }) => messages.buildProductionConfig(
        id,
        hardwareMajor: hardware[0],
        hardwareMinor: hardware[1],
        hardwareInternal: hardware[2],
        firmwareMajor: firmware[0],
        firmwareMinor: firmware[1],
        firmwareInternal: firmware[2],
        passkeyId: passkeyId,
        passkey: passkey,
        advertisingNamePrefix: prefix,
        dfuEnabled: dfuEnabled,
      );

      final config = build('E12345672F31', passkeyId: '01', passkey: '123456', prefix: 'Trial', dfuEnabled: false);
      expect(config, hasLength(56));
      expect(ascii.decode(config.sublist(15, 28)), '01123456Trial');
      expect(config[55], 0);
      final read = messages.parsePayload(VerisensePayloadKind.productionConfig, config).fields;
      expect((read.number('hardware_major'), read.number('hardware_minor')), (68, 10));
      // The texts not set, by default and as empty ones.
      final plain = build('E12345672F31');
      expect(plain.sublist(15, 55), everyElement(0xFF));
      expect(plain[55], 1);
      expect(build('E12345672F31', passkeyId: '', passkey: '', prefix: ''), plain);

      const why = 'the passkey is not six digits';
      expect(
        () => build('E12345672F31', passkeyId: '01', passkey: '12345'),
        throwsA(isA<Refused>().having((e) => e.reason, 'reason', why)),
      );
      expect(() => build('E1234567'), throwsA(isA<Refused>()));
      const versions = [
        [256, 10, 1],
        [68, 256, 1],
        [68, 10, 65536],
        [-1, 10, 1],
        [68 + (1 << 32), 10, 1],
      ];
      for (final v in versions) {
        expect(() => build('E12345672F31', hardware: v), throwsA(isA<InvalidArgument>()), reason: '$v');
        expect(() => build('E12345672F31', firmware: v), throwsA(isA<InvalidArgument>()), reason: '$v');
      }

      // It is written as it is, and complete on its ACK.
      final s = readySession();
      final writes = s.writeProductionConfig(config, monotonicMs: 1040).writes;
      expect(writes.single.bytes, [0x23, 56, 0, ...config]);
      final result = s.receive(bytes('430000'), monotonicMs: 1060).events.single.verisenseOperationResult!;
      expect((result.operation, result.complete), (VerisenseOperation.writeProductionConfig, true));
      messages.dispose();
      s.dispose();
    });

    test('what the operations refuse leaves the session as it was', () {
      final s = VerisenseSession();
      for (final (major, minor, internal) in [(256, 10, 1), (68, 256, 1), (68, 10, 65536), (-1, 10, 1)]) {
        expect(
          () => s.runHardwareTest(VerisenseHardwareTest.eeprom, major, minor, internal, monotonicMs: 0),
          throwsA(isA<InvalidArgument>()),
          reason: '$major, $minor, $internal',
        );
      }
      for (final ms in [65536, -1, 500 + (1 << 32)]) {
        expect(() => s.runThroughputTest(ms, monotonicMs: 0), throwsA(isA<InvalidArgument>()), reason: '$ms');
      }
      // A stop with no report under way is nothing either.
      expect(s.stopFactoryTestReport(monotonicMs: 0).isEmpty, isTrue);
      expect(s.state, State.disconnected);
      // Before the bootstrap an operation is out of place: the session fails, as for any call.
      final failed = s.enterDfuMode(VerisenseLink.usb, monotonicMs: 0).events.first;
      expect(failed.verisenseCause, VerisenseCause.refused);
      expect(s.state, State.failed);
      s.dispose();
    });

    test("a hardware test's result says which test", () {
      final s = readySession();
      final writes = s.runHardwareTest(VerisenseHardwareTest.eeprom, 68, 10, 1, monotonicMs: 1040).writes;
      expect(writes.map((w) => hex(w.bytes)), ['28050004440a0100']);
      final passed = s.receive(bytes('480000'), monotonicMs: 2540).events.single.verisenseOperationResult!;
      expect((passed.operation, passed.complete), (VerisenseOperation.hardwareTest, true));
      // Its number, 4, is a debug command's too: it is not taken for one.
      expect((passed.test, passed.command), (VerisenseHardwareTest.eeprom, null));
      expect(passed.message, 'the hardware test eeprom passed');
      // And the other way about.
      s.debugCommand(VerisenseDebugCommand.clearPendingEvents, monotonicMs: 2560);
      final cleared = s.receive(bytes('490000'), monotonicMs: 2580).events.single.verisenseOperationResult!;
      expect((cleared.command, cleared.test), (VerisenseDebugCommand.clearPendingEvents, null));
      expect(s.state, State.ready);
      s.dispose();
    });

    test('an algorithm hub takes its firmware page by page', () {
      final s = readySession();
      // The trace's upload, up to the next: two pages, one of them sent again.
      final calls = hubCalls();
      final from = calls.indexWhere((f) => f[1] == 'uploadhubfirmware');
      final to = calls.lastIndexWhere((f) => f[1] == 'uploadhubfirmware');
      final outputs = [
        s.uploadHubFirmware(bytes(calls[from][4]), VerisenseLink.usb, monotonicMs: int.parse(calls[from][2])),
        for (final f in calls.sublist(from + 1, to))
          f[1] == 'tick' ? s.tick(monotonicMs: int.parse(f[2])) : s.receive(bytes(f[3]), monotonicMs: int.parse(f[2])),
      ];
      expect(outputs.expand((o) => o.writes).map((w) => w.withResponse), everyElement(isTrue));
      final events = outputs.expand((o) => o.events).toList();
      expect(events.map((e) => e.type), [
        EventType.verisenseHubFirmwareProgress,
        EventType.verisenseHubFirmwareProgress,
        EventType.verisenseHubFirmwareVersion,
        EventType.verisenseOperationResult,
      ]);
      final pages = events.map((e) => e.verisenseHubFirmwareProgress).nonNulls;
      expect(pages.map((p) => (p.page, p.pages)), [(1, 2), (2, 2)]);
      expect(events[2].verisenseHubFirmwareVersion, '50.4.4');
      final result = events[3].verisenseOperationResult!;
      expect((result.operation, result.complete, result.test), (VerisenseOperation.uploadHubFirmware, true, null));
      expect(s.state, State.ready);
      s.dispose();
    });
  });
}
