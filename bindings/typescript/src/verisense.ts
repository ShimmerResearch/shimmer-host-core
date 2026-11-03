/** A Verisense's messages and its operational configuration, by the shimmer-logandstream library
 * through its C ABI. */

import {
  ERROR_INTERNAL,
  ERROR_REFUSED,
  VERISENSE_RECEIVED_MESSAGE,
  VERISENSE_RECEIVED_NONE,
  type Core,
  type Handle,
} from "./core.ts";
import type { Setting, SettingOption } from "./types.ts";

/** The requests a host writes, as the C ABI numbers them (SHIMMER_VERISENSE_REQUEST_). */
export const VerisenseRequest = {
  READ_STATUS: 1,
  /** The status with the battery measured afresh. */
  READ_STATUS2: 2,
  READ_PENDING_EVENTS: 3,
  START_STREAMING: 4,
  STOP_STREAMING: 5,
  /** Takes a time: `VerisenseMessages.writeTime`. */
  WRITE_TIME: 6,
  READ_TIME: 7,
  READ_LOGGED_DATA: 8,
  WRITE_LOGGED_DATA_ACK: 9,
  WRITE_LOGGED_DATA_NACK: 10,
  /** Takes a configuration: `VerisenseMessages.writeProductionConfig`. */
  WRITE_PRODUCTION_CONFIG: 11,
  READ_PRODUCTION_CONFIG: 12,
  READ_OPERATIONAL_CONFIG: 13,
  /** Takes a configuration: `VerisenseMessages.writeOperationalConfig`. */
  WRITE_OPERATIONAL_CONFIG: 14,
  WRITE_DISCONNECT_DEVICE_SIDE: 15,
  READ_RWC_SCHEDULE: 16,
  READ_FLASH_LOOKUP_TABLE: 17,
  READ_SENSOR_EVENT_LOG: 18,
  READ_RECORD_BUFFER_DETAILS: 19,
  /** Takes the production configuration: `VerisenseMessages.readBleLinkParameters`. */
  READ_BLE_LINK_PARAMETERS: 20,
  /** Takes the production configuration: `VerisenseMessages.writeBleLinkOptimisation`. */
  WRITE_BLE_LINK_OPTIMISATION: 21,
  WRITE_ERASE_PRODUCTION_CONFIGURATION: 22,
  WRITE_ERASE_OPERATIONAL_CONFIGURATION: 23,
  WRITE_CLEAR_PENDING_EVENTS: 24,
  /** Erases the logged data and the flash lookup table. */
  WRITE_ERASE_LOGGED_DATA: 25,
} as const;
export type VerisenseRequest = (typeof VerisenseRequest)[keyof typeof VerisenseRequest];

/** The requests that take something, each built by the method named for it. */
const TAKE_SOMETHING: readonly VerisenseRequest[] = [
  VerisenseRequest.WRITE_TIME,
  VerisenseRequest.WRITE_PRODUCTION_CONFIG,
  VerisenseRequest.WRITE_OPERATIONAL_CONFIG,
  VerisenseRequest.READ_BLE_LINK_PARAMETERS,
  VerisenseRequest.WRITE_BLE_LINK_OPTIMISATION,
];

/** The payloads the library reads, as the C ABI numbers them (SHIMMER_VERISENSE_PAYLOAD_). */
export const VerisensePayloadKind = {
  /** The STATUS and STATUS2 responses. */
  STATUS: 1,
  /** With what its board decides: the charger chip and whether the battery is a fixed LiPo. */
  PRODUCTION_CONFIG: 2,
  TIME: 3,
  PENDING_EVENTS: 4,
  RWC_SCHEDULE: 5,
  /** An entry per buffer. */
  RECORD_BUFFER_DETAILS: 6,
  /** An entry per event. */
  EVENT_LOG: 7,
  /** The tail and head, and an entry per bank. */
  FLASH_LOOKUP_TABLE: 8,
  /** An entry per bank index. */
  CRC_ERROR_BANK_INDEXES: 9,
  BLE_LINK_PARAMETERS: 10,
} as const;
export type VerisensePayloadKind = (typeof VerisensePayloadKind)[keyof typeof VerisensePayloadKind];

/** Named fields, in the order the library gives them: each a number or text. */
export type VerisenseFields = Readonly<Record<string, number | string>>;

