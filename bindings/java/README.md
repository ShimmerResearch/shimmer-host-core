# shimmer-host-core for Java

The Java binding: the core's C ABI through JNA, for Java 8 and later. `../android` builds the same
sources as an Android library. `../HOST.md` says what a host does with the binding; this page says
where its classes are.

## Packages

One package for each product family, and the root package for what more than one family uses:

| Product | Package |
|---|---|
| Shimmer3, Shimmer3R, and a Shimmer in its dock | `com.shimmerresearch.hostcore.logandstream` |
| Consensys Base6, Base15 | `com.shimmerresearch.hostcore.smartdock` |
| Verisense | `com.shimmerresearch.hostcore.verisense` |
| NeuroLynQ: the Span and its nodes | `com.shimmerresearch.hostcore.neurolynq` |
| A Shimmer3R's Bluetooth module (IF820) | `com.shimmerresearch.hostcore.if820` |
| What more than one family uses | `com.shimmerresearch.hostcore` |

- **The root package:** `Event`, `Output`, `Channel`, `State` (a device's state), `Battery`,
  `FieldRecord` (a record of named fields), `Setting` and `SettingOption` (a setting and its
  choices), `FactoryTestReport`, `FileRecords`, `Reconnector` with `ReconnectPolicy` and
  `ReconnectAction`, `ClockDriftMonitor` with `ClockDriftEvent`, `ClockDriftEventKind` and
  `ClockDriftReading`, `RecordedDevice` (the recorded sensor) and `NativeLibraryCheck`. It imports
  no family.
- **`com.shimmerresearch.hostcore.internal`:** `NativeLibrary`, the JNA interface to the C ABI. It is
  public only so that each family's package reaches it. It is not the binding's API, and it changes
  with the C ABI.
- **No family imports another.** A Shimmer in a Base6 is reached by a `SmartDockProtocol` on the
  base's command port and a `DockProtocol` on the port the base routes the slot to, each from its
  own package.

C ABI 50 adds the clock drift: how fast a device's clock runs against the host's, measured over a
live link. A `ClockDriftMonitor` has no I/O and no timers of its own: `new ClockDriftMonitor()`
takes the library's thresholds, and `new ClockDriftMonitor(deviceStepS, hostStepS)` the host's, in
seconds. The host reads the device's clock every so often and gives each reading to
`add(hostS, deviceS, roundTripMs, monotonicMs)`. `hostS` is its wall clock at the middle of the
read's round trip and `deviceS` the device's clock, both in seconds since the Unix epoch.
`roundTripMs` is the read's round trip and `monotonicMs` its monotonic clock, both in milliseconds.
`getPpm()` is the least-squares slope of device less host against the host's time, positive for a
device that runs fast, and null until the series has two readings at different times.
`getElapsedMinutes()` is the time the series spans. `add` returns a `ClockDriftEvent`: its `kind`,
a `ClockDriftEventKind`, says what the reading showed, and its `stepS` by how many seconds, 0 for
none. `READING` is one more reading in the series. `HOST_STEP` is the host's wall clock being set
(NTP), seen as it and the monotonic clock disagreeing about the time since the last reading by more
than 0.5 s. The series then starts again from that reading, and `getHostSteps()` counts it.
`DEVICE_STEP` is the offset moving by more than 1 s between readings, so the device's clock
stepped: `getDeviceSteps()` counts it, and the reading stays in the series. A host that writes the
device's clock calls `rebaseline()`, which drops the readings and keeps the counts, as the write
moves the offset; `reset()` drops both, for a new measurement. `getReadings()` is the series,
oldest first, each a `ClockDriftReading` (`hostS`, `deviceS`, `roundTripMs`, `monotonicMs`, and
`offsetS`, device less host). `csvRows(metadata)` gives it as the rows of a CSV file, without line
endings: a `# name: value` row for each entry of the `metadata` map in its order, then the names,
then a row per reading. `csvRows()`, or a null map, gives no metadata rows; a value is turned to
text with `String.valueOf`, and its line breaks become one space. `close()` frees the monitor, and
a call after it throws `IllegalStateException`.
*Added in C ABI 50 (DEV-1833). Tests: `src/test/java/com/shimmerresearch/hostcore/Abi50Test.java`.
Not run on a device: it needs none.*

## Imports

```java
import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.logandstream.DeviceStatus;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
```

- **An event's family value:** `Event` holds what every family's events have (`type`, `state`,
  `message`, `values`, `packet`, `battery` and the rest). A family's value comes from that family's
  class, which reads it from the event:
  - `logandstream`: `DataRate.of(event)`, `DeviceStatus.of`, `SdResult.of`, `NamesResult.of`,
    `DockResult.of`, `EventStreamResult.of`, `EventRecord.of`, `EventChannelStatus.of` and
    `AudioStatus.of`;
  - `smartdock`: `ActiveSlot.of` and `SmartDockResult.of`;
  - `neurolynq`: `SpanSettings.of`, `RadioFrame.of`, `NodeData.of`, `NodeStatus.of` and
    `SpanResult.of`.

  Each is null for an event of another type, and makes its value afresh on every call, so keep
  the result rather than calling it again for each field.
- **Moved into the root package:** `LogAndStreamProtocol.State` is `State`;
  `VerisensePayload.Record` is `FieldRecord`, made with `new FieldRecord(map)` where it was
  `VerisensePayload.record(map)`; `Configuration.Setting` and `Configuration.SettingOption` are
  `Setting` and `SettingOption`, which a Verisense's operational configuration uses too.
- **Moved into a family:** `Reconnector.planStreamResume` is `StreamResumeAction.plan`, in
  `logandstream`, as it reads a Shimmer's status.
- **Renamed, so that the smart dock's names say SmartDock as the C ABI's do:** `BaseResult` is
  `SmartDockResult`, `BaseVersion` is `SmartDockVersion`, `SmartDockProtocol.getBaseVersion()` is
  `getSmartDockVersion()`, and the event types `BASE_RESULT` and `BASE_RESTARTED` are
  `SMARTDOCK_RESULT` and `SMARTDOCK_RESTARTED`. `ActiveSlot`, `SlotAccess` and `OCCUPANCY` keep
  their names.

Every other class kept its name and moved to its family's package, as the table above places it.

## Build and test

Build the core first, with `cargo build --release` at the repository root. Then, from here:

```
./gradlew test            # the conformance traces and the binding's own tests
./gradlew captureTest     # Java Shimmer Capture's tests (examples/capture), no window, no hardware
./gradlew hilTest         # the HIL runners' offline tests (src/hil), no hardware
./gradlew checkJar        # the core loaded from the built jar alone
```

`-PnativeDir=<folder>` takes the core from another folder than `../../target/release`.
