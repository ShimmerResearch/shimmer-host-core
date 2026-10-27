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

## The link speed

The page asks for the BLE link setting with the best throughput, and shows what the link runs
at. The Sensor link card's **Link now** line gives the connection interval, the PHY, the MTU and
the supervision timeout. **Link speed** chooses between two settings:
- **Fast** (the default): Windows' throughput-optimized setting, a 15 ms interval.
- **Windows' choice:** whatever Windows picks.

A web page can neither read nor set these: Web Bluetooth has no call for either. Left to itself,
Windows gives Chrome's links 45-60 ms. That caps a Shimmer3R at about 30 KiB/s, where 15 ms gives
about 115. And at 60 ms a Shimmer3 streaming at 256 Hz drops samples (see the web HIL's results
below).

So `serve.mjs` does it on the page's behalf, on Windows 11. `/link/` runs `link-helper.ps1`, which
finds the connected Shimmer by its name and asks Windows for the throughput-optimized parameters
(`RequestPreferredConnectionParameters`), as the Python host does for itself. It also reads the link
back (`GetConnectionParameters`, `GetConnectionPhy`, the GATT session's MTU).

It follows these rules:
- **After the handshake:** the page asks only once the device is READY. A request during service
  discovery stopped Chrome opening a Shimmer3's link.
- **Released before disconnecting:** a request held keeps Windows' link up after the page has let
  it go.
- **Not for a Shimmer3's data-rate test:** the page goes back to Windows' choice for that test, and
  to Fast after it. The Shimmer3's RN4678 drops the link in that test at 15 ms, as it does on
  Android.

Where the page cannot reach the helper, the card says so: on another OS, or with the page served by
anything else. A page served from the web never has it.

## What is where

| File | What it does |
|---|---|
| `index.html` | The page |
| `app.js` | The page's logic: a link, a `ShimmerSession`, and what it reports |
| `common/plot.js`, `theme.js`, `theme.css`, `ui-chrome.js` | The plot, the event log, the theme and the tabs |
| `common/vendor/chart.umd.min.js` | Chart.js 4.5.1, which the plot draws with |
| `serve.mjs` | The local server, and on Windows the link's settings (`/link/`) |
| `link-helper.ps1` | Asks Windows for the link's settings on the page's behalf, and reads them |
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

- **On hardware:** the web HIL, below.

## On hardware: the web HIL (DEV-1345)

`hil.mjs` runs the page against a real unit, through Chrome's own Web Bluetooth. Web Bluetooth
connects only once a person picks the device in Chrome's chooser, so the test answers the chooser
over the DevTools protocol instead. `DeviceAccess.deviceRequestPrompted` lists the devices it
found, and `DeviceAccess.selectPrompt` picks the unit named. Headless Chrome on Windows has Web
Bluetooth and the PC's adapter, so no window opens.

```
npm run hil:capture -- --unit Shimmer3R-2F31            # from bindings/typescript
npm run hil:capture -- --unit Shimmer3R-2F31 --seconds 20 --baseline-kibps 15
npm run hil:capture -- --unit Shimmer3R-2F31 --headed   # a Chrome window, not headless
```

It starts the example's server and Chrome itself, and runs the items in order. It prints PASS,
FAIL or NOT_COVERED for each and writes `hil/out/<time>-web/report.json` in the format of the
Python HIL (`hil/README.md`). It exits non-zero if anything failed. It reads what the page shows,
and the page's `capture` handle (`app.js`).

| Item | What it does | Fails when |
|---|---|---|
| `web.connect` | Connect BLE, the unit picked in the chooser | The chooser does not list the unit within 30 s, or the handshake does not finish within 60 s |
| `web.battery_status` | Read battery, then Read status | No battery reading or no status within 10 s |
| `web.stream` | Start stream, then `--seconds` of it. Its note accounts for the bytes: what Chrome delivered, counted beneath the page's code, against the samples decoded; and where samples went missing by the device's timestamps (`capture.gaps`) | The samples arrive more than 2 % off the configured rate; under 99 % of the samples due received (the library's `Packet_Reception_Rate_Trial`, by the device's timestamps); anything discarded |
| `web.stop` | Stop stream | Not READY within 10 s |
| `web.data_rate` | The firmware's throughput test, 5 s. Its note gives the average (the library's, as every host reports it), the steady rate from 1 s in, and the bytes and notifications Chrome delivered | Not complete; under 90 % of `--baseline-kibps`, when given |
| `web.reconnect` | Disconnect, an 8 s rest, then Connect BLE again | The chooser or the handshake fails |
| `web.page_errors` | Only when the page threw | Any uncaught exception |

A later item whose precondition failed is NOT_COVERED rather than failed.

