package com.shimmerresearch.hostcore.verisense;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.FactoryTestReport;
import com.shimmerresearch.hostcore.FieldRecord;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A Verisense on one link, run by the shimmer-host-core library through its C ABI: its bootstrap
 * (the production configuration read, then the operational one), streaming, the operational
 * configuration's write (with the firmware's comms interlock and the Bluetooth-off guard applied to
 * its bytes) and the logged data's transfer. No I/O and no clock, as {@link com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol}:
 * each call takes the monotonic time and returns the writes to make, in order, and the events; the
 * host calls {@link #tick} at {@link #getNextDeadline()}. Its states are the protocol's
 * ({@link State}: CONNECTING is the bootstrap, TRANSFERRING the transfer).
 * Whether to try a connection again is {@link VerisenseConnectRetry}'s.
 * <p>
 * From READY, beside streaming and the transfer, the host asks for one operation at a time (C ABI
 * 23): {@link #readCalibration}, {@link #writeCalibration}, {@link #max86xxxLedTest},
 * {@link #debugCommand} and {@link #runFactoryTestReport}. Each ends with one
 * {@link Event.Kind#OPERATION_RESULT}, the state left as it was; its other events come before it,
 * after the session's own events of the same call. Another while one runs, or one out of READY,
 * fails the session, as any call out of place does.
 * <p>
 * From READY too, {@link #query} asks the device for what it answers at once (C ABI 51): its status,
 * its clock, its BLE link's parameters; {@link #setTime} sets its clock. Each ends with one
 * {@link Event.Kind#QUERY_RESULT}, and is one at a time with the operations.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class VerisenseSession implements AutoCloseable {

	/** The most bank indexes a payload CRC check's reply holds, the firmware's limit (C ABI 23). */
	public static final int PAYLOAD_CRC_CHECK_MOST = 4;
	/** The factory test report's quiet period, in ms, unless the host has another (C ABI 23). */
	public static final long REPORT_QUIET_MS = 120000;
	/** The shortest quiet period the factory test report takes, in ms (C ABI 23). */
	public static final long REPORT_QUIET_MIN_MS = 1000;

	/** A write to make: with response (a stream's stop, acknowledged at the ATT layer), or without. */
	public static final class Write {
		public final byte[] bytes;
		public final boolean withResponse;

		Write(byte[] bytes, boolean withResponse) {
			this.bytes = bytes;
			this.withResponse = withResponse;
		}
	}

	/** What a request was, for its {@link Event.Kind#RESULT}, in the order of the C ABI's codes. */
	public enum Request {
		START_STREAMING, STOP_STREAMING, WRITE_OPERATIONAL_CONFIG
	}

	/** Why the session failed, an {@link Event.Kind#ERROR}'s, in the order of the C ABI's codes. */
	public enum Cause {
		/** A reply did not come in its time. */
		TIMEOUT,
		LINK_LOST,
		/** A reply of another property than the request's. */
		UNEXPECTED_REPLY,
		/** An answer the session cannot go on from, or a call out of place. */
		REFUSED
	}

	/**
	 * The debug commands {@link #debugCommand} sends (C ABI 23), each with its code, the firmware's
	 * own debug mode (SHIMMER_VERISENSE_DEBUG_), and its name in the library.
	 */
	public enum DebugCommand {
		/** Refused by the firmware, whose handler is disabled: there for completeness. */
		ERASE_FLASH_LOOKUP_TABLE(0x02, "erase_flash_lookup_table"),
		/**
		 * Refused by the firmware: the erase it runs is
		 * {@link VerisenseMessages.Request#WRITE_ERASE_LOGGED_DATA}.
		 */
		ERASE_LONG_TERM_FLASH(0x04, "erase_long_term_flash"),
		/** Refused by the firmware, which has no handler for it. */
		ERASE_SHORT_TERM_FLASH_1(0x05, "erase_short_term_flash_1"),
		/** Refused by the firmware, which has no handler for it. */
		ERASE_SHORT_TERM_FLASH_2(0x06, "erase_short_term_flash_2"),
		/**
		 * Erases all the logged data, and is answered with the test lookup table
		 * ({@link Event.Kind#DEBUG_REPLY}); only firmware built with the table runs it.
		 */
		LOAD_TEST_LOOKUP_TABLE(0x0C, "load_test_lookup_table"),
		/** The status LED at arg0 (0 to 255) lit, the others off; 0xFF all off. */
		LED_TEST(0x0D, "led_test"),
		/**
		 * Answered with the bank indexes whose payload fails its CRC: a {@link Event.Kind#DEBUG_REPLY},
		 * then a {@link Event.Kind#PAYLOAD_CRC_ERRORS}.
		 */
		CHECK_PAYLOAD_CRC_ERRORS(0x0F, "check_payload_crc_errors"),
		/** Run once the link closes. */
		POWER_PROFILER(0x11, "power_profiler"),
		/** Complete on its ACK; the device resets when the link next closes. */
		SYSTEM_RESET(0x13, "system_reset"),
		/** arg0 loops of its stages (0 to 65535), each arg1 ms long (0 to 65535). */
		IC_POWER_CONSUMPTION_TEST(0x14, "ic_power_consumption_test"),
		/** Every BLE bond deleted: every bonded host must pair again. */
		DELETE_ALL_BONDS(0x15, "delete_all_bonds");

		/** The firmware's debug mode, which the request carries after its header and length. */
		public final int code;
		/** Its name in the library, the same in every binding ("led_test"). */
		public final String libraryName;

		DebugCommand(int code, String libraryName) {
			this.code = code;
			this.libraryName = libraryName;
		}

		/** The command of a code; null for a code that is not one the session sends. */
		public static DebugCommand of(int code) {
			for (DebugCommand c : values()) {
				if (c.code == code) {
					return c;
				}
			}
			return null;
		}
	}

	/** An operation, for its {@link Event.Kind#OPERATION_RESULT}, in the order of the C ABI's codes (C ABI 23). */
	public enum Operation {
		READ_CALIBRATION("read_calibration"),
		WRITE_CALIBRATION("write_calibration"),
		START_PPG_LED_TEST("start_ppg_led_test"),
		STOP_PPG_LED_TEST("stop_ppg_led_test"),
		/** A debug command: the result's {@link Event#debugCommand} says which. */
		DEBUG_COMMAND("debug_command"),
		FACTORY_TEST_REPORT("factory_test_report");

		/** Its name in the library, the same in every binding. */
		public final String libraryName;

		Operation(String libraryName) {
			this.libraryName = libraryName;
		}
	}

	/**
	 * What {@link #query} asks the device for, and its {@link Event.Kind#QUERY_RESULT} names, in the
	 * order of the C ABI's codes (C ABI 51). Each one's reply is read with
	 * {@link VerisenseMessages#parsePayload}, as the kind named here.
	 */
	public enum Query {
		/**
		 * The device's status ({@link VerisensePayload.Kind#STATUS}): its battery as the device measured
		 * it once this connection, the same on every later read, its storage and its state.
		 */
		STATUS("status"),
		/**
		 * The same status, the battery measured afresh: what a host that shows the battery while
		 * connected asks for.
		 */
		STATUS2("status2"),
		/** The device's clock ({@link VerisensePayload.Kind#TIME}). */
		TIME("time"),
		/** The clock set, by {@link VerisenseSession#setTime}: ACKed, with no payload. */
		SET_TIME("set_time"),
		/**
		 * The BLE link's ATT MTU, data length, connection interval and PHYs
		 * ({@link VerisensePayload.Kind#BLE_LINK_PARAMETERS}). Not sent before firmware v1.04.023, nor
		 * where the firmware is not known; over USB the device refuses it.
		 */
		BLE_LINK_PARAMETERS("ble_link_parameters"),
		/**
		 * Asks the device to speed the BLE link up: answered with the parameters as they still are and
		 * what was asked for, so read them again for what the link then has. Sent as
		 * {@link #BLE_LINK_PARAMETERS} is.
		 */
		BLE_LINK_OPTIMISATION("ble_link_optimisation");

		/** Its name in the library, the same in every binding. */
		public final String libraryName;

		Query(String libraryName) {
			this.libraryName = libraryName;
		}
	}

	/**
	 * Why the PPG LED test did not pass, a {@link Event.Kind#PPG_LED_TEST_FAILED}'s, in the order of
	 * the C ABI's codes (C ABI 23). The firmware NACKs the test alike when the MAX86xxx does not answer,
	 * on a board without one and when it does not know the test, so the board decides which it is. Show
	 * an operator the failure, never "LEDs dead".
	 */
	public enum PpgLedTestFailure {
		/** Refused on a board with a MAX86xxx: a PPG bus fault. Its LEDs are not known to be dead. */
		PPG_COMMS("ppg-comms"),
		/** Refused on a board without a MAX86xxx: the test never ran. Not a fault of the unit. */
		NOT_SUPPORTED("not-supported"),
		/** No reply in 3 s: the link's problem, no verdict on the PPG. */
		NO_RESPONSE("no-response"),
		/** Refused on a board not known, or the link lost: no verdict on the PPG. */
		UNKNOWN("unknown");

		/** Its name in the library, the same in every binding ("ppg-comms"). */
		public final String libraryName;

		PpgLedTestFailure(String libraryName) {
			this.libraryName = libraryName;
		}
	}

	/** Something the session says: {@link #kind} and what it carries. */
	public static final class Event {
		public enum Kind {
			/** {@link #state}. */
			STATE_CHANGED,
			/**
			 * The bootstrap's end: {@link #production} and {@link #operational}, the configurations as
			 * the device holds them, each null where erased.
			 */
			READY,
			/** A request's end: {@link #request}, {@link #complete}, {@link #message}. */
			RESULT,
			/** A stream payload, as the device sent it: {@link #bytes}. */
			STREAM,
			/** A data response taken in the transfer: {@link #index} and its whole payload, {@link #bytes}. */
			SYNC_DATA,
			/** The transfer's end: {@link #complete}, {@link #payloads}, {@link #message}. */
			SYNC_RESULT,
			/** {@link #message}: what was dropped or ignored, for information. */
			DISCARDED,
			/** The session cannot go on: {@link #cause}, {@link #message}; it is FAILED. */
			ERROR,
			/**
			 * The calibration read (C ABI 23): {@link #calibrationBlocks} and the blob as the device sent
			 * it, {@link #bytes}, to read with {@link VerisenseCalibration#parse}. Before the read's result.
			 */
			CALIBRATION,
			/**
			 * The PPG LED test did not pass (C ABI 23): {@link #ppgLedTestFailure} and
			 * {@link #hasMax86xxx}. Before the test's result.
			 */
			PPG_LED_TEST_FAILED,
			/**
			 * An answered debug command's reply (C ABI 23): {@link #debugCommand} and the reply's payload,
			 * {@link #bytes}. Before its result.
			 */
			DEBUG_REPLY,
			/**
			 * The payload CRC check's {@link #bankIndexes} (C ABI 23), after its DEBUG_REPLY, before its
			 * result.
			 */
			PAYLOAD_CRC_ERRORS,
			/** The factory test report's text as it came, its next part (C ABI 23): {@link #message}. */
			FACTORY_TEST_REPORT_TEXT,
			/**
			 * The factory test report's end (C ABI 23): {@link #factoryTestOutcome} and the report as far as
			 * it came, every FACTORY_TEST_REPORT_TEXT joined, {@link #message}, to read with
			 * {@link FactoryTestReport#parseVerisense}. Before the run's result.
			 */
			FACTORY_TEST_REPORT,
			/**
			 * An operation's end (C ABI 23): {@link #operation}, {@link #debugCommand} for a debug command,
			 * {@link #complete} and {@link #message}, what happened or why not.
			 */
			OPERATION_RESULT,
			/**
			 * A query's end (C ABI 51): {@link #query}, {@link #complete}, the reply's payload,
			 * {@link #bytes} (null where the device gave none: a clock set, or a query not complete), and
			 * {@link #message}, what was read or why not. The session goes on either way.
			 */
			QUERY_RESULT
		}

		public final Kind kind;
		public final State state;
		public final Request request;
		public final Cause cause;
		public final boolean complete;
		public final int index;
		public final int payloads;
		public final byte[] bytes;
		public final String message;
		/** READY's production configuration's fields; null where erased, and for other events. */
		public final FieldRecord production;
		/** READY's operational configuration; null where erased, and for other events. */
		public final byte[] operational;
		/**
		 * CALIBRATION's block count; null where the bytes do not read as a blob (the result says why),
		 * and for other events.
		 */
		public final Integer calibrationBlocks;
		/** PPG_LED_TEST_FAILED's failure; null for other events. */
		public final PpgLedTestFailure ppgLedTestFailure;
		/**
		 * PPG_LED_TEST_FAILED's: whether the board has a MAX86xxx; null where the board is not known, and
		 * for other events.
		 */
		public final Boolean hasMax86xxx;
		/** DEBUG_REPLY's command, and OPERATION_RESULT's for a debug command; null otherwise. */
		public final DebugCommand debugCommand;
		/**
		 * PAYLOAD_CRC_ERRORS's bank indexes, those whose payload fails its CRC: none if every one passes,
		 * and at most {@link VerisenseSession#PAYLOAD_CRC_CHECK_MOST}, so a full list may leave some out.
		 * Null for other events.
		 */
		public final int[] bankIndexes;
		/**
		 * FACTORY_TEST_REPORT's outcome, as a LogAndStream factory test's:
		 * {@link com.shimmerresearch.hostcore.Event#FACTORY_TEST_COMPLETE} and the others (REFUSED for
		 * a NACK, the firmware running no test while a sensor records or streams; UNANSWERED for a start
		 * never ACKed; INCOMPLETE where it was given up; LINK_LOST). -1 for other events.
		 */
		public final int factoryTestOutcome;
		/** OPERATION_RESULT's operation; null for other events. */
		public final Operation operation;
		/** QUERY_RESULT's query; null for other events. */
		public final Query query;

		Event(Kind kind, State state, Request request, Cause cause, boolean complete, int index,
				int payloads, byte[] bytes, String message) {
			this(kind, state, request, cause, complete, index, payloads, bytes, message, null, null, null, null, null,
					null, null, -1, null, null);
		}

		Event(FieldRecord production, byte[] operational) {
			this(Kind.READY, null, null, null, false, 0, 0, null, null, production, operational, null, null, null, null,
					null, -1, null, null);
		}

		/** A query's end (C ABI 51). */
		Event(Query query, boolean complete, byte[] payload, String message) {
			this(Kind.QUERY_RESULT, null, null, null, complete, 0, 0, payload, message, null, null, null, null, null, null,
					null, -1, null, query);
		}

		/** An operation's event (C ABI 23). */
		Event(Kind kind, boolean complete, byte[] bytes, String message, Integer calibrationBlocks,
				PpgLedTestFailure ppgLedTestFailure, Boolean hasMax86xxx, DebugCommand debugCommand, int[] bankIndexes,
				int factoryTestOutcome, Operation operation) {
			this(kind, null, null, null, complete, 0, 0, bytes, message, null, null, calibrationBlocks, ppgLedTestFailure,
					hasMax86xxx, debugCommand, bankIndexes, factoryTestOutcome, operation, null);
		}

		private Event(Kind kind, State state, Request request, Cause cause, boolean complete,
				int index, int payloads, byte[] bytes, String message, FieldRecord production,
				byte[] operational, Integer calibrationBlocks, PpgLedTestFailure ppgLedTestFailure, Boolean hasMax86xxx,
				DebugCommand debugCommand, int[] bankIndexes, int factoryTestOutcome, Operation operation, Query query) {
			this.kind = kind;
			this.state = state;
			this.request = request;
			this.cause = cause;
			this.complete = complete;
			this.index = index;
			this.payloads = payloads;
			this.bytes = bytes;
			this.message = message;
			this.production = production;
			this.operational = operational;
			this.calibrationBlocks = calibrationBlocks;
			this.ppgLedTestFailure = ppgLedTestFailure;
			this.hasMax86xxx = hasMax86xxx;
			this.debugCommand = debugCommand;
			this.bankIndexes = bankIndexes;
			this.factoryTestOutcome = factoryTestOutcome;
			this.operation = operation;
			this.query = query;
		}

		@Override
		public String toString() {
			return kind + (state != null ? " " + state : "") + (message != null ? " " + message : "");
		}
	}

	/** What one call produced: the writes, then the events, both in order. */
	public static final class Output {
		public final List<Write> writes;
		public final List<Event> events;

		Output(List<Write> writes, List<Event> events) {
			this.writes = Collections.unmodifiableList(writes);
			this.events = Collections.unmodifiableList(events);
		}
	}

	private static final State[] STATES = State.values();

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mSession;

	public VerisenseSession() {
		mSession = mLib.shimmer_host_core_verisense_session_new();
	}

	/** The link is open: the bootstrap. */
	public Output connect(long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_connect(session(), monotonicMs));
	}

	/** Bytes from the link, in order, in chunks of any size (each notification as it arrived). */
	public Output receive(byte[] data, long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_receive(session(), data, data.length, monotonicMs));
	}

	/** The deadline has come. */
	public Output tick(long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_tick(session(), monotonicMs));
	}

	/** The link went, not at the session's asking. */
	public Output linkLost(long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_link_lost(session(), monotonicMs));
	}

	/** Starts the stream, from READY: its ACK makes it STREAMING. */
	public Output startStreaming(long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_start_streaming(session(), monotonicMs));
	}

	/** Stops the stream: written with response, and READY at once, its ACK not waited for. */
	public Output stopStreaming(long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_stop_streaming(session(), monotonicMs));
	}

	/**
	 * Writes an operational configuration ({@link VerisenseOperationalConfig#getBytes()}), from READY: the
	 * comms interlock and the Bluetooth-off guard applied to its bytes, the device's version read first
	 * where they would turn Bluetooth off and none is known. Its RESULT names what they changed.
	 */
	public Output writeOperationalConfig(byte[] config, long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_write_operational_config(session(), config,
				config.length, monotonicMs));
	}

	/** Transfers the logged data, from READY: each data response handed over as it passes its CRC. */
	public Output sync(long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_sync(session(), monotonicMs));
	}

	/**
	 * Reads the calibration blob, from READY (firmware v2.00.004 on; earlier firmware NACKs it), the
	 * whole blob waited for 8 s however many notifications carry it: a CALIBRATION, then the result.
	 */
	public Output readCalibration(long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_read_calibration(session(), monotonicMs));
	}

	/**
	 * Writes a calibration blob ({@link VerisenseCalibration#getBytes()}, or a CALIBRATION's bytes),
	 * from READY: in chunks of 128 bytes, each once the device has ACKed the one before, each waited for
	 * 3 s. A NACK or a chunk unanswered ends it, the device then holding a part-written blob until it is
	 * written again or restarts. Not sent, the result saying why: unless the device reports firmware
	 * v2.00.006 or later, the first that supports it; and a blob that does not read as one, is in a format other than version 2, or is over the
	 * firmware's 1280 bytes.
	 */
	public Output writeCalibration(byte[] blob, long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_write_calibration(session(), blob, blob.length,
				monotonicMs));
	}

	/**
	 * Lights the MAX86xxx PPG's LEDs ({@code start}) or turns them off, from READY: complete on the
	 * device's ACK; otherwise a PPG_LED_TEST_FAILED comes first, the board deciding what a NACK means.
	 */
	public Output max86xxxLedTest(boolean start, long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_max86xxx_led_test(session(), start ? 1 : 0,
				monotonicMs));
	}

	/** A debug command that takes no arguments: as {@link #debugCommand(DebugCommand, int, int, long)} with 0, 0. */
	public Output debugCommand(DebugCommand command, long monotonicMs) {
		return debugCommand(command, 0, 0, monotonicMs);
	}

	/**
	 * Sends a debug command, from READY, waited for 3 s: complete on its ACK, or for the two the device
	 * answers, on its reply, a DEBUG_REPLY first (and for the payload CRC check, a PAYLOAD_CRC_ERRORS).
	 * A NACK ends it, saying why the firmware refuses it. {@code arg0} is the LED test's LED (0 to 255)
	 * or the power-consumption test's loops (0 to 65535), {@code arg1} that test's stage interval in ms
	 * (0 to 65535); the other commands ignore them.
	 *
	 * @throws IllegalArgumentException for an argument out of its range
	 */
	public Output debugCommand(DebugCommand command, int arg0, int arg1, long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_debug_command(session(), command.code, arg0, arg1,
				monotonicMs));
	}

	/**
	 * Runs the factory test report with the quiet period by default, {@link #REPORT_QUIET_MS}: as
	 * {@link #runFactoryTestReport(int, int, int, int, long, long)}.
	 */
	public Output runFactoryTestReport(int hardwareMajor, int hardwareMinor, int hardwareInternal, int suite,
			long monotonicMs) {
		return runFactoryTestReport(hardwareMajor, hardwareMinor, hardwareInternal, suite, REPORT_QUIET_MS,
				monotonicMs);
	}

	/**
	 * Runs the factory test report (test mode 0xFE), from READY, with the board's hardware version, the
	 * device's own as its production configuration reports it (the firmware takes the board from the
	 * request), and the suite: 0 everything, 1 the LEDs, 2 the chips, 3 the LED states (another, up to
	 * 255, is not sent, the result saying why). After its ACK, waited for 3 s, the text comes as
	 * FACTORY_TEST_REPORT_TEXT events, then a FACTORY_TEST_REPORT and the result. It is given up once
	 * the link has been quiet for {@code quietMs} (at least {@link #REPORT_QUIET_MIN_MS}), counted from
	 * the last bytes received, so a long report that keeps printing runs to its end; the device is then
	 * told to stop.
	 *
	 * @throws IllegalArgumentException for a hardware major or minor over 255, an internal version over
	 *                                  65535 or a suite over 255
	 */
	public Output runFactoryTestReport(int hardwareMajor, int hardwareMinor, int hardwareInternal, int suite,
			long quietMs, long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_run_factory_test_report(session(), hardwareMajor,
				hardwareMinor, hardwareInternal, suite, quietMs, monotonicMs));
	}

	/**
	 * Asks the device for what it answers at once, from READY (C ABI 51): one QUERY_RESULT, on its
	 * reply, on a NACK, or with nothing for 3 s.
	 *
	 * @throws IllegalArgumentException for {@link Query#SET_TIME}, which takes a time: {@link #setTime}
	 */
	public Output query(Query query, long monotonicMs) {
		if (query == Query.SET_TIME) {
			throw new IllegalArgumentException("a clock is set with setTime, which takes the time");
		}
		return drain(mLib.shimmer_host_core_verisense_session_query(session(), query.ordinal(), 0, monotonicMs));
	}

	/**
	 * Sets the device's clock, from READY (C ABI 51), to {@code timeMs}: milliseconds since 1970 on the
	 * clock the host means the device to keep, which its files are named and stamped by. One
	 * QUERY_RESULT, on its ACK, a NACK, or with nothing for 3 s; a time before 1970 is not sent, the
	 * result saying so.
	 */
	public Output setTime(long timeMs, long monotonicMs) {
		return drain(mLib.shimmer_host_core_verisense_session_query(session(), Query.SET_TIME.ordinal(), timeMs,
				monotonicMs));
	}

	public State getState() {
		return STATES[check(mLib.shimmer_host_core_verisense_session_state(session()))];
	}

	/** When to {@link #tick}, on the monotonic clock; -1 for no deadline. */
	public long getNextDeadline() {
		return mLib.shimmer_host_core_verisense_session_next_deadline(session());
	}

	/**
	 * The production configuration the device reported, as {@link VerisensePayload.Kind#PRODUCTION_CONFIG}'s
	 * fields; null before the bootstrap has read it, or where it is erased (a unit never provisioned).
	 */
	public FieldRecord getProductionConfig() {
		Pointer s = session();
		int count = mLib.shimmer_host_core_verisense_session_production_field_count(s);
		if (count == 0) {
			return null;
		}
		LinkedHashMap<String, Object> fields = new LinkedHashMap<String, Object>();
		for (int i = 0; i < count; i++) {
			String t = text(mLib.shimmer_host_core_verisense_session_production_field_text(s, i));
			fields.put(text(mLib.shimmer_host_core_verisense_session_production_field_key(s, i)),
					t != null ? t : (Object) mLib.shimmer_host_core_verisense_session_production_field_number(s, i));
		}
		return new FieldRecord(fields);
	}

	/** The operational configuration as last read or written; null before, or where it is erased. */
	public byte[] getOperationalConfig() {
		IntByReference len = new IntByReference();
		Pointer p = mLib.shimmer_host_core_verisense_session_operational(session(), len);
		return p == null ? null : p.getByteArray(0, len.getValue());
	}

	/** Frees the core's session. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mSession != null) {
			mLib.shimmer_host_core_verisense_session_free(mSession);
			mSession = null;
		}
	}

	private Pointer session() {
		if (mSession == null) {
			throw new IllegalStateException("this VerisenseSession is closed");
		}
		return mSession;
	}

	private int check(int code) {
		if (code == NativeLibrary.ERROR_INTERNAL) {
			throw new IllegalStateException(
					"the shimmer-host-core library failed internally; this VerisenseSession can no longer be used");
		}
		if (code < 0) {
			throw new IllegalArgumentException("the shimmer-host-core library refused the call (" + code + ")");
		}
		return code;
	}

	private Output drain(int code) {
		check(code);
		Pointer s = session();
		IntByReference n = new IntByReference();
		List<Write> writes = new ArrayList<Write>();
		for (Pointer w = mLib.shimmer_host_core_verisense_session_next_write(s, n); w != null; w = mLib
				.shimmer_host_core_verisense_session_next_write(s, n)) {
			byte[] bytes = w.getByteArray(0, n.getValue());
			writes.add(new Write(bytes, mLib.shimmer_host_core_verisense_session_write_with_response(s) == 1));
		}
		List<Event> events = new ArrayList<Event>();
		for (int kind = mLib.shimmer_host_core_verisense_session_next_event(s); kind != NativeLibrary.EVENT_NONE; kind = mLib
				.shimmer_host_core_verisense_session_next_event(s)) {
			Pointer values = mLib.shimmer_host_core_verisense_session_event_values(s, n);
			double[] v = values == null ? new double[0] : values.getDoubleArray(0, n.getValue());
			String message = text(mLib.shimmer_host_core_verisense_session_event_text(s));
			Pointer bytesPointer = mLib.shimmer_host_core_verisense_session_event_bytes(s, n);
			byte[] bytes = bytesPointer == null ? null
					: n.getValue() == 0 ? new byte[0] : bytesPointer.getByteArray(0, n.getValue());
			switch (kind) {
			case NativeLibrary.EVENT_STATE_CHANGED:
				events.add(new Event(Event.Kind.STATE_CHANGED,
						STATES[mLib.shimmer_host_core_verisense_session_event_state(s)], null, null, false, 0, 0, null, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_READY:
				events.add(new Event(getProductionConfig(), getOperationalConfig()));
				break;
			case NativeLibrary.EVENT_VERISENSE_RESULT:
				events.add(new Event(Event.Kind.RESULT, null, Request.values()[(int) v[0]], null, v[1] == 1, 0, 0, null,
						message));
				break;
			case NativeLibrary.EVENT_VERISENSE_STREAM:
				events.add(new Event(Event.Kind.STREAM, null, null, null, false, 0, 0, bytes, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_SYNC_DATA:
				events.add(new Event(Event.Kind.SYNC_DATA, null, null, null, false, (int) v[0], 0, bytes, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_SYNC_RESULT:
				events.add(new Event(Event.Kind.SYNC_RESULT, null, null, null, v[0] == 1, 0, (int) v[1], null, message));
				break;
			case NativeLibrary.EVENT_DISCARDED:
				events.add(new Event(Event.Kind.DISCARDED, null, null, null, false, 0, 0, null, message));
				break;
			case NativeLibrary.EVENT_ERROR:
				events.add(new Event(Event.Kind.ERROR, null, null, Cause.values()[(int) v[0]], false, 0, 0, null, message));
				break;
			case NativeLibrary.EVENT_VERISENSE_CALIBRATION:
				events.add(new Event(Event.Kind.CALIBRATION, false, bytes, null, v[0] < 0 ? null : (int) v[0], null, null,
						null, null, -1, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_PPG_LED_TEST_FAILED:
				events.add(new Event(Event.Kind.PPG_LED_TEST_FAILED, false, null, null, null,
						PpgLedTestFailure.values()[(int) v[0]], v[1] < 0 ? null : v[1] == 1, null, null, -1, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_DEBUG_REPLY:
				events.add(new Event(Event.Kind.DEBUG_REPLY, false, bytes, null, null, null, null, debugCommand(v[0]), null,
						-1, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_PAYLOAD_CRC_ERRORS: {
				int[] banks = new int[v.length];
				for (int i = 0; i < v.length; i++) {
					banks[i] = (int) v[i];
				}
				events.add(new Event(Event.Kind.PAYLOAD_CRC_ERRORS, false, null, null, null, null, null, null, banks, -1,
						null));
				break;
			}
			case NativeLibrary.EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT:
				events.add(new Event(Event.Kind.FACTORY_TEST_REPORT_TEXT, false, null, message, null, null, null, null, null,
						-1, null));
				break;
			case NativeLibrary.EVENT_VERISENSE_FACTORY_TEST_REPORT:
				events.add(new Event(Event.Kind.FACTORY_TEST_REPORT, false, null, message, null, null, null, null, null,
						(int) v[0], null));
				break;
			case NativeLibrary.EVENT_VERISENSE_OPERATION_RESULT: {
				Operation operation = Operation.values()[(int) v[0]];
				events.add(new Event(Event.Kind.OPERATION_RESULT, v[1] == 1, null, message, null, null, null,
						operation == Operation.DEBUG_COMMAND ? debugCommand(v[2]) : null, null, -1, operation));
				break;
			}
			case NativeLibrary.EVENT_VERISENSE_QUERY_RESULT:
				events.add(new Event(Query.values()[(int) v[0]], v[1] == 1, bytes, message));
				break;
			default:
				throw new IllegalStateException("unknown Verisense session event " + kind + " from the shimmer-host-core library");
			}
		}
		return new Output(writes, events);
	}

	/** An event's debug command, by the code the library gave. */
	private static DebugCommand debugCommand(double code) {
		DebugCommand command = DebugCommand.of((int) code);
		if (command == null) {
			throw new IllegalStateException("unknown Verisense debug command " + code + " from the shimmer-host-core library");
		}
		return command;
	}

	private static String text(Pointer p) {
		return p == null ? null : p.getString(0, "UTF-8");
	}
}
