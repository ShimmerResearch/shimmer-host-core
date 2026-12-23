// The check bindings/CAPTURE.md asks of every Capture app: every command driven on one device,
// failing on any error. CI runs it against the recorded sensor (test/check_test.dart); the app runs
// it on a real unit with --check, leaving out what changes the unit.

import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

import 'cards.dart';
import 'clock.dart';
import 'configure.dart';
import 'device.dart';
import 'event_log.dart';
import 'figures.dart';
import 'markers.dart';
import 'names_card.dart';
import 'recording.dart';
import 'sd_card.dart';

/// Waits until [condition] holds, for up to [seconds]; whether it did.
Future<bool> eventually(double seconds, bool Function() condition) async {
  final end = DateTime.now().add(Duration(milliseconds: (seconds * 1000).round()));
  while (DateTime.now().isBefore(end)) {
    if (condition()) return true;
    await Future<void>.delayed(const Duration(milliseconds: 20));
  }
  return condition();
}

/// shimmer-capture-web's file: names led by HostTime_ms and TIMESTAMP, units led by ms and ticks,
/// then [rows] rows of as many values; CRLF.
bool csvIsWhole(File file, int rows) {
  final String text;
  try {
    text = file.readAsStringSync();
  } catch (_) {
    return false;
  }
  if (!text.endsWith('\r\n') || rows <= 0) return false;
  final lines = text.split('\r\n');
  if (lines.length != 2 + rows + 1) return false;
  final names = lines[0].split(',');
  final units = lines[1].split(',');
  return names.take(2).join(',') == 'HostTime_ms,TIMESTAMP' &&
      units.take(2).join(',') == 'ms,ticks' &&
      units.length == names.length &&
      names.skip(2).every((n) => n.endsWith('_CAL') || n.endsWith('_RAW')) &&
      lines.sublist(2, 2 + rows).every((l) => l.split(',').length == names.length);
}

