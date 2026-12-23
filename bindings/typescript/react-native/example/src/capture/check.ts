/**
 * The check bindings/CAPTURE.md asks of every Capture app: every command, through the same model and
 * device the screen drives, against the recorded sensor, failing on any error. Then over USB,
 * against the recorded sensor on USB. The test mode runs it on the native core.
 */

import { FactoryTestOutcome, type HostCore } from '@shimmerresearch/host-core';
import { EVENTS_CSV_COLUMNS, askedText, factoryVerdict } from '@shimmerresearch/host-core/capture';

import conformance from '../conformance.generated.json';
import { clockDifference } from './clock';
import { sensorName } from './configure';
import { NOT_OVER_USB, type Device } from './device';
import { formatted } from './figures';
import { appFolder, baseName, join, readText, sizeOf } from './files';
import { CaptureModel } from './model';
import { NAME_FIELDS } from './namesCard';

export interface CheckStep {
  readonly name: string;
  readonly error: string | null;
}

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(() => r(), ms));

/** Waits until `condition` holds, for up to `ms`; whether it did. */
async function eventually(ms: number, condition: () => boolean): Promise<boolean> {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (condition()) return true;
    await sleep(20);
  }
  return condition();
}

/** shimmer-capture-web's file: names led by HostTime_ms and TIMESTAMP, units by ms and ticks, then
 * `rows` rows of as many values; CRLF. Why not, or null. */
function csvProblem(text: string, rows: number): string | null {
  if (!text.endsWith('\r\n') || rows <= 0) return `${rows} rows, ends ${JSON.stringify(text.slice(-2))}`;
  const lines = text.split('\r\n');
  if (lines.length !== 2 + rows + 1) return `${lines.length - 3} rows written of ${rows}`;
  const names = lines[0]!.split(',');
  const units = lines[1]!.split(',');
  if (names.slice(0, 2).join(',') !== 'HostTime_ms,TIMESTAMP') return `names: ${lines[0]}`;
  if (units.slice(0, 2).join(',') !== 'ms,ticks') return `units: ${lines[1]}`;
  if (units.length !== names.length) return `${names.length} names, ${units.length} units`;
  if (!names.slice(2).every((n) => n.endsWith('_CAL') || n.endsWith('_RAW'))) return `names: ${lines[0]}`;
  const short = lines.slice(2, 2 + rows).findIndex((l) => l.split(',').length !== names.length);
  return short < 0 ? null : `row ${short + 1} has ${lines[2 + short]!.split(',').length} cells`;
}

/** The first file a file records trace reads: the hex of its first call, decoded. */
function firstFile(trace: string): Uint8Array {
  const hex = (trace.split('\n').find((line) => line.startsWith('call\t')) ?? '').trimEnd().split('\t').at(-1) ?? '';
  return Uint8Array.from({ length: hex.length / 2 }, (_, i) => parseInt(hex.slice(2 * i, 2 * i + 2), 16));
}

