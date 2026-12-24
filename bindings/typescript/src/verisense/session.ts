/** A Verisense on one link, and whether a host tries its connection again, by the
 * shimmer-host-core library through its C ABI. */

import { ERROR_ARGUMENT, check, type Core, type Handle } from "../core.ts";
import { monotonicMs, nameOf, type FactoryTestOutcome, type FieldRecord, type State } from "../types.ts";
import type { HostCore } from "../library.ts";

/** The retries a host makes after a connection's first attempt, by default. */
export const VERISENSE_CONNECT_RETRIES = 2;

/** A request's end, as `VerisenseSessionEvent` "result" names it (SHIMMER_VERISENSE_SESSION_). */
export const VerisenseSessionRequest = {
  START_STREAMING: 0,
  STOP_STREAMING: 1,
  WRITE_OPERATIONAL_CONFIG: 2,
} as const;
export type VerisenseSessionRequest = (typeof VerisenseSessionRequest)[keyof typeof VerisenseSessionRequest];

/** Why a session failed, an "error" event's cause (SHIMMER_VERISENSE_CAUSE_), which
 * `VerisenseConnectRetry.failed` weighs. */
export const VerisenseCause = {
  /** A reply did not come in its time. */
  TIMEOUT: 0,
  LINK_LOST: 1,
  /** A reply of another property than the request's. */
  UNEXPECTED_REPLY: 2,
  /** An answer the session cannot go on from, or a call out of place. */
  REFUSED: 3,
} as const;
export type VerisenseCause = (typeof VerisenseCause)[keyof typeof VerisenseCause];

/** An operation a session runs from READY (C ABI 23), as its "operationResult" event names it
 * (SHIMMER_VERISENSE_OPERATION_). */
export const VerisenseOperation = {
  READ_CALIBRATION: 0,
  WRITE_CALIBRATION: 1,
  START_PPG_LED_TEST: 2,
  STOP_PPG_LED_TEST: 3,
  /** The result's `command` says which. */
  DEBUG_COMMAND: 4,
  FACTORY_TEST_REPORT: 5,
  /** From C ABI 53, as those below. */
  WRITE_PRODUCTION_CONFIG: 6,
  /** The result's `test` says which. */
  HARDWARE_TEST: 7,
  ENTER_DFU_MODE: 8,
  THROUGHPUT_TEST: 9,
  UPLOAD_HUB_FIRMWARE: 10,
} as const;
export type VerisenseOperation = (typeof VerisenseOperation)[keyof typeof VerisenseOperation];

/** An operation's name in the library: "read_calibration", "debug_command". */
export function verisenseOperationName(operation: VerisenseOperation): string {
  return nameOf(VerisenseOperation, operation).toLowerCase();
}

/** What `VerisenseSession.query` asks the device for, as its "queryResult" event names it
 * (SHIMMER_VERISENSE_QUERY_, C ABI 51). Each one's reply is read with
 * `VerisenseMessages.parsePayload`, as the kind named here. */
export const VerisenseQuery = {
  /** The device's status (`VerisensePayloadKind.STATUS`): its battery as the device measured it once
   * this connection, the same on every later read, its storage and its state. */
  STATUS: 0,
  /** The same status, the battery measured afresh: what a host that shows the battery while connected
   * asks for. */
  STATUS2: 1,
  /** The device's clock (`VerisensePayloadKind.TIME`). */
  TIME: 2,
  /** The clock set, by `VerisenseSession.setTime`: ACKed, with no payload. */
  SET_TIME: 3,
  /** The BLE link's ATT MTU, data length, connection interval and PHYs
   * (`VerisensePayloadKind.BLE_LINK_PARAMETERS`). Not sent before firmware v1.04.023, nor where the
   * firmware is not known; over USB the device refuses it. */
  BLE_LINK_PARAMETERS: 4,
  /** Asks the device to speed the BLE link up: answered with the parameters as they still are and what
   * was asked for, so read them again for what the link then has. Sent as BLE_LINK_PARAMETERS is. */
  BLE_LINK_OPTIMISATION: 5,
  /** Which properties the device has news of (`VerisensePayloadKind.PENDING_EVENTS`; from C ABI 53, as
   * those below). */
  PENDING_EVENTS: 6,
  /** The event log (`VerisensePayloadKind.EVENT_LOG`). **Reading it empties it on the device.** */
  EVENT_LOG: 7,
  /** The record buffers' state (`VerisensePayloadKind.RECORD_BUFFER_DETAILS`). */
  RECORD_BUFFER_DETAILS: 8,
  /** The clock, and the wake-ups scheduled on it (`VerisensePayloadKind.RWC_SCHEDULE`). */
  RWC_SCHEDULE: 9,
  /** The flash's banks and what each holds (`VerisensePayloadKind.FLASH_LOOKUP_TABLE`): up to 50 KB,
   * waited for 30 s. */
  FLASH_LOOKUP_TABLE: 10,
  /** The production configuration read again (`VerisensePayloadKind.PRODUCTION_CONFIG`): the session's own
   * is then this one. One that is erased is complete too, the message saying so. */
  PRODUCTION_CONFIG: 11,
  /** The operational configuration read again, its bytes the payload; as PRODUCTION_CONFIG. */
  OPERATIONAL_CONFIG: 12,
} as const;
export type VerisenseQuery = (typeof VerisenseQuery)[keyof typeof VerisenseQuery];

