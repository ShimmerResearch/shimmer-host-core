package com.shimmerresearch.hostcore.smartdock;

/**
 * How a base routes a slot to the Shimmer's UART (C ABI 18), by the C ABI's fixed codes
 * (SHIMMER_SMARTDOCK_SLOT_), in their order.
 */
public enum SlotAccess {
	/** The Shimmer's UART only; the slot settles for 1500 ms. */
	WITHOUT_SD_CARD,
	/** The Shimmer's UART, and its SD card as a USB drive; the slot settles for 6000 ms. */
	WITH_SD_CARD
}
