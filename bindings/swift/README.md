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

The transport is the app's: CoreBluetooth passes each notification to `LogAndStreamSession.onBytes`
and writes what the session asks it to write.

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
