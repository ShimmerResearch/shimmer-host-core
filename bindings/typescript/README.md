# The TypeScript binding

The Shimmer devices' protocols and device models, and the SD data file reader, from the core
built as WebAssembly: for browsers, workers and Node. The module needs no imports, so the same
`shimmer_host_core.wasm` runs everywhere. The API is the Python binding's, in TypeScript's
spelling: `LogAndStreamProtocol`, `SdDataFile`, the same events and the same values.

The classes reach the core through `Core` (`src/core.ts`): the C ABI one to one, with values where
it has pointers. `WasmCore` (`src/wasm.ts`) is the WebAssembly one, and holds all the work with
the module's memory; `loadWasm` loads the library on it, a `HostCore`. Another engine is
`new HostCore(core)`: React Native's, which has no WebAssembly, is a native module: the package in
`react-native/` (`REACT_NATIVE.md`).

The package's entry points follow the library's product families, so that an app imports what its
devices speak, and its platforms, so that it carries only what its platform runs. What every
family shares is the package's root:
- `@shimmerresearch/host-core`: `HostCore` (the library on a `Core`: its `core`, `version` and
  `abiVersion`), `Core` and `ABI_VERSION`, `HOST.md`'s link (`src/link.ts`: `Link`, and its module
  update channel, `UpdateChannel` and `UpdateChannelError`), `Event` and the values every family's
  events carry (`State`, `EventType`, `Battery`, `Setting`, the factory test's verdicts), the
  reconnect (`Reconnector`, `startAutoReconnect`), the clock drift (`ClockDriftMonitor`,
  `ClockDriftEventKind`, `ClockDriftEvent`, `ClockDriftReading`), the factory test report and the
  files written beside a data file, each read into records of named fields (`FactoryTestReport`,
  `FileRecords`, `FieldRecord`), `TraceSensor` and `RecordedSensor`.
- A module per product family, each with its protocols, its sessions and the functions that were
  the library object's methods, each taking the library first:

  | Product | Family | Module | For example |
  |---|---|---|---|
  | Shimmer3, Shimmer3R (Bluetooth, and USB through a dock) | LogAndStream | `@shimmerresearch/host-core/logandstream` | `LogAndStreamProtocol`, `ShimmerSession`, `ReconnectingSession`, `DockProtocol`, `DockSession`, `Configuration`, `SdDataFile`, `SdSession`, `planStreamResume`, `DeviceStatus`, `SHIMMER3R_GATT`, `isShimmer` |
  | Consensys Base6, Base15 | SmartDock | `@shimmerresearch/host-core/smartdock` | `SmartDockProtocol`, `SmartDockSession`, `SlotAccess`, `ActiveSlot`, `SmartDockVersion` |
  | Verisense | Verisense | `@shimmerresearch/host-core/verisense` | `VerisenseMessages`, `VerisenseSession`, `VerisenseDataStream`, `VerisenseDfu`, `VerisenseUtilities`, `readVerisenseFile` |
  | NeuroLynQ: the Span, ShimmerGQ and Verisense nodes | NeuroLynQ | `@shimmerresearch/host-core/neurolynq` | `SpanProtocol`, `SpanSession`, `NodeProtocol`, `NodeSession`, `NeuroLynqPlanner`, `probePort`, `checkGqFile`, `RadioFrame`, `SpanVersion` |
  | A Shimmer3R's Bluetooth module (the IF820) | IF820 | `@shimmerresearch/host-core/if820` | `If820Update`, `if820UpdateAvailable`, `IF820_UPDATE_GATT` |

  A family's module is the library's family of the same name (`src/logandstream/` and the rest),
  placed by the library's own rule, as in every binding: the root names no family's type, and a
  family names only the root, apart from `/neurolynq`, which may name `/verisense`, and
  `/logandstream`, whose `ShimmerSession.updateModule()` runs `/if820`'s update (so `/if820` names
  nothing of `/logandstream`, the other way round from the library's own modules, and the two make no
  cycle). The recorded sensor (`TraceSensor`), a layer over every family, may name any; and the
  link's update channel, the root's, opens on the IF820's update service (`UpdateService`,
  `/if820`'s). `test/api.test.ts` holds every module to it.

  So a family's values on an event are read through the family: each `of(event)` gives its value
  for an event that carries it, and null for any other, and for an event narrowed by its `type`
  the value, not null. `/logandstream`'s are `DeviceStatus`, `DataRate`, `SdResult`,
  `NamesResult`, `DockResult`, `FactoryTestResult`, `EventStreamResult`, `EventRecord`,
  `EventChannelStatus`, `AudioSupport` and `AudioStatus`; `/smartdock`'s `ActiveSlot` and
  `SmartDockResult`; `/neurolynq`'s `SpanSettings`, `RadioFrame`, `NodeData`, `NodeStatus`,
  `SpanResult`, `NodeResult` and the node storage's (`NodeStorageInfo`, `NodeStorageSession`,
  `NodeStorageFile`, `NodeStorageWindow`, `NodeStorageProgress`). The event itself carries the C
  ABI's values: `values`, `message`, and the bytes and entries some carry.

  ```ts
  if (e.type === EventType.STATUS) showStatus(DeviceStatus.of(e));   // /logandstream's
  ```
- `@shimmerresearch/host-core/wasm`: the WebAssembly engine, `WasmCore` and `loadWasm`.
- `@shimmerresearch/host-core/capture`: what Shimmer Capture computes and writes, apart from how
  it shows it (`src/capture.ts`): a stream's figures, the recording's name, columns and rows, the
  data-rate test's steady rate, the factory test's verdict, the clock-drift fit, the SD download's
  check and the files written beside a data file that go with it, and the event markers and audio
  view (the list, the markers on the plot, the CSV, the files opened). The web's Capture page and
  React Native's use it.
- `@shimmerresearch/host-core/gatt`: `GattLink`, a Shimmer3's or Shimmer3R's BLE link and its
  module update channel over any platform's Bluetooth (a `GattDevice`), which `/web`'s `BleLink` and
  React Native's `BlePlxLink` are. A transport, outside the root because it knows a family's
  services: it finds `/logandstream`'s serial services and `/if820`'s update services, or the serial
  services `OpenOptions.profiles` names (a Verisense's is `/verisense`'s `VERISENSE_GATT`).
- `@shimmerresearch/host-core/web`: the browser's links, `BleLink` with `requestShimmer` (Web
  Bluetooth) and `SerialLink` with `requestSerialPort` (Web Serial); and a Verisense's,
  `VerisenseBleLink` with `requestVerisense`, and `VerisenseUsbLink` with `requestVerisensePort` and
  `allowedVerisensePorts`.

Each subpath is in `exports`, and in `typesVersions` for a project still on `moduleResolution:
node`, which reads no `exports`.

Before C ABI 44 the package's root held every family's classes, and the library, then
`LogAndStream`, made each (`lib.protocol()`). Each is now its family's, made by its own constructor:

| Was | Is |
|---|---|
| `import { LogAndStream } from "@shimmerresearch/host-core"` | `import { HostCore } from "@shimmerresearch/host-core"` |
| `import { ShimmerSession } from "@shimmerresearch/host-core"` (and every LogAndStream class) | `import { ShimmerSession } from "@shimmerresearch/host-core/logandstream"` |
| `lib.protocol()`, `lib.dock()`, `lib.sdDataFile()`, `lib.sdSession()` | `new LogAndStreamProtocol(lib)`, `new DockProtocol(lib)`, `new SdDataFile(lib)`, `new SdSession(lib)` |
| `lib.configuration(bytes, device)` | `Configuration.fromBytes(lib, bytes, device)` |
| `lib.smartDock()` | `new SmartDockProtocol(lib)` (`/smartdock`) |
| `lib.span()`, `lib.node()`, `lib.neurolynqPlanner` | `new SpanProtocol(lib)`, `new NodeProtocol(lib)`, `new NeuroLynqPlanner(lib)` (`/neurolynq`) |
| `lib.verisenseMessages()`, `lib.verisenseSession()`, `lib.verisenseDataStream(c)`, `lib.verisenseDfu(o)`, `lib.verisenseUtilities` | `new VerisenseMessages(lib)`, `new VerisenseSession(lib)`, `new VerisenseDataStream(lib, c)`, `new VerisenseDfu(lib, o)`, `new VerisenseUtilities(lib)` (`/verisense`) |
| `lib.verisenseOperationalConfig(bytes, board)`, `lib.verisenseButtonlessEntry()` | `VerisenseOperationalConfig.fromBytes(lib, bytes, board)`, `VerisenseDfu.buttonlessEntry(lib)` |
| `lib.if820Update(image)` | `new If820Update(lib, image)` (`/if820`) |
| `lib.reconnector(nowMs)` | `new Reconnector(lib, nowMs)` (the root) |
| `lib.sdCompanionKinds` | `sdCompanionKinds(lib)` |
| any other of its methods, `lib.f(...)` | `f(lib, ...)`, from the family's module: `chooseSessionFiles`, `srBoards`, `checkGqFile`, `parseVerisenseCalibration`, `if820UpdateAvailable` and the rest |
| `SdSession.chooseFiles(core, names)` | `chooseSessionFiles(lib, names)` |
| `planStreamResume(core, before, after)` | `planStreamResume(lib, before, after)` (`/logandstream`) |
| `lib.parseFactoryTestReport(text)`, `lib.parseVerisenseFactoryTestReport(text)` | `FactoryTestReport.parse(lib, text)`, `FactoryTestReport.parseVerisense(lib, text)` (the root) |
| `lib.parseEventFile(bytes)`, `lib.parseAudioWavHeader(bytes, length)`, `lib.parseAudioFingerprintFile(bytes)` | `FileRecords.parseEventFile(lib, bytes)`, `FileRecords.parseAudioWavHeader(lib, bytes, length)`, `FileRecords.parseAudioFingerprintFile(lib, bytes)` (the root) |
| `FileRecord`, `VerisenseFields` | `FieldRecord` (the root) |
| `BaseVersion` (the root), a base's and a Span's | `SmartDockVersion` (`/smartdock`) for a base, `SpanVersion` (`/neurolynq`) for a Span or a node |
| `e.status`, `e.dataRate`, `e.sd`, `e.names`, `e.dock`, `e.factoryTest`, `e.eventStream`, `e.record`, `e.eventChannelStatus`, `e.audioSupport`, `e.audioStatus` | `DeviceStatus.of(e)`, `DataRate.of(e)`, `SdResult.of(e)`, `NamesResult.of(e)`, `DockResult.of(e)`, `FactoryTestResult.of(e)`, `EventStreamResult.of(e)`, `EventRecord.of(e)`, `EventChannelStatus.of(e)`, `AudioSupport.of(e)`, `AudioStatus.of(e)` (`/logandstream`) |
| `e.activeSlot`, `e.base` | `ActiveSlot.of(e)`, `SmartDockResult.of(e)` (`/smartdock`) |
| `BaseResult`, `BaseRequest`, `BaseOutcome` (`/smartdock`) | `SmartDockResult`, `SmartDockRequest`, `SmartDockOutcome`: the smart dock's names say SmartDock, as `SmartDockProtocol` and C ABI 44's `SHIMMER_EVENT_SMARTDOCK_*` do |
| `EventType.BASE_RESULT`, `EventType.BASE_RESTARTED` | `EventType.SMARTDOCK_RESULT`, `EventType.SMARTDOCK_RESTARTED` (the C ABI's numbers are unchanged) |
| `protocol.baseVersion`, `session.baseVersion` | `protocol.smartDockVersion`, `session.smartDockVersion` (`/smartdock`) |
| `BASE_SERIAL_REQUEST_OPTIONS`, `requestBasePort()` | `SMARTDOCK_SERIAL_REQUEST_OPTIONS`, `requestSmartDockPort()` (`/web`) |
| `e.settings`, `e.frame`, `e.nodeData`, `e.nodeStatus`, `e.span`, `e.node`, `e.storage`, `e.session`, `e.files`, `e.window`, `e.progress` | `SpanSettings.of(e)`, `RadioFrame.of(e)`, `NodeData.of(e)`, `NodeStatus.of(e)`, `SpanResult.of(e)`, `NodeResult.of(e)`, `NodeStorageInfo.of(e)`, `NodeStorageSession.of(e)`, `NodeStorageFile.of(e)`, `NodeStorageWindow.of(e)`, `NodeStorageProgress.of(e)` (`/neurolynq`) |
| `SHIMMER3R_GATT`, `SHIMMER3_GATT`, `GattProfile`, `SHIMMER_NAME_PREFIXES`, `isShimmer`, `matchesShimmerName`, `shownShimmerName` (the root) | the same, from `/logandstream` |
| `IF820_UPDATE_GATT`, `UpdateService` (the root) | the same, from `/if820` |
| `GattLink`, `whenGattIdle`, `GattDevice`, `GattService`, `GattCharacteristic`, `OpenOptions` (the root) | the same, from `/gatt` |

`Core`'s functions take C ABI 44's names (`logandstreamNew`, `smartdockConnect`), as the C header's
do: each is named for its family.

The package is on npm, from its first release after `web-v0.1.0` (`docs/RELEASING.md`):
`npm install @shimmerresearch/host-core`. It carries the core as `dist/shimmer_host_core.wasm`,
exported as `@shimmerresearch/host-core/shimmer_host_core.wasm`: a bundler resolves it, Node reads
it from `import.meta.resolve(...)`'s path, and a page with no build step can fetch it from a CDN
that mirrors npm, at the same version as the modules it imports.

```ts
import { EventType, State } from "@shimmerresearch/host-core";
import { LogAndStreamProtocol } from "@shimmerresearch/host-core/logandstream";
import { loadWasm } from "@shimmerresearch/host-core/wasm";

const lib = await loadWasm(fetch("shimmer_host_core.wasm")); // Node: readFile(path)
const p = new LogAndStreamProtocol(lib);
let out = p.connect();              // once the link is open
out = p.receive(notification);      // every chunk of bytes from the device
out = p.tick();                     // when p.nextDeadline is due
// out.writes: send each to the device, in order; out.events: states, samples, errors
for (const e of out.events) {
  if (e.type === EventType.SAMPLE) console.log(e.values[p.channelIndex("Accel_LN_X")]);
}
p.close();
```

The transport and the clocks are the host's, as in every binding: nothing here waits, starts a
timer or calls back. `Event` is a union on `type`, so TypeScript knows which fields each kind has.
`State`, `EventType` and `Format` are plain objects of the C ABI's numbers (`nameOf(State, s)`
gives a name). Writes come out as their own copies, ready for `writeValueWithoutResponse`.

