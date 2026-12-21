/** The Shimmer LogAndStream protocol, from the shimmer-host-core library through its C ABI. */

import { Configuration } from "./configuration.ts";
import {
  Format,
  calibrationValuesFrom,
  timelineFrom,
  type Calibration,
  type CalibrationSource,
  type CalibrationWarning,
  type Channel,
  type DeviceIdentity,
  type MemoryRead,
  type NameField,
  type NameRecord,
  type Names,
  type RewrittenRange,
  type Timeline,
} from "./types.ts";
import { DEVICE_ITEMS, SD_COMPANION_NO_EXTENSION, boardValues, check, type Core, type Handle } from "../core.ts";
import {
  EventType,
  batteryFrom,
  monotonicMs,
  nameOf,
  wallMs,
  type Event,
  type Output,
  type State,
} from "../types.ts";
import type { HostCore } from "../library.ts";

type Times = [monotonicMs?: number, wallMs?: number];

/**
 * The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
 * device model behind it.
 *
 * The host owns the transport and the clocks. It calls `connect()` once the link is open, passes
 * every received chunk to `receive()`, and calls `tick()` when `nextDeadline` is due. Each call
 * returns an `Output`: the bytes to write, then the events. Nothing here waits, starts a timer or
 * calls back into the host.
 *
 * Every call takes the time on two clocks: `monotonicMs`, which the timeouts use, and `wallMs`,
 * which sets the device's clock and stamps each sample. Both default to now.
 *
 * One object serves one link; close it when done (or `using` it).
 */
export class LogAndStreamProtocol {
  private readonly core: Core;
  private p: Handle;
  private _channels: readonly Channel[] = [];

  /** A protocol for one link. Close it when done. */
  constructor(lib: HostCore) {
    const core = lib.core;
    this.core = core;
    this.p = core.logandstreamNew();
  }

  // --- Calls from the host -------------------------------------------------------------------

