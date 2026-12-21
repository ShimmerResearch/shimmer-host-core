/** A device's configuration under edit, by the shimmer-host-core library through its C ABI. */

import { ERROR_INTERNAL, ERROR_REFUSED, type Core, type Handle } from "../core.ts";
import type { LogAndStreamProtocol } from "./protocol.ts";
import {
  type BoardSupport,
  ButtonLogging,
  type ButtonLogModeBehaviour,
  type ButtonLoggingOption,
  ButtonMode,
  type ButtonModeParts,
  type DeviceIdentity,
  type ExgMode,
  type RateRow,
} from "./types.ts";
import type { Setting, SettingOption } from "../types.ts";
import type { HostCore } from "../library.ts";

/**
 * A device's configuration bytes under edit, changed as the Java driver changes them: a connected
 * device's (`LogAndStreamProtocol.editConfiguration()`), or bytes read some other way with the
 * device's hardware, firmware and expansion board (`Configuration.fromBytes`).
 *
 * Each change is edited into the bytes; only the fields it owns change, and nothing reaches the
 * device until the host writes `bytes` with `LogAndStreamProtocol.writeConfiguration`. Settings are
 * numbers or text, by name ("gyro_range", "gsr_range", "device_name", ...): `settings` lists those
 * this device has, with the Java driver's labels, their options and why one is read-only, and
 * `get`, `set`, `getText` and `setText` read and change them. A range change also writes the
 * device's calibration for the new range, as the driver does. Sensors are turned on and off by
 * name ("gyro", "gsr", ...) with the driver's rules: `setSensorEnabled` turns off the sensors a
 * change conflicts with, applies each sensor's defaults and the expansion power, and returns what
 * else it changed. `problems` says what the bytes as they stand break. A change that is refused
 * (no such setting or sensor, a read-only setting, a value it does not take) throws a RangeError
 * with the core's reason, and changes nothing. The settings and their options can change with an
 * edit (a rate's options follow its low-power mode): read them again after one.
 *
 * The event channel's settings (configuration byte 232: "button_mode", "log_triggers",
 * "ttl_input") and audio recording's (byte 233, a Shimmer3R's: "audio_mode", "sound_level") are
 * offered only where the firmware has the byte (C ABI 22): a connected device's where it had said
 * so when the configuration was taken (probe first), and bytes read some other way once the host
 * says so (`setEventChannel`, `setAudio`). "log_triggers" is held, not offered, while "button_mode"
 * is "As before" (`settingGate` says why), and is still read and set by name. Raw audio records speech: ask the user before writing an
 * "audio_mode" that keeps it (`audioModeRecordsSpeech`). `applyFirmwareRules` makes
 * the checks the connected device's firmware will make on the bytes, before they are written.
 *
 *     const c = p.editConfiguration()!;
 *     c.set("gsr_range", 1);
 *     const notes = c.setSensorEnabled("gsr", true);   // what else the rules changed
 *     p.writeConfiguration(c.bytes);
 *     c.close();
 *
 * Close it when done (or `using` it).
 */
export class Configuration {
  private readonly core: Core;
  private c: Handle;

  /** @internal Use `LogAndStreamProtocol.editConfiguration()` or `Configuration.fromBytes()`. */
  constructor(core: Core, handle: Handle) {
    this.core = core;
    this.c = handle;
  }

  /**
   * Configuration bytes read some other way (a docked device's, a file's), to edit: from a
   * LogAndStream device with this hardware version, firmware version and expansion board (a
   * `DeviceIdentity` will do). Throws for bytes too short to be a configuration, or hardware or
   * firmware this library does not support. A connected device's is `protocol.editConfiguration()`.
   * It offers the event channel's settings and audio recording's once the host says the firmware
   * has them (`Configuration.setEventChannel`, `setAudio`). Close it when done.
   */
  static fromBytes(lib: HostCore, data: Uint8Array, device: Omit<DeviceIdentity, "firmwareIdentifier">): Configuration {
    const core = lib.core;
    const c = core.logandstreamConfigNew(
      device.hardwareVersion,
      device.firmwareMajor,
      device.firmwareMinor,
      device.firmwareInternal,
      device.expansionBoardId,
      device.expansionBoardRevision,
      device.expansionBoardSpecial,
      data,
    );
    if (!c) {
      throw new RangeError("bytes too short to be a configuration, or hardware or firmware this library does not support");
    }
    return new Configuration(core, c);
  }

