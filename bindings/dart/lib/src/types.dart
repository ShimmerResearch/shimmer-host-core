// The values the protocol, a configuration and an SD data file give: states, events, channels and
// what each event's values mean, as the C ABI (include/shimmer_host_core.h) defines them.

import 'dart:typed_data';

import 'dock.dart' show DockResult;
import 'smart_dock.dart' show ActiveSlot, BaseResult, SlotAccess;
import 'span.dart' show NodeData, NodeStatus, RadioFrame, SpanProtocol, SpanResult, SpanSettings;
import 'verisense_session.dart'
    show
        VerisenseCalibrationRead,
        VerisenseCause,
        VerisenseDebugCommand,
        VerisenseDebugReply,
        VerisenseFactoryTestReport,
        VerisenseOperation,
        VerisenseOperationResult,
        VerisensePpgLedTestFailed,
        VerisensePpgLedTestFailure,
        VerisenseSession,
        VerisenseSessionRequest,
        VerisenseSessionResult,
        VerisenseSyncResult;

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

  /// The factory test's report as it comes (C ABI 27): [Event.message] is the next part the
  /// protocol collected; see [Event.factoryTestReportText].
  factoryTestReportText(42),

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
  verisenseSyncResult(29),

  /// How an event channel probe, opt-in or opt-out ended (C ABI 22); see [Event.eventStream].
  eventStreamResult(30),

  /// One record of the event channel: the inputs' state, a button or TTL edge, a heartbeat or a
  /// loss; see [Event.eventRecord].
  eventRecord(31),

  /// The event channel's status; see [Event.eventChannelStatus].
  eventChannelStatus(32),

  /// Whether the firmware records audio, as a probe found (C ABI 22); see [Event.audioSupport].
  audioSupport(33),

  /// The audio recorder's status; see [Event.audioStatus].
  audioStatus(34),

  /// The calibration blob a [VerisenseSession] read (C ABI 23); see [Event.verisenseCalibration].
  verisenseCalibration(35),

  /// The PPG LED test did not pass, and why; see [Event.verisensePpgLedTestFailed].
  verisensePpgLedTestFailed(36),

  /// An answered debug command's reply; see [Event.verisenseDebugReply].
  verisenseDebugReply(37),

  /// The payload CRC check's bank indexes that fail; see [Event.verisensePayloadCrcErrors].
  verisensePayloadCrcErrors(38),

  /// The factory test report's next part, as it came; see [Event.verisenseFactoryTestReportText].
  verisenseFactoryTestReportText(39),

  /// The factory test report's end, the whole report; see [Event.verisenseFactoryTestReport].
  verisenseFactoryTestReport(40),

  /// How a [VerisenseSession] operation ended; see [Event.verisenseOperationResult].
  verisenseOperationResult(41),

  /// A Span's radio settings, as it read them (C ABI 41); see [Event.spanSettings].
  spanSettings(43),

  /// A Span's spectrum scan; see [Event.spectrum].
  spectrum(44),

  /// A node's reading; see [Event.nodeData] and [Event.frame].
  nodeData(45),

  /// A node's status; see [Event.nodeStatus] and [Event.frame].
  nodeStatus(46),

  /// Any other radio frame addressed to the Span; see [Event.frame].
  radioFrame(47),

  /// The Span restarted, and said so.
  powerOnReset(48),

  /// How a [SpanProtocol] request ended; see [Event.span].
  spanResult(49);

  const EventType(this.code);
  final int code;

  static final Map<int, EventType> _byCode = {for (final t in values) t.code: t};

  /// The event type with this code: by its code, not its place in the declaration, which is not the
  /// code order (the factory test's report text is declared before the codes it follows).
  static EventType? fromCode(int code) => _byCode[code];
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
      usbPluggedIn = v[8] < 0 ? null : v[8] != 0,
      audioRecording = v.length > 9 && v[9] >= 0 ? v[9] != 0 : null,
      audioFault = v.length > 10 && v[10] >= 0 ? v[10] != 0 : null;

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

  /// Whether the device is recording audio (C ABI 22); null when the firmware does not send the
  /// status byte that holds it, as [usbPluggedIn]. Firmware that does not record audio sends false,
  /// so false is the device's word only where `LogAndStreamProtocol.audio` is true.
  final bool? audioRecording;

  /// Whether the audio recorder has had a fault (C ABI 22); null as [audioRecording]. It stays set
  /// after logging stops, until the next session starts.
  final bool? audioFault;
}

