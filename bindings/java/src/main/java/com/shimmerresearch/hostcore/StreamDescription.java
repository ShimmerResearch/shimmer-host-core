package com.shimmerresearch.hostcore;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.shimmerresearch.hostcore.internal.NativeLibrary;
import com.sun.jna.Pointer;

/**
 * The Lab Streaming Layer stream a connected device becomes (C ABI 51): its calibrated
 * channels but the timing and host-side ones, named {@code Shimmer_XXXX} from the last four digits of
 * its MAC address and typed {@code Sensor_Data} as Consensys names its streams, with the MAC as
 * {@link #getSourceId() source_id}. Each channel has its label, unit and type; {@link #getAcquisition()}
 * is {@code desc/acquisition}'s fields in order: manufacturer, model, serial_number (the MAC) and the
 * firmware.
 * <p>
 * The rules are the library's, so that every host publishes the same stream. Close it when done; an
 * open {@link LslOutlet} does not depend on it.
 */
public final class StreamDescription implements AutoCloseable {

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mHandle;
	private final String mName;
	private final String mType;
	private final String mSourceId;
	private final double mNominalRate;
	private final List<StreamChannel> mChannels;
	private final List<String[]> mAcquisition;

	private StreamDescription(Pointer handle) {
		mHandle = handle;
		mName = mLib.shimmer_host_core_stream_description_name(handle);
		mType = mLib.shimmer_host_core_stream_description_type(handle);
		mSourceId = mLib.shimmer_host_core_stream_description_source_id(handle);
		mNominalRate = mLib.shimmer_host_core_stream_description_nominal_rate(handle);
		List<StreamChannel> channels = new ArrayList<StreamChannel>();
		int n = mLib.shimmer_host_core_stream_description_channel_count(handle);
		for (int i = 0; i < n; i++) {
			channels.add(new StreamChannel(mLib.shimmer_host_core_stream_description_channel_index(handle, i),
					mLib.shimmer_host_core_stream_description_channel_label(handle, i),
					mLib.shimmer_host_core_stream_description_channel_unit(handle, i),
					mLib.shimmer_host_core_stream_description_channel_type(handle, i)));
		}
		mChannels = Collections.unmodifiableList(channels);
		List<String[]> acquisition = new ArrayList<String[]>();
		n = mLib.shimmer_host_core_stream_description_acquisition_count(handle);
		for (int i = 0; i < n; i++) {
			acquisition.add(new String[] { mLib.shimmer_host_core_stream_description_acquisition_key(handle, i),
					mLib.shimmer_host_core_stream_description_acquisition_value(handle, i) });
		}
		mAcquisition = Collections.unmodifiableList(acquisition);
	}

	/**
	 * A description from the handle a family's describe call returned, which this takes over (a
	 * Shimmer3 or Shimmer3R's is {@code LslStream.describe} in the {@code logandstream} package). For
	 * a family's own use; a host calls that.
	 */
	public static StreamDescription adopt(Pointer handle) {
		return new StreamDescription(handle);
	}

	/** The stream's name, e.g. "Shimmer_2F31". */
	public String getName() {
		return mName;
	}

	/** The stream's type, "Sensor_Data" unless given. */
	public String getType() {
		return mType;
	}

	/** The device's MAC address, upper case with no separators (the name where there is none). */
	public String getSourceId() {
		return mSourceId;
	}

	/** The stream's nominal sampling rate, in Hz. */
	public double getNominalRate() {
		return mNominalRate;
	}

	public List<StreamChannel> getChannels() {
		return mChannels;
	}

	/** {@code desc/acquisition}'s fields, each a {key, value} pair, in order. */
	public List<String[]> getAcquisition() {
		return mAcquisition;
	}

	synchronized Pointer handle() {
		if (mHandle == null) {
			throw new IllegalStateException("this StreamDescription is closed");
		}
		return mHandle;
	}

	@Override
	public synchronized void close() {
		if (mHandle != null) {
			mLib.shimmer_host_core_stream_description_free(mHandle);
			mHandle = null;
		}
	}
}
