# The TypeScript binding on React Native: the design

**Status:** proposed, for review. A spike decides the one open question (below) before code.

Customers building iOS and Android apps in React Native, with Expo or without, use the same library
as every other binding, through the same TypeScript API as the web: `ShimmerSession`,
`Configuration`, `SdDataFile`, the recorded sensor and the types, each meeting `bindings/HOST.md`.
What is new on React Native is only what has to be: how the core is loaded, and the BLE link.

## What stands in the way today

1. **The engine.** The binding runs the core as WebAssembly (`src/library.ts`), and its classes
   (`protocol.ts`, `configuration.ts`, `sdDataFile.ts`) call the module's exports with pointers into
   its memory. Hermes, React Native's engine, has not been confirmed to run WebAssembly: React
   Native 0.84's release post says nothing of it, and only a third-party summary says support is
   "landing".
2. **The transport.** The links are Web Bluetooth and Web Serial, which a phone's app does not have.
3. **The package.** One npm package, for browsers and Node.

`shimmer-web-sdk` met the second already: its clients take a `ShimmerTransport`, and its README tells
React Native users to inject one over `react-native-ble-plx`. It never had the first, being written
in TypeScript, but it is one of the parallel implementations this library is replacing.

## Decision 1: the engine, settled by a spike

**Spike S1** (on a Mac, the Android emulator, no Bluetooth): a fresh app on the current Expo SDK and
React Native. Does `typeof WebAssembly` give `"object"`; does `shimmer_logandstream.wasm` instantiate;
do the conformance traces replay through the existing classes, identically; and how fast (packets
decoded a second, against the 1,024 Hz × three devices a customer may stream)?

- **A. WebAssembly runs, at speed:** the same `.wasm` on React Native, no native code for the core.
  Only the link is native (through `react-native-ble-plx`). The binding is unchanged but for the link.
- **B. It does not:** a `Core` interface between the classes and the engine, with two
  implementations: today's WebAssembly one, and a native module that calls the C ABI.

`Core` is the C ABI one to one, with values where it has pointers:

```ts
interface Core {
  abiVersion(): number;
  version(): string;
  protocolNew(): Handle;
  protocolFree(p: Handle): void;
  connect(p: Handle, monotonicMs: number, wallMs: number): number;
  receive(p: Handle, data: Uint8Array, monotonicMs: number, wallMs: number): number;
  // ... every input call of the header, the same way
  nextWrite(p: Handle): Uint8Array | null;
  nextEvent(p: Handle): number;
  eventText(p: Handle): string | null;
  eventValues(p: Handle): Float64Array;
  eventPacket(p: Handle): Uint8Array | null;
  // ... the queries, Configuration's calls and SdDataFile's, the same way
}
```

Times are numbers (milliseconds, well inside 2^53), not BigInts, so that neither engine converts.
The pointer work in today's `library.ts` (`withBytes`, `bytes`, `text`, `doubles`, the scratch word)
moves into the WebAssembly implementation, and the native module does the same in C++. The classes
then call `Core` and never see memory. The native module is a C++ Turbo Module (JSI), one source for
iOS and Android, from `create-react-native-library`'s template, so it works in Expo development
builds and in apps without Expo alike (not in Expo Go, which no app with native code runs in; a BLE
app needs a development build anyway). It links the core as the XCFramework on iOS
(`bindings/swift/build-xcframework.sh`) and as a shared library per ABI on Android (cargo-ndk, as
the AAR is built).

## Decision 2: the transport, `react-native-ble-plx`

A link meeting `HOST.md` over `react-native-ble-plx`, the BLE library React Native apps commonly use,
with the New Architecture and an Expo config plugin:

- The serial service found among the device's services: `HOST.md`'s table, the same as every binding.
- MTU 517 asked for on Android (iOS settles it itself); writes without response, cut to the MTU's
  payload; notifications on the data characteristic; CYSPP's RX flow subscribed to, best effort.
- `ble-plx` hands notifications over as base64 strings: decoded once, into a `Uint8Array`, in the
  link.
- Permissions: Android's `BLUETOOTH_SCAN` and `BLUETOOTH_CONNECT` (location before Android 12), iOS's
  Bluetooth usage description; set by the config plugin in an Expo app, by hand otherwise.
- Bluetooth Classic is not in the first version: iOS has none, and Android's needs a native module of
  its own (RFCOMM). An open question below.

## Decision 3: the packages

| Package | What is in it |
|---|---|
| `@shimmerresearch/logandstream` | What every platform shares: the types, `LogAndStreamProtocol`, `ShimmerSession`, `Configuration`, `SdDataFile`, `Link`, `TraceSensor` (and `Core`, with B). The WebAssembly engine and the web links behind their own entry points (`/wasm`, `/web`), so that a React Native bundle does not carry them |
| `@shimmerresearch/logandstream-react-native` | The `ble-plx` link and its config plugin (and, with B, the native module and the core's libraries). Depends on the first; `react-native` and `react-native-ble-plx` as peer dependencies |

An example app, `examples/react-native`, is Shimmer Capture as `bindings/CAPTURE.md` defines it, in
React Native components.

## Decision 4: where the host runs

In JavaScript: the shared `ShimmerSession`, calling the core synchronously (WebAssembly, or the Turbo
Module's JSI calls), on the JS thread with the UI. It keeps one host for web and phones. The risk is
throughput: a Shimmer3R's data-rate test carries up to ~100 KiB/s over BLE, `ble-plx` hands it over
in base64, and several devices may stream while a plot draws. **Spike S2** (on an Android phone, a
real Shimmer3R) measures it: the data-rate test against the browser's figure, and two devices at
512 Hz with the plot drawing, none missing. If it does not hold, the loop moves to native code behind
the same TypeScript API, in a design of its own.

## How it is checked

- The shared code, in Node, as now: every trace through the WebAssembly engine (`npm test`), the
  capture page (`verify.mjs`), and the web HIL.
- With B, the native engine: the example app, in a test mode, replays every trace through the native
  module and runs `CAPTURE.md`'s check against the recorded sensor; CI runs it on the Android
  emulator, as the AAR's traces are run now. The iOS Simulator follows.
- Over BLE: the same check on a phone against real units, by hand at first.

## The plan

1. This design, reviewed.
2. **S1** on the emulator. It decides A or B.
3. The binding to `HOST.md`'s link (`open` on the link), and with B the `Core` seam: no change in
   behaviour, shown by `npm test`, `verify.mjs` and the web HIL.
4. The React Native package: the link, and with B the native module; the traces on the emulator in
   CI.
5. **S2** on an Android phone: BLE and throughput.
6. Shimmer Capture on React Native, to `CAPTURE.md`.
7. iOS: the Simulator, then an iPhone.
8. Publishing.

## Open questions

- **Where customers install it from.** `shimmer-web-sdk` is published to GitHub Packages, which asks
  for a GitHub login even to install; customers outside the organisation would need the public npm
  registry.
- **The oldest versions supported.** React Native 0.82 or later is the New Architecture only, which
  `ble-plx` and a Turbo Module both assume; Expo SDK 55 or later. Android 7 as the AAR, or later; iOS
  as React Native's own minimum.
- **Bluetooth Classic on Android:** whether customers need it.
- **Streaming in the background** (iOS's Bluetooth background mode; an Android foreground service).
