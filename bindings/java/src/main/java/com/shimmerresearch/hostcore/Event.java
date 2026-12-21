package com.shimmerresearch.hostcore;

/**
 * Something a protocol, a session or a reader reports: a LogAndStream protocol, an SD data file's
 * reader, a LogAndStream dock, a smart dock, a Verisense or a NeuroLynQ Span.
 * <p>
 * The fields here are those every family shares. An event that carries a family's own value is read
 * with that family's {@code of(Event)}, which gives null for any other event:
 * <ul>
 * <li>logandstream: {@link com.shimmerresearch.hostcore.logandstream.DataRate#of DataRate},
 * {@link com.shimmerresearch.hostcore.logandstream.DeviceStatus#of DeviceStatus},
 * {@link com.shimmerresearch.hostcore.logandstream.SdResult#of SdResult},
 * {@link com.shimmerresearch.hostcore.logandstream.NamesResult#of NamesResult},
 * {@link com.shimmerresearch.hostcore.logandstream.DockResult#of DockResult},
 * {@link com.shimmerresearch.hostcore.logandstream.DockCalibrationDump#of DockCalibrationDump},
 * {@link com.shimmerresearch.hostcore.logandstream.EventStreamResult#of EventStreamResult},
 * {@link com.shimmerresearch.hostcore.logandstream.EventRecord#of EventRecord},
 * {@link com.shimmerresearch.hostcore.logandstream.EventChannelStatus#of EventChannelStatus} and
 * {@link com.shimmerresearch.hostcore.logandstream.AudioStatus#of AudioStatus};</li>
 * <li>smartdock: {@link com.shimmerresearch.hostcore.smartdock.ActiveSlot#of ActiveSlot} and
 * {@link com.shimmerresearch.hostcore.smartdock.SmartDockResult#of SmartDockResult};</li>
 * <li>neurolynq: {@link com.shimmerresearch.hostcore.neurolynq.SpanSettings#of SpanSettings},
 * {@link com.shimmerresearch.hostcore.neurolynq.RadioFrame#of RadioFrame},
 * {@link com.shimmerresearch.hostcore.neurolynq.NodeData#of NodeData},
 * {@link com.shimmerresearch.hostcore.neurolynq.NodeStatus#of NodeStatus} and
 * {@link com.shimmerresearch.hostcore.neurolynq.SpanResult#of SpanResult}.</li>
 * </ul>
 */
public final class Event {

