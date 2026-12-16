package com.shimmerresearch.hostcore.capture;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.function.Function;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.logandstream.DockProtocol;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;

/**
 * One protocol on one link, for the app: the library's {@link LogAndStreamProtocol} over Bluetooth,
 * or its {@link DockProtocol} over USB. It moves bytes between the link and the protocol, ticks the
 * protocol at its deadlines, and lets a command wait for the event that ends it, as every binding's
 * host does (bindings/HOST.md).
 * <p>
 * The binding's own {@code LogAndStreamSession} sends a command and reports its events; the app also
 * needs each command's result before the next (the check, a status read after a toggle), the
 * protocol's own answers to questions (a name's preview, where a download goes), and the same for
 * the dock protocol, which has no session in the binding. So the app keeps this one, which calls the
 * protocol only under its lock, from whichever thread: the link's, the ticker's, a command's.
 * <p>
 * The session ends when the link is lost, when the protocol reports an ERROR or fails, or when a
 * write fails: every command waiting fails, saying why, and the link closes. {@link #close()} it when
 * done; that also frees the protocol.
 */
final class Session<P> {

	/** The calls a protocol takes, so that one session drives either. */
	interface Driver<P> {
		Output connect(P p, long monotonicMs, long wallMs);

		Output receive(P p, byte[] bytes, long monotonicMs, long wallMs);

		Output tick(P p, long monotonicMs, long wallMs);

		Output linkLost(P p, String reason, long monotonicMs, long wallMs);

		long nextDeadline(P p);

		State state(P p);

		void close(P p);
	}

	/** A command: one call into the protocol, at the two clocks' time. */
	interface Call<P> {
		Output run(P p, long monotonicMs, long wallMs);
	}

	/**
	 * Settles a command: sees each event the protocol reports from the call on, then null once each
	 * call's output has been applied (for a state to be reached); true once the command has ended.
	 */
	interface Settle<P> {
		boolean done(Event e, P p);
	}

	/** What the session reports, under its lock: keep it quick, and do not wait on the session in it. */
	interface Listener {
		void onEvent(Event e);

		/** The session ended other than by {@link #close()}: the link was lost, or the protocol failed. */
		void onEnded(String reason);
	}

	/** A command that could not finish, saying why. */
	static final class Failed extends Exception {
		private static final long serialVersionUID = 1L;

		Failed(String message) {
			super(message);
		}
	}

	static final long TICK_MS = 20;

	private static final Driver<LogAndStreamProtocol> BLUETOOTH = new Driver<LogAndStreamProtocol>() {
		@Override
		public Output connect(LogAndStreamProtocol p, long m, long w) {
			return p.connect(m, w);
		}

		@Override
		public Output receive(LogAndStreamProtocol p, byte[] b, long m, long w) {
			return p.receive(b, m, w);
		}

		@Override
		public Output tick(LogAndStreamProtocol p, long m, long w) {
			return p.tick(m, w);
		}

		@Override
		public Output linkLost(LogAndStreamProtocol p, String reason, long m, long w) {
			return p.linkLost(reason, m, w);
		}

		@Override
		public long nextDeadline(LogAndStreamProtocol p) {
			return p.nextDeadline();
		}

		@Override
		public State state(LogAndStreamProtocol p) {
			return p.getState();
		}

		@Override
		public void close(LogAndStreamProtocol p) {
			p.close();
		}
	};

	private static final Driver<DockProtocol> DOCK = new Driver<DockProtocol>() {
		@Override
		public Output connect(DockProtocol p, long m, long w) {
			return p.connect(m, w);
		}

		@Override
		public Output receive(DockProtocol p, byte[] b, long m, long w) {
			return p.receive(b, m, w);
		}

		@Override
		public Output tick(DockProtocol p, long m, long w) {
			return p.tick(m, w);
		}

		@Override
		public Output linkLost(DockProtocol p, String reason, long m, long w) {
			return p.linkLost(reason, m, w);
		}

		@Override
		public long nextDeadline(DockProtocol p) {
			return p.nextDeadline();
		}

		@Override
		public State state(DockProtocol p) {
			return p.getState();
		}

		@Override
		public void close(DockProtocol p) {
			p.close();
		}
	};

