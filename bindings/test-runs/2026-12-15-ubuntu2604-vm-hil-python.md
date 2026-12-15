# The Python HIL on Linux at `python-v0.1.0`: an Ubuntu 26.04 VM with a USB Bluetooth adapter

- **When:** 2026-12-15
- **Commit:** `86953532` (the `python-v0.1.0` tag), the checkout of
  [the 2026-12-14 run](2026-12-14-ubuntu2604-vm-python-v0.1.0.md)
- **Where:** the same VirtualBox 7.0 VM on a Windows 11 laptop: Ubuntu Server 26.04.1 LTS, kernel
  7.0.0-48-generic, x86_64, 4 GB, now 1 virtual CPU. A USB Bluetooth 5.0 adapter (Realtek
  RTL8761B, `0bda:8771`) passed through on VirtualBox's USB 1.1 controller
- **Toolchains:** the library 0.1.0 (ABI 39) built from the tag; Python 3.14.4, pytest 9.2.0,
  bleak 3.1.0, dbus-fast 5.2.0; BlueZ 5.85
- **Units:** Shimmer3R-2F31, GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, radio CYW20820
  v01.04.16.16; Shimmer3-3E36, radio RN4678 v1.23, no handshake finished. The two units of
  [the Windows gate run](2026-12-09-windows11-laptop-hil-python-gate.md)
- **Links:** BLE, and later the same day Bluetooth Classic. At this tag the suite finds a unit's
  Classic port only by its MAC in a Windows hardware ID, so the Classic run has one change to the
  runner (below)

## The HIL, over BLE

`python -m pytest hil --rig <rig> --transport ble`, in the order run.

| Run | Shimmer3R-2F31 | Shimmer3-3E36 |
|---|---|---|
| `hil/test_quick_ble.py`, 2F31 alone, docked | `smoke.quick` passed: two 5 s streams, 244 samples each, 0 missing, 51.200 Hz, battery 3.83 V | – |
| `-m quick`, both units, 2F31 docked | 7 passed; `sd.abort` not covered: a docked unit's card is the host's | **failed** `link.data_rate`, and the other 7 not covered: the BLE link did not open in 3 tries, and the unit answered nothing for 180 s |
| `hil/test_quick_ble.py`, 3E36 alone, the adapter set to LE only (below) | – | **failed**: the same |
| `hil/test_sd_abort.py`, 2F31 alone, undocked, the adapter LE only | `sd.abort` passed: an 86,856-byte file, 6 aborts, the closing frame first in 4 and an ACK first in 2 | – |

Shimmer3R-2F31's eight items, from the `-m quick` run and the `sd.abort` run:

| Item | Result |
|---|---|
| `smoke.quick` | passed: two streams of 244 samples, 0 missing, 51.200 Hz, longest silence 42 ms |
| `link.data_rate` | passed: 265,043 bytes in 5,001 ms, 51.76 KiB/s, 53,008 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` | passed: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` | passed: started on READY, first sample 298 ms after, 500 samples, 0 missing. The unit did not answer for 6 s after the `sd.abort` item before it; the suite waited and ran it again |
| `stream.rest` | passed: 1,011 samples, 0 missing, 51.200 Hz, accel 9.80 m/s² |
| `stream.in_stream` | passed: 501 samples, 0 missing; battery 3.84 V, 61 %; status read while streaming |
| `stream.in_stream_overlap` | passed: 3 rounds of battery and status asked together, 1,016 samples, 0 missing |
| `sd.abort` | passed, in its own run once the unit was undocked |

## The HIL, over Bluetooth Classic

