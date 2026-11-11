// The values the protocol, a configuration and an SD data file give: states, events, channels and
// what each event's values mean, as the C ABI (include/shimmer_logandstream.h) defines them.

import 'dart:typed_data';

import 'dock.dart' show DockResult;
import 'smart_dock.dart' show ActiveSlot, BaseResult, SlotAccess;
import 'verisense_session.dart'
    show VerisenseCause, VerisenseSession, VerisenseSessionRequest, VerisenseSessionResult, VerisenseSyncResult;

enum State {
  disconnected(0),
  connecting(1),
  ready(2),
  starting(3),
  streaming(4),
  stopping(5),
  failed(6),

  /// The data-rate test is running (`LogAndStreamProtocol.startDataRateTest`).
  testing(7),

  /// A configuration is being written and read back (`LogAndStreamProtocol.setSamplingRate`).
  configuring(8),

  /// The factory test is running (`LogAndStreamProtocol.startFactoryTest`).
  factoryTesting(9),

  /// An SD file is downloading (`LogAndStreamProtocol.sdDownload`).
  transferring(10);

  const State(this.code);
  final int code;

  static State? fromCode(int code) => code >= 0 && code < values.length ? values[code] : null;
}

enum EventType {
  /// The state changed; see [Event.state].
  stateChanged(1),

  /// The handshake finished: the device is configured and ready to stream; or an SD data file's
  /// header was read. The channels are known from now on. See [Event.message].
  initialised(2),

  /// One decoded data packet, or SD data file record; see [Event.values] and [Event.packet].
  sample(3),

  /// The protocol failed, for instance a command timed out; see [Event.message].
  error(4),

  /// Bytes were dropped, or something was ignored, for information; see [Event.message].
  discarded(5),

  /// The host reported that the link to the device was lost; see [Event.message] for why.
  linkLost(6),

  /// The data-rate test so far, every 250 ms while it measures; see [Event.dataRate].
  dataRateProgress(7),

  /// How the data-rate test ended; every test ends with exactly one. See [Event.dataRate].
  dataRateResult(8),

  /// How a configuration write ended; every write ends with exactly one. [Event.values]: complete
  /// (1 if every change was written, else 0) and the sampling rate afterwards (Hz).
  configurationResult(9),

  /// The battery, from every reply to GET_VBATT; see [Event.battery].
  battery(10),

  /// The device's status, from every reply to GET_STATUS and whenever the device pushes it; see
  /// [Event.status].
  status(11),

  /// The device's clock; see [Event.realTimeClockMs].
  realTimeClock(12),

  /// How a logging start or stop ended. [Event.values]: complete, and 1 for a start, 0 for a stop.
  loggingResult(13),

  /// How the factory test ended, with its report; see [Event.factoryTest].
  factoryTestResult(14),

  /// How a command with a result ended. [Event.values]: complete, and the command's opcode.
  commandResult(15),

  /// How an SD card call ended; see [Event.sd].
  sdResult(16),

  /// A download's next verified bytes: [Event.sdOffset] and [Event.packet].
  sdData(17),

  /// How a names read or write ended; see [Event.names].
  namesResult(18),

  /// Bytes the dock read from the expansion board's memory (C ABI 17); see [Event.memoryOffset] and
  /// [Event.packet].
  expansionBoardMemory(19),

  /// How a dock request ended (C ABI 17); see [Event.dock].
  dockResult(20),

  /// Which slots of a multi-slot base hold a Shimmer (C ABI 18), asked or sent unasked; see
  /// [Event.occupancy].
  occupancy(21),

  /// The slot a base routes to the Shimmer's UART, or none; see [Event.activeSlot].
  activeSlot(22),

  /// The base restarted, and sent its start banner.
  baseRestarted(23),

  /// How a base request ended; see [Event.base].
  baseResult(24),

  /// A [VerisenseSession]'s bootstrap read the production and operational configurations (C ABI
  /// 20): [VerisenseSession.production] and [VerisenseSession.operational] give them.
  verisenseReady(25),

  /// How a [VerisenseSession] request ended; see [Event.verisenseResult].
  verisenseResult(26),

  /// A Verisense stream payload, [Event.packet], to decode with a `VerisenseDataStream`.
  verisenseStream(27),