/**
 * A payload a Verisense sent, read as named fields (`VerisenseMessages.parsePayload`): every kind
 * the same way. `fields` are the payload's own; each of `entries` is one of its entries (a record
 * buffer, an event-log entry, a bank of the flash lookup table, a bank index). A field is a number or
 * text, named as the library names it in every binding ("battery_level_millivolts",
 * "verisense_id"); a field the payload does not hold (a status too short for it, say) is not there.
 * A flag is 1 or 0; an enum's value is text, its name as the Java driver and the firmware write it
 * ("CHARGING", "BATTERY_VOLTAGE").
 */
export interface VerisensePayload {
  readonly kind: VerisensePayloadKind;
  readonly fields: VerisenseFields;
  readonly entries: readonly VerisenseFields[];
}

/** What a notification completed: a message, or bytes skipped. */
export type VerisenseReceived =
  | { readonly type: "message"; readonly header: number; readonly payload: Uint8Array<ArrayBuffer> }
  /** Bytes no message the device sends can start with, or that started a stream message whose CRC
   * failed. */
  | { readonly type: "dropped"; readonly dropped: number };

/** A refusal throws with the core's reason, read at once. */
function check(code: number, refusal: () => string | null, what: string): void {
  if (code === ERROR_REFUSED) throw new RangeError(refusal() ?? "refused");
  if (code === ERROR_INTERNAL) {
    throw new Error(`the shimmer-logandstream library failed internally; ${what} can no longer be used`);
  }
  if (code < 0) throw new Error(`the shimmer-logandstream library refused the call (${code})`);
}

/**
 * A Verisense's messages on one BLE link. A Verisense speaks its own protocol, not LogAndStream:
 * messages of a header byte (the command in its high nibble, the property in its low), a payload
 * length and the payload.
 *
 * `request` and the methods named for the requests that take something build each request the
 * host writes, as one write: as the Java driver's VerisenseProtocolByteCommunication writes it, or
 * as the firmware's protocol document gives it where the driver has none. A request the firmware
 * would refuse is refused here, with a RangeError and why. `receive` takes each notification as it
 * arrived, and returns the messages it completed and the bytes skipped before one: a message may
 * arrive across notifications, and several in one. One not finished is kept until `reset`, which
 * the host calls as it writes each request. `parsePayload` reads a message's payload as named
 * fields. Which reply answers which request, and when to give up waiting, are the host's.
 *
 *     const m = lib.verisenseMessages();
 *     await link.write(m.request(VerisenseRequest.READ_STATUS));
 *     for (const r of m.receive(notification)) {
 *       if (r.type === "message") status = m.parsePayload(VerisensePayloadKind.STATUS, r.payload);
 *     }
 *
 * Close it when done (or `using` it).
 */
export class VerisenseMessages {
  private readonly core: Core;
  private m: Handle;

  /** @internal Use `LogAndStream.verisenseMessages()`. */
  constructor(core: Core) {
    this.core = core;
    this.m = core.verisenseNew();
  }

  /** A request that takes nothing. Throws a RangeError for one that takes something: use the
   * method named for it. */
  request(request: VerisenseRequest): Uint8Array<ArrayBuffer> {
    if (TAKE_SOMETHING.includes(request)) {
      throw new RangeError(`request ${request} takes something: use the method named for it`);
    }
    return this.build(request, 0, new Uint8Array(0));
  }

  /** Sets the device's clock to `timeMs`, milliseconds since 1970 on the clock the host means it to
   * keep. Throws a RangeError for a time before 1970. */
  writeTime(timeMs: number): Uint8Array<ArrayBuffer> {
    return this.build(VerisenseRequest.WRITE_TIME, timeMs, new Uint8Array(0));
  }

  /** Writes a production configuration. Throws a RangeError outside 11 to 56 bytes, which the
   * firmware refuses. */
  writeProductionConfig(config: Uint8Array): Uint8Array<ArrayBuffer> {
    return this.build(VerisenseRequest.WRITE_PRODUCTION_CONFIG, 0, config);
  }

  /** Writes an operational configuration (`VerisenseOperationalConfig.bytes`). Throws a RangeError
   * under 50 bytes, which the firmware refuses. */
  writeOperationalConfig(config: Uint8Array): Uint8Array<ArrayBuffer> {
    return this.build(VerisenseRequest.WRITE_OPERATIONAL_CONFIG, 0, config);
  }

