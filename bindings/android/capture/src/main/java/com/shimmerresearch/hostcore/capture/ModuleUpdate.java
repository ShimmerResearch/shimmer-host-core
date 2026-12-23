package com.shimmerresearch.hostcore.capture;

import java.util.List;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;
import java.util.function.Supplier;

import com.shimmerresearch.hostcore.if820.If820Update;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;

/**
 * One update of a Shimmer3R's Bluetooth module, run as bindings/HOST.md says every session runs
 * it: the library's {@link If820Update} decides each step, which goes to the link's
 * {@link UpdateChannel}; each write's end, each status and the channel's loss go back to the
 * library, which is ticked at its deadlines. Everything it is told happens on one thread of its
 * own, so the update needs no lock.
 */
final class ModuleUpdate {

	/** Hears how it goes, on its thread. */
	interface Listener {
		/** Bytes of the image the module has taken, of the whole. */
		void onProgress(long sent, long total);

		/** What the update is doing, to show. */
		void onStatus(String text);
	}

	/** An image once chosen, as the app shows it: its name, its size and the library's CRC-32 of it. */
	static String imageLine(String name, byte[] image) {
		return Text.moduleImageLine(name, image.length, If820Update.crc32(image));
	}

	/** How it ended: the library's result, or one of its own where the library could not be asked. */
	static final class Result {
		final boolean complete;
		final boolean cancelled;
		final String message;
		final int bytes;
		final long crc32;
		final int chunk;
		final long durationMs;

		Result(If820Update.Result r) {
			this(r.complete, r.cancelled, r.message, r.bytes, r.crc32, r.chunk, r.durationMs);
		}

		Result(boolean complete, boolean cancelled, String message, int bytes, long crc32, int chunk, long durationMs) {
			this.complete = complete;
			this.cancelled = cancelled;
			this.message = message;
			this.bytes = bytes;
			this.crc32 = crc32;
			this.chunk = chunk;
			this.durationMs = durationMs;
		}

		/** Taken, cancelled, or not updated and why, with the bytes, CRC-32, write size and time taken. */
		String describe() {
			String how = complete ? "taken: the module restarts, connect again to read its version"
					: cancelled ? "cancelled: the module keeps its firmware" : "not updated: " + message;
			return how + String.format(Locale.ROOT, " (%d bytes, CRC-32 %08X, %d-byte writes, %.1f s)", bytes, crc32, chunk,
					durationMs / 1000.0);
		}
	}

	private final UpdateChannel mChannel;
	private final byte[] mImage;
	private final Listener mListener;
	private final ScheduledExecutorService mThread = Executors.newSingleThreadScheduledExecutor(r -> {
		Thread t = new Thread(r, "ModuleUpdate");
		t.setDaemon(true);
		return t;
	});
	private final CountDownLatch mDone = new CountDownLatch(1);
	private If820Update mUpdate;
	private ScheduledFuture<?> mDeadline;
	private volatile Result mResult;
	private boolean mFinished;

	ModuleUpdate(UpdateChannel channel, byte[] image, Listener listener) {
		mChannel = channel;
		mImage = image.clone();
		mListener = listener;
	}

	/** Runs it to its end: its result. Blocks; the library bounds every step. */
	Result run() {
		post(() -> {
			try {
				mUpdate = new If820Update(mImage, 0);
			} catch (RuntimeException e) {
				finish(new Result(false, false, "the update failed: " + e.getMessage(), 0, 0, 0, 0));
				return;
			}
			feed(() -> mUpdate.start(now()));
		});
		try {
			mDone.await();
		} catch (InterruptedException e) {
			Thread.currentThread().interrupt();
			cancel();
		}
		return mResult;
	}

	/** Stops it before VERIFY (the module keeps its firmware); after VERIFY it runs to its end. */
	void cancel() {
		post(() -> feed(() -> mUpdate.cancel(now())));
	}

	// --- On its thread ----------------------------------------------------------------------------

	/** The update's next steps, unless it has ended: a channel's late news reaches nothing. */
	private void feed(Supplier<List<If820Update.Step>> next) {
		if (mFinished || mUpdate == null) {
			return;
		}
		List<If820Update.Step> steps;
		try {
			steps = next.get();
		} catch (RuntimeException e) {
			finish(new Result(false, false, "the update failed: " + e.getMessage(), 0, 0, 0, 0));
			return;
		}
		for (If820Update.Step s : steps) {
			switch (s.kind) {
			case OPEN:
			case RECONNECT: {
				int attempt = s.attempt;
				UpdateChannel.Opened then = new UpdateChannel.Opened() {
					@Override
					public void opened(boolean secure) {
						post(() -> feed(() -> mUpdate.opened(attempt, secure, now())));
					}

					@Override
					public void failed(String why, boolean transient_) {
						post(() -> feed(() -> mUpdate.openFailed(attempt, why, transient_, now())));
					}
				};
				if (s.kind == If820Update.Step.Kind.OPEN) {
					mChannel.open(status -> post(() -> feed(() -> mUpdate.status(status, now()))),
							() -> post(() -> feed(() -> mUpdate.linkLost(now()))), then);
				} else {
					mChannel.reconnect(then);
				}
				break;
			}
			case DROP:
				mChannel.drop();
				break;
			case WRITE: {
				int id = s.id;
				mChannel.write(s.toData, s.bytes, ok -> post(() -> feed(() -> mUpdate.written(id, ok, now()))));
				break;
			}
			case PROGRESS:
				mListener.onProgress(s.sent, s.total);
				break;
			case STATUS:
				mListener.onStatus(s.text);
				break;
			case FINISHED:
				finish(new Result(s.result));
				return;
			default:
				break;
			}
		}
		if (mDeadline != null) {
			mDeadline.cancel(false);
			mDeadline = null;
		}
		long deadline = mUpdate.getNextDeadline();
		if (deadline >= 0) {
			mDeadline = mThread.schedule(() -> feed(() -> mUpdate.tick(now())), Math.max(0, deadline - now()),
					TimeUnit.MILLISECONDS);
		}
	}

	private void finish(Result result) {
		mFinished = true;
		if (mDeadline != null) {
			mDeadline.cancel(false);
		}
		mChannel.close();
		if (mUpdate != null) {
			mUpdate.close();
		}
		mResult = result;
		mDone.countDown();
		mThread.shutdown();
	}

	private void post(Runnable task) {
		try {
			mThread.execute(task);
		} catch (RejectedExecutionException finished) {
			// It has ended.
		}
	}

	private static long now() {
		return LogAndStreamProtocol.monotonicNowMs();
	}
}
