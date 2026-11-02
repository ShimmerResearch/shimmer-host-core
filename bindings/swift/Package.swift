// swift-tools-version:6.0
// The Swift binding: the core as a static library for iOS, the iOS Simulator and macOS
// (CShimmerLogAndStream, built by build-xcframework.sh), and a Swift API over its C ABI.
import PackageDescription

let package = Package(
    name: "ShimmerLogAndStream",
    platforms: [.iOS(.v13), .macOS(.v11)],
    products: [
        .library(name: "ShimmerLogAndStream", targets: ["ShimmerLogAndStream"]),
    ],
    targets: [
        .binaryTarget(name: "CShimmerLogAndStream", path: "build/CShimmerLogAndStream.xcframework"),
        .target(name: "ShimmerLogAndStream", dependencies: ["CShimmerLogAndStream"]),
        .testTarget(name: "ShimmerLogAndStreamTests", dependencies: ["ShimmerLogAndStream"]),
    ]
)
