# Shimmer3 and Shimmer3R: USB and the docks

Over a wire, a Shimmer speaks a different protocol from its Bluetooth one: a Shimmer3R over its USB-C
port, a Shimmer3 over its dock's UART. The library speaks it through `DockProtocol`. A multi-slot
base (Base6, Base15) adds a third protocol, on the base's own command port, through
`SmartDockProtocol`. That protocol routes a slot's Shimmer to the base's Shimmer UART, where a
`DockProtocol` then speaks to it.

The dock protocol is the firmware's: log-and-stream-common's
[dock protocol](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_DOCK_PROTOCOL.md).
The links themselves are in [bindings/HOST.md](../bindings/HOST.md), including the serial settings
and how a host tells a base's ports apart. The code is `src/logandstream/dock.rs` and `src/smartdock/mod.rs`.

## The dock protocol

Over the dock protocol a host identifies a docked device, reads its battery and clock, reads and
writes its configuration and expansion board memory, runs the factory test, and can reboot a
Shimmer3R into its bootloader. It also reads the calibration a Bluetooth write left in RAM. The Java driver speaks it too, in
`com.shimmerresearch.comms.wiredProtocol`, which Consensys uses.

Each frame is `$`, a command, a length, a component and a property, a payload and a CRC-16. Requests
go one at a time. Each is answered with a reply or an ACK, or refused with BAD_CMD, BAD_ARG or
BAD_CRC.

`DockProtocol` is a second protocol object beside `LogAndStreamProtocol`, built the same way:
`connect`, `receive`, `tick` and a `Time` in, writes and events out. `connect` identifies the device
as the Java dock does: the MAC (sent twice if need be), the versions, the expansion board, then the
configuration bytes. They go into the same device model, so `Configuration::of` edits the
configuration as it edits a Bluetooth device's.

The dock reaches the same configuration bytes, the same expansion board memory and the same clock as
Bluetooth does. So the configuration editor, the device model, the name record and the clock work
over the cable with no new device logic. The dock has no streaming and no LED, and no Bluetooth
calibration dump: what it reads instead is the calibration image in RAM (below). Its test command
runs the factory test, with the same report.

### The requests

Each request ends with one result: complete, refused with the device's error, unanswered after
500 ms, its reply damaged or malformed, or unfinished. Calls wait their turn.

- **`read_battery`**, **`read_real_time_clock`** and **`set_real_time_clock`**.
- **`read_clock_set_time`** reads when the clock was last set (READ RTC_CFG_TIME), and
  `clock_set_time` then gives it.
- **`read_configuration`** and **`write_configuration`**. From C ABI 31, a write first sets the
  clock to the wall clock, as Consensys's BasicDock.CallableWriteConfig sets it, and sends no chunk
  if that fails; `set_clock_with_configuration` turns this off. The write then sends the changed
  chunks, and reads the configuration back.
- **`read_expansion_board_memory`** and **`write_expansion_board_memory`**, in chunks of 128 bytes.
  The name record is there.
- **`write_expansion_board_id`** writes the expansion board's identity page (WRITE CARD_ID, up to 16
  bytes), then reads it back and takes the board into the model. A read-back that is not the bytes
  written ends it MALFORMED_REPLY, its text saying what was written and what read back.
- **`read_bluetooth_module_version`**.
- **`enter_bootloader`** reboots a Shimmer3R into its bootloader in a number of seconds, or cancels
  that (WRITE ENTER_BOOTLOADER). Only a Shimmer3R from LogAndStream v1.00.027 has it. On others it
  is not sent, and ends BAD_CMD, which they would answer.
- **`read_calibration_flags`**, **`read_calibration_dump`** and **`clear_calibration_flag`**: the
  calibration image in RAM (below).

`read_clock_set_time`, `write_expansion_board_id` and `enter_bootloader` frame their requests as the
Java driver's `readRealWorldClockConfigTime`, `writeDaughterCardId` and `writeJumpToBootloaderMode`
do.

`start_factory_test` starts the factory test, whose report is read as over Bluetooth. A factory test
holds the other calls until its report ends.

Where the Java driver and the firmware differ, the library follows the firmware:

- An empty Bluetooth module version is an empty text. The driver throws.
- A memory reply of another length than asked is refused. The driver takes it.
- Each factory test suite has its own time. The driver gives every suite 60 s.

