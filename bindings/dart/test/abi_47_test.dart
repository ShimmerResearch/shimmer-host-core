// The calls of C ABI 47 through the Dart binding: an ExG register bank replaced in the
// configuration under edit, the CRC a module image is checked against, why a module may not be
// updated as a code, and the platform that wrote a name record. Each on a device a conformance
// trace connects. The same checks as the library's own tests of its C ABI.

import 'dart:convert';
import 'dart:io';

import 'package:shimmer_host_core/if820.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const bank = <int>[0x02, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03];

/// A trace's calls, up to its first [until] call: connect, receive and tick.
Iterable<(String, int, int, String)> calls(String trace, String until) sync* {
  for (final line in File('../../conformance/traces/logandstream/$trace.trace').readAsLinesSync()) {
    final call = line.split('\t');
    if (call[0] != 'call') continue;
    if (call[1] == until) return;
    yield (call[1], int.parse(call[2]), int.parse(call[3]), call.length > 4 ? call[4] : '');
  }
}

/// A protocol that has made [trace]'s connection, up to its first [until] call.
LogAndStreamProtocol connected(String trace, String until) {
  final p = LogAndStreamProtocol();
  for (final (op, m, w, arg) in calls(trace, until)) {
    switch (op) {
      case 'connect':
        p.connect(monotonicMs: m, wallMs: w);
      case 'receive':
        p.receive(bytes(arg), monotonicMs: m, wallMs: w);
      case 'tick':
        p.tick(monotonicMs: m, wallMs: w);
    }
  }
  return p;
}

void main() {
  group('C ABI 47', () {
    test('the header gives the codes the binding uses', () {
      final header = File('../../include/shimmer_host_core.h').readAsStringSync();
      int defined(String name) => int.parse(RegExp('^#define $name (\\d+)', multiLine: true).firstMatch(header)![1]!);
      expect(defined('SHIMMER_HOST_CORE_ABI_VERSION'), 50);
      expect(bindingAbiVersion, 50);
      expect(NamePlatform.values.map((p) => p.index), [
        defined('SHIMMER_LOGANDSTREAM_NAME_PLATFORM_UNKNOWN'),
        defined('SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3'),
        defined('SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3R'),
        defined('SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER4_SDK'),
      ]);
      expect(If820Unsupported.values.map((r) => r.index), [
        defined('SHIMMER_IF820_REASON_NONE'),
        defined('SHIMMER_IF820_REASON_UNKNOWN'),
        defined('SHIMMER_IF820_REASON_NOT_SHIMMER3R'),
        defined('SHIMMER_IF820_REASON_NOT_LOGANDSTREAM'),
        defined('SHIMMER_IF820_REASON_FIRMWARE_TOO_OLD'),
        defined('SHIMMER_IF820_REASON_BUILD_NOT_REPORTED'),
      ]);
    });

    test('a bank is replaced in the configuration under edit', () {
      final p = connected('config_bytes_unchanged', 'writeconfig');
      final c = p.editConfiguration()!;
      final before = c.bytes;
      expect(() => c.setExgRegisters(2, bank), throwsA(isA<Refused>().having((e) => e.reason, 'reason', contains('no ExG chip 2'))));
      expect(() => c.setExgRegisters(-1, bank), throwsA(isA<Refused>()));
      expect(
        () => c.setExgRegisters(0, bank.sublist(0, 9)),
        throwsA(isA<Refused>().having((e) => e.reason, 'reason', contains('10 bytes, not 9'))),
      );
      expect(
        () => c.setExgRegisters(0, [...bank, ...bank]),
        throwsA(isA<Refused>().having((e) => e.reason, 'reason', contains('10 bytes, not 20'))),
      );
      expect(c.bytes, before, reason: 'a refusal changes nothing');

      c.setExgRegisters(1, bank);
      final after = c.bytes;
      expect(after.sublist(20, 30), bank);
      expect(after.sublist(0, 20), before.sublist(0, 20));
      expect(after.sublist(30), before.sublist(30));
      c.setExgRegisters(0, bank);
      expect(c.bytes.sublist(10, 20), bank);
      c.dispose();
      p.dispose();
    });

    test('an image is checked against its CRC', () {
      expect(if820Crc32(ascii.encode('123456789')), 0xCBF43926);
      expect(if820Crc32(const []), 0);
    });

    test('why a module may not be updated is a code', () {
      final before = LogAndStreamProtocol();
      expect(before.if820UnsupportedReason, If820Unsupported.unknown, reason: 'before the handshake');
      before.dispose();
      const cases = {
        'if820_shimmer3r_v1_01_022': If820Unsupported.none,
        'if820_refused_on_shimmer3': If820Unsupported.notShimmer3R,
        'if820_refused_before_v1_01_022': If820Unsupported.firmwareTooOld,
      };
      for (final MapEntry(key: trace, value: reason) in cases.entries) {
        final p = connected(trace, 'if820unsupported');
        expect(p.if820UnsupportedReason, reason, reason: trace);
        expect(p.if820Unsupported == null, reason == If820Unsupported.none, reason: trace);
        p.dispose();
      }
    });

    test('a name record says which platform wrote it', () {
      final p = LogAndStreamProtocol();
      expect(p.namesPlatform, isNull, reason: 'no record read');
      p.dispose();
      final d = DockProtocol();
      for (final (op, m, w, arg) in calls('dock_connect_shimmer3r', '')) {
        switch (op) {
          case 'connect':
            d.connect(monotonicMs: m, wallMs: w);
          case 'receive':
            d.receive(bytes(arg), monotonicMs: m, wallMs: w);
          case 'tick':
            d.tick(monotonicMs: m, wallMs: w);
        }
      }
      expect(d.namesPlatform, isNull, reason: 'no record read');
      final record = d.buildNames(
        const Names(btClassic: 'Acme', ble: 'Acme', usbProduct: 'Acme', usbManufacturer: 'Acme'),
      )!.toList();
      expect(d.readNames(record), isTrue);
      expect(d.namesPlatform, NamePlatform.shimmer3R);
      // The flags' bits 1-2, read whether the record is valid or not: a Shimmer3's, its CRC now wrong.
      record[3] = NamePlatform.shimmer3.index << 1;
      expect(d.readNames(record), isFalse);
      expect(d.namesPlatform, NamePlatform.shimmer3);
      d.dispose();
    });
  });
}