  /** The bytes as edited so far, to write with `LogAndStreamProtocol.writeConfiguration`; a copy. */
  get bytes(): Uint8Array<ArrayBuffer> {
    return this.core.logandstreamConfigBytes(this.handle()) ?? new Uint8Array(0);
  }

  /** The sampling rate the bytes hold, in Hz. */
  get samplingRate(): number {
    return this.core.logandstreamConfigSamplingRate(this.handle());
  }

  /** Sets the sampling rate as the Java driver does: corrected to one the device's clock divides
   * to, and every sensor's own rate re-derived from it. */
  setSamplingRate(rateHz: number): void {
    this.check(this.core.logandstreamConfigSetSamplingRate(this.handle(), rateHz));
  }

  /** The settings this device has, as they stand: read them again after an edit. */
  get settings(): Setting[] {
    const core = this.core;
    const c = this.handle();
    const settings: Setting[] = [];
    for (let i = 0, n = core.logandstreamConfigSettingCount(c); i < n; i++) {
      const options: SettingOption[] = [];
      for (let j = 0, m = core.logandstreamConfigSettingOptionCount(c, i); j < m; j++) {
        options.push({
          value: core.logandstreamConfigSettingOptionValue(c, i, j),
          label: core.logandstreamConfigSettingOptionLabel(c, i, j) ?? "",
        });
      }
      settings.push({
        key: core.logandstreamConfigSettingKey(c, i) ?? "",
        label: core.logandstreamConfigSettingLabel(c, i) ?? "",
        isText: core.logandstreamConfigSettingIsText(c, i) === 1,
        readOnly: core.logandstreamConfigSettingReadOnly(c, i),
        options,
      });
    }
    return settings;
  }

  /** A number setting's value: an option's value, or the number itself. Throws for a setting this
   * configuration does not have, or a text one. */
  get(key: string): number {
    const [code, value] = this.core.logandstreamConfigGet(this.handle(), key);
    this.check(code);
    return value;
  }

  /** Sets a number setting as the Java driver sets it. Throws a RangeError with why for a setting
   * this configuration does not have, one that is read-only, or a value it does not take. */
  set(key: string, value: number): void {
    this.check(this.core.logandstreamConfigSet(this.handle(), key, value));
  }

  /** A text setting's value. Throws for a setting this configuration does not have, or a number
   * one. */
  getText(key: string): string {
    const text = this.core.logandstreamConfigGetText(this.handle(), key);
    if (text === null) throw new RangeError(`no text setting ${key}`);
    return text;
  }

  /** What a text setting becomes when it is set empty (C ABI 45), for a host to show as the
   * field's placeholder: "device_name" "Shimmer_" and the last four hex digits of the MAC address
   * the bytes hold, "trial_name" "DefaultTrial", as the Java driver names them. Throws as
   * `getText` does. */
  defaultText(key: string): string {
    const text = this.core.logandstreamConfigDefaultText(this.handle(), key);
    if (text === null) throw new RangeError(`no text setting ${key}`);
    return text;
  }

  /** Whether the bytes were never written (C ABI 45): the first six are 0xFF, as an erased
   * configuration memory reads, until a host writes the device a configuration. */
  get blank(): boolean {
    const blank = this.core.logandstreamConfigBlank(this.handle());
    this.check(blank);
    return blank === 1;
  }

  /** Sets a text setting as the Java driver sets it. Throws a RangeError with why, as `set`. */
  setText(key: string, text: string): void {
    this.check(this.core.logandstreamConfigSetText(this.handle(), key, text));
  }

  /** The sensors this device can turn on, by name (e.g. "gyro", "gsr"). */
  get sensors(): string[] {
    const c = this.handle();
    const sensors: string[] = [];
    for (let i = 0, n = this.core.logandstreamConfigSensorCount(c); i < n; i++) sensors.push(this.core.logandstreamConfigSensorKey(c, i) ?? "");
    return sensors;
  }

