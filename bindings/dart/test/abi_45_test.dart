// The calls of C ABI 45 through the Dart binding: what a configuration's device does with bytes 232
// and 233 (its board's inputs, byte 232's behaviour as the firmware reads it, the sound level read
// back), the default names a host shows as placeholders, and blank bytes. The same checks as the
// library's own tests of its C ABI.

import 'dart:io';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'abi_22_test.dart' show afterTrace;

void main() {
  group('what a configuration\'s device does with bytes 232 and 233 (C ABI 45)', () {
    test('the header gives the codes the binding uses', () {
      final header = File('../../include/shimmer_host_core.h').readAsStringSync();
      int defined(String name) {
        final m = RegExp('^#define $name (\\d+)', multiLine: true).firstMatch(header);
        expect(m, isNotNull, reason: '$name is not defined');
        return int.parse(m![1]!);
      }

      expect(defined('SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES'), 1);
      expect(defined('SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT'), 2);
      expect(
        [
          'PRESS_TOGGLES_LOGGING',
          'DOUBLE_PRESS',
          'RECORDS_PRESSES',
          'UNDOCK_STARTS_LOGGING',
          'LOGGING_DISABLED',
        ].map((n) => defined('SHIMMER_LOGANDSTREAM_BUTTON_$n')),
        [1, 2, 4, 8, 16],
      );
      expect(defined('SHIMMER_LOGANDSTREAM_BUTTON_DISABLED'), 32);
    });

    test('a host asks what the device does with them, its default names, and whether the bytes were written', () {
      final (p, _) = afterTrace('logandstream/event_channel_probe_answered.trace');
      final c = p.editConfiguration()!;
      final identity = p.deviceIdentity!;
      expect(c.boardSupport, const BoardSupport(recordsPresses: true, ttlInput: true));
      // A Shimmer3R with an SR48-6-0 board has neither input.
      final sr48 = Configuration(
        c.bytes,
        DeviceIdentity(
          hardwareVersion: 10,
          firmwareIdentifier: identity.firmwareIdentifier,
          firmwareMajor: identity.firmwareMajor,
          firmwareMinor: identity.firmwareMinor,
          firmwareInternal: identity.firmwareInternal,
          expansionBoardId: 48,
          expansionBoardRevision: 6,
          expansionBoardSpecial: 0,
        ),
      );
      expect(sr48.boardSupport, const BoardSupport(recordsPresses: false, ttlInput: false));
      sr48.dispose();

      // Byte 232 as the firmware reads it, with Start Logging On Button Press (byte 217 bit 5).
      const cases = [
        (0x00, false, ButtonLogModeBehaviour(undockStartsLogging: true)), // legacy: byte 217 decides
        (0x00, true, ButtonLogModeBehaviour(pressTogglesLogging: true)),
        (0x01, false, ButtonLogModeBehaviour(buttonDisabled: true)),
        (0x02, false, ButtonLogModeBehaviour(pressTogglesLogging: true)),
        (0x0B, false, ButtonLogModeBehaviour(pressTogglesLogging: true, doublePress: true, undockStartsLogging: true)),
        (0x05, false, ButtonLogModeBehaviour(recordsPresses: true)),
        (0x12, false, ButtonLogModeBehaviour(pressTogglesLogging: true, loggingDisabled: true)),
      ];
      for (final (raw, buttonStart, holds) in cases) {
        final bytes = c.bytes;
        bytes[232] = raw;
        bytes[217] = buttonStart ? bytes[217] | 0x20 : bytes[217] & ~0x20;
        final e = Configuration(bytes, identity);
        expect(e.buttonLogModeBehaviour, isNull, reason: 'without the event channel');
        e.setEventChannel(true);
        expect(e.buttonLogModeBehaviour, holds, reason: '$raw, button start $buttonStart');
        e.dispose();
      }

      // The sound level read back: bit 4 kept, cleared, or never asked.
      expect(Configuration.soundLevelSupportedByReadback(0x11, 0x11), isTrue);
      expect(Configuration.soundLevelSupportedByReadback(0x11, 0x01), isFalse);
      expect(Configuration.soundLevelSupportedByReadback(0x01, 0x11), isNull);
      expect(() => Configuration.soundLevelSupportedByReadback(256, 0), throwsA(isA<InvalidArgument>()));

      // The default names, from the bytes' MAC address, and what an empty name is set to.
      final mac = c.bytes;
      String hex(int b) => b.toRadixString(16).toUpperCase().padLeft(2, '0');
      final deviceName = 'Shimmer_${hex(mac[228])}${hex(mac[229])}';
      expect(c.defaultText('device_name'), deviceName);
      expect(c.defaultText('trial_name'), 'DefaultTrial');
      expect(() => c.defaultText('gsr_range'), throwsA(isA<Refused>()));
      c.setText('device_name', '');
      expect(c.getText('device_name'), deviceName);

      // Blank bytes, as erased memory reads them; the device's own were written.
      expect(c.isBlank, isFalse);
      final erased = c.bytes;
      erased.fillRange(0, 6, 0xFF);
      final blank = Configuration(erased, identity);
      expect(blank.isBlank, isTrue);
      blank.dispose();
      c.dispose();
      p.dispose();
    });
  });
}
