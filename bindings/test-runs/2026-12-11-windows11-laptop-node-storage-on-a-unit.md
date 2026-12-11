# A Verisense NeuroLynQ node's storage on a unit, and the port probe on every kind of port

- **When:** 2026-12-11
- **Commit:** `70b8e7a0`, with no change to the library: this run records what it did on hardware
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (the GNU host) for the Python binding's library; Node 24.16.0 for the TypeScript
  binding, its core built as WebAssembly at the same commit; Python 3.10
- **Hardware:**
  - an SR68 rev 9 Verisense with the version 2 bootloader (Bluetooth DFU only) and a TC58 NAND, moved from stock
    firmware 2.01.002 to ASM_NeuroLynQ 2.01.001 (verisense-firmware's CI build of main, with one SDK change) for
    this run;
  - an SR9 Span (firmware 2.1.0) and an nRF52840 Span (3.0.0);
  - a ShimmerGQ (hardware 57, firmware 1.1.1) in its dock;
  - a stock Verisense.

The node was driven by the TypeScript binding's `NodeSession` over its USB serial port, and the Spans by the
Python binding's `SpanProtocol` over pyserial.

## The node

| Call | Result |
|---|---|
| `start()` | Verisense NeuroLynQ: hardware 68, firmware id 9, 2.01.001; board 68 rev 9; stored radio settings read; about 0.7 s |
| `readBattery`, `readRealTimeClock`, `readRadioSettings`, `readLiveRadioSettings` | answered, each in 1 to 2 ms |
| `writeRadioSettings` (channel 19 and the SR9's group, address 4, window 131) | COMPLETE, stored and applied: the live and stored read-backs both match |
| `setRealTimeClock` | COMPLETE; the clock read 3 ms behind the host's straight after |
| `readStorageInfo` | answered; see the first boot below |
| `formatStorage(QUICK)` on a READY store | COMPLETE in 253 ms: generation 1 to 2 |
| `formatStorage(FULL)` | COMPLETE in 5.9 s, INFO polled until READY: generation 2 to 3 |
| `listStorage` | COMPLETE: READY, no sessions |
| `downloadStorage` | COMPLETE with nothing to download: no files, nothing published |
| `enterBootloader(0)` | COMPLETE. The node rebooted into its version 2 bootloader, which advertised over Bluetooth at the application's address plus one within 1 s, and went back to the application by itself 123.6 s later |

Over the air, the SR9's GET_STATUS to the node was answered at -27 dBm, through `SpanProtocol`.

**The first boot of the node firmware.** The unit had held stock data, so the node's first boot claimed the
NAND, a quick format that takes the stock table's bad blocks. INFO then reported CHECKING, with logging refused
and one NAND error, at every read from 15 to 19 minutes after boot. The library's `formatStorage(QUICK)` was ACKed, then ended UNANSWERED: "the
node was still CHECKING after 120 s". That is what INFO said. The firmware's own code shows why it never moved:
- the claim is tried once, and a NAND error leaves the store in NAND_ERROR;
- INFO reports that state as CHECKING;
- a format of a store in NAND_ERROR is refused without touching the NAND, after its ACK.

After a reboot, the claim ran by itself: READY, generation 1, 4 bad blocks. That is a firmware matter, reported
against the node firmware as DEV-1732; the library reported each state as the node gave it.

**Not run:** a session logged and then listed, read and downloaded. A node logs only off USB, and this unit has no
working cell: with its USB power switched off, the node went silent within 3 s and came back with its clock reset,
and over 25 minutes docked its battery reading swung between about 3.1 and 4.2 V with no trend. ERASE, a READ
window and a file read whole are therefore still tested only against the spec, through the simulated node and its
traces.

## The port probe

`probePort`, from Node over each port. Every byte written and read was recorded:

| Port | Sent | Role |
|---|---|---|
| The node (1915:520F) | READ STATUS `11 00 00`, unanswered; then `$` READ VER | `verisense-neurolynq`, 2.01.001 |
| The nRF52840 Span (1915:5210) | READ STATUS, unanswered; then `$` READ VER | `span`, 3.0.0 |
| The SR9 Span (0403:6010) | `$` READ VER | `span`, 2.1.0 |
| The ShimmerGQ's dock (0403:6010) | `$` READ VER | `gq`, 1.1.1 |
| A stock Verisense (1915:520F) | READ STATUS, answered. **No `$` was sent** | `verisense-native` |

## Tests

No test or trace changed, so the suites were not run again; the last runs are in
[the node storage run](2026-12-10-windows11-laptop-node-storage.md).
