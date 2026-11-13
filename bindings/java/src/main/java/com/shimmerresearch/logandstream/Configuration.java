package com.shimmerresearch.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;
import com.sun.jna.ptr.LongByReference;

/**
 * A device's configuration bytes under edit, changed as the Java driver changes them, from the
 * shimmer-logandstream library: the same implementation every platform uses, here through its C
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
 * ({@link #setEventChannel}, {@link #setAudio}). Raw audio records speech: ask the user before
 * writing an audio_mode that keeps it ({@link #audioModeRecordsSpeech}). {@link #applyFirmwareRules}
 * makes the checks the connected device's firmware will make, so that what is written is what reads
 * back.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class Configuration implements AutoCloseable {

	/** A setting this configuration has: see {@link Configuration#getSettings()}. */
	public static final class Setting {
		/** Its name, e.g. "gyro_range": the same in every release and binding. */
		public final String key;
		/** What the Java driver calls it, for display. */
		public final String label;
		/** Text (a name: {@link Configuration#getText}) rather than a number. */
		public final boolean isText;
		/** Why it can be read but not set; null if it can be set. */
		public final String readOnly;
		/** The values it takes where it is a choice; empty for a number or text. */
		public final List<SettingOption> options;

		Setting(String key, String label, boolean isText, String readOnly, List<SettingOption> options) {
			this.key = key;
			this.label = label;
			this.isText = isText;
			this.readOnly = readOnly;
			this.options = options;
		}

		@Override
		public String toString() {
			return key;
		}
	}

	/** One value a setting takes, with the Java driver's label for it. */
	public static final class SettingOption {
		public final long value;
		public final String label;

		SettingOption(long value, String label) {
			this.value = value;
			this.label = label;
		}

		@Override
		public String toString() {
			return value + " " + label;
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
		mConfig = mLib.shimmer_logandstream_config_new(hardwareVersion, firmwareMajor, firmwareMinor, firmwareInternal,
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
		Pointer bytes = mLib.shimmer_logandstream_config_bytes(config(), len);
		return bytes == null ? new byte[0] : bytes.getByteArray(0, len.getValue());
	}

	/** The sampling rate the bytes hold, in Hz. */
	public double getSamplingRate() {
		return mLib.shimmer_logandstream_config_sampling_rate(config());
	}

	/**
	 * Sets the sampling rate as the Java driver does: corrected to one the device's clock divides to,
	 * and every sensor's own rate re-derived from it.
	 */
	public void setSamplingRate(double rateHz) {
		check(mLib.shimmer_logandstream_config_set_sampling_rate(config(), rateHz));
	}

	/** The settings this device has, as they stand: list them again after an edit. */
	public List<Setting> getSettings() {
		Pointer c = config();
		int count = mLib.shimmer_logandstream_config_setting_count(c);
		List<Setting> settings = new ArrayList<Setting>(count);
		for (int i = 0; i < count; i++) {
			int optionCount = mLib.shimmer_logandstream_config_setting_option_count(c, i);
			List<SettingOption> options = new ArrayList<SettingOption>(optionCount);
			for (int j = 0; j < optionCount; j++) {
				options.add(new SettingOption(mLib.shimmer_logandstream_config_setting_option_value(c, i, j),
						text(mLib.shimmer_logandstream_config_setting_option_label(c, i, j))));
			}
			settings.add(new Setting(text(mLib.shimmer_logandstream_config_setting_key(c, i)),
					text(mLib.shimmer_logandstream_config_setting_label(c, i)),
					mLib.shimmer_logandstream_config_setting_is_text(c, i) == 1,
					text(mLib.shimmer_logandstream_config_setting_read_only(c, i)), Collections.unmodifiableList(options)));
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
		check(mLib.shimmer_logandstream_config_get(config(), key, value));
		return value.getValue();
	}

	/**
	 * Sets a number setting as the Java driver sets it.
	 *
	 * @throws IllegalArgumentException with why, for a setting this configuration does not have, one
	 *                                  that is read-only, or a value it does not take
	 */
	public void set(String key, long value) {
		check(mLib.shimmer_logandstream_config_set(config(), key, value));
	}

	/**
	 * A text setting's value.
	 *
	 * @throws IllegalArgumentException for a setting this configuration does not have, or a number one
	 */
	public String getText(String key) {
		String text = text(mLib.shimmer_logandstream_config_get_text(config(), key));
		if (text == null) {
			throw new IllegalArgumentException("no text setting " + key);
		}
		return text;
	}

	/**
	 * Sets a text setting as the Java driver sets it.
	 *
	 * @throws IllegalArgumentException with why, as {@link #set}
	 */
	public void setText(String key, String text) {
		check(mLib.shimmer_logandstream_config_set_text(config(), key, text));
	}

	/** The sensors this device can turn on, by name (e.g. "gyro", "gsr"). */
	public List<String> getSensors() {
		Pointer c = config();
		int count = mLib.shimmer_logandstream_config_sensor_count(c);
		List<String> sensors = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			sensors.add(text(mLib.shimmer_logandstream_config_sensor_key(c, i)));
		}
		return Collections.unmodifiableList(sensors);
	}

	/**
	 * Whether a sensor is on.
	 *
	 * @throws IllegalArgumentException for a sensor this device does not have
	 */
	public boolean isSensorEnabled(String key) {
		int on = mLib.shimmer_logandstream_config_sensor_enabled(config(), key);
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
		check(mLib.shimmer_logandstream_config_set_sensor_enabled(c, key, on ? 1 : 0));
		int count = mLib.shimmer_logandstream_config_note_count(c);
		List<String> notes = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			notes.add(text(mLib.shimmer_logandstream_config_note(c, i)));
		}
		return Collections.unmodifiableList(notes);
	}

	/**
	 * What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an IMU
	 * slower than the sampling rate. Empty if nothing.
	 */
	public List<String> getProblems() {
		Pointer c = config();
		int count = mLib.shimmer_logandstream_config_problem_count(c);
		List<String> problems = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			problems.add(text(mLib.shimmer_logandstream_config_problem(c, i)));
		}
		return Collections.unmodifiableList(problems);
	}

	/**
	 * Says whether the firmware these bytes are for has the event channel (C ABI 22), which brings
	 * configuration byte 232's settings in or takes them out: for bytes read some other way. List the
	 * settings again after. Ignored for bytes too short to hold the byte.
	 */
	public void setEventChannel(boolean on) {
		check(mLib.shimmer_logandstream_config_set_event_channel(config(), on ? 1 : 0));
	}

	/**
	 * Says whether the firmware these bytes are for records audio (C ABI 22), which brings
	 * configuration byte 233's settings in or takes them out, as {@link #setEventChannel} does byte
	 * 232's. Ignored on a Shimmer3, which has no microphone.
	 */
	public void setAudio(boolean on) {
		check(mLib.shimmer_logandstream_config_set_audio(config(), on ? 1 : 0));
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
		int changed = mLib.shimmer_logandstream_config_apply_firmware_rules(protocol.handle(), config());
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
		int records = NativeLibrary.Holder.LIB.shimmer_logandstream_audio_mode_records_speech(value);
		if (records < 0) {
			throw new IllegalArgumentException("an audio mode is a byte, not " + value);
		}
		return records == 1;
	}

	/** Frees the core's configuration. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mConfig != null) {
			mLib.shimmer_logandstream_config_free(mConfig);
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
			throw new IllegalArgumentException(text(mLib.shimmer_logandstream_config_message(config())));
		}
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-logandstream library failed internally; this Configuration can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-logandstream library refused the call (" + code + ")");
		}
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