	public enum Type {
		/** The state changed; see {@link #state}. */
		STATE_CHANGED,
		/**
		 * The handshake finished: the device is configured and ready to stream; or an SD data
		 * file's header was read. The channels are known from now on. See {@link #message}.
		 */
		INITIALISED,
		/** One decoded data packet, or SD data file record; see {@link #values} and {@link #packet}. */
		SAMPLE,
		/** The protocol failed, for instance a command timed out; see {@link #message}. */
		ERROR,
		/** Bytes were dropped, or something was ignored, for information; see {@link #message}. */
		DISCARDED,
		/** The host reported that the link to the device was lost; see {@link #message} for why. */
		LINK_LOST,
		/** The data-rate test so far, every 250 ms while it measures; see {@code DataRate.of}. */
		DATA_RATE_PROGRESS,
		/**
		 * How the data-rate test ended; every test ends with exactly one. See {@code DataRate.of}, and
		 * {@link #message} for the figures or why it ended early.
		 */
		DATA_RATE_RESULT,
		/**
		 * How a configuration write ended; every write ends with exactly one. {@link #values}: complete
		 * (1 if every change was written, else 0) and the sampling rate afterwards (Hz); {@link #message}:
		 * what was written, or why not.
		 */
		CONFIGURATION_RESULT,
		/**
		 * The battery, from every reply to GET_VBATT: the handshake's, one a minute after, and
		 * {@code LogAndStreamProtocol.readBattery}'s. See {@link #battery}, and {@link #message} for a
		 * summary.
		 */
		BATTERY,
		/**
		 * The device's status, from every reply to GET_STATUS (one whenever a READY link has been quiet
		 * for 5 s, and {@code LogAndStreamProtocol.readStatus}'s), and whenever the device pushes it
		 * unasked (a dock, the button). See {@code DeviceStatus.of}, and {@link #message} for a summary.
		 */
		STATUS,
		/**
		 * The device's clock, from the reply to {@code LogAndStreamProtocol.readRealTimeClock}. See
		 * {@link #realTimeClockMs}.
		 */
		REAL_TIME_CLOCK,
		/**
		 * How {@code LogAndStreamProtocol.startLogging} or {@code stopLogging} ended; each ends with
		 * exactly one. {@link #values}: complete (1 if the device acknowledged the command, else 0) and
		 * start (1 for a start, 0 for a stop); {@link #message}: what happened. An acknowledged start
		 * does not say the device logs: its {@link #STATUS} does.
		 */
		LOGGING_RESULT,
		/**
		 * How {@code LogAndStreamProtocol.startFactoryTest} ended, and the device's report; each test
		 * ends with exactly one. {@link #values}: complete (1 if the report's TEST END line came, else
		 * 0); the outcome ({@link #FACTORY_TEST_COMPLETE} and the others); the suite; the verdict of the
		 * report's Overall Result line ({@link #FACTORY_TEST_VERDICT_NONE}, which the LED suites print,
		 * PASS or FAIL); and the failure mask that line prints, raw (0 if none). {@link #message}: the
		 * report, from its TEST START line, as far as it came; possibly empty.
		 */
		FACTORY_TEST_RESULT,
		/**
		 * The factory test's report as it comes (C ABI 27): {@link #message} is the next part the
		 * protocol collected (the TEST START line whole, then the text as it arrives, without bytes
		 * that are not text). Joined in order, the parts are the FACTORY_TEST_RESULT's report, which
		 * follows them.
		 */
		FACTORY_TEST_REPORT_TEXT,
		/**
		 * How {@code LogAndStreamProtocol.readBluetoothModuleVersion}, {@code toggleLed} or
		 * {@code updateSdLogConfig} ended; each ends with exactly one. {@link #values}: complete (1 if
		 * the device answered, else 0) and the command's opcode (0xA1, 0x06 or 0x9C); {@link #message}:
		 * the Bluetooth module's version text for a version read that is complete, otherwise what
		 * happened, or why not.
		 */
		COMMAND_RESULT,
		/**
		 * How an SD card call ended ({@code LogAndStreamProtocol.sdFreeSpace}, {@code sdListDirectory},
		 * {@code sdFileInfo}, {@code sdDelete} or {@code sdDownload}); each ends with exactly one. See
		 * {@code SdResult.of}, and {@link #message} for what happened, or why not.
		 */
		SD_RESULT,
		/** A download's verified bytes, in order: {@link #sdOffset} and {@link #packet}. */
		SD_DATA,
		/**
		 * How {@code LogAndStreamProtocol.readNames}, {@code writeNames} or {@code restoreStockNames}
		 * ended; each ends with exactly one. See {@code NamesResult.of}, and {@link #message} for what
		 * was read, or why not.
		 */
		NAMES_RESULT,
		/**
		 * The bytes {@code DockProtocol.readExpansionBoardMemory} read, just before its
		 * {@link #DOCK_RESULT}: {@link #memoryOffset} and {@link #packet}.
		 */
		EXPANSION_BOARD_MEMORY,
		/** How a {@code DockProtocol} request ended; see {@code DockResult.of}. */
		DOCK_RESULT,
		/**
		 * Which slots of a base hold a Shimmer, from {@code SmartDockProtocol.connect},
		 * {@code readOccupancy} and the slot lines a base sends unasked; see {@link #occupancy}.
		 */
		OCCUPANCY,
		/**
		 * The slot a base routes to the Shimmer's UART, or none, just before a slot change's or
		 * {@code SmartDockProtocol.readActiveSlot}'s {@link #SMARTDOCK_RESULT}; see {@code ActiveSlot.of}.
		 */
		ACTIVE_SLOT,
		/** The base restarted, and routes no slot. */
		SMARTDOCK_RESTARTED,
		/** How a {@code SmartDockProtocol} request ended; see {@code SmartDockResult.of}. */
		SMARTDOCK_RESULT,
		/**
		 * How {@code LogAndStreamProtocol.probeEventChannel} or {@code setEventStream} ended (C ABI 22);
		 * each ends with exactly one. See {@code EventStreamResult.of}, and {@link #message} for what
		 * happened.
		 */
		EVENT_STREAM_RESULT,
		/**
		 * One record of the event channel, on a link that has opted in
		 * ({@code LogAndStreamProtocol.setEventStream}): the inputs' state at the opt-in first, then
		 * every button and TTL edge and every loss. See {@code EventRecord.of}, and {@link #message} for
		 * what it says.
		 */
		EVENT_RECORD,
		/**
		 * The event channel's status, from the reply to
		 * {@code LogAndStreamProtocol.readEventChannelStatus}. See {@code EventChannelStatus.of}, and
		 * {@link #message} for a summary.
		 */
		EVENT_CHANNEL_STATUS,
		/**
		 * How {@code LogAndStreamProtocol.probeAudio} ended; each ends with exactly one. See
		 * {@link #audioSupport}, and {@link #message} for what happened.
		 */
		AUDIO_SUPPORT,
		/**
		 * The audio recorder's status, from the reply to {@code LogAndStreamProtocol.readAudioStatus}.
		 * See {@code AudioStatus.of}, and {@link #message} for a summary.
		 */
		AUDIO_STATUS,
		/**
		 * A NeuroLynQ Span's radio settings (C ABI 41), from {@code SpanProtocol.connect},
		 * {@code readSettings} and {@code writeSettings}; see {@code SpanSettings.of}.
		 */
		SPAN_SETTINGS,
		/**
		 * The energy a Span measured on each MHz from 2400 ({@code SpanProtocol.spectrumScan}); see
		 * {@link #spectrum}.
		 */
		SPECTRUM,
		/**
		 * A node's reading (RSP_DATA), as the Span received it; see {@code RadioFrame.of} and
		 * {@code NodeData.of}.
		 */
		NODE_DATA,
		/**
		 * A node's status (RSP_STATUS), as the Span received it; see {@code RadioFrame.of} and
		 * {@code NodeStatus.of}.
		 */
		NODE_STATUS,
		/** Any other radio frame addressed to the Span; see {@code RadioFrame.of}. */
		RADIO_FRAME,
		/** The Span restarted, and holds the settings it stored. */
		POWER_ON_RESET,
		/** How a {@code SpanProtocol} request ended; see {@code SpanResult.of}. */
		SPAN_RESULT,
		/**
		 * The docked calibration (C ABI 48), from {@code DockProtocol.readCalibrationFlags} and
		 * {@code readCalibrationDump}, just before their {@link #DOCK_RESULT}: {@link #values} are the
		 * flags and the change count, {@link #packet} the image in RAM (empty for the flags alone). See
		 * {@code DockCalibrationDump.of}.
		 */
		CALIBRATION_DUMP
	}