A file the firmware logged to its SD card:

```ts
const f = new SdDataFile(lib);
for (const chunk of chunks) for (const e of f.receive(chunk)) { /* INITIALISED, SAMPLE, DISCARDED */ }
f.finish();   // a file this library does not read throws SdDataFileError
f.close();
```

A logging session's files (`000`, `001`, ...) read as one recording, chosen from the names in its
folder (C ABI 19). A file whose header is not the first's is refused with an ERROR event naming it,
returned rather than thrown, since the session goes on with the next file:

```ts
const s = new SdSession(lib);
for (const name of chooseSessionFiles(lib, folderNames)) {   // by number; throws why for a bad list
  s.startFile(name);
  for (const chunk of chunksOf(name)) for (const e of s.receive(chunk)) { /* as a file's, and ERROR */ }
}
s.finish();   // an ERROR if no file held a sample
s.close();
```

A device's configuration, edited with `Configuration` as the Java driver changes it, then written:

```ts
const c = p.editConfiguration()!;  // once READY; or Configuration.fromBytes(lib, bytes, p.deviceIdentity!)
c.set("gsr_range", 1);             // c.settings: each key, label, options, read-only reason
const notes = c.setSensorEnabled("gsr", true); // what else the rules changed: the expansion power
out = p.writeConfiguration(c.bytes);           // then INITIALISED and one CONFIGURATION_RESULT
c.close();
```

A change it refuses (no such setting or sensor, a read-only setting, a value it does not take)
throws a `RangeError` with the core's reason, and changes nothing. The protocol also writes the
ExG chips' registers (`writeExgRegisters`) and one sensor's calibration at one range
(`writeCalibration`), each reported as a configuration write is, and reads the device's clock
(`readRealTimeClock`: a REAL_TIME_CLOCK event, `realTimeClockMs`) or sets it to the wall clock
(`setRealTimeClock`). It starts and stops logging to the device's SD card (`startLogging`,
`stopLogging`), each ending with one LOGGING_RESULT; the device logs on its own, the state stays
READY, and its STATUS says whether it logs. It runs the firmware's factory self-test
(`startFactoryTest(suite)`: 0 everything, 1 the LEDs, 2 the chips, 3 the LED states), which ends with
one FACTORY_TEST_RESULT (`FactoryTestResult.of(e)`: complete, the outcome, the verdict, the firmware's failure
mask and the report the device printed); the everything and chips suites write a test file to the
device's SD card, and delete it.
It also reads the Bluetooth module's version
(`readBluetoothModuleVersion`), flips the red LED (`toggleLed`, also while streaming; the STATUS
says whether it is on) and has the device rewrite the configuration file on its SD card
(`updateSdLogConfig`), each ending with one COMMAND_RESULT; `macAddress` is the device's
Bluetooth MAC, from its configuration; and `calibrations` its calibrations, each sensor and range
with the calibration in force and the defaults.
A Shimmer3R's SD card (LogAndStream v1.01.011 or later) is read over Bluetooth: `sdFreeSpace`,
`sdListDirectory` (16 entries at a time; the session's `sdListAll` asks until none follow, and
rejects a listing that is not complete with an `SdListingError`, which keeps its `SdResult`, the
firmware's FatFs status and how many entries it had listed; `sdWalk` lists a folder's whole tree),
`sdFileInfo`, `sdDelete` (inside `data/`, or `events/` and `audio/` where the firmware writes them)
and `sdDownload` from an offset (TRANSFERRING, each verified run of bytes an SD_DATA, then the
SD_RESULT; `sdAbort` stops it), each ending with one SD_RESULT (`SdResult.of(e)`: complete, the status, the
figures, the entries); `sdBackupPath` is where a file goes for Consensys to import it.
The device's names (Shimmer3R LogAndStream v1.01.009 or later, Shimmer3 v1.01.004 or later) are read
(`readNames`) and written and read back (`writeNames`, `restoreStockNames`), each ending with one
NAMES_RESULT, the record then `names`; `setRebootOnDisconnect` has the device take them when the
link drops. `nameLimit`, `nameProblem`, `namePreview` and `stockName` say what each name may be on
this device and what it makes.

A Verisense speaks its own protocol over BLE. `new VerisenseMessages(lib)` builds each request it takes
(`request`, and `writeTime`, `writeOperationalConfig` and the others that take something), joins the
messages it sends from its notifications (`receive`, and `reset` as each request is written), and
reads every payload the same way, as named fields (`parsePayload`: a `VerisensePayload`, its
`fields` and `entries` objects of numbers and text). `VerisenseOperationalConfig.fromBytes(lib, bytes, board)`
edits its operational configuration, on the board and firmware the production configuration gives:

```ts
const m = new VerisenseMessages(lib);
const p = m.parsePayload(VerisensePayloadKind.PRODUCTION_CONFIG, productionPayload);
const n = (key: string) => p.fields[key] as number;
const c = VerisenseOperationalConfig.fromBytes(lib, operationalPayload, {
  hardwareMajor: n("hardware_major"), hardwareMinor: n("hardware_minor"),
  firmwareMajor: n("firmware_major"), firmwareMinor: n("firmware_minor"), firmwareInternal: n("firmware_internal"),
});
const notes = c.setSensorEnabled("accel1", true);  // what else that changed: its rate
const write = m.writeOperationalConfig(c.bytes);   // the request, to write as one write
c.close();
m.close();                                         // with the link
```

A request the firmware would refuse, a payload it never sends and a change the configuration refuses
throw a `RangeError` with the core's reason. Which reply answers which request is the host's for now.

On a Pulse+ from revision 9 (C ABI 29), `ppgNeedsAlgorithmHub` says whether the PPG needs the
algorithm hub (`algo_hub`) on, and `algorithmHubIssues()` lists what in the configuration leaves the
hub sending nothing, or the PPG empty or saturated, each a `{ key, message }` for the user.

Its data comes as `VerisenseDataBlock`s of samples, each value calibrated with its sensor's default
calibration: a block's `fields` (its sensor, its last sample's time, whether it follows on from the
one before), its `channels` (names and units), and its samples in bulk, `times` and each channel's
`calibrated` and `raw` values as a `Float64Array`. `new VerisenseDataStream(lib, config)` decodes each
STREAMING message's payload in turn, with the operational configuration's sensors; a payload it
cannot decode throws a `RangeError` with why. `readVerisenseFile(lib, bytes)` reads a file the device
logged into its `payloads` (each with its `fields` and `blocks`) and its `problems`, and
`recoverVerisenseRtc(lib, files)` reads one device's files together, giving the payloads stored
before its clock was set their real-world time:

```ts
const s = new VerisenseDataStream(lib, c);
const block = s.decode(streamPayload);              // a STREAMING message's payload
const x = block.calibrated[block.channels.findIndex((ch) => ch.name === "Accel1_X")];
s.close();

const f = readVerisenseFile(lib, await readFile("data.bin"));
const problems = f.problems.map((p) => p["kind"]);  // CUT_SHORT, CRC, ...
```

## A host over Web Bluetooth

