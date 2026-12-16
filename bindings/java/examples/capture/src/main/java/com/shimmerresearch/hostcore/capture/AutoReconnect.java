package com.shimmerresearch.hostcore.capture;

import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Executor;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.TimeUnit;

import com.shimmerresearch.hostcore.ReconnectAction;
import com.shimmerresearch.hostcore.ReconnectPolicy;
import com.shimmerresearch.hostcore.Reconnector;
import com.shimmerresearch.hostcore.logandstream.StreamResumeAction;

/**
 * Reconnecting automatically (bindings/CAPTURE.md, "Reconnecting automatically"): one reconnect after
 * a lost link, from the loss to its end. The library's {@link Reconnector} (C ABI 33) decides when
 * each try starts, when one that overran is given up and when to stop; this waits on a clock, has the
 * app make each try, which is the connect its buttons run on the device or port it kept, and reports
 * how the try ended. It also holds the rules beside it: whether a drop is reconnected at all, the
 * setting, and what the banner and the log say. No window and no platform in it: the same class in
 * the desktop app and the Android app.
 * <p>
 * Every call to the {@link Host} but {@link Host#connect} is made holding the reconnect's lock: each
 * is quick, and waits on nothing. {@link Host#connect} blocks for as long as the try takes, on the
 * executor given.
 */
final class AutoReconnect {

	/** The setting's words, and the key it is remembered under. */
	static final String SETTING = "Reconnect automatically if the link drops";
	static final String SETTING_KEY = "autoReconnect";

	/** What the app says when the reconnect's limits ran out. */
	static final String GAVE_UP = "The sensor did not come back. Connect again by hand.";

	/** What the app does for a reconnect. */
	interface Host {
		/**
		 * Try {@code attempt}, from 1: the app's own connect, on the device or port it kept. Returns once
		 * the sensor is connected and has answered its handshake; throws, saying why, if it did not.
		 */
		void connect(int attempt) throws Exception;

		/**
		 * Releases try {@code attempt}: it overran or the reconnect was cancelled ({@code late} false:
		 * stop it, which makes its connect fail), or it connected after it was given up on or after the
		 * reconnect ended ({@code late} true: close what it opened).
		 */
		void release(int attempt, boolean late);

		/** What the banner says now. */
		void banner(String text);

		/** A line for the log: "WARN " or "ERROR " before a warning or an error. */
		void log(String line);

		/** The reconnect is over, and the banner goes. */
		void finished(Result result);
	}

	/** The monotonic clock and its timer. */
	interface Clock {
		long nowMs();

		/** Runs {@code task} once, {@code afterMs} from now; what it returns cancels it. */
		Runnable schedule(Runnable task, long afterMs);
	}

	/** How a reconnect ended. */
	static final class Result {
		final ReconnectAction.Outcome outcome;
		/** The tries started. */
		final int attempts;
		/** From the loss to the end. */
		final long elapsedMs;
		/** Why the last try that failed did; null if none did. */
		final String lastError;

		Result(ReconnectAction.Outcome outcome, int attempts, long elapsedMs, String lastError) {
			this.outcome = outcome;
			this.attempts = attempts;
			this.elapsedMs = elapsedMs;
			this.lastError = lastError;
		}
	}

	/** What was running when the link dropped, for the library's plan to put back. */
	static final class Before {
		final boolean streaming;
		final boolean sdLogging;
		final boolean recording;

		Before(boolean streaming, boolean sdLogging, boolean recording) {
			this.streaming = streaming;
			this.sdLogging = sdLogging;
			this.recording = recording;
		}
	}

	// --- The rules -----------------------------------------------------------------------------------

	/** The setting as remembered: on unless it was turned off. */
	static boolean settingOn(String remembered) {
		return !"off".equals(remembered);
	}

	/** The setting, to remember. */
	static String remembered(boolean on) {
		return on ? "on" : "off";
	}

