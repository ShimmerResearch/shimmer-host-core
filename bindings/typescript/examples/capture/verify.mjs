// Drives Shimmer Capture (Rust) in a headless Chrome against the recorded sensor (?mock=1), over
// the DevTools protocol: every control the page has, from connect to disconnect, and back.
//
//   node examples/capture/serve.mjs &
//   chrome --headless=new --remote-debugging-port=9333 --user-data-dir=<a new folder> about:blank &
//   node examples/capture/verify.mjs [9333] [http://localhost:8129/?mock=1&sdFolder=private&factory=1&stopLimitMs=3000&reconnectMs=50]
//
// Node's own fetch and WebSocket, nothing installed. It prints a line per check and exits 1 if
// one fails; it writes nothing to disk. The hardware run is common/dev/hil.mjs's.

const port = Number(process.argv[2] ?? 9333);
// factory=1: the SR number card is shown. stopLimitMs: how long a stop's wait for the sensor to say it
// has stopped sensing may last, for the recorded sensor.
// sdFolder=private: the SD card's downloads go to the browser's own storage, as no folder picker can
// be answered here.
const pageUrl = process.argv[3] ?? "http://localhost:8129/?mock=1&sdFolder=private&factory=1&stopLimitMs=3000&reconnectMs=50";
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
const clickById = (id) => evaluate(`(() => { const b = document.getElementById(${JSON.stringify(id)}); if (b.disabled) throw new Error("${id} is disabled: " + JSON.stringify({busy: capture.busy, state: capture.state, held: capture.held, title: b.title, ev: capture.markers.eventChannel, r: (() => { try { capture.setStatusForTest({}); return "ok:" + b.disabled } catch (e) { return String(e.stack) } })()})); b.click(); })()`);
const text = (id) => evaluate(`document.getElementById(${JSON.stringify(id)}).textContent`);
const idle = (state) => `capture.state === "${state}" && !capture.busy`;
function check(ok, detail) {
  if (!ok) throw new Error(detail);
}

