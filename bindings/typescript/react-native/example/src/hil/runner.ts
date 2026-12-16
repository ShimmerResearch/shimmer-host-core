/**
 * The HIL's items, through the TypeScript binding's `ShimmerSession`, with the Python HIL's ids,
 * definitions and limits (hil/README.md, hil/test_*.py). Each item opens its own links and closes
 * them, and a unit rests `settleS` (8 s) between any two links. It takes any `Link`: the app gives
 * it `BlePlxLink`s to a real unit (./HilMode.tsx), the offline test the recorded sensor. Nothing
 * here imports React Native, so that it runs under Node too.
 */

import {
  EventType,
  State,
  monotonicMs,
  type Event,
  type HostCore,
  type Link,
} from '@shimmerresearch/host-core';
import { Format, ShimmerSession } from '@shimmerresearch/host-core/logandstream';

import { failures, figures, newStream, summary, timelineFaults, wraps, type Stream } from './checks.ts';
import type { HilOptions } from './options.ts';
import { Results, type Report, type UnitEntry } from './report.ts';

export interface HilDeps {
  lib: HostCore;
  /** A new link to the unit, for each connection. */
  link: () => Link;
  /** A progress line, for the log. */
  log: (line: string) => void;
  /** Where it runs, for the report's os, e.g. "Android 15". */
  os: string;
  sleep?: (ms: number) => Promise<void>;
}

const VOLTS: [number, number] = [3.0, 4.5];
const OPEN_ATTEMPTS = 3;
const RETRY_AFTER_MS = 3000;
const errorText = (e: unknown): string => (e instanceof Error ? e.message : String(e));
const realSleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/** The unit's platform, as the rig names it, from the handshake's hardware version. */
export function platformOf(hardwareVersion: number | undefined): string {
  return hardwareVersion === 10 ? 'shimmer3r' : hardwareVersion === 3 ? 'shimmer3' : 'unknown';
}

/** One link to the unit, through a `ShimmerSession`, recording what a stream delivers. */
export class Host {
  readonly events: Event[] = [];
  stream: Stream | null = null;
  readonly session: ShimmerSession;
  private ts = -1;
  private tsMs = -1;
  private accel: number[] | null = null;
  private readonly sleep: (ms: number) => Promise<void>;

  constructor(lib: HostCore, link: Link, log: (line: string) => void, sleep: (ms: number) => Promise<void>) {
    this.sleep = sleep;
    this.session = new ShimmerSession(lib, link, {
      onEvent: (e) => {
        this.events.push(e);
        if (e.type === EventType.ERROR || e.type === EventType.DISCARDED) log(`${e.type === EventType.ERROR ? 'ERROR' : 'DISCARDED'}: ${e.message}`);
      },
      onSample: (values) => {
        const s = this.stream;
        if (s === null || this.ts < 0) return;
        s.ticks.push(values[this.ts]!);
        s.arrived.push(monotonicMs() / 1000);
        if (this.tsMs >= 0) s.calibratedMs.push(values[this.tsMs]!);
        if (this.accel) s.accel.push([values[this.accel[0]!]!, values[this.accel[1]!]!, values[this.accel[2]!]!]);
      },
      onEnded: (reason) => log(`the session ended: ${reason}`),
    });
  }

  get platform(): string {
    return platformOf(this.session.deviceIdentity?.hardwareVersion);
  }

  /** Opens the link and runs the handshake; then finds the channels a stream is measured by. */
  async start(): Promise<void> {
    await this.session.start();
    const channels = this.session.channels;
    const at = (name: string, format: number) => channels.findIndex((c) => c.name === name && c.format === format);
    this.ts = at('Timestamp', Format.RAW);
    this.tsMs = at('Timestamp', Format.CALIBRATED);
    this.accel = null;
    for (const kind of ['LN', 'WR']) {
      const axes = ['X', 'Y', 'Z'].map((a) => at(`Accel_${kind}_${a}`, Format.CALIBRATED));
      if (axes.every((i) => i >= 0)) {
        this.accel = axes;
        break;
      }
    }
    if (this.ts < 0) throw new Error('the configuration has no raw Timestamp channel to measure a stream by');
  }

