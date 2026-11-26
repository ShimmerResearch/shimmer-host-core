# The SD card, device names, the dock, and the recording: design

What the library and the Capture apps still need before shimmer-capture-web can be retired
(`bindings/CAPTURE.md`, "Toward retiring shimmer-capture-web"): the recording as shimmer-capture-web
writes it, then phases 6 to 9. Each new protocol is built the way the library is already built,
so that one implementation serves every language and platform.

## Decided (2026-11-03)

1. **References.** Where the Java driver has a feature, the library is held to the Java driver's
   output, as it is today. Where it does not (the SD card over Bluetooth), the reference is the
   firmware's own specification and source in log-and-stream-common, with its byte-level known
   answers, and recordings of the bench's units.
2. **The recording** becomes shimmer-capture-web's format (below), in every Capture app, in place
   of the format `bindings/CAPTURE.md` gives today.
3. **Multi-slot docks** (Base6, Base15: the smart dock's slot state machine): reopened
   2026-11-05: multi-slot docks are in scope, the library first (below). Done through C ABI 18 and
   every binding, with a base view in the TypeScript Capture app.

## How each is built

The same rules as the rest of the library:

- **One implementation, in Rust, behind the C ABI.** Each phase is a new ABI version that only
  adds calls. Each binding (TypeScript over WebAssembly, Swift, Python, Java and Android) wraps it
  thinly and typed; the Capture apps sit on the bindings.
- **No I/O in the library.** The host owns the transport, the clocks, and now the files: the library
  never opens one. It gives the host bytes and where they go (this file, this offset), and the host
  writes them, so the same code runs in a browser (the File System Access API), in an iOS app's
  sandbox, through Android's storage access, and on a desktop.
- **Held to a reference** (above), with conformance traces every binding replays exactly:
  synthetic cases written by the core's tests, and sessions recorded from real units on the HIL
  bench.
- **What the firmware cannot do is the library's to refuse,** by firmware version and hardware, not
  each app's: an app asks, and the result says why not.

## The recording, as shimmer-capture-web writes it

As shimmer-capture-web writes it, file name (`recordFileName`) included:

- **Named** `<platform>_<MAC>_<yyyymmdd_hhmmss>.csv`: the platform as the device's identity names
  it (`Shimmer3R`, `Shimmer3`; shimmer-capture-web, which drives only a Shimmer3R, always writes
  `Shimmer3R`), the last four hex digits of its MAC in upper case (`0000` if it has none), and when
  the recording started, in this host's local time.
- **A row of names:** `HostTime_ms`, then `TIMESTAMP`, then a column per channel the library
  decodes, in its order, named `<channel>_CAL` or `<channel>_RAW` (each channel once per format).
- **A row of units:** `ms`, `ticks`, then each channel's units as the library gives them, which are
  the Java driver's and so Consensys': `mV`, `uS`, `kOhms`, `kPa`, `Degrees Celsius`, `m/(s^2)`,
  `deg/s`, `local_flux`, and `no_units` for a raw column.
- **A row per sample:** the time this host received it (ms since the Unix epoch), the device's raw
  timestamp counter in ticks, then the values, each written as JavaScript writes a number (as now).
- **Cells** escaped as RFC 4180 has it (a cell with a comma or a quote is quoted, its quotes
  doubled); **lines** end CRLF.
- **Written as it records,** not held to the end where the platform allows it, and closed, with
  what it holds, when the stream stops or the link drops.

`bindings/CAPTURE.md` changes with it, and the TypeScript, Swift and Python apps change together
(Android records no CSV yet). The library already gives every channel and unit this needs.

## Phase 6: the SD card over Bluetooth

**Done** (C ABI 14): the library's calls, every binding, and the SD card view in the TypeScript,
Swift and Python apps (`bindings/CAPTURE.md`). Checked against a scripted card and the codecs' known
answers; transfers recorded from the bench's Shimmer3Rs are still to come.

**The protocol** (`log-and-stream-common/docs/SHIMMER3R_SD_FILE_TRANSFER.md`; firmware
`Comms/shimmer_sd_file_transfer.{c,h}`):
list a directory (0xCC, 16 entries at a time), stat a file (0xC2), free space (0xC8), delete
(0xCA), abort (0xC7), and read a file (0xC4) in windows, the device streaming data frames
(`8A C5`: a session, a sequence number, a length, the bytes, a CRC) and a status frame (`8A C6`:
the next offset, or the end) that carry their own CRC-16 whatever the link's CRC mode. The device
does it only while idle: not sensing, not docked, not on USB.

- **Only a Shimmer3R on LogAndStream v1.01.011 or later.** v1.01.009 and v1.01.010 speak the
  protocol and corrupt every block; a Shimmer3 compiles the commands out and ignores them. The
  library refuses the commands on anything else, saying why.
- **In the protocol object,** as it shares the Bluetooth link with everything else: each command
  from READY, ending with one result, as the commands of ABI 10 do; a directory's entries (name,
  attributes, size, date) read through accessors, as a configuration's settings are.