	/** FACTORY_TEST_RESULT's outcomes, its second value: the TEST END line came. */
	public static final int FACTORY_TEST_COMPLETE = 0;
	/** The device refused the test (a NACK): it does not run it while it is sensing. */
	public static final int FACTORY_TEST_REFUSED = 1;
	/** No ACK within 2 s: the command did not land. */
	public static final int FACTORY_TEST_UNANSWERED = 2;
	/** The report did not finish in time, or the protocol failed first. */
	public static final int FACTORY_TEST_INCOMPLETE = 3;
	public static final int FACTORY_TEST_LINK_LOST = 4;
	/** FACTORY_TEST_RESULT's verdicts, its fourth value. */
	public static final int FACTORY_TEST_VERDICT_NONE = 0;
	public static final int FACTORY_TEST_VERDICT_PASS = 1;
	public static final int FACTORY_TEST_VERDICT_FAIL = 2;

	public final Type type;
	/** STATE_CHANGED's new state; null for other events. */
	public final State state;
	/**
	 * The text of INITIALISED, ERROR, DISCARDED, LINK_LOST, DATA_RATE_RESULT, CONFIGURATION_RESULT,
	 * LOGGING_RESULT and COMMAND_RESULT, BATTERY's and STATUS's summary, FACTORY_TEST_RESULT's
	 * report and FACTORY_TEST_REPORT_TEXT's part of it, and the text of EVENT_STREAM_RESULT,
	 * EVENT_RECORD, EVENT_CHANNEL_STATUS, AUDIO_SUPPORT and AUDIO_STATUS, and SPAN_RESULT's; null for
	 * others.
	 */
	public final String message;
	/**
	 * A SAMPLE's values, one per channel in the order of {@code LogAndStreamProtocol.getChannels()}
	 * or {@code SdDataFile.getChannels()}; the data-rate events' seven figures, as the C ABI gives
	 * them (see {@code DataRate.of}); CONFIGURATION_RESULT's two; BATTERY's three and STATUS's eleven
	 * (nine before C ABI 22; see {@link #battery} and {@code DeviceStatus.of}); REAL_TIME_CLOCK's one
	 * (see {@link #realTimeClockMs}); LOGGING_RESULT's and COMMAND_RESULT's two; FACTORY_TEST_RESULT's
	 * five; EVENT_STREAM_RESULT's two, EVENT_RECORD's seven, EVENT_CHANNEL_STATUS's ten,
	 * AUDIO_SUPPORT's one and AUDIO_STATUS's twelve (see {@code EventStreamResult.of},
	 * {@code EventRecord.of}, {@code EventChannelStatus.of}, {@link #audioSupport} and
	 * {@code AudioStatus.of}); SPAN_SETTINGS's four, SPECTRUM's 86 (NaN for a point not measured), the
	 * radio frame's seven for RADIO_FRAME, then the reading's three for NODE_DATA or the status's four
	 * for NODE_STATUS, and SPAN_RESULT's two (see {@code SpanSettings.of}, {@link #spectrum},
	 * {@code RadioFrame.of}, {@code NodeData.of}, {@code NodeStatus.of} and {@code SpanResult.of});
	 * CALIBRATION_DUMP's two (see {@code DockCalibrationDump.of}); null for other events.
	 */
	public final double[] values;
	/**
	 * A SAMPLE's data packet as received, without its header and checksum, or its record as the SD
	 * data file holds it; an SD_DATA's and an EXPANSION_BOARD_MEMORY's bytes; the radio payload after
	 * its AM id of NODE_DATA, NODE_STATUS and RADIO_FRAME (their {@code RadioFrame.payload}); a
	 * CALIBRATION_DUMP's image, empty for the flags alone; null for others.
	 */
	public final byte[] packet;
	/**
	 * What the family that made this event read with it beyond its values and text, for that family's
	 * {@code of(Event)}: an SD_RESULT's {@code SdResult}, with the listing's entries. Null for others.
	 */
	public final Object detail;
	/** BATTERY's; null for others. */
	public final Battery battery;
	/**
	 * REAL_TIME_CLOCK's: the device's clock, in milliseconds since the Unix epoch, as the Java driver
	 * reads it; null for others.
	 */
	public final Long realTimeClockMs;
	/** SD_DATA's: where its bytes ({@link #packet}) go in the file; null for others. */
	public final Long sdOffset;
	/** EXPANSION_BOARD_MEMORY's: the host offset its bytes ({@link #packet}) were read from; null for others. */
	public final Integer memoryOffset;
	/** OCCUPANCY's: whether each slot holds a Shimmer, slot 1 first; null for others. */
	public final boolean[] occupancy;
	/**
	 * AUDIO_SUPPORT's: whether the firmware records audio, or null if the probe could not finish (the
	 * link lost, the protocol failed); null for others.
	 */
	public final Boolean audioSupport;
	/**
	 * SPECTRUM's: the energy on each MHz from 2400, in dBm, 86 points; null for a point the Span could
	 * not measure. Null for other events.
	 */
	public final Double[] spectrum;

