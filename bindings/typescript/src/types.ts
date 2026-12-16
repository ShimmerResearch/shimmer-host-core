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
  /** Which of a base's slots hold a Shimmer, from `SmartDockProtocol.connect` and
   * `readOccupancy`, and when the base sends its slots unasked; see `occupancy`. */
  OCCUPANCY: 21,
  /** The slot a base routes to the Shimmer's UART, or none; see `activeSlot`. */
  ACTIVE_SLOT: 22,
  /** The base restarted, and routes no slot. */
  BASE_RESTARTED: 23,
  /** How a `SmartDockProtocol` request ended; see `base`. */
  BASE_RESULT: 24,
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

/** What a `DockProtocol` call asked, by the C ABI's fixed codes (SHIMMER_DOCK_REQUEST_). */
export const DockRequest = {
  READ_BATTERY: 0,
  READ_REAL_TIME_CLOCK: 1,
  SET_REAL_TIME_CLOCK: 2,
  READ_CONFIGURATION: 3,
  WRITE_CONFIGURATION: 4,
  READ_EXPANSION_BOARD_MEMORY: 5,
  WRITE_EXPANSION_BOARD_MEMORY: 6,
  READ_BLUETOOTH_MODULE_VERSION: 7,
  READ_CLOCK_SET_TIME: 8,
  WRITE_EXPANSION_BOARD_ID: 9,
  ENTER_BOOTLOADER: 10,
} as const;
export type DockRequest = (typeof DockRequest)[keyof typeof DockRequest];

/** How it ended, by the C ABI's fixed codes (SHIMMER_DOCK_). */
export const DockOutcome = {
  COMPLETE: 0,
  /** BAD_CMD: the device does not take that component and property. */
  BAD_COMMAND: 1,
  /** BAD_ARG: it takes that property with another length or argument. */
  BAD_ARGUMENT: 2,
  /** BAD_CRC: it received the request damaged; asking again may work. */
  BAD_CRC: 3,
  /** No reply within 500 ms. */
  UNANSWERED: 4,
  /** The reply's own CRC failed. */
  DAMAGED_REPLY: 5,
  /** The reply does not hold what its property holds. */
  MALFORMED_REPLY: 6,
  /** The link was lost, or the protocol failed, first. */
  UNFINISHED: 7,
} as const;
export type DockOutcome = (typeof DockOutcome)[keyof typeof DockOutcome];

/** How a `DockProtocol` request ended: every call but `connect` and `startFactoryTest` ends with
 * exactly one, in the order the calls were made. */
export interface DockResult {
  readonly request: DockRequest;
  readonly outcome: DockOutcome;
  readonly complete: boolean;
  /** What was done, or why not; for a complete READ_BLUETOOTH_MODULE_VERSION, the module's own text
   * (empty if the firmware has none). */
  readonly message: string;
}

/** From DOCK_RESULT's two values, in the C ABI's order. */
export function dockResultFrom(v: ArrayLike<number>, message: string): DockResult {
  const outcome = v[1] as DockOutcome;
  return { request: v[0] as DockRequest, outcome, complete: outcome === DockOutcome.COMPLETE, message };
}

/** What a `SmartDockProtocol` call asked, by the C ABI's fixed codes (SHIMMER_BASE_REQUEST_). */
export const BaseRequest = {
  READ_OCCUPANCY: 0,
  READ_ACTIVE_SLOT: 1,
  SELECT_SLOT: 2,
  DISCONNECT_ALL_SLOTS: 3,
} as const;
export type BaseRequest = (typeof BaseRequest)[keyof typeof BaseRequest];

/** How it ended, by the C ABI's fixed codes (SHIMMER_BASE_). */
export const BaseOutcome = {
  COMPLETE: 0,
  /** The base answered E. */
  REFUSED: 1,
  /** No answer within 1000 ms, or 10000 ms for a slot change. */
  UNANSWERED: 2,
  /** The answer does not hold what it holds. */
  MALFORMED_REPLY: 3,
  /** A slot change the base answered with another slot, or none. */
  OTHER_SLOT: 4,
  /** The link was lost, or the protocol failed, first. */
  UNFINISHED: 5,
} as const;
export type BaseOutcome = (typeof BaseOutcome)[keyof typeof BaseOutcome];

/** How a slot is routed to the Shimmer's UART, by the C ABI's fixed codes (SHIMMER_SLOT_): with its
 * SD card, the host sees the card as a USB drive too. */
export const SlotAccess = {
  WITHOUT_SD_CARD: 0,
  WITH_SD_CARD: 1,
} as const;
export type SlotAccess = (typeof SlotAccess)[keyof typeof SlotAccess];

/** How a `SmartDockProtocol` request ended: every call but `connect` ends with exactly one, in the
 * order the calls were made. */
export interface BaseResult {
  readonly request: BaseRequest;
  readonly outcome: BaseOutcome;
  readonly complete: boolean;
  /** What was done, or why not. */
  readonly message: string;
}

/** From BASE_RESULT's two values, in the C ABI's order. */
export function baseResultFrom(v: ArrayLike<number>, message: string): BaseResult {
  const outcome = v[1] as BaseOutcome;
  return { request: v[0] as BaseRequest, outcome, complete: outcome === BaseOutcome.COMPLETE, message };
}

/** The slot a base routes to the Shimmer's UART, numbered from 1. */
export interface ActiveSlot {
  readonly slot: number;
  readonly access: SlotAccess;
}

/** From ACTIVE_SLOT's two values: null for none (0 and -1). */
export function activeSlotFrom(v: ArrayLike<number>): ActiveSlot | null {
  return v[0] ? { slot: v[0], access: v[1] as SlotAccess } : null;
}

/** What a `SpanProtocol` call asked, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_REQUEST_). */
export const SpanRequest = {
  READ_SETTINGS: 0,
  WRITE_SETTINGS: 1,
  SPECTRUM_SCAN: 2,
  SEND: 3,
  REQUEST_DATA: 4,
  REQUEST_STATUS: 5,
  START_RECORDING: 6,
  STOP_RECORDING: 7,
  STOP_ALL: 8,
  TEST_COMMAND: 9,
  SYNC: 10,
} as const;
export type SpanRequest = (typeof SpanRequest)[keyof typeof SpanRequest];

