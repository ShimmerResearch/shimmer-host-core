/**
 * Shimmer Capture's screen on React Native (bindings/CAPTURE.md): find a Shimmer over BLE, or take the
 * recorded sensor; then its figures, its commands and the log. The logic is the controller's.
 */

import { useEffect, useMemo, useRef, useState } from 'react';
import { PermissionsAndroid, Platform, Pressable, ScrollView, Share, StyleSheet, Text, View } from 'react-native';
import { BleManager } from 'react-native-ble-plx';

import type { LogAndStream } from '@shimmerresearch/logandstream';
import { BlePlxLink, scanForShimmers, type BlePlxDevice } from '@shimmerresearch/logandstream-react-native';

import conformance from '../conformance.generated.json';
import { CaptureController, type CaptureState } from './controller';
import { recordedSensor } from './recorded';

const RATES = [51.2, 102.4, 128, 204.8, 256, 512, 1024];

/** Android 12 on asks for scan and connect; before it, the location a scan needs. */
async function bluetoothGranted(): Promise<boolean> {
  if (Platform.OS !== 'android') return true;
  const wanted =
    Number(Platform.Version) >= 31
      ? [PermissionsAndroid.PERMISSIONS.BLUETOOTH_SCAN!, PermissionsAndroid.PERMISSIONS.BLUETOOTH_CONNECT!]
      : [PermissionsAndroid.PERMISSIONS.ACCESS_FINE_LOCATION!];
  const result = await PermissionsAndroid.requestMultiple(wanted);
  return wanted.every((p) => result[p] === PermissionsAndroid.RESULTS.GRANTED);
}

function Button(props: { title: string; onPress: () => void; disabled?: boolean }) {
  return (
    <Pressable
      accessibilityRole="button"
      onPress={props.onPress}
      disabled={props.disabled}
      style={({ pressed }) => [styles.button, props.disabled && styles.disabled, pressed && styles.pressed]}>
      <Text style={styles.buttonText}>{props.title}</Text>
    </Pressable>
  );
}

function Row(props: { label: string; value: string | null | undefined; warn?: boolean }) {
  return (
    <View style={styles.row}>
      <Text style={styles.label}>{props.label}</Text>
      <Text style={[styles.value, props.warn && styles.warn]}>{props.value ?? '–'}</Text>
    </View>
  );
}

