# The TypeScript binding on React Native: the design

**Status:** in progress. The engine is in: a native module (Decision 1), on Android and iOS; the
link and Shimmer Capture are in; S2 on a phone and publishing are to come (the plan, below).

Customers building iOS and Android apps in React Native, with Expo or without, use the same library
as every other binding, through the same TypeScript API as the web: `ShimmerSession`,
`Configuration`, `SdDataFile`, the recorded sensor and the types, each meeting `bindings/HOST.md`.
What is new on React Native is only what has to be: how the core is loaded, and the BLE link.

## What stands in the way today

1. **The engine.** The binding ran the core only as WebAssembly, and its classes (`protocol.ts`,
   `configuration.ts`, `sdDataFile.ts`) called the module's exports with pointers into its memory.
   Hermes, React Native's engine, does not run WebAssembly (spike S1, below). The classes now call a
   `Core` (step 3 of the plan), and the native one is `react-native/` (step 4).
2. **The transport.** The links are Web Bluetooth and Web Serial, which a phone's app does not have.
3. **The package.** One npm package, for browsers and Node. Its entry points now keep the
   WebAssembly engine and the web links apart from what every platform shares (Decision 3); the
   React Native package is still to come.

The TypeScript implementation this library is replacing met the second already: its clients take
a transport, and its README tells React Native users to inject one over `react-native-ble-plx`. It
never had the first, being written in TypeScript.

## Decision 1: the engine, a `Core` interface and a native module

**Spike S1** asked whether the core as WebAssembly runs on React Native: does `typeof WebAssembly`
give `"object"`, does `shimmer_host_core.wasm` instantiate, do the conformance traces replay
through the existing classes identically, and how fast. **It does not run.** On 2026-11-02, a new
React Native 0.88.1 app (the community template), built for release so that its JavaScript is
compiled to Hermes bytecode as a customer's app ships, on the Android 16 arm64 emulator:

| | |
|---|---|
| Engine | Hermes V1 (Static Hermes), release 260318099.0.5, bytecode 99, no JIT |
| `typeof WebAssembly` | `"undefined"`: the core cannot load, so the rest of the spike could not run |
| `TextEncoder`, `TextDecoder`, `BigInt` | All there: the shared classes need nothing else from the engine |

Expo apps run the same Hermes. To repeat it, log `typeof WebAssembly` from any new app's release build.

Had it run, the same `.wasm` would have served, with only the link native. Instead the binding gets a
`Core` interface between its classes and the engine, with two implementations: today's WebAssembly
one, and a native module that calls the C ABI. Should a later Hermes run WebAssembly, an app could use
the WebAssembly `Core` on React Native too, with nothing else changed. Throughput, which S1 was also
to measure, now waits for the native module: S2 measures it.

`Core` (`src/core.ts`) is the C ABI one to one, with values where it has pointers: each function
named without its `shimmer_host_core_` prefix (`logandstreamNew`, `logandstreamReceive`, `logandstreamNextWrite`,
`logandstreamConfigGet`, `logandstreamSdDataFileReceive`), returning the code, handle or number C returns, and, where C
fills a buffer or an out-parameter, the value itself: bytes and doubles as copies, strings decoded,
null for NULL. Times are numbers (milliseconds, well inside 2^53), not BigInts, so that neither
engine converts. `WasmCore` (`src/wasm.ts`) holds the pointer work (copies in and out, the scratch
word, strings), and the native module does the same in C++. The classes call `Core` and never see
memory; `new HostCore(core)` takes either.

The native module is a C++ Turbo Module (JSI), one source for iOS and Android, from
`create-react-native-library`'s template, so it works in Expo development builds and in apps
without Expo alike (not in Expo Go, which no app with native code runs in; a BLE app needs a
development build anyway). It links the core statically: the XCFramework on iOS
(`bindings/swift/build-xcframework.sh`), and on Android the static library for each ABI, built with
cargo-ndk as the AAR's shared libraries are. The design had a shared library on Android; a static
one leaves nothing for the app's CMake build to package or name, which React Native's build of a C++
module does not do for a prebuilt one.

As built (`react-native/README.md`): codegen cannot type a `Uint8Array`, so the module's one method,
`createCore()`, makes the `Core` as a plain object of JSI functions, one per C function, generated
from the header. Handles are numbers from a table of the core's own, not pointers: an Android arm64
heap pointer carries a tag in its top byte, past what a JavaScript number holds exactly, and a stale
handle or one of another kind throws rather than reaching the core.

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

As built (`react-native/README.md`): the link's rules are moved out of the web's `BleLink` into a
shared link (`src/gatt.ts`, in what every platform shares) over a small GATT interface, and the web's
link and `BlePlxLink` are each that interface over their platform's API, so the rules are written
once. ble-plx is taken by structural types, an optional peer dependency. The Expo config plugin is
ble-plx's own.