  /// A data response the transfer took: [Event.verisenseSyncIndex] and [Event.packet].
  verisenseSyncData(28),

  /// How the logged data's transfer ended; see [Event.verisenseSyncResult].
  verisenseSyncResult(29);

  const EventType(this.code);
  final int code;

  static EventType? fromCode(int code) => code >= 1 && code <= values.length ? values[code - 1] : null;
}

enum Format {
  /// Calibrated: the Java driver's CAL.
  calibrated,

  /// As the device sent it: the Java driver's UNCAL.
  raw,
}

/// One column of every sample: a channel in one format, with its units. Names and units are the
/// Java driver's, and the columns come in its order: each channel calibrated, then raw.
final class Channel {
  const Channel({required this.name, required this.format, required this.units});
  final String name;
  final Format format;
  final String units;

  @override
  bool operator ==(Object other) =>
      other is Channel && other.name == name && other.format == format && other.units == units;

  @override
  int get hashCode => Object.hash(name, format, units);

  @override
  String toString() => '$name (${format.name}, $units)';
}

/// A count from the C ABI's doubles; 0 for one that is not a whole number in range.
int _integer(double v) => v.isFinite ? v.truncate() : 0;

/// What the firmware's data-rate test measured, so far or in the end.
final class DataRate {
  DataRate._(List<double> v)
    : bytes = _integer(v[0]),
      elapsedMs = _integer(v[1]),
      kibPerSecond = v[2],
      packets = _integer(v[3]),
      missingPackets = _integer(v[4]),
      droppedBytes = _integer(v[5]),
      complete = v[6] != 0;

  /// Bytes received from the device's start ACK to the end of the test, whole packets or not.
  final int bytes;

  /// Over how long, on the monotonic clock.
  final int elapsedMs;

  /// Kibibytes per second (bytes / 1024 per second).
  final double kibPerSecond;

  /// Whole test packets among those bytes.
  final int packets;

  /// Packets missing between them, by their counters.
  final int missingPackets;

  /// Bytes not in a whole test packet.
  final int droppedBytes;

  /// In a result, whether the test measured for its whole duration and the device then stopped.
  /// Always false in progress.
  final bool complete;
}

/// The battery, as the Java driver's ShimmerBattStatusDetails reads GET_VBATT's reply.
final class Battery {
  Battery._(List<double> v) : volts = v[0], percent = v[1], chargerStatus = _integer(v[2]);

  final double volts;

  /// The charge in percent; -1 if the reading is not a battery's (above 4.5 V).
  final double percent;

  /// The charger's status byte: 0xC0 suspended, 0x40 fully charged, 0x80 charging, 0x00 bad
  /// battery.
  final int chargerStatus;
}

/// The device's status bytes, as the Java driver's parseStatusByte reads them.
final class DeviceStatus {
  DeviceStatus._(List<double> v)
    : docked = v[0] != 0,
      sensing = v[1] != 0,
      rtcSet = v[2] != 0,
      sdLogging = v[3] != 0,
      streaming = v[4] != 0,
      sdPresent = v[5] != 0,
      sdError = v[6] != 0,
      redLedOn = v[7] != 0,
      usbPluggedIn = v[8] < 0 ? null : v[8] != 0;

  final bool docked;
  final bool sensing;
  final bool rtcSet;
  final bool sdLogging;
  final bool streaming;
  final bool sdPresent;
  final bool sdError;
  final bool redLedOn;

  /// Null when the firmware does not say: only a Shimmer3R from LogAndStream v1.00.024 does.
  final bool? usbPluggedIn;
}

/// What the handshake read of the device: its hardware, firmware and expansion board.
final class DeviceIdentity {
  const DeviceIdentity({
    required this.hardwareVersion,
    required this.firmwareIdentifier,
    required this.firmwareMajor,
    required this.firmwareMinor,
    required this.firmwareInternal,
    required this.expansionBoardId,
    required this.expansionBoardRevision,
    required this.expansionBoardSpecial,
  });

  /// The Java driver's HW_ID: 3 Shimmer3, 10 Shimmer3R.
  final int hardwareVersion;

