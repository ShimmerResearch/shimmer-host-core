# The HIL's contract, for every runner

What every hardware-in-the-loop runner of this library does, whatever its binding: the items and
their pass and fail rules, the groups they run in, the rest between links, the report each runner
writes, and the one configuration rule they share. The Python HIL (`hil/`, its `conftest.py` and
`test_*.py`) is the reference: where this file and a runner disagree, the runner is wrong, and
where this file and the Python HIL disagree, fix one of them in the same PR.

`hil/README.md` says how to run each runner, and which items each implements. `hil/record.py`
turns reports into a run file for `bindings/TESTED.md`.

## The rules for a runner

- **A report per run,** `report.json` in `hil/out/<time>-<binding>/`, in the format below. `<time>`
  is the local start time, `YYYYMMDD-HHMMSS`; `<binding>` is the report's `binding`, or a runner's
  own suffix where one binding has more than one runner: `base` (the Python base runner),
  `web-serial` (`web-serial-mock` on the recorded sensor) and `swift-classic`. `hil/out/` is
  git-ignored.
- **No port in a normal unit-test run.** A binding's own tests, `cargo test`, `npm test`, `gradle
  test`, `dotnet test`, `python -m pytest hil` without a rig file: none of them opens a serial
  port, scans or connects. A runner touches hardware only when started as a runner, with the unit
  named.
- **Writes only with an explicit flag.** The default run is the quick group, which changes nothing
  on a unit. An item that writes runs only when asked for by its own flag or name (`-m
  writes_infomem`, `--write`, `--items config.sampling_rate`).
- **Long runs only when asked for,** the same way (`-m slow`, `-m soak`).
- **One concern per item.** An item answers one question with one connection pattern. A write
  never shares a link with a stream that is evidence for another item, and a reconnect is
  `link.reconnect_loop`'s, nobody else's.
- **What the bench lacks is `not_covered`, not a failure,** with the reason: a link the unit or the
  runner does not have, a call the library under test lacks, a combination the rig names as a known
  issue, or an item whose precondition item did not pass.
- **Every link is a fresh one, closed whatever happens,** and the unit rests between two links.

## The rest between links

**8 seconds** (`SETTLE_S` in `hil/conftest.py`): after each item's run on a unit, before the next
link, and between `link.reconnect_loop`'s cycles. Windows can hold a closed link for a few
seconds, and a Shimmer takes one link at a time. The Python HIL's rig file can change it
(`settle_seconds`); every other runner uses 8 s. Within one item, the links of a write and its
verification follow each other with no rest: opening a link tries again after 3 s if it does not
open.

## The groups

| Group | Runs | Items |
|---|---|---|
| **quick** | by default | `smoke.quick`, `stream.rest`, `link.reconnect_loop`, `classic.idle_start`, `link.data_rate`, `stream.in_stream`, `stream.in_stream_overlap`, `link.start_on_connected`, `sd.abort`, `usb.connect`, `usb.reads`, `usb.greyed_out`, `base.connect`, `base.active_slot`, `base.select`, `base.select_sd`, `base.resend`, `base.release`, and the browser's `web.*` items |
| **writes** | only when asked for | `config.sampling_rate`, `usb.config_write`, and `base.config_write` (reserved: no runner has it yet, and `--write` reports it `not_covered`) |
| **long** | only when asked for | `stream.rollover`, `soak.config_sessions` |

Every item is in exactly one group, the one its row in the items table below names.

The quick group writes nothing to a unit. In the Python HIL these are its markers: `quick`,
`writes_infomem`, and `slow` and `soak`.

## The stream checks

Most items judge a stream by the same figures (`hil/checks.py`), counted over the stream's own
interval, from its first sample to its last:

- **Missing:** gaps in the unit's own timestamps. A step over 1.5 periods is `round(step / period)
  - 1` samples missing. The period is the unit's effective rate: on a Shimmer3R, an odd clock
  divider samples one tick early, every `2 * floor(divider / 2)` ticks (DEV-1238).
- **Repeated:** a step of zero.
- **Rate:** 32768 Hz over the median step of the unit's timestamps.
- **Silence:** the longest time between two samples' arrival at the host.
- **Accel at rest:** the mean magnitude of the calibrated low-noise (else wide-range) accelerometer.

**The strict rule** fails a stream that has under 2 samples, over 1 % missing, a repeated
timestamp, a rate over 1 % from the effective rate, over 1 s of silence, or accel more than the
unit's `accel_tolerance_ms2` (1 m/s² unless the rig says otherwise) from 9.81 m/s².

## The items

| Item | Group, links | What it does | Fails when |
|---|---|---|---|
| `smoke.quick` | quick, BLE or Classic | One link, over any Bluetooth link: identify, read the battery, stream 5 s, stop, stream 5 s, stop, disconnect. The Python, browser, Swift BLE, Dart, Android and React Native runners run it over BLE; the C#, Java and Swift Classic runners over Classic (C# over either, as asked) | No battery reply, or one outside 3.0-4.5 V; either stream has under 2 samples, over 20 % missing, a repeated timestamp, a rate over 1 % off, over 2 s of silence, or anything discarded; either stop does not return READY. No accel check |
| `stream.rest` | quick, BLE and Classic | Streams 20 s at the unit's own configuration, the unit lying still | The strict rule |
| `link.reconnect_loop` | quick, BLE and Classic | Five cycles of: a fresh link, stream 5 s, stop, close; the rest between cycles | A cycle does not connect, stream, stop or close cleanly; a cycle's stream fails the strict rule. The item stops at the first cycle that fails to connect |
| `classic.idle_start` | quick, Classic | Connects, stays idle 40 s, then starts streaming | Streaming does not start, or takes 500 ms or more to |
| `link.data_rate` | quick, BLE and Classic | The firmware's data-rate test, 5 s | The result is not complete; any packet missing or byte dropped; under 90 % of the unit's baseline, when the rig gives one |
| `stream.in_stream` | quick, BLE and Classic | Streams 10 s; halfway, reads the battery and then the status | No battery reply, or one outside 3.0-4.5 V; no status reply, or one that does not say streaming; anything discarded while streaming; the strict rule |
| `stream.in_stream_overlap` | quick, BLE and Classic | Streams 20 s; three times, 5 s apart, sends the battery and status reads both before either reply | A round's two commands do not both go out; a round lacks either reply, or its battery is outside 3.0-4.5 V, or its status does not say streaming; anything discarded; over 1 sample missing in the 1 s after a round (one is noted, DEV-1297); the strict rule on the rest |
| `link.start_on_connected` | quick, BLE and Classic | Starts streaming the moment the library says READY; streams 10 s | READY did not come with INITIALISED; the channels or rate were not known at READY; anything discarded or an error between READY and streaming; the strict rule |
| `sd.abort` | quick, BLE and Classic | The Python runner only. A Shimmer3R's card: the first file under `data/<trial>/<session>/` of 144 KiB to 1 MiB. Six downloads of it from byte 0, each aborted once the bytes held pass a point: 40 KiB in (the unit still sending, so its ACK comes first), 2 KiB short of the first window's end and 8 KiB short of the file's end (the whole window sent, so the closing frame comes first, and at the file's end it says the file is complete). After each result, a second abort, then a status read at once. Notes which came first after each abort, the abort's ACK or the window's closing frame, and any download complete before its abort could be sent (the file's last bytes and its end in one read). Reads the card; writes nothing. A Shimmer3, a unit docked, on USB, logging or sensing, or a card with no such file is `not_covered` | No download still under way to abort; the abort writes nothing; no result and READY within 3 s of the abort; a result other than aborted, or complete short of the file's size; the result's resume point is not where the bytes delivered end; the second abort writes anything; the status read gets no reply of its own within 6 s, or the protocol fails; any error |
| `usb.connect` | quick, USB | The Web Serial runner only, which splits the handshake from the reads: connects over the dock protocol and identifies the unit. The other USB runners' `usb.reads` includes this | Not READY within 30 s; no identity; a MAC that is not 12 hex digits; hardware that is not a Shimmer3 or Shimmer3R |
| `usb.reads` | quick, USB | Over the dock protocol: the handshake, then the battery, the clock, the Bluetooth module's version and the configuration. In the Web Serial runner, after `usb.connect` on the same link, and through the page | Any of them does not complete; in the Web Serial runner also a battery outside 3.0-4.5 V, no Bluetooth module's version, or a configuration that differs from the page's edit of it |
| `usb.greyed_out` | quick, USB | The Web Serial runner only, after `usb.connect`: the page's controls that the dock protocol cannot serve (streaming, recording, rate, SD, calibration, LED, names, the module's update) | A control is enabled, or does not say in its title why it is not |
| `base.connect` | quick, base | Opens the base's command port and connects: its version (`SDV$`), then its occupancy (`SDQ$`) | Not READY: in the Python runner, nothing answers `SDV$` as a base does in any of its 15 tries (43 s); in the Web Serial runner, within 15 s; no version; a slot count other than 6 or 15; no occupancy of every slot |
| `base.active_slot` | quick, base | The Python base runner only: reads the slot routed to the Shimmer's UART (`SDP$`) | The request does not complete, or completes with no slot reported |
| `base.select` | quick, base | For each slot holding a Shimmer (the Web Serial runner: one, the first or `--slot`): selects it without its SD card (`SDP,NN$`), lets it settle (1.5 s), connects its Shimmer over the dock protocol, reads its battery (the Python runner also its configuration); the Python runner then releases every slot, resting 8 s between slots | The select does not complete or routes another slot; the Shimmer is not READY over the dock protocol, or READY before the settle; no battery, or one outside 3.0-4.5 V; the configuration read does not complete; the release does not complete or leaves a slot routed. No slot holding a Shimmer is `not_covered` |
| `base.select_sd` | quick, base | The Python base runner only: the first held slot with its SD card (`SDC,NN$`), settled (6 s); its Shimmer connected over the dock protocol; released | As `base.select`'s select, connect and release |
| `base.resend` | quick, base | The Python base runner only: `SDQ$`, `SDP,NN$` (the first held slot without its SD card, after the 8 s rest), `SDP$` and `SDD$`, each with its first try cut as the base loses a byte: short its first byte, which the base refuses (`E`), or, for `SDP$`, short its `$`, which it leaves unanswered. Later tries are written whole. One run per command; every slot released at the end | A command is taken on its cut first try, is not sent again, or is not taken on its second try; an answer other than a whole command's. No slot holding a Shimmer leaves `SDP,NN$` unsent, and the item `not_covered` |
| `base.release` | quick, base | Releases every slot (`SDD$`), then reads the routed slot | Either does not complete; a slot is still routed; in the Web Serial runner, the docked Shimmer's link did not end |
| `config.sampling_rate` | writes, BLE and Classic | For 51.2, 256 and 512 Hz: write the rate on one link, close it, verify on a fresh link; then restore the unit's own rate by the same write, close, fresh-verify | A write does not complete; a write or a fresh link reports a rate over 0.5 % from the one asked for; the channels change; the restore fails |
| `usb.config_write` | writes, USB | Toggles `rtc_error_leds`, reads it back, writes the original back and reads that back, then reads it on a fresh link. The restore runs whatever the toggle did | The setting is not on/off; the edit changes more than one byte; a write does not complete; a read-back gives another value or differs by the byte-230 rule; the fresh link differs. A failed write and a failed restore are reported apart |
| `stream.rollover` | long, once a unit, Classic if listed, else BLE | Streams 10 minutes, past the 512 s wrap of the unit's 3-byte timestamp | The strict rule; the counter never wrapped; the library's calibrated timestamps do not step as the raw ticks do (a tick of 0 is held at the last time, and noted) |
| `soak.config_sessions` | long, BLE and Classic | `--sessions` (10) sessions back to back: connect, set 51.2 Hz and 512 Hz and stream 3 s at each, set the unit's own rate back, disconnect | A write does not complete, or the unit stops answering |

**The browser's own items** (`bindings/typescript/examples/capture/hil.mjs`) drive the page, not
the library alone: `web.connect` (the chooser lists the unit, and the handshake identifies it),
`web.battery_status`, `web.stream` (`--seconds` of stream: the rate, 99 % received, nothing
discarded), `web.stop`, `web.data_rate`, `web.reconnect`, and `web.page_errors` (only when the
page threw). They are quick, and write nothing.

An item's status, over its runs (one per unit and link), is the worst of them: `fail`, then
`not_covered`, then `pass`.

## The byte-230 rule

**When a configuration written is compared with one read back, byte 230 bit 0 is left out.** The
firmware owns that bit, its configuration file's flag, and sets it itself after a write; every
other bit must match. Bytes of another length differ as a whole.

```
differs(i) = (expected[i] XOR actual[i]) AND (i == 230 ? 0xFE : 0xFF) != 0
```

The library applies the same rule inside a configuration write (`src/logandstream/dock.rs`,
`configuration_written`, which also leaves out the MAC, bytes 224-229), and reports the count only
in the result's text ("the device stored N byte(s) other than written"). The C ABI gives no value
for it, and no call compares a later read with a saved copy, so each runner has its own copy of
this rule, named for it and citing this section: `writable_differences` (Python),
`writableDifferences` (Java, Swift) and `WritableDifferences` (C#).

## `report.json`

Schema `shimmer-host-core-hil-report/1`. One JSON object:

| Field | Type | What it holds |
|---|---|---|
| `schema` | string | `shimmer-host-core-hil-report/1` |
| `kind` | string | `automated` |
| `binding` | string | The binding the runner tests: `python` (the Python HIL and the base runner), `web` (the browser and Web Serial runners), `swift`, `dart`, `csharp`, `java`, `android` or `react-native` |
| `subject` | string | What was tested, in words: the library, and the app or link where it is not the library alone |
| `commit` | string | The checkout's `git rev-parse HEAD`, with `+dirty` when tracked files had uncommitted changes; `unknown` when git could not say |
| `library` | object | `version` (the library's own), `abi` (its C ABI version, or null where the binding does not expose it). Optional: `binding`, `path`, which `record.py` never copies |
| `os` | string | The operating system the runner ran on, and its version, as the runtime gives it (`Windows-11-10.0.26200`, `macOS 26.6.2`); on a phone, `Android <release>` from the device (`Android 15`). Never the machine's name |
| `bench` | string | `unnamed`, unless the person running it names the rig (the rig file's `bench`, or `--bench`). Never a host name, a phone's model, or anything a runner reads from its environment |
| `operator` | string | Always `""`: never a person's name, whatever the environment says. `record.py` never copies it |
| `browser` | string | The web runner only: Chrome's version |
| `created` | string | When the report was written, ISO 8601 in UTC (`2026-11-06T02:51:58Z`) |
| `duration_s` | number | The run's length, in seconds |
| `units` | array | Each unit: `name` (the rig's name, or as it advertises), `platform` (`shimmer3`, `shimmer3r`, `base` for a multi-slot base itself, or empty when not known), `transports` (the links run: `ble`, `classic`, `usb`, or `base` for a Shimmer reached through a base's slot; every unit names at least one), `identity` (the library's INITIALISED text, which names the hardware and the firmware, or null when no handshake finished). Optional: `mac`, `radio` (the Bluetooth module's build) |
| `results` | array | Each item run: `id`, `status` (`pass`, `fail` or `not_covered`), `runs` (how many runs), `note` (what each run measured or why it failed, each run as `<unit> <link>: ...`, joined by `; `, up to 2000 characters). Optional: `links`, the worst status on each link (`{"ble": "pass", "classic": "fail"}`), for a runner whose item ran over more than one, or whose units may not name the link (the base runner gives `{"base": ...}`, since a base with no Shimmer docked lists no unit) |

`record.py` puts a `base` link in TESTED.md's USB column, its cell saying it went through a base.

The machine a run was made on is not in the report: the person recording it names it, generically,
to `record.py --machine`.

A runner may add fields; `record.py` ignores what it does not know. An older report without
`binding` or `os` is still read: `record.py` takes the binding from `library.binding`, else from
its directory's suffix, and the platform from `--platform`.
