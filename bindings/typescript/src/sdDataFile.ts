/** SD data files, read by the shimmer-logandstream library through its C ABI. */

import { check, type LogAndStream } from "./library.ts";
import { EventType, Format, nameOf, type Channel, type Event } from "./types.ts";

/**
 * An SD data file this library does not read: one from unsupported hardware or firmware, one
 * whose header is cut short, or one logged with SD sync, which is not supported (Consensys imports
 * those). The message is the core's. The reader takes nothing more after it.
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
 * session's folder), as Consensys imports it. Made by `LogAndStream.sdDataFile()`.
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
  private readonly lib: LogAndStream;
  private f: number;
  private _channels: readonly Channel[] = [];

  /** @internal Use `LogAndStream.sdDataFile()`. */
  constructor(lib: LogAndStream) {
    this.lib = lib;
    this.f = lib.x.shimmer_logandstream_sd_data_file_new();
  }

  /** The file's next bytes, in order. */
  receive(data: Uint8Array): Event[] {
    const f = this.handle();
    check(
      this.lib.withBytes(data, (ptr, len) => this.lib.x.shimmer_logandstream_sd_data_file_receive(f, ptr, len)),
      "SdDataFile",
    );
    return this.drain(f);
  }

  /** The end of the file: reports what was left over. */
  finish(): Event[] {
    const f = this.handle();
    check(this.lib.x.shimmer_logandstream_sd_data_file_finish(f), "SdDataFile");
    return this.drain(f);
  }

  /** The sampling rate in Hz, from the header; NaN before. */
  get samplingRate(): number {
    return this.lib.x.shimmer_logandstream_sd_data_file_sampling_rate(this.handle());
  }

  /** Records read so far, including those dropped. */
  get records(): number {
    return this.lib.x.shimmer_logandstream_sd_data_file_records(this.handle());
  }

  /** Records dropped because the firmware never stamped them. */
  get droppedRecords(): number {
    return this.lib.x.shimmer_logandstream_sd_data_file_dropped_records(this.handle());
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
      this.lib.x.shimmer_logandstream_sd_data_file_free(this.f);
      this.f = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): number {
    if (!this.f) throw new Error("this SdDataFile is closed");
    return this.f;
  }

  /** Every event the last call produced; an ERROR is thrown, after the events before it. */
  private drain(f: number): Event[] {
    const { x, scratch } = this.lib;
    const events: Event[] = [];
    let error: string | null = null;
    for (let kind = x.shimmer_logandstream_sd_data_file_next_event(f); kind !== 0; kind = x.shimmer_logandstream_sd_data_file_next_event(f)) {
      if (kind === EventType.SAMPLE) {
        const values = this.lib.doubles(x.shimmer_logandstream_sd_data_file_event_values(f, scratch), this.lib.lengthOut());
        const record = x.shimmer_logandstream_sd_data_file_event_packet(f, scratch);
        events.push({ type: kind, values, packet: this.lib.bytes(record, this.lib.lengthOut()) });
        continue;
      }
      const text = this.lib.text(x.shimmer_logandstream_sd_data_file_event_text(f)) ?? "";
      if (kind === EventType.INITIALISED) {
        this._channels = this.readChannels(f);
        events.push({ type: kind, message: text });
      } else if (kind === EventType.DISCARDED) {
        events.push({ type: kind, message: text });
      } else if (kind === EventType.ERROR) {
        error = text;
      } else {
        throw new Error(`unknown event kind ${kind} from the shimmer-logandstream library`);
      }
    }
    if (error !== null) throw new SdDataFileError(error, events);
    return events;
  }

  private readChannels(f: number): Channel[] {
    const x = this.lib.x;
    const channels: Channel[] = [];
    for (let i = 0, n = x.shimmer_logandstream_sd_data_file_channel_count(f); i < n; i++) {
      channels.push({
        name: this.lib.text(x.shimmer_logandstream_sd_data_file_channel_name(f, i)) ?? "",
        format: x.shimmer_logandstream_sd_data_file_channel_format(f, i) as Format,
        units: this.lib.text(x.shimmer_logandstream_sd_data_file_channel_units(f, i)) ?? "",
      });
    }
    return channels;
  }
}
