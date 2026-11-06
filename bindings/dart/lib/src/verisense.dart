// A Verisense, which speaks its own protocol over BLE, not LogAndStream: its messages, the payloads
// a host reads, its operational configuration under edit, and its data, streamed and logged
// (C ABI 11 and 12; see the header's "Verisense" sections). Which reply answers which request,
// and when to give up waiting, are the host's for now.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'configuration.dart' show Setting, SettingOption;
import 'core.dart' as core;
import 'core.dart' show afterAbiCheck, bytesIn, bytesOf, doublesOf, string, stringIn;
import 'errors.dart';
import 'native.dart';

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
  writeEraseLoggedData(25);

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

/// A field of a record: a number or text, by a name the same in every release and binding.
final class VerisenseField {
  const VerisenseField.number(this.key, double this.number) : text = null;
  const VerisenseField.text(this.key, String this.text) : number = null;

  final String key;

  /// The field's number; null for a text field. A flag is 1 or 0.
  final double? number;

  /// The field's text; null for a number field. An enum's value is its name, as the Java driver
  /// and the firmware write it.
  final String? text;
}

/// Named fields, in order. A field a payload or block does not hold is not there.
final class VerisenseRecord {
  const VerisenseRecord(this.fields);
  final List<VerisenseField> fields;

  VerisenseField? operator [](String key) => fields.where((f) => f.key == key).firstOrNull;

  double? number(String key) => this[key]?.number;

  String? text(String key) => this[key]?.text;
}

/// A payload read: its own fields, then one record per entry.
final class VerisensePayload {
  const VerisensePayload(this.kind, this.fields, this.entries);
  final VerisensePayloadKind kind;
  final VerisenseRecord fields;
  final List<VerisenseRecord> entries;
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
    shimmer_logandstream_verisense_free,
  ).cast(),
);

