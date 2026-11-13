package com.shimmerresearch.logandstream.capture;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

/**
 * The app's files (its recordings, reports and downloads, in its own storage) handed to another app
 * to share, read-only, one at a time: what androidx's FileProvider does, in a few lines, so the app
 * needs no library for it.
 */
public final class SharedFiles extends ContentProvider {

	/** The folder the app writes its files to: its own storage, which a computer also reaches over USB. */
	static File folder(Context context) {
		File external = context.getExternalFilesDir(null);
		return external != null ? external : context.getFilesDir();
	}

	/** A chooser that shares {@code file}, one of the app's. */
	static Intent share(Context context, File file) {
		Uri uri = new Uri.Builder().scheme("content").authority(context.getPackageName() + ".files")
				.path(relative(context, file)).build();
		Intent send = new Intent(Intent.ACTION_SEND).setType(type(file.getName())).putExtra(Intent.EXTRA_STREAM, uri)
				.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
		return Intent.createChooser(send, file.getName());
	}

	private static String relative(Context context, File file) {
		String root = folder(context).getAbsolutePath();
		String path = file.getAbsolutePath();
		if (!path.startsWith(root + File.separator)) {
			throw new IllegalArgumentException(file + " is not one of the app's files");
		}
		return path.substring(root.length());
	}

	private static String type(String name) {
		if (name.endsWith(".csv")) {
			return "text/csv";
		}
		if (name.endsWith(".txt")) {
			return "text/plain";
		}
		return "application/octet-stream";
	}

	/** The file a URI names, only within the app's folder. */
	private File file(Uri uri) throws FileNotFoundException {
		File root = folder(getContext());
		File file = new File(root, uri.getPath() == null ? "" : uri.getPath());
		try {
			if (!file.getCanonicalPath().startsWith(root.getCanonicalPath() + File.separator) || !file.isFile()) {
				throw new FileNotFoundException(uri.toString());
			}
		} catch (IOException e) {
			throw new FileNotFoundException(uri.toString());
		}
		return file;
	}

	@Override
	public boolean onCreate() {
		return true;
	}

	@Override
	public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
		return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY);
	}

	@Override
	public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {
		File f;
		try {
			f = file(uri);
		} catch (FileNotFoundException e) {
			return null;
		}
		MatrixCursor cursor = new MatrixCursor(new String[] { OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE });
		cursor.addRow(new Object[] { f.getName(), f.length() });
		return cursor;
	}

	@Override
	public String getType(Uri uri) {
		return type(uri.getLastPathSegment() == null ? "" : uri.getLastPathSegment());
	}

	@Override
	public Uri insert(Uri uri, ContentValues values) {
		throw new UnsupportedOperationException("read-only");
	}

	@Override
	public int delete(Uri uri, String selection, String[] selectionArgs) {
		throw new UnsupportedOperationException("read-only");
	}

	@Override
	public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
		throw new UnsupportedOperationException("read-only");
	}
}