/// Connect and handshake, read the battery and the status, start, record and check the CSV, stop,
/// the event markers and audio view (before any other configuration write),
/// write the sampling rate, edit the configuration and write it, read the calibrations and write
/// one, start and stop logging and update the SD configuration file, the names, the SD card (a
/// session downloaded with its companion files left on the card, then another with Consensys backup
/// layout off, each data file with its event file, WAV and fingerprint file), the data-rate test,
/// the factory test and its report, the Bluetooth module's version by its label, the MAC, the clock
/// read and set, the red LED twice, the clock drift and its file, the module's image chosen and its
/// update (the recorded sensor only), disconnect, connect again. Without [changes], what changes a
/// unit is left out. What failed, in words; empty if nothing did.
Future<List<String>> runCheck(
  Target target,
  Directory folder, {
  double streamSeconds = 3,
  bool changes = true,
  void Function(String line) say = _ignore,
}) async {
  final problems = <String>[];
  final logged = <LogEntry>[];
  int count(String prefix) => logged.where((e) => e.text.startsWith(prefix)).length;
  String? last(String prefix) => logged.where((e) => e.text.startsWith(prefix)).lastOrNull?.text;
  Device make() => Device(
    target,
    onChange: () {},
    onLog: (e) {
      logged.add(e);
      say('  ${e.line}');
    },
  );
  void step(String what, bool ok) {
    say('${ok ? 'ok  ' : 'FAIL'} $what');
    if (!ok) problems.add(what);
  }

  final d = make();
  try {
    await d.connect();
  } catch (e) {
    step('connect and handshake: $e', false);
    return problems;
  }
  var f = d.figures();
  step('connect and handshake: ${f.hardware ?? '-'}', f.ready);

  final batteries = count('battery:');
  await d.readBattery();
  step('read battery', count('battery:') > batteries);
  final statuses = count('status:');
  await d.readStatus();
  step('read status', count('status:') > statuses);

  await d.startStreaming();
  step('start', d.figures().streaming);
  try {
    d.startRecording(folder);
  } catch (e) {
    step('record: $e', false);
  }
  await Future<void>.delayed(Duration(milliseconds: (streamSeconds * 1000).round()));
  f = d.figures();
  final file = f.recording;
  await d.stopRecording();
  final rows = d.f.recordedRows;
  step(
    'stream $streamSeconds s: ${f.samples} samples, ${f.missing} missing, reception ${formatted(f.reception, 2)} %',
    f.samples > 0 && f.missing == 0,
  );
  step('record: $rows rows in ${file ?? 'no file'}', file != null && csvIsWhole(File(file), rows));
  await d.stopStreaming();
  step('stop', d.figures().ready);

  // The event markers and audio view: what the probes at READY said; then, as the recorded sensor
  // holds it, its three settings written, the markers on, the records listed, both statuses read,
  // the markers off. Before any other configuration write: the recorded sensor answers every
  // read-back after this one with these settings in. On a unit, only what the probes said and the
  // status reads, each where its probe said yes.
  final bool asRecorded = changes && target.transport == Transport.recorded;
  f = d.figures();
  step(
    'event markers and audio: the firmware has event markers ${asked(f.eventChannel)}, '
    'audio recording ${asked(f.audio)}',
    asRecorded ? f.eventChannel == true && f.audio == true : f.eventChannel != null && f.audio != null,
  );
  if (asRecorded) {
    final Configuration? edit = d.editConfiguration();
    if (edit == null) {
      step('event markers and audio: no configuration to edit', false);
    } else {
      // The recorded edit, in its order: presses recorded only, the TTL input recorded, the
      // fingerprint. It keeps no raw audio, so Write does not ask.
      String? refused;
      try {
        edit.set('button_mode', 5);
        edit.set('ttl_input', 1);
        edit.set('audio_mode', 1);
      } on ShimmerLibraryException catch (e) {
        refused = '$e';
      }
      final int changed = changedBytes(edit.bytes, d.deviceConfiguration);
      final int writes = d.f.configurationWrites;
      var questions = 0;
      Future<bool> answer(String question) async {
        questions++;
        return false;
      }

      final bool written = refused == null && await d.writeEdit(edit, confirm: answer);
      edit.dispose();
      f = d.figures();
      final List<int> held = d.deviceConfiguration;
      final bool stored = held.length > 233 && held[232] == 0x25 && held[233] == 0x01;
      final bool once = questions == 0 && changed == 2 && f.firmwareChecks == 0 && f.configurationWrites == writes + 1;
      step(
        'event markers and audio: Button Mode, Record TTL Input and Audio Recording written ($changed bytes, '
        "the firmware's checks changed ${f.firmwareChecks ?? '-'}): "
        '${refused ?? f.configurationResult ?? 'no result'}',
        written && once && f.configurationComplete == true && f.ready && stored,
      );
    }
    d.clearMarkers();
    await d.setEventStream(true);
    final bool arrived = await eventually(5, () => d.markers.records.length >= 3);
    f = d.figures();
    final List<String> listed = d.markers.records.reversed.map((m) => '${m.seq} ${m.text}').toList();
    final bool inOrder = listed.join('|') == '0 Initial state|1 Button pressed|2 Button released';
    step(
      'event markers on: ${f.eventStream ?? 'no result'}; $listed, ${d.markers.lost} lost',
      arrived && f.eventStreaming && inOrder && d.markers.lost == 0,
    );
  }
  if (f.eventChannel == true) {
    final int before = count('event status:');
    await d.readEventStatus();
    step('event status: ${d.f.eventStatus ?? 'no answer'}', count('event status:') > before);
  }
  if (f.audio == true) {
    final int before = count('audio status:');
    await d.readAudioStatus();
    step('audio status: ${d.f.audioStatus ?? 'no answer'}', count('audio status:') > before);
  }
  if (asRecorded) {
    await d.setEventStream(false);
    f = d.figures();
    step(
      'event markers off: ${f.eventStream ?? 'no result'}',
      !f.eventStreaming && (f.eventStream?.startsWith('event stream off: acknowledged') ?? false),
    );
  }

  if (changes) {
    final rate = d.f.rateHz;
    final writes = d.f.configurationWrites;
    await d.setSamplingRate(rate == 256 ? 51.2 : 256);
    step('write the sampling rate: ${d.f.configurationResult ?? 'no result'}', d.f.configurationWrites > writes);
  }

  final c = d.editConfiguration();
  if (c == null) {
    step('the configuration: none to edit', false);
  } else {
    final settings = c.settings;
    final sensors = c.sensors;
    step(
      'the configuration: ${settings.length} settings, ${sensors.length} sensors, problems ${c.problems}',
      settings.isNotEmpty && sensors.isNotEmpty,
    );
    if (changes) {
      final off = sensors.where((s) => !c.sensorEnabled(s)).firstOrNull;
      final noted = off == null ? const <String>[] : c.setSensorEnabled(off, true);
      final range = settings.where((s) => s.key == 'gyro_range' && s.readOnly == null).firstOrNull;
      if (range != null) {
        final now = c.get(range.key);
        final other = range.options.where((o) => o.value != now).firstOrNull;
        if (other != null) c.set(range.key, other.value);
      }
      final changed = changedBytes(c.bytes, d.deviceConfiguration);
      final writes = d.f.configurationWrites;
      await d.writeConfiguration(c.bytes);
      f = d.figures();
      step(
        'write the configuration (${off == null ? 'no sensor' : sensorName(off)} on'
        '${noted.isEmpty ? '' : ', $noted'}, the gyro\'s range; $changed bytes): ${f.configurationResult ?? 'no result'}',
        f.configurationWrites > writes && changed > 0 && f.configurationComplete == true && f.ready,
      );
    }
    c.dispose();
  }

  final calibrations = d.calibrations;
  step(
    'the calibrations: ${calibrations.length}, ${calibrations.where((c) => c.own).length} the device\'s own',
    calibrations.isNotEmpty,
  );
  if (changes && calibrations.isNotEmpty) {
    final c = calibrations.where((c) => c.sensor == 'gyro').firstOrNull ?? calibrations.first;
    final values = CalibrationValues(
      offset: [c.inForce.offset[0] + 1, ...c.inForce.offset.skip(1)],
      sensitivity: c.inForce.sensitivity,
      alignment: c.inForce.alignment,
    );
    final writes = d.f.configurationWrites;
    await d.writeCalibration(c.sensorId, c.range, values);
    f = d.figures();
    step(
      'write the calibration (${sensorName(c.sensor)}, ${c.rangeLabel}): ${f.configurationResult ?? 'no result'}',
      f.configurationWrites > writes && f.configurationComplete == true,
    );
  }

  if (changes) {
    for (final (what, command, said) in [
      ('start logging', d.startLogging, 'SD logging start'),
      ('stop logging', d.stopLogging, 'SD logging stop'),
      ("update the SD card's configuration file", d.updateSdLogConfig, 'SD configuration file update'),
    ]) {
      final before = count(said);
      await command();
      final answered = count(said) > before;
      step('$what: ${last(said) ?? 'no answer'}', answered && (last(said)?.contains('acknowledged') ?? false));
    }
  }

  // The names: read; with changes, the Acme names written and read back, the reboot armed, the
  // stock names restored. On a unit without the record, the library's refusal.
  final names = NamesCard(d, onChange: () {});
  final readProblem = await names.read();
  final record = names.record;
  step(
    'names: ${readProblem ?? (record == null ? '-' : '${NameField.values.map((x) => record.names[x]).join(', ')}${record.valid ? '' : ' (not valid)'}')}',
    readProblem == null || (!changes && readProblem.contains('not sent')),
  );
  if (readProblem == null) {
    // The platform that wrote the record read; the recorded sensor's is a Shimmer3R's.
    final String? writtenBy = names.writtenBy;
    step(
      'names: ${writtenBy ?? 'no platform for the record read'}',
      target.transport == Transport.recorded ? writtenBy == 'Written by: Shimmer3R' : writtenBy != null,
    );
  }
  if (changes && readProblem == null) {
    names.typed = {
      NameField.btClassic: 'Acme',
      NameField.ble: 'AcmeBLE',
      NameField.usbProduct: 'Acme',
      NameField.usbManufacturer: 'Acme Health Ltd.',
    };
    final previews = NameField.values.map((x) => names.check(x).preview).toList();
    step(
      'names: previewed as $previews',
      previews.join('|') == 'Acme-2F31-BT|AcmeBLE-2F31-BLE|Acme 2F31|Acme Health Ltd.',
    );
    final written = await names.write();
    step(
      'names: written and read back${written == null ? '' : ': $written'}',
      written == null && names.record?.names.btClassic == 'Acme',
    );
    final armed = await names.armReboot();
    step('names: the reboot on disconnect armed${armed == null ? '' : ': $armed'}', armed == null);
    final restored = await names.restoreStock();
    step('names: the stock names restored${restored == null ? '' : ': $restored'}', restored == null && names.stock);
  }

  // The SD card over Bluetooth: down to a session, its files downloaded and verified, then deleted
  // with the folders they leave; on a unit, its free space and root only.
  final card = SdCard(d, onChange: () {});
  final opened = await card.open();
  step(
    'SD card: ${opened ?? (card.free == null ? '-' : '${byteCount(card.free![0].round() * 1024)} free, ${card.entries.length} entries at its root')}',
    opened == null || (!changes && opened.contains('not sent')),
  );
  if (changes && opened == null) {
    const trial = 'data/DefaultTrial_1790927000';
    const sessionFolder = '$trial/Shimmer_2F31-000';
    String? problem;
    for (final path in ['data', trial, sessionFolder]) {
      problem ??= await card.openFolder(path);
    }
    final listed = card.entries.map((e) => e.name).toList();
    step(
      'SD card: down to the session${problem == null ? '' : ': $problem'}, $listed',
      problem == null && listed.join(',') == '000,001',
    );
    card.selected = {for (final n in listed) SdCard.child(sessionFolder, n)};
    final into = Directory('${folder.path}/sd');
    final downloaded = await card.download(into);
    final run = card.run;
    final stamp = run?.stamp ?? '-';
    final sizes = [
      for (final n in listed)
        File('${into.path}/$stamp/e747aa7d2f31/$sessionFolder/$n').existsSync()
            ? File('${into.path}/$stamp/e747aa7d2f31/$sessionFolder/$n').lengthSync()
            : 0,
    ];
    step(
      'SD card: downloaded under <stamp>/<MAC>/, ${run?.verified.length ?? 0} verified${downloaded == null ? '' : ': $downloaded'}',
      downloaded == null && run?.verified.length == 2 && sizes.join(',') == '3000,2500',
    );
    // The session's event files stay on the card with the layout on; it has no audio.
    step(
      'SD card: ${run?.companionsLeft ?? 0} companion file(s) left on the card',
      run?.companionsLeft == 2 && (run?.unlisted.isEmpty ?? false),
    );
    final deleted = await card.deleteVerified();
    final left = card.entries.map((e) => e.name).toList();
    step(
      'SD card: the verified deleted, and their folders${deleted == null ? '' : ': $deleted'}',
      deleted == null && card.at == 'data' && left.length == 18 && !left.contains('DefaultTrial_1790927000'),
    );

    // With the layout off, another session: each data file followed by its event file, its WAV and
    // its fingerprint file, each verified at its path on the card, then all eight deleted with the
    // session's folders under data/, events/ and audio/ and the trial's.
    card.consensys = false;
    const trial00 = 'data/Trial_00/Shimmer_2F31-000';
    String? opening;
    for (final path in ['data/Trial_00', trial00]) {
      opening ??= await card.openFolder(path);
    }
    final files = card.entries.map((e) => e.name).toList();
    step(
      'SD card: down to $trial00${opening == null ? '' : ': $opening'}, $files',
      opening == null && files.join(',') == '000,001',
    );
    card.selected = {for (final n in files) SdCard.child(trial00, n)};
    final withCompanions = await card.download(into);
    final second = card.run;
    final taken = second?.files.map((f) => f.path).toList() ?? const <String>[];
    final held = [for (final path in taken) described(into, path)];
    step(
      'SD card: with the layout off, ${taken.length} file(s), ${second?.verified.length ?? 0} verified: $held'
      '${withCompanions == null ? '' : ': $withCompanions'}',
      withCompanions == null &&
          taken.join(',') == companionDownload.join(',') &&
          (second?.verified.join(',') ?? '') == companionDownload.join(',') &&
          held.join('\n') == companionFiguresExpected.join('\n'),
    );
    final deletedAll = await card.deleteVerified();
    final after = card.entries.map((e) => e.name).toList();
    step(
      'SD card: the eight deleted, and their folders${deletedAll == null ? '' : ': $deletedAll'}',
      deletedAll == null && card.at == 'data' && after.length == 17 && !after.contains('Trial_00'),
    );
    card.consensys = true;
  }

  await d.dataRateTest(5);
  f = d.figures();
  step('data-rate test, 5 s: ${f.dataRateMessage ?? f.lastError ?? 'no result'}', f.dataRateMessage != null && f.ready);

  if (changes) {
    await d.factoryTest(2);
    f = d.figures();
    step(
      'factory test: ${f.factoryTest == null ? f.lastError ?? 'no result' : factoryTestSummary(f.factoryTest!)}',
      f.factoryTest?.outcome == FactoryTestOutcome.complete && f.ready,
    );
    try {
      final saved = await d.saveFactoryReport(folder);
      step('save the report: ${saved.uri.pathSegments.last}', saved.readAsStringSync().contains('TEST END'));
    } catch (e) {
      step('save the report: $e', false);
    }
  }

  // The module by the library's label, and in the event log with its own text after it; the
  // recorded sensor's is an IF820.
  await d.readBluetoothModule();
  final String? module = d.f.bluetoothModuleLabel;
  final String moduleLogged = last('Bluetooth module: ') ?? '';
  final bool anIf820 =
      module != null &&
      module.startsWith('IF820 v') &&
      moduleLogged.startsWith('Bluetooth module: $module (CYW20820 ');
  step(
    'Bluetooth module: ${module ?? 'no answer'}',
    module != null &&
        moduleLogged.startsWith('Bluetooth module: $module') &&
        (target.transport != Transport.recorded || anIf820),
  );
  step('MAC address: ${d.f.macAddress ?? 'none'}', d.f.macAddress != null);
  await d.readClock();
  final clock = d.f.clock;
  step('read the clock: ${clock == null ? 'no answer' : clockDifference(clock.offsetMs)}', clock != null);

  if (changes) {
    final before = d.f.clock;
    await d.setClock();
    final after = d.f.clock;
    step(
      'set the clock: ${after == null ? 'no answer' : clockDifference(after.offsetMs)}',
      after != null && !identical(after, before),
    );
    // Twice, to leave it as it was.
    final toggles = count('red LED toggle');
    await d.toggleLed();
    await d.toggleLed();
    step('toggle the red LED twice', count('red LED toggle') >= toggles + 2);
  }

  d.startDrift(0.5);
  final measured = await eventually(10, () => (d.f.drift?.samples.length ?? 0) >= 3);
  d.stopDrift();
  await eventually(5, () => d.figures().ready);
  f = d.figures();
  step(
    'clock drift: ${f.drift?.samples.length ?? 0} samples, slope ${f.drift?.slope ?? '-'}',
    measured && !(f.drift?.slope.isNaN ?? true),
  );
  try {
    final saved = await d.saveDrift(folder);
    final lines = saved.readAsStringSync().trim().split('\n');
    step('save the clock drift: ${saved.uri.pathSegments.last}', lines.length == 1 + (f.drift?.samples.length ?? -1));
  } catch (e) {
    step('save the clock drift: $e', false);
  }
  f = d.figures();
  step('no errors${f.errors > 0 ? ': ${f.errors}, the last ${f.lastError ?? ''}' : ''}', f.errors == 0);

  // The Bluetooth module's update: an image chosen, taken and verified; the module restarts, which
  // ends the session. Never on a real unit from here.
  if (changes && target.transport == Transport.recorded) {
    final image = Uint8List.fromList(List.generate(1300, (i) => (i * 7 + 3) & 0xFF));
    // Chosen, the image is shown by its name, its size and the library's CRC-32 of it.
    final String chosen = moduleImageChosen('if820.bin', image);
    step('the module image chosen: $chosen', chosen == 'if820.bin, 1.3 KB, CRC-32 5d8caf24');
    final r = await d.updateModule(image);
    final ended = await eventually(5, () => d.f.ended);
    step(
      'update the Bluetooth module: ${r?.message ?? 'refused'}, ${r?.chunk ?? 0}-byte writes; the session ended',
      r != null && r.complete && r.chunk == 512 && d.f.moduleSent == 1300 && ended,
    );
  }

  await d.disconnect();
  step('disconnect', d.f.ended);
  if (target.transport != Transport.recorded) await Future<void>.delayed(const Duration(seconds: 8));
  final again = make();
  try {
    await again.connect();
    step('connect again', again.figures().ready);
  } catch (e) {
    step('connect again: $e', false);
  }
  await again.disconnect();
  return problems;
}

