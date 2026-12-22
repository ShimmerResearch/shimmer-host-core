# C ABI 51: a Verisense session's queries, and a Verisense's links in TypeScript (DEV-1842)

- **When:** 2026-12-22
- **Commit:** this change, from `main` at `94b844ac`, C ABI 51
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 on the GNU host (`x86_64-pc-windows-gnu`, GCC as the linker), the
  core built with `cargo build --release` and for `wasm32-unknown-unknown`; clippy from the same
  release's MSVC host; Node 24.16.0; Python 3.10.11; Temurin JDK 21.0.13; .NET SDK 10.0.405 (the
  tests on net8.0); Dart 3.13.7; the Android SDK, without the NDK build; Chrome 159.0.8154.113
- **Hardware:** two second-generation Verisense units, docked on USB power:
  - Verisense-00-26011401CB9F, an SR61-6 (IMU), firmware v2.01.006, no passkey
  - Verisense-01-26090302D727, an SR68-10 (Pulse+), firmware v2.02.000, the default passkey, paired
    with this laptop before all but the last section

One call and one event kind are new, and no existing call changed: `verisense_session_query`, and
`SHIMMER_EVENT_VERISENSE_QUERY_RESULT` (62). TypeScript has a Verisense's Bluetooth and USB links and
a host over them, `VerisenseConnection`.

## No hardware

| What | Result |
|---|---|
| `cargo test --profile test-release` | 2,378 passed in 10 binaries; 2,380 with the longer wait below, by `cargo test --release`, clippy clean |
| `cargo clippy --all-targets --profile test-release` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 417 of 417 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 51 |
| TypeScript: `npm run typecheck`, `npm test` | clean; 809 passed, fifteen of them the two fixes for a dropped connection below |
| React Native: `node scripts/generate-core.mjs --check`, `npm test` | the generated core is what the header makes, 711 functions; 72 passed, among them the link given a Verisense's services |
| Python: `pytest` | 747 passed |
| C#: `dotnet test` | the binding's 568, Capture's 55 and its headless window's 7 passed |
| Java: `gradlew test captureTest` | `test` 587, `captureTest` 101 |
| Android: `gradlew :capture:testDebugUnitTest -x :cargoNdk`, the library built for Windows | 137 passed, none skipped. The AAR and the Capture APK were not built: no NDK build here |
| Dart: `dart test`, `dart analyze`, the core built with the GNU host | 581 passed; no issues |
| Swift | not run: no Swift here |
| `python tools/check_docs.py` | no errors |

A debug build of the C ABI's tests (`cargo test --test ffi`) stops in
`every_trace_replays_identically_through_the_c_abi`: a helper of the LogAndStream replay makes a
slice from a null pointer when an event has no values, which only a debug build checks. The helper
is older than this change and is left as it is. The optimised builds, which CI runs, pass.

## Over Bluetooth, in Chrome

`examples/verisense-hil.mjs`, which runs `examples/browser/verisense.html` in Chrome and answers its
Bluetooth chooser. Each connection reads both configurations, asks STATUS2, STATUS, the clock and the
BLE link's parameters, asks for a faster link, streams, decodes, stops, asks STATUS2 again and closes.
Nothing is written to the unit.

| Unit | Connections | Result |
|---|---|---|
| SR68-10 (D727) | 1, streaming 10 s | Connected in 2.1 s, every query answered. 501 payloads: GSR at 128 Hz with no gap, PPG 262 samples. The 244 payloads of sensor 8, the algorithm hub's heart rate, have no decoder yet |
| SR61-6 (CB9F) | 1, streaming 10 s | Connected in 2.0 s, every query answered. 100 payloads, 144,305 bytes, all decoded |
| SR68-10 (D727) | 4, streaming 5 s each | 4 of 4, connecting in 0.4 to 0.7 s |
| SR61-6 (CB9F) | 4, streaming 5 s each | **3 of 4.** The third failed: the GATT server disconnected, then the link did not open within 20 s, then it disconnected again |
| SR61-6 (CB9F) | 14, streaming 1 s each, 3 s apart | 14 of 14, connecting in 0.6 to 1.1 s |

- **Another program on the laptop was using the same units** during these runs, so they do not say how
  reliable the link is. The next section does, for the SR61-6.
- **Later runs are not counted.** Some connected to both units at once, and most of those connections
  opened, but the other program was changing the units' firmware by then.
- **After some closes the unit could not be found for a time.** Something held the link open, and a
  unit that is connected does not advertise.
- **A PPG sample's time jitters.** The library reports 49 to 50 gaps in 5 s of the SR68-10's PPG,
  about one sample to a data block. Its rule is the Java driver's, a gap where the rate between two
  blocks is out by more than 10%, and no sample was missing.

## A connection that drops as it opens, and closing

