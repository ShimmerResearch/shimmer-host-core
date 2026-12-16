# The HIL through the Java binding

Hardware-in-the-loop runners for the Java binding, on real Shimmer3 and Shimmer3R units. They are
their own Gradle tasks over the `hil` source set: a normal `./gradlew build` or `test` never opens
a port. Their offline tests (`src/hilTest`, the `hilTest` task, part of `check`) touch no hardware.

| Task | Link | What it drives |
|---|---|---|
| `hilClassic` | Bluetooth Classic, Windows and macOS | `LogAndStreamProtocol`: the items of the Python HIL (`hil/README.md`) |
| `hilUsb` | USB (a Shimmer3R's USB-C port, or a Shimmer3 dock), macOS, Linux and Windows | `DockProtocol`: reads, and with `--write` a reversible setting change |

## `hilClassic`: the HIL items over Bluetooth Classic

```
cargo build --release                                            # at the repository root, once
cd bindings/java
./gradlew hilClassic -PhilArgs="COM7"                            # Windows: the quick items, writes nothing
./gradlew hilClassic -PhilArgs="/dev/cu.Shimmer3R-86F8"          # macOS
./gradlew hilClassic -PhilArgs="COM7 --write"                    # also config.sampling_rate
./gradlew hilClassic -PhilArgs="COM7 --long"                     # also stream.rollover (ten minutes)
./gradlew hilClassic -PhilArgs="COM7 --accel-tolerance 2"        # a unit with only default calibration
```

**What it needs.** The core built (`cargo build --release`, or `-PnativeDir=<dir>`), one unit
paired with the computer (no PIN on current firmware), and the serial port the operating system
made for it: a COM port on Windows (Bluetooth settings, More Bluetooth settings, COM Ports, the
outgoing one), `/dev/cu.Shimmer3-XXXX` or `/dev/cu.Shimmer3R-XXXX` on macOS. The unit lying still,
and connected to nothing else: a Shimmer holds one link at a time, so close Consensys and any other
HIL first. The serial port is jSerialComm's, through `SerialLink` in the `serial` source set
(`src/serial`), which Java Shimmer Capture (`examples/capture`) shares; the binding's jar takes none
of it (`checkJar` loads the jar with JNA alone).

**What it does.** The items run in turn on one unit, each on its own fresh link, the unit resting
8 s between links (the Python HIL's `SETTLE_S`). The ids, sequences and limits are the Python
HIL's (`hil/test_*.py`, `hil/checks.py`, ported to `Checks.java`): loss and rate by gaps in the
unit's own timestamps, repeats, silence on the link, the accel at rest. Each item prints PASS, FAIL
or NOT_COVERED with its note; the report is the Python HIL's format
(`shimmer-host-core-hil-report/1`), with the unit, its firmware and the commit, in
`hil/out/<time>-java/report.json`, with a log per item in `logs/`. It exits 1 if an item failed,
2 for arguments it does not take.

| Item | Run | As the Python HIL's |
|---|---|---|
| `smoke.quick` | always | Battery, stream 5 s, stop, stream 5 s, on one link; 20 % loss and 2 s silence. Python runs it over BLE; Classic is this runner's only link |
| `stream.rest` | always | 20 s at the unit's own configuration |
| `stream.in_stream` | always | The battery and the status read halfway through a 10 s stream |
| `link.reconnect_loop` | always | Connect, stream 5 s and close, five times |
| `classic.idle_start` | always | 40 s connected and idle, then START_STREAMING within 500 ms |
| `config.sampling_rate` | `--write` | 51.2, 256 and 512 Hz each written, the link closed, and verified on a fresh link; the unit's own rate restored the same way, whatever failed |
| `stream.rollover` | `--long` | Ten minutes, past the 512 s wrap of the unit's counter; the library's timeline must step as the ticks do |

Reported `not_covered`, with the reason: `config.sampling_rate` and `stream.rollover` when not
asked for; `link.data_rate`, `link.start_on_connected`, `stream.in_stream_overlap` and
`soak.config_sessions`, not yet in this runner.

The unit is named as it advertises, from the MAC its configuration holds (`Shimmer3R-86F8`), and
its platform comes from the handshake's hardware version.

### Later

- The items not yet here: `link.data_rate` (with a baseline), `link.start_on_connected`,
  `stream.in_stream_overlap`, the soak.
- A unit that stops answering: the Python HIL probes it for 3 minutes, blames the run before and
  reports the rest `not_covered`; this runner fails each item that cannot open a link.
- The rig file (`hil/rig.toml`): several units in one run, the port found by the unit's MAC rather
  than named, its `known_issues` and `accel_tolerance_ms2`.
- `--items` to run a chosen few.
