// The dock protocol (C ABI 17): what a Shimmer3R speaks over its USB-C port, and a docked Shimmer3
// over its dock's UART.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart';
import '../errors.dart';
import '../native.dart';
import '../types.dart';
import 'configuration.dart';
import 'internal.dart';
import 'types.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerLogAndStreamDock>)>>(shimmer_host_core_logandstream_dock_free).cast(),
);

/// What a [DockProtocol] call asked, by the C ABI's fixed codes (SHIMMER_DOCK_REQUEST_).
enum DockRequest {
  readBattery(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BATTERY),
  readRealTimeClock(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_REAL_TIME_CLOCK),
  setRealTimeClock(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_SET_REAL_TIME_CLOCK),
  readConfiguration(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CONFIGURATION),
  writeConfiguration(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_CONFIGURATION),
  readExpansionBoardMemory(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_EXPANSION_BOARD_MEMORY),
  writeExpansionBoardMemory(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_MEMORY),
  readBluetoothModuleVersion(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BLUETOOTH_MODULE_VERSION),

  /// C ABI 21.
  readClockSetTime(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CLOCK_SET_TIME),
  writeExpansionBoardId(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID),
  enterBootloader(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_ENTER_BOOTLOADER),

  /// C ABI 48.
  readCalibrationFlags(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_FLAGS),
  readCalibrationDump(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_DUMP),
  clearCalibrationFlag(SHIMMER_LOGANDSTREAM_DOCK_REQUEST_CLEAR_CALIBRATION_FLAG);

  const DockRequest(this.code);
  final int code;

  static DockRequest? fromCode(int code) => values.where((r) => r.code == code).firstOrNull;
}

/// How it ended, by the C ABI's fixed codes (SHIMMER_DOCK_).
enum DockOutcome {
  complete(SHIMMER_LOGANDSTREAM_DOCK_COMPLETE),

  /// BAD_CMD: the device does not take that component and property.
  badCommand(SHIMMER_LOGANDSTREAM_DOCK_BAD_COMMAND),

  /// BAD_ARG: it takes that property with another length or argument.
  badArgument(SHIMMER_LOGANDSTREAM_DOCK_BAD_ARGUMENT),

  /// BAD_CRC: it received the request damaged; asking again may work.
  badCrc(SHIMMER_LOGANDSTREAM_DOCK_BAD_CRC),

  /// No reply within 500 ms.
  unanswered(SHIMMER_LOGANDSTREAM_DOCK_UNANSWERED),

  /// The reply's own CRC failed.
  damagedReply(SHIMMER_LOGANDSTREAM_DOCK_DAMAGED_REPLY),

  /// The reply does not hold what its property holds.
  malformedReply(SHIMMER_LOGANDSTREAM_DOCK_MALFORMED_REPLY),

  /// The link was lost, or the protocol failed, first.
  unfinished(SHIMMER_LOGANDSTREAM_DOCK_UNFINISHED),

  /// The calibration image changed during each of three reads (C ABI 48): a Bluetooth write landed
  /// between its pages every time.
  changedDuringRead(SHIMMER_LOGANDSTREAM_DOCK_CHANGED_DURING_READ);

  const DockOutcome(this.code);
  final int code;

  static DockOutcome? fromCode(int code) => values.where((o) => o.code == code).firstOrNull;
}

/// How a [DockProtocol] request ended ([Event.dock]): every call but [DockProtocol.connect] and
/// [DockProtocol.startFactoryTest] ends with exactly one, in the order the calls were made.
final class DockResult {
  const DockResult(this.request, this.outcome, this.message);

  final DockRequest request;
  final DockOutcome outcome;

  /// What was done, or why not; for a complete [DockProtocol.readBluetoothModuleVersion], the
  /// module's own text (empty if the firmware has none).
  final String message;

  bool get complete => outcome == DockOutcome.complete;

  /// The request and the outcome as the C ABI gives them.
  List<double> get values => [request.code.toDouble(), outcome.code.toDouble()];

  /// From DOCK_RESULT's values and message; null for codes this binding does not know.
  static DockResult? fromValues(List<double> v, String message) {
    if (v.length < 2) return null;
    final request = DockRequest.fromCode(v[0].toInt());
    final outcome = DockOutcome.fromCode(v[1].toInt());
    return request == null || outcome == null ? null : DockResult(request, outcome, message);
  }
}

