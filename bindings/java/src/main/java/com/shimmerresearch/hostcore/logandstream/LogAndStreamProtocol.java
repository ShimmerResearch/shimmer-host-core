package com.shimmerresearch.hostcore.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.Channel;
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
 * device model behind it, from the shimmer-host-core library: the same implementation every
 * platform uses, here through its C ABI.
 * <p>
 * The host owns the transport and the clocks. It calls {@link #connect} once the link is open,
 * passes every received chunk to {@link #receive}, and calls {@link #tick} when
 * {@link #nextDeadline()} is due. Each call returns what to write to the device and the events to
 * deliver. Nothing here blocks, starts a thread or calls back into the host.
 * <p>
 * Every call takes the time on two clocks: {@code monotonicMs} from a clock that never jumps
 * ({@link #monotonicNowMs()}), which the timeouts use, and {@code wallMs} from the wall clock
 * ({@link System#currentTimeMillis()}), which sets the device's clock and stamps each sample.
 * <p>
 * Not thread-safe: one thread at a time. One object serves one link; {@link #close()} it when done.
 */
public final class LogAndStreamProtocol implements AutoCloseable {

	private static final State[] STATES = State.values();

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mProtocol;
	private List<Channel> mChannels = Collections.emptyList();

	public LogAndStreamProtocol() {
		mProtocol = mLib.shimmer_host_core_logandstream_new();
	}

	/** The core library's version, e.g. "0.1.0". */
	public static String libraryVersion() {
		return NativeLibrary.Holder.LIB.shimmer_host_core_version();
	}

	/** Milliseconds on a clock that never jumps, for the {@code monotonicMs} arguments. */
	public static long monotonicNowMs() {
		return System.nanoTime() / 1_000_000L;
	}

	// --- Calls from the host ---------------------------------------------------------------------

	/** Call once the link is open. The handshake starts from {@link #tick} once the link is quiet. */
	public Output connect(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_connect(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/** Bytes received from the device, in the order they arrived. */
	public Output receive(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_receive(protocol(), bytes, bytes.length, monotonicMs, wallMs));
		return drain();
	}

	/** Starts the handshake once the link is quiet, and fires a command timeout if one is due. */
	public Output tick(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_tick(protocol(), monotonicMs, wallMs));
		return drain();
	}

	public Output startStreaming(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_start_streaming(protocol(), monotonicMs, wallMs));
		return drain();
	}

	public Output stopStreaming(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_stop_streaming(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Runs the firmware's data-rate test for {@code durationMs}, from {@link State#READY}: the device
	 * sends test packets as fast as the link carries them, and the core counts what arrives, to
	 * measure the link itself. The state is {@link State#TESTING} meanwhile.
	 * {@link Event.Type#DATA_RATE_PROGRESS} events come every 250 ms, then exactly one
	 * {@link Event.Type#DATA_RATE_RESULT}, and the state is READY again. The device refuses the
	 * test while it is logging to its SD card: a result that is not complete.
	 */
	public Output startDataRateTest(int durationMs, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_start_data_rate_test(protocol(), durationMs, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Sets the sampling rate, from {@link State#READY}, as the Java driver's
	 * writeShimmerAndSensorsSamplingRate does: corrected to a rate the device's clock divides to, with
	 * every sensor's own rate re-derived so that each enabled sensor keeps up. The changed
	 * configuration is written, read back and taken in, the state {@link State#CONFIGURING}
	 * meanwhile; then an {@link Event.Type#INITIALISED} (the channels may have changed: see
	 * {@link #getChannels()}), exactly one {@link Event.Type#CONFIGURATION_RESULT}, and READY again.
	 * The device refuses a configuration while it is logging to its SD card: a result that is not
	 * complete.
	 */
	public Output setSamplingRate(double rateHz, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_set_sampling_rate(protocol(), rateHz, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Writes configuration bytes the host built, from {@link State#READY}, as the Java driver's
	 * writeConfigBytes does: the device's whole configuration ({@link #getConfiguration()}) with the
	 * host's changes in it, such as a ShimmerObject's configBytesGenerate after configBytesParse of
	 * those bytes. Written, read back and reported as {@link #setSamplingRate}. Bytes of another length
	 * than the device's configuration fail the protocol, as an argument a call does not take does.
	 */
	public Output writeConfiguration(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_write_configuration(protocol(), bytes, bytes.length, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Writes the two ExG chips' registers, from {@link State#READY}, as the Java driver's
	 * writeEXGConfiguration does: 20 bytes, chip 1's ten then chip 2's (configuration bytes 10-29, as
	 * a {@link Configuration} edits them). Each chip that differs from the device's is sent, then the
	 * configuration is read back and reported as {@link #setSamplingRate}. Another length fails the
	 * protocol, as an argument a call does not take does.
	 */
	public Output writeExgRegisters(byte[] registers, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_write_exg_registers(protocol(), registers, registers.length, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Writes one sensor's calibration at one range, from {@link State#READY}, as the Java driver writes
	 * one: its sensor ID and range, then the offset (3 values), sensitivity (3) and alignment (9, by
	 * rows). The device's whole calibration dump, with that one set, is written, read back and reported
	 * as {@link #setSamplingRate}. A calibration the device has no place for, or a value that is not a
	 * number, ends with a {@link Event.Type#CONFIGURATION_RESULT} that is not complete, and nothing is
	 * written.
	 *
	 * @throws IllegalArgumentException if the arrays are not 3, 3 and 9 values long
	 */
	public Output writeCalibration(int sensorId, int range, double[] offset, double[] sensitivity, double[] alignment,
			long monotonicMs, long wallMs) {
		checkCalibration(offset, sensitivity, alignment);
		check(mLib.shimmer_host_core_logandstream_write_calibration(protocol(), sensorId, range, offset, sensitivity, alignment,
				monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads the device's clock, from {@link State#READY}, as the Java driver's readRealTimeClock: a
	 * {@link Event.Type#REAL_TIME_CLOCK} event when the reply comes.
	 */
	public Output readRealTimeClock(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_real_time_clock(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Sets the device's clock to the wall clock, from {@link State#READY}, as the handshake does (the
	 * Java driver's writeRealTimeClock).
	 */
	public Output setRealTimeClock(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_set_real_time_clock(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Sets the device's clock to {@code atMs}, milliseconds since the Unix epoch, from
	 * {@link State#READY} (C ABI 27), as the Java driver's writeRealWorldClock(long) writes a time it
	 * is given: SET_RWC with that time in the device's ticks. It goes as {@link #setRealTimeClock}
	 * goes: no event; unanswered, the protocol fails.
	 *
	 * @throws IllegalArgumentException for a time before the epoch; nothing is sent
	 */
	public Output setRealTimeClockAt(long atMs, long monotonicMs, long wallMs) {
		if (atMs < 0) {
			throw new IllegalArgumentException("setRealTimeClockAt(" + atMs + "): a time is milliseconds since the Unix epoch, from 0");
		}
		check(mLib.shimmer_host_core_logandstream_set_real_time_clock_at(protocol(), atMs, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Whether the protocol sets the device's clock on its own (C ABI 27), as the Java driver does: at
	 * the handshake (unless the device is logging) and before a logging start from READY. True unless
	 * turned off.
	 */
	public boolean isAutoClock() {
		return mLib.shimmer_host_core_logandstream_auto_clock(protocol()) == 1;
	}

	/**
	 * Turns the protocol's own clock setting off (false) or back on (C ABI 27). Off, the device's clock
	 * is set only by {@link #setRealTimeClock} and {@link #setRealTimeClockAt}. It sends nothing, can
	 * change at any time, and takes effect at the next handshake or logging start: before
	 * {@link #connect}, for the handshake to leave the clock alone.
	 */
	public void setAutoClock(boolean on) {
		check(mLib.shimmer_host_core_logandstream_set_auto_clock(protocol(), on ? 1 : 0));
	}

	/**
	 * Whether the protocol keeps a quiet READY link awake (C ABI 38), as the Java driver's status
	 * timer does: GET_STATUS once the link has carried nothing for 5 s, never while the device logs to
	 * its SD card. True unless turned off.
	 */
	public boolean isKeepAlive() {
		return mLib.shimmer_host_core_logandstream_keep_alive(protocol()) == 1;
	}

	/**
	 * Turns the keep-alive off (false) or back on (C ABI 38). A byte stream (Bluetooth Classic, USB)
	 * slows when it is left quiet, and its next command could miss its time; BLE does not, so a BLE
	 * link turns it off. A status asked for ({@link #readStatus}) is read either way. It sends
	 * nothing, and can change at any time.
	 */
	public void setKeepAlive(boolean on) {
		check(mLib.shimmer_host_core_logandstream_set_keep_alive(protocol(), on ? 1 : 0));
	}

	/**
	 * Whether the protocol writes to the device every 2 s while streaming (C ABI 39), so that the link
	 * never goes quiet from the host's side. False unless turned on.
	 */
	public boolean isStreamKeepAlive() {
		return mLib.shimmer_host_core_logandstream_stream_keep_alive(protocol()) == 1;
	}

	/**
	 * Turns the streaming keep-alive on (true) or off (C ABI 39). Android puts a Bluetooth Classic link
	 * into sniff mode once the phone has written nothing to it for 5 s, data from the device not
	 * counting, and a device whose radio accepts sniff (the RN4678) then loses samples: an Android
	 * Classic link turns it on. A PC does not sniff a streaming link, and BLE has no sniff mode. It
	 * writes DUMMY_COMMAND where the firmware takes it unanswered, otherwise a status read, whose
	 * reply is a STATUS event. It sends nothing, and can change at any time.
	 */
	public void setStreamKeepAlive(boolean on) {
		check(mLib.shimmer_host_core_logandstream_set_stream_keep_alive(protocol(), on ? 1 : 0));
	}

	/**
	 * Whether the first command after a Shimmer3R's handshake waits until the host has written
	 * nothing to the device for 2.5 s (C ABI 40). False unless turned on.
	 */
	public boolean isFirstStreamQuiet() {
		return mLib.shimmer_host_core_logandstream_first_stream_quiet(protocol()) == 1;
	}

	/**
	 * Turns the first command's wait on (true) or off (C ABI 40): a BLE link on macOS turns it on.
	 * macOS reads a connected device's name by itself shortly after the app's writes stop, once a
	 * link, and a Shimmer3R that is busy then (streaming hard, sending an SD file, just after a
	 * logging start) often never answers it, after which no write leaves the Mac. With it on, the
	 * first command after a Shimmer3R's handshake, whichever it is, is written once the host has
	 * written nothing for 2.5 s; its call changes state at once as it does (a stream's start to
	 * STARTING), with no event to say so, and nextDeadline() is when it goes. Nothing waits once the
	 * link has had such a quiet spell, and a Shimmer3 is never held. The name is the first case it
	 * covered, a stream's start. It sends nothing, and can change at any time.
	 */
	public void setFirstStreamQuiet(boolean on) {
		check(mLib.shimmer_host_core_logandstream_set_first_stream_quiet(protocol(), on ? 1 : 0));
	}

	/**
	 * Whether a Bluetooth stream gets the RealTime channel (C ABI 32), as {@link #setSensorClockTime}
	 * left it. False unless turned on.
	 */
	public boolean isSensorClockTime() {
		return mLib.shimmer_host_core_logandstream_sensor_clock_time(protocol()) == 1;
	}

	/**
	 * Gives a Bluetooth stream the RealTime channel (true), or not (false, the default) (C ABI 32):
	 * each sample's time on the device's clock, calibrated, in ms since 1970, the last of the
	 * {@link #getChannels() channels}, as log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md
	 * (section 7.1) places a stream on an absolute timeline. It sends nothing, and takes effect when
	 * the channels are next listed (the handshake's INITIALISED, and after a configuration write or an
	 * inquiry): set it before {@link #connect}.
	 * <p>
	 * The last clock read before the stream ({@link #readRealTimeClock}) anchors it: exactly on a
	 * Shimmer3R, whose packet timestamp is the low 24 bits of that clock; estimated on a Shimmer3, from
	 * the read's midpoint; and, with no read since the clock was last set or a status saying it was
	 * never set, on the first packet's arrival on the host's clock. Samples are spaced by the device's
	 * counter in every case, and a gap longer than half the counter's period has its hidden wraps added
	 * back from the host's clock. {@link #getTimeline()} says how the stream was placed. The Timestamp
	 * channel is left as the Java driver computes it.
	 */
	public void setSensorClockTime(boolean on) {
		check(mLib.shimmer_host_core_logandstream_set_sensor_clock_time(protocol(), on ? 1 : 0));
	}

	/**
	 * How the stream's RealTime values were placed (C ABI 32; see {@link #setSensorClockTime}), afresh
	 * each call: its source, its first sample's time, the uncertainty, the wraps added back, exact
	 * only the wrap margin, and (C ABI 37) the device's clock against the host's. Null before a stream, for a stream without the RealTime channel, and from
	 * each stream's start until its first sample is placed; a stream's is kept after it stops, until
	 * the next starts.
	 */
	public Timeline getTimeline() {
		IntByReference count = new IntByReference();
		Pointer values = mLib.shimmer_host_core_logandstream_timeline_values(protocol(), count);
		return values == null ? null : Timeline.of(values.getDoubleArray(0, count.getValue()));
	}

	/**
	 * Starts logging to the device's SD card, from {@link State#READY} or while streaming, as the
	 * Java driver's startSDLogging: from READY, the device's clock set first, unless the device is
	 * known to be logging, then START_LOGGING_ONLY; while streaming, START_LOGGING_ONLY alone, its
	 * ACK taken from between two packets. The device then logs on its own, and the state stays as
	 * it was. It ends with one {@link Event.Type#LOGGING_RESULT}; an acknowledged start does not
	 * say the device logs (it does only if it can: an SD card in and usable, not docked), so read
	 * its status ({@link #readStatus}). A start the device does not acknowledge ends not complete,
	 * and the link is kept.
	 */
	public Output startLogging(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_start_logging(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Stops logging to the device's SD card, from {@link State#READY} or while streaming, as the Java
	 * driver's stopSDLogging (STOP_LOGGING_ONLY); it ends as {@link #startLogging} ends.
	 */
	public Output stopLogging(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_stop_logging(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Starts streaming and logging to the SD card together, from {@link State#READY}, as the Java
	 * driver's ShimmerBluetooth.startDataLogAndStreaming (START_SDBT): it goes as {@link #startStreaming}
	 * goes (STARTING, its ACK, then STREAMING; unanswered, the protocol fails), and its ACK is taken for
	 * logging too. The firmware starts each of the two it can and says nothing more, so read the
	 * device's status ({@link #readStatus}) to know whether it logs.
	 */
	public Output startStreamingAndLogging(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_start_streaming_and_logging(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Stops whichever of streaming and logging runs, as the Java driver's
	 * ShimmerBluetooth.stopStreamingAndLogging (STOP_SDBT): while streaming it goes as
	 * {@link #stopStreaming} goes; from {@link State#READY} it stops logging alone, and ends as
	 * {@link #stopLogging} ends, with one {@link Event.Type#LOGGING_RESULT}.
	 */
	public Output stopStreamingAndLogging(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_stop_streaming_and_logging(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Runs the firmware's factory self-test, from {@link State#READY}: SET_FACTORY_TEST with the suite,
	 * 0 everything, 1 the LEDs, 2 the chips, 3 the LEDs in the device's operating states. The everything
	 * and chips suites test the SD card by creating, writing, reading and deleting a file on it. The
	 * device prints its report on the link as plain text, which the protocol collects; the state is
	 * {@link State#FACTORY_TESTING} meanwhile, and a call that needs READY is refused unsent. It ends
	 * with one {@link Event.Type#FACTORY_TEST_RESULT}, then READY. A suite the firmware does not run
	 * (above 3, or the LED states on a Shimmer3R before LogAndStream v1.00.031) fails the protocol.
	 * <p>
	 * The device's status is read first (GET_STATUS): a device that is sensing (streaming, or logging to
	 * its SD card) would refuse the test, so it is not sent, a {@link Event.Type#DISCARDED} says why, and
	 * the test ends refused. A status read that goes unanswered does not stop the test.
	 */
	public Output startFactoryTest(int suite, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_start_factory_test(protocol(), suite, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads the Bluetooth module's version, from {@link State#READY}, as the Java driver's
	 * readBtFwVersion (GET_BT_VERSION_STR). It ends with one {@link Event.Type#COMMAND_RESULT}, whose
	 * message, if complete, is the module's own text, whole (an RN4678's ends in CR LF), or empty if
	 * the firmware has none. Unanswered, the protocol fails.
	 */
	public Output readBluetoothModuleVersion(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_bluetooth_module_version(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Flips the red LED, from {@link State#READY} or while streaming, as the Java driver's toggleLed
	 * (TOGGLE_LED). It ends with one {@link Event.Type#COMMAND_RESULT}. The device's
	 * {@link Event.Type#STATUS} says whether the LED is on: to set it, read the status and toggle if it
	 * differs. Unanswered, the protocol fails from READY; while streaming, the result is not complete
	 * after 2 s and the stream carries on.
	 */
	public Output toggleLed(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_toggle_led(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Has the device rewrite the configuration file on its SD card, from {@link State#READY}
	 * (UPD_SDLOG_CFG): it does if its configuration has changed since the file was written, it has an
	 * SD card in and it is not docked. It ends with one {@link Event.Type#COMMAND_RESULT}, not
	 * complete if the device refuses it (it does while logging to its SD card). Unanswered, the
	 * protocol fails.
	 */
	public Output updateSdLogConfig(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_update_sd_log_config(protocol(), monotonicMs, wallMs));
		return drain();
	}

	// --- The last small commands --------------------------------------------------------------------
	//
	// Each from READY; a call in another state is refused unsent, a DISCARDED saying why, and the
	// session goes on.

	/**
	 * Sets the link's checksum mode, as the Java driver's writeBtCommsCrcMode (SET_CRC): 0 off, or 1
	 * or 2 bytes of CRC on every frame from the device, framed for from the command on. It ends with
	 * one {@link Event.Type#COMMAND_RESULT}; a mode the firmware does not take ends with one at once,
	 * not complete, saying why, and nothing is sent.
	 */
	public Output setCrcMode(int mode, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_set_crc_mode(protocol(), mode, monotonicMs, wallMs));
		return drain();
	}

	/** The link's checksum mode in force: 0 off, or the bytes each frame carries, 1 or 2. */
	public int getCrcMode() {
		return mLib.shimmer_host_core_logandstream_crc_mode(protocol());
	}

	/** The checksum mode the handshake turns on (C ABI 28): 1 unless chosen otherwise. */
	public int getHandshakeCrcMode() {
		return mLib.shimmer_host_core_logandstream_handshake_crc_mode(protocol());
	}

	/**
	 * Chooses the checksum mode the handshake turns on (C ABI 28), for a host that wants the link in its
	 * own mode from the start, without a second SET_CRC ({@link #setCrcMode}) after the handshake: 1 byte
	 * by default, as initializeShimmer3or3R; 2; or 0 for none, for which the handshake sends SET_CRC 0,
	 * as disableBtCommsCrc, since a device whose last link dropped unseen keeps that link's mode.
	 * <p>
	 * With none, nothing from the device is checked: a damaged data packet is decoded as a good sample, a
	 * 0xFF met while finding the next frame can be taken for an ACK (an SD download's too), and a STOP's
	 * ACK cannot be told from the stream.
	 * <p>
	 * The handshake sends SET_CRC only where the firmware has it, 1 or 2 only where it keeps checksums,
	 * and 1 byte where it refuses 2; {@link #getCrcMode} gives the mode in force. Set it before
	 * {@link #connect}: a protocol serves one link, and the setting is read when the firmware version
	 * arrives in the handshake. It sends nothing.
	 *
	 * @throws IllegalArgumentException for a mode other than 0, 1 or 2; the setting is left as it was
	 */
	public void setHandshakeCrcMode(int mode) {
		checkHandshakeCrcMode(mode);
		check(mLib.shimmer_host_core_logandstream_set_handshake_crc_mode(protocol(), mode));
	}

	static void checkHandshakeCrcMode(int mode) {
		if (mode < 0 || mode > 2) {
			throw new IllegalArgumentException("setHandshakeCrcMode(" + mode + "): the handshake's checksum mode is 0, 1 or 2");
		}
	}

	/**
	 * How many frames from the device failed their checksum on this link: data packets and in-stream
	 * replies, each dropped, and replies to commands, reported but not enforced; a damaged frame
	 * once. With checksums off nothing is checked, and it does not move.
	 */
	public long getCrcFailures() {
		return mLib.shimmer_host_core_logandstream_crc_failures(protocol());
	}

	/**
	 * Has the device apply its calibration dump again (UPD_CALIB_DUMP), to its configuration bytes
	 * and SD header, then reads the configuration back as a configuration write does: CONFIGURING,
	 * INITIALISED, one {@link Event.Type#CONFIGURATION_RESULT} saying how many configuration bytes
	 * changed, and READY. Not complete if the device refuses it (while logging); refused unsent on a
	 * Shimmer3 before LogAndStream v0.6.7.
	 */
	public Output updateCalibrationDump(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_update_calibration_dump(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Asks the device for its channels again, from READY (C ABI 27): INQUIRY alone, as a configuration
	 * write's read-back ends and as the Java driver's inquiry asks, taken in as the handshake takes it
	 * ({@link #getInquiryResponse()}). CONFIGURING meanwhile; then READY, INITIALISED (the channels may
	 * have changed) and one {@link Event.Type#COMMAND_RESULT} (0x01). Unanswered, the protocol fails,
	 * the result first, not complete.
	 */
	public Output inquire(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_inquire(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads the calibration dump again, from READY (C ABI 27): GET_CALIB_DUMP's pages alone, as the Java
	 * driver's readCalibrationDump reads them, taken in as the handshake takes them
	 * ({@link #getCalibrationDump()}, null until the read is whole). CONFIGURING meanwhile; then READY
	 * and one {@link Event.Type#COMMAND_RESULT} (0x9A), complete if a whole dump is now held: not for one
	 * whose length reads 0xFFFF (an erased calibration memory). Refused unsent, its result at once and
	 * not complete, on a Shimmer3 before LogAndStream v0.6.7. Unanswered, the protocol fails, the result
	 * first, not complete.
	 */
	public Output readCalibrationDump(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_calibration_dump(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Writes a calibration dump the host built (C ABI 26), from READY, as the Java driver's
	 * writeCalibrationDump: the whole dump, in {@link #getCalibrationDump()}'s form (its two length
	 * bytes first), in chunks of 128 from address 0 (SET_CALIB_DUMP). The firmware applies it once it
	 * has as many bytes as its first two say, to its configuration too, so the configuration and the
	 * dump are read back, as {@link #writeCalibration} does: CONFIGURING, INITIALISED, one
	 * {@link Event.Type#CONFIGURATION_RESULT} saying how many bytes the device holds other than
	 * written, and READY. Not complete if the device refuses it (while logging); refused unsent on a
	 * Shimmer3 before LogAndStream v0.6.7. No bytes write nothing. Refused unsent too (a result at
	 * once, not complete) unless it is 10 to 1024 bytes and its first two say how many follow them, as
	 * the firmware takes a dump whole.
	 */
	public Output writeCalibrationDump(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_write_calibration_dump(protocol(), bytes, bytes.length, monotonicMs,
				wallMs));
		return drain();
	}

	/**
	 * The device's calibration dump as the handshake, or the read-back after a configuration or dump
	 * write, read it (C ABI 26): its two length bytes, then as many bytes as they say, as the device
	 * sent them; a copy. What {@link #writeCalibrationDump} takes. Null while no complete dump is held:
	 * on a Shimmer3 before LogAndStream v0.6.7, which has none; before the handshake reads it; from a
	 * write's start until its read-back has read it again; and when its length reads 0xFFFF (an erased
	 * calibration memory) or more than is read, which leaves the dump unapplied.
	 */
	public byte[] getCalibrationDump() {
		IntByReference len = new IntByReference();
		return bytesOrNull(mLib.shimmer_host_core_logandstream_calibration_dump(protocol(), len), len);
	}

	/**
	 * The last inquiry reply, the handshake's or the one after a configuration write (C ABI 26): its
	 * payload after the response's opcode (0x02), without the link's checksum; a copy. That is the
	 * divider (2 bytes, least significant first), the sensors' configuration bytes (4 on a Shimmer3, 7
	 * on a Shimmer3R), the channel count, the buffer size, then the channel IDs in packet order. Null
	 * before an inquiry is answered.
	 */
	public byte[] getInquiryResponse() {
		IntByReference len = new IntByReference();
		return bytesOrNull(mLib.shimmer_host_core_logandstream_inquiry_response(protocol(), len), len);
	}

	/**
	 * The last inquiry reply's channel IDs, in the order of the data packet (C ABI 26): empty for a
	 * device with no sensor on, null before an inquiry is answered.
	 */
	public byte[] getInquiryChannelIds() {
		IntByReference len = new IntByReference();
		return bytesOrNull(mLib.shimmer_host_core_logandstream_inquiry_channel_ids(protocol(), len), len);
	}

	/**
	 * The last status the device sent, the reply to a GET_STATUS or one it pushed unasked (C ABI 26):
	 * its status bytes as received, without the frame's ACK, 0x8A and 0x71 or the link's checksum (1
	 * byte on a Shimmer3, 2 on a Shimmer3R from LogAndStream v1.00.024); a copy. Null before a status.
	 * It is the latest status received by the last call that gave the core input, not necessarily the
	 * STATUS event being handled: two statuses in one receive (a read's reply and a push in one
	 * notification) are two STATUS events, and while the first is handled this, and
	 * {@link #getStatusPushed()}, are already the second's.
	 */
	public byte[] getStatusBytes() {
		IntByReference len = new IntByReference();
		return bytesOrNull(mLib.shimmer_host_core_logandstream_status_bytes(protocol(), len), len);
	}

	/**
	 * Whether the last status ({@link #getStatusBytes()}) was pushed by the firmware unasked (true), or
	 * answered a GET_STATUS the core sent (false); null before a status. The core tells them by when
	 * they come: a status that arrives while a GET_STATUS is awaited is taken as its reply, and one
	 * that arrives when none is awaited as pushed, even the late reply to a read it gave up on.
	 */
	public Boolean getStatusPushed() {
		int pushed = mLib.shimmer_host_core_logandstream_status_pushed(protocol());
		return pushed < 0 ? null : pushed == 1;
	}

	/** The bytes a query gave, a copy; null for its NULL. */
	private static byte[] bytesOrNull(Pointer bytes, IntByReference len) {
		return bytes == null ? null : bytes.getByteArray(0, len.getValue());
	}

	/**
	 * Reads the device's whole configuration memory again and replaces the held configuration with
	 * it (C ABI 34): CONFIGURING, INITIALISED, one {@link Event.Type#COMMAND_RESULT} (0x8E, saying
	 * how many bytes differ from what was held) and READY. Nothing is written. READY only; refused
	 * unsent on a Shimmer3 before LogAndStream v0.5.4.
	 */
	public Output readConfiguration(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_configuration(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads {@code length} bytes of the configuration memory from {@code offset} (0 its first byte),
	 * in chunks of 128 (GET_INFOMEM), leaving {@link #getConfiguration()} as it is: one
	 * {@link Event.Type#COMMAND_RESULT}, and the bytes are then {@link #getMemoryRead()}. A range
	 * outside the configuration fails the protocol and is not sent.
	 */
	/**
	 * Sets what the device runs (C ABI 35), from {@link State#READY}, by the setting commands the
	 * Java driver sends to a running device, so the sampling rate and sensors can be chosen
	 * without a configuration write. Pass {@code rateHz} at or below zero,
	 * {@code sensors} null, {@code gsrRange} null or {@code internalExpPower} null to leave that
	 * setting alone. {@code sensors} is the three bytes of the enabled-sensors bitmap (configuration
	 * bytes 3 to 5), {@code gsrRange} 0 to 7. Each command is sent only if its value differs from what
	 * the device runs. Then CONFIGURING, INITIALISED, one {@link Event.Type#CONFIGURATION_RESULT}
	 * naming the settings sent, and READY. The firmware copies each value into its configuration
	 * image, as a configuration write does; the held configuration is not changed (read it afresh). A device that logs
	 * to its SD card refuses them (not complete). A value outside those above throws
	 * IllegalArgumentException and nothing is sent.
	 */
	public Output writeRunningSettings(double rateHz, byte[] sensors, Integer gsrRange, Boolean internalExpPower,
			long monotonicMs, long wallMs) {
		if (sensors != null && sensors.length != 3) {
			throw new IllegalArgumentException("sensors must be 3 bytes or null");
		}
		if (gsrRange != null && (gsrRange < 0 || gsrRange > 7)) {
			throw new IllegalArgumentException("gsrRange must be 0 to 7 or null");
		}
		byte[] bitmap = sensors == null ? new byte[0] : sensors;
		check(mLib.shimmer_host_core_logandstream_write_running_settings(protocol(), rateHz, bitmap, bitmap.length,
				gsrRange == null ? -1 : gsrRange, internalExpPower == null ? -1 : (internalExpPower ? 1 : 0),
				monotonicMs, wallMs));
		return drain();
	}

	public Output readConfigurationMemory(int offset, int length, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_configuration_memory(protocol(), offset, length, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Puts {@code bytes} into the device's configuration at {@code offset} and writes it as
	 * {@link #writeConfiguration} writes, ending as it ends. A range outside the configuration fails
	 * the protocol.
	 */
	public Output writeConfigurationMemory(int offset, byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_write_configuration_memory(protocol(), offset, bytes, bytes.length,
				monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads {@code length} bytes of the expansion board's EEPROM from host {@code offset} (0 to 2031,
	 * after its identity page), in chunks of 128 (GET_DAUGHTER_CARD_MEM): one
	 * {@link Event.Type#COMMAND_RESULT}, and the bytes are then {@link #getMemoryRead()}. A range
	 * outside the memory fails the protocol and is not sent; a Shimmer3 before LogAndStream v1.00.003
	 * is not sent it.
	 */
	public Output readExpansionBoardMemory(int offset, int length, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_expansion_board_memory(protocol(), offset, length, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Writes {@code bytes} to the expansion board's EEPROM at host {@code offset}, in chunks of 128
	 * (SET_DAUGHTER_CARD_MEM), each acknowledged before the next: one
	 * {@link Event.Type#COMMAND_RESULT}, not complete if a chunk was refused (the chunks after it are
	 * not sent). Nothing is read back.
	 */
	public Output writeExpansionBoardMemory(int offset, byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_write_expansion_board_memory(protocol(), offset, bytes, bytes.length,
				monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Programs the board's identity, its SR number (C ABI 24), from READY, as Consensys's factory build
	 * does: the whole 16-byte identity page, {@code [boardId, revision, specialRevision, 0xFF x 13]}
	 * (the Java driver's ExpansionBoardDetails.generateExpBrdIdArray), by SET_DAUGHTER_CARD_ID (0x64),
	 * then read back and taken into the device. It ends with one {@link Event.Type#COMMAND_RESULT}
	 * (0x64), complete only if the board read back is the one written. An ID of 0 or 255 ends with
	 * one at once, not complete, and nothing is sent; so does a firmware before LogAndStream v0.3.0.
	 * The device keeps what it decided from its old board at boot until it restarts. See
	 * {@link SrBoard#listFor} for the boards to offer.
	 *
	 * @throws IllegalArgumentException for a value that is not a byte
	 */
	public Output writeExpansionBoard(int boardId, int revision, int specialRevision, long monotonicMs,
			long wallMs) {
		check(mLib.shimmer_host_core_logandstream_write_expansion_board(protocol(), boardId, revision, specialRevision,
				monotonicMs, wallMs));
		return drain();
	}

	/** What the last complete read by address read; null before one. */
	public MemoryRead getMemoryRead() {
		Pointer p = protocol();
		IntByReference len = new IntByReference();
		Pointer bytes = mLib.shimmer_host_core_logandstream_memory_read(p, len);
		if (bytes == null) {
			return null;
		}
		byte[] data = bytes.getByteArray(0, len.getValue());
		double[] values = mLib.shimmer_host_core_logandstream_memory_read_values(p, len).getDoubleArray(0, len.getValue());
		return new MemoryRead((int) values[0], (int) values[1], data);
	}

	/**
	 * Writes configuration bytes the host built, on any LogAndStream release. Where the release has
	 * configuration memory it is {@link #writeConfiguration}. On a Shimmer3 before LogAndStream v0.5.4
	 * the bytes are the settings {@link #editOlderConfiguration()} edits, and each setting that
	 * changed goes out by its own command, as the Java driver's configureFromClone sends them, then an
	 * INQUIRY reads them back; it ends as {@link #writeConfiguration} ends. A refusal (NACK) ends the
	 * commands there; bytes that change what no command carries are refused unsent.
	 */
	public Output configure(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_configure(protocol(), bytes, bytes.length, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * A Shimmer3 before LogAndStream v0.5.4's settings, which has no configuration memory, as its
	 * handshake read them by their own commands, to edit and write with {@link #configure}: only the
	 * settings and sensors a command carries are offered. Null before the handshake has read them,
	 * and on a release with configuration memory ({@link #editConfiguration()} is its).
	 */
	public Configuration editOlderConfiguration() {
		Pointer config = mLib.shimmer_host_core_logandstream_config_new_from_older_device(protocol());
		return config == null ? null : new Configuration(config);
	}

	// --- The event channel and audio recording (C ABI 22) -------------------------------------------
	//
	// Each from READY; a call in another state is refused unsent, a DISCARDED saying why, and the
	// session goes on. No version says whether a firmware
	// has the event channel, and one release cannot say whether it records audio, so a host asks.

	/**
	 * Asks whether the firmware has the event channel, without changing anything (SET_FEATURE with
	 * the event stream off, as a link starts): it records the user button's and the TTL input's
	 * edges, each with its own RTC time, in an event file beside every SD data file, and sends them
	 * to a host that opts in ({@link #setEventStream}). It ends with one
	 * {@link Event.Type#EVENT_STREAM_RESULT}, complete if the device acknowledged it; a NACK says the
	 * firmware has none, and firmware older than SET_FEATURE is not sent it and has none.
	 * {@link #getEventChannel()} then answers. If the link is lost or the protocol fails first, the
	 * result comes, not complete, before the LINK_LOST or ERROR.
	 */
	public Output probeEventChannel(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_probe_event_channel(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Opts this link in to the event channel's records, or out: one
	 * {@link Event.Type#EVENT_STREAM_RESULT}, complete and enabled as asked. Once in, each record
	 * comes as an {@link Event.Type#EVENT_RECORD}, the inputs' state at the opt-in first, then every
	 * button and TTL edge and every loss, whether the device is idle, streaming, logging or sending a
	 * file from its card; not during the data-rate test or the factory test, so opt out before
	 * either. It lasts for this link only.
	 */
	public Output setEventStream(boolean enabled, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_set_event_stream(protocol(), enabled ? 1 : 0, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads the event channel's status (GET_EVENT_CHANNEL_STATUS): an
	 * {@link Event.Type#EVENT_CHANNEL_STATUS}. It is sent only once the device has said it has the
	 * event channel ({@link #probeEventChannel}); otherwise a {@link Event.Type#DISCARDED} says so.
	 */
	public Output readEventChannelStatus(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_event_channel_status(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Asks whether the firmware records audio: a Shimmer3R whose firmware does captures its
	 * microphone while it logs to its SD card, into files beside each data file. It ends with one
	 * {@link Event.Type#AUDIO_SUPPORT}. LogAndStream v1.01.026 is the first release with it and is not
	 * asked: its version says yes, as every earlier release's and every Shimmer3's says no. Only
	 * v1.01.025 is sent GET_AUDIO_STATUS: a reply within a second says yes, silence no, and does not
	 * fail the protocol. {@link #getAudio()} then answers.
	 */
	public Output probeAudio(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_probe_audio(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads the audio recorder's status (GET_AUDIO_STATUS): an {@link Event.Type#AUDIO_STATUS}. It is
	 * sent only once the device has said it records audio ({@link #probeAudio}); otherwise a
	 * {@link Event.Type#DISCARDED} says so. A {@link Event.Type#STATUS} carries the recorder too
	 * ({@link DeviceStatus#audioRecording} and {@link DeviceStatus#audioFault}), which a device
	 * pushes whenever either changes.
	 */
	public Output readAudioStatus(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_audio_status(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Whether the firmware has the event channel and configuration byte 232, as the device answered
	 * {@link #probeEventChannel}; null until it has been asked.
	 */
	public Boolean getEventChannel() {
		int has = mLib.shimmer_host_core_logandstream_event_channel(protocol());
		return has < 0 ? null : Boolean.valueOf(has == 1);
	}

	/**
	 * Whether the firmware records audio and has configuration byte 233, as {@link #probeAudio}
	 * found; null until the device has been asked.
	 */
	public Boolean getAudio() {
		int has = mLib.shimmer_host_core_logandstream_audio(protocol());
		return has < 0 ? null : Boolean.valueOf(has == 1);
	}

	// --- The SD card over Bluetooth -----------------------------------------------------------------
	//
	// A Shimmer3R on LogAndStream v1.01.011 or later. Each call is from READY and ends with one
	// SD_RESULT; a device or path that cannot take it is refused at once, nothing sent. Paths are 1 to
	// 96 characters of printable ASCII, "/" for the card's root. The device refuses them all while it
	// senses, logs or streams, and while docked or on USB.

	/**
	 * The card's free and total space (SD_FREE_SPACE): the result's figures are the free and total KiB.
	 * The device mounts and reads the card's filesystem, which can take seconds. Unanswered within 20 s,
	 * the protocol fails.
	 */
	public Output sdFreeSpace(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_sd_free_space(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Up to 16 entries of a directory from the {@code start}th (SD_LIST_DIR), 0 to 65535: the result's
	 * entries, and its figures the start and 1 if more follow (ask again from the start plus the
	 * entries given). Unanswered within 5 s, the protocol fails.
	 */
	public Output sdListDirectory(String path, int start, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_sd_list_directory(protocol(), path, start, monotonicMs, wallMs));
		return drain();
	}

	/** A file's or directory's size and date (SD_FILE_STAT): complete, the result's one entry, named by its path. */
	public Output sdFileInfo(String path, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_sd_file_info(protocol(), path, monotonicMs, wallMs));
		return drain();
	}

	/** Deletes a file or an empty directory inside data/, or events/ and audio/ on firmware
	 * that writes them (SD_DELETE); the device refuses anything else. */
	public Output sdDelete(String path, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_sd_delete(protocol(), path, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Downloads a file from {@code offset} (0, or the bytes already held, to resume) to its end, in
	 * windows of 128 KiB (SD_FILE_READ): {@link State#TRANSFERRING}, each verified run of bytes an
	 * {@link Event.Type#SD_DATA} in order, a bad block or a stalled window asked for again (three times
	 * in a row at most), then the {@link Event.Type#SD_RESULT}, complete at the end of the file, its
	 * figures the end (where to resume), the windows, the re-reads and the start; then READY.
	 */
	public Output sdDownload(String path, long offset, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_sd_download(protocol(), path, offset, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Stops a download under way (SD_TRANSFER_ABORT): the window's status and the abort's ACK,
	 * in either order, or 2 s, end it.
	 */
	public Output sdAbort(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_sd_abort(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Where a file downloaded from {@code cardPath} goes for Consensys to import it ("Import Data From
	 * Backup Directory"): {@code <importStamp>/<the device's MAC, 12 lower-case hex digits>/<cardPath>},
	 * {@code importStamp} this host's local time as yyyy-MM-dd_HH.mm.ss. Without a MAC, the session
	 * folder's device name, else Unknown_Shimmer. Empty for a card path that would leave the folder a
	 * host chose ({@code ..}, an empty name, a {@code \} or a {@code :} in one, and the like): write no
	 * file for it.
	 */
	public String sdBackupPath(String cardPath, String importStamp) {
		String path = text(mLib.shimmer_host_core_logandstream_sd_backup_path(protocol(), cardPath, importStamp));
		return path == null ? "" : path;
	}

	/**
	 * A data path's companion of a kind (C ABI 22): the file or folder the firmware writes beside it,
	 * under the kind's own root on the card. {@code kind} is a {@link SdCompanionKind#index};
	 * {@code extension} is an index into the kind's {@link SdCompanionKind#extensions} for a file's
	 * companion file, or {@link SdCompanionKind#NO_EXTENSION} for a folder's folder, or a kind whose
	 * files have none ("data/T_1/S-000/001" gives "events/T_1/S-000/001", and
	 * "audio/T_1/S-000/001.WAV"). Null when {@code dataPath} is not under data/, and for a kind or an
	 * extension out of range.
	 */
	public String sdCompanionPath(String dataPath, int kind, int extension) {
		return text(mLib.shimmer_host_core_logandstream_sd_companion_path(protocol(), dataPath, kind, extension));
	}

	/**
	 * The data path a companion path belongs with (C ABI 22): "audio/T_1/S-000/001.AFP" gives
	 * "data/T_1/S-000/001". Null when {@code path} is under no kind's root.
	 */
	public String sdDataPathForCompanion(String path) {
		return text(mLib.shimmer_host_core_logandstream_sd_data_path_for_companion(protocol(), path));
	}

	// --- The device's names -------------------------------------------------------------------------
	//
	// The brand record in the expansion board's EEPROM. Only a Shimmer3R on LogAndStream v1.01.009 or
	// later, or a Shimmer3 on v1.01.004 or later, has it; on another each call says so at once and
	// sends nothing. From READY.

	/** Reads the name record (GET_DAUGHTER_CARD_MEM): a NAMES_RESULT, and the record is {@link #getNames}. */
	public Output readNames(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_names(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Writes the names (SET_DAUGHTER_CARD_MEM), then reads them back: a NAMES_RESULT, complete if read
	 * back as written. A name the device would not take ({@link #nameProblem}) is refused unsent; the
	 * device refuses the write while logging. It takes them at its next Bluetooth start.
	 */
	public Output writeNames(Names names, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_write_names(protocol(), names.btClassic, names.ble, names.usbProduct,
				names.usbManufacturer, monotonicMs, wallMs));
		return drain();
	}

	/** Writes this hardware's stock names, as {@link #writeNames} does. */
	public Output restoreStockNames(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_restore_stock_names(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Arms (or disarms) the device's reboot when the link drops (SET_FEATURE), so that it takes new
	 * names: one-shot, skipped while it is sensing. A COMMAND_RESULT.
	 */
	public Output setRebootOnDisconnect(boolean arm, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_set_reboot_on_disconnect(protocol(), arm ? 1 : 0, monotonicMs, wallMs));
		return drain();
	}

	/** The names of the record last read, or read back after a write; null before. */
	public Names getNames() {
		Pointer p = protocol();
		if (mLib.shimmer_host_core_logandstream_names_valid(p) < 0) {
			return null;
		}
		String[] n = new String[4];
		for (int f = 0; f < 4; f++) {
			String text = text(mLib.shimmer_host_core_logandstream_names(p, f));
			n[f] = text == null ? "" : text;
		}
		return new Names(n[0], n[1], n[2], n[3]);
	}

	/** Whether the record last read is one the firmware takes (it uses its stock names otherwise); null before. */
	public Boolean getNamesValid() {
		int valid = mLib.shimmer_host_core_logandstream_names_valid(protocol());
		return valid < 0 ? null : Boolean.valueOf(valid == 1);
	}

	/**
	 * The platform that wrote the name record last read (C ABI 47), whether the record is valid or
	 * not; null before a record is read.
	 */
	public NamePlatform getNamesPlatform() {
		return NamePlatform.of(mLib.shimmer_host_core_logandstream_names_platform(protocol()));
	}

	/**
	 * Why this device's Bluetooth module may not be updated; null if it may (a Shimmer3R on LogAndStream
	 * v1.01.022 or later). Not known before the handshake.
	 */
	public String getIf820Unsupported() {
		return text(mLib.shimmer_host_core_if820_unsupported(protocol()));
	}

	/**
	 * {@link #getIf820Unsupported()}'s reason as a code a host acts on (C ABI 47):
	 * {@link If820Unsupported#NONE} if the module may be updated, {@link If820Unsupported#UNKNOWN}
	 * before the handshake.
	 */
	public If820Unsupported getIf820UnsupportedReason() {
		int reason = mLib.shimmer_host_core_if820_unsupported_reason(protocol());
		check(reason);
		return If820Unsupported.of(reason);
	}

	/**
	 * Why this device's Bluetooth module may not take an image (C ABI 48), as
	 * {@link #getIf820Unsupported()}, for an image that is a test build when {@code testBuild}: one
	 * needs LogAndStream v1.01.027 or later, the first that names the build the module runs; any
	 * other v1.01.022 or later. Null if it may.
	 */
	public String getIf820Unsupported(boolean testBuild) {
		return text(mLib.shimmer_host_core_if820_unsupported_for(protocol(), testBuild ? 1 : 0));
	}

	/** {@link #getIf820Unsupported(boolean)}'s reason as a code (C ABI 48). */
	public If820Unsupported getIf820UnsupportedReason(boolean testBuild) {
		int reason = mLib.shimmer_host_core_if820_unsupported_reason_for(protocol(), testBuild ? 1 : 0);
		check(reason);
		return If820Unsupported.of(reason);
	}

	/** An IF820's version from its banner ({@code readBluetoothModuleVersion}'s text), e.g. "1.4.18.18"; null for another module. */
	public String if820ModuleVersion(String banner) {
		return text(mLib.shimmer_host_core_if820_module_version(protocol(), banner));
	}

	/**
	 * The Infineon test build an IF820 runs, from its banner (C ABI 48): "test_249" for
	 * {@code ..., build=test_249}, which LogAndStream v1.01.027 and later add. Null for a public
	 * release and for another module.
	 */
	public String if820ModuleBuild(String banner) {
		return text(mLib.shimmer_host_core_if820_module_build(protocol(), banner));
	}

	/**
	 * The Bluetooth module's label, as every app shows it (C ABI 48), from
	 * {@code readBluetoothModuleVersion}'s text: "IF820 v1.4.18.18 test_249", "RN4678 v1.23". A text
	 * no rule knows comes back as it came, on one line; null for an empty text (no module read).
	 */
	public String bluetoothModuleLabel(String text) {
		return text(mLib.shimmer_host_core_logandstream_bluetooth_module_label(protocol(), text));
	}

	/** The most characters of a name ({@link Names#BT_CLASSIC} and the others) this device carries. */
	public int nameLimit(int field) {
		return mLib.shimmer_host_core_logandstream_name_limit(protocol(), field);
	}

	/** Why {@code text} cannot be the name on this device: empty, too long, not printable ASCII, a comma; null if it can. */
	public String nameProblem(int field, String text) {
		return text(mLib.shimmer_host_core_logandstream_name_problem(protocol(), field, text));
	}

	/** The name {@code text} makes on this device, e.g. "Acme-2F31-BT" (XXXX before the MAC is known). */
	public String namePreview(int field, String text) {
		String name = text(mLib.shimmer_host_core_logandstream_name_preview(protocol(), field, text));
		return name == null ? "" : name;
	}

	/** This hardware's stock name. */
	public String stockName(int field) {
		String name = text(mLib.shimmer_host_core_logandstream_stock_name(protocol(), field));
		return name == null ? "" : name;
	}

	/**
	 * Reads the battery now, as the Java driver's readBattery: a {@link Event.Type#BATTERY} event when
	 * the reply comes. While streaming, it comes among the packets; in another state than READY or
	 * STREAMING, it is read once the device is READY or streaming again. A read already on its way is
	 * not asked for twice.
	 */
	public Output readBattery(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_battery(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads the device's status now, as the Java driver's readStatusLogAndStream: a
	 * {@link Event.Type#STATUS} event when the reply comes. As {@link #readBattery}.
	 */
	public Output readStatus(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_read_status(protocol(), monotonicMs, wallMs));
		return drain();
	}

	/** The host lost the link. The protocol then stays {@link State#DISCONNECTED}. */
	public Output linkLost(String reason, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_link_lost(protocol(), reason, monotonicMs, wallMs));
		return drain();
	}

	// --- Queries -----------------------------------------------------------------------------------

	public State getState() {
		int state = mLib.shimmer_host_core_logandstream_state(protocol());
		check(state);
		return STATES[state];
	}

	/**
	 * When the host should next call {@link #tick}, on the monotonic clock, or Long.MAX_VALUE if
	 * nothing is pending (as LogAndStreamProtocol).
	 */
	public long nextDeadline() {
		long deadline = mLib.shimmer_host_core_logandstream_next_deadline(protocol());
		return deadline < 0 ? Long.MAX_VALUE : deadline;
	}

	/** The sampling rate in Hz, from the handshake; NaN before. */
	public double getSamplingRate() {
		return mLib.shimmer_host_core_logandstream_sampling_rate(protocol());
	}

	/**
	 * The columns of every sample, in the order of {@link Event#values}; known from the
	 * INITIALISED event on, and fixed from then on. Empty before.
	 */
	public List<Channel> getChannels() {
		return mChannels;
	}

	/**
	 * The configuration bytes the device holds, as the handshake or the last write read them back;
	 * empty before. See {@link #writeConfiguration}.
	 */
	public byte[] getConfiguration() {
		IntByReference len = new IntByReference();
		Pointer bytes = mLib.shimmer_host_core_logandstream_configuration(protocol(), len);
		return bytes == null ? new byte[0] : bytes.getByteArray(0, len.getValue());
	}

	/**
	 * The configuration bytes the firmware rewrites itself on a write (the Bluetooth MAC address and the
	 * SD configuration-file flag's bit), for this device's layout; empty before the handshake.
	 */
	public List<RewrittenRange> getConfigRewrittenRanges() {
		Pointer p = protocol();
		int n = mLib.shimmer_host_core_logandstream_config_rewritten_range_count(p);
		List<RewrittenRange> out = new ArrayList<>(n);
		for (int i = 0; i < n; i++) {
			out.add(new RewrittenRange(mLib.shimmer_host_core_logandstream_config_rewritten_range_start(p, i),
					mLib.shimmer_host_core_logandstream_config_rewritten_range_length(p, i),
					mLib.shimmer_host_core_logandstream_config_rewritten_range_mask(p, i)));
		}
		return Collections.unmodifiableList(out);
	}

	/**
	 * The device's Bluetooth MAC address from its configuration, as the Java driver gives it: 12
	 * upper-case hex digits, e.g. "E747AA7D2F31". Null before the handshake has read the
	 * configuration, and for a unit not provisioned (all 0xFF).
	 */
	public String getMacAddress() {
		return text(mLib.shimmer_host_core_logandstream_mac_address(protocol()));
	}

	/**
	 * The device's calibrations, as the handshake read them over each sensor's defaults: one for
	 * every inertial sensor and range it has, by the calibration dump's sensor ID then range; empty
	 * before the handshake. Listed afresh each time: a calibration write is read back.
	 */
	public List<Calibration> getCalibrations() {
		Pointer p = protocol();
		int n = mLib.shimmer_host_core_logandstream_calibration_count(p);
		List<Calibration> out = new ArrayList<>(n);
		for (int i = 0; i < n; i++) {
			IntByReference count = new IntByReference();
			Pointer values = mLib.shimmer_host_core_logandstream_calibration_values(p, i, count);
			double[] v = values == null ? new double[0] : values.getDoubleArray(0, count.getValue());
			String sensor = text(mLib.shimmer_host_core_logandstream_calibration_sensor_key(p, i));
			String rangeLabel = text(mLib.shimmer_host_core_logandstream_calibration_range_label(p, i));
			out.add(new Calibration(mLib.shimmer_host_core_logandstream_calibration_sensor_id(p, i),
					mLib.shimmer_host_core_logandstream_calibration_range(p, i), sensor == null ? "" : sensor,
					rangeLabel == null ? "" : rangeLabel, v));
		}
		return out;
	}

	/**
	 * What to tell a person about the device's calibrations (C ABI 30), found afresh from what the
	 * handshake or the last write read: empty before the handshake, and when there is nothing to say.
	 * Today there is one, {@link CalibrationWarning#STALE_LN_ACCEL_DEFAULT}: a Shimmer3 whose own
	 * low-noise accel calibration is the pre-2025 default record. The record stays in force, so
	 * decoded values are unchanged: show the warning once a connection, and let the user recalibrate.
	 */
	public List<CalibrationWarning> getCalibrationWarnings() {
		Pointer p = protocol();
		return CalibrationWarning.list(mLib.shimmer_host_core_logandstream_calibration_warning_count(p),
				i -> mLib.shimmer_host_core_logandstream_calibration_warning_key(p, i),
				i -> mLib.shimmer_host_core_logandstream_calibration_warning(p, i));
	}

	/** The device's hardware, firmware and expansion board; null before the handshake has read them. */
	public DeviceIdentity getDeviceIdentity() {
		int[] items = new int[8];
		for (int i = 0; i < items.length; i++) {
			items[i] = mLib.shimmer_host_core_logandstream_device(protocol(), NativeLibrary.DEVICE_HARDWARE_VERSION + i);
			if (items[i] < 0) {
				return null;
			}
		}
		return new DeviceIdentity(items);
	}

	/**
	 * The configuration the device holds ({@link #getConfiguration()}), to edit as the Java driver
	 * changes it; null before the handshake has read it. It does not depend on this protocol
	 * afterwards; write its bytes with {@link #writeConfiguration}, and close it when done.
	 * <p>
	 * It offers configuration byte 232's settings (button_mode, log_triggers, ttl_input) only where
	 * the device had said it has the event channel when this was called, and byte 233's (audio_mode,
	 * sound_level) only where it had said it records audio: probe first ({@link #probeEventChannel},
	 * {@link #probeAudio}), and take the configuration again after. log_triggers is held, not offered,
	 * while button_mode is "As before".
	 */
	public Configuration editConfiguration() {
		Pointer config = mLib.shimmer_host_core_logandstream_config_new_from_device(protocol());
		return config == null ? null : new Configuration(config);
	}

	/** Where a channel is in {@link Event#values}, or -1. */
	public int channelIndex(String name, Channel.Format format) {
		for (int i = 0; i < mChannels.size(); i++) {
			Channel c = mChannels.get(i);
			if (c.name.equals(name) && c.format == format) {
				return i;
			}
		}
		return -1;
	}

	/** Frees the core's protocol. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mProtocol != null) {
			mLib.shimmer_host_core_logandstream_free(mProtocol);
			mProtocol = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	/** The core's protocol, for {@link Configuration#applyFirmwareRules}. */
	Pointer handle() {
		return protocol();
	}

	private Pointer protocol() {
		if (mProtocol == null) {
			throw new IllegalStateException("this LogAndStreamProtocol is closed");
		}
		return mProtocol;
	}

	private static void check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this protocol can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
	}

	/** A calibration's arrays as the C ABI reads them: 3, 3 and 9 values. */
	static void checkCalibration(double[] offset, double[] sensitivity, double[] alignment) {
		if (offset.length != 3 || sensitivity.length != 3 || alignment.length != 9) {
			throw new IllegalArgumentException("a calibration is 3 offsets, 3 sensitivities and 9 alignment values, not "
					+ offset.length + ", " + sensitivity.length + " and " + alignment.length);
		}
	}

	/** Everything the last call produced: every write, then every event. */
	private Output drain() {
		Pointer p = protocol();
		IntByReference len = new IntByReference();
		List<byte[]> writes = new ArrayList<byte[]>();
		for (Pointer w = mLib.shimmer_host_core_logandstream_next_write(p, len); w != null; w = mLib.shimmer_host_core_logandstream_next_write(p, len)) {
			writes.add(w.getByteArray(0, len.getValue()));
		}
		List<Event> events = new ArrayList<Event>();
		for (int kind = mLib.shimmer_host_core_logandstream_next_event(p); kind != NativeLibrary.EVENT_NONE; kind = mLib.shimmer_host_core_logandstream_next_event(p)) {
			events.add(event(p, kind, len));
		}
		return new Output(writes, events);
	}

	private Event event(Pointer p, int kind, IntByReference len) {
		switch (kind) {
		case NativeLibrary.EVENT_STATE_CHANGED:
			return new Event(Event.Type.STATE_CHANGED, STATES[mLib.shimmer_host_core_logandstream_event_state(p)], null, null, null);
		case NativeLibrary.EVENT_INITIALISED:
			mChannels = readChannels(p);
			return new Event(Event.Type.INITIALISED, null, text(mLib.shimmer_host_core_logandstream_event_text(p)), null, null);
		case NativeLibrary.EVENT_SAMPLE:
			Pointer values = mLib.shimmer_host_core_logandstream_event_values(p, len);
			double[] v = values.getDoubleArray(0, len.getValue());
			Pointer packet = mLib.shimmer_host_core_logandstream_event_packet(p, len);
			return new Event(Event.Type.SAMPLE, null, null, v, packet.getByteArray(0, len.getValue()));
		case NativeLibrary.EVENT_ERROR:
			return new Event(Event.Type.ERROR, null, text(mLib.shimmer_host_core_logandstream_event_text(p)), null, null);
		case NativeLibrary.EVENT_DISCARDED:
			return new Event(Event.Type.DISCARDED, null, text(mLib.shimmer_host_core_logandstream_event_text(p)), null, null);
		case NativeLibrary.EVENT_LINK_LOST:
			return new Event(Event.Type.LINK_LOST, null, text(mLib.shimmer_host_core_logandstream_event_text(p)), null, null);
		case NativeLibrary.EVENT_DATA_RATE_PROGRESS:
		case NativeLibrary.EVENT_DATA_RATE_RESULT:
			double[] figures = mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue());
			boolean result = kind == NativeLibrary.EVENT_DATA_RATE_RESULT;
			return new Event(result ? Event.Type.DATA_RATE_RESULT : Event.Type.DATA_RATE_PROGRESS, null,
					result ? text(mLib.shimmer_host_core_logandstream_event_text(p)) : null, figures, null);
		case NativeLibrary.EVENT_CONFIGURATION_RESULT:
			return new Event(Event.Type.CONFIGURATION_RESULT, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_BATTERY:
		case NativeLibrary.EVENT_STATUS:
			return new Event(kind == NativeLibrary.EVENT_BATTERY ? Event.Type.BATTERY : Event.Type.STATUS, null,
					text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_REAL_TIME_CLOCK:
			return new Event(Event.Type.REAL_TIME_CLOCK, null, null,
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_LOGGING_RESULT:
			return new Event(Event.Type.LOGGING_RESULT, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_FACTORY_TEST_RESULT:
			return new Event(Event.Type.FACTORY_TEST_RESULT, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_FACTORY_TEST_REPORT_TEXT:
			return new Event(Event.Type.FACTORY_TEST_REPORT_TEXT, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					null, null);
		case NativeLibrary.EVENT_COMMAND_RESULT:
			return new Event(Event.Type.COMMAND_RESULT, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_SD_RESULT: {
			double[] sdValues = mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue());
			String message = text(mLib.shimmer_host_core_logandstream_event_text(p));
			int n = mLib.shimmer_host_core_logandstream_sd_entry_count(p);
			List<SdEntry> entries = new ArrayList<SdEntry>(n);
			for (int i = 0; i < n; i++) {
				String name = text(mLib.shimmer_host_core_logandstream_sd_entry_name(p, i));
				Pointer entry = mLib.shimmer_host_core_logandstream_sd_entry_values(p, i, len);
				entries.add(new SdEntry(name == null ? "" : name, entry.getDoubleArray(0, len.getValue())));
			}
			return new Event(Event.Type.SD_RESULT, null, message, sdValues, null, new SdResult(sdValues, entries, message));
		}
		case NativeLibrary.EVENT_NAMES_RESULT:
			return new Event(Event.Type.NAMES_RESULT, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_SD_DATA: {
			double[] offset = mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue());
			Pointer bytes = mLib.shimmer_host_core_logandstream_event_packet(p, len);
			return new Event(Event.Type.SD_DATA, null, null, offset, bytes.getByteArray(0, len.getValue()));
		}
		case NativeLibrary.EVENT_EVENT_STREAM_RESULT:
			return new Event(Event.Type.EVENT_STREAM_RESULT, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_EVENT_RECORD:
			return new Event(Event.Type.EVENT_RECORD, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_EVENT_CHANNEL_STATUS:
			return new Event(Event.Type.EVENT_CHANNEL_STATUS, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_AUDIO_SUPPORT:
			return new Event(Event.Type.AUDIO_SUPPORT, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		case NativeLibrary.EVENT_AUDIO_STATUS:
			return new Event(Event.Type.AUDIO_STATUS, null, text(mLib.shimmer_host_core_logandstream_event_text(p)),
					mLib.shimmer_host_core_logandstream_event_values(p, len).getDoubleArray(0, len.getValue()), null);
		default:
			throw new IllegalStateException("unknown event kind " + kind + " from the shimmer-host-core library");
		}
	}

	private List<Channel> readChannels(Pointer p) {
		int count = mLib.shimmer_host_core_logandstream_channel_count(p);
		List<Channel> channels = new ArrayList<Channel>(count);
		for (int i = 0; i < count; i++) {
			Channel.Format format = mLib.shimmer_host_core_logandstream_channel_format(p, i) == 0 ? Channel.Format.CALIBRATED
					: Channel.Format.RAW;
			channels.add(new Channel(text(mLib.shimmer_host_core_logandstream_channel_name(p, i)), format,
					text(mLib.shimmer_host_core_logandstream_channel_units(p, i))));
		}
		return Collections.unmodifiableList(channels);
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
