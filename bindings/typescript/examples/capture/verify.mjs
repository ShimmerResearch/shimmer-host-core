// Drives Shimmer Capture (Rust) in a headless Chrome against the recorded sensor (?mock=1), over
// the DevTools protocol: every control the page has, from connect to disconnect, and back.
//
//   node examples/capture/serve.mjs &
//   chrome --headless=new --remote-debugging-port=9333 --user-data-dir=<a new folder> about:blank &
//   node examples/capture/verify.mjs [9333] [http://localhost:8129/?mock=1&sdFolder=private]
//
// Node's own fetch and WebSocket, nothing installed. It prints a line per check and exits 1 if
// one fails; it writes nothing to disk. The hardware run is common/dev/hil.mjs's.

const port = Number(process.argv[2] ?? 9333);
// sdFolder=private: the SD card's downloads go to the browser's own storage, as no folder picker can
// be answered here.
const pageUrl = process.argv[3] ?? "http://localhost:8129/?mock=1&sdFolder=private";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const target = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = () => reject(new Error(`no DevTools on port ${port}`));
});

let nextId = 0;
const pending = new Map();
/** What the page reported going wrong: uncaught exceptions and console errors. */
const problems = [];
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id !== undefined) {
    const p = pending.get(msg.id);
    pending.delete(msg.id);
    if (msg.error) p?.reject(new Error(`${msg.error.message} (${msg.error.code})`));
    else p?.resolve(msg.result);
  } else if (msg.method === "Runtime.exceptionThrown") {
    const d = msg.params.exceptionDetails;
    problems.push(`uncaught: ${d.exception?.description ?? d.text}`);
  } else if (msg.method === "Runtime.consoleAPICalled" && msg.params.type === "error") {
    problems.push(`console.error: ${msg.params.args.map((a) => a.value ?? a.description).join(" ")}`);
  } else if (msg.method === "Log.entryAdded" && msg.params.entry.level === "error") {
    problems.push(`${msg.params.entry.source}: ${msg.params.entry.text} ${msg.params.entry.url ?? ""}`.trim());
  }
};
const send = (method, params = {}) =>
  new Promise((resolve, reject) => {
    const id = ++nextId;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });

/** The value of `expression` in the page, awaited. */
async function evaluate(expression) {
  const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}

/** Waits until `expression` is truthy in the page; its value. */
async function waitFor(expression, ms, what) {
  const until = Date.now() + ms;
  for (;;) {
    const v = await evaluate(expression).catch(() => undefined);
    if (v) return v;
    if (Date.now() > until) {
      const state = await evaluate("globalThis.capture?.state").catch(() => "?");
      throw new Error(`${what}: not within ${ms / 1000} s (the page is ${state})`);
    }
    await sleep(100);
  }
}

/** A slot's button, by its slot and its label ("baseSlot2With" is slot 2's "With SD card"), as a
 * person picks it: by what it says, not by what the page maps it to. */
const SLOT_BUTTON = /^baseSlot(\d+)(With|Without)$/;
function click(id) {
  const slot = id.match(SLOT_BUTTON);
  if (!slot) return clickById(id);
  const label = slot[2] === "With" ? "With SD card" : "Select";
  return evaluate(
    `(() => { const b = [...document.querySelectorAll('#baseSlots [data-slot="${slot[1]}"] button')].find((b) => b.textContent === "${label}"); ` +
      `if (b.disabled) throw new Error("${id} is disabled"); b.click(); })()`,
  );
}
const clickById = (id) => evaluate(`(() => { const b = document.getElementById(${JSON.stringify(id)}); if (b.disabled) throw new Error("${id} is disabled"); b.click(); })()`);
const text = (id) => evaluate(`document.getElementById(${JSON.stringify(id)}).textContent`);
const idle = (state) => `capture.state === "${state}" && !capture.busy`;
function check(ok, detail) {
  if (!ok) throw new Error(detail);
}

