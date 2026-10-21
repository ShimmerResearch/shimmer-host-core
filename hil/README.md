# shimmer-logandstream on real Shimmers (HIL)

Hardware-in-the-loop tests of the library (DEV-1259): its Python binding, on real Shimmer3 and
Shimmer3R units, over BLE (bleak) and Bluetooth Classic (the serial port the operating system makes
for a paired unit). The conformance traces prove that every binding does what the core does, and
the tests against the Java driver's output prove that the core decodes as the driver does; this
proves the whole host on a real link, against real firmware.

```
python -m pytest hil                                      # this checkout's library, every unit and transport
python -m pytest hil --checkout C:\wt\dev1256-logandstream   # another checkout's
python -m pytest hil --unit s3r-86f8 --transport ble -k stream
python -m pytest hil -m soak --sessions 20 --unit s3r-86f8 --transport ble   # the opt-in soak
```

Each run prints PASS, FAIL or NOT_COVERED per item and writes `hil/out/<time>/report.json`, with
a log per run in `logs/`. It exits non-zero if any run failed.

## What it tests

| Item | What it does | Fails when |
|---|---|---|
| `stream.rest` | Connects and streams 20 s at the unit's own configuration, the unit lying still | More than 1 % of samples missing, by gaps in the unit's own timestamps; a timestamp repeats; the rate those timestamps give is more than 1 % off the configured rate (on a Shimmer3R with an odd divider, the effective rate, DEV-1238); over 1 s of silence on the link; accel more than `accel_tolerance_ms2` from 9.81 m/s² |
| `config.sampling_rate` | Sets 51.2, 256 and 512 Hz with `set_sampling_rate` (DEV-1256), streams 5 s at each, then sets the unit's own rate back | A write does not complete; the unit's rate is not the one asked for; a stream fails the loss, rate or silence checks; its own rate or channels do not come back |
| `classic.idle_start` | Over Classic: 40 s connected and idle, then START_STREAMING | It takes over 500 ms. A Bluetooth Classic link left quiet answers its next command only after about 1.8 s (Windows), which the library's status poll prevents |
| `link.data_rate` | The firmware's data-rate test, 5 s | Packets missing or bytes dropped; under 90 % of the unit's baseline, when the rig gives one |
| `stream.in_stream` | Streams 10 s, and halfway through reads the battery and the status (`read_battery`, `read_status`, DEV-1268), whose replies come among the packets | No battery reply, or one outside 3.0-4.5 V; no status reply, or one that does not say streaming; anything discarded while streaming; the stream fails the checks of `stream.rest` |
| `link.radio_switch` | Once per unit with two radios: after its last link over its first radio, how soon it answers over its second, trying every 10 s | It answers over 30 s after that link closed (a Shimmer3R takes 1-2 min, DEV-1276), or not within 3 min |

An item is the worst of its runs, one per unit and transport: fail, then not_covered, then pass, as
in the firmware HIL. **What the bench lacks is reported, not failed:** a transport the rig does not
list for a unit, a call the library under test does not have, or a combination the rig names as a
known issue is `not_covered`, with the reason.

Every test opens its own link and closes it, so a failure leaves the next test a clean start; a
unit gets a few seconds' rest between links.

**Each unit switches radio once.** A unit's items run over the first radio the rig lists for it,
then `link.radio_switch`, then over the second: a Shimmer3R answers on neither radio for a minute or
two after a switch (DEV-1276), so switching at every item made the suite fail at random, and look as
if the unit had hung.

**A unit that stops answering is given time, then caught.** When a link will not open, the suite
tries all the unit's links every 10 s for up to 3 minutes. If one answers, the unit was only silent:
the run is made again, with a note of how long it was silent. If none does, the run before, the last
that reached the unit, fails ("the unit stopped answering after this run; it needs a power cycle"),
and the unit's remaining runs are `not_covered` instead of each timing out.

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
   `accel_tolerance_ms2` and `known_issues`.
4. For Classic, pair each unit in Windows (no PIN on current firmware); the suite finds its port by
   the MAC in the port's hardware ID. BLE needs no pairing.
5. Units lying still for `stream.rest`, and connected to nothing else: a Shimmer holds one link at
   a time, so close Consensys, the Android HIL and the firmware HIL first.

Without a rig file, only the tests that need no hardware run (`test_checks.py`, `test_session.py`);
CI runs those.

## Known issues on the bench

The rig names them per unit, item and transport, so that a known firmware fault is reported as
not covered, with its key, instead of failing the library:

- **DEV-1246**: a Shimmer3 with an RN4678 on LogAndStream v1.1.5 can stop answering every command
  after a BLE configuration write, until it is power-cycled. `config.sampling_rate:ble` on such a
  unit is left out. It may be DEV-1276 seen early, before the unit had time to answer again.
- **DEV-1276**: a Shimmer3R (IF820, LogAndStream v1.01.021) answers on neither radio for a minute or
  two after a switch of radio. `link.radio_switch` measures it and fails until it is fixed; to report
  it as not covered instead, name `link.radio_switch` in the unit's `known_issues`.

## Not yet

A power cut mid-stream through the bench hub (LINK_LOST, then a clean reconnect); a reconnect loop;
a unit left streaming by a host that died; Classic and BLE units at once; the same items through
the Java binding; a release gate with required items and a commit status, as the Android HIL posts;
a nightly run; the HIL coverage page (DEV-1203).
