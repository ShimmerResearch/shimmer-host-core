# Shimmer Capture (Rust)

A Shimmer Capture page on this repository's library alone: connect a Shimmer3R or a Shimmer3
over Web Bluetooth, see the sensor, stream, plot, record to CSV, write the sampling rate and run
the data-rate test. The protocol, the decoding and the calibration are the library's, built as
WebAssembly, behind the TypeScript binding's host (`ShimmerSession` and `openBleLink`, in
`src/ble.ts`). No other Shimmer code runs on the page.

It is here to prove the library behind a real UI, and is a candidate to replace the
JavaScript pages (webBLEDemos, Shimmer Capture), which are not replaced yet.

## Running it

From `bindings/typescript`, with the module built (`cargo build --release --target
wasm32-unknown-unknown` at the repository's root):

```
npm ci
npm run example:capture       # builds the binding, then serves http://localhost:8129/
```

Open http://localhost:8129/ in Chrome or Edge, and press **Connect BLE**: the browser's chooser
lists the Shimmers near the host.

`?mock=1` adds **Connect (recorded)**, a sensor that answers from the conformance traces
(`TraceSensor`): a real Shimmer3R's side of a session (GSR+, LogAndStream v1.01.016, 51.2 Hz),
for trying the page with no hardware. It answers what was recorded, nothing more. A
sampling-rate write therefore completes but reads back the recording's 51.2 Hz, and a stream
runs for the 12 s or so that were recorded.

`serve.mjs` serves this folder as the site root, plus two paths that are not copies:
- `vendor/logandstream/`: this checkout's own build, the binding's `dist/` and the core's `.wasm`;
- `traces/`: `conformance/traces`.

## What is where

| File | What it does |
|---|---|
| `index.html` | The page |
| `app.js` | The page's logic: a link, a `ShimmerSession`, and what it reports |
| `common/plot.js`, `theme.js`, `theme.css`, `ui-chrome.js` | The plot, the event log, the theme and the tabs |
| `common/vendor/chart.umd.min.js` | Chart.js 4.5.1, which the plot draws with |
| `serve.mjs` | The local server |
| `verify.mjs` | The page in a headless Chrome, against the recorded sensor |

The plot groups the library's channels into panels by their names, which are the Java
driver's (`Accel_LN_X`), and the CSV keeps those names with their formats and units.

## Not here yet

- **Configuration** beyond the sampling rate: sensors, ranges, calibration, device names. The
  library does not write them yet (DEV-1256).
- **Bluetooth Classic.** Web Bluetooth is BLE only. Web Serial could carry Classic, over the paired
  device's serial port, through the same `ShimmerSession` once a `Link` is written for it.
- **The SD card's files.** The library reads them (`SdDataFile`), but the page has no import yet.
- **A Shimmer3R's high-g accelerometer and second magnetometer**, which the library does not
  decode yet. Its ExG channels land on the plot's "other" panel.

## Verified

- **`verify.mjs`** drives every control against the recorded sensor, and CI runs it against this
  checkout's build. The controls are: connect and handshake, battery and status, stream and plot,
  record a CSV and check its rows, stop, write the rate, run the data-rate test, then disconnect
  and connect again. It fails on any uncaught exception or console error. To run it here:

  ```
  node examples/capture/serve.mjs
  chrome --headless=new --remote-debugging-port=9333 --user-data-dir=<scratch dir> about:blank
  node examples/capture/verify.mjs 9333
  ```

- **On hardware:** not yet.