### The docked calibration

While a unit is docked, in a dock or a base's slot, its SD card is the host's, so the firmware
cannot write its calibration file then. A calibration written over Bluetooth while docked goes into
RAM, the configuration bytes and InfoMem at once, and the firmware sets a flag. At undock, a set
flag writes the image in RAM over the card's calibration file (`/Calibration/calib_<XXXX>`, the
MAC's last four hex digits); a clear one loads the file into RAM. So a host holding the card reads a
file that undocking may be about to overwrite. log-and-stream-common's `UART_PROP_CALIB_DUMP`
(component 0x01, property 0x0D; [dock
protocol](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_DOCK_PROTOCOL.md)
§4.5) lets the host see and settle that. Three requests use it:

- **`read_calibration_flags`** reads its flags and change count (READ with a length of 0): a
  `CalibrationDump` event with no bytes, then the result, whose text says what the flag means.
  Bit 0 of the flags, `CALIBRATION_RAM_NEWER`, is the flag. The count is the number of changes to
  the image since boot, 8 bits and wrapping.
- **`read_calibration_dump`** reads the image in pages of 128 from offset 0, for as long as its own
  two length bytes say: its length plus two, at most 1024. One `CalibrationDump` event follows, with
  the flags, the count and the image, a calibration dump as the card's file holds one. Each page
  carries the count. A count that moves between pages means a Bluetooth write landed between them,
  so the image is read again from offset 0, with a DISCARDED event saying so. After three reads
  that each changed, it ends `ChangedDuringRead`, as the firmware's own test helper does. A length
  past the unit's 1024 bytes ends it MALFORMED_REPLY.
- **`clear_calibration_flag`** (WRITE 0) clears the flag, so that at undock the unit loads the card's
  file. A host clears it only once it has written the file it wants the unit to take.

**Not on USB-C.** A Shimmer3R on a USB-C cable, in no dock or base, does not count itself docked,
though the host has its card. A calibration written over Bluetooth then goes straight to the card's
file, through the unit's own mount of the card, and the flag stays clear. The change count still
moves. So a clear flag there does not mean that the file the host reads is up to date. In the
firmware's bench run on 21 December 2026, Windows went on showing the old file until the card was
mounted again. The firmware's ticket for this is DEV-1829.

