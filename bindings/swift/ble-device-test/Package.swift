// swift-tools-version:5.9
// ble-device-test: the Swift binding against a real Shimmer over CoreBluetooth, on a Mac. A package
// of its own, so that the binding's package keeps one product. Build the binding's XCFramework
// first (../build-xcframework.sh), then: swift run ble-device-test <name prefix> [seconds] [--rate-test]
import PackageDescription

let package = Package(
    name: "ble-device-test",
    platforms: [.macOS(.v11)],
    dependencies: [
        // The binding's package, bindings/swift; a path dependency is known by its directory's name.
        .package(path: ".."),
    ],
    targets: [
        .executableTarget(name: "ble-device-test",
                          dependencies: [.product(name: "ShimmerLogAndStream", package: "swift")]),
    ]
)
