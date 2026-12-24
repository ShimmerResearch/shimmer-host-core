// A Verisense, which speaks its own protocol over BLE, not LogAndStream: its messages, the payloads
// a host reads, its operational configuration under edit, and its data, streamed and logged
// (C ABI 11 and 12; see the header's "Verisense" sections). Which reply answers which request,
// and when to give up waiting, are the host's for now.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart' as core;
import '../core.dart' show afterAbiCheck, bytesIn, bytesOf, doublesOf, string, stringIn;
import '../errors.dart';
import '../fields.dart';
import '../native.dart';
import '../setting.dart';
import 'verisense_session.dart' show VerisenseDfu;

/// A request to a Verisense (SHIMMER_VERISENSE_REQUEST_*).
enum VerisenseRequest {
  readStatus(1),

  /// The battery measured afresh.
  readStatus2(2),
  readPendingEvents(3),
  startStreaming(4),
  stopStreaming(5),

  /// Takes a time: [VerisenseMessages.writeTime].
  writeTime(6),
  readTime(7),
  readLoggedData(8),
  writeLoggedDataAck(9),
  writeLoggedDataNack(10),

  /// Takes the configuration: [VerisenseMessages.writeProductionConfig].
  writeProductionConfig(11),
  readProductionConfig(12),
  readOperationalConfig(13),

  /// Takes the configuration: [VerisenseMessages.writeOperationalConfig].
  writeOperationalConfig(14),
  writeDisconnectDeviceSide(15),
  readRwcSchedule(16),
  readFlashLookupTable(17),
  readSensorEventLog(18),
  readRecordBufferDetails(19),

  /// Takes the production configuration: [VerisenseMessages.readBleLinkParameters].
  readBleLinkParameters(20),

  /// Takes the production configuration: [VerisenseMessages.writeBleLinkOptimisation].
  writeBleLinkOptimisation(21),
  writeEraseProductionConfiguration(22),
  writeEraseOperationalConfiguration(23),
  writeClearPendingEvents(24),

  /// And the flash lookup table.
  writeEraseLoggedData(25),

  /// Into the bootloader for a firmware update (C ABI 20): a unit on bootloader v2 NACKs it over USB
  /// ([VerisenseDfu.usbDfuRefused]).
  writeDfuMode(26);

  const VerisenseRequest(this.code);
  final int code;

  bool get _takesSomething => switch (this) {
    writeTime ||
    writeProductionConfig ||
    writeOperationalConfig ||
    readBleLinkParameters ||
    writeBleLinkOptimisation => true,
    _ => false,
  };
}

/// A payload a host reads (SHIMMER_VERISENSE_PAYLOAD_*).
enum VerisensePayloadKind {
  /// STATUS and STATUS2.
  status(1),
  productionConfig(2),
  time(3),
  pendingEvents(4),
  rwcSchedule(5),

  /// An entry per buffer.
  recordBufferDetails(6),

  /// An entry per event.
  eventLog(7),

  /// An entry per bank.
  flashLookupTable(8),

  /// An entry per bank index.
  crcErrorBankIndexes(9),
  bleLinkParameters(10);

  const VerisensePayloadKind(this.code);
  final int code;
}

/// A payload read: its own fields, then one record per entry.
final class VerisensePayload {
  const VerisensePayload(this.kind, this.fields, this.entries);
  final VerisensePayloadKind kind;
  final FieldRecord fields;
  final List<FieldRecord> entries;
}

/// What a notification completed.
sealed class VerisenseReceived {
  const VerisenseReceived();
}

/// A message: its header byte (the command in its high nibble, the property in its low) and its
/// payload.
final class VerisenseMessage extends VerisenseReceived {
  const VerisenseMessage(this.header, this.payload);
  final int header;
  final Uint8List payload;
}

/// Bytes skipped before a message.
final class VerisenseDropped extends VerisenseReceived {
  const VerisenseDropped(this.count);
  final int count;
}

final _messagesFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseMessages>)>>(
    shimmer_host_core_verisense_free,
  ).cast(),
);

