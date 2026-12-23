# Shimmer Capture (Rust)

A Shimmer Capture page on this repository's library alone. It connects a Shimmer3R or a Shimmer3
over BLE (Web Bluetooth) or Bluetooth Classic (Web Serial), or over USB (Web Serial: a Shimmer3R's
USB-C port, or a Shimmer3 in its dock), which speaks the dock protocol. It shows the sensor, streams, plots,
records to CSV, starts and stops logging to the SD card, writes the sampling rate, edits and writes
the whole configuration (every sensor and setting the library lists, with its rules), shows and
writes each sensor's calibration at each range, reads and sets the device's clock, toggles the red
LED, reads the Bluetooth module and shows it by the library's label, reads and writes the device's
names (each previewed as the device will show it, with the platform that wrote the record) and arms
its reboot on disconnect, says whether the firmware has the event
markers and records audio, turns the event markers on and lists them as they arrive and draws them
on the plot, saves them as CSV, opens an event file, a WAV or a fingerprint file from disk, reads the
event channel's and the audio recorder's status, browses a Shimmer3R's SD card and
downloads its files
(verified, in the layout Consensys imports, or as the card lays them out with the event files, WAVs
and fingerprint files written beside them, then deleted from the card if asked), and runs the
data-rate (throughput) test, the factory self-test and a clock-drift measurement. The protocol, the decoding and the calibration are the
library's, built as WebAssembly, behind the TypeScript binding's host (`ShimmerSession` in
`src/logandstream/session.ts`, with `BleLink` in `src/ble.ts` and `SerialLink` in `src/serial.ts`; over USB,
`DockSession` in `src/logandstream/dockSession.ts` with `UsbSerialLink`; a base, `SmartDockSession` in
`src/smartdock/session.ts`). No other Shimmer code runs on the
page.

