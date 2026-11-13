/**
 * The chosen device (bindings/CAPTURE.md): what it shows beyond its row (its battery and status,
 * whether its firmware has the event markers and records audio, its MAC, Bluetooth module, clock,
 * factory test and clock drift), and its commands, each greyed out with why when it cannot run now.
 */

import { useState } from 'react';
import { Alert, StyleSheet, Text, View } from 'react-native';

import { FACTORY_SUITES, askedText, factoryVerdict, fmtDuration } from '@shimmerresearch/logandstream/capture';

import { clockDifference, localTime } from '../clock';
import type { Device } from '../device';
import { AUDIO_FLAGS, chargerText, formatted, STATUS_FLAGS } from '../figures';
import { DATA_RATE_SECONDS, DRIFT_SECONDS, SAMPLING_RATES } from '../model';
import { Button, Buttons, Choice, Muted, Pill, Row, Section } from './controls';
import { copyText, shareFile } from './share';
import { MONO, useTheme } from './theme';

/** How long each factory suite holds the device, as CAPTURE.md gives it. */
const SUITE_SECONDS = [35, 18, 15, 75];

export function DevicePanel(props: { device: Device }) {
  const t = useTheme();
  const d = props.device;
  const f = d.figures();
  const [rate, setRate] = useState(51.2);
  const [rateSeconds, setRateSeconds] = useState(5);
  const [suite, setSuite] = useState(2);
  const [driftSeconds, setDriftSeconds] = useState(10);

  const notConnected = d.connected ? null : f.ended ? 'not connected' : 'connecting';
  const busy = f.busy ? `${f.busy} is under way` : null;
  const whenReady = notConnected ?? busy ?? (d.ready ? null : `the device is ${f.state}, not READY`);
  const whenReadyOrStreaming = notConnected ?? busy ?? (d.ready || d.streaming ? null : `the device is ${f.state}`);
  const bt = (what: Parameters<Device['usbBlocks']>[0], base: string | null): string | null => d.usbBlocks(what) ?? base;

  const startBlocked = bt('stream', whenReady);
  const stopBlocked = bt('stream', notConnected ?? busy ?? (d.streaming ? null : 'not streaming'));
  const recordBlocked = bt('stream', notConnected ?? (d.streaming || f.recording ? null : 'record while streaming'));
  const v = f.factoryTest ? factoryVerdict(f.factoryTest) : null;
  const drift = f.drift;
  const slope = drift?.slope ?? NaN;

  const confirmFactory = (): void => {
    const name = FACTORY_SUITES[suite];
    Alert.alert(
      `Run the factory test (${name})?`,
      `It holds ${f.name} for about ${SUITE_SECONDS[suite]} s and cannot be stopped; every other command waits. It writes a file to the sensor's SD card.`,
      [
        { text: 'Cancel', style: 'cancel' },
        { text: 'Run', onPress: () => void d.factoryTest(suite) },
      ],
    );
  };

  return (
    <View>
      <Section title={f.name} right={<Pill text={f.busy ? `${f.state}: ${f.busy}` : f.state} tone={f.state === 'STREAMING' ? 'on' : f.state === 'FAILED' ? 'err' : ''} />}>
        <Row label="Hardware / firmware" value={f.hardware} />
        <Row label="Link" value={f.link} />
        <Row label="MAC address" value={f.macAddress} mono />
        <Row label="Bluetooth module" value={f.bluetoothModule ?? (d.connected ? 'not read' : null)} />
        <Row
          label="Battery"
          value={f.batteryDetail ? `${f.batteryDetail.volts.toFixed(2)} V, ${f.batteryDetail.percent < 0 ? 'not a battery' : `${f.batteryDetail.percent.toFixed(0)} %`}, ${chargerText(f.batteryDetail.chargerStatus)}` : null}
        />
        <Row label="Red LED" value={f.status ? (f.status.redLedOn ? 'on' : 'off') : null} tone={f.status?.redLedOn ? 'err' : ''} />
        <Row label="SD logging" value={f.status ? (f.status.sdLogging ? 'logging' : 'not logging') : null} tone={f.status?.sdLogging ? 'on' : ''} />
        {f.status ? (
          <View style={styles.flags}>
            {[...STATUS_FLAGS, ...(d.markers.audio === true ? AUDIO_FLAGS : [])].filter(([k]) => f.status![k] !== null).map(([k, label]) => (
              <Text key={k} style={{ color: f.status![k] ? t.ok : t.muted, fontSize: 12 }}>
                {f.status![k] ? '✓' : '✗'} {label}
              </Text>
            ))}
          </View>
        ) : (
          <Row label="Status" value={d.overUsb ? 'not over USB' : 'not read'} />
        )}
        <Row label="Event markers" value={d.overUsb ? 'not over USB' : askedText(d.markers.eventChannel)} />
        <Row label="Audio recording" value={d.overUsb ? 'not over USB' : askedText(d.markers.audio)} />
        {f.lastError ? <Row label="Last error" value={f.lastError} tone="err" /> : null}
      </Section>

      <Section title="Stream">
        <Buttons why={[startBlocked, recordBlocked]}>
          <Button title="Start" onPress={() => void d.startStreaming()} blocked={startBlocked} />
          <Button title="Stop" onPress={() => void d.stopStreaming()} blocked={stopBlocked} />
          {f.recording ? (
            <Button title="Stop recording" kind="danger" onPress={() => void d.stopRecording()} />
          ) : (
            <Button title="Record to CSV" onPress={() => d.startRecording()} blocked={recordBlocked} />
          )}
          <Button title="Share last recording" kind="plain" onPress={() => d.lastRecording && void shareFile(d.lastRecording)} disabled={!d.lastRecording || !!f.recording} />
        </Buttons>
        <Row label="Recording" value={f.recording ? `${f.recording}, ${f.recordedRows} rows` : d.lastRecording ? `last: ${d.lastRecording.slice(d.lastRecording.lastIndexOf('/') + 1)}, ${f.recordedRows} rows` : 'not recording'} tone={f.recording ? 'on' : ''} />
      </Section>

      <Section title="Commands">
        <Buttons why={[whenReadyOrStreaming, d.usbBlocks('status'), d.usbBlocks('led')]}>
          <Button title="Read battery" onPress={() => void d.readBattery()} blocked={whenReadyOrStreaming} />
          <Button title="Read status" onPress={() => void d.readStatus()} blocked={bt('status', whenReadyOrStreaming)} />
          <Button title="Toggle red LED" onPress={() => void d.toggleLed()} blocked={bt('led', whenReadyOrStreaming)} />
          <Button title="Read Bluetooth module" onPress={() => void d.readBluetoothModule()} blocked={whenReady} />
        </Buttons>
        <Text style={[styles.sub, { color: t.text }]}>Sampling rate</Text>
        <Buttons why={[bt('samplingRate', whenReady)]}>
          <Choice value={rate} options={SAMPLING_RATES.map((hz) => ({ value: hz, label: `${hz} Hz` }))} onChange={setRate} disabled={!!bt('samplingRate', whenReady)} />
          <Button title="Write" onPress={() => void d.setSamplingRate(rate)} blocked={bt('samplingRate', whenReady)} />
        </Buttons>
        <Row label="Configured" value={`${formatted(f.rateHz, 1)} Hz`} />
        {f.configurationResult ? <Row label="Last write" value={f.configurationResult} tone={f.configurationComplete === false ? 'warn' : ''} /> : null}
      </Section>

      <Section title="Clock">
        <Buttons why={[whenReady]}>
          <Button title="Read clock" onPress={() => void d.readClock()} blocked={whenReady} />
          <Button title="Set clock" onPress={() => void d.setClock()} blocked={whenReady} />
        </Buttons>
        <Row label="The sensor's" value={f.clock ? localTime(f.clock.deviceMs) : null} />
        <Row label="This host's" value={f.clock ? localTime(f.clock.hostMs) : null} />
        <Row label="Difference" value={f.clock ? `${clockDifference(f.clock.offsetMs)} (round trip ${f.clock.roundTripMs} ms)` : null} />
        <Text style={[styles.sub, { color: t.text }]}>Clock drift</Text>
        <Buttons why={[f.measuringDrift ? null : whenReady]}>
          <Choice label="Every" value={driftSeconds} options={DRIFT_SECONDS.map((s) => ({ value: s, label: `${s} s` }))} onChange={setDriftSeconds} />
          <Button title={f.measuringDrift ? 'Restart' : 'Start'} onPress={() => d.startDrift(driftSeconds)} blocked={notConnected} />
          <Button title="Stop" onPress={() => d.stopDrift()} disabled={!f.measuringDrift} />
          <Button title="Save CSV" kind="plain" onPress={() => void d.saveDrift().then(shareFile)} disabled={!drift?.samples.length} />
        </Buttons>
        <Row label="Drift" value={Number.isFinite(slope) ? `${(slope * 1e6).toFixed(2)} ppm, ${(slope * 86400).toFixed(3)} s a day` : drift ? '– (3 samples first)' : null} />
        <Row label="Samples" value={drift ? `${drift.current.length} over ${fmtDuration(drift.spanMs)}${drift.fit ? `, fit ${drift.fit + 1}` : ''}${f.measuringDrift ? `, every ${driftSeconds} s` : ', stopped'}` : null} />
      </Section>

      <Section title="Tests">
        <Text style={[styles.sub, { color: t.text }]}>Data-rate test (throughput)</Text>
        <Buttons why={[bt('dataRate', whenReady)]}>
          <Choice value={rateSeconds} options={DATA_RATE_SECONDS.map((s) => ({ value: s, label: `${s} s` }))} onChange={setRateSeconds} />
          <Button title="Run" onPress={() => void d.dataRateTest(rateSeconds)} blocked={bt('dataRate', whenReady)} />
        </Buttons>
        <Row label="Data rate" value={f.dataRate} />
        <Row label="Steady, from 1 s in" value={f.dataRateSteadyKiBs !== null ? `${f.dataRateSteadyKiBs.toFixed(2)} KiB/s` : null} />
        {f.dataRateMessage ? <Muted>{f.dataRateMessage}</Muted> : null}

        <Text style={[styles.sub, { color: t.text }]}>Factory self-test</Text>
        <Buttons why={[whenReady]}>
          <Choice value={suite} options={FACTORY_SUITES.map((s, i) => ({ value: i, label: `${s} (about ${SUITE_SECONDS[i]} s)` }))} onChange={setSuite} />
          <Button title="Run" onPress={confirmFactory} blocked={whenReady} />
        </Buttons>
        {f.busy?.startsWith('the factory test') ? <Muted>Running: the sensor answers nothing else until its report ends.</Muted> : null}
        <Row label="Result" value={v?.text ?? null} tone={v?.tone ?? ''} />
        {f.factoryTest?.report ? (
          <>
            <Report text={f.factoryTest.report} />
            <Buttons>
              <Button title="Copy report" kind="plain" onPress={() => copyText(f.factoryTest!.report)} />
              <Button title="Save report" kind="plain" onPress={() => void d.saveFactoryReport().then(shareFile)} />
            </Buttons>
          </>
        ) : null}
      </Section>

      <Section title="SD logging">
        <Buttons why={[bt('logging', whenReady), d.usbBlocks('sdConfig')]}>
          <Button title="Start logging" onPress={() => void d.startLogging()} blocked={bt('logging', whenReady)} />
          <Button title="Stop logging" onPress={() => void d.stopLogging()} blocked={bt('logging', whenReady)} />
          <Button title="Update the SD configuration file" kind="plain" onPress={() => void d.updateSdLogConfig()} blocked={bt('sdConfig', whenReady)} />
        </Buttons>
        <Muted>The sensor logs only if it can (an SD card in, not docked or on USB): the status read after each says whether it does.</Muted>
      </Section>
    </View>
  );
}

/** The factory test's report, with PASS, FAIL and WARNING picked out. */
function Report(props: { text: string }) {
  const t = useTheme();
  const parts = props.text.split(/(\bPASS\b|\bFAIL\b|\bWARNING\b)/);
  return (
    <Text selectable style={[styles.report, { color: t.text, borderColor: t.border, backgroundColor: t.background }]}>
      {parts.map((p, i) =>
        p === 'PASS' || p === 'FAIL' || p === 'WARNING' ? (
          <Text key={i} style={{ fontWeight: '700', color: p === 'PASS' ? t.ok : p === 'FAIL' ? t.err : t.warn }}>
            {p}
          </Text>
        ) : (
          p
        ),
      )}
    </Text>
  );
}

const styles = StyleSheet.create({
  flags: { flexDirection: 'row', flexWrap: 'wrap', gap: 10, paddingVertical: 4 },
  sub: { fontWeight: '600', marginTop: 8, marginBottom: 4 },
  report: { fontFamily: MONO, fontSize: 11, borderWidth: 1, borderRadius: 6, padding: 8, marginVertical: 6, maxHeight: 320 },
});
