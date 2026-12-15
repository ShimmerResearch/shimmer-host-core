// The configuration editor's ExG card (bindings/CAPTURE.md, "The ExG card") with no window: the
// modes it offers, what the chips hold, the settings it shows up front and under Advanced, the
// register banks as hex and edited by hand, and a bank that is not 10 bytes of hex refused; on the
// recorded sensor's configuration taken as an SR47-8-1 board's, as the TypeScript app's check takes
// it, since the recording's own board (GSR+) has no ExG. Also the sensors and settings the library
// holds, and the rate rows in words.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:shimmer_capture/kit/device.dart';
import 'package:shimmer_capture/kit/event_log.dart';
import 'package:shimmer_capture/kit/exg_card.dart';
import 'package:shimmer_capture/kit/recorded.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

Future<String> loadTrace(String name) => File('assets/traces/$name.trace').readAsString();

/// A device on a recorded sensor of its own, connected: the handshake, then the two probes.
Future<Device> connectRecorded() async {
  final TraceSensor sensor = await recordedSensor(loadTrace);
  final Target target = Target('recorded', 'Shimmer3R (recorded)', Transport.recorded, () async => sensor);
  final Device d = Device(target, onChange: () {}, onLog: (LogEntry e) {});
  await d.connect();
  return d;
}

/// The gain as the card's control shows it: its option's label.
String? gain(Configuration c) {
  final int value = c.get('exg_gain');
  for (final Setting s in exgSettings(c).front.where((Setting s) => s.key == 'exg_gain')) {
    for (final SettingOption o in s.options) {
      if (o.value == value) return o.label;
    }
  }
  return null;
}

