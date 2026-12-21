/**
 * The configuration editor (bindings/CAPTURE.md): the device's configuration edited as the Java
 * driver edits it, through the library's `Configuration`, taken from what the handshake read and
 * taken afresh after every configuration write, after Read from device and on Revert. Nothing reaches the device until Write,
 * which over Bluetooth makes the firmware's own checks on the edit first, and asks before an Audio
 * Recording that keeps raw audio. On a board with ExG the ExG card stands for its sensors and
 * settings ("The ExG card"); what the library holds, sensors and settings, is shown with why. The
 * configuration image is the edit's bytes: saved to a .bin, loaded from one in the edit's place
 * (written only by Write), shown as hex, and after a write compared with what read back.
 */

import { useEffect, useRef, useState } from 'react';
import { Alert, Pressable, StyleSheet, Text, TextInput, View } from 'react-native';

import { errorCodes, isErrorWithCode, keepLocalCopy, pick } from '@react-native-documents/picker';

import type { Setting } from '@shimmerresearch/host-core';
import { changedBytes, plainLabel } from '@shimmerresearch/host-core/capture';
import type { Configuration } from '@shimmerresearch/host-core/logandstream';

import { sensorName } from '../configure';
import { errorText, type Device } from '../device';
import {
  exgBankHex,
  exgChoices,
  exgHeldModes,
  exgHolds,
  exgSettings,
  hasExgCard,
  heldSensorRows,
  heldSettings,
  listedSensors,
  listedSettings,
  rateLines,
  setExgBank,
} from '../exgCard';
import { baseName, readBytes } from '../files';
import { LogLevel } from '../log';
import { Button, Buttons, Choice, Field, Muted, Pill, Section, Toggle } from './controls';
import { MONO, useTheme } from './theme';

/** The device's configuration under edit, taken afresh when the device writes one; `replace` puts
 * another in its place (an ExG register bank edited). */
