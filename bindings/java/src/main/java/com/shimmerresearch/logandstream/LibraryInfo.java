package com.shimmerresearch.logandstream;

/**
 * Prints which protocol core this binding loads, and from where:
 * {@code java -cp shimmer-protocol-core.jar:jna.jar com.shimmerresearch.logandstream.LibraryInfo}.
 * Exits non-zero if the library cannot be loaded or used.
 */
public final class LibraryInfo {

	private LibraryInfo() {
	}

	public static void main(String[] args) {
		System.out.println("platform: " + com.sun.jna.Platform.RESOURCE_PREFIX);
		System.out.println("core: " + LogAndStreamProtocol.coreVersion() + ", ABI " + NativeLibrary.ABI_VERSION);
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis());
			System.out.println("a protocol connects: " + p.getState());
		}
	}
}
