# Shimmer Capture, streaming through the core

A copy of [Shimmer Capture](https://github.com/ShimmerResearch/shimmer-capture-web), the public
web page that configures, streams, plots and records a Shimmer3R, with its stream moved onto
this repository's library. It is here for testing the library behind a full UI, before the
public page changes.

The page was copied from shimmer-capture-web at `64eb7d6`, with the changes of its local
branch `DEV-1134_logandstream_streaming` (`3b64eca`, not pushed). Those changes are:
`common/core-stream.js`, the `?core=rust` path in `index.html`, the mock's CRC reset in
`common/dev/mock-shimmer3r.js`, and the core's checks in `common/dev/verify.mjs`. Everything
else is the public page, unchanged, and keeps its own documentation there.

## Running it

From `bindings/typescript`, with the module built (`cargo build --release --target
wasm32-unknown-unknown` at the repository's root):

```
npm ci
npm run example:capture       # builds the binding, then serves http://localhost:8129/
```

Open http://localhost:8129/ in Chrome or Edge, and connect over BLE or Classic Bluetooth.
`?mock=1` adds a scripted sensor, for trying it with no hardware.

`serve.mjs` serves this folder as the site root, and `vendor/logandstream/` from this
checkout's own build: the binding's `dist/` and the core's `.wasm`, never a copy. It also turns
the core on: an address with no `core` gets `?core=rust`. `?core=sdk` streams through the SDK,
as the public page does, which is the comparison to make.

## What goes through the core

**Start stream** hands the link to the core for the stream:
1. The SDK client disconnects.
2. The core opens the same transport, runs its own handshake and streams.
3. On **Stop stream** it stops and closes the link.
4. The SDK reconnects and reads the sensor again, as after any connect.

The core's samples become the SDK's `ObjectCluster`s, under the SDK's channel names
(`common/core-stream.js` maps the Java driver's names, which the core uses). So the plot, the
statistics strip and the CSV recorder work unchanged. The event log shows each step on lines
that start `core:`.

Everything else on the page stays with the SDK: configuration, calibration, the SD card, device
names, the self-test and the module update. So do a stream with SD logging, and anything over
USB, which the core does not do.

Known gaps:
- **The time cost:** each stream costs a handshake at each end. On a Shimmer3R over BLE, about
  5 s from the SDK letting go to the core streaming, and about 4 s back.
- **Channels:** the core does not decode a Shimmer3R's high-g accelerometer or second
  magnetometer yet, and its ExG channels land on the plot's "other" panel.

## Verified

- **`common/dev/verify.mjs`** drives the page in headless Chrome against the mock: the public
  page's 323 checks, and 4 that stream through the core, hand the link back and stream through
  the SDK again. CI runs it against this checkout's build.

  To run it here:

  ```
  CAPTURE_CORE_DEFAULT=off node examples/capture/serve.mjs
  chrome --headless=new --remote-debugging-port=9333 --user-data-dir=<scratch dir>
  node examples/capture/common/dev/verify.mjs 9333
  ```

- **On a Shimmer3R over BLE** (v1.01.022, 256 Hz), from Node, with the SDK client and
  `core-stream.js` over a real link:
  - the core streamed 1,246 frames in 5 s;
  - afterwards the SDK's own stream gave 730 frames in 3 s, none failing their CRC. So the
    firmware drops the core's link CRC at the disconnect, as the hand-back relies on.

  That was before the page ran in a browser on hardware: see below.

## On hardware: the web HIL (DEV-1345)

`common/dev/hil.mjs` runs the page against a real Shimmer3R, through Chrome's own Web Bluetooth.
Web Bluetooth connects only once a person picks the device in Chrome's chooser, so the test
answers the chooser over the DevTools protocol instead: `DeviceAccess.deviceRequestPrompted`
lists the devices it found, and `DeviceAccess.selectPrompt` picks the unit named. Headless Chrome
on Windows has Web Bluetooth and the PC's adapter, so no window opens.

```
npm run hil:capture -- --unit Shimmer3R-2F31            # from bindings/typescript
npm run hil:capture -- --unit Shimmer3R-2F31 --seconds 20 --baseline-kbps 20
```

It starts the example's server and Chrome itself. It runs the items in order, prints PASS, FAIL
or NOT_COVERED for each, and writes `hil/out/<time>-web/report.json` in the format of the
Python HIL (`hil/README.md`). It exits non-zero if anything failed.

| Item | What it does | Fails when |
|---|---|---|
| `web.connect` | Connect BLE, the unit picked in the chooser | The chooser does not list the unit within 30 s, or the page does not identify it within 60 s |
| `web.stream_core` | Start stream: the link handed to the core, `--seconds` of stream | Loss over 1 %, by the stats strip; the rate more than 1 % off the configured one; under 90 % of the frames due |
| `web.hand_back` | Stop stream: the link given back, the SDK reading the unit again | The SDK does not have the link within 60 s, or the page reports a lost link |
| `web.data_rate` | The page's throughput test, through the SDK, on the link it took back | No figure; under 90 % of `--baseline-kbps`, when given |
| `web.reconnect` | Disconnect, an 8 s rest, then Connect BLE again | The chooser or the connect fails |
| `web.stream_sdk` | The same stream through the SDK (`?core=sdk`), for comparison | As `web.stream_core` |

A later item whose precondition failed is NOT_COVERED rather than failed.

**The bench.** The unit and the PC's one Bluetooth adapter are shared with the other HILs, so
claim them first. The test never asks the page to log to, read or clear the unit's SD card: a
unit's card can hold someone's own recordings.

**What it has found.** Its first run found the hand-over's race. Web Bluetooth's disconnect
returns before the link is down, so a link reopened 2 s later failed its service discovery
("GATT Server is disconnected"). And the SDK's failed attempt at the hand-back tore the page's
session down. On 2F31 the link accepts the next connection about 7 s after a disconnect. Hence
the 5 s settle in `common/core-stream.js`, and the disconnect callback held aside while the
hand-back retries.

**Results** on 2F31 (Shimmer3R GSR+ SR48-8-1, LogAndStream v1.01.022, 256 Hz), Chrome 156
headless on Windows 11, 2026-10-27, all six items passing:
- **Through the core:** 2,461 frames in 10 s, 0.0 % loss.
- **Through the SDK:** 2,358 frames, 0.0 % loss.
- **The hand-over:** each direction takes about 8.5 s.
- **The throughput test:** 21.3 KB/s.

Not yet covered: Classic Bluetooth over Web Serial, whose port picker needs its own answer;
a Shimmer3; and a CI runner with a radio.
