package com.shimmerresearch.logandstream;

import java.io.IOException;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ScheduledThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.function.IntConsumer;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

/**
 * The recorded sensor: a Shimmer3 or Shimmer3R, a dock, a base or a Verisense that answers from the
 * conformance traces (conformance/traces), for trying a host, an app or a test with no hardware on
 * the desk. It is the library's (C ABI 25, {@code recorded_*}; bindings/HOST.md, the recorded
 * sensor): what it answers, and how, is the core's, the same in every binding. This class only keeps
 * time and moves bytes.
 * <p>
 * A {@code RecordedDevice} is one device, which lasts across the links a host opens to it: what was
 * written to its memory, its clock, its red LED and its test hooks stay. Each {@link Link}
 * ({@link #link()}) is one connection, which starts its answers afresh, with no link checksum.
 *
 * <pre>
 * RecordedDevice device = new RecordedDevice(traces);   // the text of each trace
 * RecordedDevice.Link link = device.link();
 * link.open(receiver);                                    // the device's bytes, and the link's loss
 * link.write(new byte[] { 0x3F });                        // answered as recorded, at its pace
 * </pre>
 *
 * It is not a simulation. It answers what was recorded: each write as the first trace that recorded
 * it answered it, in turn, the last answer again after that, else as the first recorded write of its
 * kind, else not at all. What a replay cannot give, the device keeps: the link's checksum mode, its
 * memory read back as written, its clock, its red LED, and the module's version after an update.
 * <p>
 * Its test hooks hold the answers to the writes that match until released ({@link #holdReplies}),
 * answer the next with a given reply ({@link #failNext}), send bytes unasked ({@link #push}) and drop
 * the link ({@link #drop}), whatever the protocol. Its module update channel
 * ({@link Link#moduleUpdate()}) answers as a healthy IF820 unless {@link #setUpdateOptions} says
 * otherwise.
 * <p>
 * Thread-safe. What the device sends, a link's loss and the update channel's news arrive in order on
 * one thread of the device's own, never while a call into it is running on another thread.
 * {@link #close()} it when done.
 */
public final class RecordedDevice implements AutoCloseable {

	/** What a recorded device answers, from its traces. */
	public enum Protocol {
		/** LogAndStream over Bluetooth: a Shimmer3 or Shimmer3R. */
		LOG_AND_STREAM,
		/** The dock protocol, on a USB port. */
		DOCK,
		/** A base's command port. */
		SMART_DOCK,
		/** A Verisense over BLE. */
		VERISENSE
	}

	/** Where a link's bytes go, and its loss. Called on the device's thread. */
	public interface Receiver {
		/** Bytes the device sent, in order. */
		void onBytes(byte[] bytes);

		/** The device dropped the link (not closed by the host); called once. */
		void onLost(String reason);
	}

	/** How the module update channel behaves; what is left unset stays as it was (a healthy IF820). */
	public static final class UpdateOptions {
		Integer stallAbove;
		Long byteDelayMs;
		Boolean lateRestart;
		Boolean refuseVerify;

		/** A data write longer than this many bytes is never written, as on a link short of airtime; 0 for none. */
		public UpdateOptions stallAbove(int bytes) {
			stallAbove = bytes;
			return this;
		}

		/** Each data byte takes this many milliseconds to write. */
		public UpdateOptions byteDelayMs(long ms) {
			byteDelayMs = ms;
			return this;
		}

		/** After the module restarts, the device reports its old version for one more connection. */
		public UpdateOptions lateRestart(boolean late) {
			lateRestart = late;
			return this;
		}

		/** The module refuses every VERIFY. */
		public UpdateOptions refuseVerify(boolean refuse) {
			refuseVerify = refuse;
			return this;
		}
	}

	/** What a link that drops for no reason given says. */
	static final String DROPPED = "the link dropped";

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	/** Every call into the core, and what it decides, is made holding this. */
	private final Object mLock = new Object();
	private final ScheduledThreadPoolExecutor mTimer;
	private final Protocol mProtocol;
	private final List<byte[]> mWrites = new ArrayList<byte[]>();
	private Pointer mHandle;
	/** The link open on the device; null for none. */
	private Link mOpen;
	/** The module update channel the device's news goes to. */
	private UpdateChannel mUpdate;