Over USB the page does what the dock protocol does: the sensor's identity (the MAC, the firmware,
the expansion board), the battery, the clock (read, set, the drift), the configuration (read, edited,
written), the names (read and written through the expansion board's memory), the factory self-test
and the Bluetooth module's version. What it cannot do (streaming and recording, the status, the
sampling-rate shortcut, the data-rate test, SD logging and the card, the calibration's writing (it shows
the configuration image's calibration, read-only), the red LED,
the reboot on disconnect, the event markers and the two statuses beside them, the module's update)
is greyed out, its tooltip saying why.

A docked unit gives its configuration and no calibrations; they are on its card, a drive on the
computer while docked. **Calibration file…** (Configure, over USB only; C ABI 49) gives the card's
`Calibration/calib_<the last four hex digits of the MAC>` to the configuration under edit
(`applyCalibrationDump`): the blocks of the ranges in use take the file's records, shown as an edit
like any other, and a range change then writes the unit's own calibration for the new range, not
the range's default. The log says how many records it took, or that the file is not this device's
calibration dump; a file not named for this unit is warned of, and taken all the same. The page
keeps the file and gives it again to each configuration it takes afresh (Revert, Read from device,
Load .bin); it writes nothing back to the card. Not yet run against a unit.

It is here to prove the library behind a real UI, and to replace the webBLEDemos JavaScript pages,
which are not replaced yet. shimmer-capture-web is a separate app, and this page does not have to
match it (`bindings/CAPTURE.md`, "A new feature in the library").

Since DEV-1542 the page also: starts and stops the stream and the SD log together;
holds the clock's Set while the sensor streams, logs or is finishing a stop, saying why; says why the
sensor would not log (docked, on USB power, no card, a card error, logging off in the configuration);
shows the battery as volts and percent, with a Refresh for the battery, status and clock and a read
interval of its own; sets the link's checksum mode and shows the frames it failed; pauses the plot;
asks for confirmation of what a configuration Write changes, and says where an Apply stopped; warns,
once per connection, of a Shimmer3 whose low-noise accelerometer still has the pre-2025 default
calibration; says what a browser cannot reach (iOS, Android's Classic pairing); toasts a recording
whose file stopped taking writes; reads Disconnect as Cancel while connecting; and, on `?factory=1`,
programs the board's SR number.

**Reconnecting.** When a BLE or Bluetooth Classic link drops without Disconnect being pressed, the
page reconnects to the same sensor with no chooser (the **Reconnect automatically if the link
drops** setting, on by default, remembered by the browser): a banner says which try it is, and how
long until the next, with a **Cancel** button (Disconnect reads Cancel meanwhile, and the connect
buttons are held). The tries are the library's `Reconnector`'s (driven by the page's own timers): 1 s after the drop, then 2, 4, 8
and every 15 s, each allowed 30 s, a BLE connect that never settles released by disconnecting the
device. Once the handshake is done the page reads the status and puts back what the library plans:
the stream (a stream and the SD log only if the log ended with the link), and a CSV recording that
was open, saved whole at the drop, goes on in a new file, held and saved at the end since the file
picker needs a click. With the recorded sensor (`?mock=1`), `capture.dropLink()` ends the link,
`capture.refuseTries(n)` makes the next n tries fail to open, and `&reconnectMs=50` shortens the
waits; `verify.mjs` drops the link mid-stream and mid-recording, cancels a reconnect, and turns the
setting off.

**The connection strip and the module.** A strip slides in at the top while the Sensor link card is
scrolled out of view, with the link pill, the sensor's name and battery, what it is doing (streaming,
SD logging, recording) and the reconnect's line while one runs. The Bluetooth module's version is read
as the sensor connects (over Bluetooth; over USB the dock has no such read), so the Sensor card shows
it without the button; a sensor that does not answer costs a warning in the log. It is shown by
the library's label (`IF820 v1.4.18.18`), and the log's line has the module's own text after it.
An image chosen for the module's update is shown with its size and its CRC-32, to check against the
CRC its source gives. Where a firmware update would allow the module's update, the reason it is
held ends `: update the firmware first`.

**The raw byte log.** Tick **Log raw bytes** under the event log to list every chunk written to the
sensor (TX) and read from it (RX) as lowercase hex, every byte, beside the log's other lines; the log's
**TX / RX** filter shows them alone, and Copy and Download are the log's. The tap is
`tapLink` (`src/linkTap.ts`), a wrapper on the session's link that is off until enabled; streaming
frames are counted, not printed, unless **include data packets** is ticked (a Shimmer3R at 1024 Hz
sends a thousand a second), and more than 100 lines a second are counted and said once. The log shows
the second each line arrived; the tap's chunks carry the millisecond.

**The configuration image.** The Configure tab ends with the working configuration as a hex view, 16
bytes to a row, the bytes that differ from the sensor's own marked. **Save .bin** writes the edit's
bytes to `Shimmer3R_<MAC4>_config_<time>.bin`; **Load .bin** takes a file of the same length in place of
the edit (another length is refused), to be edited and written like any other: nothing reaches the
sensor until Write, which asks. After a write the sensor's configuration is read back and compared with
what was written, apart from the MAC address and the configuration-file flag, which the firmware
rewrites; a banner says verified, or how many bytes differ and where the first is.

**The calibration file.** The Calibration tab's **Save to a file** keeps every calibration as the card
shows it (the one on screen with its edits) in a JSON file; **Load from a file** puts a file's
calibrations on the card in place of the sensor's, saying they are not written. Only Write reaches the
sensor, and for values from a file it asks first. This is not shimmer-capture-web's raw dump `.bin`:
the library does not hand out the dump's bytes (see `bindings/CAPTURE.md`, row 26).

**The configuration form.** The sensors are in groups (Inertial, Environment and power, Biophysical, ExG,
the two ADC groups), each saying how many are on. What the library's rules did to the edit (a sensor
turned off for a conflict, defaults applied) and what the bytes still break show as banners above the
grid. On a board with ExG, the ExG group is the ExG card (`bindings/CAPTURE.md`, "The ExG card"): Off,
or one mode, from the library's `exgModes` and `setExgMode`, which turns the others off (custom only
while the chips hold it); what the chips hold; the gain and the resolution;
under Advanced, the rest of the library's ExG settings and the two chips' register banks as hex, which
edit the same configuration. The grid leaves the ExG settings to the card. Under Rates, each enabled sensor's own rate
(`rateRows`) is set beside the sampling rate, and a slower one is marked; whether that is a fault is the
library's (the problems banner). A sensor the board does not carry is shown held, the library's reason
(`sensorUnavailable`) as its tooltip, and the settings the library holds back (the event channel's and
audio's until the device says it has them, the TCXO always) are listed under the settings with
`settingGate`'s reason (`bindings/CAPTURE.md`, row 21). `capture.useExgBoardForTest()` takes the recorded sensor's edit as an ECG/EMG/Resp board's, to
exercise the card; it has not been seen on a real ExG board.

**The SD card.** Over Bluetooth only. A sensor that cannot transfer files (a Shimmer3, or a Shimmer3R
before LogAndStream v1.01.011) is told so at connect, in shimmer-capture-web's words, one sentence per
cause, and the card's buttons are held with the reason beside them; `capture.setSdIdentityForTest()`
judges by another unit's identity, for the recorded sensor. A download that the link ended is logged
once by the library, then by the page, naming the file, the bytes held and that the unit dropped the
link while reading it (a damaged card or file can do this: the firmware drops the link when a card
read stalls). Resume needs the run, not the card's listing, so it works after the automatic
reconnect; `capture.dropSdDownloadAfter(bytes)` drops the link mid-download for a test. The recorded
sensor answers a read from the start of a file only, so a resumed download's end is not shown by
`verify.mjs`, only that Resume starts and asks from the bytes held.

## Running it

From `bindings/typescript`, with the module built (`cargo build --release --target
wasm32-unknown-unknown` at the repository's root):

```
npm ci
npm run example:capture       # builds the binding, then serves http://localhost:8129/
```

Open http://localhost:8129/ in Chrome or Edge, and connect a sensor:
- **Connect BLE:** the browser's chooser lists the Shimmers near the host.
- **Connect Bluetooth Classic:** pair the Shimmer with the computer first. The chooser then lists
  every serial port: Chrome on Windows does not say which ports offer Bluetooth's serial port
  profile, so the page cannot ask for those alone. Pick the sensor's, the outgoing port of its
  pairing. The computer makes the Bluetooth connection as the port opens, which can take some
  seconds.
- **Connect USB:** plug the Shimmer3R in by its USB-C cable, or dock the Shimmer3, and pick its
  serial port in the chooser (bindings/HOST.md, the USB link).
- **Connect base:** a Base6 or a Base15, in the Base card. The chooser lists the base's four
  ports (an FTDI FT4232H); pick its command port, channel B, the second of them. The base's
  version and slots show, each holding a Shimmer or empty, the routed one marked. **Select** or
  **With SD card** on a slot asks, the first time, for the Shimmer's UART, channel D, the fourth
  port; the slot is selected, left to settle (1.5 s, or 6 s with its SD card), and its Shimmer
  then appears as a docked device, with everything Connect USB gives. Selecting another slot ends
  that device first. **Release all slots** routes none (bindings/HOST.md, the base's link).

`?mock=1` adds **Connect (recorded)**, a sensor that answers from the conformance traces
(`TraceSensor`): a real Shimmer3R's side of a session (GSR+, recorded on LogAndStream v1.01.016 and
answering as v1.01.026, which has the event markers and audio recording, and on which the Bluetooth
module's update is offered; 51.2 Hz),
for trying the page with no hardware. Its first trace is `events_and_audio_view`, what the event
markers and audio view does; its SD card answers from `sd_card_browsed`, then
`sd_card_companions`, which adds the event files, WAVs and fingerprint files the firmware writes
beside the data. It answers what was recorded, nothing more. A
sampling-rate write therefore completes but reads back the recording's 51.2 Hz, every
configuration read back after the first write holds that view's settings (every press recorded,
the TTL input recorded, the audio fingerprint), and a stream
runs for the 12 s or so that were recorded. It also adds **Connect (recorded, USB)**, the same
sensor on USB, answering the dock protocol from `dock_capture_view`; and **Connect base
(recorded)**, a recorded Base6 answering its command port from `smart_dock_capture_view`, with that
sensor on USB in whichever slot is selected. `&factory=1` shows the SR number card, which is
factory work and not offered by default; `&stopLimitMs=3000` shortens how long the page waits, after
a stop, for the sensor to say it has stopped sensing (15 s otherwise; the recorded sensor only).
The recorded sensor is stateful (what is written to it, such as a configuration, an SR number or the
clock, reads back), so a check that writes to it puts it back for the checks after.

`serve.mjs` serves this folder as the site root, plus two paths that are not copies:
- `vendor/host-core/`: this checkout's own build, the binding's `dist/` (a folder per product family
  among its files: the page imports `index.js`, `logandstream.js`, `smartdock.js`, `capture.js`,
  `wasm.js` and `web.js`) and the core's `.wasm`;
- `traces/`: each trace by its file name, from `conformance/traces`'s family folders.

## What is where

| File | What it does |
|---|---|
| `index.html` | The page |
| `app.js` | The page's logic: a link, a `ShimmerSession`, and what it reports |
| `common/plot.js`, `theme.js`, `theme.css`, `ui-chrome.js` | The plot, the event log, the theme and the tabs |
| `common/vendor/chart.umd.min.js` | Chart.js 4.5.1, which the plot draws with |
| `serve.mjs` | The local server |
| `verify.mjs` | The page in a headless Chrome, against the recorded sensor |
| `hil.mjs` | The web HIL over Web Bluetooth and Bluetooth Classic |
| `hil-serial.mjs`, `hil-serial.test.mjs` | The web HIL over Web Serial, USB and a base; its offline tests |

The plot groups the library's channels into panels by their names, which are the Java
driver's (`Accel_LN_X`). The CSV's layout is chosen on the Record card: `as shimmer-capture-web`
(the default) writes that page's columns (`HostTime_ms`, `TIMESTAMP`, `TIMESTAMP_CAL`,
`Timestamp_Unix_CAL` when the sensor's clock was read before the stream, every `_RAW`, then every
`_CAL`, in its upper-case names) and `the library's` keeps the Java driver's names, each channel as a
`_CAL`/`_RAW` pair, with their units. It is remembered, and read when a recording starts.

## Not here yet

- **The SD card's files.** The library reads them (`SdDataFile`), but the page has no import yet.
- **Seen drawn: a Shimmer3R's high-g accelerometer and second magnetometer.** Each has a panel of its own
  (`Accel_HighG_*`, `Mag_Alt_*`); the recorded sensor's board has neither, so only the channel-to-panel
  rule is tested (`plot.test.mjs`).

## Verified

- **`verify.mjs`** drives every control against the recorded sensor, and CI runs it against this
  checkout's build. The controls are: connect and handshake (the firmware asked whether it has the
  event markers and records audio: yes to both), battery and status with its two audio flags, stream
  and plot, record a CSV and check its rows, stop, the event markers and audio view (Button Mode,
  Record TTL Input and Audio Recording set, the firmware's checks changing nothing, written and read
  back; a write that keeps raw audio asked about and declined, nothing written; the markers on, the
  inputs' state and a press and its release listed, none lost, and not drawn on the plot, which is
  not streaming; both statuses read; the markers off; the list saved as CSV; a file the library
  refuses, a WAV, a fingerprint file and an event file opened, the event file's records saved as
  CSV),
  write the rate, run the data-rate test, run the factory
  test (the chips pass, everything fails), configure (turn a sensor on, change a range, write,
  revert), show and write a calibration, start and stop SD logging and update the card's
  configuration file, read the names, write them (each previewed) and restore the stock ones, arm
  the reboot on disconnect, read the SD card down to a session, download its two files (verified, into the
  browser's own storage: `?sdFolder=private`; the view saying it left the session's 2 event files on
  the card) and delete them, then with Consensys backup layout off download another session's two
  files each with its event file, WAV and fingerprint file (eight, in that order, each verified, at
  its path on the card) and delete the eight and their folders under `data/`, `events/` and
  `audio/`, read and set the clock, toggle the red LED, read the
  Bluetooth module, measure and save the clock drift, then disconnect and connect again. DEV-1542
  adds: the clock held while the sensor logs and while a stop finishes, and the SD log's blockers
  from the sensor's status; the stream and the log started and stopped together; Refresh all and the
  battery's own interval; the checksum mode set to 2 bytes and back; the SR number's boards, the
  sensor's own filled in, one programmed and the recording's put back; a recording whose file fails
  (a toast, and the recording ends); the configuration Write's confirmation with its change list;
  and Cancel while connecting leaving no toast and no error. Over the
  recorded base: its version and slots, slot 1 selected and its Shimmer docked (what the dock
  protocol cannot do greyed out, its battery read), slot 2 selected with its SD card once slot 1's
  device has ended, then every slot released and the base disconnected. It fails on any uncaught exception or console error. To run it here:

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
Bluetooth and the PC's adapter, so no window opens. On a Mac, start the runner from Terminal: macOS
lets a process use Bluetooth only once the app that started it may, and it stops a Chrome started
from any other process as soon as Chrome asks for Bluetooth.