  /** Streams for `seconds`; `midway`, if given, is awaited halfway through. */
  async streamFor(seconds: number, midway?: () => Promise<void>): Promise<Stream> {
    this.stream = newStream(this.session.samplingRate);
    await this.session.startStreaming();
    if (midway) {
      await this.sleep((seconds * 1000) / 2);
      await midway();
      await this.sleep((seconds * 1000) / 2);
    } else {
      await this.sleep(seconds * 1000);
    }
    await this.session.stopStreaming();
    const stream = this.stream;
    this.stream = null;
    return stream;
  }

  /** Stops a stream and closes the link, whatever state it reached; throws if the close did. */
  async close(): Promise<void> {
    try {
      if (this.session.state === State.STREAMING) await this.session.stopStreaming();
    } catch {
      // The close below still ends the link.
    }
    await this.session.close();
  }
}

/** What an item gives the report: its notes, and what it failed (empty if nothing). */
interface Outcome {
  notes: string[];
  problems: string[];
}

interface Item {
  id: string;
  /** quick runs by default; write and long only when asked for. */
  kind: 'quick' | 'write' | 'long';
  run: (hil: Hil, notes: string[]) => Promise<string[]>;
}

/** The items this runner does not have, and why: reported not_covered. */
export const NOT_COVERED: Record<string, string> = {
  'classic.idle_start': 'React Native has no Bluetooth Classic link here (iOS has none; Android needs a native module of its own)',
  'stream.in_stream_overlap': 'not yet in the React Native runner',
  'link.start_on_connected': 'not yet in the React Native runner',
  'soak.config_sessions': "the opt-in soak is the Python suite's (-m soak)",
};

const SMOKE_S = 5;
const REST_S = 20;
const CYCLES = 5;
const CYCLE_S = 5;
const IN_STREAM_S = 10;
const DATA_RATE_MS = 5000;
const RATES = [51.2, 256.0, 512.0];
const ROLLOVER_S = 600;

const discardedIn = (events: Event[]): string[] =>
  events.flatMap((e) => (e.type === EventType.DISCARDED || e.type === EventType.ERROR ? [e.message] : []));

