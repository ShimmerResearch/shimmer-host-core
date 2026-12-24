// A Verisense on one link, and its firmware update (C ABI 20): the session the core runs (its
// bootstrap, streaming, the operational configuration's write and the logged data's transfer, and
// from C ABI 23 its operations: the calibration blob, the PPG LED test, the debug commands and the
// factory test report, from C ABI 51 its queries: the device's status, its clock and its BLE link's
// parameters, and from C ABI 53 its operations for production and service), the retries of a
// connection, Nordic's Secure DFU against its bootloader, and the attempts at it.

import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart';
import '../errors.dart';
import '../fields.dart';
import '../native.dart';
import '../types.dart';
import 'verisense.dart' show verisenseRecordOf;

/// What a [VerisenseSession] request was, in a VERISENSE_RESULT (SHIMMER_VERISENSE_SESSION_*).
enum VerisenseSessionRequest {
  startStreaming(SHIMMER_VERISENSE_SESSION_START_STREAMING),
  stopStreaming(SHIMMER_VERISENSE_SESSION_STOP_STREAMING),
  writeOperationalConfig(SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG);

  const VerisenseSessionRequest(this.code);
  final int code;

  static VerisenseSessionRequest? fromCode(int code) => values.where((r) => r.code == code).firstOrNull;
}

/// Why a [VerisenseSession] failed: its ERROR's value (SHIMMER_VERISENSE_CAUSE_*), and what a
/// [VerisenseConnectRetry] weighs.
enum VerisenseCause {
  /// A reply did not come in its time.
  timeout(SHIMMER_VERISENSE_CAUSE_TIMEOUT),
  linkLost(SHIMMER_VERISENSE_CAUSE_LINK_LOST),

  /// A reply of another property than the request's.
  unexpectedReply(SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY),

  /// An answer the session cannot go on from.
  refused(SHIMMER_VERISENSE_CAUSE_REFUSED);

  const VerisenseCause(this.code);
  final int code;

  static VerisenseCause? fromCode(int code) => values.where((c) => c.code == code).firstOrNull;
}

/// A [VerisenseSession] operation (C ABI 23), in a VERISENSE_OPERATION_RESULT
/// (SHIMMER_VERISENSE_OPERATION_*), with its name in the library's words.
enum VerisenseOperation {
  readCalibration(SHIMMER_VERISENSE_OPERATION_READ_CALIBRATION, 'read_calibration'),
  writeCalibration(SHIMMER_VERISENSE_OPERATION_WRITE_CALIBRATION, 'write_calibration'),
  startPpgLedTest(SHIMMER_VERISENSE_OPERATION_START_PPG_LED_TEST, 'start_ppg_led_test'),
  stopPpgLedTest(SHIMMER_VERISENSE_OPERATION_STOP_PPG_LED_TEST, 'stop_ppg_led_test'),

  /// Which one, [VerisenseOperationResult.command].
  debugCommand(SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND, 'debug_command'),
  factoryTestReport(SHIMMER_VERISENSE_OPERATION_FACTORY_TEST_REPORT, 'factory_test_report'),

  /// From C ABI 53, as those below.
  writeProductionConfig(SHIMMER_VERISENSE_OPERATION_WRITE_PRODUCTION_CONFIG, 'write_production_config'),

  /// Complete if it passed. Which one, [VerisenseOperationResult.test].
  hardwareTest(SHIMMER_VERISENSE_OPERATION_HARDWARE_TEST, 'hardware_test'),
  enterDfuMode(SHIMMER_VERISENSE_OPERATION_ENTER_DFU_MODE, 'enter_dfu_mode'),
  throughputTest(SHIMMER_VERISENSE_OPERATION_THROUGHPUT_TEST, 'throughput_test'),
  uploadHubFirmware(SHIMMER_VERISENSE_OPERATION_UPLOAD_HUB_FIRMWARE, 'upload_hub_firmware');

  const VerisenseOperation(this.code, this.libraryName);
  final int code;
  final String libraryName;

  static VerisenseOperation? fromCode(int code) => values.where((o) => o.code == code).firstOrNull;
}

/// The link a [VerisenseSession] runs over (C ABI 53; SHIMMER_VERISENSE_LINK_*).
enum VerisenseLink {
  ble(SHIMMER_VERISENSE_LINK_BLE),
  usb(SHIMMER_VERISENSE_LINK_USB);

  const VerisenseLink(this.code);
  final int code;
}

/// A single hardware test [VerisenseSession.runHardwareTest] runs (C ABI 53): its code, the firmware's
/// own number (SHIMMER_VERISENSE_HARDWARE_TEST_*), and its name in the library's words. [longTermFlash],
/// and so [all], erases a block of the logged data.
enum VerisenseHardwareTest {
  shortTermFlash1(SHIMMER_VERISENSE_HARDWARE_TEST_SHORT_TERM_FLASH_1, 'short_term_flash_1'),
  shortTermFlash2(SHIMMER_VERISENSE_HARDWARE_TEST_SHORT_TERM_FLASH_2, 'short_term_flash_2'),

  /// The flash the logged data is kept in. It erases a block of it, with whatever was logged there.
  longTermFlash(SHIMMER_VERISENSE_HARDWARE_TEST_LONG_TERM_FLASH, 'long_term_flash'),
  eeprom(SHIMMER_VERISENSE_HARDWARE_TEST_EEPROM, 'eeprom'),

  /// The LIS2DW12.
  accel1(SHIMMER_VERISENSE_HARDWARE_TEST_ACCEL1, 'accel1'),
  batteryVoltage(SHIMMER_VERISENSE_HARDWARE_TEST_BATTERY_VOLTAGE, 'battery_voltage'),

  /// Fails on a unit not plugged in.
  usbPower(SHIMMER_VERISENSE_HARDWARE_TEST_USB_POWER, 'usb_power'),

  /// The LSM6DS3.
  gyroAccel2(SHIMMER_VERISENSE_HARDWARE_TEST_GYRO_ACCEL2, 'gyro_accel2'),

  /// The MAX86xxx.
  ppg(SHIMMER_VERISENSE_HARDWARE_TEST_PPG, 'ppg'),

  /// The MAX30002.
  bioz(SHIMMER_VERISENSE_HARDWARE_TEST_BIOZ, 'bioz'),

  /// Each in turn, to the first that fails. [longTermFlash] is among them, so it erases a block of the
  /// logged data.
  all(SHIMMER_VERISENSE_HARDWARE_TEST_ALL, 'all');

  const VerisenseHardwareTest(this.code, this.libraryName);
  final int code;
  final String libraryName;

  static VerisenseHardwareTest? fromCode(int code) => values.where((t) => t.code == code).firstOrNull;
}

/// What [VerisenseSession.query] asks the device for (C ABI 51; SHIMMER_VERISENSE_QUERY_*), with its
/// name in the library's words. Each one's reply is read with `VerisenseMessages.parsePayload`, as the
/// kind named here.
enum VerisenseQuery {
  /// The device's status (`VerisensePayloadKind.status`): its battery as the device measured it once
  /// this connection, the same on every later read, its storage and its state.
  status(SHIMMER_VERISENSE_QUERY_STATUS, 'status'),

  /// The same status, the battery measured afresh: what a host that shows the battery while connected
  /// asks for.
  status2(SHIMMER_VERISENSE_QUERY_STATUS2, 'status2'),

  /// The device's clock (`VerisensePayloadKind.time`).
  time(SHIMMER_VERISENSE_QUERY_TIME, 'time'),

  /// The clock set, by [VerisenseSession.setTime]: ACKed, with no payload.
  setTime(SHIMMER_VERISENSE_QUERY_SET_TIME, 'set_time'),

