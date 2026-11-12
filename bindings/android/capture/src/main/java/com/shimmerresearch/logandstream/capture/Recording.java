package com.shimmerresearch.logandstream.capture;

import java.io.BufferedWriter;
import java.io.Closeable;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.TimeZone;

import com.shimmerresearch.logandstream.Channel;

/**
 * One recording of one device's stream, written as it records (bindings/CAPTURE.md, Files): a row
 * of names, a row of units, then a row per sample; RFC 4180 cells, CRLF.
 */
final class Recording implements Closeable {

	final File file;
	private final BufferedWriter mWriter;
	private final CsvFiles.Columns mColumns;
	private int mRows;
	private IOException mFailed;

	/** A new file in {@code folder}, named for the platform, the MAC and when it started. */
	Recording(File folder, String platform, String macAddress, List<Channel> channels, long startedMs) throws IOException {
		if (!folder.isDirectory() && !folder.mkdirs()) {
			throw new IOException("cannot make " + folder);
		}
		file = new File(folder, CsvFiles.recordingFileName(platform, macAddress, startedMs, TimeZone.getDefault()));
		mWriter = new BufferedWriter(new OutputStreamWriter(new FileOutputStream(file), StandardCharsets.UTF_8), 64 * 1024);
		mColumns = CsvFiles.columns(channels);
		StringBuilder names = new StringBuilder("HostTime_ms,TIMESTAMP");
		StringBuilder units = new StringBuilder("ms,ticks");
		for (int i = 0; i < mColumns.headers.length; i++) {
			names.append(',').append(CsvFiles.cell(mColumns.headers[i]));
			units.append(',').append(CsvFiles.cell(mColumns.units[i]));
		}
		mWriter.write(names.append("\r\n").toString());
		mWriter.write(units.append("\r\n").toString());
	}

	/** One sample: when this host received it (ms since the Unix epoch, written whole), the device's ticks, the values. */
	void append(double[] values, long hostMs) {
		if (mFailed != null) {
			return;
		}
		StringBuilder row = new StringBuilder(16 * (mColumns.indexes.length + 2));
		row.append(hostMs).append(',');
		if (mColumns.ticks >= 0) {
			row.append(CsvFiles.number(values[mColumns.ticks]));
		}
		for (int i : mColumns.indexes) {
			row.append(',').append(CsvFiles.number(values[i]));
		}
		try {
			mWriter.write(row.append("\r\n").toString());
			mRows++;
		} catch (IOException e) {
			mFailed = e;
		}
	}

	int rows() {
		return mRows;
	}

	/** Why a row could not be written, if one could not; null if all were. */
	IOException failure() {
		return mFailed;
	}

	@Override
	public void close() throws IOException {
		mWriter.close();
	}
}