export const ITEMS: Item[] = [
  {
    // hil/test_quick_ble.py: one link, identity, battery, stream, stop, stream again, disconnect.
    id: 'smoke.quick',
    kind: 'quick',
    run: (hil, notes) =>
      hil.withHost(async (h) => {
        const battery = await h.session.readBattery();
        const identity = h.session.identity ?? '?';
        if (battery.volts < VOLTS[0] || battery.volts > VOLTS[1]) {
          return [`battery ${battery.volts.toFixed(2)} V outside ${VOLTS[0]}-${VOLTS[1]} V`];
        }
        const problems: string[] = [];
        for (const n of [1, 2]) {
          const before = h.events.length;
          let stream: Stream;
          try {
            stream = await h.streamFor(SMOKE_S);
          } catch (e) {
            const partial = h.stream ? summary(figures(h.stream, h.platform)) : 'no samples';
            notes.push(`stream ${n} did not stop cleanly: ${errorText(e)}; received ${partial}`);
            throw e;
          }
          const f = figures(stream, h.platform);
          notes.push(`${identity}; battery ${battery.volts.toFixed(2)} V; stream ${n}: ${summary(f)}; stop returned READY`);
          problems.push(...failures(f, { maxLossPercent: 20, maxSilenceS: 2, accelToleranceMs2: null }).map((p) => `stream ${n}: ${p}`));
          const discarded = discardedIn(h.events.slice(before));
          if (discarded.length) problems.push(`stream ${n}: discarded or error: ${discarded.join('; ')}`);
        }
        return problems;
      }),
  },
  {
    // hil/test_stream.py
    id: 'stream.rest',
    kind: 'quick',
    run: (hil, notes) =>
      hil.withHost(async (h) => {
        const f = figures(await h.streamFor(REST_S), h.platform);
        notes.push(summary(f));
        return failures(f, { accelToleranceMs2: hil.options.accelToleranceMs2 });
      }),
  },
  {
    // hil/test_in_stream.py: the battery and the status read halfway through a 10 s stream.
    id: 'stream.in_stream',
    kind: 'quick',
    run: (hil, notes) =>
      hil.withHost(async (h) => {
        const before = h.events.length;
        let battery: Promise<{ volts: number; percent: number }> | null = null;
        let status: Promise<{ streaming: boolean }> | null = null;
        const stream = await h.streamFor(IN_STREAM_S, async () => {
          battery = h.session.readBattery();
          status = h.session.readStatus();
          // Settled as their replies come among the packets; awaited after the stream.
          battery.catch(() => undefined);
          status.catch(() => undefined);
        });
        const f = figures(stream, h.platform);
        notes.push(summary(f));
        const problems = failures(f, { accelToleranceMs2: hil.options.accelToleranceMs2 });
        const [b, s] = await Promise.allSettled([battery!, status!]);
        if (b.status === 'rejected') problems.push(`no battery reply while streaming (${errorText(b.reason)})`);
        else {
          notes.push(`battery ${b.value.volts.toFixed(2)} V, ${b.value.percent.toFixed(0)} %`);
          if (b.value.volts < VOLTS[0] || b.value.volts > VOLTS[1]) {
            problems.push(`battery ${b.value.volts.toFixed(2)} V, outside ${VOLTS[0]}-${VOLTS[1]} V`);
          }
        }
        if (s.status === 'rejected') problems.push(`no status reply while streaming (${errorText(s.reason)})`);
        else if (!s.value.streaming) problems.push('the status read while streaming does not say streaming');
        const discarded = h.events.slice(before).flatMap((e) => (e.type === EventType.DISCARDED ? [e.message] : []));
        if (discarded.length) problems.push(`discarded while streaming: ${discarded.join('; ')}`);
        return problems;
      }),
  },
  {
    // hil/test_data_rate.py: the firmware's data-rate test, 5 s.
    id: 'link.data_rate',
    kind: 'quick',
    run: (hil, notes) =>
      hil.withHost(async (h) => {
        const r = await h.session.dataRateTest(DATA_RATE_MS);
        notes.push(r.message);
        const problems: string[] = [];
        if (!r.complete) problems.push(r.message);
        else if (r.missingPackets !== 0 || r.droppedBytes !== 0) problems.push(r.message);
        return problems;
      }),
  },
  {
    // hil/test_reconnect.py: connect, stream 5 s and close, five times, resting between links.
    id: 'link.reconnect_loop',
    kind: 'quick',
    run: async (hil, notes) => {
      const problems: string[] = [];
      for (let n = 1; n <= CYCLES; n++) {
        let unclosed: string | null = null;
        let f;
        try {
          f = await hil.withHost(async (h) => figures(await h.streamFor(CYCLE_S), h.platform), (why) => (unclosed = why));
        } catch (e) {
          throw new Error(`cycle ${n} of ${CYCLES}: ${errorText(e)}`);
        }
        hil.log(`cycle ${n}: ${summary(f)}`);
        problems.push(...failures(f, { accelToleranceMs2: hil.options.accelToleranceMs2 }).map((p) => `cycle ${n}: ${p}`));
        if (unclosed !== null) problems.push(`cycle ${n}: the link did not close cleanly (${unclosed})`);
      }
      notes.push(`${CYCLES} cycles connected, streamed ${CYCLE_S} s and closed`);
      return problems;
    },
  },
  {
    // hil/test_config.py: each rate written, the link closed, and verified on a fresh link; the
    // unit's own rate restored by the same sequence, even after a failure.
    id: 'config.sampling_rate',
    kind: 'write',
    run: async (hil, notes) => {
      const configured = () => hil.withHost(async (h) => ({ rate: h.session.samplingRate, channels: h.session.channels.map((c) => c.name).join(',') }));
      const write = (rate: number) => hil.withHost((h) => h.session.setSamplingRate(rate));
      const near = (a: number, b: number) => Math.abs(a - b) <= 0.005 * b;
      const own = await configured();
      const problems: string[] = [];
      try {
        for (const rate of RATES) {
          const w = await write(rate);
          notes.push(`write ${rate} Hz: ${w.message}`);
          if (!w.complete) {
            problems.push(`${rate} Hz not written: ${w.message}`);
            continue;
          }
          if (!near(w.samplingRate, rate)) problems.push(`asked ${rate} Hz, write reported ${w.samplingRate} Hz`);
          const v = await configured();
          notes.push(`fresh verify ${rate} Hz: ${v.rate} Hz`);
          if (!near(v.rate, rate)) problems.push(`asked ${rate} Hz, fresh link has ${v.rate} Hz`);
          if (v.channels !== own.channels) problems.push(`${rate} Hz changed its channels`);
        }
      } finally {
        const restored = await write(own.rate);
        const v = await configured();
        notes.push(`restore ${own.rate} Hz: ${restored.message}; fresh verify ${v.rate} Hz`);
        if (!restored.complete) problems.push(`its own ${own.rate} Hz was not restored: ${restored.message}`);
        if (!near(v.rate, own.rate)) problems.push(`fresh link has ${v.rate} Hz after restoring ${own.rate} Hz`);
        if (v.channels !== own.channels) problems.push('its channels changed after restoration');
      }
      return problems;
    },
  },
  {
    // hil/test_rollover.py: ten minutes, past the 512 s wrap of the unit's 3-byte timestamp.
    id: 'stream.rollover',
    kind: 'long',
    run: (hil, notes) =>
      hil.withHost(async (h) => {
        const stream = await h.streamFor(ROLLOVER_S);
        const f = figures(stream, h.platform);
        const wrapped = wraps(stream.ticks);
        const unstamped = stream.ticks.filter((t) => t === 0).length;
        notes.push(`${summary(f)}; the unit's counter wrapped ${wrapped} time(s)`);
        if (unstamped) notes.push(`${unstamped} record(s) the firmware never stamped (DEV-1023), held at the last time`);
        const problems = failures(f, { accelToleranceMs2: hil.options.accelToleranceMs2 });
        if (!wrapped) problems.push(`the unit's counter never wrapped in ${ROLLOVER_S} s`);
        problems.push(...timelineFaults(stream));
        return problems;
      }),
  },
];