- **A download:** the host gives the path and the bytes it already holds (0, or its file's size, to
  resume). The library runs the windows to the end: it checks each frame's CRC and sequence, asks
  again from the status frame's next offset when one is bad, and handles a window superseded or
  aborted. It reports each verified run of bytes with its offset (the host writes them), then one
  result: complete, the size, why not. The device is TRANSFERRING meanwhile, and other commands
  wait, as during the data-rate test.
- **Verified before it may be deleted:** a file downloaded whole, its size the size the card
  stated, and readable by the library's own `SdDataFile` (its header parses, its records decode),
  which no host could check as cheaply on its own.
- **Consensys' layout,** as a pure function of the library's, so that every app files the same
  way: `<import date and time>/<MAC, 12 lower-case hex digits>/data/<trial>/<session>/<file>`,
  the MAC never the name (names are editable and not unique).
- **Checked:** synthetic traces of each command, the windows, a bad CRC re-asked, a superseded
  window, an abort, an unanswered command, a refusal by firmware version; the codecs' known
  answers; and transfers recorded from the bench's Shimmer3Rs.
- **In the apps:** an SD card view: the card's tree and free space, the download of sessions or
  files into a folder the user chooses, with progress, a rate and the time left, abort and resume,
  and delete once verified.

## Phase 7: device names, and the reboot

**Done** (C ABI 15): the record and the reboot in the library, every binding, and the names view in
the TypeScript and Swift apps (`bindings/CAPTURE.md`). Checked against an EEPROM scripted after the
firmware, its replies cut as BLE and RFCOMM cut them; not yet run on a device.

**The name record** (`log-and-stream-common/docs/SHIMMER3_EEPROM_MEMORY_MAP.md` §5; firmware
`EEPROM/shimmer_eeprom.h`): 80 bytes in the
expansion board's EEPROM, at absolute byte 1952, host offset 1936 (the memory commands skip the
identity page), holding the names the device advertises over Bluetooth Classic and BLE and presents
over USB, with a CRC. (An earlier draft of this note said 64 bytes at host offset 1952; the
firmware says 80 at 1936.) The firmware seeds it
with its defaults when it is blank or invalid, and takes its names at the next Bluetooth start. It
came with Shimmer3R LogAndStream v1.01.009 and Shimmer3 v1.01.004 (DEV-949), and the library refuses
the calls before them.

- **The record, apart from any link** (`src/names.rs`): a pure part that reads and builds it, holds
  each field to the length that hardware carries (a Shimmer3 cuts its BLE prefix to 8, and so where
  the hardware is not known), knows the stock names, and makes the names a prefix gives on a device
  (`<Classic>-ABCD-BT` and `<BLE>-ABCD-BLE` on a Shimmer3R, `<Classic>-ABCD` and `<BLE>-ABCD` on a
  Shimmer3, `<product> ABCD`). Read and written through any link that reaches the expansion
  board's memory. Deriving the BLE and USB names from the Classic one, as first drafted, was left
  out: the view fills all four from the record, so there is nothing to derive.
- **Over Bluetooth:** GET and SET_DAUGHTER_CARD_MEM (0x69, 0x67); a write is read back and
  compared, and its result says so. The firmware NACKs the write while sensing.
- **The reboot on the next disconnect** (SET_FEATURE, REBOOT_ON_DISCONNECT), which a new name needs:
  armed, as the firmware cannot reboot while the link is up, and skipped by it while it is
  recording.
