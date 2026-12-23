# shimmer-host-core

One library for talking to Shimmer devices from any host. It implements each device's protocol,
and the device model behind it, once, in Rust. Every platform and language then gets the same
behaviour from the same code, instead of a hand port per API.

- **Shimmer3 and Shimmer3R** (LogAndStream firmware), over Bluetooth Classic and BLE, over USB-C
  and the docks, and the files they log to their SD cards.
- **Verisense**: its own BLE protocol, its configuration, data and files, and its firmware update.
- **NeuroLynQ**: the Span radio dongle and the nodes it polls, a node's storage, and a trial's plan
  ([docs/NEUROLYNQ.md](docs/NEUROLYNQ.md)).

The core has no I/O, no threads, no clock and no dependencies, so the same code builds for Windows,
macOS, Linux, Android, iOS and WebAssembly. The one exception is opt-in: a build with an LSL outlet
links liblsl ([docs/LSL.md](docs/LSL.md)). Each platform supplies only its transport (its BLE or
serial stack) and its clocks, and each language binds one C interface.

> **Pre-Alpha.** shimmer-host-core, its bindings and their example apps (Shimmer Capture, in each
> binding) are released as a Pre-Alpha release. Support for them is at Shimmer's discretion, under
> section 4, *API Support Policy*, of Shimmer's
> [Support Policy](https://www.shimmersensing.com/wp-content/uploads/2026/09/Shimmer-Support-Policy-0926.pdf)
> (September 2026). The C ABI still gains calls with each release, so expect changes. Each binding
> is released on its own, once its hardware tests have passed:
> [docs/RELEASING.md](docs/RELEASING.md).

## What it covers

| Device | Links | What a host gets | Pages |
|---|---|---|---|
| Shimmer3 | Bluetooth Classic; BLE on an RN4678 module; its dock's UART | Every LogAndStream release from v0.1.0: the handshake, configuration and calibration, streaming and decoding, SD logging, the factory test, its SD data files, and an LSL stream of its samples | [Bluetooth session](docs/SHIMMER3_BLUETOOTH_SESSION.md), [configuration](docs/SHIMMER3_CONFIGURATION.md), [device model](docs/SHIMMER3_DEVICE_MODEL.md), [SD card](docs/SHIMMER3_SD_CARD.md), [docks](docs/SHIMMER3_DOCKS.md), [LSL stream](docs/LSL.md) |
| Shimmer3R | BLE, Bluetooth Classic, USB-C | Every LogAndStream release: what a Shimmer3 gets, and the SD card over Bluetooth, event markers, audio recording and the sound level, and the Bluetooth module's update | As above, and [events and audio](docs/SHIMMER3_EVENTS_AND_AUDIO.md) |
| Base6, Base15 | USB | A slot routed to its Shimmer, with or without its SD card | [Docks](docs/SHIMMER3_DOCKS.md) |
| Verisense | BLE | Messages, the operational and production configuration, data and logged files, a session, the calibration blob, and the firmware update (application-only) | [Verisense](docs/VERISENSE.md) |
| NeuroLynQ | USB: the Span, a docked ShimmerGQ, a Verisense node | The Span and the nodes it polls in every binding. In TypeScript so far: a node over its own link and its storage downloaded into NeuroLynQ's Backup tree, a trial's channels and pairing, and a serial port's probe | [NeuroLynQ](docs/NEUROLYNQ.md) |

In the code, each device's family is a folder under `src/`:

| Device | Family |
|---|---|
| Shimmer3, Shimmer3R, and a Shimmer in its dock | `logandstream` |
| Consensys Base6, Base15 | `smartdock` |
| Verisense | `verisense` |
| NeuroLynQ: the Span and its nodes | `neurolynq` |
| A Shimmer3R's Bluetooth module (IF820) | `if820` |

What more than one family uses is in `common`. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#where-things-are)
has the rule between them.

Which firmware releases the library takes, and what each one changes for a host, is in
[docs/FIRMWARE_SUPPORT.md](docs/FIRMWARE_SUPPORT.md).

## Languages

Every binding wraps the same C ABI and replays the same conformance traces, so each gives the same
results. Each one also ships Shimmer Capture, an example app that streams, configures and records
([bindings/CAPTURE.md](bindings/CAPTURE.md)).

| Language | How it binds | Runs on | Its README |
|---|---|---|---|
| Rust | The crate itself | Anywhere Rust builds | This page, and [docs/](docs/README.md) |
| C, C++ | [`include/shimmer_host_core.h`](include/shimmer_host_core.h) and the shared library | Windows, macOS, Linux | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| Java | JNA, Java 8 bytecode, with the native libraries in its jar | Windows, macOS, Linux | [`bindings/java/`](bindings/java/) |
| Android | The Java binding as an AAR, with the library for each ABI | Android 7.0 on | [bindings/android](bindings/android/README.md) |
| Python | ctypes, a wheel per platform; BLE over bleak | Python 3.9 on | [bindings/python](bindings/python/README.md) |
| TypeScript | The core as WebAssembly; Web Bluetooth and Web Serial; React Native as a native module | Browsers, Node, React Native | [bindings/typescript](bindings/typescript/README.md) |
| C# | P/Invoke; BLE on Windows over WinRT | .NET Standard 2.0, .NET 8 | [bindings/csharp](bindings/csharp/README.md) |
| Swift | An XCFramework; BLE over CoreBluetooth | iOS 13, macOS 11 on | [bindings/swift](bindings/swift/README.md) |
| Dart | `dart:ffi`, with a build hook that builds the core; BLE for Flutter | Dart, Flutter | [bindings/dart](bindings/dart/README.md) |

What a transport and a host must do in each binding is in [bindings/HOST.md](bindings/HOST.md).
## Releases and what they were tested on

Each binding is released on its own, under its own tag. "Runs on" above is where a binding builds
and its tests pass. This table is where each release was tested against a device, and where it
was not.

| Binding | Latest tag | Tested on a device | Not tested on a device | Known problems | Firmware tested |
|---|---|---|---|---|---|
| Python | `python-v0.1.0`, C ABI 39 | Windows: BLE, Bluetooth Classic. Linux: Bluetooth Classic, and BLE on a Shimmer3R | macOS | BLE to a Shimmer3 from Linux fails | Shimmer3 v1.01.015, Shimmer3R v1.01.031 |
| TypeScript, in Chrome | `web-v0.1.0`, C ABI 39 | Windows: BLE, Bluetooth Classic, USB. macOS: BLE, USB | Linux. Bluetooth Classic on macOS | None found | Shimmer3 v1.01.015, Shimmer3R v1.01.031 |
| Java, C# (and its Unity package), Swift, Dart and Flutter, React Native, Android | No tag yet: build from `main` | – | – | – | – |

Both tags are pre-alpha, made on 10 December 2026. Neither is published yet: their GitHub
releases are drafts, and neither package is on a registry (PyPI, npm). Until one is, a binding is
built from its tag or from `main`.

The firmware is the LogAndStream release on each unit tested.
[bindings/TESTED.md](bindings/TESTED.md#released) has the runs behind each cell, and what `main`
has run on since.

**Lab Streaming Layer (LSL):** an LSL outlet built on liblsl, LSL's own C++ library, is in
development ([#219](https://github.com/ShimmerResearch/shimmer-host-core/pull/219)). It sits in the
library, so Python, Java and C# (and C or C++ through the C ABI) all use the same outlet. It is in
no release yet, and appears in this table with the first release that holds it.

The other devices are not part of a release's tests yet:

- **Verisense:** no binding has a Verisense link yet. Every binding's tests replay recorded
  Verisense sessions, but none has run against a device.
- **NeuroLynQ:** the Span has run over USB from Python, and from TypeScript in Node, on Windows.
  The other bindings' tests replay recorded Span sessions, except the Android binding's, which do
  not build at present.

## Getting started: Python on Ubuntu

The quickest way to see a Shimmer3 or Shimmer3R streaming is the Python binding and its example
app, Shimmer Capture. The package is not on PyPI yet, so the library is built from this checkout,
which needs Rust ([rustup.rs](https://rustup.rs); the checkout picks its own toolchain).

```
sudo apt install build-essential git curl python3-venv
git clone https://github.com/ShimmerResearch/shimmer-host-core.git
cd shimmer-host-core
cargo build --release
cd bindings/python
python3 -m venv .venv && . .venv/bin/activate
pip install -e ".[capture]"
python examples/capture --check recorded           # no device: the library's recorded Shimmer3R
python examples/stream_ble.py Shimmer3R-XXXX 10    # 10 s from a Shimmer3R over BLE, by its name
python examples/capture                            # Shimmer Capture: connect, configure, stream, record
```

- **Your own code** starts from [`examples/stream_ble.py`](bindings/python/examples/stream_ble.py),
  a whole host in about a hundred lines, or from `Session`, which does the same in a few calls:
  [bindings/python](bindings/python/README.md).
- **A Shimmer3 on Linux** connects over Bluetooth Classic, not BLE: pair it and bind its serial
  port first, as [bindings/python](bindings/python/README.md) says for Shimmer
  Capture. [bindings/TESTED.md](bindings/TESTED.md) has what has run on Linux.
- **Windows and macOS** take the same steps from `git clone` on.

## How it works

The host owns the link and the clocks, and the core owns everything else. The host calls `connect`
once the link is open, `receive` with every chunk of bytes the device sends, and `tick` when
`next_deadline` is due. Each call returns the bytes to write and the events to deliver: the state,
the samples, and one result per request. Nothing blocks or calls back into the host.

```
 your app ── binding ── C ABI ── shimmer-host-core
    │                              (state machines, device model, file readers)
    └── BLE / serial transport, clocks ⇄ bytes in, bytes out
```

The core is held to references, not to itself. The Java driver in
[Shimmer-Java-Android-API](https://github.com/ShimmerResearch/Shimmer-Java-Android-API) is the
reference wherever it has the feature, and the tests require its results to the last bit. Where it
has no such feature, the firmware's own specification is the reference.
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the design, and [docs/TESTING.md](docs/TESTING.md)
says how it is checked.

## Build and test

The toolchain is pinned in `rust-toolchain.toml`, and rustup installs it on first use.

```
cargo test --release     # the core, the conformance traces and the C ABI
cargo build --release    # the shared library, in target/release
```

Each binding's build and tests, and where each one looks for the library, are in
[docs/BUILDING.md](docs/BUILDING.md).

## Documentation

[docs/README.md](docs/README.md) is the index: the architecture, a page per device family, the
firmware releases supported, and building, testing and releasing. It also maps each part of the
library to the firmware document it follows, and lists the things that catch people out.

## Contributing

Read [AGENTS.md](AGENTS.md) first. It has the rules this repository depends on:

- the Java driver's reference data, which is never edited to make a test pass;
- the conformance traces, regenerated only when behaviour changes on purpose;
- the C ABI's version, which every binding checks;
- the hardware tests, and how a run is recorded.

A change in behaviour updates its page in `docs/` in the same PR. Branches and PR titles start with
the Jira key.

## Licence

Source-available under the Shimmer Hardware Licence (`LicenseRef-Shimmer-Hardware`): see `LICENSE`.
It is the 3-clause BSD licence with two conditions added:

- the library, its bindings and packages may be used only with Shimmer hardware. Developing and
  testing without a device, and reading data a Shimmer device recorded, are allowed anywhere;
- a part supplied only as a binary must not be reverse engineered.

It is not an open-source licence in the OSI's sense. Every package here declares it (Cargo, npm,
PyPI, NuGet, CocoaPods). The dependencies a binding ships with keep their own licences.