const checks = [
  [
    "loads the library",
    async () => {
      await waitFor(`document.getElementById("libPill").textContent.startsWith("shimmer-logandstream ")`, 20000, "the library");
    },
  ],
  [
    "connects to the recorded sensor and runs the handshake",
    async () => {
      await waitFor(`!document.getElementById("btnMock").disabled`, 5000, "Connect (recorded)");
      await click("btnMock");
      await waitFor(idle("READY"), 30000, "READY");
      const [hw, fw, rate, battery] = [await text("idHw"), await text("idFw"), await text("idRate"), await text("idBatt")];
      check(/^Shimmer3R /.test(hw), `hardware: ${hw}`);
      // The recorded sensor's first trace is the event markers and audio view's: v1.01.026.
      check(fw === "LogAndStream v1.01.026", `firmware: ${fw}`);
      check(rate === "51.2 Hz", `sampling rate: ${rate}`);
      check(/ V\b/.test(battery), `battery, from the handshake: ${battery}`);
      // Asked once, as it connected: the firmware has the event markers, and records audio.
      const asked = await evaluate(`capture.markers`);
      check(asked.eventChannel === true && asked.audio === true, `the probes: ${JSON.stringify(asked)}`);
      check((await text("idEvents")) === "yes" && (await text("idAudio")) === "yes", `the Sensor card: ${await text("idEvents")}, ${await text("idAudio")}`);
    },
  ],
  [
    "reads the battery and the status",
    async () => {
      await evaluate(`document.getElementById("idBatt").textContent = ""`);
      await click("btnBattery");
      await waitFor(`/ V\\b/.test(document.getElementById("idBatt").textContent)`, 10000, "the battery");
      await waitFor(idle("READY"), 5000, "READY");
      // The firmware records audio: the status's two audio flags show beside the nine, from the probe on.
      check(/recording audio.*audio fault/.test(await text("idStatus")), `the audio flags: ${await text("idStatus")}`);
      await evaluate(`document.getElementById("idStatus").replaceChildren()`);
      await click("btnStatus");
      await waitFor(`document.querySelectorAll("#idStatus span").length >= 11`, 10000, "the status flags");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "streams, plots and counts",
    async () => {
      await click("btnStreamStart");
      await waitFor(idle("STREAMING"), 10000, "STREAMING");
      await waitFor(`capture.samples > 100`, 10000, "100 samples");
      const canvases = await evaluate(`document.querySelectorAll("#plots canvas").length`);
      check(canvases >= 3, `${canvases} plot panels`);
      const shown = await evaluate(`Number(document.querySelector('#stats [data-stat="samples"] .stat-value')?.textContent)`);
      check(shown > 0, `the statistics show ${shown} samples`);
      const received = await evaluate(`capture.received`);
      check(received > 99, `${received} % of the samples due were received`);
    },
  ],
  [
    "records to CSV as shimmer-capture-web does: names, units, then a row per sample, written as it records",
    async () => {
      // A file picked, as the File System Access API gives one, kept rather than written to disk; and
      // a download kept rather than made, for the other path.
      await evaluate(`(() => {
        globalThis.savedFiles = [];
        globalThis.showSaveFilePicker = async (o) => {
          const f = { name: o.suggestedName, chunks: [], closed: false };
          savedFiles.push(f);
          return { createWritable: async () => ({ write: async (t) => void f.chunks.push(t), close: async () => void (f.closed = true) }) };
        };
        globalThis.savedBlobs = [];
        const create = URL.createObjectURL;
        URL.createObjectURL = (blob) => (savedBlobs.push(blob), create.call(URL, blob));
        HTMLAnchorElement.prototype.click = function () {};
      })()`);
      await click("btnRecStart");
      await waitFor(`capture.recording > 30`, 5000, "30 recorded samples");
      await waitFor(`savedFiles[0]?.chunks.length > 1`, 5000, "rows written as it records");
      await click("btnRecStop");
      const file = await waitFor(`savedFiles[0]?.closed && savedFiles[0]`, 5000, "the file closed");
      check(/^Shimmer3R_2F31_\d{8}_\d{6}\.csv$/.test(file.name), `the file's name: ${file.name}`);
      const csv = file.chunks.join("");
      check(csv.endsWith("\r\n") && !/[^\r]\n/.test(csv), "lines end CRLF");
      const lines = csv.trimEnd().split("\r\n").map((l) => l.split(","));
      const [names, units] = lines;
      check(names[0] === "HostTime_ms" && names[1] === "TIMESTAMP", `the leading columns: ${names.slice(0, 2)}`);
      check(names.includes("Accel_LN_X_CAL") && names.includes("Accel_LN_X_RAW") && names.includes("Timestamp_CAL"), `names: ${names.slice(0, 8).join(",")}…`);
      check(!names.includes("Timestamp_RAW"), "the raw timestamp only as TIMESTAMP");
      check(units[0] === "ms" && units[1] === "ticks" && units.length === names.length, `units: ${units.slice(0, 6).join(",")}…`);
      const rows = lines.slice(2);
      check(rows.length > 30, `${rows.length} rows`);
      check(rows.every((r) => r.length === names.length && r.every((v) => v !== "" && !Number.isNaN(Number(v)))), "a row that is not one number per column");
      check(Math.abs(Number(rows[0][0]) - Date.now()) < 60000, "HostTime_ms is this computer's time");
      // Without the File System Access API: held, then saved when it stops.
      await evaluate(`delete globalThis.showSaveFilePicker`);
      await click("btnRecStart");
      await waitFor(`capture.recording > 5`, 5000, "5 recorded samples");
      await click("btnRecStop");
      const held = await waitFor(`savedBlobs[0]?.text()`, 5000, "the saved file");
      check(held.startsWith("HostTime_ms,TIMESTAMP,") && held.split("\r\n").length > 7, "the file held, then saved");
    },
  ],
  [
    "stops the stream",
    async () => {
      await click("btnStreamStop");
      await waitFor(idle("READY"), 10000, "READY");
    },
  ],
  [
    "event markers and audio: the three settings checked and written, a raw-audio write declined, the markers on and listed, both statuses read, the markers off; the list saved as CSV, and files opened",
    async () => {
      // Before any other configuration write: the recorded sensor answers every read-back after the
      // first write with the view's settings in, and its Write would then find nothing to write.
      const asked = await evaluate(`capture.markers`);
      check(asked.eventChannel === true && asked.audio === true && asked.list.length === 0, `the probes: ${JSON.stringify(asked)}`);
      check((await text("markersHas")) === "yes" && (await text("audioHas")) === "yes", `the view: ${await text("markersHas")}, ${await text("audioHas")}`);
      // The settings the probes brought into the configuration, set as the recording set them.
      const setting = (key) => `document.querySelector('#cfgSettings [data-setting="${key}"]')`;
      const set = (key, value) => evaluate(`(() => { const s = ${setting(key)}; s.value = "${value}"; s.dispatchEvent(new Event("change")); })()`);
      for (const key of ["button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level"]) {
        check(await evaluate(`${setting(key)} !== null`), `${key} is not among the settings`);
      }
      await set("button_mode", 5);
      await set("ttl_input", 1);
      await set("audio_mode", 1);
      check((await evaluate(`capture.configuration.changed`)) === 2, `the edit: ${await text("cfgChanges")}`);
      // A fingerprint keeps no raw audio: Write does not ask. The firmware's checks change nothing.
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), false); })()`);
      await click("btnCfgWrite");
      await waitFor(`/written/.test(document.getElementById("cfgResult").textContent) && !capture.busy`, 25000, "the write's result");
      await waitFor(idle("READY"), 5000, "READY");
      check((await text("cfgResult")) === "written", `the write: ${await text("cfgResult")}`);
      check((await evaluate(`capture.firmwareChecks`)) === 0, `the firmware's checks: ${await text("cfgChecks")}`);
      check((await evaluate(`questions.length`)) === 0, "asked about a mode that keeps no raw audio");
      const kept = await evaluate(`["button_mode", "ttl_input", "audio_mode"].map((k) => document.querySelector('#cfgSettings [data-setting="' + k + '"]').value).join()`);
      check(kept === "5,1,1" && (await evaluate(`capture.configuration.changed`)) === 0, `read back: ${kept}`);
      // Raw audio records speech: Write asks first, and a no writes nothing.
      await set("audio_mode", 2);
      await click("btnCfgWrite");
      await waitFor(`document.getElementById("cfgResult").textContent === "not written" && !capture.busy`, 5000, "the write declined");
      const questions = await evaluate(`questions`);
      check(questions.length === 1 && /raw audio, which records speech/.test(questions[0]), `the question: ${JSON.stringify(questions)}`);
      check((await evaluate(`capture.configuration.changed`)) === 1, "the edit kept, and nothing written");
      await click("btnCfgRevert");
      check((await evaluate(`capture.configuration.changed`)) === 0, "Revert takes it afresh");
      // The markers on: the inputs' state, then the recorded press and its release, the newest first.
      check(asked.streaming === false && (await text("markersPill")) === "off", "the markers are off after connecting");
      await click("btnMarkersOn");
      await waitFor(`capture.markers.list.length === 3 && document.querySelectorAll("#markersList .marker").length === 3`, 10000, "the three records");
      const m = await evaluate(`capture.markers`);
      const listed = m.list.map((r) => `${r.seq} ${r.text}`).join(", ");
      check(listed === "2 Button released, 1 Button pressed, 0 Initial state", `the records: ${listed}`);
      check(m.lost === 0 && (await text("markersLost")) === "0 lost on the link", `lost: ${m.lost}`);
      check(m.streaming === true && /^event stream on: acknowledged/.test(m.streamResult), `the result: ${m.streamResult}`);
      check(Math.abs(m.list[0].seconds - m.list[1].seconds - 0.25) < 0.001, "the release 250 ms after the press, on the sensor's clock");
      const rows = await evaluate(`[...document.querySelectorAll("#markersList .marker")].map((r) => r.textContent)`);
      check(rows.length === 3 && /^2\d+\.\d{3} sButton released$/.test(rows[0]), `the list shown: ${JSON.stringify(rows)}`);
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnEventStatus");
      await waitFor(`capture.markers.eventStatus !== null && !capture.busy`, 5000, "the event status");
      check(/^inputs 0x03, streaming, TTL armed/.test(await text("eventStatus")), `the event status: ${await text("eventStatus")}`);
      await click("btnAudioStatus");
      await waitFor(`capture.markers.audioStatus !== null && !capture.busy`, 5000, "the audio status");
      check(/^mode 1, /.test(await text("audioStatus")), `the audio status: ${await text("audioStatus")}`);
      await click("btnMarkersOff");
      await waitFor(`capture.markers.streaming === false && !capture.busy`, 5000, "the markers off");
      check(/^event stream off: acknowledged/.test(await text("markersResult")), `the result: ${await text("markersResult")}`);
      // The sensor was not streaming: listed, and not drawn on the plot.
      check((await evaluate(`capture.markers.plotted.length`)) === 0, "a record drawn while not streaming");

      // Save as CSV: every record since the list was cleared, the oldest first, saved where a
      // recording is (here a download, kept: the picker went with the recording's check).
      await evaluate(`(() => { globalThis.savedNames = []; savedBlobs.length = 0; HTMLAnchorElement.prototype.click = function () { savedNames.push(this.download); }; })()`);
      const saveCsv = async (n) => {
        await click("btnMarkersCsv");
        const csv = await waitFor(`savedBlobs[${n}]?.text()`, 5000, "the CSV saved");
        return { name: await evaluate(`savedNames[${n}]`), csv };
      };
      const live = await saveCsv(0);
      check(/^events_live_\d{4}-\d\d-\d\dT\d\d-\d\d-\d\d-\d{3}Z\.csv$/.test(live.name), `the CSV's name: ${live.name}`);
      check(live.csv.endsWith("\r\n") && !/[^\r]\n/.test(live.csv), "the CSV's lines end CRLF");
      const liveRows = live.csv.trimEnd().split("\r\n");
      check(liveRows[0] === "source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped", `the CSV's names: ${liveRows[0]}`);
      check(
        liveRows.length === 4 && /^live,0,2,Initial state,/.test(liveRows[1]) && /^live,1,1,Button pressed,0,1,0,0x0\d,\d+,\d+\.\d{3},\d{4}-\d\d-\d\dT[\d:.]+Z,0$/.test(liveRows[2]),
        `the CSV's rows: ${JSON.stringify(liveRows.slice(1))}`,
      );

      // Files opened from this computer, as the library's file-record traces hold them; each read
      // whole by the library and shown.
      await evaluate(`globalThis.firstFile = async (trace) => {
        const call = (await (await fetch("traces/" + trace + ".trace")).text()).split("\\n").find((l) => l.startsWith("call\\t"));
        const hex = call.trimEnd().split("\\t").at(-1);
        return Array.from({ length: hex.length / 2 }, (_, i) => parseInt(hex.slice(2 * i, 2 * i + 2), 16));
      }`);
      const refusal = await evaluate(`capture.openMarkersFile([0, 1, 2, 3, 4, 5, 6, 7], "not-an-event-file")`);
      check(/^not an event file/.test(refusal ?? "") && /not an event file/.test(await text("markersFile")), `a file the library refuses: ${refusal}`);
      check((await evaluate(`capture.markers.list.length`)) === 3, "a file refused leaves the list as it was");
      await evaluate(`(async () => capture.openMarkersFile(await firstFile("file_records_audio_wav_headers"), "000.WAV"))()`);
      let opened = await evaluate(`capture.markers.opened`);
      check(opened.kind === "WAV" && opened.refusal === null && opened.lines.includes("mode: 3") && /^000\.WAVformat_version: 1/.test(await text("markersFile")), `the WAV: ${JSON.stringify(opened)}`);
      await evaluate(`(async () => capture.openMarkersFile(await firstFile("file_records_audio_fingerprint_files"), "000.afp"))()`);
      opened = await evaluate(`capture.markers.opened`);
      check(opened.kind === "fingerprint file" && opened.lines.slice(-2).join() === "CHUNK records: 2,LANDMARK records: 3", `the fingerprint file: ${opened.lines.slice(-2)}`);
      check((await evaluate(`capture.markers.source`)) === "live", "a WAV or a fingerprint file leaves the list as it was");
      await evaluate(`(async () => capture.openMarkersFile(await firstFile("file_records_event_files"), "000"))()`);
      const fromFile = await evaluate(`capture.markers`);
      check(fromFile.source === "file" && fromFile.file === "000" && fromFile.list.length === 17 && fromFile.records === 17, `the event file's records: ${fromFile.list.length}`);
      check(/^17 record\(s\) from the file 000/.test(await text("markersCount")), `the list says it shows a file: ${await text("markersCount")}`);
      const filed = await saveCsv(1);
      const fileRows = filed.csv.trimEnd().split("\r\n");
      check(/^events_file_/.test(filed.name) && fileRows.length === 18 && fileRows[1].startsWith("file,0,1,Button pressed,0,1,0,0x00,58764666458276,"), `the file's CSV: ${filed.name}, ${fileRows[1]}`);
      await click("btnMarkersClear");
      check((await evaluate(`capture.markers.list.length + capture.markers.lost`)) === 0, "Clear empties the list and the count");
      check((await evaluate(`capture.markers.source`)) === "live" && (await evaluate(`document.getElementById("btnMarkersCsv").disabled`)), "Clear leaves nothing to save");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "logs to the SD card: start, stop, and the configuration file",
    async () => {
      await evaluate(`document.getElementById("sdLogPill").textContent = ""`);
      await click("btnSdLogStart");
      await waitFor(`/logging/.test(document.getElementById("sdLogPill").textContent) && !capture.busy`, 10000, "the status after the start");
      await waitFor(idle("READY"), 5000, "READY");
      await evaluate(`document.getElementById("sdLogPill").textContent = ""`);
      await click("btnSdLogStop");
      await waitFor(`/logging/.test(document.getElementById("sdLogPill").textContent) && !capture.busy`, 10000, "the status after the stop");
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnSdConfig");
      await waitFor(`!capture.busy`, 5000, "the configuration file's update");
      check(/SD configuration file update: acknowledged/.test(await text("log")), "the update acknowledged, in the log");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "writes a sampling rate",
    async () => {
      await evaluate(`document.getElementById("selRate").value = "102.4"`);
      await click("btnRate");
      await waitFor(`/Hz/.test(document.getElementById("ratePill").textContent)`, 25000, "the write's result");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "configures: every sensor and setting listed, a change written, and one reverted",
    async () => {
      await waitFor(`capture.configuration !== null`, 5000, "the configuration under edit");
      const sensors = await evaluate(`document.querySelectorAll("#cfgSensors input").length`);
      const settings = await evaluate(`document.querySelectorAll("#cfgSettings [data-setting]").length`);
      check(sensors >= 10 && settings >= 20, `${sensors} sensors, ${settings} settings`);
      check(/Gyroscope/.test(await text("cfgSensors")), "the sensors under their names");
      await evaluate(`document.querySelector('#cfgSensors [data-sensor="pressure"]').click()`);
      await evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="gyro_range"]'); s.value = "2"; s.dispatchEvent(new Event("change")); })()`);
      const edited = await evaluate(`capture.configuration`);
      check(edited.sensors.includes("pressure") && edited.changed > 0, `the edit: ${JSON.stringify(edited)}`);
      check(/bytes changed/.test(await text("cfgChanges")), `the changes shown: ${await text("cfgChanges")}`);
      await click("btnCfgWrite");
      await waitFor(`/written/.test(document.getElementById("cfgResult").textContent) && !capture.busy`, 25000, "the write's result");
      await waitFor(idle("READY"), 5000, "READY");
      // Write makes the firmware's checks on the edit first, and says how many bytes they changed.
      check(typeof (await evaluate(`capture.firmwareChecks`)) === "number", "the firmware's checks made");
      check(/^the firmware's checks changed \d+ byte\(s\)$/.test(await text("cfgChecks")), `the checks shown: ${await text("cfgChecks")}`);
      // The recorded sensor reads back what was recorded: the edit, taken afresh, changes nothing.
      check((await evaluate(`capture.configuration.changed`)) === 0, "the edit taken afresh after the write");
      await evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="gyro_range"]'); s.value = "3"; s.dispatchEvent(new Event("change")); })()`);
      check((await evaluate(`capture.configuration.changed`)) > 0, "a change before Revert");
      await click("btnCfgRevert");
      check((await evaluate(`capture.configuration.changed`)) === 0, "Revert takes it afresh");
    },
  ],
  [
    "calibration: each sensor's at each range, the range in use chosen, one written",
    async () => {
      await waitFor(`capture.calibration !== null`, 5000, "the calibrations");
      check((await evaluate(`capture.calibration.count`)) === 15, "the recorded Shimmer3R's 15 calibrations");
      check(/Gyroscope/.test(await text("selCalSensor")), "the sensors under their names");
      await evaluate(`(() => { const s = document.getElementById("selCalSensor"); s.value = "38"; s.dispatchEvent(new Event("change")); })()`);
      const gyro = await evaluate(`capture.calibration`);
      check(gyro.sensorId === 38 && gyro.range === 1, `the gyro at the range in use: ${JSON.stringify(gyro)}`);
      check(/\(in use\)/.test(await text("selCalRange")), "the range in use marked");
      check(gyro.inputs.offset.length === 3 && gyro.inputs.alignment.length === 9, "three offsets and nine alignments");
      await evaluate(`document.querySelector("#calOffset input").value = "5"`);
      await click("btnCalWrite");
      await waitFor(`/written/.test(document.getElementById("calResult").textContent) && !capture.busy`, 25000, "the write's result");
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnCalDefaults");
      check((await evaluate(`capture.calibration.inputs.sensitivity[0]`)) === 114, "the gyro's default sensitivity at ±250 dps");
    },
  ],
  [
    "SD card: down to a session, its files downloaded and verified (the files written beside them left on the card), then deleted with their folders",
    async () => {
      const trial = "data/DefaultTrial_1790927000";
      const sessionDir = `${trial}/Shimmer_2F31-000`;
      const open = (name) =>
        evaluate(`[...document.querySelectorAll("#sdTree .sd-open")].find((b) => b.textContent === ${JSON.stringify(name + "/")}).click()`);
      await click("btnSdOpen");
      await waitFor(`capture.sd.entries.includes("data") && !capture.busy`, 10000, "the card's root");
      check(/ free of /.test(await text("sdFreePill")), `the free space: ${await text("sdFreePill")}`);
      await open("data");
      await waitFor(`capture.sd.at === "data" && !capture.busy`, 10000, "data listed");
      check((await evaluate(`capture.sd.entries.length`)) === 19, "data's 19 folders, in two pages");
      await open("DefaultTrial_1790927000");
      await waitFor(`capture.sd.at === ${JSON.stringify(trial)} && !capture.busy`, 10000, "the trial listed");
      await open("Shimmer_2F31-000");
      await waitFor(`capture.sd.at === ${JSON.stringify(sessionDir)} && !capture.busy`, 10000, "the session listed");
      check((await evaluate(`capture.sd.entries.join()`)) === "000,001", "the session's two files");
      await evaluate(`document.querySelectorAll("#sdTree input[type=checkbox]").forEach((b) => { b.checked = true; b.dispatchEvent(new Event("change")); })`);
      await click("btnSdDownload");
      await waitFor(`capture.sd.run?.verified.length === 2 && !capture.busy`, 20000, "both files downloaded and verified");
      // With the backup layout on, the session's two event files stay on the card (it has no audio).
      const firstRun = await evaluate(`capture.sd.run`);
      check(firstRun.consensys && firstRun.files.length === 2 && firstRun.left === 2, `the files written beside them: ${JSON.stringify(firstRun)}`);
      check(/2 file\(s\) written beside them left on the card/.test(await text("sdProgressText")), `the view: ${await text("sdProgressText")}`);
      const sizes = await evaluate(`(async () => {
        let dir = await navigator.storage.getDirectory();
        for (const p of [capture.sd.run.stamp, "e747aa7d2f31", ...${JSON.stringify(sessionDir)}.split("/")]) dir = await dir.getDirectoryHandle(p);
        const size = async (name) => (await (await dir.getFileHandle(name)).getFile()).size;
        return [await size("000"), await size("001")];
      })()`);
      check(sizes.join() === "3000,2500", `under <stamp>/<MAC>/ as Consensys imports it: ${sizes}`);
      await evaluate(`globalThis.confirm = () => true`);
      await click("btnSdDelete");
      await waitFor(`capture.sd.at === "data" && !capture.busy`, 10000, "back in data, the session's folders gone");
      const left = await evaluate(`capture.sd.entries`);
      check(left.length === 18 && !left.includes("DefaultTrial_1790927000"), `data after the delete: ${left.length}`);
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "SD card without the backup layout: a session's files downloaded each with its event file, WAV and fingerprint file, all verified, then deleted with their folders under data/, events/ and audio/",
    async () => {
      const sessionDir = "data/Trial_00/Shimmer_2F31-000";
      const open = (name) =>
        evaluate(`[...document.querySelectorAll("#sdTree .sd-open")].find((b) => b.textContent === ${JSON.stringify(name + "/")}).click()`);
      await click("chkSdConsensys");
      check((await evaluate(`document.getElementById("chkSdConsensys").checked`)) === false, "the layout off");
      check((await evaluate(`capture.sd.at`)) === "data", "from data");
      await open("Trial_00");
      await waitFor(`capture.sd.at === "data/Trial_00" && !capture.busy`, 10000, "the trial listed");
      await open("Shimmer_2F31-000");
      await waitFor(`capture.sd.at === ${JSON.stringify(sessionDir)} && !capture.busy`, 10000, "the session listed");
      check((await evaluate(`capture.sd.entries.join()`)) === "000,001", "the session's two files");
      await evaluate(`document.querySelectorAll("#sdTree input[type=checkbox]").forEach((b) => { b.checked = true; b.dispatchEvent(new Event("change")); })`);
      await click("btnSdDownload");
      await waitFor(`capture.sd.run?.done.length === 8 && !capture.busy`, 30000, "the eight files downloaded");
      const run = await evaluate(`capture.sd.run`);
      const beside = (n) => [`${sessionDir}/${n}`, `events/Trial_00/Shimmer_2F31-000/${n}`, `audio/Trial_00/Shimmer_2F31-000/${n}.WAV`, `audio/Trial_00/Shimmer_2F31-000/${n}.AFP`];
      const order = [...beside("000"), ...beside("001")];
      check(run.files.join() === order.join(), `each data file, then its event file, WAV and fingerprint file: ${run.files.join(", ")}`);
      check(run.verified.join() === order.join() && run.left === 0, `verified: ${run.verified.join(", ")}`);
      // Each at its path on the card, in the browser's own storage.
      const sizes = await evaluate(`(async () => {
        const sizes = [];
        for (const path of ${JSON.stringify(order)}) {
          let dir = await navigator.storage.getDirectory();
          const parts = path.split("/");
          for (const p of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(p);
          sizes.push((await (await dir.getFileHandle(parts.at(-1))).getFile()).size);
        }
        return sizes;
      })()`);
      check(sizes.join() === "3000,336,712,556,2500,336,812,556", `at their paths on the card: ${sizes}`);
      await evaluate(`globalThis.confirm = () => true`);
      const logged = await evaluate(`document.getElementById("log").textContent.length`);
      await click("btnSdDelete");
      await waitFor(`capture.sd.at === "data" && capture.sd.run.verified.length === 0 && !capture.busy`, 20000, "back in data, everything deleted");
      await waitFor(`document.getElementById("log").textContent.includes("SD delete of data/Trial_00: deleted")`, 5000, "the log");
      const deletes = await evaluate(`document.getElementById("log").textContent.slice(${logged})`);
      const deleted = [...deletes.matchAll(/SD delete of (\S+): deleted/g)].map((m) => m[1]);
      const folders = [sessionDir, "events/Trial_00/Shimmer_2F31-000", "audio/Trial_00/Shimmer_2F31-000", "data/Trial_00"];
      check(deleted.join() === [...order, ...folders].join(), `the deletes, in order: ${deleted.join(", ")}`);
      const left = await evaluate(`capture.sd.entries`);
      check(left.length === 17 && !left.includes("Trial_00"), `data after the delete: ${left.length}`);
      await click("chkSdConsensys");
      check((await evaluate(`document.getElementById("chkSdConsensys").checked`)) === true, "the layout on again");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "names: read, written as typed (each previewed), the reboot armed, the stock names restored",
    async () => {
      await click("btnNamesRead");
      await waitFor(`capture.names.result?.complete && !capture.busy`, 10000, "the names read");
      const read = await evaluate(`capture.names`);
      check(read.record?.valid && read.typed.btClassic === "Shimmer3R" && read.typed.usbManufacturer === "Shimmer Research Ltd.", `the stock record: ${JSON.stringify(read.record)}`);
      check((await text("namesPill")) === "the stock names", `the pill: ${await text("namesPill")}`);
      const type = (id, value) =>
        evaluate(`(() => { const i = document.getElementById(${JSON.stringify(id)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event("input")); })()`);
      await type("nameBtClassic", "A,B");
      check((await evaluate(`capture.names.problems[0]`)).includes("comma"), "a comma refused as typed");
      check(await evaluate(`document.getElementById("btnNamesWrite").disabled`), "Write held while a name cannot be written");
      await type("nameBtClassic", "Acme");
      await type("nameBle", "AcmeBLE");
      await type("nameUsbProduct", "Acme");
      await type("nameUsbManufacturer", "Acme Health Ltd.");
      const previews = await evaluate(`capture.names.previews.join("|")`);
      check(previews === "Acme-2F31-BT|AcmeBLE-2F31-BLE|Acme 2F31|Acme Health Ltd.", `the previews: ${previews}`);
      await click("btnNamesWrite");
      await waitFor(`capture.names.result?.command === 0x67 && !capture.busy`, 10000, "the write's result");
      const written = await evaluate(`capture.names`);
      check(written.result.complete && written.record.btClassic === "Acme", `written and read back: ${JSON.stringify(written.result)}`);
      check((await text("namesPill")) === "the sensor's own names", `the pill: ${await text("namesPill")}`);
      await click("btnNamesReboot");
      await waitFor(`/reboots on disconnect/.test(document.getElementById("namesResult").textContent) && !capture.busy`, 10000, "the reboot armed");
      await click("btnNamesStock");
      await waitFor(`capture.names.result?.command === 0x67 && capture.names.record?.btClassic === "Shimmer3R" && !capture.busy`, 10000, "the stock names restored");
      check((await text("namesPill")) === "the stock names", `the pill: ${await text("namesPill")}`);
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "runs the data-rate test",
    async () => {
      await click("btnRateTest");
      await waitFor(`/KiB\\/s average.*, \\d+ packets, \\d+ missing/.test(document.getElementById("rateTestPill").textContent)`, 20000, "the test's result");
      const r = await evaluate(`capture.dataRate`);
      // The recording's packets all come in its first second, so its steady rate is 0: worked out is enough.
      check(r.seconds === 5 && typeof r.steadyKibPerS === "number", `the test's figures: ${JSON.stringify(r)}`);
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "runs the factory test: the chips pass, everything fails",
    async () => {
      await evaluate(`document.getElementById("selFactorySuite").value = "2"`);
      await click("btnFactoryTest");
      await waitFor(`document.getElementById("btnStreamStart").disabled && capture.state === "FACTORY_TESTING"`, 5000, "FACTORY_TESTING, the stream held off");
      await waitFor(`/^the chips: PASS$/.test(document.getElementById("factoryPill").textContent)`, 20000, "the chips' verdict");
      const r = await evaluate(`capture.factoryTest`);
      check(r.complete && r.suite === 2 && /TEST END/.test(r.report), `the chips' result: ${JSON.stringify({ ...r, report: r.report.length })}`);
      check(!(await evaluate(`document.getElementById("factoryReport").hidden`)), "the report is shown");
      await waitFor(idle("READY"), 5000, "READY");
      await evaluate(`document.getElementById("selFactorySuite").value = "0"`);
      await click("btnFactoryTest");
      await waitFor(`/^everything: FAIL \\(0x[0-9A-F]+\\)$/.test(document.getElementById("factoryPill").textContent)`, 20000, "everything's verdict");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "the General tab: the clock read and set, the red LED, the Bluetooth module, the MAC",
    async () => {
      await click("btnClockRead");
      await waitFor(`document.getElementById("clockDevice").textContent !== "–"`, 5000, "the sensor's clock");
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnClockSet");
      await waitFor(`/round trip/.test(document.getElementById("clockDiff").textContent) && !capture.busy`, 5000, "the clock set and read back");
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnLed");
      await waitFor(`/^(on|off)$/.test(document.getElementById("ledPill").textContent) && !capture.busy`, 5000, "the red LED's state");
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnBtVersion");
      await waitFor(`capture.bluetoothModule !== null`, 5000, "the Bluetooth module's version");
      const bt = await evaluate(`capture.bluetoothModule`);
      check(/CYW20820/.test(bt), `the module: ${bt}`);
      check((await text("idBt")) === bt, "the Sensor card shows the module");
      const mac = await evaluate(`capture.macAddress`);
      check(/^[0-9A-F]{12}$/.test(mac ?? ""), `the MAC: ${mac}`);
      check((await text("idMac")) === mac, "the Sensor card shows the MAC");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "measures clock drift, and saves it",
    async () => {
      await evaluate(`document.getElementById("selDriftS").value = "1"`);
      await click("btnDriftStart");
      await waitFor(`capture.drift?.samples >= 3`, 10000, "3 samples");
      const d = await evaluate(`capture.drift`);
      // The recorded sensor's clock reads the recorded time each time: it stands still.
      check(d.running && Math.abs(d.slope + 1) < 0.01, `the fit: ${JSON.stringify(d)}`);
      check(/ppm/.test(await text("driftPpm")), `the drift shown: ${await text("driftPpm")}`);
      await click("btnDriftStop");
      await waitFor(`capture.drift.running === false && !capture.busy`, 5000, "stopped");
      await evaluate(`globalThis.savedBlobs = []`);
      await click("btnDriftSave");
      const csv = await waitFor(`savedBlobs[0]?.text()`, 5000, "the saved file");
      const lines = csv.trimEnd().split("\n");
      check(lines[0] === "host_ms,device_ms,round_trip_ms,offset_ms,fit", `the header: ${lines[0]}`);
      check(lines.length - 1 === d.samples || lines.length - 1 > d.samples, `${lines.length - 1} rows`);
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "updates the Bluetooth module with an image; the module restarts, which ends the session; connects again",
    async () => {
      check((await evaluate(`document.getElementById("btnModuleUpdate").title`)) === "pick the module's image first", "Update held before an image is picked");
      await evaluate(`capture.chooseModuleImage(Array.from({ length: 1300 }, (_, i) => (i * 7 + 3) & 255))`);
      await evaluate(`globalThis.confirm = () => true`);
      await click("btnModuleUpdate");
      await waitFor(`capture.module.result !== null && !capture.busy`, 20000, "the update's result");
      const m = await evaluate(`capture.module`);
      check(m.result.complete && m.result.chunk === 512 && m.result.bytes === 1300, `the result: ${JSON.stringify(m.result)}`);
      check(m.pill === "taken: the module restarts", `the pill: ${m.pill}`);
      check((await evaluate(`document.getElementById("moduleProgress").value`)) === 1300, "the progress at the end");
      await waitFor(`capture.state === "DISCONNECTED" && !document.getElementById("btnMock").disabled`, 10000, "the session ended");
      await click("btnMock");
      await waitFor(idle("READY"), 30000, "READY again");
    },
  ],
  [
    "disconnects, and connects again",
    async () => {
      await click("btnDisconnect");
      await waitFor(`capture.state === "DISCONNECTED" && !document.getElementById("btnMock").disabled`, 10000, "DISCONNECTED");
      check((await text("idHw")) === "–", "the sensor card still shows the last sensor");
      await click("btnMock");
      await waitFor(idle("READY"), 30000, "READY again");
      await click("btnDisconnect");
      await waitFor(`capture.state === "DISCONNECTED"`, 10000, "DISCONNECTED");
    },
  ],
  [
    "connects over USB to the recorded sensor: identified, what the dock cannot do greyed out, saying why",
    async () => {
      await click("btnMockUsb");
      await waitFor(idle("READY"), 30000, "READY over USB");
      const [hw, fw, mac, rate] = [await text("idHw"), await text("idFw"), await text("idMac"), await text("idRate")];
      check(hw === "Shimmer3R GSR+ (SR48-8-1)", `hardware: ${hw}`);
      check(fw === "LogAndStream v1.01.016", `firmware: ${fw}`);
      check(mac === "E747AA7D2F31", `the MAC: ${mac}`);
      check(rate === "51.2 Hz", `the sampling rate, from the configuration: ${rate}`);
      for (const id of ["btnStreamStart", "btnStatus", "btnRateTest", "btnSdLogStart", "btnSdOpen", "btnLed", "btnCalWrite", "btnNamesReboot", "btnMarkersOn", "btnEventStatus", "btnAudioStatus", "btnModuleUpdate"]) {
        const why = await evaluate(`(() => { const b = document.getElementById(${JSON.stringify(id)}); return b.disabled ? b.title : ""; })()`);
        check(/not over USB|only over BLE/.test(why), `${id} over USB: ${why || "enabled"}`);
      }
      // The probes are Bluetooth's: over USB neither is asked.
      check((await text("idEvents")) === "not over USB" && (await evaluate(`capture.markers.eventChannel`)) === null, `the event markers over USB: ${await text("idEvents")}`);
    },
  ],
  [
    "over USB: the battery, the clock read and set, the Bluetooth module",
    async () => {
      await evaluate(`document.getElementById("idBatt").textContent = ""`);
      await click("btnBattery");
      await waitFor(`/ V\\b/.test(document.getElementById("idBatt").textContent)`, 5000, "the battery");
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnClockRead");
      await waitFor(`/round trip/.test(document.getElementById("clockDiff").textContent) && !capture.busy`, 5000, "the clock");
      await click("btnClockSet");
      await waitFor(`/round trip/.test(document.getElementById("clockDiff").textContent) && !capture.busy`, 5000, "the clock set and read back");
      await click("btnBtVersion");
      await waitFor(`/CYW20820/.test(document.getElementById("idBt").textContent) && !capture.busy`, 5000, "the Bluetooth module's version");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "over USB: the configuration edited and written, the names read, written and restored",
    async () => {
      await waitFor(`capture.configuration !== null`, 5000, "the configuration under edit");
      await evaluate(`document.querySelector('#cfgSensors [data-sensor="pressure"]').click()`);
      await evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="gyro_range"]'); s.value = "2"; s.dispatchEvent(new Event("change")); })()`);
      await click("btnCfgWrite");
      await waitFor(`/written/.test(document.getElementById("cfgResult").textContent) && !capture.busy`, 10000, "the write's result");
      await click("btnNamesRead");
      await waitFor(`capture.names.result?.complete && !capture.busy`, 5000, "the names read");
      check((await evaluate(`capture.names.record?.btClassic`)) === "Shimmer3R", "the stock record");
      const type = (id, value) =>
        evaluate(`(() => { const i = document.getElementById(${JSON.stringify(id)}); i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event("input")); })()`);
      await type("nameBtClassic", "Acme");
      await type("nameBle", "AcmeBLE");
      await type("nameUsbProduct", "Acme");
      await type("nameUsbManufacturer", "Acme Health Ltd.");
      const previews = await evaluate(`capture.names.previews.join("|")`);
      check(previews === "Acme-2F31-BT|AcmeBLE-2F31-BLE|Acme 2F31|Acme Health Ltd.", `the previews: ${previews}`);
      await click("btnNamesWrite");
      await waitFor(`capture.names.result?.command === 0x67 && !capture.busy`, 5000, "the write's result");
      const written = await evaluate(`capture.names`);
      check(written.result.complete && written.record.btClassic === "Acme", `written and read back: ${JSON.stringify(written.result)}`);
      await click("btnNamesStock");
      await waitFor(`capture.names.record?.btClassic === "Shimmer3R" && !capture.busy`, 5000, "the stock names restored");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "over USB: the factory test's chips pass; then disconnect",
    async () => {
      await evaluate(`document.getElementById("selFactorySuite").value = "2"`);
      await click("btnFactoryTest");
      await waitFor(`/^the chips: PASS$/.test(document.getElementById("factoryPill").textContent)`, 10000, "the chips' verdict");
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnDisconnect");
      await waitFor(`capture.state === "DISCONNECTED" && !document.getElementById("btnMockUsb").disabled`, 10000, "DISCONNECTED");
    },
  ],
  [
    "connects to the recorded base: its version, its slots, none routed",
    async () => {
      await click("btnMockBase");
      await waitFor(`capture.base?.state === "READY" && !capture.base.busy`, 15000, "the base READY");
      const b = await evaluate("capture.base");
      check(b.identity === "Base6, firmware 0.5.0 (identifier 3), 6 slots", `the base: ${b.identity}`);
      check(JSON.stringify(b.occupancy) === "[true,true,false,true,false,false]", `the slots: ${JSON.stringify(b.occupancy)}`);
      check(b.active === null && (await text("baseActive")) === "none", `routed: ${JSON.stringify(b.active)}`);
      const boxes = await evaluate(`document.querySelectorAll("#baseSlots .base-slot").length`);
      check(boxes === 6, `${boxes} slots shown`);
      const empty = await evaluate(`[...document.querySelectorAll('#baseSlots [data-slot="3"] button')].every((b) => b.disabled)`);
      check(empty, "an empty slot cannot be selected");
    },
  ],
  [
    "selects slot 1 without its SD card: once settled, its Shimmer is a docked device",
    async () => {
      await click("baseSlot1Without");
      await waitFor(`capture.base.docked && capture.state === "READY" && !capture.busy && !capture.base.busy`, 15000, "slot 1's Shimmer READY");
      const b = await evaluate("capture.base");
      check(b.active?.slot === 1 && b.active.access === 0, `routed: ${JSON.stringify(b.active)}`);
      check((await text("baseActive")) === "slot 1, without its SD card", `shown routed: ${await text("baseActive")}`);
      check(/^base slot 1/.test(await text("idName")), `the sensor: ${await text("idName")}`);
      check(/^Shimmer3R /.test(await text("idHw")), `its hardware: ${await text("idHw")}`);
      const why = await evaluate(`document.getElementById("btnStreamStart").title`);
      check(/not over USB/.test(why), `streaming over the base: ${why || "enabled"}`);
      await click("btnBattery");
      await waitFor(`/ V\\b/.test(document.getElementById("idBatt").textContent) && !capture.busy`, 5000, "its battery");
    },
  ],
  [
    "changing slot ends the docked device first, then selects slot 2 with its SD card",
    async () => {
      await click("baseSlot2With");
      await waitFor(`capture.base.docked && capture.state === "READY" && !capture.busy && !capture.base.busy`, 20000, "slot 2's Shimmer READY");
      const b = await evaluate("capture.base");
      const steps = b.steps.join(" | ");
      check(
        steps === "select 1 without its SD card | docked device ended | select 2 with its SD card",
        `the steps: ${steps}`,
      );
      check(b.active?.slot === 2 && b.active.access === 1, `routed: ${JSON.stringify(b.active)}`);
      check(/^base slot 2/.test(await text("idName")), `the sensor: ${await text("idName")}`);
    },
  ],
  [
    "releases every slot: the docked device ends, none routed; then the base disconnects",
    async () => {
      await click("btnBaseRelease");
      await waitFor(`capture.base.active === null && !capture.base.busy`, 15000, "no slot routed");
      const b = await evaluate("capture.base");
      check(!b.docked && (await evaluate("capture.state")) === "DISCONNECTED", `the docked device: ${b.docked}`);
      check(b.steps.slice(-2).join(" | ") === "docked device ended | release all", `the steps: ${b.steps.join(" | ")}`);
      await click("btnBaseDisconnect");
      await waitFor(`capture.base === null && !document.getElementById("btnMockBase").disabled`, 5000, "the base disconnected");
    },
  ],
  [
    "nothing went wrong on the page",
    async () => check(problems.length === 0, problems.join("\n  ")),
  ],
];

let failed = 0;
try {
  await send("Runtime.enable");
  await send("Log.enable");
  await send("Page.enable");
  await send("Page.navigate", { url: pageUrl });
  for (const [name, run] of checks) {
    try {
      await run();
      console.log(`ok - ${name}`);
    } catch (e) {
      failed++;
      console.log(`not ok - ${name}: ${e instanceof Error ? e.message : e}`);
      break; // each check starts where the last one left the page
    }
  }
} finally {
  // Closed before the process ends, not by process.exit(): on Windows that trips libuv over the
  // socket still closing.
  const closed = new Promise((resolve) => (ws.onclose = resolve));
  ws.close();
  await closed;
  await fetch(`http://127.0.0.1:${port}/json/close/${target.id}`).catch(() => {});
}
console.log(failed ? `${failed} check failed` : `all ${checks.length} checks passed`);
process.exitCode = failed ? 1 : 0;
