# The HIL through the Swift binding (Bluetooth Classic, macOS)

The quick items of the HIL suite (`hil/README.md`) through the Swift binding's
`LogAndStreamProtocol` (`bindings/swift`), over Bluetooth Classic: the serial port macOS makes for
a paired Shimmer, `/dev/cu.<its name>`. Real Shimmer3 and Shimmer3R units, with the Python suite's
item ids, sequences and limits (`hil/test_*.py`, `hil/checks.py`, ported). The report is that
suite's format (`schema` `shimmer-logandstream-hil-report/1`), in
`hil/out/<time>-swift-classic/report.json`.

BLE is `hil/swift-ble`; the dock protocol over USB is `hil/swift-usb`.

```
bindings/swift/build-xcframework.sh                       # once, and when the core changes
cd hil/swift-classic
swift run -c release shimmer-hil-classic /dev/cu.Shimmer3R-86F8 /dev/cu.Shimmer3-3E36:2
swift run -c release shimmer-hil-classic --items stream.rest,classic.idle_start /dev/cu.Shimmer3R-86F8
swift run -c release shimmer-hil-classic --write --items config.sampling_rate /dev/cu.Shimmer3R-86F8
swift run -c release shimmer-hil-classic --long --items stream.rollover /dev/cu.Shimmer3R-86F8
swift test                                                # the offline tests: no port is opened
```

A unit is named by its port; after a colon, its `accel_tolerance_ms2` (the rig file's key, default
1), for one holding only its default calibration. The port's name gives the unit's name in the
report; its platform comes from the handshake (hardware version 10 is a Shimmer3R). `--bench` names
the bench in the report, and `--out` puts the report somewhere else. It prints PASS, FAIL or
NOT_COVERED per item and run, and exits 1 if any run failed, 2 for bad arguments.

**What it needs.** macOS with a Swift 6 toolchain, and the binding's XCFramework built. Each unit
paired in System Settings, Bluetooth (no PIN on current firmware), so that its port is in `/dev`.
Units lying still, and connected to nothing else: a Shimmer holds one link at a time, so close
Consensys, the Capture apps and every other HIL first.

## What it covers

The routine run is short and writes nothing. A unit rests 8 s between links, as the Python suite's
`SETTLE_S`.

| Item | As in the Python suite |
|---|---|
| `smoke.quick` | One link: identity, battery, 5 s stream, stop, another 5 s stream, disconnect; 20 % loss and 2 s silence allowed. The Python suite makes it over BLE only; here it is the same item over Classic |
| `stream.rest` | 20 s at the unit's own configuration: loss and rate by its timestamps, a repeat, silence, accel at rest |
| `classic.idle_start` | 40 s connected and idle, then START_STREAMING: streaming within 500 ms |
| `link.start_on_connected` | Streaming started the moment the library says READY, 10 s |
| `stream.in_stream` | The battery and the status read halfway through a 10 s stream |
| `link.data_rate` | The firmware's data-rate test, 5 s: complete, nothing missing or dropped |
| `link.reconnect_loop` | Connect, stream 5 s and close, five times, resting between links |
| `config.sampling_rate` | **Only with `--write`:** for 51.2, 256 and 512 Hz, write, disconnect, verify on a fresh link; then restore the unit's own rate by the same sequence |
| `stream.rollover` | **Only with `--long`:** 10 minutes, past the 512 s wrap of the 3-byte timestamp; the library's calibrated timestamps must step as the raw ticks do |

Reported `not_covered`, with why: `config.sampling_rate` without `--write`, `stream.rollover`
without `--long`, and `stream.in_stream_overlap` and `soak.config_sessions`, which are not in this
runner. `--items` narrows a run to the items it names; it does not open an opt-in without its flag.

**Offline tests.** `ClassicHILCore` holds what needs no hardware: the arguments, which items a run
makes, the checks' arithmetic and the report's JSON. `swift test` runs its tests, which open no
port. The runner opens a port only when it is run with one named.

## How it reads the port

One thread: the port is opened raw at 115200 baud, as the Swift Capture app's `SerialLink` opens it,
then read without blocking from the host's loop, which passes each chunk to the protocol, writes
what it asks and ticks it at its deadline (the same loop as `hil/host.py`). Opening a Bluetooth port
makes the connection, so the open runs on another thread and is given up after 45 s; three tries,
3 s apart. A write that the port does not take in 2 s, or a read that fails, is a lost link.

## Later

- `stream.in_stream_overlap` and `soak.config_sessions`.
- A rig file (`hil/rig.toml`) instead of ports on the command line: units by MAC, their
  `data_rate_kib_s` baseline for `link.data_rate`, and `known_issues`.
- The Python suite's recovery of a silent unit: probing it for 3 minutes, and blaming the run before.
- A log per run in `logs/`, and, for a failed data-rate test, what the link carried after the stop
  (as `hil/swift-ble` reports).
- If macOS ever ends the tool for using Bluetooth (it opens only a serial port, not CoreBluetooth),
  an app wrapper with an Info.plist, as `hil/swift-ble/run.sh` builds.