void main() {
  group('a bank of ExG registers', () {
    test('is 10 bytes of hex, and anything else is refused', () {
      const bank = [0x02, 0xa0, 0x10, 0x40, 0x40, 0x2d, 0x00, 0x00, 0x02, 0x03];
      expect(parseExgBank('02 a0 10 40 40 2d 00 00 02 03'), bank);
      expect(parseExgBank('0x02,0xA0,0x10,0x40,0x40,0x2D,0,0,2,3'), bank);
      for (final String bad in [
        'zz',
        '',
        '02 a0 10 40 40 2d 00 00 02',
        '02 a0 10 40 40 2d 00 00 02 03 04',
        '102 a0 10 40 40 2d 00 00 02 03',
      ]) {
        expect(() => parseExgBank(bad), throwsA(isA<ExgBankRefused>()), reason: bad);
      }
    });

    test('is shown as hex from configuration bytes 10-19 and 20-29', () {
      final bytes = List<int>.filled(40, 0);
      bytes[13] = 0x15;
      bytes[29] = 0xab;
      expect(exgBankHex(bytes, 0), '00 00 00 15 00 00 00 00 00 00');
      expect(exgBankHex(bytes, 1), '00 00 00 00 00 00 00 00 00 ab');
      expect(exgBankHex(List<int>.filled(25, 0), 1), '');
    });
  });

  test('a rate row reads as the TypeScript app writes it', () {
    expect(
      rateRowText(const RateRow(sensor: 'gyro', hz: 256, covers: true), 51.2),
      'Gyroscope: 256 Hz, keeps up with the 51.2 Hz stream',
    );
    expect(
      rateRowText(const RateRow(sensor: 'mag', hz: 10, covers: false), 51.2),
      'Magnetometer: 10 Hz, slower than the 51.2 Hz stream',
    );
  });

  test('the ExG card on the recorded sensor taken as an SR47 board', () async {
    final Device d = await connectRecorded();
    final Configuration own = d.editConfiguration()!;
    // The recording's own board has no ExG: no card, and ECG held with the boards that carry it named.
    expect(showsExgCard(own), isFalse);
    final ecg = heldSensors(own).where((h) => h.key == 'ecg').toList();
    expect(ecg, hasLength(1));
    expect(ecg.single.why, allOf(contains('GSR+ (SR48)'), contains('ECG/EMG/Resp (SR47)')));
    expect(heldSensors(own).any((h) => h.key == 'gsr'), isFalse);
    expect(heldSettings(own).any((h) => h.key == 'tcxo'), isTrue);
    own.dispose();

    final DeviceIdentity id = d.deviceIdentity!;
    final sr47 = DeviceIdentity(
      hardwareVersion: id.hardwareVersion,
      firmwareIdentifier: id.firmwareIdentifier,
      firmwareMajor: id.firmwareMajor,
      firmwareMinor: id.firmwareMinor,
      firmwareInternal: id.firmwareInternal,
      expansionBoardId: 47,
      expansionBoardRevision: 8,
      expansionBoardSpecial: 1,
    );
    final f = d.figures();
    final c = Configuration(d.deviceConfiguration, sr47);
    if (f.eventChannel == true) c.setEventChannel(true);
    if (f.audio == true) c.setAudio(true);
    expect(showsExgCard(c), isTrue);

    // Off and each mode the card offers, three unipolar inputs included; custom only while held.
    final List<ExgChoice> choices = exgChoices(c);
    expect(choices.map((m) => m.label), ['Off', 'ECG', 'EMG', 'Test signal', 'Respiration', 'Three unipolar inputs']);
    expect(choices.map((m) => m.sensor), ['', 'ecg', 'emg', 'exg_test', 'exg_respiration', 'exg_three_unipolar']);
    expect(choices.map((m) => m.index), [-1, 0, 1, 2, 3, 4]);
    expect(c.exgMode, -1);
    expect(exgHolds(c), startsWith('The chips hold: Off.'));

    // The gain and resolution up front, the rest under Advanced, none of them in the list.
    final settings = exgSettings(c);
    expect(settings.front.map((s) => s.key), ['exg_gain', 'exg_resolution']);
    expect(
      settings.advanced.map((s) => s.key),
      containsAll(['exg_rate', 'exg_reference_electrode', 'exg_respiration_detect_freq']),
    );
    expect(listedSettings(c).any((s) => s.key.startsWith('exg_')), isFalse);
    expect(listedSensors(c).any(isExgSensor), isFalse);
    expect(heldSensors(c).any((h) => isExgSensor(h.key)), isFalse);

    // One mode at a time, by the library's rules.
    c.setExgMode(0);
    expect(c.exgMode, 0);
    expect(c.sensorEnabled('ecg'), isTrue);
    c.setExgMode(1);
    expect(c.exgMode, 1);
    expect(c.sensorEnabled('emg'), isTrue);
    expect(c.sensorEnabled('ecg'), isFalse);
    expect(exgHolds(c), startsWith('The chips hold: EMG.'));

    // Three unipolar inputs, picked: held, custom still not offered, the reference at Fixed
    // Potential of the mode's two, and lead-off under Advanced.
    c.setExgMode(4);
    expect(c.exgMode, 4);
    expect(exgHolds(c), startsWith('The chips hold: Three unipolar inputs.'));
    expect(exgChoices(c).any((m) => m.sensor == 'exg_custom'), isFalse);
    final List<Setting> unipolar = exgSettings(c).advanced;
    final Setting reference = unipolar.firstWhere((Setting s) => s.key == 'exg_reference_electrode');
    expect(reference.options.map((o) => o.label), ['Fixed Potential', 'Inverse of Ch1+Ch2']);
    expect(c.get('exg_reference_electrode'), 0);
    expect(unipolar.any((Setting s) => s.key == 'exg_lead_off_detection'), isTrue);

    // The test signal at the Java driver's gain 1: 0x15 in CH1SET and CH2SET, bytes 3 and 4 of each bank.
    c.setExgMode(2);
    final test = [exgBankHex(c.bytes, 0), exgBankHex(c.bytes, 1)];
    for (final String bank in test) {
      final List<String> b = bank.split(' ');
      expect(b, hasLength(10), reason: bank);
      expect([b[3], b[4]], ['15', '15'], reason: bank);
    }
    expect(gain(c), '1');

    // A bank edited by hand: CH1SET and CH2SET at 0x05 is gain 6, and the card follows. The edit is
    // a new configuration; the one it was made from is left as it was.
    final List<String> typed = test[0].split(' ');
    typed[3] = '05';
    typed[4] = '05';
    final Configuration edited = editExgBank(
      c,
      0,
      typed.join(' '),
      sr47,
      eventChannel: f.eventChannel,
      audio: f.audio,
    );
    expect(gain(edited), '6');
    expect(exgBankHex(edited.bytes, 0).split(' ')[3], '05');
    expect(exgBankHex(edited.bytes, 1), test[1]);
    expect(exgBankHex(c.bytes, 0), test[0]);

    // Text that is not 10 bytes of hex is refused and changes nothing.
    expect(
      () => editExgBank(edited, 1, 'zz', sr47, eventChannel: f.eventChannel, audio: f.audio),
      throwsA(isA<ExgBankRefused>()),
    );
    expect(exgBankHex(edited.bytes, 1), test[1]);

    // Off turns the ExG sensors off.
    edited.setExgMode(-1);
    expect(edited.exgMode, -1);
    expect(edited.sensors.where(isExgSensor).where(edited.sensorEnabled), isEmpty);
    edited.dispose();
    c.dispose();
    await d.disconnect();
  });
}
