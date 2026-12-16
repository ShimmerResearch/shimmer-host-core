/** A Verisense's calibration blob, by the shimmer-host-core library through its C ABI. */

import { ERROR_REFUSED, check, type Core, type Handle } from "../core.ts";
import type { HostCore } from "../library.ts";
import type { VerisenseBoard } from "./messages.ts";

/** The calibration sensors' IDs, the blob's own (SHIMMER_VERISENSE_CALIBRATION_). */
export const VerisenseCalibrationSensor = {
  LSM6DSV_ACCEL: 37,
  LSM6DSV_GYRO: 38,
  LIS2DW12_ACCEL: 39,
  LSM6DS3_ACCEL: 40,
  LSM6DS3_GYRO: 41,
  /** The LIS2MDL behind the LSM6DSV's sensor hub. */
  LIS2MDL_MAG: 42,
} as const;

/** The blob's header: its format's version, and the board and firmware that wrote it. */
export interface VerisenseCalibrationHeader {
  readonly formatVersion: number;
  readonly hardwareMajor: number;
  readonly hardwareMinor: number;
  readonly firmwareMajor: number;
  readonly firmwareMinor: number;
  readonly firmwareInternal: number;
  /** Bytes 10-11, kept to write back as they were. */
  readonly reserved: number;
}

/** A block of the blob: a calibration sensor's calibration at one range. */
export interface VerisenseCalibrationBlock {
  /** A `VerisenseCalibrationSensor`. */
  readonly sensorId: number;
  /** The full scale's index. */
  readonly range: number;
  /** 0 unknown, 1 poor, 2 ok, 3 good. */
  readonly quality: number;
  /** When it was calibrated, in seconds since 1970; 0 for a default the firmware seeded. */
  readonly timeS: number;
  /** An inertial sensor's 60 bytes, or any other data as the blob holds it. */
  readonly data: Uint8Array<ArrayBuffer>;
}

/** An inertial sensor's calibration at one range, each value the float32 the blob holds: the bias in
 * counts and the sensitivity in counts per unit, per axis, and the alignment, row by row. */
export interface VerisenseImuCalibration {
  readonly bias: readonly number[];
  readonly sensitivity: readonly number[];
  readonly alignment: readonly number[];
}

/**
 * A Verisense's calibration blob: each inertial sensor's calibration at each of its ranges, as the
 * device holds it and gives it to a host (from firmware v2.00.004), read from its bytes
 * (`parseVerisenseCalibration`) or the one the firmware seeds for a board
 * (`seedVerisenseCalibration`). `VerisenseDataStream.setCalibration` and the file
 * readers' `calibration` then calibrate the inertial sensors' samples with it. Close it when done.
 */
export class VerisenseCalibration {
  private readonly core: Core;
  private c: Handle;

  /** @internal Use `parseVerisenseCalibration()` or `seedVerisenseCalibration()`. */
  constructor(core: Core, read: (c: Handle) => number) {
    this.core = core;
    this.c = core.verisenseCalibrationNew();
    const code = read(this.c);
    if (code === ERROR_REFUSED) {
      const why = core.verisenseCalibrationRefusal(this.c) ?? "refused";
      this.close();
      throw new RangeError(why);
    }
    if (code < 0) this.close();
    check(code, "VerisenseCalibration");
  }

  /** Its bytes, the same as it was read from, to write back. */
  get bytes(): Uint8Array<ArrayBuffer> {
    return this.core.verisenseCalibrationBytes(this.handle()) ?? new Uint8Array(0);
  }

  get header(): VerisenseCalibrationHeader {
    const [formatVersion, hardwareMajor, hardwareMinor, firmwareMajor, firmwareMinor, firmwareInternal, reserved] =
      Array.from(this.core.verisenseCalibrationValues(this.handle()));
    return {
      formatVersion: formatVersion!,
      hardwareMajor: hardwareMajor!,
      hardwareMinor: hardwareMinor!,
      firmwareMajor: firmwareMajor!,
      firmwareMinor: firmwareMinor!,
      firmwareInternal: firmwareInternal!,
      reserved: reserved!,
    };
  }

  get blocks(): VerisenseCalibrationBlock[] {
    const core = this.core;
    const c = this.handle();
    return Array.from({ length: core.verisenseCalibrationBlockCount(c) }, (_, i) => {
      const [sensorId, range, quality, timeS] = Array.from(core.verisenseCalibrationBlockValues(c, i));
      const data = core.verisenseCalibrationBlockData(c, i) ?? new Uint8Array(0);
      return { sensorId: sensorId!, range: range!, quality: quality!, timeS: timeS!, data };
    });
  }

  /** A calibration sensor's calibration at a range, as the firmware finds it; null where the blob
   * has none. */
  imu(sensorId: number, range: number): VerisenseImuCalibration | null {
    const values = this.core.verisenseCalibrationImu(this.handle(), sensorId, range);
    if (values.length === 0) return null;
    const v = Array.from(values);
    return { bias: v.slice(0, 3), sensitivity: v.slice(3, 6), alignment: v.slice(6, 15) };
  }

  /** Frees the core's blob. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.c) {
      this.core.verisenseCalibrationFree(this.c);
      this.c = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  /** @internal The core's handle, for a stream or files to take a copy of. */
  handle(): Handle {
    if (!this.c) throw new Error("this VerisenseCalibration is closed");
    return this.c;
  }
}

/** A Verisense's calibration blob as the device gave it. Throws a RangeError, with why, for bytes
 * whose lengths do not add up. Close it when done. */
export function parseVerisenseCalibration(lib: HostCore, bytes: Uint8Array): VerisenseCalibration {
  const core = lib.core;
  return new VerisenseCalibration(core, (c) => core.verisenseCalibrationParse(c, bytes));
}

/** The blob the firmware seeds for this board and firmware where it holds none. Close it when
 * done. */
export function seedVerisenseCalibration(lib: HostCore, board: VerisenseBoard): VerisenseCalibration {
  const core = lib.core;
  return new VerisenseCalibration(core, (c) =>
    core.verisenseCalibrationSeed(
      c,
      board.hardwareMajor,
      board.hardwareMinor,
      board.firmwareMajor,
      board.firmwareMinor,
      board.firmwareInternal,
    ),
  );
}

/** A blob's CRC-16/CCITT, which each payload a Verisense logs carries. */
export function verisenseCalibrationCrc(lib: HostCore, bytes: Uint8Array): number {
  return lib.core.verisenseCalibrationCrc(bytes);
}

/** The calibration sensors a board's blob holds, in the blob's order. */
export function verisenseCalibrationSensors(lib: HostCore, hardwareMajor: number, hardwareMinor: number): number[] {
  const core = lib.core;
  const n = core.verisenseCalibrationSensorCount(hardwareMajor, hardwareMinor);
  return Array.from({ length: n }, (_, i) => core.verisenseCalibrationSensor(hardwareMajor, hardwareMinor, i));
}

/** Whether this firmware has the calibration blob (from v2.00.004). */
export function verisenseFirmwareHasCalibration(
  lib: HostCore,
  firmwareMajor: number,
  firmwareMinor: number,
  firmwareInternal: number,
): boolean {
  return lib.core.verisenseCalibrationFirmwareHasBlob(firmwareMajor, firmwareMinor, firmwareInternal) === 1;
}