/** A query's name in the library: "ble_link_parameters". */
export function verisenseQueryName(query: VerisenseQuery): string {
  return nameOf(VerisenseQuery, query).toLowerCase();
}

/** A debug command, its code the firmware's debug mode (SHIMMER_VERISENSE_DEBUG_, C ABI 23):
 * `VerisenseSession.debugCommand`. */
export const VerisenseDebugCommand = {
  /** Refused by the firmware: here for completeness. */
  ERASE_FLASH_LOOKUP_TABLE: 0x02,
  /** Refused by the firmware. */
  ERASE_LONG_TERM_FLASH: 0x04,
  /** Refused by the firmware. */
  ERASE_SHORT_TERM_FLASH_1: 0x05,
  /** Refused by the firmware. */
  ERASE_SHORT_TERM_FLASH_2: 0x06,
  /** Erases the operational configuration: the device records nothing until one is written (C ABI 53, as
   * the three below). */
  ERASE_OPERATIONAL_CONFIG: 0x07,
  /** Erases the production configuration: the unit has no ID, Bluetooth name or passkey until one is
   * written. The device resets when the link next closes. */
  ERASE_PRODUCTION_CONFIG: 0x08,
  CLEAR_PENDING_EVENTS: 0x09,
  /** Erases all the logged data, for good: complete once it is done, waited for 60 s. */
  ERASE_LOGGED_DATA: 0x0a,
  /** Erases the logged data, and only firmware built with the test table runs it; answered with a
   * "debugReply". */
  LOAD_TEST_LOOKUP_TABLE: 0x0c,
  /** Lights a status LED, `arg0` its index (0 to 255), 0xFF all off. */
  LED_TEST: 0x0d,
  /** Answered with a "debugReply", then the banks that fail ("payloadCrcErrors"). Waited for 5 minutes:
   * the device reads every logged payload back first. */
  CHECK_PAYLOAD_CRC_ERRORS: 0x0f,
  /** Run once the link closes. */
  POWER_PROFILER: 0x11,
  /** Complete on its ACK: the device resets when the link next closes. */
  SYSTEM_RESET: 0x13,
  /** `arg0` the loops and `arg1` the stage interval in ms, 0 to 65535 each. */
  IC_POWER_CONSUMPTION_TEST: 0x14,
  /** Every bonded host must pair again. */
  DELETE_ALL_BONDS: 0x15,
  /** Takes the block of the logged data's flash that holds bank `arg0` (0 to 65535) out of use, for good,
   * and erases what is logged in it (C ABI 53): for a block that reads back wrongly. Refused for a bank
   * the flash does not have. */
  RETIRE_FLASH_BLOCK: 0x19,
} as const;
export type VerisenseDebugCommand = (typeof VerisenseDebugCommand)[keyof typeof VerisenseDebugCommand];

/** A debug command's name in the library: "led_test". */
export function verisenseDebugCommandName(command: VerisenseDebugCommand): string {
  return nameOf(VerisenseDebugCommand, command).toLowerCase();
}

/** Why the PPG LED test did not pass (SHIMMER_VERISENSE_PPG_LED_TEST_, C ABI 23). The firmware
 * NACKs the test alike when the MAX86xxx does not answer, on a board without one and when it does
 * not know the test, so the board decides which: show an operator this, not "LEDs dead". */
export const VerisensePpgLedTestFailure = {
  /** Refused on a board with a MAX86xxx: a PPG bus fault; its LEDs are not known to be dead. */
  PPG_COMMS: 0,
  /** Refused on a board without one: not a fault of the unit. */
  NOT_SUPPORTED: 1,
  /** No reply in 3 s: no verdict. */
  NO_RESPONSE: 2,
  /** Refused on a board not known, or the link lost. */
  UNKNOWN: 3,
} as const;
export type VerisensePpgLedTestFailure = (typeof VerisensePpgLedTestFailure)[keyof typeof VerisensePpgLedTestFailure];

/** A PPG LED test failure's name in the library: "ppg-comms". */
export function verisensePpgLedTestFailureName(failure: VerisensePpgLedTestFailure): string {
  return nameOf(VerisensePpgLedTestFailure, failure).toLowerCase().replaceAll("_", "-");
}

