// swift-tools-version:6.0
// The Swift binding: the core as a static library for iOS, the iOS Simulator and macOS
// (CShimmerHostCore, built by build-xcframework.sh), and a Swift API over its C ABI; and a BLE
// link over CoreBluetooth (ShimmerHostCoreBLE). The hardware-in-the-loop suite on real units
// is its own package, in hil/swift.
import PackageDescription

let package = Package(
    name: "ShimmerHostCore",
    platforms: [.iOS(.v13), .macOS(.v11)],
    products: [
        .library(name: "ShimmerHostCore", targets: ["ShimmerHostCore"]),
        .library(name: "ShimmerHostCoreBLE", targets: ["ShimmerHostCoreBLE"]),
    ],
    targets: [
        .binaryTarget(name: "CShimmerHostCore", path: "build/CShimmerHostCore.xcframework"),
        .target(name: "ShimmerHostCore", dependencies: ["CShimmerHostCore"]),
        .target(name: "ShimmerHostCoreBLE"),
        .testTarget(name: "ShimmerHostCoreTests", dependencies: ["ShimmerHostCore"]),
        .testTarget(name: "ShimmerHostCoreBLETests", dependencies: ["ShimmerHostCoreBLE"]),
    ]
)
