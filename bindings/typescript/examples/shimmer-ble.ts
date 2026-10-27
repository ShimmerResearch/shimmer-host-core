/**
 * A Shimmer3 or Shimmer3R over Web Bluetooth, through shimmer-logandstream: the whole host. It
 * takes a BluetoothDevice, so it runs wherever Web Bluetooth does; browser/ is the page around it.
 *
 * The host is driven by the link, not by a loop: each notification goes to `receive()` as it
 * arrives, each call's writes are sent one at a time in order, and `tick()` runs when the
 * protocol's next deadline is due.
 */

import {
  EventType,
  Format,
  State,
  monotonicMs,
  nameOf,
  type DataRate,
  type Event,
  type LogAndStream,
  type LogAndStreamProtocol,
  type Output,
} from "../src/index.ts";

/** The device's serial service over BLE. */
export interface GattProfile {
  readonly service: string;
  readonly write: string;
  readonly notify: string;
}

const CA102 = "65333333-a115-11e2-9e9a-0800200ca102";
/** Shimmer3R: CA102 offers notify and write without response, and carries both directions. */
export const SHIMMER3R: GattProfile = { service: "65333333-a115-11e2-9e9a-0800200ca100", write: CA102, notify: CA102 };
/** Shimmer3 (RN4678): its data characteristic offers notifications and indications. */
export const SHIMMER3: GattProfile = {
  service: "49535343-fe7d-4ae5-8fa9-9fafd205e455",
  write: "49535343-8841-43f4-a8d4-ecbe34729bb3",
  notify: "49535343-1e4d-4bd9-ba61-23c647249616",
};

/** For `requestDevice`: both devices advertise names starting "Shimmer3", and both services. */
export const REQUEST_OPTIONS: RequestDeviceOptions = {
  filters: [{ namePrefix: "Shimmer3" }],
  optionalServices: [SHIMMER3R.service, SHIMMER3.service],
};

/** The profile the device offers, and its service: by the service rather than the name, which a
 * host is not always given. */
async function openProfile(
  server: BluetoothRemoteGATTServer,
): Promise<{ profile: GattProfile; service: BluetoothRemoteGATTService }> {
  for (const profile of [SHIMMER3R, SHIMMER3]) {
    try {
      return { profile, service: await server.getPrimaryService(profile.service) };
    } catch {
      // Not this one.
    }
  }
  throw new Error("the device offers neither the Shimmer3R's nor the Shimmer3's serial service");
}