/** How it ended, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_SPAN_). */
export const SpanOutcome = {
  COMPLETE: 0,
  /** The Span answered BAD_CMD to the last try. */
  BAD_COMMAND: 1,
  /** The Span answered BAD_ARG to the last try. */
  BAD_ARGUMENT: 2,
  /** The Span answered BAD_CRC to the last try. */
  BAD_CRC: 3,
  /** No reply to the last try within 2000 ms, or no answer from the node within 2000 ms. */
  UNANSWERED: 4,
  /** Not used: a damaged frame ends no request. */
  DAMAGED_REPLY: 5,
  /** A reply that does not hold what its property holds. */
  MALFORMED_REPLY: 6,
  /** The link was lost, or the protocol failed, first. */
  UNFINISHED: 7,
  /** Called before READY, or with an argument the Span or the nodes do not take: nothing was sent. */
  NOT_SENT: 8,
  /** A settings write the Span acknowledged and read back otherwise. */
  NOT_APPLIED: 9,
} as const;
export type SpanOutcome = (typeof SpanOutcome)[keyof typeof SpanOutcome];

/** A radio command's destination for every node at once. */
export const SPAN_BROADCAST = 0xffff;

/** How a `SpanProtocol` request ended: every call but `connect` ends with exactly one, in the order
 * the calls were made. */
export interface SpanResult {
  readonly request: SpanRequest;
  readonly outcome: SpanOutcome;
  readonly complete: boolean;
  /** What was done, or why not. */
  readonly message: string;
}

/** From SPAN_RESULT's two values, in the C ABI's order. */
export function spanResultFrom(v: ArrayLike<number>, message: string): SpanResult {
  const outcome = v[1] as SpanOutcome;
  return { request: v[0] as SpanRequest, outcome, complete: outcome === SpanOutcome.COMPLETE, message };
}

/** Which kind of NeuroLynQ node answered, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_NODE_KIND_). */
export const NodeKind = {
  /** A ShimmerGQ (hardware 57, or 56 long range), in its dock. */
  SHIMMER_GQ: 1,
  /** A Verisense running NeuroLynQ's node firmware (hardware 61 to 68), over USB. */
  VERISENSE: 2,
} as const;
export type NodeKind = (typeof NodeKind)[keyof typeof NodeKind];

/** What a `NodeProtocol` call asked, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_NODE_REQUEST_). */
export const NodeRequest = {
  READ_BATTERY: 0,
  READ_REAL_TIME_CLOCK: 1,
  SET_REAL_TIME_CLOCK: 2,
  READ_CLOCK_SET_TIME: 3,
  READ_INFOMEM: 4,
  WRITE_INFOMEM: 5,
  READ_RADIO_SETTINGS: 6,
  READ_LIVE_RADIO_SETTINGS: 7,
  WRITE_RADIO_SETTINGS: 8,
  SET_LED: 9,
  ENTER_BOOTLOADER: 10,
  READ_STORAGE_INFO: 11,
  READ_STORAGE_SESSION: 12,
  READ_STORAGE_FILES: 13,
  LIST_STORAGE: 14,
  READ_STORAGE_WINDOW: 15,
  READ_STORAGE_FILE: 16,
  DOWNLOAD_STORAGE: 17,
  ERASE_STORAGE: 18,
  FORMAT_STORAGE: 19,
} as const;
export type NodeRequest = (typeof NodeRequest)[keyof typeof NodeRequest];

/** How it ended, by the C ABI's fixed codes (SHIMMER_NEUROLYNQ_NODE_); 0 to 8 as a `SpanOutcome`. */
export const NodeOutcome = {
  COMPLETE: 0,
  /** The node answered BAD_CMD: it does not take that component and property. */
  BAD_COMMAND: 1,
  /** The node answered BAD_ARG: it takes that property with another length or argument. */
  BAD_ARGUMENT: 2,
  /** The node answered BAD_CRC: it received the request damaged. */
  BAD_CRC: 3,
  /** No reply within 500 ms. */
  UNANSWERED: 4,
  /** A frame whose CRC failed came while the reply was awaited. */
  DAMAGED_REPLY: 5,
  /** A reply that does not hold what its property holds. */
  MALFORMED_REPLY: 6,
  /** The link was lost, or the protocol failed, first. */
  UNFINISHED: 7,
  /** Called before READY, or with an argument the node does not take: nothing was sent. */
  NOT_SENT: 8,
  /** A write the node acknowledged and read back otherwise. */
  NOT_STORED: 9,
  /** A download that may not run, or a file it read that is not to be published (the storage's
   * state, a folder name the node gave, a file that fails its check); the message says which. */
  REFUSED: 10,
  /** A file that could not be read whole: the node sizes it otherwise, cannot read a page, or sent
   * nothing usable six windows running. */
  READ_FAILED: 11,
} as const;
export type NodeOutcome = (typeof NodeOutcome)[keyof typeof NodeOutcome];

/** `NodeProtocol.setLed`'s states: bit 1 the host holds the LED, bit 0 its state. */
export const NodeLed = {
  /** Hands the LED back to the node's own indication. */
  RELEASE: 0,
  HOLD_OFF: 2,
  HOLD_ON: 3,
} as const;
export type NodeLed = (typeof NodeLed)[keyof typeof NodeLed];

/** How a `NodeProtocol` request ended: every call but `connect` ends with exactly one, in the order
 * made. */
export interface NodeResult {
  readonly request: NodeRequest;
  readonly outcome: NodeOutcome;
  readonly complete: boolean;
  /** What was done, or why not. */
  readonly message: string;
}

/** `NodeProtocol.eraseStorage`'s scopes: session `handle`, every session up to and including it,
 * or every one. */
export const NodeStorageErase = { ONE: 0, UP_TO: 1, ALL: 2 } as const;
export type NodeStorageErase = (typeof NodeStorageErase)[keyof typeof NodeStorageErase];

/** `NodeProtocol.formatStorage`'s modes: QUICK retires every session at once, FULL erases every
 * good block as well. */
export const NodeStorageFormat = { QUICK: 0, FULL: 1 } as const;
export type NodeStorageFormat = (typeof NodeStorageFormat)[keyof typeof NodeStorageFormat];

