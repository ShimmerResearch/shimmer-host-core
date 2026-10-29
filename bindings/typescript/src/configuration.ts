/** A device's configuration under edit, by the shimmer-logandstream library through its C ABI. */

import { ERROR_INTERNAL, ERROR_REFUSED, type LogAndStream } from "./library.ts";
import type { Setting, SettingOption } from "./types.ts";

/**
 * A device's configuration bytes under edit, changed as the Java driver changes them: a connected
 * device's (`LogAndStreamProtocol.editConfiguration()`), or bytes read some other way with the
 * device's hardware, firmware and expansion board (`LogAndStream.configuration()`).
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
 *     const c = p.editConfiguration()!;
 *     c.set("gsr_range", 1);
 *     const notes = c.setSensorEnabled("gsr", true);   // what else the rules changed
 *     p.writeConfiguration(c.bytes);
 *     c.close();
 *
 * Close it when done (or `using` it).
 */
export class Configuration {
  private readonly lib: LogAndStream;
  private c: number;

  /** @internal Use `LogAndStreamProtocol.editConfiguration()` or `LogAndStream.configuration()`. */
  constructor(lib: LogAndStream, handle: number) {
    this.lib = lib;
    this.c = handle;
  }

  /** The bytes as edited so far, to write with `LogAndStreamProtocol.writeConfiguration`; a copy. */
  get bytes(): Uint8Array<ArrayBuffer> {
    const ptr = this.lib.x.shimmer_logandstream_config_bytes(this.handle(), this.lib.scratch);
    return ptr ? this.lib.bytes(ptr, this.lib.lengthOut()) : new Uint8Array(0);
  }

  /** The sampling rate the bytes hold, in Hz. */
  get samplingRate(): number {
    return this.lib.x.shimmer_logandstream_config_sampling_rate(this.handle());
  }

  /** Sets the sampling rate as the Java driver does: corrected to one the device's clock divides
   * to, and every sensor's own rate re-derived from it. */
  setSamplingRate(rateHz: number): void {
    this.check(this.lib.x.shimmer_logandstream_config_set_sampling_rate(this.handle(), rateHz));
  }

  /** The settings this device has, as they stand: read them again after an edit. */
  get settings(): Setting[] {
    const { x } = this.lib;
    const c = this.handle();
    const settings: Setting[] = [];
    for (let i = 0, n = x.shimmer_logandstream_config_setting_count(c); i < n; i++) {
      const options: SettingOption[] = [];
      for (let j = 0, m = x.shimmer_logandstream_config_setting_option_count(c, i); j < m; j++) {
        options.push({
          value: Number(x.shimmer_logandstream_config_setting_option_value(c, i, j)),
          label: this.lib.text(x.shimmer_logandstream_config_setting_option_label(c, i, j)) ?? "",
        });
      }
      settings.push({
        key: this.lib.text(x.shimmer_logandstream_config_setting_key(c, i)) ?? "",
        label: this.lib.text(x.shimmer_logandstream_config_setting_label(c, i)) ?? "",
        isText: x.shimmer_logandstream_config_setting_is_text(c, i) === 1,
        readOnly: this.lib.text(x.shimmer_logandstream_config_setting_read_only(c, i)),
        options,
      });
    }
    return settings;
  }

  /** A number setting's value: an option's value, or the number itself. Throws for a setting this
   * configuration does not have, or a text one. */
  get(key: string): number {
    const c = this.handle();
    const value = this.lib.withText(key, (k) =>
      this.lib.withBuffer(8, (out) => {
        this.check(this.lib.x.shimmer_logandstream_config_get(c, k, out));
        return new DataView(this.lib.x.memory.buffer).getBigInt64(out, true);
      }),
    );
    return Number(value);
  }

  /** Sets a number setting as the Java driver sets it. Throws a RangeError with why for a setting
   * this configuration does not have, one that is read-only, or a value it does not take. */
  set(key: string, value: number): void {
    const c = this.handle();
    this.check(this.lib.withText(key, (k) => this.lib.x.shimmer_logandstream_config_set(c, k, BigInt(value))));
  }

  /** A text setting's value. Throws for a setting this configuration does not have, or a number
   * one. */
  getText(key: string): string {
    const c = this.handle();
    const text = this.lib.withText(key, (k) => this.lib.text(this.lib.x.shimmer_logandstream_config_get_text(c, k)));
    if (text === null) throw new RangeError(`no text setting ${key}`);
    return text;
  }

  /** Sets a text setting as the Java driver sets it. Throws a RangeError with why, as `set`. */
  setText(key: string, text: string): void {
    const c = this.handle();
    this.check(
      this.lib.withText(key, (k) =>
        this.lib.withText(text, (t) => this.lib.x.shimmer_logandstream_config_set_text(c, k, t)),
      ),
    );
  }

  /** The sensors this device can turn on, by name (e.g. "gyro", "gsr"). */
  get sensors(): string[] {
    const { x } = this.lib;
    const c = this.handle();
    const sensors: string[] = [];
    for (let i = 0, n = x.shimmer_logandstream_config_sensor_count(c); i < n; i++) {
      sensors.push(this.lib.text(x.shimmer_logandstream_config_sensor_key(c, i)) ?? "");
    }
    return sensors;
  }

  /** Whether a sensor is on. Throws for a sensor this device does not have. */
  sensorEnabled(key: string): boolean {
    const c = this.handle();
    const on = this.lib.withText(key, (k) => this.lib.x.shimmer_logandstream_config_sensor_enabled(c, k));
    if (on < 0) throw new RangeError(`this device has no sensor ${key}`);
    return on === 1;
  }

  /** Turns a sensor on or off with the Java driver's rules; what else that changed (a conflicting
   * sensor turned off, the expansion power), one note each. Throws a RangeError with why for a
   * sensor this device does not have. */
  setSensorEnabled(key: string, on: boolean): string[] {
    const { x } = this.lib;
    const c = this.handle();
    this.check(this.lib.withText(key, (k) => x.shimmer_logandstream_config_set_sensor_enabled(c, k, on ? 1 : 0)));
    const notes: string[] = [];
    for (let i = 0, n = x.shimmer_logandstream_config_note_count(c); i < n; i++) {
      notes.push(this.lib.text(x.shimmer_logandstream_config_note(c, i)) ?? "");
    }
    return notes;
  }

  /** What the bytes as they stand break: sensors on that conflict, a sensor the board lacks, an
   * IMU slower than the sampling rate. Empty if nothing. */
  get problems(): string[] {
    const { x } = this.lib;
    const c = this.handle();
    const problems: string[] = [];
    for (let i = 0, n = x.shimmer_logandstream_config_problem_count(c); i < n; i++) {
      problems.push(this.lib.text(x.shimmer_logandstream_config_problem(c, i)) ?? "");
    }
    return problems;
  }

  /** Frees the core's configuration. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.c) {
      this.lib.x.shimmer_logandstream_config_free(this.c);
      this.c = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): number {
    if (!this.c) throw new Error("this Configuration is closed");
    return this.c;
  }

  /** A change's outcome: a refusal throws with the core's reason, read at once. */
  private check(code: number): void {
    if (code === ERROR_REFUSED) {
      throw new RangeError(this.lib.text(this.lib.x.shimmer_logandstream_config_message(this.handle())) ?? "refused");
    }
    if (code === ERROR_INTERNAL) {
      throw new Error("the shimmer-logandstream library failed internally; this Configuration can no longer be used");
    }
    if (code < 0) throw new Error(`the shimmer-logandstream library refused the call (${code})`);
  }
}
