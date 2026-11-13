# The C# binding

The Shimmer LogAndStream protocol and device model, the dock protocol, a multi-slot dock's own
protocol, SD data files and sessions, the factory test's report and the Shimmer3R's Bluetooth
module update, and a Verisense's session, firmware update, calibration blob and factory test report,
from the shimmer-logandstream core through its C ABI (`include/shimmer_logandstream.h`, ABI 21), by
P/Invoke. It is the way for .NET hosts, such as Consensys's C# tooling,
`Shimmer-C-API`'s users, and the LabVIEW wrapper that is moving onto the C# API, to move off
`Shimmer-C-API`'s own parser and onto the one core every binding shares.

| | |
|---|---|
| Package | `ShimmerResearch.LogAndStream` (`src/`), namespace `ShimmerResearch.LogAndStream` |
| Targets | `netstandard2.0` (.NET Framework 4.6.1 on, Xamarin, Unity) and `net8.0` |
| Tests | `tests/`, xUnit on .NET 8 or later: every conformance trace, and the API |

## What it has

| Class | The C ABI's |
|---|---|
| `LogAndStreamProtocol` | The protocol: every input call, the queries (state, deadline, channels, configuration bytes, identity, MAC, calibrations, names, the module's update support), each call's writes and events as an `Output` |
| `DockProtocol` | The dock protocol, over a Shimmer3R's USB-C port or a Shimmer3's dock: identity, configuration (to edit with `Configuration`), battery, clock, the expansion board's memory and the names in it, the Bluetooth module's version, the factory self-test; each request's `DockResult` as an event |
| `SmartDockProtocol` | A multi-slot dock's own protocol, over a Base6's or a Base15's command port: the base's version and slots, which slots hold a Shimmer, the slot routed to the Shimmer's UART, a slot selected with or without its SD card, and every slot released; each request's `BaseResult` as an event |
| `Configuration` | A configuration under edit: settings by name with their options, sensors with the driver's rules, problems; a refusal is a `ShimmerRefusedException` with the core's reason |
| `SdDataFile` | A file logged to the SD card, read as Consensys imports it; a file it does not read is an `SdDataFileException` |
| `SdSession` | A logging session's files (000, 001, ...) read as one recording: `ChooseFiles` puts its folder's names in order, and a file refused is an `Error` event, the session going on |
| `FactoryTestReport` | The factory test's report read test by test (`Parse`, and a Verisense's with `ParseVerisense`): the report's fields, each test's number, test, verdict, detail and values, and the tests the firmware meant to fail |
| `VerisenseSession`, `VerisenseConnectRetry` | A Verisense on one link: its bootstrap, streaming, the operational configuration's write and the logged data's transfer, each write marked with or without response; and whether to try a connection again |
| `VerisenseDfu`, `VerisenseDfuAttempts` | A Verisense's firmware update (Secure DFU over USB or BLE, application-only packages only) and the buttonless entry into its bootloader, as steps for the link to take; and whether to make another attempt |
| `VerisenseCalibration` | A Verisense's calibration blob, read or seeded as the firmware seeds it: its header, blocks, each sensor's calibration at a range, its bytes and CRC |
| `If820Update` | A Shimmer3R's IF820 update over BLE, as steps for the link to take |
| `ShimmerSession` | The host (`bindings/HOST.md`'s session): one device on one link, every command a task that completes with its result |
| `ILink`, `IUpdateChannel` | The link a session runs over, and the Bluetooth module's update channel beside it (`bindings/HOST.md`) |
| `SerialLink` | Bluetooth Classic: the serial port the OS makes for a paired device (`System.IO.Ports`), or any byte stream |
| `BleLink`, `BleUpdateChannel` (`ShimmerResearch.LogAndStream.Ble`) | BLE: the device's serial service found among those it offers (the Shimmer3R's CYSPP, the Shimmer3's RN4678 UART), writes cut to the MTU, and the Shimmer3R's module update channel; over any GATT (`IBleCentral`) |
| `WinRtBle` (the same package, built for `net8.0-windows10.0.22621.0`) | Windows' own Bluetooth stack (Windows 10 2004 on): a scan for the Shimmers advertising, and connections, asking Windows 11 for a short connection interval |
| `RecordedSensor` | The recorded sensor: answers from the conformance traces, with a healthy IF820's update channel; `ForCapture` gives Shimmer Capture's (`bindings/CAPTURE.md`) |
| `Interop.Native` | Every function of ABI 21 declared, Verisense's included, for anything the classes do not cover yet |

Shimmer Capture, the app every binding ships (`bindings/CAPTURE.md`), is in `examples/Capture`, on
Avalonia: see its README.

BLE is on Windows only: macOS and Linux would each need their own `IBleCentral` (CoreBluetooth, BlueZ). On a Mac, the Swift binding is the one for BLE; Bluetooth Classic to Shimmers there has not been reliable.

Not yet: the Verisense classes
(messages, operational configuration, stream and files; the functions are declared in `Native`) and
their vectors.

## Use

```csharp
using ShimmerResearch.LogAndStream;

await using var session = new ShimmerSession(new SerialLink("COM5"));   // or RecordedSensor.ForCapture(traces)
session.Sample += values => Console.WriteLine(string.Join(", ", values));   // in session.Channels' order
session.Ended += why => Console.WriteLine($"ended: {why}");                // the link lost, or the protocol failed
await session.OpenAsync();                 // opens the link, then the handshake: READY
Console.WriteLine(session.Identity);       // "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.022, 51.2 Hz, ..."
var battery = await session.ReadBatteryAsync();
await session.StartStreamingAsync();
await Task.Delay(10_000);
await session.StopStreamingAsync();
```

Each command completes when it is done, with its result, as `bindings/HOST.md` lists them: within
10 s, the writes within 20 s, the tests within their own time; a download has no limit of the
session's own. A command that cannot finish throws `ShimmerSessionException`, saying why. Once the
link is lost or the protocol has failed every command throws, and `Ended` has said why. A session is
safe to call from any thread; its events are raised inside it, on the link's thread, so handle them
quickly. Closing it stops a stream first, then closes the link.

C ABI 21 adds the protocol's last small commands: `SetCrcMode`, `CrcMode` and `CrcFailures` (the
link's checksum mode), `UpdateCalibrationDump` (the calibration dump applied again),
`ReadConfigurationMemory`, `WriteConfigurationMemory`, `ReadExpansionBoardMemory`,
`WriteExpansionBoardMemory` and `MemoryRead` (memory by address); `Configure` and
`EditOlderConfiguration`, for a Shimmer3 before LogAndStream v0.5.4, configured by its settings' own
commands; and the dock's `ReadClockSetTime`, `ClockSetTime`, `WriteExpansionBoardId` and
`EnterBootloader`, with `DockRequest` 8 to 10.

### The protocol on its own

A host that moves the bytes itself drives `LogAndStreamProtocol` directly:

```csharp
using ShimmerResearch.LogAndStream;

using var protocol = new LogAndStreamProtocol();
void Send(Output output)
{
    foreach (var write in output.Writes) port.Write(write, 0, write.Length);   // one write each, in order
    foreach (var e in output.Events)
        if (e.Type == EventType.Sample)
            Console.WriteLine(string.Join(", ", e.Values!));                    // in protocol.Channels' order
}

Send(protocol.Connect());
// then: every chunk the device sends, in order
Send(protocol.Receive(bytes));
// and whenever protocol.NextDeadline (monotonic ms) is due
Send(protocol.Tick());
```

`StartStreamingAndLogging` and `StopStreamingAndLogging` start and stop streaming and logging to the
SD card together, as the Java driver's `ShimmerBluetooth.startDataLogAndStreaming` and
`stopStreamingAndLogging` do; from READY the stop stops logging alone, with one `LoggingResult`.
`StartFactoryTest` reads the device's status first, and does not send the test to a device that is
sensing: the test ends refused. `FactoryTestReport.Parse` reads the report its `FactoryTestResult`
carries, test by test. `ShimmerSession` has neither combined call yet.

A Verisense speaks its own protocol. `VerisenseSession` is driven as the protocol is, its output the
writes (a stream's stop made with response) and the events, its states the protocol's; across a
connection's attempts, a session each, `VerisenseConnectRetry` says whether to try again.
`VerisenseDfu` runs an update as `If820Update` does: over USB the unit is sent the request
`VerisenseDfu.WriteDfuModeRequest` first, and `UsbDfuRefused` reads a NACK that sends its update over
BLE instead. `VerisenseCalibration` reads the device's blob; calibrating a stream's or files' samples
with it waits for the Verisense data classes, which this binding does not have yet.

A device over USB (a Shimmer3R's USB-C port, or a Shimmer3 in its dock) speaks the dock protocol
instead: `DockProtocol` is driven the same way, over a serial port opened as `bindings/HOST.md`'s USB
link says, and each request ends with one `DockResult` event.

A multi-slot dock (a Base6 or a Base15) is two serial ports from one base: its command port, which
`SmartDockProtocol` drives the same way (C ABI 18), and the Shimmer's UART, which speaks the dock
protocol. Once `SelectSlot` has ended complete, its `BaseResult` complete, the Shimmer's UART is that
slot's Shimmer's: connect a new `DockProtocol` on it, and end that one with its `LinkLost` before the
next slot change. `bindings/HOST.md` says how to find which port is which.

Every call takes the time on two clocks, monotonic and wall, in milliseconds; both default to now
(`Library.MonotonicMs()`, `Library.WallMs()`). Nothing blocks, starts a thread or calls back. An
object is not thread-safe: call it from one thread at a time, and dispose of it when done.

## The native library

`shimmer_logandstream.dll`, `libshimmer_logandstream.dylib` or `libshimmer_logandstream.so`, built
with `cargo build --release` at the repository's root. The binding looks for it:

1. where `SHIMMER_LOGANDSTREAM_LIBRARY` says (the file, or its folder);
2. where .NET looks for a native library: beside the application, or a package's
   `runtimes/<rid>/native/`;
3. in a checkout of this repository, `target/release`, found from the assembly's folder upwards, which
   is how the tests find it.

The first and third need .NET (Core) 3.0 or later; on .NET Framework, put the library beside the
application. On first use it checks that the library has ABI version 20.

## Build and test

```bash
cargo build --release
```

```bash
cd bindings/csharp && dotnet test
```

The tests run on .NET 8 or any later runtime installed (`RollForward` is `Major`). The session's
tests run against the recorded sensor at the pace it was recorded, a handshake taking about 2 s.

On real Shimmers, over BLE and Bluetooth Classic on Windows, the HIL runner in `hil/csharp`
(`hil/csharp/README.md`) runs the HIL suite's items through this binding's session.
