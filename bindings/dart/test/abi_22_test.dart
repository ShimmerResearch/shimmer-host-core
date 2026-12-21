// The calls of C ABI 22 through the Dart binding, beyond what the traces replay: the event channel
// and audio recording's calls, events and status flags, configuration bytes 232 and 233 and the
// firmware's checks on a configuration, the files written beside a data file, and an SD header's
// bytes 225 and 226. The same checks as the library's own tests of its C ABI.

import 'dart:io';
import 'dart:typed_data';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const traces = '../../conformance/traces';

/// Every call of a trace made on a new protocol, but its queries: the protocol, and every event.
(LogAndStreamProtocol, List<Event>) afterTrace(String name) {
  final p = LogAndStreamProtocol();
  final events = <Event>[];
  for (final line in File('$traces/$name').readAsLinesSync()) {
    final call = line.split('\t');
    if (call[0] != 'call') continue;
    final m = int.parse(call[2]), w = int.parse(call[3]);
    final arg = call.length > 4 ? call[4] : '';
    final out = switch (call[1]) {
      'connect' => p.connect(monotonicMs: m, wallMs: w),
      'receive' => p.receive(bytes(arg), monotonicMs: m, wallMs: w),
      'tick' => p.tick(monotonicMs: m, wallMs: w),
      'readstatus' => p.readStatus(monotonicMs: m, wallMs: w),
      'rebootondisconnect' => p.setRebootOnDisconnect(arg == '1', monotonicMs: m, wallMs: w),
      'probeevents' => p.probeEventChannel(monotonicMs: m, wallMs: w),
      'eventstream' => p.setEventStream(arg == '1', monotonicMs: m, wallMs: w),
      'readeventstatus' => p.readEventChannelStatus(monotonicMs: m, wallMs: w),
      'probeaudio' => p.probeAudio(monotonicMs: m, wallMs: w),
      'readaudiostatus' => p.readAudioStatus(monotonicMs: m, wallMs: w),
      'eventchannel' || 'audio' || 'firmwarerules' => null,
      _ => fail('$name calls ${call[1]}'),
    };
    events.addAll(out?.events ?? const []);
  }
  return (p, events);
}

/// The first call of a file records trace: its fields.
List<String> firstCall(String name) =>
    File('$traces/$name').readAsLinesSync().firstWhere((l) => l.startsWith('call\t')).split('\t');

/// The settings of configuration bytes 232 (the first three) and 233.
const wanted = ['button_mode', 'log_triggers', 'ttl_input', 'audio_mode', 'sound_level'];

List<String> keys(Configuration c) => [for (final s in c.settings) s.key];

/// Which of [wanted] a configuration offers.
List<bool> offered(Configuration c) => [for (final key in wanted) keys(c).contains(key)];

List<String> keysOf(FieldRecord record) => [for (final f in record.fields) f.key];