/// One link's messages: requests built, notifications joined into messages, payloads read.
final class VerisenseMessages implements Finalizable {
  VerisenseMessages() : _m = afterAbiCheck(shimmer_host_core_verisense_new) {
    if (_m == nullptr) throw StateError("the shimmer-host-core library could not make a Verisense's messages");
    _messagesFinalizer.attach(this, _m.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseMessages> _m;

  /// Frees the core's handle now. The object cannot be used afterwards.
  void dispose() {
    if (_m == nullptr) return;
    _messagesFinalizer.detach(this);
    shimmer_host_core_verisense_free(_m);
    _m = nullptr;
  }

  Pointer<ShimmerVerisenseMessages> get _handle {
    if (_m == nullptr) throw StateError("this Verisense's messages have been disposed of");
    return _m;
  }

  /// A request that takes nothing, to write to the device as one write. Throws [InvalidArgument]
  /// for one that takes something: use the method named for it.
  Uint8List request(VerisenseRequest request) {
    if (request._takesSomething) {
      throw InvalidArgument('${request.name} takes something: use the method named for it');
    }
    return _build(request, 0, const []);
  }

  /// WRITE_TIME: [timeMs], milliseconds since 1970 on the clock the device is to keep.
  Uint8List writeTime(int timeMs) => _build(VerisenseRequest.writeTime, timeMs, const []);

  /// WRITE_PRODUCTION_CONFIG: 11 to 56 bytes.
  Uint8List writeProductionConfig(List<int> config) => _build(VerisenseRequest.writeProductionConfig, 0, config);

  /// A production configuration to write (C ABI 53), all 56 bytes, for [writeProductionConfig] or
  /// `VerisenseSession.writeProductionConfig`: the ID's 12 hex digits; the hardware and firmware versions
  /// (0 to 255, the internal ones to 65535); the passkey ID (2 characters), the passkey (6 digits) and the
  /// advertising name's prefix (up to 32 characters), each null or empty where it is not to be set; and
  /// whether its BLE DFU service is on at boot. The device reports its own firmware version whatever is
  /// written. Throws [Refused] with why for an ID that is not 12 hex digits, or a text that does not fit
  /// its field, and [InvalidArgument] for a number out of its range.
  Uint8List buildProductionConfig(
    String verisenseId, {
    required int hardwareMajor,
    required int hardwareMinor,
    required int hardwareInternal,
    required int firmwareMajor,
    required int firmwareMinor,
    required int firmwareInternal,
    String? passkeyId,
    String? passkey,
    String? advertisingNamePrefix,
    bool dfuEnabled = true,
  }) {
    final m = _handle;
    final hardware = [hardwareMajor, hardwareMinor, hardwareInternal];
    final firmware = [firmwareMajor, firmwareMinor, firmwareInternal];
    final what =
        'versions of 0 to 255, 0 to 255 and 0 to 65535; not hardware ${hardware.join(', ')} and firmware '
        '${firmware.join(', ')}';
    // One the C ABI's 32-bit field would not carry as it is.
    if ([...hardware, ...firmware].any((n) => n < 0 || n > 0xFFFFFFFF)) throw InvalidArgument(what);
    return using((a) {
      Pointer<Char> optional(String? text) => text == null ? nullptr : stringIn(a, text);
      final code = shimmer_host_core_verisense_build_production_config(
        m,
        stringIn(a, verisenseId),
        hardwareMajor,
        hardwareMinor,
        hardwareInternal,
        firmwareMajor,
        firmwareMinor,
        firmwareInternal,
        optional(passkeyId),
        optional(passkey),
        optional(advertisingNamePrefix),
        dfuEnabled ? 1 : 0,
      );
      if (code == SHIMMER_ERROR_ARGUMENT) throw InvalidArgument(what);
      _check(code);
      final count = a<Uint32>();
      return bytesOf(shimmer_host_core_verisense_request_bytes(m, count), count.value);
    });
  }

  /// WRITE_OPERATIONAL_CONFIG: 50 bytes or more.
  Uint8List writeOperationalConfig(List<int> config) => _build(VerisenseRequest.writeOperationalConfig, 0, config);

  /// READ_BLE_LINK_PARAMETERS, on the firmware [productionConfig] (the device's) gives.
  Uint8List readBleLinkParameters(List<int>? productionConfig) =>
      _build(VerisenseRequest.readBleLinkParameters, 0, productionConfig ?? const []);

  /// WRITE_BLE_LINK_OPTIMISATION, on the firmware [productionConfig] (the device's) gives.
  Uint8List writeBleLinkOptimisation(List<int>? productionConfig) =>
      _build(VerisenseRequest.writeBleLinkOptimisation, 0, productionConfig ?? const []);

  /// A notification as it arrived (or a chunk of a USB serial port): what it completed, in order.
  List<VerisenseReceived> receive(List<int> notification) {
    final m = _handle;
    _check(using((a) => shimmer_host_core_verisense_receive(m, bytesIn(a, notification), notification.length)));
    return using((a) {
      final count = a<Uint32>();
      final received = <VerisenseReceived>[];
      for (
        var kind = shimmer_host_core_verisense_next_received(m);
        kind != SHIMMER_VERISENSE_RECEIVED_NONE;
        kind = shimmer_host_core_verisense_next_received(m)
      ) {
        if (kind == SHIMMER_VERISENSE_RECEIVED_MESSAGE) {
          final payload = bytesOf(shimmer_host_core_verisense_received_payload(m, count), count.value);
          received.add(VerisenseMessage(shimmer_host_core_verisense_received_header(m) & 0xff, payload));
        } else {
          received.add(VerisenseDropped(shimmer_host_core_verisense_received_dropped(m)));
        }
      }
      return received;
    });
  }

  /// Drops a message not yet finished: call it as each request is written, so that a reply no
  /// longer awaited cannot take the next reply's bytes.
  void reset() => _check(shimmer_host_core_verisense_reset(_handle));

  /// Reads a message's payload. Throws [Refused] with why for one shorter than the firmware ever
  /// sends, or of a shape it never sends.
  VerisensePayload parsePayload(VerisensePayloadKind kind, List<int> payload) {
    final m = _handle;
    _check(
      using((a) => shimmer_host_core_verisense_parse_payload(m, kind.code, bytesIn(a, payload), payload.length)),
    );
    final records = List.generate(
      shimmer_host_core_verisense_payload_record_count(m),
      (r) => verisenseRecordOf(
        shimmer_host_core_verisense_payload_field_count(m, r),
        (i) => shimmer_host_core_verisense_payload_field_key(m, r, i),
        (i) => shimmer_host_core_verisense_payload_field_number(m, r, i),
        (i) => shimmer_host_core_verisense_payload_field_text(m, r, i),
      ),
    );
    return VerisensePayload(kind, records.firstOrNull ?? const FieldRecord([]), records.skip(1).toList());
  }

  /// Whether a data response's payload passes its CRC: answer it with WRITE_LOGGED_DATA_ACK if it
  /// does, WRITE_LOGGED_DATA_NACK if not.
  static bool crcCheck(List<int> payload) =>
      using((a) => shimmer_host_core_verisense_crc_check(bytesIn(a, payload), payload.length)) == 1;

  Uint8List _build(VerisenseRequest request, int timeMs, List<int> data) {
    final m = _handle;
    _check(
      using((a) => shimmer_host_core_verisense_request(m, request.code, timeMs, bytesIn(a, data), data.length)),
    );
    return using((a) {
      final count = a<Uint32>();
      return bytesOf(shimmer_host_core_verisense_request_bytes(m, count), count.value);
    });
  }

  void _check(int code) {
    if (code == SHIMMER_ERROR_REFUSED) {
      throw Refused(string(shimmer_host_core_verisense_refusal(_handle)) ?? '');
    }
    core.check(code);
  }
}

/// The board and firmware a Verisense's production configuration gives.
final class VerisenseBoard {
  const VerisenseBoard({
    required this.hardwareMajor,
    required this.hardwareMinor,
    required this.firmwareMajor,
    required this.firmwareMinor,
    required this.firmwareInternal,
  });

  final int hardwareMajor;
  final int hardwareMinor;
  final int firmwareMajor;
  final int firmwareMinor;
  final int firmwareInternal;
}

final _configFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseConfig>)>>(
    shimmer_host_core_verisense_config_free,
  ).cast(),
);

