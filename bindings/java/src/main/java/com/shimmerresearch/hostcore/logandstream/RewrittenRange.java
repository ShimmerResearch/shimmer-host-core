package com.shimmerresearch.hostcore.logandstream;

/**
 * A run of configuration bytes the firmware rewrites itself on a write (C ABI 34), as
 * {@link LogAndStreamProtocol#getConfigRewrittenRanges()} gives them: a read-back that differs from
 * what was written only there is no fault.
 */
public final class RewrittenRange {

	/** The first byte's offset in the configuration. */
	public final int start;
	public final int length;
	/** The bits of each byte that are the firmware's: 0xFF the whole byte. */
	public final int mask;

	RewrittenRange(int start, int length, int mask) {
		this.start = start;
		this.length = length;
		this.mask = mask;
	}
}