  /** Reads the BLE link's parameters, from firmware v1.04.023 on: `productionConfig` is the
   * production configuration the device sent, whose firmware decides; null where it has not been
   * read. Throws a RangeError before v1.04.023, or where the firmware is not known. */
  readBleLinkParameters(productionConfig: Uint8Array | null): Uint8Array<ArrayBuffer> {
    return this.build(VerisenseRequest.READ_BLE_LINK_PARAMETERS, 0, productionConfig ?? new Uint8Array(0));
  }

  /** Asks the device to speed the BLE link up, as `readBleLinkParameters`. */
  writeBleLinkOptimisation(productionConfig: Uint8Array | null): Uint8Array<ArrayBuffer> {
    return this.build(VerisenseRequest.WRITE_BLE_LINK_OPTIMISATION, 0, productionConfig ?? new Uint8Array(0));
  }

  /** One notification, as it arrived: the messages it completed, and the bytes skipped, in order. */
  receive(notification: Uint8Array): VerisenseReceived[] {
    const core = this.core;
    const m = this.handle();
    this.check(core.verisenseReceive(m, notification));
    const received: VerisenseReceived[] = [];
    for (let kind = core.verisenseNextReceived(m); kind !== VERISENSE_RECEIVED_NONE; kind = core.verisenseNextReceived(m)) {
      if (kind === VERISENSE_RECEIVED_MESSAGE) {
        const header = core.verisenseReceivedHeader(m);
        received.push({ type: "message", header, payload: core.verisenseReceivedPayload(m) ?? new Uint8Array(0) });
      } else {
        received.push({ type: "dropped", dropped: core.verisenseReceivedDropped(m) });
      }
    }
    return received;
  }

  /** Drops the bytes of a message not yet finished: call it as each request is written, so that a
   * reply no longer awaited cannot take the next reply's bytes. */
  reset(): void {
    this.check(this.core.verisenseReset(this.handle()));
  }

  /** Reads a payload as named fields. Throws a RangeError with why for a payload shorter than the
   * firmware ever sends, or of a shape it never sends. */
  parsePayload(kind: VerisensePayloadKind, payload: Uint8Array): VerisensePayload {
    const core = this.core;
    const m = this.handle();
    this.check(core.verisenseParsePayload(m, kind, payload));
    const records: VerisenseFields[] = [];
    for (let r = 0, n = core.verisensePayloadRecordCount(m); r < n; r++) {
      const fields: Record<string, number | string> = {};
      for (let i = 0, k = core.verisensePayloadFieldCount(m, r); i < k; i++) {
        const key = core.verisensePayloadFieldKey(m, r, i) ?? "";
        fields[key] = core.verisensePayloadFieldText(m, r, i) ?? core.verisensePayloadFieldNumber(m, r, i);
      }
      records.push(fields);
    }
    return { kind, fields: records[0] ?? {}, entries: records.slice(1) };
  }

  /** Whether a data response's payload passes its CRC: the host answers it with
   * WRITE_LOGGED_DATA_ACK, or WRITE_LOGGED_DATA_NACK when it fails. */
  crcCheck(payload: Uint8Array): boolean {
    return this.core.verisenseCrcCheck(payload) === 1;
  }

  /** Frees the core's messages. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.m) {
      this.core.verisenseFree(this.m);
      this.m = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private build(request: VerisenseRequest, timeMs: number, data: Uint8Array): Uint8Array<ArrayBuffer> {
    const m = this.handle();
    this.check(this.core.verisenseRequest(m, request, timeMs, data));
    return this.core.verisenseRequestBytes(m) ?? new Uint8Array(0);
  }

  private handle(): Handle {
    if (!this.m) throw new Error("these VerisenseMessages are closed");
    return this.m;
  }

  private check(code: number): void {
    check(code, () => this.core.verisenseRefusal(this.handle()), "these VerisenseMessages");
  }
}

/** A Verisense's board and firmware, as its production configuration gives them. */
export interface VerisenseBoard {
  readonly hardwareMajor: number;
  readonly hardwareMinor: number;
  readonly firmwareMajor: number;
  readonly firmwareMinor: number;
  readonly firmwareInternal: number;
}

/**
 * A Verisense's operational configuration under edit: made from the bytes the device sent
 * (READ_OPERATIONAL_CONFIG) on the board and firmware its production configuration gives
 * (`LogAndStream.verisenseOperationalConfig`), and padded to the second-generation layout's 92
 * bytes, so that every field is there. The host writes `bytes` with
 * `VerisenseMessages.writeOperationalConfig`.
 *
 * Settings are numbers by name ("accel1_rate", "bluetooth_enabled", ...): `settings` lists those
 * the board and firmware have, each with a label and its options where it is a choice, worded as the
 * firmware's documentation words them; every one can be set. `set` writes a setting into its field
 * alone, a value past the field's limits held to them. Sensors are turned on and off by name
 * ("accel1", "gsr", ...): a sensor turned on whose rate is off gets a rate, and a rate is turned off
 * with the last sensor sharing it. After any change Bluetooth and USB are kept as the firmware keeps
 * them: never both off, and Bluetooth on for firmware before v2.01.003 or of no known version. Each
 * change returns what else it made, one note each. A change that is refused (no such setting or
 * sensor, a code the firmware reserves) throws a RangeError with the core's reason, and changes
 * nothing.
 *
 * Close it when done (or `using` it).
 */
export class VerisenseOperationalConfig {
  private readonly core: Core;
  private c: Handle;