function useEdit(d: Device): [Configuration | null, () => void, (next: Configuration) => void] {
  const ref = useRef<Configuration | null>(null);
  const [, setVersion] = useState(0);
  const take = (): void => {
    ref.current?.close();
    ref.current = d.ready || d.streaming ? d.editConfiguration() : null;
    setVersion((n) => n + 1);
  };
  const replace = (next: Configuration): void => {
    ref.current?.close();
    ref.current = next;
    setVersion((n) => n + 1);
  };
  // Taken again once the device has connected: the probes made as it connects decide its settings.
  const key = `${d.target.id}:${d.f.configurationWrites}:${d.f.configurationReads}:${d.f.hardware !== null}:${d.f.connecting}:${d.f.ended}`;
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(take, [key]);
  useEffect(() => () => ref.current?.close(), []);
  return [ref.current, take, replace];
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

/** Load .bin: a file the user picks, copied to the app's caches and read whole; the device says
 * whether it can be this sensor's image, and the new edit is the view's to take. */
async function pickImage(d: Device): Promise<Configuration | null> {
  try {
    const [file] = await pick({ mode: 'import' });
    const name = file.name ?? 'configuration image';
    const [copy] = await keepLocalCopy({ files: [{ uri: file.uri, fileName: name }], destination: 'cachesDirectory' });
    if (copy.status !== 'success') throw new Error(copy.copyError);
    return d.loadConfigurationImage(name, await readBytes(decodeURIComponent(copy.localUri.replace(/^file:\/\//, ''))));
  } catch (e) {
    if (isErrorWithCode(e) && e.code === errorCodes.OPERATION_CANCELED) return null;
    d.say(LogLevel.ERROR, `the file was not read: ${errorText(e)}`);
    return null;
  }
}

/** Read from device replaces unsaved edits: it asks first, and reads nothing on a no. */
const askToRead = (question: string): Promise<boolean> =>
  new Promise((resolve) => {
    Alert.alert(
      'Read from device',
      question,
      [
        { text: 'Cancel', style: 'cancel', onPress: () => resolve(false) },
        { text: 'Read', onPress: () => resolve(true) },
      ],
      { cancelable: true, onDismiss: () => resolve(false) },
    );
  });

function Editor(props: { device: Device }) {
  const t = useTheme();
  const d = props.device;
  const [edit, take, replace] = useEdit(d);
  const [notes, setNotes] = useState<string[]>([]);
  const [refused, setRefused] = useState<string | null>(null);
  const [, bump] = useState(0);
  const [savedImage, setSavedImage] = useState<string | null>(null);
  const [showImage, setShowImage] = useState(false);

  if (!edit) {
    return (
      <Section title="Configure">
        <Muted>{d.connected ? 'The configuration is read in the handshake: wait for READY.' : 'Connect a device to edit its configuration.'}</Muted>
      </Section>
    );
  }

  /** An edit: a refused one says why and changes nothing. True if it was taken. */
  const change = (what: string, run: () => string[] | void): boolean => {
    let taken = true;
    try {
      setNotes(run() ?? []);
      setRefused(null);
    } catch (e) {
      taken = false;
      setNotes([]);
      setRefused(`${what}: ${errorText(e)}`);
      d.say(LogLevel.WARNING, `${what}: ${errorText(e)}`);
    }
    bump((n) => n + 1);
    return taken;
  };

  const changed = changedBytes(d.deviceConfiguration, edit.bytes);
  const writeBlocked = d.f.busy ? `${d.f.busy} is under way` : !d.ready ? `the device is ${d.f.state}: Write needs it READY` : changed === 0 ? 'no changes to write' : null;
  const readBlocked = d.f.busy ? `${d.f.busy} is under way` : !d.ready ? `the device is ${d.f.state}: Read from device needs it READY` : null;
  const image = d.f.configurationImage;
  const problems = edit.problems;
  const card = hasExgCard(edit);
  const heldRows = heldSensorRows(edit);
  const rates = rateLines(edit);
  const heldSet = heldSettings(edit);

  return (
    <View>
      <Section title={`Configure: ${d.target.name}`} right={<Pill text={changed ? `${changed} bytes changed` : 'no changes'} tone={changed ? 'warn' : ''} />}>
        <Buttons why={[writeBlocked, readBlocked]}>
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
          <Button
            title="Read from device"
            kind="plain"
            blocked={readBlocked}
            onPress={() =>
              void d.readConfiguration(changed, askToRead).then((verdict) => {
                if (!verdict) return;
                setNotes([]);
                setRefused(null);
              })
            }
          />
        </Buttons>
        {image ? <Text style={{ color: image.tone === 'ok' ? t.ok : image.tone === 'err' ? t.err : t.warn }}>{image.text}</Text> : null}
        {d.f.configurationResult ? <Muted>Last write: {d.f.configurationResult}</Muted> : null}
        {d.f.firmwareChecks !== null ? <Muted>The firmware's checks changed {d.f.firmwareChecks} byte(s) of the edit.</Muted> : null}
        {refused ? <Text style={{ color: t.err }}>{refused}</Text> : null}
        {notes.length ? <Text style={{ color: t.warn }}>Also changed: {notes.join('; ')}</Text> : null}
        {problems.length ? <Text style={{ color: t.warn }}>As it stands: {problems.join('; ')}</Text> : null}
        {d.overUsb ? <Muted>Over USB the ExG registers go as configuration bytes; the changed 128-byte chunks are written and read back.</Muted> : null}
      </Section>
      <Section title="The configuration image" right={<Pill text={`${edit.bytes.length} bytes, ${changed ? `${changed} changed` : 'none changed'}`} tone={changed ? 'warn' : ''} />}>
        <Buttons>
          <Button title="Save .bin" kind="plain" onPress={() => void d.saveConfigurationImage(edit).then((path) => setSavedImage(baseName(path)), () => undefined)} />
          <Button
            title="Load .bin"
            kind="plain"
            onPress={() =>
              void pickImage(d).then((next) => {
                if (!next) return;
                replace(next);
                setNotes([]);
                setRefused(null);
              })
            }
          />
          <Button title={showImage ? 'Hide the bytes' : 'Show the bytes'} kind="plain" onPress={() => setShowImage(!showImage)} />
        </Buttons>
        <Muted>The image is the edit as it stands, not what the sensor holds. A loaded file takes the edit's place, and reaches the sensor only by Write.</Muted>
        {savedImage ? <Muted>Saved as {savedImage}, in the app's folder.</Muted> : null}
        {showImage
          ? d.imageRows(edit).map((row) => (
              <Text key={row.address} style={[styles.hex, { color: t.text }]}>
                <Text style={{ color: t.muted }}>{row.address} </Text>
                {row.bytes.map((b) => (
                  <Text
                    key={b.at}
                    style={[b.blank && { color: t.muted }, b.changed && { color: t.warn, fontWeight: '700' }, b.differs && { textDecorationLine: 'underline' }]}>
                    {` ${b.hex}`}
                  </Text>
                ))}
              </Text>
            ))
          : null}
        {showImage ? <Muted>Bold: differs from the sensor's own. Underlined: what the last Read from device found different.</Muted> : null}
      </Section>
      <Section title="Sensors">
        {listedSensors(edit).map((key) => (
          <Toggle key={key} label={sensorName(key)} value={edit.sensorEnabled(key)} onChange={(on) => change(sensorName(key), () => edit.setSensorEnabled(key, on))} />
        ))}
        {heldRows.map((h) => (
          <View key={h.sensor} accessibilityLabel={`${h.name}: ${h.why}`}>
            <Toggle label={h.name} value={false} onChange={() => undefined} disabled />
            <Muted>{h.why}</Muted>
          </View>
        ))}
        {rates.length ? (
          <View style={styles.rates}>
            {rates.map((r) => (
              <Text key={r.sensor} style={[styles.small, { color: r.covers ? t.muted : t.warn }]}>
                {r.text}
              </Text>
            ))}
          </View>
        ) : null}
      </Section>
      {card ? (
        <ExgCard
          edit={edit}
          onChange={change}
          onBank={(chip, text) => change(`ExG chip ${chip + 1}'s registers`, () => setExgBank(edit, chip, text))}
        />
      ) : null}
      <Section title="Settings">
        {listedSettings(edit).map((st) => (
          <SettingRow key={st.key} setting={st} edit={edit} onChange={change} />
        ))}
        {heldSet.map((h) => (
          <View key={h.key} style={styles.setting}>
            <Text style={[styles.settingLabel, { color: t.muted }]}>{h.name}</Text>
            <Muted>Held: {h.why}</Muted>
          </View>
        ))}
      </Section>
    </View>
  );
}

/** The ExG card (bindings/CAPTURE.md, "The ExG card"): Off and the board's modes, what the chips
 * hold, the gain and resolution, and under Advanced the rest of the library's ExG settings and the
 * two chips' register banks as hex. Every value is the edit's, so the card, the sensors and the banks
 * agree. */
function ExgCard(props: {
  edit: Configuration;
  onChange: (what: string, run: () => string[] | void) => boolean;
  onBank: (chip: number, text: string) => boolean;
}) {
  const t = useTheme();
  const { edit } = props;
  const [advanced, setAdvanced] = useState(false);
  const holds = exgHolds(edit);
  const held = exgHeldModes(edit);
  const settings = exgSettings(edit);
  return (
    <Section title="ECG/EMG (ExG)" right={<Pill text={holds.sensor ? 'on' : 'off'} tone={holds.sensor ? 'on' : ''} />}>
      <View accessibilityRole="radiogroup">
        {exgChoices(edit).map((m) => (
          <Pressable
            key={m.key || 'off'}
            accessibilityRole="radio"
            accessibilityLabel={`ExG ${m.label}`}
            accessibilityState={{ checked: m.chosen }}
            onPress={() => {
              if (!m.chosen) props.onChange(`ExG ${m.label}`, () => edit.setExgMode(m.at));
            }}
            style={styles.radio}>
            <Text style={{ color: m.chosen ? t.accent : t.text }}>
              {m.chosen ? '◉' : '○'} {m.label}
            </Text>
          </Pressable>
        ))}
      </View>
      <Muted>
        The chips hold: {holds.label}.{held.map((h) => ` ${h.name}: ${h.why}`).join('')}
      </Muted>
      <View style={styles.exgFront}>
        {settings.front.map((st) => (
          <SettingRow key={st.key} setting={st} edit={edit} onChange={props.onChange} />
        ))}
      </View>
      <Pressable accessibilityRole="button" accessibilityState={{ expanded: advanced }} onPress={() => setAdvanced(!advanced)} style={styles.radio}>
        <Text style={{ color: t.accent }}>{advanced ? '▾' : '▸'} Advanced</Text>
      </Pressable>
      {advanced ? (
        <View>
          {settings.advanced.map((st) => (
            <SettingRow key={st.key} setting={st} edit={edit} onChange={props.onChange} />
          ))}
          {[0, 1].map((chip) => (
            <BankField key={chip} chip={chip} shown={exgBankHex(edit.bytes, chip)} onDone={(text) => props.onBank(chip, text)} />
          ))}
        </View>
      ) : null}
    </Section>
  );
}

/** One chip's 10 register bytes as hex, editable; a refused edit puts back what the edit holds. */
function BankField(props: { chip: number; shown: string; onDone: (text: string) => boolean }) {
  const t = useTheme();
  const [text, setText] = useState(props.shown);
  useEffect(() => setText(props.shown), [props.shown]);
  const done = (value: string): void => {
    if (value.trim() === props.shown) return;
    if (!props.onDone(value)) setText(props.shown);
  };
  const label = `Chip ${props.chip + 1} registers (configuration bytes ${10 + props.chip * 10}-${19 + props.chip * 10})`;
  return (
    <View style={styles.setting}>
      <Text style={[styles.settingLabel, { color: t.muted }]}>{label}</Text>
      <TextInput
        accessibilityLabel={label}
        value={text}
        autoCapitalize="none"
        autoCorrect={false}
        spellCheck={false}
        onChangeText={setText}
        onEndEditing={(e) => done(e.nativeEvent.text)}
        onSubmitEditing={(e) => done(e.nativeEvent.text)}
        style={[styles.bank, { color: t.text, borderColor: t.border, backgroundColor: t.background, fontFamily: MONO }]}
      />
    </View>
  );
}

function SettingRow(props: { setting: Setting; edit: Configuration; onChange: (what: string, run: () => string[] | void) => boolean }) {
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
  small: { fontSize: 12 },
  hex: { fontFamily: MONO, fontSize: 11 },
  rates: { marginTop: 6 },
  radio: { paddingVertical: 5 },
  exgFront: { marginTop: 8 },
  bank: { borderWidth: 1, borderRadius: 6, paddingHorizontal: 8, paddingVertical: 6, fontSize: 14 },
});
