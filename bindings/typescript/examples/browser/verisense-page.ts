/** The page in verisense.html: picks a Verisense with the browser's chooser, over BLE or USB, and runs
 * one connection to it (../verisense.ts). */

import { type Link } from "../../src/index.ts";
import { loadWasm } from "../../src/wasm.ts";
import {
  VerisenseBleLink,
  VerisenseUsbLink,
  allowedVerisensePorts,
  requestVerisense,
  requestVerisensePort,
} from "../../src/web.ts";
import { runVerisense } from "../verisense.ts";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;
const logEl = $<HTMLPreElement>("log");
const bleButton = $<HTMLButtonElement>("ble");
const usbButton = $<HTMLButtonElement>("usb");
const stopButton = $<HTMLButtonElement>("stop");
const resultEl = $<HTMLPreElement>("result");

const log = (line: string): void => {
  logEl.textContent += `${line}\n`;
  logEl.scrollTop = logEl.scrollHeight;
};

const lib = await loadWasm(fetch("/shimmer_host_core.wasm"));
log(`shimmer-host-core ${lib.version} (ABI ${lib.abiVersion}), as WebAssembly`);
const can = { ble: "bluetooth" in navigator, usb: "serial" in navigator };
if (!can.ble || !can.usb) log("This browser lacks Web Bluetooth or Web Serial: use Chrome or Edge on a computer.");
const idle = (): void => {
  bleButton.disabled = !can.ble;
  usbButton.disabled = !can.usb;
  stopButton.disabled = true;
};
idle();

async function run(choose: () => Promise<() => Link>): Promise<void> {
  resultEl.textContent = "";
  let makeLink: () => Link;
  try {
    makeLink = await choose();
  } catch (e) {
    log(`No device chosen: ${e instanceof Error ? e.message : String(e)}`);
    return;
  }
  bleButton.disabled = usbButton.disabled = true;
  stopButton.disabled = false;
  const stopper = new AbortController();
  stopButton.onclick = () => stopper.abort();
  const seconds = Number($<HTMLInputElement>("seconds").value);
  try {
    const result = await runVerisense(lib, makeLink, { seconds, log, signal: stopper.signal });
    log(result.ok ? "Done." : `Failed: ${result.failure ?? "the connection ended"}`);
    resultEl.textContent = JSON.stringify(result, null, 2);
  } finally {
    idle();
  }
}

bleButton.addEventListener("click", () =>
  run(async () => {
    // ?name=Verisense-00-E12345672F31 offers only the devices whose names start so.
    const device = await requestVerisense(new URLSearchParams(location.search).get("name") ?? undefined);
    return () => new VerisenseBleLink(device, { onRetry: (e, n) => log(`attempt ${n} to open the link failed (${String(e)}); again`) });
  }),
);

usbButton.addEventListener("click", () =>
  run(async () => {
    // One allowed before is opened with no chooser.
    const [allowed] = await allowedVerisensePorts();
    const port = allowed ?? (await requestVerisensePort());
    return () => new VerisenseUsbLink(port);
  }),
);
