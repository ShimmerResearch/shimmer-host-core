# shimmer-host-core on real Shimmers (HIL)

Hardware-in-the-loop tests of the library (DEV-1259): its Python binding, on real Shimmer3 and
Shimmer3R units, over BLE (bleak) and Bluetooth Classic (the serial port the operating system makes
for a paired unit). The conformance traces prove that every binding does what the core does, and
the tests against the Java driver's output prove that the core decodes as the driver does; this
proves the whole host on a real link, against real firmware. Every other binding has a runner of
its own that keeps the same contract (`SPEC.md`); "The runners" below lists them.

```
python -m pytest hil                                      # short, no-write baseline: every unit and transport
python -m pytest hil -m quick                             # the same named no-write baseline
python -m pytest hil -m writes_infomem                    # opt-in configuration-rate write/read-back/restore
python -m pytest hil -m slow                              # opt-in ten-minute timestamp rollover stream
python -m pytest hil --checkout ../another-checkout          # another checkout's
python -m pytest hil --unit s3r-86f8 --transport ble -k stream
python -m pytest hil/test_quick_ble.py --rig /path/to/ble-rig.toml --transport ble  # two 5 s streams, one link
cd bindings/dart/capture && flutter run -d macos -t lib/hil.dart --dart-define=HIL_UNIT=2F31  # Dart BLE smoke + loop
python -m pytest hil -m soak --sessions 20 --unit s3r-86f8 --transport ble   # the opt-in soak
HIL_USB_PORT=/dev/cu.usbmodem1 python -m pytest hil -m writes_infomem -k usb  # usb.config_write
dotnet run --project hil/csharp-usb/CSharpUsbHil.csproj -- /dev/cu.usbmodem1  # C# usb.reads
dotnet run --project hil/csharp-usb/CSharpUsbHil.csproj -- /dev/cu.usbmodem1 --write  # and usb.config_write
swift run --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbmodem1  # Swift usb.reads
swift run --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbmodem1 --write  # and usb.config_write
cd bindings/java && ./gradlew hilUsb -PhilArgs="/dev/cu.usbmodem1"  # Java usb.reads (COM<n> on Windows)
cd bindings/java && ./gradlew hilUsb -PhilArgs="/dev/cu.usbmodem1 --write"  # and usb.config_write
python hil/record.py --machine windows11-laptop hil/out/<time>-python/report.json  # record a run
```

Each run prints PASS, FAIL or NOT_COVERED per item and writes `hil/out/<time>-python/report.json`,
with a log per run in `logs/`. It exits non-zero if any run failed.

**`SPEC.md` is the contract every runner keeps:** the items with their pass and fail rules, the
groups (quick by default; writes and long runs only when asked for), the 8 s rest between links,
the `report.json` format, and the byte-230 rule for comparing a configuration read back.

## The runners, and what each implements

Every runner keeps `SPEC.md`: the same item ids, rules and report. Each cell names the links an
item runs over in that runner; a dash, that the runner does not have the item (it reports
`not_covered`, with the reason, where it lists the item at all). "base" is a Shimmer reached
through a multi-slot base's slot, a USB link.