/// The operational configuration a Verisense sent (READ_OPERATIONAL_CONFIG) under edit, on its
/// board and firmware: padded to the second generation's 92 bytes, so that every field is there.
/// The host writes [bytes] with [VerisenseMessages.writeOperationalConfig]. Every setting is a
/// number, and every one can be set. A change that is refused throws [Refused] with why, and
/// changes nothing; one that is not returns what else it made, one note each.
final class VerisenseOperationalConfig implements Finalizable {
  /// Throws [InvalidArgument] for a board that is not a Verisense's, fewer than 50 bytes, or bytes
  /// that are not one.
  VerisenseOperationalConfig(List<int> data, VerisenseBoard board)
    : _c = using(
        (a) => shimmer_host_core_verisense_config_new(
          board.hardwareMajor,
          board.hardwareMinor,
          board.firmwareMajor,
          board.firmwareMinor,
          board.firmwareInternal,
          bytesIn(a, data),
          data.length,
        ),
      ) {
    if (_c == nullptr) {
      throw const InvalidArgument(
        "not a Verisense's operational configuration: a board that is not a "
        "Verisense's, fewer than 50 bytes, or bytes that are not one",
      );
    }
    _configFinalizer.attach(this, _c.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseConfig> _c;

  /// Frees the core's configuration now. The object cannot be used afterwards.
  void dispose() {
    if (_c == nullptr) return;
    _configFinalizer.detach(this);
    shimmer_host_core_verisense_config_free(_c);
    _c = nullptr;
  }

  Pointer<ShimmerVerisenseConfig> get _handle {
    if (_c == nullptr) throw StateError('this operational configuration has been disposed of');
    return _c;
  }

  /// The bytes as edited, 92 or more.
  Uint8List get bytes => using((a) {
    final count = a<Uint32>();
    return bytesOf(shimmer_host_core_verisense_config_bytes(_handle, count), count.value);
  });

  /// The settings this board and firmware have.
  List<Setting> get settings {
    final c = _handle;
    return List.generate(shimmer_host_core_verisense_config_setting_count(c), (i) {
      final options = List.generate(
        shimmer_host_core_verisense_config_setting_option_count(c, i),
        (j) => SettingOption(
          shimmer_host_core_verisense_config_setting_option_value(c, i, j),
          string(shimmer_host_core_verisense_config_setting_option_label(c, i, j)) ?? '',
        ),
      );
      return Setting(
        key: string(shimmer_host_core_verisense_config_setting_key(c, i)) ?? '',
        label: string(shimmer_host_core_verisense_config_setting_label(c, i)) ?? '',
        isText: false,
        readOnly: null,
        options: options,
      );
    });
  }

  int get(String key) => using((a) {
    final value = a<Int64>();
    _check(shimmer_host_core_verisense_config_get(_handle, stringIn(a, key), value));
    return value.value;
  });

  /// Writes a setting into its field alone, a value past the field's limits held to them.
  List<String> set(String key, int value) {
    using((a) => _check(shimmer_host_core_verisense_config_set(_handle, stringIn(a, key), value)));
    return _notes();
  }

  /// The sensors this board can turn on.
  List<String> get sensors => List.generate(
    shimmer_host_core_verisense_config_sensor_count(_handle),
    (i) => string(shimmer_host_core_verisense_config_sensor_key(_handle, i)) ?? '',
  );

  bool sensorEnabled(String key) {
    final on = using((a) => shimmer_host_core_verisense_config_sensor_enabled(_handle, stringIn(a, key)));
    if (on < 0) throw Refused('this board has no sensor $key');
    return on == 1;
  }

  /// A sensor turned on whose rate is off gets a rate, and a rate is turned off with the last
  /// sensor sharing it.
  List<String> setSensorEnabled(String key, bool on) {
    using(
      (a) => _check(shimmer_host_core_verisense_config_set_sensor_enabled(_handle, stringIn(a, key), on ? 1 : 0)),
    );
    return _notes();
  }

  /// Whether this board and firmware stream the PPG only while the algorithm hub runs (`algo_hub`
  /// on): a Pulse+ from revision 9 on firmware before v2.02.000, where the board offers the hub
  /// (`algo_hub`, from firmware v1.04.023) (C ABI 29).
  bool get ppgNeedsAlgorithmHub => shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(_handle) == 1;

  /// What in the bytes as they are leaves the algorithm hub sending nothing, or the PPG empty or
  /// saturated: each issue's key (`ppg_without_algorithm_hub`, `algorithm_report_mode_off`,
  /// `algorithm_afe_off`) and what it means. Nothing is changed: show them, and let the user decide
  /// (C ABI 29).
  List<({String key, String message})> algorithmHubIssues() => List.generate(
    shimmer_host_core_verisense_config_issue_count(_handle),
    (i) => (
      key: string(shimmer_host_core_verisense_config_issue_key(_handle, i)) ?? '',
      message: string(shimmer_host_core_verisense_config_issue(_handle, i)) ?? '',
    ),
  );

  List<String> _notes() => List.generate(
    shimmer_host_core_verisense_config_note_count(_handle),
    (i) => string(shimmer_host_core_verisense_config_note(_handle, i)) ?? '',
  );

  void _check(int code) {
    if (code == SHIMMER_ERROR_REFUSED) {
      throw Refused(string(shimmer_host_core_verisense_config_refusal(_handle)) ?? '');
    }
    core.check(code);
  }
}

/// A channel of a block: the Java driver's name and units, and whether the block holds its raw
/// values (not for a channel the driver computes).
final class VerisenseDataChannel {
  const VerisenseDataChannel(this.name, this.units, this.hasRaw);
  final String name;
  final String units;
  final bool hasRaw;
}

/// A sensor's data block, decoded into samples as the Java driver decodes them, each value
/// calibrated with its sensor's default calibration. A value is NaN where the sample does not hold
/// the channel.
final class VerisenseDataBlock {
  const VerisenseDataBlock(this.fields, this.channels, this.times, this.calibrated, this.raw);

  /// sensor_id, end_ticks, end_time_ms, sampling_rate, continuous; and, from files, more.
  final FieldRecord fields;
  final List<VerisenseDataChannel> channels;

  /// Every sample's time, in milliseconds.
  final List<double> times;

  /// Every channel's values, channel by channel, a value per sample.
  final List<List<double>> calibrated;
  final List<List<double>> raw;

  List<double>? values(String channel) {
    final i = channels.indexWhere((c) => c.name == channel);
    return i < 0 ? null : calibrated[i];
  }

  List<double>? rawValues(String channel) {
    final i = channels.indexWhere((c) => c.name == channel);
    return i < 0 ? null : raw[i];
  }
}

/// A record of the core's fields, read with its accessors.
FieldRecord verisenseRecordOf(
  int count,
  Pointer<Char> Function(int) key,
  double Function(int) number,
  Pointer<Char> Function(int) text,
) => FieldRecord(
  List.generate(count, (i) {
    final k = string(key(i)) ?? '';
    final t = string(text(i));
    return t != null ? Field.text(k, t) : Field.number(k, number(i));
  }),
);

VerisenseDataBlock _block(Pointer<ShimmerVerisenseBlock> b) => using((a) {
  final fields = verisenseRecordOf(
    shimmer_host_core_verisense_block_field_count(b),
    (i) => shimmer_host_core_verisense_block_field_key(b, i),
    (i) => shimmer_host_core_verisense_block_field_number(b, i),
    (i) => shimmer_host_core_verisense_block_field_text(b, i),
  );
  final channels = List.generate(
    shimmer_host_core_verisense_block_channel_count(b),
    (i) => VerisenseDataChannel(
      string(shimmer_host_core_verisense_block_channel_name(b, i)) ?? '',
      string(shimmer_host_core_verisense_block_channel_units(b, i)) ?? '',
      shimmer_host_core_verisense_block_channel_has_raw(b, i) == 1,
    ),
  );
  final count = a<Uint32>();
  final times = doublesOf(shimmer_host_core_verisense_block_times(b, count), count.value);
  final calibrated = doublesOf(shimmer_host_core_verisense_block_calibrated(b, count), count.value);
  final raw = doublesOf(shimmer_host_core_verisense_block_raw(b, count), count.value);
  final n = times.length;
  List<List<double>> byChannel(List<double> v) => List.generate(channels.length, (c) => v.sublist(c * n, (c + 1) * n));
  return VerisenseDataBlock(fields, channels, times, byChannel(calibrated), byChannel(raw));
});

final _streamFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseStream>)>>(
    shimmer_host_core_verisense_stream_free,
  ).cast(),
);