The package carries a host too, so that a page handles samples and states rather than bytes and
timers: a link and a session, as `bindings/HOST.md` defines them in every binding. `BleLink` is a
Shimmer3R's or a Shimmer3's serial service, found by its UUID rather than its name. Opening it
tries again when an attempt fails, as one does while the previous link is still closing. In Chrome on
Windows, a connection that drops before its services are found stays held, and every later attempt
fails, so the link first has it let go, and the next attempt waits for Windows to end it: 3 to 4 s, or up
to a minute for a sensor that is paired and that another program on the computer has open. After 75 s
that attempt fails (`GattDevice.letGoMs`), and the one after it goes on waiting. Windows sometimes holds
a link that had been up in the same way. After such a drop, a connection that is there at once has 3 s
to find its services, not the attempt's 20 s, and is then let go of. A link that the page closed stays up
as long, or is opened again by Windows, so a link opened soon after `close()` waits for its end too, and
lets go of one still up after 4 s. A session tells its link before its last writes that it is about to
close (`Link.willClose`), and a link opened meanwhile waits for that too, for up to 2.5 s: it would join a
connection that is about to be closed. If the device misses the start of the connection after such a wait,
which Chrome reports within 2 s, the same attempt makes one more; where the device is not there, which
takes Chrome 8 s, it does not. If another link to the device begins to open during a wait or between two
attempts, that one has the connection, and the earlier `open()` fails and leaves it alone. A host that
disconnects the device itself ends the wait, and `open()` fails without another attempt. Its rules
are the shared link's (`src/gatt.ts`, `GattLink` over a `GattDevice`, the package's `/gatt`), which React Native's
`BlePlxLink` runs too (`react-native/`): `BleLink` is that link over Web Bluetooth.
`ShimmerSession` opens the link and drives the protocol over it, each step a promise:

```ts
import { ShimmerSession } from "@shimmerresearch/host-core/logandstream";
import { BleLink, requestShimmer } from "@shimmerresearch/host-core/web";

const link = new BleLink(await requestShimmer());   // from a click: the browser's chooser
const session = new ShimmerSession(lib, link, { onSample: (values) => show(values) });
await session.start();                 // opens the link, then the handshake: READY
await session.startStreaming();
await session.stopStreaming();
await session.setSamplingRate(102.4);  // and dataRateTest(ms), readBattery(), readStatus()
await session.writeConfiguration(bytes); // e.g. session.editConfiguration()'s, once edited
await session.writeExgRegisters(registers); // and writeCalibration(sensorId, range, offset, sensitivity, alignment)
const clock = await session.readRealTimeClock(); // ms since 1970; setRealTimeClock() sets it to now
await session.startLogging();          // and stopLogging(): each resolves with { complete, message }
const test = await session.factoryTest(2); // the chips: { complete, outcome, verdict, failureMask, report }
await session.toggleLed();             // and updateSdLogConfig() likewise; readBluetoothModuleVersion()
await session.close();
```

What a session's `onEvent`, `onSample` or `onEnded` throws is reported as an uncaught error, and the
session carries on as if it had returned. So it is for `DockSession`, `ReconnectingSession`,
`NodeSession` and `SmartDockSession`, and for `updateModule`'s `onProgress` and `onStatus`. One of those
errors ends a Node program that does not listen for them. A callback that takes what one call reads is
that call's own: once `sdDownload`'s `onData` throws, the download is stopped and its promise rejects with
that error, and once `factoryTest`'s `onText` does, its promise rejects when the test is over.

The session also has a promise for each of these protocol calls. `writeCalibrationDump(bytes)`
resolves with its `ConfigurationResult`, as `writeCalibration` does, and so does
`writeConfigurationMemory(address, data)`, which puts the bytes into the configuration at that
address and writes it whole, as `writeConfiguration` does. `setCrcMode(mode)`,
`writeExpansionBoardMemory(offset, data)` and `writeExpansionBoard(boardId, revision,
specialRevision)` resolve with their `CommandResult`, complete or not. `readConfigurationMemory(address,
length)` and `readExpansionBoardMemory(offset, length)` resolve with the bytes read, a copy of
`protocol.memoryRead`'s, and reject with the result's message when it is not complete.
`startStreamingAndLogging()` resolves once the device streams; a start the firmware refuses (a
NACK, where it cannot log) starts nothing and rejects at once with the LOGGING_RESULT's message.
`stopStreamingAndLogging()` resolves once the device is READY again; from READY it stops logging
alone, and resolves once that is acknowledged, or rejects with the LOGGING_RESULT's message.

A session takes any `Link`: a `name` and a `description`, `open(onBytes, onLost)`, `write` and
`close`, with `HOST.md`'s rules (bytes in order, in chunks of any size; `onLost` once, and never
after `close()`). `new SerialLink(await requestSerialPort())` is one for Bluetooth Classic,
through a paired Shimmer's serial port (Web Serial), and anything shaped like one, a Node bridge
for one, works as well. A link to a serial port that another link is still closing, or that was closed
as it opened, waits for that for up to 3 s: Web Serial refuses to open it until then. A link that does
not open fails `start()`, saying why. A link that drops,
or a protocol that fails, ends the session: whatever was awaited rejects, and `onEnded` hears why. The recorded sensor answers from
conformance traces, a real device's side of a recorded session, for a page or a test with no
hardware: the core's (C ABI 25, `bindings/HOST.md`), which this binding only keeps time for.
`new RecordedSensor(lib, traces)` is one device, and `link()` a `Link` to it for each connection,
the device keeping what a device keeps across them: its memory as written, its clock, its red LED,
and its link checksum as asked (`test/traceSensor.test.ts`). `new TraceSensor(lib, traces)` is a
sensor and its one link (`test/session.test.ts`). Given Verisense session traces it answers as a
Verisense (`verisense` is then true): start it with `verisense_session_host_view` from
`conformance/traces/verisense/`, which holds what a host asks on connecting, then the bootstrap, the
calibration read and the stream. Its test hooks (`bindings/HOST.md`) are the device's:
`holdReplies(match)`, `failNext(match, reply)`, `push(bytes)` and `drop(reason)`, kept across a
page's reconnects.

### A Verisense

`VerisenseConnection` (`/verisense`) is a Verisense's host, over Bluetooth or its USB port:

```ts
import { VerisenseConnection, VerisenseQuery } from "@shimmerresearch/host-core/verisense";
import { VerisenseBleLink, requestVerisense } from "@shimmerresearch/host-core/web";

const device = await requestVerisense();   // from a click: the browser's chooser
const verisense = new VerisenseConnection(lib, () => new VerisenseBleLink(device), {
  onEvent: (e) => { if (e.type === "stream") decode(e.payload); },   // yours, catching what it cannot decode
  onRetry: (r) => { if (r.kind === "pairing") say("Accept the computer's pairing prompt."); },
  onEnded: (why) => say(why),
});
const { production, operational } = await verisense.connect();   // both configurations read
const { payload } = await verisense.query(VerisenseQuery.STATUS2);
await verisense.setTime(Date.now());
await verisense.startStreaming();
await verisense.stopStreaming();
await verisense.close();
```

- **It takes a function that makes a link,** not a link, because each attempt at connecting needs a
  new one. Over USB, choose the port first (`const port = await requestVerisensePort()`), then pass
  `() => new VerisenseUsbLink(port)`.
- **Every request is a promise of how it ended.** `result.complete` says whether it did what was
  asked, and `result.message` why not. The promise rejects only where the request could not be made:
  not connected, or a call the session does not take in its state. Requests run one at a time, in the
  order made.
- **The requests:** `query`, `setTime`, `startStreaming`, `stopStreaming`, `sync`,
  `writeOperationalConfig`, `readCalibration`, `writeCalibration`, `max86xxxLedTest`, `debugCommand`
  and `runFactoryTestReport`.
- **For production and service:** `writeProductionConfig`, `runHardwareTest`, `enterDfuMode`,
  `runThroughputTest` and `uploadHubFirmware`. Several of these, and several debug commands, change or
  erase what the unit holds: `docs/VERISENSE.md` says which, so ask the person first.
  `stopFactoryTestReport()` stops the report under way.
- **Pairing:** a unit with a passkey answers nothing until the computer has paired with it.
  Connecting then says so once through `onRetry`, and keeps asking over the same link for 45 s
  (`pairingMs`).
- **An error thrown in `onEvent` or `onEnded`** does not reach the connection, which carries on. It is
  reported as an uncaught error, and one of those ends a Node program that does not listen for them.
  So catch what decoding throws for a payload it cannot decode.
- **It does not reconnect** once connected. A lost link is `onEnded`, and a new connection is a new
  `VerisenseConnection`.

#### Its firmware update

`updateVerisenseFirmware(lib, link, { init, image }, options)` updates a unit that is in its
bootloader, and resolves with how that ended. `init` and `image` are the `.dat` and `.bin` files a DFU
package's manifest names for the application, and `manifest` that `manifest.json`, parsed. Over USB (a unit on bootloader v3):

```ts
const firmware = { init, image, manifest };
const why = verisensePackageRefusal(lib, firmware);             // before the unit is touched
if (why) throw new Error(why);
await verisense.enterDfuMode();                                 // the unit restarts in its bootloader
const port = await requestVerisenseBootloaderPort();            // from a click, about 2 s later
const outcome = await updateVerisenseFirmware(lib, () => new VerisenseBootloaderUsbLink(port), firmware, {
  onStatus: say,
  onProgress: (object, sent, total) => show(object, sent / total),
});
```

Over BLE, which any unit takes, its application is asked twice, over two connections, and the
bootloader is another device to the browser:

```ts
await verisense.enterDfuMode();
await verisense.close();
await enterVerisenseBootloader(lib, () => new VerisenseButtonlessBleLink(device));
const bootloader = await requestVerisenseBootloader();          // from a click
await updateVerisenseFirmware(lib, () => new VerisenseBootloaderBleLink(bootloader), firmware);
```

- **Only a package that is an application alone is sent.** `verisensePackageRefusal` says why another
  is not. The two files say nothing of what else the zip holds: with `manifest` given, one that also
  carries a SoftDevice or a bootloader is refused, and not sent in part.
- **A link lost is made again,** 3 attempts in all (`attempts`). The image starts again then: a
  Verisense's bootloader forgets how far it was when its link ends. A refusal by the bootloader is not
  tried again.
- **Complete means the bootloader has the whole image, checked.** The unit then installs it and
  restarts. Connect to it again and read its version to know that it runs it.
- **Over BLE a browser does not say how much one write carries,** so packets are 20 bytes.
  `packetSize` sends larger ones, on a link known to carry them. Keep the tab in front: a browser slows
  a hidden tab's timers, which space the packets.
- **An `AbortSignal` (`signal`) stops it.** The bootloader restarts in the application it has after 2
  minutes alone.
- **On another platform,** a `GattLink` given `VERISENSE_BOOTLOADER_GATT` or `VERISENSE_BUTTONLESS_GATT`
  is the link.

