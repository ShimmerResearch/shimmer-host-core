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
  `ReconnectAction`, `RecordedDevice` (the recorded sensor) and `NativeLibraryCheck`. It imports no
  family.
- **`com.shimmerresearch.hostcore.internal`:** `NativeLibrary`, the JNA interface to the C ABI. It is
  public only so that each family's package reaches it. It is not the binding's API, and it changes
  with the C ABI.
- **No family imports another.** A Shimmer in a Base6 is reached by a `SmartDockProtocol` on the
  base's command port and a `DockProtocol` on the port the base routes the slot to, each from its
  own package.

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
    `DockResult.of`, `DockCalibrationDump.of` (C ABI 48), `EventStreamResult.of`, `EventRecord.of`,
    `EventChannelStatus.of` and `AudioStatus.of`;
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
