// swift-tools-version:6.0
// The Swift binding: the core as a static library for iOS, the iOS Simulator and macOS
// (CShimmerHostCore, built by build-xcframework.sh), and a Swift API over its C ABI, a module for
// each product family over a common one: ShimmerHostCore for what more than one family uses, then
// ShimmerLogAndStream (Shimmer3, Shimmer3R and their docks), ShimmerSmartDock (the Consensys
// Base6/Base15 dock), ShimmerVerisense, ShimmerNeuroLynq and ShimmerIf820 (the Shimmer3R's Bluetooth
// module update). The family modules call into common through its `package` declarations, so they
// stay in this one package. And a BLE link over CoreBluetooth (ShimmerHostCoreBLE). The
// hardware-in-the-loop suites on real units are packages of their own, in hil/swift-ble,
// hil/swift-classic and hil/swift-usb.
import PackageDescription

let package = Package(
    name: "ShimmerHostCore",
    platforms: [.iOS(.v13), .macOS(.v11)],
    products: [
        .library(name: "ShimmerHostCore", targets: ["ShimmerHostCore"]),
        .library(name: "ShimmerLogAndStream", targets: ["ShimmerLogAndStream"]),
        .library(name: "ShimmerSmartDock", targets: ["ShimmerSmartDock"]),
        .library(name: "ShimmerVerisense", targets: ["ShimmerVerisense"]),
        .library(name: "ShimmerNeuroLynq", targets: ["ShimmerNeuroLynq"]),
        .library(name: "ShimmerIf820", targets: ["ShimmerIf820"]),
        .library(name: "ShimmerHostCoreBLE", targets: ["ShimmerHostCoreBLE"]),
    ],
    targets: [
        .binaryTarget(name: "CShimmerHostCore", path: "build/CShimmerHostCore.xcframework"),
        .target(name: "ShimmerHostCore", dependencies: ["CShimmerHostCore"]),
        .target(name: "ShimmerLogAndStream", dependencies: ["ShimmerHostCore", "CShimmerHostCore"]),
        .target(name: "ShimmerSmartDock", dependencies: ["ShimmerHostCore", "CShimmerHostCore"]),
        .target(name: "ShimmerVerisense", dependencies: ["ShimmerHostCore", "CShimmerHostCore"]),
        .target(name: "ShimmerNeuroLynq", dependencies: ["ShimmerHostCore", "CShimmerHostCore"]),
        .target(name: "ShimmerIf820", dependencies: ["ShimmerHostCore", "CShimmerHostCore"]),
        .target(name: "ShimmerHostCoreBLE"),
        .testTarget(
            name: "ShimmerHostCoreTests",
            dependencies: [
                "ShimmerHostCore", "ShimmerLogAndStream", "ShimmerSmartDock", "ShimmerVerisense", "ShimmerNeuroLynq",
                "ShimmerIf820",
            ]),
        .testTarget(name: "ShimmerHostCoreBLETests", dependencies: ["ShimmerHostCoreBLE"]),
    ]
)
