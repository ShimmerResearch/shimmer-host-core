/**
 * The configuration editor (bindings/CAPTURE.md): the device's configuration edited as the Java
 * driver edits it, through the library's `Configuration`, taken from what the handshake read and
 * taken afresh after every configuration write and on Revert. Nothing reaches the device until Write,
 * which over Bluetooth makes the firmware's own checks on the edit first, and asks before an Audio
 * Recording that keeps raw audio.
 */

import { useEffect, useRef, useState } from 'react';
import { Alert, StyleSheet, Text, View } from 'react-native';

import type { Configuration, Setting } from '@shimmerresearch/logandstream';
import { changedBytes, plainLabel } from '@shimmerresearch/logandstream/capture';

import { sensorName } from '../configure';
import { errorText, type Device } from '../device';
import { LogLevel } from '../log';
import { Button, Buttons, Choice, Field, Muted, Pill, Section, Toggle } from './controls';
import { useTheme } from './theme';

/** The device's configuration under edit, taken afresh when the device writes one. */
function useEdit(d: Device): [Configuration | null, () => void] {
  const ref = useRef<Configuration | null>(null);
  const [, setVersion] = useState(0);
  const take = (): void => {
    ref.current?.close();
    ref.current = d.ready || d.streaming ? d.editConfiguration() : null;
    setVersion((n) => n + 1);
  };
  // Taken again once the device has connected: the probes made as it connects decide its settings.
  const key = `${d.target.id}:${d.f.configurationWrites}:${d.f.hardware !== null}:${d.f.connecting}:${d.f.ended}`;
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(take, [key]);
  useEffect(() => () => ref.current?.close(), []);
  return [ref.current, take];
}

export function ConfigureView(props: { device: Device | null }) {
  if (!props.device) {
    return (
      <Section title="Configure">
        <Muted>Connect a device to edit its configuration.</Muted>
      </Section>
    );
  }
  return <Editor key={props.device.target.id} device={props.device} />;
}

/** Raw audio records speech: Write asks first, and writes nothing on a no. */
const askAboutSpeech = (question: string): Promise<boolean> =>
  new Promise((resolve) => {
    Alert.alert(
      'Raw audio records speech',
      question,
      [
        { text: 'Cancel', style: 'cancel', onPress: () => resolve(false) },
        { text: 'Write', onPress: () => resolve(true) },
      ],
      { cancelable: true, onDismiss: () => resolve(false) },
    );
  });

function Editor(props: { device: Device }) {
  const t = useTheme();
  const d = props.device;
  const [edit, take] = useEdit(d);
  const [notes, setNotes] = useState<string[]>([]);
  const [refused, setRefused] = useState<string | null>(null);
  const [, bump] = useState(0);

  if (!edit) {
    return (
      <Section title="Configure">
        <Muted>{d.connected ? 'The configuration is read in the handshake: wait for READY.' : 'Connect a device to edit its configuration.'}</Muted>
      </Section>
    );
  }

  /** An edit: a refused one says why and changes nothing. */
  const change = (what: string, run: () => string[] | void): void => {
    try {
      setNotes(run() ?? []);
      setRefused(null);
    } catch (e) {
      setNotes([]);
      setRefused(`${what}: ${errorText(e)}`);
      d.say(LogLevel.WARNING, `${what}: ${errorText(e)}`);
    }
    bump((n) => n + 1);
  };

  const changed = changedBytes(d.deviceConfiguration, edit.bytes);
  const writeBlocked = d.f.busy ? `${d.f.busy} is under way` : !d.ready ? `the device is ${d.f.state}: Write needs it READY` : changed === 0 ? 'no changes to write' : null;
  const problems = edit.problems;

  return (
    <View>
      <Section title={`Configure: ${d.target.name}`} right={<Pill text={changed ? `${changed} bytes changed` : 'no changes'} tone={changed ? 'warn' : ''} />}>
        <Buttons why={[writeBlocked]}>
          <Button title="Write" onPress={() => void d.writeConfiguration(edit, askAboutSpeech).then(() => bump((n) => n + 1))} blocked={writeBlocked} />
          <Button
            title="Revert"
            kind="plain"
            onPress={() => {
              take();
              setNotes([]);
              setRefused(null);
              d.say(LogLevel.INFO, 'the configuration taken afresh from the sensor');
            }}
          />
        </Buttons>
        {d.f.configurationResult ? <Muted>Last write: {d.f.configurationResult}</Muted> : null}
        {d.f.firmwareChecks !== null ? <Muted>The firmware's checks changed {d.f.firmwareChecks} byte(s) of the edit.</Muted> : null}
        {refused ? <Text style={{ color: t.err }}>{refused}</Text> : null}
        {notes.length ? <Text style={{ color: t.warn }}>Also changed: {notes.join('; ')}</Text> : null}
        {problems.length ? <Text style={{ color: t.warn }}>As it stands: {problems.join('; ')}</Text> : null}
        {d.overUsb ? <Muted>Over USB the ExG registers go as configuration bytes; the changed 128-byte chunks are written and read back.</Muted> : null}
      </Section>
      <Section title="Sensors">
        {edit.sensors.map((key) => (
          <Toggle key={key} label={sensorName(key)} value={edit.sensorEnabled(key)} onChange={(on) => change(sensorName(key), () => edit.setSensorEnabled(key, on))} />
        ))}
      </Section>
      <Section title="Settings">
        {edit.settings.map((st) => (
          <SettingRow key={st.key} setting={st} edit={edit} onChange={change} />
        ))}
      </Section>
    </View>
  );
}

function SettingRow(props: { setting: Setting; edit: Configuration; onChange: (what: string, run: () => void) => void }) {
  const t = useTheme();
  const { setting: st, edit } = props;
  const label = plainLabel(st.label);
  const ro = st.readOnly !== null;
  const shown = st.isText ? edit.getText(st.key) : String(edit.get(st.key));
  const [text, setText] = useState(shown);
  useEffect(() => setText(shown), [shown]);
  return (
    <View style={styles.setting}>
      <Text style={[styles.settingLabel, { color: t.muted }]}>{label}</Text>
      {st.options.length ? (
        <Choice
          label={label}
          value={edit.get(st.key)}
          options={st.options.map((o) => ({ value: o.value, label: o.label }))}
          onChange={(value) => props.onChange(label, () => edit.set(st.key, value))}
          disabled={ro}
        />
      ) : (
        <Field
          value={text}
          numeric={!st.isText}
          disabled={ro}
          onChange={setText}
          onDone={(value) => {
            if (value === shown) return;
            props.onChange(label, () => (st.isText ? edit.setText(st.key, value) : edit.set(st.key, Number(value))));
          }}
        />
      )}
      {st.readOnly ? <Muted>{st.readOnly}</Muted> : null}
    </View>
  );
}

const styles = StyleSheet.create({
  setting: { marginBottom: 10 },
  settingLabel: { fontSize: 12, marginBottom: 3 },
});
