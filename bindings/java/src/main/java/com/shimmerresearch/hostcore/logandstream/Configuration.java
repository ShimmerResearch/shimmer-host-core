package com.shimmerresearch.hostcore.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.DoubleByReference;
import com.sun.jna.ptr.IntByReference;
import com.sun.jna.ptr.LongByReference;
import com.sun.jna.ptr.PointerByReference;

import com.shimmerresearch.hostcore.Setting;
import com.shimmerresearch.hostcore.SettingOption;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A device's configuration bytes under edit, changed as the Java driver changes them, from the
 * shimmer-host-core library: the same implementation every platform uses, here through its C
 * ABI. A connected device's ({@link LogAndStreamProtocol#editConfiguration()}), or bytes read some
 * other way with the device's hardware, firmware and expansion board (the constructor).
 * <p>
 * Each change is edited into the bytes; only the fields it owns change, and nothing reaches the
 * device until the host writes {@link #getBytes()} with {@link LogAndStreamProtocol#writeConfiguration}.
 * Settings are numbers or text, by name ("gyro_range", "gsr_range", "device_name", ...):
 * {@link #getSettings()} lists those this device has, with the Java driver's labels, their options
 * and why one is read-only, and {@link #get}, {@link #set}, {@link #getText} and {@link #setText}
 * read and change them. A range change also writes the device's calibration for the new range, as
 * the driver does. Sensors are turned on and off by name ("gyro", "gsr", ...) with the driver's
 * rules: {@link #setSensorEnabled} turns off the sensors a change conflicts with, applies each
 * sensor's defaults and the expansion power, and returns what else it changed.
 * {@link #getProblems()} says what the bytes as they stand break. A change that is refused (no such
 * setting or sensor, a read-only setting, a value it does not take) throws
 * IllegalArgumentException with the core's reason, and changes nothing. The settings and their
 * options can change with an edit (a rate's options follow its low-power mode): list them again
 * after one.
 * <p>
 * Configuration byte 232 holds the event channel's settings (button_mode, log_triggers, ttl_input)
 * and byte 233 a Shimmer3R's audio_mode and sound_level (C ABI 22). A configuration offers a byte's
 * settings only where the firmware has the byte: a connected device's where the device had said so
 * when it was taken (probe first), and bytes read some other way once the host says so
 * ({@link #setEventChannel}, {@link #setAudio}). log_triggers is held, not offered, while button_mode
 * is "As before" ({@link #settingGate} says why), and still read and set by name. Raw audio records speech: ask the user before
 * writing an audio_mode that keeps it ({@link #audioModeRecordsSpeech}). {@link #applyFirmwareRules}
 * makes the checks the connected device's firmware will make, so that what is written is what reads
 * back.
 * <p>
 * Byte 232's button_mode holds two settings a host can show apart (C ABI 23): whether every press and
 * release is recorded, and what a press does to logging ({@link ButtonLogging}).
 * {@link #splitButtonMode} splits a value as the firmware reads it, {@link #joinButtonMode} joins the
 * two into the mode to set (none where the firmware has no mode for them together),
 * {@link #withPressRecording} turns recording on in a value, and {@link #buttonLoggingOptions} lists
 * what a press can do, with labels.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class Configuration implements AutoCloseable {

	/** One ExG mode a device has, as a picker lists it (C ABI 34). */
	public static final class ExgMode {
		public final String label;
		/** The sensor key {@link #setSensorEnabled} takes for it. */
		public final String sensor;

		ExgMode(String label, String sensor) {
			this.label = label;
			this.sensor = sensor;
		}
	}

	/** One enabled sensor's own rate against the sampling rate (C ABI 34). */
	public static final class RateRow {
		public final String sensor;
		public final double hz;
		/** The sensor takes a sample at least as often as the stream's. */
		public final boolean covers;

		RateRow(String sensor, double hz, boolean covers) {
			this.sensor = sensor;
			this.hz = hz;
			this.covers = covers;
		}
	}

	// Configuration byte 232's button modes (bits 0-2), as joinButtonMode gives them (C ABI 23).

	/** As before: Start Logging On Button Press (byte 217 bit 5) decides. */
	public static final int BUTTON_MODE_LEGACY = 0;
	public static final int BUTTON_MODE_DISABLED = 1;
	/** A press starts and stops logging. */
	public static final int BUTTON_MODE_SINGLE_PRESS = 2;
	/** A double press starts and stops logging. */
	public static final int BUTTON_MODE_DOUBLE_PRESS = 3;
	/** A double press starts and stops logging, and every press and release is recorded. */
	public static final int BUTTON_MODE_DOUBLE_RECORDED = 4;
	/** Every press and release recorded, logging untouched. */
	public static final int BUTTON_MODE_RECORDED = 5;

	/** What a press of the user button does to logging, each with its C ABI code (SHIMMER_BUTTON_LOGGING_; C ABI 23). */
	public enum ButtonLogging {
		/** Start Logging On Button Press (byte 217 bit 5) decides, as before (mode 0). */
		AS_BEFORE(0),
		/** A press never starts or stops logging (modes 1 and 5). */
		NONE(1),
		/** A press starts and stops logging (mode 2). */
		SINGLE_PRESS(2),
		/** A double press starts and stops logging (modes 3 and 4). */
		DOUBLE_PRESS(3);

		final int code;

		ButtonLogging(int code) {
			this.code = code;
		}

		/** The choice of a code the library gave. */
		static ButtonLogging of(int code) {
			for (ButtonLogging logging : values()) {
				if (logging.code == code) {
					return logging;
				}
			}
			throw new IllegalStateException("unknown button logging " + code + " from the shimmer-host-core library");
		}
	}

	/**
	 * The two settings byte 232's button mode holds (C ABI 23), which a host can show apart: whether
	 * every press and release is recorded, and what a press does to logging.
	 */
	public static final class ButtonModeParts {
		public final boolean recordsPresses;
		public final ButtonLogging logging;

		ButtonModeParts(boolean recordsPresses, ButtonLogging logging) {
			this.recordsPresses = recordsPresses;
			this.logging = logging;
		}

		@Override
		public String toString() {
			return (recordsPresses ? "presses recorded, " : "") + logging;
		}
	}

	/**
	 * What a configuration's device's board supports of the event channel's inputs (C ABI 45):
	 * {@link Configuration#boardSupport}. A Shimmer3R with an SR48-6-0 board has neither; every other
	 * board has both.
	 */
	public static final class BoardSupport {
		/** The board passes the button's presses to the firmware, which can record them. */
		public final boolean recordsPresses;
		/** The board has the TTL input. */
		public final boolean ttlInput;

		BoardSupport(boolean recordsPresses, boolean ttlInput) {
			this.recordsPresses = recordsPresses;
			this.ttlInput = ttlInput;
		}

		@Override
		public boolean equals(Object o) {
			if (!(o instanceof BoardSupport)) {
				return false;
			}
			BoardSupport b = (BoardSupport) o;
			return recordsPresses == b.recordsPresses && ttlInput == b.ttlInput;
		}

		@Override
		public int hashCode() {
			return (recordsPresses ? 1 : 0) | (ttlInput ? 2 : 0);
		}

		@Override
		public String toString() {
			return "presses " + (recordsPresses ? "recorded" : "not recorded") + ", TTL input " + (ttlInput ? "present" : "absent");
		}
	}

	/**
	 * What configuration byte 232 does on a device as the bytes stand, as the firmware works it out
	 * with byte 217 and the board (C ABI 45): {@link Configuration#buttonLogModeBehaviour}.
	 */
	public static final class ButtonLogModeBehaviour {
		/** A press starts and stops logging. */
		public final boolean pressTogglesLogging;
		/** It takes a double press. */
		public final boolean doublePress;
		/** Every press is recorded in the event file. */
		public final boolean recordsPresses;
		/** Undocking starts logging. */
		public final boolean undockStartsLogging;
		/** Nothing can start SD logging. */
		public final boolean loggingDisabled;
		/** The button does nothing, its LED included. */
		public final boolean buttonDisabled;

		ButtonLogModeBehaviour(int flags) {
			pressTogglesLogging = (flags & 1) != 0;
			doublePress = (flags & 2) != 0;
			recordsPresses = (flags & 4) != 0;
			undockStartsLogging = (flags & 8) != 0;
			loggingDisabled = (flags & 16) != 0;
			buttonDisabled = (flags & 32) != 0;
		}

		private int flags() {
			return (pressTogglesLogging ? 1 : 0) | (doublePress ? 2 : 0) | (recordsPresses ? 4 : 0) | (undockStartsLogging ? 8 : 0)
					| (loggingDisabled ? 16 : 0) | (buttonDisabled ? 32 : 0);
		}

		@Override
		public boolean equals(Object o) {
			return o instanceof ButtonLogModeBehaviour && ((ButtonLogModeBehaviour) o).flags() == flags();
		}

		@Override
		public int hashCode() {
			return flags();
		}

		@Override
		public String toString() {
			List<String> holds = new ArrayList<>();
			if (pressTogglesLogging) holds.add(doublePress ? "a double press toggles logging" : "a press toggles logging");
			if (recordsPresses) holds.add("presses recorded");
			if (undockStartsLogging) holds.add("undocking starts logging");
			if (loggingDisabled) holds.add("logging disabled");
			if (buttonDisabled) holds.add("button disabled");
			return holds.isEmpty() ? "nothing" : String.join(", ", holds);
		}
	}

	/** One choice of what a press does to logging, with its label, as a setting offers it (C ABI 23). */
	public static final class ButtonLoggingOption {
		public final ButtonLogging logging;
		public final String label;

		ButtonLoggingOption(ButtonLogging logging, String label) {
			this.logging = logging;
			this.label = label;
		}

		@Override
		public String toString() {
			return label;
		}
	}

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mConfig;

	/**
	 * Configuration bytes read some other way (a docked device's, a file's), from a LogAndStream
	 * device with this hardware version, firmware version and expansion board (as
	 * {@link DeviceIdentity} gives them).
	 *
	 * @throws IllegalArgumentException for bytes too short to be a configuration, or hardware or
	 *                                  firmware this library does not support
	 */
	public Configuration(byte[] bytes, int hardwareVersion, int firmwareMajor, int firmwareMinor, int firmwareInternal,
			int expansionBoardId, int expansionBoardRevision, int expansionBoardSpecial) {
		mConfig = mLib.shimmer_host_core_logandstream_config_new(hardwareVersion, firmwareMajor, firmwareMinor, firmwareInternal,
				expansionBoardId, expansionBoardRevision, expansionBoardSpecial, bytes, bytes.length);
		if (mConfig == null) {
			throw new IllegalArgumentException(
					"bytes too short to be a configuration, or hardware or firmware this library does not support");
		}
	}

	/** A handle from {@link LogAndStreamProtocol#editConfiguration()}. */
	Configuration(Pointer config) {
		mConfig = config;
	}

	/** The bytes as edited so far, to write with {@link LogAndStreamProtocol#writeConfiguration}; a copy. */
	public byte[] getBytes() {
		IntByReference len = new IntByReference();
		Pointer bytes = mLib.shimmer_host_core_logandstream_config_bytes(config(), len);
		return bytes == null ? new byte[0] : bytes.getByteArray(0, len.getValue());
	}

	/** The sampling rate the bytes hold, in Hz. */
	public double getSamplingRate() {
		return mLib.shimmer_host_core_logandstream_config_sampling_rate(config());
	}

	/**
	 * Sets the sampling rate as the Java driver does: corrected to one the device's clock divides to,
	 * and every sensor's own rate re-derived from it.
	 */
	public void setSamplingRate(double rateHz) {
		check(mLib.shimmer_host_core_logandstream_config_set_sampling_rate(config(), rateHz));
	}

	/** The settings this device has, as they stand: list them again after an edit. */
	public List<Setting> getSettings() {
		Pointer c = config();
		int count = mLib.shimmer_host_core_logandstream_config_setting_count(c);
		List<Setting> settings = new ArrayList<Setting>(count);
		for (int i = 0; i < count; i++) {
			int optionCount = mLib.shimmer_host_core_logandstream_config_setting_option_count(c, i);
			List<SettingOption> options = new ArrayList<SettingOption>(optionCount);
			for (int j = 0; j < optionCount; j++) {
				options.add(new SettingOption(mLib.shimmer_host_core_logandstream_config_setting_option_value(c, i, j),
						text(mLib.shimmer_host_core_logandstream_config_setting_option_label(c, i, j))));
			}
			settings.add(new Setting(text(mLib.shimmer_host_core_logandstream_config_setting_key(c, i)),
					text(mLib.shimmer_host_core_logandstream_config_setting_label(c, i)),
					mLib.shimmer_host_core_logandstream_config_setting_is_text(c, i) == 1,
					text(mLib.shimmer_host_core_logandstream_config_setting_read_only(c, i)), Collections.unmodifiableList(options)));
		}
		return Collections.unmodifiableList(settings);
	}

	/**
	 * A number setting's value: an option's value, or the number itself.
	 *
	 * @throws IllegalArgumentException for a setting this configuration does not have, or a text one
	 */
	public long get(String key) {
		LongByReference value = new LongByReference();
		check(mLib.shimmer_host_core_logandstream_config_get(config(), key, value));
		return value.getValue();
	}

	/**
	 * Sets a number setting as the Java driver sets it.
	 *
	 * @throws IllegalArgumentException with why, for a setting this configuration does not have, one
	 *                                  that is read-only, or a value it does not take
	 */
	public void set(String key, long value) {
		check(mLib.shimmer_host_core_logandstream_config_set(config(), key, value));
	}

	/**
	 * A text setting's value.
	 *
	 * @throws IllegalArgumentException for a setting this configuration does not have, or a number one
	 */
	public String getText(String key) {
		String text = text(mLib.shimmer_host_core_logandstream_config_get_text(config(), key));
		if (text == null) {
			throw new IllegalArgumentException("no text setting " + key);
		}
		return text;
	}

	/**
	 * What a text setting becomes when it is set empty (C ABI 45), for a host to show as the field's
	 * placeholder: device_name "Shimmer_" and the last four hex digits of the MAC address the bytes
	 * hold, trial_name "DefaultTrial", as the Java driver names them.
	 *
	 * @throws IllegalArgumentException as {@link #getText} does
	 */
	public String defaultText(String key) {
		String text = text(mLib.shimmer_host_core_logandstream_config_default_text(config(), key));
		if (text == null) {
			throw new IllegalArgumentException("no text setting " + key);
		}
		return text;
	}

	/**
	 * Whether the bytes were never written (C ABI 45): the first six are 0xFF, as an erased
	 * configuration memory reads, until a host writes the device a configuration.
	 */
	public boolean isBlank() {
		int blank = mLib.shimmer_host_core_logandstream_config_blank(config());
		check(blank);
		return blank == 1;
	}

	/**
	 * Sets a text setting as the Java driver sets it.
	 *
	 * @throws IllegalArgumentException with why, as {@link #set}
	 */
	public void setText(String key, String text) {
		check(mLib.shimmer_host_core_logandstream_config_set_text(config(), key, text));
	}

	/** The sensors this device can turn on, by name (e.g. "gyro", "gsr"). */
	public List<String> getSensors() {
		Pointer c = config();
		int count = mLib.shimmer_host_core_logandstream_config_sensor_count(c);
		List<String> sensors = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			sensors.add(text(mLib.shimmer_host_core_logandstream_config_sensor_key(c, i)));
		}
		return Collections.unmodifiableList(sensors);
	}

	/**
	 * Whether a sensor is on.
	 *
	 * @throws IllegalArgumentException for a sensor this device does not have
	 */
	public boolean isSensorEnabled(String key) {
		int on = mLib.shimmer_host_core_logandstream_config_sensor_enabled(config(), key);
		if (on < 0) {
			throw new IllegalArgumentException("this device has no sensor " + key);
		}
		return on == 1;
	}

	/**
	 * Turns a sensor on or off with the Java driver's rules; what else that changed (a conflicting
	 * sensor turned off, the expansion power), one note each.
	 *
	 * @throws IllegalArgumentException with why, for a sensor this device does not have
	 */
	public List<String> setSensorEnabled(String key, boolean on) {
		Pointer c = config();
		check(mLib.shimmer_host_core_logandstream_config_set_sensor_enabled(c, key, on ? 1 : 0));
		int count = mLib.shimmer_host_core_logandstream_config_note_count(c);
		List<String> notes = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			notes.add(text(mLib.shimmer_host_core_logandstream_config_note(c, i)));
		}
		return Collections.unmodifiableList(notes);
	}

	/**
	 * Why a sensor cannot be turned on (the board lacks it, with the boards that have it and this one
	 * named; the hardware has no such part; this firmware cannot write it), or null when it can. A
	 * sensor that conflicts with one that is on can be turned on.
	 */
	public String sensorUnavailable(String key) {
		return text(mLib.shimmer_host_core_logandstream_config_sensor_unavailable(config(), key));
	}

	/** The ExG modes this device has, in a picker's order; none without ExG. */
	public List<ExgMode> getExgModes() {
		Pointer c = config();
		int count = mLib.shimmer_host_core_logandstream_config_exg_mode_count(c);
		List<ExgMode> modes = new ArrayList<ExgMode>(count);
		for (int i = 0; i < count; i++) {
			modes.add(new ExgMode(text(mLib.shimmer_host_core_logandstream_config_exg_mode_label(c, i)),
					text(mLib.shimmer_host_core_logandstream_config_exg_mode_sensor(c, i))));
		}
		return Collections.unmodifiableList(modes);
	}

	/** The index in {@link #getExgModes()} of the mode the chips are in; -1 for none. */
	public int getExgMode() {
		return mLib.shimmer_host_core_logandstream_config_exg_mode(config());
	}

	/**
	 * Puts the ExG chips in mode {@code index} of {@link #getExgModes()}, or off for -1: the mode's
	 * registers as the Java driver sets them, the other modes off with it. What else that changed,
	 * one note each.
	 *
	 * @throws IllegalArgumentException with why, for an index the device does not have
	 */
	public List<String> setExgMode(int index) {
		Pointer c = config();
		check(mLib.shimmer_host_core_logandstream_config_set_exg_mode(c, index));
		int count = mLib.shimmer_host_core_logandstream_config_note_count(c);
		List<String> notes = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			notes.add(text(mLib.shimmer_host_core_logandstream_config_note(c, i)));
		}
		return Collections.unmodifiableList(notes);
	}

	/**
	 * Replaces ExG chip {@code chip}'s (0 or 1) ten register bytes, configuration bytes 10-19 and then
	 * 20-29, as a host sets a bank it edits by hand (C ABI 47). Only those bytes change:
	 * {@link #getExgMode()}, the sensors and the ExG settings then read what the bank holds, and this
	 * configuration keeps all it knows of the device it was read from (the calibrations its dump gave
	 * for the ranges not in use, the button mode it was read in), which one made again from these
	 * bytes loses.
	 *
	 * @throws IllegalArgumentException with why, for another chip or for anything but ten bytes; nothing is changed
	 */
	public void setExgRegisters(int chip, byte[] registers) {
		if (registers == null) {
			throw new IllegalArgumentException("an ExG chip's registers are 10 bytes, not null");
		}
		if (chip < 0) {
			throw new IllegalArgumentException("no ExG chip " + chip + ": the chips are 0 and 1");
		}
		check(mLib.shimmer_host_core_logandstream_config_set_exg_registers(config(), chip, registers, registers.length));
	}

	/**
	 * Gives this configuration the unit's calibration dump (C ABI 49): the card's file
	 * {@code /Calibration/calib_<the last four hex digits of the MAC>}, or a GET_CALIB_DUMP reply. A
	 * unit read through a dock or its USB port gives its configuration and no calibrations, so until
	 * it has the file a range change can write only the new range's default. Each record for a
	 * sensor and range the device has replaces what this configuration held, except one for a range
	 * a calibration was typed for ({@link #setCalibrationForRange}). Docked, the card's file is the
	 * unit's calibration: the calibration block of each range in use takes the file's record where
	 * the two differ, as Consensys's configuration does, and no other byte changes. A dump that gives
	 * no record changes nothing.
	 *
	 * @return how many records it took; 0 for bytes that are not this kind of device's dump
	 * @throws IllegalArgumentException for null
	 */
	public int applyCalibrationDump(byte[] dump) {
		if (dump == null) {
			throw new IllegalArgumentException("a calibration dump is bytes, not null");
		}
		int taken = mLib.shimmer_host_core_logandstream_config_apply_calibration_dump(config(), dump, dump.length);
		check(taken);
		return taken;
	}

	/**
	 * Sets sensor {@code sensorId}'s (its calibration dump sensor ID) calibration at {@code range},
	 * any of its ranges (C ABI 49): offset and sensitivity x, y, z and the alignment matrix by rows,
	 * as the device takes them, dated {@code calibTimeMs} (milliseconds since 1970, this host's
	 * clock). For the range in use the sensor's calibration block takes it; for another a later
	 * change to that range writes it. A dump given after it does not replace it. A Shimmer3
	 * LSM303DLHC's mag block holds the mag range set's calibration, as the firmware files it.
	 *
	 * @throws IllegalArgumentException with why, for a sensor or range the device has no calibration
	 *         for, a value that is not a number, a time before 1970, or arrays of other lengths;
	 *         nothing is changed
	 */
	public void setCalibrationForRange(int sensorId, int range, double[] offset, double[] sensitivity, double[] alignment,
			long calibTimeMs) {
		if (offset == null || offset.length != 3 || sensitivity == null || sensitivity.length != 3) {
			throw new IllegalArgumentException("a calibration's offset and sensitivity are three values each");
		}
		if (alignment == null || alignment.length != 9) {
			throw new IllegalArgumentException("a calibration's alignment is nine values, by rows");
		}
		check(mLib.shimmer_host_core_logandstream_config_set_calibration_for_range(config(), sensorId, range, offset,
				sensitivity, alignment, calibTimeMs));
	}

	/**
	 * The calibration dump to write to the unit's card after a docked configuration write (C ABI
	 * 49), to {@code /Calibration/calib_<the last four hex digits of the MAC>}: every sensor and
	 * range as this configuration holds them, the file's records and the calibrations typed since.
	 * At undock the unit reads the file, and its calibration blocks follow it. Null until a dump was
	 * given ({@link #applyCalibrationDump}): without one, the ranges the unit has its own calibration
	 * for would be written back as defaults.
	 */
	public byte[] getCalibrationDump() {
		IntByReference len = new IntByReference();
		Pointer bytes = mLib.shimmer_host_core_logandstream_config_calibration_dump(config(), len);
		return bytes == null ? null : bytes.getByteArray(0, len.getValue());
	}

	/**
	 * Each enabled sensor's own rate against the sampling rate: the gyroscope, the wide-range
	 * accelerometer and the magnetometer, as their settings hold them.
	 */
	public List<RateRow> getRateRows() {
		Pointer c = config();
		int count = mLib.shimmer_host_core_logandstream_config_rate_row_count(c);
		List<RateRow> rows = new ArrayList<RateRow>(count);
		for (int i = 0; i < count; i++) {
			PointerByReference sensor = new PointerByReference();
			DoubleByReference hz = new DoubleByReference();
			IntByReference covers = new IntByReference();
			check(mLib.shimmer_host_core_logandstream_config_rate_row(c, i, sensor, hz, covers));
			rows.add(new RateRow(text(sensor.getValue()), hz.getValue(), covers.getValue() == 1));
		}
		return Collections.unmodifiableList(rows);
	}

	/**
	 * Why a setting is held or hidden (no event channel or audio yet, no microphone on a Shimmer3,
	 * the TCXO cleared by the firmware), or null when it is free.
	 */
	public String settingGate(String key) {
		return text(mLib.shimmer_host_core_logandstream_config_setting_gate(config(), key));
	}

	/**
	 * What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an IMU
	 * slower than the sampling rate. Empty if nothing.
	 */
	public List<String> getProblems() {
		Pointer c = config();
		int count = mLib.shimmer_host_core_logandstream_config_problem_count(c);
		List<String> problems = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			problems.add(text(mLib.shimmer_host_core_logandstream_config_problem(c, i)));
		}
		return Collections.unmodifiableList(problems);
	}

	/**
	 * What the device's board supports of the event channel's inputs, as the firmware decides it
	 * (C ABI 45): a Shimmer3R with an SR48-6-0 board neither records presses nor has the TTL input, and
	 * the firmware drops both from byte 232; every other board has both.
	 */
	public BoardSupport boardSupport() {
		int flags = mLib.shimmer_host_core_logandstream_config_board_support(config());
		check(flags);
		return new BoardSupport((flags & 1) != 0, (flags & 2) != 0);
	}

	/**
	 * What configuration byte 232 does on the device as the bytes stand, as the firmware works it out
	 * with Start Logging On Button Press (byte 217) and the board (C ABI 45); null without the event
	 * channel, whose firmware does not read the byte.
	 */
	public ButtonLogModeBehaviour buttonLogModeBehaviour() {
		int flags = mLib.shimmer_host_core_logandstream_config_button_log_mode_behaviour(config());
		return flags < 0 ? null : new ButtonLogModeBehaviour(flags);
	}

	/**
	 * Says whether the firmware these bytes are for has the event channel (C ABI 22), which brings
	 * configuration byte 232's settings in or takes them out: for bytes read some other way. List the
	 * settings again after. Ignored for bytes too short to hold the byte.
	 */
	public void setEventChannel(boolean on) {
		check(mLib.shimmer_host_core_logandstream_config_set_event_channel(config(), on ? 1 : 0));
	}

	/**
	 * Says whether the firmware these bytes are for records audio (C ABI 22), which brings
	 * configuration byte 233's settings in or takes them out, as {@link #setEventChannel} does byte
	 * 232's. Ignored on a Shimmer3, which has no microphone.
	 */
	public void setAudio(boolean on) {
		check(mLib.shimmer_host_core_logandstream_config_set_audio(config(), on ? 1 : 0));
	}

	/**
	 * Makes on this configuration the checks the connected device's firmware will make when it takes
	 * it (C ABI 22), so that what is written is what reads back: the TCXO setting cleared, always;
	 * where the device has said it has the event channel
	 * ({@link LogAndStreamProtocol#getEventChannel()}), byte 232 corrected, single touch cleared and
	 * Start Logging On Button Press held at the button mode's nearest equivalent; where it has said
	 * it records audio ({@link LogAndStreamProtocol#getAudio()}), byte 233 corrected. Call it before
	 * {@link LogAndStreamProtocol#writeConfiguration}.
	 *
	 * @return how many bytes it changed, 0 for none
	 */
	public int applyFirmwareRules(LogAndStreamProtocol protocol) {
		int changed = mLib.shimmer_host_core_logandstream_config_apply_firmware_rules(protocol.handle(), config());
		check(changed);
		return changed;
	}

	/**
	 * Whether a value of configuration byte 233, or of its audio_mode setting, keeps raw audio, which
	 * records speech (C ABI 22): modes 2 and 3, by its bits 0-1. Ask the user before writing one, and
	 * everyone near the device needs to know.
	 *
	 * @throws IllegalArgumentException for a value that is not a byte
	 */
	public static boolean audioModeRecordsSpeech(int value) {
		int records = NativeLibrary.Holder.LIB.shimmer_host_core_logandstream_audio_mode_records_speech(value);
		if (records < 0) {
			throw new IllegalArgumentException("an audio mode is a byte, not " + value);
		}
		return records == 1;
	}

	/**
	 * Whether the firmware has the sound-level channel, from configuration byte 233 as a host wrote it
	 * and as the device read it back (C ABI 45): true when bit 4 came back, false when the firmware
	 * cleared it, which it does where it has no such channel; null when the byte written did not set
	 * bit 4, which asks nothing. Ask only where the configuration has audio: firmware from before audio
	 * recording stores the byte as written.
	 *
	 * @throws IllegalArgumentException for a value that is not a byte
	 */
	public static Boolean soundLevelSupportedByReadback(int written, int readBack) {
		for (int value : new int[] { written, readBack }) {
			if (value < 0 || value > 255) {
				throw new IllegalArgumentException("byte 233 is a byte, not " + value);
			}
		}
		int has = NativeLibrary.Holder.LIB.shimmer_host_core_logandstream_sound_level_supported_by_readback(written, readBack);
		return has < 0 ? null : has == 1;
	}

	/**
	 * A value of configuration byte 232, or of its button_mode setting, as its two parts (C ABI 23):
	 * whether every press is recorded, and what a press does to logging, as the firmware reads the value
	 * (corrected first: a reserved mode, or a byte with bit 7 set, is as before).
	 *
	 * @throws IllegalArgumentException for a value that is not a byte
	 */
	public static ButtonModeParts splitButtonMode(int raw) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		int records = lib.shimmer_host_core_logandstream_button_mode_records_presses(raw);
		int logging = lib.shimmer_host_core_logandstream_button_mode_logging(raw);
		if (records < 0 || logging < 0) {
			throw new IllegalArgumentException("a button mode is a byte, not " + raw);
		}
		return new ButtonModeParts(records == 1, ButtonLogging.of(logging));
	}

	/**
	 * The button mode to set ({@link #BUTTON_MODE_LEGACY} and the others) for the two parts (C ABI 23);
	 * null where the firmware has no mode for them together: presses are recorded only with no press or
	 * a double press ({@link #canRecordPressesWith}).
	 */
	public static Integer joinButtonMode(boolean recordsPresses, ButtonLogging logging) {
		int mode = NativeLibrary.Holder.LIB.shimmer_host_core_logandstream_join_button_mode(recordsPresses ? 1 : 0, logging.code);
		if (mode == NativeLibrary.ERROR_REFUSED) {
			return null;
		}
		if (mode < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + mode + ")");
		}
		return mode;
	}

	/**
	 * Whether every press can be recorded while a press does {@code logging} to logging (C ABI 23): for
	 * none and for a double press, which the firmware has a mode for with recording.
	 */
	public static boolean canRecordPressesWith(ButtonLogging logging) {
		int can = NativeLibrary.Holder.LIB.shimmer_host_core_logandstream_can_record_presses_with(logging.code);
		if (can < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + can + ")");
		}
		return can == 1;
	}

	/**
	 * A value of configuration byte 232, corrected, with press recording turned on (C ABI 23): a single
	 * press moves to a double press, and as before to what Start Logging On Button Press
	 * ({@code userButtonEnable}, byte 217 bit 5) made of it.
	 *
	 * @throws IllegalArgumentException for a value that is not a byte
	 */
	public static int withPressRecording(int raw, boolean userButtonEnable) {
		int value = NativeLibrary.Holder.LIB.shimmer_host_core_logandstream_with_press_recording(raw, userButtonEnable ? 1 : 0);
		if (value < 0) {
			throw new IllegalArgumentException("a button mode is a byte, not " + raw);
		}
		return value;
	}

	/** The choices of what a press does to logging, as before first, with their labels (C ABI 23). */
	public static List<ButtonLoggingOption> buttonLoggingOptions() {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		int count = lib.shimmer_host_core_logandstream_button_logging_option_count();
		List<ButtonLoggingOption> options = new ArrayList<ButtonLoggingOption>(count);
		for (int i = 0; i < count; i++) {
			options.add(new ButtonLoggingOption(ButtonLogging.of(lib.shimmer_host_core_logandstream_button_logging_option_value(i)),
					lib.shimmer_host_core_logandstream_button_logging_option_label(i).getString(0, "UTF-8")));
		}
		return Collections.unmodifiableList(options);
	}

	/** Frees the core's configuration. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mConfig != null) {
			mLib.shimmer_host_core_logandstream_config_free(mConfig);
			mConfig = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	private Pointer config() {
		if (mConfig == null) {
			throw new IllegalStateException("this Configuration is closed");
		}
		return mConfig;
	}

	/** A change's outcome: a refusal throws with the core's reason, read at once. */
	private void check(int code) {
		if (code == NativeLibrary.ERROR_REFUSED) {
			throw new IllegalArgumentException(text(mLib.shimmer_host_core_logandstream_config_message(config())));
		}
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this Configuration can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
