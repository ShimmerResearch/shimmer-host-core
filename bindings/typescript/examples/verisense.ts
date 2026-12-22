/**
 * A Verisense over BLE or its USB port, through shimmer-host-core: one connection, from connect to
 * disconnect, on the binding's own host (`VerisenseConnection`, in src/verisense/connection.ts).
 * It reads the status, the clock and, over BLE, the link's parameters before and after asking for
 * a faster one; streams, decoding each payload; and reads the status again. It writes no
 * configuration and leaves the clock and the logged data alone. browser/verisense.html is the page
 * around it.
 */

import { type FieldRecord, type HostCore, type Link } from "../src/index.ts";
import {
  VerisenseConnection,
  VerisenseDataStream,
  VerisenseOperationalConfig,
  VerisenseQuery,
  verisenseQueryName,
  type VerisenseConnectionOptions,
} from "../src/verisense.ts";

export interface VerisenseRunOptions extends VerisenseConnectionOptions {
  /** How long to stream; 0 for not at all. */
  readonly seconds: number;
  /** Each line of progress. */
  readonly log?: (line: string) => void;
  /** Stops the stream early. */
  readonly signal?: AbortSignal;
}

/** What one sensor's blocks held. */
export interface VerisenseSensorCount {
  blocks: number;
  /** The samples of its first channel: an LSM6DSV's block times its accel, gyro and mag apart. */
  samples: number;
  /** Blocks the decoder says did not follow on from the one before, by their times. */
  gaps: number;
  /** The rate its samples are timed at, by the configuration. */
  rateHz: number;
  /** The samples after the first block over the time from its end to the last block's: under rateHz
   * where payloads were lost. */
  measuredHz: number;
  channels: string[];
  /** The last sample's calibrated values, a channel each. */
  last: number[];
}

export interface VerisenseRunResult {
  ok: boolean;
  /** Why it failed, or null. */
  failure: string | null;
  link: string;
  /** From connect() to both configurations read. */
  connectMs: number | null;
  /** What connecting tried again, in order. */
  retries: string[];
  production: FieldRecord | null;
  /** Each query by name: its fields, or why it was not complete. */
  queries: Record<string, FieldRecord | string>;
  streamMs: number;
  payloads: number;
  bytes: number;
  /** Payloads the decoder refused: how many, by why. A Pulse+'s algorithm hub sends some, which the
   * core does not decode. */
  notDecoded: Record<string, number>;
  sensors: Record<string, VerisenseSensorCount>;
}

