/** The states, events and values of the C ABI (include/shimmer_host_core.h), as TypeScript types. */


/** A protocol's state: `LogAndStreamProtocol.state`, and STATE_CHANGED's `state`. */
export const State = {
  DISCONNECTED: 0,
  /** The handshake is in progress. */
  CONNECTING: 1,
  /** Configured, not streaming. */
  READY: 2,
  STARTING: 3,
  STREAMING: 4,
  STOPPING: 5,
  FAILED: 6,
  /** The data-rate test is running (`LogAndStreamProtocol.startDataRateTest`). */
  TESTING: 7,
  /** A configuration is being written and read back (`LogAndStreamProtocol.setSamplingRate`). */
  CONFIGURING: 8,
  /** The factory test is running (`LogAndStreamProtocol.startFactoryTest`). */
  FACTORY_TESTING: 9,
  /** An SD file is downloading (`LogAndStreamProtocol.sdDownload`). */
  TRANSFERRING: 10,
} as const;
export type State = (typeof State)[keyof typeof State];

/** The kinds of event, as the C ABI numbers them. */
export const EventType = {
  /** The state changed; see `state`. */
  STATE_CHANGED: 1,
  /** The handshake finished: the device is configured and ready to stream; or an SD data file's
   * header was read. The channels are known from now on. See `message`. */
  INITIALISED: 2,
  /** One decoded data packet, or SD data file record; see `values` and `packet`. */
  SAMPLE: 3,
  /** The protocol failed, for instance a command timed out; see `message`. */
  ERROR: 4,
  /** Bytes were dropped, or something was ignored, for information; see `message`. */
  DISCARDED: 5,
  /** The host reported that the link to the device was lost; see `message` for why. */
  LINK_LOST: 6,
  /** The data-rate test so far, every 250 ms while it measures; see `dataRate`. */
  DATA_RATE_PROGRESS: 7,
  /** How the data-rate test ended; every test ends with exactly one. See `dataRate`, and `message`
   * for the figures or why it ended early. */
  DATA_RATE_RESULT: 8,
  /** How a configuration write ended; every write ends with exactly one. `values`: complete (1 if
   * every change was written, else 0) and the sampling rate afterwards (Hz); `message`: what was
   * written, or why not. */
  CONFIGURATION_RESULT: 9,
  /** The battery, from every reply to GET_VBATT: the handshake's, one a minute after, and
   * `LogAndStreamProtocol.readBattery`'s. See `battery`, and `message` for a summary. */
  BATTERY: 10,
  /** The device's status, from every reply to GET_STATUS (one whenever a READY link has been quiet
   * for 5 s, and `LogAndStreamProtocol.readStatus`'s), and whenever the device pushes it unasked (a
   * dock, the button). See `status`, and `message` for a summary. */
  STATUS: 11,
  /** The device's clock, from the reply to `LogAndStreamProtocol.readRealTimeClock`; see
   * `realTimeClockMs`. */
  REAL_TIME_CLOCK: 12,
  /** How `LogAndStreamProtocol.startLogging` or `stopLogging` ended; each ends with exactly one.
   * `values`: complete (1 if the device acknowledged the command, else 0) and start (1 for a start,
   * 0 for a stop); `message`: what happened. An acknowledged start does not say the device logs:
   * its STATUS does. */
  LOGGING_RESULT: 13,
  /** How `LogAndStreamProtocol.startFactoryTest` ended, and the device's report; each test ends with
   * exactly one. See `factoryTest`; `values`: its five, as the C ABI gives them; `message`: the
   * report. */
  FACTORY_TEST_RESULT: 14,
  /** The factory test's report as it comes (C ABI 27): `message` is the next part the protocol
   * collected (the TEST START line whole, then the text as it arrives, without bytes that are not
   * text). Joined in order, the parts are FACTORY_TEST_RESULT's report, which follows them. */
  FACTORY_TEST_REPORT_TEXT: 42,
  /** How `LogAndStreamProtocol.readBluetoothModuleVersion`, `toggleLed` or `updateSdLogConfig`
   * ended; each ends with exactly one. `values`: complete (1 if the device answered, else 0) and the
   * command's opcode (0xA1, 0x06 or 0x9C); `message`: the Bluetooth module's version text for a
   * version read that is complete, otherwise what happened, or why not. */
  COMMAND_RESULT: 15,
  /** How an SD card call ended (`LogAndStreamProtocol.sdFreeSpace`, `sdListDirectory`,
   * `sdFileInfo`, `sdDelete` or `sdDownload`); each ends with exactly one. See `sd`, and `message`
   * for what happened, or why not. */
  SD_RESULT: 16,
  /** A download's verified bytes, in order; see `offset` and `bytes`. */
  SD_DATA: 17,
  /** How `LogAndStreamProtocol.readNames`, `writeNames` or `restoreStockNames` ended; each ends
   * with exactly one. See `names`, and `message` for what was read, or why not. */
  NAMES_RESULT: 18,
  /** The bytes `DockProtocol.readExpansionBoardMemory` read, just before its DOCK_RESULT; see
   * `offset` and `bytes`. */
  EXPANSION_BOARD_MEMORY: 19,
  /** How a `DockProtocol` request ended; see `dock`. */
  DOCK_RESULT: 20,
  /** The docked calibration (C ABI 48), from `DockProtocol.readCalibrationFlags` and
   * `readCalibrationDump`, just before its DOCK_RESULT: the flags and the change count, and the
   * image in RAM (none for the flags alone); see `DockCalibrationDump.of(e)`. */
  CALIBRATION_DUMP: 61,
  /** Which of a base's slots hold a Shimmer, from `SmartDockProtocol.connect` and
   * `readOccupancy`, and when the base sends its slots unasked; see `occupancy`. */
  OCCUPANCY: 21,
  /** The slot a base routes to the Shimmer's UART, or none; see `activeSlot`. */
  ACTIVE_SLOT: 22,
  /** The base restarted, and routes no slot. */
  SMARTDOCK_RESTARTED: 23,
  /** How a `SmartDockProtocol` request ended; see `base`. */
  SMARTDOCK_RESULT: 24,
  /** How `LogAndStreamProtocol.probeEventChannel` or `setEventStream` ended; each ends with exactly
   * one. See `eventStream`, and `message` for what happened. */
  EVENT_STREAM_RESULT: 30,
  /** One record of the event channel, from a device this link opted in to
   * (`LogAndStreamProtocol.setEventStream`): the inputs' state, a button or TTL edge, or a loss. See
   * `record`, and `message` for what it says. */
  EVENT_RECORD: 31,
  /** The event channel's status, from the reply to `LogAndStreamProtocol.readEventChannelStatus`;
   * see `eventChannelStatus`, and `message` for a summary. */
  EVENT_CHANNEL_STATUS: 32,
  /** Whether the firmware records audio, from `LogAndStreamProtocol.probeAudio`; each probe ends
   * with exactly one. See `audioSupport`, and `message` for what happened. */
  AUDIO_SUPPORT: 33,
  /** The audio recorder's status, from the reply to `LogAndStreamProtocol.readAudioStatus`; see
   * `audioStatus`, and `message` for a summary. */
  AUDIO_STATUS: 34,
  /** A NeuroLynQ Span's radio settings, from `SpanProtocol.connect`, `readSettings` and
   * `writeSettings`; see `settings`. */
  SPAN_SETTINGS: 43,
  /** The energy a Span measured on each MHz from 2400 (`SpanProtocol.spectrumScan`); see
   * `spectrum`. */
  SPECTRUM: 44,
  /** A node's reading (RSP_DATA), as the Span received it; see `frame` and `nodeData`. */
  NODE_DATA: 45,
  /** A node's status (RSP_STATUS), as the Span received it; see `frame` and `nodeStatus`. */
  NODE_STATUS: 46,
  /** Any other radio frame addressed to the Span; see `frame`. */
  RADIO_FRAME: 47,
  /** The Span restarted, and holds the settings it stored. */
  POWER_ON_RESET: 48,
  /** How a `SpanProtocol` request ended; see `span`. */
  SPAN_RESULT: 49,
  /** InfoMem a NeuroLynQ node read (`NodeProtocol.readInfoMem`); see `offset` and `bytes`. */
  NODE_INFOMEM: 50,
  /** A NeuroLynQ node's radio settings, stored (InfoMem's) or live (the radio's own); see
   * `settings` and `stored`. */
  NODE_RADIO_SETTINGS: 51,
  /** How a `NodeProtocol` request ended; see `node`. */
  NODE_RESULT: 52,
  /** A Verisense node's storage INFO; see `storage`. */
  NODE_STORAGE_INFO: 53,
  /** A session of a node's directory; see `session`. */
  NODE_STORAGE_SESSION: 54,
  /** A session's files and their sizes; see `handle` and `files`. */
  NODE_STORAGE_FILES: 55,
  /** One READ window: the bytes that came in order, and what the window counted; see `window` and
   * `bytes`. */
  NODE_STORAGE_WINDOW: 56,
  /** After each window of a file read whole; see `progress`. */
  NODE_STORAGE_PROGRESS: 57,
  /** A download's plan; see `files`, `bytes` and `message` (`<stamp>/<mac folder>`). */
  NODE_STORAGE_PLAN: 58,
  /** A file read whole on its own (`readStorageFile`); see `handle`, `file` and `bytes`. */
  NODE_STORAGE_DATA: 59,
  /** A download's file, read whole and checked; see `index`, `path` and `bytes`. */
  NODE_STORAGE_FILE: 60,
} as const;
export type EventType = (typeof EventType)[keyof typeof EventType];