/// One link's messages: requests built, notifications joined into messages, payloads read.
final class VerisenseMessages implements Finalizable {
  VerisenseMessages() : _m = afterAbiCheck(shimmer_logandstream_verisense_new) {
    if (_m == nullptr) throw StateError("the shimmer-logandstream library could not make a Verisense's messages");
    _messagesFinalizer.attach(this, _m.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseMessages> _m;

  /// Frees the core's handle now. The object cannot be used afterwards.
  void dispose() {
    if (_m == nullptr) return;
    _messagesFinalizer.detach(this);
    shimmer_logandstream_verisense_free(_m);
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
    _check(using((a) => shimmer_logandstream_verisense_receive(m, bytesIn(a, notification), notification.length)));
    return using((a) {
      final count = a<Uint32>();
      final received = <VerisenseReceived>[];
      for (
        var kind = shimmer_logandstream_verisense_next_received(m);
        kind != SHIMMER_VERISENSE_RECEIVED_NONE;
        kind = shimmer_logandstream_verisense_next_received(m)
      ) {
        if (kind == SHIMMER_VERISENSE_RECEIVED_MESSAGE) {
          final payload = bytesOf(shimmer_logandstream_verisense_received_payload(m, count), count.value);
          received.add(VerisenseMessage(shimmer_logandstream_verisense_received_header(m) & 0xff, payload));
        } else {
          received.add(VerisenseDropped(shimmer_logandstream_verisense_received_dropped(m)));
        }
      }
      return received;
    });
  }

  /// Drops a message not yet finished: call it as each request is written, so that a reply no
  /// longer awaited cannot take the next reply's bytes.
  void reset() => _check(shimmer_logandstream_verisense_reset(_handle));

  /// Reads a message's payload. Throws [Refused] with why for one shorter than the firmware ever
  /// sends, or of a shape it never sends.
  VerisensePayload parsePayload(VerisensePayloadKind kind, List<int> payload) {
    final m = _handle;
    _check(
      using((a) => shimmer_logandstream_verisense_parse_payload(m, kind.code, bytesIn(a, payload), payload.length)),
    );
    final records = List.generate(
      shimmer_logandstream_verisense_payload_record_count(m),
      (r) => _record(
        shimmer_logandstream_verisense_payload_field_count(m, r),
        (i) => shimmer_logandstream_verisense_payload_field_key(m, r, i),
        (i) => shimmer_logandstream_verisense_payload_field_number(m, r, i),
        (i) => shimmer_logandstream_verisense_payload_field_text(m, r, i),
      ),
    );
    return VerisensePayload(kind, records.firstOrNull ?? const VerisenseRecord([]), records.skip(1).toList());
  }

  /// Whether a data response's payload passes its CRC: answer it with WRITE_LOGGED_DATA_ACK if it
  /// does, WRITE_LOGGED_DATA_NACK if not.
  static bool crcCheck(List<int> payload) =>
      using((a) => shimmer_logandstream_verisense_crc_check(bytesIn(a, payload), payload.length)) == 1;

  Uint8List _build(VerisenseRequest request, int timeMs, List<int> data) {
    final m = _handle;
    _check(
      using((a) => shimmer_logandstream_verisense_request(m, request.code, timeMs, bytesIn(a, data), data.length)),
    );
    return using((a) {
      final count = a<Uint32>();
      return bytesOf(shimmer_logandstream_verisense_request_bytes(m, count), count.value);
    });
  }

  void _check(int code) {
    if (code == SHIMMER_ERROR_REFUSED) {
      throw Refused(string(shimmer_logandstream_verisense_refusal(_handle)) ?? '');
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
    shimmer_logandstream_verisense_config_free,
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
        (a) => shimmer_logandstream_verisense_config_new(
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
    shimmer_logandstream_verisense_config_free(_c);
    _c = nullptr;
  }

  Pointer<ShimmerVerisenseConfig> get _handle {
    if (_c == nullptr) throw StateError('this operational configuration has been disposed of');
    return _c;
  }

  /// The bytes as edited, 92 or more.
  Uint8List get bytes => using((a) {
    final count = a<Uint32>();
    return bytesOf(shimmer_logandstream_verisense_config_bytes(_handle, count), count.value);
  });

  /// The settings this board and firmware have.
  List<Setting> get settings {
    final c = _handle;
    return List.generate(shimmer_logandstream_verisense_config_setting_count(c), (i) {
      final options = List.generate(
        shimmer_logandstream_verisense_config_setting_option_count(c, i),
        (j) => SettingOption(
          shimmer_logandstream_verisense_config_setting_option_value(c, i, j),
          string(shimmer_logandstream_verisense_config_setting_option_label(c, i, j)) ?? '',
        ),
      );
      return Setting(
        key: string(shimmer_logandstream_verisense_config_setting_key(c, i)) ?? '',
        label: string(shimmer_logandstream_verisense_config_setting_label(c, i)) ?? '',
        isText: false,
        readOnly: null,
        options: options,
      );
    });
  }

  int get(String key) => using((a) {
    final value = a<Int64>();
    _check(shimmer_logandstream_verisense_config_get(_handle, stringIn(a, key), value));
    return value.value;
  });

  /// Writes a setting into its field alone, a value past the field's limits held to them.
  List<String> set(String key, int value) {
    using((a) => _check(shimmer_logandstream_verisense_config_set(_handle, stringIn(a, key), value)));
    return _notes();
  }

  /// The sensors this board can turn on.
  List<String> get sensors => List.generate(
    shimmer_logandstream_verisense_config_sensor_count(_handle),
    (i) => string(shimmer_logandstream_verisense_config_sensor_key(_handle, i)) ?? '',
  );

  bool sensorEnabled(String key) {
    final on = using((a) => shimmer_logandstream_verisense_config_sensor_enabled(_handle, stringIn(a, key)));
    if (on < 0) throw Refused('this board has no sensor $key');
    return on == 1;
  }

  /// A sensor turned on whose rate is off gets a rate, and a rate is turned off with the last
  /// sensor sharing it.
  List<String> setSensorEnabled(String key, bool on) {
    using(
      (a) => _check(shimmer_logandstream_verisense_config_set_sensor_enabled(_handle, stringIn(a, key), on ? 1 : 0)),
    );
    return _notes();
  }

  List<String> _notes() => List.generate(
    shimmer_logandstream_verisense_config_note_count(_handle),
    (i) => string(shimmer_logandstream_verisense_config_note(_handle, i)) ?? '',
  );

  void _check(int code) {
    if (code == SHIMMER_ERROR_REFUSED) {
      throw Refused(string(shimmer_logandstream_verisense_config_refusal(_handle)) ?? '');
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
  final VerisenseRecord fields;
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

VerisenseRecord _record(
  int count,
  Pointer<Char> Function(int) key,
  double Function(int) number,
  Pointer<Char> Function(int) text,
) => VerisenseRecord(
  List.generate(count, (i) {
    final k = string(key(i)) ?? '';
    final t = string(text(i));
    return t != null ? VerisenseField.text(k, t) : VerisenseField.number(k, number(i));
  }),
);

VerisenseDataBlock _block(Pointer<ShimmerVerisenseBlock> b) => using((a) {
  final fields = _record(
    shimmer_logandstream_verisense_block_field_count(b),
    (i) => shimmer_logandstream_verisense_block_field_key(b, i),
    (i) => shimmer_logandstream_verisense_block_field_number(b, i),
    (i) => shimmer_logandstream_verisense_block_field_text(b, i),
  );
  final channels = List.generate(
    shimmer_logandstream_verisense_block_channel_count(b),
    (i) => VerisenseDataChannel(
      string(shimmer_logandstream_verisense_block_channel_name(b, i)) ?? '',
      string(shimmer_logandstream_verisense_block_channel_units(b, i)) ?? '',
      shimmer_logandstream_verisense_block_channel_has_raw(b, i) == 1,
    ),
  );
  final count = a<Uint32>();
  final times = doublesOf(shimmer_logandstream_verisense_block_times(b, count), count.value);
  final calibrated = doublesOf(shimmer_logandstream_verisense_block_calibrated(b, count), count.value);
  final raw = doublesOf(shimmer_logandstream_verisense_block_raw(b, count), count.value);
  final n = times.length;
  List<List<double>> byChannel(List<double> v) => List.generate(channels.length, (c) => v.sublist(c * n, (c + 1) * n));
  return VerisenseDataBlock(fields, channels, times, byChannel(calibrated), byChannel(raw));
});

final _streamFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseStream>)>>(
    shimmer_logandstream_verisense_stream_free,
  ).cast(),
);

/// A Verisense's stream decoded: the payload of each STREAMING message in turn, carrying what one
/// block passes to the next (the ticks' wraps, the battery's charge, each sensor's last block).
final class VerisenseDataStream implements Finalizable {
  /// From an operational configuration: a copy of its sensors, board and firmware.
  VerisenseDataStream(VerisenseOperationalConfig config)
    : _s = shimmer_logandstream_verisense_stream_new(config._handle) {
    if (_s == nullptr) throw StateError('the shimmer-logandstream library could not make a stream');
    _streamFinalizer.attach(this, _s.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseStream> _s;

  /// Frees the core's stream now. The object cannot be used afterwards.
  void dispose() {
    if (_s == nullptr) return;
    _streamFinalizer.detach(this);
    shimmer_logandstream_verisense_stream_free(_s);
    _s = nullptr;
  }

  /// A STREAMING message's payload, decoded. Throws [Refused] with why for one the core cannot
  /// decode.
  VerisenseDataBlock decode(List<int> payload) {
    final s = _s == nullptr ? throw StateError('this stream has been disposed of') : _s;
    final code = using((a) => shimmer_logandstream_verisense_stream_decode(s, bytesIn(a, payload), payload.length));
    if (code == SHIMMER_ERROR_REFUSED) {
      throw Refused(string(shimmer_logandstream_verisense_stream_refusal(s)) ?? '');
    }
    core.check(code);
    return _block(shimmer_logandstream_verisense_stream_block(s));
  }
}

/// One binary file a Verisense logged, as ASM_PC's file parser reads it: its payloads, each with
/// its fields and blocks, timed on the real-world clock; and what could not be read, as problems.
final class VerisenseDataFile {
  const VerisenseDataFile(this.payloads, this.problems);
  final List<VerisenseDataFilePayload> payloads;

  /// Each a record of fields, its kind first.
  final List<VerisenseRecord> problems;

  /// One file read alone.
  static VerisenseDataFile read(List<int> file) => _files([file], recover: false).first;

  /// One device's files, in order, read together with ASM_PC's RTC recovery.
  static List<VerisenseDataFile> recoverRtc(List<List<int>> files) => _files(files, recover: true);
}

final class VerisenseDataFilePayload {
  const VerisenseDataFilePayload(this.fields, this.blocks);
  final VerisenseRecord fields;
  final List<VerisenseDataBlock> blocks;
}

List<VerisenseDataFile> _files(List<List<int>> files, {required bool recover}) {
  final f = afterAbiCheck(shimmer_logandstream_verisense_files_new);
  if (f == nullptr) throw StateError('the shimmer-logandstream library could not make a files handle');
  try {
    for (final file in files) {
      using((a) => shimmer_logandstream_verisense_files_read(f, bytesIn(a, file), file.length));
    }
    if (recover) shimmer_logandstream_verisense_files_recover_rtc(f);
    return List.generate(shimmer_logandstream_verisense_files_count(f), (i) {
      final payloads = List.generate(
        shimmer_logandstream_verisense_files_payload_count(f, i),
        (p) => VerisenseDataFilePayload(
          _record(
            shimmer_logandstream_verisense_files_payload_field_count(f, i, p),
            (k) => shimmer_logandstream_verisense_files_payload_field_key(f, i, p, k),
            (k) => shimmer_logandstream_verisense_files_payload_field_number(f, i, p, k),
            (k) => shimmer_logandstream_verisense_files_payload_field_text(f, i, p, k),
          ),
          List.generate(
            shimmer_logandstream_verisense_files_block_count(f, i, p),
            (b) => _block(shimmer_logandstream_verisense_files_block(f, i, p, b)),
          ),
        ),
      );
      final problems = List.generate(
        shimmer_logandstream_verisense_files_problem_count(f, i),
        (k) => _record(
          shimmer_logandstream_verisense_files_problem_field_count(f, i, k),
          (j) => shimmer_logandstream_verisense_files_problem_field_key(f, i, k, j),
          (j) => shimmer_logandstream_verisense_files_problem_field_number(f, i, k, j),
          (j) => shimmer_logandstream_verisense_files_problem_field_text(f, i, k, j),
        ),
      );
      return VerisenseDataFile(payloads, problems);
    });
  } finally {
    shimmer_logandstream_verisense_files_free(f);
  }
}
