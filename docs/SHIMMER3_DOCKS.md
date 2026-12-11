# Shimmer3 and Shimmer3R: USB and the docks

Over a wire, a Shimmer speaks a different protocol from its Bluetooth one: a Shimmer3R over its USB-C
port, a Shimmer3 over its dock's UART. The library speaks it through `DockProtocol`. A multi-slot
base (Base6, Base15) adds a third protocol, on the base's own command port, through
`SmartDockProtocol`. That protocol routes a slot's Shimmer to the base's Shimmer UART, where a
`DockProtocol` then speaks to it.

The dock protocol is the firmware's: log-and-stream-common's
[dock protocol](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_DOCK_PROTOCOL.md).
The links themselves are in [bindings/HOST.md](../bindings/HOST.md), including the serial settings
and how a host tells a base's ports apart. The design these were built to is in
[SD_NAMES_AND_DOCK.md](SD_NAMES_AND_DOCK.md). The code is `src/dock.rs` and `src/smart_dock.rs`.

## The dock protocol

Over the dock protocol a host identifies a docked device, reads its battery and clock, reads and
writes its configuration and expansion board memory, runs the factory test, and can reboot a
Shimmer3R into its bootloader. The Java driver speaks it too, in
`com.shimmerresearch.comms.wiredProtocol`, which Consensys uses.

Each frame is `$`, a command, a length, a component and a property, a payload and a CRC-16. Requests
go one at a time. Each is answered with a reply or an ACK, or refused with BAD_CMD, BAD_ARG or
BAD_CRC.

`DockProtocol` is a second protocol object beside `LogAndStreamProtocol`, built the same way:
`connect`, `receive`, `tick` and a `Time` in, writes and events out. `connect` identifies the device
as the Java dock does: the MAC (sent twice if need be), the versions, the expansion board, then the
configuration bytes. They go into the same device model, so `Configuration::of` edits the
configuration as it edits a Bluetooth device's.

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

`read_clock_set_time`, `write_expansion_board_id` and `enter_bootloader` frame their requests as the
Java driver's `readRealWorldClockConfigTime`, `writeDaughterCardId` and `writeJumpToBootloaderMode`
do.

`start_factory_test` starts the factory test, whose report is read as over Bluetooth. A factory test
holds the other calls until its report ends.

Where the Java driver and the firmware differ, the library follows the firmware:

- An empty Bluetooth module version is an empty text. The driver throws.
- A memory reply of another length than asked is refused. The driver takes it.
- Each factory test suite has its own time. The driver gives every suite 60 s.

### The dock protocol in the C ABI

Through C ABI 17 the dock protocol is a handle of its own (`shimmer_host_core_dock_*`), fed and
drained as a protocol is. Every binding wraps it as `DockProtocol`, beside its
`LogAndStreamProtocol`.

- **Events**: the protocol's kinds where they are the same thing (the battery, the clock, the
  factory test's result), and two of its own: the expansion board memory a read gave, and each
  request's DOCK_RESULT, by `DockRequest`'s and `DockOutcome`'s fixed codes.
- **The configuration** it read is edited with the configuration handle (`config_new_from_dock`).
- **The names** are read and written through the memory calls and the library's name record
  (`dock_read_names`, `dock_build_names`).
- **From C ABI 21**, in every binding: `read_clock_set_time`, `write_expansion_board_id` and
  `enter_bootloader` (`SHIMMER_DOCK_REQUEST_READ_CLOCK_SET_TIME` to `_ENTER_BOOTLOADER`, 8 to 10).
- **From C ABI 36**: the docked device's calibrations, their warnings and the bytes its firmware
  rewrites, as a connection gives them (`dock_calibration_*`, `dock_config_rewritten_range_*`), from
  the configuration it read.

`bindings/HOST.md` gives the USB link it runs over: 115200 8N1, no flow control, as Consensys opens a
dock's port. The TypeScript, Python and Java Capture apps connect over USB, greying out what the
dock cannot do.

*Added in C ABI 17 (DEV-1134), in every binding. Tests: `tests/dock.rs` holds every frame to the
bytes the Java driver writes and every reply to how it reads it, the C ABI 21 requests included.
It runs them against a device scripted after the firmware's handlers (`Comms/shimmer_dock_usart.c`),
with the recorded units' identity and configuration. 31 dock traces carry it to every binding. Run on units through the TypeScript binding over USB, a
Shimmer3R and a Shimmer3 docked and a Shimmer3R over its USB-C port
([bindings/TESTED.md](../bindings/TESTED.md) has the runs).*

## Multi-slot docks

`SmartDockProtocol`, a third protocol object built as the dock's is, drives the Base6 and the Base15
as Consensys drives them (`SmartDockUart`, `SmartDockUartListener`, `SmartDock`). It reads the base's
version and which slots hold a Shimmer, and routes one slot to the Shimmer's UART, with or without
its SD card. A select ends once the slot has settled: 1.5 s, or 6 s with the SD card.

Its commands are ASCII, each ending `$`, and the base answers each with one line, or `E` when it
refuses:

| Command | What it does |
|---|---|
| `SDV$` | Reads the base's version |
| `SDQ$` | Reads which slots hold a Shimmer |
| `SDP$` | Reads which slot is routed |
| `SDP,NN$`, `SDC,NN$` | Routes slot NN, without or with its SD card |
| `SDD$` | Routes no slot |

The Shimmer's UART is a port of its own, so a new `DockProtocol` there speaks to the routed slot's
Shimmer, and `dock.rs` is unchanged (`docs/SD_NAMES_AND_DOCK.md`, "Multi-slot docks").

### Multi-slot docks in the C ABI

Through C ABI 18 it is a handle of its own (`shimmer_host_core_smart_dock_*`), fed and drained as the
dock's is. Every binding wraps it as `SmartDockProtocol`, beside its `DockProtocol`.

- **Events**: the protocol's kinds where they are the same thing, and four of its own: the slots that
  hold a Shimmer, the slot routed, the base's restart, and each request's BASE_RESULT, by
  `BaseRequest`'s and `BaseOutcome`'s fixed codes.
- **Queries**: `smart_dock_base` and `smart_dock_slot_count` give its version and slots.

`bindings/HOST.md` gives the base's link: two of its four ports, and how a host tells them apart. The
TypeScript Capture app has a base view: Connect base, the slots, a slot selected with or without its
SD card and its Shimmer then a docked device, and every slot released.

*Added in C ABI 18 (DEV-1134), in every binding. Tests: `tests/smart_dock.rs` holds every command to
the Java code's bytes and reads every answer as its listener does. It runs a scripted Base6 with
Shimmers in its slots, each slot's Shimmer read and written over its UART once routed. 22 smart dock
traces carry it to every binding, one of them both ports: a slot selected, then its Shimmer
connected over the dock protocol. The library has run on a Base6 and a Base15 through
`hil/base_hil.py`, on 2026-11-24 and 25
(`bindings/test-runs/2026-11-25-windows11-laptop-hil-base6-15-tries.md`,
`bindings/test-runs/2026-11-25-windows11-laptop-hil-base15-15-tries.md`). The TypeScript app's base
view has not yet.*