  /// The Java driver's FW_ID: 3 LogAndStream.
  final int firmwareIdentifier;
  final int firmwareMajor;
  final int firmwareMinor;
  final int firmwareInternal;

  /// The board's SR number, e.g. 48 for SR48-8-1.
  final int expansionBoardId;
  final int expansionBoardRevision;
  final int expansionBoardSpecial;

  @override
  String toString() =>
      'hardware $hardwareVersion, firmware $firmwareIdentifier '
      'v$firmwareMajor.${firmwareMinor.toString().padLeft(2, '0')}.'
      '${firmwareInternal.toString().padLeft(3, '0')}, '
      'expansion board SR$expansionBoardId-$expansionBoardRevision-$expansionBoardSpecial';
}

enum FactoryTestOutcome {
  /// The TEST END line came.
  complete,

  /// A NACK: the device is sensing.
  refused,

  /// No ACK within 2 s.
  unanswered,

  /// Not finished in time, or the protocol failed.
  incomplete,
  linkLost,
}

enum FactoryTestVerdict {
  /// The report has no Overall Result line (the LED suites print none).
  none,
  pass,
  fail,
}

/// How a factory test ended, with its report.
final class FactoryTestResult {
  FactoryTestResult._(List<double> v, this.report)
    : complete = v[0] != 0,
      outcome = FactoryTestOutcome.values.elementAtOrNull(_integer(v[1])) ?? FactoryTestOutcome.incomplete,
      suite = _integer(v[2]),
      verdict = FactoryTestVerdict.values.elementAtOrNull(_integer(v[3])) ?? FactoryTestVerdict.none,
      failureMask = _integer(v[4]);

  final bool complete;
  final FactoryTestOutcome outcome;
  final int suite;
  final FactoryTestVerdict verdict;

  /// The Overall Result line's mask: bit n-1 for test n. The firmware's own, passed on raw.
  final int failureMask;

  /// The report as far as it came.
  final String report;
}

/// An SD_RESULT's command.
enum SdCommand {
  freeSpace(0xC8),
  listDirectory(0xCC),
  fileInfo(0xC2),
  delete(0xCA),
  download(0xC4);

  const SdCommand(this.code);
  final int code;
}

/// A file or directory on the SD card, from a listing or a file's details.
final class SdEntry {
  SdEntry(this.name, List<double> v)
    : directory = v.isNotEmpty && v[0] != 0,
      nameTruncated = v.length > 1 && v[1] != 0,
      size = v.length > 2 ? _integer(v[2]) : 0,
      modifiedMs = v.length > 3 ? _integer(v[3]) : 0;

  /// Its name (a listing's) or path (a file's details').
  final String name;
  final bool directory;

  /// Its name was cut at 64 characters: it cannot be opened by it.
  final bool nameTruncated;

  /// Its size in bytes.
  final int size;

  /// When it was last written, ms since the Unix epoch (the card's FAT time read as UTC); 0 for
  /// none.
  final int modifiedMs;

  /// The four values, in the C ABI's order.
  List<double> get values => [directory ? 1 : 0, nameTruncated ? 1 : 0, size.toDouble(), modifiedMs.toDouble()];
}

/// How an SD card call ended.
final class SdResult {
  SdResult._(List<double> v, this.entries, this.message)
    : complete = v.isNotEmpty && v[0] != 0,
      commandCode = v.length > 1 ? _integer(v[1]) : 0,
      status = v.length > 2 && v[2] >= 0 ? _integer(v[2]) : null,
      figures = v.length > 3 ? v.sublist(3) : const [];

  final bool complete;
  final int commandCode;

  /// The device's status; null for none (refused before sending, unanswered, cut short).
  final int? status;

  /// The command's figures (see the C header).
  final List<double> figures;
  final List<SdEntry> entries;
  final String message;

  SdCommand? get command => SdCommand.values.where((c) => c.code == commandCode).firstOrNull;

  /// The values, in the C ABI's order.
  List<double> get values => [complete ? 1 : 0, commandCode.toDouble(), (status ?? -1).toDouble(), ...figures];
}

/// The device's four names (SHIMMER_NAME_*).
enum NameField { btClassic, ble, usbProduct, usbManufacturer }