/** The link a session runs over (SHIMMER_VERISENSE_LINK_, C ABI 53), which decides how the device
 * takes a firmware update, and whether the algorithm hub's firmware can be sent. */
export const VerisenseLink = { BLE: 0, USB: 1 } as const;
export type VerisenseLink = (typeof VerisenseLink)[keyof typeof VerisenseLink];

/** One of the firmware's single hardware tests, by its number
 * (SHIMMER_VERISENSE_HARDWARE_TEST_, C ABI 53): `VerisenseSession.runHardwareTest`. */
export const VerisenseHardwareTest = {
  SHORT_TERM_FLASH_1: 0x01,
  SHORT_TERM_FLASH_2: 0x02,
  /** The logged data's flash. **Erases a block of the logged data.** */
  LONG_TERM_FLASH: 0x03,
  EEPROM: 0x04,
  /** The LIS2DW12. */
  ACCEL1: 0x05,
  BATTERY_VOLTAGE: 0x06,
  /** Fails on a unit that is not plugged in. */
  USB_POWER: 0x07,
  /** The LSM6DS3. */
  GYRO_ACCEL2: 0x08,
  /** The MAX86xxx. */
  PPG: 0x09,
  /** The MAX30002. */
  BIOZ: 0x0b,
  /** Each in turn, to the first that fails. **Erases a block of the logged data**, as
   * LONG_TERM_FLASH does. */
  ALL: 0xff,
} as const;
export type VerisenseHardwareTest = (typeof VerisenseHardwareTest)[keyof typeof VerisenseHardwareTest];

/** A hardware test's name: "long_term_flash". */
export function verisenseHardwareTestName(test: VerisenseHardwareTest): string {
  return nameOf(VerisenseHardwareTest, test).toLowerCase();
}

/** The longest throughput test (SHIMMER_VERISENSE_THROUGHPUT_MAX_DURATION_MS). */
export const VERISENSE_THROUGHPUT_MAX_DURATION_MS = 60_000;

/** The most bank indexes the payload CRC check's reply holds, the firmware's limit: a full list may
 * leave some out (SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST). */
export const VERISENSE_PAYLOAD_CRC_CHECK_MOST = 4;
/** The factory test report's quiet period by default, after which it is given up
 * (SHIMMER_VERISENSE_REPORT_QUIET_MS). */
export const VERISENSE_REPORT_QUIET_MS = 120_000;
/** The shortest quiet period it takes (SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS). */
export const VERISENSE_REPORT_QUIET_MIN_MS = 1000;

/** A write to make, with response (a stream's stop, and the algorithm hub's firmware: acknowledged at
 * the ATT layer) or without. */
export interface VerisenseWrite {
  readonly bytes: Uint8Array<ArrayBuffer>;
  readonly withResponse: boolean;
}