	/** An event as a family's protocol reports it: see each field for what it holds. */
	public Event(Type type, State state, String message, double[] values, byte[] packet) {
		this(type, state, message, values, packet, null);
	}

	/** As {@link #Event(Type, State, String, double[], byte[])}, with the family's {@link #detail}. */
	public Event(Type type, State state, String message, double[] values, byte[] packet, Object detail) {
		this.type = type;
		this.state = state;
		this.message = message;
		this.values = values;
		this.packet = packet;
		this.detail = detail;
		this.battery = type == Type.BATTERY ? new Battery(values) : null;
		this.realTimeClockMs = type == Type.REAL_TIME_CLOCK ? Long.valueOf((long) values[0]) : null;
		this.sdOffset = type == Type.SD_DATA ? Long.valueOf((long) values[0]) : null;
		this.memoryOffset = type == Type.EXPANSION_BOARD_MEMORY ? Integer.valueOf((int) values[0]) : null;
		this.occupancy = type == Type.OCCUPANCY ? occupancyOf(values) : null;
		this.audioSupport = type == Type.AUDIO_SUPPORT && values[0] >= 0 ? Boolean.valueOf(values[0] != 0) : null;
		this.spectrum = type == Type.SPECTRUM ? spectrumOf(values) : null;
	}

	private static Double[] spectrumOf(double[] values) {
		Double[] points = new Double[values.length];
		for (int i = 0; i < values.length; i++) {
			points[i] = Double.isNaN(values[i]) ? null : Double.valueOf(values[i]);
		}
		return points;
	}

	private static boolean[] occupancyOf(double[] values) {
		boolean[] held = new boolean[values.length];
		for (int i = 0; i < values.length; i++) {
			held[i] = values[i] != 0;
		}
		return held;
	}

	@Override
	public String toString() {
		switch (type) {
		case STATE_CHANGED:
			return type + " " + state;
		case SAMPLE:
			return type + " (" + values.length + " values)";
		case REAL_TIME_CLOCK:
			return type + " " + realTimeClockMs;
		case OCCUPANCY:
			return type + " " + java.util.Arrays.toString(occupancy);
		case SMARTDOCK_RESTARTED:
		case POWER_ON_RESET:
			return type.toString();
		case SPECTRUM:
			return type + " (" + spectrum.length + " points)";
		default:
			// A family's own value says itself best through its of(Event); without text, the values.
			return type + " " + (message != null ? message
					: detail != null ? detail.toString() : values != null ? java.util.Arrays.toString(values) : "");
		}
	}
}
