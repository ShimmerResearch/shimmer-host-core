package com.shimmerresearch.hostcore.logandstream;

import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import com.shimmerresearch.hostcore.Event;

/**
 * How an SD card call ended (C ABI 14): {@link LogAndStreamProtocol#sdFreeSpace},
 * {@link LogAndStreamProtocol#sdListDirectory}, {@link LogAndStreamProtocol#sdFileInfo},
 * {@link LogAndStreamProtocol#sdDelete} or {@link LogAndStreamProtocol#sdDownload}. In every
 * {@link Event.Type#SD_RESULT} event.
 */
public final class SdResult {

	/** The commands, {@link #command}. */
	public static final int FREE_SPACE = 0xC8;
	public static final int LIST_DIRECTORY = 0xCC;
	public static final int FILE_INFO = 0xC2;
	public static final int DELETE = 0xCA;
	public static final int DOWNLOAD = 0xC4;

	/** Its opcode: {@link #FREE_SPACE} and the others. */
	public final int command;
	/** The device did it: a one-shot answered OK, a download read to the end of its file. */
	public final boolean complete;
	/**
	 * The device's status: a one-shot reply's (0xF0 unavailable, 0xF1 busy, 0xF2 bad arguments, or the
	 * card's FatFs result), or how a download's last window ended (0 delivered, 1 end of file, 2
	 * aborted, 3 card lost, 4 filesystem error, 6 denied, 7 not found); null if the device gave none.
	 */
	public final Integer status;
	/**
	 * The command's figures: the free and total KiB; a listing's start and 1 if more entries follow; a
	 * download's end (where to resume), windows, re-reads and start. Empty otherwise.
	 */
	public final double[] figures;
	/** A listing's entries, or the file a file's details describe. */
	public final List<SdEntry> entries;
	public final String message;

	/**
	 * An SD_RESULT's result, with the listing's entries its protocol read (none for an event made
	 * without them); null for any other event.
	 */
	public static SdResult of(Event event) {
		if (event.type != Event.Type.SD_RESULT) {
			return null;
		}
		return event.detail instanceof SdResult ? (SdResult) event.detail
				: new SdResult(event.values, Collections.<SdEntry>emptyList(), event.message);
	}

	/** From SD_RESULT's values, its entries and its message. */
	SdResult(double[] values, List<SdEntry> entries, String message) {
		complete = values[0] != 0;
		command = (int) values[1];
		status = values[2] < 0 ? null : Integer.valueOf((int) values[2]);
		figures = Arrays.copyOfRange(values, 3, values.length);
		this.entries = Collections.unmodifiableList(entries);
		this.message = message;
	}

	/** Its values, as the C ABI gives them. */
	public double[] values() {
		double[] v = new double[3 + figures.length];
		v[0] = complete ? 1 : 0;
		v[1] = command;
		v[2] = status == null ? -1 : status;
		System.arraycopy(figures, 0, v, 3, figures.length);
		return v;
	}

	@Override
	public String toString() {
		return message;
	}
}
