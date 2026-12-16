// swift-tools-version:6.0
// shimmer-hil-classic: the HIL suite's quick items through the Swift binding, over Bluetooth Classic
// on macOS: the serial port macOS makes for a paired Shimmer (/dev/cu.Shimmer3-XXXX). Its own
// package, beside hil/swift-ble (BLE) and hil/swift-usb (the dock protocol over USB).
//
// ClassicHILCore holds what needs no hardware and no binding: the arguments, the items' plan, the
// checks' arithmetic and the report. Its tests (`swift test`) open no port.
import PackageDescription

let package = Package(
    name: "ShimmerHILClassic",
    platforms: [.macOS(.v11)],
    products: [
        .executable(name: "shimmer-hil-classic", targets: ["ShimmerHILClassic"]),
    ],
    dependencies: [
        .package(path: "../../bindings/swift"),
    ],
    targets: [
        .target(name: "ClassicHILCore", swiftSettings: [.swiftLanguageMode(.v5)]),
        // A tool that runs one item at a time on one thread: Swift 5's concurrency checking.
        .executableTarget(
            name: "ShimmerHILClassic",
            dependencies: [
                "ClassicHILCore",
                .product(name: "ShimmerHostCore", package: "swift"),
                .product(name: "ShimmerLogAndStream", package: "swift"),
            ],
            swiftSettings: [.swiftLanguageMode(.v5)]),
        .testTarget(
            name: "ClassicHILCoreTests", dependencies: ["ClassicHILCore"],
            swiftSettings: [.swiftLanguageMode(.v5)]),
    ]
)
