package com.shimmerresearch.hostcore.logandstream;

import java.util.Arrays;
import java.util.Collection;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/**
 * How a BLE device is known as a Shimmer, and matched to a name asked for (bindings/HOST.md, finding
 * a Shimmer over BLE). A device has two names: the local name in its advertisement, and its device
 * name, which a platform reads and caches (Android's {@code BluetoothDevice.getName}). A Shimmer3
 * advertises its stock BLE name, {@code S3BLE-XXXX}, while its device name is its Classic one,
 * {@code Shimmer3-XXXX}.
 */
public final class ShimmerNames {
	/** The prefixes a Shimmer's names start with: Shimmer3-XXXX, Shimmer3R-XXXX-BLE, and a Shimmer3's S3BLE-XXXX. */
	public static final List<String> PREFIXES = Collections.unmodifiableList(Arrays.asList("Shimmer", "S3BLE"));

	/** The Shimmer3R's serial service (IF820 CYSPP), which it advertises, renamed or not. */
	public static final String SHIMMER3R_SERVICE = "65333333-a115-11e2-9e9a-0800200ca100";

	private ShimmerNames() {
	}

	/**
	 * Whether a device is a Shimmer: either of its names starts with one of {@link #PREFIXES}, or it
	 * advertises the Shimmer3R's serial service.
	 *
	 * @param services the service UUIDs it advertises, as text, or null
	 */
	public static boolean isShimmer(String advertised, String device, Collection<String> services) {
		if (services != null) {
			for (String s : services) {
				if (s != null && s.toLowerCase(Locale.ROOT).equals(SHIMMER3R_SERVICE)) {
					return true;
				}
			}
		}
		return starts(advertised) || starts(device);
	}

	/** Whether a device answers to {@code name}: its advertised name or its device name starts with it. */
	public static boolean matches(String name, String advertised, String device) {
		return (advertised != null && advertised.startsWith(name)) || (device != null && device.startsWith(name));
	}

	/** The name a scan lists a device under: its device name where the platform reports one, else its advertised name; null for neither. */
	public static String shown(String advertised, String device) {
		if (device != null && !device.isEmpty()) {
			return device;
		}
		return advertised != null && !advertised.isEmpty() ? advertised : null;
	}

	private static boolean starts(String name) {
		if (name == null) {
			return false;
		}
		for (String p : PREFIXES) {
			if (name.startsWith(p)) {
				return true;
			}
		}
		return false;
	}
}