```
npm run hil:capture -- --unit Shimmer3R-2F31            # from bindings/typescript
npm run hil:capture -- --unit Shimmer3R-2F31 --items smoke.quick,link.reconnect_loop
npm run hil:capture -- --unit Shimmer3R-2F31 --seconds 20 --baseline-kibps 15
npm run hil:capture -- --unit Shimmer3R-2F31 --headed   # a Chrome window, not headless
```

**Over Bluetooth Classic** (Web Serial), the same items run on the unit's paired serial port.
Web Serial's port chooser has no DevTools answer, as `DeviceAccess` is for the BLE one. Chrome
keeps a Bluetooth port a person allowed for as long as that Chrome runs. It does not save it in the
profile, so it is gone once Chrome closes. While it lasts, the page's **Reconnect Bluetooth
Classic** opens the port again with no chooser. So the test keeps a bench Chrome running:

1. **Once per bench Chrome:** run with `--allow-classic`. It starts a Chrome window that outlives
   the test, on DevTools port 9345 (`--cdp` names another) and its own profile
   (`hil/out/web-chrome-profile`, or `--profile`). Press **Connect Bluetooth Classic** in it and
   pick the unit's port. The test waits for READY, disconnects and exits. Leave the window open,
   minimised if you like.
2. **Every run after that:** run with `--classic`. It attaches to the bench Chrome, runs in a tab
   of its own and closes only that tab. It stops at once if no bench Chrome is running.

