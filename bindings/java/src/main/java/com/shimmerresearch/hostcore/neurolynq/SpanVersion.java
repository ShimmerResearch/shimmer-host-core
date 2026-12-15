package com.shimmerresearch.hostcore.neurolynq;

/**
 * A NeuroLynQ Span's version, as it answers READ VER (C ABI 41, neurolynq_span_version): the hardware, the
 * firmware identifier and the firmware's major, minor and internal versions. The library keeps it
 * only from a Span, so the hardware is always {@link #HARDWARE} and the identifier
 * {@link #FIRMWARE_IDENTIFIER}.
 */
public final class SpanVersion {

	/** The hardware byte a Span answers READ VER with (SR9_SPAN shimmer_span.h DEVICE_VER); the nRF52840 Span answers the same. */
	public static final int HARDWARE = 7;
	/** The firmware identifier a Span answers (shimmer_span.h FW_IDENTIFIER). */
	public static final int FIRMWARE_IDENTIFIER = 11;

	public final int hardware;
	public final int firmwareIdentifier;
	public final int major;
	public final int minor;
	public final int internal;

	SpanVersion(int[] items) {
		this.hardware = items[0];
		this.firmwareIdentifier = items[1];
		this.major = items[2];
		this.minor = items[3];
		this.internal = items[4];
	}

	/** The firmware's version, e.g. "2.1.0". */
	public String getFirmwareText() {
		return major + "." + minor + "." + internal;
	}

	@Override
	public String toString() {
		return "Span, firmware " + getFirmwareText();
	}
}