/// How an event channel probe, opt-in or opt-out ended (C ABI 22): an EVENT_STREAM_RESULT.
final class EventStreamResult {
  EventStreamResult._(List<double> v, this.message) : complete = v[0] != 0, enabled = v[1] != 0;

  /// The device acknowledged it. Not complete for a NACK (the firmware has no event channel), for
  /// firmware that is not sent it, and where the link was lost or the protocol failed first.
  final bool complete;

  /// What was asked: true for an opt-in, false for an opt-out or the probe.
  final bool enabled;
  final String message;
}

/// One record of the event channel (C ABI 22): an EVENT_RECORD.
final class EventRecord {
  EventRecord._(List<double> v, this.message)
    : kind = _integer(v[0]),
      flags = _integer(v[1]),
      seq = _integer(v[2]),
      ticks = _integer(v[3]),
      channel = _integer(v[4]),
      state = _integer(v[5]),
      dropped = _integer(v[6]);

  /// 1 an edge, 2 the inputs' state, 3 a heartbeat, 4 edges lost.
  final int kind;

  /// Bit 0 a time latched by hardware, bit 1 an edge put back by the debounce, bit 2 read late,
  /// bit 7 the last record of a file.
  final int flags;

  /// The link's own sequence number, from 0 at the opt-in: a gap is records the link lost.
  final int seq;

  /// Its time on the device's clock, 32768 ticks a second. A record can come after packets sampled
  /// later than its edge: order by this.
  final int ticks;

  /// 0 the button, 1 the TTL input, 255 none.
  final int channel;

  /// Every input's state after it: bit 0 the button held, bit 1 the TTL input high.
  final int state;

  /// The edges dropped since the opt-in.
  final int dropped;

  /// What it is, in the library's words ("Button pressed", "TTL low", "Initial state").
  final String message;
}

/// The event channel's status (C ABI 22): an EVENT_CHANNEL_STATUS.
final class EventChannelStatus {
  EventChannelStatus._(List<double> v, this.message)
    : inputsEnabled = _integer(v[0]),
      streaming = v[1] != 0,
      fileOpen = v[2] != 0,
      fileError = v[3] != 0,
      ttlArmed = v[4] != 0,
      ttlThrottled = v[5] != 0,
      state = _integer(v[6]),
      nextSeq = _integer(v[7]),
      sessionDropped = _integer(v[8]),
      linkLost = _integer(v[9]);

  /// The inputs the configuration enables: bit 0 the button, bit 1 the TTL input.
  final int inputsEnabled;

  /// The records are being sent to this link.
  final bool streaming;

  /// An event file is open.
  final bool fileOpen;

  /// The event file was stopped by an error.
  final bool fileError;

  /// The TTL input is armed.
  final bool ttlArmed;

  /// The TTL input was switched off after a flood.
  final bool ttlThrottled;

  /// Each input's state now: bit 0 the button held, bit 1 the TTL input high.
  final int state;

  /// The link's next sequence number.
  final int nextSeq;

  /// The edges dropped this session.
  final int sessionDropped;

  /// The records the link lost.
  final int linkLost;

  /// The status in the library's words.
  final String message;
}

/// Whether the firmware records audio, as a probe found (C ABI 22): an AUDIO_SUPPORT.
final class AudioSupport {
  AudioSupport._(List<double> v, this.message) : supported = v[0] < 0 ? null : v[0] != 0;