/// A Verisense's stream decoded: the payload of each STREAMING message in turn, carrying what one
/// block passes to the next (the ticks' wraps, the battery's charge, each sensor's last block).
final class VerisenseDataStream implements Finalizable {
  /// From an operational configuration: a copy of its sensors, board and firmware.
  VerisenseDataStream(VerisenseOperationalConfig config)
    : _s = shimmer_host_core_verisense_stream_new(config._handle) {
    if (_s == nullptr) throw StateError('the shimmer-host-core library could not make a stream');
    _streamFinalizer.attach(this, _s.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseStream> _s;

  /// Frees the core's stream now. The object cannot be used afterwards.
  void dispose() {
    if (_s == nullptr) return;
    _streamFinalizer.detach(this);
    shimmer_host_core_verisense_stream_free(_s);
    _s = nullptr;
  }

  /// Calibrates the inertial sensors' samples from now on with this calibration blob, each sensor's
  /// default where it has no block at the sensor's range; null for the defaults again (C ABI 20).
  void setCalibration(VerisenseCalibration? calibration) {
    final s = _s == nullptr ? throw StateError('this stream has been disposed of') : _s;
    core.check(shimmer_host_core_verisense_stream_set_calibration(s, calibration?._handle ?? nullptr));
  }

  /// A STREAMING message's payload, decoded. Throws [Refused] with why for one the core cannot
  /// decode.
  VerisenseDataBlock decode(List<int> payload) {
    final s = _s == nullptr ? throw StateError('this stream has been disposed of') : _s;
    final code = using((a) => shimmer_host_core_verisense_stream_decode(s, bytesIn(a, payload), payload.length));
    if (code == SHIMMER_ERROR_REFUSED) {
      throw Refused(string(shimmer_host_core_verisense_stream_refusal(s)) ?? '');
    }
    core.check(code);
    return _block(shimmer_host_core_verisense_stream_block(s));
  }
}

/// One binary file a Verisense logged, as ASM_PC's file parser reads it: its payloads, each with
/// its fields and blocks, timed on the real-world clock; and what could not be read, as problems.
final class VerisenseDataFile {
  const VerisenseDataFile(this.payloads, this.problems);
  final List<VerisenseDataFilePayload> payloads;

  /// Each a record of fields, its kind first.
  final List<FieldRecord> problems;

  /// One file read alone; its inertial sensors calibrated with [calibration] where one is given
  /// (which blob the file was recorded against, its payloads' calibration CRC, is the host's to
  /// check), else each sensor's default.
  static VerisenseDataFile read(List<int> file, {VerisenseCalibration? calibration}) =>
      _files([file], recover: false, calibration: calibration).first;

  /// One device's files, in order, read together with ASM_PC's RTC recovery.
  static List<VerisenseDataFile> recoverRtc(List<List<int>> files, {VerisenseCalibration? calibration}) =>
      _files(files, recover: true, calibration: calibration);
}

final class VerisenseDataFilePayload {
  const VerisenseDataFilePayload(this.fields, this.blocks);
  final FieldRecord fields;
  final List<VerisenseDataBlock> blocks;
}

List<VerisenseDataFile> _files(List<List<int>> files, {required bool recover, VerisenseCalibration? calibration}) {
  final f = afterAbiCheck(shimmer_host_core_verisense_files_new);
  if (f == nullptr) throw StateError('the shimmer-host-core library could not make a files handle');
  try {
    if (calibration != null) core.check(shimmer_host_core_verisense_files_set_calibration(f, calibration._handle));
    for (final file in files) {
      using((a) => shimmer_host_core_verisense_files_read(f, bytesIn(a, file), file.length));
    }
    if (recover) shimmer_host_core_verisense_files_recover_rtc(f);
    return List.generate(shimmer_host_core_verisense_files_count(f), (i) {
      final payloads = List.generate(
        shimmer_host_core_verisense_files_payload_count(f, i),
        (p) => VerisenseDataFilePayload(
          verisenseRecordOf(
            shimmer_host_core_verisense_files_payload_field_count(f, i, p),
            (k) => shimmer_host_core_verisense_files_payload_field_key(f, i, p, k),
            (k) => shimmer_host_core_verisense_files_payload_field_number(f, i, p, k),
            (k) => shimmer_host_core_verisense_files_payload_field_text(f, i, p, k),
          ),
          List.generate(
            shimmer_host_core_verisense_files_block_count(f, i, p),
            (b) => _block(shimmer_host_core_verisense_files_block(f, i, p, b)),
          ),
        ),
      );
      final problems = List.generate(
        shimmer_host_core_verisense_files_problem_count(f, i),
        (k) => verisenseRecordOf(
          shimmer_host_core_verisense_files_problem_field_count(f, i, k),
          (j) => shimmer_host_core_verisense_files_problem_field_key(f, i, k, j),
          (j) => shimmer_host_core_verisense_files_problem_field_number(f, i, k, j),
          (j) => shimmer_host_core_verisense_files_problem_field_text(f, i, k, j),
        ),
      );
      return VerisenseDataFile(payloads, problems);
    });
  } finally {
    shimmer_host_core_verisense_files_free(f);
  }
}

final _calibrationFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseCalibration>)>>(
    shimmer_host_core_verisense_calibration_free,
  ).cast(),
);

