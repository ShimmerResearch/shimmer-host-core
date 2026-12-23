package com.shimmerresearch.hostcore.capture;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.util.concurrent.Executor;
import java.util.function.Consumer;
import java.util.function.Supplier;

import android.app.Activity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.text.TextUtils;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * The event markers and audio view (bindings/CAPTURE.md, Event markers and audio recording), a
 * section of the screen: whether the firmware has the event markers and records audio, as it
 * answered when asked at READY; the event markers turned on and off where it has them (they are
 * off after connecting), and each record listed as it arrives, the newest first, with the count of
 * those the link lost, and Clear, which empties the list and the count; the event channel's
 * status and the audio recorder's read, each in the library's words. Save as CSV writes every
 * record since the list was cleared, where a recording is saved, and offers it to share; Open a
 * file reads an event file, a WAV or a fingerprint file from this phone and shows what the library
 * read, an event file's records then listed in place of the live ones until a live record arrives.
 * While the device streams, its edges are drawn on the plot too. Their settings are in the
 * configuration editor, like every other setting.
 * <p>
 * The library does the work, through {@link Device}: its calls run on the app's worker, and what
 * they and the records leave in the device's figures and its {@link EventMarkers} is shown from the
 * main thread at each refresh. Nothing here asks the session anything from the main thread.
 */
final class EventsView {

	private final Activity mActivity;
	private final Executor mWorker;
	private final Supplier<Device> mDevice;
	private final TextView mHas;
	private final TextView mResults;
	private final TextView mOpened;
	private final TextView mList;
	private final Button mSaveCsv;
	/** The list without a device: an event file opened before connecting. */
	private final EventMarkers mOwn = new EventMarkers();
	private EventMarkers mShown;
	private int mChangesShown = -1;

	EventsView(Activity activity, Ui ui, Executor worker, Supplier<Device> device, LinearLayout into) {
		mActivity = activity;
		mWorker = worker;
		mDevice = device;
		into.addView(ui.section("Event markers and audio"));
		mHas = ui.figures();
		into.addView(mHas);
		// The markers and each status only from READY, and only where the firmware said it has them:
		// the library refuses a status otherwise.
		java.util.function.Predicate<DeviceFigures> markers = f -> f.ready() && Boolean.TRUE.equals(f.eventChannel);
		into.addView(ui.row(ui.button("Markers on", markers, v -> run(d -> d.setEventStream(true))),
				ui.button("Markers off", markers, v -> run(d -> d.setEventStream(false)))));
		into.addView(ui.row(ui.button("Read event status", markers, v -> run(Device::readEventChannelStatus)),
				ui.button("Read audio status", f -> f.ready() && Boolean.TRUE.equals(f.audio), v -> run(Device::readAudioStatus))));
		mResults = ui.figures();
		into.addView(mResults);
		// Clear, Save as CSV and Open a file work on the list with or without a device.
		Button clear = new Button(activity);
		clear.setText("Clear");
		clear.setAllCaps(false);
		clear.setOnClickListener(v -> {
			markers().clear();
			list();
		});
		mSaveCsv = new Button(activity);
		mSaveCsv.setText("Save as CSV");
		mSaveCsv.setAllCaps(false);
		mSaveCsv.setOnClickListener(v -> saveCsv());
		Button open = new Button(activity);
		open.setText("Open a file…");
		open.setAllCaps(false);
		open.setOnClickListener(v -> {
			Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
			mActivity.startActivityForResult(pick, CaptureActivity.OPEN_EVENT_OR_AUDIO_FILE);
		});
		into.addView(ui.row(clear, mSaveCsv, open));
		mOpened = ui.figures();
		into.addView(mOpened);
		mList = ui.figures();
		into.addView(mList);
		list();
	}

	/** Each refresh, on the main thread: what the firmware has, the last results, and the list when it has moved. */
	void refresh(Device device, DeviceFigures f) {
		mHas.setText("Event markers    " + FiguresText.asked(f.eventChannel) + "\nAudio recording  " + FiguresText.asked(f.audio));
		mResults.setText("Markers: " + (f.eventMarkersOn ? "on" : "off") + (f.eventStream == null ? "" : " (" + f.eventStream + ")")
				+ "\nEvent status: " + said(f.eventChannelStatus) + "\nAudio status: " + said(f.audioStatus));
		list();
	}