/// The device's names: the Bluetooth Classic, BLE and USB product names, each a prefix the device
/// completes with its MAC's last four hex digits, and the USB manufacturer, as it is.
final class Names {
  const Names({required this.btClassic, required this.ble, required this.usbProduct, required this.usbManufacturer});

  final String btClassic;
  final String ble;
  final String usbProduct;
  final String usbManufacturer;

  String operator [](NameField field) => switch (field) {
    NameField.btClassic => btClassic,
    NameField.ble => ble,
    NameField.usbProduct => usbProduct,
    NameField.usbManufacturer => usbManufacturer,
  };
}

/// The record last read: its names, as far as they could be read, and whether the firmware takes
/// it.
final class NameRecord {
  const NameRecord(this.names, this.valid);
  final Names names;
  final bool valid;
}

/// How a names read or write ended.
final class NamesResult {
  NamesResult._(List<double> v, this.message)
    : complete = v.isNotEmpty && v[0] != 0,
      command = v.length > 1 ? _integer(v[1]) : 0,
      valid = v.length > 2 && v[2] >= 0 ? v[2] == 1 : null;

  final bool complete;

  /// 0x69 read, 0x67 write.
  final int command;

  /// Whether the record read is one the firmware takes; null if none was read.
  final bool? valid;
  final String message;
}

/// Where a calibration was read (SHIMMER_CALIBRATION_FROM_*).
enum CalibrationSource {
  none(0),
  sdHeader(1),
  configuration(3),
  dump(4);

  const CalibrationSource(this.code);
  final int code;
}

/// An offset (3), a sensitivity (3) and an alignment (9, by rows).
final class CalibrationValues {
  const CalibrationValues({required this.offset, required this.sensitivity, required this.alignment});

  CalibrationValues._(List<double> v)
    : offset = v.sublist(0, 3),
      sensitivity = v.sublist(3, 6),
      alignment = v.sublist(6, 15);

  final List<double> offset;
  final List<double> sensitivity;
  final List<double> alignment;

  List<double> get values => [...offset, ...sensitivity, ...alignment];
}

/// One of the device's inertial calibrations, at one range.
final class Calibration {
  /// From the C ABI's 33 values (see the header).
  Calibration.fromC(this.sensorId, this.range, this.sensor, this.rangeLabel, List<double> values)
    : inForce = CalibrationValues._(_padded(values).sublist(0, 15)),
      defaults = CalibrationValues._(_padded(values).sublist(15, 30)),
      own = _padded(values)[30] == 1,
      source =
          CalibrationSource.values.where((s) => s.code == _integer(_padded(values)[31])).firstOrNull ??
          CalibrationSource.none,
      calibratedAtMs = _padded(values)[32];

  static List<double> _padded(List<double> v) => v.length >= 33 ? v : [...v, ...List.filled(33 - v.length, 0.0)];

  /// The sensor ID and range, as `LogAndStreamProtocol.writeCalibration` takes them.
  final int sensorId;
  final int range;

  /// Its sensor, as a configuration names it ("gyro"), and its range's label ("+/- 250dps").
  final String sensor;
  final String rangeLabel;
  final CalibrationValues inForce;
  final CalibrationValues defaults;

  /// Whether all three parts in force are the device's own.
  final bool own;
  final CalibrationSource source;

  /// When it was calibrated, ms since the Unix epoch; 0 if undated.
  final double calibratedAtMs;
}

final class Event {
  Event(this.type, {this.state, this.message, this.values = const [], this.packet, this.sdEntries = const []});

  final EventType type;

  /// STATE_CHANGED's new state.
  final State? state;

  /// The event's text, where it has one.
  final String? message;

  /// A SAMPLE's values, one per channel, in the order of the channels; the other events' values as
  /// the C ABI gives them. Empty for an event that has none.
  final List<double> values;

  /// A SAMPLE's data packet as received, without its header and checksum, or its record as the
  /// SD data file holds it; an SD_DATA's bytes.
  final Uint8List? packet;

  /// An SD_RESULT's entries.
  final List<SdEntry> sdEntries;

  DataRate? get dataRate =>
      (type == EventType.dataRateProgress || type == EventType.dataRateResult) && values.length >= 7
      ? DataRate._(values)
      : null;