| Item | Python | Base | Browser | Web Serial | Swift BLE | Swift USB | Swift Classic | Dart | C# | C# USB | Java USB | Java Classic | Android | React Native |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `smoke.quick` | BLE | – | BLE | – | BLE | – | Classic | BLE | BLE, Classic | – | – | Classic | BLE | BLE |
| `stream.rest` | BLE, Classic | – | – | – | BLE | – | Classic | – | BLE, Classic | – | – | Classic | BLE | BLE |
| `link.reconnect_loop` | BLE, Classic | – | BLE | – | BLE | – | Classic | BLE | BLE, Classic | – | – | Classic | BLE | BLE |
| `classic.idle_start` | Classic | – | – | – | – | – | Classic | – | Classic | – | – | Classic | – | – |
| `link.data_rate` | BLE, Classic | – | – | – | BLE | – | Classic | – | BLE, Classic | – | – | – | BLE | BLE |
| `stream.in_stream` | BLE, Classic | – | – | – | BLE | – | Classic | – | BLE, Classic | – | – | Classic | BLE | BLE |
| `stream.in_stream_overlap` | BLE, Classic | – | – | – | – | – | – | – | – | – | – | – | – | – |
| `link.start_on_connected` | BLE, Classic | – | – | – | BLE | – | Classic | – | – | – | – | – | – | – |
| `sd.abort` | BLE, Classic | – | – | – | – | – | – | – | – | – | – | – | – | – |
| `usb.connect` | – | – | – | USB | – | – | – | – | – | – | – | – | – | – |
| `usb.reads` | – | – | – | USB | – | USB | – | – | – | USB | USB | – | – | – |
| `usb.greyed_out` | – | – | – | USB | – | – | – | – | – | – | – | – | – | – |
| `base.connect` | – | base | – | base | – | – | – | – | – | – | – | – | – | – |
| `base.active_slot` | – | base | – | – | – | – | – | – | – | – | – | – | – | – |
| `base.select` | – | base | – | base | – | – | – | – | – | – | – | – | – | – |
| `base.select_sd` | – | base | – | – | – | – | – | – | – | – | – | – | – | – |
| `base.resend` | – | base | – | – | – | – | – | – | – | – | – | – | – | – |
| `base.release` | – | base | – | base | – | – | – | – | – | – | – | – | – | – |
| `config.sampling_rate` (writes) | BLE, Classic | – | – | – | BLE | – | Classic | – | BLE, Classic | – | – | Classic | – | BLE |
| `usb.config_write` (writes) | USB | – | – | USB | – | USB | – | – | – | USB | USB | – | – | – |
| `stream.rollover` (long) | Classic, else BLE | – | – | – | – | – | Classic | – | BLE, Classic | – | – | Classic | – | BLE |
| `soak.config_sessions` (long) | BLE, Classic | – | – | – | – | – | – | – | – | – | – | – | – | – |
| `web.*` (the page's own) | – | – | BLE, Classic | – | – | – | – | – | – | – | – | – | – | – |

| Runner | Binding (`binding`) | Where | Built here? |
|---|---|---|---|
| Python (`hil/`, pytest) | `python` | Windows, macOS, Linux | built and tested offline here |
| Base (`hil/base_hil.py`) | `python` | Windows, macOS, Linux | built and tested offline here |
| Browser (`bindings/typescript/examples/capture/hil.mjs`) | `web` | Chrome on Windows, macOS, Linux | built and tested offline here |
| Web Serial (`bindings/typescript/examples/capture/hil-serial.mjs`) | `web` | Chrome on Windows, macOS, Linux | built and tested offline here; on a Mac at C ABI 44, `usb.config_write` run on a Shimmer3 in its dock and a Shimmer3R, 2026-12-16 (`bindings/test-runs/2026-12-16-macmini-m4-hil-web-serial-write.md`) |
| Swift BLE (`hil/swift-ble`) | `swift` | macOS | built on a Mac at C ABI 44 and run on a Shimmer3 and a Shimmer3R, 2026-12-16 (`bindings/test-runs/2026-12-16-macmini-m4-hil-swift-dart-after-restructure.md`) |
| Swift USB (`hil/swift-usb`) | `swift` | macOS | built on a Mac at C ABI 44 and `usb.reads` and `usb.config_write` run on a Shimmer3 in its dock and a Shimmer3R, 2026-12-16 (`bindings/test-runs/2026-12-16-macmini-m4-hil-swift-usb-write.md`) |
| Swift Classic (`hil/swift-classic`) | `swift` | macOS | built on a Mac at C ABI 39, its offline tests passing, 2026-12-10; not run on a unit then |
| Dart (`bindings/dart/capture/lib/hil.dart`) | `dart` | macOS | built on a Mac at C ABI 44 and run on a Shimmer3 and a Shimmer3R, 2026-12-16 (`bindings/test-runs/2026-12-16-macmini-m4-hil-swift-dart-after-restructure.md`). If `flutter run` cannot attach its debugger and stops, open the built app instead: `open -W --stdout <log> "build/macos/Build/Products/Debug/Shimmer Capture.app"` |
| C# (`hil/csharp`), BLE and Classic | `csharp` | Windows | built and tested offline here |
| C# USB (`hil/csharp-usb`) | `csharp` | Windows, macOS, Linux | built and tested offline here; `usb.reads` and `usb.config_write` run on a Shimmer3 in its dock from a Mac at C ABI 44, 2026-12-16 (`bindings/test-runs/2026-12-16-macmini-m4-hil-usb-be69-dock-writes.md`) |
| Java USB (`bindings/java`, `hilUsb`) | `java` | macOS, Linux, Windows | built and tested offline here; `usb.reads` run on a Shimmer3 in its dock and a Shimmer3R from a Mac at C ABI 44, 2026-12-16 (`bindings/test-runs/2026-12-16-macmini-m4-hil-java-usb-serial-link.md`), and `usb.config_write` on the Shimmer3 (`bindings/test-runs/2026-12-16-macmini-m4-hil-usb-be69-dock-writes.md`); on Windows `usb.reads` run on a Shimmer3R over its USB-C port, 2026-12-16 (`bindings/test-runs/2026-12-16-windows11-laptop-hil-csharp-java-python.md`); not yet run on Linux |
| Java Classic (`bindings/java`, `hilClassic`) | `java` | Windows, macOS | built and tested offline here |
| Android (`bindings/android/capture`, `HilTest`) | `android` | an Android phone | built and tested offline here |
| React Native (the example app's HIL mode) | `react-native` | an Android phone; a Mac, as "Designed for iPad" | built and tested offline here; run on a Mac on a Shimmer3R, 2026-12-10 (`bindings/test-runs/2026-12-10-macmini-m4-first-stream-quiet.md`) |

"Built and tested offline here" is the repository's Windows checks: each runner compiles and its
own tests pass with no unit and no port. None of these runners has yet run on a unit
(`bindings/TESTED.md`). The browser's `smoke.quick` and `link.reconnect_loop` are BLE only; its
`web.*` items run over Web Bluetooth or, with `--classic`, Web Serial. The Java USB runner opens the
port through the binding's `SerialLink`, as Java Shimmer Capture does; it has run only on macOS. Each runner writes its report to
`hil/out/<time>-<binding>/report.json` (`<time>-base`, `<time>-web-serial` and
`<time>-swift-classic` for the runners that share a binding with another).

## How to run each runner

- **Python:** `python -m pytest hil` with a rig file; this file, "Setting up a bench".
- **Base:** `python hil/base_hil.py --command-port COM5 --uart-port COM7`; this file, "A multi-slot base".
- **Browser:** `npm run hil:capture -- --unit Shimmer3R-2F31` in `bindings/typescript`; `bindings/typescript/examples/capture/README.md`.
- **Web Serial:** `npm run hil:serial -- --transport usb|base` in `bindings/typescript`; `bindings/typescript/examples/capture/README.md`, "On hardware over Web Serial".
- **Swift BLE:** `hil/swift-ble/run.sh`; `hil/swift-ble/README.md`.
- **Swift USB:** `swift run --package-path hil/swift-usb SwiftUsbHIL /dev/cu.usbmodem1`; the commands above.
- **Swift Classic:** `swift run -c release shimmer-hil-classic /dev/cu.Shimmer3R-86F8` in `hil/swift-classic`; `hil/swift-classic/README.md`.
- **Dart:** `flutter run -d macos -t lib/hil.dart --dart-define=HIL_UNIT=2F31` in `bindings/dart/capture`; `bindings/dart/capture/README.md`.
- **C#:** `dotnet run --project hil/csharp -- --transport ble|classic --unit <name>`; `hil/csharp/README.md`.
- **C# USB:** `dotnet run --project hil/csharp-usb/CSharpUsbHil.csproj -- <port>`; the commands above.
- **Java USB:** `./gradlew hilUsb -PhilArgs="<port>"` in `bindings/java`; `bindings/java/src/hil/README.md`.
- **Java Classic:** `./gradlew hilClassic -PhilArgs="COM7"` in `bindings/java`; `bindings/java/src/hil/README.md`.
- **Android:** `adb shell am instrument ... -e hilUnit Shimmer3R-2F31`, then `hil/android/pull.sh`; `hil/android/README.md`.
- **React Native:** `npm run hil:android -- --unit Shimmer3R-2F31` in `bindings/typescript/react-native/example`; its `README.md`.

## Recording a run

1. Run the runner, as above.
2. `python hil/record.py --machine <a generic name: windows11-laptop, macmini-m4> <report.json ...>`
   writes `bindings/test-runs/<date>-<machine>-hil-<binding>.md`, with the commit (and whether the
   working tree had uncommitted changes), the units and their firmware, and every item's result.
   Add `--toolchains` and `--not-run` for what the reports cannot say. It prints the matrix cells.
3. Paste the cells into `bindings/TESTED.md`'s matrix, and commit the run file with them, in the
   same PR. Keep a failure and its rerun as two runs.

`record.py` needs Python 3.9 and nothing else. It never copies the report's `operator`, `bench`
or library path, and never names the machine from its host name: the repository is public.

## Basic binding HIL contract

`SPEC.md` gives each item's rules; this section gives the reasons behind its shape. It applies to the protocol-level physical HIL runners in `hil/`, beginning with Python
and the Swift BLE runner. It deliberately does **not** prescribe a Capture application check: app
workflows, UI checks, and their browser/Dart runners are separate work. Keep the two paths separate
when adding a basic HIL for another binding.

| Path | Required sequence | Purpose |
|---|---|---|
| **Routine no-write stream baseline** | connect → stream → stop → stream → disconnect | Validates the normal application path without changing persistent unit state. It is the short, repeatable default and is the evidence used to compare link reliability over time. A fresh link starts each item or cycle. |
| **Opt-in InfoMem configuration** | connect → write InfoMem → disconnect → fresh connect → verify the requested configuration → disconnect; repeat the same sequence to restore the saved configuration | Proves that a configuration write persisted and that a clean handshake can read it back. It must not use a stream on the same connection as the write, and must restore the saved configuration through its own fresh-link verification sequence. |

Do not treat a successful stream after a configuration write on the same connection as proof that
the write is safe. Conversely, a write failure must not turn a later no-write streaming result into
a configuration-test result: close the failed link and let the next item start fresh. Long duration
experiments such as timestamp rollover remain separate opt-in items.

### Required diagnostic ladder

Every basic binding HIL should use these distinct items where its transport supports them. An item
has one connection pattern and one question; it must not combine a configuration write, reconnect,
or long run with evidence intended to answer a different question.

| Layer | Item / sequence | Question it answers |
|---|---|---|
| 1. Handshake | connect → identify → read battery/status → disconnect | Can this transport establish a healthy protocol session? |
| 2. Same-link lifecycle | connect → stream → stop → stream → disconnect | Can streaming start and stop twice on one healthy connection? |
| 3. Fresh-link lifecycle | five times: connect → short stream → stop → disconnect | Does reconnecting introduce a failure that a same-link lifecycle does not? |
| 4. In-stream commands | connect → stream while reading battery/status → stop → disconnect | Can replies coexist with sample traffic? |
| 5. Persistent configuration | write InfoMem → disconnect → fresh-connect verify; restore by the same sequence | Did a configuration persist and can a fresh handshake read it safely? Explicit opt-in only. |
| 6. Stress and duration | throughput, overlap, rollover, soak | Does the link hold under an intentionally more demanding or long-running case? Explicit opt-in only. |

The routine baseline is layers 1–3 (and layer 4 where available), kept short enough for repeated
bench runs. Layers 5–6 are investigations, not prerequisites for ordinary link-health evidence.
If an implementation cannot provide a layer—for example, no BLE transport or no physical mobile
device—it reports `not_covered` with the reason rather than claiming a pass.

### Evidence and failure reporting

Every physical result records the unit identity and firmware, transport, configured rate and
channels, plus device-timestamp rate, missing samples, host-arrival silence, and stop latency where
the host can observe them. For a command failure, record the command, expected ACK or reply, actual
reply (if any), elapsed time, and whether samples continued afterwards. This makes a healthy stream
with a failed stop ACK visibly different from a reception failure.

Keep an initial failure and an intentional rerun as separate runs in `bindings/TESTED.md`; never
replace a failure with a retry. Recovery probing is diagnostic only, not a passing test result.

## What it tests

| Item | What it does | Fails when |
|---|---|---|
| `smoke.quick` | One link over BLE (Classic in the C#, Java and Swift Classic runners; `SPEC.md` defines it over either): connects, checks battery, streams 5 s, stops, then streams another 5 s before disconnecting | No battery reply or voltage outside 3.0-4.5 V; either stream has over 20% missing samples, a repeated timestamp, rate differs by over 1%, over 2 s silence, or a discarded/error event; either stop fails |
| `stream.rest` | Connects and streams 20 s at the unit's own configuration, the unit lying still | More than 1 % of samples missing, by gaps in the unit's own timestamps; a timestamp repeats; the rate those timestamps give is more than 1 % off the configured rate (on a Shimmer3R with an odd divider, the effective rate, DEV-1238); over 1 s of silence on the link; accel more than `accel_tolerance_ms2` from 9.81 m/s² |
| `config.sampling_rate` | **Opt-in (`-m writes_infomem`):** for each requested rate, writes it, disconnects, then uses a fresh link to verify it; restores the unit's saved rate by the same write/disconnect/fresh-verify sequence | A write does not complete; the fresh link does not report the rate that was asked for; its own rate or channels do not come back after restoration |
| `classic.idle_start` | Over Classic: 40 s connected and idle, then START_STREAMING | It takes over 500 ms. A Bluetooth Classic link left quiet answers its next command only after about 1.8 s (Windows), which the library's status poll prevents |
| `link.data_rate` | The firmware's data-rate test, 5 s | Packets missing or bytes dropped; under 90 % of the unit's baseline, when the rig gives one |
| `stream.in_stream` | Streams 10 s, and halfway through reads the battery and the status (`read_battery`, `read_status`, DEV-1268), whose replies come among the packets | No battery reply, or one outside 3.0-4.5 V; no status reply, or one that does not say streaming; anything discarded while streaming; the stream fails the checks of `stream.rest` |
| `stream.in_stream_overlap` | Streams 20 s, and three times, 5 s apart, asks for the battery and the status together: both commands go out before either reply, as the Java HIL's `inStream` overlaps them (DEV-1262) | A round's two commands do not both go out; a round has no battery reply, one outside 3.0-4.5 V, no status reply, or one that does not say streaming; anything discarded; more than one sample missing where a round's replies came (one is reported, not failed: a Shimmer3 gives up a sample slot to answer, DEV-1297); elsewhere, the checks of `stream.rest` |
| `link.start_on_connected` | Starts streaming the moment the library says READY, as an app does that starts on that state change, and streams 10 s. The Java driver said CONNECTED with connect commands still queued (DEV-1275); this library says READY only once its handshake queue is empty, and fails the protocol on an earlier `start_streaming` | READY did not come with INITIALISED, or before the channels and rate were known; anything discarded or an error between READY and streaming; the stream fails the checks of `stream.rest` |
| `sd.abort` | On a Shimmer3R, downloads a file of 64 KiB to 1 MiB from its card (a path of at most 96 characters, not the microphone's) six times, aborting each partway: mid-window, and just short of a window's end and of the file's end, where the window's closing frame usually comes before the abort's ACK. After each, a second abort, and a status read at once. Notes which came first after each abort. Reads the card only | The abort's result, or READY, does not come within 3 s; the result is neither aborted nor complete at the file's size, or does not resume where the bytes delivered end; the second abort writes anything; the status read does not get its own reply (a host that ends the download on the closing frame takes the abort's late ACK as that reply, and fails on it); any error. A Shimmer3, a unit docked, on USB, logging or sensing, or a card with no such file is `not_covered` |
| `link.reconnect_loop` | Connects, streams 5 s and closes, five times, the unit resting between links | A cycle does not connect or stream, or its link does not close cleanly; a cycle's stream fails the 1% loss/rate, 1 s silence or 1 m/s² at-rest checks |
| `stream.rollover` | **Opt-in (`-m slow`):** streams 10 minutes, past the 512 s wrap of the unit's 3-byte timestamp wherever the stream starts. Once a unit, over Classic if the rig lists it | The checks of `stream.rest`; the counter never wrapped; the library's calibrated timestamps do not step as the raw ticks do (its unwrap: DEV-1023 was the same wrong rule in four APIs). A record the firmware never stamped (a tick of 0) is held at the last time, as the unwrap does, and noted |

An item is the worst of its runs, one per unit and transport (`stream.rollover`: one per unit):
fail, then not_covered, then pass, as in the firmware HIL. **What the bench lacks is reported, not failed:** a transport the rig does not
list for a unit, a call the library under test does not have, or a combination the rig names as a
known issue is `not_covered`, with the reason.

Every test opens its own link and closes it, so a failure leaves the next test a clean start; a
unit gets a few seconds' rest between links.

**A unit that stops answering is given time, then caught.** When a link will not open, the suite
tries all the unit's links every 10 s for up to 3 minutes. If one answers, the unit was only silent:
the run is made again, with a note of how long it was silent. If none does, the run before, the last
that reached the unit, fails ("the unit stopped answering after this run; it needs a power cycle"),
and the unit's remaining runs are `not_covered` instead of each timing out.

**One suite per unit at a time.** Another host on the same unit looks like a hung unit. When a second
HIL held a Shimmer3R over Classic, this suite's Classic port was refused ("Access is denied" is
Windows saying another process has the port), and its BLE link connected but got no ACK: the unit
answered over the other suite's Classic link (DEV-1276). Before a run, make sure no other HIL (the
Java, Android or firmware HIL, or another session's run of this one) is using the units.

One opt-in item, left out unless asked for with `-m soak`, as it can leave a unit needing a power
cycle:

| Item | What it does | Fails when |
|---|---|---|
| `soak.config_sessions` | `--sessions` (10) back to back: connect, set 51.2 and 512 Hz and stream 3 s at each, set the unit's own rate back, disconnect | A write does not complete, or the unit stops answering (DEV-1246) |

## Setting up a bench

1. `pip install pytest bleak pyserial` (Python 3.10+; also `tomli` on 3.10).
2. Build the library in the checkout under test: `cargo build --release`.
3. Copy `rig.example.toml` to `rig.toml` (git-ignored), or keep it anywhere and set `HIL_RIG`.
   It is the firmware HIL's format (log-and-stream-common `Test/hil`): units named by their MAC,
   never by COM number. This suite's own keys are `transports`, `data_rate_kib_s`,
   `accel_tolerance_ms2`, `known_issues`, `ble_address`, `ble_short_interval`, `usb_port` and
   `classic_port`.
   `ble_short_interval = false` keeps a Windows BLE link from asking for a 15 ms interval, so the
   link keeps Windows' own interval and has no early change of it, as on a Mac: for reproducing
   on Windows a fault seen on a Mac. On macOS, scan with
   Bleak and set `ble_address` to the CoreBluetooth UUID for each unit; the Bluetooth MAC is
   still used for the unit's identity and report. A `known_issues` entry skips that combination, so leave it
   out when intentionally reproducing the issue.
4. For Classic, pair each unit (no PIN on current firmware). On Windows the suite finds its port by
   the MAC in the port's hardware ID. On macOS and Linux, set the unit's `classic_port` to the port
   the OS made: `/dev/cu.Shimmer3R-86F8` on macOS; on Linux, after pairing with `bluetoothctl`,
   `sudo rfcomm bind 0 <MAC> <channel>` makes `/dev/rfcomm0` (the user in the `dialout` group; the
   channel is the one `sdptool browse <MAC>` gives for the serial port, 6 on a Shimmer3 and 2 on a
   Shimmer3R as tested, and without it the port opens and carries nothing). BLE needs no
   pairing.
5. Units lying still for `stream.rest`, and connected to nothing else: a Shimmer holds one link at
   a time, so close Consensys, the Android HIL and the firmware HIL first.
6. For `sd.abort`, a Shimmer3R undocked, on its battery, with a card holding a logged file of
   64 KiB to 1 MiB, its path at most 96 characters. A docked unit's card is the host's USB drive, so the unit refuses it, and the
   item is `not_covered`. Nothing on the card is changed.

Without a rig file, only the tests that need no hardware run (`test_checks.py`, `test_session.py`,
`test_record.py`, `test_base_offline.py`, and the byte-230 rule's test in `test_usb_config.py`); CI
runs those.

**USB** is a transport like the other two. A rig unit lists `usb` in its `transports` with its
`usb_port` (a Shimmer3R's USB-C serial port, or a Shimmer3 dock's); or, with no such unit,
`HIL_USB_PORT` names a port and the suite adds a unit called `usb` for it. Only `usb.config_write`
runs over USB, and only with `-m writes_infomem`: it toggles `rtc_error_leds`, reads it back,
restores the original whatever the toggle did, then reads it on a fresh link, comparing by
`SPEC.md`'s byte-230 rule. A failed write and a failed restore are reported apart. Run it only with
the intended unit connected and idle; the USB dock protocol does not stream.

`csharp-usb`, `swift-usb` and the Java binding's `hilUsb` Gradle task do the same through each
binding's `DockProtocol`: `usb.reads` by default (the handshake, battery, clock, Bluetooth module
and configuration), and `usb.config_write` with `--write`. A lost link fails at once, with its
reason. `swift-usb` is macOS only. `hilUsb` opens the port with the binding's `SerialLink.openUsb`, so it
needs no platform's tools, and it has run on macOS and Windows, not yet on Linux. Until
2026-12-16 it set the port up with `stty` and opened it as a file. macOS puts a port back to 9600
baud when `stty` closes it, so a Shimmer3's dock never answered
(`bindings/test-runs/2026-12-16-macmini-m4-hil-usb-be69-dock.md`). The C# and Swift Capture apps have no USB link, so these test the bindings, not the apps.
Java has no BLE transport in this binding, so its physical HIL is USB.

## A multi-slot base (Base6, Base15)

`hil/base_hil.py` tests the Python binding's base link (`bindings/HOST.md`, the base's link): its
`SmartDockProtocol` on the base's command port, and a `DockProtocol` on the Shimmer's UART for each
slot the base selects. It is its own program, not a pytest test, and writes nothing to the base or
to a Shimmer.

```
python hil/base_hil.py --command-port COM5 --uart-port COM7     # Windows: channels B and D
python hil/base_hil.py --command-port /dev/cu.usbserial-XXXXB --uart-port /dev/cu.usbserial-XXXXD
python hil/base_hil.py --command-port COM5 --uart-port COM7 --checkout <another checkout>
```

It needs `pyserial`, the library built (`cargo build --release`, or `SHIMMER_HOST_CORE_LIBRARY`
naming it), a base on USB, and a Shimmer docked in at least one slot for the select items. Close
Consensys, or anything else holding the base's ports, first. It prints PASS, FAIL or NOT_COVERED per
item, writes `hil/out/<time>-base/report.json` in this suite's format, with the base's version and
occupancy under `base` and each docked Shimmer under `units`, and `logs/base.log`. It exits non-zero
if an item failed.

| Item | What it does | Fails when |
|---|---|---|
| `base.connect` | Opens the command port and connects: the base's version (`SDV$`), then its occupancy (`SDQ$`) | Not READY: nothing answers `SDV$` as a base does in any of its 15 tries, 1 s each and 2 s apart (43 s); no version; a slot count other than 6 or 15; no occupancy of every slot |
| `base.active_slot` | Reads the slot routed to the Shimmer's UART (`SDP$`) | The request does not complete, or completes with no slot reported |
| `base.select` | For each slot holding a Shimmer: selects it without its SD card (`SDP,NN$`) and lets it settle (1.5 s); connects its Shimmer over the dock protocol on the Shimmer's UART; reads its battery and its configuration; then releases every slot (`SDD$`). One run per slot, the unit resting 8 s (`--settle`) between slots | The select does not complete or routes another slot; the Shimmer is not READY over the dock protocol; no battery, or one outside 3.0-4.5 V; the configuration read does not complete; the release does not complete or leaves a slot routed |
| `base.select_sd` | The first held slot with its SD card (`SDC,NN$`), settled (6 s); its Shimmer connected over the dock protocol; released. The card shows up on the host as a USB drive while selected; nothing reads it | As `base.select`'s select, connect and release |
| `base.resend` | Each kind of base command with its first try cut, as the base loses a byte while its main loop is busy (`src/smartdock/mod.rs`, the module documentation): `SDQ$`, then `SDP,NN$` (the first held slot without its SD card, after the 8 s rest) and later `SDD$`, short their first byte, which the base refuses (`E`), and `SDP$` short its `$`, which it leaves unanswered. Every later try is written whole. One run per command, about 25 s in all | A command is taken on its cut first try, is not sent again, or is not taken on its second try, whole; an answer other than a whole command's (the occupancy read at `base.connect`, the slot selected, that slot routed, then none). A failed slot change is released at once, and the item always ends with every slot released |
| `base.release` | Releases every slot (`SDD$`), then reads the routed slot | Either does not complete; a slot is still routed |

A base that does not connect leaves the other items `not_covered`. With no slot holding a Shimmer,
`base.select` and `base.select_sd` are `not_covered`, and so is `base.resend`, whose slot change is not sent; its other three commands still run. A slot whose Shimmer fails is released all the
same, so the next slot starts clean. `--write` is accepted for the opt-in write items to come; none
exists yet, and it reports `base.config_write` as `not_covered`.

**Finding channels B and D.** A base is an FTDI FT4232H (USB 0403:6011): one cable, four serial
ports, channels A to D. The command port is channel **B** and the Shimmer's UART channel **D**;
A and C are the bootloaders and are never opened.

- **Windows:** the four ports are four COM ports. In Device Manager, a port's *Details* tab,
  *Hardware Ids*, holds `MI_01` for channel B and `MI_03` for channel D (`MI_00` A, `MI_02` C). Or,
  in Python: `python -c "from serial.tools import list_ports; [print(p.device, p.hwid) for p in list_ports.comports() if 'VID:PID=0403:6011' in p.hwid]"`,
  whose `LOCATION` ends in `x.1` for B and `x.3` for D. They are usually consecutive, B the second of
  the four and D the fourth.
- **macOS:** `ls /dev/cu.usbserial-*` lists four ports sharing a serial number, ending `A` to
  `D`: B is the one ending `B`, D the one ending `D`.
- **Linux:** four `/dev/ttyUSB*` ports; `udevadm info /dev/ttyUSBn | grep ID_USB_INTERFACE_NUM` gives
  `01` for B and `03` for D.

A port given as the command port that is not one fails `base.connect` within 43 s: nothing answers
`SDV$` as a base does.

**Offline.** `hil/test_base_offline.py` runs every item against a scripted base and the dock traces'
Shimmer (`conformance/traces/logandstream/dock_capture_view.trace`), and `base.connect` against the recorded
Base6 and Base15, opening no port: `python -m pytest hil/test_base_offline.py`.

**Later:**
- Opt-in write items behind `--write`: a configuration write over the dock, read back over a fresh
  select of the same slot, then restored.
- The SD card's drive while `base.select_sd` holds it: seen by the host, and a file read.
- Finding channels B and D by the ports' USB interface, so only the base need be named.
- A Shimmer's battery while it charges in the base, against its charger status.

## Known issues on the bench

The rig names them per unit, item and transport, so that a known firmware fault is reported as
not covered, with its key, instead of failing the library:

- **DEV-1246**: a Shimmer3 with an RN4678 on LogAndStream v1.1.5 can stop answering every command
  after a BLE configuration write, until it is power-cycled. `config.sampling_rate:ble` on such a
  unit is left out.

## Not yet

A lock per unit that every HIL on a bench takes before it opens a link, so that two suites cannot
share a unit; a power cut mid-stream through the bench hub (LINK_LOST, then a clean reconnect); a
unit left streaming by a host that died; Classic and BLE units at once; the same items through
the Java binding; a release gate with required items and a commit status, as the Android HIL posts;
a nightly run; the HIL coverage page (DEV-1203).