  /// Null if the probe could not finish: the link was lost, or the protocol failed.
  final bool? supported;
  final String message;
}

/// The audio recorder's status (C ABI 22): an AUDIO_STATUS.
final class AudioStatus {
  AudioStatus._(List<double> v, this.message)
    : version = _integer(v[0]),
      mode = _integer(v[1]),
      state = _integer(v[2]),
      fault = _integer(v[3]),
      seconds = _integer(v[4]),
      silenceSamples = _integer(v[5]),
      escapeDrains = _integer(v[6]),
      writeErrors = _integer(v[7]),
      adfErrors = _integer(v[8]),
      adfSaturation = _integer(v[9]),
      fingerprintChunks = _integer(v[10]),
      fingerprintChunksSkipped = _integer(v[11]);

  /// The payload's version (1).
  final int version;

  /// The mode configured: 0 off, 1 the fingerprint, 2 the fingerprint and raw audio, 3 raw audio.
  final int mode;

  /// 0 off, 1 starting, 2 recording, 3 stopped, 4 stopped by a fault.
  final int state;

  /// The session's first fault: 0 none, 1 a file could not be made, 2 the microphone would not
  /// start, 3 a write failed, 4 the card fell behind and silence was written, 5 the fingerprint fell
  /// behind and skipped chunks.
  final int fault;

  /// The seconds recorded.
  final int seconds;

  /// The samples written as silence.
  final int silenceSamples;
  final int escapeDrains;
  final int writeErrors;

  /// The ADF errors, and those of them that were saturation.
  final int adfErrors;
  final int adfSaturation;

  /// The fingerprint chunks, and those skipped.
  final int fingerprintChunks;
  final int fingerprintChunksSkipped;

  /// The status in the library's words.
  final String message;
}

/// Configuration byte 232's button modes, its bits 0-2, as its `button_mode` setting takes them
/// (C ABI 23, SHIMMER_BUTTON_MODE_*). `Configuration.splitButtonMode` reads one as its two settings,
/// and `Configuration.joinButtonMode` makes one from them.
abstract final class ButtonMode {
  /// As before: Start Logging On Button Press (byte 217 bit 5) decides.
  static const legacy = 0;
  static const disabled = 1;

  /// A press starts and stops logging.
  static const singlePress = 2;

  /// A double press starts and stops logging.
  static const doublePress = 3;

  /// A double press starts and stops logging, and every press and release is recorded.
  static const doubleRecorded = 4;

  /// Every press and release is recorded, logging untouched.
  static const recorded = 5;
}

/// What a press of the button does to logging, the second of the button mode's two settings (C ABI
/// 23, SHIMMER_BUTTON_LOGGING_*).
enum ButtonLogging {
  /// Start Logging On Button Press (byte 217 bit 5) decides: mode 0.
  asBefore(0),

  /// A press never starts or stops logging: modes 1 and 5.
  none(1),

  /// A press starts and stops logging: mode 2.
  singlePress(2),

  /// A double press starts and stops logging: modes 3 and 4.
  doublePress(3);

  const ButtonLogging(this.code);
  final int code;

  static ButtonLogging? fromCode(int code) => values.where((l) => l.code == code).firstOrNull;
}

/// The button mode as the two settings it holds (C ABI 23), which a host can show apart: whether
/// every press and release is recorded (an enable of its own, beside the sensors), and what a press
/// does to logging. Presses are recorded only with no press or a double press.
final class ButtonModeParts {
  const ButtonModeParts(this.recordsPresses, this.logging);
  final bool recordsPresses;
  final ButtonLogging logging;

  @override
  bool operator ==(Object other) =>
      other is ButtonModeParts && other.recordsPresses == recordsPresses && other.logging == logging;

  @override
  int get hashCode => Object.hash(recordsPresses, logging);