	/**
	 * Why a link that dropped is not reconnected; null if it is. A cable (USB, a dock) does not go
	 * out of range; the link the Bluetooth module's update drops is the update's own; a reconnect the
	 * user cancelled stays cancelled until the next connect the user starts; and it is a setting.
	 */
	static String heldReason(boolean setting, boolean cable, boolean moduleUpdate, boolean cancelled) {
		if (cable) {
			return "a cable does not go out of range, so it is not reconnected";
		}
		if (moduleUpdate) {
			return "the Bluetooth module's update dropped the link itself, so it is not reconnected";
		}
		if (cancelled) {
			return "the reconnect was cancelled, so it is not reconnected";
		}
		return setting ? null : "\"" + SETTING + "\" is off";
	}

	static String droppedLine(String reason, String link) {
		return "WARN the link dropped (" + reason + "); reconnecting over " + link + " automatically, Cancel stops it";
	}

	static String bannerStart(String link) {
		return "The link dropped. Reconnecting over " + link + "\u2026";
	}

	static String bannerTry(String link, int attempt) {
		return "The link dropped. Reconnecting over " + link + " (try " + attempt + ")\u2026";
	}

	/** After a failed try, with the next one's wait. */
	static String bannerWait(int attempt, boolean timedOut, long nextDelayMs) {
		return "The link dropped. Try " + attempt + (timedOut ? " took too long" : " failed") + "; trying again in "
				+ seconds(nextDelayMs) + " s\u2026";
	}

	/** The log's line for a failed try: {@code nextDelayMs} below 0 where there is no next. */
	static String failedLine(int attempt, String error, boolean timedOut, long nextDelayMs) {
		return "reconnect try " + attempt + (timedOut ? " took too long" : " failed: " + (error == null ? "no reason" : error))
				+ (nextDelayMs < 0 ? "" : "; next in " + seconds(nextDelayMs) + " s");
	}

	/** The log's line for the reconnect's end. */
	static String finishedLine(Result r) {
		switch (r.outcome) {
		case CONNECTED:
			return "reconnected after " + r.attempts + (r.attempts == 1 ? " try, " : " tries, ")
					+ String.format(java.util.Locale.ROOT, "%.1f", r.elapsedMs / 1000.0) + " s after the drop";
		case CANCELLED:
			return "automatic reconnect cancelled";
		default:
			return "ERROR automatic reconnect gave up" + (r.lastError == null || r.lastError.isEmpty() ? "" : ": " + r.lastError);
		}
	}

	/**
	 * The log's line for what is put back once reconnected, as the library planned it
	 * ({@link StreamResumeAction#plan}); null where nothing was streaming.
	 */
	static String resumeLine(StreamResumeAction action, Before before) {
		switch (action) {
		case START_STREAMING_AND_LOGGING:
			return "restarting the stream and the SD log, which ended with the link";
		case START_STREAMING:
			return before.sdLogging ? "restarting the stream; the SD log went on through the drop" : "restarting the stream";
		default:
			return before.streaming ? "WARN the sensor reports it is still streaming, so no start was sent" : null;
		}
	}

	private static long seconds(long ms) {
		return Math.round(ms / 1000.0);
	}

	// --- One reconnect -------------------------------------------------------------------------------

	private final Reconnector reconnector;
	private final Clock clock;
	private final Executor tries;
	private final String link;
	private final Host host;
	private final long startedMs;
	private final Map<Integer, String> errors = new HashMap<Integer, String>();
	private int attempts;
	private String lastError;
	private Runnable timer;
	private boolean over;

	private AutoReconnect(ReconnectPolicy policy, Clock clock, Executor tries, String link, Host host) {
		this.clock = clock;
		this.tries = tries;
		this.link = link;
		this.host = host;
		startedMs = clock.nowMs();
		reconnector = new Reconnector(policy, startedMs);
	}

	/**
	 * Starts a reconnect for a link lost now: the first try comes after the policy's first wait. It
	 * ends when a try connects, {@link #cancel()} is called, or the policy gives up.
	 *
	 * @param link what the banner calls the link: {@code BLE}, {@code Classic, COM7}
	 * @param tries runs each try's {@link Host#connect}, which blocks
	 */
	static AutoReconnect start(ReconnectPolicy policy, Clock clock, Executor tries, String link, Host host) {
		AutoReconnect r = new AutoReconnect(policy, clock, tries, link, host);
		synchronized (r) {
			host.banner(bannerStart(link));
			r.schedule();
		}
		return r;
	}