  /** @internal Use `LogAndStream.verisenseOperationalConfig()`. */
  constructor(core: Core, handle: Handle) {
    this.core = core;
    this.c = handle;
  }

  /** The bytes as edited so far, to write with `VerisenseMessages.writeOperationalConfig`; a copy. */
  get bytes(): Uint8Array<ArrayBuffer> {
    return this.core.verisenseConfigBytes(this.handle()) ?? new Uint8Array(0);
  }

  /** The settings this board and firmware have: every one a number, and settable. */
  get settings(): Setting[] {
    const core = this.core;
    const c = this.handle();
    const settings: Setting[] = [];
    for (let i = 0, n = core.verisenseConfigSettingCount(c); i < n; i++) {
      const options: SettingOption[] = [];
      for (let j = 0, k = core.verisenseConfigSettingOptionCount(c, i); j < k; j++) {
        options.push({
          value: core.verisenseConfigSettingOptionValue(c, i, j),
          label: core.verisenseConfigSettingOptionLabel(c, i, j) ?? "",
        });
      }
      settings.push({
        key: core.verisenseConfigSettingKey(c, i) ?? "",
        label: core.verisenseConfigSettingLabel(c, i) ?? "",
        isText: false,
        readOnly: null,
        options,
      });
    }
    return settings;
  }

  /** A setting's value: the code or number its field holds. Throws a RangeError for a setting this
   * configuration does not have. */
  get(key: string): number {
    const [code, value] = this.core.verisenseConfigGet(this.handle(), key);
    this.check(code);
    return value;
  }

  /** Writes a setting into its field alone; what else that changed (Bluetooth and USB kept as the
   * firmware keeps them), one note each. Throws a RangeError with why for a setting this
   * configuration does not have, or a code the firmware reserves. */
  set(key: string, value: number): string[] {
    this.check(this.core.verisenseConfigSet(this.handle(), key, value));
    return this.notes();
  }

  /** The sensors this board can turn on, by name (e.g. "accel1", "gsr"). */
  get sensors(): string[] {
    const c = this.handle();
    const sensors: string[] = [];
    for (let i = 0, n = this.core.verisenseConfigSensorCount(c); i < n; i++) {
      sensors.push(this.core.verisenseConfigSensorKey(c, i) ?? "");
    }
    return sensors;
  }

  /** Whether a sensor is on. Throws a RangeError for a sensor this board does not have. */
  sensorEnabled(key: string): boolean {
    const on = this.core.verisenseConfigSensorEnabled(this.handle(), key);
    if (on < 0) throw new RangeError(`this board has no sensor ${key}`);
    return on === 1;
  }

  /** Turns a sensor on or off; what else that changed (its rate, Bluetooth and USB), one note each.
   * Throws a RangeError with why for a sensor this board does not have. */
  setSensorEnabled(key: string, on: boolean): string[] {
    this.check(this.core.verisenseConfigSetSensorEnabled(this.handle(), key, on));
    return this.notes();
  }

  /** Frees the core's configuration. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.c) {
      this.core.verisenseConfigFree(this.c);
      this.c = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): Handle {
    if (!this.c) throw new Error("this VerisenseOperationalConfig is closed");
    return this.c;
  }

  private notes(): string[] {
    const c = this.handle();
    const notes: string[] = [];
    for (let i = 0, n = this.core.verisenseConfigNoteCount(c); i < n; i++) notes.push(this.core.verisenseConfigNote(c, i) ?? "");
    return notes;
  }

  private check(code: number): void {
    check(code, () => this.core.verisenseConfigRefusal(this.handle()), "this VerisenseOperationalConfig");
  }
}