/// A Verisense's calibration blob (C ABI 20): each inertial sensor's calibration at each of its
/// ranges, as the device holds it and gives it to a host (from firmware v2.00.004:
/// [firmwareHasBlob]). Read from the device's bytes ([VerisenseCalibration.new]), or the one the
/// firmware seeds for a board and firmware ([VerisenseCalibration.seed]). [bytes] are the same
/// bytes it was read from, to write back. Set on a [VerisenseDataStream]
/// ([VerisenseDataStream.setCalibration]) or given to [VerisenseDataFile.read], it calibrates their
/// inertial sensors' samples with the device's own calibration, each sensor's default where it has
/// no block at the sensor's range.
///
/// Its native memory is freed by [dispose], or when it is garbage collected.
final class VerisenseCalibration implements Finalizable {
  VerisenseCalibration._() : _c = afterAbiCheck(shimmer_host_core_verisense_calibration_new) {
    if (_c == nullptr) throw StateError('the shimmer-host-core library could not make a calibration');
    _calibrationFinalizer.attach(this, _c.cast(), detach: this);
  }

  /// Reads a blob as the device gave it. Throws [Refused] with why where its lengths do not add up.
  factory VerisenseCalibration(List<int> blob) {
    final c = VerisenseCalibration._();
    final code = using((a) => shimmer_host_core_verisense_calibration_parse(c._c, bytesIn(a, blob), blob.length));
    if (code == SHIMMER_ERROR_REFUSED) {
      final reason = string(shimmer_host_core_verisense_calibration_refusal(c._c)) ?? '';
      c.dispose();
      throw Refused(reason);
    }
    core.check(code);
    return c;
  }

