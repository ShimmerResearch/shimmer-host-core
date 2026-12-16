package com.shimmerresearch.hostcore;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * Prints which shimmer-host-core library this binding loads, and from where:
 * {@code java -cp shimmer-host-core.jar:jna.jar com.shimmerresearch.hostcore.NativeLibraryCheck}.
 * Exits non-zero if the library cannot be loaded or used. It uses a handle every family shares (a
 * {@link Reconnector}), so it needs no family's package.
 */
public final class NativeLibraryCheck {

	private NativeLibraryCheck() {
	}

	public static void main(String[] args) {
		System.out.println("platform: " + com.sun.jna.Platform.RESOURCE_PREFIX);
		System.out.println("library: shimmer-host-core " + NativeLibrary.Holder.LIB.shimmer_host_core_version()
				+ ", ABI " + NativeLibrary.ABI_VERSION);
		long now = System.nanoTime() / 1_000_000L;
		try (Reconnector r = new Reconnector(now)) {
			long due = r.getNextDeadline();
			System.out.println("a reconnector runs: " + r.tick(due < 0 ? now : due));
		}
	}
}
