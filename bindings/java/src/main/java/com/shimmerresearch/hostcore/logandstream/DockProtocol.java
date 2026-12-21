package com.shimmerresearch.hostcore.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * The dock protocol (C ABI 17): what a Shimmer3R speaks over its USB-C port, and a docked Shimmer3
 * over its dock's UART, as the Java driver's CommsProtocolWiredShimmerViaDock speaks it. A
 * different protocol from the Bluetooth one, with no streaming: the device's identity, its
 * configuration, battery and clock, its expansion board's memory (where its names are), the
 * Bluetooth module's version, the factory self-test and (C ABI 48) the calibration image in RAM.
 * <p>
 * Driven as {@link LogAndStreamProtocol} is: the host opens the serial port (bindings/HOST.md),
 * calls {@link #connect}, passes every chunk it reads to {@link #receive}, calls {@link #tick} at
 * {@link #nextDeadline()}, writes each of {@link Output#getWrites()} as one write, and calls
 * {@link #linkLost} when the port goes. Every request ends with one {@link Event.Type#DOCK_RESULT}
 * ({@link DockResult#of}), in the order made; calls made while one is under way wait their turn.
 * <p>
 * Not thread-safe: one thread at a time. One object serves one port; {@link #close()} it when done.
 */
public final class DockProtocol implements AutoCloseable {

	/** The expansion board memory the dock reaches: host offsets 0 to 2031. */
	public static final int EXPANSION_BOARD_MEMORY_SIZE = 2032;
	/** Where the name record is in that memory, and its size. */
	public static final int NAME_RECORD_OFFSET = 1936;
	public static final int NAME_RECORD_SIZE = 80;
	/**
	 * The calibration flags' bit 0 (C ABI 48): set, undocking writes the calibration image in RAM over
	 * the card's calibration file. See {@link DockCalibrationDump#ramNewer}.
	 */
	public static final int CALIBRATION_RAM_NEWER = 1;
	/** The most calibration image the unit holds in RAM, its two length bytes included (C ABI 48). */
	public static final int CALIBRATION_RAM_SIZE = 1024;

	private static final State[] STATES = State.values();

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mDock;

	public DockProtocol() {
		mDock = mLib.shimmer_host_core_logandstream_dock_new();
	}

	// --- Calls from the host ---------------------------------------------------------------------

	/**
	 * Call once the port is open: identifies the device (its MAC, asked twice if need be, its
	 * versions and expansion board) and reads its configuration; INITIALISED and READY, or an ERROR
	 * and FAILED.
	 */
	public Output connect(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_connect(dock(), monotonicMs, wallMs));
		return drain();
	}

	/** Bytes read from the port, in the order they arrived. */
	public Output receive(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_receive(dock(), bytes, bytes.length, monotonicMs, wallMs));
		return drain();
	}

	/** Call when {@link #nextDeadline()} is due: a reply not come in 500 ms ends its request. */
	public Output tick(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_tick(dock(), monotonicMs, wallMs));
		return drain();
	}

	/** The port went: every request not yet ended ends unfinished; DISCONNECTED for good. */
	public Output linkLost(String reason, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_link_lost(dock(), reason, monotonicMs, wallMs));
		return drain();
	}

	/** READ BAT VALUE, as the Java driver's readBattStatus: a BATTERY, then its result. */
	public Output readBattery(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_read_battery(dock(), monotonicMs, wallMs));
		return drain();
	}

	/** READ CURR_LOCAL_TIME, as the Java driver's readCurrentTime: a REAL_TIME_CLOCK, then its result. */
	public Output readRealTimeClock(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_read_real_time_clock(dock(), monotonicMs, wallMs));
		return drain();
	}

	/** Sets the device's clock to {@code wallMs} when the frame is sent (WRITE RTC_CFG_TIME). */
	public Output setRealTimeClock(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_set_real_time_clock(dock(), monotonicMs, wallMs));
		return drain();
	}

	/** Reads the configuration again, as {@link #connect} reads it, into {@link #getConfiguration()}. */
	public Output readConfiguration(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_read_configuration(dock(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Writes the device's whole configuration as the host built it ({@link #editConfiguration()}):
	 * the 128-byte chunks that differ from what it holds, then read back. Its result counts the
	 * chunks written and the bytes the device stored otherwise. Bytes of another length fail the
	 * protocol.
	 * <p>
	 * From C ABI 31, unless {@link #setClockWithConfiguration} turned it off, the device's clock is
	 * set to the wall clock first (WRITE RTC_CFG_TIME, stamped when sent), as Consensys writes a
	 * docked device's configuration (BasicDock.CallableWriteConfig), even when no chunk differs; if
	 * the device does not acknowledge the clock, no chunk is sent. The result's message then starts
	 * "the clock set to the wall clock, then " or "the clock not set, so ".
	 */
	public Output writeConfiguration(byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_write_configuration(dock(), bytes, bytes.length, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Whether {@link #writeConfiguration} sets the device's clock to the wall clock first (C ABI 31),
	 * as Consensys does. True unless turned off.
	 */
	public boolean isClockWithConfiguration() {
		return mLib.shimmer_host_core_logandstream_dock_clock_with_configuration(dock()) == 1;
	}

	/**
	 * Turns off (false), or back on, the clock set that goes first in {@link #writeConfiguration}
	 * (C ABI 31). Off, a configuration write leaves the device's clock alone. It sends nothing and can
	 * change at any time; a write takes the setting as it is when called.
	 */
	public void setClockWithConfiguration(boolean on) {
		check(mLib.shimmer_host_core_logandstream_dock_set_clock_with_configuration(dock(), on ? 1 : 0));
	}

	/**
	 * Reads {@code length} bytes of the expansion board's memory from host {@code offset} (0 to 2031),
	 * in chunks of 128: an EXPANSION_BOARD_MEMORY, then its result. A range outside the memory fails
	 * the protocol.
	 */
	public Output readExpansionBoardMemory(int offset, int length, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_read_expansion_board_memory(dock(), offset, length, monotonicMs, wallMs));
		return drain();
	}

	/** Writes bytes to the expansion board's memory at host {@code offset}, in chunks of 128. */
	public Output writeExpansionBoardMemory(int offset, byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_write_expansion_board_memory(dock(), offset, bytes, bytes.length,
				monotonicMs, wallMs));
		return drain();
	}

	/**
	 * READ RADIO_BLUETOOTH BT_FW_VER, as the Java driver's readBtFwVersion: complete, the result's
	 * message is the module's own text (empty if the firmware has none).
	 */
	public Output readBluetoothModuleVersion(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_read_bluetooth_module_version(dock(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Runs the factory self-test's suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED states),
	 * as {@link LogAndStreamProtocol#startFactoryTest} does over Bluetooth: FACTORY_TESTING, then one
	 * {@link Event.Type#FACTORY_TEST_RESULT} with the report, then READY. Calls made meanwhile wait.
	 */
	public Output startFactoryTest(int suite, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_start_factory_test(dock(), suite, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * READ RTC_CFG_TIME, as the Java driver's readRealWorldClockConfigTime: the time the device's
	 * clock was last set to, the result's message, and {@link #getClockSetTime()} then.
	 */
	public Output readClockSetTime(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_read_clock_set_time(dock(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * WRITE CARD_ID, as the Java driver's writeDaughterCardId: bytes into the expansion board's
	 * 16-byte identity page at {@code offset}, then the page read back and the board it names taken
	 * into {@link #getDeviceIdentity()}; the result's message names it. A range outside the page fails
	 * the protocol and is not sent.
	 */
	public Output writeExpansionBoardId(int offset, byte[] bytes, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_write_expansion_board_id(dock(), offset, bytes, bytes.length,
				monotonicMs, wallMs));
		return drain();
	}

	/**
	 * WRITE ENTER_BOOTLOADER, as the Java driver's writeJumpToBootloaderMode: a Shimmer3R reboots into
	 * its bootloader {@code seconds} from now (0 cancels one armed before). A Shimmer3, and a
	 * Shimmer3R before LogAndStream v1.00.027, are not sent it: the result is
	 * {@link DockResult.Outcome#BAD_COMMAND} at once, saying why.
	 */
	public Output enterBootloader(int seconds, long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_enter_bootloader(dock(), seconds, monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Programs the board's identity, its SR number (C ABI 24), as Consensys's factory build does
	 * (DockManager.writeExpansionBoardId): the whole 16-byte identity page at offset 0,
	 * {@code [boardId, revision, specialRevision, 0xFF x 13]}, written and read back as
	 * {@link #writeExpansionBoardId} does, its result that request's. A page that reads back other
	 * than written ends {@link DockResult.Outcome#MALFORMED_REPLY}; an ID of 0 or 255 is not sent,
	 * {@link DockResult.Outcome#BAD_ARGUMENT} at once.
	 *
	 * @throws IllegalArgumentException for a value that is not a byte
	 */
	public Output writeExpansionBoard(int boardId, int revision, int specialRevision, long monotonicMs,
			long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_write_expansion_board(dock(), boardId, revision, specialRevision,
				monotonicMs, wallMs));
		return drain();
	}

	// --- The docked calibration (C ABI 48) -----------------------------------------------------------

	/**
	 * READ CALIB_DUMP with length 0 (C ABI 48): a {@link Event.Type#CALIBRATION_DUMP} with the flags and
	 * the change count and no image ({@link DockCalibrationDump#of}), then its result, whose message
	 * says what the flag means. Firmware without the property answers BAD_CMD: the result is
	 * {@link DockResult.Outcome#BAD_COMMAND}, saying it is not supported, and the dock stays READY.
	 */
	public Output readCalibrationFlags(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_read_calibration_flags(dock(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * Reads the calibration image in RAM, whole (C ABI 48): READ CALIB_DUMP in pages of 128 from
	 * offset 0, then one {@link Event.Type#CALIBRATION_DUMP} with the image, a calibration dump as the
	 * card's file holds one, and its result. If the image changes between pages, a DISCARDED says so
	 * and it is read again; after three reads that each changed, the result is
	 * {@link DockResult.Outcome#CHANGED_DURING_READ}. A length past {@link #CALIBRATION_RAM_SIZE} ends
	 * {@link DockResult.Outcome#MALFORMED_REPLY}.
	 */
	public Output readCalibrationDump(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_read_calibration_dump(dock(), monotonicMs, wallMs));
		return drain();
	}

	/**
	 * WRITE CALIB_DUMP 0 (C ABI 48): clears the flag, so that at undock the unit loads the card's
	 * calibration file rather than writing its image in RAM over it. Clear it only once the file the
	 * unit should take has been written (bindings/HOST.md).
	 */
	public Output clearCalibrationFlag(long monotonicMs, long wallMs) {
		check(mLib.shimmer_host_core_logandstream_dock_clear_calibration_flag(dock(), monotonicMs, wallMs));
		return drain();
	}

	// --- Queries -----------------------------------------------------------------------------------

	/**
	 * The time the device's clock was last set to, in milliseconds since 1970, as
	 * {@link #readClockSetTime} last read it; null before.
	 */
	public Long getClockSetTime() {
		double ms = mLib.shimmer_host_core_logandstream_dock_clock_set_time(dock());
		return Double.isNaN(ms) ? null : (long) ms;
	}

	/** DISCONNECTED, CONNECTING, READY, FAILED or FACTORY_TESTING. */
	public State getState() {
		int state = mLib.shimmer_host_core_logandstream_dock_state(dock());
		check(state);
		return STATES[state];
	}

	/** When to call {@link #tick} next, on the monotonic clock, or Long.MAX_VALUE if nothing is pending. */
	public long nextDeadline() {
		long deadline = mLib.shimmer_host_core_logandstream_dock_next_deadline(dock());
		return deadline < 0 ? Long.MAX_VALUE : deadline;
	}

	/** The MAC the device answered READ MAC with, 12 upper-case hex digits; null before. */
	public String getMacAddress() {
		return text(mLib.shimmer_host_core_logandstream_dock_mac_address(dock()));
	}

	/** The configuration bytes the device holds, as last read; empty before. */
	public byte[] getConfiguration() {
		IntByReference len = new IntByReference();
		Pointer bytes = mLib.shimmer_host_core_logandstream_dock_configuration(dock(), len);
		return bytes == null ? new byte[0] : bytes.getByteArray(0, len.getValue());
	}

	/** The device's hardware, firmware and expansion board; null before the configuration is read. */
	public DeviceIdentity getDeviceIdentity() {
		int[] items = new int[8];
		for (int i = 0; i < items.length; i++) {
			items[i] = mLib.shimmer_host_core_logandstream_dock_device(dock(), NativeLibrary.DEVICE_HARDWARE_VERSION + i);
			if (items[i] < 0) {
				return null;
			}
		}
		return new DeviceIdentity(items);
	}

	/**
	 * The configuration the device holds, to edit as {@link LogAndStreamProtocol#editConfiguration()}
	 * gives a Bluetooth device's; null before it is read. Write its bytes with
	 * {@link #writeConfiguration}, and close it when done.
	 */
	public Configuration editConfiguration() {
		Pointer config = mLib.shimmer_host_core_logandstream_config_new_from_dock(dock());
		return config == null ? null : new Configuration(config);
	}

	// --- The calibrations, their warnings and the bytes the firmware rewrites (C ABI 36) -------------

	/**
	 * The device's calibrations, as {@link LogAndStreamProtocol#getCalibrations()} gives a connection's:
	 * the configuration's calibration blocks (for the ranges in use) over each sensor's defaults, since
	 * the dock reads no calibration dump. Empty before the configuration is read; listed afresh each
	 * time.
	 */
	public List<Calibration> getCalibrations() {
		Pointer d = dock();
		int n = mLib.shimmer_host_core_logandstream_dock_calibration_count(d);
		List<Calibration> out = new ArrayList<>(n);
		for (int i = 0; i < n; i++) {
			IntByReference count = new IntByReference();
			Pointer values = mLib.shimmer_host_core_logandstream_dock_calibration_values(d, i, count);
			double[] v = values == null ? new double[0] : values.getDoubleArray(0, count.getValue());
			String sensor = text(mLib.shimmer_host_core_logandstream_dock_calibration_sensor_key(d, i));
			String rangeLabel = text(mLib.shimmer_host_core_logandstream_dock_calibration_range_label(d, i));
			out.add(new Calibration(mLib.shimmer_host_core_logandstream_dock_calibration_sensor_id(d, i),
					mLib.shimmer_host_core_logandstream_dock_calibration_range(d, i), sensor == null ? "" : sensor,
					rangeLabel == null ? "" : rangeLabel, v));
		}
		return out;
	}

	/**
	 * What to tell a person about those calibrations, as
	 * {@link LogAndStreamProtocol#getCalibrationWarnings()} gives a connection's. Empty before the
	 * configuration is read; found afresh each time.
	 */
	public List<CalibrationWarning> getCalibrationWarnings() {
		Pointer d = dock();
		return CalibrationWarning.list(mLib.shimmer_host_core_logandstream_dock_calibration_warning_count(d),
				i -> mLib.shimmer_host_core_logandstream_dock_calibration_warning_key(d, i),
				i -> mLib.shimmer_host_core_logandstream_dock_calibration_warning(d, i));
	}

	/**
	 * The configuration bytes the firmware rewrites itself on a write, as
	 * {@link LogAndStreamProtocol#getConfigRewrittenRanges()} gives a connection's. Empty before the
	 * device's versions are read.
	 */
	public List<RewrittenRange> getConfigRewrittenRanges() {
		Pointer d = dock();
		int n = mLib.shimmer_host_core_logandstream_dock_config_rewritten_range_count(d);
		List<RewrittenRange> out = new ArrayList<>(n);
		for (int i = 0; i < n; i++) {
			out.add(new RewrittenRange(mLib.shimmer_host_core_logandstream_dock_config_rewritten_range_start(d, i),
					mLib.shimmer_host_core_logandstream_dock_config_rewritten_range_length(d, i),
					mLib.shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d, i)));
		}
		return Collections.unmodifiableList(out);
	}

	// --- The names, in the expansion board's memory --------------------------------------------------

	/** Why this device's firmware has no name record; null if it has one (and before connect). */
	public String getNamesUnsupported() {
		return text(mLib.shimmer_host_core_logandstream_dock_names_unsupported(dock()));
	}

	/**
	 * Reads a name record, the bytes an EXPANSION_BOARD_MEMORY at {@link #NAME_RECORD_OFFSET} gave:
	 * true if the firmware takes it (it uses its stock names otherwise). Its names are then
	 * {@link #getNames()}, and why it is not valid {@link #getNamesProblem()}.
	 */
	public boolean readNames(byte[] record) {
		int valid = mLib.shimmer_host_core_logandstream_dock_read_names(dock(), record, record.length);
		check(valid);
		return valid == 1;
	}

	/** The names of the record {@link #readNames} last read, as far as they could be read; null before. */
	public Names getNames() {
		String[] n = new String[4];
		for (int f = 0; f < 4; f++) {
			n[f] = text(mLib.shimmer_host_core_logandstream_dock_names(dock(), f));
			if (n[f] == null) {
				return null;
			}
		}
		return new Names(n[0], n[1], n[2], n[3]);
	}

	/** Whether the record {@link #readNames} last read is one the firmware takes; null before one is read. */
	public Boolean getNamesValid() {
		return getNames() == null ? null : Boolean.valueOf(getNamesProblem() == null);
	}

	/** Why the record {@link #readNames} last read is not valid; null if it is, or before one is read. */
	public String getNamesProblem() {
		return text(mLib.shimmer_host_core_logandstream_dock_names_problem(dock()));
	}

	/**
	 * The platform that wrote the record {@link #readNames} last read (C ABI 47), whether the record
	 * is valid or not; null before one is read.
	 */
	public NamePlatform getNamesPlatform() {
		return NamePlatform.of(mLib.shimmer_host_core_logandstream_dock_names_platform(dock()));
	}

	/**
	 * The 80-byte record of these names for this device, to write at {@link #NAME_RECORD_OFFSET} with
	 * {@link #writeExpansionBoardMemory}; null before the device is identified, or for a name it would
	 * not take ({@link #nameProblem} says why).
	 */
	public byte[] buildNames(Names names) {
		IntByReference len = new IntByReference();
		Pointer record = mLib.shimmer_host_core_logandstream_dock_build_names(dock(), names.btClassic, names.ble,
				names.usbProduct, names.usbManufacturer, len);
		return record == null ? null : record.getByteArray(0, len.getValue());
	}

	/** As {@link LogAndStreamProtocol#nameLimit}, for the docked device. */
	public int nameLimit(int field) {
		return mLib.shimmer_host_core_logandstream_dock_name_limit(dock(), field);
	}

	/** As {@link LogAndStreamProtocol#nameProblem}, for the docked device. */
	public String nameProblem(int field, String text) {
		return text(mLib.shimmer_host_core_logandstream_dock_name_problem(dock(), field, text));
	}

	/** As {@link LogAndStreamProtocol#namePreview}, with the MAC the device answered READ MAC with. */
	public String namePreview(int field, String text) {
		String name = text(mLib.shimmer_host_core_logandstream_dock_name_preview(dock(), field, text));
		return name == null ? "" : name;
	}

	/** As {@link LogAndStreamProtocol#stockName}, for the docked device. */
	public String stockName(int field) {
		String name = text(mLib.shimmer_host_core_logandstream_dock_stock_name(dock(), field));
		return name == null ? "" : name;
	}

	/** Frees the core's dock. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mDock != null) {
			mLib.shimmer_host_core_logandstream_dock_free(mDock);
			mDock = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	private Pointer dock() {
		if (mDock == null) {
			throw new IllegalStateException("this DockProtocol is closed");
		}
		return mDock;
	}

	private static void check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this dock can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
	}

	/** Everything the last call produced: every write, then every event. */
	private Output drain() {
		Pointer d = dock();
		IntByReference len = new IntByReference();
		List<byte[]> writes = new ArrayList<byte[]>();
		for (Pointer w = mLib.shimmer_host_core_logandstream_dock_next_write(d, len); w != null; w = mLib.shimmer_host_core_logandstream_dock_next_write(d, len)) {
			writes.add(w.getByteArray(0, len.getValue()));
		}
		List<Event> events = new ArrayList<Event>();
		for (int kind = mLib.shimmer_host_core_logandstream_dock_next_event(d); kind != NativeLibrary.EVENT_NONE; kind = mLib.shimmer_host_core_logandstream_dock_next_event(d)) {
			events.add(event(d, kind, len));
		}
		return new Output(writes, events);
	}

	private Event event(Pointer d, int kind, IntByReference len) {
		String message = text(mLib.shimmer_host_core_logandstream_dock_event_text(d));
		Pointer values = mLib.shimmer_host_core_logandstream_dock_event_values(d, len);
		double[] v = values == null ? null : values.getDoubleArray(0, len.getValue());
		switch (kind) {
		case NativeLibrary.EVENT_STATE_CHANGED:
			return new Event(Event.Type.STATE_CHANGED, STATES[mLib.shimmer_host_core_logandstream_dock_event_state(d)], null, null, null);
		case NativeLibrary.EVENT_INITIALISED:
			return new Event(Event.Type.INITIALISED, null, message, null, null);
		case NativeLibrary.EVENT_ERROR:
			return new Event(Event.Type.ERROR, null, message, null, null);
		case NativeLibrary.EVENT_DISCARDED:
			return new Event(Event.Type.DISCARDED, null, message, null, null);
		case NativeLibrary.EVENT_LINK_LOST:
			return new Event(Event.Type.LINK_LOST, null, message, null, null);
		case NativeLibrary.EVENT_BATTERY:
			return new Event(Event.Type.BATTERY, null, message, v, null);
		case NativeLibrary.EVENT_REAL_TIME_CLOCK:
			return new Event(Event.Type.REAL_TIME_CLOCK, null, null, v, null);
		case NativeLibrary.EVENT_FACTORY_TEST_RESULT:
			return new Event(Event.Type.FACTORY_TEST_RESULT, null, message, v, null);
		case NativeLibrary.EVENT_EXPANSION_BOARD_MEMORY: {
			Pointer bytes = mLib.shimmer_host_core_logandstream_dock_event_bytes(d, len);
			return new Event(Event.Type.EXPANSION_BOARD_MEMORY, null, null, v, bytes.getByteArray(0, len.getValue()));
		}
		case NativeLibrary.EVENT_DOCK_RESULT:
			return new Event(Event.Type.DOCK_RESULT, null, message, v, null);
		case NativeLibrary.EVENT_CALIBRATION_DUMP: {
			// For the flags alone the pointer is not null but holds nothing: never read.
			Pointer bytes = mLib.shimmer_host_core_logandstream_dock_event_bytes(d, len);
			byte[] image = bytes == null || len.getValue() == 0 ? new byte[0] : bytes.getByteArray(0, len.getValue());
			return new Event(Event.Type.CALIBRATION_DUMP, null, null, v, image);
		}
		default:
			throw new IllegalStateException("unknown dock event kind " + kind + " from the shimmer-host-core library");
		}
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