- **Over the dock** (phase 8), through its card-memory property, by the same record.
- **In the apps:** a names view: the three names and the USB manufacturer, the limits, stock or
  custom, what a write changes before it goes, the write and its check, restore the stock names,
  and the reboot.

## Phase 8: the dock protocol, over USB-C

**Done** (C ABI 17): the library (`src/dock.rs`, 8a), then its C ABI, every binding and the USB
connection in the TypeScript and Python apps (8b; `bindings/CAPTURE.md`). Checked against a device
scripted after the firmware's dock handlers, every frame held to the Java driver's; 24 dock traces
carry it to every binding. Not yet run on a device. The Swift app's USB connection (macOS) and the
Android app's (it needs a USB serial driver) are still to come.

- **Through the C ABI:** a dock handle (`shimmer_logandstream_dock_*`), fed and drained as a
  protocol is. Its events are the protocol's kinds where they are the same thing, and two of its
  own: the expansion board memory a read gave, and each request's DOCK_RESULT, by the request's and
  the outcome's fixed codes. The configuration it read is edited with the configuration handle
  (`config_new_from_dock`).
- **The names over the dock:** the record is read and written through the expansion board memory
  calls, and the library reads and builds it (`dock_read_names`, `dock_build_names`), with each
  name's limit, problem, preview and stock name as over Bluetooth.
- **The USB link** (`bindings/HOST.md`): 115200 baud, 8N1, no flow control, RTS asserted, and DTR
  asserted for a Shimmer3R's USB-C port, as Consensys opens a dock's port.

**The protocol** (`log-and-stream-common/docs/SHIMMER3_DOCK_PROTOCOL.md`, every request checked on
the bench; the Java driver's `com.shimmerresearch.comms.wiredProtocol`, which Consensys uses): a different protocol from the Bluetooth one, its own framing
(`$`, a command, a length, a component and property, the payload, a CRC), commands and errors. A
Shimmer3R's USB-C port speaks it; so does a docked Shimmer3, through a dock's UART.

- **A second protocol object,** beside the Bluetooth one and built the same way, with no I/O: the
  host passes in what the port receives and writes what it is given.
- **What it reuses:** the dock reads and writes the same configuration bytes, the same expansion
  board memory and the same clock, so the library's configuration editor, its device model, the name
  record and the clock work over the cable with no new device logic. The dock has no streaming, no
  calibration dump and no LED; its test command runs the factory self-test, with the same report.
- **Held to** the Java driver's wired protocol, for each request, reply and error.
- **In the apps:** a USB connection beside BLE and Classic (Web Serial; a serial port on macOS;
  none on iOS), with what the dock can do; the rest greyed out, saying why.

## Multi-slot docks: the Base6 and the Base15

**Done (C ABI 18).** The library (`src/smart_dock.rs`), the C ABI, every binding and the
TypeScript Capture app's base view; the other apps' base views are to come. Held to
Consensys' `com.shimmerresearch.managers.dockManager` (`SmartDockUart`, `SmartDockUartListener`,
`SmartDock`, `AbstractDock`). The bases' firmware is `smartdock-firmware` (`CBase6/main.c`,
`CBase15/main.c`).

- **Two ports, two protocols.** A base is an FTDI FT4232 with four serial ports: the base's
  bootloader, the base's command port, a Shimmer's bootloader and the Shimmer's UART, which the
  Java `SmartDock` opens separately. `SmartDockProtocol` drives the command port; the Shimmer in the
  selected slot is on the Shimmer's UART, spoken to by a `DockProtocol` (phase 8) as a single dock's
  Shimmer is. The two never share a port, so neither object drives the other, and `dock.rs` is
  unchanged.