/// The docked unit's calibration in RAM, as a CALIBRATION_DUMP gives it ([Event.calibrationDump],
/// C ABI 48): its flags and change count, and the image [DockProtocol.readCalibrationDump] read.
final class DockCalibrationDump {
  const DockCalibrationDump(this.flags, this.count, this.image);

  /// The flags; bit 0 is [DockProtocol.calibrationRamNewer] ([ramNewer]).
  final int flags;

  /// The count of changes to the image since the unit booted, 8 bits and wrapping.
  final int count;

  /// The image: its two length bytes and as many as they say, a calibration dump as the card's
  /// calibration file holds one (`CalibrationCodecs.parseDump` reads it). Empty for
  /// [DockProtocol.readCalibrationFlags], which reads the flags alone.
  final Uint8List image;

  /// The flags' bit 0: undocking will write the image in RAM over the card's calibration file.
  /// Clear, undocking loads the card's file. A Shimmer3R on a USB-C cable, in no dock, writes the
  /// card's file itself and leaves this clear, so the host's view of the file may be out of date.
  bool get ramNewer => flags & DockProtocol.calibrationRamNewer != 0;

  /// From CALIBRATION_DUMP's values and bytes; null without its two values.
  static DockCalibrationDump? fromValues(List<double> v, Uint8List? image) {
    if (v.length < 2) return null;
    return DockCalibrationDump(v[0].toInt(), v[1].toInt(), image ?? Uint8List(0));
  }
}

/// The dock protocol: what a Shimmer3R speaks over its USB-C port, and a docked Shimmer3 over its
/// dock's UART, as the Java driver's CommsProtocolWiredShimmerViaDock speaks it. A different
/// protocol from the Bluetooth one, with no streaming: the device's identity, its configuration,
/// battery and clock, its expansion board's memory (where its names are), the Bluetooth module's
/// version, the factory self-test and (C ABI 48) the calibration in its RAM.
///
/// Driven as [LogAndStreamProtocol] is: the host opens the serial port (bindings/HOST.md), calls
/// [connect], passes every chunk it reads to [receive], calls [tick] when [nextDeadline] is due,
/// writes each of [Output.writes] as one write, and calls [linkLost] when the port goes. Every
/// request ends with one DOCK_RESULT ([Event.dock]), in the order made; calls made while one is
/// under way wait their turn. Both clocks default to now.
///
/// One object serves one port, from one isolate. Its native memory is freed by [dispose], or when
/// it is garbage collected.
final class DockProtocol implements Finalizable {
  DockProtocol() : _d = _make() {
    _finalizer.attach(this, _d.cast(), detach: this);
  }

  static Pointer<ShimmerLogAndStreamDock> _make() {
    checkAbi();
    final d = shimmer_host_core_logandstream_dock_new();
    if (d == nullptr) throw StateError('the shimmer-host-core library could not make a dock');
    return d;
  }

  /// The expansion board memory the dock reaches: host offsets 0 to 2031.
  static const expansionBoardMemorySize = SHIMMER_LOGANDSTREAM_DOCK_EXPANSION_BOARD_MEMORY_SIZE;

  /// The calibration flags' bit 0 (C ABI 48): undocking will write the image in RAM over the card's
  /// calibration file ([DockCalibrationDump.ramNewer]).
  static const calibrationRamNewer = SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER;

  /// The most calibration image the unit holds in RAM, in bytes (C ABI 48).
  static const calibrationRamSize = SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_SIZE;

  /// Where the name record is in that memory, and its size.
  static const nameRecordOffset = SHIMMER_LOGANDSTREAM_NAME_RECORD_OFFSET;
  static const nameRecordSize = SHIMMER_LOGANDSTREAM_NAME_RECORD_SIZE;

  Pointer<ShimmerLogAndStreamDock> _d;

