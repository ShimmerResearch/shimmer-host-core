package com.shimmerresearch.hostcore.smartdock;

import com.shimmerresearch.hostcore.Event;

/** The slot a base routes to the Shimmer's UART (C ABI 18, ACTIVE_SLOT), numbered from 1. */
public final class ActiveSlot {

	public final int slot;
	public final SlotAccess access;

	/** An ACTIVE_SLOT's slot, or null for none; null for any other event. */
	public static ActiveSlot of(Event event) {
		return event.type == Event.Type.ACTIVE_SLOT ? of(event.values) : null;
	}

	public ActiveSlot(int slot, SlotAccess access) {
		this.slot = slot;
		this.access = access;
	}

	/** From ACTIVE_SLOT's two values; null for none (0 and -1). */
	static ActiveSlot of(double[] values) {
		int slot = (int) values[0];
		return slot == 0 ? null : new ActiveSlot(slot, SlotAccess.values()[(int) values[1]]);
	}

	/** The slot and the access as the C ABI gives them; 0 and -1 for none. */
	static double[] values(ActiveSlot active) {
		return active == null ? new double[] { 0, -1 } : new double[] { active.slot, active.access.ordinal() };
	}

	@Override
	public boolean equals(Object o) {
		return o instanceof ActiveSlot && ((ActiveSlot) o).slot == slot && ((ActiveSlot) o).access == access;
	}

	@Override
	public int hashCode() {
		return slot * 2 + access.ordinal();
	}

	@Override
	public String toString() {
		return "slot " + slot + (access == SlotAccess.WITH_SD_CARD ? " with its SD card" : " without its SD card");
	}
}
