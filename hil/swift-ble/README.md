# The HIL through the Swift binding (BLE, macOS)

The items of the HIL suite (`hil/README.md`) that change nothing on a unit, run through the Swift
binding (`bindings/swift`) and its CoreBluetooth link (`ShimmerLogAndStreamBLE`), on real
Shimmer3 and Shimmer3R units, with the Python suite's checks (`hil/checks.py`, ported). The report
is that suite's format, in `hil/out/<time>-swift/report.json`.

```
bindings/swift/build-xcframework.sh                       # once, and when the core changes
hil/swift-ble/run.sh Shimmer3R-86F8 Shimmer3-3E36:2       # every item, on both units
hil/swift-ble/run.sh --items stream.rest Shimmer3R-86F8
hil/swift-ble/run.sh --items smoke.quick Shimmer3R-86F8 Shimmer3-3E36:2
hil/swift-ble/run.sh --items config.sampling_rate Shimmer3R-86F8  # explicit InfoMem write/verify/restore
```

A unit is named as it advertises; after a colon, its `accel_tolerance_ms2` (the rig file's key),
for one holding only its default calibration. Units lying still, and connected to nothing else.

| Item | As in the Python suite |
|---|---|
| `smoke.quick` | Battery check, 5 s stream, stop, then another 5 s stream on the same link; smoke tolerance is 20% sample loss / 2 s silence |
| `config.sampling_rate` | Explicit only: write a rate, disconnect, fresh-connect to verify it; restores the original rate through the same sequence |
| `stream.rest` | 20 s at the unit's own configuration: loss and rate by its timestamps, silence, accel at rest |
| `link.start_on_connected` | Streaming started the moment the library says READY |
| `stream.in_stream` | The battery and the status read halfway through a 10 s stream |
| `link.data_rate` | The firmware's data-rate test, 5 s: complete, nothing missing or dropped |
| `link.reconnect_loop` | Connect, stream 5 s and close, five times |

`config.sampling_rate` is left out unless explicitly named with `--items`; it changes a unit but
restores the saved rate through a fresh-link verification. The soak, Bluetooth Classic (which
CoreBluetooth does not offer), and `stream.rollover` (10 minutes) are not yet ported.

**Why `run.sh`, and an app.** macOS ends a program that uses Bluetooth unless the app responsible
for it says why in its Info.plist. Started from a terminal or a tool, the responsible app is the
one that started it, which may not say so (Claude Code's does not). `run.sh` builds the runner,
wraps it in `ShimmerHIL.app` with `Info.plist`, signs it ad hoc and starts it with `open`, so that
it answers for itself: macOS asks once whether it may use Bluetooth. The signature names the app
by its identifier alone, so the answer holds across rebuilds; any app signed ad hoc with the same
identifier would share it, which is acceptable for a bench tool. Its output comes back to the
terminal as it runs.

**When a data-rate test fails,** the item reports what the link carried after the stop (bytes,
for how long, and how far behind the host was), listening for up to 10 s, so that a unit that never
stopped is told apart from a host that fell behind.

The runner is its own package, not the binding's, because embedding the Info.plist in the binary
too takes linker flags that a package other packages depend on may not have.
