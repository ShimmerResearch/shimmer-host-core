// What the cards say of the Bluetooth module's label, the platform that wrote a name record, a
// module image chosen and a module that may not be updated (bindings/CAPTURE.md; lib/kit/cards.dart),
// with no window and with the library's own answers from the recorded traces: the same cases as the
// TypeScript app's. Then the device and the names card on the recorded sensor, which keep them.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:shimmer_capture/kit/cards.dart';
import 'package:shimmer_capture/kit/device.dart';
import 'package:shimmer_capture/kit/event_log.dart';
import 'package:shimmer_capture/kit/names_card.dart';
import 'package:shimmer_capture/kit/recorded.dart';
import 'package:shimmer_host_core/if820.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

Future<String> loadTrace(String name) => File('assets/traces/$name.trace').readAsString();

/// The module's own text in the `bt_version_read` trace: an IF820's, on EZ-Serial v1.4.16.16.
const v16 = 'CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1';

/// A session on a recorded sensor that answers from one trace, not yet started.
Future<ShimmerSession> recorded(String name) async => ShimmerSession(TraceSensor([await loadTrace(name)]));

/// A device on the app's recorded sensor, connected; what it logs goes to [logged].
Future<Device> connectRecorded(List<String> logged) async {
  final TraceSensor sensor = await recordedSensor(loadTrace);
  final Target target = Target('recorded', 'Shimmer3R (recorded)', Transport.recorded, () async => sensor);
  final Device d = Device(target, onChange: () {}, onLog: (LogEntry e) => logged.add(e.text));
  await d.connect();
  return d;
}

void main() {
  test("the module is shown by the library's label, and logged with its own text after it", () async {
    final ShimmerSession s = await recorded('bt_version_read');
    try {
      await s.start();
      final String text = await s.readBluetoothModuleVersion();
      final String? label = s.protocol.bluetoothModuleLabel(text);
      expect(bluetoothModuleShown(label), 'IF820 v1.4.16.16');
      expect(text, v16);
      expect(bluetoothModuleLogLine(label, text), 'Bluetooth module: IF820 v1.4.16.16 ($v16)');
    } finally {
      await s.close();
    }
  });

  test('a module that gave no text is not reported, and a text no rule knows is logged once', () {
    expect(bluetoothModuleShown(null), 'not reported');
    expect(bluetoothModuleLogLine(null, ''), 'Bluetooth module: not reported');
    expect(bluetoothModuleLogLine(null, '\x00\x00'), 'Bluetooth module: not reported');
    expect(bluetoothModuleLogLine('Some module 2', ' Some module 2 '), 'Bluetooth module: Some module 2');
  });

  test("the platform that wrote a name record, in the card's words", () async {
    expect(namePlatformName(null), isNull);
    expect(namePlatformName(NamePlatform.unknown), 'unknown');
    expect(namePlatformName(NamePlatform.shimmer3), 'Shimmer3');
    expect(namePlatformName(NamePlatform.shimmer3R), 'Shimmer3R');
    expect(namePlatformName(NamePlatform.shimmer4Sdk), 'Shimmer4 SDK');
    final ShimmerSession s = await recorded('names_view');
    try {
      await s.start();
      expect(namePlatformName(s.protocol.namesPlatform), isNull, reason: 'before a record is read');
      await s.readNames();
      expect(namePlatformName(s.protocol.namesPlatform), 'Shimmer3R');
    } finally {
      await s.close();
    }
  });

  test('a module image chosen is named with its size and its CRC-32 in eight hex digits', () {
    final List<int> image = List<int>.generate(1300, (int i) => (i * 7 + 3) & 0xFF);
    expect(moduleImageLine('if820.bin', image.length, if820Crc32(image)), 'if820.bin, 1.3 KB, CRC-32 5d8caf24');
    expect(moduleImageChosen('if820.bin', image), 'if820.bin, 1.3 KB, CRC-32 5d8caf24');
    expect(moduleImageLine('empty.bin', 0, if820Crc32(const <int>[])), 'empty.bin, 0 B, CRC-32 00000000');
    expect(moduleImageLine('x', 9, 0xcbf43926), 'x, 9 B, CRC-32 cbf43926');
  });

  test('a refusal a firmware update would mend says so; the others stand as the library gives them', () async {
    final ShimmerSession s = await recorded('shimmer3r_session');
    try {
      await s.start();
      final String? why = s.protocol.if820Unsupported;
      expect(s.protocol.if820UnsupportedReason, If820Unsupported.firmwareTooOld);
      expect(
        moduleRefusalLine(why ?? '', s.protocol.if820UnsupportedReason),
        'the module update needs LogAndStream v1.01.022 or later on the sensor: update the firmware first',
      );
    } finally {
      await s.close();
    }
    expect(
      moduleRefusalLine('some firmware', If820Unsupported.notLogAndStream),
      'some firmware: update the firmware first',
    );
    expect(
      moduleRefusalLine('the module update is for a Shimmer3R only', If820Unsupported.notShimmer3R),
      'the module update is for a Shimmer3R only',
    );
    expect(moduleRefusalLine('not known yet', If820Unsupported.unknown), 'not known yet');
  });

  test('the device keeps the label to show, and its log has the module once', () async {
    final List<String> logged = <String>[];
    final Device d = await connectRecorded(logged);
    try {
      expect(d.f.bluetoothModuleLabel, isNull, reason: 'before it is read');
      await d.readBluetoothModule();
      final String? label = d.f.bluetoothModuleLabel;
      final String? text = d.f.bluetoothModule;
      expect(label, startsWith('IF820 v'));
      expect(text, startsWith('CYW20820 '));
      // The label, then the module's own text; and that text nowhere else in the log.
      expect(logged.where((String l) => l.contains('CYW20820')), ['Bluetooth module: $label ($text)']);
      // The recorded sensor's firmware takes the update, so there is nothing to mend.
      expect(d.moduleUpdateBlocked, isNull);
    } finally {
      await d.disconnect();
    }
  });

  test('the names card says which platform wrote the record, once it is read', () async {
    final Device d = await connectRecorded(<String>[]);
    try {
      final NamesCard card = NamesCard(d, onChange: () {});
      expect(card.writtenBy, isNull, reason: 'before a record is read');
      expect(await card.read(), isNull);
      expect(card.record, isNotNull);
      expect(card.writtenBy, 'Written by: Shimmer3R');
    } finally {
      await d.disconnect();
    }
  });
}
