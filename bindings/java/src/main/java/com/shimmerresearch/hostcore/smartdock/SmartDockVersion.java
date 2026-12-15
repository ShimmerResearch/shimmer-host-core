package com.shimmerresearch.hostcore.smartdock;

/** A base's versions, as it answers SDV$ (C ABI 18, smartdock_base). */
public final class SmartDockVersion {

	/** The hardware of a Base15, and of a Base6. */
	public static final int BASE15 = 1;
	public static final int BASE6 = 2;

	public final int hardware;
	public final int firmwareIdentifier;
	public final int major;
	public final int minor;
	public final int internal;

	SmartDockVersion(int[] items) {
		this.hardware = items[0];
		this.firmwareIdentifier = items[1];
		this.major = items[2];
		this.minor = items[3];
		this.internal = items[4];
	}

	/** "Base15", "Base6", or "unknown base". */
	public String getName() {
		return hardware == BASE15 ? "Base15" : hardware == BASE6 ? "Base6" : "unknown base";
	}

	/** The firmware's version, e.g. "0.5.0". */
	public String getFirmwareText() {
		return major + "." + minor + "." + internal;
	}

	@Override
	public String toString() {
		return getName() + ", firmware " + getFirmwareText() + " (identifier " + firmwareIdentifier + ")";
	}
}