  @override
  String toString() => 'ButtonModeParts(recordsPresses: $recordsPresses, logging: ${logging.name})';
}

/// A choice of what a press does to logging, as a setting offers it
/// (`Configuration.buttonLoggingOptions`).
final class ButtonLoggingOption {
  const ButtonLoggingOption(this.logging, this.label);
  final ButtonLogging logging;
  final String label;
}

/// A board a host offers when it programs a sensor's SR number, its identity (C ABI 24; `srBoards`):
/// [LogAndStreamProtocol.writeExpansionBoard] and [DockProtocol.writeExpansionBoard] program one.
final class SrBoard {
  const SrBoard(this.id, this.name, this.label);

  /// The SR number, e.g. 47.
  final int id;

  /// "ECG/EMG/Resp" (the Java driver's ShimmerVerDetails.mMapOfShimmerHardware).
  final String name;

  /// "ECG/EMG/Resp (SR47)", as Consensys lists the boards.
  final String label;

  @override
  bool operator ==(Object other) => other is SrBoard && other.id == id && other.name == name && other.label == label;

  @override
  int get hashCode => Object.hash(id, name, label);

  @override
  String toString() => label;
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

  /// It cannot be opened by its name: the card cut it at 64 characters, or it is a name no file on
  /// a host can have (`..`, a `/`, a `\` or a `:` in it, and the like), which only a device that
  /// is not what it says sends.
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

/// What to tell a person about the device's calibrations (C ABI 30;
/// `LogAndStreamProtocol.calibrationWarnings`, `SdDataFile.calibrationWarnings`). Today there is one,
/// `stale_ln_accel_default`: a Shimmer3 whose own low-noise accel calibration is the pre-2025 default
/// record (offset 2253 and sensitivity 92 on every axis, with the Kionix alignment), which reads about
/// 17 % high, as the Java driver warns of it. The record stays in force, so decoded values are
/// unchanged: show the warning once a connection, and have the user recalibrate.
final class CalibrationWarning {
  const CalibrationWarning({required this.key, required this.message});

  /// Stable, for a host to tell the warnings apart: `stale_ln_accel_default`.
  final String key;

  /// What to tell a person.
  final String message;
}

/// Where a stream's RealTime values come from ([Timeline.source]). The last clock read before the
/// stream (`LogAndStreamProtocol.readRealTimeClock`) anchors it.
enum TimelineSource {
  /// The first packet's arrival on the host's clock, as System_Timestamp_Plot: no clock read since
  /// the clock was last set, or a status saying the clock was never set.
  host(1),

  /// A Shimmer3: the clock is the packet counter plus an offset the firmware never sends over
  /// Bluetooth, so the offset is taken from the clock read's midpoint against the arrival of the
  /// packet with the least delay in the stream's first 500 ms, its samples held until then.
  estimated(2),

  /// A Shimmer3R: the packet timestamp is the low 24 bits of the clock the read gave.
  exact(3);

  const TimelineSource(this.code);
  final int code;
}

/// How a stream's RealTime values were placed (C ABI 32; `LogAndStreamProtocol.timeline`), as
/// log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute timeline.
/// Samples are spaced by the device's counter whatever the source.
final class Timeline {
  const Timeline({
    required this.source,
    required this.firstSampleMs,
    required this.uncertaintyMs,
    required this.recoveredWraps,
    required this.wrapMarginMs,
    required this.skewMs,
  });

  /// From the C ABI's 6 values, in its order; null when the source is 0 (not placed yet).
  static Timeline? fromC(List<double> v) {
    if (v.length < 6) return null;
    final source = TimelineSource.values.where((s) => s.code == _integer(v[0])).firstOrNull;
    if (source == null) return null;
    return Timeline(
      source: source,
      firstSampleMs: v[1],
      uncertaintyMs: v[2],
      recoveredWraps: _integer(v[3]),
      wrapMarginMs: v[4],
      skewMs: v[5],
    );
  }