`examples/browser/verisense.html` is a page on it, at `http://localhost:8080/browser/verisense.html`
once `npm run example:browser` is running. `examples/verisense-hil.mjs` runs that page against a
unit in Chrome, answering the Bluetooth chooser itself.

### The Bluetooth module's update

A Shimmer3R's IF820 is updated over its own BLE link, on LogAndStream v1.01.022 or later:
`session.updateModule(image, { onProgress, onStatus, signal })` runs the library's update
(`If820Update`) over the link's update channel (`BleLink.moduleUpdate()`, Infineon's OTA service
beside the serial one: `bindings/HOST.md`), and resolves with its result, complete or not; an
`AbortSignal` cancels it before VERIFY. While it runs every other step rejects. Once it has dropped
the link, or the module has taken the image (it restarts), the session has ended. The update's two
services are not advertised: `requestShimmer()` asks for them (`SHIMMER_REQUEST_OPTIONS`), and a page
that calls `requestDevice` itself must list `IF820_UPDATE_GATT`'s. One update runs per device
(`whenModuleUpdateIdle(device)`). `TraceSensor`'s channel answers as a healthy module, or as
`RecordedSensor.setUpdateOptions` makes it (`test/moduleUpdate.test.ts` holds the Web Bluetooth one to its rules). Not run on a device yet.

### Reconnecting after a lost link

A session whose link is lost stays ended. `ReconnectingSession` (`src/logandstream/reconnectingSession.ts`) is
the optional auto-reconnect `bindings/HOST.md` describes: one `ShimmerSession` at a time, each on a
new link from a factory the page gives it, the tries timed by the library's `Reconnector` (C ABI 33,
below), and what was running put back once the link is back.

```ts
import { ReconnectingSession } from "@shimmerresearch/host-core/logandstream";
import { bleLinkFactory, requestShimmer } from "@shimmerresearch/host-core/web";

const rs = new ReconnectingSession(lib, bleLinkFactory(await requestShimmer()), {
  onSample: (values) => show(values),
  onDisconnected: (why) => status(`lost: ${why}`),
  onReconnecting: (attempt) => status(`reconnecting, try ${attempt}`),
  onReconnected: ({ resume }) => status(`back (${resume})`),   // "none", "startStreaming", ...
  onGaveUp: (why) => status(why),          // only with a policy that has a limit
});
await rs.start();                          // the first link: a failure rejects, and is not retried
await rs.session!.startStreaming();        // the session of the moment; null while reconnecting
rs.cancelReconnect();                      // stops a reconnect under way
await rs.close();                          // and never reconnects after
```

- **Only a loss counts:** a session ending without `close()` (`onEnded`). Set `rs.enabled = false`
  before a loss the page causes, a reboot or the Bluetooth module's update; that loss then ends it,
  and `onEnded` says why.
- **Each try** is a new link from the factory, with no chooser: `bleLinkFactory(device)` waits until
  no module update holds the device (`whenModuleUpdateIdle`), then makes a new `BleLink`; a Classic
  page's is `() => new SerialLink(port)`. A try that overruns, or one under way when the reconnect is
  cancelled, is closed, which for a `BleLink` ends a connect still pending; so is one that connects
  after being given up.
- **The policy** (`{ policy }`, a `ReconnectPolicy`) is the library's by default: the first try 1 s
  after the loss, then 2, 4, 8 and at most 15 s apart, each allowed 30 s, until cancelled.
  `maxAttempts` and `maxDurationMs` make it give up (`onGaveUp`, then `onEnded`).
- **Once back,** if it was streaming, the status is read and `planStreamResume` says what to send: the
  stream, or the stream and the log only when the status says the log ended too. Whether it was
  logging is the last status the session had, so read the status after starting a log. `{ resume:
  false }` puts nothing back. Samples sent while the link was down are lost; only an SD log has them.

`test/reconnect.test.ts` drops the recorded sensor's link mid-stream and sees the stream come back,
with tries that fail, overrun, are cancelled or run out, and the default policy's times on a test's
clock (`clock`). Not run on a device yet.

**C ABI 19.** `p.startStreamingAndLogging()` and `p.stopStreamingAndLogging()` start and stop
streaming and SD logging together, as the Java driver's ShimmerBluetooth.startDataLogAndStreaming and
stopStreamingAndLogging do. `p.startFactoryTest(suite)` reads the device's status first, and does not
send the test to a device that is sensing, which would refuse it. `FactoryTestReport.parse(lib, text)`
reads the report a FACTORY_TEST_RESULT carries test by test: `fields` (the board, the model, the
MCU, the verdict, the mask as printed and as meant, the report's own values), `tests` (each its
`number`, `test`, `verdict`, `detail` and `fields`) and `failed`, named as every binding names them.

**C ABI 20: a Verisense's session, firmware update, calibration and report.** `new VerisenseSession(lib)`
is a `VerisenseSession`, a Verisense on one link driven as a protocol is, on the monotonic clock:
`connect()` (the bootstrap, a "ready" event with the production configuration's fields and the
operational configuration's bytes), `startStreaming()`, `stopStreaming()` (written with response:
each `writes` entry says `withResponse`), `writeOperationalConfig(bytes)` (with the firmware's comms
interlock and Bluetooth-off guard) and `sync()` (each data response that passes its CRC a "syncData"
event, then "syncResult"); `new VerisenseConnectRetry(lib)` says whether to try a connection again after
a session's "error". `new VerisenseDfu(lib, { transport, init, image })` is one attempt at updating the
firmware with an application-only package (one carrying a SoftDevice or a bootloader finishes at its
start), and `VerisenseDfu.buttonlessEntry(lib)` the BLE way into the bootloader, each driven as
`If820Update` is, by its steps; `new VerisenseDfuAttempts(lib, stage)` says whether to make another
attempt. `VerisenseRequest.WRITE_DFU_MODE` asks for DFU mode, and `verisenseUsbDfuRefused(lib, header)`
reads a NACK of it over USB (a unit on bootloader v2: update it over BLE). `parseVerisenseCalibration(lib, bytes)`
and `seedVerisenseCalibration(lib, board)` give a `VerisenseCalibration` (its bytes, header, blocks
and `imu(sensor, range)`), which `stream.setCalibration(c)`, `readVerisenseFile(lib, file, c)` and
`recoverVerisenseRtc(lib, files, c)` calibrate the inertial sensors' samples with.
`FactoryTestReport.parseVerisense(lib, text)` reads a Verisense's factory test report into the same
`FactoryTestReport` a Shimmer's is.

**C ABI 21: the last small commands.** On a protocol: `setCrcMode(mode)`, `crcMode` and `crcFailures`
(the link's checksum mode); `updateCalibrationDump()` (the calibration dump applied again);
`readConfigurationMemory(offset, length)`, `writeConfigurationMemory(offset, data)`,
`readExpansionBoardMemory(offset, length)`, `writeExpansionBoardMemory(offset, data)` and
`memoryRead` (memory by address, a `MemoryRead` of its command, offset and bytes); `configure(bytes)`
and `editOlderConfiguration()`, for a Shimmer3 before LogAndStream v0.5.4, configured by its
settings' own commands. On a dock: `readClockSetTime()` and `clockSetTime`,
`writeExpansionBoardId(offset, data)` and `enterBootloader(seconds)`, with `DockRequest` 8 to 10.

**C ABI 22: the event channel and audio recording.** A Shimmer3R from LogAndStream v1.01.026 records
the button's and the TTL input's edges and its microphone beside its data, and no version says
whether a firmware does, so a host asks. On a protocol, each from READY: `probeEventChannel()` (an
EVENT_STREAM_RESULT, `EventStreamResult.of(e)`: complete and enabled) and `probeAudio()` (an AUDIO_SUPPORT,
`AudioSupport.of(e)`: supported, or null if the probe could not finish), after which `eventChannel` and
`audio` answer true or false (null until asked); `setEventStream(enabled)` opts the link in or out
(an EVENT_STREAM_RESULT), each record then an EVENT_RECORD (`EventRecord.of(e)`: kind, flags, seq, ticks,
channel, state, dropped and its message); `readEventChannelStatus()` (an EVENT_CHANNEL_STATUS,
`EventChannelStatus.of(e)`: inputsEnabled, streaming, fileOpen, fileError, ttlArmed, ttlThrottled, state,
nextSeq, sessionDropped, linkLost) and `readAudioStatus()` (an AUDIO_STATUS, `AudioStatus.of(e)`: version,
mode, state, fault, seconds, silenceSamples, escapeDrains, writeErrors, adfErrors, adfSaturation,
fingerprintChunks, fingerprintChunksSkipped), each sent only once its probe said yes, a DISCARDED
saying so otherwise. A STATUS's `status` has `audioRecording` and `audioFault` too (null where the
firmware does not send them). `ShimmerSession` has the five calls as promises, a status read the
library does not send rejecting with its reason, and `eventChannel` and `audio`; the records come to
its `onEvent`.

The settings are the configuration's (bytes 232 and 233: `button_mode`, `log_triggers`, `ttl_input`,
`audio_mode`, `sound_level`), offered only where the firmware has them: take the configuration
afresh after the probes (`editConfiguration()`), or say so for bytes read some other way
(`c.setEventChannel(on)`, `c.setAudio(on)`). `c.applyFirmwareRules(p)` makes the checks the
connected device's firmware will make, and returns how many bytes it changed: call it before
`writeConfiguration`. `audioModeRecordsSpeech(lib, value)` says whether an audio mode keeps raw audio,
which records speech: ask before writing one. What the device does with them (C ABI 45):
`c.boardSupport` says whether its board records presses and has the TTL input (a Shimmer3R's
SR48-6-0 has neither, and its firmware drops both from byte 232); `c.buttonLogModeBehaviour` says what
byte 232 does as the firmware reads it with Start Logging On Button Press and the board, null without
the event channel; `soundLevelSupportedByReadback(lib, written, readBack)` says from byte 233 as
written and as read back whether the firmware has the sound-level channel, null where the write asked
nothing. `c.defaultText(key)` is what an empty `device_name` or `trial_name` becomes, for the field's
placeholder, and `c.blank` says the bytes were never written (the first six 0xFF).
Calibrations apart from a device (C ABI 46): `parseCalibrationDump(lib, bytes)` and
`calibrationDumpBytes(lib, version, records)` read and build a calibration dump,
`parseCalibrationRecord(lib, bytes, scale)` and `calibrationRecord(lib, values, scale)` an inertial
sensor's 21-byte record, and `calibrationDefaults(lib, imu, sensorId)` and
`defaultCalibration(lib, imu, sensorId, range)` give each sensor's defaults by `Imu`.
C ABI 47: `c.setExgRegisters(chip, registers)` replaces one ExG chip's ten register bytes in the
edit, which keeps the unit's calibrations and the button mode it was read in, where a
`Configuration` made again from the bytes loses them (the Capture kit's `setExgBank(edit, chip, text)`
does it from hex, in place of `editExgBank`); `if820Crc32(lib, data)` is the CRC a module image is
checked against; `p.if820UnsupportedReason()` gives why a module may not be updated as an
`If820Unsupported`; and `namesPlatform`, on the protocol and the dock, gives the `NamePlatform` that
wrote the name record read.
C ABI 48: `bluetoothModuleLabel(text)`, on the protocol and the dock, names the Bluetooth module as
every app shows it (`IF820 v1.4.18.18 test_249`); `p.if820ModuleBuild(banner)` reads the Infineon
test build the module runs; `if820UpdateOffered(lib, banner, version, build, replaces)` and
`if820UpdateInstalled(lib, banner, version, build)` say whether an image is an update for the module
and when the module runs it; and `p.if820UnsupportedFor(testBuild)` and
`p.if820UnsupportedReasonFor(testBuild)` refuse a test build's image to a Shimmer3R before
LogAndStream v1.01.027 (`BUILD_NOT_REPORTED`).
C ABI 51: `VerisenseSession`'s `query(query, t)` asks a Verisense for its status, its clock or its
BLE link's parameters, or for a faster BLE link, and `setTime(timeMs, t)` sets its clock. Each ends
with one "queryResult" event.
C ABI 53: `VerisenseSession`'s operations for production and service (`writeProductionConfig`,
`runHardwareTest`, `enterDfuMode`, `runThroughputTest`, `uploadHubFirmware`,
`stopFactoryTestReport`), four debug commands that erase and one that retires a block of the flash,
seven more queries, and `VerisenseMessages.buildProductionConfig`. An "operationResult" says which hardware test it was in
`test`.