/** A run of the HIL on one unit over BLE. */
export class Hil {
  readonly options: HilOptions;
  readonly results = new Results();
  readonly unit: UnitEntry;
  private readonly deps: HilDeps;
  private readonly sleep: (ms: number) => Promise<void>;
  private lastClosedAt = -Infinity;

  constructor(options: HilOptions, deps: HilDeps) {
    this.options = options;
    this.deps = deps;
    this.sleep = deps.sleep ?? realSleep;
    this.unit = { name: options.unit, platform: 'unknown', mac: '', radio: '', transports: ['ble'], identity: null };
  }

  log(line: string): void {
    this.deps.log(line);
  }

  /** Opens a fresh link, after the unit's rest since the last one closed; tries again after a
   * pause if it does not open, as the Python HIL does. */
  async open(): Promise<Host> {
    const rest = this.lastClosedAt + this.options.settleS * 1000 - monotonicMs();
    if (rest > 0) await this.sleep(rest);
    for (let attempt = 1; ; attempt++) {
      const h = new Host(this.deps.lib, this.deps.link(), (line) => this.log(line), this.sleep);
      try {
        await h.start();
        this.unit.platform = h.platform;
        this.unit.mac = h.session.macAddress ?? this.unit.mac;
        this.unit.identity = h.session.identity;
        this.log(`READY: ${h.session.identity}`);
        return h;
      } catch (e) {
        await h.close().catch(() => undefined);
        this.lastClosedAt = monotonicMs();
        if (attempt >= OPEN_ATTEMPTS) throw new Error(`the ble link did not open in ${OPEN_ATTEMPTS} tries: ${errorText(e)}`);
        this.log(`the link did not open (${errorText(e)}); again in ${RETRY_AFTER_MS / 1000} s`);
        await this.sleep(RETRY_AFTER_MS);
      }
    }
  }