/** A Verisense node's storage, as INFO gives it: NODE_STORAGE_INFO's 18 values, in order. */
export interface NodeStorageInfo {
  readonly layoutVersion: number;
  /** 0 unformatted, 1 stock Verisense data, 2 ready, 3 logging, 4 formatting, 5 NAND error,
   * 6 checking. */
  readonly state: number;
  /** Bit 0 a session open, 1 directory full, 2 storage full, 3 logging refused, 4 orphaned. */
  readonly flags: number;
  /** 0 unknown, 1 TC58, 2 W25N. */
  readonly part: number;
  readonly pageBytes: number;
  readonly pagesPerBlock: number;
  readonly blocks: number;
  readonly badBlocks: number;
  readonly capacityKib: number;
  readonly usedKib: number;
  readonly sessions: number;
  readonly maxSessions: number;
  readonly generation: number;
  /** A full format's progress, 0 to 100. */
  readonly formatPercent: number;
  /** Data bytes in one READ frame. */
  readonly readFrameMax: number;
  /** The most one READ may ask for. */
  readonly readMax: number;
  readonly droppedRecords: number;
  readonly nandErrors: number;
}

export function nodeStorageInfoFrom(v: ArrayLike<number>): NodeStorageInfo {
  const n = (i: number) => v[i]!;
  return {
    layoutVersion: n(0),
    state: n(1),
    flags: n(2),
    part: n(3),
    pageBytes: n(4),
    pagesPerBlock: n(5),
    blocks: n(6),
    badBlocks: n(7),
    capacityKib: n(8),
    usedKib: n(9),
    sessions: n(10),
    maxSessions: n(11),
    generation: n(12),
    formatPercent: n(13),
    readFrameMax: n(14),
    readMax: n(15),
    droppedRecords: n(16),
    nandErrors: n(17),
  };
}

/** A session of a node's directory: NODE_STORAGE_SESSION's values and text. */
export interface NodeStorageSession {
  /** The sessions the node holds. */
  readonly total: number;
  /** This one's index among them, oldest first. */
  readonly index: number;
  /** Stable across reboots: what the files, a READ and an erase take. */
  readonly handle: number;
  readonly state: number;
  readonly flags: number;
  /** The session number the host started it with, which each file's header holds. */
  readonly dbSession: number;
  /** The session folder's NNN. */
  readonly folder: number;
  readonly fileCount: number;
  readonly totalBytes: number;
  /** `<trialName>_<configTime>`. */
  readonly trialFolder: string;
  /** `<shimmerName>-<NNN>`. */
  readonly sessionFolder: string;
}

export function nodeStorageSessionFrom(v: ArrayLike<number>, text: string): NodeStorageSession {
  const slash = text.indexOf("/");
  return {
    total: v[0]!,
    index: v[1]!,
    handle: v[2]!,
    state: v[3]!,
    flags: v[4]!,
    dbSession: v[5]!,
    folder: v[6]!,
    fileCount: v[7]!,
    totalBytes: v[8]!,
    trialFolder: text.slice(0, slash),
    sessionFolder: text.slice(slash + 1),
  };
}

/** One file of a session. */
export interface NodeStorageFile {
  /** Its number, the NNN of its name. */
  readonly file: number;
  readonly size: number;
}

/** What one READ window came to: NODE_STORAGE_WINDOW's values. */
export interface NodeStorageWindow {
  readonly handle: number;
  readonly file: number;
  readonly offset: number;
  /** Every byte asked for came, the END counted them and its CRC-32 agrees. */
  readonly complete: boolean;
  /** The END's CRC-32 is not the bytes': none of them is to be kept. */
  readonly crcMismatch: boolean;
  readonly duplicates: number;
  /** Frames past a gap, not kept. */
  readonly pastGap: number;
  /** Frames whose `$` CRC failed. */
  readonly badFrames: number;
  /** The END, if it came. */
  readonly end: { bytesSent: number; fileSize: number; crc32: number; status: number } | null;
}

export function nodeStorageWindowFrom(v: ArrayLike<number>): NodeStorageWindow {
  return {
    handle: v[0]!,
    file: v[1]!,
    offset: v[2]!,
    complete: v[3] === 1,
    crcMismatch: v[4] === 1,
    duplicates: v[5]!,
    pastGap: v[6]!,
    badFrames: v[7]!,
    end: v[8] === 1 ? { bytesSent: v[9]!, fileSize: v[10]!, crc32: v[11]!, status: v[12]! } : null,
  };
}

/** After each window of a file read whole: the file's bytes so far, and the download's. */
export interface NodeStorageProgress {
  readonly handle: number;
  readonly file: number;
  readonly fileBytes: number;
  readonly fileSize: number;
  /** For a download, all its files' bytes so far; the file's, read on its own. */
  readonly bytes: number;
  readonly total: number;
}

/** From NODE_RESULT's two values, in the C ABI's order. */
export function nodeResultFrom(v: ArrayLike<number>, message: string): NodeResult {
  const outcome = v[1] as NodeOutcome;
  return { request: v[0] as NodeRequest, outcome, complete: outcome === NodeOutcome.COMPLETE, message };
}

/** A Span's radio settings: its 802.15.4 channel (11 to 26), its group (PAN identifier), its own
 * address (0 for a Span), and the window each node's slot lasts, in ticks of 32768 Hz. */
export interface SpanSettings {
  readonly channel: number;
  readonly group: number;
  readonly address: number;
  readonly windowTicks: number;
}

/** From SPAN_SETTINGS's four values, in the C ABI's order. */
export function spanSettingsFrom(v: ArrayLike<number>): SpanSettings {
  return { channel: v[0]!, group: v[1]!, address: v[2]!, windowTicks: v[3]! };
}

/** A radio frame addressed to the Span, as it received it. */
export interface RadioFrame {
  readonly destination: number;
  readonly source: number;
  /** The radio payload's first byte: what it is (GET_DATA 0x9A to UART_COMMAND 0xA1). */
  readonly am: number;
  /** The received signal strength as the Span's radio gives it, signed. */
  readonly rssiRaw: number;
  /** The same in dBm: the raw value less 45, as the NeuroLynQ application reads it. */
  readonly rssiDbm: number;
  /** When the read that ended the frame was passed in, on each clock. */
  readonly monotonicMs: number;
  readonly wallMs: number;
  /** The radio payload after its AM id. */
  readonly payload: Uint8Array<ArrayBuffer>;
}