**The bench.** The unit and the PC's one Bluetooth adapter are shared with the other HILs, so
claim them first. The page has no SD card controls, and the test writes no configuration: the
unit is left as it was found.

**Results**, Chrome 156 headless on Windows 11, 2026-10-27.

**Shimmer3R-2F31** (GSR+ SR48-8-1, LogAndStream v1.01.022, 256 Hz, 9-byte packets), four runs:
- **Three runs passed all six items.** The first passed five: `web.stream` failed at 244.1 Hz,
  with 100.0 % received and nothing discarded. The samples arrived in order, but slower than the
  unit made them, so the stream fell behind. That is not explained yet. The stream needs about
  2.8 KiB/s, well under what the link carried.
- **Start and stop:** STREAMING 289-343 ms after Start, and READY 255-265 ms after Stop.
- **Connect:** READY 3.7-4.0 s after the click, including the chooser and the handshake. The same
  again after an 8 s rest, with no failed attempts to open the link.
- **The data-rate test:** 11.4, 18.9, 19.8 and 20.7 KiB/s, with no packets missing.
- **The stream:** 253.8, 255.4 and 255.4 Hz in the passing runs, 100.0 % received.

**Shimmer3-3E36** (GSR+ SR48-4-2, LogAndStream v1.01.007, an RN4678 module, 256 Hz), two runs:
- **Five items passed in each.** `web.stream` failed in both, on loss by the device's timestamps:
  - over 10 s: 246.2 Hz, 96.6 % received;
  - over 20 s: 252.6 Hz, 98.5 % received.

  Nothing was discarded. About 80 samples went missing in each. The cause is the connection
  interval: see below.
- **`web.stop`** was not run, as it needs `web.stream`. But `web.data_rate` stopped the stream
  first, and the unit was READY again.
- **The data-rate test:** 6.8 and 5.3 KiB/s. Through bleak it was 5.3 KiB/s.
- **Connect:** READY 4.7 and 7.8 s after the click. After an 8 s rest: 4.9 and 2.6 s.

### The connection interval Windows gives Chrome

**Chrome's links are slow because of the connection interval Windows chooses.** Neither Chrome nor
our code is the cause. A web page cannot ask for an interval: Web Bluetooth has no call for it.
- **Chrome's interval:** Windows gives its links 45-60 ms once the services are found.
- **The Python host's interval:** `bindings/python/examples/capture/links.py` asks Windows 11 for
  its throughput-optimized parameters (15 ms) and holds the request while connected.

All of the following was read from the live link through WinRT on 2026-10-27
(`BluetoothLEDevice.GetConnectionParameters` and `GetConnectionPhy`), and checked by having a helper
process make the same request while Chrome held the link.

**Shimmer3R-2F31.** On 2M PHY with MTU 517, the interval decides the throughput:

| Chrome's link | Data-rate test |
|---|---|
| Windows' default, 60 ms | 17-32 KiB/s |
| With a helper asking for 15 ms | 114.6 and 116.2 KiB/s |
| bleak, through the Python host | 108-115 KiB/s |

The page and the SDK measured the same at 60 ms: shimmer-web-sdk's page gave 27-32 KB/s in the
same Chrome, minutes apart.

**Shimmer3-3E36.** On 1M PHY, its RN4678 sends about one notification of up to 154 bytes per
connection event. At 256 Hz this stream makes 2,816 bytes a second:
- **45 ms:** an event's worth is 127 bytes, which fits.
- **60 ms:** it is 169 bytes, which does not. The unit falls behind and drops whole blocks of
  about an interval's worth (gaps of 16, 32, 47 and 78 samples).

| Host | Interval during the stream | Received |
|---|---|---|
| Chrome | 45 ms | 100 % |
| Chrome | 60 ms | 77.0 %, and 100 % |
| Chrome, with a helper asking for 15 ms | 15 ms | 100 % |
| Python | 15 ms | 100 % |

Every byte Chrome delivered became samples, so the missing samples never reached the page. 15 ms
has two costs on this unit:
- **Connecting:** a request that landed during Chrome's service discovery stopped Chrome opening the
  link.
- **The data-rate test:** at 15 ms the link dropped within 2 s, as it does on Android (see
  `bindings/android/README.md`). Streaming at 15 ms is fine.

**The fix that would reach a browser is in the firmware.** A device can ask for an interval itself
once connected, whatever host it is connected to. Whether Windows grants a request to Chrome's link
is untested.
- **Shimmer3R:** asking for 15 ms.
- **Shimmer3:** something longer, such as 30 ms, given its data-rate failure at 15 ms.

Not yet covered: Bluetooth Classic over Web Serial, whose port picker needs its own answer; the
sampling-rate write, which changes the unit's configuration; and a CI runner with a radio.
