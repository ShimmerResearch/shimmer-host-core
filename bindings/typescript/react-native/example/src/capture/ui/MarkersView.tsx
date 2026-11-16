/**
 * The event markers and audio view (bindings/CAPTURE.md): whether the firmware has the event markers
 * and records audio, as it was asked when it connected; the event markers turned on and off, and
 * listed as they arrive (the newest first, the last 200, with the records the link lost), each edge
 * also drawn on the plot; the list saved as CSV; an event file, a WAV or a fingerprint file opened
 * from this phone and shown, an event file's records in place of the list; and the event channel's
 * and the audio recorder's status read. Their settings are in Configure. Over Bluetooth only, but
 * for opening a file.
 */

import { errorCodes, isErrorWithCode, keepLocalCopy, pick } from '@react-native-documents/picker';
import { StyleSheet, Text, View } from 'react-native';

import { askedText } from '@shimmerresearch/logandstream/capture';

import { errorText, type Device } from '../device';
import { readBytes } from '../files';
import { LogLevel } from '../log';
import { Button, Buttons, Muted, Pill, Row, Section } from './controls';
import { shareFile } from './share';
import { MONO, useTheme } from './theme';

/** Opens a file the user picks in the device's view: copied to the app's caches, then read whole. */
async function openFile(d: Device): Promise<void> {
  try {
    const [file] = await pick({ mode: 'import' });
    const name = file.name ?? 'event file';
    const [copy] = await keepLocalCopy({ files: [{ uri: file.uri, fileName: name }], destination: 'cachesDirectory' });
    if (copy.status !== 'success') throw new Error(copy.copyError);
    d.openMarkersFile(name, await readBytes(decodeURIComponent(copy.localUri.replace(/^file:\/\//, ''))));
  } catch (e) {
    if (isErrorWithCode(e) && e.code === errorCodes.OPERATION_CANCELED) return;
    d.say(LogLevel.ERROR, `the file was not read: ${errorText(e)}`);
  }
}

export function MarkersView(props: { device: Device | null }) {
  const t = useTheme();
  const d = props.device;
  if (!d) {
    return (
      <Section title="Event markers and audio">
        <Muted>Connect a device to see its event markers.</Muted>
      </Section>
    );
  }
  const v = d.markers;
  const whenReady = d.usbBlocks('markers') ?? (d.f.busy ? `${d.f.busy} is under way` : d.ready ? null : `the device is ${d.f.state}, not READY`);
  // The markers and each status only where its probe said yes.
  const events = whenReady ?? v.eventsBlocked;
  const audio = whenReady ?? v.audioBlocked;
  const list = v.markers.list;
  const from = v.markers.file ? ` from the file ${v.markers.file.name}` : '';
  const opened = v.opened;
  const said = (has: boolean | null): string => (d.overUsb ? 'not over USB' : askedText(has));
  return (
    <View>
      <Section
        title={`Event markers and audio: ${d.target.name}`}
        right={<Pill text={v.streaming === null ? '–' : v.streaming ? 'markers on' : 'markers off'} tone={v.streaming ? 'on' : ''} />}>
        <Row label="The firmware has event markers" value={said(v.eventChannel)} />
        <Row label="The firmware records audio" value={said(v.audio)} />
        <Buttons why={[events]}>
          <Button title="Event markers on" onPress={() => void d.setEventStream(true)} blocked={events} />
          <Button title="Event markers off" kind="plain" onPress={() => void d.setEventStream(false)} blocked={events} />
        </Buttons>
        {v.streamResult ? <Muted>{v.streamResult}</Muted> : null}
        <Buttons why={[events, audio]}>
          <Button title="Read event status" kind="plain" onPress={() => void d.readEventStatus()} blocked={events} />
          <Button title="Read audio status" kind="plain" onPress={() => void d.readAudioStatus()} blocked={audio} />
        </Buttons>
        <Row label="Event status" value={v.eventStatus ?? 'not read'} />
        <Row label="Audio status" value={v.audioStatus ?? 'not read'} />
        <Muted>
          A Shimmer3R on LogAndStream v1.01.026 or later records the button's presses and the TTL input's edges, and its microphone, beside the data it logs. Where the firmware has
          them, their settings are in Configure. On, the sensor sends every record on this connection, whatever it is doing, until they are turned off or the link drops.
        </Muted>
      </Section>
      <Section title={`Records${from}`} right={<Pill text={`${v.markers.lost} lost on the link`} tone={v.markers.lost ? 'warn' : ''} />}>
        <Buttons>
          <Button title="Clear" kind="plain" onPress={() => d.clearMarkers()} disabled={list.length === 0 && v.markers.lost === 0} />
          <Button title="Save as CSV" kind="plain" onPress={() => void d.saveMarkersCsv().then(shareFile)} disabled={v.markers.records.length === 0} />
          <Button title="Open a file…" kind="plain" onPress={() => void openFile(d)} />
        </Buttons>
        {list.length ? (
          list.map((m, i) => (
            <View key={list.length - i} style={styles.record}>
              <Text style={[styles.seq, { color: t.muted }]}>{m.seq}</Text>
              <Text style={[styles.time, { color: t.muted }]}>{m.seconds.toFixed(3)} s</Text>
              <Text style={[styles.what, { color: t.text }]}>{m.text}</Text>
            </View>
          ))
        ) : (
          <Muted>Turn the event markers on to list them, the newest first: the sequence number, the time on the sensor's clock, and what it is.</Muted>
        )}
        <Muted>
          While the sensor streams, each press, TTL edge and loss of edges is also drawn on the plot. Save as CSV writes every record since the list was cleared. Open a file… reads an event file, a WAV or a
          fingerprint file copied off the card or downloaded with its session (by its extension: .WAV, .AFP, anything else an event file); an event file's records take the list's place until a live
          record arrives.
        </Muted>
      </Section>
      {opened ? (
        <Section title={`File: ${opened.name}`} right={<Pill text={opened.refusal === null ? opened.kind : 'not read'} tone={opened.refusal === null ? 'on' : 'err'} />}>
          {opened.lines.slice(1).map((line, i) => (
            <Text key={i} style={[styles.line, { color: opened.refusal === null ? t.text : t.muted }]}>
              {line}
            </Text>
          ))}
        </Section>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  record: { flexDirection: 'row', gap: 10, paddingVertical: 2 },
  seq: { fontFamily: MONO, fontSize: 12, minWidth: 36 },
  time: { fontFamily: MONO, fontSize: 12, minWidth: 130 },
  what: { fontSize: 12, flex: 1 },
  line: { fontFamily: MONO, fontSize: 12 },
});
