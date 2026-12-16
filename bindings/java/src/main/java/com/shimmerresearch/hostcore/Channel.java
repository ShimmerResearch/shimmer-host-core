package com.shimmerresearch.hostcore;

/**
 * One column of every sample: a channel in one format, with its units. Names and units are the
 * Java driver's ObjectCluster channels', and the columns come in its order: each channel
 * calibrated, then raw.
 */
public final class Channel {

	public enum Format {
		/** Calibrated: the ObjectCluster's CAL. */
		CALIBRATED,
		/** As the device sent it: the ObjectCluster's UNCAL. */
		RAW
	}

	public final String name;
	public final Format format;
	public final String units;

	/** A channel as a family's protocol or reader lists it. */
	public Channel(String name, Format format, String units) {
		this.name = name;
		this.format = format;
		this.units = units;
	}

	@Override
	public String toString() {
		return name + " " + format + " (" + units + ")";
	}
}