export async function captureCheck(lib: HostCore): Promise<CheckStep[]> {
  const folder = join(appFolder(), 'check');
  const model = new CaptureModel(lib, { traces: conformance.traces as Record<string, string>, folder: () => folder, platform: 'the check' });
  const results: CheckStep[] = [];
  const count = (prefix: string): number => model.log.filter((e) => e.text.startsWith(prefix)).length;
  const lastSaid = (prefix: string): string | null => [...model.log].reverse().find((e) => e.text.startsWith(prefix))?.text ?? null;
  const step = (name: string, problem: string | null | false): void => {
    results.push({ name, error: problem === false || problem === null ? null : problem });
  };
  const ok = (name: string, condition: boolean, why = 'failed'): void => step(name, condition ? null : why);
  const connect = async (d: Device): Promise<boolean> => eventually(30000, () => d.ready || d.f.ended);

  try {
    // --- Over Bluetooth, the recorded sensor ------------------------------------------------------
    const d = model.connect(model.recorded);
    await connect(d);
    let f = d.figures();
    ok(`connect and handshake: ${f.hardware ?? '-'}`, d.ready && f.link === 'Recorded', `${f.state}, ${f.lastError}`);

    const batteries = count('battery:');
    await d.readBattery();
    ok('read battery', count('battery:') > batteries && Number.isFinite(d.f.battery), `battery ${d.f.battery}`);
    const statuses = count('status:');
    await d.readStatus();
    ok('read status', count('status:') > statuses && d.f.status !== null);

    // Several at once: a second device connects in a row of its own; connecting it again only chooses it.
    const again = model.connect(model.recorded);
    ok('connect a device already connected: only chosen', again === d && model.devices.length === 1, `${model.devices.length} rows`);

    await d.startStreaming();
    ok('start', d.streaming, d.f.state);
    d.startRecording();
    const notifiedBefore = model.notified;
    await sleep(3000);
    const notices = model.notified - notifiedBefore;
    f = d.figures();
    // The screen is redrawn a few times a second, never once a sample: a redraw a sample holds up
    // the samples behind it, and the delay grows the longer it streams.
    ok(`the screen told of changes ${notices} times in 3 s of ${f.samples} samples`, notices <= 35 && notices < f.samples, `${notices} notices`);
    const file = d.f.recording;
    const path = await d.stopRecording();
    const rows = d.f.recordedRows;
    ok(
      `stream 3 s: ${f.samples} samples, ${f.missing} missing, reception ${formatted(f.reception, 2)} %, delay ${formatted(f.delayMs, 0)} ms`,
      f.samples > 20 && f.missing === 0,
      `${f.samples} samples, ${f.missing} missing`,
    );
    const ring = d.ring.recent(5, 400);
    ok(`the plot's ring: ${d.ring.length} samples, ${ring.length} drawn`, ring.length > 20);
    step(`record: ${rows} rows in ${file ?? 'no file'}`, path ? csvProblem(await readText(path), rows) : 'no file');
    await d.stopStreaming();
    ok('stop', d.ready, d.f.state);
    const points = model.reception.get(d) ?? [];
    ok(`the Reception chart: ${points.length} points`, points.length >= 2 && points.some((p) => p.samples > 0));

    // Event markers and audio recording: asked once, as it connected, both yes. Then the view as
    // the recorded sensor holds it, before any other configuration write (it answers every
    // read-back after the first write with these settings in): every press recorded, the TTL input
    // recorded and the audio fingerprint, the firmware's checks made, written and read back; a
    // write that keeps raw audio asked about and declined; the markers on, the inputs' state and a
    // press and its release arriving; both statuses read; the markers off.
    const v = d.markers;
    ok(
      `event markers and audio: the firmware has the event markers ${askedText(v.eventChannel)}, audio recording ${askedText(v.audio)}`,
      v.eventChannel === true && v.audio === true,
    );
    const edits: readonly [string, number][] = [['button_mode', 5], ['ttl_input', 1], ['audio_mode', 1]];
    const ec = d.editConfiguration();
    if (!ec) step('event markers and audio: the three settings', 'no configuration to edit');
    else {
      const questions: string[] = [];
      const noRawAudio = (question: string): boolean => {
        questions.push(question);
        return false;
      };
      let refused: string | null = null;
      try {
        for (const [key, value] of edits) ec.set(key, value);
      } catch (e) {
        refused = e instanceof Error ? e.message : String(e);
      }
      const before = d.f.configurationWrites;
      if (refused === null) await d.writeConfiguration(ec, noRawAudio);
      ec.close();
      f = d.figures();
      let kept = false;
      const back = d.editConfiguration();
      try {
        kept = back !== null && edits.every(([key, value]) => back.get(key) === value);
      } catch {
        // a setting the device does not have: not kept
      }
      ok(
        `event markers and audio: every press recorded, the TTL input recorded and the audio fingerprint written and read back (the firmware's checks changed ${f.firmwareChecks ?? '-'} byte(s)): ${refused ?? f.configurationResult ?? 'no result'}`,
        refused === null && questions.length === 0 && f.firmwareChecks === 0 && f.configurationWrites === before + 1 && f.configurationComplete === true && kept,
      );
      // Raw audio records speech: Write asks first, and a no writes nothing.
      if (back) {
        try {
          back.set('audio_mode', 2);
          await d.writeConfiguration(back, noRawAudio);
        } catch (e) {
          questions.push(`refused: ${e instanceof Error ? e.message : String(e)}`);
        }
        back.close();
        ok(
          `event markers and audio: a write that keeps raw audio asks first, and a no writes nothing: ${d.f.configurationResult ?? 'no result'}`,
          questions.length === 1 && /records speech/.test(questions[0] ?? '') && d.f.configurationWrites === before + 1,
          `${questions.length} question(s), ${d.f.configurationWrites - before} write(s)`,
        );
      }
    }
    d.clearMarkers();
    await d.setEventStream(true);
    await eventually(5000, () => v.markers.list.length >= 3);
    const listed = [...v.markers.list].reverse().map((m) => `${m.seq} ${m.text}`).join(', ');
    ok(
      `event markers on: ${v.streamResult ?? 'no result'}; [${listed}], ${v.markers.lost} lost on the link`,
      v.streaming === true && v.markers.lost === 0 && listed === '0 Initial state, 1 Button pressed, 2 Button released',
    );
    await d.readEventStatus();
    ok(`event status: ${v.eventStatus ?? 'no answer'}`, v.eventStatus !== null);
    await d.readAudioStatus();
    ok(`audio status: ${v.audioStatus ?? 'no answer'}`, v.audioStatus !== null);
    await d.setEventStream(false);
    ok(`event markers off: ${v.streamResult ?? 'no result'}`, v.streaming === false && d.ready);
    ok(`event markers: not streaming, so none drawn on the plot (${v.plot.list.length})`, v.plot.list.length === 0);
    // The list saved as CSV, where a recording is saved; then an event file opened in its place.
    try {
      const saved = await d.saveMarkersCsv();
      const lines = (await readText(saved)).split('\r\n');
      ok(
        `event markers saved as CSV: ${baseName(saved)}, ${lines.length - 2} rows`,
        /^events_live_\d{4}-\d\d-\d\dT\d\d-\d\d-\d\d-\d{3}Z\.csv$/.test(baseName(saved)) &&
          lines[0] === EVENTS_CSV_COLUMNS.join(',') &&
          lines.length === 1 + 3 + 1 &&
          (lines[2] ?? '').startsWith('live,1,1,Button pressed,0,1,0,'),
        lines.join(' | '),
      );
    } catch (e) {
      step('event markers saved as CSV', e instanceof Error ? e.message : String(e));
    }
    const traces = conformance.traces as Record<string, string>;
    const wav = d.openMarkersFile('000.WAV', firstFile(traces['file_records_audio_wav_headers.trace'] ?? ''));
    const afp = d.openMarkersFile('000.AFP', firstFile(traces['file_records_audio_fingerprint_files.trace'] ?? ''));
    ok(
      `a WAV and a fingerprint file opened: ${wav.refusal ?? wav.lines[1]}; ${afp.refusal ?? afp.lines.slice(-2).join(', ')}`,
      wav.refusal === null && afp.refusal === null && afp.lines.slice(-2).join() === 'CHUNK records: 2,LANDMARK records: 3' && v.markers.source === 'live',
    );
    const refused = d.openMarkersFile('not-an-event-file', Uint8Array.from([0, 1, 2, 3, 4, 5, 6, 7]));
    ok(`a file the library refuses: ${refused.refusal ?? 'read'}; the list as it was`, refused.refusal !== null && v.markers.list.length === 3);
    const events = d.openMarkersFile('000', firstFile(traces['file_records_event_files.trace'] ?? ''));
    ok(
      `an event file opened: ${events.refusal ?? `${v.markers.list.length} records in place of the list`}`,
      events.refusal === null && v.markers.source === 'file' && v.markers.list.length === 17,
    );
    d.clearMarkers();

    let writes = d.f.configurationWrites;
    await d.setSamplingRate(d.f.rateHz === 256 ? 51.2 : 256);
    ok(`write the sampling rate: ${d.f.configurationResult ?? 'no result'}`, d.f.configurationWrites > writes);

    const c = d.editConfiguration();
    if (!c) step('the configuration', 'none to edit');
    else {
      ok(`the configuration: ${c.settings.length} settings, ${c.sensors.length} sensors, problems [${c.problems.join('; ')}]`, c.settings.length > 0 && c.sensors.length > 0);
      const off = c.sensors.find((k) => !c.sensorEnabled(k));
      const noted = off ? c.setSensorEnabled(off, true) : [];
      const range = c.settings.find((st) => st.key === 'gyro_range' && st.readOnly === null);
      if (range) {
        const now = c.get(range.key);
        const other = range.options.find((o) => o.value !== now);
        if (other) c.set(range.key, other.value);
      }
      const bytes = c.bytes;
      const changed = bytes.reduce((n, b, i) => n + (b !== d.deviceConfiguration[i] ? 1 : 0), 0);
      writes = d.f.configurationWrites;
      await d.writeConfiguration(c);
      c.close();
      f = d.figures();
      ok(
        `write the configuration (${off ? sensorName(off) : 'no sensor'} on${noted.length ? `, ${noted.join('; ')}` : ''}, the gyro's range; ${changed} bytes): ${f.configurationResult ?? 'no result'}`,
        f.configurationWrites > writes && changed > 0 && f.configurationComplete === true && d.ready,
      );
    }

    const calibrations = d.calibrations;
    ok(`the calibrations: ${calibrations.length}, ${calibrations.filter((x) => x.own).length} the device's own`, calibrations.length > 0);
    const cal = calibrations.find((x) => x.sensor === 'gyro') ?? calibrations[0];
    if (cal) {
      const v = cal.inForce;
      writes = d.f.configurationWrites;
      await d.writeCalibration(cal.sensorId, cal.range, { offset: [v.offset[0] + 1, v.offset[1], v.offset[2]], sensitivity: v.sensitivity, alignment: v.alignment });
      f = d.figures();
      ok(`write the calibration (${sensorName(cal.sensor)}, ${cal.rangeLabel}): ${f.configurationResult ?? 'no result'}`, f.configurationWrites > writes && f.configurationComplete === true);
    }

    for (const [what, run, said] of [
      ['start logging', () => d.startLogging(), 'SD logging start'],
      ['stop logging', () => d.stopLogging(), 'SD logging stop'],
      ["update the SD card's configuration file", () => d.updateSdLogConfig(), 'SD configuration file update'],
    ] as const) {
      const before = count(said);
      await run();
      ok(`${what}: ${lastSaid(said) ?? 'no answer'}`, count(said) > before && (lastSaid(said)?.includes('acknowledged') ?? false));
    }

    // The names: read; the Acme names written and read back, the reboot armed, the stock restored.
    const names = model.namesCard(d);
    const read = await names.read();
    ok(`names: ${read ?? NAME_FIELDS.map((x) => names.record?.[x.key]).join(', ')}`, read === null, read ?? '');
    ok(`names: written by ${names.writtenBy ?? 'no platform'}`, names.writtenBy === 'Shimmer3R');
    if (read === null) {
      names.typed = { btClassic: 'Acme', ble: 'AcmeBLE', usbProduct: 'Acme', usbManufacturer: 'Acme Health Ltd.' };
      const previews = NAME_FIELDS.map((x) => names.check(x.key).preview).join('|');
      ok(`names: previewed as ${previews}`, previews === 'Acme-2F31-BT|AcmeBLE-2F31-BLE|Acme 2F31|Acme Health Ltd.');
      const written = await names.write();
      ok(`names: written and read back${written ? `: ${written}` : ''}`, written === null && names.record?.btClassic === 'Acme');
      const armed = await names.armReboot();
      ok(`names: the reboot on disconnect armed${armed ? `: ${armed}` : ''}`, armed === null);
      const restored = await names.restoreStock();
      ok(`names: the stock names restored${restored ? `: ${restored}` : ''}`, restored === null && names.stock);
    }

    // The SD card: down to a session, its two files downloaded and verified, then deleted with the
    // folders they leave.
    const card = model.sdCard(d);
    const opened = await card.open();
    ok(`SD card: ${opened ?? `${card.free?.[0]} KiB free, ${card.entries.length} entries at its root`}`, opened === null, opened ?? '');
    if (opened === null) {
      const trial = 'data/DefaultTrial_1790927000';
      const sessionFolder = `${trial}/Shimmer_2F31-000`;
      let problem: string | null = null;
      for (const p of ['data', trial, sessionFolder]) problem ??= await card.openFolder(p);
      const listed = card.entries.map((e) => e.name);
      ok(`SD card: down to the session, ${listed.join(', ')}`, problem === null && listed.join(',') === '000,001', problem ?? listed.join(','));
      card.consensys = true;
      for (const n of listed) card.toggle(`${sessionFolder}/${n}`);
      const downloaded = await card.download();
      const run = card.run;
      const sizes = await Promise.all(listed.map((n) => sizeOf(join(folder, 'SD card', run?.stamp ?? '-', 'e747aa7d2f31', sessionFolder, n))));
      ok(
        `SD card: downloaded under <stamp>/<MAC>/, ${run?.verified.length ?? 0} verified${downloaded ? `: ${downloaded}` : ''}`,
        downloaded === null && run?.verified.length === 2 && sizes.join(',') === '3000,2500',
        `${downloaded}; sizes ${sizes.join(',')}`,
      );
      // With the backup layout on, the session's two event files stay on the card; it has no audio.
      ok(`SD card: ${run?.left ?? 'no'} file(s) written beside them left on the card`, run?.files.length === 2 && run.left === 2, `${run?.files.length} files, ${run?.left} left`);
      const deleted = await card.deleteVerified();
      const left = card.entries.map((e) => e.name);
      ok(
        `SD card: the verified deleted, and their folders${deleted ? `: ${deleted}` : ''}`,
        deleted === null && card.at === 'data' && left.length === 18 && !left.includes('DefaultTrial_1790927000'),
        `${deleted}; at ${card.at}, ${left.length} left`,
      );

      // Without the backup layout: Trial_00's session, each data file downloaded with its event
      // file, WAV and fingerprint file, each verified at its path on the card; then the eight
      // deleted in that order, and their folders under data/, events/ and audio/.
      card.consensys = false;
      const second = 'data/Trial_00/Shimmer_2F31-000';
      let down: string | null = null;
      for (const p of ['data/Trial_00', second]) down ??= await card.openFolder(p);
      const files = card.entries.map((e) => e.name);
      ok(`SD card, the layout off: down to ${second}, ${files.join(', ')}`, down === null && files.join(',') === '000,001', down ?? files.join(','));
      for (const n of files) card.toggle(`${second}/${n}`);
      const got = await card.download();
      const run2 = card.run;
      const beside = (n: string): string[] => [`${second}/${n}`, `events/Trial_00/Shimmer_2F31-000/${n}`, `audio/Trial_00/Shimmer_2F31-000/${n}.WAV`, `audio/Trial_00/Shimmer_2F31-000/${n}.AFP`];
      const order = [...beside('000'), ...beside('001')];
      const sizes2 = await Promise.all(order.map((p) => sizeOf(join(folder, 'SD card', p))));
      ok(
        `SD card, the layout off: each data file with its event file, WAV and fingerprint file, ${run2?.verified.length ?? 0} of ${run2?.files.length ?? 0} verified at their paths on the card${got ? `: ${got}` : ''}`,
        got === null &&
          run2?.files.map((f) => f.path).join() === order.join() &&
          run2.verified.join() === order.join() &&
          sizes2.join(',') === '3000,336,712,556,2500,336,812,556',
        `${got}; ${run2?.files.map((f) => f.path).join(', ')}; sizes ${sizes2.join(',')}`,
      );
      const deletes = count('SD delete of');
      const gone = await card.deleteVerified();
      const said = model.log.filter((e) => e.text.startsWith('SD delete of')).slice(deletes).map((e) => e.text.replace(/^SD delete of (\S+): deleted$/, '$1'));
      const folders = [second, 'events/Trial_00/Shimmer_2F31-000', 'audio/Trial_00/Shimmer_2F31-000', 'data/Trial_00'];
      const after = card.entries.map((e) => e.name);
      ok(
        `SD card, the layout off: the eight deleted in that order, then their folders under data/, events/ and audio/${gone ? `: ${gone}` : ''}`,
        gone === null && said.join() === [...order, ...folders].join() && card.at === 'data' && after.length === 17 && !after.includes('Trial_00'),
        `${gone}; ${said.join(', ')}; at ${card.at}, ${after.length} left`,
      );
      card.consensys = true;
    }

    await d.dataRateTest(5);
    f = d.figures();
    ok(`data-rate test, 5 s: ${f.dataRateMessage ?? f.lastError ?? 'no result'}`, f.dataRateMessage !== null && d.ready);

    await d.factoryTest(2);
    f = d.figures();
    ok(`factory test: ${f.factoryTest ? factoryVerdict(f.factoryTest).text : 'no result'}`, f.factoryTest?.outcome === FactoryTestOutcome.COMPLETE && d.ready);
    try {
      const saved = await d.saveFactoryReport();
      ok(`save the report: ${saved.slice(saved.lastIndexOf('/') + 1)}`, (await readText(saved)).includes('TEST END'));
    } catch (e) {
      step('save the report', e instanceof Error ? e.message : String(e));
    }

    await d.readBluetoothModule();
    ok(`Bluetooth module: ${d.f.bluetoothModule ?? 'no answer'}`, /^IF820 v\d/.test(d.f.bluetoothModule ?? ''));
    ok(`MAC address: ${d.f.macAddress ?? 'none'}`, /^[0-9A-F]{12}$/i.test(d.f.macAddress ?? ''));
    await d.readClock();
    const clock = d.f.clock;
    ok(`read the clock: ${clock ? clockDifference(clock.offsetMs) : 'no answer'}`, clock !== null);
    await d.setClock();
    ok(`set the clock: ${d.f.clock ? clockDifference(d.f.clock.offsetMs) : 'no answer'}`, d.f.clock !== null && d.f.clock !== clock);
    const toggles = count('the red LED is');
    await d.toggleLed();
    await d.toggleLed();
    ok('toggle the red LED twice', count('the red LED is') >= toggles + 2);

    d.startDrift(0.5);
    const measured = await eventually(10000, () => (d.f.drift?.samples.length ?? 0) >= 3);
    d.stopDrift();
    await eventually(5000, () => d.ready && d.f.busy === null);
    ok(`clock drift: ${d.f.drift?.samples.length ?? 0} samples, slope ${d.f.drift?.slope}`, measured && Number.isFinite(d.f.drift?.slope ?? NaN));
    try {
      const saved = await d.saveDrift();
      const lines = (await readText(saved)).trim().split('\n');
      ok(`save the clock drift: ${saved.slice(saved.lastIndexOf('/') + 1)}`, lines.length === 1 + (d.f.drift?.samples.length ?? -1));
    } catch (e) {
      step('save the clock drift', e instanceof Error ? e.message : String(e));
    }
    ok(`no errors${d.f.errors ? `: ${d.f.errors}, the last ${d.f.lastError}` : ''}`, d.f.errors === 0);

    // The Bluetooth module's update: an image taken and verified; the module restarts, which ends
    // the session. Then connect again.
    const image = Uint8Array.from({ length: 1300 }, (_, i) => (i * 7 + 3) & 0xff);
    const imageLine = d.moduleImageLine('if820.bin', image);
    ok(`the module's image: ${imageLine}`, imageLine === 'if820.bin, 1.3 KB, CRC-32 5d8caf24');
    const blocked = d.moduleUpdateBlocked;
    const r = blocked === null ? await d.updateModule(image) : null;
    const ended = await eventually(5000, () => d.f.ended);
    ok(
      `update the Bluetooth module: ${r?.message ?? blocked ?? 'refused'}, ${r?.chunk ?? 0}-byte writes; the session ended`,
      r !== null && r.complete && r.chunk === 512 && d.f.moduleSent === 1300 && ended,
    );

    const d2 = model.connect(model.recorded);
    await connect(d2);
    ok('connect again, in its row', d2.ready && model.devices.length === 1, `${d2.f.state}, ${model.devices.length} rows`);
    await d2.disconnect();
    ok('disconnect', d2.f.ended);
    const d3 = model.connect(model.recorded);
    await connect(d3);
    ok('connect again', d3.ready, d3.f.state);

    // Reconnecting automatically: the link dropped while it streams, as a sensor going out of range;
    // the same row comes back by itself, and the stream is started again as the library plans.
    await d3.startStreaming();
    const dropped = d3.streaming && model.dropRecorded();
    const banner = d3.f.reconnect;
    const back = await eventually(30000, () => !d3.reconnecting && d3.streaming);
    ok(
      `reconnect automatically: ${lastSaid('reconnected after') ?? banner ?? 'no reconnect'}; streaming again`,
      dropped && banner !== null && back && d3.f.reconnect === null && model.devices.length === 1 && count('restarting the stream') === 1,
      `${d3.f.state}, ${d3.f.lastError}`,
    );
    await eventually(5000, () => d3.f.busy === null);
    await d3.stopStreaming();
    await d3.disconnect();

    // --- Over USB, the recorded sensor on USB -----------------------------------------------------
    const u = model.connect(model.recordedUsb);
    await connect(u);
    f = u.figures();
    ok(`connect over USB: ${f.hardware ?? '-'}`, u.ready && f.macAddress === 'E747AA7D2F31', `${f.state}, MAC ${f.macAddress}, ${f.lastError}`);
    ok(`over USB, the sampling rate from the configuration: ${formatted(f.rateHz, 1)} Hz`, f.rateHz === 51.2);
    const greyed = (['stream', 'status', 'dataRate', 'logging', 'sdCard', 'led', 'calibration', 'reboot', 'markers', 'module'] as const).filter(
      (k) => u.usbBlocks(k) !== NOT_OVER_USB[k],
    );
    ok("over USB, what the dock cannot do is greyed out, saying why", greyed.length === 0 && u.moduleUpdateBlocked === NOT_OVER_USB.module, greyed.join(', '));
    await u.readBattery();
    ok(`over USB, the battery: ${formatted(u.f.batteryDetail?.volts ?? NaN, 2)} V`, u.f.batteryDetail !== null);
    await u.readClock();
    const usbClock = u.f.clock;
    await u.setClock();
    ok('over USB, the clock read and set', usbClock !== null && u.f.clock !== null && u.f.clock !== usbClock);
    await u.readBluetoothModule();
    ok(`over USB, the Bluetooth module: ${u.f.bluetoothModule ?? 'no answer'}`, u.f.bluetoothModule === 'IF820 v1.4.18.18');
    const uc = u.editConfiguration();
    if (!uc) step('over USB, the configuration', 'none to edit');
    else {
      if (uc.sensors.includes('pressure') && !uc.sensorEnabled('pressure')) uc.setSensorEnabled('pressure', true);
      if (uc.settings.some((st) => st.key === 'gyro_range')) uc.set('gyro_range', 2);
      writes = u.f.configurationWrites;
      await u.writeConfiguration(uc);
      uc.close();
      ok(`over USB, the configuration written: ${u.f.configurationResult ?? 'no result'}`, u.f.configurationWrites > writes && u.f.configurationComplete === true);
    }
    const un = model.namesCard(u);
    const uread = await un.read();
    ok(`over USB, the names read: ${uread ?? un.record?.btClassic}`, uread === null && un.record?.btClassic === 'Shimmer3R');
    un.typed = { btClassic: 'Acme', ble: 'AcmeBLE', usbProduct: 'Acme', usbManufacturer: 'Acme Health Ltd.' };
    const upreviews = NAME_FIELDS.map((x) => un.check(x.key).preview).join('|');
    ok(`over USB, the names previewed as ${upreviews}`, upreviews === 'Acme-2F31-BT|AcmeBLE-2F31-BLE|Acme 2F31|Acme Health Ltd.');
    const uwritten = await un.write();
    ok(`over USB, the names written and read back${uwritten ? `: ${uwritten}` : ''}`, uwritten === null && un.record?.btClassic === 'Acme');
    const urestored = await un.restoreStock();
    ok(`over USB, the stock names restored${urestored ? `: ${urestored}` : ''}`, urestored === null && un.record?.btClassic === 'Shimmer3R');
    await u.factoryTest(2);
    ok(`over USB, the factory test: ${u.f.factoryTest ? factoryVerdict(u.f.factoryTest).text : 'no result'}`, u.f.factoryTest?.outcome === FactoryTestOutcome.COMPLETE);
    try {
      await u.saveFactoryReport();
      step("over USB, the factory test's report saved", null);
    } catch (e) {
      step("over USB, the factory test's report saved", e instanceof Error ? e.message : String(e));
    }
    u.startDrift(0.5);
    const umeasured = await eventually(10000, () => (u.f.drift?.samples.length ?? 0) >= 3);
    u.stopDrift();
    ok(`over USB, the clock drift: ${u.f.drift?.samples.length ?? 0} samples`, umeasured);
    await eventually(5000, () => u.f.busy === null);

    // Several devices at once: the recorded sensor over Bluetooth beside the one on USB, a row each;
    // Start all streams the one that can, Stop all stops it, Disconnect all closes both.
    const b = model.connect(model.recorded);
    await connect(b);
    ok('two devices at once, a row each', model.devices.length === 2 && b.ready && u.ready && model.chosen === b.target.id, `${model.devices.length} rows`);
    model.startAll();
    const both = await eventually(5000, () => b.streaming && b.figures().samples > 10);
    ok(`start all: the Bluetooth one streams (${b.f.samples} samples), the USB one stays READY`, both && u.ready);
    model.stopAll();
    ok('stop all', await eventually(5000, () => b.ready));
    model.disconnectAll();
    ok('disconnect all', await eventually(5000, () => b.f.ended && u.f.ended));
    model.removeEnded();
    ok('remove ended: no rows left', model.devices.length === 0, `${model.devices.length} rows`);
  } catch (e) {
    step('the check ran to its end', e instanceof Error ? `${e.message}\n${e.stack ?? ''}` : String(e));
  } finally {
    model.dispose();
  }
  return results;
}