  /** Runs `scenario` on a fresh link, closed whatever happens. A close that throws is passed to
   * `unclosed` if given, and logged. */
  async withHost<T>(scenario: (h: Host) => Promise<T>, unclosed?: (why: string) => void): Promise<T> {
    const h = await this.open();
    try {
      return await scenario(h);
    } finally {
      try {
        await h.close();
      } catch (e) {
        this.log(`while closing the link: ${errorText(e)}`);
        unclosed?.(errorText(e));
      }
      this.lastClosedAt = monotonicMs();
    }
  }

  /** The items chosen, with what each is: run, or not_covered and why. */
  plan(): { id: string; run: Item | null; why: string }[] {
    const chosen = (id: string) => this.options.items === null || this.options.items.includes(id);
    const out: { id: string; run: Item | null; why: string }[] = [];
    for (const item of ITEMS) {
      if (!chosen(item.id)) continue;
      if (item.kind === 'write' && !this.options.write) out.push({ id: item.id, run: null, why: 'opt-in: it writes the configuration (--write)' });
      else if (item.kind === 'long' && !this.options.long) out.push({ id: item.id, run: null, why: 'opt-in: a 10-minute stream (--long)' });
      else out.push({ id: item.id, run: item, why: '' });
    }
    for (const [id, why] of Object.entries(NOT_COVERED)) if (chosen(id)) out.push({ id, run: null, why });
    for (const id of this.options.items ?? []) {
      if (!out.some((p) => p.id === id)) out.push({ id, run: null, why: 'no such item in this runner' });
    }
    return out;
  }

  /** Every item chosen not_covered, saying why: the unit was not reached before any item. */
  notCovered(why: string): Report {
    const started = Date.now();
    for (const p of this.plan()) this.results.record(p.id, 'not_covered', `${this.options.unit} ble: ${p.run === null ? p.why : why}`);
    return this.report(started);
  }

  /** Runs every item chosen, in order, and returns the report. */
  async run(): Promise<Report> {
    const started = Date.now();
    const where = `${this.options.unit} ble`;
    for (const p of this.plan()) {
      if (p.run === null) {
        this.results.record(p.id, 'not_covered', `${where}: ${p.why}`);
        this.log(`NOT_COVERED ${p.id}: ${p.why}`);
        continue;
      }
      this.log(`${p.id}: started`);
      const notes: string[] = [];
      let outcome: Outcome;
      try {
        outcome = { notes, problems: await p.run.run(this, notes) };
      } catch (e) {
        outcome = { notes, problems: [errorText(e)] };
      }
      const status = outcome.problems.length ? 'fail' : 'pass';
      const note = [...outcome.problems, ...outcome.notes].join('; ');
      this.results.record(p.id, status, `${where}: ${note}`);
      this.log(`${status.toUpperCase()} ${p.id}: ${note}`);
    }
    return this.report(started);
  }

  /** The report so far, of a run started at `started` (Date.now()). */
  report(started: number): Report {
    return {
      schema: 'shimmer-host-core-hil-report/1',
      kind: 'automated',
      binding: 'react-native',
      subject: 'shimmer-host-core: React Native (ShimmerSession over react-native-ble-plx)',
      commit: 'unknown',
      library: { version: this.deps.lib.version, abi: this.deps.lib.abiVersion, path: null },
      os: this.deps.os,
      bench: 'unnamed',
      operator: '',
      created: new Date().toISOString().replace(/\.\d+Z$/, 'Z'),
      duration_s: Math.round((Date.now() - started) / 1000),
      units: [this.unit],
      results: this.results.list(),
    };
  }
}