  Battery? get battery => type == EventType.battery && values.length >= 3 ? Battery._(values) : null;

  DeviceStatus? get status => type == EventType.status && values.length >= 9 ? DeviceStatus._(values) : null;

  FactoryTestResult? get factoryTest =>
      type == EventType.factoryTestResult && values.length >= 5 ? FactoryTestResult._(values, message ?? '') : null;

  SdResult? get sd =>
      type == EventType.sdResult && values.length >= 3 ? SdResult._(values, sdEntries, message ?? '') : null;

  NamesResult? get names =>
      type == EventType.namesResult && values.length >= 3 ? NamesResult._(values, message ?? '') : null;

  /// EXPANSION_BOARD_MEMORY's host offset, where its bytes ([packet]) were read from.
  int? get memoryOffset => type == EventType.expansionBoardMemory && values.isNotEmpty ? _integer(values.first) : null;

  /// DOCK_RESULT's; null for codes this binding does not know.
  DockResult? get dock => type == EventType.dockResult ? DockResult.fromValues(values, message ?? '') : null;

  /// OCCUPANCY's: whether each slot holds a Shimmer, slot 1 first.
  List<bool>? get occupancy => type == EventType.occupancy ? [for (final v in values) v != 0] : null;

  /// ACTIVE_SLOT's: the slot routed, or null for none (and for other events).
  ActiveSlot? get activeSlot {
    if (type != EventType.activeSlot || values.length < 2 || values[0] < 1) return null;
    final access = SlotAccess.fromCode(values[1].toInt());
    return access == null ? null : ActiveSlot(values[0].toInt(), access);
  }

  /// BASE_RESULT's; null for codes this binding does not know.
  BaseResult? get base => type == EventType.baseResult ? BaseResult.fromValues(values, message ?? '') : null;

  /// VERISENSE_RESULT's.
  VerisenseSessionResult? get verisenseResult {
    if (type != EventType.verisenseResult || values.length < 2) return null;
    final request = VerisenseSessionRequest.fromCode(values[0].toInt());
    return request == null ? null : VerisenseSessionResult(request, values[1] == 1, message ?? '');
  }

  /// VERISENSE_SYNC_RESULT's.
  VerisenseSyncResult? get verisenseSyncResult => type == EventType.verisenseSyncResult && values.length >= 2
      ? VerisenseSyncResult(values[0] == 1, _integer(values[1]), message ?? '')
      : null;

  /// VERISENSE_SYNC_DATA's: the data response's index (its payload is [packet]).
  int? get verisenseSyncIndex =>
      type == EventType.verisenseSyncData && values.isNotEmpty ? _integer(values.first) : null;

  /// A [VerisenseSession]'s ERROR's cause.
  VerisenseCause? get verisenseCause =>
      type == EventType.error && values.isNotEmpty ? VerisenseCause.fromCode(values.first.toInt()) : null;

  /// An SD_DATA's offset in the file.
  int? get sdOffset => type == EventType.sdData && values.isNotEmpty ? _integer(values.first) : null;

  /// The device's clock, in milliseconds since the Unix epoch, as the Java driver reads it.
  int? get realTimeClockMs => type == EventType.realTimeClock && values.isNotEmpty ? _integer(values.first) : null;

  @override
  String toString() =>
      'Event(${type.name}${state != null ? ', ${state!.name}' : ''}'
      '${message != null ? ', $message' : ''})';
}

/// What one call produced: the bytes to write to the device, one entry per write, and the events
/// to deliver, both in order.
final class Output {
  const Output(this.writes, this.events);
  final List<Uint8List> writes;
  final List<Event> events;

  bool get isEmpty => writes.isEmpty && events.isEmpty;
}

/// What a read by address read (C ABI 21): [LogAndStreamProtocol.memoryRead].
final class MemoryRead {
  const MemoryRead({required this.command, required this.offset, required this.bytes});

  /// GET_INFOMEM (0x8E) for the configuration memory, GET_DAUGHTER_CARD_MEM (0x69) for the
  /// expansion board's.
  final int command;

  /// The first byte's offset, as the call gave it.
  final int offset;

  final Uint8List bytes;
}
