import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart' as core;
import '../core.dart' show bytesIn, bytesOf, string, stringIn;
import '../errors.dart';
import '../native.dart';
import '../setting.dart';
import 'protocol.dart' show LogAndStreamProtocol, protocolHandle;
import 'types.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerLogAndStreamConfiguration>)>>(
    shimmer_host_core_logandstream_config_free,
  ).cast(),
);

/// A device's configuration bytes under edit, changed as the Java driver changes them: a connected
/// device's (`LogAndStreamProtocol.editConfiguration()`), or bytes read some other way with the
/// device's hardware, firmware and expansion board ([Configuration.new]).
///
/// Each change is edited into the bytes; only the fields it owns change, and nothing reaches the
/// device until the host writes [bytes] with `LogAndStreamProtocol.writeConfiguration`. Settings
/// are numbers or text, by name ("gyro_range", "gsr_range", "device_name", ...): [settings] lists
/// those this device has. Sensors are turned on and off by name ("gyro", "gsr", ...) with the
/// driver's rules: [setSensorEnabled] returns what else it changed. [problems] says what the bytes
/// as they stand break. A change that is refused throws [Refused] with the core's reason, and
/// changes nothing. The settings and their options can change with an edit: list them again after
/// one.
///
/// Configuration byte 232 holds the event channel's settings (`button_mode`, `log_triggers`,
/// `ttl_input`) and byte 233 a Shimmer3R's `audio_mode` and `sound_level` (C ABI 22). They are
/// offered only where the firmware has the byte: a connected device's where the device had said so
/// when the configuration was taken (probe first), and bytes read some other way once the host
/// says so with [setEventChannel] and [setAudio]. `log_triggers` is held, not offered, while
/// `button_mode` is "As before" ([settingGate] says why), and is still read and set by name.
/// [applyFirmwareRules] makes the firmware's own
/// checks before a write.
///
/// ```dart
/// final c = protocol.editConfiguration()!;
/// c.set('gsr_range', 1);
/// final notes = c.setSensorEnabled('gsr', true); // what else the rules changed
/// final out = protocol.writeConfiguration(c.bytes);
/// ```
final class Configuration implements Finalizable {
  /// Configuration bytes read some other way (a docked device's, a file's), from a LogAndStream
  /// device with this hardware, firmware and expansion board. Throws [InvalidArgument] for bytes
  /// too short to be a configuration, or hardware or firmware this library does not support.
  factory Configuration(List<int> data, DeviceIdentity device) {
    final handle = using(
      (a) => shimmer_host_core_logandstream_config_new(
        device.hardwareVersion,
        device.firmwareMajor,
        device.firmwareMinor,
        device.firmwareInternal,
        device.expansionBoardId,
        device.expansionBoardRevision,
        device.expansionBoardSpecial,
        bytesIn(a, data),
        data.length,
      ),
    );
    if (handle == nullptr) {
      throw const InvalidArgument(
        'bytes too short to be a configuration, or hardware or firmware this library does not support',
      );
    }
    return Configuration.fromHandle(handle);
  }

  /// Takes ownership of a handle the core made.
  Configuration.fromHandle(this._c) {
    _finalizer.attach(this, _c.cast(), detach: this);
  }

  Pointer<ShimmerLogAndStreamConfiguration> _c;