  /// The BLE link's ATT MTU, data length, connection interval and PHYs
  /// (`VerisensePayloadKind.bleLinkParameters`). Not sent before firmware v1.04.023, nor where the
  /// firmware is not known; over USB the device refuses it.
  bleLinkParameters(SHIMMER_VERISENSE_QUERY_BLE_LINK_PARAMETERS, 'ble_link_parameters'),

  /// Asks the device to speed the BLE link up: answered with the parameters as they still are and what
  /// was asked for, so read them again for what the link then has. Sent as [bleLinkParameters] is.
  bleLinkOptimisation(SHIMMER_VERISENSE_QUERY_BLE_LINK_OPTIMISATION, 'ble_link_optimisation'),

  /// Which properties the device has news of (`VerisensePayloadKind.pendingEvents`). From C ABI 53, as
  /// those below.
  pendingEvents(SHIMMER_VERISENSE_QUERY_PENDING_EVENTS, 'pending_events'),

  /// The event log (`VerisensePayloadKind.eventLog`). Reading it empties it on the device.
  eventLog(SHIMMER_VERISENSE_QUERY_EVENT_LOG, 'event_log'),

  /// The state of the buffers the device records into (`VerisensePayloadKind.recordBufferDetails`).
  recordBufferDetails(SHIMMER_VERISENSE_QUERY_RECORD_BUFFER_DETAILS, 'record_buffer_details'),

  /// The device's clock and the wake-ups scheduled on it (`VerisensePayloadKind.rwcSchedule`).
  rwcSchedule(SHIMMER_VERISENSE_QUERY_RWC_SCHEDULE, 'rwc_schedule'),

  /// The flash's banks and what each holds (`VerisensePayloadKind.flashLookupTable`): up to 50 KB,
  /// waited for 30 s.
  flashLookupTable(SHIMMER_VERISENSE_QUERY_FLASH_LOOKUP_TABLE, 'flash_lookup_table'),

  /// The production configuration read again (`VerisensePayloadKind.productionConfig`): the session's
  /// own is then this one. One that is erased is complete too, the message saying so.
  productionConfig(SHIMMER_VERISENSE_QUERY_PRODUCTION_CONFIG, 'production_config'),

  /// The operational configuration read again, its bytes the payload; as [productionConfig].
  operationalConfig(SHIMMER_VERISENSE_QUERY_OPERATIONAL_CONFIG, 'operational_config');

  const VerisenseQuery(this.code, this.libraryName);
  final int code;
  final String libraryName;

  static VerisenseQuery? fromCode(int code) => values.where((q) => q.code == code).firstOrNull;
}

/// A debug command [VerisenseSession.debugCommand] sends (C ABI 23): its code, the firmware's own
/// debug mode (SHIMMER_VERISENSE_DEBUG_*), and its name in the library's words.
enum VerisenseDebugCommand {
  /// Refused by the firmware, whose handler is disabled: there for completeness.
  eraseFlashLookupTable(SHIMMER_VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE, 'erase_flash_lookup_table'),

  /// Refused by the firmware, whose handler is disabled: [eraseLoggedData] is the erase it runs.
  eraseLongTermFlash(SHIMMER_VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH, 'erase_long_term_flash'),

  /// Refused by the firmware, which has no handler for it.
  eraseShortTermFlash1(SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1, 'erase_short_term_flash_1'),

  /// Refused by the firmware, which has no handler for it.
  eraseShortTermFlash2(SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2, 'erase_short_term_flash_2'),

  /// Erases the operational configuration (C ABI 53): the device records nothing until one is written.
  eraseOperationalConfig(SHIMMER_VERISENSE_DEBUG_ERASE_OPERATIONAL_CONFIG, 'erase_operational_config'),

  /// Erases the production configuration (C ABI 53): the unit has no ID, board version, Bluetooth name or
  /// passkey until one is written. It resets when the link next closes.
  eraseProductionConfig(SHIMMER_VERISENSE_DEBUG_ERASE_PRODUCTION_CONFIG, 'erase_production_config'),

  /// Erases the pending events (C ABI 53).
  clearPendingEvents(SHIMMER_VERISENSE_DEBUG_CLEAR_PENDING_EVENTS, 'clear_pending_events'),

  /// Erases all the logged data, for good (C ABI 53): ACKed once it is done, waited for 60 s.
  eraseLoggedData(SHIMMER_VERISENSE_DEBUG_ERASE_LOGGED_DATA, 'erase_logged_data'),

  /// Erases all the logged data, and is answered with the test lookup table; only firmware built
  /// with the table runs it.
  loadTestLookupTable(SHIMMER_VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE, 'load_test_lookup_table'),

  /// The status LED at `arg0` lit and the others off; 0xFF all off.
  ledTest(SHIMMER_VERISENSE_DEBUG_LED_TEST, 'led_test'),

  /// Answered with the bank indexes whose payload fails its CRC ([Event.verisensePayloadCrcErrors]),
  /// waited for 5 minutes: the device reads every logged payload back first.
  checkPayloadCrcErrors(SHIMMER_VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS, 'check_payload_crc_errors'),

  /// Run once the link closes.
  powerProfiler(SHIMMER_VERISENSE_DEBUG_POWER_PROFILER, 'power_profiler'),

  /// Complete on its ACK: the device resets when the link next closes.
  systemReset(SHIMMER_VERISENSE_DEBUG_SYSTEM_RESET, 'system_reset'),

  /// `arg0` loops of its stages, each `arg1` ms long (0 to 65535 each).
  icPowerConsumptionTest(SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST, 'ic_power_consumption_test'),

  /// Every BLE bond deleted: every bonded host must pair again.
  deleteAllBonds(SHIMMER_VERISENSE_DEBUG_DELETE_ALL_BONDS, 'delete_all_bonds'),

  /// Takes the block of the logged data's flash that holds bank `arg0` (0 to 65535) out of use, for
  /// good, and erases what is logged in it (C ABI 53): for a block that reads back wrongly. Refused
  /// for a bank the flash does not have.
  retireFlashBlock(SHIMMER_VERISENSE_DEBUG_RETIRE_FLASH_BLOCK, 'retire_flash_block');

  const VerisenseDebugCommand(this.code, this.libraryName);
  final int code;
  final String libraryName;

  static VerisenseDebugCommand? fromCode(int code) => values.where((c) => c.code == code).firstOrNull;
}

/// Why the MAX86xxx PPG LED test did not pass (C ABI 23; SHIMMER_VERISENSE_PPG_LED_TEST_*), with its
/// name in the library's words. The firmware NACKs the test alike when the MAX86xxx does not answer,
/// on a board without one, and when it does not know the test, so the board decides which: show an
/// operator the failure, not "LEDs dead".
enum VerisensePpgLedTestFailure {
  /// Refused on a board with a MAX86xxx: the PPG did not answer, a bus fault. Its LEDs are not known
  /// to be dead.
  ppgComms(SHIMMER_VERISENSE_PPG_LED_TEST_PPG_COMMS, 'ppg-comms'),

  /// Refused on a board without a MAX86xxx: the test never ran. Not a fault.
  notSupported(SHIMMER_VERISENSE_PPG_LED_TEST_NOT_SUPPORTED, 'not-supported'),

  /// No reply in 3 s: the link's problem, no verdict on the PPG.
  noResponse(SHIMMER_VERISENSE_PPG_LED_TEST_NO_RESPONSE, 'no-response'),

  /// Refused on a board not known, or the link lost: no verdict on the PPG.
  unknown(SHIMMER_VERISENSE_PPG_LED_TEST_UNKNOWN, 'unknown');

