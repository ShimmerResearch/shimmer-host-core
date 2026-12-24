// The values every protocol gives: states, events, the battery, and a factory test's outcome, as
// the C ABI (include/shimmer_host_core.h) defines them. Each family's own values are in its
// folder, and its library adds Event's accessors for them. An SD card entry is here too, as an
// event carries an SD_RESULT's entries itself.

import 'dart:typed_data';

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

  /// The data-rate test so far, every 250 ms while it measures; see `Event.dataRate`.
  dataRateProgress(7),

  /// How the data-rate test ended; every test ends with exactly one. See `Event.dataRate`.
  dataRateResult(8),

  /// How a configuration write ended; every write ends with exactly one. [Event.values]: complete
  /// (1 if every change was written, else 0) and the sampling rate afterwards (Hz).
  configurationResult(9),

  /// The battery, from every reply to GET_VBATT; see [Event.battery].
  battery(10),

  /// The device's status, from every reply to GET_STATUS and whenever the device pushes it; see
  /// `Event.status`.
  status(11),

  /// The device's clock; see [Event.realTimeClockMs].
  realTimeClock(12),

  /// How a logging start or stop ended. [Event.values]: complete, and 1 for a start, 0 for a stop.
  loggingResult(13),

  /// How the factory test ended, with its report; see `Event.factoryTest`.
  factoryTestResult(14),

  /// The factory test's report as it comes (C ABI 27): [Event.message] is the next part the
  /// protocol collected; see `Event.factoryTestReportText`.
  factoryTestReportText(42),

  /// How a command with a result ended. [Event.values]: complete, and the command's opcode.
  commandResult(15),

  /// How an SD card call ended; see `Event.sd`.
  sdResult(16),

  /// A download's next verified bytes: `Event.sdOffset` and [Event.packet].
  sdData(17),

  /// How a names read or write ended; see `Event.names`.
  namesResult(18),

  /// Bytes the dock read from the expansion board's memory (C ABI 17); see `Event.memoryOffset` and
  /// [Event.packet].
  expansionBoardMemory(19),

  /// How a dock request ended (C ABI 17); see `Event.dock`.
  dockResult(20),

  /// Which slots of a multi-slot base hold a Shimmer (C ABI 18), asked or sent unasked; see
  /// `Event.occupancy`.
  occupancy(21),

  /// The slot a base routes to the Shimmer's UART, or none; see `Event.activeSlot`.
  activeSlot(22),

  /// The base restarted, and sent its start banner.
  smartDockRestarted(23),

  /// How a base request ended; see `Event.smartDock`.
  smartDockResult(24),

  /// A `VerisenseSession`'s bootstrap read the production and operational configurations (C ABI
  /// 20): `VerisenseSession.production` and `VerisenseSession.operational` give them.
  verisenseReady(25),

  /// How a `VerisenseSession` request ended; see `Event.verisenseResult`.
  verisenseResult(26),

  /// A Verisense stream payload, [Event.packet], to decode with a `VerisenseDataStream`.
  verisenseStream(27),

  /// A data response the transfer took: `Event.verisenseSyncIndex` and [Event.packet].
  verisenseSyncData(28),

  /// How the logged data's transfer ended; see `Event.verisenseSyncResult`.
  verisenseSyncResult(29),

  /// How an event channel probe, opt-in or opt-out ended (C ABI 22); see `Event.eventStream`.
  eventStreamResult(30),

  /// One record of the event channel: the inputs' state, a button or TTL edge, a heartbeat or a
  /// loss; see `Event.eventRecord`.
  eventRecord(31),

  /// The event channel's status; see `Event.eventChannelStatus`.
  eventChannelStatus(32),

  /// Whether the firmware records audio, as a probe found (C ABI 22); see `Event.audioSupport`.
  audioSupport(33),

  /// The audio recorder's status; see `Event.audioStatus`.
  audioStatus(34),

  /// The calibration blob a `VerisenseSession` read (C ABI 23); see `Event.verisenseCalibration`.
  verisenseCalibration(35),

  /// The PPG LED test did not pass, and why; see `Event.verisensePpgLedTestFailed`.
  verisensePpgLedTestFailed(36),

  /// An answered debug command's reply; see `Event.verisenseDebugReply`.
  verisenseDebugReply(37),

  /// The payload CRC check's bank indexes that fail; see `Event.verisensePayloadCrcErrors`.
  verisensePayloadCrcErrors(38),

  /// The factory test report's next part, as it came; see `Event.verisenseFactoryTestReportText`.
  verisenseFactoryTestReportText(39),

  /// The factory test report's end, the whole report; see `Event.verisenseFactoryTestReport`.
  verisenseFactoryTestReport(40),

  /// How a `VerisenseSession` operation ended; see `Event.verisenseOperationResult`.
  verisenseOperationResult(41),

  /// A Span's radio settings, as it read them (C ABI 41); see `Event.spanSettings`.
  spanSettings(43),

  /// A Span's spectrum scan; see `Event.spectrum`.
  spectrum(44),

  /// A node's reading; see `Event.nodeData` and `Event.frame`.
  nodeData(45),

  /// A node's status; see `Event.nodeStatus` and `Event.frame`.
  nodeStatus(46),

  /// Any other radio frame addressed to the Span; see `Event.frame`.
  radioFrame(47),

  /// The Span restarted, and said so.
  powerOnReset(48),

  /// How a `SpanProtocol` request ended; see `Event.span`.
  spanResult(49),

  /// How a `VerisenseSession` query ended (C ABI 51); see `Event.verisenseQueryResult`.
  verisenseQueryResult(62),

  /// What a throughput test measured (C ABI 53); see `Event.verisenseThroughput`.
  verisenseThroughput(63),

  /// The algorithm hub took a page of its firmware (C ABI 53); see `Event.verisenseHubFirmwareProgress`.
  verisenseHubFirmwareProgress(64),

  /// The firmware the algorithm hub now runs (C ABI 53); see `Event.verisenseHubFirmwareVersion`.
  verisenseHubFirmwareVersion(65);

  const EventType(this.code);
  final int code;

  static final Map<int, EventType> _byCode = {for (final t in values) t.code: t};

  /// The event type with this code: by its code, not its place in the declaration, which is not the
  /// code order (the factory test's report text is declared before the codes it follows).
  static EventType? fromCode(int code) => _byCode[code];
}

/// A count from the C ABI's doubles; 0 for one that is not a whole number in range.
int _integer(double v) => v.isFinite ? v.truncate() : 0;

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

/// A file or directory on a LogAndStream device's SD card, from a listing or a file's details
/// (`SdResult.entries`, [Event.sdEntries]).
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

/// What a protocol gave: its type, and its values, text and bytes. Each family's library adds the
/// accessors that read its own events' values (`LogAndStreamEvent`, `VerisenseEvent`,
/// `NeuroLynqEvent`, `SmartDockEvent`), so they are there once that library is imported.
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

  Battery? get battery => type == EventType.battery && values.length >= 3 ? Battery._(values) : null;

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
