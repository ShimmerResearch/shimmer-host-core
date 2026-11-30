package com.shimmerresearch.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;
import com.sun.jna.ptr.LongByReference;

/**
 * A Verisense's operational configuration under edit, from the shimmer-logandstream library: the
 * same implementation every platform uses, here through its C ABI. Made from the bytes the device
 * sent ({@link VerisenseMessages.Request#READ_OPERATIONAL_CONFIG}) on the board and firmware its
 * production configuration gives, and padded to the second-generation layout's 92 bytes, so that
 * every field is there; the host writes {@link #getBytes()} with
 * {@link VerisenseMessages#writeOperationalConfig}.
 * <p>
 * Settings are numbers by name ("accel1_rate", "bluetooth_enabled", ...): {@link #getSettings()}
 * lists those the board and firmware have, each with a label and its options where it is a choice,
 * worded as the firmware's documentation words them; every one can be set. {@link #set} writes a
 * setting into its field alone, a value past the field's limits held to them. Sensors are turned on
 * and off by name ("accel1", "gsr", ...): a sensor turned on whose rate is off gets a rate, and a
 * rate is turned off with the last sensor sharing it. After any change Bluetooth and USB are kept
 * as the firmware keeps them: never both off, and Bluetooth on for firmware before v2.01.003 or of
 * no known version. Each change returns what else it made, one note each. A change that is refused
 * (no such setting or sensor, a code the firmware reserves) throws IllegalArgumentException with the
 * core's reason, and changes nothing.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class VerisenseOperationalConfig implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mConfig;

	/**
	 * The operational configuration a Verisense sent, on the board and firmware its production
	 * configuration gives ({@link VerisensePayload.Kind#PRODUCTION_CONFIG}'s hardware_major,
	 * hardware_minor, firmware_major, firmware_minor and firmware_internal).
	 *
	 * @throws IllegalArgumentException for a board that is not a Verisense's, fewer than the 50 bytes
	 *                                  the firmware takes, or bytes that are not a configuration
	 */
	public VerisenseOperationalConfig(byte[] bytes, int hardwareMajor, int hardwareMinor, int firmwareMajor,
			int firmwareMinor, int firmwareInternal) {
		mConfig = mLib.shimmer_logandstream_verisense_config_new(hardwareMajor, hardwareMinor, firmwareMajor,
				firmwareMinor, firmwareInternal, bytes, bytes.length);
		if (mConfig == null) {
			throw new IllegalArgumentException(
					"not a Verisense's operational configuration: a board that is not a Verisense's, fewer than 50 bytes, or bytes that are not one");
		}
	}

	/** The bytes as edited so far, to write with {@link VerisenseMessages#writeOperationalConfig}; a copy. */
	public byte[] getBytes() {
		IntByReference len = new IntByReference();
		Pointer bytes = mLib.shimmer_logandstream_verisense_config_bytes(config(), len);
		return bytes == null ? new byte[0] : bytes.getByteArray(0, len.getValue());
	}

	/** The settings this board and firmware have: every one a number, and settable. */
	public List<Configuration.Setting> getSettings() {
		Pointer c = config();
		int count = mLib.shimmer_logandstream_verisense_config_setting_count(c);
		List<Configuration.Setting> settings = new ArrayList<Configuration.Setting>(count);
		for (int i = 0; i < count; i++) {
			int optionCount = mLib.shimmer_logandstream_verisense_config_setting_option_count(c, i);
			List<Configuration.SettingOption> options = new ArrayList<Configuration.SettingOption>(optionCount);
			for (int j = 0; j < optionCount; j++) {
				options.add(new Configuration.SettingOption(
						mLib.shimmer_logandstream_verisense_config_setting_option_value(c, i, j),
						text(mLib.shimmer_logandstream_verisense_config_setting_option_label(c, i, j))));
			}
			settings.add(new Configuration.Setting(text(mLib.shimmer_logandstream_verisense_config_setting_key(c, i)),
					text(mLib.shimmer_logandstream_verisense_config_setting_label(c, i)), false, null,
					Collections.unmodifiableList(options)));
		}
		return Collections.unmodifiableList(settings);
	}

	/**
	 * A setting's value: the code or number its field holds.
	 *
	 * @throws IllegalArgumentException for a setting this configuration does not have
	 */
	public long get(String key) {
		LongByReference value = new LongByReference();
		check(mLib.shimmer_logandstream_verisense_config_get(config(), key, value));
		return value.getValue();
	}

	/**
	 * Writes a setting into its field alone; what else that changed (Bluetooth and USB kept as the
	 * firmware keeps them), one note each.
	 *
	 * @throws IllegalArgumentException with why, for a setting this configuration does not have, or a
	 *                                  code the firmware reserves
	 */
	public List<String> set(String key, long value) {
		check(mLib.shimmer_logandstream_verisense_config_set(config(), key, value));
		return notes();
	}

	/** The sensors this board can turn on, by name (e.g. "accel1", "gsr"). */
	public List<String> getSensors() {
		Pointer c = config();
		int count = mLib.shimmer_logandstream_verisense_config_sensor_count(c);
		List<String> sensors = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			sensors.add(text(mLib.shimmer_logandstream_verisense_config_sensor_key(c, i)));
		}
		return Collections.unmodifiableList(sensors);
	}

	/**
	 * Whether a sensor is on.
	 *
	 * @throws IllegalArgumentException for a sensor this board does not have
	 */
	public boolean isSensorEnabled(String key) {
		int on = mLib.shimmer_logandstream_verisense_config_sensor_enabled(config(), key);
		if (on < 0) {
			throw new IllegalArgumentException("this board has no sensor " + key);
		}
		return on == 1;
	}

	/**
	 * Turns a sensor on or off; what else that changed (its rate, Bluetooth and USB), one note each.
	 *
	 * @throws IllegalArgumentException with why, for a sensor this board does not have
	 */
	public List<String> setSensorEnabled(String key, boolean on) {
		check(mLib.shimmer_logandstream_verisense_config_set_sensor_enabled(config(), key, on ? 1 : 0));
		return notes();
	}

	/**
	 * Whether this board and firmware stream the PPG only while the algorithm hub runs ({@code algo_hub} on): a
	 * Pulse+ from revision 9 on every firmware released so far, where the board offers the hub ({@code algo_hub},
	 * from firmware v1.04.023) (C ABI 26).
	 */
	public boolean ppgNeedsAlgorithmHub() {
		return mLib.shimmer_logandstream_verisense_config_ppg_needs_algorithm_hub(config()) == 1;
	}

	/** One thing in a configuration that leaves the algorithm hub sending nothing, or the PPG empty or saturated. */
	public static final class AlgorithmHubIssue {
		/** {@code ppg_without_algorithm_hub}, {@code algorithm_report_mode_off} or {@code algorithm_afe_off}. */
		public final String key;
		/** What it means, and what to set. */
		public final String message;

		AlgorithmHubIssue(String key, String message) {
			this.key = key;
			this.message = message;
		}
	}

	/**
	 * What in the bytes as they are leaves the algorithm hub sending nothing, or the PPG empty or saturated (C ABI
	 * 26). Nothing is changed: show them, and let the user decide.
	 */
	public List<AlgorithmHubIssue> algorithmHubIssues() {
		Pointer c = config();
		int count = mLib.shimmer_logandstream_verisense_config_issue_count(c);
		List<AlgorithmHubIssue> issues = new ArrayList<AlgorithmHubIssue>(count);
		for (int i = 0; i < count; i++) {
			issues.add(new AlgorithmHubIssue(text(mLib.shimmer_logandstream_verisense_config_issue_key(c, i)),
					text(mLib.shimmer_logandstream_verisense_config_issue(c, i))));
		}
		return Collections.unmodifiableList(issues);
	}

	/** Frees the core's configuration. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mConfig != null) {
			mLib.shimmer_logandstream_verisense_config_free(mConfig);
			mConfig = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	/** The core's configuration, for {@link VerisenseDataStream}. */
	Pointer config() {
		if (mConfig == null) {
			throw new IllegalStateException("this VerisenseOperationalConfig is closed");
		}
		return mConfig;
	}

	private List<String> notes() {
		Pointer c = config();
		int count = mLib.shimmer_logandstream_verisense_config_note_count(c);
		List<String> notes = new ArrayList<String>(count);
		for (int i = 0; i < count; i++) {
			notes.add(text(mLib.shimmer_logandstream_verisense_config_note(c, i)));
		}
		return Collections.unmodifiableList(notes);
	}

	/** A change's outcome: a refusal throws with the core's reason, read at once. */
	private void check(int code) {
		if (code == NativeLibrary.ERROR_REFUSED) {
			throw new IllegalArgumentException(text(mLib.shimmer_logandstream_verisense_config_refusal(config())));
		}
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-logandstream library failed internally; this VerisenseOperationalConfig can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-logandstream library refused the call (" + code + ")");
		}
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
