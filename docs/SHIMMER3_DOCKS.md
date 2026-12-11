# Shimmer3 and Shimmer3R: USB and the docks

Over a wire, a Shimmer speaks a different protocol from its Bluetooth one. A Shimmer3R speaks it
over its USB-C port, and a Shimmer3 over its dock's UART, and the library speaks it through
`DockProtocol`. A multi-slot base (Base6, Base15) adds a third protocol, on the base's own command
port, through `SmartDockProtocol`. That protocol routes a slot's Shimmer to the base's Shimmer UART,
where a `DockProtocol` then speaks to it.

The dock protocol is the firmware's: log-and-stream-common's
[dock protocol](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_DOCK_PROTOCOL.md). The links themselves are in
[bindings/HOST.md](../bindings/HOST.md), including the serial settings and how a host tells a
base's ports apart. The design these were built to is in [SD_NAMES_AND_DOCK.md](SD_NAMES_AND_DOCK.md).
The code is `src/dock.rs` and `src/smart_dock.rs`.

## The dock protocol

**The dock protocol** (DEV-1134, `src/dock.rs`; C ABI 17): what a Shimmer3R speaks over
its USB-C port and a docked Shimmer3 over its dock's UART, a different protocol from the Bluetooth
one, as log-and-stream-common's `docs/SHIMMER3_DOCK_PROTOCOL.md` specifies it and the Java driver's
`com.shimmerresearch.comms.wiredProtocol`, which Consensys uses, speaks it: frames of `$`, a
command, a length, a component and a property, a payload and a CRC-16; one request at a time,
answered with a reply or an ACK, or refused with BAD_CMD, BAD_ARG or BAD_CRC. `DockProtocol` is a
second protocol object beside `LogAndStreamProtocol`, built the same way (`connect`, `receive`,
`tick`, a `Time`; writes and events out). `connect` identifies the device as the Java dock does (the
MAC, sent twice if need be, the versions, the expansion board, then the configuration bytes) into
the same device model, so `Configuration::of` edits the configuration as it edits a Bluetooth
device's. Then each of these ends with one result (complete; refused, with the device's error;
unanswered after 500 ms; its reply damaged or malformed; or unfinished): `read_battery`,
`read_real_time_clock`, `set_real_time_clock`, `read_configuration`, `write_configuration` (the
clock set to the wall clock first, as Consensys's BasicDock.CallableWriteConfig sets it, and no
chunk sent if it fails, from C ABI 31, with `set_clock_with_configuration` to turn that off; then
the changed chunks, then read back), `read_expansion_board_memory` and `write_expansion_board_memory`
(in chunks of 128; the name record is there), and `read_bluetooth_module_version`; and
`start_factory_test`, whose report is read as over Bluetooth. Calls wait their turn, and a factory
test holds them until its report ends. `tests/dock.rs` holds every frame to the bytes the Java
driver writes and every reply to how it reads it, against a device scripted after the firmware's
handlers (`Comms/shimmer_dock_usart.c`) with the recorded units' identity and configuration. Where
they differ, the library follows the firmware: an empty Bluetooth module version is an empty text
(the driver throws), a memory reply of another length than asked is refused (the driver takes it),
and each factory test suite has its own time (the driver gives every suite 60 s). Through the C ABI
(17) it is a handle of its own (`shimmer_host_core_dock_*`), fed and drained as a protocol is:
its events are the protocol's kinds where they are the same thing (the battery, the clock, the
factory test's result), and two of its own, the expansion board memory a read gave and each
request's DOCK_RESULT, by `DockRequest`'s and `DockOutcome`'s fixed codes. The configuration it read
is edited with the configuration handle (`config_new_from_dock`), and the names are read and written
through the memory calls and the library's name record (`dock_read_names`, `dock_build_names`). Every
binding wraps it as `DockProtocol`, beside its `LogAndStreamProtocol`; 24 dock traces carry it to
every binding. `bindings/HOST.md` gives the USB link it runs over (115200 8N1, no flow control, as
Consensys opens a dock's port), and the TypeScript, Python and Java Capture apps connect over USB, greying
out what the dock cannot do. Through C ABI 21, in every binding (`SHIMMER_DOCK_REQUEST_READ_CLOCK_SET_TIME` to
`_ENTER_BOOTLOADER`, 8 to 10): reading when
the clock was last set (`read_clock_set_time`, READ RTC_CFG_TIME, then `clock_set_time`), writing
the expansion board's identity page (`write_expansion_board_id`, WRITE CARD_ID, up to 16 bytes, then
read back and the board taken into the model; a read-back that is not the bytes written ends it
MALFORMED_REPLY, its text saying what was written and what read back), and rebooting a Shimmer3R into its bootloader in a
number of seconds, or cancelling it (`enter_bootloader`, WRITE ENTER_BOOTLOADER; only a Shimmer3R
from LogAndStream v1.00.027 has it, and on others it is not sent and ends BAD_CMD, which they would
answer), each as the Java driver's `readRealWorldClockConfigTime`, `writeDaughterCardId` and
`writeJumpToBootloaderMode` frame them (`tests/dock.rs`). From C ABI 36 it gives the docked
device's calibrations, their warnings and the bytes its firmware rewrites, as a connection does
(`dock_calibration_*`, `dock_config_rewritten_range_*`), from the configuration it read.
Not yet run on a device.