The SR61-6 again, with nothing else using it and the Bluetooth traffic traced (Windows' `BthPort`
events). It streamed 1 s a connection, 4 s apart, unless the table says otherwise.

| Build | Closing | Result |
|---|---|---|
| Before the fix | As built: the disconnect request, then the link closed | **7 of 8** |
| With the fix | As built | 8 of 8. The third hit the same drop and connected in 6.4 s |
| With the fix | No disconnect request | 8 of 8 |
| With the fix | The request written, not waited for | 8 of 8 |
| With the fix, as committed | As built; streaming 5 s, 3 s apart | 12 of 12, connecting in 1.0 to 2.9 s |

- **The cause of the failed connection.** The link was up for 84 ms and ended with reason `0x3E`: the unit
  had missed the start of the connection, which a radio link does now and then. Windows opened it
  again 3 ms later, by itself, and kept it for 27 s. Chrome had told the page it was disconnected, and:
  - `connect()` then resolved at once, on the link Windows had opened;
  - `getPrimaryService()` never settled;
  - `disconnect()` did nothing, because the page was already "disconnected".

  So the link's next attempts, 3 s apart, all failed.
- **The fix.** After such a drop the link connects, disconnects, and waits 5 s before its next attempt. The
  disconnect then takes effect, and Windows let the link go 3.1 to 3.5 s later, the 11 times it was timed.
  The runs above disconnected as soon as they had connected; the next section says why that changed.
- **Forced on the unit,** by asking it over its USB port to end the link as Chrome connected: the
  attempts as they were did not recover within three, in 2 of 2; with the fix the second attempt
  connected, in 5 of 5.
- **Closing stays as it was.** With the disconnect request waited for, the unit ends the link at once.
  Without it, or without waiting for it, Windows held the link for about 3 s more, and the unit
  could not be found meanwhile.
- **Two units on one computer.** In the last six of the twelve streams, about a quarter of the SR61-6's
  data was missing (29 to 31 blocks of its 960 Hz sensor in 5 s, not 38 or 39), with the link's
  parameters unchanged. The SR68-10 was streaming to another program over the same Bluetooth radio
  by then: a trace just after shows it taking 2 KB/s, and the SR61-6 getting 12.5 KB/s of the 14.4 it makes.

## A dropped connection that is given up on

The SR61-6 again, later the same day, asked over its USB port to end each link as Chrome connected.

- **What was left wrong.** Disconnected within 6 ms of the link coming up, Windows sometimes kept hold of
  it: in 2 of 4 tries, against none of 4 where the connection was held for 500 ms first. A next attempt then
  connected all the same, on the link Windows held. With no attempt left, the unit stayed connected and
  could not be found. A new link opened at once was also closed by the last one's disconnect.
- **The change.** The connection made to let go is held for 500 ms, and made again, up to three times, if it
  drops too. A new link to the device waits until it has been let go of.

`VerisenseConnection` connects and reads the clock, either after a link with one attempt has given up on
the drop, or by the link's own next attempt:

| Build | A new link at once, after one that gave up | The link's own next attempt |
|---|---|---|
| Disconnecting at once | 4 of 5. The drops cost it up to two more attempts and 10.4 s, one never connected, and one connected over a link Windows still held | 2 of 2, in 5.5 and 6.8 s, one over a link still held |
| Holding for 500 ms, as committed | **5 of 5**, let go of each time: three in 6.6 to 6.7 s, and two in 12.4 and 12.5 s, through one more drop that was not asked for | **2 of 2**, let go of each time, in 6.7 s |

## A link that drops once it is up

The SR61-6 again, late the same evening, with nothing else using it. Its link was asked to end over its USB
port once it had been up for 1.5 s, again and again. A second after each drop a new `VerisenseConnection`
connected and read the clock, as a host does after a loss. A connection was held where `connect()` was
there at once.

| Build | Drops | Held by Windows | Connected again after a held one | After the rest |
|---|---|---|---|---|
| Before | 16 | 2 | 29.4 and 29.5 s | 0.7 to 1.1 s |
| With the change | 36 | 3 | **8.7 to 8.8 s** | 0.6 to 3.8 s |

- **What was wrong.** Windows sometimes opens such a link again by itself and holds it, as it does one that
  drops as it opens. `connect()` then resolves at once and the services are never found, so the attempt
  ran to its 20 s. The next, 3 s later, came before Windows had let the link go, and dropped.
- **The change.** After a drop, a connection that is there in under 30 ms has 3 s to find its services, then is
  let go of for 5 s. This is done once: the next has its full time. A connection whose services are not
  found within an attempt's full time is let go of in the same way.
- **How the two are told apart.** `connect()` took 0 to 4 ms on the 5 that were held, and 71 ms or more on the 47
  that were not. None of those was cut short.