	/** A command waiting for its end. */
	private final class Waiter {
		final Settle<P> settle;
		final CountDownLatch latch = new CountDownLatch(1);
		Event event;
		String failure;

		Waiter(Settle<P> settle) {
			this.settle = settle;
		}

		/** Under the lock: true once settled or failed. */
		boolean check(Event e) {
			if (!settle.done(e, protocol)) {
				return false;
			}
			event = e;
			latch.countDown();
			return true;
		}

		void fail(String why) {
			failure = why;
			latch.countDown();
		}
	}

	private final Object gate = new Object();
	private final P protocol;
	private final Driver<P> driver;
	private final Link link;
	private final Listener listener;
	private final List<Waiter> waiters = new ArrayList<Waiter>();
	private final ScheduledExecutorService ticker;
	private String ended;
	private boolean closed;
	private boolean opened;

	private Session(P protocol, Driver<P> driver, Link link, Listener listener) {
		this.protocol = protocol;
		this.driver = driver;
		this.link = link;
		this.listener = listener;
		ticker = Executors.newSingleThreadScheduledExecutor(r -> {
			Thread t = new Thread(r, "Session-ticker");
			t.setDaemon(true);
			return t;
		});
	}

	/** A Shimmer over Bluetooth Classic, or the recorded sensor: the LogAndStream protocol. */
	static Session<LogAndStreamProtocol> bluetooth(Link link, Listener listener) {
		return new Session<LogAndStreamProtocol>(new LogAndStreamProtocol(), BLUETOOTH, link, listener);
	}

	/** A Shimmer on USB (a Shimmer3R's USB-C port, a Shimmer3's dock): the dock protocol. */
	static Session<DockProtocol> dock(Link link, Listener listener) {
		return new Session<DockProtocol>(new DockProtocol(), DOCK, link, listener);
	}

	Link link() {
		return link;
	}

	/**
	 * Opens the link and runs the handshake; returns once the device is READY. Fails if the link does
	 * not open, if the protocol fails, or if the device is not READY within {@code handshakeMs}.
	 */
	void open(long handshakeMs) throws Failed {
		synchronized (gate) {
			if (opened) {
				throw new Failed("the session is opened already");
			}
			opened = true;
		}
		try {
			link.open(new Link.Receiver() {
				@Override
				public void onBytes(byte[] bytes) {
					synchronized (gate) {
						if (!closed && ended == null) {
							guard(() -> apply(driver.receive(protocol, bytes, monotonic(), wall())));
						}
					}
				}

				@Override
				public void onLost(String reason) {
					synchronized (gate) {
						if (!closed && ended == null) {
							guard(() -> apply(driver.linkLost(protocol, reason, monotonic(), wall())));
						}
					}
				}
			});
		} catch (IOException e) {
			synchronized (gate) {
				ended = "the link did not open: " + e.getMessage();
			}
			throw new Failed(ended);
		}
		synchronized (gate) {
			if (closed) {
				// Closed while the link was opening (Disconnect, or a reconnect's try given up on):
				// closing then found no link to close, so the one that has opened since is closed here.
				link.close();
				throw new Failed("the session was closed while the link opened");
			}
			ticker.scheduleWithFixedDelay(this::tick, TICK_MS, TICK_MS, TimeUnit.MILLISECONDS);
		}
		step(driver::connect, (e, p) -> e == null && driver.state(p) == State.READY, handshakeMs, "the handshake");
	}

	/** Sends a command, waiting for nothing. */
	void send(Call<P> call) {
		synchronized (gate) {
			if (!closed && ended == null) {
				guard(() -> apply(call.run(protocol, monotonic(), wall())));
			}
		}
	}