  const VerisensePpgLedTestFailure(this.code, this.libraryName);
  final int code;
  final String libraryName;

  static VerisensePpgLedTestFailure? fromCode(int code) => values.where((f) => f.code == code).firstOrNull;
}

/// A write a [VerisenseSession] asks for: with response (a stream's stop and the algorithm hub's
/// firmware, acknowledged at the ATT layer) or without.
final class VerisenseWrite {
  const VerisenseWrite(this.bytes, {required this.withResponse});
  final Uint8List bytes;
  final bool withResponse;
}

/// How a [VerisenseSession] request ended: VERISENSE_RESULT's ([Event.verisenseResult]).
final class VerisenseSessionResult {
  const VerisenseSessionResult(this.request, this.complete, this.message);
  final VerisenseSessionRequest request;
  final bool complete;
  final String message;
}

/// How the logged data's transfer ended: VERISENSE_SYNC_RESULT's ([Event.verisenseSyncResult]).
final class VerisenseSyncResult {
  const VerisenseSyncResult(this.complete, this.payloads, this.message);
  final bool complete;

  /// The data responses handed over.
  final int payloads;
  final String message;
}

/// The calibration blob [VerisenseSession.readCalibration] read: VERISENSE_CALIBRATION's
/// ([Event.verisenseCalibration], C ABI 23).
final class VerisenseCalibrationRead {
  const VerisenseCalibrationRead(this.blocks, this.bytes);

  /// The blob's blocks; null where the bytes do not read as a blob (the result says why).
  final int? blocks;

  /// The blob as the device sent it, to read with `VerisenseCalibration`.
  final Uint8List bytes;
}

/// The PPG LED test did not pass: VERISENSE_PPG_LED_TEST_FAILED's ([Event.verisensePpgLedTestFailed],
/// C ABI 23), before the test's result.
final class VerisensePpgLedTestFailed {
  const VerisensePpgLedTestFailed(this.failure, this.hasMax86xxx);
  final VerisensePpgLedTestFailure failure;

  /// Whether the board has a MAX86xxx; null where the board is not known.
  final bool? hasMax86xxx;
}

/// An answered debug command's reply: VERISENSE_DEBUG_REPLY's ([Event.verisenseDebugReply], C ABI
/// 23), before its result.
final class VerisenseDebugReply {
  const VerisenseDebugReply(this.command, this.bytes);
  final VerisenseDebugCommand command;

  /// The reply's payload.
  final Uint8List bytes;
}

/// The factory test report's end: VERISENSE_FACTORY_TEST_REPORT's
/// ([Event.verisenseFactoryTestReport], C ABI 23), before the run's result.
final class VerisenseFactoryTestReport {
  const VerisenseFactoryTestReport(this.outcome, this.text);

  /// COMPLETE once its TEST END line came; REFUSED for a NACK (the firmware runs no test while a
  /// sensor records or streams); UNANSWERED for a start never ACKed; INCOMPLETE once given up after
  /// the quiet period, or stopped by the host (C ABI 53); LINK_LOST with what came.
  final FactoryTestOutcome outcome;

  /// The report as far as it came, every FACTORY_TEST_REPORT_TEXT joined, to read with
  /// `FactoryTestReport.parseVerisense`.
  final String text;
}

/// How a [VerisenseSession] operation ended: VERISENSE_OPERATION_RESULT's
/// ([Event.verisenseOperationResult], C ABI 23). Every operation ends with exactly one, the state
/// left as it was.
final class VerisenseOperationResult {
  const VerisenseOperationResult(this.operation, this.command, this.complete, this.message, {this.test});
  final VerisenseOperation operation;

  /// For a debug command, which one; null for the other operations.
  final VerisenseDebugCommand? command;

  /// For a hardware test (C ABI 53), which one; null for the other operations.
  final VerisenseHardwareTest? test;
  final bool complete;

  /// What happened, or why not.
  final String message;
}

/// What a throughput test measured: VERISENSE_THROUGHPUT's ([Event.verisenseThroughput], C ABI 53),
/// before the test's result.
final class VerisenseThroughput {
  const VerisenseThroughput(this.bytes, this.chunks, this.elapsedMs, this.bytesPerSecond);
  final int bytes;

  /// The chunks they came in, as the link gave them.
  final int chunks;

  /// From the first chunk to the last.
  final int elapsedMs;
  final double bytesPerSecond;
}

/// The algorithm hub took a page of its firmware: VERISENSE_HUB_FIRMWARE_PROGRESS's
/// ([Event.verisenseHubFirmwareProgress], C ABI 53).
final class VerisenseHubFirmwareProgress {
  const VerisenseHubFirmwareProgress(this.page, this.pages);

  /// The page taken, from 1, of [pages].
  final int page;
  final int pages;
}

/// How a [VerisenseSession] query ended: VERISENSE_QUERY_RESULT's ([Event.verisenseQueryResult],
/// C ABI 51). Every query ends with exactly one, the state left as it was.
final class VerisenseQueryResult {
  const VerisenseQueryResult(this.query, this.complete, this.payload, this.message);
  final VerisenseQuery query;
  final bool complete;

  /// The reply's payload, to read with `VerisenseMessages.parsePayload`; null where the device gave
  /// none: a clock set, or a query not complete.
  final Uint8List? payload;

  /// What was read, or why not.
  final String message;
}

/// What one [VerisenseSession] call produced: the writes to make, then the events, both in order.
final class VerisenseOutput {
  const VerisenseOutput(this.writes, this.events);
  final List<VerisenseWrite> writes;
  final List<Event> events;

  bool get isEmpty => writes.isEmpty && events.isEmpty;
}

final _sessionFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseSession>)>>(
    shimmer_host_core_verisense_session_free,
  ).cast(),
);

