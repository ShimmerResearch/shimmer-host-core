# A Verisense NeuroLynQ node's storage on two units, two sessions logged and downloaded, and the port probe on every kind of port

- **When:** 2026-12-11
- **Commit:** `70b8e7a0`, with no change to the library: this run records what it did on hardware
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (the GNU host) for the Python binding's library; Node 24.16.0 for the TypeScript
  binding, its core built as WebAssembly at the same commit; Python 3.10
- **Hardware:**
  - an SR68 rev 9 Verisense with the version 2 bootloader (Bluetooth DFU only) and a TC58 NAND, moved from stock
    firmware 2.01.002 to ASM_NeuroLynQ 2.01.001 (verisense-firmware's CI build of main, with one SDK change) for
    this run. It turned out to have no working cell;
  - a second SR68 rev 9, with the version 3 bootloader (USB DFU) and a cell, moved from stock firmware 2.01.006 to the
    same node firmware by USB DFU (22 s). Its store had been a node's before (generation 11);
  - an SR9 Span (firmware 2.1.0) and an nRF52840 Span (3.0.0);
  - a ShimmerGQ (hardware 57, firmware 1.1.1) in its dock;
  - a stock Verisense.

The node was driven by the TypeScript binding's `NodeSession` over its USB serial port, and the Spans by the
Python binding's `SpanProtocol` over pyserial.

## The first node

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

This unit could not log: a node logs only off USB, and it has no working cell. With its USB power switched off it
went silent within 3 s and came back with its clock reset, and over 25 minutes docked its battery reading swung
between about 3.1 and 4.2 V with no trend.

## The second node: a session logged, downloaded and erased

**Its first boot did the same** (DEV-1732): CHECKING with one NAND error from 12 s to 4 minutes after boot. A
`formatStorage(QUICK)` was ACKed and ended UNANSWERED after 120 s, still CHECKING. `enterBootloader(0)` put it in
its version 3 bootloader, which enumerated over USB within 3 s and went back to the application by itself about
120 s later. The claim then ran: READY, generation 12, 8 bad blocks, no NAND errors.

Then, with the node docked:

| Call | Result |
|---|---|
| `writeRadioSettings` (channel 19 and the SR9's group, address 4, window 131) | COMPLETE, stored and applied |
| `setRealTimeClock` | COMPLETE |

Then over the air, through the SR9 and `SpanProtocol`, with the node's USB power switched off:

| Call | Result |
|---|---|
| `request_status` | answered at -36 dBm: undocked, on its cell (charger 3) |
| `start_recording(node, 7)` | COMPLETE: recording (status 2, then 10) |
| `request_status`, every 10 s for 60 s | answered each time, still recording; battery ADC 2513 on load |
| `stop_recording` | COMPLETE; the status after it was 0 |

USB power back on, then `NodeSession` again:

| Call | Result |
|---|---|
| `listStorage` | COMPLETE: READY, one session of one file, 130,288 B. Its handle is 5, its session number 7 |
| `downloadStorage` | COMPLETE in under 2 s, about 190 kB/s: the file read whole in one READ window, 14,190 records checked, published |
| `downloadStorage`, then `eraseStorage(ONE)` for each session listed | the same file again, byte for byte; ERASE of handle 5 COMPLETE |
| `listStorage` | COMPLETE: READY, no sessions, 0 KiB used |

The file's header carries session 7 at bytes 249-250, as STARTSTOP sent it, and the configuration time that ends
its trial folder's name. That folder, `<trialName>_<configTime>`, came from a trial configured on the unit long
before this run, which is what the storage spec says a node names it from.

**A second session, larger than one READ window,** the same way. With the node's USB power off, the SR9 started
session 8 and stopped it 355 s later. In between:

| Call | Result |
|---|---|
| `request_data`, twice, 20 s and 25 s in | answered with RSP_DATA each time: GSR range 3, ADC 683, no heart rate |
| `request_status`, every 30 s | answered each time, recording (status 10, or 26 just after the GET_DATA); battery ADC 2669 before, 2563 at the end |

Then, back on USB:

| Call | Result |
|---|---|
| `listStorage` | one session (handle 6) of one file, 822,784 B |
| `downloadStorage` | COMPLETE in about 4 s at about 200 kB/s: two READ windows, the second starting at 512 KiB; 89,760 records checked |
| `downloadStorage`, then `eraseStorage(ONE)` | the same file byte for byte; ERASE COMPLETE; the store then listed empty |

The file's header carries session 8.

**The status's last four bytes are the used space.** RSP_STATUS's last field climbed while session 8 recorded: 255,
510, 765 and 1020 at the stop, the KiB the store held, counted in whole erase blocks (INFO said 1020 KiB used). The
GQ's firmware names the field free space but fills it with its card's total sectors less the free ones, in KiB
(`GetFreeKB`, SR56_GQ_802154 main.c:1188-1238), which the Java host stores as the used space. So the library now
calls it the used space (`NodeStatus.used_kib` and its counterparts in each binding), where it had kept the
firmware's name, `free_kb`.

**Still tested only against the spec:** a READ resumed after a lost frame (none was lost), and a file split at the
hour.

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