  /** Whether a sensor is on. Throws for a sensor this device does not have. */
  sensorEnabled(key: string): boolean {
    const on = this.core.logandstreamConfigSensorEnabled(this.handle(), key);
    if (on < 0) throw new RangeError(`this device has no sensor ${key}`);
    return on === 1;
  }

  /** Turns a sensor on or off with the Java driver's rules; what else that changed (a conflicting
   * sensor turned off, the expansion power), one note each. Throws a RangeError with why for a
   * sensor this device does not have. */
  setSensorEnabled(key: string, on: boolean): string[] {
    const c = this.handle();
    this.check(this.core.logandstreamConfigSetSensorEnabled(c, key, on));
    const notes: string[] = [];
    for (let i = 0, n = this.core.logandstreamConfigNoteCount(c); i < n; i++) notes.push(this.core.logandstreamConfigNote(c, i) ?? "");
    return notes;
  }

  /** Why a sensor cannot be turned on (C ABI 34), or null when it can: the board does not carry it
   * (the boards that do, and this one, are named), the hardware has no such part, or this firmware
   * release has no command that writes it. A sensor that conflicts with one that is on can be turned
   * on, which turns the other off, and is not held here. A name the library has no sensor of gets
   * its own reason. */
  sensorUnavailable(key: string): string | null {
    return this.core.logandstreamConfigSensorUnavailable(this.handle(), key);
  }

  /** The ExG modes this device has, in a picker's order (ECG, EMG, test signal, respiration, three
   * unipolar inputs, custom); none for a device without ExG (C ABI 34). */
  get exgModes(): ExgMode[] {
    const c = this.handle();
    const modes: ExgMode[] = [];
    for (let i = 0, n = this.core.logandstreamConfigExgModeCount(c); i < n; i++) {
      modes.push({ label: this.core.logandstreamConfigExgModeLabel(c, i) ?? "", sensor: this.core.logandstreamConfigExgModeSensor(c, i) ?? "" });
    }
    return modes;
  }

  /** The index in `exgModes` of the mode the chips are in; -1 for none. */
  get exgMode(): number {
    return this.core.logandstreamConfigExgMode(this.handle());
  }

  /** Puts the ExG chips in mode `i` of `exgModes`, or off for -1: the mode's preset registers and the
   * resolution's enable bits as the Java driver sets them when its sensor is turned on, the other
   * modes off with it, so two are never on together. What else it changed, one note each. Throws a
   * RangeError with why for an index the device does not have. */
  setExgMode(i: number): string[] {
    if (!Number.isInteger(i) || i < -1 || i > 0x7fffffff) {
      throw new RangeError(`this device has no ExG mode ${i}`);
    }
    const c = this.handle();
    this.check(this.core.logandstreamConfigSetExgMode(c, i));
    const notes: string[] = [];
    for (let j = 0, n = this.core.logandstreamConfigNoteCount(c); j < n; j++) notes.push(this.core.logandstreamConfigNote(c, j) ?? "");
    return notes;
  }

  /** Replaces ExG chip `chip`'s (0 or 1) ten register bytes, configuration bytes 10-19 and then
   * 20-29, as a host sets a bank it edits by hand (C ABI 47). Only those bytes change: `exgMode`,
   * the sensors and the ExG settings then read what the bank holds, and this configuration keeps
   * all it knows of the device it was read from (its calibrations, the button mode it was read
   * in), which one made again from these bytes loses. Throws a RangeError with why for another
   * chip, or for anything but ten bytes, changing nothing. */
  setExgRegisters(chip: number, registers: Uint8Array | readonly number[]): void {
    if (!Number.isInteger(chip) || chip < 0 || chip > 0xffffffff) {
      throw new RangeError(`no ExG chip ${chip}: the chips are 0 and 1`);
    }
    const bytes = registers instanceof Uint8Array ? registers : Uint8Array.from(registers);
    this.check(this.core.logandstreamConfigSetExgRegisters(this.handle(), chip, bytes));
  }