export interface SessionOptions {
  /** How long to stream, or to run the data-rate test for. */
  readonly seconds: number;
  /** Run the firmware's data-rate (throughput) test instead of streaming. */
  readonly rateTest?: boolean;
  /** Each line of progress. */
  readonly log?: (line: string) => void;
  /** Each sample, as it is decoded. */
  readonly onSample?: (values: Float64Array, p: LogAndStreamProtocol) => void;
  /** Stops early: a stream is stopped, a test left to end. */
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
export async function runSession(
  lib: LogAndStream,
  device: BluetoothDevice,
  options: SessionOptions,
): Promise<SessionResult> {
  const log = options.log ?? ((line: string) => console.log(line));
  const name = device.name || device.id;
  const started = monotonicMs();

  const server = await device.gatt!.connect();
  const p = lib.protocol();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let notifyChar: BluetoothRemoteGATTCharacteristic | undefined;
  let onValue: (() => void) | undefined;
  let onDisconnected: (() => void) | undefined;
  try {
    const { profile, service } = await openProfile(server);
    const writeChar = await service.getCharacteristic(profile.write);
    const notify = profile.notify === profile.write ? writeChar : await service.getCharacteristic(profile.notify);
    notifyChar = notify;
    log(`connected to ${name} (${profile === SHIMMER3R ? "Shimmer3R" : "Shimmer3"}) in ${monotonicMs() - started} ms`);

    return await new Promise<SessionResult>((resolve) => {
      let failure: string | null = null;
      let samples = 0;
      let dataRate: DataRate | null = null;
      let streamingSince: number | null = null;
      let stopSent = false;
      let finished = false;
      // Writes go one at a time, in order; a write that fails ends the session.
      let writing: Promise<void> = Promise.resolve();

      const finish = (why: string | null): void => {
        if (finished) return;
        finished = true;
        failure ??= why;
        clearTimeout(timer);
        const ok =
          failure === null && (options.rateTest ? dataRate?.complete === true : p.state === State.READY && samples > 0);
        // After the last write has gone, so that a STOP is not cut off by the disconnect.
        void writing.then(() =>
          resolve({ ok, failure, samples, dataRate, channels: p.channels, samplingRate: p.samplingRate }),
        );
      };

      const stop = (): void => {
        if (stopSent || p.state !== State.STREAMING) return;
        stopSent = true;
        apply(p.stopStreaming());
      };

      const onEvent = (e: Event): void => {
        switch (e.type) {
          case EventType.SAMPLE:
            samples++;
            options.onSample?.(e.values, p);
            return;
          case EventType.STATE_CHANGED:
            log(`  ${nameOf(State, e.state)}`);
            return;
          case EventType.DATA_RATE_PROGRESS:
            log(`  so far: ${e.dataRate.bytes} bytes in ${e.dataRate.elapsedMs} ms, ${e.dataRate.kibPerS.toFixed(2)} KiB/s`);
            return;
          case EventType.DATA_RATE_RESULT:
            log(`  result: ${e.message}`);
            dataRate = e.dataRate;
            return;
          case EventType.ERROR:
          case EventType.LINK_LOST:
            log(`  ${nameOf(EventType, e.type)}: ${e.message}`);
            failure ??= e.message;
            return;
          default:
            log(`  ${nameOf(EventType, e.type)}: ${e.message}`);
        }
      };

      /** One call's output: its writes queued, its events handled, then what the state asks for. */
      const apply = (out: Output): void => {
        for (const w of out.writes) {
          writing = writing.then(() => writeChar.writeValueWithoutResponse(w)).catch((err: unknown) => {
            failure ??= `a write failed: ${err instanceof Error ? err.message : String(err)}`;
          });
        }
        for (const e of out.events) onEvent(e);
        if (failure !== null || p.state === State.FAILED) return finish(failure ?? "the protocol failed");
        advance();
        schedule();
      };

      /** Starts, stops and finishes as the state allows. */
      const advance = (): void => {
        const state = p.state;
        if (state === State.READY && streamingSince === null) {
          log(`handshake done in ${monotonicMs() - started} ms: ${p.samplingRate} Hz`);
          streamingSince = monotonicMs();
          apply(options.rateTest ? p.startDataRateTest(Math.round(options.seconds * 1000)) : p.startStreaming());
        } else if (state === State.READY && (stopSent || dataRate !== null)) {
          finish(null);
        } else if (state === State.STREAMING && streamingSince !== null) {
          if (monotonicMs() - streamingSince >= options.seconds * 1000 || options.signal?.aborted) stop();
        }
      };

      /** `tick()` when the next deadline is due; and a check on the stream's length meanwhile. */
      const schedule = (): void => {
        clearTimeout(timer);
        if (finished) return;
        const deadline = p.nextDeadline;
        const wait = deadline === null ? 100 : Math.min(100, Math.max(0, deadline - monotonicMs()));
        timer = setTimeout(() => {
          const due = p.nextDeadline;
          if (due !== null && monotonicMs() >= due) apply(p.tick());
          else {
            advance();
            schedule();
          }
        }, wait);
      };

      onValue = () => {
        const v = notify.value;
        // Copied at once: the characteristic's value is replaced by the next notification.
        if (v && !finished) apply(p.receive(new Uint8Array(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength))));
      };
      onDisconnected = () => {
        if (!finished) apply(p.linkLost("disconnected"));
      };
      notify.addEventListener("characteristicvaluechanged", onValue);
      device.addEventListener("gattserverdisconnected", onDisconnected);
      notify.startNotifications().then(
        () => apply(p.connect()),
        (err: unknown) => finish(`notifications could not be started: ${err instanceof Error ? err.message : String(err)}`),
      );
    });
  } finally {
    clearTimeout(timer);
    if (onDisconnected) device.removeEventListener("gattserverdisconnected", onDisconnected);
    if (onValue) notifyChar?.removeEventListener("characteristicvaluechanged", onValue);
    if (server.connected) server.disconnect();
    p.close();
  }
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