Once that Chrome closes, or the PC restarts, allow the port again.

```
npm run hil:capture -- --unit Shimmer3-3E36 --allow-classic   # once, by hand
npm run hil:capture -- --unit Shimmer3-3E36 --classic
```

Allow one port per profile. Web Serial gives no device name, so with two allowed the page cannot
tell which is which, and the test refuses to guess. What Chrome delivered is counted beneath the
page for BLE only; over Bluetooth Classic the stream's note gives the gaps by the device's
timestamps.

It starts the example's server and Chrome itself, and runs the items in order. It prints PASS,
FAIL or NOT_COVERED for each and writes `hil/out/<time>-web/report.json` in the format every HIL
runner writes (`hil/SPEC.md`). It exits non-zero if anything failed. It reads what the page shows,
and the page's `capture` handle (`app.js`). A stream's figures come from `capture.recentSamples`,
a bounded buffer of the last samples' device timestamps, arrival times and accel, which the test
reads as the stream goes; it computes them itself, over the same interval, as `hil/SPEC.md` does.
Every link opens 8 s after the last one closed.

| Item | What it does | Fails when |
|---|---|---|
| `smoke.quick` | One link: connect, check battery, stream 5 s, stop, stream 5 s, stop, disconnect (`hil/SPEC.md`) | Battery is outside 3.0-4.5 V; either stream has over 20% loss, a repeated timestamp, a rate over 1% off, over 2 s silence or a discarded event; either stop fails |
| `link.reconnect_loop` | Connect, stream 5 s, stop and close, five times with an 8 s rest between links | A cycle does not connect, stream, stop or close; over 1% loss; a repeated timestamp; rate differs by over 1%; over 1 s silence; accel over 1 m/s² from 9.81; a discarded event |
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