- **Not covered:** a new link asked for within about 0.2 s of the drop can find the held one still coming up. It
  then has the attempt's full 20 s.

## A stream's start that is acknowledged late

The SR68-10 again, once the other program had finished with it, on the build with the fix above.

| Build | Unit | Connections | Result |
|---|---|---|---|
| The start's ACK waited for 3 s | SR68-10 (D727) | 10, streaming 5 s, 3 s apart | All 10 connected, one of them in 17.9 s through two drops as it opened. **None streamed:** "no ACK to the stream's start within 3000 ms" |
| Waited for 10 s, as committed | SR68-10 (D727) | 10, the same | **10 of 10**, connecting in 0.4 to 0.6 s. 247 payloads each; GSR at 128 Hz with no gap |
| Waited for 10 s, as committed | SR61-6 (CB9F) | 8, the same | 8 of 8, connecting in 0.6 to 0.8 s. 49 payloads and 71,957 bytes each, no gap: with the SR68-10 idle, no data was missing |

- **The cause.** The firmware (v2.02.000) queues the start's ACK, then starts the sensors, then sends what is
  queued: its tasks run in the order of their bits, and TASK_CONFIG_OPER_PARSE and
  TASK_CONFIG_OPER_WRITE come before TASK_SEND_RESPONSE. So the ACK comes once the sensors are up.
- **Measured,** from the request to the ACK over Bluetooth:

  | Unit | Sensors on | The ACK came after |
  |---|---|---|
  | SR61-6 | its IMU among them | 0.38 to 0.40 s, 23 starts |
  | SR68-10 | GSR, and PPG through the algorithm hub | 2.68 to 2.76 s, 8 starts |
  | SR68-10 | the same and the IMU | 3.07 and 3.14 s |

  The SR68-10's IMU was off in the day's first runs, which passed, and on in the ten that failed. It
  was turned on between them, not by these runs.
- **The fix.** The start's ACK is waited for 10 s. So is the ACK to a write of the operational configuration,
  which the firmware queues behind the same work. No configuration was written to a unit here. DEV-1784
  measured both on this SR68-10 over USB on 2026-12-17: 2.7 s for each, and 3.7 s for each after a
  session of the firmware's own PPG, which makes the hub's next start reset it first.

## Over USB, in Chrome

The same script with `--usb`, a person picking the port in Chrome's chooser once. Closing leaves out the
disconnect request.

| Unit | Connections | Result |
|---|---|---|
| SR61-6 (CB9F) | 8, streaming 5 s each, 2 s apart | 8 of 8, connecting in 9 to 15 ms. 415 payloads, every one decoded, no gap in any stream |
| SR68-10 (D727) | 8, streaming 5 s each, 2 s apart | 8 of 8, connecting in 9 to 42 ms. GSR with no gap; PPG's jitter as over Bluetooth; sensor 8 not decoded |

Both ran before the longer wait for a stream's start.

## The clock set, over Bluetooth

A one-off page over the built package: `VerisenseConnection` reads the clock, sets it with `setTime` to
the computer's, reads it, and reads it again over a new connection. Twelve minutes later the clock was read
over two more connections, and compared with the computer's at the middle of each request.

| Unit | Before | Set | Twelve minutes later |
|---|---|---|---|
| SR61-6 (CB9F) | 113 minutes since 1970: never set since it last started | Taken in 45 ms, and kept through a reconnect | 31 ms behind the computer, both times |
| SR68-10 (D727) | The same | Taken in 15 ms, and kept through a reconnect | 13 and 12 ms behind |

The clock is the only setting written to either unit in this record.

## Pairing a unit with a passkey, from unpaired

The SR68-10 again, on the build as committed. A person removed it from Windows' Bluetooth devices, then
typed its passkey when asked. `examples/verisense-hil.mjs` connected in a Chrome window, with the Bluetooth
traffic traced, and then twice more, headless.

| Connection | Result |
|---|---|
| The first, unpaired | Connected in 30.1 s, the wait for the passkey included. Every query answered, and it streamed 5 s |
| Again, 4 s later | Connected in 0.6 s, no passkey asked for. Every query answered, streamed 3 s |
| Again, 4 s later | Connected in 19.9 s, no passkey asked for: two connections dropped as they opened, and the third and last attempt held. Every query answered, streamed 3 s |

- **One link throughout the pairing.** It came up, was encrypted 28.2 s later, once the passkey was in, and
  ended only when the unit was asked to end it. The first read had gone unanswered after 3 s, the page was
  told once that the computer might be asking to pair, and the link kept asking, within its 45 s.
- **The two drops were not asked for,** and were not traced: the trace ended with the first connection.

## Not run

- **Every other request that writes to a unit,** its configuration among them.
- **Any other browser or operating system.**
