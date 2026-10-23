/** The page in index.html: picks a Shimmer with the browser's chooser, streams, shows the values. */

import { Format, LogAndStream, type LogAndStreamProtocol } from "../../src/index.ts";
import { REQUEST_OPTIONS, StreamSummary, runSession } from "../shimmer-ble.ts";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;
const logEl = $<HTMLPreElement>("log");
const connectButton = $<HTMLButtonElement>("connect");
const stopButton = $<HTMLButtonElement>("stop");
const csvButton = $<HTMLButtonElement>("csv");
const table = $<HTMLTableElement>("values");

const log = (line: string): void => {
  logEl.textContent += `${line}\n`;
  logEl.scrollTop = logEl.scrollHeight;
};

const lib = await LogAndStream.load(fetch("/shimmer_logandstream.wasm"));
log(`shimmer-logandstream ${lib.version} (ABI ${lib.abiVersion}), as WebAssembly`);
if (!("bluetooth" in navigator)) {
  log("This browser has no Web Bluetooth: use Chrome or Edge.");
  connectButton.disabled = true;
}

let rows: Float64Array[] = [];
let header: string[] = [];
let latest: Float64Array | null = null;
let shownAt = 0;

/** The calibrated channels' latest values, at most ten times a second. */
function show(values: Float64Array, p: LogAndStreamProtocol): void {
  latest = values;
  const now = performance.now();
  if (now - shownAt < 100) return;
  shownAt = now;
  const body = table.tBodies[0]!;
  if (body.rows.length === 0) {
    for (const c of p.channels) {
      if (c.format !== Format.CALIBRATED) continue;
      const row = body.insertRow();
      row.insertCell().textContent = c.name;
      row.insertCell().className = "value";
      row.insertCell().textContent = c.units;
    }
    table.hidden = false;
  }
  let r = 0;
  p.channels.forEach((c, i) => {
    if (c.format === Format.CALIBRATED) body.rows[r++]!.cells[1]!.textContent = latest![i]!.toFixed(3);
  });
}

connectButton.addEventListener("click", async () => {
  const seconds = Number($<HTMLInputElement>("seconds").value) || 10;
  const rateTest = $<HTMLInputElement>("rate-test").checked;
  // ?name=Shimmer3R-2F31 offers only the devices whose names start so.
  const name = new URLSearchParams(location.search).get("name");
  let device: BluetoothDevice;
  try {
    device = await navigator.bluetooth.requestDevice(
      name ? { ...REQUEST_OPTIONS, filters: [{ namePrefix: name }] } : REQUEST_OPTIONS,
    );
  } catch (e) {
    log(`No device chosen: ${e instanceof Error ? e.message : String(e)}`);
    return;
  }
  connectButton.disabled = true;
  csvButton.disabled = true;
  stopButton.disabled = rateTest;
  table.tBodies[0]!.replaceChildren();
  table.hidden = true;
  rows = [];
  const stopper = new AbortController();
  stopButton.onclick = () => stopper.abort();
  const summary = new StreamSummary();
  try {
    const result = await runSession(lib, device, {
      seconds,
      rateTest,
      log,
      signal: stopper.signal,
      onSample: (values, p) => {
        if (rows.length === 0) header = p.channels.map((c) => `${c.name} (${c.format === Format.CALIBRATED ? "CAL" : "RAW"}, ${c.units})`);
        rows.push(values);
        summary.add(values, p);
        show(values, p);
      },
    });
    for (const line of summary.lines(result, seconds)) log(line);
    log(result.ok ? "Done." : `Failed: ${result.failure ?? "the session did not end in READY"}`);
  } catch (e) {
    log(`Failed: ${e instanceof Error ? e.message : String(e)}`);
  } finally {
    connectButton.disabled = false;
    stopButton.disabled = true;
    csvButton.disabled = rows.length === 0;
  }
});

csvButton.addEventListener("click", () => {
  const csv = [header.join(","), ...rows.map((r) => Array.from(r).join(","))].join("\n");
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([csv], { type: "text/csv" }));
  link.download = "logandstream.csv";
  link.click();
  URL.revokeObjectURL(link.href);
});
