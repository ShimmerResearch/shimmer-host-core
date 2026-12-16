/**
 * A Shimmer3 or Shimmer3R over Web Bluetooth, through shimmer-host-core: one session from
 * connect to disconnect, on the binding's own host (`ShimmerSession`, in src/session.ts, and
 * `BleLink`, in src/ble.ts). browser/ is the page around it.
 */

import { type HostCore } from "../src/index.ts";
import { BleLink, type BleDevice } from "../src/web.ts";
import { Format, ShimmerSession, type DataRate, type LogAndStreamProtocol } from "../src/logandstream.ts";

export interface SessionOptions {
  /** How long to stream, or to run the data-rate test for. */
  readonly seconds: number;
  /** Run the firmware's data-rate (throughput) test instead of streaming. */
  readonly rateTest?: boolean;
  /** Each line of progress. */
  readonly log?: (line: string) => void;
  /** Each sample, as it is decoded. */
  readonly onSample?: (values: Float64Array, p: LogAndStreamProtocol) => void;
  /** Stops a stream early. A test is left to end. */
  readonly signal?: AbortSignal;
}

export interface SessionResult {
  readonly ok: boolean;
  /** Why it failed, or null. */
  readonly failure: string | null;
  readonly samples: number;
  /** The data-rate test's result, if one ran. */
  readonly dataRate: DataRate | null;
  /** The columns of every sample. */
  readonly channels: LogAndStreamProtocol["channels"];
  readonly samplingRate: number;
}

/** Connects to `device`, streams (or runs the data-rate test) for `options.seconds`, and stops. */
export async function runSession(lib: HostCore, device: BleDevice, options: SessionOptions): Promise<SessionResult> {
  const log = options.log ?? ((line: string) => console.log(line));
  const started = performance.now();
  const ms = () => Math.round(performance.now() - started);
  const link = new BleLink(device, { onRetry: (e, n) => log(`attempt ${n} to connect failed (${String(e)}); again`) });
  let samples = 0;
  const session = new ShimmerSession(lib, link, {
    onSample: (values, s) => {
      samples++;
      options.onSample?.(values, s.protocol);
    },
  });
  let failure: string | null = null;
  let dataRate: DataRate | null = null;
  try {
    await session.start();
    log(`connected to ${link.name}, and the handshake done, in ${ms()} ms: ${session.identity}`);
    if (options.rateTest) {
      const result = await session.dataRateTest(Math.round(options.seconds * 1000));
      log(`result: ${result.message}`);
      dataRate = result;
    } else {
      await session.startStreaming();
      log(`streaming at ${session.samplingRate} Hz`);
      await new Promise<void>((resolve) => {
        const timer = setTimeout(resolve, options.seconds * 1000);
        options.signal?.addEventListener("abort", () => (clearTimeout(timer), resolve()), { once: true });
      });
      await session.stopStreaming();
      log(`stopped after ${samples} samples`);
    }
  } catch (e) {
    failure = e instanceof Error ? e.message : String(e);
  }
  const result = {
    ok: failure === null && (options.rateTest ? dataRate?.complete === true : samples > 0),
    failure,
    samples,
    dataRate,
    channels: session.channels,
    samplingRate: session.samplingRate,
  };
  await session.close();
  return result;
}

/** A short report on what was streamed: the count, missing samples by device timestamp, |accel|. */
export class StreamSummary {
  private count = 0;
  private missing = 0;
  private lastTicks: number | null = null;
  private sum = 0;
  private sumSquares = 0;
  private accelCount = 0;
  private last: Float64Array | null = null;

  add(values: Float64Array, p: LogAndStreamProtocol): void {
    this.count++;
    this.last = values;
    const ticks = values[p.channelIndex("Timestamp", Format.RAW)]!;
    if (this.lastTicks !== null) {
      const perPacket = Math.round(32768 / p.samplingRate);
      const step = (ticks - this.lastTicks + 2 ** 24) % 2 ** 24;
      if (step > perPacket) this.missing += Math.floor(step / perPacket) - 1;
    }
    this.lastTicks = ticks;
    const axes = ["X", "Y", "Z"].map((a) => p.channels.findIndex((c) => c.name === `Accel_LN_${a}` && c.format === Format.CALIBRATED));
    if (axes.every((i) => i >= 0)) {
      const magnitude = Math.hypot(...axes.map((i) => values[i]!));
      this.sum += magnitude;
      this.sumSquares += magnitude * magnitude;
      this.accelCount++;
    }
  }

  lines(p: Pick<SessionResult, "channels" | "samplingRate">, seconds: number): string[] {
    if (this.count === 0) return [];
    const lines = [
      `${this.count} samples in about ${seconds} s at ${p.samplingRate} Hz; ${this.missing} missing by device timestamp`,
    ];
    if (this.accelCount > 0) {
      const mean = this.sum / this.accelCount;
      const sd = Math.sqrt(Math.max(0, this.sumSquares / this.accelCount - mean * mean));
      lines.push(`|accel|: mean ${mean.toFixed(3)} m/s^2 (1 g = 9.81), sd ${sd.toFixed(3)}`);
    }
    const last = this.last!;
    const shown = p.channels
      .map((c, i) => [c, i] as const)
      .filter(([c]) => c.format === Format.CALIBRATED && /^(Accel|Gyro|Mag|Battery)/.test(c.name))
      .map(([c, i]) => `${c.name} ${last[i]!.toFixed(3)} ${c.units}`);
    if (shown.length) lines.push(`last sample: ${shown.join(", ")}`);
    return lines;
  }
}