- **The base's commands** are ASCII ending `$`, each answered by one line ending CR LF, or `E` if
  refused: the version (`SDV$`, `V,<hardware>,<identifier>,<major>,<minor>,<internal>`; hardware 1
  a Base15, 2 a Base6), the slots that hold a Shimmer (`SDQ$`, `Q,` and a `0` or `1` per slot), the
  slot routed (`SDP$`: `P,NN` without its SD card, `C,NN` with it, `C` for none), a slot routed
  without or with its SD card (`SDP,NN$`, `SDC,NN$`) and none routed (`SDD$`, `D`). `connect`
  reads the version and the slots; then one command at a time, each ending with one result. A
  refused or unanswered command keeps the link; a call out of turn, or a slot the base does not
  have, fails the protocol. Commands wait 1 s for their answer, a slot change 10 s. A prototype
  Base15 (firmware identifier 1, v0.0.0 to v0.0.5) numbers its slots otherwise on the wire, and
  the library maps them as the Java code does.
- **Sending again** (DEV-1548). On 24 Nov 2026 the bench Base6 began refusing most slot changes
  with an instant `E` and leaving others unanswered, and refused its queries now and then. A power
  cycle did not clear it. Sent again every 2 s, each command got through within 6 tries. Later
  the HIL harness saw a select refused 8 times in a row, so the count went from 8 to 15.
  - **How a base loses a command.** The firmware's UART interrupt keeps only the last byte
    received, and its main loop decodes one byte per pass. So a byte that comes while the main
    loop is busy is lost. A command short a byte is answered `E` at its `$`, and one that loses
    its `$` is not answered. Why the main loop was busy on the bench is not known.
  - **The rule.** A command whose try fails is sent again 2 s later, up to 15 tries in all, as the
    HIL harness's Base6 driver does. A try fails on `E`, on no answer in time, or, for a slot
    change, on an answer naming another slot. That answer may be a late one to an earlier
    command, so it is not taken. The call still ends with one result: complete, or the last
    try's failure.
  - **Why here.** The retry lives in `SmartDockProtocol`, not in each host, because only it sees
    each line and knows what was asked. So every binding has it.
  - **Consensys** sends each command once: `SmartDockUart.waitForSmartDockResponse` throws on the
    first `E` or timeout. It is exposed to such a base.
- **The hand-over.** A slot select ends once the base has confirmed the slot and it has settled,
  1.5 s without its SD card and 6 s with it (the Java dock's 5 s on Windows, 6 s elsewhere; the
  library takes the longer). From then until the next slot change is sent, the Shimmer's UART is
  that slot's: the host connects a new `DockProtocol` on it, and ends it (`link_lost`) before it
  sends the next slot change. Keeping a slot's dock requests between its select and the next is
  the host's, since neither object sees the other's port.
- **Through the C ABI (18) and every binding.** A `ShimmerSmartDock` handle
  (`shimmer_logandstream_smart_dock_*`), fed and drained as the dock's is, with four events of its
  own (OCCUPANCY, ACTIVE_SLOT, BASE_RESTARTED, BASE_RESULT); `SmartDockProtocol` in Java (and
  Android), Python, TypeScript, Swift and C#, each replaying the 22 smart dock traces
  (`conformance/README.md`, "Smart dock traces"), one of which holds both ports. Dart expects ABI 18
  but leaves the dock and the bases to come. `bindings/HOST.md` gives the base's link: its two
  ports, their settings as Consensys opens them, how a host tells them apart, and the hand-over.
- **In the apps.** The TypeScript Capture app's base view (`bindings/CAPTURE.md`, "A multi-slot
  base"), checked against a recorded Base6. The other apps' are to come.
- **Later.** The other apps' base views; a retry of an unanswered command, which the Java code means but
  never does; the base's notifications switched on (`SDN`; the slots it then sends unasked are
  already reported); its LEDs, bootloader masks, the Shimmers' reset and GPIO lines, its soft reset,
  and its firmware update; a settling time the host chooses.

## Phase 9: the Bluetooth module's update

The Shimmer3R's IF820 (Infineon CYW20820, running EZ-Serial) is updated over BLE through Infineon's
OTA firmware upgrade service (`wiced_bt_ota_firmware_upgrade`): two GATT characteristics beside the
Shimmer byte stream, a control point (commands in, one status byte a notification out) and a data
characteristic. The Shimmer3R's MCU cannot reflash the module, since it reaches only the module's
PUART, so the host does it, on the BLE link it is already connected on. The Java driver has none of
it.