/** Connects over the links `makeLink` makes, reads, streams for `options.seconds`, reads and closes. */
export async function runVerisense(
  lib: HostCore,
  makeLink: () => Link,
  options: VerisenseRunOptions,
): Promise<VerisenseRunResult> {
  const log = options.log ?? ((line: string) => console.log(line));
  const result: VerisenseRunResult = {
    ok: false,
    failure: null,
    link: "",
    connectMs: null,
    retries: [],
    production: null,
    queries: {},
    streamMs: 0,
    payloads: 0,
    bytes: 0,
    notDecoded: {},
    sensors: {},
  };
  let stream: VerisenseDataStream | null = null;
  /** Each sensor's first block: when it ended, and its samples. */
  const first: Record<string, { endMs: number; samples: number }> = {};
  let ended: string | null = null;
  let endedNow = (): void => {};
  const over = new Promise<void>((r) => (endedNow = r));

  const verisense = new VerisenseConnection(
    lib,
    makeLink,
    {
      onEvent: (e) => {
        if (e.type !== "stream") return;
        result.payloads++;
        result.bytes += e.payload.length;
        try {
          const block = stream!.decode(e.payload);
          const id = String(block.fields.sensor_id);
          const s = (result.sensors[id] ??= { blocks: 0, samples: 0, gaps: 0, rateHz: 0, measuredHz: 0, channels: [], last: [] });
          s.blocks++;
          s.samples += block.calibrated[0]?.filter((v) => !Number.isNaN(v)).length ?? 0;
          if (block.fields.continuous === 0) s.gaps++;
          s.rateHz = Number(block.fields.sampling_rate);
          const endMs = Number(block.fields.end_time_ms);
          const f = (first[id] ??= { endMs, samples: s.samples });
          if (endMs > f.endMs) s.measuredHz = ((s.samples - f.samples) * 1000) / (endMs - f.endMs);
          s.channels = block.channels.map((c) => `${c.name} (${c.units})`);
          s.last = block.calibrated.map((values) => values.filter((v) => !Number.isNaN(v)).at(-1) ?? NaN);
        } catch (e) {
          const why = e instanceof Error ? e.message : String(e);
          result.notDecoded[why] = (result.notDecoded[why] ?? 0) + 1;
        }
      },
      onRetry: (r) => {
        const line =
          r.kind === "pairing"
            ? `no answer yet (${r.message}): if the computer asks to pair, accept or type the PIN`
            : `trying again (${r.retry}, ${r.reason}): ${r.message}`;
        result.retries.push(r.kind === "pairing" ? "pairing" : r.reason);
        log(line);
      },
      onEnded: (why) => {
        ended = why;
        endedNow();
      },
    },
    options,
  );

  const query = async (q: VerisenseQuery, as = verisenseQueryName(q)): Promise<void> => {
    const { result: r, payload } = await verisense.query(q);
    result.queries[as] = payload?.fields ?? r.message;
    log(`${as}: ${payload ? JSON.stringify(payload.fields) : r.message}`);
  };

  try {
    const started = performance.now();
    const { production, operational } = await verisense.connect();
    result.connectMs = Math.round(performance.now() - started);
    result.link = verisense.link?.description ?? "";
    result.production = production;
    log(`connected over ${result.link} in ${result.connectMs} ms: ${JSON.stringify(production)}`);

    await query(VerisenseQuery.STATUS2);
    await query(VerisenseQuery.STATUS);
    await query(VerisenseQuery.TIME);
    if (verisense.link?.isBle) {
      await query(VerisenseQuery.BLE_LINK_PARAMETERS);
      await query(VerisenseQuery.BLE_LINK_OPTIMISATION);
      // The device asks for each change in turn, and the computer takes them when it does.
      await new Promise((r) => setTimeout(r, 1000));
      await query(VerisenseQuery.BLE_LINK_PARAMETERS, "ble_link_parameters_after");
    }

    if (options.seconds > 0 && production && operational) {
      const number = (key: string): number => Number(production[key]);
      const config = VerisenseOperationalConfig.fromBytes(lib, operational, {
        hardwareMajor: number("hardware_major"),
        hardwareMinor: number("hardware_minor"),
        firmwareMajor: number("firmware_major"),
        firmwareMinor: number("firmware_minor"),
        firmwareInternal: number("firmware_internal"),
      });
      stream = new VerisenseDataStream(lib, config);
      config.close();
      const start = await verisense.startStreaming();
      if (!start.result.complete) throw new Error(`the stream did not start: ${start.result.message}`);
      log(`streaming for ${options.seconds} s`);
      const began = performance.now();
      let timer: ReturnType<typeof setTimeout> | undefined;
      const enough = new Promise<void>((resolve) => {
        timer = setTimeout(resolve, options.seconds * 1000);
        options.signal?.addEventListener("abort", () => resolve(), { once: true });
      });
      await Promise.race([enough, over]);
      clearTimeout(timer);
      result.streamMs = Math.round(performance.now() - began);
      await verisense.stopStreaming();
      log(`stopped: ${result.payloads} payloads, ${result.bytes} bytes, in ${result.streamMs} ms`);
      for (const [id, s] of Object.entries(result.sensors)) {
        log(`sensor ${id}: ${s.samples} samples in ${s.blocks} blocks at ${s.rateHz} Hz, ${s.measuredHz.toFixed(2)} Hz measured, ${s.gaps} gaps; last ${s.channels.map((c, i) => `${c} ${s.last[i]!.toFixed(3)}`).join(", ")}`);
      }
    }
    await query(VerisenseQuery.STATUS2, "status2_after");
    for (const [why, n] of Object.entries(result.notDecoded)) log(`${n} payloads not decoded: ${why}`);
    result.ok = ended === null && (options.seconds === 0 || Object.keys(result.sensors).length > 0);
    if (!result.ok) result.failure = ended ?? "no payload of the stream was decoded";
  } catch (e) {
    result.failure = ended ?? (e instanceof Error ? e.message : String(e));
  }
  await verisense.close();
  stream?.close();
  return result;
}
