// ShimmerSession, the host over a link, against TraceSensor (the core's recorded sensor, C ABI 25)
// answering from the recorded Shimmer3R session: the handshake, a stream, a stop, the battery and
// status, the device's clock, logging, the factory test, the SD card, a dropped link, a link that
// does not open, and bytes a byte at a time; the event markers and audio recording (C ABI 22); and
// the Bluetooth module's update over the recorded sensor's update channel. As the TypeScript
// binding's session tests check it.

import 'dart:typed_data';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

String trace(String name) => traceFile(name).readAsStringSync();

TraceSensor sensor() => TraceSensor([trace('shimmer3r_session'), trace('status_read_on_demand_while_ready')]);

Future<void> sleep(int ms) => Future.delayed(Duration(milliseconds: ms));

/// A link over another that delivers its bytes one at a time.
final class Bytewise implements Link {
  Bytewise(this.inner);
  final Link inner;
  @override
  String get name => inner.name;
  @override
  String get description => inner.description;
  @override
  Future<void> open(void Function(Uint8List) onBytes, void Function(String) onLost) => inner.open((bytes) {
    for (final b in bytes) {
      onBytes(Uint8List.fromList([b]));
    }
  }, onLost);
  @override
  Future<void> write(Uint8List bytes) => inner.write(bytes);
  @override
  Future<void> close() => inner.close();
  @override
  UpdateChannel? moduleUpdate() => null;
}

/// A link that never opens.
final class Refusing implements Link {
  @override
  String get name => 'Shimmer3R-OFF';
  @override
  String get description => 'BLE';
  @override
  Future<void> open(void Function(Uint8List) onBytes, void Function(String) onLost) async =>
      throw StateError('the device is out of range');
  @override
  Future<void> write(Uint8List bytes) async {}
  @override
  Future<void> close() async {}
  @override
  UpdateChannel? moduleUpdate() => null;
}