C ABI 49: a docked unit gives its configuration and no calibrations, which are on its card, in
`/Calibration/calib_<the last four hex digits of its MAC>`, a calibration dump byte for byte.
`c.applyCalibrationDump(file)` gives that file to the configuration under edit (the records it
took): the blocks of the ranges in use take the file's records, as Consensys's configuration does,
and nothing else changes; a range change then writes the unit's own calibration for the new range,
not the range's default; `c.setCalibrationForRange(sensorId, range, offset, sensitivity, alignment,
calibTimeMs)` holds a calibration typed for any range, which a file given later leaves as typed; and
`c.calibrationDump()`, null until a file was given, is the dump to write back to the card after the
configuration is written through the dock, which the unit takes at undock. Not yet run on a device.

```ts
await session.probeAudio();
await session.probeEventChannel();
const c = session.editConfiguration()!;             // afresh: the probes decide its settings
c.set("ttl_input", 1);
c.applyFirmwareRules(session.protocol);             // what the firmware would correct
await session.writeConfiguration(c.bytes);
c.close();
await session.setEventStream(true);                 // EVENT_RECORDs to onEvent from now on
```

The files written beside a data file: `sdCompanionKinds(lib)` (events, and audio with .WAV and .AFP),
`p.sdCompanionPath(dataPath, kind, extension)` and `p.sdDataPathForCompanion(path)` pair them by
path; `FileRecords.parseEventFile(lib, bytes)`, `parseAudioWavHeader(lib, bytes, fileLength)` and
`parseAudioFingerprintFile(lib, bytes)` read each into a `FileRecords`, its `refusal` or its
`records`, each an object of the fields by name. An `SdDataFile` and an `SdSession` have
`buttonLogMode` and `audioMode`, the header's bytes 225 and 226 (null until read, and `audioMode`
for a Shimmer3).

**C ABI 33: reconnecting after a lost link.** `new Reconnector(lib, nowMs, policy?)` is the library's
`Reconnector`, made when the link is lost: no I/O and no timers, driven as the protocol is. Pass
the monotonic time to every call, `tick(nowMs)` when `nextDeadline` is due, and
`attemptSucceeded(attempt, nowMs)` or `attemptFailed(attempt, nowMs)` for each try it started;
`cancel()` stops it. Each returns what to do next, in order, as a `ReconnectAction`:
`{ kind: "start", attempt }`, `{ kind: "abandon", attempt, reason }` (`"timeout"` or
`"cancelled"`: release the try, then report it failed once it has unwound),
`{ kind: "failed", attempt, timedOut, nextDelayMs }` (`nextDelayMs` null when giving up),
`{ kind: "closeLate", attempt }` (a try given up on connected anyway: close it) and
`{ kind: "finished", outcome }` (`"connected"`, `"cancelled"` or `"gaveUp"`). A `ReconnectPolicy`
gives the waits, the backoff, each try's time, the settle after an abandoned try, and the limits on
tries and time (null for none); what it leaves out is `DEFAULT_RECONNECT_POLICY`'s.
`planStreamResume(lib, before, after)` (`/logandstream`) says what to send
once back: `"none"`, `"startStreaming"` or `"startStreamingAndLogging"`, from what was running when
the link was lost (`{ streaming, sdLogging }`) and the status read after (`{ streaming, sdLogging }`,
null for what it does not say, or null for no status). The firmware stops a stream on a lost link
and leaves an SD log running (log-and-stream-common `Comms/shimmer_bt_uart.c`,
`Sensing/shimmer_sensing.c`), so the log is started again only when the status says it ended, and
never on a guess. `ReconnectingSession` (above) runs both over a session. The reconnect traces
(`conformance/traces/common/reconnect_*`) replay through `Reconnector` and `planStreamResume`.

A host whose try is its own connect (an app's connect sequence, with its screens) runs the
`Reconnector` over timers with `startAutoReconnect(lib, { attempt, abandon, onAttemptFailed })`
(`src/autoReconnect.ts`): it calls `attempt` for each try, `abandon` for one that overran, was
cancelled or connected too late, and its `done` resolves with the outcome. A try that connects too
late is handed back with the reason it was given up on (`timeout` or `cancelled`), so a host can tell
a try that overran from one the user cancelled. A throw from `abandon` or `onAttemptFailed`, or a
promise from either that rejects, is ignored, and the reconnect goes on. Shimmer Capture's page
uses it; `test/autoReconnect.test.ts` runs it on a test's clock.

```ts
const r = new Reconnector(lib, monotonicMs());            // the link was lost now
r.tick(r.nextDeadline!);                             // [{ kind: "start", attempt: 1 }]
r.attemptFailed(1, monotonicMs());                   // [{ kind: "failed", attempt: 1, timedOut: false, nextDelayMs: 2000 }]
planStreamResume(lib, { streaming: true, sdLogging: true }, { streaming: false, sdLogging: false });
// "startStreamingAndLogging"
r.close();
```

**C ABI 50: the clock drift.** `new ClockDriftMonitor(lib, thresholds?)` measures how fast a
device's clock runs against the host's over a live link: no I/O and no timers, driven as the
protocol is. The host reads the device's clock every so often and gives each reading to
`add(hostS, deviceS, roundTripMs, monotonicMs)`. `hostS` is its wall clock at the middle of the
read's round trip and `deviceS` the device's clock, both in seconds since the Unix epoch;
`roundTripMs` and `monotonicMs`, its monotonic clock, are in milliseconds. `add` returns a
`ClockDriftEvent`, `{ kind, stepS }`, whose `kind` is one of `ClockDriftEventKind`'s. `READING` is
one more reading in the series. `HOST_STEP` is the host's wall clock set by `stepS` seconds (NTP),
seen as its wall and monotonic clocks disagreeing: the series starts again from this reading.
`DEVICE_STEP` is the device's clock stepping by `stepS` seconds: it is counted, and the reading
stays in the series. `ppm` is the drift in parts per million, the least-squares slope of device
less host against the host's time: positive for a device that runs fast, null until the series has
two readings at different times. `elapsedMinutes` is the time the series spans, and `deviceSteps`
and `hostSteps` count the steps. `readings` gives the series, oldest first, each a
`ClockDriftReading`: `hostS`, `deviceS`, `roundTripMs`, `monotonicMs` and `offsetS`, the device's
clock less the host's. A host that writes the device's clock calls `rebaseline()`, which drops the
readings and keeps the counts; `reset()` drops both. `thresholds` is
`{ deviceStepS, hostStepS }`, both or neither: the library's are 1 s and 0.5 s, and one alone
throws a `RangeError`. `csvRows(metadata?)` gives the series as a CSV file's rows: a
`# name: value` row for each of `metadata`'s entries, the names, then a row per reading. `close()`
frees the monitor, and a call after it throws.
*Added in C ABI 50 (DEV-1833). Tests: `test/clockDrift.test.ts`. Not run on a device: it needs none.*

**C ABI 32: each streamed sample's time on the device's clock.** `protocol.setSensorClockTime(true)`
gives a Bluetooth stream the RealTime channel, last of the channels: each sample's time on the
device's clock, calibrated, in milliseconds since the Unix epoch, as log-and-stream-common's
docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute timeline. It is off by default,
sends nothing, and takes effect when the channels are next listed, so set it before `connect`;
`protocol.sensorClockTime` reads it. A session takes it as an option, `{ sensorClockTime: true }`,
set before its handshake. The last clock read before the stream (`readRealTimeClock`) anchors it:
exact on a Shimmer3R, whose packet timestamp is the low 24 bits of the clock the read returns;
estimated on a Shimmer3, whose clock is the counter plus an offset the firmware never sends over
Bluetooth, taken from the read's midpoint against the arrival of the packet with the least delay
in the stream's first 500 ms (its first samples are held until then); and with no read
since the clock was last set, or a status saying it was never set, the first packet's arrival on
the host's clock, as the Java driver's System_Timestamp_Plot. Samples are spaced by the device's
counter in every case, and a gap longer than half the counter's period has its hidden wraps added
back from the host's clock (Timestamp is left as the Java driver computes it). `protocol.timeline`
(and the session's) says how the stream was placed, null until its first sample: a `Timeline`, its
`source` (`TimelineSource.HOST`, `ESTIMATED` or `EXACT`), `firstSampleMs`, `uncertaintyMs` (0 exact,
half the read's round trip estimated, NaN the host's), `recoveredWraps`, `wrapMarginMs` (exact
only, NaN otherwise) and, from C ABI 37, `skewMs`: the device's clock minus the host's at the clock
read (the value read against the host's clock at the read's midpoint, above 0 when the device is
ahead), NaN the host's.

```ts
const session = new ShimmerSession(lib, link, { sensorClockTime: true });
await session.start();                  // the channels end with RealTime
await session.readRealTimeClock();      // the anchor
await session.startStreaming();
// ... once samples have come:
session.timeline;                       // { source: TimelineSource.EXACT, firstSampleMs, ... }
```

**C ABI 31: the clock set with a configuration written over the dock.** A `DockProtocol`'s
`writeConfiguration` now sets the device's clock to the wall clock first (WRITE RTC_CFG_TIME,
stamped when sent), as Consensys writes a docked device's configuration
(BasicDock.CallableWriteConfig), even when no chunk differs. If the device does not acknowledge the
clock, no chunk is sent. The result's message then starts "the clock set to the wall clock, then "
or "the clock not set, so ". It is on by default: `dock.setClockWithConfiguration(false)` turns it
off, and `dock.clockWithConfiguration` reads it. It sends nothing, and a write takes the setting as
it is when called. `DockSession` has both too, and `writeConfiguration(data, { setClock })` decides
for one write alone, leaving the setting as it was.