/** A record of named fields, in the order the library gives them: each a number or text, a flag 1
 * or 0. What the library's readers give: a file's records (`FileRecords`), a factory test report's
 * (`FactoryTestReport`) and a Verisense's payloads. */
export type FieldRecord = Readonly<Record<string, number | string>>;

/** How a factory test ended: FACTORY_TEST_RESULT's second value. */
export const FactoryTestOutcome = {
  /** The report's TEST END line came. */
  COMPLETE: 0,
  /** The device refused the test (a NACK): it does not run it while it is sensing. */
  REFUSED: 1,
  /** No ACK within 2 s: the command did not land. */
  UNANSWERED: 2,
  /** The report did not finish in time, or the protocol failed first. */
  INCOMPLETE: 3,
  LINK_LOST: 4,
} as const;
export type FactoryTestOutcome = (typeof FactoryTestOutcome)[keyof typeof FactoryTestOutcome];

/** The report's Overall Result line: FACTORY_TEST_RESULT's fourth value. */
export const FactoryTestVerdict = {
  /** No such line: the LED suites print none, nor does a report cut short. */
  NONE: 0,
  PASS: 1,
  FAIL: 2,
} as const;
export type FactoryTestVerdict = (typeof FactoryTestVerdict)[keyof typeof FactoryTestVerdict];

