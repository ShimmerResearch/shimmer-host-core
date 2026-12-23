/** SD data files, read by the shimmer-host-core library through its C ABI. */

import { check, type Core, type Handle } from "../core.ts";
import { EventType, nameOf, type Event } from "../types.ts";
import type { HostCore } from "../library.ts";
import { Format, type CalibrationWarning, type Channel } from "./types.ts";

/**
 * An SD data file this library does not read: one from unsupported hardware or firmware, one
 * whose header is cut short, or one logged with SD sync, which is not supported (Consensys PRO
 * imports those). The message is the core's. The reader takes nothing more after it.
 */
export class SdDataFileError extends Error {
  /** What the same call produced before the error, in order; usually nothing. */
  readonly eventsBefore: Event[];

  constructor(message: string, eventsBefore: Event[]) {
    super(message);
    this.name = "SdDataFileError";
    this.eventsBefore = eventsBefore;
  }
}

/**
 * Reads one SD data file a LogAndStream device logged to its SD card (`000`, `001`, ... in a
 * session's folder), as Consensys imports it.
 *
 * The host passes the file's bytes to `receive()` in order, in chunks of any size, then calls
 * `finish()` at the end. Each call returns the events it produced: INITIALISED once the header is
 * read, when `channels` is known; a SAMPLE per record, with the same channels as a streamed packet
 * and the SD clocks in place of the Bluetooth-only ones; and DISCARDED for a record the firmware
 * never stamped, or bytes at the end that are not a whole record. A file this library does not
 * read throws `SdDataFileError`.
 *
 * One object reads one file, since each file of a session carries its own header and clocks;
 * close it when done (or `using` it).
 */
export class SdDataFile {
  private readonly core: Core;
  private f: Handle;
  private _channels: readonly Channel[] = [];

  /** A reader for one SD data file. Close it when done. */
  constructor(lib: HostCore) {
    const core = lib.core;
    this.core = core;
    this.f = core.logandstreamSdDataFileNew();
  }

  /** The file's next bytes, in order. */
  receive(data: Uint8Array): Event[] {
    const f = this.handle();
    check(this.core.logandstreamSdDataFileReceive(f, data), "SdDataFile");
    return this.drain(f);
  }

  /** The end of the file: reports what was left over. */
  finish(): Event[] {
    const f = this.handle();
    check(this.core.logandstreamSdDataFileFinish(f), "SdDataFile");
    return this.drain(f);
  }

  /** The sampling rate in Hz, from the header; NaN before. */
  get samplingRate(): number {
    return this.core.logandstreamSdDataFileSamplingRate(this.handle());
  }

  /** Records read so far, including those dropped. */
  get records(): number {
    return this.core.logandstreamSdDataFileRecords(this.handle());
  }

  /** Records dropped because the firmware never stamped them. */
  get droppedRecords(): number {
    return this.core.logandstreamSdDataFileDroppedRecords(this.handle());
  }

  /** The header's byte 225 (C ABI 22): configuration byte 232, the event channel's settings, as
   * the firmware acted on it for this file, raw (0xFF from firmware before the field); null until
   * the header is read. */
  get buttonLogMode(): number | null {
    const mode = this.core.logandstreamSdDataFileButtonLogMode(this.handle());
    return mode < 0 ? null : mode;
  }

  /** A Shimmer3R's header's byte 226 (C ABI 22): configuration byte 233, audio recording's
   * settings, as the firmware acted on it for this file, raw; null until the header is read, and
   * for a Shimmer3. */
  get audioMode(): number | null {
    const mode = this.core.logandstreamSdDataFileAudioMode(this.handle());
    return mode < 0 ? null : mode;
  }

  /** What to tell a person about the calibrations in the file's header (C ABI 30), as
   * `LogAndStreamProtocol.calibrationWarnings` tells of a connected device's: a Shimmer3 file whose
   * low-noise accel calibration is the pre-2025 default record ("stale_ln_accel_default"). The
   * record stays in force, so the samples are unchanged. Empty until the header is read; found
   * afresh each time. */
  get calibrationWarnings(): CalibrationWarning[] {
    const f = this.handle();
    const out: CalibrationWarning[] = [];
    for (let i = 0, n = this.core.logandstreamSdDataFileCalibrationWarningCount(f); i < n; i++) {
      out.push({
        key: this.core.logandstreamSdDataFileCalibrationWarningKey(f, i) ?? "",
        message: this.core.logandstreamSdDataFileCalibrationWarning(f, i) ?? "",
      });
    }
    return out;
  }

  /** The columns of every sample, in the order of a SAMPLE's `values`: known from the INITIALISED
   * event on. Empty before. */
  get channels(): readonly Channel[] {
    return this._channels;
  }

  /** Where a channel is in a SAMPLE's `values`; throws if there is none. */
  channelIndex(name: string, format: Format = Format.CALIBRATED): number {
    const i = this._channels.findIndex((c) => c.name === name && c.format === format);
    if (i < 0) throw new RangeError(`${name} (${nameOf(Format, format).toLowerCase()}) is not a channel`);
    return i;
  }

  /** Frees the core's reader. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.f) {
      this.core.logandstreamSdDataFileFree(this.f);
      this.f = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): Handle {
    if (!this.f) throw new Error("this SdDataFile is closed");
    return this.f;
  }

  /** Every event the last call produced; an ERROR is thrown, after the events before it. */
  private drain(f: Handle): Event[] {
    const core = this.core;
    const events: Event[] = [];
    let error: string | null = null;
    for (let kind = core.logandstreamSdDataFileNextEvent(f); kind !== 0; kind = core.logandstreamSdDataFileNextEvent(f)) {
      if (kind === EventType.SAMPLE) {
        const values = core.logandstreamSdDataFileEventValues(f);
        events.push({ type: kind, values, packet: core.logandstreamSdDataFileEventPacket(f) ?? new Uint8Array(0) });
        continue;
      }
      const text = core.logandstreamSdDataFileEventText(f) ?? "";
      if (kind === EventType.INITIALISED) {
        this._channels = this.readChannels(f);
        events.push({ type: kind, message: text });
      } else if (kind === EventType.DISCARDED) {
        events.push({ type: kind, message: text });
      } else if (kind === EventType.ERROR) {
        error = text;
      } else {
        throw new Error(`unknown event kind ${kind} from the shimmer-host-core library`);
      }
    }
    if (error !== null) throw new SdDataFileError(error, events);
    return events;
  }

  private readChannels(f: Handle): Channel[] {
    const channels: Channel[] = [];
    for (let i = 0, n = this.core.logandstreamSdDataFileChannelCount(f); i < n; i++) {
      channels.push({
        name: this.core.logandstreamSdDataFileChannelName(f, i) ?? "",
        format: this.core.logandstreamSdDataFileChannelFormat(f, i) as Format,
        units: this.core.logandstreamSdDataFileChannelUnits(f, i) ?? "",
      });
    }
    return channels;
  }
}
