import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import '../core.dart';
import '../errors.dart';
import '../if820/if820_update.dart';
import '../native.dart';
import '../types.dart';
import 'configuration.dart';
import 'internal.dart';
import 'types.dart';

final _finalizer = NativeFinalizer(
  Native.addressOf<NativeFunction<Void Function(Pointer<ShimmerLogAndStream>)>>(shimmer_host_core_logandstream_free).cast(),
);

/// The core's handle of a protocol, for this package's other classes (a configuration's
/// `applyFirmwareRules`). Not exported.
Pointer<ShimmerLogAndStream> protocolHandle(LogAndStreamProtocol protocol) => protocol._handle;

/// The boards to offer when a host programs a sensor's SR number (C ABI 24), in SR order: for a
/// Shimmer3R (hardware version 10) its five fourth-generation boards (SR31, SR38, SR47, SR48, SR49);
/// for any other, a Shimmer3 or a hardware not known, the Shimmer3's sensor boards, never a dock or
/// the Span.
List<SrBoard> srBoards(int hardwareVersion) {
  checkAbi();
  final hardware = hardwareVersion & 0xFFFFFFFF;
  return List.generate(
    shimmer_host_core_logandstream_sr_board_count(hardware),
    (i) => SrBoard(
      shimmer_host_core_logandstream_sr_board_id(hardware, i),
      string(shimmer_host_core_logandstream_sr_board_name(hardware, i)) ?? '',
      string(shimmer_host_core_logandstream_sr_board_label(hardware, i)) ?? '',
    ),
  );
}

/// The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
/// device model behind it: the shimmer-host-core library every platform uses, here through its
/// C ABI.
///
/// The host owns the transport and the clocks. It calls [connect] once the link is open, passes
/// every received chunk to [receive], and calls [tick] when [nextDeadline] is due. Each call
/// returns an [Output]: the bytes to write, then the events. Nothing here blocks, starts an isolate
/// or calls back into the host.
///
/// Every call takes the time on two clocks: `monotonicMs`, which the timeouts use, and `wallMs`,
/// which sets the device's clock and stamps each sample. Both default to now.
///
/// One object serves one link, from one isolate. Its native memory is freed by [dispose], or when
/// it is garbage collected.
final class LogAndStreamProtocol implements Finalizable {
  LogAndStreamProtocol() : _p = afterAbiCheck(shimmer_host_core_logandstream_new) {
    if (_p == nullptr) throw StateError('the shimmer-host-core library could not make a protocol');
    _finalizer.attach(this, _p.cast(), detach: this);
  }

  Pointer<ShimmerLogAndStream> _p;

  /// The columns of every sample, in the order of [Event.values]: known from the INITIALISED event
  /// on, and the same until the next one (a configuration write). Empty before.
  List<Channel> get channels => _channels;
  List<Channel> _channels = const [];

  /// Frees the core's protocol now. The object cannot be used afterwards.
  void dispose() {
    if (_p == nullptr) return;
    _finalizer.detach(this);
    shimmer_host_core_logandstream_free(_p);
    _p = nullptr;
  }

  Pointer<ShimmerLogAndStream> get _handle {
    if (_p == nullptr) throw StateError('this protocol has been disposed of');
    return _p;
  }

  // Calls from the host

