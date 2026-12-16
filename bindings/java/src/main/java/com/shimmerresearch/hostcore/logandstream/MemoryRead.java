package com.shimmerresearch.hostcore.logandstream;

/**
 * What a read by address read (C ABI 21): {@link LogAndStreamProtocol#readConfigurationMemory} or
 * {@link LogAndStreamProtocol#readExpansionBoardMemory}, as {@link LogAndStreamProtocol#getMemoryRead()}
 * gives it.
 */
public final class MemoryRead {

	/** GET_INFOMEM, the configuration memory's read. */
	public static final int CONFIGURATION_MEMORY = 0x8E;
	/** GET_DAUGHTER_CARD_MEM, the expansion board's. */
	public static final int EXPANSION_BOARD_MEMORY = 0x69;

	/** {@link #CONFIGURATION_MEMORY} or {@link #EXPANSION_BOARD_MEMORY}. */
	public final int command;
	/** The first byte's offset, as the call gave it. */
	public final int offset;
	public final byte[] bytes;

	MemoryRead(int command, int offset, byte[] bytes) {
		this.command = command;
		this.offset = offset;
		this.bytes = bytes;
	}
}