```ts
await session.writeConfiguration(c.bytes);                      // the clock, then the chunks
await session.writeConfiguration(c.bytes, { setClock: false }); // this write leaves the clock alone
```

**C ABI 30: what to tell a person about the calibrations.** `protocol.calibrationWarnings` (and
the session's) lists, from what the handshake read, each calibration the device holds that a host
should warn about, as the Java driver warns of it: each a `CalibrationWarning`, its `key`, stable for
a host to tell them apart, and its `message`. Today there is one, `stale_ln_accel_default`: a
Shimmer3 whose own low-noise accel calibration is the pre-2025 default record (offset 2253 and
sensitivity 92 on every axis, with the Kionix alignment), which reads about 17 % high. The record
stays in force, so decoded values are unchanged: show the warning once a connection, and let the
user recalibrate. An `SdDataFile` has `calibrationWarnings` too, from its header. Each is empty until
the handshake, or the header, has been read.

```ts
for (const w of session.calibrationWarnings) show(w.message); // once READY; w.key tells them apart
```

**C ABI 28: the checksum mode the handshake turns on.** `protocol.setHandshakeCrcMode(mode)`, or
the session's `handshakeCrcMode` option, chooses it: 0 none, 1 (the default, as the Java driver) or
2 bytes, for a host that wants its own mode without a second `setCrcMode` once READY (it throws a
`RangeError` for anything else). Set it before `start`; for 0 the handshake sends SET_CRC 0, as a
device whose last link dropped unseen keeps that link's mode, and nothing from the device is then
checked. The handshake sends SET_CRC only where the firmware has it, 1 or 2 only where it keeps
checksums, and 1 byte where it refuses 2; `protocol.crcMode` gives the mode in force and
`protocol.handshakeCrcMode` the setting.

```ts
const session = new ShimmerSession(lib, link, { handshakeCrcMode: 2 }); // SET_CRC once, with 2
```

**C ABI 27: the factory test's text, the clock, and reading again.** `protocol.setRealTimeClockAt(atMs)`
sets the device's clock to a time in milliseconds since the Unix epoch, as `setRealTimeClock` sets
it to now (it throws a `RangeError` for a time that is not a whole number from 0).
`protocol.setAutoClock(false)` keeps the library from setting the clock on its own, at the
handshake and before a logging start, and `protocol.autoClock` says which it does.
`protocol.inquire()` asks for the channels again (CONFIGURING, then READY, "initialised" and one
"commandResult", command 0x01), and `protocol.readCalibrationDump()` reads the calibration dump
again (CONFIGURING, then READY and one "commandResult", command 0x9A, complete when a whole dump is
held). A factory test's report also comes as FACTORY_TEST_REPORT_TEXT events, the next part in
`message`; joined, they are the FACTORY_TEST_RESULT's report. The session has them as promises:

```ts
const session = new ShimmerSession(lib, link, { autoClock: false }); // the clock left alone
await session.setRealTimeClock(Date.UTC(2026, 0, 1));  // or setRealTimeClock() for now
const reply = await session.inquire();                 // the inquiry reply, as inquiryResponse
const dump = await session.readCalibrationDump();      // the dump, as calibrationDump
const stop = new AbortController();
const result = session.factoryTest(2, { onText: (text) => show(text), signal: stop.signal });
stop.abort();                                          // rejects at once with the signal's reason
await session.whenFactoryTestIdle();                   // READY once the device has finished
```

`inquire()` and `readCalibrationDump()` reject with the result's message when it is not complete (a
dump erased, or a Shimmer3 without one). The device cannot be stopped mid-test, so an aborted
`factoryTest` leaves the session FACTORY_TESTING until the report ends, goes quiet for 10 s after
TEST START, or runs out its suite's time and the rest is swallowed, and READY then by itself; a call that needs READY made before then is refused, so await
`whenFactoryTestIdle()` first.

**C ABI 26: the bytes the protocol last read.** For a host with its own device model:
`protocol.calibrationDump` is the device's calibration dump as the handshake, or the read-back
after a configuration or dump write, read it (its two length bytes, then as many bytes as they say;
a copy), and `protocol.writeCalibrationDump(bytes)` writes one in that form (chunks of 128 from
address 0, then read back, ending as `writeCalibration` ends); `calibrationDump` is null on a
Shimmer3 before LogAndStream v0.6.7, before the handshake reads it, from a write's start until its
read-back has read it again, and when its length reads 0xFFFF (erased). `protocol.inquiryResponse`
is the last inquiry reply's payload after its opcode, and `inquiryChannelIds` its channel IDs in
packet order (empty for none). `protocol.statusBytes` is the last status's bytes as received, and
`statusPushed` whether the firmware pushed it unasked (true) or it answered a GET_STATUS the core
sent (false), told by when it came. Each is null until read. The session has `calibrationDump` and
`writeCalibrationDump` too.

**C ABI 24: the SR number.** The board's identity, programmed as Consensys's factory build does:
`protocol.writeExpansionBoard(boardId, revision, specialRevision)` writes the whole 16-byte page over
Bluetooth and reads it back (one "commandResult", command 0x64, complete only if the board reads
back as written); `dock.writeExpansionBoard(...)` does it over the dock (the WRITE_EXPANSION_BOARD_ID
request's result, MALFORMED_REPLY where the page reads back otherwise). An ID of 0 or 255 is refused
unsent, and a value that is not a byte throws a RangeError. `srBoards(lib, hardwareVersion)` lists
the boards to offer (`SrBoard`: `id`, `name` and `label`, "ECG/EMG/Resp (SR47)").

**C ABI 23: a Verisense session's operations, the button mode in two parts, a host's Verisense
utilities.** A `VerisenseSession` runs one operation at a time from READY, each ending with an
"operationResult" event (`operation`, a `VerisenseOperation`; `command`, the `VerisenseDebugCommand`
where it is one; `complete` and `message`), the state left as it was: `readCalibration()` (a
"calibration" event first: `blocks`, null where the bytes are not a blob, and `bytes`, for
`parseVerisenseCalibration`), `writeCalibration(blob)` (from firmware v2.00.006),
`max86xxxLedTest(start)` (where it does not pass, a "ppgLedTestFailed" first: `failure`, a
`VerisensePpgLedTestFailure`, and `hasMax86xxx`, true, false or null; PPG_COMMS is a PPG bus fault on
a board with one, not dead LEDs), `debugCommand(command, arg0, arg1)` (the two the device answers
with a "debugReply", `command` and `bytes`; the payload CRC check then with "payloadCrcErrors",
`bankIndexes`, at most `VERISENSE_PAYLOAD_CRC_CHECK_MOST`) and `runFactoryTestReport(hardwareMajor,
hardwareMinor, hardwareInternal, suite, quietMs)` ("factoryTestReportText" events as the text comes,
then "factoryTestReport": a `FactoryTestOutcome` and the whole report, for
`FactoryTestReport.parseVerisense`; given up after `VERISENSE_REPORT_QUIET_MS` of quiet by
default). A number out of its range throws a `RangeError`, nothing sent. `verisenseOperationName`,
`verisenseDebugCommandName` and `verisensePpgLedTestFailureName` give the library's names
("led_test", "ppg-comms").

Configuration byte 232's `button_mode` holds two settings a host can show apart:
`splitButtonMode(lib, raw)` gives its `recordsPresses` and `logging` (a `ButtonLogging`: AS_BEFORE,
NONE, SINGLE_PRESS, DOUBLE_PRESS), as the firmware reads the byte; `joinButtonMode(lib, recordsPresses,
logging)` the `ButtonMode` to set, null where the firmware has none for the two
(`canRecordPressesWith(lib, logging)`); `withPressRecording(lib, raw, userButtonEnable)` turns
recording on in a value; `buttonLoggingOptions(lib)` lists the choices with their labels.

`new VerisenseUtilities(lib)` makes a `VerisenseUtilities`, what a host does around a Verisense, named by
the library so that every host does it the same: `parseAdvertisedName(name)` (prefix, passkeyId,
uniqueId; null for a name that is not one), `buildAdvertisedName`, `macIdFromName`, `pairingPin(id)`,
`defaultPasskeyForId`, `deviceFileTag`, `uploadBinaryFileName`, `calibrationFileName`,
`parsedCsvFileName`, `sensorFolderSegments` (under the last, `VerisenseUtilities.BINARY_FILES`,
`CALIBRATION_PARAMETERS` and `SENSOR_CALIBRATION`), `applyDuplicateSuffix`,
`nextAvailableDuplicateFileName(name, existing)`, `chargerStatusText` and `firmwareVersionText`.
Where the library refuses, a `RangeError` says why in its words.

```ts
const u = new VerisenseUtilities(lib);
const name = u.parseAdvertisedName("Verisense-01-2107150342A9"); // prefix, passkeyId, uniqueId
const pin = u.pairingPin(name!.uniqueId);                         // "175169"
s.runFactoryTestReport(68, 9, 258, 0);   // the device's own hardware version; then receive() and
                                         // tick() until its "operationResult"
```

**The dock protocol** (C ABI 17): `new DockProtocol(lib)` makes a `DockProtocol`, what a Shimmer3R speaks over its
USB-C port and a docked Shimmer3 over its dock's UART, driven as `LogAndStreamProtocol` is. Each
request ends with a DOCK_RESULT event (`DockResult.of(e)`: a `DockRequest` and a `DockOutcome`), the battery, the
clock and the factory test's result being the protocol's own events; `editConfiguration()` edits what
it read, and `readNames(record)` and `buildNames(names)` read and build the name record in the
expansion board's memory. `DockSession` runs one over a `Link`, each command resolving with its
result. What the dock answers that Bluetooth does too, it answers through the same calls as
`ShimmerSession`, with the same results: the battery, the clock read and set, the Bluetooth module's
version, `writeConfiguration` and `readConfigurationMemory`, `readExpansionBoardMemory`,
`writeExpansionBoardMemory` and `writeExpansionBoard`, the names and the factory test. An
application can drive either session through those without asking which link it has. `UsbSerialLink`
(`/web`) is the USB link over Web Serial (`bindings/HOST.md`: 115200 8N1, no flow control, RTS
asserted, and DTR as Consensys sets it, from the port's USB vendor: deasserted on an FTDI port, a
Shimmer3's dock or a base's, asserted on a Shimmer3R's USB-C port). `TraceSensor` given the dock
traces answers as a sensor on USB (`test/dock.test.ts`).

**A multi-slot dock** (C ABI 18, `/smartdock`): `new SmartDockProtocol(lib)` makes a
`SmartDockProtocol`, a Base6's or a Base15's command port, driven as `DockProtocol` is. `connect()`
reads the base's version (`smartDockVersion`, `slotCount`) and its slots; `readOccupancy()`,
`readActiveSlot()`, `selectSlot(slot, SlotAccess.WITHOUT_SD_CARD or WITH_SD_CARD)` and
`disconnectAllSlots()` each end with a SMARTDOCK_RESULT event (`SmartDockResult.of(e)`: a
`SmartDockRequest` and a `SmartDockOutcome`), after an OCCUPANCY (`occupancy`) or an ACTIVE_SLOT
(`ActiveSlot.of(e)`); SMARTDOCK_RESTARTED says the base restarted. A slot select resolves once the
slot has settled (`SETTLE_WITHOUT_SD_CARD_MS`, `SETTLE_WITH_SD_CARD_MS`): from then the base's other
port, the Shimmer's UART, is that slot's Shimmer's, for a `DockSession`, which ends before the next
slot change. `SmartDockSession` runs a base over a `Link`, and `requestSmartDockPort()` (`/web`)
asks for one of its ports by the FT4232H's USB ids (`bindings/HOST.md`, the base's link).
`TraceSensor` given the smart dock traces answers as a base (`test/smartDock.test.ts`).

**The NeuroLynQ Span** (C ABI 41, `/neurolynq`): `new SpanProtocol(lib)` makes a `SpanProtocol`, the USB dongle that polls
NeuroLynQ's nodes over an 802.15.4 radio, on its own serial port (230400 baud, RTS on, DTR off),
driven as `DockProtocol` is. `connect()` identifies the Span and reads its radio settings
(`spanVersion`, a `SpanVersion`; a SPAN_SETTINGS event, `SpanSettings.of(e)`); `readSettings()`, `writeSettings({ channel,
group, address, windowTicks })` and `spectrumScan()` (a SPECTRUM event, `spectrum` in dBm from 2400
MHz) go to the Span itself. `requestData`, `requestStatus`, `startRecording`, `stopRecording`,
`stopAll`, `testCommand` (`SpanTest`), `sync` and `send` go to one node by its address or to every
node (`SPAN_BROADCAST`); a node's answer is a NODE_DATA (`NodeData.of(e)`) or NODE_STATUS
(`NodeStatus.of(e)`) event, any other frame a RADIO_FRAME, each with its `RadioFrame.of(e)`
(addresses, AM id, RSSI, the times and the payload). A command to every node ends once the nodes' slots are over: `setSweep(windowTicks,
highestAddress)` says how long. Every call but `connect()` ends with one SPAN_RESULT (`SpanResult.of(e)`: a
`SpanRequest` and a `SpanOutcome`), in the order the calls were made; one before READY, or with an
argument not taken, ends NOT_SENT and sends nothing, in its turn if another call is under way. The
Span traces are in `conformance/traces/neurolynq/`, which this binding replays (`test/traces.test.ts`);
`test/span.test.ts` checks the typed events by name.

`SpanSession` runs a `SpanProtocol` over a `Link`, as `SmartDockSession` runs a base: `start()`
opens the link and resolves once the Span is identified and its settings read (`identity`,
`version`, `settings`). Each command resolves with a `SpanReply`: its `result`, the radio `frames`
that came while it was under way (for a command to every node, the nodes' answers in its sweep),
and `sentMs`, when the port took its write, which a node's slot is measured from. Calls made while
one is under way wait their turn. Every event also goes to `onEvent`, and what that throws is reported
as an uncaught error, while the session carries on. The port lost ends what is
awaited UNFINISHED and calls `onEnded`. So does a port that has not taken a write within 2 s, the
Span's reply time: a Span's port takes a frame at once, and one that does not is no longer being
read, so a write to it may never end. `close()` does not wait on such a write. In a browser the link is `/web`'s `SpanSerialLink`
(`bindings/HOST.md`, the Span's link): `requestSpanPort()` asks for an SR9's ports or the nRF52840
Span's by their USB ids (on an SR9, choose the second), `allowedSpanPorts()` lists those the page
may already open, and the link refuses, before sending anything, a Nordic port that is not a
Span's: a Verisense reads a Span's frame as a write to its configuration (`notASpanPort`).

```ts
import { SPAN_BROADCAST, SpanSession } from "@shimmerresearch/host-core/neurolynq";
import { SpanSerialLink, requestSpanPort } from "@shimmerresearch/host-core/web";

