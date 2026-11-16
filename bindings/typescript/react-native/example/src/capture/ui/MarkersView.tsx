/**
 * The event markers and audio view (bindings/CAPTURE.md): whether the firmware has the event markers
 * and records audio, as it was asked when it connected; the event markers turned on and off, and
 * listed as they arrive (the newest first, the last 200, with the records the link lost); and the
 * event channel's and the audio recorder's status read. Their settings are in Configure. Over
 * Bluetooth only.
 */

import { StyleSheet, Text, View } from 'react-native';

import { askedText } from '@shimmerresearch/logandstream/capture';

import type { Device } from '../device';
import { Button, Buttons, Muted, Pill, Row, Section } from './controls';
import { MONO, useTheme } from './theme';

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
      <Section title="Records" right={<Pill text={`${v.markers.lost} lost on the link`} tone={v.markers.lost ? 'warn' : ''} />}>
        <Buttons>
          <Button title="Clear" kind="plain" onPress={() => d.clearMarkers()} disabled={list.length === 0 && v.markers.lost === 0} />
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
      </Section>
    </View>
  );
}

const styles = StyleSheet.create({
  record: { flexDirection: 'row', gap: 10, paddingVertical: 2 },
  seq: { fontFamily: MONO, fontSize: 12, minWidth: 36 },
  time: { fontFamily: MONO, fontSize: 12, minWidth: 130 },
  what: { fontSize: 12, flex: 1 },
});
