package com.shimmerresearch.hostcore.logandstream;

/**
 * A file or directory on a Shimmer3R's SD card (C ABI 14): a listing's entry, or a file's details,
 * in an {@link SdResult}.
 */
public final class SdEntry {

	/** Its name in a listing; its path for a file's details. */
	public final String name;
	public final boolean directory;
	/**
	 * It cannot be opened by its name: the card cut it at 64 characters, or it is a name no file on a
	 * host can have ({@code ..}, a {@code /}, a {@code \} or a {@code :} in it, and the like), which
	 * only a device that is not what it says sends.
	 */
	public final boolean nameTruncated;
	public final long size;
	/**
	 * When it was last written, in milliseconds since the Unix epoch (the card's FAT date and time
	 * read as UTC); 0 if it has none.
	 */
	public final long modifiedMs;

	/** From its name and the C ABI's four values. */
	SdEntry(String name, double[] values) {
		this.name = name;
		directory = values[0] != 0;
		nameTruncated = values[1] != 0;
		size = (long) values[2];
		modifiedMs = (long) values[3];
	}

	/** Its four values, as the C ABI gives them. */
	public double[] values() {
		return new double[] { directory ? 1 : 0, nameTruncated ? 1 : 0, size, modifiedMs };
	}

	@Override
	public String toString() {
		return name + (directory ? "/" : " (" + size + " bytes)");
	}
}
