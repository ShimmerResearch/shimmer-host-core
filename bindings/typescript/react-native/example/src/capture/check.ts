/**
 * bindings/CAPTURE.md's check, as far as this app does it yet: every command the app has, through
 * the controller its buttons drive, against the recorded sensor, failing on any error. What it does
 * not do yet is in the package's README.
 */

import type { LogAndStream } from '@shimmerresearch/logandstream';

import conformance from '../conformance.generated.json';
import { CaptureController } from './controller';
import { recordedSensor } from './recorded';

export interface CheckStep {
  readonly name: string;
  readonly error: string | null;
}

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(() => r(), ms));

function ok(condition: unknown, what: string): void {
  if (!condition) throw new Error(what);
}

export async function captureCheck(lib: LogAndStream): Promise<CheckStep[]> {
  const c = new CaptureController(lib);
  const traces = conformance.traces as Record<string, string>;
  const steps: [string, () => Promise<void>][] = [
    [
      'connects to the recorded sensor and runs the handshake',
      async () => {
        await c.connect(recordedSensor(traces));
        ok(c.state.state === 'READY', `state ${c.state.state}`);
        ok(c.state.link === 'Recorded', `link ${c.state.link}`);
        ok(c.state.identity?.startsWith('Shimmer3R'), `identity ${c.state.identity}`);
      },
    ],
    [
      'reads the battery and the status',
      async () => {
        const b = await c.readBattery();
        ok(Number.isFinite(b.percent), `battery ${JSON.stringify(b)}`);
        await c.readStatus();
        ok(c.state.status !== null, 'no status');
      },
    ],
    [
      'streams and counts, records to CSV as shimmer-capture-web does, and stops',
      async () => {
        await c.startStreaming();
        c.startRecording();
        await sleep(1500);
        const r = c.stopRecording();
        await c.stopStreaming();
        ok(c.samples > 20, `${c.samples} samples`);
        ok(r !== null && r.rows > 20, `${r?.rows} rows`);
        const [names, units] = r!.text.split('\r\n');
        ok(names!.startsWith('HostTime_ms,TIMESTAMP,'), `names: ${names}`);
        ok(units!.startsWith('ms,ticks,'), `units: ${units}`);
        ok(/^Shimmer3R_[0-9A-F]{4}_\d{8}_\d{6}\.csv$/.test(r!.name), `name ${r!.name}`);
        ok(c.state.figures.some((f) => f.label === 'Samples'), 'no figures');
      },
    ],
    [
      'writes the sampling rate (the recording reads back its own 51.2 Hz)',
      async () => {
        const hz = await c.setSamplingRate(256);
        ok(Number.isFinite(hz), `rate ${hz}`);
      },
    ],
    [
      'runs the data-rate test',
      async () => {
        await c.dataRateTest(1000);
        ok(c.state.dataRate?.includes('KiB/s'), `data rate ${c.state.dataRate}`);
      },
    ],
    [
      "runs the factory test's chips suite: PASS",
      async () => {
        const v = await c.factoryTest(2);
        ok(v === 'the chips: PASS', v);
      },
    ],
    [
      'reads the Bluetooth module version and the MAC address',
      async () => {
        const v = await c.readBtVersion();
        ok(v.length > 0, 'no version');
        ok(/^[0-9A-F]{12}$/.test(c.state.macAddress ?? ''), `MAC ${c.state.macAddress}`);
      },
    ],
    [
      'reads the clock, and sets it',
      async () => {
        await c.readClock();
        await c.setClock();
        ok(c.state.clock !== null, 'no clock');
      },
    ],
    [
      'toggles the red LED twice',
      async () => {
        await c.toggleLed();
        await c.toggleLed();
      },
    ],
    [
      'disconnects, and connects again',
      async () => {
        await c.disconnect();
        ok(c.state.state === 'DISCONNECTED', `state ${c.state.state}`);
        await c.connect(recordedSensor(traces));
        ok(c.state.state === 'READY', `state ${c.state.state}`);
        await c.disconnect();
      },
    ],
  ];
  const results: CheckStep[] = [];
  for (const [name, run] of steps) {
    try {
      await run();
      results.push({ name, error: null });
    } catch (e) {
      results.push({ name, error: e instanceof Error ? e.message : String(e) });
    }
  }
  if (c.connected) await c.disconnect().catch(() => {});
  return results;
}