/** From a radio event's first seven values and its bytes. */
export function radioFrameFrom(v: ArrayLike<number>, payload: Uint8Array<ArrayBuffer>): RadioFrame {
  return {
    destination: v[0]!,
    source: v[1]!,
    am: v[2]!,
    rssiRaw: v[3]!,
    rssiDbm: v[4]!,
    monotonicMs: v[5]!,
    wallMs: v[6]!,
    payload,
  };
}

/** A node's reading (RSP_DATA): its GSR range (0 to 3) and ADC value, and its heart rate in beats
 * a minute, or null if it has none. */
export interface NodeData {
  readonly gsrRange: number;
  readonly gsrAdc: number;
  readonly heartRate: number | null;
}

/** From NODE_DATA's values after the frame's seven. */
export function nodeDataFrom(v: ArrayLike<number>): NodeData {
  const hr = v[9]!;
  return { gsrRange: v[7]!, gsrAdc: v[8]!, heartRate: hr < 0 ? null : hr };
}

/** A node's status (RSP_STATUS): its status bits, its battery as the ADC reads it, its charger, and
 * the KiB its sessions hold, or null if it sent none. The firmware's name for that field is free
 * space, but both firmwares send the used space. */
export interface NodeStatus {
  readonly status: number;
  readonly batteryAdc: number;
  readonly charger: number;
  readonly usedKib: number | null;
}

/** From NODE_STATUS's values after the frame's seven. */
export function nodeStatusFrom(v: ArrayLike<number>): NodeStatus {
  const used = v[10]!;
  return { status: v[7]!, batteryAdc: v[8]!, charger: v[9]!, usedKib: used < 0 ? null : used };
}

/** A base's versions, as it answers SDV$: its hardware is 1 for a Base15, 2 for a Base6. */
export interface BaseVersion {
  readonly hardware: number;
  readonly firmwareIdentifier: number;
  readonly major: number;
  readonly minor: number;
  readonly internal: number;
}

/** The device's four names, as the C ABI numbers them (SHIMMER_NAME_). */
export const NameField = {
  /** The Bluetooth Classic name's prefix. */
  BT_CLASSIC: 0,
  /** The BLE name's prefix. */
  BLE: 1,
  /** The USB product name's prefix. */
  USB_PRODUCT: 2,
  /** The USB manufacturer, as it is. */
  USB_MANUFACTURER: 3,
} as const;
export type NameField = (typeof NameField)[keyof typeof NameField];

/** The four names, each a prefix the device completes with its MAC's last four hex digits but the
 * manufacturer. */
export interface Names {
  readonly btClassic: string;
  readonly ble: string;
  readonly usbProduct: string;
  readonly usbManufacturer: string;
}

/** The name record as last read: its names as far as they could be read, and whether the firmware
 * takes it (it uses its stock names otherwise). */
export interface NameRecord extends Names {
  readonly valid: boolean;
}

/** How a names read or write ended. */
export interface NamesResult {
  /** 0x69 for a read, 0x67 for a write. */
  readonly command: number;
  /** A read answered; a write read back as written. */
  readonly complete: boolean;
  /** Whether the record read (or read back) is valid; null if none was read. */
  readonly valid: boolean | null;
  readonly message: string;
}

/** The SD card's commands: an SD result's `command`. */
export const SdCommand = {
  FREE_SPACE: 0xc8,
  LIST_DIRECTORY: 0xcc,
  FILE_INFO: 0xc2,
  DELETE: 0xca,
  DOWNLOAD: 0xc4,
} as const;
export type SdCommand = (typeof SdCommand)[keyof typeof SdCommand];

/** A file or directory on the card: a listing's entry, or a file's details. */
export interface SdEntry {
  /** Its name in a listing; its path for a file's details. */
  readonly name: string;
  readonly directory: boolean;
  /** It cannot be opened by its name: the card cut it at 64 characters, or it is a name no file on
   * a host can have (`..`, a `/`, a `\` or a `:` in it, and the like), which only a device that is
   * not what it says sends. */
  readonly nameTruncated: boolean;
  readonly size: number;
  /** When it was last written, in milliseconds since the Unix epoch (the card's FAT date and time
   * read as UTC); 0 if it has none. */
  readonly modifiedMs: number;
}

/** How an SD card call ended. */
export interface SdResult {
  readonly command: SdCommand;
  /** The device did it: a one-shot answered OK, a download read to the end of its file. */
  readonly complete: boolean;
  /** The device's status: a one-shot reply's (0xF0 unavailable, 0xF1 busy, 0xF2 bad arguments, or
   * the card's FatFs result), or how a download's last window ended (0 delivered, 1 end of file, 2
   * aborted, 3 card lost, 4 filesystem error, 6 denied, 7 not found); null if the device gave none. */
  readonly status: number | null;
  /** The command's figures: the free and total KiB; a listing's start and 1 if more entries
   * follow; a download's end (where to resume), windows, re-reads and start. Empty otherwise. */
  readonly figures: readonly number[];
  /** A listing's entries, or the file a file's details describe. */
  readonly entries: readonly SdEntry[];
  readonly message: string;
}

/** An entry from its name and the C ABI's four values. */
export function sdEntryFrom(name: string, v: ArrayLike<number>): SdEntry {
  return { name, directory: v[0] !== 0, nameTruncated: v[1] !== 0, size: v[2]!, modifiedMs: v[3]! };
}

/** A result from SD_RESULT's values, its entries and its message. */
export function sdResultFrom(values: ArrayLike<number>, entries: SdEntry[], message: string): SdResult {
  const v = Array.from(values);
  return {
    command: v[1] as SdCommand,
    complete: v[0] !== 0,
    status: v[2]! < 0 ? null : v[2]!,
    figures: v.slice(3),
    entries,
    message,
  };
}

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

/** A channel's format: `Channel.format`. */
export const Format = {
  /** Calibrated: the Java driver's CAL. */
  CALIBRATED: 0,
  /** As the device sent it: the Java driver's UNCAL. */
  RAW: 1,
} as const;
export type Format = (typeof Format)[keyof typeof Format];

/** The name of a value of one of the objects above, e.g. `nameOf(State, 2)` is "READY". */
export function nameOf<T extends Record<string, number>>(values: T, value: number): keyof T & string {
  for (const [name, v] of Object.entries(values)) if (v === value) return name as keyof T & string;
  throw new RangeError(`${value} is not one of ${Object.keys(values).join(", ")}`);
}