  /** Gives this configuration a calibration dump (C ABI 48): a docked unit's card file,
   * `/Calibration/calib_<the last four hex digits of its MAC>` (the folder may be lower-case), or a
   * calibration dump read over Bluetooth. A unit read through a dock or its USB port
   * (`DockProtocol.editConfiguration()`, `Configuration.fromBytes`) gives its configuration and no
   * calibrations; with the file given, a range change writes the unit's own calibration for the new
   * range, not the range's default. Each record for a sensor and range the device has replaces
   * what this configuration held, except one for a range `setCalibrationForRange` typed. The card's
   * file is the unit's calibrations, as Consensys takes it: the calibration blocks of the ranges in
   * use take the file's records where they differ, and nothing else changes. Returns how many
   * records it took: 0, changing nothing, for bytes that are not this kind of device's dump. */
  applyCalibrationDump(dump: Uint8Array | readonly number[]): number {
    const bytes = dump instanceof Uint8Array ? dump : Uint8Array.from(dump);
    const taken = this.core.logandstreamConfigApplyCalibrationDump(this.handle(), bytes);
    this.check(taken);
    return taken;
  }

  /** Sets a sensor's calibration (its dump sensor ID, as `LogAndStreamProtocol.writeCalibration`
   * takes it) at any of its ranges, as a person types one (C ABI 48): its offset (3 values),
   * sensitivity (3) and alignment (9, by rows), dated `calibTimeMs` (milliseconds since 1970, by
   * this host's clock).
   * For the range in use the sensor's calibration block takes it; for another range no byte
   * changes, and a later change to that range writes it. A dump given later
   * (`applyCalibrationDump`) leaves it as typed. A Shimmer3 LSM303DLHC's mag block holds the
   * calibration of the mag range set, as the firmware files it. Throws a RangeError with why for a
   * sensor or range the device has no calibration for, values that are not 3, 3 and 9 or not
   * numbers, or a time before 1970, changing nothing. */
  setCalibrationForRange(
    sensorId: number,
    range: number,
    offset: ArrayLike<number>,
    sensitivity: ArrayLike<number>,
    alignment: ArrayLike<number>,
    calibTimeMs: number,
  ): void {
    if (offset.length !== 3 || sensitivity.length !== 3 || alignment.length !== 9) {
      throw new RangeError(
        `a calibration is 3 offsets, 3 sensitivities and 9 alignment values, not ${offset.length}, ${sensitivity.length} and ${alignment.length}`,
      );
    }
    const id = (n: number) => Number.isInteger(n) && n >= 0 && n <= 0xffffffff;
    if (!id(sensorId) || !id(range)) {
      throw new RangeError(`the device has no calibration for sensor ${sensorId} at range ${range}`);
    }
    if (!Number.isSafeInteger(calibTimeMs)) {
      throw new RangeError(`a calibration time is whole milliseconds since 1970, not ${calibTimeMs}`);
    }
    this.check(
      this.core.logandstreamConfigSetCalibrationForRange(this.handle(), sensorId, range, offset, sensitivity, alignment, calibTimeMs),
    );
  }

  /** The calibration dump to write back to the docked unit's card (C ABI 48), to
   * `/Calibration/calib_<the last four hex digits of its MAC>`, after the configuration is written
   * through the dock: at undock the unit reads the file and takes its calibrations. It holds every
   * sensor and range this configuration holds, the file's records and the calibrations typed
   * since. Null until a dump was given (`applyCalibrationDump`): without one, the unit's ranges
   * the host never saw would be written back as defaults. */
  calibrationDump(): Uint8Array<ArrayBuffer> | null {
    return this.core.logandstreamConfigCalibrationDump(this.handle());
  }

  /** Each enabled sensor's own rate against the sampling rate (C ABI 34): the gyroscope, the
   * wide-range accelerometer and the magnetometer, in that order; a sensor that is off or powered
   * down has no row. Whether a slower sensor is a fault is `problems`'s. */
  get rateRows(): RateRow[] {
    const c = this.handle();
    const rows: RateRow[] = [];
    for (let i = 0, n = this.core.logandstreamConfigRateRowCount(c); i < n; i++) {
      const [code, sensor, hz, covers] = this.core.logandstreamConfigRateRow(c, i);
      this.check(code);
      rows.push({ sensor: sensor ?? "", hz, covers: covers === 1 });
    }
    return rows;
  }