	/** {@link #start} with the library's default policy, the system's clock and a thread for each try. */
	static AutoReconnect start(String link, Host host) {
		return start(ReconnectPolicy.DEFAULT, SYSTEM_CLOCK, task -> {
			Thread t = new Thread(task, "AutoReconnect-try");
			t.setDaemon(true);
			t.start();
		}, link, host);
	}

	/** Stops it: the try under way is released, and it ends cancelled. Nothing once it is over. */
	synchronized void cancel() {
		if (!over) {
			act(reconnector.cancel());
		}
	}

	/** Whether it is still under way. */
	synchronized boolean running() {
		return !over;
	}

	private void schedule() {
		if (timer != null) {
			timer.run();
			timer = null;
		}
		if (over) {
			return;
		}
		long deadline = reconnector.getNextDeadline();
		if (deadline < 0) {
			return;
		}
		final Runnable[] mine = new Runnable[1];
		mine[0] = clock.schedule(() -> onTimer(mine), Math.max(0, deadline - clock.nowMs()));
		timer = mine[0];
	}

	private synchronized void onTimer(Runnable[] mine) {
		// A timer cancelled as it fired is not the one waited on.
		if (over || timer != mine[0]) {
			return;
		}
		timer = null;
		act(reconnector.tick(clock.nowMs()));
	}

	private void act(List<ReconnectAction> actions) {
		for (ReconnectAction a : actions) {
			switch (a.kind) {
			case START_ATTEMPT:
				begin(a.attempt);
				if (over) {
					return;
				}
				break;
			case ABANDON_ATTEMPT:
				host.log("reconnect try " + a.attempt
						+ (a.reason == ReconnectAction.Reason.TIMEOUT ? " took too long" : " cancelled") + "; releasing it");
				host.release(a.attempt, false);
				break;
			case ATTEMPT_FAILED: {
				String error = a.timedOut ? null : errors.get(a.attempt);
				if (!a.timedOut) {
					lastError = error;
				}
				host.log(failedLine(a.attempt, error, a.timedOut, a.nextDelayMs));
				if (a.nextDelayMs >= 0) {
					host.banner(bannerWait(a.attempt, a.timedOut, a.nextDelayMs));
				}
				break;
			}
			case CLOSE_LATE_LINK:
				late(a.attempt);
				break;
			default:
				over = true;
				if (timer != null) {
					timer.run();
					timer = null;
				}
				Result result = new Result(a.outcome, attempts, clock.nowMs() - startedMs, lastError);
				reconnector.close();
				host.log(finishedLine(result));
				host.finished(result);
				return;
			}
		}
		schedule();
	}

	private void begin(final int attempt) {
		attempts = Math.max(attempts, attempt);
		host.banner(bannerTry(link, attempt));
		tries.execute(() -> {
			String error = null;
			try {
				host.connect(attempt);
			} catch (Exception | LinkageError e) {
				error = e.getMessage() == null ? e.toString() : e.getMessage();
			}
			tried(attempt, error);
		});
	}

	private synchronized void tried(int attempt, String error) {
		if (over) {
			// It connected after the reconnect ended: what it opened is closed.
			if (error == null) {
				late(attempt);
			}
			return;
		}
		if (error == null) {
			act(reconnector.attemptSucceeded(attempt, clock.nowMs()));
		} else {
			errors.put(attempt, error);
			act(reconnector.attemptFailed(attempt, clock.nowMs()));
		}
	}

	private void late(int attempt) {
		host.log("reconnect try " + attempt + " connected after it was given up on; closing that link");
		host.release(attempt, true);
	}

	private static final ScheduledExecutorService TIMER = Executors.newSingleThreadScheduledExecutor(r -> {
		Thread t = new Thread(r, "AutoReconnect-timer");
		t.setDaemon(true);
		return t;
	});

	/** The system's monotonic clock, and one timer thread for every reconnect. */
	static final Clock SYSTEM_CLOCK = new Clock() {
		@Override
		public long nowMs() {
			return System.nanoTime() / 1_000_000;
		}

		@Override
		public Runnable schedule(Runnable task, long afterMs) {
			final ScheduledFuture<?> f = TIMER.schedule(task, afterMs, TimeUnit.MILLISECONDS);
			return () -> f.cancel(false);
		}
	};
}