	/**
	 * A device answering from {@code traces}, the text of each, the first taking precedence where two
	 * record a write. A text with no first line is taken as a protocol trace's writes and receives.
	 *
	 * @throws IllegalArgumentException for a text that is not a trace, or a Verisense's among a Shimmer's
	 */
	public RecordedDevice(List<String> traces) {
		Pointer handle = mLib.shimmer_logandstream_recorded_new();
		if (handle == null) {
			throw new IllegalStateException("the shimmer-logandstream library could not make a recorded sensor");
		}
		try {
			for (String trace : traces) {
				if (mLib.shimmer_logandstream_recorded_add_trace(handle, trace) < 0) {
					String first = trace.split("\n", 2)[0].trim();
					throw new IllegalArgumentException("not a trace the recorded sensor answers from: " + first);
				}
			}
		} catch (RuntimeException e) {
			mLib.shimmer_logandstream_recorded_free(handle);
			throw e;
		}
		mHandle = handle;
		switch (mLib.shimmer_logandstream_recorded_answers(handle)) {
		case NativeLibrary.RECORDED_DOCK:
			mProtocol = Protocol.DOCK;
			break;
		case NativeLibrary.RECORDED_SMART_DOCK:
			mProtocol = Protocol.SMART_DOCK;
			break;
		case NativeLibrary.RECORDED_VERISENSE:
			mProtocol = Protocol.VERISENSE;
			break;
		default:
			mProtocol = Protocol.LOG_AND_STREAM;
			break;
		}
		// What falls due runs in the order it falls due, and at the same time in the order scheduled.
		ScheduledThreadPoolExecutor timer = new ScheduledThreadPoolExecutor(1, r -> {
			Thread t = new Thread(r, "RecordedDevice");
			t.setDaemon(true);
			return t;
		});
		timer.setExecuteExistingDelayedTasksAfterShutdownPolicy(false);
		mTimer = timer;
	}

	/** What it answers, from its traces. */
	public Protocol protocol() {
		return mProtocol;
	}

	/** A link for one connection: answered afresh, with no link checksum, the device's state kept. */
	public Link link() {
		return new Link();
	}

	/** Every write any of its links made, in order. */
	public List<byte[]> writes() {
		synchronized (mLock) {
			return copies(mWrites);
		}
	}

	/** Whether a link is open on it. */
	public boolean isOpen() {
		synchronized (mLock) {
			return mOpen != null;
		}
	}

	/** {@link #holdReplies(byte[])} for the writes whose first byte is {@code first}: a LogAndStream opcode, a Verisense request's header. */
	public Hold holdReplies(int first) {
		return holdReplies(new byte[] { (byte) first });
	}

	/**
	 * Holds the answers to every write that starts with {@code prefix} from now until released,
	 * whichever link makes it: the write is taken, and answered only on {@link Hold#release()}, if its
	 * link is still open.
	 */
	public Hold holdReplies(byte[] prefix) {
		if (prefix.length == 0) {
			throw new IllegalArgumentException("a hold needs the bytes a write starts with");
		}
		synchronized (mLock) {
			int id = mLib.shimmer_logandstream_recorded_hold(handle(), prefix, prefix.length);
			if (id == 0) {
				throw new IllegalStateException("the shimmer-logandstream library made no hold");
			}
			return new Hold(id);
		}
	}

	/** {@link #failNext(byte[], byte[])} for the next write whose first byte is {@code first}. */
	public void failNext(int first, byte[] reply) {
		failNext(new byte[] { (byte) first }, reply);
	}

	/**
	 * Answers the next write that starts with {@code prefix} with {@code reply} instead of its
	 * recording, which is left for the write after it: a NACK, a reply cut short, another property's.
	 * Once. On LogAndStream the reply is a frame given without the link's checksum, which the device adds.
	 */
	public void failNext(byte[] prefix, byte[] reply) {
		if (prefix.length == 0) {
			throw new IllegalArgumentException("a failure needs the bytes a write starts with");
		}
		synchronized (mLock) {
			check(mLib.shimmer_logandstream_recorded_fail_next(handle(), prefix, prefix.length, reply, reply.length));
		}
	}

	/**
	 * The device sends these bytes now, unasked: a status push, an event record. On LogAndStream they
	 * are a frame without the link's checksum, which the device adds. Nothing if no link is open.
	 */
	public void push(byte[] bytes) {
		synchronized (mLock) {
			check(mLib.shimmer_logandstream_recorded_push(handle(), bytes, bytes.length, now()));
			carryOut();
		}
	}

	/** Drops the open link, as a device going out of range would; false if none is open. */
	public boolean drop(String reason) {
		synchronized (mLock) {
			if (mOpen == null || mHandle == null) {
				return false;
			}
			check(mLib.shimmer_logandstream_recorded_drop(mHandle, reason == null ? DROPPED : reason));
			carryOut();
			return true;
		}
	}

