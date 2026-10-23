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

  The page itself has not yet run in a browser on hardware, nor with a Shimmer3.