const span = new SpanSession(lib, new SpanSerialLink(await requestSpanPort()));
await span.start();
span.setSweep(131, 2); // the nodes' window, 4 ms, and the highest address: an 8 ms sweep
const polled = await span.requestStatus(SPAN_BROADCAST);
for (const f of polled.frames) console.log(f.frame.source, f.frame.rssiDbm);
await span.close();
```

`test/spanSession.test.ts` runs a session over a scripted Span answering with captured bytes, and
checks the port's settings and the refusal.

**A NeuroLynQ node over its own link** (C ABI 42): `new NodeProtocol(lib)` makes a `NodeProtocol`, a ShimmerGQ in
its dock or a Verisense running NeuroLynQ's node firmware over USB, driven as `SpanProtocol` is
(`bindings/HOST.md`, the node's own link). `connect()` identifies the node and reads its MAC, its
identity page and its stored radio settings (`kind`, a `NodeKind`; `nodeVersion`, `mac`, `board`,
`storedSettings`). `readBattery()` (a BATTERY), `readRealTimeClock()` (a REAL_TIME_CLOCK),
`setRealTimeClock()`, `readClockSetTime()` (`clockSetTimeMs`), `readInfoMem(offset, length)` (a
NODE_INFOMEM), `writeInfoMem(offset, bytes)`, `readRadioSettings()` and `readLiveRadioSettings()` (a
NODE_RADIO_SETTINGS, `stored` saying which), `writeRadioSettings(settings)`, `setLed(NodeLed.*)` and
`enterBootloader(seconds)` each end with one NODE_RESULT (`NodeResult.of(e)`: a `NodeRequest` and a
`NodeOutcome`). A ShimmerGQ's differences are in the result's text: a radio settings write stored
but not applied until it next starts, live settings of zero before its radio first starts, and no
bootloader entry (NOT_SENT). Node traces are in `conformance/staged-traces/node/`, which this binding
replays.

`NodeSession` runs one over a `Link`: `start()` resolves once the node is identified (`identity`),
and each command resolves with a `NodeReply` (`result`, and what it read: `battery`,
`realTimeClockMs`, `infoMem`, `settings` and `stored`). In a browser the link is `/web`'s
`NodeSerialLink`: `requestNodePort()` asks for a GQ dock's ports or a Verisense's (on a dock, choose
the second). It runs the library's probe (`probePort`'s) on the port before the session speaks, and
opens only for a ShimmerGQ or a Verisense running NeuroLynQ's node firmware. On a Verisense's port,
and on one with no USB ids, the Verisense's own status read goes first, for `PROBE_TIMEOUT_MS` at
least, and the link refuses to open if it is answered, since a stock Verisense would read a node
request as a write to its configuration. A Verisense's bootloader is sent nothing, and a Span, a
silent port and any other device are refused; a refused port is closed.

```ts
import { NodeLed, NodeSession } from "@shimmerresearch/host-core/neurolynq";
import { NodeSerialLink, requestNodePort } from "@shimmerresearch/host-core/web";

const node = new NodeSession(lib, new NodeSerialLink(lib, await requestNodePort()));
await node.start(); // node.identity: "ShimmerGQ, hardware 57, firmware 1.1.1, MAC ..."
const { battery } = await node.readBattery();
await node.setRealTimeClock();
await node.writeRadioSettings({ ...node.storedSettings!, channel: 20 });
await node.close();
```

`test/nodeSession.test.ts` runs a session over a scripted GQ answering with captured bytes, and
checks the port's settings and the Verisense check.

**A Verisense node's storage** (C ABI 42) is read over the same link. `NodeProtocol`'s
`readStorageInfo()`, `readStorageSession(index)`, `readStorageFiles(handle)` and `listStorage()`
say what it holds (NODE_STORAGE_INFO, NODE_STORAGE_SESSION, NODE_STORAGE_FILES);
`readStorageWindow(handle, file, offset, length)` is one READ burst (NODE_STORAGE_WINDOW, losses
kept, not failed) and `readStorageFile(handle, file, size)` a file whole (NODE_STORAGE_PROGRESS,
then NODE_STORAGE_DATA; READ_FAILED if it cannot be). `downloadStorage(stamp)` reads every session
into NeuroLynQ's Backup tree and checks each file before handing it over (NODE_STORAGE_PLAN, then a
NODE_STORAGE_FILE for each, with its `path` below the Backup root); REFUSED says why a download
cannot run or a file is not to be published. `eraseStorage(NodeStorageErase.*, handle)` and
`formatStorage(NodeStorageFormat.*)` change it. A ShimmerGQ has none of this on its dock link: its
sessions are on its SD card, and every storage call to one is NOT_SENT.

`NodeSession` has the same commands, and its `NodeReply` gathers what they read: `storage`,
`sessions` (each with its `files`), `files`, `window`, `data`, `plan` and `downloaded`. Publish a
download's files only when it ends COMPLETE, then erase each session it listed:

```ts
import { NodeStorageErase } from "@shimmerresearch/host-core/neurolynq";