  /// Frees the core's configuration now. The object cannot be used afterwards.
  void dispose() {
    if (_c == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_logandstream_config_free(_c);
    _c = nullptr;
  }

  Pointer<ShimmerLogAndStreamConfiguration> get _handle {
    if (_c == nullptr) throw StateError('this configuration has been disposed of');
    return _c;
  }

  /// The bytes as edited so far.
  Uint8List get bytes => using((a) {
    final count = a<Uint32>();
    return bytesOf(shimmer_host_core_logandstream_config_bytes(_handle, count), count.value);
  });

  /// The sampling rate the bytes hold, in Hz.
  double get samplingRate => shimmer_host_core_logandstream_config_sampling_rate(_handle);

  /// Sets the sampling rate as the Java driver does: corrected to one the device's clock divides
  /// to, and every sensor's own rate re-derived from it.
  void setSamplingRate(double rateHz) => _check(shimmer_host_core_logandstream_config_set_sampling_rate(_handle, rateHz));

  /// The settings this device has, as they stand: read them again after an edit.
  List<Setting> get settings {
    final c = _handle;
    return List.generate(shimmer_host_core_logandstream_config_setting_count(c), (i) {
      final options = List.generate(
        shimmer_host_core_logandstream_config_setting_option_count(c, i),
        (j) => SettingOption(
          shimmer_host_core_logandstream_config_setting_option_value(c, i, j),
          string(shimmer_host_core_logandstream_config_setting_option_label(c, i, j)) ?? '',
        ),
      );
      return Setting(
        key: string(shimmer_host_core_logandstream_config_setting_key(c, i)) ?? '',
        label: string(shimmer_host_core_logandstream_config_setting_label(c, i)) ?? '',
        isText: shimmer_host_core_logandstream_config_setting_is_text(c, i) == 1,
        readOnly: string(shimmer_host_core_logandstream_config_setting_read_only(c, i)),
        options: options,
      );
    });
  }

  /// A number setting's value: an option's value, or the number itself. Throws for a setting this
  /// configuration does not have, or a text one.
  int get(String key) => using((a) {
    final value = a<Int64>();
    _check(shimmer_host_core_logandstream_config_get(_handle, stringIn(a, key), value));
    return value.value;
  });

  /// Sets a number setting as the Java driver sets it. Throws [Refused] with why for a setting
  /// this configuration does not have, one that is read-only, or a value it does not take.
  void set(String key, int value) =>
      using((a) => _check(shimmer_host_core_logandstream_config_set(_handle, stringIn(a, key), value)));

  /// A text setting's value. Throws for a setting this configuration does not have, or a number
  /// one.
  String getText(String key) =>
      using((a) => string(shimmer_host_core_logandstream_config_get_text(_handle, stringIn(a, key)))) ??
      (throw Refused('no text setting $key'));

  /// What a text setting becomes when it is set empty (C ABI 45), for a host to show as the field's
  /// placeholder: "device_name" "Shimmer_" and the last four hex digits of the MAC address the bytes
  /// hold, "trial_name" "DefaultTrial", as the Java driver names them. Throws as [getText] does.
  String defaultText(String key) =>
      using((a) => string(shimmer_host_core_logandstream_config_default_text(_handle, stringIn(a, key)))) ??
      (throw Refused('no text setting $key'));

  /// Whether the bytes were never written (C ABI 45): the first six are 0xFF, as an erased
  /// configuration memory reads, until a host writes the device a configuration.
  bool get isBlank {
    final blank = shimmer_host_core_logandstream_config_blank(_handle);
    _check(blank);
    return blank == 1;
  }

  /// Sets a text setting as the Java driver sets it. Throws with why, as [set].
  void setText(String key, String text) =>
      using((a) => _check(shimmer_host_core_logandstream_config_set_text(_handle, stringIn(a, key), stringIn(a, text))));

  /// The sensors this device can turn on, by name (e.g. "gyro", "gsr").
  List<String> get sensors => List.generate(
    shimmer_host_core_logandstream_config_sensor_count(_handle),
    (i) => string(shimmer_host_core_logandstream_config_sensor_key(_handle, i)) ?? '',
  );

  /// Whether a sensor is on. Throws for a sensor this device does not have.
  bool sensorEnabled(String key) {
    final on = using((a) => shimmer_host_core_logandstream_config_sensor_enabled(_handle, stringIn(a, key)));
    if (on < 0) throw Refused('this device has no sensor $key');
    return on == 1;
  }

  /// Turns a sensor on or off with the Java driver's rules; what else that changed (a conflicting
  /// sensor turned off, the expansion power), one note each. Throws [Refused] with why for a
  /// sensor this device does not have.
  List<String> setSensorEnabled(String key, bool on) {
    using((a) => _check(shimmer_host_core_logandstream_config_set_sensor_enabled(_handle, stringIn(a, key), on ? 1 : 0)));
    return List.generate(
      shimmer_host_core_logandstream_config_note_count(_handle),
      (i) => string(shimmer_host_core_logandstream_config_note(_handle, i)) ?? '',
    );
  }

  /// Why a sensor cannot be turned on, or null when it can (C ABI 34): the board does not carry it
  /// (the boards that do, and this one, are named), the hardware has no such part, or this release
  /// has no command that writes it. A sensor that conflicts with one that is on can be turned on.
  String? sensorUnavailable(String key) =>
      using((a) => string(shimmer_host_core_logandstream_config_sensor_unavailable(_handle, stringIn(a, key))));

  /// The ExG modes this device has, in a picker's order (C ABI 34); none without ExG.
  List<ExgMode> get exgModes => List.generate(
    shimmer_host_core_logandstream_config_exg_mode_count(_handle),
    (i) => ExgMode(
      label: string(shimmer_host_core_logandstream_config_exg_mode_label(_handle, i)) ?? '',
      sensor: string(shimmer_host_core_logandstream_config_exg_mode_sensor(_handle, i)) ?? '',
    ),
  );

  /// The index in [exgModes] of the mode the chips are in; -1 for none.
  int get exgMode => shimmer_host_core_logandstream_config_exg_mode(_handle);

  /// Puts the ExG chips in mode [i] of [exgModes], or off for -1, as the Java driver sets them when
  /// the mode's sensor is turned on; two modes are never on together. What else that changed, one
  /// note each. Throws [Refused] for a mode this device does not have.
  List<String> setExgMode(int i) {
    if (i < -0x80000000 || i > 0x7fffffff) {
      throw Refused('no ExG mode $i');
    }
    _check(shimmer_host_core_logandstream_config_set_exg_mode(_handle, i));
    return List.generate(
      shimmer_host_core_logandstream_config_note_count(_handle),
      (n) => string(shimmer_host_core_logandstream_config_note(_handle, n)) ?? '',
    );
  }

  /// Replaces ExG chip [chip]'s (0 or 1) ten register bytes, configuration bytes 10-19 and then
  /// 20-29, as a host sets a bank it edits by hand (C ABI 47). Only those bytes change: [exgMode],
  /// the sensors and the ExG settings then read what the bank holds, and this configuration keeps
  /// all it knows of the device it was read from (the calibrations its dump gave for the ranges not
  /// in use, the button mode it was read in), which one made again from these bytes loses. Throws
  /// [Refused] for another chip, or for anything but ten bytes, changing nothing.
  void setExgRegisters(int chip, List<int> registers) {
    if (chip < 0 || chip > 0xffffffff) {
      throw Refused('no ExG chip $chip: the chips are 0 and 1');
    }
    _check(
      using(
        (a) => shimmer_host_core_logandstream_config_set_exg_registers(
          _handle,
          chip,
          bytesIn(a, registers),
          registers.length,
        ),
      ),
    );
  }

  /// Gives this configuration the unit's calibration dump (C ABI 48): the file its card holds,
  /// `/Calibration/calib_<the last four hex digits of the MAC>` (for example `calib_2F31`), or a
  /// GET_CALIB_DUMP reply. A unit read through a dock or its USB port gives its configuration and
  /// no calibrations, so until it has them a range change can only write the new range's default
  /// into the sensor's calibration block; with them it writes the unit's own. Each record for a
  /// sensor and range the device has replaces what this configuration held, except one for a range
  /// [setCalibrationForRange] typed. Docked, the card's file is the unit's calibration, so the block
  /// for a range in use takes the file's record where the two differ, as Consensys's configuration
  /// does; no other byte changes. Returns how many records it took: 0 for bytes that are not this
  /// kind of device's dump.
  int applyCalibrationDump(List<int> dump) {
    final taken = using(
      (a) => shimmer_host_core_logandstream_config_apply_calibration_dump(_handle, bytesIn(a, dump), dump.length),
    );
    _check(taken);
    return taken;
  }

  /// Sets sensor [sensorId]'s calibration (its dump sensor ID) at [range], any of its ranges (C ABI
  /// 48), as `LogAndStreamProtocol.writeCalibration` takes the values: offset (3 values),
  /// sensitivity (3) and alignment (9, by rows), dated [calibTimeMs] (milliseconds since 1970, this
  /// host's clock). For the range in use the sensor's calibration block takes it; for another, a
  /// later change to that range writes it. A dump given after it leaves it. A Shimmer3
  /// LSM303DLHC's mag block holds the calibration of the mag range set, as its firmware files it.
  /// Throws [InvalidArgument] if the values are not 3, 3 and 9, and [Refused] for a sensor or range
  /// the device has no calibration for, a value that is not a number, or a time before 1970,
  /// changing nothing.
  void setCalibrationForRange({
    required int sensorId,
    required int range,
    required List<double> offset,
    required List<double> sensitivity,
    required List<double> alignment,
    required int calibTimeMs,
  }) {
    for (final (values, count, what) in [
      (offset, 3, 'offset'),
      (sensitivity, 3, 'sensitivity'),
      (alignment, 9, 'alignment'),
    ]) {
      if (values.length != count) {
        throw InvalidArgument("a calibration's $what is $count values, not ${values.length}");
      }
    }
    if (sensorId < 0 || sensorId > 0xffffffff || range < 0 || range > 0xffffffff) {
      throw Refused('the device has no calibration for sensor $sensorId at range $range');
    }
    Pointer<Double> doubles(Arena a, List<double> v) {
      final p = a<Double>(v.length);
      p.asTypedList(v.length).setAll(0, v);
      return p;
    }

    _check(
      using(
        (a) => shimmer_host_core_logandstream_config_set_calibration_for_range(
          _handle,
          sensorId,
          range,
          doubles(a, offset),
          doubles(a, sensitivity),
          doubles(a, alignment),
          calibTimeMs,
        ),
      ),
    );
  }

  /// The calibration dump to write back to the card's file after a docked configuration write (C
  /// ABI 48), `/Calibration/calib_<the last four hex digits of the MAC>`: every sensor and range as
  /// this configuration holds them, the file's records and the calibrations typed since. At undock
  /// the unit reads the file, and its records win over a calibration block the host did not
  /// change. Null until a dump was given ([applyCalibrationDump] took a record): with no file, the
  /// unit's other ranges would be written back as defaults.
  Uint8List? get calibrationDump => using((a) {
    final count = a<Uint32>();
    final dump = shimmer_host_core_logandstream_config_calibration_dump(_handle, count);
    return dump == nullptr ? null : bytesOf(dump, count.value);
  });

  /// Each enabled sensor's own rate against the sampling rate (C ABI 34): the gyroscope, the
  /// wide-range accelerometer and the magnetometer, in that order; one that is off or powered down
  /// has no row.
  List<RateRow> get rateRows => List.generate(shimmer_host_core_logandstream_config_rate_row_count(_handle), (i) {
    return using((a) {
      final sensor = a<Pointer<Char>>(), hz = a<Double>(), covers = a<Int32>();
      final rc = shimmer_host_core_logandstream_config_rate_row(_handle, i, sensor, hz, covers);
      if (rc != SHIMMER_OK) throw StateError('config_rate_row failed: $rc');
      return RateRow(sensor: string(sensor.value) ?? '', hz: hz.value, covers: covers.value != 0);
    });
  });

  /// Why a setting is held or hidden on this configuration, or null when it is free (C ABI 34): the
  /// event channel's and the audio ones until the device has said it has them, and "tcxo", always.
  String? settingGate(String key) =>
      using((a) => string(shimmer_host_core_logandstream_config_setting_gate(_handle, stringIn(a, key))));

  /// What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an
  /// IMU slower than the sampling rate. Empty if nothing.
  List<String> get problems => List.generate(
    shimmer_host_core_logandstream_config_problem_count(_handle),
    (i) => string(shimmer_host_core_logandstream_config_problem(_handle, i)) ?? '',
  );

  /// What the device's board supports of the event channel's inputs, as the firmware decides it
  /// (C ABI 45): a Shimmer3R with an SR48-6-0 board neither records presses nor has the TTL input,
  /// and the firmware drops both from byte 232; every other board has both.
  BoardSupport get boardSupport {
    final flags = shimmer_host_core_logandstream_config_board_support(_handle);
    _check(flags);
    return BoardSupport(
      recordsPresses: flags & SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES != 0,
      ttlInput: flags & SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT != 0,
    );
  }

  /// What configuration byte 232 does on the device as the bytes stand, as the firmware works it
  /// out with Start Logging On Button Press (byte 217) and the board (C ABI 45); null without the
  /// event channel, whose firmware does not read the byte.
  ButtonLogModeBehaviour? get buttonLogModeBehaviour {
    final flags = shimmer_host_core_logandstream_config_button_log_mode_behaviour(_handle);
    return flags < 0 ? null : ButtonLogModeBehaviour.fromFlags(flags);
  }

  /// Says whether the firmware the bytes are for has the event channel (C ABI 22), which brings
  /// configuration byte 232's settings in or takes them out: list [settings] again after. For
  /// bytes read some other way; ignored for bytes too short to hold the byte.
  void setEventChannel(bool on) => _check(shimmer_host_core_logandstream_config_set_event_channel(_handle, on ? 1 : 0));

  /// The same for audio recording and configuration byte 233's settings (C ABI 22). Ignored on a
  /// Shimmer3.
  void setAudio(bool on) => _check(shimmer_host_core_logandstream_config_set_audio(_handle, on ? 1 : 0));

  /// Makes on the configuration the checks the connected device's firmware will make when it takes
  /// it (C ABI 22), so that what is written is what reads back: the TCXO setting cleared, always;
  /// where the device has said it has the event channel, byte 232 corrected, single touch cleared
  /// and Start Logging On Button Press held at the button mode's nearest equivalent; where it has
  /// said it records audio, byte 233 corrected. Returns how many bytes it changed. Call it before
  /// `LogAndStreamProtocol.writeConfiguration`, with the protocol the device is connected through.
  int applyFirmwareRules(LogAndStreamProtocol protocol) {
    final changed = shimmer_host_core_logandstream_config_apply_firmware_rules(protocolHandle(protocol), _handle);
    _check(changed);
    return changed;
  }

  /// Whether a value of configuration byte 233, or of its `audio_mode` setting, keeps raw audio
  /// (modes 2 and 3; C ABI 22). Raw audio records speech: ask the user before writing such a mode,
  /// and everyone near the device needs to know. Throws [InvalidArgument] for a value that is not a
  /// byte.
  static bool audioModeRecordsSpeech(int value) {
    core.checkAbi();
    if (value < 0 || value > 255) throw InvalidArgument('an audio mode is a byte, not $value');
    final answer = shimmer_host_core_logandstream_audio_mode_records_speech(value);
    core.check(answer);
    return answer == 1;
  }

  /// Whether the firmware has the sound-level channel, from configuration byte 233 as a host wrote
  /// it and as the device read it back (C ABI 45): true when bit 4 came back, false when the
  /// firmware cleared it, which it does where it has no such channel; null when the byte written
  /// did not set bit 4, which asks nothing. Ask only where the configuration has audio: firmware
  /// from before audio recording stores the byte as written. Throws [InvalidArgument] for a value
  /// that is not a byte.
  static bool? soundLevelSupportedByReadback(int written, int readBack) {
    core.checkAbi();
    for (final value in [written, readBack]) {
      if (value < 0 || value > 255) throw InvalidArgument('byte 233 is a byte, not $value');
    }
    final has = shimmer_host_core_logandstream_sound_level_supported_by_readback(written, readBack);
    return has < 0 ? null : has == 1;
  }

  // The button mode in two parts (C ABI 23): configuration byte 232's `button_mode` (bits 0-2) holds
  // whether every press and release is recorded and what a press does to logging, which a host can
  // offer apart and join into the mode it sets.

  /// A value of configuration byte 232, or of its `button_mode` setting, as its two settings, read as
  /// the firmware reads the byte (corrected first: a reserved mode, or a byte with bit 7 set, is as
  /// before). Throws [InvalidArgument] for a value that is not a byte.
  static ButtonModeParts splitButtonMode(int raw) {
    core.checkAbi();
    _byte(raw);
    final records = shimmer_host_core_logandstream_button_mode_records_presses(raw);
    core.check(records);
    return ButtonModeParts(records == 1, _logging(shimmer_host_core_logandstream_button_mode_logging(raw)));
  }

  /// The button mode ([ButtonMode]) for the two settings, to set as `button_mode`; null where the
  /// firmware has no mode for them together: presses are recorded only with no press or a double
  /// press ([canRecordPressesWith]).
  static int? joinButtonMode(bool recordsPresses, ButtonLogging logging) {
    core.checkAbi();
    final mode = shimmer_host_core_logandstream_join_button_mode(recordsPresses ? 1 : 0, logging.code);
    if (mode == SHIMMER_ERROR_REFUSED) return null;
    core.check(mode);
    return mode;
  }

  /// Whether presses can be recorded while a press does [logging]: with no press or a double press
  /// only.
  static bool canRecordPressesWith(ButtonLogging logging) {
    core.checkAbi();
    final answer = shimmer_host_core_logandstream_can_record_presses_with(logging.code);
    core.check(answer);
    return answer == 1;
  }

  /// A value of configuration byte 232, corrected, with press recording turned on: a single press
  /// becomes a double press, and as before becomes what Start Logging On Button Press
  /// ([userButtonEnable], byte 217 bit 5) made of it: on, a recorded double press; off, recording
  /// alone. The log triggers of a byte that was not as before, and the TTL input, stand. Throws
  /// [InvalidArgument] for a value that is not a byte.
  static int withPressRecording(int raw, bool userButtonEnable) {
    core.checkAbi();
    _byte(raw);
    final byte = shimmer_host_core_logandstream_with_press_recording(raw, userButtonEnable ? 1 : 0);
    core.check(byte);
    return byte;
  }

  /// The choices of what a press does to logging, with their labels, as before first, as a setting
  /// offers them.
  static List<ButtonLoggingOption> buttonLoggingOptions() {
    core.checkAbi();
    return List.generate(
      shimmer_host_core_logandstream_button_logging_option_count(),
      (i) => ButtonLoggingOption(
        _logging(shimmer_host_core_logandstream_button_logging_option_value(i)),
        string(shimmer_host_core_logandstream_button_logging_option_label(i)) ?? '',
      ),
    );
  }

  static void _byte(int raw) {
    if (raw < 0 || raw > 255) throw InvalidArgument('a button mode is a byte, not $raw');
  }

  /// A SHIMMER_BUTTON_LOGGING_* the core returned.
  static ButtonLogging _logging(int code) {
    core.check(code);
    return ButtonLogging.fromCode(code) ?? (throw ShimmerLibraryException.refusedCall(code));
  }

  /// A change's outcome: a refusal throws with the core's reason, read at once.
  void _check(int code) {
    if (code == SHIMMER_ERROR_REFUSED) {
      throw Refused(string(shimmer_host_core_logandstream_config_message(_handle)) ?? '');
    }
    core.check(code);
  }
}