	/** {@link #drop(String)}, saying "the link dropped". */
	public boolean drop() {
		return drop(DROPPED);
	}

	/** What the Bluetooth module reports once an update has been verified and it has restarted. */
	public void setVersionAfterUpdate(String text) {
		synchronized (mLock) {
			check(mLib.shimmer_logandstream_recorded_set_version_after_update(handle(), text));
		}
	}

	/** The least time before a reply, so that none arrives inside the write that asked for it; 2 ms unless set. */
	public void setMinReplyMs(long ms) {
		option(NativeLibrary.RECORDED_MIN_REPLY_MS, ms);
	}

	/** How the module update channel behaves. */
	public void setUpdateOptions(UpdateOptions options) {
		if (options.stallAbove != null) {
			option(NativeLibrary.RECORDED_UPDATE_STALL_ABOVE, options.stallAbove);
		}
		if (options.byteDelayMs != null) {
			option(NativeLibrary.RECORDED_UPDATE_BYTE_DELAY_MS, options.byteDelayMs);
		}
		if (options.lateRestart != null) {
			option(NativeLibrary.RECORDED_UPDATE_LATE_RESTART, options.lateRestart ? 1 : 0);
		}
		if (options.refuseVerify != null) {
			option(NativeLibrary.RECORDED_UPDATE_REFUSE_VERIFY, options.refuseVerify ? 1 : 0);
		}
	}

	/** Frees the core's sensor: it answers nothing more, and its links are closed. Closing again does nothing. */
	@Override
	public void close() {
		synchronized (mLock) {
			if (mHandle == null) {
				return;
			}
			if (mOpen != null) {
				mOpen.ended();
				mOpen = null;
			}
			mLib.shimmer_logandstream_recorded_free(mHandle);
			mHandle = null;
		}
		mTimer.shutdownNow();
	}

	/** The writes a {@link #holdReplies} holds. */
	public final class Hold {
		private final int mId;

		Hold(int id) {
			mId = id;
		}

		/** How many writes are held, not yet answered. */
		public int held() {
			synchronized (mLock) {
				return mHandle == null ? 0 : mLib.shimmer_logandstream_recorded_held(mHandle, mId);
			}
		}

		/**
		 * Answers each held write, in order, as if it had just been made, unless its link has since
		 * ended, and holds no more.
		 */
		public void release() {
			synchronized (mLock) {
				check(mLib.shimmer_logandstream_recorded_release(handle(), mId, now()));
				carryOut();
			}
		}
	}

	/**
	 * A link to the device, for one connection (bindings/HOST.md, the Recorded link): opened once,
	 * written, then closed by the host or dropped by the device. Opening another link to the device
	 * ends this one.
	 */
	public final class Link {
		private final List<byte[]> mLinkWrites = new ArrayList<byte[]>();
		private Receiver mReceiver;
		private boolean mClosed;
		/** Bumped to cancel every send not yet made. */
		private long mGeneration;

		Link() {
		}

		/** The device it is a link to. */
		public RecordedDevice device() {
			return RecordedDevice.this;
		}

		/** Opens the link; from then on, what the device sends goes to {@code receiver}. */
		public void open(Receiver receiver) throws IOException {
			synchronized (mLock) {
				if (mReceiver != null) {
					throw new IllegalStateException("a link is opened once");
				}
				if (mClosed) {
					throw new IOException("the link is closed");
				}
				if (mHandle == null) {
					throw new IOException("the recorded sensor is closed");
				}
				mReceiver = receiver;
				if (mOpen != null && mOpen != this) {
					mOpen.ended();
				}
				mOpen = this;
				check(mLib.shimmer_logandstream_recorded_open(mHandle, now()));
				carryOut();
			}
		}

		/** Whether it is open: opened, and neither closed nor dropped. */
		public boolean isOpen() {
			synchronized (mLock) {
				return mOpen == this;
			}
		}

		/** Sends one write to the device, which answers it after its recorded delay. */
		public void write(byte[] bytes) throws IOException {
			synchronized (mLock) {
				if (mHandle == null) {
					throw new IOException("the recorded sensor is closed");
				}
				if (mClosed || mReceiver == null || mOpen != this) {
					throw new IOException("the link is closed");
				}
				byte[] copy = bytes.clone();
				mLinkWrites.add(copy);
				mWrites.add(copy);
				int code = mLib.shimmer_logandstream_recorded_write(mHandle, copy, copy.length, now());
				if (code == NativeLibrary.ERROR_REFUSED) {
					throw new IOException("the link is closed");
				}
				check(code);
				carryOut();
			}
		}