  /// Frees the core's dock now. The object cannot be used afterwards.
  void dispose() {
    if (_d == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_logandstream_dock_free(_d);
    _d = nullptr;
  }

  Pointer<ShimmerLogAndStreamDock> get _handle {
    if (_d == nullptr) throw StateError('this dock has been disposed of');
    return _d;
  }

  // Calls from the host

  /// Call once the port is open: identifies the device (its MAC, asked twice if need be, its
  /// versions and expansion board) and reads its configuration; INITIALISED and READY, or an ERROR
  /// and FAILED.
  Output connect({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_connect(d, m, w));

  /// Bytes read from the port, in the order they arrived.
  Output receive(List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (d, m, w) => using((a) => shimmer_host_core_logandstream_dock_receive(d, bytesIn(a, data), data.length, m, w)),
  );

  /// Call when [nextDeadline] is due: a reply not come in 500 ms ends its request.
  Output tick({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_tick(d, m, w));

  /// The port went: every request not yet ended ends unfinished; DISCONNECTED for good.
  Output linkLost(String reason, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (d, m, w) => using((a) => shimmer_host_core_logandstream_dock_link_lost(d, stringIn(a, reason), m, w)),
  );

  /// READ BAT VALUE, as the Java driver's readBattStatus: a BATTERY, then its result.
  Output readBattery({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_read_battery(d, m, w));

  /// READ CURR_LOCAL_TIME, as the Java driver's readCurrentTime: a REAL_TIME_CLOCK, then its result.
  Output readRealTimeClock({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_read_real_time_clock(d, m, w));

  /// Sets the device's clock to `wallMs` when the frame is sent (WRITE RTC_CFG_TIME).
  Output setRealTimeClock({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_set_real_time_clock(d, m, w));

  /// Reads the configuration again, as [connect] reads it, into [configuration].
  Output readConfiguration({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_read_configuration(d, m, w));

  /// Writes the device's whole configuration as the host built it ([editConfiguration]): the
  /// 128-byte chunks that differ from what it holds, then read back. Its result counts the chunks
  /// written and the bytes the device stored otherwise. Bytes of another length fail the protocol.
  /// From C ABI 31, while [clockWithConfiguration] is on, the device's clock is set to `wallMs`
  /// first, even when no chunk differs; if the device does not acknowledge it, no chunk is sent.
  Output writeConfiguration(List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (d, m, w) => using((a) => shimmer_host_core_logandstream_dock_write_configuration(d, bytesIn(a, data), data.length, m, w)),
  );

  /// Whether [writeConfiguration] sets the device's clock to the wall clock first (WRITE
  /// RTC_CFG_TIME, stamped when sent), as Consensys writes a docked device's configuration
  /// (BasicDock.CallableWriteConfig; C ABI 31). True unless turned off. Setting it sends nothing;
  /// a write takes it as it is when the write is called.
  bool get clockWithConfiguration => shimmer_host_core_logandstream_dock_clock_with_configuration(_handle) == 1;

  set clockWithConfiguration(bool on) =>
      check(shimmer_host_core_logandstream_dock_set_clock_with_configuration(_handle, on ? 1 : 0));

  /// Reads [length] bytes of the expansion board's memory from host [offset] (0 to 2031), in chunks
  /// of 128: an EXPANSION_BOARD_MEMORY, then its result. A range outside the memory fails the
  /// protocol.
  Output readExpansionBoardMemory(int offset, int length, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (d, m, w) => shimmer_host_core_logandstream_dock_read_expansion_board_memory(d, offset, length, m, w),
  );

  /// Writes bytes to the expansion board's memory at host [offset], in chunks of 128.
  Output writeExpansionBoardMemory(int offset, List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (d, m, w) => using(
      (a) => shimmer_host_core_logandstream_dock_write_expansion_board_memory(d, offset, bytesIn(a, data), data.length, m, w),
    ),
  );

  /// READ RADIO_BLUETOOTH BT_FW_VER, as the Java driver's readBtFwVersion: complete, the result's
  /// message is the module's own text (empty if the firmware has none).
  Output readBluetoothModuleVersion({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_read_bluetooth_module_version(d, m, w));

  /// Runs the factory self-test's [suite] (0 everything, 1 the LEDs, 2 the chips, 3 the LED states),
  /// as over Bluetooth: FACTORY_TESTING, then one FACTORY_TEST_RESULT with the report, then READY.
  /// Calls made meanwhile wait.
  Output startFactoryTest(int suite, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_start_factory_test(d, suite, m, w));

  /// READ RTC_CFG_TIME, as the Java driver's readRealWorldClockConfigTime: the time the device's
  /// clock was last set to, the result's message, and [clockSetTime] then (C ABI 21).
  Output readClockSetTime({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_read_clock_set_time(d, m, w));

  /// WRITE CARD_ID, as the Java driver's writeDaughterCardId: bytes into the expansion board's
  /// 16-byte identity page at [offset], then the page read back and the board it names taken into
  /// [deviceIdentity] (C ABI 21). A range outside the page fails the protocol.
  Output writeExpansionBoardId(int offset, List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (d, m, w) => using(
      (a) => shimmer_host_core_logandstream_dock_write_expansion_board_id(d, offset, bytesIn(a, data), data.length, m, w),
    ),
  );

  /// WRITE ENTER_BOOTLOADER, as the Java driver's writeJumpToBootloaderMode: a Shimmer3R reboots
  /// into its bootloader [seconds] from now, 0 cancelling one armed before (C ABI 21). A Shimmer3,
  /// and a Shimmer3R before LogAndStream v1.00.027, are not sent it: [DockOutcome.badCommand] at
  /// once.
  Output enterBootloader(int seconds, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_enter_bootloader(d, seconds, m, w));

  /// Programs the board's identity, its SR number (C ABI 24), as Consensys's factory build does
  /// (DockManager.writeExpansionBoardId): the whole 16-byte identity page at offset 0, written and
  /// read back as [writeExpansionBoardId] does, its result that request's. A page that reads back
  /// other than written ends [DockOutcome.malformedReply]; an ID of 0 or 255 is not sent,
  /// [DockOutcome.badArgument] at once. Throws [InvalidArgument] for a value that is not a byte.
  Output writeExpansionBoard(int boardId, int revision, int specialRevision, {int? monotonicMs, int? wallMs}) {
    checkBoardValues(boardId, revision, specialRevision);
    return _call(
      monotonicMs,
      wallMs,
      (d, m, w) => shimmer_host_core_logandstream_dock_write_expansion_board(d, boardId, revision, specialRevision, m, w),
    );
  }

  // The docked calibration (C ABI 48). While a unit is docked the card is the host's, so a
  // calibration written over Bluetooth stays in RAM and the unit sets a flag; undocking then writes
  // the image in RAM over the card's calibration file. Firmware without it answers each BAD_CMD:
  // [DockOutcome.badCommand], its message saying it is not supported, and the dock stays READY.

  /// READ CALIB_DUMP with length 0 (C ABI 48): a CALIBRATION_DUMP with the flags and the change
  /// count and no image ([Event.calibrationDump]), then its result, whose message says what the
  /// flag means.
  Output readCalibrationFlags({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_read_calibration_flags(d, m, w));

  /// Reads the calibration image in the unit's RAM, whole (C ABI 48): READ CALIB_DUMP in pages of
  /// 128 from offset 0, for as long as its first two bytes say; one CALIBRATION_DUMP with the image,
  /// then its result. If the change count moves between pages, a Bluetooth write landed between
  /// them: a DISCARDED, and the image is read again from offset 0; after three reads that each
  /// changed, [DockOutcome.changedDuringRead]. A length past [calibrationRamSize] ends
  /// [DockOutcome.malformedReply].
  Output readCalibrationDump({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_read_calibration_dump(d, m, w));

  /// WRITE CALIB_DUMP 0 (C ABI 48): clears the flag, so that at undock the unit loads the card's
  /// calibration file rather than writing its image in RAM over it. Clear it only once the file the
  /// unit should take is written: cleared before, a calibration written over Bluetooth while docked
  /// is given up.
  Output clearCalibrationFlag({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (d, m, w) => shimmer_host_core_logandstream_dock_clear_calibration_flag(d, m, w));

  // Queries

  /// DISCONNECTED, CONNECTING, READY, FAILED or FACTORY_TESTING.
  State get state {
    final code = shimmer_host_core_logandstream_dock_state(_handle);
    check(code);
    return State.fromCode(code) ?? (throw UnknownState(code));
  }

  /// When to call [tick] next, on the monotonic clock; null if nothing is pending.
  int? get nextDeadline {
    final d = shimmer_host_core_logandstream_dock_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  /// The MAC the device answered READ MAC with, 12 upper-case hex digits; null before.
  String? get macAddress => string(shimmer_host_core_logandstream_dock_mac_address(_handle));

  /// The time the device's clock was last set to, in milliseconds since 1970, as
  /// [readClockSetTime] last read it; null before.
  int? get clockSetTime {
    final ms = shimmer_host_core_logandstream_dock_clock_set_time(_handle);
    return ms.isNaN ? null : ms.toInt();
  }

  /// The configuration bytes the device holds, as last read; empty before.
  Uint8List get configuration => using((a) {
    final count = a<Uint32>();
    final bytes = shimmer_host_core_logandstream_dock_configuration(_handle, count);
    return bytesOf(bytes, count.value);
  });

  /// The device's hardware, firmware and expansion board; null before the configuration is read.
  DeviceIdentity? get deviceIdentity {
    final items = [
      for (var item = SHIMMER_DEVICE_HARDWARE_VERSION; item <= SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL; item++)
        shimmer_host_core_logandstream_dock_device(_handle, item),
    ];
    if (items.any((v) => v < 0)) return null;
    return DeviceIdentity(
      hardwareVersion: items[0],
      firmwareIdentifier: items[1],
      firmwareMajor: items[2],
      firmwareMinor: items[3],
      firmwareInternal: items[4],
      expansionBoardId: items[5],
      expansionBoardRevision: items[6],
      expansionBoardSpecial: items[7],
    );
  }

  /// The configuration the device holds, to edit as [LogAndStreamProtocol.editConfiguration] gives
  /// a Bluetooth device's; null before it is read. Write its bytes with [writeConfiguration].
  Configuration? editConfiguration() {
    final c = shimmer_host_core_logandstream_config_new_from_dock(_handle);
    return c == nullptr ? null : Configuration.fromHandle(c);
  }

  // The calibrations, their warnings and the bytes the firmware rewrites (C ABI 36)

  /// The device's calibrations, as [LogAndStreamProtocol.calibrations] gives a connection's: the
  /// configuration's calibration blocks (for the ranges in use) over each sensor's defaults, since
  /// the dock reads no calibration dump. Empty before the configuration is read; listed afresh each
  /// time.
  List<Calibration> get calibrations => using((a) {
    final count = a<Uint32>();
    return List.generate(shimmer_host_core_logandstream_dock_calibration_count(_handle), (i) {
      final sensorId = shimmer_host_core_logandstream_dock_calibration_sensor_id(_handle, i);
      final range = shimmer_host_core_logandstream_dock_calibration_range(_handle, i);
      final sensor = string(shimmer_host_core_logandstream_dock_calibration_sensor_key(_handle, i)) ?? '';
      final label = string(shimmer_host_core_logandstream_dock_calibration_range_label(_handle, i)) ?? '';
      final values = doublesOf(shimmer_host_core_logandstream_dock_calibration_values(_handle, i, count), count.value);
      return Calibration.fromC(sensorId, range, sensor, label, values);
    });
  });

  /// What to tell a person about those calibrations, as [LogAndStreamProtocol.calibrationWarnings]
  /// gives a connection's. Empty before the configuration is read; found afresh each time.
  List<CalibrationWarning> get calibrationWarnings => List.generate(
    shimmer_host_core_logandstream_dock_calibration_warning_count(_handle),
    (i) => CalibrationWarning(
      key: string(shimmer_host_core_logandstream_dock_calibration_warning_key(_handle, i)) ?? '',
      message: string(shimmer_host_core_logandstream_dock_calibration_warning(_handle, i)) ?? '',
    ),
  );

  /// The configuration bytes the firmware rewrites itself on a write, as
  /// [LogAndStreamProtocol.configRewrittenRanges] gives a connection's. Empty before the device's
  /// versions are read.
  List<RewrittenRange> get configRewrittenRanges => [
    for (var i = 0; i < shimmer_host_core_logandstream_dock_config_rewritten_range_count(_handle); i++)
      RewrittenRange(
        start: shimmer_host_core_logandstream_dock_config_rewritten_range_start(_handle, i),
        length: shimmer_host_core_logandstream_dock_config_rewritten_range_length(_handle, i),
        mask: shimmer_host_core_logandstream_dock_config_rewritten_range_mask(_handle, i),
      ),
  ];

  // The names, in the expansion board's memory

  /// Why this device's firmware has no name record; null if it has one (and before [connect]).
  String? get namesUnsupported => string(shimmer_host_core_logandstream_dock_names_unsupported(_handle));

  /// Reads a name record, the bytes an EXPANSION_BOARD_MEMORY at [nameRecordOffset] gave: true if
  /// the firmware takes it (it uses its stock names otherwise). The record is then [names], and why
  /// it is not valid [namesProblem].
  bool readNames(List<int> record) {
    final valid = using((a) => shimmer_host_core_logandstream_dock_read_names(_handle, bytesIn(a, record), record.length));
    check(valid);
    return valid == 1;
  }

  /// The record [readNames] last read: its names, as far as they could be read, and whether the
  /// firmware takes it; null before.
  NameRecord? get names {
    String? name(NameField f) => string(shimmer_host_core_logandstream_dock_names(_handle, f.index));
    final fields = [for (final f in NameField.values) name(f)];
    if (fields.contains(null)) return null;
    return NameRecord(
      Names(btClassic: fields[0]!, ble: fields[1]!, usbProduct: fields[2]!, usbManufacturer: fields[3]!),
      namesProblem == null,
    );
  }

  /// Why the record [readNames] last read is not valid; null if it is, or before one is read.
  String? get namesProblem => string(shimmer_host_core_logandstream_dock_names_problem(_handle));

  /// The platform that wrote the record [readNames] last read (C ABI 47), whether the record is
  /// valid or not; null before one is read.
  NamePlatform? get namesPlatform {
    final platform = shimmer_host_core_logandstream_dock_names_platform(_handle);
    return platform < 0 ? null : NamePlatform.values[platform];
  }

  /// The 80-byte record of these names for this device, to write at [nameRecordOffset] with
  /// [writeExpansionBoardMemory]; null before the device is identified, or for a name it would not
  /// take ([nameProblem] says why).
  Uint8List? buildNames(Names names) => using((a) {
    final count = a<Uint32>();
    final record = shimmer_host_core_logandstream_dock_build_names(
      _handle,
      stringIn(a, names.btClassic),
      stringIn(a, names.ble),
      stringIn(a, names.usbProduct),
      stringIn(a, names.usbManufacturer),
      count,
    );
    return record == nullptr ? null : bytesOf(record, count.value);
  });

  /// As [LogAndStreamProtocol.nameLimit], for the docked device.
  int nameLimit(NameField field) => shimmer_host_core_logandstream_dock_name_limit(_handle, field.index);

  /// As [LogAndStreamProtocol.nameProblem], for the docked device.
  String? nameProblem(NameField field, String text) =>
      using((a) => string(shimmer_host_core_logandstream_dock_name_problem(_handle, field.index, stringIn(a, text))));

  /// As [LogAndStreamProtocol.namePreview], with the MAC the device answered READ MAC with.
  String namePreview(NameField field, String text) =>
      using((a) => string(shimmer_host_core_logandstream_dock_name_preview(_handle, field.index, stringIn(a, text))) ?? '');

  /// As [LogAndStreamProtocol.stockName], for the docked device.
  String stockName(NameField field) => string(shimmer_host_core_logandstream_dock_stock_name(_handle, field.index)) ?? '';

  // Internals

  Output _call(int? monotonic, int? wall, int Function(Pointer<ShimmerLogAndStreamDock>, int, int) f) {
    check(f(_handle, monotonic ?? monotonicMs(), wall ?? wallMs()));
    return _drain();
  }

  /// Everything the last call produced: every write, then every event.
  Output _drain() => using((a) {
    final d = _handle;
    final count = a<Uint32>();
    final writes = <Uint8List>[];
    for (
      var w = shimmer_host_core_logandstream_dock_next_write(d, count);
      w != nullptr;
      w = shimmer_host_core_logandstream_dock_next_write(d, count)
    ) {
      writes.add(bytesOf(w, count.value));
    }
    final events = <Event>[];
    for (
      var kind = shimmer_host_core_logandstream_dock_next_event(d);
      kind != SHIMMER_EVENT_NONE;
      kind = shimmer_host_core_logandstream_dock_next_event(d)
    ) {
      events.add(_event(kind, count));
    }
    return Output(writes, events);
  });

  Event _event(int kind, Pointer<Uint32> count) {
    final d = _handle;
    final type = EventType.fromCode(kind) ?? (throw UnknownEvent(kind));
    if (type == EventType.stateChanged) {
      final code = shimmer_host_core_logandstream_dock_event_state(d);
      return Event(type, state: State.fromCode(code) ?? (throw UnknownState(code)));
    }
    final values = doublesOf(shimmer_host_core_logandstream_dock_event_values(d, count), count.value);
    final bytes = shimmer_host_core_logandstream_dock_event_bytes(d, count);
    return Event(
      type,
      message: string(shimmer_host_core_logandstream_dock_event_text(d)),
      values: values,
      packet: bytes == nullptr ? null : bytesOf(bytes, count.value),
    );
  }
}