/// A Verisense on one link (its BLE link, or a USB serial port), as the shimmer-host-core library
/// every platform uses runs it (C ABI 20): its bootstrap, streaming, the operational
/// configuration's write and the logged data's transfer. Fed and drained as a
/// [LogAndStreamProtocol] is: [connect] once the link is open, [receive] with every notification,
/// [tick] at [nextDeadline], [linkLost] when the link goes; each returns the writes to make, in
/// order (each with response where it says so), and the events. The clock defaults to now.
///
/// Its states are a protocol's: CONNECTING the bootstrap, TRANSFERRING the transfer. Its events are
/// a protocol's where they are the same thing (STATE_CHANGED, DISCARDED, ERROR with its
/// [Event.verisenseCause]), and five of its own: VERISENSE_READY (then [production] and
/// [operational] give what the bootstrap read), VERISENSE_RESULT, VERISENSE_STREAM (a stream
/// payload, [Event.packet], to decode with a `VerisenseDataStream`), VERISENSE_SYNC_DATA (a data
/// response taken, [Event.packet]) and VERISENSE_SYNC_RESULT.
///
/// From READY, beside streaming and the transfer, it runs one operation at a time (C ABI 23):
/// [readCalibration], [writeCalibration], [max86xxxLedTest], [debugCommand] and
/// [runFactoryTestReport]. Each ends with one VERISENSE_OPERATION_RESULT
/// ([Event.verisenseOperationResult]), the state left as it was; its other events come before the
/// result, after the session's own events of the same call. Another call while one runs, or one out
/// of READY, fails the session, as any call out of place does.
///
/// So do the operations for production and service (C ABI 53), for a bench or a service tool:
/// [writeProductionConfig], [runHardwareTest], [enterDfuMode], [runThroughputTest] and
/// [uploadHubFirmware]; [stopFactoryTestReport] stops the report under way. Several change or erase what
/// the unit holds: ask the user first.
///
/// And from READY, one at a time with the operations, [query] asks the device for what it answers at
/// once (C ABI 51): its status, its clock, its BLE link's parameters, and from C ABI 53 its pending
/// events and debug reads; [setTime] sets its clock. Each ends with one VERISENSE_QUERY_RESULT
/// ([Event.verisenseQueryResult]), the state left as it was.
///
/// One object serves one link, from one isolate. Its native memory is freed by [dispose], or when
/// it is garbage collected.
final class VerisenseSession implements Finalizable {
  VerisenseSession() : _s = afterAbiCheck(shimmer_host_core_verisense_session_new) {
    if (_s == nullptr) throw StateError('the shimmer-host-core library could not make a Verisense session');
    _sessionFinalizer.attach(this, _s.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseSession> _s;

  Pointer<ShimmerVerisenseSession> get _handle =>
      _s == nullptr ? throw StateError('this session has been disposed of') : _s;

  /// Frees the core's session now. The object cannot be used afterwards.
  void dispose() {
    if (_s == nullptr) return;
    _sessionFinalizer.detach(this);
    shimmer_host_core_verisense_session_free(_s);
    _s = nullptr;
  }

  /// The link is open: the bootstrap reads the production configuration, then the operational one.
  VerisenseOutput connect({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_connect(s, m));

  /// Bytes from the link, in order, in chunks of any size (each notification as it arrived).
  VerisenseOutput receive(List<int> data, {int? monotonicMs}) => _call(
    monotonicMs,
    (s, m) => using((a) => shimmer_host_core_verisense_session_receive(s, bytesIn(a, data), data.length, m)),
  );

  /// The deadline has come.
  VerisenseOutput tick({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_tick(s, m));

  /// The link went, not at the session's asking.
  VerisenseOutput linkLost({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_link_lost(s, m));

  /// Starts the stream, from READY: its ACK makes it STREAMING.
  VerisenseOutput startStreaming({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_start_streaming(s, m));

  /// Stops the stream: written with response, and READY at once, its ACK not waited for.
  VerisenseOutput stopStreaming({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_stop_streaming(s, m));

  /// Writes an operational configuration (`VerisenseOperationalConfig.bytes`), from READY, with the
  /// firmware's comms interlock and the Bluetooth-off guard applied to its bytes; the result's
  /// message names what they changed.
  VerisenseOutput writeOperationalConfig(List<int> config, {int? monotonicMs}) => _call(
    monotonicMs,
    (s, m) => using(
      (a) => shimmer_host_core_verisense_session_write_operational_config(s, bytesIn(a, config), config.length, m),
    ),
  );

  /// Transfers the logged data, from READY: each data response handed over as it passes its CRC.
  VerisenseOutput sync({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_sync(s, m));

  /// The most bank indexes a payload CRC check's reply holds, the firmware's limit: a full list
  /// ([Event.verisensePayloadCrcErrors]) may leave some out.
  static const payloadCrcCheckMost = SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST;

  /// The quiet period [runFactoryTestReport] is given unless the host has another, and the shortest
  /// it takes.
  static const reportQuietMs = SHIMMER_VERISENSE_REPORT_QUIET_MS;
  static const reportQuietMinMs = SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS;

  /// Reads the calibration blob, from READY (C ABI 23; firmware v2.00.004 on, as earlier firmware
  /// NACKs it), waiting 8 s for the whole blob however many notifications carry it: a
  /// VERISENSE_CALIBRATION ([Event.verisenseCalibration]) with the blob as the device sent it, to
  /// read with `VerisenseCalibration`, then the result.
  VerisenseOutput readCalibration({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_read_calibration(s, m));

  /// Writes a calibration blob (`VerisenseCalibration.bytes`, or a VERISENSE_CALIBRATION's), from
  /// READY (C ABI 23): in chunks of 128 bytes, each once the device has ACKed the one before, each
  /// waited for 3 s. A NACK or a chunk unanswered ends it, the device then holding a part-written
  /// blob until it is written again or restarts. Not sent, the result saying why, unless the device
  /// reports firmware v2.00.006 or later, the first that supports it, nor for bytes that do not read as a blob, a format other than version 2,
  /// or a blob over the firmware's 1280 bytes.
  VerisenseOutput writeCalibration(List<int> blob, {int? monotonicMs}) => _call(
    monotonicMs,
    (s, m) => using(
      (a) => shimmer_host_core_verisense_session_write_calibration(s, bytesIn(a, blob), blob.length, m),
    ),
  );

  /// Lights the MAX86xxx PPG's LEDs ([start] true) or turns them off, from READY (C ABI 23):
  /// complete on the device's ACK. Otherwise a VERISENSE_PPG_LED_TEST_FAILED
  /// ([Event.verisensePpgLedTestFailed]) comes first, saying why: a NACK on a board with a MAX86xxx
  /// is a PPG bus fault, not dead LEDs.
  VerisenseOutput max86xxxLedTest(bool start, {int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_max86xxx_led_test(s, start ? 1 : 0, m));

  /// Sends a debug command (FW_DEBUG), from READY (C ABI 23), waited for 3 s
  /// ([VerisenseDebugCommand.eraseLoggedData] and [VerisenseDebugCommand.checkPayloadCrcErrors] for
  /// 60 s): complete on its ACK, or for the two the device answers, on its reply, a VERISENSE_DEBUG_REPLY
  /// ([Event.verisenseDebugReply]) first; the payload CRC check's then a VERISENSE_PAYLOAD_CRC_ERRORS
  /// ([Event.verisensePayloadCrcErrors]). [arg0] is the LED test's LED (0 to 255) or the power
  /// consumption test's loops (0 to 65535) or a bank of the block to retire (0 to 65535), [arg1] that
  /// power test's stage interval in ms (0 to 65535); the
  /// others take none and ignore them. A NACK ends it, saying why the firmware refuses it. Throws
  /// [InvalidArgument] for an argument out of its range.
  VerisenseOutput debugCommand(VerisenseDebugCommand command, {int arg0 = 0, int arg1 = 0, int? monotonicMs}) {
    final what = "${command.libraryName}'s arguments out of their range: $arg0 and $arg1";
    _fits([arg0, arg1], what);
    return _call(
      monotonicMs,
      (s, m) => shimmer_host_core_verisense_session_debug_command(s, command.code, arg0, arg1, m),
      argument: what,
    );
  }

  /// Runs the factory test report (test mode 0xFE), from READY (C ABI 23), with the board's hardware
  /// version, the device's own as its production configuration reports it (the firmware takes the
  /// board from the request), and the [suite]: 0 everything, 1 the LEDs, 2 the chips, 3 the LED
  /// states; another, up to 255, is not sent, the result saying why. Its text comes as it is printed
  /// (VERISENSE_FACTORY_TEST_REPORT_TEXT, [Event.verisenseFactoryTestReportText]), then the whole
  /// report (VERISENSE_FACTORY_TEST_REPORT, [Event.verisenseFactoryTestReport]), then the result.
  /// It is given up once the link has been quiet for [quietMs] (at least [reportQuietMinMs]),
  /// counted from the last bytes received, so a long report that keeps printing runs to its end: the
  /// device is then told to stop, and the outcome is INCOMPLETE. Throws [InvalidArgument] for a
  /// hardware major or minor over 255, an internal version over 65535, or a suite over 255.
  VerisenseOutput runFactoryTestReport(
    int hardwareMajor,
    int hardwareMinor,
    int hardwareInternal,
    int suite, {
    int quietMs = reportQuietMs,
    int? monotonicMs,
  }) {
    final what =
        'a hardware version of 0 to 255, 0 to 255 and 0 to 65535, a suite of 0 to 255 and a quiet '
        'period of 0 or more; not $hardwareMajor, $hardwareMinor, $hardwareInternal, $suite and $quietMs';
    _fits([hardwareMajor, hardwareMinor, hardwareInternal, suite], what);
    if (quietMs < 0) throw InvalidArgument(what);
    return _call(
      monotonicMs,
      (s, m) => shimmer_host_core_verisense_session_run_factory_test_report(
        s,
        hardwareMajor,
        hardwareMinor,
        hardwareInternal,
        suite,
        quietMs,
        m,
      ),
      argument: what,
    );
  }

  /// Stops the factory test report under way (C ABI 53): the device told to stop, then, once it is
  /// free again (it ends the tests it is in first, which can take half a minute), the report as far as it came (VERISENSE_FACTORY_TEST_REPORT, INCOMPLETE) and the result, not
  /// complete. Nothing is done where no report is under way, as one can end of itself just before a host
  /// stops it.
  VerisenseOutput stopFactoryTestReport({int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_stop_factory_test_report(s, m));

  /// Writes the production configuration, the unit's identity, from READY (C ABI 53): 11 to 56 bytes
  /// (`VerisenseMessages.buildProductionConfig` builds one), its ACK waited for 3 s. The device resets when
  /// the link next closes, and reports its own firmware version whatever is written. A configuration read
  /// from a device gives a passkey that is set as six zero bytes, so one written back would leave a unit
  /// that nobody can pair with: it is not sent, the result saying why, until its passkey is six digits, or
  /// 0xFF for none.
  VerisenseOutput writeProductionConfig(List<int> config, {int? monotonicMs}) => _call(
    monotonicMs,
    (s, m) => using(
      (a) => shimmer_host_core_verisense_session_write_production_config(s, bytesIn(a, config), config.length, m),
    ),
  );

  /// Runs one of the firmware's single hardware tests, from READY (C ABI 53), for the board whose hardware
  /// version is given, the device's own: complete if it passed, answered once the test is over and waited
  /// for 30 s. A NACK is a failure or a refusal, which the firmware answers alike while a sensor records or
  /// streams. [VerisenseHardwareTest.longTermFlash], and so [VerisenseHardwareTest.all], erases a block of
  /// the logged data. The factory test report tests more, and says what it found. Throws [InvalidArgument]
  /// for a hardware major or minor over 255, or an internal version over 65535.
  VerisenseOutput runHardwareTest(
    VerisenseHardwareTest test,
    int hardwareMajor,
    int hardwareMinor,
    int hardwareInternal, {
    int? monotonicMs,
  }) {
    final what =
        'a hardware version of 0 to 255, 0 to 255 and 0 to 65535; not $hardwareMajor, $hardwareMinor and '
        '$hardwareInternal';
    _fits([hardwareMajor, hardwareMinor, hardwareInternal], what);
    return _call(
      monotonicMs,
      (s, m) => shimmer_host_core_verisense_session_run_hardware_test(
        s,
        test.code,
        hardwareMajor,
        hardwareMinor,
        hardwareInternal,
        m,
      ),
      argument: what,
    );
  }

  /// Asks the device to take a firmware update, from READY (C ABI 53), over the [link] the session runs
  /// on: complete on its ACK. Over BLE its DFU service is there from the next connection; over USB it
  /// restarts in its bootloader about 300 ms later, as another USB device, and this link goes. The update
  /// is then a [VerisenseDfu]'s.
  VerisenseOutput enterDfuMode(VerisenseLink link, {int? monotonicMs}) =>
      _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_enter_dfu_mode(s, link.code, m));

  /// The longest a throughput test runs, in ms.
  static const throughputMaxDurationMs = SHIMMER_VERISENSE_THROUGHPUT_MAX_DURATION_MS;

  /// Has the device send dummy data for [durationMs], 1 to [throughputMaxDurationMs], from READY (C ABI
  /// 53), and counts it: a VERISENSE_THROUGHPUT ([Event.verisenseThroughput]), then the result, once the
  /// link has been quiet for a second after the time asked for. 0 or a longer time is not sent, the result
  /// saying so. Throws [InvalidArgument] for a duration under 0 or over 65535.
  VerisenseOutput runThroughputTest(int durationMs, {int? monotonicMs}) {
    final what = 'a duration of 0 to 65535 ms; not $durationMs';
    _fits([durationMs], what);
    return _call(
      monotonicMs,
      (s, m) => shimmer_host_core_verisense_session_run_throughput_test(s, durationMs, m),
      argument: what,
    );
  }

  /// Gives a Pulse+'s algorithm hub a new application, [image] a .msbl file, from READY (C ABI 53), over
  /// the [link] the session runs on: a VERISENSE_HUB_FIRMWARE_PROGRESS
  /// ([Event.verisenseHubFirmwareProgress]) as it takes each page, a VERISENSE_HUB_FIRMWARE_VERSION
  /// ([Event.verisenseHubFirmwareVersion]) once it runs, then the result. A page refused, or not answered
  /// in 30 s, is sent again, up to 5 times. The hub's application is erased at the start, so an upload that
  /// does not finish leaves the unit without PPG and heart rate until one does. Not sent, the result saying
  /// why: a file that is not the hub's, a board known to have no hub, and over USB unless the device reports
  /// firmware v2.02.001 or later. Its writes are made with response, in order.
  VerisenseOutput uploadHubFirmware(List<int> image, VerisenseLink link, {int? monotonicMs}) => _call(
    monotonicMs,
    (s, m) => using(
      (a) => shimmer_host_core_verisense_session_upload_hub_firmware(s, bytesIn(a, image), image.length, link.code, m),
    ),
  );

  /// Asks the device for what it answers at once, from READY (C ABI 51): one VERISENSE_QUERY_RESULT
  /// ([Event.verisenseQueryResult]), on its reply, on a NACK, or with nothing for 3 s (30 s for
  /// [VerisenseQuery.flashLookupTable]). Throws [InvalidArgument] for [VerisenseQuery.setTime], which
  /// takes a time: [setTime].
  VerisenseOutput query(VerisenseQuery query, {int? monotonicMs}) {
    if (query == VerisenseQuery.setTime) {
      throw const InvalidArgument('a clock is set with setTime, which takes the time');
    }
    return _call(monotonicMs, (s, m) => shimmer_host_core_verisense_session_query(s, query.code, 0, m));
  }

  /// Sets the device's clock, from READY (C ABI 51), to [timeMs]: milliseconds since 1970 on the clock
  /// the host means the device to keep, which its files are named and stamped by. One
  /// VERISENSE_QUERY_RESULT ([Event.verisenseQueryResult]), on its ACK, a NACK, or with nothing for
  /// 3 s; a time before 1970 is not sent, the result saying so.
  VerisenseOutput setTime(int timeMs, {int? monotonicMs}) => _call(
    monotonicMs,
    (s, m) => shimmer_host_core_verisense_session_query(s, SHIMMER_VERISENSE_QUERY_SET_TIME, timeMs, m),
  );

  /// Throws [InvalidArgument] for a number the C ABI's 32-bit field would not carry as it is.
  static void _fits(List<int> numbers, String what) {
    if (numbers.any((n) => n < 0 || n > 0xFFFFFFFF)) throw InvalidArgument(what);
  }

  State get state {
    final code = shimmer_host_core_verisense_session_state(_handle);
    check(code);
    return State.fromCode(code) ?? (throw UnknownState(code));
  }

  /// When to [tick], on the monotonic clock; null for no deadline.
  int? get nextDeadline {
    final d = shimmer_host_core_verisense_session_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  /// The production configuration the device reported, as `VerisenseMessages.parsePayload` reads
  /// one; null before the bootstrap has read it, or where it is erased.
  FieldRecord? get production {
    final s = _handle;
    final count = shimmer_host_core_verisense_session_production_field_count(s);
    if (count == 0) return null;
    return verisenseRecordOf(
      count,
      (i) => shimmer_host_core_verisense_session_production_field_key(s, i),
      (i) => shimmer_host_core_verisense_session_production_field_number(s, i),
      (i) => shimmer_host_core_verisense_session_production_field_text(s, i),
    );
  }

  /// The operational configuration as last read or written; null before, or where it is erased.
  Uint8List? get operational => using((a) {
    final count = a<Uint32>();
    final bytes = shimmer_host_core_verisense_session_operational(_handle, count);
    return bytes == nullptr ? null : bytesOf(bytes, count.value);
  });

  /// Makes an input call and drains it. [argument] says what the call cannot take, for the core's
  /// SHIMMER_ERROR_ARGUMENT.
  VerisenseOutput _call(int? monotonic, int Function(Pointer<ShimmerVerisenseSession>, int) f, {String? argument}) {
    final s = _handle;
    final code = f(s, monotonic ?? monotonicMs());
    if (code == SHIMMER_ERROR_ARGUMENT && argument != null) throw InvalidArgument(argument);
    check(code);
    return using((a) {
      final count = a<Uint32>();
      final writes = <VerisenseWrite>[];
      for (
        var w = shimmer_host_core_verisense_session_next_write(s, count);
        w != nullptr;
        w = shimmer_host_core_verisense_session_next_write(s, count)
      ) {
        final bytes = bytesOf(w, count.value);
        writes.add(
          VerisenseWrite(bytes, withResponse: shimmer_host_core_verisense_session_write_with_response(s) == 1),
        );
      }
      final events = <Event>[];
      for (
        var kind = shimmer_host_core_verisense_session_next_event(s);
        kind != SHIMMER_EVENT_NONE;
        kind = shimmer_host_core_verisense_session_next_event(s)
      ) {
        final type = EventType.fromCode(kind) ?? (throw UnknownEvent(kind));
        if (type == EventType.stateChanged) {
          final code = shimmer_host_core_verisense_session_event_state(s);
          events.add(Event(type, state: State.fromCode(code) ?? (throw UnknownState(code))));
          continue;
        }
        final values = doublesOf(shimmer_host_core_verisense_session_event_values(s, count), count.value);
        final bytes = shimmer_host_core_verisense_session_event_bytes(s, count);
        events.add(
          Event(
            type,
            message: string(shimmer_host_core_verisense_session_event_text(s)),
            values: values,
            packet: bytes == nullptr ? null : bytesOf(bytes, count.value),
          ),
        );
      }
      return VerisenseOutput(writes, events);
    });
  }
}

/// What to do after a Verisense connection's attempt failed ([VerisenseConnectRetry.failed]).
sealed class VerisenseRetryDecision {
  const VerisenseRetryDecision();
}

/// Try again: the retry about to be made, from 1, and why ("request-timeout",
/// "gatt-disconnected", "unexpected-response-property").
final class VerisenseRetryAgain extends VerisenseRetryDecision {
  const VerisenseRetryAgain(this.retry, this.reason);
  final int retry;
  final String reason;
}

/// The host's own disconnect came while the attempt ran.
final class VerisenseRetryCancelled extends VerisenseRetryDecision {
  const VerisenseRetryCancelled();
}

/// Not worth another, or none left.
final class VerisenseRetryGiveUp extends VerisenseRetryDecision {
  const VerisenseRetryGiveUp();
}

final _retryFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseConnectRetry>)>>(
    shimmer_host_core_verisense_connect_retry_free,
  ).cast(),
);

/// Whether a host tries a Verisense connection again, across the [VerisenseSession] of each
/// attempt: after a timeout, a link lost or an unexpected reply during the bootstrap, the retries
/// given; never once the host itself disconnected while an attempt ran ([cancel]). [begin] starts a
/// fresh round, forgetting what came before.
final class VerisenseConnectRetry implements Finalizable {
  /// [retries] retries after the first attempt.
  VerisenseConnectRetry({int retries = defaultRetries})
    : _r = afterAbiCheck(() => shimmer_host_core_verisense_connect_retry_new(retries)) {
    if (_r == nullptr) throw StateError("the shimmer-host-core library could not make a connection's retries");
    _retryFinalizer.attach(this, _r.cast(), detach: this);
  }

  /// The retries a host makes by default.
  static const defaultRetries = SHIMMER_VERISENSE_CONNECT_RETRIES;

  Pointer<ShimmerVerisenseConnectRetry> _r;

  Pointer<ShimmerVerisenseConnectRetry> get _handle =>
      _r == nullptr ? throw StateError('these retries have been disposed of') : _r;

  /// Frees the core's retries now. The object cannot be used afterwards.
  void dispose() {
    if (_r == nullptr) return;
    _retryFinalizer.detach(this);
    shimmer_host_core_verisense_connect_retry_free(_r);
    _r = nullptr;
  }

  /// A fresh round of attempts.
  void begin() => check(shimmer_host_core_verisense_connect_retry_begin(_handle));

  /// The host disconnected: the attempt under way is the last.
  void cancel() => check(shimmer_host_core_verisense_connect_retry_cancel(_handle));

  /// The attempt failed: with the session's ERROR cause, or null for any other failure (the link
  /// did not open, Bluetooth is off).
  VerisenseRetryDecision failed(VerisenseCause? cause) {
    final r = _handle;
    final code = shimmer_host_core_verisense_connect_retry_failed(r, cause?.code ?? -1);
    check(code);
    return switch (code) {
      SHIMMER_VERISENSE_RETRY_AGAIN => VerisenseRetryAgain(
        shimmer_host_core_verisense_connect_retry_again(r),
        string(shimmer_host_core_verisense_connect_retry_reason(r)) ?? '',
      ),
      SHIMMER_VERISENSE_RETRY_CANCELLED => const VerisenseRetryCancelled(),
      _ => const VerisenseRetryGiveUp(),
    };
  }
}

// The firmware update

/// How a [VerisenseDfu] attempt, or buttonless entry, ended. One not complete is a result, not a
/// failure: its message says why.
final class VerisenseDfuOutcome {
  const VerisenseDfuOutcome({
    required this.complete,
    required this.cancelled,
    required this.transient,
    this.result,
    this.extendedError,
    this.firmwareBytes = 0,
    this.message = '',
  });

  /// Done: the bootloader executed the image's last object, or the unit is rebooting into its
  /// bootloader.
  final bool complete;

  /// The host stopped it.
  final bool cancelled;

  /// Worth another attempt: the link's trouble, not the bootloader's refusal.
  final bool transient;

  /// The bootloader's result code, when it refused a request.
  final int? result;

  /// Its extended error, when the result was 0x0B.
  final int? extendedError;

  /// The image's bytes the bootloader has executed.
  final int firmwareBytes;
  final String message;
}

/// The link a [VerisenseDfu] attempt runs over.
sealed class VerisenseDfuTransport {
  const VerisenseDfuTransport();
}

/// The v3 bootloader's USB port.
final class VerisenseDfuSerial extends VerisenseDfuTransport {
  const VerisenseDfuSerial();
}

/// The bootloader's DFU service over BLE: [writeSize] bytes a packet write (the ATT MTU less 3),
/// [packetGapMs] apart.
final class VerisenseDfuBle extends VerisenseDfuTransport {
  const VerisenseDfuBle(this.writeSize, {this.packetGapMs = SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS});
  final int writeSize;
  final int packetGapMs;
}

/// Where a [VerisenseDfuWrite] goes.
enum VerisenseDfuChannel {
  serial(SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL),

  /// The control point, with response.
  controlPoint(SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT),

  /// The packet characteristic, without response.
  packet(SHIMMER_VERISENSE_DFU_CHANNEL_PACKET),

  /// The application's buttonless DFU characteristic, with response.
  buttonless(SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS);

  const VerisenseDfuChannel(this.code);
  final int code;

  static VerisenseDfuChannel? fromCode(int code) => values.where((c) => c.code == code).firstOrNull;
}

/// What a transfer is sending.
enum VerisenseDfuObject {
  initPacket(SHIMMER_VERISENSE_DFU_OBJECT_INIT),
  firmware(SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE);

  const VerisenseDfuObject(this.code);
  final int code;

  static VerisenseDfuObject? fromCode(int code) => values.where((o) => o.code == code).firstOrNull;
}

/// What the link is to do, or to say, in order.
sealed class VerisenseDfuStep {
  const VerisenseDfuStep();
}

/// Make this write, then [VerisenseDfu.written]. One at a time.
final class VerisenseDfuWrite extends VerisenseDfuStep {
  const VerisenseDfuWrite(this.id, this.channel, this.bytes);
  final int id;
  final VerisenseDfuChannel channel;
  final Uint8List bytes;
}

final class VerisenseDfuProgress extends VerisenseDfuStep {
  const VerisenseDfuProgress(this.object, this.sent, this.total);
  final VerisenseDfuObject object;
  final int sent;
  final int total;
}

/// For the person watching.
final class VerisenseDfuStatus extends VerisenseDfuStep {
  const VerisenseDfuStatus(this.text);
  final String text;
}

/// Protocol detail: an object sent again, a frame ignored.
final class VerisenseDfuLog extends VerisenseDfuStep {
  const VerisenseDfuLog(this.text);
  final String text;
}

final class VerisenseDfuFinished extends VerisenseDfuStep {
  const VerisenseDfuFinished(this.outcome);
  final VerisenseDfuOutcome outcome;
}

final _dfuFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseDfu>)>>(
    shimmer_host_core_verisense_dfu_free,
  ).cast(),
);

/// A Verisense's firmware update, as the shimmer-host-core library runs it (C ABI 20): Nordic's
/// Secure DFU against the Verisense bootloader, over its USB port or its BLE service
/// ([VerisenseDfu.new]), or the buttonless entry into the bootloader over BLE
/// ([VerisenseDfu.buttonless]). Fed what the link reports, it returns the steps the link is to take
/// (bindings/HOST.md); no I/O and no timers of its own: the host calls [tick] at [nextDeadline].
/// Only an application-only package is sent: one whose init packet carries a SoftDevice or a
/// bootloader finishes at its start, nothing sent.
///
/// The way in: `VerisenseMessages.request(VerisenseRequest.writeDfuMode)`; over USB a unit on
/// bootloader v2 NACKs it ([usbDfuRefused]) and is updated over BLE.
///
/// One object serves one attempt, from one isolate. Its native memory is freed by [dispose], or
/// when it is garbage collected.
final class VerisenseDfu implements Finalizable {
  /// One attempt at sending a package's init packet and image. [pingId] is the PING's id over USB.
  /// [objectAttempts] (how often an object is sent before its CRC's failing ends the attempt) and
  /// [requestTimeoutMs] (how long a request may go unanswered) take the library's for 0.
  VerisenseDfu(
    VerisenseDfuTransport transport, {
    required List<int> initPacket,
    required List<int> image,
    int pingId = 0,
    int objectAttempts = 0,
    int requestTimeoutMs = 0,
  }) : _d = afterAbiCheck(
         () => using((a) {
           final (kind, writeSize, gap) = switch (transport) {
             VerisenseDfuSerial() => (SHIMMER_VERISENSE_DFU_SERIAL, 0, 0),
             VerisenseDfuBle(:final writeSize, :final packetGapMs) => (
               SHIMMER_VERISENSE_DFU_BLE,
               writeSize,
               packetGapMs,
             ),
           };
           return shimmer_host_core_verisense_dfu_new(
             kind,
             writeSize,
             gap,
             bytesIn(a, initPacket),
             initPacket.length,
             bytesIn(a, image),
             image.length,
             pingId,
             objectAttempts,
             requestTimeoutMs,
           );
         }),
       ) {
    _attach('a firmware update');
  }

  /// The buttonless entry into the bootloader over BLE: started once the buttonless characteristic
  /// is found and its indications are on; done when the unit answers Success, or drops the link
  /// after the write. [cancel] does nothing.
  VerisenseDfu.buttonless() : _d = afterAbiCheck(shimmer_host_core_verisense_dfu_new_buttonless) {
    _attach('a buttonless entry');
  }

  void _attach(String what) {
    if (_d == nullptr) throw StateError('the shimmer-host-core library could not make $what');
    _dfuFinalizer.attach(this, _d.cast(), detach: this);
  }

  Pointer<ShimmerVerisenseDfu> _d;

  Pointer<ShimmerVerisenseDfu> get _handle =>
      _d == nullptr ? throw StateError('this firmware update has been disposed of') : _d;

  /// Frees the core's update now. The object cannot be used afterwards.
  void dispose() {
    if (_d == nullptr) return;
    _dfuFinalizer.detach(this);
    shimmer_host_core_verisense_dfu_free(_d);
    _d = nullptr;
  }

  /// Whether this reply's header, to WRITE_DFU_MODE over USB, says the unit cannot take its update
  /// there (a NACK of DFU_MODE, from a unit on bootloader v2): it goes over BLE instead.
  static bool usbDfuRefused(int header) {
    checkAbi();
    return shimmer_host_core_verisense_usb_dfu_refused(header) == 1;
  }

  /// The link is open: the attempt starts.
  List<VerisenseDfuStep> start(int monotonicMs) =>
      _steps(shimmer_host_core_verisense_dfu_start(_handle, monotonicMs));

  /// Bytes from the link: over USB, the port's bytes in any pieces; over BLE, one notification or
  /// indication.
  List<VerisenseDfuStep> received(List<int> bytes, int monotonicMs) => _steps(
    using((a) => shimmer_host_core_verisense_dfu_received(_handle, bytesIn(a, bytes), bytes.length, monotonicMs)),
  );

  /// The write [id] was made, or failed.
  List<VerisenseDfuStep> written(int id, {required bool ok, required int monotonicMs}) =>
      _steps(shimmer_host_core_verisense_dfu_written(_handle, id, ok ? 1 : 0, monotonicMs));

  /// The link went, not at the update's asking.
  List<VerisenseDfuStep> linkLost(int monotonicMs) =>
      _steps(shimmer_host_core_verisense_dfu_link_lost(_handle, monotonicMs));

  /// Stops the attempt; the bootloader keeps what it has executed.
  List<VerisenseDfuStep> cancel(int monotonicMs) =>
      _steps(shimmer_host_core_verisense_dfu_cancel(_handle, monotonicMs));

  /// The deadline has come.
  List<VerisenseDfuStep> tick(int monotonicMs) => _steps(shimmer_host_core_verisense_dfu_tick(_handle, monotonicMs));

  /// When to [tick], on the monotonic clock; null for no deadline.
  int? get nextDeadline {
    final t = shimmer_host_core_verisense_dfu_next_deadline(_handle);
    return t < 0 ? null : t;
  }

  /// The most bytes in one write of an object's data; 0 before the bootloader's MTU over USB, and
  /// for the buttonless entry.
  int get writeSize => shimmer_host_core_verisense_dfu_write_size(_handle);

  List<VerisenseDfuStep> _steps(int code) {
    check(code);
    final d = _handle;
    return using((a) {
      final count = a<Uint32>();
      final out = <VerisenseDfuStep>[];
      for (
        var kind = shimmer_host_core_verisense_dfu_next_step(d);
        kind != SHIMMER_VERISENSE_DFU_STEP_NONE;
        kind = shimmer_host_core_verisense_dfu_next_step(d)
      ) {
        final v = doublesOf(shimmer_host_core_verisense_dfu_step_values(d, count), count.value);
        double at(int i) => i < v.length ? v[i] : double.nan;
        int whole(int i) => at(i).isFinite ? at(i).toInt() : 0;
        final text = string(shimmer_host_core_verisense_dfu_step_text(d)) ?? '';
        out.add(switch (kind) {
          SHIMMER_VERISENSE_DFU_STEP_WRITE => VerisenseDfuWrite(
            whole(0),
            VerisenseDfuChannel.fromCode(whole(1)) ?? (throw UnknownEvent(kind)),
            bytesOf(shimmer_host_core_verisense_dfu_step_bytes(d, count), count.value),
          ),
          SHIMMER_VERISENSE_DFU_STEP_PROGRESS => VerisenseDfuProgress(
            VerisenseDfuObject.fromCode(whole(0)) ?? (throw UnknownEvent(kind)),
            whole(1),
            whole(2),
          ),
          SHIMMER_VERISENSE_DFU_STEP_STATUS => VerisenseDfuStatus(text),
          SHIMMER_VERISENSE_DFU_STEP_LOG => VerisenseDfuLog(text),
          SHIMMER_VERISENSE_DFU_STEP_FINISHED => VerisenseDfuFinished(
            VerisenseDfuOutcome(
              complete: at(0) == 1,
              cancelled: at(1) == 1,
              transient: at(2) == 1,
              result: at(3) < 0 ? null : whole(3),
              extendedError: at(4) < 0 ? null : whole(4),
              firmwareBytes: whole(5),
              message: text,
            ),
          ),
          _ => throw UnknownEvent(kind),
        });
      }
      return out;
    });
  }
}

/// What a run of [VerisenseDfuAttempts] is at.
enum VerisenseDfuStage {
  /// The buttonless entry: drop the link altogether and connect again before another.
  enterDfuMode(SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE),

  /// A transfer: connect to the bootloader again, which goes on from what it still holds.
  transfer(SHIMMER_VERISENSE_DFU_STAGE_TRANSFER);

  const VerisenseDfuStage(this.code);
  final int code;
}

/// Another attempt to make ([VerisenseDfuAttempts.failed]).
final class VerisenseDfuRetry {
  const VerisenseDfuRetry(this.attempt, this.delayMs, this.status);

  /// The attempt about to be made: 2 after the first failed.
  final int attempt;
  final int delayMs;

  /// What a person watching is told.
  final String status;
}

final _attemptsFinalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerVerisenseDfuAttempts>)>>(
    shimmer_host_core_verisense_dfu_attempts_free,
  ).cast(),
);

/// Whether to make another attempt at entering DFU mode or at a transfer, after one finishes: only
/// after one worth another ([VerisenseDfuOutcome.transient]), and only [total] times in all.
final class VerisenseDfuAttempts implements Finalizable {
  /// [total] attempts, the first included; at least 1.
  VerisenseDfuAttempts(VerisenseDfuStage stage, {int total = defaultTotal})
    : _a = afterAbiCheck(() => shimmer_host_core_verisense_dfu_attempts_new(stage.code, total)) {
    if (_a == nullptr) throw StateError('the shimmer-host-core library could not make a run of attempts');
    _attemptsFinalizer.attach(this, _a.cast(), detach: this);
  }

  /// The attempts a host makes by default, the first included.
  static const defaultTotal = SHIMMER_VERISENSE_DFU_ATTEMPTS;

  Pointer<ShimmerVerisenseDfuAttempts> _a;

  Pointer<ShimmerVerisenseDfuAttempts> get _handle =>
      _a == nullptr ? throw StateError('these attempts have been disposed of') : _a;

  /// Frees the core's attempts now. The object cannot be used afterwards.
  void dispose() {
    if (_a == nullptr) return;
    _attemptsFinalizer.detach(this);
    shimmer_host_core_verisense_dfu_attempts_free(_a);
    _a = nullptr;
  }

  int get total => shimmer_host_core_verisense_dfu_attempts_total(_handle);

  /// The attempt being made: 1 at first.
  int get attempt => shimmer_host_core_verisense_dfu_attempts_attempt(_handle);

  /// The attempt just made ended so: another to make, or null.
  VerisenseDfuRetry? failed(VerisenseDfuOutcome outcome) {
    final a = _handle;
    final next = shimmer_host_core_verisense_dfu_attempts_failed(
      a,
      outcome.complete ? 1 : 0,
      outcome.cancelled ? 1 : 0,
      outcome.transient ? 1 : 0,
    );
    if (next == 0) return null;
    return VerisenseDfuRetry(
      next,
      SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS,
      string(shimmer_host_core_verisense_dfu_attempts_status(a)) ?? '',
    );
  }
}

/// A count from the C ABI's doubles; 0 for one that is not a whole number in range.
int _integer(double v) => v.isFinite ? v.truncate() : 0;

/// A Verisense session's event values.
extension VerisenseEvent on Event {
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
    // The third value is the operation's own: a debug command, a hardware test, or -1.
    final own = values[2].toInt();
    final command = operation == VerisenseOperation.debugCommand ? VerisenseDebugCommand.fromCode(own) : null;
    final test = operation == VerisenseOperation.hardwareTest ? VerisenseHardwareTest.fromCode(own) : null;
    return VerisenseOperationResult(operation, command, values[1] == 1, message ?? '', test: test);
  }

  /// VERISENSE_THROUGHPUT's (C ABI 53).
  VerisenseThroughput? get verisenseThroughput => type == EventType.verisenseThroughput && values.length >= 4
      ? VerisenseThroughput(_integer(values[0]), _integer(values[1]), _integer(values[2]), values[3])
      : null;

  /// VERISENSE_HUB_FIRMWARE_PROGRESS's (C ABI 53).
  VerisenseHubFirmwareProgress? get verisenseHubFirmwareProgress =>
      type == EventType.verisenseHubFirmwareProgress && values.length >= 2
      ? VerisenseHubFirmwareProgress(_integer(values[0]), _integer(values[1]))
      : null;

  /// VERISENSE_HUB_FIRMWARE_VERSION's (C ABI 53): the firmware the algorithm hub now runs.
  String? get verisenseHubFirmwareVersion => type == EventType.verisenseHubFirmwareVersion ? message ?? '' : null;

  /// VERISENSE_QUERY_RESULT's (C ABI 51).
  VerisenseQueryResult? get verisenseQueryResult {
    if (type != EventType.verisenseQueryResult || values.length < 3) return null;
    final query = VerisenseQuery.fromCode(values[0].toInt());
    if (query == null) return null;
    final payload = values[2] == 1 ? packet ?? Uint8List(0) : null;
    return VerisenseQueryResult(query, values[1] == 1, payload, message ?? '');
  }

  /// A [VerisenseSession]'s ERROR's cause.
  VerisenseCause? get verisenseCause =>
      type == EventType.error && values.isNotEmpty ? VerisenseCause.fromCode(values.first.toInt()) : null;
}
