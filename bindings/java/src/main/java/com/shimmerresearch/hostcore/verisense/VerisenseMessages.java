package com.shimmerresearch.hostcore.verisense;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.FieldRecord;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A Verisense's messages on one BLE link, from the shimmer-host-core library: the same
 * implementation every platform uses, here through its C ABI. A Verisense speaks its own protocol,
 * not LogAndStream: messages of a header byte (the command in its high nibble, the property in its
 * low), a payload length and the payload.
 * <ul>
 * <li>{@link #request} and the methods named for the requests that take something build each request
 * the host writes, as one write: as the Java driver's VerisenseProtocolByteCommunication writes it,
 * or as the firmware's protocol document gives it where the driver has none. A request the firmware
 * would refuse is refused here, with IllegalArgumentException and why.</li>
 * <li>{@link #receive} takes each notification as it arrived, and returns the messages it completed
 * and the bytes skipped before one: a message may arrive across notifications, and several in one.
 * One not finished is kept until {@link #reset()}, which the host calls as it writes each request.</li>
 * <li>{@link #parsePayload} reads a message's payload as named fields ({@link VerisensePayload}).</li>
 * </ul>
 * Which reply answers which request, and when to give up waiting, are the host's.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class VerisenseMessages implements AutoCloseable {

	/** The requests, each with its C ABI code (SHIMMER_VERISENSE_REQUEST_). */
	public enum Request {
		READ_STATUS(1),
		/** The status with the battery measured afresh. */
		READ_STATUS2(2),
		READ_PENDING_EVENTS(3),
		START_STREAMING(4),
		STOP_STREAMING(5),
		/** Takes a time: {@link VerisenseMessages#writeTime}. */
		WRITE_TIME(6, true),
		READ_TIME(7),
		READ_LOGGED_DATA(8),
		WRITE_LOGGED_DATA_ACK(9),
		WRITE_LOGGED_DATA_NACK(10),
		/** Takes a configuration: {@link VerisenseMessages#writeProductionConfig}. */
		WRITE_PRODUCTION_CONFIG(11, true),
		READ_PRODUCTION_CONFIG(12),
		READ_OPERATIONAL_CONFIG(13),
		/** Takes a configuration: {@link VerisenseMessages#writeOperationalConfig}. */
		WRITE_OPERATIONAL_CONFIG(14, true),
		WRITE_DISCONNECT_DEVICE_SIDE(15),
		READ_RWC_SCHEDULE(16),
		READ_FLASH_LOOKUP_TABLE(17),
		READ_SENSOR_EVENT_LOG(18),
		READ_RECORD_BUFFER_DETAILS(19),
		/** Takes the production configuration: {@link VerisenseMessages#readBleLinkParameters}. */
		READ_BLE_LINK_PARAMETERS(20, true),
		/** Takes the production configuration: {@link VerisenseMessages#writeBleLinkOptimisation}. */
		WRITE_BLE_LINK_OPTIMISATION(21, true),
		WRITE_ERASE_PRODUCTION_CONFIGURATION(22),
		WRITE_ERASE_OPERATIONAL_CONFIGURATION(23),
		WRITE_CLEAR_PENDING_EVENTS(24),
		/** Erases the logged data and the flash lookup table. */
		WRITE_ERASE_LOGGED_DATA(25),
		/**
		 * Turns on the application's DFU service over BLE, or over USB reboots a unit on bootloader v3 into
		 * it; a unit on v2 refuses it there ({@link VerisenseMessages#usbDfuRefused}). See {@link VerisenseDfu}.
		 */
		WRITE_DFU_MODE(26);

		final int code;
		final boolean takesSomething;

		Request(int code) {
			this(code, false);
		}

		Request(int code, boolean takesSomething) {
			this.code = code;
			this.takesSomething = takesSomething;
		}
	}

	/** What a notification completed: a message, or bytes skipped. */
	public static final class Received {
		/** The message's header byte; -1 for bytes skipped. */
		public final int header;
		/** The message's payload, possibly empty; null for bytes skipped. */
		public final byte[] payload;
		/**
		 * How many bytes were skipped: bytes no message the device sends can start with, or that
		 * started a stream message whose CRC failed. 0 for a message.
		 */
		public final int dropped;

		Received(int header, byte[] payload, int dropped) {
			this.header = header;
			this.payload = payload;
			this.dropped = dropped;
		}

		public boolean isMessage() {
			return payload != null;
		}

		@Override
		public String toString() {
			return isMessage() ? String.format("message 0x%02X, %d bytes", header, payload.length)
					: "dropped " + dropped;
		}
	}

	private static final byte[] NONE = new byte[0];

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mMessages;

	public VerisenseMessages() {
		mMessages = mLib.shimmer_host_core_verisense_new();
	}

	/**
	 * A request that takes nothing.
	 *
	 * @throws IllegalArgumentException for one that takes something: use the method named for it
	 */
	public byte[] request(Request request) {
		if (request.takesSomething) {
			throw new IllegalArgumentException(request + " takes something: use the method named for it");
		}
		return build(request, 0, NONE);
	}

	/**
	 * Sets the device's clock to {@code timeMs}, milliseconds since 1970 on the clock the host means it
	 * to keep (the Java driver writes the PC's System.currentTimeMillis()).
	 *
	 * @throws IllegalArgumentException for a time before 1970
	 */
	public byte[] writeTime(long timeMs) {
		return build(Request.WRITE_TIME, timeMs, NONE);
	}

	/**
	 * A production configuration to write, all 56 bytes, from its fields (C ABI 53), for
	 * {@link VerisenseSession#writeProductionConfig} or {@link #writeProductionConfig}: its ID's 12 hex
	 * digits, its board's hardware version, and a firmware version, though the device reports its own
	 * whatever is written. The passkey ID (2 characters), the passkey (6 digits) and the advertising
	 * name's prefix (up to 32 characters) are not set where null or empty; with no prefix the device
	 * uses the firmware's own. {@code dfuEnabled} is whether its DFU service over BLE is on when it
	 * starts.
	 *
	 * @throws IllegalArgumentException with why, for an ID or a text that does not fit its field; and for
	 *                                  a version outside 0 to 255, or an internal one outside 0 to 65535
	 */
	public byte[] buildProductionConfig(String verisenseId, int hardwareMajor, int hardwareMinor, int hardwareInternal,
			int firmwareMajor, int firmwareMinor, int firmwareInternal, String passkeyId, String passkey,
			String advertisingNamePrefix, boolean dfuEnabled) {
		Pointer m = messages();
		check(mLib.shimmer_host_core_verisense_build_production_config(m, verisenseId, hardwareMajor, hardwareMinor,
				hardwareInternal, firmwareMajor, firmwareMinor, firmwareInternal, passkeyId, passkey,
				advertisingNamePrefix, dfuEnabled ? 1 : 0));
		return requestBytes(m);
	}

	/**
	 * A production configuration with no passkey ID, passkey or advertising name prefix, its DFU service
	 * on when it starts: as {@link #buildProductionConfig(String, int, int, int, int, int, int, String, String, String, boolean)}.
	 */
	public byte[] buildProductionConfig(String verisenseId, int hardwareMajor, int hardwareMinor, int hardwareInternal,
			int firmwareMajor, int firmwareMinor, int firmwareInternal) {
		return buildProductionConfig(verisenseId, hardwareMajor, hardwareMinor, hardwareInternal, firmwareMajor,
				firmwareMinor, firmwareInternal, null, null, null, true);
	}

	/**
	 * Writes a production configuration.
	 *
	 * @throws IllegalArgumentException outside 11 to 56 bytes, which the firmware refuses
	 */
	public byte[] writeProductionConfig(byte[] config) {
		return build(Request.WRITE_PRODUCTION_CONFIG, 0, config);
	}

	/**
	 * Writes an operational configuration ({@link VerisenseOperationalConfig#getBytes()}).
	 *
	 * @throws IllegalArgumentException under 50 bytes, which the firmware refuses
	 */
	public byte[] writeOperationalConfig(byte[] config) {
		return build(Request.WRITE_OPERATIONAL_CONFIG, 0, config);
	}

	/**
	 * Reads the BLE link's parameters, from firmware v1.04.023 on: {@code productionConfig} is the
	 * production configuration the device sent, whose firmware decides; null where it has not been
	 * read.
	 *
	 * @throws IllegalArgumentException before firmware v1.04.023, or where it is not known
	 */
	public byte[] readBleLinkParameters(byte[] productionConfig) {
		return build(Request.READ_BLE_LINK_PARAMETERS, 0, productionConfig == null ? NONE : productionConfig);
	}

	/**
	 * Asks the device to speed the BLE link up, as {@link #readBleLinkParameters}.
	 *
	 * @throws IllegalArgumentException as {@link #readBleLinkParameters}
	 */
	public byte[] writeBleLinkOptimisation(byte[] productionConfig) {
		return build(Request.WRITE_BLE_LINK_OPTIMISATION, 0, productionConfig == null ? NONE : productionConfig);
	}

	/** One notification, as it arrived: the messages it completed, and the bytes skipped, in order. */
	public List<Received> receive(byte[] notification) {
		Pointer m = messages();
		check(mLib.shimmer_host_core_verisense_receive(m, notification, notification.length));
		List<Received> received = new ArrayList<Received>();
		for (int kind = mLib.shimmer_host_core_verisense_next_received(m); kind != NativeLibrary.VERISENSE_RECEIVED_NONE; kind = mLib
				.shimmer_host_core_verisense_next_received(m)) {
			if (kind == NativeLibrary.VERISENSE_RECEIVED_MESSAGE) {
				IntByReference len = new IntByReference();
				Pointer payload = mLib.shimmer_host_core_verisense_received_payload(m, len);
				received.add(new Received(mLib.shimmer_host_core_verisense_received_header(m),
						len.getValue() == 0 ? new byte[0] : payload.getByteArray(0, len.getValue()), 0));
			} else {
				received.add(new Received(-1, null, mLib.shimmer_host_core_verisense_received_dropped(m)));
			}
		}
		return Collections.unmodifiableList(received);
	}

	/**
	 * Drops the bytes of a message not yet finished: call it as each request is written, so that a
	 * reply no longer awaited cannot take the next reply's bytes.
	 */
	public void reset() {
		check(mLib.shimmer_host_core_verisense_reset(messages()));
	}

	/**
	 * Reads a payload as named fields.
	 *
	 * @throws IllegalArgumentException with why, for a payload shorter than the firmware ever sends,
	 *                                  or of a shape it never sends
	 */
	public VerisensePayload parsePayload(VerisensePayload.Kind kind, byte[] payload) {
		Pointer m = messages();
		check(mLib.shimmer_host_core_verisense_parse_payload(m, kind.code, payload, payload.length));
		int records = mLib.shimmer_host_core_verisense_payload_record_count(m);
		List<FieldRecord> all = new ArrayList<FieldRecord>(records);
		for (int r = 0; r < records; r++) {
			LinkedHashMap<String, Object> fields = new LinkedHashMap<String, Object>();
			int n = mLib.shimmer_host_core_verisense_payload_field_count(m, r);
			for (int i = 0; i < n; i++) {
				String key = text(mLib.shimmer_host_core_verisense_payload_field_key(m, r, i));
				String text = text(mLib.shimmer_host_core_verisense_payload_field_text(m, r, i));
				fields.put(key, text != null ? text : (Object) mLib.shimmer_host_core_verisense_payload_field_number(m, r, i));
			}
			all.add(new FieldRecord(fields));
		}
		return new VerisensePayload(kind, all.get(0), all.subList(1, all.size()));
	}

	/**
	 * Whether a data response's payload passes its CRC: the host answers it with
	 * {@link Request#WRITE_LOGGED_DATA_ACK}, or {@link Request#WRITE_LOGGED_DATA_NACK} when it fails.
	 */
	public static boolean crcCheck(byte[] payload) {
		return NativeLibrary.Holder.LIB.shimmer_host_core_verisense_crc_check(payload, payload.length) == 1;
	}

	/**
	 * Whether this reply to {@link Request#WRITE_DFU_MODE} over USB (its {@link Received#header}) says
	 * the unit cannot take its update there: a NACK of DFU_MODE, as a unit on bootloader v2 sends. Its
	 * update goes over BLE.
	 */
	public static boolean usbDfuRefused(int header) {
		int code = NativeLibrary.Holder.LIB.shimmer_host_core_verisense_usb_dfu_refused(header);
		if (code < 0) {
			throw new IllegalArgumentException("a header of " + header + " is not a byte");
		}
		return code == 1;
	}

	/** Frees the core's messages. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mMessages != null) {
			mLib.shimmer_host_core_verisense_free(mMessages);
			mMessages = null;
		}
	}

	// --- Internals ---------------------------------------------------------------------------------

	private byte[] build(Request request, long timeMs, byte[] data) {
		Pointer m = messages();
		check(mLib.shimmer_host_core_verisense_request(m, request.code, timeMs, data, data.length));
		return requestBytes(m);
	}

	private byte[] requestBytes(Pointer m) {
		IntByReference len = new IntByReference();
		return mLib.shimmer_host_core_verisense_request_bytes(m, len).getByteArray(0, len.getValue());
	}

	private Pointer messages() {
		if (mMessages == null) {
			throw new IllegalStateException("these VerisenseMessages are closed");
		}
		return mMessages;
	}

	/** A call's outcome: a refusal throws with the core's reason, read at once. */
	private void check(int code) {
		if (code == NativeLibrary.ERROR_REFUSED) {
			throw new IllegalArgumentException(text(mLib.shimmer_host_core_verisense_refusal(messages())));
		}
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-host-core library failed internally; these VerisenseMessages can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
