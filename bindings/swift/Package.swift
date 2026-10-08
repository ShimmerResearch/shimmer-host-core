// swift-tools-version:5.9
// The Swift binding of shimmer-logandstream: a Swift API over the library's C interface
// (include/shimmer_logandstream.h). The library itself comes as CShimmerLogAndStream.xcframework,
// static libraries for macOS, iOS and the iOS simulator, which ./build-xcframework.sh builds.
import PackageDescription

let package = Package(
    name: "ShimmerLogAndStream",
    platforms: [.macOS(.v11), .iOS(.v13)],
    products: [
        .library(name: "ShimmerLogAndStream", targets: ["ShimmerLogAndStream"]),
    ],
    targets: [
        .binaryTarget(name: "CShimmerLogAndStream", path: "CShimmerLogAndStream.xcframework"),
        .target(name: "ShimmerLogAndStream", dependencies: ["CShimmerLogAndStream"]),
        .testTarget(name: "ShimmerLogAndStreamTests", dependencies: ["ShimmerLogAndStream"]),
    ]
)