Later the same day, both units undocked, the adapter back in BlueZ's dual mode. The library and
the binding are the tag's. The runner has one change, in `hil/conftest.py` alone: a unit's
`classic_port` in the rig names its serial port, the change of
[#254](https://github.com/ShimmerResearch/shimmer-host-core/pull/254), made by hand on the tag's
file. The report gives the commit as `86953532+dirty` for that reason.

Each unit was paired with `bluetoothctl` and its serial port bound with `rfcomm bind`, to the
channel `sdptool browse` gave: channel 6 on the Shimmer3 (`SerialPort`), channel 2 on the
Shimmer3R (`SPP SERVER`).

`python -m pytest hil --rig <rig> --transport classic -m quick`: 15 passed in 531 s, and `sd.abort`
on the Shimmer3 not covered.

| Item | Shimmer3R-2F31 | Shimmer3-3E36 |
|---|---|---|
| `classic.idle_start` | passed: a start after 40 s idle took 28 ms | passed: 102 ms |
| `link.data_rate` | passed: 824,941 bytes in 5,001 ms, 161.09 KiB/s, 164,988 packets, 0 missing | passed: 196,556 bytes in 5,006 ms, 38.34 KiB/s, 39,311 packets, 0 missing |
| `link.reconnect_loop` | passed: 5 cycles | passed: 5 cycles |
| `link.start_on_connected` | passed: first sample 303 ms after READY, 505 samples, 0 missing | passed: 151 ms, 1,025 samples, 0 missing |
| `stream.rest` | passed: 1,017 samples, 0 missing, 51.200 Hz | passed: 2,048 samples, 0 missing, 102.400 Hz |
| `stream.in_stream` | passed: 508 samples, 0 missing; battery 3.75 V, 38 % | passed: 1,031 samples, 0 missing; battery 4.06 V, 91 % |
| `stream.in_stream_overlap` | passed: 3 rounds, 1,022 samples, 0 missing | passed: 3 rounds, 2,058 samples, 0 missing |
| `sd.abort` | passed: an 86,856-byte file, 5 aborts, the closing frame first in 3 and an ACK first in 2; 1 download finished before its abort could be sent | not covered: a Shimmer3 has no SD file transfer |

Eight of eight items passed, the count of
[the Windows gate run](2026-12-09-windows11-laptop-hil-python-gate.md) over Classic.

## The wheel

A `manylinux_2_28_x86_64` wheel built at the tag in the `quay.io/pypa/manylinux_2_28_x86_64`
container (`cargo build --release`, `pip wheel`, `auditwheel repair`), then installed alone in a
fresh venv outside the checkout. This was on 2 virtual CPUs, before the adapter.

| Run | Result |
|---|---|
| `python -m shimmer_host_core` | loaded the wheel's own library: 0.1.0, ABI 39; a protocol connects |
| The binding's tests against the installed wheel | **failed** 1: 678 passed, 7 skipped |
| The failing test alone, 3 times | passed, 3 of 3 |

The failing test, `test_session.py::test_the_data_rate_test_returns_its_figures_and_message`,
counted 32 packets where the trace holds 60. It replays a trace against the wall clock, as the
two tests that failed on 4 virtual CPUs on 2026-12-14 do.

## Findings

- **A Shimmer3 (RN4678) could not be reached over BLE from Linux.** Two causes, seen by hand with
  bleak and `btmon` after the HIL runs. Neither is in the HIL's own output, which says only that
  the link did not open.
  - **BlueZ connected over Bluetooth Classic.** The RN4678 advertises over BLE and answers
    Classic inquiry on one public address. With the adapter in BlueZ's default dual mode,
    connecting failed with `org.bluez.Error.BREDR.ProfileUnavailable`. `ControllerMode = le` in
    `/etc/bluetooth/main.conf` made the connection a BLE one, in 2.8 to 3.9 s.
  - **BlueZ never finished finding the unit's services.** Over that BLE connection the MTU was
    agreed (517 asked, 160 answered) and three primary services were found: `0x1800` at handles
    `0x0001`-`0x0007`, `0x180a` at `0x0010`-`0x0020`, and the transparent UART,
    `49535343-fe7d-4ae5-8fa9-9fafd205e455`, at `0x0030`-`0x0040`. BlueZ then asked for every
    characteristic in `0x0001`-`0x0040` in one request. The answer, 141 bytes, gave its entries'
    length as 21, the length of an entry with a 128-bit UUID. Its first three entries each held
    three 7-byte entries with 16-bit UUIDs (`2a00`, `2a01`, `2a04`, …); the fourth held two more,
    and the transparent UART's 128-bit entries began part-way through it. One answer may hold
    entries of one length only. BlueZ sent nothing more, the device's `ServicesResolved` stayed false, bleak returned a
    connected client with no services, and the binding found no serial service to open.
  - **The cause is the width of the search, at an MTU above 23.** Found later the same day with
    `gatttool`, which does its own search and leaves BlueZ's daemon out
    ([below](#the-shimmer3s-characteristic-search-by-hand)). A host that searches one service
    at a time never sends such a request. That would explain why the same unit passed on Windows
    on 2026-12-09, but Windows' search was not captured. This is one unit and one module firmware.
  - **The unit's state.** Before the `-m quick` run it advertised as `RN4678-3E36`, the module's
    own name. After the attempts above it stopped advertising until it was power cycled. It then
    advertised as `Shimmer3-3E36`, and a connection ended the same way.
- **A Shimmer3 works from Linux over Bluetooth Classic**, as the table above shows. Only its BLE
  side is out of reach.
- **A Shimmer3R pairs over BLE unless told otherwise.** It answers on one address for BLE and
  Classic. `bluetoothctl`'s `pair` after an ordinary scan bonded it over BLE, and the unit then did
  not answer Classic (`sdptool`: host is down). Removing it, scanning with `transport bredr` and
  pairing again gave a Classic bond with the serial port service.
- **A Shimmer3R is not affected.** It advertises over BLE on its own name (`Shimmer3R-2F31-BLE`).
  Seven of its items passed with the adapter in dual mode, and `sd.abort` with it LE only.
- **`sd.abort` needs the unit undocked**, as on the other platforms: docked, it was not covered.
- **The VM, not Linux, set the pace.** With 2 virtual CPUs the guest froze while the adapter's
  firmware loaded. With 1 the adapter came up in 2 of 5 attempts, both with it attached to a
  guest that had booted and gone idle. The guest froze when the adapter was attached at boot, on a
  restart of `bluetooth.service`, and once when attached idle. VirtualBox's USB 3 controller
  panicked the guest at boot with nothing attached. The HIL runs above are from the two spells in
  which the adapter was up.
- **`ExchangeMTU = 23` and the guest's freezes went together.** Later the same day, with that
  line in `/etc/bluetooth/main.conf`, the guest froze as BlueZ's daemon started on the adapter:
  5 of 5, on attaching the adapter or on a restart of `bluetooth.service`. With the line
  commented out again the adapter came up 2 of 2. The cause was not looked for, and it is not
  known whether a Linux machine that is not a VM does the same. So the binding was never run
  against the Shimmer3 at MTU 23.

## The Shimmer3's characteristic search, by hand

`gatttool` (BlueZ 5.85) against Shimmer3-3E36, the adapter LE only, `btmon` capturing. It asks for
characteristics with the same request BlueZ's daemon uses, over a handle range it is given.

| MTU | Range asked for | The unit's answers |
|---|---|---|
| 23 (no exchange) | `0x0001`-`0xffff` | **well formed:** four answers of 7-byte entries (3, 3, 3 and 2: the eleven characteristics of `0x1800` and `0x180a`), then six answers of one 21-byte entry each (the transparent UART's six). All 17 listed |
| 160 | `0x0030`-`0x0040`, the transparent UART alone | **well formed:** one answer, 127 bytes, six 21-byte entries |
| 160 | `0x0001`-`0x0020`, the two 16-bit services | **well formed:** one answer, 78 bytes, eleven 7-byte entries |
| 160 | `0x0001`-`0x0040`, all three | **malformed:** one answer, 141 bytes, its entry length given as 21, holding the eleven 7-byte entries and then three 21-byte ones. `gatttool` reports an I/O error |

So the module answers correctly at an MTU of 23, and at 160 when one request covers entries of one
size. At 160 it joins the 7-byte and the 21-byte entries in one answer, which the length byte
cannot describe. BlueZ's daemon agrees a large MTU and asks across every service at once, so it
always gets the last row.

**What follows for a Linux host:**

- The library and the binding have nothing to change: the search is BlueZ's, before the binding
  sees the link.
- `ExchangeMTU = 23` in `/etc/bluetooth/main.conf` should make the daemon's search the first row.
  It is a setting for the whole machine, it was not run through the binding here (above), and
  the throughput at that MTU was not measured.
- `ControllerMode = le` is needed as well, for the first cause.

## Not run

- **Bluetooth Classic with the tag's runner unchanged**: it cannot find a Classic port on Linux.
- **The Shimmer3's items**: no link opened. Not run at an MTU of 23 either: the guest froze with
  that setting.
- **The web binding in Chrome on Linux**: the VM has no desktop.
