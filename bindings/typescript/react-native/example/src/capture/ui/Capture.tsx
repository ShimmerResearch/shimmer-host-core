/**
 * Shimmer Capture's screen on React Native (bindings/CAPTURE.md): the devices to connect (found over
 * BLE, and the recorded sensor on Bluetooth and on USB), the device table, and the chosen device's
 * views. The logic is the model's (../model.ts), which the check drives the same way.
 */

import { useEffect, useMemo, useState, useSyncExternalStore } from 'react';
import { PermissionsAndroid, Platform, Pressable, ScrollView, StyleSheet, Text, useColorScheme, View } from 'react-native';
import { BleManager } from 'react-native-ble-plx';

import type { LogAndStream } from '@shimmerresearch/logandstream';
import type { BlePlxManager } from '@shimmerresearch/logandstream-react-native';

import conformance from '../../conformance.generated.json';
import { CaptureModel } from '../model';
import { CalibrationView } from './CalibrationView';
import { ConfigureView } from './ConfigureView';
import { Button, Buttons, Muted, Section } from './controls';
import { DevicePanel } from './DevicePanel';
import { DeviceTable } from './DeviceTable';
import { LogView } from './LogView';
import { MarkersView } from './MarkersView';
import { ModuleView } from './ModuleView';
import { NamesView } from './NamesView';
import { PlotView } from './PlotView';
import { SdCardView } from './SdCardView';
import { ThemeContext, THEMES } from './theme';

const TABS = ['Device', 'Plot', 'Configure', 'Calibration', 'Markers', 'SD card', 'Names', 'Module', 'Log'] as const;
type Tab = (typeof TABS)[number];

/** Android 12 on asks for scan and connect; before it, the location a scan needs. */
export async function bluetoothGranted(): Promise<boolean> {
  if (Platform.OS !== 'android') return true;
  const wanted =
    Number(Platform.Version) >= 31
      ? [PermissionsAndroid.PERMISSIONS.BLUETOOTH_SCAN!, PermissionsAndroid.PERMISSIONS.BLUETOOTH_CONNECT!]
      : [PermissionsAndroid.PERMISSIONS.ACCESS_FINE_LOCATION!];
  const result = await PermissionsAndroid.requestMultiple(wanted);
  return wanted.every((p) => result[p] === PermissionsAndroid.RESULTS.GRANTED);
}

const platformName = (): string => `${Platform.OS === 'ios' && Platform.isPad ? 'iPadOS' : Platform.OS} ${Platform.Version}`;

export default function Capture({ lib }: { lib: LogAndStream }) {
  const theme = THEMES[useColorScheme() === 'dark' ? 'dark' : 'light'];
  const model = useMemo(
    () =>
      new CaptureModel(lib, {
        traces: conformance.traces as Record<string, string>,
        bleManager: () => new BleManager() as unknown as BlePlxManager,
        bluetoothGranted,
        platform: platformName(),
      }),
    [lib],
  );
  useEffect(() => () => model.dispose(), [model]);
  useSyncExternalStore(
    (l) => model.subscribe(l),
    () => model.version,
  );
  const [tab, setTab] = useState<Tab>('Device');
  const d = model.selected;
  const live = model.devices.filter((x) => !x.f.ended);
  const t = theme;

  return (
    <ThemeContext.Provider value={theme}>
      <ScrollView style={{ backgroundColor: t.background }} contentContainerStyle={styles.container} keyboardShouldPersistTaps="handled">
        <Text style={[styles.title, { color: t.text }]}>Shimmer Capture</Text>

        <Section title="Devices">
          <Buttons>
            <Button title={model.scanning ? 'Stop scan' : 'Scan (BLE)'} onPress={() => void model.scan()} />
            {model.targets.map((target) => {
              const row = model.deviceFor(target.id);
              const on = row !== null && !row.f.ended;
              return (
                <Button
                  key={target.id}
                  kind={on ? 'plain' : 'primary'}
                  title={on ? `${target.name} ✓` : `Connect ${target.name}`}
                  onPress={() => (on ? model.choose(target.id) : model.connect(target))}
                />
              );
            })}
          </Buttons>
          <Muted>{model.findStatus}</Muted>
          {model.devices.length ? (
            <Buttons>
              <Button title="Start all" kind="plain" onPress={() => model.startAll()} disabled={!live.some((x) => x.ready && !x.overUsb)} />
              <Button title="Stop all" kind="plain" onPress={() => model.stopAll()} disabled={!live.some((x) => x.streaming)} />
              <Button title="Disconnect all" kind="plain" onPress={() => model.disconnectAll()} disabled={live.length === 0} />
              <Button title="Remove ended" kind="plain" onPress={() => model.removeEnded()} disabled={!model.devices.some((x) => x.f.ended)} />
              {d && !d.f.ended ? <Button title={`Disconnect ${d.target.name}`} kind="danger" onPress={() => void d.disconnect()} /> : null}
              {d && d.f.ended ? <Button title={`Connect ${d.target.name} again`} onPress={() => model.connect(d.target)} /> : null}
            </Buttons>
          ) : null}
        </Section>

        <DeviceTable devices={model.devices} chosen={model.chosen} onChoose={(id) => model.choose(id)} />

        <ScrollView horizontal style={styles.tabs} contentContainerStyle={styles.tabsInner}>
          {TABS.map((name) => (
            <Pressable
              key={name}
              accessibilityRole="tab"
              accessibilityState={{ selected: tab === name }}
              onPress={() => setTab(name)}
              style={[styles.tab, { borderColor: tab === name ? t.accent : t.border, backgroundColor: tab === name ? t.accent : t.surface }]}>
              <Text style={{ color: tab === name ? t.onAccent : t.text, fontWeight: '600' }}>{name}</Text>
            </Pressable>
          ))}
        </ScrollView>

        {tab === 'Device' ? (
          d ? (
            <DevicePanel device={d} />
          ) : (
            <Section title="No device chosen">
              <Muted>Scan for Shimmers over BLE, or connect the recorded sensor to try the app with nothing on the desk.</Muted>
            </Section>
          )
        ) : null}
        {tab === 'Plot' ? <PlotView device={d} devices={model.devices} reception={model.reception} /> : null}
        {tab === 'Configure' ? <ConfigureView device={d} /> : null}
        {tab === 'Calibration' ? <CalibrationView device={d} /> : null}
        {tab === 'Markers' ? <MarkersView device={d} /> : null}
        {tab === 'SD card' ? <SdCardView device={d} card={d ? model.sdCard(d) : null} /> : null}
        {tab === 'Names' ? <NamesView device={d} card={d ? model.namesCard(d) : null} /> : null}
        {tab === 'Module' ? <ModuleView device={d} /> : null}
        {tab === 'Log' ? <LogView model={model} /> : null}
      </ScrollView>
    </ThemeContext.Provider>
  );
}

const styles = StyleSheet.create({
  container: { padding: 16, paddingTop: 48, paddingBottom: 48 },
  title: { fontSize: 22, fontWeight: '700', marginBottom: 12 },
  tabs: { flexGrow: 0, marginBottom: 12 },
  tabsInner: { gap: 6 },
  tab: { borderWidth: 1, borderRadius: 16, paddingHorizontal: 14, paddingVertical: 6 },
});
