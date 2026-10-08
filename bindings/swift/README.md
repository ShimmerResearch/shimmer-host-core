# shimmer-logandstream for Swift

A Swift package, `ShimmerLogAndStream`, over the library's C interface
(`../../include/shimmer_logandstream.h`), for macOS 11 and iOS 13 on. The library itself is
`CShimmerLogAndStream.xcframework`: static libraries for macOS (arm64 and x86_64), iOS (arm64) and
the iOS simulator (arm64 and x86_64), each with the header and a module map, linked into the app.
The Swift API has the Java binding's names and shape:

| Swift | What it is |
|---|---|
| `LogAndStreamProtocol` | The protocol: `connect`, `receive`, `tick`, `startStreaming`, `stopStreaming`, `startDataRateTest`, `linkLost`, each returning an `Output` (the writes, then the events); `state`, `nextDeadline`, `samplingRate`, `channels` |
| `LogAndStreamSession` | Runs a protocol for an app: one serial queue for every call into it, a 20 ms timer for its timeouts, and the events on a second queue (or `.main`) |
| `LogAndStreamTransport` | What the app's transport implements: `write` |
| `Event`, `Channel`, `DataRate` | What the protocol reports |
| `CoreBluetoothLink` | A transport over CoreBluetooth, ready to use: scans by name, connects, subscribes to the serial characteristic's notifications, passes them to the session and writes what it asks |

The transport moves bytes and knows nothing of the protocol: each notification goes to
`LogAndStreamSession.onBytes`, and the session's writes go to the device. `CoreBluetoothLink` does
that over CoreBluetooth; an app with its own Bluetooth layer implements `LogAndStreamTransport`
instead.

```swift
let link = CoreBluetoothLink()
try link.open(namePrefix: "Shimmer3R-2F31")          // blocks: call it off the main queue
let session = LogAndStreamSession(transport: link, eventQueue: .main, onEvent: { event in
    if case .sample(let values, _) = event { /* one value per session.channels */ }
})
link.attach(session)
session.connect()                                    // then startStreaming() once initialised
```

## Build and test

On a Mac with Xcode, and the Rust targets:

```
rustup target add aarch64-apple-darwin x86_64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
./build-xcframework.sh       # CShimmerLogAndStream.xcframework, next to Package.swift
swift test                   # on macOS: the traces, the protocol, the session
```

`swift test` replays every conformance trace (`../../conformance/traces`) through the binding, runs
the protocol's own tests, and runs a session against the recorded Shimmer3R session, as the Java
binding's tests do. CI also runs them on an iOS simulator:

```
xcodebuild test -scheme ShimmerLogAndStream -destination 'platform=iOS Simulator,name=<an iPhone>'
```

Rebuild the XCFramework whenever the core changes: the package links whatever it last built.

## On a real Shimmer

`ble-device-test/` is a command-line tool, a package of its own, that runs the binding against a
real Shimmer3 or Shimmer3R over `CoreBluetoothLink` on a Mac: the Swift counterpart of
`tools/ble-device-test` (Windows) and the Python binding's `examples/stream_ble.py`. From Terminal,
with the XCFramework built:

```
cd ble-device-test
swift run ble-device-test Shimmer3R-2F31 10              # stream 10 s
swift run ble-device-test Shimmer3R-2F31 5 --rate-test   # the firmware's data-rate test
```

The first run asks whether Terminal may use Bluetooth (System Settings > Privacy & Security >
Bluetooth). The device must be on and connected to nothing else. CoreBluetooth chooses the MTU,
connection interval and PHY itself; the tool reports the MTU.