An earlier web page, on the TypeScript implementation this library replaces, measured the same at
60 ms: 27-32 KB/s in the same Chrome, minutes apart.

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

**The firmware already asks.** The Shimmer3R asks for 7.5 ms with a 1 s supervision timeout
(`BLE_CONN_INTERVAL_1P25MS 6` in shimmer3r-firmware's `CYW20820.c`, in v1.01.018 to v1.01.023).
Through most of 2026-10-27 Windows did not apply that request to any link here.

Later the same day it did, with nothing asking on the host. Windows granted the device's 7.5 ms
and 1 s to Chrome's links, for this page and the earlier one alike:

| Unit | 60 ms (Windows' own) | 15 ms (an app's request) | 7.5 ms (the device's request) |
|---|---|---|---|
| Shimmer3R-2F31 | 17-32 KiB/s | 114.6, 116.2 KiB/s | 68.3 KiB/s (66.6 steady) |
| Shimmer3R-9A3F | not measured | 50.9-54.5 KiB/s | 62.9 KB/s (the earlier page) |

What changed is not known yet. Neither is how reliably Windows grants the request, nor whether
7.5 ms or 15 ms suits Windows better: 15 ms was faster on 2F31 and slower on 9A3F.

An earlier version of this page had `serve.mjs` make the 15 ms request on the page's behalf. It was
taken out, because a deployed page has no such server. Whatever the firmware's request gets is what
every web page gets.

Not yet covered:
- Bluetooth Classic with no person at all: the port has to be allowed by hand, once per bench
  Chrome.
- The sampling-rate write, which changes the unit's configuration.
- A CI runner with a radio.

## On hardware over Web Serial: USB and a base

`hil-serial.mjs` runs the page against a Shimmer on USB (a Shimmer3R's USB-C port, or a Shimmer3
in its dock), or a multi-slot base (a Base6 or a Base15), through Chrome's Web Serial. It drives the
page as `hil.mjs` does: it starts the server, opens the page in Chrome over the DevTools protocol,
clicks the page's own buttons and reads what it shows and its `capture` handle. It writes nothing to
a unit unless `--write` is given.

```
npm run hil:serial -- --transport usb --allow           # once per profile, by hand: pick the port
npm run hil:serial -- --transport usb --unit Shimmer3R-2F31
npm run hil:serial -- --transport usb --write           # opt-in: the configuration write and restore
npm run hil:serial -- --transport base --allow          # once per profile, by hand: pick B, then D
npm run hil:serial -- --transport base --slot 2         # the first held slot without --slot
npm run hil:serial -- --transport usb --mock            # no hardware: the recorded sensor on USB
npm run hil:serial -- --transport base --mock           # no hardware: the recorded Base6
```

**The port, allowed once.** Web Serial's chooser has no DevTools answer. So each transport has a
bench Chrome with its own profile (`hil/out/web-serial-usb-chrome-profile`, or `-base-`; `--profile`
names another), on its own DevTools port (9355 for USB, 9356 for a base; `--cdp`). The runner
starts it if it is not running, and leaves it running. With `--allow`, a person picks the ports in
it: for USB, **Connect USB** and the unit's port; for a base, **Connect base** and the command port
(channel B, the second), then a held slot's **Select** and the Shimmer's UART (channel D, the
fourth). A script the runner installs before the page's own records which of the profile's allowed
ports each pick was, and its USB vendor and product IDs, in `hil-serial-ports.json` in the profile.
Every later run answers the page's `requestPort` with the same ports, from
`navigator.serial.getPorts()`, with no chooser:

- **Over USB, the one pick answers every connect,** so `--write`'s reconnects open the same port.
  A base's two picks answer in turn.
- **A port whose USB IDs are not the ones `--allow` recorded is refused,** before the page opens it.
  `getPorts()` lists only the allowed ports that are plugged in, so plugging in another allowed
  device can move a pick's place onto it. A plan recorded before the IDs were is refused too.
- **The IDs cannot tell a dock's two ports apart:** both of an FTDI chip's ports carry the same
  ones, and Web Serial reports nothing else about a port. A newly started bench Chrome can list
  them in the other order, and a run would then open the dock's first port, which can hold a
  Shimmer3 stopped until it is undocked. So when a pick shares its IDs with another allowed port (a
  dock's two ports, or a base's four), `--allow` records the bench Chrome it was made in, and a run
  in any other Chrome (one started after a restart, or a plan recorded before this rule) stops
  before opening a port and says to allow the ports again. Keep the bench Chrome that `--allow`
  started running between a dock's runs. If the dock is unplugged and plugged in again, allow the
  ports again: Chrome may list them in the other order even in the same bench Chrome.

Chrome keeps a USB serial port's permission in the profile when the device has a USB serial number;
if a run says a pick is not among the ports the profile allows, or is not the port `--allow`
recorded, allow them again.

**The bench Chrome is the profile's own.** A run reuses the Chrome on its DevTools port only if the
runner started that Chrome with the same profile: it records the Chrome it starts in
`hil-serial-chrome.json` in the profile. A Chrome on the port that another `--profile`, or a
person, started holds another profile's ports, so a run there would open another unit: the run
refuses it, and says to close that Chrome or pass another `--cdp`.

**On a Mac, allow the ports from Terminal.** Chrome's port chooser lists Bluetooth serial ports as
well as USB ones, so opening it asks macOS for Bluetooth. macOS charges that to the app that started
the bench Chrome, and stops Chrome (a privacy abort) the moment the chooser opens when that app may
not use Bluetooth. Run `--allow` from Terminal, which may: the bench Chrome it starts is then
allowed too. Runs after it open no chooser.

**The unit's name.** Over USB, `--unit` names the unit in the report. `usb.connect` fails when the
name holds a group of four hex digits that is not the end of the MAC it reads ("Shimmer3R-3B67" on
a unit whose MAC ends EB67), so a run is never credited to another unit. A name with no such group
is not checked; with no `--unit`, the report names the unit by its MAC.

It prints PASS, FAIL or NOT_COVERED for each item, writes `hil/out/<time>-web-serial/report.json`
in the Python HIL's format (`hil/README.md`), with the units, their firmware and the commit, and
the page's own log beside it in `page-log.txt`, and
exits non-zero if anything failed. It rests 8 s between two links of its own, as the Python HIL
does.

| Item | What it does | Fails when |
|---|---|---|
| `usb.connect` | **Connect USB**: the dock protocol identifies the sensor | Not READY within 30 s; no identity, no MAC, or hardware that is not a Shimmer3 or Shimmer3R |
| `usb.reads` | Read battery, Read clock, Read the Bluetooth module's version; the configuration as the connect read it | A read does not finish within 10 s; the battery is outside 3.0-4.5 V; no module version; no configuration |
| `usb.greyed_out` | Every control the dock protocol cannot serve (streaming, status, the data-rate test, SD, calibration, the LED, the reboot, the event markers and the two statuses, the module's update) | One is enabled, or disabled without a title saying why |
| `usb.config_write` | **Opt-in (`--write`):** toggles `rtc_error_leds` in Configure and writes it, reads it back, writes the original back, then checks it on a fresh link after an 8 s rest, as the Python, C#, Swift and Java USB HILs do. If the link drops after the write, it cancels the page's own reconnect, connects again after 8 s, and checks the write there before restoring | A write does not finish; the setting toggles more than one byte; what is read back, after the write, the restore or on the fresh link, is not what was written |
| `base.connect` | **Connect base**: its version, its slot count and which slots hold a Shimmer | Not READY within 15 s; no identity; the occupancy is not one per slot; the page shows another number of slots |
| `base.select` | A held slot's **Select** (without its SD card): the base routes it, it settles, its Shimmer is connected as a docked device, and its battery is read | Not docked and READY within 30 s; the slot routed is not the one asked for; docked sooner than the 1.5 s settle; the battery is outside 3.0-4.5 V |
| `base.release` | **Release all slots** | The docked device does not end, or a slot is still routed |
| `web.page_errors` | Only when the page threw | Any uncaught exception |

The dock protocol cannot stream, so the Python HIL's streaming items (`smoke.quick`, `stream.rest`,
`stream.in_stream`, `link.reconnect_loop`) are reported `not_covered`, saying so, as are
`link.data_rate`, `classic.idle_start` and `config.sampling_rate`, which need a Bluetooth link: run
`hil.mjs` for those. A later item whose precondition failed is `not_covered` too.

**Without hardware**, `--mock` runs every item against the page's recorded sensor (`?mock=1`): the
recorded sensor on USB, and the recorded Base6 with that sensor in each slot. It uses a headless
Chrome of its own and no port, and writes its report to `hil/out/<time>-web-serial-mock/`. The
recording answers every configuration read with what was recorded, so with `--mock --write` the
write's steps all run but what is read back is noted, not checked. The arguments, the checks'
arithmetic, the report and the port picks have offline tests, run by `npm test`:

```
node --test examples/capture/hil-serial.test.mjs
```

Not yet:
- Telling a base's ports apart by more than their place in `getPorts()`: Web Serial gives a port's
  USB ids, but not its channel. If Chrome lists them in another order, `base.connect` fails on the
  wrong port; allow them again.
- `base.select` with the SD card, and every held slot in turn.
- A base's docked device's own items (`usb.reads`, `usb.greyed_out`) after `base.select`.
- Not run on hardware yet.