  /** Call once the link is open. The handshake starts from `tick()` once it is quiet. */
  connect(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamConnect(p, m, w), t);
  }

  /** Bytes received from the device, in the order they arrived. */
  receive(data: Uint8Array, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReceive(p, data, m, w), t);
  }

  /** Starts the handshake once the link is quiet, and fires a command timeout if one is due. */
  tick(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamTick(p, m, w), t);
  }

  startStreaming(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamStartStreaming(p, m, w), t);
  }

  stopStreaming(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamStopStreaming(p, m, w), t);
  }

  /**
   * Runs the firmware's data-rate test for `durationMs`, from READY: the device sends test packets
   * as fast as the link carries them, and the core counts what arrives, to measure the link
   * itself. The state is TESTING meanwhile. DATA_RATE_PROGRESS events come every 250 ms, then
   * exactly one DATA_RATE_RESULT, and the state is READY again. The device refuses the test while
   * it is logging to its SD card: a result that is not complete.
   */
  startDataRateTest(durationMs: number, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamStartDataRateTest(p, durationMs, m, w), t);
  }

  /**
   * Sets the sampling rate, from READY, as the Java driver's writeShimmerAndSensorsSamplingRate
   * does: corrected to a rate the device's clock divides to, with every sensor's own rate
   * re-derived so that each enabled sensor keeps up. The changed configuration is written, read
   * back and taken in, the state CONFIGURING meanwhile; then an INITIALISED (the channels may have
   * changed: see `channels`), exactly one CONFIGURATION_RESULT, and READY again. The device refuses
   * a configuration while it is logging to its SD card: a result that is not complete.
   */
  setSamplingRate(rateHz: number, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSetSamplingRate(p, rateHz, m, w), t);
  }

  /**
   * Writes configuration bytes the host built, from READY, as the Java driver's writeConfigBytes
   * does: the device's whole configuration (`configuration`) with the host's changes in it. Written,
   * read back and reported as `setSamplingRate`. Bytes of another length than the device's
   * configuration fail the protocol, as an argument a call does not take does.
   */
  writeConfiguration(data: Uint8Array, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamWriteConfiguration(p, data, m, w), t);
  }

  /**
   * Writes the two ExG chips' registers, from READY, as the Java driver's writeEXGConfiguration
   * does: 20 bytes, chip 1's ten then chip 2's (configuration bytes 10-29, as a `Configuration`
   * edits them). Each chip that differs from the device's is sent, then the configuration is read
   * back and reported as `setSamplingRate`. Another length fails the protocol, as an argument a
   * call does not take does.
   */
  writeExgRegisters(registers: Uint8Array, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamWriteExgRegisters(p, registers, m, w), t);
  }

  /**
   * Writes one sensor's calibration at one range, from READY, as the Java driver writes one: its
   * sensor ID and range, then the offset (3 values), sensitivity (3) and alignment (9, by rows). The
   * device's whole calibration dump, with that one set, is written, read back and reported as
   * `setSamplingRate`. A calibration the device has no place for, or a value that is not a number,
   * ends with a CONFIGURATION_RESULT that is not complete, and nothing is written. Throws a
   * RangeError if the values are not 3, 3 and 9.
   */
  writeCalibration(
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    ...t: Times
  ): Output {
    if (offset.length !== 3 || sensitivity.length !== 3 || alignment.length !== 9) {
      throw new RangeError(
        `a calibration is 3 offsets, 3 sensitivities and 9 alignment values, not ${offset.length}, ${sensitivity.length} and ${alignment.length}`,
      );
    }
    return this.call(
      (p, m, w) => this.core.logandstreamWriteCalibration(p, sensorId, range, offset, sensitivity, alignment, m, w),
      t,
    );
  }

  /** Reads the device's clock, from READY, as the Java driver's readRealTimeClock: a
   * REAL_TIME_CLOCK event when the reply comes. */
  readRealTimeClock(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadRealTimeClock(p, m, w), t);
  }

  /** Sets the device's clock to the wall clock, from READY, as the handshake does (the Java
   * driver's writeRealTimeClock). */
  setRealTimeClock(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSetRealTimeClock(p, m, w), t);
  }

  /** Sets the device's clock to `atMs`, milliseconds since the Unix epoch, from READY (C ABI 27), as
   * the Java driver's writeRealWorldClock(long) writes a time it is given: SET_RWC with that time in
   * the device's ticks. It goes as `setRealTimeClock` goes: no event; unanswered, the protocol
   * fails. Throws for a time that is not a whole number from 0, and sends nothing. */
  setRealTimeClockAt(atMs: number, ...t: Times): Output {
    if (!Number.isSafeInteger(atMs) || atMs < 0) {
      throw new RangeError(`setRealTimeClockAt(${atMs}): a time is whole milliseconds since the Unix epoch, from 0`);
    }
    return this.call((p, m, w) => this.core.logandstreamSetRealTimeClockAt(p, atMs, m, w), t);
  }

  /** Whether the protocol sets the device's clock on its own (C ABI 27), as the Java driver does: at
   * the handshake (unless the device is logging) and before a logging start from READY. True unless
   * turned off. */
  get autoClock(): boolean {
    return this.core.logandstreamAutoClock(this.handle()) === 1;
  }

  /** Turns the protocol's own clock setting off (false) or back on (C ABI 27). Off, the device's
   * clock is set only by `setRealTimeClock` and `setRealTimeClockAt`. It sends nothing, can change
   * at any time, and takes effect at the next handshake or logging start: before `connect`, for the
   * handshake to leave the clock alone. */
  setAutoClock(on: boolean): void {
    check(this.core.logandstreamSetAutoClock(this.handle(), on), "protocol");
  }

  /** Whether the protocol keeps a quiet READY link awake (C ABI 38), as the Java driver's status
   * timer does: GET_STATUS once the link has carried nothing for 5 s, never while the device logs to
   * its SD card. True unless turned off. */
  get keepAlive(): boolean {
    return this.core.logandstreamKeepAlive(this.handle()) === 1;
  }

  /** Turns the keep-alive off (false) or back on (C ABI 38). A byte stream (Bluetooth Classic, USB)
   * slows when it is left quiet, and its next command could miss its time; BLE does not, so a BLE
   * link turns it off. A status asked for (`readStatus`) is read either way. It sends nothing, and
   * can change at any time. */
  setKeepAlive(on: boolean): void {
    check(this.core.logandstreamSetKeepAlive(this.handle(), on), "protocol");
  }

  /** Whether the protocol writes to the device every 2 s while streaming (C ABI 39), so that the
   * link never goes quiet from the host's side. False unless turned on. */
  get streamKeepAlive(): boolean {
    return this.core.logandstreamStreamKeepAlive(this.handle()) === 1;
  }

  /** Turns the streaming keep-alive on (true) or off (C ABI 39). Android puts a Bluetooth Classic
   * link into sniff mode once the phone has written nothing to it for 5 s, and a device whose radio
   * accepts sniff (the RN4678) then loses samples; a PC does not sniff a streaming link, and BLE has
   * no sniff mode. It writes DUMMY_COMMAND where the firmware takes it unanswered, otherwise a
   * status read. It sends nothing, and can change at any time. */
  setStreamKeepAlive(on: boolean): void {
    check(this.core.logandstreamSetStreamKeepAlive(this.handle(), on), "protocol");
  }

  /** Whether the first command after a Shimmer3R's handshake waits until the host has written
   * nothing to the device for 2.5 s (C ABI 40). False unless turned on. */
  get firstStreamQuiet(): boolean {
    return this.core.logandstreamFirstStreamQuiet(this.handle()) === 1;
  }

  /** Turns the first command's wait on (true) or off (C ABI 40); a host turns it on for a BLE link
   * on macOS. macOS reads a connected device's name by itself shortly after the app's writes stop,
   * once a link, and a Shimmer3R that is busy then (streaming hard, sending an SD file, just after
   * a logging start) often never answers it, after which no write leaves the Mac. With it on, the
   * first command after a Shimmer3R's handshake, whichever it is, is written once the host has
   * written nothing for 2.5 s; its call changes state at once as it does (a stream's start to
   * STARTING), with no event to say so, and `nextDeadline` is when it goes. Nothing waits once the
   * link has had such a quiet spell, and a Shimmer3 is never held. The name is the first case it
   * covered, a stream's start. It sends nothing, and can change at any time. */
  setFirstStreamQuiet(on: boolean): void {
    check(this.core.logandstreamSetFirstStreamQuiet(this.handle(), on), "protocol");
  }

  /** Whether a stream gets the RealTime channel (C ABI 32), each sample's time on the device's clock
   * in milliseconds since the Unix epoch, last of the channels. False unless turned on. */
  get sensorClockTime(): boolean {
    return this.core.logandstreamSensorClockTime(this.handle()) === 1;
  }

  /** Gives a stream the RealTime channel (true) or not (C ABI 32), as log-and-stream-common's
   * docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute timeline. It sends nothing and
   * takes effect when the channels are next listed (the handshake, a configuration write, an
   * inquiry): before `connect`, for the handshake's channels to have it. The last clock read before
   * the stream (`readRealTimeClock`) anchors it: exact on a Shimmer3R, estimated on a Shimmer3; with
   * none since the clock was last set, the first packet's arrival on the host's clock. Samples are
   * spaced by the device's counter, and wraps a long gap hid are added back from the host's clock
   * (Timestamp is left as the Java driver computes it). `timeline` says how it was placed. */
  setSensorClockTime(on: boolean): void {
    check(this.core.logandstreamSetSensorClockTime(this.handle(), on), "protocol");
  }

  /** How the stream's RealTime values were placed (C ABI 32): where they come from, the first
   * sample's time, its uncertainty, the wraps added back and the exact anchor's wrap margin. Null
   * until a stream's first sample has been placed. */
  get timeline(): Timeline | null {
    return timelineFrom(this.core.logandstreamTimelineValues(this.handle()));
  }

  /** Starts logging to the device's SD card, from READY or while streaming, as the Java driver's
   * startSDLogging: from READY, the device's clock set first, unless the device is known to be
   * logging, then START_LOGGING_ONLY; while streaming, START_LOGGING_ONLY alone, its ACK taken from
   * between two packets. The device then logs on its own, and the state stays as it was. It ends
   * with one LOGGING_RESULT; an acknowledged start does not say the device logs (it does only if it
   * can: an SD card in and usable, not docked), so read its status (`readStatus`). A start the
   * device does not acknowledge ends not complete, and the link is kept. */
  startLogging(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamStartLogging(p, m, w), t);
  }

  /** Stops logging to the device's SD card, from READY or while streaming, as the Java driver's
   * stopSDLogging (STOP_LOGGING_ONLY); it ends as `startLogging` ends. */
  stopLogging(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamStopLogging(p, m, w), t);
  }

  /** Starts streaming and logging to the SD card together, from READY, as the Java driver's
   * ShimmerBluetooth.startDataLogAndStreaming (START_SDBT): it goes as `startStreaming` goes
   * (STARTING, then STREAMING), and its ACK is taken for logging too. The device logs only if it
   * can, so read its status (`readStatus`) to know. */
  startStreamingAndLogging(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamStartStreamingAndLogging(p, m, w), t);
  }

  /** Stops streaming and logging together, as the Java driver's ShimmerBluetooth.stopStreamingAndLogging
   * (STOP_SDBT): while streaming it goes as `stopStreaming` goes; from READY it stops logging
   * alone, and ends as `stopLogging` ends, with one LOGGING_RESULT. */
  stopStreamingAndLogging(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamStopStreamingAndLogging(p, m, w), t);
  }

  /** Runs the firmware's factory self-test, from READY: SET_FACTORY_TEST with the suite, 0
   * everything, 1 the LEDs, 2 the chips, 3 the LEDs in the device's operating states. The everything
   * and chips suites test the SD card by creating, writing, reading and deleting a file on it. The
   * device prints its report on the link as plain text, which the protocol collects; the state is
   * FACTORY_TESTING meanwhile, and a call that needs READY is refused unsent. It ends with one
   * FACTORY_TEST_RESULT, then READY. A suite the firmware does not run (above 3, or the LED states
   * on a Shimmer3R before LogAndStream v1.00.031) fails the protocol. The device's status is read
   * first: a device that is sensing (streaming, or logging to its SD card), which would refuse the
   * test, is not sent it, and the test ends refused, a DISCARDED event saying why; a status read
   * unanswered does not stop the test. */
  startFactoryTest(suite: number, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamStartFactoryTest(p, suite, m, w), t);
  }

  /** Reads the Bluetooth module's version, from READY, as the Java driver's readBtFwVersion
   * (GET_BT_VERSION_STR). It ends with one COMMAND_RESULT, whose message, if complete, is the
   * module's own text, whole (an RN4678's ends in CR LF), or empty if the firmware has none.
   * Unanswered, the protocol fails. */
  readBluetoothModuleVersion(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadBluetoothModuleVersion(p, m, w), t);
  }

  /** Flips the red LED, from READY or while streaming, as the Java driver's toggleLed (TOGGLE_LED).
   * It ends with one COMMAND_RESULT. The device's STATUS says whether the LED is on: to set it, read
   * the status and toggle if it differs. Unanswered, the protocol fails from READY; while
   * streaming, the result is not complete after 2 s and the stream carries on. */
  toggleLed(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamToggleLed(p, m, w), t);
  }

  /** Has the device rewrite the configuration file on its SD card, from READY (UPD_SDLOG_CFG): it
   * does if its configuration has changed since the file was written, it has an SD card in and it
   * is not docked. It ends with one COMMAND_RESULT, not complete if the device refuses it (it does
   * while logging to its SD card). Unanswered, the protocol fails. */
  updateSdLogConfig(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamUpdateSdLogConfig(p, m, w), t);
  }

  // The last small commands (C ABI 21), each from READY; a call in another state is refused
  // unsent, a DISCARDED saying why, and the session goes on.

  /** Sets the link's checksum mode, as the Java driver's writeBtCommsCrcMode (SET_CRC): 0 off, or 1
   * or 2 bytes of CRC on every frame from the device, framed for from the command on. It ends with
   * one COMMAND_RESULT; a mode the firmware does not take ends with one at once, not complete,
   * saying why, and nothing is sent. */
  setCrcMode(mode: number, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSetCrcMode(p, mode, m, w), t);
  }

  /** The link's checksum mode in force: 0 off, or the bytes each frame carries, 1 or 2. */
  get crcMode(): number {
    return this.core.logandstreamCrcMode(this.handle());
  }

  /** The checksum mode the handshake turns on (C ABI 28): 1 unless chosen otherwise. */
  get handshakeCrcMode(): number {
    return this.core.logandstreamHandshakeCrcMode(this.handle());
  }

  /** Chooses the checksum mode the handshake turns on (C ABI 28), for a host that wants the link in
   * its own mode from the start, without a second SET_CRC (`setCrcMode`) after the handshake: 1 byte
   * by default, as the Java driver; 2; or 0 for none, for which the handshake sends SET_CRC 0, as a
   * device whose last link dropped unseen keeps that link's mode.
   *
   * With none, nothing from the device is checked: a damaged data packet is decoded as a good
   * sample, a 0xFF met while finding the next frame can be taken for an ACK (an SD download's too),
   * and a STOP's ACK cannot be told from the stream.
   *
   * The handshake sends SET_CRC only where the firmware has it, 1 or 2 only where it keeps
   * checksums, and 1 byte where it refuses 2; `crcMode` gives the mode in force. Set it before
   * `connect`: a protocol serves one link, and the setting is read when the firmware version
   * arrives in the handshake. It sends nothing. It throws a `RangeError` for anything but 0, 1 or
   * 2, the setting left as it was. */
  setHandshakeCrcMode(mode: number): void {
    if (mode !== 0 && mode !== 1 && mode !== 2) {
      throw new RangeError(`the handshake's checksum mode is 0, 1 or 2, not ${mode}`);
    }
    check(this.core.logandstreamSetHandshakeCrcMode(this.handle(), mode), "protocol");
  }

  /** How many frames from the device failed their checksum on this link: data packets and
   * in-stream replies, each dropped, and replies to commands, reported but not enforced; a damaged
   * frame once. With checksums off nothing is checked, and it does not move. */
  get crcFailures(): number {
    return this.core.logandstreamCrcFailures(this.handle());
  }

  /** Has the device apply its calibration dump again (UPD_CALIB_DUMP), then reads the
   * configuration back as a configuration write does: one CONFIGURATION_RESULT saying how many
   * configuration bytes changed. Not complete if the device refuses it (while logging); refused
   * unsent on a Shimmer3 before LogAndStream v0.6.7. */
  updateCalibrationDump(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamUpdateCalibrationDump(p, m, w), t);
  }

  /** Reads the device's whole configuration memory again and replaces the held configuration with
   * it (C ABI 34): one COMMAND_RESULT (0x8E) saying how many bytes differ from what was held.
   * Nothing is written. READY only; refused unsent on a Shimmer3 before LogAndStream v0.5.4. */
  readConfiguration(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadConfiguration(p, m, w), t);
  }

  /** Sets what the device runs by setting commands, not a configuration write (C ABI 35): the sampling rate in Hz, the three
   * bytes of the enabled-sensors bitmap (the configuration's bytes 3 to 5), the GSR range 0 to 7
   * and the internal expansion power, each left as it is if omitted (a rate not above zero too).
   * Each goes by its own setting command, only if it differs from what the device runs, and then
   * the channels are asked for again: one CONFIGURATION_RESULT. The firmware copies each
   * value into its configuration image, as a configuration write does, and `configuration` is not
   * changed (`readConfiguration` takes it afresh). A device
   * that logs to its SD card refuses them. READY only. */
  writeRunningSettings(
    settings: { rateHz?: number; sensors?: Uint8Array; gsrRange?: number; internalExpPower?: boolean },
    ...t: Times
  ): Output {
    const { rateHz = 0, sensors = new Uint8Array(0), gsrRange = -1, internalExpPower } = settings;
    const power = internalExpPower === undefined ? -1 : internalExpPower ? 1 : 0;
    return this.call((p, m, w) => this.core.logandstreamWriteRunningSettings(p, rateHz, sensors, gsrRange, power, m, w), t);
  }

  /** Asks the device for its channels again, from READY (C ABI 27): INQUIRY alone, as a
   * configuration write's read-back ends, taken in as the handshake takes it (`inquiryResponse`).
   * CONFIGURING meanwhile; then READY, INITIALISED (the channels may have changed) and one
   * COMMAND_RESULT (0x01). Unanswered, the protocol fails, the result first, not complete. */
  inquire(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamInquire(p, m, w), t);
  }

  /** Reads the calibration dump again, from READY (C ABI 27): GET_CALIB_DUMP's pages alone, taken in
   * as the handshake takes them (`calibrationDump`, null until the read is whole). CONFIGURING
   * meanwhile; then READY and one COMMAND_RESULT (0x9A), complete if a whole dump is now held: not
   * for one whose length reads 0xFFFF (an erased calibration memory). Refused unsent, its result at
   * once and not complete, on a Shimmer3 before LogAndStream v0.6.7. Unanswered, the protocol fails,
   * the result first, not complete. */
  readCalibrationDump(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadCalibrationDump(p, m, w), t);
  }

  /** Writes a calibration dump the host built (C ABI 26), from READY, as the Java driver's
   * writeCalibrationDump: the whole dump, in `calibrationDump`'s form (its two length bytes first),
   * in chunks of 128 from address 0 (SET_CALIB_DUMP). The firmware applies it once it has as many
   * bytes as its first two say, to its configuration too, so the configuration and the dump are
   * read back, as `writeCalibration` does: one CONFIGURATION_RESULT, saying how many bytes the
   * device holds other than written. Not complete if the device refuses it (while logging);
   * refused unsent on a Shimmer3 before LogAndStream v0.6.7. No bytes write nothing. Refused unsent
   * too (a result at once, not complete) unless it is 10 to 1024 bytes and its first two say how
   * many follow them, as the firmware takes a dump whole. */
  writeCalibrationDump(data: Uint8Array, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamWriteCalibrationDump(p, data, m, w), t);
  }

  /** Reads `length` bytes of the configuration memory from `offset` (0 its first byte), in chunks
   * of 128 (GET_INFOMEM), leaving `configuration` as it is: one COMMAND_RESULT, and the bytes are
   * then `memoryRead`. A range outside the configuration fails the protocol and is not sent. */
  readConfigurationMemory(offset: number, length: number, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadConfigurationMemory(p, offset, length, m, w), t);
  }

  /** Puts `data` into the device's configuration at `offset` and writes it as
   * `writeConfiguration` writes, ending as it ends. */
  writeConfigurationMemory(offset: number, data: Uint8Array, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamWriteConfigurationMemory(p, offset, data, m, w), t);
  }

  /** Reads `length` bytes of the expansion board's EEPROM from host `offset` (0 to 2031), in
   * chunks of 128 (GET_DAUGHTER_CARD_MEM): one COMMAND_RESULT, and the bytes are then `memoryRead`.
   * A Shimmer3 before LogAndStream v1.00.003 is not sent it. */
  readExpansionBoardMemory(offset: number, length: number, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadExpansionBoardMemory(p, offset, length, m, w), t);
  }

  /** Writes `data` to the expansion board's EEPROM at host `offset`, in chunks of 128
   * (SET_DAUGHTER_CARD_MEM), each acknowledged before the next: one COMMAND_RESULT, not complete if
   * a chunk was refused. Nothing is read back. */
  writeExpansionBoardMemory(offset: number, data: Uint8Array, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamWriteExpansionBoardMemory(p, offset, data, m, w), t);
  }

  /** Programs the board's identity, its SR number (C ABI 24), from READY, as Consensys's factory
   * build does: the whole 16-byte identity page, `[boardId, revision, specialRevision, 0xFF x 13]`
   * (the Java driver's ExpansionBoardDetails.generateExpBrdIdArray), by SET_DAUGHTER_CARD_ID (0x64),
   * then read back and taken into the device. One COMMAND_RESULT (0x64), complete only if the
   * board read back is the one written; an ID of 0 or 255 ends with one at once, not complete, and
   * nothing is sent. The device keeps what it decided from its old board at boot until it
   * restarts. Throws for a value that is not a byte; `srBoards` lists the boards to
   * offer. */
  writeExpansionBoard(boardId: number, revision: number, specialRevision: number, ...t: Times): Output {
    return this.call(
      (p, m, w) => this.core.logandstreamWriteExpansionBoard(p, ...boardValues(boardId, revision, specialRevision), m, w),
      t,
    );
  }

  /** What the last complete read by address read; null before one. */
  get memoryRead(): MemoryRead | null {
    const p = this.handle();
    const bytes = this.core.logandstreamMemoryRead(p);
    if (!bytes) return null;
    const v = this.core.logandstreamMemoryReadValues(p);
    return { command: v[0]!, offset: v[1]!, bytes };
  }

  /** Writes configuration bytes the host built, on any LogAndStream release. Where the release has
   * configuration memory it is `writeConfiguration`. On a Shimmer3 before LogAndStream v0.5.4 the
   * bytes are the settings `editOlderConfiguration` edits, and each setting that changed goes out
   * by its own command, as the Java driver's configureFromClone sends them, then an INQUIRY reads
   * them back. A refusal (NACK) ends the commands there; bytes that change what no command carries
   * are refused unsent. */
  configure(data: Uint8Array, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamConfigure(p, data, m, w), t);
  }

  /** A Shimmer3 before LogAndStream v0.5.4's settings, as its handshake read them by their own
   * commands, to edit and write with `configure`: only the settings and sensors a command carries
   * are offered. Null before the handshake has read them, and on a release with configuration
   * memory (`editConfiguration` is its). */
  editOlderConfiguration(): Configuration | null {
    const c = this.core.logandstreamConfigNewFromOlderDevice(this.handle());
    return c ? new Configuration(this.core, c) : null;
  }

  // The event channel and audio recording (C ABI 22), each from READY; a call in another state
  // is refused unsent, a DISCARDED saying why, and the session goes on. No version says whether a firmware has either, so a host asks: both probes
  // once READY, then the configuration taken afresh (`editConfiguration`), since what they find
  // decides which of its settings the device has.

  /** Asks whether the firmware has the event channel, changing nothing (SET_FEATURE with the event
   * stream off, as a link starts): one EVENT_STREAM_RESULT, complete if the device acknowledged it,
   * and `eventChannel` then answers. A NACK says the firmware has none; firmware older than
   * SET_FEATURE (a Shimmer3 before LogAndStream v1.00.017, a Shimmer3R before v1.00.052) is not
   * sent it, and has none. */
  probeEventChannel(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamProbeEventChannel(p, m, w), t);
  }

  /** Opts this link in to the event channel's records, or out: one EVENT_STREAM_RESULT. Once in,
   * each record comes as an EVENT_RECORD, the inputs' state at the opt-in first, then every button
   * and TTL edge and every loss, whether the device is idle, streaming, logging or sending a file
   * from its card; not during the data-rate test or the factory test, so opt out before either. It
   * lasts for this link only. */
  setEventStream(enabled: boolean, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSetEventStream(p, enabled, m, w), t);
  }

  /** Reads the event channel's status (GET_EVENT_CHANNEL_STATUS): an EVENT_CHANNEL_STATUS when the
   * reply comes. It is sent only once the device has said it has the event channel
   * (`probeEventChannel`); otherwise a DISCARDED says so, at once. */
  readEventChannelStatus(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadEventChannelStatus(p, m, w), t);
  }

  /** Asks whether the firmware records audio: one AUDIO_SUPPORT, and `audio` then answers.
   * LogAndStream v1.01.026 is the first release with it and is not asked: its version says yes, as
   * every earlier release's and every Shimmer3's says no. Only v1.01.025, which the builds before
   * that release report, is sent GET_AUDIO_STATUS: a reply within a second says yes, silence no,
   * and does not fail the protocol. */
  probeAudio(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamProbeAudio(p, m, w), t);
  }

  /** Reads the audio recorder's status (GET_AUDIO_STATUS): an AUDIO_STATUS when the reply comes. It
   * is sent only once the device has said it records audio (`probeAudio`); otherwise a DISCARDED
   * says so, at once. The STATUS event carries the recorder too, in `audioRecording` and
   * `audioFault`, which a device pushes whenever either changes. */
  readAudioStatus(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadAudioStatus(p, m, w), t);
  }

  /** Whether the firmware has the event channel and configuration byte 232, as the device answered
   * `probeEventChannel`; null until it has been asked. */
  get eventChannel(): boolean | null {
    const has = this.core.logandstreamEventChannel(this.handle());
    return has < 0 ? null : has === 1;
  }

  /** Whether the firmware records audio and has configuration byte 233, as `probeAudio` found;
   * null until the device has been asked. */
  get audio(): boolean | null {
    const has = this.core.logandstreamAudio(this.handle());
    return has < 0 ? null : has === 1;
  }

  /** @internal Use `Configuration.applyFirmwareRules()`. The connected device's firmware's checks
   * made on the core's configuration `config`: how many bytes they changed. */
  applyFirmwareRules(config: Handle): number {
    return this.core.logandstreamConfigApplyFirmwareRules(this.handle(), config);
  }

  // The SD card over Bluetooth: a Shimmer3R on LogAndStream v1.01.011 or later. Each call is from
  // READY and ends with one SD_RESULT; a device or path that cannot take it is refused at once,
  // nothing sent. Paths are 1 to 96 characters of printable ASCII, "/" for the card's root. The
  // device refuses them all while it senses, logs or streams, and while docked or on USB.

  /** The card's free and total space (SD_FREE_SPACE): the result's figures are the free and total
   * KiB. The device mounts and reads the card's filesystem, which can take seconds. Unanswered
   * within 20 s, the protocol fails. */
  sdFreeSpace(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSdFreeSpace(p, m, w), t);
  }

  /** Up to 16 entries of a directory from the `start`th (SD_LIST_DIR): the result's entries, and
   * its figures the start and 1 if more follow (ask again from the start plus the entries given).
   * Unanswered within 5 s, the protocol fails. */
  sdListDirectory(path: string, start = 0, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSdListDirectory(p, path, start, m, w), t);
  }

  /** A file's or directory's size and date (SD_FILE_STAT): complete, the result's one entry, named
   * by its path. */
  sdFileInfo(path: string, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSdFileInfo(p, path, m, w), t);
  }

  /** Deletes a file or an empty directory inside data/, or events/ and audio/ on firmware
   * that writes them (SD_DELETE); the device refuses anything
   * else. */
  sdDelete(path: string, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSdDelete(p, path, m, w), t);
  }

  /** Downloads a file from `offset` (0, or the bytes already held, to resume) to its end, in
   * windows of 128 KiB (SD_FILE_READ): TRANSFERRING, each verified run of bytes an SD_DATA in
   * order, a bad block or a stalled window asked for again (three times in a row at most), then the
   * SD_RESULT, complete at the end of the file, its figures the end (where to resume), the
   * windows, the re-reads and the start; then READY. */
  sdDownload(path: string, offset = 0, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSdDownload(p, path, offset, m, w), t);
  }

  /** Stops a download under way (SD_TRANSFER_ABORT): the window's status and the abort's ACK,
   * in either order, or 2 s, end it. */
  sdAbort(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSdAbort(p, m, w), t);
  }

  // The device's names: the brand record in the expansion board's EEPROM. Only a Shimmer3R on
  // LogAndStream v1.01.009 or later, or a Shimmer3 on v1.01.004 or later, has it; on another each
  // call says so at once and sends nothing. From READY.

  /** Reads the name record (GET_DAUGHTER_CARD_MEM): a NAMES_RESULT, and the record is `names`. */
  readNames(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadNames(p, m, w), t);
  }

  /** Writes the names (SET_DAUGHTER_CARD_MEM), then reads them back: a NAMES_RESULT, complete if
   * read back as written. A name the device would not take (`nameProblem`) is refused unsent; the
   * device refuses the write while logging. It takes them at its next Bluetooth start. */
  writeNames(names: Names, ...t: Times): Output {
    return this.call(
      (p, m, w) => this.core.logandstreamWriteNames(p, names.btClassic, names.ble, names.usbProduct, names.usbManufacturer, m, w),
      t,
    );
  }

  /** Writes this hardware's stock names, as `writeNames` does. */
  restoreStockNames(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamRestoreStockNames(p, m, w), t);
  }

  /** Arms (or disarms) the device's reboot when the link drops (SET_FEATURE), so that it takes
   * new names: one-shot, skipped while it is sensing. A COMMAND_RESULT. */
  setRebootOnDisconnect(arm: boolean, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamSetRebootOnDisconnect(p, arm, m, w), t);
  }

  /** The name record last read, or read back after a write; null before. */
  get names(): NameRecord | null {
    const p = this.handle();
    const valid = this.core.logandstreamNamesValid(p);
    if (valid < 0) return null;
    const field = (f: number) => this.core.logandstreamNames(p, f) ?? "";
    return { btClassic: field(0), ble: field(1), usbProduct: field(2), usbManufacturer: field(3), valid: valid === 1 };
  }

  /** The platform that wrote the name record last read (`NamePlatform`, C ABI 47), whether the
   * record is valid or not: recorded by the firmware that wrote the names, never enforced. Null
   * before a record is read. */
  get namesPlatform(): number | null {
    const platform = this.core.logandstreamNamesPlatform(this.handle());
    return platform < 0 ? null : platform;
  }

  /** Why this device's Bluetooth module may not be updated; null if it may (a Shimmer3R on
   * LogAndStream v1.01.022 or later). Not known before the handshake. */
  if820Unsupported(): string | null {
    return this.core.if820Unsupported(this.handle());
  }

  /** `if820Unsupported`'s reason as a code a host acts on (`If820Unsupported` of the package's
   * `/if820`, C ABI 47): `NONE` if the module may be updated, `UNKNOWN` before the handshake,
   * `NOT_SHIMMER3R`, and the two that a firmware update mends, `NOT_LOGANDSTREAM` and
   * `FIRMWARE_TOO_OLD`. */
  if820UnsupportedReason(): number {
    const reason = this.core.if820UnsupportedReason(this.handle());
    if (reason < 0) throw new Error(`the shimmer-host-core library refused the call (${reason})`);
    return reason;
  }

  /** An IF820's version from its banner (`readBluetoothModuleVersion`'s text), e.g. "1.4.18.18";
   * null for another module. */
  if820ModuleVersion(banner: string): string | null {
    return this.core.if820ModuleVersion(this.handle(), banner);
  }

  /** Why this device's Bluetooth module may not take an image (C ABI 48), as `if820Unsupported`,
   * for an image that is a test build when `testBuild`: one needs LogAndStream v1.01.027 or later,
   * the first that names the build the module runs; any other v1.01.022 or later. Null if it may. */
  if820UnsupportedFor(testBuild: boolean): string | null {
    return this.core.if820UnsupportedFor(this.handle(), testBuild);
  }

  /** `if820UnsupportedFor`'s reason as a code (`If820Unsupported`, C ABI 48). */
  if820UnsupportedReasonFor(testBuild: boolean): number {
    const reason = this.core.if820UnsupportedReasonFor(this.handle(), testBuild);
    if (reason < 0) throw new Error(`the shimmer-host-core library refused the call (${reason})`);
    return reason;
  }

  /** The Infineon test build an IF820 runs, from its banner (C ABI 48): "test_249" for
   * `..., build=test_249`, which LogAndStream v1.01.027 and later add. Null for a public release
   * and for another module. */
  if820ModuleBuild(banner: string): string | null {
    return this.core.if820ModuleBuild(this.handle(), banner);
  }

  /** The Bluetooth module's label, as every app shows it (C ABI 48), from
   * `readBluetoothModuleVersion`'s text: "IF820 v1.4.18.18 test_249", "RN4678 v1.23". A text no
   * rule knows comes back as it came, on one line; null for an empty text (no module read). */
  bluetoothModuleLabel(text: string): string | null {
    return this.core.logandstreamBluetoothModuleLabel(this.handle(), text);
  }

  /** The most characters of `field` this device carries (8 for a Shimmer3's BLE prefix). */
  nameLimit(field: NameField): number {
    return this.core.logandstreamNameLimit(this.handle(), field);
  }

  /** Why `text` cannot be `field` on this device: empty, too long, not printable ASCII, a comma;
   * null if it can. */
  nameProblem(field: NameField, text: string): string | null {
    return this.core.logandstreamNameProblem(this.handle(), field, text);
  }

  /** The name `text` makes on this device, e.g. "Acme-2F31-BT" (XXXX before the MAC is known). */
  namePreview(field: NameField, text: string): string {
    return this.core.logandstreamNamePreview(this.handle(), field, text) ?? "";
  }

  /** This hardware's stock name. */
  stockName(field: NameField): string {
    return this.core.logandstreamStockName(this.handle(), field) ?? "";
  }

  /** Where a file downloaded from `cardPath` goes for Consensys to import it ("Import Data From
   * Backup Directory"): `<importStamp>/<the device's MAC, 12 lower-case hex digits>/<cardPath>`,
   * `importStamp` this host's local time as yyyy-MM-dd_HH.mm.ss. Without a MAC, the session
   * folder's device name, else Unknown_Shimmer. Empty for a card path that would leave the folder a
   * host chose (`..`, an empty name, a `\` or a `:` in one, and the like): write no file for it. */
  sdBackupPath(cardPath: string, importStamp: string): string {
    return this.core.logandstreamSdBackupPath(this.handle(), cardPath, importStamp) ?? "";
  }

  /** Where on the card the firmware writes a kind of file beside the data at `dataPath` (C ABI
   * 22): `kind` is an index into `sdCompanionKinds`, and `extension` an index into
   * that kind's extensions, for a data file's companion file ("data/T_1/S-000/001" has
   * "audio/T_1/S-000/001.WAV"); with no extension, a folder's folder, or the file of a kind whose
   * files have the data file's own name ("events/T_1/S-000/001"). Null when `dataPath` is not under
   * data/, and for a kind or an extension there is not. Pairing by path is a first guess: a copied
   * file is paired by its header (`FileRecords.parseEventFile`). */
  sdCompanionPath(dataPath: string, kind: number, extension: number | null = null): string | null {
    return this.core.logandstreamSdCompanionPath(this.handle(), dataPath, kind, extension ?? SD_COMPANION_NO_EXTENSION);
  }

  /** The data path a companion path belongs with ("audio/T_1/S-000/001.AFP" belongs with
   * "data/T_1/S-000/001"); null when `path` is under no kind's root (C ABI 22). */
  sdDataPathForCompanion(path: string): string | null {
    return this.core.logandstreamSdDataPathForCompanion(this.handle(), path);
  }

  /**
   * Reads the battery now, as the Java driver's readBattery: a BATTERY event when the reply comes.
   * While streaming, it comes among the packets; in another state than READY or STREAMING, it is
   * read once the device is READY or streaming again. A read already on its way is not asked for
   * twice.
   */
  readBattery(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadBattery(p, m, w), t);
  }

  /** Reads the device's status now, as the Java driver's readStatusLogAndStream: a STATUS event
   * when the reply comes. As `readBattery`. */
  readStatus(...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamReadStatus(p, m, w), t);
  }

  /** The host lost the link. The protocol then stays DISCONNECTED. */
  linkLost(reason: string, ...t: Times): Output {
    return this.call((p, m, w) => this.core.logandstreamLinkLost(p, reason, m, w), t);
  }

  // --- Queries -------------------------------------------------------------------------------

  get state(): State {
    const code = this.core.logandstreamState(this.handle());
    check(code, "protocol");
    return code as State;
  }

  /** When to call `tick()` next, on the monotonic clock; null if nothing is pending. */
  get nextDeadline(): number | null {
    const deadline = this.core.logandstreamNextDeadline(this.handle());
    return deadline < 0 ? null : deadline;
  }

  /** The sampling rate in Hz, from the handshake; NaN before. */
  get samplingRate(): number {
    return this.core.logandstreamSamplingRate(this.handle());
  }

  /** The columns of every sample, in the order of a SAMPLE's `values`: known from the INITIALISED
   * event on, until the next INITIALISED. Empty before. */
  get channels(): readonly Channel[] {
    return this._channels;
  }

  /** The configuration bytes the device holds, as the handshake or the last write read them back;
   * empty before. See `writeConfiguration`. */
  get configuration(): Uint8Array<ArrayBuffer> {
    return this.core.logandstreamConfiguration(this.handle()) ?? new Uint8Array(0);
  }

  /** The device's calibration dump as the handshake, or the read-back after a configuration or dump
   * write, read it (C ABI 26): its two length bytes, then as many bytes as they say, as the device
   * sent them; a copy. What `writeCalibrationDump` takes. Null while no complete dump is held: on a
   * Shimmer3 before LogAndStream v0.6.7, which has none; before the handshake reads it; from a
   * write's start until its read-back has read it again; and when its length reads 0xFFFF (an
   * erased calibration memory) or more than is read, which leaves the dump unapplied. */
  get calibrationDump(): Uint8Array<ArrayBuffer> | null {
    return this.core.logandstreamCalibrationDump(this.handle());
  }

  /** The last inquiry reply, the handshake's or the one after a configuration write (C ABI 26): its
   * payload after the response's opcode (0x02), without the link's checksum; a copy. That is the
   * divider (2 bytes, least significant first), the sensors' configuration bytes (4 on a Shimmer3,
   * 7 on a Shimmer3R), the channel count, the buffer size, then the channel IDs in packet order.
   * Null before an inquiry is answered. */
  get inquiryResponse(): Uint8Array<ArrayBuffer> | null {
    return this.core.logandstreamInquiryResponse(this.handle());
  }

  /** The last inquiry reply's channel IDs, in the order of the data packet, as the core read them
   * (C ABI 26): empty for a device with no sensor on, null before an inquiry is answered. */
  get inquiryChannelIds(): number[] | null {
    const ids = this.core.logandstreamInquiryChannelIds(this.handle());
    return ids ? Array.from(ids) : null;
  }

  /** The last status the device sent, the reply to a GET_STATUS or one it pushed unasked (C ABI 26):
   * its status bytes as received, without the frame's ACK, 0x8A and 0x71 or the link's checksum (1
   * byte on a Shimmer3, 2 on a Shimmer3R from LogAndStream v1.00.024); a copy. Null before a
   * status. It is the latest status received by the last call that gave the core input, not
   * necessarily the STATUS event being handled: two statuses in one receive (a read's reply and a
   * push in one notification) are two STATUS events, and while the first is handled this, and
   * `statusPushed`, are already the second's. */
  get statusBytes(): Uint8Array<ArrayBuffer> | null {
    return this.core.logandstreamStatusBytes(this.handle());
  }

  /** Whether the last status (`statusBytes`) was pushed by the firmware unasked (true), or answered a
   * GET_STATUS the core sent (false): the handshake's, `readStatus`'s, the factory test's or the 5 s
   * keep-alive's. Null before a status. The core tells them by when they come: a status that
   * arrives while a GET_STATUS is awaited is taken as its reply, and one that arrives when none is
   * awaited as pushed, even the late reply to a read the core gave up waiting for. */
  get statusPushed(): boolean | null {
    const pushed = this.core.logandstreamStatusPushed(this.handle());
    return pushed < 0 ? null : pushed === 1;
  }

  /** The configuration bytes the firmware rewrites itself on a write (the Bluetooth MAC address
   * and the SD configuration-file flag's bit), for this device's layout: a read-back that differs
   * from what was written only there is no fault. Empty before the handshake. */
  get configRewrittenRanges(): RewrittenRange[] {
    const p = this.handle();
    const ranges: RewrittenRange[] = [];
    for (let i = 0; i < this.core.logandstreamConfigRewrittenRangeCount(p); i++) {
      ranges.push({
        start: this.core.logandstreamConfigRewrittenRangeStart(p, i),
        length: this.core.logandstreamConfigRewrittenRangeLength(p, i),
        mask: this.core.logandstreamConfigRewrittenRangeMask(p, i),
      });
    }
    return ranges;
  }

  /** The device's Bluetooth MAC address from its configuration, as the Java driver gives it: 12
   * upper-case hex digits, e.g. "E747AA7D2F31". Null before the handshake has read the
   * configuration, and for a unit not provisioned (all 0xFF). */
  get macAddress(): string | null {
    return this.core.logandstreamMacAddress(this.handle());
  }

  /** The device's calibrations, as the handshake read them over each sensor's defaults: one for
   * every inertial sensor and range it has, by the calibration dump's sensor ID then range;
   * empty before the handshake. Listed afresh each time: a calibration write is read back. */
  get calibrations(): Calibration[] {
    const p = this.handle();
    const out: Calibration[] = [];
    const n = this.core.logandstreamCalibrationCount(p);
    for (let i = 0; i < n; i++) {
      const v = this.core.logandstreamCalibrationValues(p, i);
      out.push({
        sensorId: this.core.logandstreamCalibrationSensorId(p, i),
        range: this.core.logandstreamCalibrationRange(p, i),
        sensor: this.core.logandstreamCalibrationSensorKey(p, i) ?? "",
        rangeLabel: this.core.logandstreamCalibrationRangeLabel(p, i) ?? "",
        inForce: calibrationValuesFrom(v, 0),
        defaults: calibrationValuesFrom(v, 15),
        own: v[30] === 1,
        source: v[31] as CalibrationSource,
        calibratedAtMs: v[32]!,
      });
    }
    return out;
  }

  /** What to tell a person about the device's calibrations (C ABI 30), as the Java driver warns of
   * them: each warning's `key`, stable for a host to tell them apart, and its `message`. Today there
   * is one, "stale_ln_accel_default": a Shimmer3 whose own low-noise accel calibration is the
   * pre-2025 default record (offset 2253 and sensitivity 92 on every axis, with the Kionix
   * alignment), which reads about 17 % high. The record stays in force, so decoded values are
   * unchanged: show the warning once a connection, and let the user recalibrate. Empty before the
   * handshake; found afresh each time. */
  get calibrationWarnings(): CalibrationWarning[] {
    const p = this.handle();
    const out: CalibrationWarning[] = [];
    for (let i = 0, n = this.core.logandstreamCalibrationWarningCount(p); i < n; i++) {
      out.push({ key: this.core.logandstreamCalibrationWarningKey(p, i) ?? "", message: this.core.logandstreamCalibrationWarning(p, i) ?? "" });
    }
    return out;
  }

  /** The device's hardware, firmware and expansion board; null before the handshake has read them. */
  get deviceIdentity(): DeviceIdentity | null {
    const p = this.handle();
    const items: number[] = [];
    for (let item = 1; item <= DEVICE_ITEMS; item++) items.push(this.core.logandstreamDevice(p, item));
    if (items.some((v) => v < 0)) return null;
    const [hardwareVersion, firmwareIdentifier, firmwareMajor, firmwareMinor, firmwareInternal, ...board] = items;
    return {
      hardwareVersion: hardwareVersion!,
      firmwareIdentifier: firmwareIdentifier!,
      firmwareMajor: firmwareMajor!,
      firmwareMinor: firmwareMinor!,
      firmwareInternal: firmwareInternal!,
      expansionBoardId: board[0]!,
      expansionBoardRevision: board[1]!,
      expansionBoardSpecial: board[2]!,
    };
  }

  /** The configuration the device holds (`configuration`), to edit as the Java driver changes it;
   * null before the handshake has read it. It does not depend on this protocol afterwards; write its
   * bytes with `writeConfiguration`, and close it when done. It offers the event channel's settings
   * (configuration byte 232) and audio recording's (byte 233) only where the device had said it has
   * them when this was called: probe first (`probeEventChannel`, `probeAudio`), then take it
   * afresh. */
  editConfiguration(): Configuration | null {
    const c = this.core.logandstreamConfigNewFromDevice(this.handle());
    return c ? new Configuration(this.core, c) : null;
  }

  /** Where a channel is in a SAMPLE's `values`; throws if there is none. */
  channelIndex(name: string, format: Format = Format.CALIBRATED): number {
    const i = this._channels.findIndex((c) => c.name === name && c.format === format);
    if (i < 0) throw new RangeError(`${name} (${nameOf(Format, format).toLowerCase()}) is not a channel`);
    return i;
  }

  /** Frees the core's protocol. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.p) {
      this.core.logandstreamFree(this.p);
      this.p = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): Handle {
    if (!this.p) throw new Error("this LogAndStreamProtocol is closed");
    return this.p;
  }

  private call(f: (p: Handle, mono: number, wall: number) => number, [mono, wall]: Times): Output {
    const p = this.handle();
    const m = Math.floor(mono ?? monotonicMs());
    const w = Math.floor(wall ?? wallMs());
    check(f(p, m, w), "protocol");
    return this.drain(p);
  }

  /** Everything the last call produced: every write, then every event. */
  private drain(p: Handle): Output {
    const writes: Uint8Array<ArrayBuffer>[] = [];
    for (let w = this.core.logandstreamNextWrite(p); w; w = this.core.logandstreamNextWrite(p)) writes.push(w);
    const events: Event[] = [];
    for (let kind = this.core.logandstreamNextEvent(p); kind !== 0; kind = this.core.logandstreamNextEvent(p)) {
      events.push(this.event(p, kind));
    }
    return { writes, events };
  }

  private values(p: Handle): Float64Array {
    return this.core.logandstreamEventValues(p);
  }

  private message(p: Handle): string {
    return this.core.logandstreamEventText(p) ?? "";
  }

  private event(p: Handle, kind: number): Event {
    switch (kind) {
      case EventType.STATE_CHANGED:
        return { type: kind, state: this.core.logandstreamEventState(p) as State };
      case EventType.SAMPLE: {
        const values = this.values(p);
        return { type: kind, values, packet: this.core.logandstreamEventPacket(p) ?? new Uint8Array(0) };
      }
      case EventType.DATA_RATE_PROGRESS:
        return { type: kind, values: this.values(p) };
      case EventType.DATA_RATE_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.CONFIGURATION_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.LOGGING_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.FACTORY_TEST_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.FACTORY_TEST_REPORT_TEXT:
        return { type: kind, message: this.message(p) };
      case EventType.COMMAND_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.SD_RESULT: {
        const entries = Array.from({ length: this.core.logandstreamSdEntryCount(p) }, (_, i) => ({
          name: this.core.logandstreamSdEntryName(p, i) ?? "",
          values: this.core.logandstreamSdEntryValues(p, i),
        }));
        return { type: kind, values: this.values(p), entries, message: this.message(p) };
      }
      case EventType.NAMES_RESULT:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.SD_DATA: {
        const values = this.values(p);
        return { type: kind, values, offset: values[0]!, bytes: this.core.logandstreamEventPacket(p) ?? new Uint8Array(0) };
      }
      case EventType.BATTERY: {
        const values = this.values(p);
        return { type: kind, values, battery: batteryFrom(values), message: this.message(p) };
      }
      case EventType.STATUS:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.REAL_TIME_CLOCK: {
        const values = this.values(p);
        return { type: kind, values, realTimeClockMs: values[0]! };
      }
      case EventType.EVENT_STREAM_RESULT:
      case EventType.EVENT_RECORD:
      case EventType.EVENT_CHANNEL_STATUS:
      case EventType.AUDIO_SUPPORT:
      case EventType.AUDIO_STATUS:
        return { type: kind, values: this.values(p), message: this.message(p) };
      case EventType.INITIALISED:
        this._channels = this.readChannels(p);
        return { type: kind, message: this.message(p) };
      case EventType.ERROR:
      case EventType.DISCARDED:
      case EventType.LINK_LOST:
        return { type: kind, message: this.message(p) };
      default:
        throw new Error(`unknown event kind ${kind} from the shimmer-host-core library`);
    }
  }

  private readChannels(p: Handle): Channel[] {
    const channels: Channel[] = [];
    for (let i = 0, n = this.core.logandstreamChannelCount(p); i < n; i++) {
      channels.push({
        name: this.core.logandstreamChannelName(p, i) ?? "",
        format: this.core.logandstreamChannelFormat(p, i) as Format,
        units: this.core.logandstreamChannelUnits(p, i) ?? "",
      });
    }
    return channels;
  }
}