		/** Every write the host made on this link, in order. */
		public List<byte[]> writes() {
			synchronized (mLock) {
				return copies(mLinkWrites);
			}
		}

		/** Closes the link; nothing reaches the receiver afterwards. Closing again does nothing. */
		public void close() {
			synchronized (mLock) {
				if (mClosed) {
					return;
				}
				mClosed = true;
				mGeneration++;
				if (mOpen != this) {
					return;
				}
				mOpen = null;
				if (mHandle != null) {
					check(mLib.shimmer_logandstream_recorded_close(mHandle));
					carryOut();
				}
			}
		}

		/** The link drops, as a device going out of range would ({@link RecordedDevice#drop}). */
		public void drop(String reason) {
			synchronized (mLock) {
				if (mOpen == this) {
					RecordedDevice.this.drop(reason);
				}
			}
		}

		/**
		 * A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
		 * any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module
		 * restarts, which drops the link. {@link RecordedDevice#setUpdateOptions} makes it less healthy.
		 */
		public UpdateChannel moduleUpdate() {
			return new UpdateChannel();
		}

		/** Sends {@code bytes} after {@code afterMs}, reporting them sent as it goes, unless cancelled first. */
		void send(long afterMs, final int id, final byte[] bytes) {
			final long generation = mGeneration;
			later(afterMs, () -> {
				Receiver to;
				synchronized (mLock) {
					if (mHandle == null || mClosed || mGeneration != generation) {
						return;
					}
					// Reported sent before the host has it: a STOP made in answer then finds the stream
					// where it got to.
					check(mLib.shimmer_logandstream_recorded_sent(mHandle, id));
					carryOut();
					to = mReceiver;
				}
				to.onBytes(bytes);
			});
		}

		/** Cancels every send not yet made. */
		void cancel() {
			mGeneration++;
		}

		/** The device dropped the link: the receiver hears it, once. */
		void lost(final String reason) {
			if (mClosed) {
				return;
			}
			mClosed = true;
			mGeneration++;
			final Receiver to = mReceiver;
			later(0, () -> to.onLost(reason));
		}

		/** Another link to the device opened, or the device closed: this one is over. */
		void ended() {
			mClosed = true;
			mGeneration++;
		}
	}

	/**
	 * The recorded Bluetooth module update channel (bindings/HOST.md, the update channel): the core's
	 * module, its news on the device's thread. Opening it makes it the one the device's news goes to.
	 */
	public final class UpdateChannel {
		private final ArrayDeque<Runnable> mOpenings = new ArrayDeque<Runnable>();
		private final ArrayDeque<Runnable> mPending = new ArrayDeque<Runnable>();
		private IntConsumer mOnStatus;
		private boolean mChannelClosed;

		UpdateChannel() {
		}

		/** Opens the channel (the service for plain images): {@code opened} runs once it is, {@code onStatus} with each status the module sends. */
		public void open(IntConsumer onStatus, Runnable opened) {
			synchronized (mLock) {
				mOnStatus = onStatus;
				mChannelClosed = false;
				mUpdate = this;
				mOpenings.add(opened);
				check(mLib.shimmer_logandstream_recorded_update_open(handle(), now()));
				carryOut();
			}
		}

		/** Opens it again after a stall, the transfer kept: {@code opened} runs once it is. */
		public void reconnect(Runnable opened) {
			synchronized (mLock) {
				mChannelClosed = false;
				mUpdate = this;
				// A write the module never took (a stall) is abandoned: its completion must not go to
				// a later write.
				mPending.clear();
				mOpenings.add(opened);
				check(mLib.shimmer_logandstream_recorded_update_reconnect(handle(), now()));
				carryOut();
			}
		}

		/** Writes to the data characteristic ({@code toData}), or else the control point: {@code written} runs once the module has it. */
		public void write(boolean toData, byte[] bytes, Runnable written) {
			synchronized (mLock) {
				mPending.add(written);
				check(mLib.shimmer_logandstream_recorded_update_write(handle(), toData ? 1 : 0, bytes, bytes.length, now()));
				carryOut();
			}
		}

		/** Drops the link, at the update's asking. */
		public void drop() {
			RecordedDevice.this.drop("the link was dropped for the Bluetooth module's update");
		}

