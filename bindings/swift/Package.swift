// swift-tools-version:6.0
// The Swift binding: the core as a static library for iOS, the iOS Simulator and macOS
// (CShimmerLogAndStream, built by build-xcframework.sh), and a Swift API over its C ABI; and a BLE
// link over CoreBluetooth (ShimmerLogAndStreamBLE). The hardware-in-the-loop suite on real units
// is its own package, in hil/swift.
import PackageDescription

let package = Package(
    name: "ShimmerLogAndStream",
    platforms: [.iOS(.v13), .macOS(.v11)],
    products: [
        .library(name: "ShimmerLogAndStream", targets: ["ShimmerLogAndStream"]),
        .library(name: "ShimmerLogAndStreamBLE", targets: ["ShimmerLogAndStreamBLE"]),
    ],
    targets: [
        .binaryTarget(name: "CShimmerLogAndStream", path: "build/CShimmerLogAndStream.xcframework"),
        .target(name: "ShimmerLogAndStream", dependencies: ["CShimmerLogAndStream"]),
        .target(name: "ShimmerLogAndStreamBLE"),
        .testTarget(name: "ShimmerLogAndStreamTests", dependencies: ["ShimmerLogAndStream"]),
        .testTarget(name: "ShimmerLogAndStreamBLETests", dependencies: ["ShimmerLogAndStreamBLE"]),
    ]
)
