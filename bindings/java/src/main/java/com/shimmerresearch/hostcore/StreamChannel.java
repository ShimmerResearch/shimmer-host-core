package com.shimmerresearch.hostcore;

/** One channel of an LSL {@link StreamDescription} (C ABI 40). */
public final class StreamChannel {

	private final int mIndex;
	private final String mLabel;
	private final String mUnit;
	private final String mType;

	StreamChannel(int index, String label, String unit, String type) {
		mIndex = index;
		mLabel = label;
		mUnit = unit;
		mType = type;
	}

	/** The channel's column in {@link LogAndStreamProtocol#getChannels()}: the calibrated one of this name. */
	public int getIndex() {
		return mIndex;
	}

	/** The channel's name, the Java driver's. */
	public String getLabel() {
		return mLabel;
	}

	/** Its unit; "no_units" for none (the outlet leaves it out of the metadata, as Consensys does). */
	public String getUnit() {
		return mUnit;
	}

	/** Its type: the GUI label of its sensor, as Consensys types it ("Low-Noise Accelerometer", "Gyroscope", "Battery Voltage", "GSR", "ECG", "Ext A7"). */
	public String getType() {
		return mType;
	}

	@Override
	public String toString() {
		return mLabel + " [" + mUnit + ", " + mType + "]";
	}
}
