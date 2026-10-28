// Drives Shimmer Capture (Rust) in a headless Chrome against the recorded sensor (?mock=1), over
// the DevTools protocol: every control the page has, from connect to disconnect, and back.
//
//   node examples/capture/serve.mjs &
//   chrome --headless=new --remote-debugging-port=9333 --user-data-dir=<a new folder> about:blank &
//   node examples/capture/verify.mjs [9333] [http://localhost:8129/?mock=1]
//
// Node's own fetch and WebSocket, nothing installed. It prints a line per check and exits 1 if
// one fails; it writes nothing to disk. The hardware run is common/dev/hil.mjs's.

const port = Number(process.argv[2] ?? 9333);
const pageUrl = process.argv[3] ?? "http://localhost:8129/?mock=1";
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

const click = (id) => evaluate(`(() => { const b = document.getElementById(${JSON.stringify(id)}); if (b.disabled) throw new Error("${id} is disabled"); b.click(); })()`);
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
      check(/^LogAndStream v\d/.test(fw), `firmware: ${fw}`);
      check(rate === "51.2 Hz", `sampling rate: ${rate}`);
      check(/ V\b/.test(battery), `battery, from the handshake: ${battery}`);
    },
  ],
  [
    "reads the battery and the status",
    async () => {
      await evaluate(`document.getElementById("idBatt").textContent = ""`);
      await click("btnBattery");
      await waitFor(`/ V\\b/.test(document.getElementById("idBatt").textContent)`, 10000, "the battery");
      await waitFor(idle("READY"), 5000, "READY");
      await click("btnStatus");
      await waitFor(`document.querySelectorAll("#idStatus span").length >= 8`, 10000, "the status flags");
      await waitFor(idle("READY"), 5000, "READY");
    },
  ],
  [
    "logs the link's bytes when asked, and stops when not",
    async () => {
      const lines = `[...document.querySelectorAll("#log .log-line")].map((l) => l.textContent)`;
      await evaluate(`(() => { const c = document.getElementById("chkBytes"); c.checked = true; c.dispatchEvent(new Event("change")); })()`);
      const from = (await evaluate(lines)).length;
      await click("btnBattery");
      await waitFor(idle("READY"), 10000, "READY");
      // The log draws on the next frame.
      // \\d: in this template string, \d alone would lose its backslash before the page sees it.
      await waitFor(`${lines}.slice(${from}).some((l) => / RX \\d+ bytes?: /.test(l))`, 5000, "an RX line");
      const logged = (await evaluate(lines)).slice(from);
      check(logged.some((l) => / TX 1 byte: 95$/.test(l)), `GET_VBATT (0x95) logged as TX: ${logged.join(" | ")}`);
      await evaluate(`(() => { const c = document.getElementById("chkBytes"); c.checked = false; c.dispatchEvent(new Event("change")); })()`);
      const quiet = (await evaluate(lines)).length;
      await click("btnStatus");
      await waitFor(idle("READY"), 10000, "READY");
      await new Promise((r) => setTimeout(r, 300));
      const after = (await evaluate(lines)).slice(quiet);
      check(!after.some((l) => / (TX|RX) \d+ bytes?: /.test(l)), `bytes logged after the box was cleared: ${after.join(" | ")}`);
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
    "pauses and resumes the plot, while the samples keep coming",
    async () => {
      await click("btnPausePlot");
      check((await text("btnPausePlot")) === "Resume plot", "the button says Resume plot");
      const before = await evaluate(`capture.samples`);
      await waitFor(`capture.samples > ${before + 20}`, 5000, "samples while paused");
      await click("btnPausePlot");
      check((await text("btnPausePlot")) === "Pause plot", "the button says Pause plot again");
    },
  ],
  [
    "records to CSV: names, formats, units, then a row per sample",
    async () => {
      // Keeps the file rather than downloading it.
      await evaluate(`(() => {
        globalThis.savedBlobs = [];
        const create = URL.createObjectURL;
        URL.createObjectURL = (blob) => (savedBlobs.push(blob), create.call(URL, blob));
        HTMLAnchorElement.prototype.click = function () {};
      })()`);
      await click("btnRecStart");
      await waitFor(`capture.recording > 30`, 5000, "30 recorded samples");
      await click("btnRecStop");
      const csv = await waitFor(`savedBlobs[0]?.text()`, 5000, "the saved file");
      const lines = csv.trimEnd().split("\n").map((l) => l.split(","));
      const [names, formats, units] = lines;
      check(names.includes("Timestamp") && names.includes("Accel_LN_X"), `names: ${names.slice(0, 6).join(",")}…`);
      check(formats.every((f) => f === "CAL" || f === "RAW"), `formats: ${formats.join(",")}`);
      check(units.length === names.length, `${units.length} units for ${names.length} names`);
      const rows = lines.slice(3);
      check(rows.length > 30, `${rows.length} rows`);
      check(rows.every((r) => r.length === names.length && r.every((v) => v !== "" && !Number.isNaN(Number(v)))), "a row that is not one number per column");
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
    "writes a sampling rate",
    async () => {
      await evaluate(`document.getElementById("selRate").value = "102.4"`);
      await click("btnRate");
      await waitFor(`/Hz/.test(document.getElementById("ratePill").textContent)`, 25000, "the write's result");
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
    "reads a file from the SD card, and saves it as CSV",
    async () => {
      // The file the conformance trace was made from: its header and 200 records, in the trace's chunks.
      const summary = await evaluate(`(async () => {
        const text = await (await fetch("./traces/sd_shimmer3r_imu_gsr_bmp390.trace")).text();
        const hex = text.split("\\n").filter((l) => l.startsWith("call\\treceive\\t")).map((l) => l.split("\\t")[2]).join("");
        const bytes = new Uint8Array(hex.length / 2);
        for (let i = 0; i < bytes.length; i++) bytes[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
        return capture.importSdFile(new File([bytes], "000"));
      })()`);
      check(summary.records === 200 && summary.channels > 0, `the file read: ${JSON.stringify(summary)}`);
      check((await text("sdRecords")) === "200", `the tab shows ${await text("sdRecords")} records`);
      check(/^Shimmer3R /.test(await text("sdHeader")), `the header: ${await text("sdHeader")}`);
      const saved = await evaluate(`savedBlobs.length`);
      await click("btnSdCsv");
      const csv = await waitFor(`savedBlobs[${saved}]?.text()`, 5000, "the saved file");
      const lines = csv.trimEnd().split("\n").map((l) => l.split(","));
      check(lines.length === 3 + 200, `${lines.length - 3} rows for 200 records`);
      check(lines.slice(3).every((r) => r.length === lines[0].length), "a row that is not one value per column");
      // A file the library does not read is refused, with the reason, and the page carries on.
      const refused = await evaluate(`capture.importSdFile(new File([new Uint8Array(10)], "001")).then(() => null, (e) => e.message)`);
      check(typeof refused === "string" && refused.length > 0, `a 10-byte file was not refused: ${refused}`);
      check((await text("sdPill")) === "refused", `the pill says ${await text("sdPill")}`);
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
