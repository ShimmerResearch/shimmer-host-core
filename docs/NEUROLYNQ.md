# NeuroLynQ

NeuroLynQ is a multi-node system. A host polls its nodes over an IEEE 802.15.4 radio through the
**Span**, a USB radio dongle. A **node** is a ShimmerGQ, or a Verisense running NeuroLynQ's node
firmware. Each node logs to its own storage, which a host reads back over the node's own link: a
ShimmerGQ in its dock, or a Verisense node over USB.

The library speaks to both, and makes the decisions the NeuroLynQ desktop application makes when a
trial starts. It is built the way the rest of the library is: I/O-free state machines behind the C
ABI, held to bytes captured from real Spans and nodes, with conformance traces the bindings
replay. The code is `src/neurolynq/`.

| Piece | What a host gets | Where |
|---|---|---|
| [The Span](#the-span) (`SpanProtocol`) | The Span identified; its radio settings read, written and read back; a spectrum scan; a command sent to one node or to every node; the nodes' readings and statuses | C ABI 41, every binding |
| [A node over its own link](#a-node-over-its-own-link) (`NodeProtocol`) | A docked ShimmerGQ or a Verisense node over USB: its identity, battery and clock, its InfoMem, its radio settings, its LED, and a Verisense node's bootloader | C ABI 42, TypeScript |
| [A node's storage](#a-nodes-storage) | A Verisense node's sessions listed, read, downloaded into NeuroLynQ's Backup tree and erased, and its store formatted | C ABI 42, TypeScript |
| [The Backup tree](#downloading-into-the-backup-tree) (`NodeBackupPlan`, `check_gq_file`) | Where each downloaded file goes, and the checks it passes before it is published there | C ABI 42, TypeScript |
| [A trial's plan](#planning-a-trial) | The band surveyed, each Span given a quiet channel, and the nodes dealt across the Spans and numbered into their reply slots | C ABI 42, TypeScript |
| [The port probe](#the-port-probe) (`PortProbe`) | What is at the other end of a serial port: a Span, a node, a Verisense, a Verisense's bootloader, or nothing | C ABI 42, TypeScript |

The Span and the nodes all speak the dock protocol's `$` framing over their wired links: the same
CRC, commands and error replies a Shimmer3R speaks over USB-C ([SHIMMER3_DOCKS.md](SHIMMER3_DOCKS.md)).
So they reuse the library's dock framing (`src/common/frame.rs`) rather than a framing of their own. How a
host finds and opens each link is in [bindings/HOST.md](../bindings/HOST.md#a-neurolynq-spans-link-c-abi-41).

## The references

- **The firmware is the authority** for what is on the air and on each port: the SR9 Span
  (`SR9_SPAN/`) and the ShimmerGQ node (`SR56_GQ_802154/`) in shimmerGQ-firmware, and the
  nRF52840 Span (`SR9_SPAN_NRF52840/`) and the Verisense node (`ASM_NeuroLynQ/`) in
  verisense-firmware. Its NeuroLynQ documents are the
  [architecture](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_ARCHITECTURE.md),
  [radio protocol](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_RADIO_PROTOCOL.md),
  [dock protocol](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md)
  and [storage](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_STORAGE.md)
  documents. Both repositories are private.
- **The NeuroLynQ desktop application's Java** is the reference for what a host does with those
  bytes. Its Span driver (`SpanComms`, `CommsProtocolWiredSpan`, `Span`, `AmCommandDetails`) sets
  the order and timing of requests, and its `SpanManager` chooses channels and pairs nodes. Where
  it and the firmware disagree, the code's documentation says which the library follows.

## The Span

The Span is the dongle that carries a host's commands to the nodes, and their answers back. There
are two kinds, which speak the same bytes: the SR9, behind an FTDI FT2232H (its second port; the
first is its bootloader's), and the nRF52840 Span, with one USB port. The host speaks to either at
230400 baud, 8N1, with RTS on and DTR off. Its own commands are the dock protocol's component
RADIO_802154 (0x09). The code is `src/neurolynq/span.rs` (`SpanProtocol`) and
`src/neurolynq/radio.rs` (the radio's bytes).

`connect` reads the Span's version, which must name a Span (hardware 7, firmware identifier 11),
then its settings: the channel, group, address and window. Then, from READY:

- **To the Span itself:** `read_settings`, `write_settings` and `spectrum_scan`. The Span applies a
  settings write at once and stores it, and the library reads it back (NOT_APPLIED if they differ;
  a channel outside 11 to 26 is not sent). A scan gives 86 readings in dBm, from 2400 MHz in 1 MHz
  steps.
- **To the nodes:** radio commands, which the Span sends on the air (SEND_RAW_CMD) and answers on
  its port only to refuse one (BAD_CRC for a frame damaged on the way). They are `request_data`
  (GET_DATA), `request_status` (GET_STATUS), `start_recording`, `stop_recording` and `stop_all`
  (STARTSTOP), `test_command` (TEST_COMMAND), `sync` (SYNC, the host's time) and `send` (any
  payload, 1 to 116 bytes, what both Spans' radio transmit buffers hold). Each goes to one node, by
  its address, or to every node (0xFFFF). The Span's own address, 0x0000, is not sent.

One request is in flight at a time. Calls made meanwhile wait their turn, and each call ends with
exactly one NEUROLYNQ_SPAN_RESULT, in the order made. What ends a request:

- **A request to the Span:** its reply, or 2000 ms without one, after which it is sent again up to
  three times, as the Java driver does.
- **A command to one node:** the node's answer, or UNANSWERED 2000 ms on. It is never sent again,
  as the Java driver never resends a command to a node. A node answers SYNC only while recording
  with time sync on.
- **`send` to one node,** whose answer the library cannot know: 100 ms after it is written, or
  sooner with the Span's refusal. The next request waits for it, so that a refusal is not taken
  for that request's reply.
- **A command to every node:** the sweep, the time the nodes' reply slots take. A node answers a
  broadcast in its slot, `(low byte of its address - 1) x window` after it, the window in ticks of
  the 32768 Hz slot clock. By default that is 50 slots of 131 ticks, 200 ms; `set_sweep` sets the
  window the nodes hold and the highest address. The result counts the nodes that answered.

The nodes' answers are events as they come. NEUROLYNQ_NODE_DATA is a reading: the GSR range and ADC value,
and the heart rate. NEUROLYNQ_NODE_STATUS is a status, with the node's battery and the space its storage uses
(`used_kib`). NEUROLYNQ_RADIO_FRAME is any other frame. Each carries the frame's addresses, its RSSI and
when it arrived, on both clocks. A frame addressed to another node is DISCARDED, as the Java driver
drops it. A frame whose CRC fails is dropped and counted, and does not end the request in flight,
since its reply may yet come. NEUROLYNQ_POWER_ON_RESET says the Span restarted, holding the settings it
stored.

A call before READY, or with an argument the Span or the nodes do not take, ends NOT_SENT and sends
nothing. The session goes on, so a host's polling cannot fail the link over a race.

**A Span firmware fault to know of** (DEV-1728). A BL654 (nRF52840) Span applied a live settings
write, then stopped reading its port at the next radio frame addressed to it. A power cycle
recovers it, with the new settings kept. Its port then stops taking writes rather than failing
them, so the TypeScript `SpanSession` ends once the port has not taken a write within 2 s.

*Added in C ABI 41 (DEV-1726), in every binding: TypeScript (`SpanProtocol`, made by
`new SpanProtocol(lib)` from `@shimmerresearch/host-core/neurolynq`, and `SpanSession`), and Java
and Android, Python, C#, Swift and Dart (`SpanProtocol`). Tests:
`tests/neurolynq/span.rs` holds it to bytes captured from a Span and its nodes, and writes 8
traces. Both kinds of Span have been driven live through TypeScript
([run](../bindings/test-runs/2026-12-10-windows11-laptop-span-session.md)), and an SR9 has polled a
logging Verisense node through Python
([run](../bindings/test-runs/2026-12-11-windows11-laptop-node-storage-on-a-unit.md)).*

## A node over its own link

A node is reached over the radio through a Span, and also over its own link, which is how a host
sets it up and reads its storage. The link is a ShimmerGQ in its dock (the dock's FT2232H, second
port, at 115200 baud, 8N1, DTR and RTS on), or a Verisense node over its own USB port. Both answer
one command set, so one object serves both and says where they differ. The ShimmerGQ's firmware is
the reference for the bytes, and the node firmware's
[dock protocol](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md)
for a node. The code is `src/neurolynq/node.rs` (`NodeProtocol`).

`connect` reads the node's version, which must be firmware identifier 9 with a ShimmerGQ's hardware
(57, or 56 for the long-range GQ) or a Verisense's (61 to 68). Then it reads the MAC, the identity
page, and the radio settings stored in InfoMem at 0x0100. From READY:

- **`read_battery`**, **`read_real_time_clock`**, **`set_real_time_clock`** and
  **`read_clock_set_time`**.
- **`read_infomem`** and **`write_infomem`**: offsets 0 to 511, in requests of up to 128 bytes. The
  node keeps its own MAC (bytes 224 to 229) whatever is written.
- **`read_radio_settings`** (what InfoMem holds), **`read_live_radio_settings`** (the radio's own)
  and **`write_radio_settings`**, which reads InfoMem back (NOT_STORED if it differs). A channel
  outside 11 to 26, and the addresses 0x0000 and 0xFFFF, are not sent.
- **`set_led`**: hold the LED off or on, or release it, then read it back.
- **`enter_bootloader`**: a Verisense node restarts into its bootloader, and the link goes with it.

Each request waits 500 ms for its reply and is never sent again, as the dock protocol's. A frame
whose CRC fails while a reply is awaited ends the request DAMAGED_REPLY. Every call but `connect`
ends with one NEUROLYNQ_NODE_RESULT, in the order made, with the Span's rules for NOT_SENT.

**Where a ShimmerGQ differs from a Verisense node:**

- **A radio settings write** is stored, but a GQ runs on its old settings until it next starts. The
  result says so.
- **The live radio settings** of a GQ are all zero until its radio first starts. A GQ docked since
  it was powered never starts it. After a write, they are the old ones.
- **An LED write** gets an ACK from a node. A GQ answers with the two bytes `CA B0` (the CRC of an
  empty reply, with no `$`), which is taken as its reply.
- **The bootloader:** a GQ has no command for it over its dock, so the call is NOT_SENT.
- **The power-on notice** comes from a GQ as it starts, if it is docked then, and from a node once
  as its port is opened. Either is a NEUROLYNQ_POWER_ON_RESET whenever it comes.

*Added in C ABI 42 (DEV-1726), in TypeScript (`NodeProtocol`, made by `new NodeProtocol(lib)` from
`@shimmerresearch/host-core/neurolynq`, and `NodeSession`). Tests: `tests/neurolynq/node.rs` holds
it to bytes captured from a docked ShimmerGQ.
Its traces are staged ([TESTING.md](TESTING.md#staged-traces)). Run on a docked ShimmerGQ
([run](../bindings/test-runs/2026-12-10-windows11-laptop-node-session.md)) and on two Verisense
nodes ([run](../bindings/test-runs/2026-12-11-windows11-laptop-node-storage-on-a-unit.md)).*

## A node's storage

A Verisense node keeps the sessions it logs in its own storage, as the files a ShimmerGQ writes to
its SD card. A host reads them over the node's link, through the storage component (0x0C) that §7
of the node firmware's
[storage document](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_STORAGE.md)
specifies. A ShimmerGQ keeps its sessions on its SD card, which NeuroLynQ imports from the card,
and its dock has no storage component. So every one of these calls is NOT_SENT to a GQ. The code is
`src/neurolynq/storage.rs` (the bytes) and `src/neurolynq/node/storage_job.rs` (the calls).

- **`read_storage_info`**: the store's state, geometry and contents. A host reads it first.
- **`read_storage_session`**: one session by its index, oldest first. Its handle, which the other
  calls take, stays the same across reboots.
- **`read_storage_files`**: a session's files and their sizes, asked for 40 at a time.
- **`list_storage`**: INFO, then every session and its files.
- **`read_storage_window`**: one READ. The node answers with a burst of data frames, each with its
  place in the file and its own CRC, then one END with the count and CRC-32 of what it sent.
- **`read_storage_file`**: a file whole, window by window.
- **`download_storage`**: every session into NeuroLynQ's Backup tree ([below](#downloading-into-the-backup-tree)).
- **`erase_storage`**: one session, every session up to one, or all of them. The node may take
  2000 ms, and refuses a session open for logging.
- **`format_storage`**: a quick or full format, then INFO every 250 ms until it is done, or
  UNANSWERED after 120 s. A poll the node misses, busy erasing, is made again. A format ends
  NOT_STORED unless the store is then READY. On a node holding stock Verisense data no host has
  fetched, a format destroys that data.

**How a file is read.** A window is up to 512 KiB. The host listens until its END, a gap of 1000 ms
between frames, or the window's budget: 5000 ms, plus 1 ms for every 100 bytes asked for.
The bytes that came in order are kept however the burst ended. The next window asks from the first
byte not yet held, so a lost frame costs only a re-read. A window whose END counts every byte that
came but whose CRC-32 is not theirs is thrown away whole. The bytes before a gap are kept on each
frame's own CRC-16 alone: the END's CRC-32 covers everything the node sent, which that window does
not hold, so only a window that arrives whole is checked end to end. A downloaded file is checked
again against its own header and blocks before it is published. Reading stops with READ_FAILED
if the END gives another size than the listing did, or if six windows in a row bring nothing
usable. The result says which: no data, a CRC-32 that never agreed, or a page the node could not
read. While the node logs, it refuses to list or read.

*Added in C ABI 42 (DEV-1726), in TypeScript (`NodeSession`). Tests:
`tests/neurolynq/storage.rs` (the bytes) and `tests/neurolynq/node_storage.rs` (the calls), against
a node scripted after the firmware's codec. Run on two Verisense nodes: a session logged on one,
then listed, downloaded into the Backup tree and erased
([run](../bindings/test-runs/2026-12-11-windows11-laptop-node-storage-on-a-unit.md)).*

## Downloading into the Backup tree

NeuroLynQ imports a ShimmerGQ's sessions from its SD card, and the same tree from its Backup folder,
laid out as Consensys lays out a download:

```text
<Backup>/<yyyy-MM-dd_HH.mm.ss>/<mac>/data/<trialName>_<configTime>/<shimmerName>-<NNN>/<NNN>
```

A node stores everything from the trial folder down and names it as a GQ would. The host adds the
stamp, in its local time, and the MAC folder: twelve lower-case hex digits, which must match the
node's MAC. So a download lands where NeuroLynQ's importer already looks.

A download runs in four steps, so that a failure anywhere before the last leaves nothing in the
Backup tree and erases nothing on the node:

1. **Refuse a state** the store cannot be downloaded in (`neurolynq_node_storage_refusal`): stock Verisense
   data, logging, formatting or checking, the orphaned flag, or any state but READY and
   UNFORMATTED. Then list every session and plan where each file goes (`NodeBackupPlan`). The
   listing is checked first: FILES numbers each entry from the first asked for, and a closed
   session's files are as many, and as many bytes, as SESSION gave. The plan refuses a stamp that
   is not one folder's name, and a folder name that could climb out of the Backup tree, is longer
   than a node's 24 bytes, or that NeuroLynQ would split wrongly. It refuses two files that would
   be written to one path too, without regard to case, as on Windows and macOS.
2. **Stage** every file, read whole.
3. **Verify** each file against its own header, the device it came off, and the trial and session
   it was listed under. One file wrong and nothing is published.
4. **Publish** the staged tree at once, so an importer never walks a half-written session. Only then
   may the host erase the sessions it published, one at a time, the empty ones included.

**The file check** (`check_gq_file`, `src/neurolynq/gq_file.rs`) refuses a file NeuroLynQ's
importer would misread. It reads the GQ format from the bytes alone: a 256-byte header, then
512-byte blocks of records. With time sync on, each block starts with a 9-byte sync field. A
problem is any of these:

- a MAC that is not the device's, or a header that contradicts itself;
- no record size, no whole block, or bytes past the last whole block;
- a sync field whose sign byte is not 0 or 1;
- a first record more than a second after the header's initial timestamp;
- a record stamped the same as the one before, or more than half the 24-bit range after it. The
  importer reads such a step back as a wrap, and adds 512 s to everything after it. The first ten
  such records are named, and the rest counted in one problem.

A node's record size follows from its header: 5 bytes for an SR61, which logs GSR, and 9, 12 or 15
for an SR68, which adds a 24-bit count per PPG channel and the heart rate. A ShimmerGQ's own files
carry channels the library does not model, so the caller gives their record size (13 for GSR, ECG
and the heart rate). A node's records are decoded too, column by column: the timestamp, the GSR
word, the heart rate and each PPG channel.

*Added in C ABI 42 (DEV-1726), in TypeScript (`planNodeBackup`, `verifyNodeBackupFile`,
`checkGqFile`). Tests: `tests/neurolynq/backup.rs` and `tests/neurolynq/gq_file.rs`, against golden
files from the firmware's own writer and a ShimmerGQ's real one; `tests/ffi/neurolynq_files.rs`
through the C ABI.*

## Planning a trial

When a trial starts, the NeuroLynQ desktop application surveys the band, gives each Span a quiet
channel, and deals the nodes across the Spans. The library makes the same plan, so every host gets
the trial the application would. Nothing is sent: the host feeds in what its Spans reported. The
code is `src/neurolynq/channels.rs`, `src/neurolynq/pairing.rs` and `src/neurolynq/slots.rs`.

- **The survey.** One spectrum scan mostly reads the noise floor, and misses a neighbour that is
  quiet at that instant. So the application scans more than 200 times and takes each frequency's
  99th percentile, a near-peak (`SpectrumAccumulator`). 201 scans of a real room took nine seconds,
  and picked a channel 10 dB quieter than the first scan alone did.
- **Rating a channel.** An 802.15.4 channel is about 2 MHz wide, so a transmitter 1 MHz off its
  centre is inside it. A channel is rated by the loudest of its centre and the points 1 MHz either
  side. On a real trial, a channel rated by its centre alone had -19 dBm 1 MHz below it, and lost
  2 to 2.5 % of its packets where a clean channel lost 1 %. `ChannelMetric::Centre` rates by the
  centre alone, as the application did before.
- **Ranking.** Quietest first, then the unrated channels. A tie goes to 15, 20, 25 or 26, which fall
  between Wi-Fi channels 1, 6 and 11, then to the lower channel. The Spans pick in turn, each a
  different channel, the first the quietest.
- **Pairing.** Each node goes to the Span with the fewest nodes that has room, and takes the lowest
  address free on that Span's channel, 1 to 99. The address is the node's slot. One Span polls at
  most `1 / (polling rate x window)` nodes: 50 at 5 Hz and 4 ms. As in the application, addresses
  belong to the channel, so two Spans on one channel share them, and a trial limit of N admits N + 1
  nodes.
- **Measuring the window back.** `SlotFit` fits the window from the nodes' reply times by least
  squares. Check its residual before its window: a fit answers any input. Through an FTDI bridge
  with its latency timer at 16 ms, two nodes 4 ms apart fitted a window of 5.2 ms with a residual
  of 5.2 ms. At 1 ms, they fitted 3.975 ms with a residual of 0.315 ms.

*Added in C ABI 42 (DEV-1726), in TypeScript (`NeuroLynqPlanner`). Tests: `tests/neurolynq/plan.rs`,
on real spectrum surveys (`tests/data/neurolynq_channel_survey.txt`) and reply captures;
`tests/ffi/neurolynq_plan.rs` through the C ABI.*

## The port probe

A host often has to find out what is at the other end of a serial port before it can speak to it.
A port gives only its USB vendor and product IDs, and a Span and every Shimmer dock sit behind the
same FTDI FT2232H (0403:6010). So the IDs narrow the choice, and `PortProbe` decides. The code is
`src/neurolynq/probe.rs`.

**The order matters for safety.** `$` (0x24) is a write of the operational configuration to a
stock Verisense. So on Nordic's vendor ID, and on a port whose IDs are not known, the probe sends
the harmless READ STATUS (`11 00 00`) first, and `$` READ VER only once that has gone unanswered.
It waits `PROBE_TIMEOUT_MS` (600 ms) for that answer at least, whatever the host asks. A Verisense
reply that has begun by then keeps `$` from the port, and is found after a node's power-on frame or
a stray byte as well as at the start. A `$` frame still arriving is not read as one: a Span may be
relaying a node's data, whose bytes are anything at all. At the deadline it is given
`FRAME_ARRIVAL_MS` (100 ms) to finish. Behind an FTDI bridge, which carries no Verisense, READ VER
goes first. A Verisense's bootloader (1915:521F) is sent nothing. A Nordic port whose product ID the
host does not know may be one, so it is never sent `$`.

TypeScript's `NodeSerialLink` runs the probe before a node's session speaks, and opens only for a
GQ or a Verisense node.

The probe names the port by the reply:

- **SPAN**: hardware 7, firmware identifier 11.
- **GQ** or **VERISENSE_NEUROLYNQ**: firmware identifier 9, with a GQ's or a Verisense's hardware.
- **UNKNOWN**: any other `$` reply.
- **VERISENSE_NATIVE**: a Verisense answering its own protocol.
- **VERISENSE_DFU**: a Verisense's bootloader, by its IDs alone.
- **SILENT**: no answer to either.

A power-on notice and a relayed radio frame are never taken as the answer. The steps the probe
took are kept, as the evidence for its decision.

*Added in C ABI 42 (DEV-1726), in TypeScript (`probePort`). Tests: `tests/neurolynq/probe.rs`. Run on
every kind of port: a Verisense node, both kinds of Span, a ShimmerGQ's dock and a stock Verisense,
which was sent no `$` ([run](../bindings/test-runs/2026-12-11-windows11-laptop-node-storage-on-a-unit.md)).*

## Not yet supported

- **The node, its storage, the Backup tree, the trial's plan and the port probe in every binding.**
  They are in the C ABI and TypeScript. Dart has their declarations but no wrapper. Java and
  Android, Python, C# and Swift have none.
- **A ShimmerGQ's sessions over its dock.** A GQ's dock has no storage component, so its card is
  imported as NeuroLynQ imports it, from the card.