/** The name of a value of one of the objects above, e.g. `nameOf(State, 2)` is "READY". */
export function nameOf<T extends Record<string, number>>(values: T, value: number): keyof T & string {
  for (const [name, v] of Object.entries(values)) if (v === value) return name as keyof T & string;
  throw new RangeError(`${value} is not one of ${Object.keys(values).join(", ")}`);
}

/** The battery, as the Java driver's ShimmerBattStatusDetails reads GET_VBATT's reply. */
export interface Battery {
  readonly volts: number;
  /** The charge in percent; -1 if the reading is not a battery's (above 4.5 V). */
  readonly percent: number;
  /** The charger's status byte: 0xC0 suspended, 0x40 fully charged, 0x80 charging, 0x00 bad
   * battery. */
  readonly chargerStatus: number;
}

/** A setting a configuration has (`Configuration.settings`). */
export interface Setting {
  /** Its name, e.g. "gyro_range": the same in every release and binding. */
  readonly key: string;
  /** What the Java driver calls it, for display. */
  readonly label: string;
  /** Text (a name: `getText`, `setText`) rather than a number. */
  readonly isText: boolean;
  /** Why it can be read but not set; null if it can be set. */
  readonly readOnly: string | null;
  /** The values it takes where it is a choice; empty for a number or text. */
  readonly options: readonly SettingOption[];
}

/** One value a setting takes, with the Java driver's label for it. */
export interface SettingOption {
  readonly value: number;
  readonly label: string;
}