  /// The blob the firmware seeds for this board and firmware where its EEPROM holds none. Throws
  /// [RefusedCall] for numbers past their fields.
  factory VerisenseCalibration.seed(VerisenseBoard board) {
    final c = VerisenseCalibration._();
    core.check(
      shimmer_host_core_verisense_calibration_seed(
        c._c,
        board.hardwareMajor,
        board.hardwareMinor,
        board.firmwareMajor,
        board.firmwareMinor,
        board.firmwareInternal,
      ),
    );
    return c;
  }

  /// The calibration sensors' IDs (SHIMMER_VERISENSE_CALIBRATION_*).
  static const lsm6dsvAccel = SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL;
  static const lsm6dsvGyro = SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_GYRO;
  static const lis2dw12Accel = SHIMMER_VERISENSE_CALIBRATION_LIS2DW12_ACCEL;
  static const lsm6ds3Accel = SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_ACCEL;
  static const lsm6ds3Gyro = SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_GYRO;
  static const lis2mdlMag = SHIMMER_VERISENSE_CALIBRATION_LIS2MDL_MAG;

  Pointer<ShimmerVerisenseCalibration> _c;

  Pointer<ShimmerVerisenseCalibration> get _handle =>
      _c == nullptr ? throw StateError('this calibration has been disposed of') : _c;

