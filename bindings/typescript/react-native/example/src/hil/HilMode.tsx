/**
 * The example app's HIL mode, opened as hostcore://hil?unit=Shimmer3R-2F31 (./options.ts): the
 * HIL's items (./runner.ts) on a real unit over BLE, through `ShimmerSession` over `BlePlxLink`. It
 * scans for the unit by name, runs the items, and logs each step as a `SHIMMER-HIL-LOG` line and
 * the report as one `SHIMMER-HIL` line, which scripts/hil-android.mjs reads from logcat. Nothing
 * here runs unless the app is opened with that link.
 */

import { useEffect, useState } from 'react';
import { Platform, ScrollView, StyleSheet, Text, View } from 'react-native';
import { BleManager } from 'react-native-ble-plx';

import type { LogAndStream } from '@shimmerresearch/host-core';
import { BlePlxLink, onMac, scanForShimmers, type BlePlxDevice, type BlePlxManager } from '@shimmerresearch/host-core-react-native';

import { bluetoothGranted } from '../capture/ui/Capture';
import { parseHilLink } from './options.ts';
import { LOG_PREFIX, REPORT_PREFIX, reportLine, type Report } from './report.ts';
import { Hil } from './runner.ts';

/** How long the scan looks for the unit. */
const SCAN_MS = 30000;

function log(line: string): void {
  console.log(`${LOG_PREFIX}${line}`);
}

/** The first device whose name starts with `unit`, or null after SCAN_MS. */
function find(manager: BlePlxManager, unit: string): Promise<BlePlxDevice | null> {
  return new Promise((resolve, reject) => {
    let stop: () => void = () => undefined;
    const timer = setTimeout(() => {
      stop();
      resolve(null);
    }, SCAN_MS);
    stop = scanForShimmers(
      manager,
      (device) => {
        clearTimeout(timer);
        stop();
        resolve(device);
      },
      (error) => {
        clearTimeout(timer);
        stop();
        reject(new Error(error.message));
      },
      unit,
    );
  });
}

async function runHil(url: string, lib: LogAndStream, show: (line: string) => void): Promise<Report> {
  const say = (line: string) => {
    log(line);
    show(line);
  };
  const options = parseHilLink(url);
  let device: BlePlxDevice | null = null;
  const hil = new Hil(options, {
    lib,
    link: () => new BlePlxLink(device!),
    log: say,
    // Android's release ("15"), not its API level; iOS's version is already its release.
    os:
      Platform.OS === 'android'
        ? `Android ${(Platform.constants as { Release?: string }).Release ?? Platform.Version}`
        : `iOS ${Platform.Version}`,
  });
  if (!(await bluetoothGranted())) return hil.notCovered('the app was not granted Bluetooth');
  say(`scanning for ${options.unit}`);
  try {
    device = await find(new BleManager() as unknown as BlePlxManager, options.unit);
  } catch (e) {
    return hil.notCovered(`the scan failed: ${e instanceof Error ? e.message : String(e)}`);
  }
  if (device === null) return hil.notCovered(`not found over BLE in ${SCAN_MS / 1000} s of scanning (off, out of range, or held by another host)`);
  say(`found ${device.localName ?? device.name ?? device.id}`);
  // On a Mac the link has a Shimmer3R's first command wait for the quiet spell (bindings/HOST.md).
  say(`on a Mac: ${onMac() ? "yes, a Shimmer3R's first command waits for the link's quiet spell" : 'no'}`);
  return hil.run();
}

export default function HilMode({ url, lib }: { url: string; lib: LogAndStream }) {
  const [lines, setLines] = useState<string[]>([]);
  const [report, setReport] = useState<Report | null>(null);

  useEffect(() => {
    const show = (line: string) => setLines((l) => [...l.slice(-200), line]);
    runHil(url, lib, show)
      .then((r) => {
        console.log(reportLine(r));
        setReport(r);
      })
      .catch((e: unknown) => {
        // A run that could not start at all (a bad link) still ends with a line the script reads.
        const text = e instanceof Error ? e.message : String(e);
        log(`FAILED to run: ${text}`);
        console.log(`${REPORT_PREFIX}${JSON.stringify({ error: text })}`);
        setLines((l) => [...l, `Could not run: ${text}`]);
      });
  }, [url, lib]);

  return (
    <View style={styles.container}>
      <Text style={styles.title}>HIL over BLE</Text>
      {report !== null &&
        report.results.map((r) => (
          <Text key={r.id} style={r.status === 'fail' ? styles.fail : r.status === 'pass' ? styles.pass : undefined}>
            {r.status.toUpperCase()} {r.id}
          </Text>
        ))}
      <ScrollView>
        {lines.map((line, i) => (
          <Text key={i} style={styles.line}>
            {line}
          </Text>
        ))}
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, padding: 16, paddingTop: 48 },
  title: { fontSize: 18, fontWeight: '600', marginBottom: 12 },
  pass: { color: '#1a7f37', fontWeight: '600' },
  fail: { color: '#cf222e', fontWeight: '600' },
  line: { fontSize: 12, marginBottom: 2 },
});