/**
 * One event, by its `type`: what every family's protocol gives, in the C ABI's terms. A family's
 * own values are read through that family, from the event: `DeviceStatus.of(e)`, `SdResult.of(e)`
 * and the rest from the package's `/logandstream`, `ActiveSlot.of(e)` and `SmartDockResult.of(e)`
 * from `/smartdock`, `RadioFrame.of(e)`, `SpanResult.of(e)` and the rest from `/neurolynq`. Each
 * gives the value for an event that carries it, and null for any other.
 */
export type Event =
  | { readonly type: typeof EventType.STATE_CHANGED; readonly state: State }
  | {
      readonly type: typeof EventType.SAMPLE;
      /** One value per channel, in the order of `channels`. */
      readonly values: Float64Array;
      /** The data packet as received, without its header and checksum, or the record as the SD
       * data file holds it. */
      readonly packet: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.DATA_RATE_PROGRESS;
      /** The seven figures, in the C ABI's order. */
      readonly values: Float64Array;
    }
  | {
      readonly type: typeof EventType.DATA_RATE_RESULT;
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.CONFIGURATION_RESULT;
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.LOGGING_RESULT;
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.COMMAND_RESULT;
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.BATTERY;
      readonly values: Float64Array;
      readonly battery: Battery;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.STATUS;
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.REAL_TIME_CLOCK;
      readonly values: Float64Array;
      /** The device's clock, in milliseconds since the Unix epoch, as the Java driver reads it. */
      readonly realTimeClockMs: number;
    }
  | {
      readonly type: typeof EventType.SD_RESULT;
      readonly values: Float64Array;
      /** A listing's entries, or the file a file's details describe: each its name and four values,
       * as the C ABI gives them. */
      readonly entries: readonly { readonly name: string; readonly values: Float64Array }[];
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.NAMES_RESULT;
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.SD_DATA;
      /** The offset, as the C ABI gives it. */
      readonly values: Float64Array;
      /** Where the bytes go in the file. */
      readonly offset: number;
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.EXPANSION_BOARD_MEMORY;
      /** The offset, as the C ABI gives it. */
      readonly values: Float64Array;
      /** The host offset the bytes were read from. */
      readonly offset: number;
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.DOCK_RESULT;
      /** The request and the outcome, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.CALIBRATION_DUMP;
      /** The flags and the change count, as the C ABI gives them. */
      readonly values: Float64Array;
      /** The image in RAM: its two length bytes and as many as they say, a calibration dump as the
       * card's file holds one; empty for the flags alone. */
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.OCCUPANCY;
      /** One per slot, 1 or 0, as the C ABI gives them. */
      readonly values: Float64Array;
      /** Whether each slot holds a Shimmer, slot 1 first. */
      readonly occupancy: boolean[];
    }
  | {
      readonly type: typeof EventType.ACTIVE_SLOT;
      /** The slot and the access, as the C ABI gives them; 0 and -1 for none. */
      readonly values: Float64Array;
    }
  | {
      readonly type: typeof EventType.SMARTDOCK_RESTARTED;
    }
  | {
      readonly type: typeof EventType.SMARTDOCK_RESULT;
      /** The request and the outcome, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.SPAN_SETTINGS;
      /** The channel, group, address and window in ticks, as the C ABI gives them. */
      readonly values: Float64Array;
    }
  | {
      readonly type: typeof EventType.SPECTRUM;
      /** 86 values in dBm, NaN for a point not measured, as the C ABI gives them. */
      readonly values: Float64Array;
      /** The energy on each MHz from 2400, in dBm; null for a point the Span could not measure. */
      readonly spectrum: (number | null)[];
    }
  | {
      readonly type: typeof EventType.NODE_DATA;
      /** The frame's seven values, then the reading's three, as the C ABI gives them. */
      readonly values: Float64Array;
      /** The frame's radio payload after its AM id, as the C ABI gives it. */
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.NODE_STATUS;
      /** The frame's seven values, then the status's four, as the C ABI gives them. */
      readonly values: Float64Array;
      /** The frame's radio payload after its AM id, as the C ABI gives it. */
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.RADIO_FRAME;
      /** The frame's seven values, as the C ABI gives them. */
      readonly values: Float64Array;
      /** The frame's radio payload after its AM id, as the C ABI gives it. */
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.POWER_ON_RESET;
    }
  | {
      readonly type: typeof EventType.SPAN_RESULT;
      /** The request and the outcome, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.NODE_INFOMEM;
      /** The offset, as the C ABI gives it. */
      readonly values: Float64Array;
      readonly offset: number;
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.NODE_RADIO_SETTINGS;
      /** The four settings, then 1 for stored or 0 for live, as the C ABI gives them. */
      readonly values: Float64Array;
      /** True for the settings InfoMem holds (what the node is set to), false for the radio's own. */
      readonly stored: boolean;
    }
  | {
      readonly type: typeof EventType.NODE_RESULT;
      /** The request and the outcome, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_INFO;
      readonly values: Float64Array;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_SESSION;
      readonly values: Float64Array;
      /** `<trial folder>/<session folder>`. */
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_FILES;
      /** The handle, then each file's number and size. */
      readonly values: Float64Array;
      readonly handle: number;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_WINDOW;
      readonly values: Float64Array;
      /** The bytes that came in order from `window.offset`. */
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_PROGRESS;
      readonly values: Float64Array;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_PLAN;
      /** The files and the bytes. */
      readonly values: Float64Array;
      readonly files: number;
      readonly bytes: number;
      /** `<stamp>/<mac folder>`, below the Backup root. */
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_DATA;
      /** The handle and the file. */
      readonly values: Float64Array;
      readonly handle: number;
      readonly file: number;
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_FILE;
      /** Its place in the plan, the handle, the file and its size. */
      readonly values: Float64Array;
      readonly index: number;
      readonly handle: number;
      readonly file: number;
      /** Its path below the Backup root: `<stamp>/<mac>/data/<trial>/<session>/<NNN>`. */
      readonly path: string;
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.FACTORY_TEST_RESULT;
      readonly values: Float64Array;
      /** The report. */
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.FACTORY_TEST_REPORT_TEXT;
      /** The report's next part. */
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.EVENT_STREAM_RESULT;
      /** Complete and enabled, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.EVENT_RECORD;
      /** The record's seven values, in the C ABI's order. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.EVENT_CHANNEL_STATUS;
      /** The status's ten values, in the C ABI's order. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.AUDIO_SUPPORT;
      /** 1 yes, 0 no, -1 not finished, as the C ABI gives it. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.AUDIO_STATUS;
      /** The status's twelve values, in the C ABI's order. */
      readonly values: Float64Array;
      readonly message: string;
    }
  | {
      readonly type:
        | typeof EventType.INITIALISED
        | typeof EventType.ERROR
        | typeof EventType.DISCARDED
        | typeof EventType.LINK_LOST;
      readonly message: string;
    };