/** What a session tells the host, in order. */
export type VerisenseSessionEvent =
  /** DISCONNECTED, CONNECTING (the bootstrap), READY, STREAMING, TRANSFERRING (the logged data's
   * transfer) or FAILED. */
  | { readonly type: "state"; readonly state: State }
  /** The bootstrap read both configurations: the production one's fields, as
   * `VerisenseMessages.parsePayload` reads one, and the operational one's bytes; null where erased:
   * both are on a unit never provisioned, and without an operational one the device records nothing. */
  | {
      readonly type: "ready";
      readonly production: FieldRecord | null;
      readonly operational: Uint8Array<ArrayBuffer> | null;
    }
  /** A request's end. */
  | {
      readonly type: "result";
      readonly request: VerisenseSessionRequest;
      readonly complete: boolean;
      readonly message: string;
    }
  /** A stream payload, as the device sent it, to decode with a `VerisenseDataStream`. */
  | { readonly type: "stream"; readonly payload: Uint8Array<ArrayBuffer> }
  /** A data response taken in the transfer: its index, and its whole payload. */
  | { readonly type: "syncData"; readonly index: number; readonly payload: Uint8Array<ArrayBuffer> }
  /** The transfer's end. */
  | { readonly type: "syncResult"; readonly complete: boolean; readonly payloads: number; readonly message: string }
  | { readonly type: "discarded"; readonly message: string }
  /** The session cannot go on: FAILED follows. */
  | { readonly type: "error"; readonly cause: VerisenseCause; readonly message: string }
  /** The calibration blob read (C ABI 23): its block count, null where the bytes do not read as a
   * blob (the result says why), and its bytes, to read with `parseVerisenseCalibration`. */
  | { readonly type: "calibration"; readonly blocks: number | null; readonly bytes: Uint8Array<ArrayBuffer> }
  /** The PPG LED test did not pass, and why; whether the board has a MAX86xxx, null where it is not
   * known. Its "operationResult" follows. */
  | {
      readonly type: "ppgLedTestFailed";
      readonly failure: VerisensePpgLedTestFailure;
      readonly hasMax86xxx: boolean | null;
    }
  /** A debug command's reply, for the two the device answers: its bytes. */
  | { readonly type: "debugReply"; readonly command: VerisenseDebugCommand; readonly bytes: Uint8Array<ArrayBuffer> }
  /** The payload CRC check's banks that fail, after its "debugReply": at most
   * VERISENSE_PAYLOAD_CRC_CHECK_MOST, so a full list may leave some out. */
  | { readonly type: "payloadCrcErrors"; readonly bankIndexes: readonly number[] }
  /** The factory test report's next part, as it comes. */
  | { readonly type: "factoryTestReportText"; readonly text: string }
  /** The factory test report's end: how it ended, and the report as far as it came, to read with
   * `FactoryTestReport.parseVerisense`. */
  | { readonly type: "factoryTestReport"; readonly outcome: FactoryTestOutcome; readonly report: string }
  /** What the throughput test counted (C ABI 53): the bytes, the chunks the link gave them in, the time
   * from the first to the last, and the rate. Its "operationResult" follows. */
  | {
      readonly type: "throughput";
      readonly bytes: number;
      readonly chunks: number;
      readonly elapsedMs: number;
      readonly bytesPerSecond: number;
    }
  /** The algorithm hub has taken `page` of its new firmware's `pages` (C ABI 53). */
  | { readonly type: "hubFirmwareProgress"; readonly page: number; readonly pages: number }
  /** The algorithm hub runs its new firmware, and which it says it is (C ABI 53). */
  | { readonly type: "hubFirmwareVersion"; readonly version: string }
  /** An operation's end, its last event: the debug command or the hardware test where it is one (null
   * for the others), whether it completed, and what happened. The state is left as it was. */
  | {
      readonly type: "operationResult";
      readonly operation: VerisenseOperation;
      readonly command: VerisenseDebugCommand | null;
      readonly test: VerisenseHardwareTest | null;
      readonly complete: boolean;
      readonly message: string;
    }
  /** A query's end (C ABI 51): the reply's payload, null where the device gave none (a clock set, or a
   * query not complete), and what was read, or why not. The session goes on either way, its state
   * left as it was. */
  | {
      readonly type: "queryResult";
      readonly query: VerisenseQuery;
      readonly complete: boolean;
      readonly payload: Uint8Array<ArrayBuffer> | null;
      readonly message: string;
    };

/** What one call produced: the writes to make, in order, then the events. */
export interface VerisenseSessionOutput {
  readonly writes: readonly VerisenseWrite[];
  readonly events: readonly VerisenseSessionEvent[];
}

const EVENT_STATE_CHANGED = 1;
const EVENT_ERROR = 4;
const EVENT_DISCARDED = 5;
const EVENT_READY = 25;
const EVENT_RESULT = 26;
const EVENT_STREAM = 27;
const EVENT_SYNC_DATA = 28;
const EVENT_SYNC_RESULT = 29;
const EVENT_CALIBRATION = 35;
const EVENT_PPG_LED_TEST_FAILED = 36;
const EVENT_DEBUG_REPLY = 37;
const EVENT_PAYLOAD_CRC_ERRORS = 38;
const EVENT_FACTORY_TEST_REPORT_TEXT = 39;
const EVENT_FACTORY_TEST_REPORT = 40;
const EVENT_OPERATION_RESULT = 41;
const EVENT_QUERY_RESULT = 62;
const EVENT_THROUGHPUT = 63;
const EVENT_HUB_FIRMWARE_PROGRESS = 64;
const EVENT_HUB_FIRMWARE_VERSION = 65;

/**
 * A Verisense on one BLE link (or a USB serial port), as the library runs it: its bootstrap (the
 * production configuration read, then the operational one), streaming, the operational
 * configuration's write (with the firmware's comms interlock and the Bluetooth-off guard), the
 * logged data's transfer, each data response checked by its CRC, and its operations (C ABI 23):
 * the calibration read and written, the PPG LED test, the debug commands and the factory test
 * report, one at a time from READY, each ending with an "operationResult" event, the state left as
 * it was; and its queries (C ABI 51), one at a time with the operations: the device's status, its
 * clock read and set, and its BLE link's parameters, each ending with a "queryResult". From C ABI 53
 * the operations take in what a bench or a service tool asks of a unit, several of which change or
 * erase what it holds: `writeProductionConfig`, `runHardwareTest`, `enterDfuMode`,
 * `runThroughputTest` and `uploadHubFirmware`.
 *
 * Driven as `LogAndStreamProtocol` is, on the monotonic clock alone: the host calls `connect()` once
 * the link is open, passes every notification to `receive()`, calls `tick()` when `nextDeadline` is
 * due, makes each of `writes` in order (with response where it says so), and calls `linkLost()`
 * when the link goes. A call out of place fails the session. Times default to now.
 *
 * One object serves one link; close it when done (or `using` it).
 */