  /** Why a setting is held or hidden on this configuration (C ABI 34), or null when it is free: the
   * event channel's settings until the device has said it has the channel, the audio ones on a
   * Shimmer3 (no microphone) and on a Shimmer3R until the device has said it records audio, and
   * "tcxo", which is no setting here, always: the firmware clears it on every write. */
  settingGate(key: string): string | null {
    return this.core.logandstreamConfigSettingGate(this.handle(), key);
  }

  /** What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an
   * IMU slower than the sampling rate. Empty if nothing. */
  get problems(): string[] {
    const c = this.handle();
    const problems: string[] = [];
    for (let i = 0, n = this.core.logandstreamConfigProblemCount(c); i < n; i++) problems.push(this.core.logandstreamConfigProblem(c, i) ?? "");
    return problems;
  }

  /** What the device's board supports of the event channel's inputs, as the firmware decides it
   * (C ABI 45): a Shimmer3R with an SR48-6-0 board neither records presses nor has the TTL input,
   * and the firmware drops both from byte 232; every other board has both. */
  get boardSupport(): BoardSupport {
    const flags = this.core.logandstreamConfigBoardSupport(this.handle());
    this.check(flags);
    return { recordsPresses: (flags & 1) !== 0, ttlInput: (flags & 2) !== 0 };
  }

  /** What configuration byte 232 does on the device as the bytes stand, as the firmware works it
   * out with Start Logging On Button Press (byte 217) and the board (C ABI 45); null without the
   * event channel, whose firmware does not read the byte. */
  get buttonLogModeBehaviour(): ButtonLogModeBehaviour | null {
    const flags = this.core.logandstreamConfigButtonLogModeBehaviour(this.handle());
    if (flags < 0) return null;
    return {
      pressTogglesLogging: (flags & 1) !== 0,
      doublePress: (flags & 2) !== 0,
      recordsPresses: (flags & 4) !== 0,
      undockStartsLogging: (flags & 8) !== 0,
      loggingDisabled: (flags & 16) !== 0,
      buttonDisabled: (flags & 32) !== 0,
    };
  }

  /** Says whether the firmware the bytes are for has the event channel, which brings configuration
   * byte 232's settings in or takes them out (C ABI 22): for bytes read some other way than from a
   * connected device, whose own answer its configuration has. Read `settings` again after. */
  setEventChannel(on: boolean): void {
    this.check(this.core.logandstreamConfigSetEventChannel(this.handle(), on));
  }

  /** The same for audio recording and configuration byte 233's settings (C ABI 22); it changes
   * nothing on a Shimmer3, which has no microphone. */
  setAudio(on: boolean): void {
    this.check(this.core.logandstreamConfigSetAudio(this.handle(), on));
  }

  /** Makes on the bytes the checks the connected device's firmware will make when it takes them,
   * so that what is written is what reads back (C ABI 22): the TCXO setting cleared, always; where
   * the device has said it has the event channel (`LogAndStreamProtocol.eventChannel`), byte 232
   * corrected, single touch cleared and Start Logging On Button Press held at the button mode's
   * nearest equivalent; where it has said it records audio (`LogAndStreamProtocol.audio`), byte 233
   * corrected. How many bytes it changed, 0 for none. Call it before `writeConfiguration`. */
  applyFirmwareRules(protocol: LogAndStreamProtocol): number {
    const changed = protocol.applyFirmwareRules(this.handle());
    this.check(changed);
    return changed;
  }

  /** Frees the core's configuration. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.c) {
      this.core.logandstreamConfigFree(this.c);
      this.c = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): Handle {
    if (!this.c) throw new Error("this Configuration is closed");
    return this.c;
  }

  /** A change's outcome: a refusal throws with the core's reason, read at once. */
  private check(code: number): void {
    if (code === ERROR_REFUSED) {
      throw new RangeError(this.core.logandstreamConfigMessage(this.handle()) ?? "refused");
    }
    if (code === ERROR_INTERNAL) {
      throw new Error("the shimmer-host-core library failed internally; this Configuration can no longer be used");
    }
    if (code < 0) throw new Error(`the shimmer-host-core library refused the call (${code})`);
  }
}