  /// Frees the core's calibration now. The object cannot be used afterwards.
  void dispose() {
    if (_c == nullptr) return;
    _calibrationFinalizer.detach(this);
    shimmer_host_core_verisense_calibration_free(_c);
    _c = nullptr;
  }

  /// The blob's bytes, as the device holds them and takes them back.
  Uint8List get bytes => using((a) {
    final count = a<Uint32>();
    final b = shimmer_host_core_verisense_calibration_bytes(_handle, count);
    return bytesOf(b, count.value);
  });

  VerisenseCalibrationHeader get header => using((a) {
    final count = a<Uint32>();
    final v = doublesOf(shimmer_host_core_verisense_calibration_values(_handle, count), count.value);
    int at(int i) => i < v.length ? v[i].toInt() : 0;
    return VerisenseCalibrationHeader(
      formatVersion: at(0),
      board: VerisenseBoard(
        hardwareMajor: at(1),
        hardwareMinor: at(2),
        firmwareMajor: at(3),
        firmwareMinor: at(4),
        firmwareInternal: at(5),
      ),
      reserved: at(6),
    );
  });

  List<VerisenseCalibrationBlock> get blocks => using((a) {
    final c = _handle;
    final count = a<Uint32>();
    return List.generate(shimmer_host_core_verisense_calibration_block_count(c), (i) {
      final v = doublesOf(shimmer_host_core_verisense_calibration_block_values(c, i, count), count.value);
      final data = bytesOf(shimmer_host_core_verisense_calibration_block_data(c, i, count), count.value);
      return VerisenseCalibrationBlock(
        sensorId: v[0].toInt(),
        range: v[1].toInt(),
        quality: v[2].toInt(),
        timeS: v[3].toInt(),
        data: data,
      );
    });
  });

