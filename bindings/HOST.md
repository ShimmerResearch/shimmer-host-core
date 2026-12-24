# Hosting the library, the same in every binding

The core has no I/O, no threads and no clock ([docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md#design)). Something has to move the bytes and
keep the time, and every binding offers the same two pieces for it: a **link**, which moves bytes
between one device and one host, and a **session**, which runs the protocol over a link so that an
application does not have to.

This is the contract both meet, in every binding. Then a transport written once for one platform
(a phone's BLE, a Bluetooth Classic serial port, the USB dock, a TCP bridge, the recorded sensor, a
customer's own radio) drops into the binding on that platform with nothing else to learn, and a
customer who has used one binding's session knows them all. Each language keeps its own idiom
(promises, blocking calls, futures, async/await); what a call does, when it completes and how it
fails are the same.

The engine under the session is the C ABI (`include/shimmer_host_core.h`), which every binding
wraps once. Only the TypeScript binding has two ways to load it (WebAssembly, and a native module on
React Native: `typescript/REACT_NATIVE.md`), so only it has an interface of its own there: `Core`.

## The link

A link moves bytes. It does no protocol work: no framing, no ACKs, no retries of commands.

| Operation | What it does |
|---|---|
| `open(onBytes, onLost)` | Connects, and completes once the link can carry bytes, or fails saying why. It may take seconds (a Classic port connects as it opens) and gives up after its own time. Called once; a link is not reopened |
| `write(bytes)` | Sends one protocol write, and completes once the platform has taken it |
| `close()` | Ends the link. Calling it again does nothing |
| description | What the Link figure shows (`CAPTURE.md`): `BLE, MTU 515`, `Classic, /dev/cu.X`, `Recorded` |

1. **Bytes in, in order.** `onBytes` gets every byte the device sent, in order, never reordered,
   dropped or repeated. How they are cut into chunks does not matter: the library frames them
   itself, and the conformance traces replay identically split a byte at a time.
2. **Writes out, one at a time, in order.** A link may cut one write into pieces no longer than the
   radio carries (on BLE, a write without response: the characteristic's own maximum where the
   platform gives it, else the ATT payload of the MTU); the firmware reads them as one stream. The
   pieces of two writes never interleave.
3. **`onLost` once,** for a link that ended without `close()`: the device out of range, the radio
   off, the port gone. Never after `close()`. A write that fails is a lost link.
4. **Any thread, in order.** The callbacks may arrive on whatever thread or queue the platform uses,
   each in order. The session serialises what it does with them; the protocol is not thread-safe.

### The links every binding offers

| Link | What it opens |
|---|---|
| BLE | A device found by its name (below), or the platform's id for it, and its serial service, found among those the device offers rather than from its name (below) |
| Classic | The serial port the operating system makes for a paired device, where the platform has one (not iOS, not a browser without Web Serial). **On Android it turns on the streaming keep-alive** (below) |
| USB | A serial port that speaks the dock protocol: a Shimmer3R's USB-C port, or a Shimmer3's dock (below). Not iOS, not Android yet (it needs a USB serial driver) |
| Base | Two USB serial ports of a multi-slot base (Base6, Base15): its command port, and the Shimmer's UART, a USB link to the slot it selects (below). Where the platform has USB serial ports |
| Recorded | The recorded sensor, the core's (C ABI 25, `recorded_*`; below): answers from the conformance traces `CAPTURE.md` names. A stream is cut to a whole number of packets, so that a STOP sent once the recording has run out is still acknowledged. On USB, it answers the dock protocol from the dock traces, a frame recorded with another clock or configuration answered as one of its command, length, component and property. Given Verisense session traces, it is a Verisense on BLE: a request recorded with another clock or configuration answered as one of its header (and for a debug command, its debug mode); a stream cut to whole messages, and a stop answered after the message in flight. Its test hooks, and the state it keeps, are below |

**The streaming keep-alive on an Android Classic link.** Android puts a Bluetooth Classic link into
sniff mode once the phone has written nothing to it for 5 s, and data arriving from the device does
not count. A radio that accepts sniff (a Shimmer3's RN4678) then drops samples while it streams: 4-6 %
at 256 Hz, in gaps about 5.9 s apart. So every Classic link on Android, in every binding and app,
turns on the protocol's streaming keep-alive (`set_stream_keep_alive`, C ABI 39) before the
handshake, and the session does it for the link that asks:

- **Java and Android:** `LogAndStreamSession.Transport.streamKeepAlive()` returns true.
- **Every other binding:** the link or the app sets the protocol's `streamKeepAlive` (C#
  `StreamKeepAlive`, Python `set_stream_keep_alive`) to true on the session's protocol when it opens
  a Classic link on Android.

Nothing else turns it on: BLE has no sniff mode, a PC's Bluetooth stack does not sniff a streaming
link, and USB and the recorded sensor are not radios. The library then writes to the device every
2 s while it streams ([keeping a stream awake on Android](../docs/SHIMMER3_BLUETOOTH_SESSION.md#keeping-a-stream-awake-on-android)). A new Classic link on Android
is not done until a Shimmer3 RN4678 streams through it at 256 Hz for 30 s with nothing lost.

**The recorded sensor.** It is the core's: a `ShimmerRecordedSensor` (C ABI 25) answers each write,
and a binding's recorded sensor only keeps time and moves bytes. After each call the binding carries
out the actions the core returns, in order: a SEND after its delay (reporting it sent as it goes,
which is how a STOP finds where the stream it ends had got to), a CANCEL of every SEND still to come,
a LOST (the link has ended, with its reason), a DROP_AFTER (drop the link after a delay, as a module
restarting does), and the module update channel's three. Reporting a SEND sent is a call too, and
the binding carries out what it returns.

It answers in the order it is written to, as a device does. Each reply is timed from its own write,
as recorded, so a write made while replies to earlier writes are still on their way (a command sent
again because its reply was late, say) is answered once they have all been delivered, each of its
replies at its recorded time from then: its SENDs come from reporting the last of them sent. A
START's stream is no reply to wait for, only its first SEND, the ACK, so a command made while
streaming is answered among the packets; a STOP still ends the stream after the packet in flight,
and cancels what waits with every SEND on its way (C ABI 43, DEV-1741).

It is one device, which lasts across the links a host opens to it. Each link starts its answers
afresh, with no link checksum. What a replay cannot give, the device keeps, across links, as a
LogAndStream device does:

| State | What it does |
|---|---|
| The link's checksum mode | Set by SET_CRC, from its ACK, which comes in the new mode. Every reply is framed for the mode in force, whatever mode it was recorded in: the recordings are at one byte, and a host may ask for two, or none |
| Its memory | The configuration, the calibration dump, the expansion board's memory and its ID page: each what the recordings read of it, with what the host has written over it. A read is answered from it at any address and length (the MAC, six bytes of the configuration at 0xE0, say), and a write reads back as written |
| Its clock | Runs from when it was set (SET_RWC), or from the first value a recording read. A set while it is streaming or logging is acknowledged but waits until both have stopped, and the clock reads on unchanged until then; it then reads the time the host asked for, as if set on arrival, and a later set while still sensing replaces an earlier one. That is the firmware's rule (log-and-stream-common `docs/SHIMMER3_TIMEKEEPING.md` §3), so a session keeps one timeline |
| Streaming and logging | Started by an acknowledged START_STREAMING, START_SDBT or START_LOGGING_ONLY, and ended by their stops. Streaming also ends with its link, as the firmware's does when the host disconnects; logging carries on |
| The red LED | Toggled by TOGGLE_LED; the status carries it, as bit 7 of its first byte |
| The Bluetooth module's version | What the host says the update installs, once a VERIFY has passed and the module has restarted |

A write the device's state takes (memory by address, the clock, the LED) and no recording makes is
acknowledged. The inquiry and the stream stay as recorded: a sensor turned on in the configuration
reads back on, but the stream does not grow a channel.

**Its test hooks,** so that an app's own checks can catch it part-way through what a device does, with
no hardware. They act on writes, so the same hooks serve every protocol it answers: a Shimmer3, a
Shimmer3R, a dock and a Verisense.

| Hook | What it does |
|---|---|
| Hold (`holdReplies(match)`) | Every write matching `match` from then on is taken and not answered until released. It returns how many it holds (`held`) and `release()`, which answers each held write in order as if it had just been made, unless its link has since ended, and holds no more |
| Fail next (`failNext(match, reply)`) | The next write matching `match` is answered with `reply` instead of its recording: a NACK, a reply cut short, another property's. Once; the recording is left for the write after it |
| Push (`push(bytes)`) | The device sends the bytes now, unasked: a status it pushes, an event record |
| Drop (`drop(reason)`) | The open link ends, as a device out of range would: the link's `onLost` gets the reason, and writes fail |

A `match` is a byte, the write's first (a LogAndStream opcode, a Verisense request's header), or
the bytes a write starts with. On LogAndStream, a fail-next reply and a push are frames, given
without the link's checksum, which the device adds for the mode in force. The hooks are the
device's, so a page that opens a new link at each connection keeps them across its reconnects: a
hold set before a connection holds that connection's writes, and the drop hook drops whichever link
is open.

Its module update channel answers as a healthy IF820 by default; it can be set to stall on a write
over a given length, to write slowly, to report the old version for one more connection after its
restart, or to refuse every VERIFY.

Every binding's recorded sensor is the core's, a device and its links:

- **TypeScript and React Native:** `RecordedSensor` and `link()`, and `TraceSensor` for one link.
- **Python:** `RecordedSensor` and `TraceSensor`, in the package; the tests' `TraceLink` on it.
- **Java:** `RecordedDevice`, which Java's and Android's Captures wrap.
- **C#:** `RecordedDevice`, which `RecordedSensor` (the `ILink`) wraps.
- **Dart:** `RecordedSensor`, which `TraceSensor` wraps.
- **Swift:** the package's `RecordedSensor`, which the Capture's wraps.

Each has the hooks, keeps the state, and answers a Verisense where it is given a Verisense's
traces. Dart's and Swift's have not been compiled or run yet (`TESTED.md`).

**Finding a Shimmer over BLE.** A device has two names, and a platform may report either, or both.
One is the local name in its advertisement. The other is its device name, which the platform reads
from the device and caches (CoreBluetooth's `peripheral.name`, Android's `BluetoothDevice.getName`).
They are not always the same:

| Device | Advertised name | Device name |
|---|---|---|
| Shimmer3R (IF820) | `Shimmer3R-XXXX-BLE` | `Shimmer3R-XXXX-BLE` |
| Shimmer3 (RN4678) | `S3BLE-XXXX`: its stock BLE name (`src/names.rs`, `stock_names`) | `Shimmer3-XXXX`: its Bluetooth Classic name |

`XXXX` is the last four hex digits of the MAC. A unit whose names were written (the names view)
advertises those names instead.

Every binding's scan and BLE link apply the same rule:

- **A device is a Shimmer** if either of its names starts with `Shimmer` or `S3BLE`, or if it
  advertises the Shimmer3R's serial service, `65333333-A115-11E2-9E9A-0800200CA100`. A Shimmer3's
  RN4678 advertises no service.
- **A scan lists each Shimmer once,** under its device name where the platform reports one, else
  under its advertised name.
- **A link asked for a name** opens the first device whose advertised name or device name starts with
  that name. So `Shimmer3-BE69` and `S3BLE-BE69` both open the same Shimmer3, where the platform
  reports both names. Where it reports only the advertised name (WinRT's advertisement watcher), ask
  for that one, as the scan lists it.

A renamed unit is still found:
- **A Shimmer3R** by its service, whatever its names.
- **A Shimmer3** by a name that still starts with `Shimmer` or `S3BLE`, or by its exact name, asked
  of a link. A scan does not list a Shimmer3 renamed to something else: nothing else about it says
  it is a Shimmer.

The serial services, the same in every binding:

| Module | Service | Device to host (notify) | Host to device (write without response) |
|---|---|---|---|
| Shimmer3R, IF820 CYSPP | `65333333-A115-11E2-9E9A-0800200CA100` | `…0800200CA102`; and `…0800200CA103`, RX flow, subscribed to as well, best effort | `…0800200CA102` |
| Shimmer3, RN4678 transparent UART | `49535343-FE7D-4AE5-8FA9-9FAFD205E455` | `49535343-1E4D-4BD9-BA61-23C647249616` | `49535343-8841-43F4-A8D4-ECBE34729BB3` |

Over Classic, both are the standard serial port profile (SPP).

**A Shimmer3R on a Mac: a stream started in a link's first seconds can lose every later write**
(DEV-1622, a fault of the unit's). macOS reads the unit's GAP Device Name by itself a few seconds
after connecting. A Shimmer3R streaming at 256 Hz on macOS's 30 ms connection interval often never
answers that read, and the host then holds every write behind it: the stop never leaves the Mac,
the unit streams on, and macOS drops the link 30 s after the read. Seen on about one link in four
through the Swift link and one in two through the Python one (LogAndStream v1.01.031); a stream
started once the link is 8 to 10 s old was not affected.

The same happens to an SD download's abort, and to a logging start, when the read lands just after
the unit has been made busy. So a BLE link on a Mac has the protocol hold the first command after a
Shimmer3R's handshake, whichever it is, until the host has written nothing to it for 2.5 s
(`set_first_stream_quiet`, C ABI 40, named for the first case it covered;
[the rule](../docs/SHIMMER3_BLUETOOTH_SESSION.md#a-shimmer3rs-first-command-on-a-mac)). macOS sends
its read within about 2 s of the app's last write, so by then it has come and been answered. A
command made 2.5 s or more after the handshake is not held, nor is any command after a link's
first, nor a Shimmer3. Each binding's BLE link says whether it is on a Mac, and its session, or the
host that drives the protocol itself, turns the wait on from that:

| Binding | Where the link says so | On for |
|---|---|---|
| Swift | `BleLink.firstStreamQuiet` | macOS, and an iOS app run on a Mac |
| Python | `BleLink.first_stream_quiet`, taken by `Session` | macOS (`sys.platform`) |
| Dart, Flutter | `BleLink.firstStreamQuiet` (`FirstStreamQuietLink`), taken by `ShimmerSession` | macOS, a browser on a Mac included |
| TypeScript, in a browser | `GattLink.firstStreamQuiet`, taken by `ShimmerSession` | a browser on a Mac (`navigator.userAgentData.platform`, else `navigator.platform`) |
| React Native | the same: `BlePlxLink` asks the native module (`onMac()`), unless its `onMac` option says | an iOS app run on a Mac as "Designed for iPad", and Mac Catalyst (`isiOSAppOnMac`) |
| Java | `Transport.firstStreamQuiet()`, taken by `LogAndStreamSession` | no transport here: there is no BLE link for Java on a Mac yet |
| C# | `LogAndStreamProtocol.FirstStreamQuiet` | no link: its BLE link is Windows-only |

It is off on iOS, Android, Windows and Linux. Windows does not send the read by itself, and its
default connection interval is short; iOS and Android have not been measured.

### The USB link (the dock protocol)

A serial port that speaks the dock protocol rather than LogAndStream: a Shimmer3R's USB-C port (a
USB CDC-ACM port), or a Shimmer3 in its dock, through the dock's UART (log-and-stream-common
`docs/SHIMMER3_DOCK_PROTOCOL.md` §1). It is a link as above (`open`, `write`, `close`, `onLost`),
carrying the bytes of the library's `DockProtocol` (C ABI 17, `shimmer_host_core_dock_*`) instead
of `LogAndStreamProtocol`'s. The dock protocol has no streaming: the device's identity, its battery,
clock and configuration, its expansion board's memory (its names are there), the Bluetooth module's
version and the factory self-test. From C ABI 36 the dock also gives the calibrations the
configuration holds, what to tell a person about them and the bytes the firmware rewrites, as a
connection gives them (`dock_calibration_*`, `dock_config_rewritten_range_*`).

**The port's settings:**

| Setting | Value | Where it comes from |
|---|---|---|
| Baud rate | 115200 | Consensys opens a dock's port at `SHIMMER_UART_BAUD_RATES.SHIMMER3_DOCKED`, 115200 (`BasicDock.initialiseDock`, Shimmer-Advance-API; `AbstractSerialPortHal`). Both firmwares run their dock UART at it (`docs/SHIMMER3_DOCK_PROTOCOL.md`, the baud rate, resolved: Shimmer3 `hal_UartA0.c`, Shimmer3R `usart.c`). A Shimmer3R's USB-C port is CDC-ACM, which ignores it |
| Data bits, parity, stop bits | 8, none, 1 | `SerialPortCommJssc.connect`: `DATABITS_8`, `PARITY_NONE`, `STOPBITS_1` |
| Flow control | none | `SerialPortCommJssc.connect`: `FLOWCONTROL_NONE` |
| RTS | asserted on open | `SerialPortCommJssc`: `setRtsOnConnect` true |
| DTR | asserted on open for a Shimmer3R's USB-C port; deasserted for a Shimmer3's dock | `BasicDock.initialiseDock` sets `setDtrOnConnect(true)` for a Shimmer3R (`isDockTypeS3RUsb`); `SerialPortCommJssc`'s default is false |

Each binding's USB link sets DTR as Consensys does, from the port's USB vendor. On an FTDI port
(vendor 0x0403: a Shimmer3's dock, an FT2232 at 0403:6010, or a base's ports, below) it leaves DTR
deasserted. On any other (a Shimmer3R's USB-C port, 0483:5710) it asserts it. A port that gives no
vendor is taken for a Shimmer3R's. A host can still say which it wants (TypeScript's `UsbSerialLink`,
`dataTerminalReady`).

**What the host does,** as for a Bluetooth link: open the port; call `connect` once it is open;
pass every chunk the port reads to `receive`, in order; write each of the protocol's writes as one
write, in order (the firmware abandons a frame whose bytes arrive more than 100 ms apart, and on a
Shimmer3R's USB-C port it answers only the first frame of a USB transfer: the protocol sends one at
a time); call `tick` when `next_deadline` is due (each request waits 500 ms, the Java driver's
`SERIAL_PORT_TIMEOUT`); and call `link_lost` when the port goes away (unplugged, undocked, a read or
write that fails). The device answers nothing while it boots, and a docked device does not log.

**The unit's calibrations** (C ABI 49). The dock reads no calibration dump: a docked unit's
calibrations are in a file on its SD card, `/Calibration/calib_<XXXX>`, `XXXX` being the last four
hex digits of its MAC, which is a calibration dump byte for byte. Docked, that file is the unit's
calibration: at undock the unit sets the configuration's blocks from it. Once the card is a drive,
the host reads the file and gives it to the configuration it edits
(`config_apply_calibration_dump`), and gives it again to each configuration it takes afresh. The
blocks for the ranges in use take the file's records, and a range change then writes the unit's own
calibration for the new range, not the range's default. When a calibration was typed
(`config_set_calibration_for_range`), the host writes `config_calibration_dump` to the same file
after the configuration write, or the unit sets the block back from the file at undock. That dump
keeps every record the file held for a sensor or range the configuration has no calibration for (C
ABI 49, below). The library touches no file system. `docs/SHIMMER3_CONFIGURATION.md`, the unit's
calibrations given by the host, has the firmware's rules, and the one case a host cannot see: a
calibration written over Bluetooth while docked, which the unit writes over the file at undock.

### The base's link (Base6, Base15)

A multi-slot base is an FTDI FT4232H (USB 0403:6011), so one USB cable carries four serial ports,
one per channel. Consensys opens two of them (`SmartDock.initialiseDock`, Shimmer-Advance-API), and
so does a host here:

| Channel | Port | What speaks on it |
|---|---|---|
| A | The base's bootloader | (not opened: the base's firmware update) |
| B | **The base's command port** | The base's own protocol: the library's `SmartDockProtocol` (C ABI 18, `shimmer_host_core_smart_dock_*`) |
| C | The Shimmer's bootloader | (not opened: a Shimmer3's firmware update) |
| D | **The Shimmer's UART** | The dock protocol, to the Shimmer in the slot the base selected: a `DockProtocol`, as on the USB link above |

**The ports' settings:**

| Setting | The command port (B) | The Shimmer's UART (D) | Where it comes from |
|---|---|---|---|
| Baud rate | 115200 | 115200 | B: `SmartDockUart.smartDockUartConnect`, `setParams(BAUDRATE_115200, ...)`. D: `SmartDock.initialiseDock` opens it through `SerialPortCommJssc` at `SHIMMER_UART_BAUD_RATES.SHIMMER3_DOCKED` |
| Data bits, parity, stop bits | 8, none, 1 | 8, none, 1 | B: the same `setParams` (`DATABITS_8`, `STOPBITS_1`, `PARITY_NONE`). D: `SerialPortCommJssc.connect` |
| Flow control | none | none | B: `setFlowControlMode(FLOWCONTROL_NONE)`. D: `SerialPortCommJssc.connect` |
| RTS | asserted on open | asserted on open | B: `setParams`' `setRTS` true. D: `SerialPortCommJssc`'s `setRtsOnConnect` |
| DTR | deasserted | deasserted | B: `setParams`' `setDTR` false. D: `SerialPortCommJssc`'s default, as for a Shimmer3's dock |

**Telling the ports apart.** Consensys finds a base by its USB composite device, VID 0403 and PID
6011 (`HwDriverShimmerDeviceDetails.COMP_DEV_BASE`), and each port by its USB interface: on Windows,
the port whose hardware ID holds `MI_01` is the command port and `MI_03` the Shimmer's UART
(`DeviceInfoWin.findMatchingCompositeSubDevices`, Shimmer-Advance-API). A host that can see a
port's USB interface does the same. One that cannot (Web Serial gives a port's vendor and product
IDs but not its interface) lists the base's four ports, by those IDs, and has the person pick
channel B, then channel D; on Windows these are the second and fourth of the base's four COM ports,
which are usually consecutive. A port picked as the command port that is not one fails at once:
nothing answers `SDV$`, and the connection fails after 1 s, saying so.

**The hand-over.** The base's protocol runs on the command port as the dock's does on its port
(open, `connect`, every chunk to `receive`, each write written, `tick` at `next_deadline`,
`link_lost` when the port goes). A slot select (`select_slot`) ends once the base has confirmed the
slot and it has settled: 1.5 s without its SD card, 6 s with it, as the Java dock waits. From then,
the Shimmer's UART is that slot's Shimmer's: the host opens it, if not open yet, and connects a new
`DockProtocol` on it, a new one for each slot. Before the next slot change (`select_slot` or
`disconnect_all_slots`) it ends that `DockProtocol` with `link_lost`, since its Shimmer leaves the
port. Neither protocol sees the other's port, so the order of a slot's dock requests between two
slot changes is the host's to keep.

### A NeuroLynQ Span's link (C ABI 41)

A Span is the USB dongle through which a NeuroLynQ host polls its nodes over an 802.15.4 radio.
The library's `SpanProtocol` (`shimmer_host_core_neurolynq_span_*`) speaks to it over one serial port:

| Span | USB | The port the library speaks on |
|---|---|---|
| SR9 (MSP430) | an FTDI FT2232H, 0403:6010, two ports (`HwDriverShimmerDeviceDetails.SERIAL_PORT.FTDI_FT2232H`, "used in the Shimmer Dock (Base1) and Shimmer SPAN") | The second, its UART (`Span.mSpanUARTComPort`); the first is its bootloader's (`mSpanBSLComPort`), not opened |
| nRF52840 | Nordic's vendor ID, 1915 (`SERIAL_PORT.NORDIC_VEND_ID`), product ID 5210, one port: a product ID the Span's firmware chose that is not yet allocated, so it changes once one is (`verisense-firmware` `SR9_SPAN_NRF52840/span_config.h`, `SPAN_USB_PID`) | That port |

**The port's settings,** as the Java Span driver opens it (`SpanComms.createSpanCommsInterface`, a
`SerialPortCommJssc` at `SHIMMER_UART_BAUD_RATES.SPAN`): 230400 baud (`SPAN = 230400`; `Span`
falls back to 115200 only for a hardware version it does not support), 8 data bits, no parity, 1
stop bit, no flow control, RTS asserted on open (`setRtsOnConnect`, true) and DTR deasserted
(`setDtrOnConnect`, false). The nRF52840 Span's firmware takes its CDC port as open whatever DTR
says, for this reason (`SR9_SPAN_NRF52840/sdk_patches/app_usbd_cdc_acm.c`, `SPAN_CDC_IGNORE_DTR`), so
the same signals serve both.

**A port that stops taking writes.** A Span's port takes a frame at once. One that has not taken a
write within the Span's reply time, 2 s, belongs to a Span that has stopped reading it, and a write
to it may then never end (a blocking write on Windows cannot even be stopped until the device goes).
A host bounds its writes and ends the session then, rather than waiting on them.

**Choosing the port.** A Shimmer3's dock is an FT2232H too, with the same USB ids, so a chooser
filtered on them lists both; on an SR9 the Span's is the second of the two. **A Verisense is on
Nordic's vendor ID too** (its application 520F, its bootloader 521F), and a Span's frame starts
with `$`, 0x24, which a Verisense reads as the header of a write to its operational configuration
(Write, 0x20, with ConfigOper, 0x04). So a host sends nothing to a Nordic port with another product
ID; the TypeScript binding's `SpanSerialLink` refuses to open one (`notASpanPort`). Nor does it
open a port that gives no USB ids: a Span is always on USB, so such a port is not one, and it may
be a Verisense's.

**Finding out what is on a port** (C ABI 42). The library's port probe (`shimmer_host_core_neurolynq_port_probe_*`)
asks before anything else speaks: a host gives it the port's USB ids, opens the port, and feeds it
as it feeds a protocol. On Nordic's vendor ID, and on a port with no ids, it sends the Verisense's
own READ STATUS (`11 00 00`), a read, first, and READ VER (`$`) only once that has gone unanswered
for `SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS`, 600 ms, however short a wait the host asks for. A Verisense reply
that has begun by then, even after a node's power-on frame or a stray byte, keeps `$` from the port.
Behind an FTDI bridge it sends READ VER first; to a Verisense's bootloader (1915:521F) it sends
nothing, and to a Nordic port whose product ID the host does not give, which may be one, it never
sends `$`. It names a Span, a ShimmerGQ or a Verisense NeuroLynQ node by its reply, and a standard
Verisense by its answer to READ STATUS. A host then opens the port again as its role calls for.

**The protocol.** Driven as the dock's is (open, `connect`, every chunk to `receive`, each write
written, `tick` at `next_deadline`, `link_lost` when the port goes). `connect` reads the Span's
version, which must name a Span (hardware 7, firmware identifier 11), and its radio settings. A
port that answers with another device's identity fails the connection at once, and one that
answers nothing fails it after four tries, 8 s. The nodes are reached only through the
Span: each command the host makes to a node is carried by the Span over the radio, and the node's
answer comes back as a radio frame on the same port. How long a command to every node waits for
the answers (`neurolynq_span_set_sweep`) is the window the host has set on its nodes, in ticks of 32768 Hz,
and its highest node address; by default 131 ticks (4 ms, the NeuroLynQ application's) and 50
nodes.

### A NeuroLynQ node's own link (C ABI 42)

A NeuroLynQ node is reached over the radio through a Span, and also over its own link, which is how
a host reads its battery, sets its clock, and reads or writes its radio settings and InfoMem
before a trial. The library's `NodeProtocol` (`shimmer_host_core_neurolynq_node_*`) speaks to it there, with
the dock protocol's `$` frames:

| Node | Its link |
|---|---|
| ShimmerGQ (MSP430; hardware 57, or 56 for the long-range GQ) | Its dock, an FTDI FT2232H, 0403:6010, two ports: the second is the GQ's UART |
| Verisense running NeuroLynQ's node firmware (hardware 61 to 68) | Its own USB port, which keeps the Verisense's application ID, 1915:520F |

**The port's settings:** 115200 baud, 8 data bits, no parity, 1 stop bit, no flow control, with
DTR and RTS asserted, as the GQ's dock is opened. A Verisense node's CDC port ignores the rate.

**A Verisense port is checked before any `$` is sent.** A stock Verisense and a Verisense node have
the same USB ids, and a stock Verisense reads a `$` frame as a write to its operational
configuration. So a host first sends the Verisense's own status read, `11 00 00`, and listens: a
stock Verisense answers it, and the host does not go on; NeuroLynQ's node firmware speaks only the
dock protocol and leaves it unanswered (`verisense-firmware`
`docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md`). The library's port probe (below) makes that check, on a
port with no ids too, and the TypeScript binding's `NodeSerialLink` runs it before the session
speaks: it opens only for a ShimmerGQ or a Verisense node, so a node's power-on frame as the port
opens, a Verisense's bootloader, a Span and a silent port are each told apart. A GQ's dock port
needs no such check, and the probe sends it READ VER first.

**The protocol.** Driven as the Span's is. `connect` reads the node's version, which must name a
node (firmware identifier 9 with one of the hardware versions above), then its MAC, its identity
page and the radio settings InfoMem holds. Another device's identity fails the connection at once;
a request unanswered for 500 ms fails it, since a node on its own link answers at once or not at
all, and no request is sent again. Every later call ends with one result, in the order made.

**Where a ShimmerGQ and a Verisense node differ,** the library says so in the result rather than
hiding it:

- A GQ stores a radio settings write and runs on its old settings until it next starts; a node
  applies them at once. The library reads InfoMem back after a write either way.
- A GQ's live radio settings read as zero until its radio first starts.
- A GQ answers a LED write with two bytes, `CA B0` (the CRC of an empty buffer, with no `$`), where
  a node ACKs; the library reads the LED back.
- A GQ has no bootloader entry over its dock (it answers BAD_CMD), so the library does not send one.
- InfoMem is 512 bytes, read and written in requests of up to 128. The node keeps its own MAC
  (offsets 224 to 229) whatever is written there.
- A GQ keeps its sessions on its SD card, which NeuroLynQ imports from the card; its dock has no
  storage component, so the library sends it no storage call (NOT_SENT).

**A Verisense node's storage** (component 0x0C, verisense-firmware
`docs/VERISENSE_NEUROLYNQ_STORAGE.md` §7) is read over the same link, with calls of its own:

| Call | What it does |
|---|---|
| `neurolynq_node_read_storage_info` | INFO: the store's state, geometry and contents (NEUROLYNQ_NODE_STORAGE_INFO) |
| `neurolynq_node_read_storage_session`, `neurolynq_node_read_storage_files` | One session by its index; a session's files, asked for 40 at a time |
| `neurolynq_node_list_storage` | INFO, then every session and its files |
| `neurolynq_node_read_storage_window` | One READ: a burst of data frames, then an END. The library listens until the END, a gap of 1 s between frames, or the window's budget (5 s plus 1 ms for every 100 bytes), and keeps what came in order however it ended (NEUROLYNQ_NODE_STORAGE_WINDOW). Losses do not fail it; a refusal does |
| `neurolynq_node_read_storage_file` | A file whole: windows of up to 512 KiB, each from the first byte not yet held, until every byte has come. It fails (READ_FAILED) if the node gives another size, or if six windows running bring nothing usable: no data, a CRC-32 the bytes contradict, or a page the node cannot read |
| `neurolynq_node_download_storage` | Every session into NeuroLynQ's Backup tree under a stamp the host gives (`yyyy-MM-dd_HH.mm.ss`, its local time): INFO, refused (REFUSED) in a state a download may not run in; the listing; the plan (NEUROLYNQ_NODE_STORAGE_PLAN), refused for a folder name it cannot lay out; then each file read whole and checked against the plan before its NEUROLYNQ_NODE_STORAGE_FILE, which carries its path below the Backup root and its bytes |
| `neurolynq_node_erase_storage` | ERASE: one session, every session up to one, or all; the node may take 2 s |
| `neurolynq_node_format_storage` | FORMAT, then INFO every 250 ms until the store is past FORMATTING and CHECKING, for up to 120 s; a poll the node misses is made again. NOT_STORED if the store is then in any state but READY. On a node holding stock Verisense data no host has fetched, this destroys it |

A host stages each NEUROLYNQ_NODE_STORAGE_FILE and publishes them only when the download ends COMPLETE; on
any other result it discards what it staged, and the node still holds everything. Erasing is the
host's, once it has published: one `neurolynq_node_erase_storage` (ONE) for each session the download listed,
the empty ones included. Nothing in the library erases on its own.

### The Bluetooth module's update channel (Shimmer3R, BLE)

A Shimmer3R's IF820 takes a new image through Infineon's OTA firmware upgrade service, on the same
BLE connection as the serial service ([the module's update](../docs/SHIMMER3_BLUETOOTH_SESSION.md#the-bluetooth-modules-update-shimmer3r)). A BLE link offers its
**update channel** (`moduleUpdate()`); a Classic link has none. The library decides what is written
when (`shimmer_host_core_if820_update_*`); the channel only reaches the service.

| Service | UUID | Control point (commands in; status out, notify) | Data (write with response) |
|---|---|---|---|
| OTA firmware upgrade | `ae5d1e47-5c13-43a0-8635-82ad38a1381f` | `a3dd50bf-f7a7-4e99-838e-570a086c661b` | `a2e86c7a-d961-4091-b74f-2409e72efe26` |
| The same, for signed images | `c7261110-f425-447a-a1bd-9d7246768bd8` | the same | the same |

Neither is advertised, so Web Bluetooth must name both in `optionalServices` when the device is
chosen, or the page cannot reach them.

| Operation | What it does |
|---|---|
| `open(onStatus)` | Finds either service on the link's connection, its control point and data characteristic, and subscribes to the control point. Completes with which service it found, or fails saying why, and whether it was the link's trouble (worth another try) or a device with no such service (not) |
| `write(toData, bytes)` | Writes with response to the data characteristic, or else the control point, and completes once the module has taken it, or fails |
| `drop()` | Disconnects the device, the serial service with it: the link is lost at the update's asking |
| `reconnect()` | Connects to the same device again and opens the channel as `open` does. Only the channel: the serial service is not reopened |
| `close()` | Unsubscribes, and leaves the connection as it is |

1. **Statuses in order,** one byte each, from `open` until `close` or `drop`. None from a connection
   that was dropped reaches a later one.
2. **Writes one at a time,** each ending once, taken or failed.
3. **One update at a time per device,** in the process. A second channel on the same device fails
   to open until the first has ended, including any reconnect still settling that it gave up on.

### A Verisense (C ABI 20)

A Verisense speaks its own protocol, not LogAndStream. TypeScript has its links and a host over
them (`VerisenseConnection`); the other bindings have the session and no link yet. A host runs
`VerisenseSession` over the unit's BLE link, or the application's USB serial port, as it runs a
protocol:

- every notification, as it arrived, to `receive`;
- each write it gives, in order;
- `tick` at its deadline;
- `link_lost` when the link goes.

Each attempt at a connection is a session of its own, and `VerisenseConnectRetry` says whether to
make another.

A Verisense's link differs from a Shimmer's in these ways:

| | Rule |
|---|---|
| Finding it over BLE | The Nordic UART service, `6e400001-b5a3-f393-e0a9-e50e24dcca9e`: write to `6e400002-…`, notifications on `6e400003-…`. A name starts with `Verisense` unless its production configuration says otherwise, so a chooser offers units by that name or by the service |
| Finding it over USB | The serial port of vendor `0x1915`, product `0x520F`. The bootloader's is `0x521F` and takes no session. DTR is asserted: the firmware sends nothing without it |
| A write | One write is one whole request to the firmware. Never cut a request to the link's size: refuse one that does not fit |
| With or without response | Without, but where the session says with response (a stream's stop) |
| A unit with a passkey | It asks to pair 400 ms after the link opens, and answers nothing until it has. The computer's prompt goes with the link. So on a BLE link that is still up, a host asks again over the same link while a person reads the prompt (TypeScript: for 45 s in all), before it counts the attempt as failed |
| Closing over BLE | Ask the unit to end the link (the disconnect request, `2b 00 00`), then close it. A computer can keep the link up after a program lets it go, and the unit does not advertise meanwhile |
| Closing over USB | Close the port, and do not send that request: the unit would end another host's BLE link |

The queries (`query`, `set_time`; C ABI 51, in every binding) read the status, the clock and the BLE
link's parameters, set the clock, and ask for a faster BLE link. Each runs from READY, one at a time,
and ends with one query result, which carries the reply's payload when it is complete. A query of
STATUS2 measures the battery afresh; STATUS gives it as measured once a connection.

The calibration blob read and written over the link, the MAX86xxx PPG LED test and the debug
commands are the session's operations (`read_calibration`, `write_calibration`,
`max86xxx_led_test`, `debug_command`; C ABI 23, in every binding). A host gets each one's events
among the session's, after its own events of the same call: the blob read, the LED test's failure
with its reason, a debug command's reply and the payload CRC check's failing banks, and one
operation result per operation, which leaves the session's state as it was. One runs at a time,
from READY. The
system reset is complete on its ACK; the device resets when the host closes the link. The LED test's
reason is the one to show an operator: `ppg-comms` means the PPG did not answer, not that its LEDs
are dead, and `unknown` gives no verdict. A calibration write is refused unless the device reports
firmware v2.00.006 or later.

Its firmware update (`VerisenseDfu`) runs over its own channels, which the library names
(`verisense::dfu`) and the host only reaches:

| Where | UUID or ID | What the library writes there |
|---|---|---|
| The DFU service, the application's and the bootloader's | `0000fe59-0000-1000-8000-00805f9b34fb` | |
| The bootloader's control point (write with response; responses notified) | `8ec90001-f315-4f60-9fb8-838830daea50` | Requests (channel CONTROL_POINT) |
| The bootloader's packet characteristic (write without response) | `8ec90002-f315-4f60-9fb8-838830daea50` | An object's bytes (PACKET) |
| The application's buttonless characteristic (write with response; indications on) | `8ec90003-f315-4f60-9fb8-838830daea50` | The buttonless entry's request (BUTTONLESS) |
| The v3 bootloader's USB port | vendor `0x1915`, product `0x521F` (the application's is `0x520F`) | SLIP frames (SERIAL) |

Over BLE, after the buttonless entry the unit reboots into its bootloader, which advertises as
`Verisense-DFU-XXXX` (v3) or `Verisense-BL-XXXX` (v2): the host finds it by name, connects, turns the
control point's notifications on, and starts a `VerisenseDfu` over BLE. Writes go one at a time,
each reported with `written`. `VerisenseDfuAttempts` says whether to connect again and make another
attempt, and when.

TypeScript has a host for it, over a browser's links and any platform's (`updateVerisenseFirmware`,
and `enterVerisenseBootloader` for the buttonless entry); the other bindings have the update alone.
What such a host does around it:

- **It asks about the package before it touches the unit.** Starting a `VerisenseDfu` and dropping its
  steps says whether the package is refused, with nothing sent (`verisensePackageRefusal`).
  It sees the application's two files alone, so the host also refuses a package whose manifest names
  anything but an application, which the TypeScript host does where it is given the manifest.
- **Each attempt is a new link and a new `VerisenseDfu`.** A link that does not open counts as an
  attempt, worth another.
- **A packet write is no longer than the link carries:** the ATT MTU less 3, up to 244 bytes. Where the
  platform does not say, as Web Bluetooth does not, 20 bytes, which every link carries.
- **Once the update is complete it leaves the link up** until the unit drops it, for up to 5 s, then
  closes it. The bootloader answers before it has written down that the image is to be installed.

What a host does around the link is named by the library too, so that every host does it the same
(`verisense::identity` and `verisense::file_names`; C ABI 23, in every binding as
`VerisenseUtilities`). Finding a unit by its advertised name, `<prefix>-<passkey ID>-<ID>`: the
name split into its parts and built back, and the MAC ID at its end. Pairing: the PIN a unit with no
passkey set pairs with, from its ID, and the fixed passkey of passkey ID `01`. Writing what it
syncs, which stays the host's: the names of a synced binary file, a calibration blob and a parsed
CSV file, by the time the host passes (the device's clock, to name them by local time), the
trial, participant and sensor folders they go in, which refuse a path separator, and a duplicate's
` (n)` suffix.

Its factory test report is run by the session (`run_factory_test_report`; C ABI 23, in every
binding). A host gives it the device's own hardware version, as the
production configuration reports it, since the firmware takes the board from the request, and the
quiet period, 120 s unless it has a reason for another. The quiet period is counted from the last
bytes received, so a host sets no limit of its own on the whole report: a long one that keeps
printing runs to its end. The text comes as the device prints it, for a host to show as it goes,
then whole with the result, to read with `FactoryTestReport`, as a Verisense's. A report given up
has had the device told to stop before its result comes, and the session takes the next request
only after that result. That can take half a minute, as the device ends the group of tests it is in
first, so a host says that it is stopping.

## The session

One device on one link. It drives the protocol as every host does: each chunk from the link to
`receive`, each of the protocol's writes to the link in order, `tick` when the next deadline is due
(within 20 ms), with the two clocks (a monotonic one for the timeouts, the wall clock for the
device's clock and each sample's PC time).

**Opening** opens the link and runs the handshake, and completes once the device is READY, or fails:
the link did not open, the protocol failed (an unsupported device, an unanswered command), or no
READY within 30 s.

**Each command completes when it is done,** with its result:

| Command | Completes | With |
|---|---|---|
| Start streaming, stop streaming | STREAMING; READY | |
| Set the sampling rate, write a configuration, write the ExG registers, write a calibration, write a calibration dump (C ABI 26) | The write's result | Complete, the sampling rate afterwards, the message. A write refused unsent (a dump the firmware would not take whole, or a release without the dump) completes at once, not complete. Afterwards the calibration dump, the inquiry reply and the status bytes the protocol read are its queries (C ABI 26) |
| Start logging, stop logging | The device's answer | Complete, the message. While streaming too: the protocol sends the command at once and takes its ACK from between two packets, and the stream goes on |
| Start streaming and logging, stop streaming and logging | STREAMING; READY, or from READY the device's answer | Stopped from READY, as stop logging: complete, the message. In each binding's protocol (C ABI 19), and a command of the TypeScript session (C ABI 26): a start or stop the library refuses unsent fails at once, with its words |
| Data-rate test | Its result | The figures (bytes, KiB/s, packets, missing, dropped, complete) and the message |
| Factory test, with its suite | Its result | Complete, the outcome, the suite, the verdict, the failure mask, and the report. The device's status is read first (C ABI 19): a device that is sensing is not sent the test, which ends refused. The report is read test by test with `FactoryTestReport`. From C ABI 27 the report's parts are handed over as they come (TypeScript, Python, C#, Dart), and in TypeScript a signal stops the wait at once, the session staying FACTORY_TESTING until the device's report ends, which `whenFactoryTestIdle` awaits |
| Read the Bluetooth module's version; toggle the red LED; update the SD log configuration | The device's answer | The version text; complete and the message |
| Read the battery; read the status | The reply | Battery; device status |
| Read the clock; set the clock, to now or (C ABI 27) to a given time | The reply; the write | The device's time in ms since the epoch; nothing |
| Ask for the inquiry again; read the calibration dump again (C ABI 27) | Its result, once READY again | The inquiry reply; the dump. Fails with the result's message if it is not complete (a dump erased, or none on the firmware) |
| The SD card: free space, list a folder (from an entry), a file's details, delete | Its result | The SD result: complete, the command, the status, the figures, the entries, the message |
| The SD card: every entry of a folder | The last listing | The entries; fails with a listing's message if one is not complete |
| The SD card: download a file, from an offset | Its result, once READY again | The SD result; and each verified run of bytes, with its offset, handed over as it comes |
| The SD card: abort the download | At once | Nothing: the download completes, not complete |
| The names: read, write (read back), restore the stock names | Its result | The names result: complete, the command, whether the record is valid, the message; the record is the protocol's |
| The reboot on disconnect: arm or disarm | The device's answer | Complete and the message |
| The Bluetooth module's update, with an image | Its result | Complete, cancelled, transient, the module's status, the message, the bytes, the CRC-32, the chunk size, the service, the time taken; progress and what it is doing, as it goes |
| Close | The link closed | Stops a stream first, then tells the protocol the link is lost and closes it |

A command completes within 10 s, or fails. The writes take longer: each completes within 20 s, being
written, read back and taken in. The data-rate test completes within its duration and 10 s, the
factory test within its suite's time (90, 45, 60 or 120 s) and 10 s, and the SD card's free space
within 30 s. A download has no time limit of the session's own: the protocol ends every one (a
stalled window asked for again, three times in a row at most). An SD result that is not complete is
a result, not a failure: its message says why. Commands
go one at a time, but for battery and status reads, which may be asked while streaming.

**The Bluetooth module's update** runs the library's update over the link's update channel.
- **Before it starts.** It is refused before anything is sent, unless:
  - the session is READY with nothing under way;
  - the device is a Shimmer3R on LogAndStream v1.01.022 or later (`shimmer_host_core_if820_unsupported` says why not, and `_if820_unsupported_reason` gives the reason as a code; for a test build's image, LogAndStream v1.01.027 or later, and `_if820_unsupported_for` and `_if820_unsupported_reason_for`);
  - the link has an update channel.
- **While it runs:**
  - every other command fails, saying the update is running, a stream's start among them;
  - each of the library's steps goes to the channel, and each write's end, each status and the
    channel's loss go back to the library;
  - the library is ticked at its deadlines;
  - a cancel reaches the library, which ABORTs before VERIFY and runs to the end after it.
- **Its result is a result,** complete or not, as an SD result is. It has no time limit of the
  session's own, since the library bounds every step.
- **The session ends after it** once the update has dropped the link (a link that stalled on large
  writes), or once the module has taken the image (it restarts, which drops the link). The session's
  end says why. A new session sees the new module: on v1.01.022 the MCU reboots and reads the module's
  version again.

**It fails one way.** A command that cannot finish fails with the binding's session error, saying
why: the link was lost, the protocol failed, or it took too long. Once the link is lost or the
protocol has failed, every command fails; close the session.

**What it reports as it goes:** every sample (a value per channel, in the order of the channels),
every event (states, errors, what was discarded, battery and status replies, results), and once, the
end, with why: the link lost or the protocol failed, not a `close()`.

**What it can be asked at any time:** the state, the sampling rate, the channels, the configuration
bytes the device holds, the device's identity (hardware, firmware, expansion board), its MAC address,
its calibrations (each sensor and range: the calibration in force and the defaults), and a
configuration to edit (`Configuration`).

### The bytes the firmware rewrites on a write (C ABI 34)

`config_rewritten_range_count` and `config_rewritten_range_start`, `_length` and `_mask` list the
configuration bytes the firmware rewrites on a write (the Bluetooth MAC at 224, 6 bytes; the SD
configuration-file flag at 230, bit 0), so a read-back comparison ignores exactly those. Every binding has
them: `configRewrittenRanges`. The dock has no such calls. The calibration dump as bytes, to save as a
`.bin` and write back, is `calibration_dump` and `write_calibration_dump` (C ABI 26, above).

### What a host shows beside a configuration (C ABI 34)

Four views of a `Configuration`, for a form that says why: `config_sensor_unavailable` (why a sensor cannot
be turned on: the board does not carry it, with the boards that do and this one named; the hardware has no
such part; the release has no command that writes it; a sensor that conflicts with one on is *not* held,
turning it on turns the other off); `config_exg_mode_count`, `_label`, `_sensor`, `config_exg_mode` and
`config_set_exg_mode` (the ExG modes a board has as a picker's choices, and the mode the chips are in,
-1 for none; setting one sets the Java driver's registers for its sensor and turns the others off, so two
are never on together, held to `tests/data/java_config_sensors.txt`); `config_rate_row_count` and
`config_rate_row` (each enabled gyroscope, wide-range accelerometer and magnetometer: its rate in hertz and
whether it takes a sample at least as often as the stream's; `config_problem` says the same where a slower
one is a fault); and `config_setting_gate` (why `button_mode`, `log_triggers` and `ttl_input`, or
`audio_mode` and `sound_level`, are held until the device has said it has them, why audio is out on a
Shimmer3, why `log_triggers` is held, and not listed, while `button_mode` is "As before", and `tcxo`, which the
firmware clears on every write, always). Every binding has them:
`sensorUnavailable`, `exgModes`, `exgMode`, `setExgMode`, `rateRows`, `settingGate`.

### C ABI 47: an ExG bank set in the edit, and three things a host reads

- **`logandstream_config_set_exg_registers`** replaces one ExG chip's ten register bytes in the
  configuration under edit (`setExgRegisters`). A host that sets a bank its user typed calls this.
  It does not make a new configuration from the edit's bytes: that loses the calibrations the
  device's dump gave for the ranges not in use, and the button mode the device was read in
  (`docs/SHIMMER3_CONFIGURATION.md`, "An ExG register bank set by hand").
- **`if820_crc32`** is the CRC-32 the module update's VERIFY carries, to check a downloaded image
  against the CRC its source gives (`if820Crc32`).
- **`if820_unsupported_reason`** is why a module may not be updated, as a code
  (`SHIMMER_IF820_REASON_*`; `if820UnsupportedReason`). A host offers a firmware update where the
  reason is NOT_LOGANDSTREAM or FIRMWARE_TOO_OLD.
- **`logandstream_names_platform` and `logandstream_dock_names_platform`** give the platform that
  wrote the name record last read (`SHIMMER_LOGANDSTREAM_NAME_PLATFORM_*`; `namesPlatform`).

### C ABI 48: an Infineon test build's image, and the module's label

- **`logandstream_bluetooth_module_label` and `logandstream_dock_bluetooth_module_label`** name the
  Bluetooth module from `read_bluetooth_module_version`'s text the way every app shows it:
  `IF820 v1.4.18.18 test_249`, `RN4678 v1.23` (`bluetoothModuleLabel`). A host shows this, not the
  text, which is long and differs between modules (`docs/SHIMMER3_BLUETOOTH_SESSION.md`, "The
  module's label").
- **`if820_module_build`** reads the Infineon test build the module runs (`if820ModuleBuild`).
- **`if820_update_offered`** says whether an image is an update for the module, from its version,
  its build and the builds of its own version it replaces (`if820UpdateOffered`). A host that
  offers test builds lists, beside each image, the builds it replaces. **`if820_update_installed`**
  says when the module runs it (`if820UpdateInstalled`): a host checks this once an update has run,
  where it compared versions before.
- **`if820_unsupported_reason_for` and `if820_unsupported_for`** refuse a test build's image to a
  Shimmer3R before LogAndStream v1.01.027 (`SHIMMER_IF820_REASON_BUILD_NOT_REPORTED`), which a
  firmware update mends.

### C ABI 49: a docked unit's calibrations, given by the host

- **`logandstream_config_apply_calibration_dump`** gives a configuration the card's calibration
  file, or a GET_CALIB_DUMP reply, and says how many records it took: 0 for bytes that are not this
  kind of device's dump (`applyCalibrationDump`). The blocks for the ranges in use take the file's
  records, as Consensys's configuration does; a range change then writes the unit's own
  calibration for the new range.
- **`logandstream_config_set_calibration_for_range`** holds a calibration typed for any range the
  device has, dated with the host's clock in milliseconds since 1970 (`setCalibrationForRange`).
  The range in use takes it at once; another range, when it is changed to. A file given later does
  not replace it.
- **`logandstream_config_calibration_dump`** gives the dump to write to the card after a docked
  configuration write: the file's records, with the calibrations typed since in their place
  (`calibrationDump`). None until a file was given. A record the file holds for a sensor or range the
  configuration has no calibration for is in it unchanged, where the dump Consensys writes leaves
  it out. `docs/SHIMMER3_CONFIGURATION.md` says which records those are and what the unit does
  without them.
- A Shimmer3's LSM303DLHC mag block holds the calibration of the mag range set, as the firmware
  files it; the Java driver files range 1's there whatever the range. A calibration typed for this
  mag goes to its own range, and a mag range change writes the new range's calibration into the
  block.

The USB link (above) says when a host calls them. Every binding has them, in its own naming:
`applyCalibrationDump`, `setCalibrationForRange` and `calibrationDump` (Java's `getCalibrationDump`,
C#'s `CalibrationDump` property, Python's `apply_calibration_dump`, `set_calibration_for_range` and
`calibration_dump`). The Java, Python and TypeScript Capture apps use them (`CAPTURE.md`).

### Reconnecting after a lost link (C ABI 33)

A link is not reopened, so a session that ends because its link was lost stays ended. Reconnecting
means a new link to the same device, and a new session on it. The core says when and what
(`src/common/reconnect.rs`, DEV-1484), and from C ABI 33 the C ABI does too: a `ShimmerReconnector`
(`reconnector_*`) and `plan_stream_resume`, in the header's "Reconnecting after a lost link (ABI
33)". In TypeScript, `ReconnectingSession` does it over `ShimmerSession`, each try on a link from
the application's factory (`bindings/typescript/README.md`). A session that offers it does this:

- **It is optional, and off unless asked for.** Only a loss counts, never `close()`: the device out
  of range, switched off, the port gone. A host that needs the device to drop the link (a reboot,
  the Bluetooth module's update) leaves it off for that loss.
- **A new link to the same device, with no picker:** over BLE the platform's id for it, over
  Classic the same serial port, reopened.
- **The tries follow the core's `Reconnector`:** the first 1 s after the loss, then 2, 4, 8 and at
  most 15 s apart, each allowed 30 s, until one opens or the application cancels. A try that
  overruns is abandoned and its link closed, and so is one that opens after being abandoned.
- **Once open, the session puts back what was running,** as `plan_stream_resume` says. The firmware
  stops the stream on a lost link and leaves an SD log running, so the session reads the status
  and starts the stream, and starts the log too only if the status says it ended.
- **Samples the device sent while the link was down are lost;** only an SD log has them.
- **A recording to a file closed with the link,** whole. An app that was recording goes on in a new
  file once the stream is back; one that cannot ask for a file without a click (a browser's picker)
  holds it and saves it at the end.

### The clock drift (C ABI 50)

How fast a device's clock runs against the host's, measured over one link. The core fits it
(`src/common/clock_drift.rs`, DEV-1833), and from C ABI 50 the C ABI does too: a
`ShimmerClockDrift` (`clock_drift_*`), in the header's "The clock drift (ABI 50)". Every binding
wraps it as `ClockDriftMonitor`. A host that offers the measurement does this:

- **It reads the device's clock on a timer** while the link is READY, and gives each reading to
  `add`: its own wall clock at the middle of the read's round trip, the device's clock, the round
  trip, and its monotonic clock. A read that fails, or that another command is in the way of, is
  skipped, not given.
- **It shows the fit** (`ppm`, none until two readings) with the time it spans
  (`elapsedMinutes`), the number of readings, and both step counts.
- **It says so when `add` reports a step.** A host step starts the fit again, so the figure goes
  blank until the next reading. A device step stays in the fit and makes it wrong until the host
  starts again; the count is the warning.
- **It calls `rebaseline` whenever it writes the device's clock,** by a button or by the
  library's own set in the handshake of a reconnect. `reset` starts a new measurement.
- **It saves the readings from `csvRows`,** with rows that say what the file came from: the
  device, the link, the firmware, the fit and the step counts.

The Capture apps measure a drift with code of their own (`CAPTURE.md`), written before the core
had the monitor.

## Where each binding stands

| Binding | Link | Session |
|---|---|---|
| TypeScript | `Link` meets it: `BleLink` (Web Bluetooth, with the update channel), `SerialLink` (Web Serial), `UsbSerialLink` (Web Serial, the USB link, and both of a base's ports, `requestSmartDockPort`), `TraceSensor` (with a recorded update channel; on USB, the dock traces; as a base, the smart dock traces). A Verisense's: `VerisenseBleLink` (Web Bluetooth) and `VerisenseUsbLink` (Web Serial) | `ShimmerSession` meets it (opening is `start()`); over USB, `DockSession` runs `DockProtocol` the same way, and `SmartDockSession` a base's `SmartDockProtocol`. `ReconnectingSession` reconnects a lost link (C ABI 33), a new `ShimmerSession` on each try's link (`bleLinkFactory` over Web Bluetooth), tested against the recorded sensor, not yet on a device. `VerisenseConnection` runs `VerisenseSession` |
| Python | `BleLink` meets it (with the update channel), and `SerialLink` (Classic) and `UsbSerialLink` (the USB link) in `shimmer_host_core.serial`, through pyserial, as an informal shape: to be a named `typing.Protocol`. The trace link is in the tests, on the package's `TraceSensor` | `Session` meets it, as blocking calls (`Session.ble`, `Session.serial`); over USB, `DockSession` runs `DockProtocol` the same way (`DockSession.usb`), tested against the dock traces, not yet on a device; the capture example's `DockDeviceSession` runs it in the app |
| Java | The update's handle (`If820Update`) and `DockProtocol`, but no link to run them over. `LogAndStreamSession.Transport` only writes: the application opens the link, passes bytes in (`onBytes`) and reports a loss (`onLinkLost`). To become a link with `open` and `close`. Java Shimmer Capture (`examples/capture`) has a `Link` with `open` and `close`: a serial port (Bluetooth Classic, or the USB link) over the shared `SerialLink`, and the recorded sensor (on USB, the dock traces): to move into the binding | Commands return nothing; results come only as events. To return futures with their results. Java Shimmer Capture's own `Session` waits for each command's result, and runs `DockProtocol` the same way over USB: the shape to move into the binding |
| Android | `GattLink` is in the example app, not the AAR: to move into the AAR as its BLE link | Java's |
| Swift | `BleLink` meets it (with the update channel), but the `Link` protocol is in the Capture example (`CaptureKit`): to move into the package, with the Classic link (macOS) and the recorded sensor. `DockProtocol` is in the package; the USB link is to come | None in the package; Capture's `DeviceSession` and the HIL's `Host` are two hosts. To be one `Session`, with async/await |
| C# | `ILink` meets it (with `IUpdateChannel`): `BleLink` (with the update channel) over any GATT, Windows' own through `WinRtBle` (`ShimmerResearch.HostCore.Ble`); `SerialLink` (Bluetooth Classic, a serial port; or any stream); `RecordedSensor` (with a recorded update channel). `DockProtocol` is in the package; the USB link is to come | `ShimmerSession` meets it, with async/await (opening is `OpenAsync()`) |
| Dart (Flutter) | `Link` meets it: `BleLink` (`dart/ble`, over universal_ble, with the update channel), `TraceSensor` (with a recorded update channel). No Classic link yet. The dock (`DockProtocol`, C ABI 17) and the bases (`SmartDockProtocol`, C ABI 18) are in; a USB link and a dock session are to come | `ShimmerSession` meets it, with futures (opening is `start()`) |
| React Native | `BlePlxLink` meets it (react-native-ble-plx, with the update channel): the TypeScript binding's shared link (`typescript/src/gatt.ts`), which `BleLink` runs too, over ble-plx; not yet run against a unit (`typescript/REACT_NATIVE.md`, S2) | TypeScript's |

Bringing a binding to this contract is its own change, with its own tests: a link against the rules
above (a byte at a time in, a write cut to the MTU out, `onLost` once and never after `close()`), and
the session's commands against the recorded sensor, as `CAPTURE.md`'s check does through each app.
