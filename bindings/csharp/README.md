# The C# binding

The Shimmer LogAndStream protocol and device model, the dock protocol, SD data files and the
Shimmer3R's Bluetooth module update, from the shimmer-logandstream core through its C ABI
(`include/shimmer_logandstream.h`, ABI 17), by P/Invoke. It is the way for .NET hosts, such as Consensys's C# tooling,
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
| `Configuration` | A configuration under edit: settings by name with their options, sensors with the driver's rules, problems; a refusal is a `ShimmerRefusedException` with the core's reason |
| `SdDataFile` | A file logged to the SD card, read as Consensys imports it; a file it does not read is an `SdDataFileException` |
| `If820Update` | A Shimmer3R's IF820 update over BLE, as steps for the link to take |
| `Interop.Native` | Every function of ABI 17 declared, Verisense's included, for anything the classes do not cover yet |

Not yet: the Verisense classes (messages, operational configuration, stream and files; the
functions are declared in `Native`) and their vectors, and the link and session of
`bindings/HOST.md`. Until the session exists, a host drives the protocol itself, as below.

## Use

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

A device over USB (a Shimmer3R's USB-C port, or a Shimmer3 in its dock) speaks the dock protocol
instead: `DockProtocol` is driven the same way, over a serial port opened as `bindings/HOST.md`'s USB
link says, and each request ends with one `DockResult` event.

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
application. On first use it checks that the library has ABI version 17.

## Build and test

```bash
cargo build --release
```

```bash
cd bindings/csharp && dotnet test
```

The tests run on .NET 8 or any later runtime installed (`RollForward` is `Major`).