void _ignore(String _) {}

/// The recorded sensor's second session, downloaded with Consensys backup layout off: each data
/// file, then its event file, its WAV and its fingerprint file (`sd_card_companions`).
const List<String> companionDownload = [
  'data/Trial_00/Shimmer_2F31-000/000',
  'events/Trial_00/Shimmer_2F31-000/000',
  'audio/Trial_00/Shimmer_2F31-000/000.WAV',
  'audio/Trial_00/Shimmer_2F31-000/000.AFP',
  'data/Trial_00/Shimmer_2F31-000/001',
  'events/Trial_00/Shimmer_2F31-000/001',
  'audio/Trial_00/Shimmer_2F31-000/001.WAV',
  'audio/Trial_00/Shimmer_2F31-000/001.AFP',
];

/// What [described] finds of those eight files, in their order.
const List<String> companionFiguresExpected = [
  '3000 B, logged data',
  '336 B, 17 records',
  '712 B, 100 samples',
  '556 B, 2 CHUNK, 3 LANDMARK',
  '2500 B, logged data',
  '336 B, 17 records',
  '812 B, 150 samples',
  '556 B, 2 CHUNK, 3 LANDMARK',
];

/// What a file downloaded into [folder] from [path] on the card holds, read back by the library:
/// its size, then for a data file that `SdDataFile` reads it, for an event file its records after
/// the header, for a WAV its samples, for a fingerprint file its CHUNK and LANDMARK records; or that
/// it does not read.
String described(Directory folder, String path) {
  final file = File('${folder.path}/$path');
  if (!file.existsSync()) return 'missing';
  final List<int> data = file.readAsBytesSync();
  final size = '${data.length} B';
  if (path.startsWith('data/')) {
    final reader = SdDataFile();
    try {
      reader.receive(data);
      reader.finish();
      return reader.records > 0 ? '$size, logged data' : '$size, not read';
    } catch (_) {
      return '$size, not read';
    } finally {
      reader.dispose();
    }
  }
  final kind = CompanionFile.of(path);
  final FileRecords records;
  try {
    records = kind.read(data);
  } catch (_) {
    return '$size, not read';
  }
  final List<String?> kinds = [for (final r in records.records.skip(1)) r.text('kind')];
  final double? samples = records.header.number('samples');
  return switch (kind) {
    CompanionFile.events => '$size, ${records.records.length - 1} records',
    CompanionFile.wav => '$size, ${samples == null ? '-' : csvNumber(samples)} samples',
    CompanionFile.fingerprint =>
      '$size, ${kinds.where((k) => k == 'CHUNK').length} CHUNK, ${kinds.where((k) => k == 'LANDMARK').length} LANDMARK',
  };
}
