package com.shimmerresearch.hostcore.if820;

import java.util.ArrayList;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * One update of a Shimmer3R's Bluetooth module (an IF820) with an image, as the shimmer-host-core
 * library runs it through its C ABI: fed what the link's update channel reports, it returns the steps
 * the link is to take (bindings/HOST.md). No I/O and no timers of its own: the host calls
 * {@link #tick} at {@link #getNextDeadline()}. This binding has no BLE link yet to run one over.
 * <p>
 * Not thread-safe: one thread at a time; {@link #close()} it when done.
 */
public final class If820Update implements AutoCloseable {

	/** How a module update ended. One not complete is a result, not a failure: its message says why. */
	public static final class Result {
		/** The module took the image (a good VERIFY) and is restarting on it. */
		public final boolean complete;
		/** The host stopped it before VERIFY; the module keeps its firmware. */
		public final boolean cancelled;
		/** Running it again could work: the link's or the stack's trouble, not the module's refusal. */
		public final boolean transient_;
		/** The module's status byte when it refused; -1 for none. */
		public final int status;
		public final String message;
		public final int bytes;
		public final long crc32;
		/** The write size it ended at. */
		public final int chunk;
		/** "plain" or "secure", the service the link found; null if none was. */
		public final String service;
		public final long durationMs;

		Result(double[] v, String message) {
			complete = v[0] == 1;
			cancelled = v[1] == 1;
			transient_ = v[2] == 1;
			status = (int) v[3];
			this.message = message;
			bytes = (int) v[4];
			crc32 = (long) v[5];
			chunk = (int) v[6];
			service = v[7] < 0 ? null : v[7] == 1 ? "secure" : "plain";
			durationMs = (long) v[8];
		}
	}

	/** What the link is to do: {@link #kind} and what it carries. */
	public static final class Step {
		public enum Kind {
			/** Find the update service, its two characteristics, and subscribe: {@link #attempt}. */
			OPEN,
			/** Connect to the same device again, then as OPEN: {@link #attempt}. */
			RECONNECT,
			DROP,
			/** Write with response: {@link #id}, {@link #toData}, {@link #bytes}. */
			WRITE,
			/** {@link #sent} of {@link #total}. */
			PROGRESS,
			/** {@link #text}. */
			STATUS,
			/** {@link #result}. */
			FINISHED
		}

		public final Kind kind;
		public final int attempt;
		public final int id;
		public final boolean toData;
		public final byte[] bytes;
		public final int sent;
		public final int total;
		public final String text;
		public final Result result;

		Step(Kind kind, int attempt, int id, boolean toData, byte[] bytes, int sent, int total, String text, Result result) {
			this.kind = kind;
			this.attempt = attempt;
			this.id = id;
			this.toData = toData;
			this.bytes = bytes;
			this.sent = sent;
			this.total = total;
			this.text = text;
			this.result = result;
		}
	}

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mUpdate;

	/**
	 * An update with {@code image}, starting at {@code firstChunk} bytes a write (512 if 0; 20 at the
	 * least). An empty image makes an update whose {@link #start} finishes it, saying so.
	 */
	public If820Update(byte[] image, int firstChunk) {
		if (firstChunk < 0) {
			throw new IllegalArgumentException("a chunk size of " + firstChunk + " bytes is not a whole positive number");
		}
		mUpdate = mLib.shimmer_host_core_if820_update_new(image, image.length, firstChunk);
	}

	/** Opens the service. */
	public List<Step> start(long monotonicMs) {
		return steps(mLib.shimmer_host_core_if820_update_start(update(), monotonicMs));
	}

	/** The channel is open for this attempt, on this service ({@code secure} for the signed images' one). */
	public List<Step> opened(int attempt, boolean secure, long monotonicMs) {
		return steps(mLib.shimmer_host_core_if820_update_opened(update(), attempt, secure ? 1 : 0, monotonicMs));
	}

	/** This attempt could not open the channel: {@code transient_} for the link's trouble, not for a device with no update service. */
	public List<Step> openFailed(int attempt, String why, boolean transient_, long monotonicMs) {
		return steps(mLib.shimmer_host_core_if820_update_open_failed(update(), attempt, why, transient_ ? 1 : 0, monotonicMs));
	}

	/** The write {@code id} ended: taken, or failed. */
	public List<Step> written(int id, boolean ok, long monotonicMs) {
		return steps(mLib.shimmer_host_core_if820_update_written(update(), id, ok ? 1 : 0, monotonicMs));
	}

	/** A status the control point notified. */
	public List<Step> status(int status, long monotonicMs) {
		return steps(mLib.shimmer_host_core_if820_update_status(update(), status, monotonicMs));
	}

	/** The link went, not at the update's asking. */
	public List<Step> linkLost(long monotonicMs) {
		return steps(mLib.shimmer_host_core_if820_update_link_lost(update(), monotonicMs));
	}

	/** Stops it before VERIFY (ABORT; the module keeps its firmware); after VERIFY it runs to its end. */
	public List<Step> cancel(long monotonicMs) {
		return steps(mLib.shimmer_host_core_if820_update_cancel(update(), monotonicMs));
	}

	/** The deadline has come. */
	public List<Step> tick(long monotonicMs) {
		return steps(mLib.shimmer_host_core_if820_update_tick(update(), monotonicMs));
	}

	/** When to {@link #tick}, on the monotonic clock; -1 for no deadline. */
	public long getNextDeadline() {
		return mLib.shimmer_host_core_if820_update_next_deadline(update());
	}

	/**
	 * Whether an image of version {@code latest} is an update for the module whose banner this is
	 * ({@code readBluetoothModuleVersion}'s text): only for an IF820 on an older version.
	 */
	public static boolean updateAvailable(String banner, String latest) {
		return NativeLibrary.Holder.LIB.shimmer_host_core_if820_update_available(banner, latest) == 1;
	}

	/**
	 * Whether an image is an update for the module whose banner this is (C ABI 48). The image is
	 * EZ-Serial {@code version}; {@code build} is its test build's name, null for a public release;
	 * {@code replaces} are the builds of its own version it replaces, "release" for the public one.
	 * An older version is always offered it and a newer one never. The same version is offered it
	 * only when the build the module runs is listed and is not the image's own: Infineon's test
	 * builds all report the same version, and their names can't be put in order.
	 */
	public static boolean updateOffered(String banner, String version, String build, String... replaces) {
		if (banner == null || version == null) {
			return false;
		}
		String list = replaces == null ? null : String.join(",", replaces);
		return NativeLibrary.Holder.LIB.shimmer_host_core_if820_update_offered(banner, version, build, list) == 1;
	}

	/**
	 * Whether the module whose banner this is now runs the image of {@code version} and
	 * {@code build} (null for a public release) (C ABI 48): what a host checks once an update has
	 * run. A newer version counts; the same version only with the same build.
	 */
	public static boolean updateInstalled(String banner, String version, String build) {
		if (banner == null || version == null) {
			return false;
		}
		return NativeLibrary.Holder.LIB.shimmer_host_core_if820_update_installed(banner, version, build) == 1;
	}

	/**
	 * The CRC-32 (IEEE) of {@code data}: the one the update's VERIFY carries (C ABI 47), as an
	 * unsigned 32-bit value. A host checks a downloaded image against the CRC its source gives before
	 * it sends it.
	 */
	public static long crc32(byte[] data) {
		if (data == null) {
			throw new IllegalArgumentException("no data");
		}
		return NativeLibrary.Holder.LIB.shimmer_host_core_if820_crc32(data, data.length) & 0xFFFFFFFFL;
	}

	@Override
	public void close() {
		if (mUpdate != null) {
			mLib.shimmer_host_core_if820_update_free(mUpdate);
			mUpdate = null;
		}
	}

	private Pointer update() {
		if (mUpdate == null) {
			throw new IllegalStateException("this If820Update is closed");
		}
		return mUpdate;
	}

	private List<Step> steps(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException("the shimmer-host-core library failed internally; this If820Update can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
		Pointer u = update();
		IntByReference n = new IntByReference();
		List<Step> steps = new ArrayList<Step>();
		for (int kind = mLib.shimmer_host_core_if820_update_next_step(u); kind != 0; kind = mLib.shimmer_host_core_if820_update_next_step(u)) {
			Pointer values = mLib.shimmer_host_core_if820_update_step_values(u, n);
			double[] v = values == null ? new double[0] : values.getDoubleArray(0, n.getValue());
			Pointer textPointer = mLib.shimmer_host_core_if820_update_step_text(u);
			String text = textPointer == null ? "" : textPointer.getString(0, "UTF-8");
			switch (kind) {
			case 1:
				steps.add(new Step(Step.Kind.OPEN, (int) v[0], 0, false, null, 0, 0, null, null));
				break;
			case 2:
				steps.add(new Step(Step.Kind.RECONNECT, (int) v[0], 0, false, null, 0, 0, null, null));
				break;
			case 3:
				steps.add(new Step(Step.Kind.DROP, 0, 0, false, null, 0, 0, null, null));
				break;
			case 4: {
				Pointer bytes = mLib.shimmer_host_core_if820_update_step_bytes(u, n);
				byte[] data = bytes == null ? new byte[0] : bytes.getByteArray(0, n.getValue());
				steps.add(new Step(Step.Kind.WRITE, 0, (int) v[0], v[1] == 1, data, 0, 0, null, null));
				break;
			}
			case 5:
				steps.add(new Step(Step.Kind.PROGRESS, 0, 0, false, null, (int) v[0], (int) v[1], null, null));
				break;
			case 6:
				steps.add(new Step(Step.Kind.STATUS, 0, 0, false, null, 0, 0, text, null));
				break;
			case 7:
				steps.add(new Step(Step.Kind.FINISHED, 0, 0, false, null, 0, 0, null, new Result(v, text)));
				break;
			default:
				throw new IllegalStateException("unknown update step " + kind + " from the shimmer-host-core library");
			}
		}
		return steps;
	}
}
