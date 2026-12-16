package com.shimmerresearch.hostcore.verisense;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.FieldRecord;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A Verisense's data block, decoded by the shimmer-host-core library into samples as the Java
 * driver decodes them, each value calibrated with its sensor's default calibration: a streamed
 * payload's ({@link VerisenseDataStream#decode}) or a logged file's ({@link VerisenseDataFile}).
 * <p>
 * {@link #fields} are the block's own, named fields as a {@link VerisensePayload}'s are:
 * "sensor_id", "end_ticks", "end_time_ms" (its last sample's), "sampling_rate" (the rate its samples
 * are timed at) and "continuous" (1 if it follows on from the sensor's block before it, 0 if not; not
 * there for the sensor's first); a file's block adds "index" (its place in its payload),
 * "uc_end_time_ms", "run" (START, GAP or MIDDAY_OR_MIDNIGHT, where a new run of the sensor's samples
 * starts) and "split_at" (the first of its samples after midday or midnight), where it has them.
 * <p>
 * Its samples are columns: {@link #channels}, by the Java driver's names and units, in the order the
 * samples first hold them; {@link #times}, every sample's time in milliseconds (on the
 * microcontroller's clock for a streamed block, the real-world clock's for a file's); and each
 * channel's calibrated and raw values over the samples ({@link #calibrated}, {@link #raw}). A value
 * is NaN where the sample does not hold the channel (an LSM6DSV block holds its accel's samples,
 * then its gyro's, then its mag's, each timed on its own), and a raw value where the channel has
 * none ({@link Channel#hasRaw}). The arrays are the block's own: do not change them.
 */
public final class VerisenseDataBlock {

	/** One of a block's channels. */
	public static final class Channel {
		/** The Java driver's name for it, e.g. "Accel1_X". */
		public final String name;
		/** Its calibrated values' units, the Java driver's, e.g. "m/(s^2)". */
		public final String units;
		/** Whether the block holds its raw values: false for a channel the driver computes. */
		public final boolean hasRaw;

		Channel(String name, String units, boolean hasRaw) {
			this.name = name;
			this.units = units;
			this.hasRaw = hasRaw;
		}

		@Override
		public String toString() {
			return name + " (" + units + ")";
		}
	}

	/** The block's own fields. */
	public final FieldRecord fields;
	public final List<Channel> channels;
	/** Every sample's time in milliseconds, in order. */
	public final double[] times;
	private final double[][] mCalibrated;
	private final double[][] mRaw;

	private VerisenseDataBlock(FieldRecord fields, List<Channel> channels, double[] times,
			double[][] calibrated, double[][] raw) {
		this.fields = fields;
		this.channels = channels;
		this.times = times;
		mCalibrated = calibrated;
		mRaw = raw;
	}

	/** Channel {@code channel}'s calibrated values, one per sample. */
	public double[] calibrated(int channel) {
		return mCalibrated[channel];
	}

	/**
	 * A channel's calibrated values, one per sample, by its name.
	 *
	 * @throws IllegalArgumentException for a channel the block does not hold
	 */
	public double[] calibrated(String channel) {
		return mCalibrated[index(channel)];
	}

	/** Channel {@code channel}'s raw values, one per sample. */
	public double[] raw(int channel) {
		return mRaw[channel];
	}

	/**
	 * A channel's raw values, one per sample, by its name.
	 *
	 * @throws IllegalArgumentException for a channel the block does not hold
	 */
	public double[] raw(String channel) {
		return mRaw[index(channel)];
	}

	private int index(String channel) {
		for (int i = 0; i < channels.size(); i++) {
			if (channels.get(i).name.equals(channel)) {
				return i;
			}
		}
		throw new IllegalArgumentException("the block holds no " + channel);
	}

	@Override
	public String toString() {
		return times.length + " samples of " + channels + ", " + fields;
	}

	/** A block the core gave, copied out of it. */
	static VerisenseDataBlock read(NativeLibrary lib, Pointer b) {
		LinkedHashMap<String, Object> fields = new LinkedHashMap<String, Object>();
		int n = lib.shimmer_host_core_verisense_block_field_count(b);
		for (int i = 0; i < n; i++) {
			String text = text(lib.shimmer_host_core_verisense_block_field_text(b, i));
			fields.put(text(lib.shimmer_host_core_verisense_block_field_key(b, i)),
					text != null ? text : (Object) lib.shimmer_host_core_verisense_block_field_number(b, i));
		}
		int count = lib.shimmer_host_core_verisense_block_channel_count(b);
		List<Channel> channels = new ArrayList<Channel>(count);
		for (int i = 0; i < count; i++) {
			channels.add(new Channel(text(lib.shimmer_host_core_verisense_block_channel_name(b, i)),
					text(lib.shimmer_host_core_verisense_block_channel_units(b, i)),
					lib.shimmer_host_core_verisense_block_channel_has_raw(b, i) == 1));
		}
		IntByReference len = new IntByReference();
		double[] times = doubles(lib.shimmer_host_core_verisense_block_times(b, len), len);
		double[] calibrated = doubles(lib.shimmer_host_core_verisense_block_calibrated(b, len), len);
		double[] raw = doubles(lib.shimmer_host_core_verisense_block_raw(b, len), len);
		return new VerisenseDataBlock(new FieldRecord(fields), Collections.unmodifiableList(channels), times,
				byChannel(calibrated, count, times.length), byChannel(raw, count, times.length));
	}

	private static double[] doubles(Pointer values, IntByReference count) {
		return values == null ? new double[0] : values.getDoubleArray(0, count.getValue());
	}

	/** The values channel by channel, as the core lays them out. */
	private static double[][] byChannel(double[] values, int channels, int samples) {
		double[][] out = new double[channels][];
		for (int c = 0; c < channels; c++) {
			out[c] = new double[samples];
			System.arraycopy(values, c * samples, out[c], 0, samples);
		}
		return out;
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