	/**
	 * Sends a command and waits for {@code settle} to settle it: the event that did, or null if it
	 * settled on a state. Fails, saying why, if the session ends first, the protocol refuses the call,
	 * or it has not settled within {@code ms} (no limit for 0).
	 */
	Event step(Call<P> call, Settle<P> settle, long ms, String what) throws Failed {
		Waiter w = new Waiter(settle);
		synchronized (gate) {
			if (ended != null) {
				throw new Failed(ended);
			}
			if (closed) {
				throw new Failed("the session is closed");
			}
			waiters.add(w);
			try {
				apply(call.run(protocol, monotonic(), wall()));
			} catch (RuntimeException e) {
				waiters.remove(w);
				throw new Failed(what + ": " + e.getMessage());
			}
		}
		try {
			if (ms > 0 ? !w.latch.await(ms, TimeUnit.MILLISECONDS) : !await(w)) {
				synchronized (gate) {
					if (waiters.remove(w)) {
						throw new Failed(String.format(Locale.ROOT, "%s did not finish within %s s (the protocol is %s)", what,
								Recording.number(ms / 1000.0), closed ? State.DISCONNECTED : driver.state(protocol)));
					}
				}
			}
		} catch (InterruptedException e) {
			Thread.currentThread().interrupt();
			synchronized (gate) {
				waiters.remove(w);
			}
			throw new Failed(what + ": interrupted");
		}
		if (w.failure != null) {
			throw new Failed(w.failure);
		}
		return w.event;
	}

	/** Asks the protocol something, under the session's lock; {@code otherwise} once the session is closed. */
	<T> T read(Function<P, T> question, T otherwise) {
		synchronized (gate) {
			return closed ? otherwise : question.apply(protocol);
		}
	}

	State state() {
		synchronized (gate) {
			return closed ? State.DISCONNECTED : driver.state(protocol);
		}
	}

	/** Why the session ended, if it did without a close; null while it runs. */
	String endReason() {
		synchronized (gate) {
			return ended;
		}
	}

	/**
	 * Ends the session: the protocol told the link is gone, every command waiting failed, the link
	 * closed and the protocol freed. Closing again does nothing.
	 */
	void close() {
		synchronized (gate) {
			if (closed) {
				return;
			}
			if (ended == null && opened) {
				guard(() -> apply(driver.linkLost(protocol, "disconnected", monotonic(), wall())));
			}
			closed = true;
			failWaiters("the session is closed");
		}
		ticker.shutdownNow();
		link.close();
		synchronized (gate) {
			driver.close(protocol);
		}
	}

	// --- Under the lock --------------------------------------------------------------------------

	private void tick() {
		synchronized (gate) {
			if (closed || ended != null) {
				return;
			}
			long now = monotonic();
			if (now >= driver.nextDeadline(protocol)) {
				guard(() -> apply(driver.tick(protocol, now, wall())));
			}
		}
	}

	/** One call's output: its writes sent, its events reported and checked against the waiters. */
	private void apply(Output out) {
		for (byte[] write : out.getWrites()) {
			try {
				link.write(write);
			} catch (IOException e) {
				end("a write failed: " + e.getMessage());
				return;
			}
		}
		for (Event e : out.getEvents()) {
			listener.onEvent(e);
			if (e.type == Event.Type.ERROR || e.type == Event.Type.LINK_LOST) {
				end(e.message == null ? e.type.toString() : e.message);
				return;
			}
			check(e);
		}
		check(null);
		if (driver.state(protocol) == State.FAILED) {
			end("the protocol failed");
		}
	}

	private void check(Event e) {
		for (Waiter w : new ArrayList<Waiter>(waiters)) {
			if (w.check(e)) {
				waiters.remove(w);
			}
		}
	}

	/** A call the core refused ends the session, rather than escaping a link's thread. */
	private void guard(Runnable call) {
		try {
			call.run();
		} catch (RuntimeException e) {
			end("the library refused a call: " + e.getMessage());
		}
	}

	/** The session cannot go on: every wait fails, the listener hears why, and the link closes. */
	private void end(String reason) {
		if (ended != null || closed) {
			return;
		}
		ended = reason;
		failWaiters(reason);
		listener.onEnded(reason);
		Thread closer = new Thread(link::close, "Session-close");
		closer.setDaemon(true);
		closer.start();
	}

	private void failWaiters(String why) {
		for (Waiter w : waiters) {
			w.fail(why);
		}
		waiters.clear();
	}

	private static boolean await(Session<?>.Waiter w) throws InterruptedException {
		w.latch.await();
		return true;
	}

	private static long monotonic() {
		return LogAndStreamProtocol.monotonicNowMs();
	}

	private static long wall() {
		return System.currentTimeMillis();
	}
}