void main() {
  test('the handshake against the recorded Shimmer3R, then a stream and a stop', () async {
    var samples = 0;
    final s = ShimmerSession(sensor(), onSample: (_, _) => samples++);
    try {
      await s.start();
      expect(s.state, State.ready);
      expect(s.identity, startsWith('Shimmer3R '));
      expect(s.samplingRate, greaterThan(0));
      expect(s.battery, isNotNull, reason: 'the handshake reads the battery');
      await s.startStreaming();
      await sleep(1500);
      expect(samples, greaterThan(30), reason: '$samples samples in 1.5 s at ${s.samplingRate} Hz');
      await s.stopStreaming();
      expect(s.state, State.ready);
    } finally {
      await s.close();
    }
  });

  test('reads the battery and the status on request', () async {
    final s = ShimmerSession(sensor());
    try {
      await s.start();
      final battery = await s.readBattery();
      expect(battery.volts, inExclusiveRange(3, 4.5));
      final status = await s.readStatus();
      expect(s.status?.docked, status.docked);
      expect(s.status?.sdPresent, status.sdPresent);
    } finally {
      await s.close();
    }
  });

  test("reads the device's clock, and sets it", () async {
    final link = TraceSensor([trace('shimmer3r_session'), trace('clock_read_and_set')]);
    final s = ShimmerSession(link);
    try {
      await s.start();
      // The handshake set the device's clock from this host's, and it has run since: it reads this
      // host's time, not the time the recording read.
      final read = await s.readRealTimeClock();
      expect((read - wallMs()).abs(), lessThan(2000), reason: 'read $read, this host ${wallMs()}');
      await s.setRealTimeClock();
      expect(link.writes.last[0], 0x8f, reason: 'SET_RWC');
      expect(((await s.readRealTimeClock()) - wallMs()).abs(), lessThan(2000));
      await sleep(50);
      expect(s.state, State.ready);
    } finally {
      await s.close();
    }
  });

  test('starts and stops SD logging, and stays READY', () async {
    final link = TraceSensor([trace('shimmer3r_session'), trace('logging_started'), trace('logging_stopped')]);
    final s = ShimmerSession(link);
    try {
      await s.start();
      final started = await s.startLogging();
      expect(started.complete, isTrue, reason: started.message);
      expect(started.message, startsWith('SD logging start: acknowledged'));
      expect(link.writes.sublist(link.writes.length - 2).map((w) => w[0]), [0x8f, 0x92]);
      expect(s.state, State.ready);
      final stopped = await s.stopLogging();
      expect(stopped.complete, isTrue);
      expect(stopped.message, 'SD logging stop: acknowledged');
      expect(s.state, State.ready);
    } finally {
      await s.close();
    }
  });

  test('the recorded sensor sends a stream in whole packets, so a stop after all of it is acknowledged', () async {
    // A start answered with an ACK and 20 five-byte packets, then 3 bytes of a 21st, as a recording
    // cut inside a packet ends.
    String packet(int n) => '00${n.toRadixString(16).padLeft(2, '0')}aabbcc';
    final stream = '${List.generate(20, packet).join()}00ffaa';
    final recorded = ['write\t07', 'call\treceive\t10\t0\tff', 'call\treceive\t20\t0\t$stream'].join('\n');
    final link = TraceSensor([recorded]);
    final received = <int>[];
    await link.open(received.addAll, (_) {});
    // Waits for the bytes, however slow the machine, then a little longer for any that should not come.
    Future<void> arrived(int count) async {
      for (var waited = 0; received.length < count && waited < 5000; waited += 20) {
        await sleep(20);
      }
      await sleep(40);
    }

    await link.write(Uint8List.fromList([0x07]));
    await arrived(1 + 20 * 5);
    expect(received.length, 1 + 20 * 5, reason: 'the ACK and 20 whole packets');
    await link.write(Uint8List.fromList([0x20]));
    await arrived(1 + 20 * 5 + 1);
    // The STOP's ACK, not the rest of a packet; with no checksum asked for on this link, a bare ACK.
    expect(received.sublist(1 + 20 * 5), [0xff], reason: "the STOP's ACK, not the rest of a packet");
    await link.close();
  });

  test('runs the factory test, completes with its report, and is READY again', () async {
    // The chips suite, its report in 20-byte reads, then a status the device pushed.
    final link = TraceSensor([trace('factory_test_split_with_a_status_after_it')]);
    final states = <State>[];
    final s = ShimmerSession(
      link,
      onEvent: (e, _) {
        if (e.type == EventType.stateChanged) states.add(e.state!);
      },
    );
    try {
      await s.start();
      final result = await s.factoryTest(2);
      expect(link.writes.last[0], 0xa8, reason: 'SET_FACTORY_TEST');
      expect(result.complete, isTrue);
      expect(result.outcome, FactoryTestOutcome.complete);
      expect(result.suite, 2);
      expect(result.verdict, FactoryTestVerdict.pass);
      expect(result.failureMask, 0);
      expect(result.report, matches(RegExp(r'^//\*+ TEST START \*+//\r\n')));
      expect(result.report, matches(RegExp(r'\r\nOverall Result = PASS\r\n//\*+ TEST END \*+//\r\n$')));
      expect(states, contains(State.factoryTesting));
      expect(s.state, State.ready);
      await sleep(50);
      expect(s.status?.sdPresent, isTrue, reason: 'the status pushed after the report');
    } finally {
      await s.close();
    }
  });

  test("reads the Bluetooth module's version and the MAC address, and toggles the red LED", () async {
    final s = ShimmerSession(TraceSensor([trace('bt_version_read'), trace('red_led_toggled')]));
    try {
      await s.start();
      expect(s.macAddress, 'E747AA7D2F31');
      expect(
        await s.readBluetoothModuleVersion(),
        'CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1',
      );
      final toggled = await s.toggleLed();
      expect(toggled.complete, isTrue);
      expect(toggled.message, "red LED toggle: acknowledged; the device's status says whether it is on");
      expect(s.state, State.ready);
    } finally {
      await s.close();
    }
  });

  test("a listing the card refuses fails with its result and the firmware's status", () async {
    const session = 'DefaultTrial_1790927000/Shimmer_2F31-000';
    final s = ShimmerSession(TraceSensor([trace('sd_card_companions')]));
    try {
      await s.start();
      expect((await s.sdListAll('events/$session')).length, 2);
      // The card has no audio folder for this session: FatFs FR_NO_PATH, not a listing that failed.
      Object? thrown;
      try {
        await s.sdListAll('audio/$session');
      } catch (e) {
        thrown = e;
      }
      expect(thrown, isA<SdListingException>());
      final e = thrown! as SdListingException;
      expect(e, isA<SessionException>(), reason: "still a SessionException, with the listing's message");
      expect(e.message, e.result.message);
      expect(e.message, startsWith('SD listing of audio/$session: refused'));
      expect(e.status, 5);
      expect(e.result.complete, isFalse);
      expect(e.path, 'audio/$session');
      expect(e.listed, 0);
    } finally {
      await s.close();
    }
  });

  test("reads the SD card's free space, lists a directory whole, and downloads a file in order", () async {
    final link = TraceSensor([
      trace('sd_free_space'),
      trace('sd_list_directory_paged'),
      trace('sd_download_two_windows'),
    ]);
    final states = <State>[];
    final s = ShimmerSession(
      link,
      onEvent: (e, _) {
        if (e.type == EventType.stateChanged) states.add(e.state!);
      },
    );
    try {
      await s.start();
      final free = await s.sdFreeSpace();
      expect(free.command, SdCommand.freeSpace);
      expect(free.figures, [15558144, 15558656]);
      final entries = await s.sdListAll('data');
      expect(entries.length, 19);
      expect(entries.first.name, 'DefaultTrial_1790927000');
      expect(entries.last.name, 'Trial_16');

      const path = 'data/DefaultTrial_1790927000/Shimmer_2F31-000/002';
      var at = 0;
      final result = await s.sdDownload(
        path,
        onData: (offset, bytes) {
          expect(offset, at, reason: 'in order, with no gap');
          for (var i = 0; i < bytes.length; i++) {
            expect(bytes[i], ((at + i) * 7) % 251);
          }
          at += bytes.length;
        },
      );
      expect(result.complete, isTrue);
      expect(result.figures, [132072, 2, 0, 0]);
      expect(at, 132072);
      expect(states, contains(State.transferring));
      expect(s.state, State.ready);
      expect(
        s.protocol.sdBackupPath(path, importStamp: '2026-11-03_14.25.01'),
        '2026-11-03_14.25.01/e747aa7d2f31/$path',
      );
    } finally {
      await s.close();
    }
  });

  test('the event markers and audio recording over the recorded sensor (C ABI 22)', () async {
    // As each Capture app runs the view (bindings/CAPTURE.md), but for its configuration write.
    final link = TraceSensor([trace('events_and_audio_view')]);
    final records = <EventRecord>[];
    final s = ShimmerSession(
      link,
      onEvent: (e, _) {
        if (e.type == EventType.eventRecord) records.add(e.eventRecord!);
      },
    );
    try {
      await s.start();
      expect((s.eventChannel, s.audio), (null, null));
      // Not asked yet: the library sends neither read, and each fails at once, saying why.
      await expectLater(
        s.readEventChannelStatus(),
        throwsA(
          isA<SessionException>().having(
            (e) => e.message,
            'message',
            startsWith('read_event_channel_status() not sent; the device has not said whether it has'),
          ),
        ),
      );
      await expectLater(
        s.readAudioStatus(),
        throwsA(
          isA<SessionException>().having((e) => e.message, 'message', startsWith('read_audio_status() not sent; ')),
        ),
      );
      expect(s.state, State.ready, reason: 'a read that is not sent fails nothing else');

      final audio = await s.probeAudio();
      expect(audio.supported, isTrue, reason: audio.message);
      final probe = await s.probeEventChannel();
      expect((probe.complete, probe.enabled), (true, false), reason: probe.message);
      expect(link.writes.last, [0xb7, 0x03, 0x00], reason: 'SET_FEATURE, the event stream off');
      expect((s.eventChannel, s.audio), (true, true));
      // Taken afresh after the probes, the configuration has both bytes' settings.
      final c = s.editConfiguration()!;
      expect(
        c.settings.map((setting) => setting.key),
        containsAll(['button_mode', 'ttl_input', 'audio_mode', 'sound_level']),
      );
      // Its button mode is "As before": the log triggers are held, not offered.
      expect(c.settings.map((setting) => setting.key), isNot(contains('log_triggers')));
      expect(c.settingGate('log_triggers'), contains('As before'));
      c.dispose();

      final on = await s.setEventStream(true);
      expect((on.complete, on.enabled), (true, true), reason: on.message);
      // The inputs' state comes with the ACK; the press and its release as recorded, 1.5 s on.
      for (var waited = 0; records.length < 3 && waited < 5000; waited += 50) {
        await sleep(50);
      }
      expect(records.map((r) => (r.seq, r.kind, r.channel, r.state, r.message)), [
        (0, 2, 255, 0, 'Initial state'),
        (1, 1, 0, 1, 'Button pressed'),
        (2, 1, 0, 0, 'Button released'),
      ]);
      final status = await s.readEventChannelStatus();
      expect((status.inputsEnabled, status.streaming, status.ttlArmed, status.nextSeq), (3, true, true, 3));
      final recorder = await s.readAudioStatus();
      expect((recorder.mode, recorder.state, recorder.fault), (1, 0, 0));
      expect(recorder.message, startsWith('mode 1, Off, fault: None'));
      final off = await s.setEventStream(false);
      expect((off.complete, off.enabled), (true, false), reason: off.message);
      expect(s.state, State.ready);
    } finally {
      await s.close();
    }
  });

  test('a link that drops mid-stream ends the session, and what was awaited fails', () async {
    final link = sensor();
    String? ended;
    final s = ShimmerSession(link, onEnded: (why, _) => ended = why);
    await s.start();
    await s.startStreaming();
    final stopping = s.stopStreaming();
    link.drop('out of range');
    await expectLater(stopping, throwsA(isA<SessionException>().having((e) => e.message, 'message', 'out of range')));
    expect(ended, 'out of range');
    await expectLater(s.readBattery(), throwsA(isA<SessionException>()));
    await s.close();
  });

  test('a closed session refuses further steps, and closes twice', () async {
    final s = ShimmerSession(sensor());
    await s.close();
    await s.close();
    await expectLater(s.start(), throwsA(isA<SessionException>()));
  });

  test('start() opens the link, once; a link that does not open fails start(), and then every step', () async {
    final link = sensor();
    final s = ShimmerSession(link);
    try {
      await s.start();
      await expectLater(s.start(), throwsA(isA<SessionException>()));
      await expectLater(link.open((_) {}, (_) {}), throwsStateError);
    } finally {
      await s.close();
    }
    final failed = ShimmerSession(Refusing());
    await expectLater(
      failed.start(),
      throwsA(isA<SessionException>().having((e) => e.message, 'message', contains('out of range'))),
    );
    await expectLater(
      failed.readBattery(),
      throwsA(isA<SessionException>().having((e) => e.message, 'message', startsWith('the link did not open'))),
    );
    await failed.close();
  });

  test('the handshake and a stream over a link that delivers a byte at a time', () async {
    var samples = 0;
    final s = ShimmerSession(Bytewise(sensor()), onSample: (_, _) => samples++);
    try {
      await s.start();
      expect(s.state, State.ready);
      await s.startStreaming();
      await sleep(1000);
      expect(samples, greaterThan(20));
      await s.stopStreaming();
    } finally {
      await s.close();
    }
  });

  test("the Bluetooth module's update over the recorded sensor's channel: taken, and the session ends", () async {
    String? ended;
    final s = ShimmerSession(
      TraceSensor([trace('if820_shimmer3r_v1_01_022'), trace('shimmer3r_session')]),
      onEnded: (why, _) => ended = why,
    );
    await s.start();
    final image = Uint8List.fromList(List.generate(1300, (i) => i * 31 % 256));
    var lastSent = 0;
    final result = await s.updateModule(image, onProgress: (sent, _) => lastSent = sent);
    expect(result.complete, isTrue, reason: result.message);
    expect(result.bytes, 1300);
    expect(lastSent, 1300);
    await sleep(100);
    expect(ended, contains('restarted'));
    await s.close();
  });
}
