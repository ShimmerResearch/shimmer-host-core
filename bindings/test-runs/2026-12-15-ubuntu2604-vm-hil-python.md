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
- **Links:** BLE only. Bluetooth Classic was not run: at this tag the suite finds a unit's Classic
  port only by its MAC in a Windows hardware ID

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
  - **Not established:** why Windows is not affected (the same unit passed there on 2026-12-09);
    and whether a smaller MTU (`ExchangeMTU = 23`), at which 21 bytes is all one answer can hold,
    lets the search finish. That was set up and not run. This is one unit and one module firmware.
  - **The unit's state.** Before the `-m quick` run it advertised as `RN4678-3E36`, the module's
    own name. After the attempts above it stopped advertising until it was power cycled. It then
    advertised as `Shimmer3-3E36`, and a connection ended the same way.
- **A Shimmer3R is not affected.** It advertises over BLE on its own name (`Shimmer3R-2F31-BLE`).
  Seven of its items passed with the adapter in dual mode, and `sd.abort` with it LE only.
- **`sd.abort` needs the unit undocked**, as on the other platforms: docked, it was not covered.
- **The VM, not Linux, set the pace.** With 2 virtual CPUs the guest froze while the adapter's
  firmware loaded. With 1 the adapter came up in 2 of 5 attempts, both with it attached to a
  guest that had booted and gone idle. The guest froze when the adapter was attached at boot, on a
  restart of `bluetooth.service`, and once when attached idle. VirtualBox's USB 3 controller
  panicked the guest at boot with nothing attached. Every run above is from the two spells in
  which the adapter was up.

## Not run

- **Bluetooth Classic**, on either unit: the suite cannot find a Classic port on Linux at this tag.
- **The Shimmer3's items**: no link opened.
- **The web binding in Chrome on Linux**: the VM has no desktop.
