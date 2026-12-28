# LSL stream description, clock and outlet in the core (DEV-1685)

**When:** 2026-12-07. **Commit:** the `DEV-1685_lsl_core_rules` branch, on `main` at `f4d84ac`, with
the change uncommitted.
**Machine:** a Windows 11 laptop. **Hardware:** none. No unit was connected.

## What changed

- `lsl::describe` and `lsl::StreamClock` (`src/lsl.rs`), and 21 C ABI calls for them (ABI 37).
- A separate `lsl-outlet` crate over liblsl v1.17.7 (a submodule, built by CMake from its own
  `build.rs`), behind the `lsl-outlet` cargo feature, with 6 more ABI calls. Without the feature the
  calls exist and report that there is no outlet.
- `conformance/library-traces/lsl_stream_clock.trace` (a stream clock trace, `conformance/README.md`).

## Toolchains

- Rust 1.99.0, the MSVC toolchain with the static C runtime (`.cargo/config.toml`).
- CMake from Visual Studio 18, and its MSVC compiler, for liblsl.

## Commands and results

| Command | Result |
|---|---|
| `cargo test --release` | 1,987 passed, 117 suites, 0 failed |
| `cargo test --release --features lsl-outlet` | 1,987 passed, 117 suites, 0 failed; includes `a_host_opens_an_lsl_outlet_for_a_described_stream_where_the_build_has_one` opening, pushing to and freeing a real outlet |
| `cargo test --release -p shimmer-lsl-outlet` | 2 passed: an inlet in the same process receives the metadata, values and timestamps as pushed; bad input is rejected |
| `the_stream_clock_trace_replays_through_the_c_abi` | passed: 1,611 stamps with their offsets and drifts, to the last bit |

## Not run

- **Any binding but Python, Java and C#** (below). None of the others wraps the new calls yet, so none replays the
  clock trace. It stays in `library-traces/`, because each binding's replay asserts on a header it
  does not know, and moves to `traces/` when all of them replay it.
- **The sync-pulse hardware test** that gates freezing the clock rule: it needs a pulse source and
  a Python outlet, neither of which exists yet. No Shimmer was connected.
- **Linux, macOS and Android builds of the outlet.** `build.rs` has link lines for them, untested.
- **Clippy.**
- **Dart's `native.dart`**, regenerated with ffigen: libclang is not installed.
- **Offline build.** liblsl's CMake fetched pugixml 1.15 from the network; `PUGIXML_SRC` is untried.

## Python
<a id="python"></a>

`StreamDescription`, `StreamClock`, `LslOutlet` and `local_clock` (`bindings/python/src/shimmer_host_core/lsl.py`),
and `tests/test_lsl.py`. Python 3.10.5 with pytest.

| Command | Result |
|---|---|
| `python -m pytest tests/test_lsl.py` with the default library | 6 passed (the outlet absent: `LslOutlet.available()` false, `LslOutlet(...)` raises, `local_clock()` NaN) |
| the same with the library built `--features lsl-outlet` | 6 passed (the outlet present: opened, a sample pushed, a wrong-length sample refused, closed) |
| `python -m pytest tests` with the default library | 669 passed, 7 skipped, 1 failed: `test_a_serial_port_that_opens_after_its_link_was_closed_is_closed`, `ModuleNotFoundError: No module named 'serial'` (pyserial is not installed here; not this change) |

The clock trace replays through `StreamClock` to the last bit: all 1,611 stamps with their offsets and
drifts. One finding: a stamp can exceed its arrival by a unit in the last place (`100.49000000000001`
against `100.49`), because `device + (arrival - device)` does not round-trip. The core is held to the
Python reference to the last bit, so it is left as it is, and the docs and the test say "to within
rounding".

Not run for Python: a sample received by a real inlet through this binding (the Rust loopback test
covers the outlet and liblsl; Python's covers the marshalling up to liblsl accepting the sample), and any unit.

## Java
<a id="java"></a>

`StreamDescription`, `StreamChannel`, `StreamClock` and `LslOutlet`
(`bindings/java/src/main/java/com/shimmerresearch/hostcore/`), the 27 calls in `NativeLibrary.java`, and
`LslTest`. JDK 21 running Gradle 9.9.3, Java 8 bytecode.

| Command | Result |
|---|---|
| `gradlew test --tests "*LslTest"` with the default library | 6 passed (the outlet absent: `isAvailable()` false, `new LslOutlet(...)` throws `UnsupportedOperationException`, `localClock()` NaN) |
| the same with the library built `--features lsl-outlet` | 6 passed (the outlet present: opened, a sample pushed, a wrong-length sample refused, closed; liblsl v1.17.7 logged its start-up) |
| `gradlew test --rerun-tasks` with the default library | 524 passed, 0 skipped, 0 failed |

The clock trace replays through `StreamClock` to the last bit: all 1,611 stamps with their offsets and
drifts. Not run for Java: a sample received by a real inlet through this binding, the Android library
(it carries no outlet; its native libraries are built without the feature), and any unit.

## C#
<a id="csharp"></a>

`StreamDescription`, `StreamChannel`, `StreamClock` and `LslOutlet` (`bindings/csharp/src/ShimmerResearch.HostCore/Lsl.cs`),
the three handles and 27 P/Invoke declarations in `Native.cs`, and `LslTests`. .NET SDK 10.0.4xx
building `net8.0` and `netstandard2.0`.

| Command | Result |
|---|---|
| `dotnet test --filter LslTests` with the default library | 6 passed (the outlet absent: `IsAvailable` false, `new LslOutlet(...)` throws `NotSupportedException`, `LocalClock()` NaN) |
| the same with the library built `--features lsl-outlet` | 6 passed |
| `dotnet build` of the binding | both target frameworks built, 0 warnings, 0 errors |
| `dotnet test` of the whole test project with the default library | 500 passed, 0 skipped, 0 failed |

The clock trace replays through `StreamClock` to the last bit: all 1,611 stamps with their offsets and
drifts. Not run for C#: a sample received by a real inlet through this binding, the Avalonia Capture
app against the new classes, and any unit. No prompt or user-control dialog came up during any run.

## Changes after the first runs (2026-12-08)

- **Channel type** is now the GUI label of the channel's sensor, as Consensys types it (the Java
  driver's `GuiLabelSensors`: "Low-Noise Accelerometer", "Gyroscope", "Battery Voltage", "GSR", "ECG",
  "Ext A7"), no longer the first word of the channel name. Labels not read from the driver's source:
  the Shimmer3R's ADC and PPG pins, `Batt_Percentage` (taken as the battery sensor's), `ECG_EMG_Status*`.
- **Warm-up:** `StreamClock` gained a `warmup_s` setting (1 s by default) and `warmed_up`
  (`shimmer_host_core_stream_clock_warmed_up`), the rule by which an outlet holds a stream's first
  samples and releases them at the settled offset. `new_with_params` takes 7 arguments; the trace
  `lsl_stream_clock` was re-recorded (a warmed-up flag on each stamp and reset line, `warmup_s` on
  `newparams`).
- **Rerun on that build** (default and `--features lsl-outlet` Rust, then each binding against the
  `lsl-outlet` library): Rust 117 suites, 1,987 passed, 0 failed, both builds; Python 669 passed, 7
  skipped, 1 failed (pyserial missing, as above); Java 524 passed; C# 500 passed.
- **Not run:** the warm-up hold inside a real outlet (no host applies it yet); the sync-pulse test.
