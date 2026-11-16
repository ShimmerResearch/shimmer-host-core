/**
 * The SD card view (bindings/CAPTURE.md): a Shimmer3R's card over Bluetooth, its folders, a
 * download of the files ticked (into the app's `SD card/` folder, under Consensys' backup layout
 * unless turned off; without it, with the event files, WAVs and fingerprint files written beside
 * them, and with it, how many of those it left on the card), progress, abort and resume, and the
 * verified deleted after a confirmation.
 */

import { Alert, Pressable, StyleSheet, Text, View } from 'react-native';

import { fmtBytes, fmtDuration, localMinute, sdChild } from '@shimmerresearch/logandstream/capture';

import type { Device } from '../device';
import type { SdCard } from '../sdCard';
import { Button, Buttons, Muted, Pill, Progress, Section, Toggle } from './controls';
import { MONO, useTheme } from './theme';

export function SdCardView(props: { device: Device | null; card: SdCard | null }) {
  const t = useTheme();
  const d = props.device;
  const card = props.card;
  if (!d || !card) {
    return (
      <Section title="SD card">
        <Muted>Connect a Shimmer3R over Bluetooth to read its SD card.</Muted>
      </Section>
    );
  }
  const working = card.progress !== null;
  const blocked = d.usbBlocks('sdCard') ?? (d.f.busy && !working ? `${d.f.busy} is under way` : !d.ready && !working ? `the device is ${d.f.state}: the card is read while READY` : null);
  const read = card.free !== null;
  const parts = card.at === '/' ? [] : card.at.split('/');
  const p = card.progress;
  const seconds = p ? (performance.now() - p.startedMs) / 1000 : 0;
  const rate = p && seconds > 0 ? (p.done - p.resumedFrom) / seconds : 0;
  const run = card.run;

  const confirmDelete = (): void => {
    if (!run) return;
    Alert.alert(
      'Delete from the sensor’s card?',
      `The ${run.verified.length} verified file(s) are in the app's folder (${run.consensys ? `${run.stamp}/…` : 'as the card lays them out'}). Folders they leave empty inside data/, events/ and audio/ go too.`,
      [
        { text: 'Cancel', style: 'cancel' },
        { text: 'Delete', style: 'destructive', onPress: () => void card.deleteVerified() },
      ],
    );
  };

  return (
    <View>
      <Section title={`SD card: ${d.target.name}`} right={<Pill text={read ? `${fmtBytes(card.free![0]! * 1024)} free of ${fmtBytes(card.free![1]! * 1024)}` : 'not read'} tone={read ? 'on' : ''} />}>
        <Buttons why={[blocked]}>
          <Button title={read ? 'Read the card again' : 'Read the card'} onPress={() => void card.open()} blocked={blocked} />
          <Button title={`Download selected (${card.selected.size})`} onPress={() => void card.download()} blocked={blocked ?? (card.selected.size ? null : 'tick files or folders to download')} />
          <Button title="Abort" kind="danger" onPress={() => card.abort()} disabled={!working} />
          <Button title="Resume" kind="plain" onPress={() => void card.resume()} disabled={!card.resumable || !!blocked} />
          <Button title={`Delete verified (${run?.verified.length ?? 0})`} kind="plain" onPress={confirmDelete} disabled={!run?.verified.length || !!blocked} />
        </Buttons>
        <Toggle label="Consensys backup layout (<stamp>/<MAC>/<path on the card>)" value={card.consensys} onChange={(on) => ((card.consensys = on), d.say(0, `Consensys layout ${on ? 'on' : 'off'}`))} />
        {p ? (
          <>
            <Progress value={p.done} max={p.total} />
            <Muted>
              file {p.index + 1} of {p.count}: {p.path}, {fmtBytes(p.done)} of {fmtBytes(p.total)}
              {rate > 0 ? `, ${(rate / 1024).toFixed(1)} KiB/s, ${fmtDuration(((p.total - p.done) / rate) * 1000)} left` : ''}
            </Muted>
          </>
        ) : run ? (
          <Muted>
            Last download: {run.done.size} of {run.files.length} file(s) done, {run.verified.length} verified and not yet deleted, into the app's folder: SD card/
            {run.consensys ? run.stamp : ''}.
            {run.consensys && run.left !== null ? ` ${run.left} file(s) written beside them left on the card.` : ''}
          </Muted>
        ) : null}
      </Section>
      {read ? (
        <Section title="Files">
          <View style={styles.crumbs}>
            <Crumb title="card" onPress={() => void card.openFolder('/')} />
            {parts.map((name, i) => (
              <Crumb key={i} title={`/ ${name}`} onPress={() => void card.openFolder(parts.slice(0, i + 1).join('/'))} />
            ))}
          </View>
          {card.entries.length === 0 ? <Muted>This folder is empty.</Muted> : null}
          {card.entries.map((e) => {
            const path = sdChild(card.at, e.name);
            const ticked = card.selected.has(path);
            const verified = run?.verified.includes(path);
            return (
              <View key={path} style={[styles.entry, { borderColor: t.border }]}>
                <Pressable
                  accessibilityRole="checkbox"
                  accessibilityState={{ checked: ticked, disabled: e.nameTruncated }}
                  accessibilityLabel={`tick ${e.name}`}
                  disabled={e.nameTruncated}
                  onPress={() => card.toggle(path)}
                  style={[styles.box, { borderColor: t.border, backgroundColor: ticked ? t.accent : 'transparent' }, e.nameTruncated && { opacity: 0.3 }]}>
                  {ticked ? <Text style={{ color: t.onAccent, fontSize: 12 }}>✓</Text> : null}
                </Pressable>
                {e.directory && !e.nameTruncated ? (
                  <Pressable accessibilityRole="button" onPress={() => void card.openFolder(path)} style={styles.name}>
                    <Text style={{ color: t.accent }}>{e.name}/</Text>
                  </Pressable>
                ) : (
                  <Text style={[styles.name, { color: e.nameTruncated ? t.muted : t.text }]}>
                    {e.name}
                    {e.directory ? '/' : ''}
                    {e.nameTruncated ? ' (name cut by the card)' : ''}
                  </Text>
                )}
                <Text style={[styles.meta, { color: t.muted }]}>
                  {[e.directory ? '' : fmtBytes(e.size), e.modifiedMs ? localMinute(e.modifiedMs) : '', verified ? '✓ verified' : ''].filter(Boolean).join('  ')}
                </Text>
              </View>
            );
          })}
        </Section>
      ) : null}
    </View>
  );
}

function Crumb(props: { title: string; onPress: () => void }) {
  const t = useTheme();
  return (
    <Pressable accessibilityRole="button" onPress={props.onPress} style={styles.crumb}>
      <Text style={{ color: t.accent }}>{props.title}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  crumbs: { flexDirection: 'row', flexWrap: 'wrap', gap: 6, marginBottom: 8 },
  crumb: { paddingVertical: 2 },
  entry: { flexDirection: 'row', alignItems: 'center', gap: 10, paddingVertical: 7, borderBottomWidth: StyleSheet.hairlineWidth },
  box: { width: 20, height: 20, borderWidth: 1, borderRadius: 4, alignItems: 'center', justifyContent: 'center' },
  name: { flex: 1 },
  meta: { fontFamily: MONO, fontSize: 11 },
});