	/** The device's list, or without one the view's own, for an event file opened before connecting. */
	private EventMarkers markers() {
		Device d = mDevice.get();
		return d == null ? mOwn : d.markers();
	}

	/** The list when it has moved, and Save as CSV offered where it holds a record. */
	private void list() {
		EventMarkers markers = markers();
		int changes = markers.changes();
		if (markers != mShown || changes != mChangesShown) {
			mShown = markers;
			mChangesShown = changes;
			mList.setText(markers.describe());
		}
		mSaveCsv.setEnabled(markers.count() > 0);
	}

	/** Every record since the list was cleared, as CSV where a recording is saved, then offered to share. */
	private void saveCsv() {
		EventMarkers markers = markers();
		Device d = mDevice.get();
		mWorker.execute(() -> {
			try {
				File saved = markers.saveCsv(SharedFiles.folder(mActivity), System.currentTimeMillis());
				say(d, LogEntry.Level.INFO, "the event markers saved to " + saved.getName());
				mActivity.runOnUiThread(() -> mActivity.startActivity(SharedFiles.share(mActivity, saved)));
			} catch (IOException e) {
				say(d, LogEntry.Level.WARNING, "the event markers not saved: " + e.getMessage());
			}
		});
	}

	/** The file Open a file picked: read whole off the main thread, then what the library read shown. */
	void opened(Uri uri) {
		EventMarkers markers = markers();
		Device d = mDevice.get();
		mWorker.execute(() -> {
			String name = displayName(uri);
			OpenedFile read;
			try (InputStream in = mActivity.getContentResolver().openInputStream(uri)) {
				if (in == null) {
					throw new IOException("it cannot be opened");
				}
				ByteArrayOutputStream bytes = new ByteArrayOutputStream();
				byte[] buffer = new byte[64 * 1024];
				for (int n = in.read(buffer); n >= 0; n = in.read(buffer)) {
					bytes.write(buffer, 0, n);
				}
				read = OpenedFile.read(name, bytes.toByteArray());
			} catch (IOException e) {
				mActivity.runOnUiThread(() -> mOpened.setText(name + "\n" + e.getMessage()));
				return;
			}
			boolean shown = read.showIn(markers);
			say(d, shown ? LogEntry.Level.INFO : LogEntry.Level.WARNING,
					shown ? "opened " + read.name : read.name + " not read: " + read.refusal);
			mActivity.runOnUiThread(() -> {
				mOpened.setText(TextUtils.join("\n", read.summary));
				list();
			});
		});
	}

	/** The picked file's name, by which its reader is chosen; the URI's last part where the provider gives none. */
	private String displayName(Uri uri) {
		return displayName(mActivity.getContentResolver(), uri);
	}

	/** A picked file's name as its provider gives it; the URI's last part where it gives none. */
	static String displayName(android.content.ContentResolver resolver, Uri uri) {
		try (Cursor c = resolver.query(uri, new String[] { OpenableColumns.DISPLAY_NAME }, null, null, null)) {
			if (c != null && c.moveToFirst() && !c.isNull(0)) {
				return c.getString(0);
			}
		} catch (RuntimeException e) {
			// The URI's own name, below.
		}
		String last = uri.getLastPathSegment();
		return last == null ? "file" : last.substring(last.lastIndexOf('/') + 1);
	}

	private static void say(Device d, LogEntry.Level level, String line) {
		if (d != null) {
			d.note(level, line);
		}
	}

	private static String said(String text) {
		return text == null ? "-" : text;
	}

	/** A call of the device's on the worker; its result is in the figures, shown at the next refresh. */
	private void run(Consumer<Device> call) {
		Device device = mDevice.get();
		if (device == null) {
			return;
		}
		mWorker.execute(() -> {
			call.accept(device);
			mActivity.runOnUiThread(() -> {
				if (mDevice.get() == device) {
					refresh(device, device.figures());
				}
			});
		});
	}
}
