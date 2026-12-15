/** The values NeuroLynQ's Span and nodes give, as the C ABI numbers them. */

import { EventType, eventValue } from "../types.ts";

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

export const SpanResult = {
  /** A SPAN_RESULT's result; null for any other event. */
  of: eventValue([EventType.SPAN_RESULT], (e) => spanResultFrom(e.values, e.message)),
};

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

export const NodeResult = {
  /** A NODE_RESULT's result; null for any other event. */
  of: eventValue([EventType.NODE_RESULT], (e) => nodeResultFrom(e.values, e.message)),
};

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

export const NodeStorageInfo = {
  /** A NODE_STORAGE_INFO's storage; null for any other event. */
  of: eventValue([EventType.NODE_STORAGE_INFO], (e) => nodeStorageInfoFrom(e.values)),
};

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

export const NodeStorageSession = {
  /** A NODE_STORAGE_SESSION's session; null for any other event. */
  of: eventValue([EventType.NODE_STORAGE_SESSION], (e) => nodeStorageSessionFrom(e.values, e.message)),
};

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

export const NodeStorageFile = {
  /** A NODE_STORAGE_FILES's files, each its number and size; null for any other event. */
  of: eventValue([EventType.NODE_STORAGE_FILES], (e) => nodeStorageFilesFrom(e.values)),
};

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

export const NodeStorageWindow = {
  /** A NODE_STORAGE_WINDOW's window (its bytes are the event's); null for any other event. */
  of: eventValue([EventType.NODE_STORAGE_WINDOW], (e) => nodeStorageWindowFrom(e.values)),
};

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

export const NodeStorageProgress = {
  /** A NODE_STORAGE_PROGRESS's progress; null for any other event. */
  of: eventValue([EventType.NODE_STORAGE_PROGRESS], (e) => nodeStorageProgressFrom(e.values)),
};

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

export const SpanSettings = {
  /** A SPAN_SETTINGS's or NODE_RADIO_SETTINGS's settings; null for any other event. */
  of: eventValue([EventType.SPAN_SETTINGS, EventType.NODE_RADIO_SETTINGS], (e) => spanSettingsFrom(e.values)),
};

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

export const RadioFrame = {
  /** A RADIO_FRAME's, NODE_DATA's or NODE_STATUS's frame; null for any other event. */
  of: eventValue([EventType.RADIO_FRAME, EventType.NODE_DATA, EventType.NODE_STATUS], (e) => radioFrameFrom(e.values, e.bytes)),
};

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

export const NodeData = {
  /** A NODE_DATA's reading; null for any other event. */
  of: eventValue([EventType.NODE_DATA], (e) => nodeDataFrom(e.values)),
};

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

export const NodeStatus = {
  /** A NODE_STATUS's status; null for any other event. */
  of: eventValue([EventType.NODE_STATUS], (e) => nodeStatusFrom(e.values)),
};

/** From NODE_STATUS's values after the frame's seven. */
export function nodeStatusFrom(v: ArrayLike<number>): NodeStatus {
  const used = v[10]!;
  return { status: v[7]!, batteryAdc: v[8]!, charger: v[9]!, usedKib: used < 0 ? null : used };
}

/** From NODE_STORAGE_FILES's values after its handle: each file's number and size. */
export function nodeStorageFilesFrom(v: ArrayLike<number>): NodeStorageFile[] {
  const files: NodeStorageFile[] = [];
  for (let i = 1; i + 1 < v.length; i += 2) files.push({ file: v[i]!, size: v[i + 1]! });
  return files;
}

/** From NODE_STORAGE_PROGRESS's six values, in the C ABI's order. */
export function nodeStorageProgressFrom(v: ArrayLike<number>): NodeStorageProgress {
  return { handle: v[0]!, file: v[1]!, fileBytes: v[2]!, fileSize: v[3]!, bytes: v[4]!, total: v[5]! };
}

/** What a Span or a node answered READ VER with: its hardware (7 for a Span), then its firmware's
 * identifier and its major, minor and internal versions. */
export interface SpanVersion {
  readonly hardware: number;
  readonly firmwareIdentifier: number;
  readonly major: number;
  readonly minor: number;
  readonly internal: number;
}