  final TimelineSource source;

  /// The stream's first sample, in milliseconds since the Unix epoch on the device's clock.
  final double firstSampleMs;

  /// How far that may be off, in milliseconds: 0 exact, half the clock read's round trip estimated,
  /// NaN on the host's clock.
  final double uncertaintyMs;

  /// The counter's wraps that a gap in the stream hid and the host's clock showed, added back.
  final int recoveredWraps;

  /// Exact only: how much further the host's estimate of the first sample could have been off before
  /// another wrap's value would have been nearer, in milliseconds; NaN otherwise.
  final double wrapMarginMs;

  /// The device's clock minus the host's, in milliseconds, from the clock read that anchored the
  /// stream: the value read against the host's clock at the read's midpoint, give or take half its
  /// round trip. Above 0 when the device is ahead; NaN on the host's clock (C ABI 37).
  final double skewMs;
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

  /// FACTORY_TEST_REPORT_TEXT's (C ABI 27): the report's next part, the TEST START line whole, then
  /// the text as it arrives, without bytes that are not text. Joined in order, the parts are the
  /// [EventType.factoryTestResult]'s report, which follows them.
  String? get factoryTestReportText => type == EventType.factoryTestReportText ? message ?? '' : null;

  SdResult? get sd =>
      type == EventType.sdResult && values.length >= 3 ? SdResult._(values, sdEntries, message ?? '') : null;

  NamesResult? get names =>
      type == EventType.namesResult && values.length >= 3 ? NamesResult._(values, message ?? '') : null;

  /// EVENT_STREAM_RESULT's.
  EventStreamResult? get eventStream =>
      type == EventType.eventStreamResult && values.length >= 2 ? EventStreamResult._(values, message ?? '') : null;

  /// EVENT_RECORD's.
  EventRecord? get eventRecord =>
      type == EventType.eventRecord && values.length >= 7 ? EventRecord._(values, message ?? '') : null;

  /// EVENT_CHANNEL_STATUS's.
  EventChannelStatus? get eventChannelStatus =>
      type == EventType.eventChannelStatus && values.length >= 10 ? EventChannelStatus._(values, message ?? '') : null;

  /// AUDIO_SUPPORT's.
  AudioSupport? get audioSupport =>
      type == EventType.audioSupport && values.isNotEmpty ? AudioSupport._(values, message ?? '') : null;

  /// AUDIO_STATUS's.
  AudioStatus? get audioStatus =>
      type == EventType.audioStatus && values.length >= 12 ? AudioStatus._(values, message ?? '') : null;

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

  /// VERISENSE_CALIBRATION's (C ABI 23): the blob's blocks and bytes.
  VerisenseCalibrationRead? get verisenseCalibration => type == EventType.verisenseCalibration && values.isNotEmpty
      ? VerisenseCalibrationRead(values[0] < 0 ? null : _integer(values[0]), packet ?? Uint8List(0))
      : null;

  /// VERISENSE_PPG_LED_TEST_FAILED's (C ABI 23).
  VerisensePpgLedTestFailed? get verisensePpgLedTestFailed {
    if (type != EventType.verisensePpgLedTestFailed || values.length < 2) return null;
    final failure = VerisensePpgLedTestFailure.fromCode(values[0].toInt());
    return failure == null ? null : VerisensePpgLedTestFailed(failure, values[1] < 0 ? null : values[1] != 0);
  }

  /// VERISENSE_DEBUG_REPLY's (C ABI 23): the command and its reply's payload.
  VerisenseDebugReply? get verisenseDebugReply {
    if (type != EventType.verisenseDebugReply || values.isEmpty) return null;
    final command = VerisenseDebugCommand.fromCode(values[0].toInt());
    return command == null ? null : VerisenseDebugReply(command, packet ?? Uint8List(0));
  }

