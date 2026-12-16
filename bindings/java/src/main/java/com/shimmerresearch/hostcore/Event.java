package com.shimmerresearch.hostcore;

/**
 * Something the protocol, an SD data file's reader, a {@link DockProtocol}, a
 * {@link SmartDockProtocol} or a {@link SpanProtocol} reports.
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
		/** The data-rate test so far, every 250 ms while it measures; see {@link #dataRate}. */
		DATA_RATE_PROGRESS,
		/**
		 * How the data-rate test ended; every test ends with exactly one. See {@link #dataRate}, and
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
		 * {@link LogAndStreamProtocol#readBattery}'s. See {@link #battery}, and {@link #message} for a
		 * summary.
		 */
		BATTERY,
		/**
		 * The device's status, from every reply to GET_STATUS (one whenever a READY link has been quiet
		 * for 5 s, and {@link LogAndStreamProtocol#readStatus}'s), and whenever the device pushes it
		 * unasked (a dock, the button). See {@link #status}, and {@link #message} for a summary.
		 */
		STATUS,
		/**
		 * The device's clock, from the reply to {@link LogAndStreamProtocol#readRealTimeClock}. See
		 * {@link #realTimeClockMs}.
		 */
		REAL_TIME_CLOCK,
		/**
		 * How {@link LogAndStreamProtocol#startLogging} or {@link LogAndStreamProtocol#stopLogging}
		 * ended; each ends with exactly one. {@link #values}: complete (1 if the device acknowledged the
		 * command, else 0) and start (1 for a start, 0 for a stop); {@link #message}: what happened. An
		 * acknowledged start does not say the device logs: its {@link #STATUS} does.
		 */
		LOGGING_RESULT,
		/**
		 * How {@link LogAndStreamProtocol#startFactoryTest} ended, and the device's report; each test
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
		 * How {@link LogAndStreamProtocol#readBluetoothModuleVersion},
		 * {@link LogAndStreamProtocol#toggleLed} or {@link LogAndStreamProtocol#updateSdLogConfig} ended;
		 * each ends with exactly one. {@link #values}: complete (1 if the device answered, else 0) and
		 * the command's opcode (0xA1, 0x06 or 0x9C); {@link #message}: the Bluetooth module's version
		 * text for a version read that is complete, otherwise what happened, or why not.
		 */
		COMMAND_RESULT,
		/**
		 * How an SD card call ended ({@link LogAndStreamProtocol#sdFreeSpace},
		 * {@link LogAndStreamProtocol#sdListDirectory}, {@link LogAndStreamProtocol#sdFileInfo},
		 * {@link LogAndStreamProtocol#sdDelete} or {@link LogAndStreamProtocol#sdDownload}); each ends
		 * with exactly one. See {@link #sd}, and {@link #message} for what happened, or why not.
		 */
		SD_RESULT,
		/** A download's verified bytes, in order: {@link #sdOffset} and {@link #packet}. */
		SD_DATA,
		/**
		 * How {@link LogAndStreamProtocol#readNames}, {@link LogAndStreamProtocol#writeNames} or
		 * {@link LogAndStreamProtocol#restoreStockNames} ended; each ends with exactly one. See
		 * {@link #names}, and {@link #message} for what was read, or why not.
		 */
		NAMES_RESULT,
		/**
		 * The bytes {@link DockProtocol#readExpansionBoardMemory} read, just before its
		 * {@link #DOCK_RESULT}: {@link #memoryOffset} and {@link #packet}.
		 */
		EXPANSION_BOARD_MEMORY,
		/** How a {@link DockProtocol} request ended; see {@link #dock}. */
		DOCK_RESULT,
		/**
		 * Which slots of a base hold a Shimmer, from {@link SmartDockProtocol#connect},
		 * {@link SmartDockProtocol#readOccupancy} and the slot lines a base sends unasked; see
		 * {@link #occupancy}.
		 */
		OCCUPANCY,
		/**
		 * The slot a base routes to the Shimmer's UART, or none, just before a slot change's or
		 * {@link SmartDockProtocol#readActiveSlot}'s {@link #BASE_RESULT}; see {@link #activeSlot}.
		 */
		ACTIVE_SLOT,
		/** The base restarted, and routes no slot. */
		BASE_RESTARTED,
		/** How a {@link SmartDockProtocol} request ended; see {@link #base}. */
		BASE_RESULT,
		/**
		 * How {@link LogAndStreamProtocol#probeEventChannel} or
		 * {@link LogAndStreamProtocol#setEventStream} ended (C ABI 22); each ends with exactly one. See
		 * {@link #eventStream}, and {@link #message} for what happened.
		 */
		EVENT_STREAM_RESULT,
		/**
		 * One record of the event channel, on a link that has opted in
		 * ({@link LogAndStreamProtocol#setEventStream}): the inputs' state at the opt-in first, then
		 * every button and TTL edge and every loss. See {@link #eventRecord}, and {@link #message} for
		 * what it says.
		 */
		EVENT_RECORD,
		/**
		 * The event channel's status, from the reply to
		 * {@link LogAndStreamProtocol#readEventChannelStatus}. See {@link #eventChannelStatus}, and
		 * {@link #message} for a summary.
		 */
		EVENT_CHANNEL_STATUS,
		/**
		 * How {@link LogAndStreamProtocol#probeAudio} ended; each ends with exactly one. See
		 * {@link #audioSupport}, and {@link #message} for what happened.
		 */
		AUDIO_SUPPORT,
		/**
		 * The audio recorder's status, from the reply to {@link LogAndStreamProtocol#readAudioStatus}.
		 * See {@link #audioStatus}, and {@link #message} for a summary.
		 */
		AUDIO_STATUS,
		/**
		 * A NeuroLynQ Span's radio settings (C ABI 41), from {@link SpanProtocol#connect},
		 * {@link SpanProtocol#readSettings} and {@link SpanProtocol#writeSettings}; see
		 * {@link #spanSettings}.
		 */
		SPAN_SETTINGS,
		/** The energy a Span measured on each MHz from 2400 ({@link SpanProtocol#spectrumScan}); see {@link #spectrum}. */
		SPECTRUM,
		/** A node's reading (RSP_DATA), as the Span received it; see {@link #frame} and {@link #nodeData}. */
		NODE_DATA,
		/** A node's status (RSP_STATUS), as the Span received it; see {@link #frame} and {@link #nodeStatus}. */
		NODE_STATUS,
		/** Any other radio frame addressed to the Span; see {@link #frame}. */
		RADIO_FRAME,
		/** The Span restarted, and holds the settings it stored. */
		POWER_ON_RESET,
		/** How a {@link SpanProtocol} request ended; see {@link #span}. */
		SPAN_RESULT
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
	public final LogAndStreamProtocol.State state;
	/**
	 * The text of INITIALISED, ERROR, DISCARDED, LINK_LOST, DATA_RATE_RESULT, CONFIGURATION_RESULT,
	 * LOGGING_RESULT and COMMAND_RESULT, BATTERY's and STATUS's summary, FACTORY_TEST_RESULT's
	 * report and FACTORY_TEST_REPORT_TEXT's part of it, and the text of EVENT_STREAM_RESULT, EVENT_RECORD, EVENT_CHANNEL_STATUS, AUDIO_SUPPORT
	 * and AUDIO_STATUS, and SPAN_RESULT's; null for others.
	 */
	public final String message;
	/**
	 * A SAMPLE's values, one per channel in the order of
	 * {@link LogAndStreamProtocol#getChannels()} or {@link SdDataFile#getChannels()}; the data-rate
	 * events' seven figures, as the C
	 * ABI gives them (see {@link #dataRate}); CONFIGURATION_RESULT's two; BATTERY's three and STATUS's
	 * eleven (nine before C ABI 22; see {@link #battery} and {@link #status}); REAL_TIME_CLOCK's one
	 * (see {@link #realTimeClockMs}); LOGGING_RESULT's and COMMAND_RESULT's two; FACTORY_TEST_RESULT's
	 * five; EVENT_STREAM_RESULT's two, EVENT_RECORD's seven, EVENT_CHANNEL_STATUS's ten,
	 * AUDIO_SUPPORT's one and AUDIO_STATUS's twelve (see {@link #eventStream}, {@link #eventRecord},
	 * {@link #eventChannelStatus}, {@link #audioSupport} and {@link #audioStatus}); SPAN_SETTINGS's
	 * four, SPECTRUM's 86 (NaN for a point not measured), the radio frame's seven for RADIO_FRAME,
	 * then the reading's three for NODE_DATA or the status's four for NODE_STATUS, and SPAN_RESULT's
	 * two (see {@link #spanSettings}, {@link #spectrum}, {@link #frame}, {@link #nodeData},
	 * {@link #nodeStatus} and {@link #span}); null for other events.
	 */
	public final double[] values;
	/**
	 * A SAMPLE's data packet as received, without its header and checksum, or its record as the SD
	 * data file holds it; an SD_DATA's and an EXPANSION_BOARD_MEMORY's bytes; the radio payload after
	 * its AM id of NODE_DATA, NODE_STATUS and RADIO_FRAME (their {@link RadioFrame#payload}); null for
	 * others.
	 */
	public final byte[] packet;
	/** DATA_RATE_PROGRESS's and DATA_RATE_RESULT's figures; null for others. */
	public final DataRate dataRate;
	/** BATTERY's; null for others. */
	public final Battery battery;
	/** STATUS's; null for others. */
	public final DeviceStatus status;
	/**
	 * REAL_TIME_CLOCK's: the device's clock, in milliseconds since the Unix epoch, as the Java driver
	 * reads it; null for others.
	 */
	public final Long realTimeClockMs;
	/** SD_RESULT's; null for others. */
	public final SdResult sd;
	/** SD_DATA's: where its bytes ({@link #packet}) go in the file; null for others. */
	public final Long sdOffset;
	/** NAMES_RESULT's; null for others. */
	public final NamesResult names;
	/** EXPANSION_BOARD_MEMORY's: the host offset its bytes ({@link #packet}) were read from; null for others. */
	public final Integer memoryOffset;
	/** DOCK_RESULT's; null for others. */
	public final DockResult dock;
	/** OCCUPANCY's: whether each slot holds a Shimmer, slot 1 first; null for others. */
	public final boolean[] occupancy;
	/** ACTIVE_SLOT's: the slot routed, or null for none (and for other events). */
	public final ActiveSlot activeSlot;
	/** BASE_RESULT's; null for others. */
	public final BaseResult base;
	/** EVENT_STREAM_RESULT's; null for others. */
	public final EventStreamResult eventStream;
	/** EVENT_RECORD's; null for others. */
	public final EventRecord eventRecord;
	/** EVENT_CHANNEL_STATUS's; null for others. */
	public final EventChannelStatus eventChannelStatus;
	/**
	 * AUDIO_SUPPORT's: whether the firmware records audio, or null if the probe could not finish (the
	 * link lost, the protocol failed); null for others.
	 */
	public final Boolean audioSupport;
	/** AUDIO_STATUS's; null for others. */
	public final AudioStatus audioStatus;
	/** SPAN_SETTINGS's; null for others. */
	public final SpanSettings spanSettings;
	/**
	 * SPECTRUM's: the energy on each MHz from 2400, in dBm, 86 points; null for a point the Span could
	 * not measure. Null for other events.
	 */
	public final Double[] spectrum;
	/** NODE_DATA's, NODE_STATUS's and RADIO_FRAME's: the frame as the Span received it; null for others. */
	public final RadioFrame frame;
	/** NODE_DATA's; null for others. */
	public final NodeData nodeData;
	/** NODE_STATUS's; null for others. */
	public final NodeStatus nodeStatus;
	/** SPAN_RESULT's; null for others. */
	public final SpanResult span;

	Event(Type type, LogAndStreamProtocol.State state, String message, double[] values, byte[] packet) {
		this(type, state, message, values, packet, null, null);
	}

	Event(Type type, LogAndStreamProtocol.State state, String message, double[] values, byte[] packet,
			DataRate dataRate) {
		this(type, state, message, values, packet, dataRate, null);
	}

	Event(Type type, LogAndStreamProtocol.State state, String message, double[] values, byte[] packet,
			DataRate dataRate, SdResult sd) {
		this.type = type;
		this.state = state;
		this.message = message;
		this.values = values;
		this.packet = packet;
		this.dataRate = dataRate;
		this.battery = type == Type.BATTERY ? new Battery(values) : null;
		this.status = type == Type.STATUS ? new DeviceStatus(values) : null;
		this.realTimeClockMs = type == Type.REAL_TIME_CLOCK ? Long.valueOf((long) values[0]) : null;
		this.sd = sd;
		this.sdOffset = type == Type.SD_DATA ? Long.valueOf((long) values[0]) : null;
		this.names = type == Type.NAMES_RESULT ? new NamesResult(values, message) : null;
		this.memoryOffset = type == Type.EXPANSION_BOARD_MEMORY ? Integer.valueOf((int) values[0]) : null;
		this.dock = type == Type.DOCK_RESULT ? new DockResult(values, message) : null;
		this.occupancy = type == Type.OCCUPANCY ? occupancyOf(values) : null;
		this.activeSlot = type == Type.ACTIVE_SLOT ? ActiveSlot.of(values) : null;
		this.base = type == Type.BASE_RESULT ? new BaseResult(values, message) : null;
		this.eventStream = type == Type.EVENT_STREAM_RESULT ? new EventStreamResult(values, message) : null;
		this.eventRecord = type == Type.EVENT_RECORD ? new EventRecord(values, message) : null;
		this.eventChannelStatus = type == Type.EVENT_CHANNEL_STATUS ? new EventChannelStatus(values, message) : null;
		this.audioSupport = type == Type.AUDIO_SUPPORT && values[0] >= 0 ? Boolean.valueOf(values[0] != 0) : null;
		this.audioStatus = type == Type.AUDIO_STATUS ? new AudioStatus(values, message) : null;
		this.spanSettings = type == Type.SPAN_SETTINGS ? SpanSettings.of(values) : null;
		this.spectrum = type == Type.SPECTRUM ? spectrumOf(values) : null;
		boolean radio = type == Type.NODE_DATA || type == Type.NODE_STATUS || type == Type.RADIO_FRAME;
		this.frame = radio ? new RadioFrame(values, packet) : null;
		this.nodeData = type == Type.NODE_DATA ? new NodeData(values) : null;
		this.nodeStatus = type == Type.NODE_STATUS ? new NodeStatus(values) : null;
		this.span = type == Type.SPAN_RESULT ? new SpanResult(values, message) : null;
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
		case DATA_RATE_PROGRESS:
			return type + " " + dataRate;
		case REAL_TIME_CLOCK:
			return type + " " + realTimeClockMs;
		case OCCUPANCY:
			return type + " " + java.util.Arrays.toString(occupancy);
		case ACTIVE_SLOT:
			return type + " " + (activeSlot == null ? "none" : activeSlot.toString());
		case BASE_RESTARTED:
		case POWER_ON_RESET:
			return type.toString();
		case SPAN_SETTINGS:
			return type + " " + spanSettings;
		case SPECTRUM:
			return type + " (" + spectrum.length + " points)";
		case NODE_DATA:
			return type + " " + nodeData + "; " + frame;
		case NODE_STATUS:
			return type + " " + nodeStatus + "; " + frame;
		case RADIO_FRAME:
			return type + " " + frame;
		default:
			return type + " " + message;
		}
	}
}