**The library** (done; `src/if820_update.rs`; C ABI 16, `shimmer_logandstream_if820_update_*`). `If820Update` runs one update with no
I/O, as `SdDownload` runs a download: calls in (`opened`, `open_failed`, `written`, `status`,
`link_lost`, `cancel`, `due`), steps out (`Open`, `Reconnect`, `Drop`, `Write` to a characteristic,
`Progress`, `Status`, `Finished`).

- **The sequence.** PREPARE_DOWNLOAD, then DOWNLOAD with the image's size (u32 LE); the image to the
  data characteristic in chunks, each written with response; then VERIFY with its CRC-32/IEEE. Each
  command waits for one status, and any status but OK ends the update. CONTINUE and MORE_DATA are
  flow-control hints, taken mid-transfer and never as a command's answer.
- **The chunk sizes.** How large a write the module takes depends on the radio packet the link
  agreed, which no host API reports: 512 bytes after a power-on, 63 after a soft reset. A write too
  large is not refused but never answered, and the link stalls.
  - The update starts at 512.
  - A first write refused, on a link still up, is ABORTed and the update starts again at 63 on the
    same link.
  - A first write unanswered for 4 s, or lost with the link, is a stalled link. The link is dropped
    and reconnected (five tries, 2 s before each, each bounded at 10 s), and the update goes on at
    the next size.
  - 20, which the default MTU takes, is the last size.
  - A reconnect given up on that ends late is not taken: each attempt is numbered.
- **The bounds.** Opening the service, each write and each answer get 10 s, and VERIFY's answer 30 s.
  - A write unanswered drops the link.
  - An answer unanswered drops the link too, after ABORT, so that no late answer reaches a later
    update.
  - A refusal is a whole answer: the link is kept.
- **Before VERIFY.** A failure or a cancel sends ABORT on a link that is up, and the module keeps its
  firmware. ABORT not taken within 500 ms means the link has stalled, and it is dropped. A cancel
  with a write under way waits up to 500 ms for the write to settle, then sends ABORT, or drops the
  link if the write does not settle.
- **After VERIFY.** The module may already be switching images, which ABORT cannot undo. So a cancel
  has no effect and the update runs to its end. A failure without a status says the module may have
  taken the image, to be read back.
- **Who may be updated.**
  - `unsupported`: a Shimmer3R on LogAndStream v1.01.022 or later. That is the first release that
    recovers by itself once the module restarts on a new image, and the first to repair the SPP MTU
    that an update to v1.4.18.x leaves broken. A sensor whose versions are not known is refused.
  - `module_version`: reads the IF820's banner (`CYW20820 app=v01.04.18.18, …`, which
    GET_BT_VERSION_STR returns).
  - `update_available`: offers an image only to an older IF820, never to another module.

**The link** (done in TypeScript, Swift and Python; Java and Android have the update's handle but
no BLE link in the binding yet). `bindings/HOST.md`'s BLE link gains the update's channel. Classic
links do not have it. The channel does the following:
- finds the service, plain (`ae5d1e47-…`) or secure (`c7261110-…`), neither of them advertised (Web
  Bluetooth must list both in `optionalServices`);
- opens its control point and data characteristic, and subscribes to the control point;
- writes with response to either, reporting each write's end by its id;
- passes the control point's notifications in;
- drops the link and reconnects to the same device when told, rebuilding its own transport (the
  Shimmer byte stream on the same link) as well as the update's;
- keeps one update at a time per device, a reconnect given up on included.

The session refuses to start streaming while an update runs, and the update while a stream start
awaits its ACK. After a good VERIFY the module resets, which drops the link. On v1.01.022 the MCU
reboots and reads the module's new version.

**The apps** (done in TypeScript and Swift; `bindings/CAPTURE.md`): the image picked, the update
run, progress and Cancel, and the result. The recorded sensor's channel answers as a healthy module.

**Later.** No module image is bundled anywhere yet: the apps take one from a file the user picks.
The image itself is not checked beyond its size, because the module checks it at VERIFY. Signed
images (the secure service) are sent the same way. Nothing is known yet of the checks they carry.

## Order

The recording first (small, and every app at once), then phases 6, 7, 8 and 9. Each is one pull
request: the library, every binding and its traces, then the TypeScript and Swift apps; the Python
and Android apps' READMEs say what they do not do yet.