  /// Call once the link is open. The handshake starts from [tick] once it is quiet.
  Output connect({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_connect(p, m, w));

  /// Bytes received from the device, in the order they arrived.
  Output receive(List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using((a) => shimmer_host_core_logandstream_receive(p, bytesIn(a, data), data.length, m, w)),
  );

  /// Starts the handshake once the link is quiet, and fires a command timeout if one is due.
  Output tick({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_tick(p, m, w));

  Output startStreaming({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_start_streaming(p, m, w));

  Output stopStreaming({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_stop_streaming(p, m, w));

  /// Starts streaming and logging to the SD card together (C ABI 19), as the Java driver's
  /// startStreamingAndLogging (START_SDBT): it goes as [startStreaming] goes, and its ACK is taken
  /// for logging too. The firmware logs only if it can (an SD card in and usable, not docked) and
  /// says nothing more, so read its status ([readStatus]).
  Output startStreamingAndLogging({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_start_streaming_and_logging(p, m, w));

  /// Stops streaming and logging together (C ABI 19), as the Java driver's stopStreamingAndLogging
  /// (STOP_SDBT): while streaming it goes as [stopStreaming] goes; from READY it stops logging alone,
  /// and ends as [stopLogging] ends, with one LOGGING_RESULT.
  Output stopStreamingAndLogging({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_stop_streaming_and_logging(p, m, w));

  /// Runs the firmware's data-rate test for [durationMs], from READY, to measure the link itself.
  /// The state is TESTING meanwhile; DATA_RATE_PROGRESS events come every 250 ms, then exactly one
  /// DATA_RATE_RESULT, and READY again.
  Output startDataRateTest(int durationMs, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_start_data_rate_test(p, durationMs, m, w));

  /// Sets the sampling rate, from READY, as the Java driver's writeShimmerAndSensorsSamplingRate
  /// does: corrected to a rate the device's clock divides to, with every sensor's own rate
  /// re-derived. Written, read back, then an INITIALISED, exactly one CONFIGURATION_RESULT, and
  /// READY again.
  Output setSamplingRate(double rateHz, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_set_sampling_rate(p, rateHz, m, w));

  /// Writes configuration bytes the host built (the device's whole [configuration] with its
  /// changes, e.g. a [Configuration]'s bytes), from READY, as the Java driver's writeConfigBytes.
  /// Written, read back and reported as [setSamplingRate].
  Output writeConfiguration(List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using((a) => shimmer_host_core_logandstream_write_configuration(p, bytesIn(a, data), data.length, m, w)),
  );

  /// Writes the two ExG chips' registers, 20 bytes, chip 1's ten then chip 2's, from READY.
  Output writeExgRegisters(List<int> registers, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) =>
        using((a) => shimmer_host_core_logandstream_write_exg_registers(p, bytesIn(a, registers), registers.length, m, w)),
  );

  /// Writes one sensor's calibration at one range, from READY, as the Java driver writes one: its
  /// sensor ID and range, then the offset (3 values), sensitivity (3) and alignment (9, by rows).
  /// Throws [InvalidArgument] if the values are not 3, 3 and 9.
  Output writeCalibration({
    required int sensorId,
    required int range,
    required List<double> offset,
    required List<double> sensitivity,
    required List<double> alignment,
    int? monotonicMs,
    int? wallMs,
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
    Pointer<Double> doubles(Arena a, List<double> v) {
      final p = a<Double>(v.length);
      p.asTypedList(v.length).setAll(0, v);
      return p;
    }

    return _call(
      monotonicMs,
      wallMs,
      (p, m, w) => using(
        (a) => shimmer_host_core_logandstream_write_calibration(
          p,
          sensorId,
          range,
          doubles(a, offset),
          doubles(a, sensitivity),
          doubles(a, alignment),
          m,
          w,
        ),
      ),
    );
  }

  /// Reads the device's clock, from READY: a REAL_TIME_CLOCK event when the reply comes.
  Output readRealTimeClock({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_real_time_clock(p, m, w));

  /// Sets the device's clock to the wall clock, from READY.
  Output setRealTimeClock({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_set_real_time_clock(p, m, w));

  /// Sets the device's clock to [atMs], milliseconds since the Unix epoch, from READY (C ABI 27), as
  /// the Java driver's writeRealWorldClock(long) writes a time it is given: SET_RWC with that time
  /// in the device's ticks. It goes as [setRealTimeClock] goes: no event; unanswered, the protocol
  /// fails. Throws an [ArgumentError] for a time before the epoch, and sends nothing.
  Output setRealTimeClockAt(int atMs, {int? monotonicMs, int? wallMs}) {
    RangeError.checkNotNegative(atMs, 'atMs');
    return _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_set_real_time_clock_at(p, atMs, m, w));
  }

  /// Whether the protocol sets the device's clock on its own (C ABI 27), as the Java driver does: at
  /// the handshake (unless the device is logging) and before a logging start from READY. True
  /// unless turned off. Off, the device's clock is set only by [setRealTimeClock] and
  /// [setRealTimeClockAt]. Setting it sends nothing; it can change at any time, and takes effect at
  /// the next handshake or logging start: before [connect], for the handshake to leave the clock
  /// alone.
  bool get autoClock => shimmer_host_core_logandstream_auto_clock(_handle) == 1;

  set autoClock(bool on) => check(shimmer_host_core_logandstream_set_auto_clock(_handle, on ? 1 : 0));

  /// Whether the protocol keeps a quiet READY link awake (C ABI 38), as the Java driver's status
  /// timer does: GET_STATUS once the link has carried nothing for 5 s, never while the device logs
  /// to its SD card. True unless turned off. A byte stream (Bluetooth Classic, USB) slows when it is
  /// left quiet, and its next command could miss its time; BLE does not, so a BLE link turns it off.
  /// A status asked for ([readStatus]) is read either way. Setting it sends nothing, and it can
  /// change at any time.
  bool get keepAlive => shimmer_host_core_logandstream_keep_alive(_handle) == 1;

  set keepAlive(bool on) => check(shimmer_host_core_logandstream_set_keep_alive(_handle, on ? 1 : 0));

  /// Whether the protocol writes to the device every 2 s while streaming (C ABI 39), so that the
  /// link never goes quiet from the host's side. False unless turned on. Android puts a Bluetooth
  /// Classic link into sniff mode once the phone has written nothing to it for 5 s, and a device
  /// whose radio accepts sniff (the RN4678) then loses samples; a PC does not sniff a streaming
  /// link, and BLE has no sniff mode. It writes DUMMY_COMMAND where the firmware takes it
  /// unanswered, otherwise a status read. Setting it sends nothing, and it can change at any time.
  bool get streamKeepAlive => shimmer_host_core_logandstream_stream_keep_alive(_handle) == 1;

  set streamKeepAlive(bool on) =>
      check(shimmer_host_core_logandstream_set_stream_keep_alive(_handle, on ? 1 : 0));

  /// Whether the first command after a Shimmer3R's handshake, whichever it is, waits until the
  /// host has written nothing to the device for 2.5 s (C ABI 40). False unless turned on; a host
  /// turns it on for a BLE link on macOS. macOS reads a connected device's name by itself shortly
  /// after the app's writes stop, once a link, and a Shimmer3R that is busy then (streaming hard,
  /// sending an SD file, just after a logging start) often never answers it, after which no write
  /// leaves the Mac. With it on, the call changes state at once as it does (a stream's start to
  /// STARTING) and its command is written after the quiet spell, with no event to say so;
  /// [nextDeadline] is when it goes. Nothing waits once the link has had such a spell, and a
  /// Shimmer3 is never held. The name is the first case it covered, a stream's start. Setting it
  /// sends nothing, and it can change at any time.
  bool get firstStreamQuiet => shimmer_host_core_logandstream_first_stream_quiet(_handle) == 1;

  set firstStreamQuiet(bool on) =>
      check(shimmer_host_core_logandstream_set_first_stream_quiet(_handle, on ? 1 : 0));

  /// Whether a Bluetooth stream gets the RealTime channel (C ABI 32): each sample's time on the
  /// device's clock, calibrated, in milliseconds since the Unix epoch, last of the channels, as
  /// log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute
  /// timeline. False unless turned on. Setting it sends nothing, and takes effect when the channels
  /// are next listed (the handshake's INITIALISED, and after a configuration write or an inquiry):
  /// set it before [connect]. The last clock read before the stream ([readRealTimeClock]) anchors
  /// it; [timeline] says how.
  bool get sensorClockTime => shimmer_host_core_logandstream_sensor_clock_time(_handle) == 1;

  set sensorClockTime(bool on) => check(shimmer_host_core_logandstream_set_sensor_clock_time(_handle, on ? 1 : 0));

  /// Starts logging to the device's SD card, from READY or while streaming (its ACK taken from
  /// between two packets, the stream going on), as the Java driver's startSDLogging. It ends with
  /// one LOGGING_RESULT; an acknowledged start does not say the device logs, so read its status
  /// ([readStatus]).
  Output startLogging({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_start_logging(p, m, w));

  /// Stops logging to the device's SD card, from READY or while streaming; it ends as
  /// [startLogging] ends.
  Output stopLogging({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_stop_logging(p, m, w));

  /// Runs the firmware's factory self-test, from READY: suite 0 everything, 1 the LEDs, 2 the
  /// chips, 3 the LEDs in the device's operating states. FACTORY_TESTING meanwhile, then exactly
  /// one FACTORY_TEST_RESULT with the report.
  Output startFactoryTest(int suite, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_start_factory_test(p, suite, m, w));

  /// Reads the Bluetooth module's version text, from READY: a COMMAND_RESULT.
  Output readBluetoothModuleVersion({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_bluetooth_module_version(p, m, w));

  /// Flips the firmware's red-LED override, from READY or while streaming: a COMMAND_RESULT.
  Output toggleLed({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_toggle_led(p, m, w));

  /// Has the device rewrite the configuration file on its SD card, from READY: a COMMAND_RESULT.
  Output updateSdLogConfig({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_update_sd_log_config(p, m, w));

  // The last small commands (C ABI 21). Each from READY; a call in another state is refused
  // unsent, a DISCARDED saying why, and the session goes on.

  /// Sets the link's checksum mode, as the Java driver's writeBtCommsCrcMode (SET_CRC): 0 off, or
  /// 1 or 2 bytes of CRC on every frame from the device, framed for from the command on. It ends
  /// with one COMMAND_RESULT; a mode the firmware does not take ends with one at once, not
  /// complete, saying why, and nothing is sent.
  Output setCrcMode(int mode, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_set_crc_mode(p, mode, m, w));

  /// The link's checksum mode in force: 0 off, or the bytes each frame carries, 1 or 2.
  int get crcMode => shimmer_host_core_logandstream_crc_mode(_handle);

  /// The checksum mode the handshake turns on (C ABI 28), for a host that wants the link in its own
  /// mode from the start, without a second SET_CRC ([setCrcMode]) after the handshake: 1 byte by
  /// default, as the Java driver; 2; or 0 for none, for which the handshake sends SET_CRC 0, as a
  /// device whose last link dropped unseen keeps that link's mode.
  ///
  /// With none, nothing from the device is checked: a damaged data packet is decoded as a good
  /// sample, a 0xFF met while finding the next frame can be taken for an ACK (an SD download's
  /// too), and a STOP's ACK cannot be told from the stream.
  ///
  /// The handshake sends SET_CRC only where the firmware has it, 1 or 2 only where it keeps
  /// checksums, and 1 byte where it refuses 2; [crcMode] gives the mode in force. Set it before
  /// [connect]: a protocol serves one link, and the setting is read when the firmware version
  /// arrives in the handshake. Setting it sends nothing. Anything but 0, 1 or 2 throws a
  /// [RangeError], the setting left as it was.
  int get handshakeCrcMode => shimmer_host_core_logandstream_handshake_crc_mode(_handle);

  set handshakeCrcMode(int mode) {
    RangeError.checkValueInInterval(mode, 0, 2, 'mode');
    check(shimmer_host_core_logandstream_set_handshake_crc_mode(_handle, mode));
  }

  /// How many frames from the device failed their checksum on this link: data packets and
  /// in-stream replies, each dropped, and replies to commands, reported but not enforced; a
  /// damaged frame once. With checksums off nothing is checked, and it does not move.
  int get crcFailures => shimmer_host_core_logandstream_crc_failures(_handle);

  /// Has the device apply its calibration dump again (UPD_CALIB_DUMP), then reads the
  /// configuration back as a configuration write does: one CONFIGURATION_RESULT saying how many
  /// configuration bytes changed. Not complete if the device refuses it (while logging); refused
  /// unsent on a Shimmer3 before LogAndStream v0.6.7.
  Output updateCalibrationDump({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_update_calibration_dump(p, m, w));

  /// Reads the device's whole configuration memory again and replaces the held configuration with
  /// it (C ABI 34): one COMMAND_RESULT (0x8E) saying how many bytes differ from what was held.
  /// Nothing is written. READY only; refused unsent on a Shimmer3 before LogAndStream v0.5.4.
  Output readConfiguration({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_configuration(p, m, w));

  /// Asks the device for its channels again, from READY (C ABI 27): INQUIRY alone, as a
  /// configuration write's read-back ends, taken in as the handshake takes it ([inquiryResponse]).
  /// CONFIGURING meanwhile; then READY, INITIALISED (the channels may have changed) and one
  /// COMMAND_RESULT (0x01). Unanswered, the protocol fails, the result first, not complete.
  Output inquire({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_inquire(p, m, w));

  /// Reads the calibration dump again, from READY (C ABI 27): GET_CALIB_DUMP's pages alone, taken in
  /// as the handshake takes them ([calibrationDump], null until the read is whole). CONFIGURING
  /// meanwhile; then READY and one COMMAND_RESULT (0x9A), complete if a whole dump is now held: not
  /// for one whose length reads 0xFFFF (an erased calibration memory). Refused unsent, its result at
  /// once and not complete, on a Shimmer3 before LogAndStream v0.6.7. Unanswered, the protocol
  /// fails, the result first, not complete.
  Output readCalibrationDump({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_calibration_dump(p, m, w));

  /// Sets what the device runs (C ABI 35) by the setting commands the Java
  /// driver sends to a running device, so a sampling rate and sensors can be chosen without a
  /// configuration write. Each command goes only if its
  /// value differs from what the device runs; the channels are then asked for again, and one
  /// CONFIGURATION_RESULT names the settings sent. The firmware copies each value into its configuration image, as a configuration write does, and
  /// the held configuration is not changed (read it afresh). READY only;
  /// a device logging to its SD card refuses them (not complete). A value out of range is an error
  /// and nothing is sent.
  /// [rateHz] zero or less, [sensors] null (else 3 bytes), [gsrRange] null (else 0 to 7) and
  /// [internalExpPower] null each leave that setting as it is.
  Output writeRunningSettings(
    double rateHz,
    List<int>? sensors,
    int? gsrRange,
    bool? internalExpPower, {
    int? monotonicMs,
    int? wallMs,
  }) {
    if (sensors != null && sensors.length != 3) {
      throw ArgumentError.value(sensors, 'sensors', 'must be 3 bytes');
    }
    return _call(
      monotonicMs,
      wallMs,
      (p, m, w) => using(
        (a) => shimmer_host_core_logandstream_write_running_settings(
          p,
          rateHz,
          sensors == null ? nullptr : bytesIn(a, sensors),
          sensors?.length ?? 0,
          gsrRange ?? -1,
          internalExpPower == null ? -1 : (internalExpPower ? 1 : 0),
          m,
          w,
        ),
      ),
    );
  }

  /// Writes a calibration dump the host built (C ABI 26), from READY, as the Java driver's
  /// writeCalibrationDump: the whole dump, in [calibrationDump]'s form (its two length bytes
  /// first), in chunks of 128 from address 0 (SET_CALIB_DUMP). The firmware applies it once it has
  /// as many bytes as its first two say, to its configuration too, so the configuration and the
  /// dump are read back, as [writeCalibration] does: one CONFIGURATION_RESULT, saying how many bytes
  /// the device holds other than written. Not complete if the device refuses it (while logging);
  /// refused unsent on a Shimmer3 before LogAndStream v0.6.7. No bytes write nothing. Refused unsent
  /// too (a result at once, not complete) unless it is 10 to 1024 bytes and its first two say how
  /// many follow them, as the firmware takes a dump whole.
  Output writeCalibrationDump(List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using((a) => shimmer_host_core_logandstream_write_calibration_dump(p, bytesIn(a, data), data.length, m, w)),
  );

  /// Reads [length] bytes of the configuration memory from [offset] (0 its first byte), in chunks
  /// of 128 (GET_INFOMEM), leaving [configuration] as it is: one COMMAND_RESULT, and the bytes are
  /// then [memoryRead]. A range outside the configuration fails the protocol and is not sent.
  Output readConfigurationMemory(int offset, int length, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_configuration_memory(p, offset, length, m, w));

  /// Puts the bytes into the device's configuration at [offset] and writes it as
  /// [writeConfiguration] writes, ending as it ends.
  Output writeConfigurationMemory(int offset, List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) =>
        using((a) => shimmer_host_core_logandstream_write_configuration_memory(p, offset, bytesIn(a, data), data.length, m, w)),
  );

  /// Reads [length] bytes of the expansion board's EEPROM from host [offset] (0 to 2031), in
  /// chunks of 128 (GET_DAUGHTER_CARD_MEM): one COMMAND_RESULT, and the bytes are then
  /// [memoryRead]. A Shimmer3 before LogAndStream v1.00.003 is not sent it.
  Output readExpansionBoardMemory(int offset, int length, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => shimmer_host_core_logandstream_read_expansion_board_memory(p, offset, length, m, w),
  );

  /// Writes the bytes to the expansion board's EEPROM at host [offset], in chunks of 128
  /// (SET_DAUGHTER_CARD_MEM), each acknowledged before the next: one COMMAND_RESULT, not complete
  /// if a chunk was refused. Nothing is read back.
  /// Programs the board's identity, its SR number (C ABI 24), from READY, as Consensys's factory
  /// build does: the whole 16-byte identity page, `[boardId, revision, specialRevision, 0xFF x 13]`
  /// (the Java driver's ExpansionBoardDetails.generateExpBrdIdArray), by SET_DAUGHTER_CARD_ID (0x64),
  /// then read back and taken into the device. One COMMAND_RESULT (0x64), complete only if the board
  /// read back is the one written; an ID of 0 or 255 ends with one at once, not complete, and nothing
  /// is sent. The device keeps what it decided from its old board at boot until it restarts. Throws
  /// [InvalidArgument] for a value that is not a byte; [srBoards] lists the boards to offer.
  Output writeExpansionBoard(int boardId, int revision, int specialRevision, {int? monotonicMs, int? wallMs}) {
    checkBoardValues(boardId, revision, specialRevision);
    return _call(
      monotonicMs,
      wallMs,
      (p, m, w) => shimmer_host_core_logandstream_write_expansion_board(p, boardId, revision, specialRevision, m, w),
    );
  }

  Output writeExpansionBoardMemory(int offset, List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) =>
        using((a) => shimmer_host_core_logandstream_write_expansion_board_memory(p, offset, bytesIn(a, data), data.length, m, w)),
  );

  /// What the last complete read by address read; null before one.
  MemoryRead? get memoryRead => using((a) {
    final count = a<Uint32>();
    final bytes = shimmer_host_core_logandstream_memory_read(_handle, count);
    if (bytes == nullptr) return null;
    final read = bytesOf(bytes, count.value);
    final v = doublesOf(shimmer_host_core_logandstream_memory_read_values(_handle, count), count.value);
    return MemoryRead(command: v[0].toInt(), offset: v[1].toInt(), bytes: read);
  });

  /// Writes configuration bytes the host built, on any LogAndStream release. Where the release has
  /// configuration memory it is [writeConfiguration]. On a Shimmer3 before LogAndStream v0.5.4 the
  /// bytes are the settings [editOlderConfiguration] edits, and each setting that changed goes out
  /// by its own command, as the Java driver's configureFromClone sends them, then an INQUIRY reads
  /// them back. A refusal (NACK) ends the commands there; bytes that change what no command carries
  /// are refused unsent.
  Output configure(List<int> data, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using((a) => shimmer_host_core_logandstream_configure(p, bytesIn(a, data), data.length, m, w)),
  );

  // The event channel and audio recording (C ABI 22). Each from READY; a call in another state
  // is refused unsent, a DISCARDED saying why, and the session goes on. No version says whether a firmware has the event channel, and one release
  // has to be asked whether it records audio, so a host asks: the two probes. [editConfiguration]
  // offers configuration byte 232's settings (button_mode, log_triggers, ttl_input) only once the
  // device has said it has the event channel, and byte 233's (audio_mode, sound_level) only once
  // it has said it records audio: probe first, then take the configuration to edit.

  /// Asks whether the firmware has the event channel, without changing anything (SET_FEATURE with
  /// the event stream off, as a link starts): one EVENT_STREAM_RESULT ([Event.eventStream]),
  /// complete if the device acknowledged it, and [eventChannel] then answers. A NACK says the
  /// firmware has none; firmware older than SET_FEATURE (a Shimmer3 before LogAndStream v1.00.017,
  /// a Shimmer3R before v1.00.052) is not sent it, and has none.
  Output probeEventChannel({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_probe_event_channel(p, m, w));

  /// Opts this link in to the event channel's records, or out: one EVENT_STREAM_RESULT. Once in,
  /// each record comes as an EVENT_RECORD ([Event.eventRecord]), the inputs' state at the opt-in
  /// first, then every button and TTL edge and every loss, whether the device is idle, streaming,
  /// logging or sending a file from its card; not during the data-rate test or the factory test, so
  /// opt out before either. It lasts for this link only.
  Output setEventStream(bool enabled, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_set_event_stream(p, enabled ? 1 : 0, m, w));

  /// Reads the event channel's status (GET_EVENT_CHANNEL_STATUS): an EVENT_CHANNEL_STATUS
  /// ([Event.eventChannelStatus]). It is sent only once the device has said it has the event
  /// channel; otherwise a DISCARDED says so.
  Output readEventChannelStatus({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_event_channel_status(p, m, w));

  /// Asks whether the firmware records audio: one AUDIO_SUPPORT ([Event.audioSupport]), and [audio]
  /// then answers. LogAndStream v1.01.026 is the first release with it and is not asked: its
  /// version says yes, as every earlier release's and every Shimmer3's says no. Only v1.01.025,
  /// which the builds before that release report, is sent GET_AUDIO_STATUS: a reply within a second
  /// says yes, silence no, and does not fail the protocol.
  Output probeAudio({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_probe_audio(p, m, w));

  /// Reads the audio recorder's status: an AUDIO_STATUS ([Event.audioStatus]). It is sent only once
  /// the device has said it records audio; otherwise a DISCARDED says so.
  Output readAudioStatus({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_audio_status(p, m, w));

  /// Whether the firmware has the event channel and configuration byte 232, as the device answered
  /// [probeEventChannel]; null until it has been asked.
  bool? get eventChannel => answerOf(shimmer_host_core_logandstream_event_channel(_handle));

  /// Whether the firmware records audio and has configuration byte 233, as [probeAudio] found; null
  /// until it has been asked.
  bool? get audio => answerOf(shimmer_host_core_logandstream_audio(_handle));

  // The SD card over Bluetooth: a Shimmer3R on LogAndStream v1.01.011 or later. Each call is from
  // READY and ends with one SD_RESULT; a device or path that cannot take it is refused at once.
  // Paths are 1 to 96 characters of printable ASCII, "/" for the card's root.

  /// The card's free and total KiB.
  Output sdFreeSpace({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_sd_free_space(p, m, w));

  /// Up to 16 entries of a directory, from the [start]'th.
  Output sdListDirectory(String path, {int start = 0, int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using((a) => shimmer_host_core_logandstream_sd_list_directory(p, stringIn(a, path), start, m, w)),
  );

  /// A file's or directory's details: the result's one entry.
  Output sdFileInfo(String path, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using((a) => shimmer_host_core_logandstream_sd_file_info(p, stringIn(a, path), m, w)),
  );

  /// Deletes a file or an empty directory inside data/, or events/ and audio/ on firmware
  /// that writes them.
  Output sdDelete(String path, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => using((a) => shimmer_host_core_logandstream_sd_delete(p, stringIn(a, path), m, w)));

  /// Downloads a file from [offset] (0, or the bytes already held, to resume) to its end: SD_DATA
  /// events in order, then one SD_RESULT.
  Output sdDownload(String path, {int offset = 0, int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using((a) => shimmer_host_core_logandstream_sd_download(p, stringIn(a, path), offset, m, w)),
  );

  /// Aborts a download under way.
  Output sdAbort({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_sd_abort(p, m, w));

  /// Where the file at [cardPath] goes for Consensys to import it; [importStamp] is the host's
  /// local time as yyyy-MM-dd_HH.mm.ss. Empty for a card path that would leave the folder a host
  /// chose (`..`, an empty name, a `\` or a `:` in one, and the like): write no file for it.
  String sdBackupPath(String cardPath, {required String importStamp}) => using(
    (a) => string(shimmer_host_core_logandstream_sd_backup_path(_handle, stringIn(a, cardPath), stringIn(a, importStamp))) ?? '',
  );

  /// A data path's companion of a [kind] (C ABI 22; an `SdCompanionKind.index`): a folder's folder,
  /// or a file's file, with the [fileExtension]th of the kind's extensions where it has them. Null
  /// when [dataPath] is not under data/, and for a kind or an extension out of range. Pairing by
  /// path is a first guess: a copied file is paired by its header, whose `file_open_ticks` or
  /// `data_file_ticks` is the data file's own initial timestamp.
  String? sdCompanionPath(String dataPath, {required int kind, int? fileExtension}) {
    final index = fileExtension ?? SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION;
    return using((a) => string(shimmer_host_core_logandstream_sd_companion_path(_handle, stringIn(a, dataPath), kind, index)));
  }

  /// The data path a companion path belongs with (C ABI 22); null when [path] is under no kind's
  /// root.
  String? sdDataPathForCompanion(String path) =>
      using((a) => string(shimmer_host_core_logandstream_sd_data_path_for_companion(_handle, stringIn(a, path))));

  // The device's names: the brand record in the expansion board's EEPROM. Only a Shimmer3R on
  // LogAndStream v1.01.009 or later, or a Shimmer3 on v1.01.004 or later, has it. From READY.

  /// Reads the record: a NAMES_RESULT, and [names] afterwards.
  Output readNames({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_names(p, m, w));

  /// Writes the four names, then reads them back: a NAMES_RESULT. The device takes them at its next
  /// Bluetooth start.
  Output writeNames(Names names, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using(
      (a) => shimmer_host_core_logandstream_write_names(
        p,
        stringIn(a, names.btClassic),
        stringIn(a, names.ble),
        stringIn(a, names.usbProduct),
        stringIn(a, names.usbManufacturer),
        m,
        w,
      ),
    ),
  );

  /// Writes this hardware's stock names, as [writeNames] writes.
  Output restoreStockNames({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_restore_stock_names(p, m, w));

  /// Arms or disarms the one-shot reboot on disconnect: a COMMAND_RESULT.
  Output setRebootOnDisconnect(bool arm, {int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_set_reboot_on_disconnect(p, arm ? 1 : 0, m, w));

  /// The record last read; null before one is read.
  NameRecord? get names {
    final valid = shimmer_host_core_logandstream_names_valid(_handle);
    if (valid < 0) return null;
    String name(NameField f) => string(shimmer_host_core_logandstream_names(_handle, f.index)) ?? '';
    return NameRecord(
      Names(
        btClassic: name(NameField.btClassic),
        ble: name(NameField.ble),
        usbProduct: name(NameField.usbProduct),
        usbManufacturer: name(NameField.usbManufacturer),
      ),
      valid == 1,
    );
  }

  /// The most characters of a name this device carries.
  int nameLimit(NameField field) => shimmer_host_core_logandstream_name_limit(_handle, field.index);

  /// Why [text] cannot be the name; null if it can.
  String? nameProblem(NameField field, String text) =>
      using((a) => string(shimmer_host_core_logandstream_name_problem(_handle, field.index, stringIn(a, text))));

  /// The name [text] makes on this device.
  String namePreview(NameField field, String text) =>
      using((a) => string(shimmer_host_core_logandstream_name_preview(_handle, field.index, stringIn(a, text)))) ?? '';

  /// This hardware's stock name.
  String stockName(NameField field) => string(shimmer_host_core_logandstream_stock_name(_handle, field.index)) ?? '';

  /// Why this device's Bluetooth module may not be updated; null if it may.
  String? get if820Unsupported => string(shimmer_host_core_if820_unsupported(_handle));

  /// [if820Unsupported]'s reason as a code a host acts on (C ABI 47): [If820Unsupported.none] if
  /// the module may be updated, [If820Unsupported.unknown] before the handshake.
  If820Unsupported get if820UnsupportedReason {
    final reason = shimmer_host_core_if820_unsupported_reason(_handle);
    check(reason);
    return If820Unsupported.values[reason];
  }

  /// The platform that wrote the name record last read (C ABI 47), whether the record is valid or
  /// not; null before a record is read.
  NamePlatform? get namesPlatform {
    final platform = shimmer_host_core_logandstream_names_platform(_handle);
    return platform < 0 ? null : NamePlatform.values[platform];
  }

  /// An IF820's version from [readBluetoothModuleVersion]'s text; null for another module.
  String? if820ModuleVersion(String banner) =>
      using((a) => string(shimmer_host_core_if820_module_version(_handle, stringIn(a, banner))));

  /// Why this device's Bluetooth module may not take an image (C ABI 48), as [if820Unsupported],
  /// for an image that is a test build when [testBuild]: one needs LogAndStream v1.01.027 or later,
  /// the first that names the build the module runs; any other v1.01.022 or later. Null if it may.
  String? if820UnsupportedFor({required bool testBuild}) =>
      string(shimmer_host_core_if820_unsupported_for(_handle, testBuild ? 1 : 0));

  /// [if820UnsupportedFor]'s reason as a code (C ABI 48).
  If820Unsupported if820UnsupportedReasonFor({required bool testBuild}) {
    final reason = shimmer_host_core_if820_unsupported_reason_for(_handle, testBuild ? 1 : 0);
    check(reason);
    return If820Unsupported.values[reason];
  }

  /// The Infineon test build an IF820 runs, from its banner (C ABI 48): "test_249" for
  /// `..., build=test_249`, which LogAndStream v1.01.027 and later add. Null for a public release
  /// and for another module.
  String? if820ModuleBuild(String banner) =>
      using((a) => string(shimmer_host_core_if820_module_build(_handle, stringIn(a, banner))));

  /// The Bluetooth module's label, as every app shows it (C ABI 48), from
  /// [readBluetoothModuleVersion]'s text: "IF820 v1.4.18.18 test_249", "RN4678 v1.23". A text no
  /// rule knows comes back as it came, on one line; null for an empty text (no module read).
  String? bluetoothModuleLabel(String text) =>
      using((a) => string(shimmer_host_core_logandstream_bluetooth_module_label(_handle, stringIn(a, text))));

  /// Reads the battery now: a BATTERY event when the reply comes.
  Output readBattery({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_battery(p, m, w));

  /// Reads the device's status now: a STATUS event when the reply comes.
  Output readStatus({int? monotonicMs, int? wallMs}) =>
      _call(monotonicMs, wallMs, (p, m, w) => shimmer_host_core_logandstream_read_status(p, m, w));

  /// The host lost the link. The protocol then stays DISCONNECTED.
  Output linkLost(String reason, {int? monotonicMs, int? wallMs}) => _call(
    monotonicMs,
    wallMs,
    (p, m, w) => using((a) => shimmer_host_core_logandstream_link_lost(p, stringIn(a, reason), m, w)),
  );

  // Queries

  State get state {
    final code = shimmer_host_core_logandstream_state(_handle);
    check(code);
    return State.fromCode(code) ?? (throw UnknownState(code));
  }

  /// When to call [tick] next, on the monotonic clock; null if nothing is pending.
  int? get nextDeadline {
    final d = shimmer_host_core_logandstream_next_deadline(_handle);
    return d < 0 ? null : d;
  }

  /// The sampling rate in Hz, from the handshake; NaN before.
  double get samplingRate => shimmer_host_core_logandstream_sampling_rate(_handle);

  /// The configuration bytes the device holds, as the handshake or the last write read them back;
  /// empty before.
  Uint8List get configuration => using((a) {
    final count = a<Uint32>();
    final bytes = shimmer_host_core_logandstream_configuration(_handle, count);
    return bytesOf(bytes, count.value);
  });

  /// What a C ABI 26 query gave, a copy; null for its NULL.
  Uint8List? _bytesOrNull(Pointer<Uint8> Function(Pointer<ShimmerLogAndStream>, Pointer<Uint32>) query) =>
      using((a) {
        final count = a<Uint32>();
        final bytes = query(_handle, count);
        return bytes == nullptr ? null : bytesOf(bytes, count.value);
      });

  /// The device's calibration dump as the handshake, or the read-back after a configuration or dump
  /// write, read it (C ABI 26): its two length bytes, then as many bytes as they say, as the device
  /// sent them. What [writeCalibrationDump] takes. Null while no complete dump is held: on a Shimmer3
  /// before LogAndStream v0.6.7, which has none; before the handshake reads it; from a write's start
  /// until its read-back has read it again; and when its length reads 0xFFFF (an erased calibration
  /// memory) or more than is read, which leaves the dump unapplied.
  Uint8List? get calibrationDump => _bytesOrNull(shimmer_host_core_logandstream_calibration_dump);

  /// The last inquiry reply, the handshake's or the one after a configuration write (C ABI 26): its
  /// payload after the response's opcode (0x02), without the link's checksum. That is the divider (2
  /// bytes, least significant first), the sensors' configuration bytes (4 on a Shimmer3, 7 on a
  /// Shimmer3R), the channel count, the buffer size, then the channel IDs in packet order. Null
  /// before an inquiry is answered.
  Uint8List? get inquiryResponse => _bytesOrNull(shimmer_host_core_logandstream_inquiry_response);

  /// The last inquiry reply's channel IDs, in the order of the data packet (C ABI 26): empty for a
  /// device with no sensor on, null before an inquiry is answered.
  Uint8List? get inquiryChannelIds => _bytesOrNull(shimmer_host_core_logandstream_inquiry_channel_ids);

  /// The last status the device sent, the reply to a GET_STATUS or one it pushed unasked (C ABI 26):
  /// its status bytes as received, without the frame's ACK, 0x8A and 0x71 or the link's checksum (1
  /// byte on a Shimmer3, 2 on a Shimmer3R from LogAndStream v1.00.024). Null before a status. It is
  /// the latest status received by the last call that gave the core input, not necessarily the
  /// STATUS event being handled: two statuses in one receive (a read's reply and a push in one
  /// notification) are two STATUS events, and while the first is handled this, and [statusPushed],
  /// are already the second's.
  Uint8List? get statusBytes => _bytesOrNull(shimmer_host_core_logandstream_status_bytes);

  /// Whether the last status ([statusBytes]) was pushed by the firmware unasked (true), or answered a
  /// GET_STATUS the core sent (false); null before a status. The core tells them by when they come:
  /// a status that arrives while a GET_STATUS is awaited is taken as its reply, and one that arrives
  /// when none is awaited as pushed, even the late reply to a read it gave up on.
  bool? get statusPushed => answerOf(shimmer_host_core_logandstream_status_pushed(_handle));

  /// The configuration bytes the firmware rewrites itself on a write (the Bluetooth MAC address and
  /// the SD configuration-file flag's bit), for this device's layout; empty before the handshake.
  List<RewrittenRange> get configRewrittenRanges => [
    for (var i = 0; i < shimmer_host_core_logandstream_config_rewritten_range_count(_handle); i++)
      RewrittenRange(
        start: shimmer_host_core_logandstream_config_rewritten_range_start(_handle, i),
        length: shimmer_host_core_logandstream_config_rewritten_range_length(_handle, i),
        mask: shimmer_host_core_logandstream_config_rewritten_range_mask(_handle, i),
      ),
  ];

  /// The Bluetooth MAC address, 12 upper-case hex digits; null before the configuration is read,
  /// or for a unit not provisioned.
  String? get macAddress => string(shimmer_host_core_logandstream_mac_address(_handle));

  /// The device's inertial calibrations, one for every sensor and range; empty before the
  /// handshake.
  List<Calibration> get calibrations => using((a) {
    final count = a<Uint32>();
    return List.generate(shimmer_host_core_logandstream_calibration_count(_handle), (i) {
      final sensorId = shimmer_host_core_logandstream_calibration_sensor_id(_handle, i);
      final range = shimmer_host_core_logandstream_calibration_range(_handle, i);
      final sensor = string(shimmer_host_core_logandstream_calibration_sensor_key(_handle, i)) ?? '';
      final label = string(shimmer_host_core_logandstream_calibration_range_label(_handle, i)) ?? '';
      final values = doublesOf(shimmer_host_core_logandstream_calibration_values(_handle, i, count), count.value);
      return Calibration.fromC(sensorId, range, sensor, label, values);
    });
  });

  /// What to tell a person about the device's calibrations (C ABI 30): each calibration the handshake
  /// read that a host should warn about, as the Java driver warns of it; empty before the handshake.
  /// Found afresh each time. The calibrations stay in force, so decoded values are unchanged: show
  /// each once a connection. See [CalibrationWarning].
  List<CalibrationWarning> get calibrationWarnings => List.generate(
    shimmer_host_core_logandstream_calibration_warning_count(_handle),
    (i) => CalibrationWarning(
      key: string(shimmer_host_core_logandstream_calibration_warning_key(_handle, i)) ?? '',
      message: string(shimmer_host_core_logandstream_calibration_warning(_handle, i)) ?? '',
    ),
  );

  /// How the stream's RealTime values were placed (C ABI 32; [sensorClockTime]): exact on a
  /// Shimmer3R, estimated on a Shimmer3, or on the host's clock without a clock read since the clock
  /// was last set. Null until a stream's first sample is placed (each stream start clears it), and
  /// for a stream without the channel. A gap in the stream longer than half the counter's period has
  /// its hidden wraps added back from the host's clock ([Timeline.recoveredWraps]); Timestamp is
  /// left as the Java driver computes it.
  Timeline? get timeline => using((a) {
    final count = a<Uint32>();
    return Timeline.fromC(doublesOf(shimmer_host_core_logandstream_timeline_values(_handle, count), count.value));
  });

  /// The device's hardware, firmware and expansion board; null before the handshake has read them.
  DeviceIdentity? get deviceIdentity {
    final items = [
      for (var item = SHIMMER_DEVICE_HARDWARE_VERSION; item <= SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL; item++)
        shimmer_host_core_logandstream_device(_handle, item),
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

  /// The configuration the device holds, to edit as the Java driver changes it; null before the
  /// handshake has read it. Write its bytes with [writeConfiguration].
  Configuration? editConfiguration() {
    final c = shimmer_host_core_logandstream_config_new_from_device(_handle);
    return c == nullptr ? null : Configuration.fromHandle(c);
  }

  /// Where a channel is in [Event.values]; null if there is none.
  int? channelIndex(String name, {Format format = Format.calibrated}) => channelIndexIn(_channels, name, format);

  /// A Shimmer3 before LogAndStream v0.5.4's settings, as its handshake read them by their own
  /// commands, to edit and write with [configure]: only the settings and sensors a command carries
  /// are offered. Null before the handshake has read them, and on a release with configuration
  /// memory ([editConfiguration] is its).
  Configuration? editOlderConfiguration() {
    final c = shimmer_host_core_logandstream_config_new_from_older_device(_handle);
    return c == nullptr ? null : Configuration.fromHandle(c);
  }

  // Internals

  Output _call(int? monotonic, int? wall, int Function(Pointer<ShimmerLogAndStream>, int, int) f) {
    check(f(_handle, monotonic ?? monotonicMs(), wall ?? wallMs()));
    return _drain();
  }

  /// Everything the last call produced: every write, then every event.
  Output _drain() => using((a) {
    final p = _handle;
    final count = a<Uint32>();
    final writes = <Uint8List>[];
    for (
      var w = shimmer_host_core_logandstream_next_write(p, count);
      w != nullptr;
      w = shimmer_host_core_logandstream_next_write(p, count)
    ) {
      writes.add(bytesOf(w, count.value));
    }
    final events = <Event>[];
    for (
      var kind = shimmer_host_core_logandstream_next_event(p);
      kind != SHIMMER_EVENT_NONE;
      kind = shimmer_host_core_logandstream_next_event(p)
    ) {
      events.add(_event(kind, count));
    }
    return Output(writes, events);
  });

  Event _event(int kind, Pointer<Uint32> count) {
    final p = _handle;
    final type = EventType.fromCode(kind) ?? (throw UnknownEvent(kind));
    if (type == EventType.stateChanged) {
      final code = shimmer_host_core_logandstream_event_state(p);
      return Event(type, state: State.fromCode(code) ?? (throw UnknownState(code)));
    }
    if (type == EventType.initialised) {
      _channels = readChannels(
        shimmer_host_core_logandstream_channel_count(p),
        (i) => shimmer_host_core_logandstream_channel_name(p, i),
        (i) => shimmer_host_core_logandstream_channel_units(p, i),
        (i) => shimmer_host_core_logandstream_channel_format(p, i),
      );
    }
    final values = doublesOf(shimmer_host_core_logandstream_event_values(p, count), count.value);
    final packetPointer = shimmer_host_core_logandstream_event_packet(p, count);
    final packet = packetPointer == nullptr ? null : bytesOf(packetPointer, count.value);
    final entries = List.generate(
      shimmer_host_core_logandstream_sd_entry_count(p),
      (i) => SdEntry(
        string(shimmer_host_core_logandstream_sd_entry_name(p, i)) ?? '',
        doublesOf(shimmer_host_core_logandstream_sd_entry_values(p, i, count), count.value),
      ),
    );
    return Event(
      type,
      message: string(shimmer_host_core_logandstream_event_text(p)),
      values: values,
      packet: packet,
      sdEntries: entries,
    );
  }
}
