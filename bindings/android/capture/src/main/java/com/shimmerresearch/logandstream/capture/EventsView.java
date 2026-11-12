package com.shimmerresearch.logandstream.capture;

import java.util.concurrent.Executor;
import java.util.function.Consumer;
import java.util.function.Supplier;

import android.app.Activity;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * The event markers and audio view (bindings/CAPTURE.md, Event markers and audio recording), a
 * section of the screen: whether the firmware has the event markers and records audio, as it
 * answered when asked at READY; the event markers turned on and off where it has them (they are
 * off after connecting), and each record listed as it arrives, the newest first, with the count of
 * those the link lost, and Clear, which empties the list and the count; the event channel's
 * status and the audio recorder's read, each in the library's words. Their settings are in the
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
	private final TextView mList;
	private Device mShown;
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
		into.addView(ui.button("Clear", null, v -> {
			Device d = mDevice.get();
			if (d != null) {
				d.markers().clear();
			}
		}));
		mList = ui.figures();
		into.addView(mList);
	}

	/** Each refresh, on the main thread: what the firmware has, the last results, and the list when it has moved. */
	void refresh(Device device, DeviceFigures f) {
		mHas.setText("Event markers    " + FiguresText.asked(f.eventChannel) + "\nAudio recording  " + FiguresText.asked(f.audio));
		mResults.setText("Markers: " + (f.eventMarkersOn ? "on" : "off") + (f.eventStream == null ? "" : " (" + f.eventStream + ")")
				+ "\nEvent status: " + said(f.eventChannelStatus) + "\nAudio status: " + said(f.audioStatus));
		EventMarkers markers = device.markers();
		int changes = markers.changes();
		if (device != mShown || changes != mChangesShown) {
			mShown = device;
			mChangesShown = changes;
			mList.setText(markers.describe());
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
