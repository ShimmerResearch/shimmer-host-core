/**
 * The calibration view (bindings/CAPTURE.md): each inertial sensor's calibration at each range, as
 * the library reads them, chosen by sensor and range (the range in use marked, and chosen first);
 * the offset, sensitivity and alignment in force, edited, then written; the defaults put in; Revert.
 * The library's calibration warning, where it gives one, above them.
 */

import { useEffect, useState } from 'react';
import { StyleSheet, Text, View } from 'react-native';

import type { Calibration, CalibrationValues } from '@shimmerresearch/host-core/logandstream';

import { calibrationSource, RANGE_SETTINGS, sensorName } from '../configure';
import type { Device } from '../device';
import { Button, Buttons, Choice, Field, Muted, Pill, Section } from './controls';
import { useTheme } from './theme';

type Inputs = { offset: string[]; sensitivity: string[]; alignment: string[] };
const toInputs = (v: CalibrationValues): Inputs => ({
  offset: v.offset.map(String),
  sensitivity: v.sensitivity.map(String),
  alignment: v.alignment.map(String),
});

/** The range the configuration has in use for this sensor; null for one with one range. */
function rangeInUse(d: Device, sensor: string): number | null {
  const key = RANGE_SETTINGS[sensor];
  if (!key) return null;
  const c = d.editConfiguration();
  try {
    return c ? c.get(key) : null;
  } catch {
    return null;
  } finally {
    c?.close();
  }
}

export function CalibrationView(props: { device: Device | null }) {
  const t = useTheme();
  const d = props.device;
  const calibrations = d ? d.calibrations : [];
  // Taken afresh after every configuration or calibration write.
  const writes = d?.f.configurationWrites ?? 0;
  const sensors = [...new Map(calibrations.map((c) => [c.sensorId, c.sensor])).entries()];
  const [sensorId, setSensorId] = useState<number | null>(null);
  const [range, setRange] = useState<number | null>(null);
  const [inputs, setInputs] = useState<Inputs | null>(null);

  const sid = sensorId !== null && sensors.some(([id]) => id === sensorId) ? sensorId : (sensors[0]?.[0] ?? null);
  const ofSensor = calibrations.filter((c) => c.sensorId === sid);
  const inUse = ofSensor[0] ? rangeInUse(d!, ofSensor[0].sensor) : null;
  const rid = range !== null && ofSensor.some((c) => c.range === range) ? range : (ofSensor.find((c) => c.range === inUse)?.range ?? ofSensor[0]?.range ?? null);
  const chosen: Calibration | null = ofSensor.find((c) => c.range === rid) ?? null;

  useEffect(() => {
    setInputs(chosen ? toInputs(chosen.inForce) : null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sid, rid, writes, chosen !== null]);

  // The library's warning (a Shimmer3 still on the pre-2025 low-noise accelerometer default),
  // shown as it words it; the values are shown and used as stored.
  const warnings = d ? d.calibrationWarnings : [];
  const warned = warnings.length ? (
    <View style={styles.warn}>
      {warnings.map((w) => (
        <Text key={w.key} style={{ color: t.warn }}>
          {w.message}
        </Text>
      ))}
    </View>
  ) : null;

  if (!d || calibrations.length === 0 || !chosen || !inputs) {
    return (
      <Section title="Calibration">
        {warned}
        <Muted>{d?.overUsb ? 'Not over USB: the dock protocol reaches no calibration dump.' : 'Connect a device over Bluetooth to see its calibrations.'}</Muted>
      </Section>
    );
  }

  const blocked = d.usbBlocks('calibration') ?? (d.f.busy ? `${d.f.busy} is under way` : d.ready ? null : `the device is ${d.f.state}: Write needs it READY`);
  const numbers = (list: string[]): number[] => list.map(Number);
  const bad = [...inputs.offset, ...inputs.sensitivity, ...inputs.alignment].some((s) => s.trim() === '' || !Number.isFinite(Number(s)));
  const when = chosen.calibratedAtMs > 0 ? `, calibrated ${new Date(chosen.calibratedAtMs).toLocaleString()}` : '';
  const put = (part: keyof Inputs, i: number, text: string): void => setInputs({ ...inputs, [part]: inputs[part].map((v, j) => (j === i ? text : v)) });

  return (
    <View>
      <Section title={`Calibration: ${d.target.name}`} right={<Pill text={chosen.own ? "the sensor's own" : 'the defaults'} tone={chosen.own ? 'on' : ''} />}>
        <Buttons>
          <Choice label="Sensor" value={sid!} options={sensors.map(([id, key]) => ({ value: id, label: sensorName(key) }))} onChange={(v) => (setSensorId(v), setRange(null))} />
          <Choice label="Range" value={rid!} options={ofSensor.map((c) => ({ value: c.range, label: `${c.rangeLabel}${c.range === inUse ? ' (in use)' : ''}` }))} onChange={setRange} />
        </Buttons>
        {warned}
        <Muted>{chosen.own ? `The sensor's own, from ${calibrationSource(chosen.source)}${when}.` : 'The defaults: not calibrated at this range.'}</Muted>
      </Section>
      <Section title="Values">
        <Text style={[styles.head, { color: t.text }]}>Offset (raw counts), per axis</Text>
        <View style={styles.grid}>
          {inputs.offset.map((v, i) => (
            <Field key={`o${i}`} width={96} value={v} numeric onChange={(s) => put('offset', i, s)} />
          ))}
        </View>
        <Text style={[styles.head, { color: t.text }]}>Sensitivity (counts per unit), per axis</Text>
        <View style={styles.grid}>
          {inputs.sensitivity.map((v, i) => (
            <Field key={`s${i}`} width={96} value={v} numeric onChange={(s) => put('sensitivity', i, s)} />
          ))}
        </View>
        <Text style={[styles.head, { color: t.text }]}>Alignment, row by row</Text>
        <View style={[styles.grid, { maxWidth: 3 * 104 }]}>
          {inputs.alignment.map((v, i) => (
            <Field key={`a${i}`} width={96} value={v} numeric onChange={(s) => put('alignment', i, s)} />
          ))}
        </View>
        <Buttons why={[blocked, bad ? 'every value must be a number' : null]}>
          <Button
            title="Write"
            blocked={blocked ?? (bad ? 'every value must be a number' : null)}
            onPress={() =>
              void d.writeCalibration(chosen.sensorId, chosen.range, {
                offset: numbers(inputs.offset) as unknown as CalibrationValues['offset'],
                sensitivity: numbers(inputs.sensitivity) as unknown as CalibrationValues['sensitivity'],
                alignment: numbers(inputs.alignment) as unknown as CalibrationValues['alignment'],
              })
            }
          />
          <Button title="Put the defaults in" kind="plain" onPress={() => setInputs(toInputs(chosen.defaults))} blocked={d.usbBlocks('calibration')} />
          <Button title="Revert" kind="plain" onPress={() => setInputs(toInputs(chosen.inForce))} />
        </Buttons>
        {d.f.configurationResult ? <Muted>Last write: {d.f.configurationResult}</Muted> : null}
        <Muted>
          The device rebuilds its calibrations from its configuration when a configuration is written, so write a calibration after a configuration, not before. The device
          refuses a write while it is logging.
        </Muted>
      </Section>
    </View>
  );
}

const styles = StyleSheet.create({
  head: { fontWeight: '600', marginTop: 6, marginBottom: 4 },
  grid: { flexDirection: 'row', flexWrap: 'wrap', gap: 8 },
  warn: { marginBottom: 6 },
});
