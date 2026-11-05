/** The device table (bindings/CAPTURE.md, What each device shows): a row per device, its figures
 * under the names every app gives them; a row pressed chooses its device. */

import { Pressable, ScrollView, StyleSheet, Text, View } from 'react-native';

import type { Device } from '../device';
import { formatted, type DeviceFigures } from '../figures';
import { MONO, useTheme } from './theme';

const COLUMNS: { label: string; width: number; value: (f: DeviceFigures) => string; warn?: (f: DeviceFigures) => boolean }[] = [
  { label: 'Device', width: 170, value: (f) => f.name },
  { label: 'Link', width: 110, value: (f) => f.link },
  { label: 'State', width: 120, value: (f) => (f.busy ? `${f.state} (${f.busy})` : f.state), warn: (f) => f.state === 'FAILED' },
  { label: 'Rate Hz', width: 64, value: (f) => formatted(f.rateHz, 1) },
  { label: 'Rx /s', width: 56, value: (f) => formatted(f.rxPerSecond, 1), warn: (f) => f.state === 'STREAMING' && f.rxPerSecond < f.rateHz * 0.9 },
  { label: 'Samples', width: 72, value: (f) => String(f.samples) },
  { label: 'Missing', width: 64, value: (f) => String(f.missing), warn: (f) => f.missing > 0 },
  { label: 'Reception', width: 76, value: (f) => (Number.isFinite(f.reception) ? `${f.reception.toFixed(2)} %` : '-'), warn: (f) => f.reception < 99 },
  { label: 'PRR', width: 60, value: (f) => (Number.isFinite(f.prr) ? `${f.prr.toFixed(1)} %` : '-') },
  { label: 'Delay ms', width: 84, value: (f) => `${formatted(f.delayMs, 0)} / ${formatted(f.worstDelayMs, 0)}` },
  {
    label: 'Last sample',
    width: 90,
    value: (f) => (f.sinceLastMs === null ? '-' : `${(f.sinceLastMs / 1000).toFixed(1)} s ago${f.stalled ? ', stalled' : ''}`),
    warn: (f) => f.stalled,
  },
  { label: 'Battery', width: 60, value: (f) => (Number.isFinite(f.battery) && f.battery >= 0 ? `${f.battery.toFixed(0)} %` : '-') },
  { label: 'Link lost', width: 64, value: (f) => String(f.linkLost), warn: (f) => f.linkLost > 0 },
  { label: 'Errors', width: 160, value: (f) => (f.errors ? `${f.errors}: ${f.lastError ?? ''}` : '0'), warn: (f) => f.errors > 0 },
  { label: 'Data rate', width: 230, value: (f) => f.dataRate ?? '-' },
  { label: 'Hardware / firmware', width: 380, value: (f) => f.hardware ?? '-' },
];

export function DeviceTable(props: { devices: readonly Device[]; chosen: string | null; onChoose: (id: string) => void }) {
  const t = useTheme();
  if (props.devices.length === 0) return null;
  return (
    <ScrollView horizontal style={[styles.table, { borderColor: t.border }]}>
      <View>
        <View style={[styles.tr, { borderColor: t.border, backgroundColor: t.surface }]}>
          {COLUMNS.map((c) => (
            <Text key={c.label} style={[styles.th, { width: c.width, color: t.muted }]}>
              {c.label}
            </Text>
          ))}
        </View>
        {props.devices.map((d, i) => {
          const f = d.figures();
          const chosen = d.target.id === props.chosen;
          return (
            <Pressable
              key={`${d.target.id}-${i}`}
              accessibilityRole="button"
              accessibilityLabel={`choose ${f.name}`}
              onPress={() => props.onChoose(d.target.id)}
              style={[styles.tr, { borderColor: t.border }, chosen && { backgroundColor: t.surface }, f.ended && styles.ended]}>
              {COLUMNS.map((c, j) => (
                <Text
                  key={c.label}
                  numberOfLines={1}
                  style={[
                    styles.td,
                    { width: c.width, color: c.warn?.(f) ? t.warn : t.text },
                    j === 0 && chosen && { color: t.accent, fontWeight: '600' },
                    j > 2 && { fontFamily: MONO, fontSize: 12 },
                  ]}>
                  {j === 0 && chosen ? `▸ ${c.value(f)}` : c.value(f)}
                </Text>
              ))}
            </Pressable>
          );
        })}
      </View>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  table: { borderWidth: 1, borderRadius: 8, marginBottom: 12, flexGrow: 0 },
  tr: { flexDirection: 'row', borderBottomWidth: StyleSheet.hairlineWidth, paddingVertical: 6, paddingHorizontal: 6 },
  th: { fontSize: 12, fontWeight: '600', paddingRight: 8 },
  td: { fontSize: 13, paddingRight: 8 },
  ended: { opacity: 0.55 },
});