const download = await node.downloadStorage("2026-12-10_14.05.00");
if (download.result.complete) {
  for (const f of download.downloaded) await publish(f.path, f.bytes);
  for (const { session } of download.sessions) {
    await node.eraseStorage(NodeStorageErase.ONE, session.handle);
  }
}
```

A host that would rather stage each file as it comes takes the NODE_STORAGE_FILE events from the
session's `onEvent`.

**A NeuroLynQ node's files** (C ABI 42). A Verisense NeuroLynQ node logs each session as the files a
ShimmerGQ writes to its SD card, and a host downloads them into NeuroLynQ's Backup tree,
`<stamp>/<mac>/data/<trialName>_<configTime>/<shimmerName>-<NNN>/<NNN>`, from which NeuroLynQ
imports them. `checkGqFile(lib, bytes, { mac, recordBytes })` checks one from its bytes: the header
(`GqFileHeader`), the block layout, the records' timestamps, and `problems`, why it should not be
imported (empty for a good file). A node's record size comes from its header; a ShimmerGQ's own
file needs `recordBytes` (13 with GSR, ECG and the heart rate). `nodeRecords(lib, bytes)` reads a node's
records. `planNodeBackup(lib, mac, listed, stamp)` lays out the sessions and files a node listed,
and throws `NodeStorageError` for a MAC or a folder name no Backup folder can have;
`verifyNodeBackupFile(lib, plan, i, data, mac)` checks each file once it is downloaded whole, and
throws `NodeStorageError` for one not to be published; `nodeStorageRefusal(lib, state, flags)` says
why a node's storage cannot be downloaded in the state its INFO gives. Reading the files off the
node is a node session's.

```ts
const plan = planNodeBackup(lib, mac, listed); // listed: [{ session, files: [{ file, size }] }]
for (const [i, f] of plan.files.entries()) {
  const data = await readFromNode(f.session.handle, f.file, f.size);
  verifyNodeBackupFile(lib, plan, i, data, mac); // throws NodeStorageError: publish nothing
  await stage(f.segments, data);
}
```

`test/neurolynqFiles.test.ts` checks a real ShimmerGQ file, the node firmware's golden files and
files built here, the plan and its refusals.

**A NeuroLynQ trial's plan** (C ABI 42): a `NeuroLynqPlanner` (`new NeuroLynqPlanner(lib)`) works out what the NeuroLynQ
application works out when a trial starts, and sends nothing. Slots: a node answers a broadcast
(low byte of its address - 1) x window after it (`slotIndex`, `expectedSlotOffsetMs`,
`windowMsFromTicks`, `ticksFromWindowMs`, `sweepDurationMs`, `addressesCollide`), and
`inferWindowMs` fits the window from replies' timing; check its `residualMs` before its `windowMs`,
since replies through an FTDI bridge with its latency timer at 16 ms fit a window that is not there.
Channels take a spectrum as a SPECTRUM event gives it (`SpanSession.spectrum`, 86 points, null for
none): `surveyChannels` rates each channel 11 to 26 (`occupiedDbm`, the loudest of the centre and
1 MHz either side, or the centre alone with `{ metric: "centre" }`), `rankChannels` puts the
quietest first (a tie to 15, 20, 25 or 26, then the lower channel), `assignChannelsToSpans` gives
each Span a different one, and none when no real reading came back (`isAnyChannelRated`). The
application ranks not one sweep but a survey: `spectrumAccumulator()` takes each SPECTRUM, is
`complete` after more than 200, and `reduce()`s each frequency to its 99th percentile. Pairing:
`planPairing(nodeIds, spans)` deals the nodes across the Spans, numbering each with the lowest
address free on its Span's channel (1 to 99), and says why a node was not placed (`unpaired`,
`UnpairedReason`); `planTrial(spectrum, spanIds, nodeIds)` does both, a Span given no channel taking
no nodes.

**What is at the other end of a port** (C ABI 42): `probePort(lib, link, { usb })` opens the link,
asks, and closes it once the library has decided: a `"span"`, a `"gq"` or a
`"verisense-neurolynq"` node by its READ VER reply, `"unknown"` for another reply,
`"verisense-native"` for a standard Verisense, `"verisense-dfu"` for its bootloader (sent nothing),
or `"silent"`, with the `steps` that show why. The order is the library's, and a matter of safety:
`$` is a write of a Verisense's operational configuration, so on Nordic's vendor ID (a Verisense or
NeuroLynQ node is 1915:520F, the nRF52840 Span 1915:5210) and on a port with no ids, READ STATUS
(`11 00 00`) goes first and `$` only once that has gone unanswered; behind an FTDI bridge (0403:6010)
READ VER goes first. `usbHintOf(port)` gives a Web Serial port's ids, and `usbPortKind` (with
`isVerisenseDfu`, `isNordicVid`, `isShimmerBridge`) what they alone say. Open the port again with
the link its role calls for.

```ts
import { NeuroLynqPlanner, probePort, usbHintOf } from "@shimmerresearch/host-core/neurolynq";
import { UsbSerialLink, requestUsbSerialPort } from "@shimmerresearch/host-core/web";

const port = await requestUsbSerialPort();
const found = await probePort(lib, new UsbSerialLink(port), { usb: usbHintOf(port) });

const planner = new NeuroLynqPlanner(lib);
const survey = planner.spectrumAccumulator();
while (!survey.complete) { await span.spectrumScan(); survey.add(span.spectrum!); }
const plan = planner.planTrial(survey.reduce(), ["span-a"], ["node-1", "node-2"]);
survey.close();
```

`test/neurolynqPlan.test.ts` plans over a survey of 201 sweeps captured from a Span, and
`test/neurolynqProbe.test.ts` probes ports that answer as each device does.

## Build and test

From the repository's root, the module; then here:

```
cargo build --release --target wasm32-unknown-unknown

cd bindings/typescript
npm ci
npm run typecheck
npm test          # every conformance trace through this API, and the API itself
npm run build     # dist/: the package, JavaScript with its type declarations
npm pack          # the npm package: tools/prepack.mjs adds the module and the licence first
```

The tests run the TypeScript directly (Node 22.18 or later), against
`target/wasm32-unknown-unknown/release/shimmer_host_core.wasm`, or the file
`SHIMMER_HOST_CORE_WASM` names. Each replays every trace in `conformance/traces` and must
reproduce it exactly, as every binding does. The replays and the tests that do not load the module themselves are in
`test/conformance`, written for any engine and with no Node in them: the React Native example app
runs the same ones on the native core.

Each test has two minutes, here and in the React Native package's Node tests. The slowest takes
under 40 s. A test that waits for something that never comes fails at the limit: `--test-force-exit`
ends its file even when a timer the test left running would keep Node alive, so the run ends
instead of hanging until CI stops the job.

## The example: streaming over Web Bluetooth

`examples/shimmer-ble.ts` runs one session on the host above: connect, stream for a time or run
the data-rate test, and stop. `examples/browser/` is a page around it: connect with the browser's
chooser, see the calibrated values, and save the samples as CSV.

```
npm run example:browser       # then open http://localhost:8080/browser/ in Chrome or Edge
```

`?name=Shimmer3R-2F31` on the page's address offers only the devices whose names start so.

On hardware: the host `ShimmerSession` replaced, the same protocol calls written out by hand in
this example, streamed a Shimmer3R (LogAndStream v1.01.022, 256 Hz) over BLE for 10 s with no
samples missing, and ran its data-rate test at 76.6 KiB/s. That ran in Node,
over bleak, because Node has no Web Bluetooth of its own: the `webbluetooth` package's 7.x
releases are missing a file, and 6.6.0 on Windows reports no names and cannot write to the
Shimmer3R. `ShimmerSession` itself has so far run against the recorded sensor only, and nothing
here has run with a Shimmer3.

## Shimmer Capture (Rust)

`examples/capture/` is a Shimmer Capture page on this binding alone, through `ShimmerSession`:
connect over BLE, see the sensor, stream, plot, record to CSV, write the sampling rate and run
the data-rate test. `?mock=1` adds the recorded sensor. See its README.

```
npm run example:capture       # then open http://localhost:8129/
```

C ABI 34: on `Configuration` `sensorUnavailable(key)`, `exgModes` / `exgMode` / `setExgMode(i)`, `rateRows` and `settingGate(key)`.

C ABI 34: `LogAndStreamProtocol.readConfiguration()`: a real re-read from the unit, replacing the copy the handshake took (`configuration`) and ending with one `CommandResult` (0x8E, how many bytes differ from what was held). On `ShimmerSession` it is `readConfiguration()`, resolving with that result. It writes nothing. The calibration dump is read again by `readCalibrationDump()` (C ABI 27).

C ABI 36: `DockProtocol.calibrations`, `calibrationWarnings` and `configRewrittenRanges`, the docked device's as `LogAndStreamProtocol` gives a connection's (the same `Calibration`, `CalibrationWarning` and `RewrittenRange`), and on `DockSession` too. The dock reads no calibration dump, so the calibrations are the configuration's blocks for the ranges in use over each sensor's defaults; all three are empty before the configuration is read.

C ABI 37: `Timeline.skewMs`, the device's clock minus the host's at the clock read that anchored the stream (the value read against the host's clock at the read's midpoint; NaN on the host's clock). `timeline_values` gives six values.

C ABI 38: a call made in a state that does not take it is refused unsent, a DISCARDED event saying why, and the session goes on (it failed the protocol before; an argument a call does not take still does); on `ShimmerSession` its promise rejects at once with that reason. `protocol.setKeepAlive(false)` turns off the status read that keeps a quiet READY link awake, and `protocol.keepAlive` says which it does. `ShimmerSession` takes its `keepAlive` option, else the link's own `keepAlive`, else true: `GattLink`, and so `BleLink` and React Native's `BlePlxLink`, turn it off, since BLE does not slow when left quiet. None is read while the device logs to its SD card.

C ABI 35: `LogAndStreamProtocol.writeRunningSettings({ rateHz, sensors, gsrRange, internalExpPower })`: the rate, the enabled sensors' three bytes (the configuration's bytes 3 to 5), the GSR range and the internal expansion power set on the running device by their own setting commands, each only if it differs, then the channels again: one `ConfigurationResult`. The firmware copies each value into its configuration image as a configuration write does, and the held `configuration` is not changed (read it afresh). On `ShimmerSession` it is `writeRunningSettings(...)`. The Capture app does not use it.

C ABI 34: `LogAndStreamProtocol.configRewrittenRanges` (`RewrittenRange`), on `ShimmerSession` too. The Capture app saves and loads the raw calibration dump (`calibrationDump`, `writeCalibrationDump`, C ABI 26) as a `.bin` and compares a configuration's read-back apart from the bytes the library lists.

C ABI 42: `NodeProtocol`, a NeuroLynQ node over its own link (above); `new NodeProtocol(lib)` makes one. `NodeSession` runs one over a link, and `/web`'s `NodeSerialLink` is a node's port.

C ABI 41: `SpanProtocol`, the NeuroLynQ Span (above); `new SpanProtocol(lib)` makes one. `SpanSession` runs one over a link, and `/web`'s `SpanSerialLink` is a Span's port.

C ABI 42: a NeuroLynQ trial's plan (`new NeuroLynqPlanner(lib)`, `SpectrumAccumulator`) and a serial port's probe (`probePort`), above.

C ABI 39: `protocol.setStreamKeepAlive(true)` has the library write to the device every 2 s while streaming (DUMMY_COMMAND where the firmware takes it unanswered, otherwise a status read), and `protocol.streamKeepAlive` says whether it does; off by default. A host turns it on for an Android Bluetooth Classic link, which Android puts into sniff mode once the phone has written nothing for 5 s; Web Serial on a PC does not sniff a streaming link, and BLE has no sniff mode.

C ABI 40: `protocol.setFirstStreamQuiet(true)` has the first command after a Shimmer3R's handshake, whichever it is, wait until the host has written nothing to the device for 2.5 s; off by default. macOS reads a connected device's name by itself shortly after the app's writes stop, and a Shimmer3R that is busy then (streaming hard, sending an SD file, just after a logging start) often never answers it, after which no write leaves the Mac (DEV-1622). A command made 2.5 s or more after the handshake is not held, nor any command after a link's first, nor a Shimmer3; no event says a command is held, and the next deadline is when it goes. `protocol.firstStreamQuiet` says whether it does. A link says whether its session turns it on (`Link.firstStreamQuiet`): `GattLink` does in a browser on a Mac (`onMac`), and `ShimmerSession` takes it from its link unless its handlers give `firstStreamQuiet`.