		/** Closes the channel: no status reaches it afterwards. */
		public void close() {
			synchronized (mLock) {
				mChannelClosed = true;
				if (mHandle != null) {
					check(mLib.shimmer_logandstream_recorded_update_close(mHandle));
				}
			}
		}

		void opened() {
			Runnable then;
			synchronized (mLock) {
				then = mOpenings.poll();
			}
			if (then != null) {
				then.run();
			}
		}

		void written() {
			Runnable then;
			synchronized (mLock) {
				then = mPending.poll();
			}
			if (then != null) {
				then.run();
			}
		}

		void status(int status) {
			IntConsumer to;
			synchronized (mLock) {
				to = mChannelClosed ? null : mOnStatus;
			}
			if (to != null) {
				to.accept(status);
			}
		}
	}

	// --- Internals -------------------------------------------------------------------------------

	/** Carries out what the device does, in order. Called holding the lock, after each call into the core. */
	private void carryOut() {
		Pointer h = mHandle;
		IntByReference n = new IntByReference();
		for (int kind = mLib.shimmer_logandstream_recorded_next_action(h); kind != NativeLibrary.RECORDED_ACTION_NONE; kind = mLib
				.shimmer_logandstream_recorded_next_action(h)) {
			long after = mLib.shimmer_logandstream_recorded_action_after_ms(h);
			switch (kind) {
			case NativeLibrary.RECORDED_ACTION_SEND: {
				int id = mLib.shimmer_logandstream_recorded_action_id(h);
				Pointer p = mLib.shimmer_logandstream_recorded_action_bytes(h, n);
				byte[] bytes = p == null ? new byte[0] : p.getByteArray(0, n.getValue());
				if (mOpen != null) {
					mOpen.send(after, id, bytes);
				}
				break;
			}
			case NativeLibrary.RECORDED_ACTION_CANCEL:
				if (mOpen != null) {
					mOpen.cancel();
				}
				break;
			case NativeLibrary.RECORDED_ACTION_LOST: {
				String reason = text(h);
				Link link = mOpen;
				mOpen = null;
				if (link != null) {
					link.lost(reason);
				}
				break;
			}
			case NativeLibrary.RECORDED_ACTION_DROP_AFTER: {
				final String reason = text(h);
				later(after, () -> drop(reason));
				break;
			}
			case NativeLibrary.RECORDED_ACTION_UPDATE_OPENED: {
				final UpdateChannel channel = mUpdate;
				later(after, () -> {
					if (channel != null) {
						channel.opened();
					}
				});
				break;
			}
			case NativeLibrary.RECORDED_ACTION_UPDATE_WRITTEN: {
				final UpdateChannel channel = mUpdate;
				later(after, () -> {
					if (channel != null) {
						channel.written();
					}
				});
				break;
			}
			case NativeLibrary.RECORDED_ACTION_UPDATE_STATUS: {
				final UpdateChannel channel = mUpdate;
				final int status = mLib.shimmer_logandstream_recorded_action_status(h);
				later(after, () -> {
					if (channel != null) {
						channel.status(status);
					}
				});
				break;
			}
			default:
				throw new IllegalStateException("unknown recorded sensor action " + kind + " from the shimmer-logandstream library");
			}
		}
	}

	/** A LOST's or DROP_AFTER's reason. */
	private String text(Pointer h) {
		Pointer p = mLib.shimmer_logandstream_recorded_action_text(h);
		String s = p == null ? "" : p.getString(0, "UTF-8");
		return s.isEmpty() ? DROPPED : s;
	}

	/** Runs {@code task} on the device's thread after {@code afterMs}; nothing once the device is closed. */
	private void later(long afterMs, Runnable task) {
		try {
			mTimer.schedule(task, Math.max(0, afterMs), TimeUnit.MILLISECONDS);
		} catch (RejectedExecutionException closed) {
			// close() came first.
		}
	}

	private void option(int option, long value) {
		synchronized (mLock) {
			check(mLib.shimmer_logandstream_recorded_set_option(handle(), option, value));
		}
	}

	private Pointer handle() {
		if (mHandle == null) {
			throw new IllegalStateException("this RecordedDevice is closed");
		}
		return mHandle;
	}

	private static long now() {
		return LogAndStreamProtocol.monotonicNowMs();
	}

	private static void check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-logandstream library failed internally; this recorded sensor can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-logandstream library refused the call (" + code + ")");
		}
	}

	/** The writes so far, as a list of their own: later writes do not appear in it. */
	private static List<byte[]> copies(List<byte[]> writes) {
		return Collections.unmodifiableList(new ArrayList<byte[]>(writes));
	}
}
