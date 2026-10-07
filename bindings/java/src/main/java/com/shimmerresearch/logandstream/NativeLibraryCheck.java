package com.shimmerresearch.logandstream;

/**
 * Prints which shimmer-logandstream library this binding loads, and from where:
 * {@code java -cp shimmer-logandstream.jar:jna.jar com.shimmerresearch.logandstream.NativeLibraryCheck}.
 * Exits non-zero if the library cannot be loaded or used.
 */
public final class NativeLibraryCheck {

	private NativeLibraryCheck() {
	}

	public static void main(String[] args) {
		System.out.println("platform: " + com.sun.jna.Platform.RESOURCE_PREFIX);
		System.out.println("library: shimmer-logandstream " + LogAndStreamProtocol.libraryVersion() + ", ABI "
				+ NativeLibrary.ABI_VERSION);
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			p.connect(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis());
			System.out.println("a protocol connects: " + p.getState());
		}
	}
}