The whole docked flow, what to do with the image and the order of the writes, is in
[bindings/HOST.md](../bindings/HOST.md#the-calibration-a-docked-unit-holds-in-ram), with what a host
does on USB-C.

Firmware without the property answers each of the three BAD_CMD. That is how a host tells firmware
that cannot say whether undocking will overwrite the file, so the result is BAD_COMMAND with "not
supported" in its text, and the dock stays READY. It is not an error.

The Java driver has no request for this property.

*Added in C ABI 48 (DEV-1827), in every binding. Tests: `tests/logandstream/dock.rs` holds the
requests and replies to the frames the firmware's dock protocol documents. It runs the reads against
a device scripted after the firmware's handler: a Shimmer3R's and a Shimmer3's recorded calibration
read whole, a Bluetooth write between two pages, and one between the pages of every read. A write
that leaves the flag clear, as on USB-C, is there too, with a length past 1024 and firmware without
the property. Four dock traces (`dock_calibration_dump_*`) carry it to every binding. The firmware's
side, DEV-1826, merged into log-and-stream-common on 22 December 2026 and is in no release yet. Run on
a Shimmer3 and a Shimmer3R in a Base6 on 22 December 2026, on test builds with it, through two
undocks: one with the flag set and one with it cleared
([run](../bindings/test-runs/2026-12-22-windows11-laptop-docked-calibration-dump-on-units.md)).*

### The dock protocol in the C ABI

Through C ABI 17 the dock protocol is a handle of its own (`shimmer_host_core_dock_*`), fed and
drained as a protocol is. Every binding wraps it as `DockProtocol`, beside its
`LogAndStreamProtocol`.

- **Events**: the protocol's kinds where they are the same thing (the battery, the clock, the
  factory test's result), and three of its own. They are the expansion board memory a read gave,
  the calibration flags and image in RAM (C ABI 48), and each request's DOCK_RESULT, by
  `DockRequest`'s and `DockOutcome`'s fixed codes.
- **The configuration** it read is edited with the configuration handle (`config_new_from_dock`).
- **The names** are read and written through the memory calls and the library's name record
  (`dock_read_names`, `dock_build_names`). `dock_names_platform` gives the platform that wrote the
  record read (C ABI 47).
- **From C ABI 21**, in every binding: `read_clock_set_time`, `write_expansion_board_id` and
  `enter_bootloader` (`SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CLOCK_SET_TIME` to `_ENTER_BOOTLOADER`, 8 to 10).
- **From C ABI 36**: the docked device's calibrations, their warnings and the bytes its firmware
  rewrites, as a connection gives them (`dock_calibration_*`, `dock_config_rewritten_range_*`), from
  the configuration it read.
- **From C ABI 48**, in every binding: `read_calibration_flags`, `read_calibration_dump` and
  `clear_calibration_flag` (`SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_FLAGS` to
  `_CLEAR_CALIBRATION_FLAG`, 11 to 13), the CALIBRATION_DUMP event (61) and the outcome
  `SHIMMER_LOGANDSTREAM_DOCK_CHANGED_DURING_READ` (8).

`bindings/HOST.md` gives the USB link it runs over: 115200 8N1, no flow control, as Consensys opens a
dock's port. The TypeScript, Python and Java Capture apps connect over USB, greying out what the
dock cannot do.

*Added in C ABI 17 (DEV-1134), in every binding. Tests: `tests/logandstream/dock.rs` holds every
frame to the bytes the Java driver writes and every reply to how it reads it, the C ABI 21 requests
included. It runs them against a device scripted after the firmware's handlers
(`Comms/shimmer_dock_usart.c`), with the recorded units' identity and configuration. 35 dock traces
carry it to every binding. Run on units through the TypeScript binding over USB, a Shimmer3R and a
Shimmer3 docked and a Shimmer3R over its USB-C port ([bindings/TESTED.md](../bindings/TESTED.md) has
the runs).*

## Multi-slot docks

`SmartDockProtocol`, a third protocol object built as the dock's is, drives the Base6 and the Base15
as Consensys drives them (`SmartDockUart`, `SmartDockUartListener`, `SmartDock` and `AbstractDock`,
in `com.shimmerresearch.managers.dockManager`). It reads the base's version and which slots hold a
Shimmer, and routes one slot to the Shimmer's UART, with or without its SD card. The bases' own
firmware is `smartdock-firmware` (`CBase6/main.c`, `CBase15/main.c`).

### Two ports, two protocols

A base is an FTDI FT4232 with four serial ports: the base's bootloader, the base's command port, a
Shimmer's bootloader and the Shimmer's UART. `SmartDockProtocol` drives the command port. The
Shimmer in the routed slot is on the Shimmer's UART, where a `DockProtocol` speaks to it as to a
single dock's Shimmer. The two never share a port, so neither object drives the other, and `dock.rs`
is unchanged. [bindings/HOST.md](../bindings/HOST.md) says how a host tells the ports apart.

### The base's commands

The commands are ASCII, each ending `$`. The base answers each with one line ending CR LF, or `E`
when it refuses:

| Command | What it does | The answer |
|---|---|---|
| `SDV$` | Reads the base's version | `V,<hardware>,<identifier>,<major>,<minor>,<internal>`, hardware 1 for a Base15 and 2 for a Base6 |
| `SDQ$` | Reads which slots hold a Shimmer | `Q,` and a `0` or `1` per slot |
| `SDP$` | Reads which slot is routed | `P,NN` without its SD card, `C,NN` with it, `C` for none |
| `SDP,NN$`, `SDC,NN$` | Routes slot NN, without or with its SD card | The slot routed |
| `SDD$` | Routes no slot | `D` |

`connect` reads the version and the slots. Then one command goes at a time, each ending with one
result. A refused or unanswered command keeps the link, but a call out of turn, or a slot the base
does not have, fails the protocol. A command waits 1 s for its answer, and a slot change 10 s.

A prototype Base15 (firmware identifier 1, v0.0.0 to v0.0.5) numbers its slots otherwise on the
wire. The library maps them as the Java code does.

### Sending a command again

A base can lose a command, so the library sends one that fails again: 2 s after each failed try, up
to 15 tries in all (`RETRY_INTERVAL_MS`, `TRIES`; DEV-1548). A try fails on an `E`, on no answer in
time, or, for a slot change, on an answer naming another slot. That answer may be a late one to an
earlier command, so it is not taken. The call still ends with one result: complete, or the last
try's failure.

- **How a base loses a command.** Its firmware's UART interrupt keeps only the last byte received,
  and its main loop decodes one byte per pass. So a byte that comes while the main loop is busy is
  lost. A command short a byte is answered `E` at its `$`, and one that loses its `$` is not
  answered at all. Why the main loop was busy on the bench is not known.
- **How it was found.** On 24 Nov 2026 the bench Base6 began refusing most slot changes with an
  instant `E`, leaving others unanswered and now and then refusing its queries. A power cycle did
  not clear it. Sent again every 2 s, each command got through within 6 tries. The HIL harness
  later saw a select refused 8 times in a row, so the limit went from 8 tries to 15.
- **Why the library does it.** Only `SmartDockProtocol` sees each line and knows what was asked, so
  the retry lives there rather than in each host, and every binding has it.
- **What it costs** is time when the base will not answer. A query refused on every try ends after
  28 s, and one unanswered after 43 s; a slot change unanswered ends after 178 s. A host that
  bounds its own wait for a result must allow for that.
- **Consensys** sends each command once (`SmartDockUart.waitForSmartDockResponse` throws on the
  first `E` or timeout), so on such a base it fails the same calls.

`src/smartdock/mod.rs`'s module comment traces each of these to the base's firmware.

### Handing a slot over

A select ends once the base has confirmed the slot and the slot has settled: 1.5 s without its SD
card, and 6 s with it. The Java dock waits 5 s on Windows and 6 s elsewhere, and the library takes
the longer. From then until the next slot change is sent, the Shimmer's UART is that slot's. The
host connects a new `DockProtocol` on it, and ends it (`link_lost`) before it sends the next slot
change. Neither object sees the other's port, so keeping a slot's dock requests between one select
and the next is the host's job.

### Multi-slot docks in the C ABI

Through C ABI 18 it is a handle of its own (`shimmer_host_core_smart_dock_*`), fed and drained as the
dock's is. Every binding wraps it as `SmartDockProtocol`, beside its `DockProtocol`.

- **Events**: the protocol's kinds where they are the same thing, and four of its own: OCCUPANCY
  (the slots that hold a Shimmer), ACTIVE_SLOT (the slot routed), SMARTDOCK_RESTARTED, and each
  request's SMARTDOCK_RESULT, by `SmartDockRequest`'s and `SmartDockOutcome`'s fixed codes.
- **Queries**: `smartdock_base` and `smartdock_slot_count` give its version and slots.

`bindings/HOST.md` gives the base's link: two of its four ports, and how a host tells them apart. The
TypeScript Capture app has a base view: Connect base, the slots, a slot selected with or without its
SD card and its Shimmer then a docked device, and every slot released.

*Added in C ABI 18 (DEV-1134), in every binding. Tests: `tests/smartdock/main.rs` holds every
command to the Java code's bytes and reads every answer as its listener does. It runs a scripted
Base6 with Shimmers in its slots, each slot's Shimmer read and written over its UART once routed. 22
smart dock traces carry it to every binding, one of them both ports: a slot selected, then its
Shimmer connected over the dock protocol. The library has run on a Base6 and a Base15 through
`hil/base_hil.py`, on 2026-11-24 and 25
(`bindings/test-runs/2026-11-25-windows11-laptop-hil-base6-15-tries.md`,
`bindings/test-runs/2026-11-25-windows11-laptop-hil-base15-15-tries.md`). The TypeScript app's base
view has not yet.*

## Not yet supported

- **What a base does besides routing a slot:** its LEDs, its bootloader masks, the Shimmers' reset
  and GPIO lines, its soft reset, and its firmware update.
- **The base's notifications** (`SDN`). The slots it would then send unasked are already reported.
- **A settling time the host chooses.**
- **A base view in every Capture app.** The Java app has none yet
  ([bindings/CAPTURE.md](../bindings/CAPTURE.md#a-multi-slot-base) has the apps).