void main() {
  group('the event channel and audio recording (C ABI 22)', () {
    final calls = <String, Output Function(LogAndStreamProtocol)>{
      'probe_event_channel': (p) => p.probeEventChannel(monotonicMs: 1010, wallMs: 2010),
      'set_event_stream': (p) => p.setEventStream(true, monotonicMs: 1010, wallMs: 2010),
      'read_event_channel_status': (p) => p.readEventChannelStatus(monotonicMs: 1010, wallMs: 2010),
      'probe_audio': (p) => p.probeAudio(monotonicMs: 1010, wallMs: 2010),
      'read_audio_status': (p) => p.readAudioStatus(monotonicMs: 1010, wallMs: 2010),
    };
    for (final MapEntry(key: name, value: call) in calls.entries) {
      test('$name is from READY only', () {
        final p = LogAndStreamProtocol();
        expect(p.eventChannel, isNull);
        expect(p.audio, isNull);
        p.connect(monotonicMs: 1000, wallMs: 2000);
        final out = call(p);
        expect(out.writes, isEmpty);
        expect(out.events.first.message, '$name() not sent; called in state Connecting');
        expect(p.state, State.connecting);
        expect(p.eventChannel, isNull, reason: 'the device was never asked');
        expect(p.audio, isNull);
        p.dispose();
      });
    }

    test("the event channel's probe, status and records read as their fields", () {
      final (p, events) = afterTrace('logandstream/event_channel_status_read.trace');
      expect(
        events.where((e) => e.type == EventType.discarded).map((e) => e.message),
        contains(
          'read_event_channel_status() not sent; the device has not said whether it has the event channel '
          '(probe_event_channel)',
        ),
      );
      final probe = events.firstWhere((e) => e.type == EventType.eventStreamResult).eventStream!;
      expect((probe.complete, probe.enabled), (true, false));
      expect(probe.message, 'event stream off: acknowledged; the firmware has the event channel');
      final s = events.firstWhere((e) => e.type == EventType.eventChannelStatus).eventChannelStatus!;
      expect(
        (s.inputsEnabled, s.streaming, s.fileOpen, s.fileError, s.ttlArmed, s.ttlThrottled),
        (3, true, false, false, true, false),
      );
      expect((s.state, s.nextSeq, s.sessionDropped, s.linkLost), (1, 4, 0, 2));
      expect(
        s.message,
        'inputs 0x03, streaming, TTL armed, state 0x01, next seq 4, 0 dropped this session, 2 lost on the link',
      );
      expect(p.eventChannel, isTrue);
      // An event of another kind has none of them.
      expect(events.first.eventStream, isNull);
      expect(events.first.eventRecord, isNull);
      expect(events.first.eventChannelStatus, isNull);
      p.dispose();

      final (q, idle) = afterTrace('logandstream/event_channel_records_while_idle.trace');
      final optIn = idle.firstWhere((e) => e.type == EventType.eventStreamResult).eventStream!;
      expect((optIn.complete, optIn.enabled), (true, true));
      final records = idle.map((e) => e.eventRecord).nonNulls;
      expect(records.map((r) => (r.kind, r.flags, r.seq, r.ticks, r.channel, r.state, r.dropped, r.message)), [
        (2, 0, 0, 1000, 255, 0, 0, 'Initial state'),
        (1, 0, 1, 5000, 0, 1, 0, 'Button pressed'),
        (1, 0, 2, 6000, 0, 0, 0, 'Button released'),
        (1, 0, 3, 7000, 0, 1, 0, 'Button pressed'),
      ]);
      q.dispose();
    });

    test("the audio probe and the recorder's status read as their fields", () {
      final (p, events) = afterTrace('logandstream/audio_status_read.trace');
      expect(
        events.where((e) => e.type == EventType.discarded).map((e) => e.message),
        contains('read_audio_status() not sent; the device has not said whether it records audio (probe_audio)'),
      );
      final support = events.firstWhere((e) => e.type == EventType.audioSupport).audioSupport!;
      expect(support.supported, isTrue);
      expect(support.message, 'audio recording: answered GET_AUDIO_STATUS; the firmware records audio');
      final s = events.firstWhere((e) => e.type == EventType.audioStatus).audioStatus!;
      expect((s.version, s.mode, s.state, s.fault, s.seconds, s.silenceSamples), (1, 2, 2, 4, 240, 65536));
      expect((s.escapeDrains, s.writeErrors, s.adfErrors, s.adfSaturation), (140, 0, 270, 266));
      expect((s.fingerprintChunks, s.fingerprintChunksSkipped), (59, 3));
      expect(s.message, startsWith('mode 2, Recording, fault: The card fell behind; silence was written, 240 s, '));
      expect(p.audio, isTrue);
      expect(events.first.audioSupport, isNull);
      expect(events.first.audioStatus, isNull);
      p.dispose();

      // Silence for a second says no, and leaves the link READY.
      final (q, unanswered) = afterTrace('logandstream/audio_probe_unanswered.trace');
      final no = unanswered.firstWhere((e) => e.type == EventType.audioSupport).audioSupport!;
      expect(no.supported, isFalse);
      expect(q.audio, isFalse);
      expect(q.state, State.ready);
      q.dispose();
    });

    test('a status carries the audio flags, and none where the firmware does not send them', () {
      final (p, events) = afterTrace('logandstream/audio_status_pushed_with_its_bits.trace');
      final statuses = events.map((e) => e.status).nonNulls;
      expect(statuses.map((s) => (s.sdLogging, s.usbPluggedIn, s.audioRecording, s.audioFault)), [
        (false, false, false, false),
        (true, false, true, false),
        (false, true, false, true),
        (false, false, false, false),
      ]);
      p.dispose();

      // A Shimmer3 sends one status byte: none of the three flags of the second.
      final (q, older) = afterTrace('logandstream/status_read_shimmer3.trace');
      final shimmer3 = older.map((e) => e.status).nonNulls;
      expect(shimmer3, isNotEmpty);
      expect(shimmer3.map((s) => (s.usbPluggedIn, s.audioRecording, s.audioFault)).toSet(), {(null, null, null)});
      q.dispose();
    });
  });

  group('configuration bytes 232 and 233 (C ABI 22)', () {
    test("a device's configuration offers a byte's settings where the device has said it has the byte", () {
      const none = [false, false, false, false, false];
      const cases = [
        // The event channel found, audio never asked about. Each device's button mode is "As before",
        // so its log triggers are held, not offered (settingGate).
        ('logandstream/event_channel_probe_answered.trace', true, null, [true, false, true, false, false]),
        ('logandstream/event_channel_probe_refused.trace', false, null, none),
        ('logandstream/event_channel_not_asked_v1_00_051.trace', false, null, none),
        // Audio found, the event channel never asked about.
        ('logandstream/audio_probe_answered.trace', null, true, [false, false, false, true, true]),
        ('logandstream/audio_not_asked_v1_01_026.trace', null, true, [false, false, false, true, true]),
        ('logandstream/audio_probe_unanswered.trace', null, false, none),
        ('logandstream/audio_not_asked_v1_01_024.trace', null, false, none),
      ];
      for (final (trace, eventChannel, audio, settings) in cases) {
        final (p, _) = afterTrace(trace);
        expect((p.eventChannel, p.audio), (eventChannel, audio), reason: trace);
        final c = p.editConfiguration()!;
        expect(offered(c), settings, reason: trace);

        // The same bytes read some other way: neither byte's settings until the host says so, and
        // then the rest as they were.
        final other = Configuration(c.bytes, p.deviceIdentity!);
        final plain = keys(other);
        expect(offered(other), none, reason: trace);
        other.setEventChannel(true);
        expect(offered(other), [true, false, true, false, false], reason: trace);
        expect(other.settingGate('log_triggers'), contains('As before'), reason: trace);
        other.setAudio(true);
        expect(offered(other), [true, false, true, true, true], reason: trace);
        expect(keys(other).length, plain.length + 4, reason: 'and nothing else changed');
        other.setEventChannel(false);
        other.setAudio(false);
        expect(keys(other), plain, reason: trace);
        other.dispose();
        c.dispose();
        p.dispose();
      }
    });

    test('a Shimmer3 has no microphone: saying it records audio brings nothing in', () {
      final (p, _) = afterTrace('logandstream/status_read_shimmer3.trace');
      expect(p.deviceIdentity!.hardwareVersion, 3);
      final c = p.editConfiguration()!;
      final before = keys(c);
      c.setAudio(true);
      expect(keys(c), before);
      c.dispose();
      p.dispose();
    });

    test("the firmware's checks are made on a configuration, for the connected device", () {
      final (p, _) = afterTrace('logandstream/event_channel_probe_answered.trace');
      final c = p.editConfiguration()!;
      // The device's own configuration needs no correcting twice.
      c.applyFirmwareRules(p);
      expect(c.applyFirmwareRules(p), 0);
      // Every press recorded and an undock start: a press cannot start logging, so the firmware
      // holds Start Logging On Button Press off, and the check does it first.
      c.set('button_mode', 5);
      c.set('log_triggers', 1);
      c.set('button_start', 1);
      expect(c.applyFirmwareRules(p), 1);
      expect(c.get('button_start'), 0);
      expect(c.get('button_mode'), 5);
      expect(c.applyFirmwareRules(p), 0);

      // A protocol that has read no device: only the TCXO rule, whatever the bytes hold.
      final held = c.bytes;
      held[218] |= 0x10;
      held[232] = 0xFF;
      held[233] = 0xFF;
      final other = Configuration(held, p.deviceIdentity!);
      final fresh = LogAndStreamProtocol();
      expect(other.applyFirmwareRules(fresh), 1);
      final after = other.bytes;
      expect((after[218] & 0x10, after[232], after[233]), (0, 0xFF, 0xFF));
      fresh.dispose();
      expect(() => other.applyFirmwareRules(fresh), throwsStateError, reason: 'a disposed protocol says so');
      other.dispose();
      c.dispose();
      p.dispose();
    });

    test('the modes that keep raw audio are told', () {
      for (var value = 0; value < 256; value++) {
        expect(Configuration.audioModeRecordsSpeech(value), (value & 3) >= 2, reason: '$value');
      }
      expect(
        () => Configuration.audioModeRecordsSpeech(256),
        throwsA(isA<InvalidArgument>().having((e) => e.what, 'what', 'an audio mode is a byte, not 256')),
      );
      expect(() => Configuration.audioModeRecordsSpeech(-1), throwsA(isA<InvalidArgument>()));
    });
  });

  group('the files written beside a data file (C ABI 22)', () {
    test('a host pairs them with a data file by path', () {
      expect(SdCompanionKind.all.map((k) => (k.index, k.name, k.extensions.join(' '))), [
        (0, 'events', ''),
        (1, 'audio', '.WAV .AFP'),
      ]);
      final p = LogAndStreamProtocol();
      const file = 'data/T_1/S-000/001';
      expect(p.sdCompanionPath(file, kind: 0), 'events/T_1/S-000/001');
      expect(p.sdCompanionPath(file, kind: 1, fileExtension: 0), 'audio/T_1/S-000/001.WAV');
      expect(p.sdCompanionPath(file, kind: 1, fileExtension: 1), 'audio/T_1/S-000/001.AFP');
      expect(p.sdCompanionPath('data/T_1/S-000', kind: 1), 'audio/T_1/S-000');
      // An extension the kind has not, a kind there is not, a path outside data/.
      expect(p.sdCompanionPath(file, kind: 0, fileExtension: 0), isNull);
      expect(p.sdCompanionPath(file, kind: 1, fileExtension: 2), isNull);
      expect(p.sdCompanionPath(file, kind: 1, fileExtension: -2), isNull);
      expect(p.sdCompanionPath(file, kind: 2), isNull);
      expect(p.sdCompanionPath('events/T_1/S-000/001', kind: 0), isNull);
      expect(p.sdCompanionPath('', kind: 0), isNull);

      expect(p.sdDataPathForCompanion('events/T_1/S-000/001'), file);
      expect(p.sdDataPathForCompanion('audio/T_1/S-000/001.AFP'), file);
      expect(p.sdDataPathForCompanion('audio/T_1/S-000'), 'data/T_1/S-000');
      expect(p.sdDataPathForCompanion(file), isNull);
      expect(p.sdDataPathForCompanion('audiox/T_1'), isNull);
      p.dispose();
    });

    test('a file that does not read says why', () {
      Matcher refused(String why) => throwsA(isA<Refused>().having((e) => e.reason, 'reason', why));
      expect(() => FileRecords.parseEventFile([]), refused('too short to be an event file'));
      expect(() => FileRecords.parseAudioWavHeader([]), refused("an audio WAV's header is 512 bytes; got 0"));
      expect(() => FileRecords.parseAudioFingerprintFile([]), refused('too short to be a fingerprint file'));
    });

    test('an event file reads as its header and its records', () {
      // A header and one record, the file's last.
      final file = Uint8List(64 + 16);
      file.setAll(0, [...'SEVT'.codeUnits, 0x01, 0x40, 0x10, 0x0A]);
      file[64] = 3;
      file[65] = 0x80;
      file[76] = 0xFF;
      final events = FileRecords.parseEventFile(file);
      expect(events.records, hasLength(2));
      expect(events.header, same(events.records.first));
      expect(events.header.number('version'), 1);
      expect(events.header.number('header_length'), 64);
      expect(events.header.number('record_length'), 16);
      expect(events.header.number('hardware_version'), 10);
      expect(events.header.number('complete'), 1);
      final last = events.records[1];
      expect(keysOf(last), ['kind', 'flags', 'seq', 'ticks', 'channel', 'state', 'dropped', 'describe']);
      expect(last.number('kind'), 3);
      expect(last.number('flags'), 0x80);
      expect(last.number('channel'), 255);
      expect(last.text('describe'), 'End of file');
      expect(last.number('describe'), isNull, reason: 'a text field has no number');
      expect(last.text('kind'), isNull, reason: 'a number field has no text');
    });

    test("a WAV's header and a fingerprint file read from their bytes", () {
      final wav = firstCall('logandstream/file_records_audio_wav_headers.trace');
      final header = FileRecords.parseAudioWavHeader(bytes(wav[3]), fileLength: int.parse(wav[2])).header;
      expect(header.text('mac'), 'CF9B9E3615BC');
      expect(header.number('mode'), 3);
      expect(header.number('closed'), 1);
      expect(header.number('samples'), 57600000);
      expect(Configuration.audioModeRecordsSpeech(header.number('mode')!.toInt()), isTrue);

      final fingerprint = FileRecords.parseAudioFingerprintFile(
        bytes(firstCall('logandstream/file_records_audio_fingerprint_files.trace')[2]),
      );
      expect(fingerprint.header.number('chunks'), 2);
      expect(fingerprint.records.skip(1).map((r) => r.text('kind')), [
        'CHUNK',
        'LANDMARK',
        'LANDMARK',
        'CHUNK',
        'LANDMARK',
      ]);
      expect(fingerprint.records[2].number('hash'), 336592899);
    });
  });

  group("an SD header's bytes 225 and 226 (C ABI 22)", () {
    const sd = '../../tests/data/sd';
    for (final (name, shimmer3r) in [('shimmer3r_bmp390_gsr.bin', true), ('shimmer3_gsr_ppg.bin', false)]) {
      test('$name: from a file and from a session, once its header is read', () {
        final data = File('$sd/$name').readAsBytesSync();
        final f = SdDataFile();
        final s = SdSession();
        expect([f.buttonLogMode, f.audioMode, s.buttonLogMode, s.audioMode], everyElement(isNull));
        f.receive(data);
        s.startFile('000');
        s.receive(data);
        // Byte 226 only from a Shimmer3R.
        final audio = shimmer3r ? data[226] : null;
        expect((f.buttonLogMode, f.audioMode), (data[225], audio));
        expect((s.buttonLogMode, s.audioMode), (data[225], audio));
        f.dispose();
        s.dispose();
      });
    }
  });
}