## Multi-slot docks

**Multi-slot docks** (DEV-1134, `src/smart_dock.rs`; C ABI 18): the
Base6 and the Base15, as Consensys drives them (`SmartDockUart`, `SmartDockUartListener`,
`SmartDock`). `SmartDockProtocol` is a third protocol object, built as the dock's is, on the base's
own command port: ASCII commands ending `$` (`SDV$`, `SDQ$`, `SDP$`, `SDP,NN$`, `SDC,NN$`, `SDD$`),
each answered by one line, or `E`. It reads the base's version and which slots hold a Shimmer, and
routes one slot to the Shimmer's UART, with or without its SD card; a select ends once the slot has
settled (1.5 s, or 6 s with the SD card). The Shimmer's UART is a port of its own, so the Shimmer in
the slot is spoken to by a new `DockProtocol` there, and `dock.rs` is unchanged
(`docs/SD_NAMES_AND_DOCK.md`, "Multi-slot docks"). `tests/smart_dock.rs` holds every command to the
Java code's bytes and reads every answer as its listener does, and runs a scripted Base6 with
Shimmers in its slots, each slot's Shimmer read and written over its UART once routed. Through the
C ABI (18) it is a handle of its own (`shimmer_host_core_smart_dock_*`), fed and drained as the
dock's is: its events are the protocol's kinds where they are the same thing, and four of its own
(the slots that hold a Shimmer, the slot routed, the base's restart, and each request's
BASE_RESULT, by `BaseRequest`'s and `BaseOutcome`'s fixed codes); `smart_dock_base` and
`smart_dock_slot_count` give its version and slots. Every binding wraps it as `SmartDockProtocol`,
beside its `DockProtocol`; 22 smart dock traces carry it to every binding, one of them
both ports (a slot selected, then its Shimmer connected over the dock protocol). `bindings/HOST.md`
gives the base's link (two of its four ports, and how a host tells them apart), and the TypeScript
Capture app has a base view: Connect base, the slots, a slot selected with or without its SD card
and its Shimmer then a docked device, and every slot released. The library has run on a Base6 and a Base15 through `hil/base_hil.py`
(2026-11-24 and 25: `bindings/test-runs/2026-11-25-windows11-laptop-hil-base6-15-tries.md`,
`bindings/test-runs/2026-11-25-windows11-laptop-hil-base15-15-tries.md`); the TypeScript app's base view
not yet.
