package com.shimmerresearch.hostcore;

/** One value a {@link Setting} takes, with the Java driver's label for it. */
public final class SettingOption {
	public final long value;
	public final String label;

	/** A value and its label, as a configuration lists them. */
	public SettingOption(long value, String label) {
		this.value = value;
		this.label = label;
	}

	@Override
	public String toString() {
		return value + " " + label;
	}
}