/** One column of every sample: a channel in one format, with its units. Names and units are the
 * Java driver's, and the columns come in its order: each channel calibrated, then raw. */
export interface Channel {
  readonly name: string;
  readonly format: Format;
  readonly units: string;
}

/** What the firmware's data-rate test measured, so far or in the end. */
export interface DataRate {
  /** Bytes received from the device's start ACK to the end of the test, whole packets or not. */
  readonly bytes: number;
  /** Over how long, on the monotonic clock. */
  readonly elapsedMs: number;
  /** Kibibytes per second (bytes / 1024 per second). */
  readonly kibPerS: number;
  /** Whole test packets among those bytes. */
  readonly packets: number;
  /** Packets missing between them, by their counters. */
  readonly missingPackets: number;
  /** Bytes not in a whole test packet: a lost byte makes the rest of its packet unusable. */
  readonly droppedBytes: number;
  /** In a result, whether the test measured for its whole duration and the device then stopped;
   * if not, the event's `message` says why. Always false in progress. */
  readonly complete: boolean;
}

/** How a factory test ended, and the report the device printed. */
export interface FactoryTestResult {
  /** The report's TEST END line came. */
  readonly complete: boolean;
  readonly outcome: FactoryTestOutcome;
  readonly suite: number;
  readonly verdict: FactoryTestVerdict;
  /** The mask the Overall Result line prints, FAIL (0x...), raw: a bit per test, bit n-1 for test
   * n; 0 when it prints none. The firmware's own sum: its SD test can set a bit no test failed. */
  readonly failureMask: number;
  /** The report, from its TEST START line to the end of its TEST END line, or as far as it came. */
  readonly report: string;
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

/**
 * What the handshake read of the device: its hardware, firmware and expansion board. A host that
 * builds configuration bytes needs these to read the device's own (the Java driver's
 * configBytesParse depends on them).
 */
/** Where a calibration was read: calibration values' 32nd (`Calibration.source`). */
export const CalibrationSource = {
  /** Not read: the defaults. */
  NONE: 0,
  /** An SD data file's header. */
  SD_HEADER: 1,
  /** The configuration's calibration blocks. */
  CONFIGURATION: 3,
  /** The calibration dump. */
  DUMP: 4,
} as const;
export type CalibrationSource = (typeof CalibrationSource)[keyof typeof CalibrationSource];

/** An inertial sensor's calibration at one range, as `writeCalibration` takes it. */
export interface CalibrationValues {
  readonly offset: readonly [number, number, number];
  readonly sensitivity: readonly [number, number, number];
  /** Row by row. */
  readonly alignment: readonly [number, number, number, number, number, number, number, number, number];
}

/** One of the device's calibrations (`LogAndStreamProtocol.calibrations`). */
export interface Calibration {
  /** The calibration dump's sensor ID, and the range, as `writeCalibration` takes them. */
  readonly sensorId: number;
  readonly range: number;
  /** The sensor, as `Configuration.sensors` names it: "accel_ln", "gyro", ... */
  readonly sensor: string;
  /** The range, as the configuration's range setting labels it: "+/- 250dps". */
  readonly rangeLabel: string;
  /** The calibration in force: the device's own, each part where it gave it, else the default. */
  readonly inForce: CalibrationValues;
  readonly defaults: CalibrationValues;
  /** All of the device's own is in force. */
  readonly own: boolean;
  readonly source: CalibrationSource;
  /** When it was calibrated, in milliseconds since the Unix epoch; 0 if undated. */
  readonly calibratedAtMs: number;
}

/** Something to tell a person about the device's calibrations (C ABI 30):
 * `LogAndStreamProtocol.calibrationWarnings`, `SdDataFile.calibrationWarnings`. */
export interface CalibrationWarning {
  /** Stable, for a host to tell them apart: "stale_ln_accel_default", a Shimmer3 whose own low-noise
   * accel calibration is the pre-2025 default record. */
  readonly key: string;
  /** What to tell the person. */
  readonly message: string;
}

/** Where a stream's RealTime values come from (C ABI 32): `Timeline.source`. log-and-stream-common's
 * docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute timeline this way. */
export const TimelineSource = {
  /** No clock read since the clock was last set, or a status saying it was never set: the first
   * packet's arrival on the host's clock, as the Java driver's System_Timestamp_Plot. */
  HOST: 1,
  /** A Shimmer3: the clock is the counter plus an offset the firmware never sends over Bluetooth,
   * taken from the clock read's midpoint against the arrival of the packet with the least delay
   * in the stream's first 500 ms, its samples held until then. */
  ESTIMATED: 2,
  /** A Shimmer3R: the packet timestamp is the low 24 bits of the clock the read returned. */
  EXACT: 3,
} as const;
export type TimelineSource = (typeof TimelineSource)[keyof typeof TimelineSource];

/** How a stream's RealTime values were placed (C ABI 32): `LogAndStreamProtocol.timeline`. */
export interface Timeline {
  readonly source: TimelineSource;
  /** The stream's first sample, in milliseconds since the Unix epoch on the device's clock. */
  readonly firstSampleMs: number;
  /** How far that may be off, in ms: 0 exact, half the clock read's round trip estimated, NaN the
   * host's. */
  readonly uncertaintyMs: number;
  /** The counter's wraps that a gap in the stream hid and the host's clock showed, added back. */
  readonly recoveredWraps: number;
  /** Exact only: how far the estimate was, in ms, from the nearest value another wrap would have
   * given (the anchor holds while it is above 0); NaN otherwise. */
  readonly wrapMarginMs: number;
  /** The device's clock minus the host's, in ms, from the clock read that anchored the stream: the
   * value read against the host's clock at the read's midpoint, give or take half its round trip.
   * Above 0 when the device is ahead; NaN the host's (C ABI 37). */
  readonly skewMs: number;
}

/** `timeline_values`' 6 values as a `Timeline`; null when the stream is not placed yet (source 0)
 * or there are no values. */
export function timelineFrom(v: ArrayLike<number>): Timeline | null {
  if (v.length < 6 || v[0] === 0) return null;
  return {
    source: v[0] as TimelineSource,
    firstSampleMs: v[1]!,
    uncertaintyMs: v[2]!,
    recoveredWraps: v[3]!,
    wrapMarginMs: v[4]!,
    skewMs: v[5]!,
  };
}

/** A calibration's 15 values, write_calibration's order, as `CalibrationValues`. */
export function calibrationValuesFrom(v: ArrayLike<number>, at = 0): CalibrationValues {
  const a = (from: number, n: number) => Array.from({ length: n }, (_, k) => v[at + from + k]!);
  return {
    offset: a(0, 3) as unknown as CalibrationValues["offset"],
    sensitivity: a(3, 3) as unknown as CalibrationValues["sensitivity"],
    alignment: a(6, 9) as unknown as CalibrationValues["alignment"],
  };
}

/** What a read by address read (C ABI 21): `LogAndStreamProtocol.memoryRead`. */
export interface MemoryRead {
  /** GET_INFOMEM (0x8E) for the configuration memory, GET_DAUGHTER_CARD_MEM (0x69) for the
   * expansion board's. */
  readonly command: number;
  /** The first byte's offset, as the call gave it. */
  readonly offset: number;
  readonly bytes: Uint8Array<ArrayBuffer>;
}

/** An ExG mode a configuration offers (C ABI 34): `Configuration.exgModes`. */
export interface ExgMode {
  /** What a picker shows: "ECG", "EMG", "Test signal"... */
  readonly label: string;
  /** The sensor key `Configuration.setSensorEnabled` takes for the same mode. */
  readonly sensor: string;
}

/** One enabled sensor's own rate against the sampling rate (C ABI 34): `Configuration.rateRows`. */
export interface RateRow {
  /** The sensor's key: "gyro", "accel_wr" or "mag". */
  readonly sensor: string;
  readonly hz: number;
  /** The sensor takes a sample at least as often as the stream's. */
  readonly covers: boolean;
}

/** A run of configuration bytes the firmware rewrites itself on a write (C ABI 34):
 * `LogAndStreamProtocol.configRewrittenRanges`. A read-back that differs from what was written
 * only there is no fault. */
export interface RewrittenRange {
  /** The first byte's offset in the configuration. */
  readonly start: number;
  readonly length: number;
  /** The bits of each byte that are the firmware's: 0xFF the whole byte. */
  readonly mask: number;
}

export interface DeviceIdentity {
  /** The Java driver's HW_ID: 3 Shimmer3, 10 Shimmer3R. */
  readonly hardwareVersion: number;
  /** The Java driver's FW_ID: 3 LogAndStream. */
  readonly firmwareIdentifier: number;
  readonly firmwareMajor: number;
  readonly firmwareMinor: number;
  readonly firmwareInternal: number;
  /** The board's SR number, e.g. 48 for SR48-8-1. */
  readonly expansionBoardId: number;
  readonly expansionBoardRevision: number;
  readonly expansionBoardSpecial: number;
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

/** The device's status bytes, as the Java driver's parseStatusByte reads them. */
export interface DeviceStatus {
  readonly docked: boolean;
  readonly sensing: boolean;
  readonly rtcSet: boolean;
  readonly sdLogging: boolean;
  readonly streaming: boolean;
  readonly sdPresent: boolean;
  readonly sdError: boolean;
  readonly redLedOn: boolean;
  /** null when the firmware does not say: only a Shimmer3R from LogAndStream v1.00.024 does. */
  readonly usbPluggedIn: boolean | null;
  /** The device is recording audio (C ABI 22); null when the firmware does not send the status
   * byte that holds it, as `usbPluggedIn`. Firmware that does not record audio sends false, so
   * false is the device's word only where `LogAndStreamProtocol.audio` is true. */
  readonly audioRecording: boolean | null;
  /** The audio recorder faulted this session (C ABI 22): it stays set after logging stops, until
   * the next session starts. null and false as `audioRecording`. */
  readonly audioFault: boolean | null;
}

/** How an event channel probe, opt-in or opt-out ended (C ABI 22): EVENT_STREAM_RESULT's
 * `eventStream`. */
export interface EventStreamResult {
  /** The device acknowledged it. */
  readonly complete: boolean;
  /** What was asked: true for an opt-in, false for an opt-out or the probe. */
  readonly enabled: boolean;
  /** What happened. */
  readonly message: string;
}

/** One record of the event channel (C ABI 22): EVENT_RECORD's `record`. A record can come after
 * packets sampled later than its edge: order by its `ticks`. */
export interface EventRecord {
  /** 1 an edge, 2 the inputs' state, 3 a heartbeat, 4 edges lost. */
  readonly kind: number;
  /** Bit 0 a time latched by hardware, bit 1 an edge put back by the debounce, bit 2 read late,
   * bit 7 the last record of a file. */
  readonly flags: number;
  /** The link's own sequence number, from 0 at the opt-in: a gap is records the link lost. */
  readonly seq: number;
  /** When, on the device's clock, 32768 ticks a second. */
  readonly ticks: number;
  /** 0 the button, 1 the TTL input, 255 none. */
  readonly channel: number;
  /** Every input's state after it: bit 0 the button held, bit 1 the TTL input high. */
  readonly state: number;
  /** The edges dropped since the opt-in. */
  readonly dropped: number;
  /** What it is: "Button pressed", "TTL low", "Initial state". */
  readonly message: string;
}

/** The event channel's status (C ABI 22): EVENT_CHANNEL_STATUS's `eventChannelStatus`. */
export interface EventChannelStatus {
  /** The inputs the configuration enables: bit 0 the button, bit 1 the TTL input. */
  readonly inputsEnabled: number;
  /** Records are sent to this link. */
  readonly streaming: boolean;
  /** An event file is open. */
  readonly fileOpen: boolean;
  /** The event file was stopped by an error. */
  readonly fileError: boolean;
  /** The TTL input is armed. */
  readonly ttlArmed: boolean;
  /** The TTL input was switched off after a flood. */
  readonly ttlThrottled: boolean;
  /** Each input's state now: bit 0 the button held, bit 1 the TTL input high. */
  readonly state: number;
  /** The link's next sequence number. */
  readonly nextSeq: number;
  /** The edges dropped this session. */
  readonly sessionDropped: number;
  /** The records the link lost. */
  readonly linkLost: number;
  /** A summary. */
  readonly message: string;
}

/** Whether the firmware records audio (C ABI 22): AUDIO_SUPPORT's `audioSupport`. */
export interface AudioSupport {
  /** true if it does, false if not; null if the probe could not finish (the link lost, the protocol
   * failed). */
  readonly supported: boolean | null;
  /** What happened. */
  readonly message: string;
}

/** The audio recorder's status (C ABI 22): AUDIO_STATUS's `audioStatus`. */
export interface AudioStatus {
  /** The payload's version (1). */
  readonly version: number;
  /** The mode configured: 0 off, 1 the fingerprint, 2 the fingerprint and raw audio, 3 raw audio. */
  readonly mode: number;
  /** 0 off, 1 starting, 2 recording, 3 stopped, 4 stopped by a fault. */
  readonly state: number;
  /** The session's first fault: 0 none, 1 a file could not be made, 2 the microphone would not
   * start, 3 a write failed, 4 the card fell behind and silence was written, 5 the fingerprint
   * fell behind and skipped chunks. */
  readonly fault: number;
  /** The seconds recorded. */
  readonly seconds: number;
  /** The samples written as silence. */
  readonly silenceSamples: number;
  readonly escapeDrains: number;
  readonly writeErrors: number;
  readonly adfErrors: number;
  /** Those of the ADF errors that were saturation. */
  readonly adfSaturation: number;
  readonly fingerprintChunks: number;
  /** Those of the fingerprint chunks that were skipped. */
  readonly fingerprintChunksSkipped: number;
  /** A summary. */
  readonly message: string;
}

/** A kind of file the firmware writes beside a data file (C ABI 22): one of
 * `LogAndStream.sdCompanionKinds`. */
export interface SdCompanionKind {
  /** The root of its tree on the card, with the data file's path under it: "events", "audio". */
  readonly name: string;
  /** What its files add to the data file's name, with the dot, one file each (".WAV", ".AFP");
   * none where its file has the data file's own name. */
  readonly extensions: readonly string[];
}

/** Configuration byte 232's button mode (bits 0-2), as the firmware acts on it
 * (SHIMMER_BUTTON_MODE_): what a press does to logging, and whether every press and release is
 * recorded. `LogAndStream.joinButtonMode` makes one from its two parts (C ABI 23). */
export const ButtonMode = {
  /** As before: Start Logging On Button Press (byte 217 bit 5) decides. */
  LEGACY: 0,
  DISABLED: 1,
  /** A press starts and stops logging. */
  SINGLE_PRESS: 2,
  /** A double press starts and stops logging. */
  DOUBLE_PRESS: 3,
  /** A double press, and every press recorded. */
  DOUBLE_RECORDED: 4,
  /** Every press recorded, logging untouched. */
  RECORDED: 5,
} as const;
export type ButtonMode = (typeof ButtonMode)[keyof typeof ButtonMode];

/** What a press does to logging, the button mode's second part (SHIMMER_BUTTON_LOGGING_, C ABI 23). */
export const ButtonLogging = {
  /** Start Logging On Button Press decides (mode 0). */
  AS_BEFORE: 0,
  /** Nothing (modes 1 and 5). */
  NONE: 1,
  /** A press starts and stops logging (mode 2). */
  SINGLE_PRESS: 2,
  /** A double press does (modes 3 and 4). */
  DOUBLE_PRESS: 3,
} as const;
export type ButtonLogging = (typeof ButtonLogging)[keyof typeof ButtonLogging];

/** A value of the button mode in its two parts, as a host shows them apart (C ABI 23):
 * `LogAndStream.splitButtonMode`. */
export interface ButtonModeParts {
  /** Every press and release is recorded. */
  readonly recordsPresses: boolean;
  /** What a press does to logging. */
  readonly logging: ButtonLogging;
}

/** One choice of what a press does, as a setting offers it (C ABI 23):
 * `LogAndStream.buttonLoggingOptions`. */
export interface ButtonLoggingOption {
  readonly value: ButtonLogging;
  readonly label: string;
}

/** A board a host offers when it programs a sensor's SR number (C ABI 24):
 * `LogAndStream.srBoards`. */
export interface SrBoard {
  /** The SR number, e.g. 47. */
  readonly id: number;
  /** "ECG/EMG/Resp" (the Java driver's ShimmerVerDetails.mMapOfShimmerHardware). */
  readonly name: string;
  /** "ECG/EMG/Resp (SR47)", as Consensys lists the boards. */
  readonly label: string;
}

/** One event, by its `type`. */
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
      /** The seven figures, in the C ABI's order (see `dataRate`). */
      readonly values: Float64Array;
      readonly dataRate: DataRate;
    }
  | {
      readonly type: typeof EventType.DATA_RATE_RESULT;
      readonly values: Float64Array;
      readonly dataRate: DataRate;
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
      readonly status: DeviceStatus;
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
      readonly sd: SdResult;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.NAMES_RESULT;
      readonly values: Float64Array;
      readonly names: NamesResult;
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
      readonly dock: DockResult;
      readonly message: string;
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
      readonly activeSlot: ActiveSlot | null;
    }
  | {
      readonly type: typeof EventType.BASE_RESTARTED;
    }
  | {
      readonly type: typeof EventType.BASE_RESULT;
      /** The request and the outcome, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly base: BaseResult;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.SPAN_SETTINGS;
      /** The channel, group, address and window in ticks, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly settings: SpanSettings;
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
      readonly frame: RadioFrame;
      readonly nodeData: NodeData;
    }
  | {
      readonly type: typeof EventType.NODE_STATUS;
      /** The frame's seven values, then the status's four, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly frame: RadioFrame;
      readonly nodeStatus: NodeStatus;
    }
  | {
      readonly type: typeof EventType.RADIO_FRAME;
      /** The frame's seven values, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly frame: RadioFrame;
    }
  | {
      readonly type: typeof EventType.POWER_ON_RESET;
    }
  | {
      readonly type: typeof EventType.SPAN_RESULT;
      /** The request and the outcome, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly span: SpanResult;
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
      readonly settings: SpanSettings;
      /** True for the settings InfoMem holds (what the node is set to), false for the radio's own. */
      readonly stored: boolean;
    }
  | {
      readonly type: typeof EventType.NODE_RESULT;
      /** The request and the outcome, as the C ABI gives them. */
      readonly values: Float64Array;
      readonly node: NodeResult;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_INFO;
      readonly values: Float64Array;
      readonly storage: NodeStorageInfo;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_SESSION;
      readonly values: Float64Array;
      readonly session: NodeStorageSession;
      /** `<trial folder>/<session folder>`. */
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_FILES;
      /** The handle, then each file's number and size. */
      readonly values: Float64Array;
      readonly handle: number;
      readonly files: readonly NodeStorageFile[];
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_WINDOW;
      readonly values: Float64Array;
      readonly window: NodeStorageWindow;
      /** The bytes that came in order from `window.offset`. */
      readonly bytes: Uint8Array<ArrayBuffer>;
    }
  | {
      readonly type: typeof EventType.NODE_STORAGE_PROGRESS;
      readonly values: Float64Array;
      readonly progress: NodeStorageProgress;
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
      readonly factoryTest: FactoryTestResult;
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
      readonly eventStream: EventStreamResult;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.EVENT_RECORD;
      /** The record's seven values, in the C ABI's order (see `record`). */
      readonly values: Float64Array;
      readonly record: EventRecord;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.EVENT_CHANNEL_STATUS;
      /** The status's ten values, in the C ABI's order (see `eventChannelStatus`). */
      readonly values: Float64Array;
      readonly eventChannelStatus: EventChannelStatus;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.AUDIO_SUPPORT;
      /** 1 yes, 0 no, -1 not finished, as the C ABI gives it. */
      readonly values: Float64Array;
      readonly audioSupport: AudioSupport;
      readonly message: string;
    }
  | {
      readonly type: typeof EventType.AUDIO_STATUS;
      /** The status's twelve values, in the C ABI's order (see `audioStatus`). */
      readonly values: Float64Array;
      readonly audioStatus: AudioStatus;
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

/** What one call produced: the bytes to write to the device, one entry per write, and the events
 * to deliver, both in order. */
export interface Output {
  /** Each a copy, safe to keep, and backed by an ArrayBuffer of its own, as Web Bluetooth's and
   * Web Serial's writes need. */
  readonly writes: Uint8Array<ArrayBuffer>[];
  readonly events: Event[];
}

/** From DATA_RATE_PROGRESS's or DATA_RATE_RESULT's seven values, in the C ABI's order. */
export function dataRateFrom(v: ArrayLike<number>): DataRate {
  return {
    bytes: v[0]!,
    elapsedMs: v[1]!,
    kibPerS: v[2]!,
    packets: v[3]!,
    missingPackets: v[4]!,
    droppedBytes: v[5]!,
    complete: v[6] !== 0,
  };
}

/** From FACTORY_TEST_RESULT's five values, in the C ABI's order, and its report. */
export function factoryTestFrom(v: ArrayLike<number>, report: string): FactoryTestResult {
  return {
    complete: v[0] !== 0,
    outcome: v[1]! as FactoryTestOutcome,
    suite: v[2]!,
    verdict: v[3]! as FactoryTestVerdict,
    failureMask: v[4]!,
    report,
  };
}

/** From BATTERY's three values, in the C ABI's order. */
export function batteryFrom(v: ArrayLike<number>): Battery {
  return { volts: v[0]!, percent: v[1]!, chargerStatus: v[2]! };
}

/** From STATUS's eleven values, in the C ABI's order. */
export function deviceStatusFrom(v: ArrayLike<number>): DeviceStatus {
  return {
    docked: v[0] !== 0,
    sensing: v[1] !== 0,
    rtcSet: v[2] !== 0,
    sdLogging: v[3] !== 0,
    streaming: v[4] !== 0,
    sdPresent: v[5] !== 0,
    sdError: v[6] !== 0,
    redLedOn: v[7] !== 0,
    usbPluggedIn: v[8]! < 0 ? null : v[8] !== 0,
    audioRecording: v[9]! < 0 ? null : v[9] !== 0,
    audioFault: v[10]! < 0 ? null : v[10] !== 0,
  };
}

/** From EVENT_STREAM_RESULT's two values, in the C ABI's order, and its text. */
export function eventStreamResultFrom(v: ArrayLike<number>, message: string): EventStreamResult {
  return { complete: v[0] !== 0, enabled: v[1] !== 0, message };
}

/** From EVENT_RECORD's seven values, in the C ABI's order, and its text. */
export function eventRecordFrom(v: ArrayLike<number>, message: string): EventRecord {
  return { kind: v[0]!, flags: v[1]!, seq: v[2]!, ticks: v[3]!, channel: v[4]!, state: v[5]!, dropped: v[6]!, message };
}

/** From EVENT_CHANNEL_STATUS's ten values, in the C ABI's order, and its text. */
export function eventChannelStatusFrom(v: ArrayLike<number>, message: string): EventChannelStatus {
  return {
    inputsEnabled: v[0]!,
    streaming: v[1] !== 0,
    fileOpen: v[2] !== 0,
    fileError: v[3] !== 0,
    ttlArmed: v[4] !== 0,
    ttlThrottled: v[5] !== 0,
    state: v[6]!,
    nextSeq: v[7]!,
    sessionDropped: v[8]!,
    linkLost: v[9]!,
    message,
  };
}

/** From AUDIO_SUPPORT's one value and its text. */
export function audioSupportFrom(v: ArrayLike<number>, message: string): AudioSupport {
  return { supported: v[0]! < 0 ? null : v[0] !== 0, message };
}

/** From AUDIO_STATUS's twelve values, in the C ABI's order, and its text. */
export function audioStatusFrom(v: ArrayLike<number>, message: string): AudioStatus {
  return {
    version: v[0]!,
    mode: v[1]!,
    state: v[2]!,
    fault: v[3]!,
    seconds: v[4]!,
    silenceSamples: v[5]!,
    escapeDrains: v[6]!,
    writeErrors: v[7]!,
    adfErrors: v[8]!,
    adfSaturation: v[9]!,
    fingerprintChunks: v[10]!,
    fingerprintChunksSkipped: v[11]!,
    message,
  };
}

/** Milliseconds on a clock that never jumps, for the `monotonicMs` arguments. */
export function monotonicMs(): number {
  return Math.floor(performance.now());
}

/** Milliseconds since the Unix epoch, for the `wallMs` arguments. */
export function wallMs(): number {
  return Date.now();
}
