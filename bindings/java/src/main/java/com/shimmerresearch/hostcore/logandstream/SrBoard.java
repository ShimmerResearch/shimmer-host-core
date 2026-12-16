package com.shimmerresearch.hostcore.logandstream;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A board a host offers when it programs a sensor's SR number, its identity (C ABI 24): the SR
 * number (the board's ID), its name and its label, "ECG/EMG/Resp (SR47)", as Consensys lists the
 * boards. {@link LogAndStreamProtocol#writeExpansionBoard} and
 * {@link DockProtocol#writeExpansionBoard} program one.
 */
public final class SrBoard {
	/** The SR number, e.g. 47. */
	public final int id;
	/** "ECG/EMG/Resp" (the Java driver's ShimmerVerDetails.mMapOfShimmerHardware). */
	public final String name;
	/** "ECG/EMG/Resp (SR47)". */
	public final String label;

	SrBoard(int id, String name, String label) {
		this.id = id;
		this.name = name;
		this.label = label;
	}

	/**
	 * The boards to offer for a device of {@code hardwareVersion}, in SR order: for a Shimmer3R (10)
	 * its five fourth-generation boards (SR31, SR38, SR47, SR48, SR49); for any other value, a
	 * Shimmer3 or a hardware not known, the Shimmer3's sensor boards, never a dock or the Span.
	 */
	public static List<SrBoard> listFor(int hardwareVersion) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		int count = lib.shimmer_host_core_logandstream_sr_board_count(hardwareVersion);
		List<SrBoard> boards = new ArrayList<SrBoard>(count);
		for (int i = 0; i < count; i++) {
			boards.add(new SrBoard(lib.shimmer_host_core_logandstream_sr_board_id(hardwareVersion, i),
					lib.shimmer_host_core_logandstream_sr_board_name(hardwareVersion, i).getString(0, "UTF-8"),
					lib.shimmer_host_core_logandstream_sr_board_label(hardwareVersion, i).getString(0, "UTF-8")));
		}
		return Collections.unmodifiableList(boards);
	}

	@Override
	public String toString() {
		return label;
	}
}