/** @internal What a family's `of(event)` gives: its value for an event narrowed to one that carries
 * it, the value or null for any other. */
export type EventValue<E extends Event, K extends EventType, T> = E extends { readonly type: K } ? T : T | null;

/** @internal A family's `of(event)`: `read` gives its value from an event of one of `types`; null
 * for any other event. */
export function eventValue<K extends EventType, T>(
  types: readonly K[],
  read: (e: Extract<Event, { readonly type: K }>) => T,
): <E extends Event>(e: E) => EventValue<E, K, T> {
  return <E extends Event>(e: E) =>
    ((types as readonly EventType[]).includes(e.type) ? read(e as Event as Extract<Event, { readonly type: K }>) : null) as EventValue<E, K, T>;
}

/** What one call produced: the bytes to write to the device, one entry per write, and the events
 * to deliver, both in order. */
export interface Output {
  /** Each a copy, safe to keep, and backed by an ArrayBuffer of its own, as Web Bluetooth's and
   * Web Serial's writes need. */
  readonly writes: Uint8Array<ArrayBuffer>[];
  readonly events: Event[];
}

/** From BATTERY's three values, in the C ABI's order. */
export function batteryFrom(v: ArrayLike<number>): Battery {
  return { volts: v[0]!, percent: v[1]!, chargerStatus: v[2]! };
}

/** Milliseconds on a clock that never jumps, for the `monotonicMs` arguments. */
export function monotonicMs(): number {
  return Math.floor(performance.now());
}

/** Milliseconds since the Unix epoch, for the `wallMs` arguments. */
export function wallMs(): number {
  return Date.now();
}