## Decision 3: the packages

| Package | What is in it |
|---|---|
| `@shimmerresearch/host-core` | What every platform shares: the types, `Core`, `LogAndStreamProtocol`, `ShimmerSession`, `Configuration`, `SdDataFile`, `Link`, `TraceSensor`. The WebAssembly engine and the web links behind their own entry points (`/wasm`, `/web`), so that a React Native bundle does not carry them |
| `@shimmerresearch/host-core-react-native` | The native module and the core's libraries, the `ble-plx` link and its config plugin. Depends on the first; `react-native` and `react-native-ble-plx` as peer dependencies |

The entry points are in. `.` is `src/index.ts`; `/wasm` is `src/wasm.ts`, `WasmCore` and
`loadWasm(source)`, the library on it; `/web` is `src/web.ts`, `BleLink`, `SerialLink` and the
browser's choosers. `ShimmerSession` is in `src/logandstream/session.ts` (the package's `/logandstream` since C ABI
43) and `HOST.md`'s link in `src/link.ts`,
apart from the Web Bluetooth link, and nothing `.` imports reaches WebAssembly or a browser API.

An example app is Shimmer Capture as `bindings/CAPTURE.md` defines it, in React Native components. It
is the package's own, `react-native/example`, where the template puts it and links it to the package's
source; for now it holds the test mode (below).

## Decision 4: where the host runs

In JavaScript: the shared `ShimmerSession`, calling the core synchronously through the Turbo Module's
JSI calls, on the JS thread with the UI. It keeps one host for web and phones. The risk is
throughput: a Shimmer3R's data-rate test carries up to ~100 KiB/s over BLE, `ble-plx` hands it over
in base64, and several devices may stream while a plot draws. **Spike S2** (on an Android phone, a
real Shimmer3R) measures it: the data-rate test against the browser's figure, and two devices at
512 Hz with the plot drawing, none missing. If it does not hold, the loop moves to native code behind
the same TypeScript API, in a design of its own.

## How it is checked

- The shared code, in Node, as now: every trace through the WebAssembly engine (`npm test`), the
  capture page (`verify.mjs`), and the web HIL.
- The native engine: the example app, in a test mode, runs on the native core what the Node tests
  run on the WebAssembly one, from the same source (`test/conformance`): every trace and Verisense
  vector file, replayed identically, and the shared tests of the API and the configuration editor.
  Then the native module's own rules (its handles, its arguments), and which of the core's functions
  nothing called. On an Android 16 emulator (arm64), locally: `react-native/README.md`. CI is to run
  it on the Android emulator, as the AAR's traces are run, and the iOS Simulator after.
  `CAPTURE.md`'s check against the recorded sensor comes with Capture (step 6).
- Over BLE: the same check on a phone against real units, by hand at first.

## The plan

1. This design, reviewed.
2. **S1** on the emulator: done (2026-11-02). No WebAssembly on Hermes, so a native module.
3. The binding to `HOST.md`'s link (`open` on the link), and the `Core` seam: done (2026-11-02).
   No change in behaviour, shown by `npm test`, `verify.mjs` and the web HIL (a Shimmer3R and a
   Shimmer3 over Web Bluetooth).
4. The React Native package: the entry points first (Decision 3), done (2026-11-04); the native
   module, done on Android (2026-11-04): every trace, Verisense vector file and shared test identical
   on an emulator; the link, done (2026-11-04): held to `HOST.md`'s rules in Node, against a
   stand-in for a ble-plx device, and ble-plx linked into the example and answering on an emulator;
   the test mode on the emulator in CI.
5. **S2** on an Android phone: BLE and throughput.
6. Shimmer Capture on React Native, to `CAPTURE.md`: done (2026-11-05), but for Bluetooth Classic
   and USB to a real device (`react-native/example/README.md`). Its check, against the recorded
   sensor over Bluetooth and over USB, passes on the iOS Simulator.
7. iOS: the Simulator, done (2026-11-05): every trace, Verisense vector file, shared test and
   Capture step on the native core, `npm run replay:ios`. Then an iPhone, and a Mac with Apple
   silicon running the iOS app as "Designed for iPad" (which has the Mac's Bluetooth).
8. Publishing.

## Open questions

- **Where customers install it from.** GitHub Packages asks for a GitHub login even to install;
  customers outside the organisation would need the public npm registry.
- **The oldest versions supported.** React Native 0.82 or later is the New Architecture only, which
  `ble-plx` and a Turbo Module both assume; Expo SDK 55 or later. Android 7 as the AAR, or later; iOS
  as React Native's own minimum.
- **Bluetooth Classic on Android:** whether customers need it.
- **Streaming in the background** (iOS's Bluetooth background mode; an Android foreground service).
