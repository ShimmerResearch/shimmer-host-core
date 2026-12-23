/**
 * The names view (bindings/CAPTURE.md): the names the device advertises over Bluetooth Classic and
 * BLE and presents over USB, read, edited (each previewed as the device will make it, or why it would
 * not take it), written and read back; the stock names restored; the reboot on disconnect armed.
 */

import { StyleSheet, Text, View } from 'react-native';

import type { Device } from '../device';
import { NAME_FIELDS, type NamesCard } from '../namesCard';
import { Button, Buttons, Field, Muted, Pill, Section } from './controls';
import { useTheme } from './theme';

export function NamesView(props: { device: Device | null; card: NamesCard | null }) {
  const t = useTheme();
  const d = props.device;
  const card = props.card;
  if (!d || !card) {
    return (
      <Section title="Names">
        <Muted>Connect a device to read its names.</Muted>
      </Section>
    );
  }
  const blocked = d.f.busy ? `${d.f.busy} is under way` : d.ready ? null : `the device is ${d.f.state}: the names are read while READY`;
  const writeBlocked = blocked ?? (card.record === null ? 'read the names first' : card.writable ? null : 'each name as typed must be one the device takes');
  const r = card.result;
  return (
    <View>
      <Section title={`Names: ${d.target.name}`} right={<Pill text={card.state} tone={card.record ? (card.record.valid ? 'on' : 'warn') : ''} />}>
        <Buttons why={[writeBlocked, d.usbBlocks('reboot')]}>
          <Button title="Read" onPress={() => void card.read()} blocked={blocked} />
          <Button title="Write" onPress={() => void card.write()} blocked={writeBlocked} />
          <Button title="Restore the stock names" kind="plain" onPress={() => void card.restoreStock()} blocked={blocked} />
          <Button title="Reboot on disconnect" kind="plain" onPress={() => void card.armReboot()} blocked={d.usbBlocks('reboot') ?? blocked} />
        </Buttons>
        {card.writtenBy !== null ? <Muted>Written by: {card.writtenBy}</Muted> : null}
        {r ? (
          <Text style={{ color: r.complete ? t.ok : t.err }}>
            {r.what}: {r.message}
          </Text>
        ) : (
          <Muted>Not written.</Muted>
        )}
        <Muted>The device takes new names only at its next Bluetooth start: arm the reboot on disconnect, or power it off and on.</Muted>
      </Section>
      <Section title="Fields">
        {NAME_FIELDS.map(({ key, label }) => {
          const c = card.check(key);
          const typed = card.typed[key];
          return (
            <View key={key} style={styles.field}>
              <Field label={`${label} (at most ${c.limit || '–'} characters)`} value={typed} maxLength={c.limit || undefined} onChange={(s) => card.type(key, s)} disabled={!d.connected} />
              {typed !== '' && c.problem ? (
                <Text style={[styles.note, { color: t.err }]}>{c.problem}</Text>
              ) : c.preview ? (
                <Text style={[styles.note, { color: t.muted }]}>Shows as: {c.preview}</Text>
              ) : null}
            </View>
          );
        })}
      </Section>
    </View>
  );
}

const styles = StyleSheet.create({
  field: { marginBottom: 6 },
  note: { fontSize: 12, marginTop: -2 },
});