export default function CaptureScreen({ lib }: { lib: LogAndStream }) {
  const [state, setState] = useState<CaptureState | null>(null);
  const [found, setFound] = useState<BlePlxDevice[]>([]);
  const [scanning, setScanning] = useState(false);
  const controller = useMemo(() => new CaptureController(lib, setState), [lib]);
  const manager = useRef<BleManager | null>(null);
  const stopScan = useRef<(() => void) | null>(null);

  useEffect(() => {
    setState(controller.state);
    return () => {
      stopScan.current?.();
      void controller.disconnect();
      void manager.current?.destroy();
    };
  }, [controller]);

  /** A command from a button: what goes wrong is in the log already. */
  const run = (command: () => Promise<unknown>) => () => void command().catch(() => {});

  const scan = async () => {
    if (scanning) {
      stopScan.current?.();
      setScanning(false);
      return;
    }
    if (!(await bluetoothGranted())) {
      controller.log('Bluetooth was not granted: the scan needs it');
      return;
    }
    manager.current ??= new BleManager();
    setFound([]);
    setScanning(true);
    stopScan.current = scanForShimmers(
      manager.current,
      (d) => setFound((list) => [...list, d]),
      (e) => {
        controller.log(`the scan stopped: ${e.message}`);
        setScanning(false);
      },
    );
  };

  const connect = (device: BlePlxDevice) => {
    stopScan.current?.();
    setScanning(false);
    void controller.connect(new BlePlxLink(device)).catch(() => {});
  };

  const record = async () => {
    if (!state?.recording) {
      controller.startRecording();
      return;
    }
    const r = controller.stopRecording();
    if (r) await Share.share({ title: r.name, message: r.text }).catch(() => {});
  };

  if (!state) return null;
  const connected = controller.connected;
  const ready = state.state === 'READY' && !state.busy;
  const streaming = state.streaming;
  return (
    <ScrollView contentContainerStyle={styles.container}>
      <Text style={styles.title}>Shimmer Capture</Text>

      {!connected && (
        <View style={styles.section}>
          <View style={styles.buttons}>
            <Button title={scanning ? 'Stop scan' : 'Scan (BLE)'} onPress={() => void scan()} />
            <Button
              title="Recorded sensor"
              onPress={run(() => controller.connect(recordedSensor(conformance.traces as Record<string, string>)))}
            />
          </View>
          {found.map((d) => (
            <Button key={d.id} title={`Connect ${d.name ?? d.id}`} onPress={() => connect(d)} />
          ))}
          {scanning && found.length === 0 && <Text>Looking for Shimmers…</Text>}
        </View>
      )}

      <View style={styles.section}>
        <Row label="Device" value={state.device} />
        <Row label="Link" value={state.link} />
        <Row label="State" value={state.busy ? `${state.state} (${state.busy})` : state.state} />
        <Row label="Hardware / firmware" value={state.identity} />
        <Row label="Battery" value={state.battery ? `${state.battery.percent}%` : null} />
        <Row label="MAC address" value={state.macAddress} />
        <Row label="Bluetooth module" value={state.btVersion} />
        <Row label="Clock" value={state.clock} />
        <Row label="Data rate" value={state.dataRate} />
        <Row label="Factory test" value={state.factoryTest} />
        {state.figures.map((f) => (
          <Row key={f.label} label={f.label} value={f.value} warn={f.warn} />
        ))}
        {state.recording && <Row label="Recording" value={`${state.recording.name}, ${state.recording.rows} rows`} />}
      </View>

      {connected && (
        <View style={styles.section}>
          <View style={styles.buttons}>
            <Button title={streaming ? 'Stop' : 'Start'} onPress={run(() => (streaming ? controller.stopStreaming() : controller.startStreaming()))} disabled={!!state.busy} />
            <Button title={state.recording ? 'Stop recording' : 'Record to CSV'} onPress={() => void record()} disabled={!streaming && !state.recording} />
            <Button title="Read battery" onPress={run(() => controller.readBattery())} disabled={!!state.busy} />
            <Button title="Read status" onPress={run(() => controller.readStatus())} disabled={!!state.busy} />
            <Button title="Toggle red LED" onPress={run(() => controller.toggleLed())} disabled={!!state.busy} />
            <Button title="Read clock" onPress={run(() => controller.readClock())} disabled={!ready} />
            <Button title="Set clock" onPress={run(() => controller.setClock())} disabled={!ready} />
            <Button title="Bluetooth module" onPress={run(() => controller.readBtVersion())} disabled={!ready} />
            <Button title="Data-rate test (5 s)" onPress={run(() => controller.dataRateTest(5000))} disabled={!ready} />
            <Button title="Factory test (chips)" onPress={run(() => controller.factoryTest(2))} disabled={!ready} />
            <Button title="Disconnect" onPress={run(() => controller.disconnect())} />
          </View>
          <Text style={styles.label}>Sampling rate</Text>
          <View style={styles.buttons}>
            {RATES.map((hz) => (
              <Button key={hz} title={`${hz}`} onPress={run(() => controller.setSamplingRate(hz))} disabled={!ready} />
            ))}
          </View>
        </View>
      )}

      <View style={styles.section}>
        <Text style={styles.label}>Event log</Text>
        {state.log.map((line, i) => (
          <Text key={`${i}-${line}`} style={styles.log}>
            {line}
          </Text>
        ))}
      </View>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  container: { padding: 16, paddingTop: 48 },
  title: { fontSize: 20, fontWeight: '600', marginBottom: 12 },
  section: { marginBottom: 16 },
  buttons: { flexDirection: 'row', flexWrap: 'wrap', gap: 8, marginBottom: 8 },
  button: { backgroundColor: '#0969da', borderRadius: 6, paddingHorizontal: 12, paddingVertical: 8, marginBottom: 4 },
  disabled: { opacity: 0.4 },
  pressed: { opacity: 0.7 },
  buttonText: { color: '#ffffff', fontWeight: '600' },
  row: { flexDirection: 'row', justifyContent: 'space-between', paddingVertical: 3 },
  label: { color: '#57606a', marginRight: 12 },
  value: { flexShrink: 1, textAlign: 'right' },
  warn: { color: '#bf8700', fontWeight: '600' },
  log: { fontFamily: Platform.OS === 'ios' ? 'Menlo' : 'monospace', fontSize: 11 },
});
