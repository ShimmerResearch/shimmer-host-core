package com.shimmerresearch.protocolcore;

/**
 * Prints which protocol core this binding loads, and from where:
 * {@code java -cp shimmer-protocol-core.jar:jna.jar com.shimmerresearch.protocolcore.CoreInfo}.
 * Exits non-zero if the library cannot be loaded or used.
 */
public final class CoreInfo {

	private CoreInfo() {
	}

	public static void main(String[] args) {
		System.out.println("platform: " + com.sun.jna.Platform.RESOURCE_PREFIX);
		System.out.println("core: " + LogAndStreamProtocolCore.coreVersion() + ", ABI " + NativeCore.ABI_VERSION);
		try (LogAndStreamProtocolCore p = new LogAndStreamProtocolCore()) {
			p.connect(LogAndStreamProtocolCore.monotonicNowMs(), System.currentTimeMillis());
			System.out.println("a protocol connects: " + p.getState());
		}
	}
}