  /// A calibration sensor's calibration at a range, as the firmware finds it; null where the blob
  /// has none.
  VerisenseImuCalibration? imu(int sensorId, int range) {
    if (range < 0) return null;
    return using((a) {
      final count = a<Uint32>();
      final values = shimmer_host_core_verisense_calibration_imu(_handle, sensorId, range, count);
      if (values == nullptr) return null;
      final v = doublesOf(values, count.value);
      return VerisenseImuCalibration(v.sublist(0, 3), v.sublist(3, 6), v.sublist(6, 15));
    });
  }

  /// A blob's CRC-16/CCITT, all of its bytes: the calibration's version, which each payload the
  /// device logs carries.
  static int crc(List<int> blob) {
    core.checkAbi();
    return using((a) => shimmer_host_core_verisense_calibration_crc(bytesIn(a, blob), blob.length)) & 0xFFFF;
  }

  /// The calibration sensors a board's blob holds, in the blob's order.
  static List<int> sensors(int hardwareMajor, int hardwareMinor) {
    core.checkAbi();
    return List.generate(
      shimmer_host_core_verisense_calibration_sensor_count(hardwareMajor, hardwareMinor),
      (i) => shimmer_host_core_verisense_calibration_sensor(hardwareMajor, hardwareMinor, i),
    );
  }

  /// Whether this firmware has the blob (from v2.00.004).
  static bool firmwareHasBlob(int major, int minor, int internal) {
    core.checkAbi();
    return shimmer_host_core_verisense_calibration_firmware_has_blob(major, minor, internal) == 1;
  }
}

/// A calibration blob's header.
final class VerisenseCalibrationHeader {
  const VerisenseCalibrationHeader({required this.formatVersion, required this.board, required this.reserved});
  final int formatVersion;

  /// The board and firmware that wrote it.
  final VerisenseBoard board;
  final int reserved;
}

/// A calibration sensor's calibration at one range.
final class VerisenseCalibrationBlock {
  const VerisenseCalibrationBlock({
    required this.sensorId,
    required this.range,
    required this.quality,
    required this.timeS,
    required this.data,
  });

  final int sensorId;
  final int range;

  /// 0 unknown, 1 poor, 2 ok, 3 good.
  final int quality;

  /// When it was calibrated, seconds since 1970; 0 for a default the firmware seeded.
  final int timeS;

  /// An inertial sensor's 60 bytes, or any other kept as it is.
  final Uint8List data;
}

/// An inertial sensor's calibration at one range, each value the float32 the blob holds.
final class VerisenseImuCalibration {
  const VerisenseImuCalibration(this.bias, this.sensitivity, this.alignment);
  final List<double> bias;
  final List<double> sensitivity;

  /// Row by row: 9 values.
  final List<double> alignment;
}
