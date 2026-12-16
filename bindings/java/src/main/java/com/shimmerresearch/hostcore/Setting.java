package com.shimmerresearch.hostcore;

import java.util.List;

/**
 * A setting a configuration under edit has: see
 * {@link com.shimmerresearch.hostcore.logandstream.Configuration#getSettings() Configuration.getSettings()}
 * and
 * {@link com.shimmerresearch.hostcore.verisense.VerisenseOperationalConfig#getSettings() VerisenseOperationalConfig.getSettings()}.
 */
public final class Setting {
	/** Its name, e.g. "gyro_range": the same in every release and binding. */
	public final String key;
	/** What the Java driver calls it, for display. */
	public final String label;
	/** Text (a name, which the configuration's {@code getText} reads) rather than a number. */
	public final boolean isText;
	/** Why it can be read but not set; null if it can be set. */
	public final String readOnly;
	/** The values it takes where it is a choice; empty for a number or text. */
	public final List<SettingOption> options;

	/** A setting as a configuration lists it. */
	public Setting(String key, String label, boolean isText, String readOnly, List<SettingOption> options) {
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
