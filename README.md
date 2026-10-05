# shimmer-protocol-core

One implementation of the Shimmer LogAndStream protocol and the device model behind it, for every
platform and language, instead of a hand port per API. It covers Shimmer3 (LogAndStream v1.1.3
onwards) and Shimmer3R. The core has no I/O, no threads, no clock and no dependencies, so the same
code builds for Windows, macOS, Linux, Android, iOS and WebAssembly. Each platform supplies only its
transport (its BLE or serial stack) and its clocks; each language binds one C interface.

The Java driver in [Shimmer-Java-Android-API](https://github.com/ShimmerResearch/Shimmer-Java-Android-API)
is the reference: the core's tests require its results to the last bit (DEV-1134).

## Design

- **I/O-free state machine.** The host calls `connect`, `receive` (with every chunk of bytes),
  `tick` (when `next_deadline` is due), and `start`/`stop_streaming`; each call returns the bytes to
  write and the events to deliver. Nothing blocks or calls back into the host.
- **Two clocks.** Every call takes a monotonic time, which the timeouts use, and the wall-clock
  time, which sets the device's clock and stamps each sample, so that a change to the PC's clock
  cannot fire or stall a timeout.
- **Samples are numbers.** When the handshake completes, the core declares the channels (the Java
  driver's names, units and order, each calibrated and then raw). Each sample is then one double
  per channel, the same in every language.
- **One C ABI** (`include/shimmer_protocol.h`) for every language. Writes and events are drained by
  polling, so there are no callbacks and no shared structs; panics never cross it; lengths are
  `uint32_t` everywhere; the ABI has a version.
- **Conformance traces** (`conformance/`): recorded runs of the core, every call and everything it
  produced. Every binding replays the same traces, on every OS, and must reproduce them exactly.

## Layout

| Path | What it is |
|---|---|
| `src/protocol.rs` | The state machine: handshake, commands, timeouts, a device left streaming, link loss |
| `src/model.rs`, `src/calibration.rs` | The device: identity and firmware rules, configuration, packet layout, calibration, decoding |
| `src/framing.rs`, `src/crc.rs` | The data stream: packets, checksums, resynchronising after corruption |
| `src/ffi.rs`, `include/shimmer_protocol.h` | The C ABI |
| `tests/` | Against the Java driver's output (`tests/data/`), and writing the traces |
| `conformance/` | The traces, their format, and the WebAssembly interpreter |
| `bindings/java/` | The Java binding (JNA), Java 8 bytecode, with the native libraries in its jar |
| `bindings/python/` | The Python binding (ctypes), Python 3.9 on, a wheel per platform; a bleak example |
| `tools/live/` | The core over BLE on Windows, with the Java driver's transport (development tool) |

## Status

Decoded: the timestamp, low-noise accel, gyro (with its on-the-fly offset recalibration), mag and
battery, and the channels the Java adds to every packet (battery %, reception rate, system
timestamps), for the Shimmer3R (LSM6DSV, LIS2MDL) and both Shimmer3 sensor generations
(KXTC9-2050, MPU9250, LSM303AHTR; KXRB5-2042, MPU9150, LSM303DLHC). Other channels are sized, so
the packet layout is right, but not decoded yet. Configuration is read, not written.

Checked against the Java driver, every value to the last bit:

- the 15 Java protocol tests, ported;
- two recorded sessions (a Shimmer3R, and a Shimmer3 whose stream has gaps) replayed through the
  whole state machine: the channel list is the Java export's, column for column, and every value
  of every sample equals the Java decoder's (493 and 414 samples); also split one byte at a time,
  or corrupted;
- calibration the recordings never exercise: a crafted Shimmer3R calibration dump, and four
  Shimmer3 cases (each sensor generation at its defaults and with a dump).

Two things the Java does are kept so that the values match: Math.pow's single rounding in the
battery fit, and the LSM303DLHC quirk (the driver decodes that mag with its range-1 calibration
whatever range is configured, because `SensorLSM303DLHC.setLSM303MagRange` updates the wide-range
accel's calibration in use instead).

Bindings, each replaying all 21 traces identically:

| Binding | Where it runs in CI |
|---|---|
| C ABI, called as a C host would (`tests/abi.rs`) | Windows, macOS, Linux |
| Java (JNA), also loaded from its jar alone | Windows, macOS, Linux |
| Python (ctypes), also installed from its wheel alone; 3.13, and 3.9 | Windows, macOS, Linux |
| WebAssembly, in Node (`conformance/run_traces.mjs`) | Linux |

The iOS and Android static libraries compile.

Live on Windows, streaming 10 s at 51.2 Hz with none missing by device timestamp, both devices,
through the Rust host (`tools/live`, over the Java driver's `shimmerble` transport) and the Python
binding (`bindings/python/examples/stream_ble.py`, over bleak): Shimmer3R-2F31 (about 517 samples,
handshake 750 ms) and Shimmer3-3E36 (about 520, 900 ms). At rest the Shimmer3R reads 9.64-9.67
m/s^2 and the Shimmer3 11.25-11.28: both units hold only nominal calibration, and the Java driver
reads the same.

## Build and test

The toolchain is pinned in `rust-toolchain.toml`; rustup installs it on first use. On Windows,
build from a Visual Studio developer environment if linking fails with LNK1104.

```
cargo test --release                         # the core, the traces, the C ABI
cargo build --release                        # the shared library, in target/release

cd bindings/java && ./gradlew test checkJar  # the Java binding, against that library

rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
node conformance/run_traces.mjs

rustup target add aarch64-linux-android aarch64-apple-ios
cargo rustc --lib --release --target aarch64-linux-android --crate-type staticlib
cargo rustc --lib --release --target aarch64-apple-ios --crate-type staticlib
```

When the core's behaviour changes on purpose, regenerate the traces with
`SHIMMER_UPDATE_TRACES=1 cargo test --release` and review the difference.

## Next

1. Use the Java binding from the Java driver's side: run it on a real device through the Java BLE
   transport, beside the Java `LogAndStreamProtocol`.
2. More bindings on the same ABI: C# (P/Invoke), Android (the Java binding, with a library per
   ABI), Swift; and publishing the packages (the jar, the wheels).
3. Decode the remaining channels (wide-range accel, ADCs, GSR, ExG, pressure), each checked against
   a Java export; then configuration writes.