/** Whether a value of configuration byte 233, or of its "audio_mode" setting, keeps raw audio
 * (modes 2 and 3, by its bits 0 and 1), which records speech (C ABI 22): ask the user before
 * writing one, and everyone near the device needs to know. Throws a RangeError for a value that
 * is not a byte. */
export function audioModeRecordsSpeech(lib: HostCore, value: number): boolean {
  const records = lib.core.logandstreamAudioModeRecordsSpeech(value);
  if (records < 0) throw new RangeError(`an audio mode is a byte, not ${value}`);
  return records === 1;
}

/** Whether the firmware has the sound-level channel, from configuration byte 233 as a host wrote it
 * and as the device read it back (C ABI 45): true when bit 4 came back, false when the firmware
 * cleared it, which it does where it has no such channel; null when the byte written did not set
 * bit 4, which asks nothing. Ask only where the configuration has audio: firmware from before audio
 * recording stores the byte as written. Throws a RangeError for a value that is not a byte. */
export function soundLevelSupportedByReadback(lib: HostCore, written: number, readBack: number): boolean | null {
  for (const v of [written, readBack]) {
    if (!Number.isInteger(v) || v < 0 || v > 255) throw new RangeError(`byte 233 is a byte, not ${v}`);
  }
  const has = lib.core.logandstreamSoundLevelSupportedByReadback(written, readBack);
  return has < 0 ? null : has === 1;
}

/** A value of configuration byte 232, or of its "button_mode" setting, in the two parts a host
 * shows apart (C ABI 23), read as the firmware reads it (corrected first): whether every press
 * and release is recorded, and what a press does to logging. Throws a RangeError for a value that
 * is not a byte. */
export function splitButtonMode(lib: HostCore, raw: number): ButtonModeParts {
  const records = lib.core.logandstreamButtonModeRecordsPresses(raw);
  const logging = lib.core.logandstreamButtonModeLogging(raw);
  if (records < 0 || logging < 0) throw new RangeError(`a button mode is a byte, not ${raw}`);
  return { recordsPresses: records === 1, logging: logging as ButtonLogging };
}

/** The button mode to set for the two parts (C ABI 23); null where the firmware has no mode for
 * them together: presses are recorded only with no press or a double press
 * (`canRecordPressesWith`). Throws a RangeError for a logging that is not a `ButtonLogging`. */
export function joinButtonMode(lib: HostCore, recordsPresses: boolean, logging: ButtonLogging): ButtonMode | null {
  const mode = lib.core.logandstreamJoinButtonMode(recordsPresses, logging);
  if (mode === ERROR_REFUSED) return null;
  if (mode < 0) throw new RangeError(`${logging} is not a ButtonLogging`);
  return mode as ButtonMode;
}

/** Whether presses can be recorded with this choice of what a press does (C ABI 23): with none
 * or a double press, not as before or a single press. Throws a RangeError for a logging that is
 * not a `ButtonLogging`. */
export function canRecordPressesWith(lib: HostCore, logging: ButtonLogging): boolean {
  const can = lib.core.logandstreamCanRecordPressesWith(logging);
  if (can < 0) throw new RangeError(`${logging} is not a ButtonLogging`);
  return can === 1;
}

/** A value of configuration byte 232, corrected, with press recording turned on (C ABI 23): a
 * single press moves to a double press, and as before to what Start Logging On Button Press made
 * of it (`userButtonEnable`, byte 217 bit 5). Throws a RangeError for a value that is not a byte. */
export function withPressRecording(lib: HostCore, raw: number, userButtonEnable: boolean): number {
  const value = lib.core.logandstreamWithPressRecording(raw, userButtonEnable);
  if (value < 0) throw new RangeError(`a button mode is a byte, not ${raw}`);
  return value;
}

/** The choices of what a press does, as a setting offers them, as before first (C ABI 23). */
export function buttonLoggingOptions(lib: HostCore): ButtonLoggingOption[] {
  const core = lib.core;
  return Array.from({ length: core.logandstreamButtonLoggingOptionCount() }, (_, i) => ({
    value: core.logandstreamButtonLoggingOptionValue(i) as ButtonLogging,
    label: core.logandstreamButtonLoggingOptionLabel(i) ?? "",
  }));
}
