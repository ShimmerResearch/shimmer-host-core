package com.shimmerresearch.hostcore.logandstream;

/**
 * What the handshake read of the device: its hardware, firmware and expansion board. A host that
 * builds configuration bytes needs these to read the device's own (the Java driver's
 * configBytesParse depends on them). See {@link LogAndStreamProtocol#getDeviceIdentity()}.
 */
public final class DeviceIdentity {

	/** The Java driver's HW_ID: 3 Shimmer3, 10 Shimmer3R. */
	public final int hardwareVersion;
	/** The Java driver's FW_ID: 3 LogAndStream. */
	public final int firmwareIdentifier;
	public final int firmwareMajor;
	public final int firmwareMinor;
	public final int firmwareInternal;
	/** The board's SR number, e.g. 48 for SR48-8-1. */
	public final int expansionBoardId;
	public final int expansionBoardRevision;
	public final int expansionBoardSpecial;

	DeviceIdentity(int[] items) {
		hardwareVersion = items[0];
		firmwareIdentifier = items[1];
		firmwareMajor = items[2];
		firmwareMinor = items[3];
		firmwareInternal = items[4];
		expansionBoardId = items[5];
		expansionBoardRevision = items[6];
		expansionBoardSpecial = items[7];
	}

	@Override
	public String toString() {
		return String.format("hardware %d, firmware %d v%d.%02d.%03d, expansion board SR%d-%d-%d", hardwareVersion,
				firmwareIdentifier, firmwareMajor, firmwareMinor, firmwareInternal, expansionBoardId,
				expansionBoardRevision, expansionBoardSpecial);
	}
}
