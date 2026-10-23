# The TypeScript binding

The Shimmer LogAndStream protocol and device model, and the SD data file reader, from the core
built as WebAssembly: for browsers, workers and Node. The module needs no imports, so the same
`shimmer_logandstream.wasm` runs everywhere. The API is the Python binding's, in TypeScript's
spelling: `LogAndStreamProtocol`, `SdDataFile`, the same events and the same values.

```ts
import { EventType, LogAndStream, State } from "@shimmerresearch/logandstream";

const lib = await LogAndStream.load(fetch("shimmer_logandstream.wasm")); // Node: readFile(path)
const p = lib.protocol();
let out = p.connect();              // once the link is open
out = p.receive(notification);      // every chunk of bytes from the device
out = p.tick();                     // when p.nextDeadline is due
// out.writes: send each to the device, in order; out.events: states, samples, errors
for (const e of out.events) {
  if (e.type === EventType.SAMPLE) console.log(e.values[p.channelIndex("Accel_LN_X")]);
}
p.close();
```

The transport and the clocks are the host's, as in every binding: nothing here waits, starts a
timer or calls back. `Event` is a union on `type`, so TypeScript knows which fields each kind has.
`State`, `EventType` and `Format` are plain objects of the C ABI's numbers (`nameOf(State, s)`
gives a name). Writes come out as their own copies, ready for `writeValueWithoutResponse`.

A file the firmware logged to its SD card:

```ts
const f = lib.sdDataFile();
for (const chunk of chunks) for (const e of f.receive(chunk)) { /* INITIALISED, SAMPLE, DISCARDED */ }
f.finish();   // a file this library does not read throws SdDataFileError
f.close();
```

## Build and test

From the repository's root, the module; then here:

```
cargo build --release --target wasm32-unknown-unknown

cd bindings/typescript
npm ci
npm run typecheck
npm test          # every conformance trace through this API, and the API itself
npm run build     # dist/: the package, JavaScript with its type declarations
```

The tests run the TypeScript directly (Node 22.18 or later), against
`target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm`, or the file
`SHIMMER_LOGANDSTREAM_WASM` names. Each replays every trace in `conformance/traces` and must
reproduce it exactly, as every binding does.

## The example: streaming over Web Bluetooth

`examples/shimmer-ble.ts` is a whole host for a Shimmer3 or Shimmer3R over Web Bluetooth, in
under three hundred lines. It is driven by the link rather than a loop: each notification goes to
`receive()` as it arrives, each call's writes go out one at a time in order, and `tick()` runs when
the next deadline is due. It finds the device's serial service by its UUID, not by its name.
`examples/browser/` is a page around it: connect with the browser's chooser, stream for a time
or run the data-rate test, see the calibrated values, and save the samples as CSV.

```
npm run example:browser       # then open http://localhost:8080/browser/ in Chrome or Edge
```

`?name=Shimmer3R-2F31` on the page's address offers only the devices whose names start so.

On hardware: the example's host has streamed a Shimmer3R (LogAndStream v1.01.022, 256 Hz) over
BLE for 10 s with no samples missing, and run its data-rate test at 76.6 KiB/s. That ran in Node,
over bleak, because Node has no Web Bluetooth of its own: the `webbluetooth` package's 7.x
releases are missing a file, and 6.6.0 on Windows reports no names and cannot write to the
Shimmer3R. It has not yet run from a browser on hardware, nor with a Shimmer3.

## Shimmer Capture, through the core

`examples/capture/` is a copy of the public Shimmer Capture page with its stream moved onto
this binding: Start stream hands the link to the core, and the SDK takes it back after. It is
for testing the library behind a full UI before the public page changes. See its README.

```
npm run example:capture       # then open http://localhost:8129/
```
