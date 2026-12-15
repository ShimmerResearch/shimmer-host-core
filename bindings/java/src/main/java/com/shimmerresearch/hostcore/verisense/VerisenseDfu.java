package com.shimmerresearch.hostcore.verisense;

import java.util.ArrayList;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * One attempt at a Verisense's firmware update, or the buttonless entry into its bootloader, as the
 * shimmer-host-core library runs it through its C ABI: Nordic's Secure DFU against the Verisense
 * bootloader, over its USB port ({@link #serial}) or its BLE service ({@link #ble}), and the
 * buttonless request over BLE ({@link #buttonless}). Fed what the link reports, it returns the steps
 * the link is to take (bindings/HOST.md), as {@link com.shimmerresearch.hostcore.if820.If820Update} does; no I/O and no timers of its
 * own: the host calls {@link #tick} at {@link #getNextDeadline()}.
 * <p>
 * Only an application-only package is sent: one whose init packet carries a SoftDevice or a
 * bootloader finishes at its {@link #start}, nothing sent, as the firmware's rule against bricking
 * units says. The way in over USB is {@link VerisenseMessages.Request#WRITE_DFU_MODE} on the
 * application's port; a unit on bootloader v2 refuses it ({@link VerisenseMessages#usbDfuRefused}) and
 * is updated over BLE. Whether to make another attempt is {@link VerisenseDfuAttempts}'s.
 * <p>
 * Not thread-safe: one thread at a time; {@link #close()} it when done.
 */
public final class VerisenseDfu implements AutoCloseable {

	/** The gap a BLE host leaves between an object's packet writes by default, in ms. */
	public static final int BLE_PACKET_GAP_MS = 10;

	/** Where a write goes, in the order of the C ABI's codes. */
	public enum Channel {
		/** The bootloader's USB port. */
		SERIAL,
		/** The control point, with response. */
		CONTROL_POINT,
		/** The packet characteristic, without response. */
		PACKET,
		/** The application's buttonless DFU characteristic, with response. */
		BUTTONLESS
	}

	/** What a {@link Step.Kind#PROGRESS} counts, in the order of the C ABI's codes. */
	public enum Object_ {
		INIT, FIRMWARE
	}

	/** How an attempt ended. One not complete is a result, not a failure: its message says why. */
	public static final class Outcome {
		/** The bootloader executed the image's last object, or the unit is rebooting into its bootloader. */
		public final boolean complete;
		/** The host stopped it. */
		public final boolean cancelled;
		/** Worth another attempt: the link's trouble, not the bootloader's refusal or a package it cannot take. */
		public final boolean transient_;
		/** The bootloader's result code when it refused a request; -1 for none. */
		public final int result;
		/** Its extended error, when the result was 0x0B; -1 for none. */
		public final int extendedError;
		/** The image's bytes the bootloader has executed. */
		public final int firmwareBytes;
		public final String message;

		Outcome(double[] v, String message) {
			complete = v[0] == 1;
			cancelled = v[1] == 1;
			transient_ = v[2] == 1;
			result = (int) v[3];
			extendedError = (int) v[4];
			firmwareBytes = (int) v[5];
			this.message = message;
		}
	}

	/** What the link is to do, or to say: {@link #kind} and what it carries. */
	public static final class Step {
		public enum Kind {
			/** Make the write, then {@link VerisenseDfu#written}: {@link #id}, {@link #channel}, {@link #bytes}. */
			WRITE,
			/** {@link #sent} of {@link #total} bytes of {@link #object}. */
			PROGRESS,
			/** {@link #text}, for the person watching. */
			STATUS,
			/** {@link #text}: protocol detail, not for the person watching. */
			LOG,
			/** {@link #outcome}. */
			FINISHED
		}

		public final Kind kind;
		public final int id;
		public final Channel channel;
		public final byte[] bytes;
		public final Object_ object;
		public final int sent;
		public final int total;
		public final String text;
		public final Outcome outcome;

		Step(Kind kind, int id, Channel channel, byte[] bytes, Object_ object, int sent, int total, String text,
				Outcome outcome) {
			this.kind = kind;
			this.id = id;
			this.channel = channel;
			this.bytes = bytes;
			this.object = object;
			this.sent = sent;
			this.total = total;
			this.text = text;
			this.outcome = outcome;
		}
	}

	private static final int SERIAL = 0;
	private static final int BLE = 1;

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mDfu;

	private VerisenseDfu(Pointer dfu) {
		if (dfu == null) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the update's settings");
		}
		mDfu = dfu;
	}

	/**
	 * An attempt over the v3 bootloader's USB port, with a package's init packet and image. {@code pingId}
	 * is the PING's id, a byte; {@code objectAttempts} how often an object is sent before its CRC's
	 * failing ends the attempt, and {@code requestTimeoutMs} how long a request may go unanswered, 0 for
	 * each taking the library's (3, and 15000 ms).
	 */
	public static VerisenseDfu serial(byte[] init, byte[] image, int pingId, int objectAttempts, int requestTimeoutMs) {
		return create(SERIAL, 0, 0, init, image, pingId, objectAttempts, requestTimeoutMs);
	}

	/**
	 * An attempt over the bootloader's BLE service: {@code writeSize} bytes a packet write (the ATT MTU
	 * less 3), {@code packetGapMs} apart ({@link #BLE_PACKET_GAP_MS}); the rest as {@link #serial}.
	 */
	public static VerisenseDfu ble(int writeSize, int packetGapMs, byte[] init, byte[] image, int pingId,
			int objectAttempts, int requestTimeoutMs) {
		return create(BLE, writeSize, packetGapMs, init, image, pingId, objectAttempts, requestTimeoutMs);
	}

	/**
	 * The buttonless entry into the bootloader over BLE: started once the buttonless characteristic is
	 * found and its indications are on, fed its indications and its write's reports. {@link #cancel}
	 * does nothing.
	 */
	public static VerisenseDfu buttonless() {
		return new VerisenseDfu(NativeLibrary.Holder.LIB.shimmer_host_core_verisense_dfu_new_buttonless());
	}

	private static VerisenseDfu create(int transport, int writeSize, int packetGapMs, byte[] init, byte[] image,
			int pingId, int objectAttempts, int requestTimeoutMs) {
		if (writeSize < 0 || packetGapMs < 0 || pingId < 0 || pingId > 255 || objectAttempts < 0 || requestTimeoutMs < 0) {
			throw new IllegalArgumentException("a size, gap, attempt count or timeout below 0, or a PING id past a byte");
		}
		return new VerisenseDfu(NativeLibrary.Holder.LIB.shimmer_host_core_verisense_dfu_new(transport, writeSize,
				packetGapMs, init, init.length, image, image.length, pingId, objectAttempts, requestTimeoutMs));
	}

	/** The link is open: the attempt starts. A package that is not application-only finishes here. */
	public List<Step> start(long monotonicMs) {
		return steps(mLib.shimmer_host_core_verisense_dfu_start(dfu(), monotonicMs));
	}

	/** Bytes from the link: over USB the port's, in any pieces; over BLE one notification or indication. */
	public List<Step> received(byte[] data, long monotonicMs) {
		return steps(mLib.shimmer_host_core_verisense_dfu_received(dfu(), data, data.length, monotonicMs));
	}

	/** The write {@code id} was made, or failed. */
	public List<Step> written(int id, boolean ok, long monotonicMs) {
		return steps(mLib.shimmer_host_core_verisense_dfu_written(dfu(), id, ok ? 1 : 0, monotonicMs));
	}

	/** The link went, not at the update's asking. */
	public List<Step> linkLost(long monotonicMs) {
		return steps(mLib.shimmer_host_core_verisense_dfu_link_lost(dfu(), monotonicMs));
	}

	/** Stops the attempt; the bootloader keeps what it has executed. */
	public List<Step> cancel(long monotonicMs) {
		return steps(mLib.shimmer_host_core_verisense_dfu_cancel(dfu(), monotonicMs));
	}

	/** The deadline has come. */
	public List<Step> tick(long monotonicMs) {
		return steps(mLib.shimmer_host_core_verisense_dfu_tick(dfu(), monotonicMs));
	}

	/** When to {@link #tick}, on the monotonic clock; -1 for no deadline. */
	public long getNextDeadline() {
		return mLib.shimmer_host_core_verisense_dfu_next_deadline(dfu());
	}

	/**
	 * The most bytes in one write of an object's data: over BLE the transport's; over USB, once the
	 * bootloader has given its MTU, what a WRITE frame of it holds. 0 before, and for the buttonless entry.
	 */
	public int getWriteSize() {
		return mLib.shimmer_host_core_verisense_dfu_write_size(dfu());
	}

	@Override
	public void close() {
		if (mDfu != null) {
			mLib.shimmer_host_core_verisense_dfu_free(mDfu);
			mDfu = null;
		}
	}

	private Pointer dfu() {
		if (mDfu == null) {
			throw new IllegalStateException("this VerisenseDfu is closed");
		}
		return mDfu;
	}

	private List<Step> steps(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this VerisenseDfu can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
		Pointer d = dfu();
		IntByReference n = new IntByReference();
		List<Step> steps = new ArrayList<Step>();
		for (int kind = mLib.shimmer_host_core_verisense_dfu_next_step(d); kind != 0; kind = mLib.shimmer_host_core_verisense_dfu_next_step(d)) {
			Pointer values = mLib.shimmer_host_core_verisense_dfu_step_values(d, n);
			double[] v = values == null ? new double[0] : values.getDoubleArray(0, n.getValue());
			Pointer textPointer = mLib.shimmer_host_core_verisense_dfu_step_text(d);
			String text = textPointer == null ? "" : textPointer.getString(0, "UTF-8");
			switch (kind) {
			case 1: {
				Pointer bytes = mLib.shimmer_host_core_verisense_dfu_step_bytes(d, n);
				byte[] data = bytes == null ? new byte[0] : bytes.getByteArray(0, n.getValue());
				steps.add(new Step(Step.Kind.WRITE, (int) v[0], Channel.values()[(int) v[1]], data, null, 0, 0, null, null));
				break;
			}
			case 2:
				steps.add(new Step(Step.Kind.PROGRESS, 0, null, null, Object_.values()[(int) v[0]], (int) v[1], (int) v[2], null, null));
				break;
			case 3:
				steps.add(new Step(Step.Kind.STATUS, 0, null, null, null, 0, 0, text, null));
				break;
			case 4:
				steps.add(new Step(Step.Kind.LOG, 0, null, null, null, 0, 0, text, null));
				break;
			case 5:
				steps.add(new Step(Step.Kind.FINISHED, 0, null, null, null, 0, 0, null, new Outcome(v, text)));
				break;
			default:
				throw new IllegalStateException("unknown DFU step " + kind + " from the shimmer-host-core library");
			}
		}
		return steps;
	}
}
