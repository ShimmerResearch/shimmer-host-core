# The HIL through the C# binding (BLE and Bluetooth Classic, Windows)

The items of the HIL suite (`hil/README.md`) run through the C# binding (`bindings/csharp`): its
`ShimmerSession` over `BleLink` with Windows' own Bluetooth stack (`WinRtBle`), or over
`SerialLink` on the port Windows makes for a paired unit. The ids, definitions and limits are the
Python suite's (`hil/test_*.py`), and its checks (`hil/checks.py`) are ported to `Checks.cs`. The
report is that suite's format, in `hil/out/<time>-csharp/report.json`, with a log per item in
`logs/`.

```
cargo build --release                                                    # the core, once and when it changes
dotnet run --project hil/csharp -- --transport ble --unit Shimmer3R-2F31  # the routine run: short, writes nothing
dotnet run --project hil/csharp -- --transport classic --unit E8CBED5A2F31
dotnet run --project hil/csharp -- --transport classic --unit COM7 --items classic.idle_start
dotnet run --project hil/csharp -- --transport ble --unit Shimmer3R-2F31 --write  # adds config.sampling_rate
dotnet run --project hil/csharp -- --transport classic --unit Shimmer3-3E36 --long --accel-tolerance 2  # adds stream.rollover
```

One unit and one transport a run. It prints PASS, FAIL or NOT_COVERED per item and exits 1 if
an item failed (2 for a usage error).

| Option | What it does |
|---|---|
| `--transport ble\|classic` | The link |
| `--unit <name, MAC or port>` | **BLE:** a MAC is connected to directly; a name is looked for in an 8 s scan, the first Shimmer whose advertised name starts with it (`Shimmer3R-2F31`, a Shimmer3 as `S3BLE-3E36`: WinRT reports only the advertised name, `bindings/HOST.md`). **Classic:** a port (`COM7`) as it is; a MAC, or a name the paired device's starts with, is looked up among the ports Windows made for paired devices, by the MAC in the port's device instance, never by COM number |
| `--write` | Opts in to the items that write the unit's configuration (and restore it) |
| `--long` | Opts in to the items that run for minutes |
| `--items a,b` | Only these items |
| `--accel-tolerance <m/s^2>` | The rig file's `accel_tolerance_ms2` (1.0): a unit holding only its default calibration reads 11.25-11.28 m/s^2 at rest |
| `--settle <s>` | Rest between two links (8, the Python suite's `SETTLE_S`) |
| `--bench <name>`, `--out <dir>` | The report's bench name, and where it goes |

**What it needs.** Windows 10 (19041) or later, .NET 8 or later, and the core built in this checkout
(`target/release/shimmer_logandstream.dll`, or `SHIMMER_LOGANDSTREAM_LIBRARY`). For Classic, the unit
paired in Windows; BLE needs no pairing. The unit lying still, and connected to nothing else: a
Shimmer holds one link at a time, so close Consensys and every other HIL first.

## What it covers

| Item | BLE | Classic | As in the Python suite |
|---|---|---|---|
| `smoke.quick` | yes | yes | Battery (3.0-4.5 V), a 5 s stream, stop, another 5 s stream, on one link; 20 % loss and 2 s silence allowed. The Python suite runs it over BLE only; its definition does not depend on the link |
| `stream.rest` | yes | yes | 20 s at the unit's own configuration: loss and rate by its timestamps, repeats, 1 s silence, accel at rest |
| `link.reconnect_loop` | yes | yes | Connect, stream 5 s and close, five times, resting between links |
| `stream.in_stream` | yes | yes | The battery and the status asked for together halfway through a 10 s stream |
| `link.data_rate` | yes | yes | The firmware's data-rate test, 5 s: complete, nothing missing or dropped. No baseline: the rate is recorded only |
| `classic.idle_start` | not_covered | yes | 40 s connected and idle, then START_STREAMING within 500 ms |
| `config.sampling_rate` | `--write` | `--write` | 51.2, 256 and 512 Hz each written, disconnected, verified on a fresh link; the unit's own rate restored the same way |
| `stream.rollover` | `--long` | `--long` | 10 minutes, past the 512 s wrap: the `stream.rest` checks, the counter wrapped, and the library's calibrated timestamps step as the raw ticks do |
| `stream.in_stream_overlap` | not_covered | not_covered | Needs each round's writes counted, below the session |
| `link.start_on_connected` | not_covered | not_covered | The session's open completes after READY, not on the READY event itself |
| `soak.config_sessions` | not_covered | not_covered | The Python suite's separate soak |

An item not run says why in the report, as `not_covered`. USB is `hil/csharp-usb`'s.

## Offline tests

```
dotnet test hil/csharp/Tests
```

They cover the arguments, which items a run makes, the checks' arithmetic (loss, rate, repeats,
silence, accel, the counter's wrap and the timeline), the report's JSON and the finding of a
unit's port. None opens a port, scans or connects, and none needs the core.

## Later

- The unit that stops answering: the Python suite's probe of every link for 3 minutes, and blaming
  the run before.
- Several units, and both links, in one run, from the rig file (`hil/rig.toml`).
- A `link.data_rate` baseline (`data_rate_kib_s`), and the rig's `known_issues`.
- `stream.in_stream_overlap` and `link.start_on_connected` on the protocol beneath the session.
- `hil/csharp-usb`'s USB reads as `--transport usb`.