const checks = [
  [
    "loads the library",
    async () => {
      await waitFor(`document.getElementById("libPill").textContent.startsWith("shimmer-host-core ")`, 20000, "the library");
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
      // The module's version is read with the rest of the identity, with no button pressed.
      check(/^IF820 v\d/.test(await text("idBt")) && /Bluetooth module: IF820 v[\d.]+ \(CYW20820 /.test(await text("log")), `the module's label, read on connect: ${await text("idBt")}`);
      // The connection strip mirrors the link pill, the name and the battery.
      await waitFor(`capture.held.strip.link === "ready" && capture.held.strip.battery !== ""`, 5000, "the strip");
      const strip = await evaluate(`capture.held.strip`);
      check(strip.link === (await text("statePill")) && strip.name === (await text("idName")) && strip.battery === (await text("idBatt")), `the strip: ${JSON.stringify(strip)}`);
      check((await evaluate(`document.getElementById("stripLink").className`)) === (await evaluate(`document.getElementById("statePill").className`)), "the strip's pill has the link pill's colour");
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
    "the raw byte log: off at first (the handshake left no bytes), then every chunk as TX and RX hex, picked out by the TX / RX filter; streaming frames counted until asked for",
    async () => {
      // One line to a row: the log's text alone runs its lines together.
      const logText = () => evaluate(`[...document.querySelectorAll("#log .log-line")].map((l) => l.textContent).join("\\n")`);
      check(!/ (TX|RX) [0-9a-f]{2}( |$)/m.test(await logText()), "bytes in the log with the tap off");
      await click("chkRawBytes");
      check(await evaluate(`!document.getElementById("chkRawData").disabled`), "include data packets stays off until the log is on");
      await click("btnBattery");
      await waitFor(`/(^| )TX [0-9a-f]{2}/m.test(document.getElementById("log").textContent) && /(^| )RX [0-9a-f]{2}/m.test(document.getElementById("log").textContent)`, 10000, "TX and RX lines");
      await waitFor(idle("READY"), 5000, "READY");
      const t = await logText();
      check(/(^| )TX [0-9a-f]{2}( [0-9a-f]{2})*$/m.test(t) && /(^| )RX [0-9a-f]{2}( [0-9a-f]{2})*$/m.test(t), `a write and a read, as hex: ${t.slice(-300)}`);
      // The log's TX / RX filter shows these lines alone.
      await evaluate(`(() => { const s = document.getElementById("logSeverity"); s.value = "txrx"; s.dispatchEvent(new Event("change")); })()`);
      await waitFor(`document.querySelectorAll("#log .log-line").length >= 2`, 5000, "the filtered lines");
      const shown = await evaluate(`[...document.querySelectorAll("#log .log-line")].map((l) => l.textContent)`);
      check(shown.every((l) => /(^|[^A-Za-z])(TX|RX)([^A-Za-z]|$)/.test(l)), `only TX and RX lines: ${shown.slice(0, 3).join(" | ")}`);
      await evaluate(`(() => { const s = document.getElementById("logSeverity"); s.value = "all"; s.dispatchEvent(new Event("change")); })()`);
      // A stream's frames are counted, not printed, until asked for.
      await click("btnStreamStart");
      await waitFor(idle("STREAMING"), 10000, "STREAMING");
      await waitFor(`/RX - [0-9]+ data packets? not shown/.test(document.getElementById("log").textContent)`, 10000, "the count of data packets not shown");
      await click("chkRawData");
      await waitFor(`/(^| )RX 00 [0-9a-f]{2}/m.test(document.getElementById("log").textContent)`, 10000, "a data packet as hex");
      await click("btnStreamStop");
      await waitFor(idle("READY"), 10000, "READY");
      await click("chkRawData");
      await click("chkRawBytes");
      check(await evaluate(`document.getElementById("chkRawData").disabled`), "include data packets held with the log off");
      const before = (await logText()).length;
      await click("btnStatus");
      await waitFor(idle("READY"), 5000, "READY");
      check(!/ TX [0-9a-f]{2}/.test((await logText()).slice(before)), "bytes logged after it was turned off");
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
      // The stream's start said what the library places the axis on: the sensor's clock was read just before it, so the stream
      // sits on that clock (a Shimmer3R's, aligned to its counter), and the line gives the sensor's offset from this host.
      const clockLine = await evaluate(`/stream clock: the sensor's own real-time clock, read before the stream and aligned to its packet counter \\(exact to the tick\\)/.test(document.getElementById("log").textContent)`);
      check(clockLine === true, "the stream clock line");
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
      // The default layout is shimmer-capture-web's: its names, the raw channels, then the calibrated, and the sensor's clock.
      check(names.slice(0, 4).join() === "HostTime_ms,TIMESTAMP,TIMESTAMP_CAL,Timestamp_Unix_CAL", `the leading columns: ${names.slice(0, 4)}`);
      check(names.includes("LN_ACCEL_X_CAL") && names.includes("GYRO_Z_RAW") && names.indexOf("GYRO_Z_RAW") < names.indexOf("LN_ACCEL_X_CAL"), `names: ${names.slice(0, 8).join(",")}…`);
      check(!names.some((n) => /Clock 3|Batt_Percentage|Packet_Reception|System_Timestamp|Event_Marker|^Timestamp_(RAW|CAL)$/.test(n)), "the library's own columns are left out");
      check(units.slice(0, 4).join() === "ms,ticks,ms,ms", `units: ${units.slice(0, 4)}`);
      {
        const col = (n) => lines.slice(2).map((r) => Number(r[names.indexOf(n)]));
        const unix = col("Timestamp_Unix_CAL");
        const cal = col("TIMESTAMP_CAL");
        check(unix.every((u, i) => i === 0 || Math.abs(u - unix[0] - (cal[i] - cal[0])) < 0.01), "Timestamp_Unix_CAL moves with the device's time");
      }
      check(units.length === names.length, "a unit for every name");
      const rows = lines.slice(2);
      check(rows.length > 30, `${rows.length} rows`);
      check(rows.every((r) => r.length === names.length && r.every((v) => v !== "" && !Number.isNaN(Number(v)))), "a row that is not one number per column");
      check(Math.abs(Number(rows[0][0]) - Date.now()) < 60000, "HostTime_ms is this computer's time");
      // Without the File System Access API: held, then saved when it stops. In the library's layout, chosen on the card and remembered.
      await evaluate(`delete globalThis.showSaveFilePicker`);
      check((await evaluate(`document.getElementById("selCsvLayout").value`)) === "capture-web", "the layout defaults to shimmer-capture-web's");
      await evaluate(`(() => { const s = document.getElementById("selCsvLayout"); s.value = "library"; s.dispatchEvent(new Event("change")); })()`);
      check((await evaluate(`localStorage.getItem("shimmerCaptureCsvLayout")`)) === "library", "the layout choice is remembered");
      await click("btnRecStart");
      await waitFor(`capture.recording > 5`, 5000, "5 recorded samples");
      await click("btnRecStop");
      const held = await waitFor(`savedBlobs[0]?.text()`, 5000, "the saved file");
      check(held.startsWith("HostTime_ms,TIMESTAMP,Clock 3_LSB_CAL,Clock 3_LSB_RAW,Timestamp_CAL,Accel_LN_X_CAL,Accel_LN_X_RAW,") && held.split("\r\n").length > 7, "the file held, then saved, in the library's layout");
      await evaluate(`(() => { const s = document.getElementById("selCsvLayout"); s.value = "capture-web"; s.dispatchEvent(new Event("change")); })()`);
      // A file that stops taking writes mid-recording: a toast says rows were lost, and the recording ends.
      await evaluate(`(() => {
        globalThis.showSaveFilePicker = async (o) => ({ createWritable: async () => ({ write: async () => { throw new Error("disk full"); }, close: async () => {} }) });
      })()`);
      await click("btnRecStart");
      await waitFor(`[...document.querySelectorAll(".toast")].some((t) => /INCOMPLETE/.test(t.textContent))`, 5000, "the toast for the failed write");
      const toast = await evaluate(`[...document.querySelectorAll(".toast")].map((t) => t.textContent).find((t) => /INCOMPLETE/.test(t))`);
      check(/^Recording stopped: Shimmer3R_2F31_.*\.csv is INCOMPLETE \(a write failed: disk full\)/.test(toast), `the toast: ${toast}`);
      await waitFor(`capture.recording === null`, 5000, "the recording ended");
      await evaluate(`delete globalThis.showSaveFilePicker`);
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
      for (const key of ["button_mode", "ttl_input", "audio_mode", "sound_level"]) {
        check(await evaluate(`${setting(key)} !== null`), `${key} is not among the settings`);
      }
      // The recorded sensor's button mode is "As before": the log triggers show held, with why, until it leaves it.
      check(await evaluate(`${setting("log_triggers")} === null`), "log_triggers is offered in \"As before\"");
      check(await evaluate(`document.querySelector('#cfgHeld [data-held="log_triggers"]') !== null`), "log_triggers is not shown held");
      await set("button_mode", 5);
      check(await evaluate(`${setting("log_triggers")} !== null`), "log_triggers is not offered out of \"As before\"");
      await set("ttl_input", 1);
      await set("audio_mode", 1);
      check((await evaluate(`capture.configuration.changed`)) === 2, `the edit: ${await text("cfgChanges")}`);
      // A fingerprint keeps no raw audio: Write does not ask. The firmware's checks change nothing.
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), !/keeps raw audio, which records speech/.test(q)); })()`);
      await click("btnCfgWrite");
      await waitFor(`/written/.test(document.getElementById("cfgResult").textContent) && !capture.busy`, 25000, "the write's result");
      await waitFor(idle("READY"), 5000, "READY");
      check((await text("cfgResult")) === "written", `the write: ${await text("cfgResult")}`);
      check((await evaluate(`capture.firmwareChecks`)) === 0, `the firmware's checks: ${await text("cfgChecks")}`);
      // Write puts the whole change to the person first: what changes, in how many steps.
      const apply = await evaluate(`questions`);
      check(apply.length === 1 && /^Write these changes to the sensor\?/.test(apply[0]), `the apply question: ${JSON.stringify(apply)}`);
      check(/-> /.test(apply[0]) && /2 configuration byte\(s\) change, in 2 step\(s\): the firmware's checks, the configuration/.test(apply[0]), `the change list: ${apply[0]}`);
      check(!apply.some((q) => /keeps raw audio, which records speech/.test(q)), "asked about a mode that keeps no raw audio");
      const kept = await evaluate(`["button_mode", "ttl_input", "audio_mode"].map((k) => document.querySelector('#cfgSettings [data-setting="' + k + '"]').value).join()`);
      check(kept === "5,1,1" && (await evaluate(`capture.configuration.changed`)) === 0, `read back: ${kept}`);
      // Raw audio records speech: Write asks first, and a no writes nothing.
      await set("audio_mode", 2);
      await click("btnCfgWrite");
      await waitFor(`document.getElementById("cfgResult").textContent === "not written" && !capture.busy`, 5000, "the write declined");
      const questions = (await evaluate(`questions`)).filter((q) => /keeps raw audio, which records speech/.test(q));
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
    "holds the clock while the sensor logs or a stop finishes; says why a log would not start",
    async () => {
      const set = (o) => evaluate(`capture.setStatusForTest(${JSON.stringify(o)})`);
      const held = () => evaluate(`capture.held`);
      const clockButton = () => evaluate(`({ disabled: document.getElementById("btnClockSet").disabled, hint: document.getElementById("clockHeld").hidden ? "" : document.getElementById("clockHeld").textContent })`);
      let h = await held();
      check(h.clock === null && /docked/.test(h.sdLog ?? "") && h.stale === 0 && !h.stopping, `idle (the recording is of a docked unit, and says so): ${JSON.stringify(h)}`);
      check(!(await clockButton()).disabled, "Set from this computer is on when the sensor senses nothing");
      // The sensor says it logs: the clock waits (the streaming gate alone did not hold this).
      await set({ sdLogging: true, sensing: true });
      h = await held();
      check(/^Stop SD logging first, or set the clock before you start\./.test(h.clock ?? ""), `logging: ${h.clock}`);
      const b = await clockButton();
      check(b.disabled && /^Stop SD logging first/.test(b.hint), `the button and its hint: ${JSON.stringify(b)}`);
      check(/^Stop SD logging first/.test(await evaluate(`document.getElementById("btnClockSet").title`)), "the reason in the button's tooltip");
      await set({ sdLogging: false, sensing: false });
      check((await held()).clock === null && !(await clockButton()).disabled, "released with the log");
      // Why a log would not start, each from the sensor's own status.
      for (const [over, re] of [
        [{ docked: true }, /docked/],
        [{ usbPluggedIn: true }, /USB power/],
        [{ sdPresent: false }, /no SD card/],
        [{ sdError: true }, /SD file error/],
      ]) {
        await set(over);
        h = await held();
        check(re.test(h.sdLog ?? ""), `${JSON.stringify(over)}: ${h.sdLog}`);
        check(await evaluate(`!document.getElementById("sdLogBlocked").hidden && ${re}.test(document.getElementById("sdLogBlocked").textContent)`), "the reason shown by the log buttons");
        await set({ docked: false, usbPluggedIn: false, sdPresent: true, sdError: false });
      }
      check((await held()).sdLog === null, "no reason once the status is clear");
      // SD transfer: the recorded Shimmer3R takes it; another unit's identity is refused up front,
      // in the log's words from shimmer-capture-web, with the card's buttons held and the reason shown.
      check((await held()).sdTransfer === null && (await evaluate(`document.getElementById("sdTransferBlocked").hidden`)), "the recorded Shimmer3R transfers SD files");
      const sdUi = () => evaluate(`({ open: document.getElementById("btnSdOpen").disabled, hint: document.getElementById("sdTransferBlocked").hidden ? "" : document.getElementById("sdTransferBlocked").textContent, title: document.getElementById("btnSdOpen").title })`);
      for (const [identity, re] of [
        [{ hardwareVersion: 3, firmwareMajor: 1, firmwareMinor: 1, firmwareInternal: 3 }, /^Wireless transfer of SD-logged files is only supported on Shimmer3R\. Dock this Shimmer3 and import the card with Consensys instead\.$/],
        [{ hardwareVersion: 10, firmwareMajor: 1, firmwareMinor: 1, firmwareInternal: 10 }, /v1\.01\.010 cannot transfer SD files intact.*corrupt every block they send/],
        [{ hardwareVersion: 10, firmwareMajor: 1, firmwareMinor: 1, firmwareInternal: 8 }, /v1\.01\.008 does not serve SD file transfer/],
      ]) {
        await evaluate(`capture.setSdIdentityForTest(${JSON.stringify(identity)})`);
        const u = await sdUi();
        check(u.open && re.test(u.hint) && u.title === u.hint, `${identity.hardwareVersion}/${identity.firmwareInternal}: ${JSON.stringify(u)}`);
      }
      await evaluate(`capture.setSdIdentityForTest(null)`);
      check(!(await sdUi()).open && (await held()).sdTransfer === null, "the card's buttons back with the sensor's own identity");
      // A stop this page sent holds the clock until the sensor says it has stopped, with no warning on the way.
      await evaluate(`capture.stopForTest()`);
      h = await held();
      check(h.stopping && /^The sensor is still finishing the stop\./.test(h.clock ?? ""), `a stop finishing: ${JSON.stringify(h)}`);
      await waitFor(`!capture.held.stopping`, 10000, "the wait for the stop to end");
      check((await held()).clock === null, "the clock released when the sensor says it stopped");
      check(!/still reports it is sensing/.test(await text("log")), "no false 'still sensing' warning");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "streams and logs together, then stops both; the clock held meanwhile",
    async () => {
      await click("btnStreamLogStart");
      await waitFor(`capture.state === "STREAMING" && !capture.busy`, 15000, "streaming");
      check(/Stop the stream first/.test((await evaluate(`capture.held`)).clock ?? ""), "the clock held while it streams");
      check(/streaming at .* and logging to the SD card/.test(await text("log")), "the log says it streams and logs");
      check(/calibration: .*gyroscope .*\((the device's own|the part's defaults|the device's own for some parts)/.test(await text("log")), "the log says which calibration the stream's numbers use");
      await click("btnStreamLogStop");
      await waitFor(idle("READY"), 15000, "READY");
      check(/stopped the stream and the log after \d+ samples/.test(await text("log")), "stopped both, in the log");
      await waitFor(`!capture.held.stopping`, 10000, "the wait for the stop to end");
    },
  ],
  [
    "the battery: volts and percent, Refresh all, and an interval of its own; the link's checksum",
    async () => {
      await evaluate(`document.getElementById("idBatt").textContent = ""; document.getElementById("clockDevice").textContent = "–"`);
      await click("btnRefreshDevice");
      await waitFor(`/ V, \\d+ %/.test(document.getElementById("idBatt").textContent) && document.getElementById("clockDevice").textContent !== "–" && !capture.busy`, 10000, "the battery, the status and the clock");
      await waitFor(idle("READY"), 5000, "READY");
      // The interval: a one-second option (the page offers seconds in tens), the title says when it was read.
      await evaluate(`(() => { const s = document.getElementById("selBatteryEvery"); s.append(new Option("1 s", "1")); s.value = "1"; s.dispatchEvent(new Event("change")); document.getElementById("idBatt").title = ""; })()`);
      await waitFor(`/^Read at /.test(document.getElementById("idBatt").title)`, 6000, "a battery read of the page's own");
      await evaluate(`(() => { const s = document.getElementById("selBatteryEvery"); s.value = "0"; s.dispatchEvent(new Event("change")); })()`);
      await waitFor(idle("READY"), 5000, "READY");
      // The checksum: set to 2 bytes, shown, then back.
      check(/^1 byte, 0 failed$/.test(await text("crcPill")), `the checksum: ${await text("crcPill")}`);
      await evaluate(`(() => { const s = document.getElementById("selCrc"); s.value = "2"; })()`);
      await click("btnCrc");
      await waitFor(`/^2 bytes/.test(document.getElementById("crcPill").textContent) && !capture.busy`, 10000, "2 bytes of checksum");
      await evaluate(`document.getElementById("selCrc").value = "1"`);
      await click("btnCrc");
      await waitFor(`/^1 byte/.test(document.getElementById("crcPill").textContent) && !capture.busy`, 10000, "1 byte of checksum");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "the SR number (factory page): the library's boards, the sensor's own filled in, one programmed and read back",
    async () => {
      check(await evaluate(`!document.getElementById("srCard").hidden`), "the card is shown with ?factory=1");
      const boards = await evaluate(`[...document.querySelectorAll("#selSrBoard option")].map((o) => o.textContent)`);
      check(boards.length === 5 && boards.every((t) => /\(SR\d+\)$/.test(t)) && boards.some((t) => /SR48/.test(t)), `the boards: ${boards.join(" | ")}`);
      check((await text("srCurrent")) === "SR48-8-1", `on the sensor: ${await text("srCurrent")}`);
      check((await evaluate(`document.getElementById("inSrId").value + "-" + document.getElementById("inSrRev").value + "-" + document.getElementById("inSrSpecial").value`)) === "48-8-1", "the form filled with the sensor's own");
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), true); })()`);
      await evaluate(`(() => { const s = document.getElementById("selSrBoard"); s.value = "47"; s.dispatchEvent(new Event("change")); document.getElementById("inSrRev").value = "8"; document.getElementById("inSrSpecial").value = "0"; })()`);
      check((await evaluate(`document.getElementById("inSrId").value`)) === "47", "choosing a board fills its number");
      await click("btnSrWrite");
      await waitFor(`/read back/.test(document.getElementById("srResult").textContent) && !capture.busy`, 10000, "the programmed result");
      check((await evaluate(`questions`)).length === 1 && /Program SR47-8-0 on this sensor, which has SR48-8-1\?/.test((await evaluate(`questions`))[0]), "the confirmation names the old and the new number");
      check((await text("srCurrent")) === "SR47-8-0", `on the sensor now: ${await text("srCurrent")}`);
      // A sensing sensor refuses it, and says so.
      await evaluate(`capture.setStatusForTest({ sdLogging: true })`);
      check(/refuses the write while it is/.test((await evaluate(`capture.held`)).sr ?? "") && (await evaluate(`document.getElementById("btnSrWrite").disabled`)), "held while the sensor logs");
      await evaluate(`capture.setStatusForTest({ sdLogging: false })`);
      // The recorded sensor keeps what is programmed, and its calibrations follow its board: put the
      // recording's own number back for the checks after this one.
      await evaluate(`document.getElementById("btnSrFromSensor").click()`);
      await evaluate(`(() => { const s = document.getElementById("selSrBoard"); s.value = "48"; s.dispatchEvent(new Event("change")); document.getElementById("inSrRev").value = "8"; document.getElementById("inSrSpecial").value = "1"; })()`);
      await click("btnSrWrite");
      await waitFor(`document.getElementById("srCurrent").textContent === "SR48-8-1" && !capture.busy`, 10000, "the number put back");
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
      // The sensors in groups, each saying how many are on, none outside a group; no banner while the rules have nothing to say.
      const groups = await evaluate(`[...document.querySelectorAll("#cfgSensors [data-group]")].map((g) => g.dataset.group + ":" + g.querySelectorAll("input").length + ":" + g.querySelector(".cfg-group-title .muted").textContent)`);
      check(groups.length >= 4 && groups[0].startsWith("inertial:") && /^inertial:[0-9]+:[0-9]+ of [0-9]+ on$/.test(groups[0]), `the groups: ${groups.join(" | ")}`);
      check((await evaluate(`document.querySelectorAll("#cfgSensors input").length === document.querySelectorAll("#cfgSensors [data-group] input").length`)) === true, "every sensor in a group");
      check(await evaluate(`document.getElementById("cfgProblems").hidden`), "no problem banner for the recording's own configuration");
      check(await evaluate(`document.getElementById("btnCfgCalFile").hidden`), "no card calibration file over Bluetooth: the dump is the sensor's");
      const envBefore = groups.find((g) => g.startsWith("environment:"));
      // Each enabled sensor's own rate against the stream's (the recording has the gyroscope, magnetometer on).
      const rates = await evaluate(`[...document.querySelectorAll("#cfgRates [data-rate]")].map((r) => r.textContent)`);
      check(rates.length >= 2 && rates.every((t) => / Hz, (keeps up with|slower than) the [0-9.]+ Hz stream$/.test(t)) && rates.some((t) => t.startsWith("Gyroscope: ")), `the rates: ${rates.join(" | ")}`);
      const gyroRangeBefore = await evaluate(`document.querySelector('#cfgSettings [data-setting="gyro_range"]').value`);
      await evaluate(`document.querySelector('#cfgSensors [data-sensor="pressure"]').click()`);
      await evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="gyro_range"]'); s.value = "2"; s.dispatchEvent(new Event("change")); })()`);
      const edited = await evaluate(`capture.configuration`);
      check(edited.sensors.includes("pressure") && edited.changed > 0, `the edit: ${JSON.stringify(edited)}`);
      check(/bytes changed/.test(await text("cfgChanges")), `the changes shown: ${await text("cfgChanges")}`);
      const envAfter = (await evaluate(`[...document.querySelectorAll("#cfgSensors [data-group]")].map((g) => g.dataset.group + ":" + g.querySelectorAll("input").length + ":" + g.querySelector(".cfg-group-title .muted").textContent)`)).find((g) => g.startsWith("environment:"));
      check(envAfter !== envBefore, `turning pressure on changed its group's count: ${envBefore} -> ${envAfter}`);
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
      // The recorded sensor keeps what was written (it is stateful), so put the edit back for the
      // checks after this one, which expect the recording's own gyro range and no pressure sensor.
      await evaluate(`document.querySelector('#cfgSensors [data-sensor="pressure"]').click()`);
      await evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="gyro_range"]'); s.value = ${JSON.stringify(gyroRangeBefore)}; s.dispatchEvent(new Event("change")); })()`);
      await click("btnCfgWrite");
      await waitFor(`/written/.test(document.getElementById("cfgResult").textContent) && !capture.busy`, 25000, "the restoring write's result");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "the ExG card (the recording's board has no ExG, so the edit is taken as an SR47 board's, nothing written): Off and each mode one at a time by the library's rules, the gain and resolution, the rest folded, the register banks",
    async () => {
      check((await evaluate(`document.querySelectorAll('#cfgSensors [data-exg-mode]').length`)) === 0, "no picker on a board without ExG");
      // The ExG sensors the GSR+ board does not carry are held, with the library's reason naming the boards that do.
      const held = await evaluate(`(() => { const b = document.querySelector('#cfgSensors [data-unavailable="ecg"]'); return b ? [b.disabled, b.parentElement.title] : null; })()`);
      check(held !== null && held[0] === true && /GSR\+ \(SR48\)/.test(held[1]) && /ECG\/EMG\/Resp \(SR47\)/.test(held[1]), `ecg is held with the boards named: ${held}`);
      check((await evaluate(`document.querySelector('#cfgSensors [data-unavailable="gsr"]')`)) === null, "a sensor the board carries is not held");
      // The settings the library holds back say why: the TCXO always, and the event channel and audio only until the device
      // says it has them (the recorded sensor does, so they are in the grid); none held is also in the grid.
      const gates = await evaluate(`[...document.querySelectorAll('#cfgHeld [data-held]')].map((d) => d.dataset.held + ": " + d.textContent)`);
      const both = await evaluate(`[...document.querySelectorAll('#cfgHeld [data-held]')].filter((d) => document.querySelector('#cfgSettings [data-setting="' + d.dataset.held + '"]')).length`);
      check(gates.some((g) => g.startsWith("tcxo: TCXO: the firmware clears")) && both === 0, `the held settings: ${gates.length}, ${both} also in the grid`);
      check((await evaluate(`capture.useExgBoardForTest()`)) === true, "the SR47 edit");
      const modes = await evaluate(`[...document.querySelectorAll('#cfgSensors [data-exg-mode]')].map((r) => r.dataset.exgMode + (r.checked ? "*" : ""))`);
      check(modes.join() === "*,ecg,emg,exg_test,exg_respiration,exg_three_unipolar", `Off, ECG, EMG, the test signal, respiration and three unipolar, Off chosen; custom only while held: ${modes.join()}`);
      // The gain and the resolution on the card, the rest folded under Advanced, none of them in the grid.
      const onCard = await evaluate(`[...document.querySelectorAll('[data-exg-card] [data-setting]')].map((c) => c.dataset.setting)`);
      const inGrid = await evaluate(`[...document.querySelectorAll('#cfgSettings [data-setting^="exg_"]')].length`);
      check(
        onCard[0] === "exg_gain" && onCard[1] === "exg_resolution" && onCard.includes("exg_rate") && onCard.includes("exg_reference_electrode") && onCard.includes("exg_respiration_detect_freq") && inGrid === 0,
        `the card's settings, gain and resolution first, none in the grid: ${onCard.join()}; ${inGrid} in the grid`,
      );
      const banks = () => evaluate(`[...document.querySelectorAll('[data-exg-bank]')].map((b) => b.value)`);
      const gain = () => evaluate(`(() => { const s = document.querySelector('[data-exg-card] [data-setting="exg_gain"]'); return s.selectedOptions[0].textContent; })()`);
      const pick = (mode) => evaluate(`(() => { const r = document.querySelector('#cfgSensors [data-exg-mode="${mode}"]'); r.checked = true; r.dispatchEvent(new Event("change")); })()`);
      const on = () => evaluate(`capture.configuration.sensors.filter((k) => k === "ecg" || k === "emg" || k.startsWith("exg_"))`);
      await pick("ecg");
      check((await on()).join() === "ecg", `ECG: ${(await on()).join()}`);
      await pick("emg");
      check((await on()).join() === "emg", `EMG, ECG off by the rules: ${(await on()).join()}`);
      check((await evaluate(`document.querySelector('#cfgSensors [data-exg-mode="emg"]').checked`)) === true, "the picker shows EMG");
      check((await evaluate(`document.querySelector('[data-exg-holds]').dataset.exgHolds`)) === "emg", "the card says the chips hold EMG");
      // The test signal at the Java driver's gain 1 (0x15 in CH1SET and CH2SET, bytes 3 and 4 of each bank).
      await pick("exg_test");
      const test = await banks();
      check(test.length === 2 && test.every((b) => b.split(" ").length === 10 && b.split(" ")[3] === "15" && b.split(" ")[4] === "15") && (await gain()) === "1", `the test signal's banks at gain 1: ${test.join(" | ")}, gain ${await gain()}`);
      // A bank edited by hand is the edit's: CH1SET and CH2SET at 0x05 is gain 6, and the card follows.
      await evaluate(`(() => { const b = document.querySelector('[data-exg-bank="1"]'); const v = b.value.split(" "); v[3] = "05"; v[4] = "05"; b.value = v.join(" "); b.dispatchEvent(new Event("change")); })()`);
      check((await gain()) === "6" && (await banks())[0].split(" ")[3] === "05", `chip 1's bank edited to gain 6: the card shows gain ${await gain()}`);
      await evaluate(`(() => { const b = document.querySelector('[data-exg-bank="2"]'); b.value = "zz"; b.dispatchEvent(new Event("change")); })()`);
      check((await banks())[1] === test[1], "a bank that is not 10 bytes of hex is refused and changes nothing");
      await pick("");
      check((await on()).length === 0, `Off: ${(await on()).join()}`);
      await click("btnCfgRevert");
      check((await evaluate(`document.querySelectorAll('#cfgSensors [data-exg-mode]').length`)) === 0, "Revert takes the recording's own board again");
    },
  ],
  [
    "the configuration image: its hex view, the changed bytes marked, Save .bin, Load .bin (a file of the wrong length refused), and the read-back verified after a write",
    async () => {
      const hexText = () => evaluate(`[...document.querySelectorAll("#hexview .hexview-byte")].map((b) => b.textContent).join(" ")`);
      const gyro = (v) => evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="gyro_range"]'); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event("change")); })()`);
      const rows = await evaluate(`document.querySelectorAll("#hexview .hexview-row").length`);
      const bytes = (await hexText()).split(" ").length;
      check(rows === Math.ceil(bytes / 16) && bytes >= 128, `the hex view: ${rows} rows, ${bytes} bytes`);
      check((await evaluate(`document.querySelector("#hexview .hexview-addr").textContent`)) === "0000", "the first row's address");
      check(new RegExp("^" + bytes + " bytes, none changed").test(await text("imPill")), `the pill: ${await text("imPill")}`);
      // The write in the last step was read back and compared.
      const banner = await evaluate(`({ hidden: document.getElementById("imBanner").hidden, cls: document.getElementById("imBanner").className, text: document.getElementById("imBanner").textContent })`);
      check(!banner.hidden && /ok/.test(banner.cls) && /^Verified: /.test(banner.text), `the verification banner: ${JSON.stringify(banner)}`);
      // A changed setting marks its bytes, as many as the change counts.
      const was = await evaluate(`document.querySelector('#cfgSettings [data-setting="gyro_range"]').value`);
      await gyro(was === "2" ? "1" : "2");
      const changed = await evaluate(`capture.configuration.changed`);
      check(changed > 0 && (await evaluate(`document.querySelectorAll("#hexview .hexview-byte.changed").length`)) === changed, `${changed} bytes changed, as many marked`);
      // Save .bin: the working image, named for the sensor.
      await evaluate(`(() => { globalThis.savedNames = []; globalThis.savedBlobs = []; HTMLAnchorElement.prototype.click = function () { savedNames.push(this.download); }; })()`);
      await click("btnImSave");
      await waitFor(`savedNames.length === 1 && savedBlobs.length === 1`, 5000, "the file saved");
      const name = await evaluate(`savedNames[0]`);
      check(/^Shimmer3R_[0-9A-F]{4}_config_[0-9]{8}_[0-9]{6}[.]bin$/.test(name), `the name: ${name}`);
      const saved = await evaluate(`(async () => [...new Uint8Array(await savedBlobs[0].arrayBuffer())].map((x) => x.toString(16).padStart(2, "0")).join(" "))()`);
      check(saved === (await hexText()), "the file holds the bytes the hex view shows");
      // Revert, then Load the file back: the edit is the saved one again, nothing written.
      await click("btnCfgRevert");
      check((await evaluate(`capture.configuration.changed`)) === 0, "reverted before the load");
      const load = (len, fill) =>
        evaluate(`(async () => {
          const data = ${fill ? "new Uint8Array(" + len + ").fill(0)" : "new Uint8Array(await savedBlobs[0].arrayBuffer())"};
          const dt = new DataTransfer();
          dt.items.add(new File([data], "image.bin"));
          const input = document.getElementById("fileImLoad");
          input.files = dt.files;
          input.dispatchEvent(new Event("change"));
        })()`);
      await load(10, true);
      await waitFor(`/is not a configuration image for this sensor/.test(document.getElementById("log").textContent)`, 5000, "the wrong-length file refused");
      check((await evaluate(`capture.configuration.changed`)) === 0, "a refused file changed nothing");
      await load(0, false);
      await waitFor(`/bytes loaded as the working image/.test(document.getElementById("log").textContent)`, 5000, "the file loaded");
      check((await evaluate(`capture.configuration.changed`)) === changed, "the loaded image differs from the sensor's by the saved change");
      check((await evaluate(`document.querySelector('#cfgSettings [data-setting="gyro_range"]').value`)) === (was === "2" ? "1" : "2"), "the setting shows the loaded value");
      await click("btnCfgRevert");
      check((await evaluate(`capture.configuration.changed`)) === 0, "reverted: the sensor itself was never written");
    },
  ],
  [
    "Read from device: the configuration memory read again for real; the page's copy is replaced, the bytes that differ are marked and told, the edit is taken again, and unsaved edits are asked about first",
    async () => {
      await waitFor(idle("READY"), 5000, "READY");
      const banner = () => evaluate(`({ hidden: document.getElementById("imBanner").hidden, cls: document.getElementById("imBanner").className, text: document.getElementById("imBanner").textContent })`);
      const differs = () => evaluate(`[...document.querySelectorAll("#hexview .hexview-byte.differs")].map((b) => b.title.match(/byte (\\d+)/)[1]).join(",")`);
      const held = await evaluate(`capture.heldConfiguration`);
      await click("btnCfgRead");
      await waitFor(`/all \\d+ bytes are what this page held/.test(document.getElementById("imBanner").textContent) && !capture.busy`, 10000, "the read");
      let b = await banner();
      check(/ok/.test(b.cls) && b.text === `Read from the device: all ${held.length} bytes are what this page held.`, `the banner: ${JSON.stringify(b)}`);
      check((await differs()) === "" && (await evaluate(`capture.configurationRead.differ`)) === 0, "no byte marked");
      // The device answers the next read of the first chunk with byte 10 changed: the library's re-read
      // replaces its copy, and the page takes it.
      const reply = [0xff, 0x8d, 0x80, ...held.slice(0, 128)];
      reply[3 + 10] ^= 0xff;
      await evaluate(`capture.failNextForTest(0x8e, ${JSON.stringify(reply)})`);
      await click("btnCfgRead");
      await waitFor(`/differ/.test(document.getElementById("imBanner").textContent) && !capture.busy`, 10000, "the second read");
      b = await banner();
      check(/warn/.test(b.cls) && b.text === "Read from the device: 1 byte differs from what this page held (at 10); the page now holds the device's.", `the banner: ${JSON.stringify(b)}`);
      check((await differs()) === "10", `the byte marked: ${await differs()}`);
      check(/1 differ from what the page held/.test(await text("imPill")), `the pill: ${await text("imPill")}`);
      const taken = await evaluate(`capture.heldConfiguration`);
      check(taken[10] === (held[10] ^ 0xff) && taken.filter((v, k) => v !== held[k]).length === 1, "the held copy is the device's now");
      check((await evaluate(`capture.configuration.changed`)) === 0, "the edit was taken again from it: nothing changed");
      // Unsaved edits are asked about first: Cancel keeps them and reads nothing; OK replaces them.
      await evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="gyro_range"]'); s.value = s.value === "2" ? "1" : "2"; s.dispatchEvent(new Event("change")); })()`);
      const edits = await evaluate(`capture.configuration.changed`);
      check(edits > 0, "an edit was made");
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), false); })()`);
      await click("btnCfgRead");
      await sleep(300);
      const q = await evaluate(`questions`);
      check(q.length === 1 && new RegExp(`replaces your ${edits} unsaved configuration edit`).test(q[0]), `the question: ${JSON.stringify(q)}`);
      check((await evaluate(`capture.configuration.changed`)) === edits && !(await evaluate(`capture.busy`)), "Cancel kept the edit");
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), true); })()`);
      await click("btnCfgRead");
      await waitFor(`!capture.busy && capture.configuration.changed === 0`, 10000, "the read after OK");
      check((await evaluate(`questions`)).length === 1, "asked once");
      await click("btnCfgRevert");
      check((await evaluate(`capture.configurationRead`)) === null && (await differs()) === "", "Revert clears the marks");
    },
  ],
  [
    "Read from sensor: the calibration dump asked for again; the table shows what the sensor holds now, and a calibration edited and not written is asked about first",
    async () => {
      await waitFor(idle("READY"), 5000, "READY");
      const dump = await evaluate(`capture.heldCalibrationDump`);
      check(dump.length > 100, `the held dump: ${dump.length} bytes`);
      check(await evaluate(`!document.getElementById("btnCalRead").disabled`), "Read from sensor is held while idle");
      // The first chunk of the dump comes back with byte 100 changed (the dump's two length bytes kept).
      const reply = [0xff, 0x99, 0x80, 0x00, 0x00, ...dump.slice(0, 128)];
      reply[5 + 100] ^= 0x55;
      await evaluate(`capture.failNextForTest(0x9a, ${JSON.stringify(reply)})`);
      await click("btnCalRead");
      await waitFor(`!capture.busy && /read from the sensor/.test(document.getElementById("calResult").textContent)`, 10000, "the read");
      const again = await evaluate(`capture.heldCalibrationDump`);
      check(again.length === dump.length && again[100] === (dump[100] ^ 0x55) && again.filter((v, k) => v !== dump[k]).length === 1, "the held dump is the sensor's now");
      check(/calibration dump read: [0-9]+ byte[(]s[)] read/.test(await text("log")), "the log says what was read");
      // An edited calibration is asked about: Cancel keeps it.
      await evaluate(`document.querySelector("#calOffset input").value = "7"`);
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), false); })()`);
      await click("btnCalRead");
      await sleep(300);
      const q = await evaluate(`questions`);
      check(q.length === 1 && /replaces the calibration you have edited or loaded/.test(q[0]), `the question: ${JSON.stringify(q)}`);
      check((await evaluate(`document.querySelector("#calOffset input").value`)) === "7", "Cancel kept the edit");
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), true); })()`);
      await click("btnCalRead");
      await waitFor(`!capture.busy && document.querySelector("#calOffset input").value !== "7"`, 10000, "the table refreshed");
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
    "the calibration file: saved as the card shows it, loaded onto the card with nothing written, a bad file refused, written only through a question",
    async () => {
      const results = () => evaluate(`document.getElementById("calResult").textContent`);
      const firstOffset = () => evaluate(`document.querySelector("#calOffset input").value`);
      const loadText = (text) =>
        evaluate(`(() => {
          const dt = new DataTransfer();
          dt.items.add(new File([${JSON.stringify(text)}], "calibration.json"));
          const input = document.getElementById("fileCalLoad");
          input.files = dt.files;
          input.dispatchEvent(new Event("change"));
        })()`);
      await evaluate(`(() => { globalThis.savedNames = []; globalThis.savedBlobs = []; HTMLAnchorElement.prototype.click = function () { savedNames.push(this.download); }; })()`);
      await click("btnCalSave");
      await waitFor(`savedNames.length === 1 && savedBlobs.length === 1`, 5000, "the file saved");
      check(/^Shimmer3R_[0-9A-F]{4}_calibration_[0-9]{8}_[0-9]{6}[.]json$/.test(await evaluate(`savedNames[0]`)), `the name: ${await evaluate(`savedNames[0]`)}`);
      const saved = JSON.parse(await evaluate(`savedBlobs[0].text()`));
      check(saved.format === "shimmer-capture-calibration" && saved.calibrations.length === 15, `the file: ${saved.calibrations?.length} calibrations`);
      // Load it with one value changed, for the entry the card shows: the card shows the file's, unwritten.
      const sensorId = Number(await evaluate(`document.getElementById("selCalSensor").value`));
      const range = Number(await evaluate(`document.getElementById("selCalRange").value`));
      const entry = saved.calibrations.find((c) => c.sensorId === sensorId && c.range === range);
      check(entry !== undefined, "the shown calibration is in the file");
      const was = await firstOffset();
      entry.offset[0] = 4321;
      const log0 = await evaluate(`document.getElementById("log").textContent.length`);
      await loadText(JSON.stringify(saved));
      await waitFor(`/calibration[(]s[)] loaded onto the card/.test(document.getElementById("log").textContent)`, 5000, "the file loaded");
      check((await firstOffset()) === "4321" && /loaded from calibration.json: not written/.test(await text("calState")), `the card: ${await firstOffset()}, ${await text("calState")}`);
      check(!/the calibration was written|written/.test((await evaluate(`document.getElementById("log").textContent.slice(${log0})`)).replace("Nothing is written until Write", "")), "loading wrote nothing");
      // A file that is not one is refused, and changes nothing.
      await loadText("not a calibration file");
      await waitFor(`/is not a calibration file/.test(document.getElementById("log").textContent)`, 5000, "the bad file refused");
      check((await firstOffset()) === "4321", "a refused file changed nothing");
      // Write asks, because the values came from a file; a no writes nothing.
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = () => false; })()`);
      await click("btnCalWrite");
      await waitFor(`/the question was declined/.test(document.getElementById("log").textContent)`, 5000, "the declined question");
      await waitFor(idle("READY"), 5000, "READY");
      check((await firstOffset()) === "4321", "declined: the card still shows the file's values");
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), true); })()`);
      await click("btnCalWrite");
      await waitFor(`/written/.test(document.getElementById("calResult").textContent) && !capture.busy`, 25000, "the write's result");
      await waitFor(idle("READY"), 5000, "READY");
      const asked = await evaluate(`questions`);
      check(asked.length === 1 && /^Write the calibration loaded from calibration.json to the sensor, for .* at /.test(asked[0]), `the question: ${asked[0]}`);
      check((await firstOffset()) === "4321", "written: the sensor now holds the file's value");
      // Put the first value back, written the ordinary way (no file, so no question).
      await evaluate(`document.querySelector("#calOffset input").value = ${JSON.stringify(was)}`);
      await click("btnCalWrite");
      await waitFor(`/written/.test(document.getElementById("calResult").textContent) && !capture.busy`, 25000, "the restoring write");
      await waitFor(idle("READY"), 5000, "READY");
      check((await evaluate(`questions.length`)) === 1, "a write of the card's own values asks nothing");
      // Revert drops what a file put on the card.
      await loadText(JSON.stringify(saved));
      await waitFor(`document.querySelector("#calOffset input").value === "4321"`, 5000, "the file loaded again");
      await click("btnCalRevert");
      check((await firstOffset()) === was, `Revert: ${await firstOffset()}`);
    },
  ],
  [
    "the calibration dump: saved raw as a .bin, a .bin loaded is only held, written whole only through the question, and read back",
    async () => {
      const state = () => evaluate(`capture.calibrationDump`);
      const loadBin = (bytes, name) =>
        evaluate(`(() => {
          const dt = new DataTransfer();
          dt.items.add(new File([new Uint8Array(${JSON.stringify(bytes)})], ${JSON.stringify(name)}));
          const input = document.getElementById("fileCalLoad");
          input.files = dt.files;
          input.dispatchEvent(new Event("change"));
        })()`);
      await evaluate(`(() => { globalThis.savedNames = []; globalThis.savedBlobs = []; HTMLAnchorElement.prototype.click = function () { savedNames.push(this.download); }; })()`);
      const before = await state();
      check(before.sensorBytes > 2 && before.loaded === null, `the sensor's dump: ${before.sensorBytes} bytes`);
      await click("btnCalDumpSave");
      await waitFor(`savedNames.length === 1 && savedBlobs.length === 1`, 5000, "the dump saved");
      check(/^Shimmer3R_[0-9A-F]{4}_calibration_dump_[0-9]{8}_[0-9]{6}[.]bin$/.test(await evaluate(`savedNames[0]`)), `the name: ${await evaluate(`savedNames[0]`)}`);
      const saved = await evaluate(`savedBlobs[0].arrayBuffer().then((b) => [...new Uint8Array(b)])`);
      check(saved.length === before.sensorBytes && saved[0] + saved[1] * 256 + 2 === saved.length, `the file: ${saved.length} bytes, its own length first`);
      // A file that is not a dump is refused; a dump is held, and nothing is written.
      await loadBin([15, 0, 1, 2, 3, 4, 5, 6, 7, 8], "bad.bin");
      await waitFor(`/first two bytes say 17 byte[(]s[)] and it holds 10/.test(document.getElementById("log").textContent)`, 5000, "the bad file refused");
      check((await state()).loaded === null, "a refused file is not held");
      const log0 = await evaluate(`document.getElementById("log").textContent.length`);
      await loadBin(saved, "dump.bin");
      await waitFor(`capture.calibrationDump.loaded !== null`, 5000, "the dump held");
      check(/dump.bin: \d+ bytes loaded, not written/.test((await state()).state), (await state()).state);
      check(!/written/.test((await evaluate(`document.getElementById("log").textContent.slice(${log0})`)).replace("Nothing is written until Write the dump", "")), "loading wrote nothing");
      // Write the dump asks; a no writes nothing.
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = () => false; })()`);
      await click("btnCalDumpWrite");
      await waitFor(`/the calibration dump was not written: the question was declined/.test(document.getElementById("log").textContent)`, 5000, "the declined question");
      await waitFor(idle("READY"), 5000, "READY");
      check((await state()).loaded !== null, "declined: the dump is still held");
      await evaluate(`(() => { globalThis.questions = []; globalThis.confirm = (q) => (questions.push(q), true); })()`);
      await click("btnCalDumpWrite");
      await waitFor(`/written/.test(document.getElementById("calResult").textContent) && !capture.busy`, 25000, "the dump's write result");
      await waitFor(idle("READY"), 5000, "READY");
      const asked = await evaluate(`questions`);
      check(asked.length === 1 && /^Write the calibration dump loaded from dump.bin to the sensor \(\d+ bytes: every calibration it holds\)\?$/.test(asked[0]), `the question: ${asked[0]}`);
      const after = await state();
      check(after.loaded === null && after.sensorBytes === saved.length, `written: ${JSON.stringify(after)}`);
      check(/written and read back/.test(await evaluate(`document.getElementById("log").textContent`)), "the library's read-back result is in the log");
    },
  ],
  [
    "SD download dropped by the unit: one line from the library, one naming the file and the cause; Resume works after the automatic reconnect",
    async () => {
      const trial = "data/DefaultTrial_1790927000";
      const sessionDir = `${trial}/Shimmer_2F31-000`;
      const open = (name) =>
        evaluate(`[...document.querySelectorAll("#sdTree .sd-open")].find((b) => b.textContent === ${JSON.stringify(name + "/")}).click()`);
      await click("btnSdOpen");
      await waitFor(`capture.sd.entries.includes("data") && !capture.busy`, 10000, "the card's root");
      await open("data");
      await waitFor(`capture.sd.at === "data" && !capture.busy`, 10000, "data listed");
      await open("DefaultTrial_1790927000");
      await waitFor(`capture.sd.at === ${JSON.stringify(trial)} && !capture.busy`, 10000, "the trial listed");
      await open("Shimmer_2F31-000");
      await waitFor(`capture.sd.at === ${JSON.stringify(sessionDir)} && !capture.busy`, 10000, "the session listed");
      await evaluate(`document.querySelectorAll("#sdTree input[type=checkbox]").forEach((b) => { b.checked = true; b.dispatchEvent(new Event("change")); })`);
      const logged = await evaluate(`document.getElementById("log").textContent.length`);
      await evaluate(`capture.dropSdDownloadAfter(1)`);
      await click("btnSdDownload");
      await waitFor(`/SD download stopped at/.test(document.getElementById("log").textContent)`, 20000, "the stop line");
      const lines = (await evaluate(`document.getElementById("log").textContent.slice(${logged})`)).split("\n");
      const lost = lines.filter((l) => /SD download of .*: not finished; the link was lost/.test(l));
      check(lost.length === 1, `the library's line once, not twice: ${lost.length}`);
      const stop = lines.find((l) => /SD download stopped at/.test(l)) ?? "";
      check(/stopped at data\/DefaultTrial_1790927000\/Shimmer_2F31-000\/000 /.test(stop) && /the link ended while reading it/.test(stop) && /damaged card or file/.test(stop), `names the file and the cause: ${stop}`);
      await waitFor(`!capture.reconnecting && capture.state === "READY" && !capture.busy`, 30000, "reconnected");
      check(await evaluate(`!document.getElementById("btnSdResume").disabled`), "Resume is not usable after the reconnect");
      await click("btnSdResume");
      // The recorded sensor answers a read from the start of the file only, so it cannot finish a
      // resumed download (the library discards the misplaced window); that Resume starts, asking for
      // the bytes held, is what it can show. The end of a resumed download is Unverified here.
      await waitFor(`capture.busy`, 5000, "Resume starting a download");
      await waitFor(`/asked again from byte/.test(document.getElementById("log").textContent.slice(${logged}))`, 10000, "the download asking from the bytes held");
      await click("btnSdAbort");
      await waitFor(`!capture.busy`, 20000, "the resumed download aborted");
      await waitFor(idle("READY"), 5000, "READY");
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
      check((await text("namesPlatform")) === "Written by: Shimmer3R", `the platform that wrote the record: ${await text("namesPlatform")}`);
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
      check((await text("namesPlatform")) === "Written by: Shimmer3R", `the platform that wrote the record: ${await text("namesPlatform")}`);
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
      check(/^IF820 v\d/.test(bt), `the module's label: ${bt}`);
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
      // Before the General tab set the recorded sensor's clock it stood still (slope -1); the sensor
      // now keeps what was set and runs from it, so only a finite fit is asserted.
      check(d.running && Number.isFinite(d.slope), `the fit: ${JSON.stringify(d)}`);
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
      check((await text("modulePill")) === "if820.bin, 1.3 KB, CRC-32 5d8caf24", `the image chosen, with its CRC-32: ${await text("modulePill")}`);
      await evaluate(`globalThis.confirm = () => true`);
      await click("btnModuleUpdate");
      await waitFor(`capture.module.result !== null && !capture.busy`, 20000, "the update's result");
      const m = await evaluate(`capture.module`);
      check(m.result.complete && m.result.chunk === 512 && m.result.bytes === 1300, `the result: ${JSON.stringify(m.result)}`);
      check(m.pill === "taken: the module restarts", `the pill: ${m.pill}`);
      check((await evaluate(`document.getElementById("moduleProgress").value`)) === 1300, "the progress at the end");
      // The restart ends the session. With the automatic reconnect on, the page connects again itself
      // (the shortened waits of ?reconnectMs); with it off, the person does.
      await waitFor(`capture.state === "READY" || (capture.state === "DISCONNECTED" && !document.getElementById("btnMock").disabled)`, 15000, "the session ended and came back, or ended");
      if ((await evaluate(`capture.state`)) === "DISCONNECTED") await click("btnMock");
      await waitFor(idle("READY"), 30000, "READY again");
    },
  ],
  [
    "the SD download folder is remembered: a handle kept and recalled is the same folder, and the SD tab says where a download goes",
    async () => {
      const r = await evaluate(`capture.destinationRoundTrip()`);
      check(r.remembered && r.same, `the handle recalled: ${JSON.stringify(r)}`);
      check(r.permission === "granted", `write access: ${r.permission}`);
      check(/browser's own storage/.test(r.label), `the label: ${r.label}`);
      check(!(await evaluate(`document.getElementById("btnSdDest").disabled`)), "Choose folder is available");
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
    "Disconnect while connecting reads Cancel, and ends quietly: no error, no toast (DEV-1524)",
    async () => {
      await evaluate(`document.querySelectorAll(".toast").forEach((t) => t.remove())`);
      await click("btnMock");
      await waitFor(`!document.getElementById("btnDisconnect").disabled`, 5000, "a session to cancel");
      check((await text("btnDisconnect")) === "Cancel", `the button while connecting: ${await text("btnDisconnect")}`);
      await sleep(400);
      check((await evaluate(`capture.busy`)) === true && (await evaluate(`capture.state`)) !== "READY", "still connecting");
      await click("btnDisconnect");
      await waitFor(`capture.state === "DISCONNECTED" && !capture.busy`, 10000, "DISCONNECTED");
      await sleep(500);
      check((await evaluate(`document.querySelectorAll(".toast").length`)) === 0, `a toast: ${await evaluate(`[...document.querySelectorAll(".toast")].map((t) => t.textContent).join("|")`)}`);
      const log = await text("log");
      check(/connecting was cancelled/.test(log) && !/could not connect|the session ended|failed:/.test(log.split("connecting was cancelled").pop() ?? ""), "cancelled, and no error in the log after it");
      check((await text("btnDisconnect")) === "Disconnect", "the button reads Disconnect again");
      // And a connect after a cancel works.
      await click("btnMock");
      await waitFor(idle("READY"), 30000, "READY after a cancel");
      await click("btnDisconnect");
      await waitFor(`capture.state === "DISCONNECTED"`, 10000, "DISCONNECTED");
    },
  ],
  [
    "reconnects after a drop mid-stream and mid-recording: the banner and its Cancel, two refused tries, then the stream and a new recording come back",
    async () => {
      await click("btnMock");
      await waitFor(idle("READY"), 30000, "READY");
      await evaluate(`capture.refuseTries(2)`);
      await click("btnStreamStart");
      await waitFor(idle("STREAMING"), 10000, "STREAMING");
      await waitFor(`capture.samples > 30`, 10000, "30 samples");
      await click("btnRecStart"); // held: the picker was removed above
      await waitFor(`capture.recording > 10`, 5000, "10 recorded samples");
      const blobs = await evaluate(`savedBlobs.length`);
      check((await evaluate(`capture.dropLink()`)) === true, "the link was not dropped");
      const banner = await waitFor(`capture.reconnectBanner`, 5000, "the reconnect banner");
      check(/Reconnecting over the recorded sensor/.test(banner), `the banner: ${banner}`);
      check((await text("btnDisconnect")) === "Cancel", `Disconnect reads: ${await text("btnDisconnect")}`);
      check(await evaluate(`document.getElementById("btnMock").disabled && document.getElementById("btnBle").disabled`), "the connect buttons were not held");
      await waitFor(`/Reconnecting over the recorded sensor/.test(capture.held.strip.reconnect)`, 5000, "the strip's reconnect note");
      check(await evaluate(`!document.getElementById("btnReconnectCancel").disabled`), "the banner's Cancel is not usable");
      await waitFor(`!capture.reconnecting && capture.state === "STREAMING" && !capture.busy`, 30000, "streaming again");
      check((await evaluate(`document.getElementById("reconnectBanner").hidden`)) === true, "the banner stayed up");
      check((await text("btnDisconnect")) === "Disconnect", "Disconnect still reads Cancel");
      await waitFor(`/streaming/.test(capture.held.strip.activity) && capture.held.strip.reconnect === ""`, 5000, "the strip's activity back");
      check((await evaluate(`savedBlobs.length`)) === blobs + 1, "the recording closed at the drop was not saved");
      await waitFor(`capture.recording > 5`, 10000, "the new recording");
      await waitFor(`capture.samples > 30`, 10000, "samples again");
      await click("btnRecStop");
      await waitFor(`savedBlobs.length === ${blobs + 2}`, 5000, "the new recording saved");
      // The new file is held under the layout chosen, here shimmer-capture-web's, with the clock read again for the new link:
      // its raw columns in the packet's order, which on a Shimmer3R leads with the magnetometer, then the gyro (DEV-1805).
      const again = await evaluate(`savedBlobs[${blobs + 1}].text()`);
      check(
        again.startsWith("HostTime_ms,TIMESTAMP,TIMESTAMP_CAL,Timestamp_Unix_CAL,MAG_X_RAW,MAG_Y_RAW,MAG_Z_RAW,GYRO_X_RAW,"),
        `the held new file's header: ${again.slice(0, 110)}`,
      );
      await click("btnStreamStop");
      await waitFor(idle("READY"), 10000, "READY");
    },
  ],
  [
    "a drop while nothing runs reconnects and starts nothing; Cancel on the banner stops a reconnect and ends it for good",
    async () => {
      await evaluate(`capture.dropLink()`);
      await waitFor(`capture.reconnecting`, 5000, "the reconnect");
      await waitFor(`!capture.reconnecting && capture.state === "READY" && !capture.busy`, 30000, "READY again");
      await sleep(300);
      check((await evaluate(`capture.state`)) === "READY" && (await evaluate(`capture.samples`)) === 0, "it started a stream nobody had running");
      await evaluate(`capture.refuseTries(1000)`);
      await evaluate(`capture.dropLink()`);
      await waitFor(`capture.reconnecting`, 5000, "the reconnect");
      await sleep(300);
      await click("btnReconnectCancel");
      await waitFor(`!capture.reconnecting && !document.getElementById("btnMock").disabled`, 5000, "the reconnect cancelled");
      await sleep(300);
      check(!(await evaluate(`capture.reconnecting`)) && (await evaluate(`capture.state`)) === "DISCONNECTED", "Cancel did not end it");
      check(await evaluate(`document.getElementById("reconnectBanner").hidden`), "the banner stayed up");
      await evaluate(`capture.refuseTries(0)`);
    },
  ],
  [
    "with Reconnect automatically off, a drop is reported and nothing reconnects",
    async () => {
      await evaluate(`document.getElementById("chkAutoReconnect").checked = false`);
      await click("btnMock");
      await waitFor(idle("READY"), 30000, "READY");
      await evaluate(`capture.dropLink()`);
      await waitFor(`capture.state === "DISCONNECTED"`, 5000, "DISCONNECTED");
      await sleep(300);
      check(!(await evaluate(`capture.reconnecting`)), "it reconnected with the setting off");
      await evaluate(`document.getElementById("chkAutoReconnect").checked = true`);
    },
  ],
  [
    "a USB connect that fails after an earlier Bluetooth session does not reconnect to that session's link, and says a dock lists two ports",
    async () => {
      await click("btnMock");
      await waitFor(idle("READY"), 30000, "READY");
      await click("btnDisconnect");
      await waitFor(`capture.state === "DISCONNECTED" && !capture.busy`, 10000, "DISCONNECTED");
      const count = (re) => evaluate(`(document.getElementById("log").textContent.match(${re}) ?? []).length`);
      const reconnects = await count(`/reconnecting over/g`);
      const hints = await count(`/That port did not answer the dock protocol/g`);
      await evaluate(`capture.silentUsb(true)`);
      await click("btnMockUsb");
      await waitFor(`!capture.busy && capture.state === "DISCONNECTED" && /could not connect: .*no reply to READ MAIN_PROCESSOR MAC/.test(document.getElementById("log").textContent)`, 20000, "the silent port's connect failing");
      await sleep(600);
      check(!(await evaluate(`capture.reconnecting`)) && (await evaluate(`capture.state`)) === "DISCONNECTED", "a reconnect began");
      check((await count(`/reconnecting over/g`)) === reconnects, "the log says it reconnected");
      check((await evaluate(`document.getElementById("reconnectBanner").hidden`)) === true, "the reconnect banner is up");
      check((await count(`/That port did not answer the dock protocol/g`)) === hints + 1, "the hint is not logged exactly once");
      check(/the unit is on the other one/.test(await text("log")), "the hint names the other port");
      await evaluate(`capture.silentUsb(false)`);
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
      // The identity the Bluetooth connection shows, read on connect with no button pressed (DEV-1542):
      // the unit's own name for the Device, the module's version, the battery with its charging state,
      // the clock, and the status said to be none rather than a dash.
      check((await text("idName")) === "Shimmer_2F31" && (await evaluate(`capture.usbName`)) === "Shimmer_2F31", `the device name over USB: ${await text("idName")}`);
      check((await text("idBt")) === "IF820 v1.4.18.18", `the Bluetooth module's label, read on connect: ${await text("idBt")}`);
      check(/^3[.]73 V, 33 %, fully charged$/.test(await text("idBatt")), `the battery, read on connect: ${await text("idBatt")}`);
      check(/round trip/.test(await text("clockDiff")) && (await text("clockDevice")) !== "–", `the clock, read on connect: ${await text("clockDiff")}`);
      check(/not over USB/.test(await text("idStatus")), `the status over USB: ${await text("idStatus")}`);
      const connectLog = await text("log");
      check(/Shimmer name: Shimmer_2F31/.test(connectLog) && /Bluetooth module: IF820 v1\.4\.18\.18 \(CYW20820 /.test(connectLog) && !/over USB, /.test(connectLog), "the log says what was read and has no warning");
      for (const id of ["btnStreamStart", "btnStatus", "btnRateTest", "btnSdLogStart", "btnSdOpen", "btnLed", "btnCalWrite", "btnCalDumpSave", "btnCalDumpWrite", "btnCalRead", "btnNamesReboot", "btnMarkersOn", "btnEventStatus", "btnAudioStatus", "btnModuleUpdate"]) {
        const why = await evaluate(`(() => { const b = document.getElementById(${JSON.stringify(id)}); return b.disabled ? b.title : ""; })()`);
        check(/not over USB|only over BLE/.test(why), `${id} over USB: ${why || "enabled"}`);
      }
      // The probes are Bluetooth's: over USB neither is asked.
      check((await text("idEvents")) === "not over USB" && (await evaluate(`capture.markers.eventChannel`)) === null, `the event markers over USB: ${await text("idEvents")}`);
    },
  ],
  [
    "over USB: the Calibration tab shows the library's calibrations from the configuration image, read-only, with the banner and the store pill",
    async () => {
      await waitFor(`capture.calibration !== null`, 5000, "the calibrations from the image");
      const banner = await evaluate(`({ hidden: document.getElementById("calInfoMem").hidden, cls: document.getElementById("calInfoMem").className, text: document.getElementById("calInfoMem").textContent })`);
      check(!banner.hidden && /info/.test(banner.cls) && /CONFIGURATION IMAGE \(InfoMem\)/.test(banner.text) && /Connect over Bluetooth to change calibration[.]$/.test(banner.text), `the banner: ${JSON.stringify(banner)}`);
      check((await text("calStore")) === "Calibration store: read from the configuration image" && !(await evaluate(`document.getElementById("calStore").hidden`)), "the store pill");
      // The library lists each sensor at each of its ranges (DockSession.calibrations, C ABI 36): the image's
      // block for the range configured, the sensor's defaults for the rest.
      check((await evaluate(`capture.calibration.count`)) > 4, "each sensor at each range");
      const sensors = await evaluate(`[...document.getElementById("selCalSensor").options].map((o) => o.textContent).join("|")`);
      check(sensors === "Low-noise accelerometer|Gyroscope|Wide-range accelerometer|Magnetometer", `the sensors, in the library's order: ${sensors}`);
      await evaluate(`(() => { const s = document.getElementById("selCalSensor"); s.value = [...s.options].find((o) => o.textContent === "Gyroscope").value; s.dispatchEvent(new Event("change")); })()`);
      const gyro = await evaluate(`capture.calibration`);
      check(gyro.own === true, `the gyro, the image's block: ${JSON.stringify(gyro)}`);
      const range = await evaluate(`document.getElementById("selCalRange").selectedOptions[0].textContent`);
      check(range === "+/- 250dps (in use)", `the range configured, chosen: ${range}`);
      check(JSON.stringify(gyro.inputs.sensitivity) === "[114,114,114]" && JSON.stringify(gyro.inputs.offset) === "[0,0,0]" && JSON.stringify(gyro.inputs.alignment) === "[-1,0,0,0,1,0,0,0,-1]", `the gyro's values, as the image holds them: ${JSON.stringify(gyro.inputs)}`);
      check(/no calibration date/.test(await text("calState")), `the pill: ${await text("calState")}`);
      check(await evaluate(`[...document.querySelectorAll("#calBody input")].every((i) => i.readOnly)`), "the values are read-only");
      for (const id of ["btnCalWrite", "btnCalDumpSave", "btnCalDumpWrite", "btnCalLoad"]) {
        check(await evaluate(`document.getElementById(${JSON.stringify(id)}).disabled`), `${id} is disabled over USB`);
      }
      // The Configure tab's edit is its own: nothing the tab shows changed the unit or the image.
      check((await evaluate(`capture.configuration.changed`)) === 0, "the image is untouched");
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
      await waitFor(`/^IF820 v/.test(document.getElementById("idBt").textContent) && !capture.busy`, 5000, "the Bluetooth module's label");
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
      check((await text("namesPlatform")) === "Written by: Shimmer3R", `over USB, the platform that wrote the record: ${await text("namesPlatform")}`);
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
    "over USB: Read from device re-reads through the dock session, and the calibration stays read-only",
    async () => {
      // Read from device works over USB too, through the dock session's own read (DEV-1542); the calibration stays read-only there.
      check(await evaluate(`!document.getElementById("btnCfgRead").disabled`), "Read from device is held over USB");
      await click("btnCfgRead");
      await waitFor(`!capture.busy && capture.configurationRead !== null`, 15000, "the dock's read");
      // The recorded dock answers its next configuration read from a later part of its recording, so
      // bytes may differ: the page says which, and now holds the dock's copy.
      check(/^Read from the device: /.test(await text("imBanner")), `the dock's read: ${await text("imBanner")}`);
      check(await evaluate(`document.getElementById("btnCalRead").disabled`), "Read from sensor is usable over USB");
    },
  ],
  [
    "over USB: the card's calibration file is given to the configuration, and again after Revert",
    async () => {
      // C ABI 49. The button is a docked device's alone; Bluetooth reads the dump from the sensor.
      check(await evaluate(`!document.getElementById("btnCfgCalFile").hidden`), "Calibration file… is shown over USB");
      await click("btnCfgRevert");
      check((await evaluate(`capture.configuration.changed`)) === 0, "reverted before the file");
      const give = (name, bytes) =>
        evaluate(`(() => {
          const dt = new DataTransfer();
          dt.items.add(new File([Uint8Array.from(${JSON.stringify(bytes)})], ${JSON.stringify(name)}));
          const input = document.getElementById("fileCfgCalFile");
          input.files = dt.files;
          input.dispatchEvent(new Event("change"));
        })()`);
      const logged = (re) => evaluate(`(${re}).test(document.getElementById("log").textContent)`);
      // A Shimmer3's file, from the docked range change trace: no record is a Shimmer3R's sensor's.
      const trace = await evaluate(`fetch("/traces/dock_range_change_with_the_cards_calibration_file.trace").then((r) => r.text())`);
      const fields = trace.split("\n").map((l) => l.split("\t")).find((f) => f[0] === "call" && f[1] === "hostcalibrations" && f[4] !== "-");
      const shimmer3 = fields[4].match(/../g).map((h) => parseInt(h, 16));
      await give("calib_3E36", shimmer3);
      await waitFor(`/Calibration file calib_3E36 is not this device's calibration dump: nothing taken/.test(document.getElementById("log").textContent)`, 5000, "a Shimmer3's file refused");
      check(await logged(`/calib_3E36 is not named for this unit \\(calib_2F31\\)/`), "a file not named for the unit is warned of");
      check((await evaluate(`capture.configuration.changed`)) === 0, "a file that gave nothing changed nothing");
      // A Shimmer3R's, built with the library: the LSM6DSV gyro (38) at each of its four ranges, its
      // offsets 1, -2 and 3. The block of the range in use takes it, as an edit.
      const shimmer3r = await evaluate(`(async () => {
        const { loadWasm } = await import("/vendor/host-core/wasm.js");
        const { calibrationDumpBytes, calibrationRecord } = await import("/vendor/host-core/logandstream.js");
        const lib = await loadWasm(fetch("/vendor/host-core/shimmer_host_core.wasm"));
        const bytes = calibrationRecord(lib, { offset: [1, -2, 3], sensitivity: [14.5, 14.5, 14.5], alignment: [-1, 0, 0, 0, 1, 0, 0, 0, -1] }, 100);
        const time = Uint8Array.of(0, 0, 0, 0, 1, 0, 0, 0);
        const records = [0, 1, 2, 3].map((range) => ({ sensorId: 38, range, time, bytes }));
        const version = { hardwareVersion: 10, firmwareIdentifier: 3, firmwareMajor: 1, firmwareMinor: 1, firmwareInternal: 16 };
        return [...calibrationDumpBytes(lib, version, records)];
      })()`);
      await give("calib_2F31", shimmer3r);
      await waitFor(`/Calibration file calib_2F31: 4 records taken/.test(document.getElementById("log").textContent)`, 5000, "the unit's file taken");
      check(!(await logged(`/calib_2F31 is not named for this unit/`)), "the unit's own name is not warned of");
      const changed = await evaluate(`capture.configuration.changed`);
      check(changed > 0, `the gyro's block took the file's record, as an edit: ${changed} byte(s)`);
      await click("btnCfgRevert");
      await waitFor(`(document.getElementById("log").textContent.match(/Calibration file calib_2F31: 4 records taken/g) ?? []).length === 2`, 5000, "the file given again after Revert");
      check((await evaluate(`capture.configuration.changed`)) === changed, "Revert takes the configuration afresh, with the file");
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
      if (problems.length) console.log("  the page reported:\n  " + problems.join("\n  "));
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