  /// VERISENSE_PAYLOAD_CRC_ERRORS's (C ABI 23): the bank indexes whose payload fails its CRC, none if
  /// every one passes; at most `VerisenseSession.payloadCrcCheckMost`, so a full list may leave some
  /// out.
  List<int>? get verisensePayloadCrcErrors =>
      type == EventType.verisensePayloadCrcErrors ? [for (final v in values) _integer(v)] : null;

  /// VERISENSE_FACTORY_TEST_REPORT_TEXT's (C ABI 23): the report's next part, each byte the device
  /// sent a character (its degree sign 0xB0 included), control bytes but TAB, CR and LF left out.
  String? get verisenseFactoryTestReportText => type == EventType.verisenseFactoryTestReportText ? message ?? '' : null;

  /// VERISENSE_FACTORY_TEST_REPORT's (C ABI 23): the outcome and the whole report.
  VerisenseFactoryTestReport? get verisenseFactoryTestReport =>
      type == EventType.verisenseFactoryTestReport && values.isNotEmpty
      ? VerisenseFactoryTestReport(
          FactoryTestOutcome.values.elementAtOrNull(_integer(values[0])) ?? FactoryTestOutcome.incomplete,
          message ?? '',
        )
      : null;

  /// VERISENSE_OPERATION_RESULT's (C ABI 23).
  VerisenseOperationResult? get verisenseOperationResult {
    if (type != EventType.verisenseOperationResult || values.length < 3) return null;
    final operation = VerisenseOperation.fromCode(values[0].toInt());
    if (operation == null) return null;
    final command = values[2] < 0 ? null : VerisenseDebugCommand.fromCode(values[2].toInt());
    return VerisenseOperationResult(operation, command, values[1] == 1, message ?? '');
  }

  /// SPAN_SETTINGS's (C ABI 41).
  SpanSettings? get spanSettings => type == EventType.spanSettings ? SpanSettings.fromValues(values) : null;

  /// SPECTRUM's: one point a MHz from 2400 MHz, in dBm, null where the Span measured none.
  List<double?>? get spectrum => type == EventType.spectrum ? [for (final v in values) v.isNaN ? null : v] : null;

  /// The radio frame of a NODE_DATA, NODE_STATUS or RADIO_FRAME, as the Span received it.
  RadioFrame? get frame => type == EventType.nodeData || type == EventType.nodeStatus || type == EventType.radioFrame
      ? RadioFrame.fromValues(values, packet)
      : null;

  /// NODE_DATA's reading.
  NodeData? get nodeData => type == EventType.nodeData ? NodeData.fromValues(values) : null;

  /// NODE_STATUS's status.
  NodeStatus? get nodeStatus => type == EventType.nodeStatus ? NodeStatus.fromValues(values) : null;

  /// SPAN_RESULT's; null for codes this binding does not know.
  SpanResult? get span => type == EventType.spanResult ? SpanResult.fromValues(values, message ?? '') : null;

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

/// A run of configuration bytes the firmware rewrites itself on a write (C ABI 34):
/// [LogAndStreamProtocol.configRewrittenRanges]. A read-back that differs from what was written only
/// there is no fault.
final class RewrittenRange {
  const RewrittenRange({required this.start, required this.length, required this.mask});

  /// The first byte's offset in the configuration.
  final int start;
  final int length;

  /// The bits of each byte that are the firmware's: 0xFF the whole byte.
  final int mask;
}

/// One ExG mode a device has (C ABI 34): [Configuration.exgModes].
final class ExgMode {
  const ExgMode({required this.label, required this.sensor});

  /// What a picker shows.
  final String label;

  /// The sensor key that turns the mode on.
  final String sensor;
}

/// One enabled sensor's own rate against the sampling rate (C ABI 34): [Configuration.rateRows].
final class RateRow {
  const RateRow({required this.sensor, required this.hz, required this.covers});

  final String sensor;
  final double hz;

  /// The sensor takes a sample at least as often as the stream's.
  final bool covers;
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