export class VerisenseSession {
  private readonly core: Core;
  private s: Handle;

  /** A Verisense on one link: its bootstrap, streaming, the operational configuration's write, the
   * logged data's transfer and, from C ABI 23, its operations (the calibration read and written,
   * the PPG LED test, the debug commands and the factory test report). Close it when done. */
  constructor(lib: HostCore) {
    const core = lib.core;
    this.core = core;
    this.s = core.verisenseSessionNew();
  }

  /** The link is open: the bootstrap. */
  connect(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionConnect(this.handle(), t));
  }

  /** Bytes from the link, in order, in chunks of any size. */
  receive(data: Uint8Array, t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionReceive(this.handle(), data, t));
  }

  /** The deadline has come. */
  tick(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionTick(this.handle(), t));
  }

  /** The link went, not at the session's asking: a request under way ends, not complete. */
  linkLost(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionLinkLost(this.handle(), t));
  }

  /** Starts the stream, from READY: its ACK makes it STREAMING. */
  startStreaming(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionStartStreaming(this.handle(), t));
  }

  /** Stops the stream: written with response, and READY at once, its ACK not waited for. */
  stopStreaming(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionStopStreaming(this.handle(), t));
  }

  /** Writes an operational configuration (`VerisenseOperationalConfig.bytes`), from READY: the comms
   * interlock and the Bluetooth-off guard applied to its bytes first, the result's message naming
   * what they changed. */
  writeOperationalConfig(config: Uint8Array, t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionWriteOperationalConfig(this.handle(), config, t));
  }

  /** Transfers the logged data, from READY: each data response handed over as it passes its CRC. */
  sync(t = monotonicMs()): VerisenseSessionOutput {
    return this.call(this.core.verisenseSessionSync(this.handle(), t));
  }

  /** Reads the calibration blob (firmware v2.00.004 on; earlier firmware NACKs it), the whole blob
   * waited for 8 s: a "calibration" event, then the result. */
  readCalibration(t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(this.core.verisenseSessionReadCalibration(this.handle(), t), "readCalibration");
  }

  /** Writes a calibration blob (`VerisenseCalibration.bytes`, or a "calibration" event's) in chunks
   * of 128 bytes, each once the device has ACKed the one before. Refused unsent, the result saying
   * why, before firmware v2.00.006, which is the first that supports it, and
   * for bytes that are not a version 2 blob of at most 1280 bytes. A NACK or a chunk unanswered
   * leaves the device holding a part-written blob until it is written again or restarts. */
  writeCalibration(blob: Uint8Array, t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(this.core.verisenseSessionWriteCalibration(this.handle(), blob, t), "writeCalibration");
  }

  /** Lights the MAX86xxx PPG's LEDs (`start`) or turns them off, complete on the device's ACK;
   * otherwise a "ppgLedTestFailed" first, which says why. */
  max86xxxLedTest(start: boolean, t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(this.core.verisenseSessionMax86xxxLedTest(this.handle(), start, t), "max86xxxLedTest");
  }

  /** Sends a debug command, with its arguments where it takes them (`LED_TEST`'s LED, 0 to 255;
   * `IC_POWER_CONSUMPTION_TEST`'s loops and stage interval, 0 to 65535 each; `RETIRE_FLASH_BLOCK`'s bank,
   * 0 to 65535), waited for 3 s, 60 s for `ERASE_LOGGED_DATA` or 5 minutes for `CHECK_PAYLOAD_CRC_ERRORS`:
   * complete on its ACK, or for the two the device answers, on its "debugReply". A NACK ends it,
   * saying why the firmware refuses it. Throws a RangeError for a code that is not a debug command
   * or an argument out of its range. */
  debugCommand(command: VerisenseDebugCommand, arg0 = 0, arg1 = 0, t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(
      this.core.verisenseSessionDebugCommand(this.handle(), command, arg0, arg1, t),
      `debugCommand(${command}, ${arg0}, ${arg1})`,
    );
  }

  /** Runs the factory test report (test mode 0xFE) with the board's hardware version, the device's
   * own as its production configuration reports it (0 to 255, 0 to 255, 0 to 65535), and the suite
   * (0 everything, 1 the LEDs, 2 the chips, 3 the LED states; another, up to 255, is not sent, the
   * result saying why). The report comes as "factoryTestReportText" events, then a
   * "factoryTestReport" with how it ended and the whole text. It is given up once the link has been
   * quiet for `quietMs` (at least VERISENSE_REPORT_QUIET_MIN_MS), counted from the last bytes
   * received, so a long report that keeps printing runs to its end; the device is then told to
   * stop. Throws a RangeError for a number out of its range. */
  runFactoryTestReport(
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    suite: number,
    quietMs = VERISENSE_REPORT_QUIET_MS,
    t = monotonicMs(),
  ): VerisenseSessionOutput {
    return this.operation(
      this.core.verisenseSessionRunFactoryTestReport(
        this.handle(),
        hardwareMajor,
        hardwareMinor,
        hardwareInternal,
        suite,
        quietMs,
        t,
      ),
      `runFactoryTestReport(${hardwareMajor}, ${hardwareMinor}, ${hardwareInternal}, ${suite})`,
    );
  }

  /** Stops the factory test report under way: the device is told to stop, then, once it is free again
   * (it ends the tests it is in first, which can take half a minute), comes the report as far as it came
   * and the result, not complete. Does nothing where none is under way, as one can end of
   * itself just before a host stops it. */
  stopFactoryTestReport(t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(this.core.verisenseSessionStopFactoryTestReport(this.handle(), t), "stopFactoryTestReport");
  }

  /** Writes the unit's production configuration (`VerisenseMessages.buildProductionConfig`), 11 to 56
   * bytes: its ID, its board, its Bluetooth name and its passkey. The device resets when the link next
   * closes. One read from a unit gives a passkey that is set as zeros, and written back it would leave a
   * unit nobody can pair with: it is not sent, the result saying why, until its passkey is six digits,
   * or 0xFF for none. */
  writeProductionConfig(config: Uint8Array, t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(
      this.core.verisenseSessionWriteProductionConfig(this.handle(), config, t),
      "writeProductionConfig",
    );
  }

  /** Runs one of the firmware's single hardware tests, for the board's hardware version as
   * `runFactoryTestReport` takes it: complete if it passed, waited for 30 s. A NACK is a failure or a
   * refusal, which the firmware answers alike while a sensor records or streams. **LONG_TERM_FLASH, and
   * so ALL, erases a block of the logged data.** Throws a RangeError for another test, or a number out
   * of its range. */
  runHardwareTest(
    test: VerisenseHardwareTest,
    hardwareMajor: number,
    hardwareMinor: number,
    hardwareInternal: number,
    t = monotonicMs(),
  ): VerisenseSessionOutput {
    return this.operation(
      this.core.verisenseSessionRunHardwareTest(this.handle(), test, hardwareMajor, hardwareMinor, hardwareInternal, t),
      `runHardwareTest(${test}, ${hardwareMajor}, ${hardwareMinor}, ${hardwareInternal})`,
    );
  }

  /** Asks the device to take a firmware update, over the link the session runs on: complete on its ACK.
   * Over BLE its DFU service is there from the next connection; over USB it restarts in its bootloader,
   * as another USB device, and this link goes. The update is then a `VerisenseDfu`'s. */
  enterDfuMode(link: VerisenseLink, t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(this.core.verisenseSessionEnterDfuMode(this.handle(), link, t), `enterDfuMode(${link})`);
  }

  /** Has the device send dummy data for `durationMs` (1 to VERISENSE_THROUGHPUT_MAX_DURATION_MS; another
   * is not sent, the result saying why) and counts it: a "throughput" event, then the result, once the
   * link has been quiet for a second after the time asked for. */
  runThroughputTest(durationMs: number, t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(
      this.core.verisenseSessionRunThroughputTest(this.handle(), durationMs, t),
      `runThroughputTest(${durationMs})`,
    );
  }

  /** Gives a Pulse+'s algorithm hub a new application, `file` a .msbl file's bytes: a
   * "hubFirmwareProgress" as it takes each page, then its "hubFirmwareVersion". **The hub's application
   * is erased at the start**, so an upload that does not finish leaves the unit without PPG and heart rate
   * until one does. Not sent, the result saying why, for a file that is not the hub's, a board without
   * one, and over USB before firmware v2.02.001. */
  uploadHubFirmware(file: Uint8Array, link: VerisenseLink, t = monotonicMs()): VerisenseSessionOutput {
    return this.operation(
      this.core.verisenseSessionUploadHubFirmware(this.handle(), file, link, t),
      `uploadHubFirmware(${link})`,
    );
  }

  /** Asks the device for what it answers at once, from READY: one "queryResult", on its reply, on a
   * NACK, or with nothing for 3 s (30 s for the FLASH_LOOKUP_TABLE). Throws a RangeError for a code that
   * is not a query, and for SET_TIME, which takes a time: `setTime`. */
  query(query: VerisenseQuery, t = monotonicMs()): VerisenseSessionOutput {
    if (query === VerisenseQuery.SET_TIME) throw new RangeError("a clock is set with setTime, which takes the time");
    return this.operation(this.core.verisenseSessionQuery(this.handle(), query, 0, t), `query(${query})`);
  }

  /** Sets the device's clock, from READY, to `timeMs`: milliseconds since 1970 on the clock the host
   * means the device to keep, which its files are named and stamped by. One "queryResult", on its
   * ACK, a NACK, or with nothing for 3 s; a time before 1970 is not sent, the result saying so. Throws
   * a RangeError for a time that is not a whole number. */
  setTime(timeMs: number, t = monotonicMs()): VerisenseSessionOutput {
    if (!Number.isSafeInteger(timeMs)) throw new RangeError(`${timeMs} is not a whole number of milliseconds`);
    const code = this.core.verisenseSessionQuery(this.handle(), VerisenseQuery.SET_TIME, timeMs, t);
    return this.operation(code, `setTime(${timeMs})`);
  }

  get state(): State {
    const code = this.core.verisenseSessionState(this.handle());
    check(code, "VerisenseSession");
    return code as State;
  }

  /** When to `tick`, on the monotonic clock; null for no deadline. */
  get nextDeadline(): number | null {
    const d = this.core.verisenseSessionNextDeadline(this.handle());
    return d < 0 ? null : d;
  }

  /** The production configuration the device reported, as named fields; null before the bootstrap
   * has read it, or where it is erased. */
  get production(): FieldRecord | null {
    const core = this.core;
    const s = this.handle();
    const n = core.verisenseSessionProductionFieldCount(s);
    if (n === 0) return null;
    const fields: Record<string, number | string> = {};
    for (let i = 0; i < n; i++) {
      const key = core.verisenseSessionProductionFieldKey(s, i) ?? "";
      fields[key] = core.verisenseSessionProductionFieldText(s, i) ?? core.verisenseSessionProductionFieldNumber(s, i);
    }
    return fields;
  }

  /** The operational configuration as last read or written; null before, or where it is erased. */
  get operational(): Uint8Array<ArrayBuffer> | null {
    return this.core.verisenseSessionOperational(this.handle());
  }

  /** Frees the core's session. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.s) {
      this.core.verisenseSessionFree(this.s);
      this.s = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  private handle(): Handle {
    if (!this.s) throw new Error("this VerisenseSession is closed");
    return this.s;
  }

  /** An operation's output; a RangeError where the library took none of its numbers, nothing done. */
  private operation(code: number, what: string): VerisenseSessionOutput {
    if (code === ERROR_ARGUMENT) throw new RangeError(`${what}: a number out of its range`);
    return this.call(code);
  }

  private call(code: number): VerisenseSessionOutput {
    check(code, "VerisenseSession");
    const core = this.core;
    const s = this.s;
    const writes: VerisenseWrite[] = [];
    for (let w = core.verisenseSessionNextWrite(s); w !== null; w = core.verisenseSessionNextWrite(s)) {
      writes.push({ bytes: w, withResponse: core.verisenseSessionWriteWithResponse(s) === 1 });
    }
    const events: VerisenseSessionEvent[] = [];
    for (let kind = core.verisenseSessionNextEvent(s); kind !== 0; kind = core.verisenseSessionNextEvent(s)) {
      const values = core.verisenseSessionEventValues(s);
      const v = (i: number): number => values[i] ?? NaN;
      const message = (): string => core.verisenseSessionEventText(s) ?? "";
      const bytes = (): Uint8Array<ArrayBuffer> => core.verisenseSessionEventBytes(s) ?? new Uint8Array(0);
      if (kind === EVENT_STATE_CHANGED) {
        events.push({ type: "state", state: core.verisenseSessionEventState(s) as State });
      } else if (kind === EVENT_READY) {
        events.push({ type: "ready", production: this.production, operational: this.operational });
      } else if (kind === EVENT_RESULT) {
        events.push({
          type: "result",
          request: v(0) as VerisenseSessionRequest,
          complete: v(1) === 1,
          message: message(),
        });
      } else if (kind === EVENT_STREAM) events.push({ type: "stream", payload: bytes() });
      else if (kind === EVENT_SYNC_DATA) events.push({ type: "syncData", index: v(0), payload: bytes() });
      else if (kind === EVENT_SYNC_RESULT) {
        events.push({ type: "syncResult", complete: v(0) === 1, payloads: v(1), message: message() });
      } else if (kind === EVENT_DISCARDED) events.push({ type: "discarded", message: message() });
      else if (kind === EVENT_ERROR) events.push({ type: "error", cause: v(0) as VerisenseCause, message: message() });
      else if (kind === EVENT_CALIBRATION) {
        events.push({ type: "calibration", blocks: v(0) < 0 ? null : v(0), bytes: bytes() });
      } else if (kind === EVENT_PPG_LED_TEST_FAILED) {
        events.push({
          type: "ppgLedTestFailed",
          failure: v(0) as VerisensePpgLedTestFailure,
          hasMax86xxx: v(1) < 0 ? null : v(1) === 1,
        });
      } else if (kind === EVENT_DEBUG_REPLY) {
        events.push({ type: "debugReply", command: v(0) as VerisenseDebugCommand, bytes: bytes() });
      } else if (kind === EVENT_PAYLOAD_CRC_ERRORS) events.push({ type: "payloadCrcErrors", bankIndexes: Array.from(values) });
      else if (kind === EVENT_FACTORY_TEST_REPORT_TEXT) events.push({ type: "factoryTestReportText", text: message() });
      else if (kind === EVENT_FACTORY_TEST_REPORT) {
        events.push({ type: "factoryTestReport", outcome: v(0) as FactoryTestOutcome, report: message() });
      } else if (kind === EVENT_OPERATION_RESULT) {
        events.push({
          type: "operationResult",
          operation: v(0) as VerisenseOperation,
          command: v(0) === VerisenseOperation.DEBUG_COMMAND ? (v(2) as VerisenseDebugCommand) : null,
          test: v(0) === VerisenseOperation.HARDWARE_TEST ? (v(2) as VerisenseHardwareTest) : null,
          complete: v(1) === 1,
          message: message(),
        });
      } else if (kind === EVENT_QUERY_RESULT) {
        events.push({
          type: "queryResult",
          query: v(0) as VerisenseQuery,
          complete: v(1) === 1,
          payload: core.verisenseSessionEventBytes(s),
          message: message(),
        });
      } else if (kind === EVENT_THROUGHPUT) {
        events.push({ type: "throughput", bytes: v(0), chunks: v(1), elapsedMs: v(2), bytesPerSecond: v(3) });
      } else if (kind === EVENT_HUB_FIRMWARE_PROGRESS) {
        events.push({ type: "hubFirmwareProgress", page: v(0), pages: v(1) });
      } else if (kind === EVENT_HUB_FIRMWARE_VERSION) events.push({ type: "hubFirmwareVersion", version: message() });
      else throw new Error(`unknown Verisense session event ${kind} from the shimmer-host-core library`);
    }
    return { writes, events };
  }
}

