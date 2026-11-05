/**
 * The example app's test mode (opened as logandstream://test): every conformance trace and Verisense
 * vector file replayed through the native core, the native module's checks, and Shimmer Capture's
 * check against the recorded sensor, with the result on the screen and in the log, a line each
 * starting SHIMMER-REPLAY, which scripts/replay-android.sh and replay-ios.sh read.
 */

import { useEffect, useState } from 'react';
import { ScrollView, StyleSheet, Text, View } from 'react-native';

import { replayAll, type Report } from './replay';

function log(line: string): void {
  console.log(`SHIMMER-REPLAY ${line}`);
}

export default function TestMode() {
  const [progress, setProgress] = useState('Starting');
  const [report, setReport] = useState<Report | null>(null);
  const [crash, setCrash] = useState<string | null>(null);

  useEffect(() => {
    replayAll((done, total) => setProgress(`${done} of ${total}`))
      .then((r) => {
        const failed = r.outcomes.filter((o) => o.error !== null);
        // Capture's check a line a step, passed or not, so that what it covered is in the log.
        for (const o of r.outcomes) if (o.file.startsWith('capture: ') && o.error === null) log(`ok   ${o.file}`);
        for (const o of failed) log(`FAIL ${o.file}: ${o.error!.replace(/\n/g, ' | ')}`);
        log(`called ${r.functions - r.notCalled.length} of ${r.functions} core functions; not called: ${r.notCalled.join(' ') || 'none'}`);
        log(`${failed.length === 0 ? 'PASS' : 'FAILED'} ${r.outcomes.length - failed.length} of ${r.outcomes.length} files replayed identically in ${r.ms} ms`);
        setReport(r);
      })
      .catch((e: unknown) => {
        const text = e instanceof Error ? `${e.message}\n${e.stack ?? ''}` : String(e);
        log(`FAILED to run: ${text.replace(/\n/g, ' | ')}`);
        setCrash(text);
      });
  }, []);

  const failed = report?.outcomes.filter((o) => o.error !== null) ?? [];
  return (
    <View style={styles.container}>
      <Text style={styles.title}>Conformance on the native core</Text>
      {crash !== null ? (
        <Text style={styles.fail}>Could not run: {crash}</Text>
      ) : report === null ? (
        <Text>Replaying: {progress}</Text>
      ) : (
        <ScrollView>
          <Text style={failed.length === 0 ? styles.pass : styles.fail}>
            {failed.length === 0 ? 'PASS' : 'FAILED'}: {report.outcomes.length - failed.length} of {report.outcomes.length} files
            replayed identically in {report.ms} ms
          </Text>
          <Text>
            Called {report.functions - report.notCalled.length} of {report.functions} core functions
            {report.notCalled.length > 0 ? `; not called: ${report.notCalled.join(', ')}` : ''}
          </Text>
          {failed.map((o) => (
            <Text key={o.file} style={styles.fail}>
              {o.file}: {o.error}
            </Text>
          ))}
        </ScrollView>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, padding: 16, paddingTop: 48 },
  title: { fontSize: 18, fontWeight: '600', marginBottom: 12 },
  pass: { color: '#1a7f37', fontWeight: '600', marginBottom: 8 },
  fail: { color: '#cf222e', marginBottom: 8 },
});