/** What to do after a connection's attempt failed. */
export type VerisenseRetry =
  /** Try again: the retry about to be made (from 1), and why ("request-timeout",
   * "gatt-disconnected" or "unexpected-response-property"). */
  | { readonly kind: "again"; readonly retry: number; readonly reason: string }
  /** The host's own disconnect came while the attempt ran: no more. */
  | { readonly kind: "cancelled" }
  /** Not worth another, or none left. */
  | { readonly kind: "giveUp" };

/**
 * Whether a host tries a Verisense connection again, across the sessions of its attempts: after a
 * timeout, a link lost or an unexpected reply during the bootstrap, as many times as `retries`
 * says; never once the host itself has disconnected while an attempt ran. Close it
 * when done.
 */
export class VerisenseConnectRetry {
  private readonly core: Core;
  private r: Handle;

  /** Whether a host tries a Verisense connection again, `retries` times after the first. Close it
   * when done. */
  constructor(lib: HostCore, retries = VERISENSE_CONNECT_RETRIES) {
    const core = lib.core;
    if (!Number.isInteger(retries) || retries < 0) throw new RangeError(`${retries} retries is not a whole number`);
    this.core = core;
    this.r = core.verisenseConnectRetryNew(retries);
  }

  /** A fresh round of attempts: what came before, a cancel among it, is forgotten. */
  begin(): void {
    check(this.core.verisenseConnectRetryBegin(this.handle()), "VerisenseConnectRetry");
  }

  /** The host disconnected: the attempt under way is the last. */
  cancel(): void {
    check(this.core.verisenseConnectRetryCancel(this.handle()), "VerisenseConnectRetry");
  }

  /** The attempt failed: the session's "error" cause, or null for any other failure (the link did
   * not open, Bluetooth is off). */
  failed(cause: VerisenseCause | null): VerisenseRetry {
    const r = this.handle();
    const code = this.core.verisenseConnectRetryFailed(r, cause ?? -1);
    check(code, "VerisenseConnectRetry");
    if (code === 1) {
      const reason = this.core.verisenseConnectRetryReason(r) ?? "";
      return { kind: "again", retry: this.core.verisenseConnectRetryAgain(r), reason };
    }
    return code === 2 ? { kind: "cancelled" } : { kind: "giveUp" };
  }

  /** Frees the core's retries. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.r) {
      this.core.verisenseConnectRetryFree(this.r);
      this.r = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  private handle(): Handle {
    if (!this.r) throw new Error("this VerisenseConnectRetry is closed");
    return this.r;
  }
}
