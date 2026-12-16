// swift-tools-version:6.0
// Shimmer Capture on the Swift binding (bindings/CAPTURE.md): CaptureKit, the devices, links,
// figures and files with no UI; CaptureUI, its SwiftUI window for macOS and iOS; and the macOS app
// (build-app.sh). ShimmerCapture.xcodeproj builds the same app for iOS and macOS from CaptureUI.
import PackageDescription

let swift5: [SwiftSetting] = [.swiftLanguageMode(.v5)]

let package = Package(
    name: "ShimmerCapture",
    platforms: [.macOS(.v13), .iOS(.v16)],
    products: [
        .library(name: "CaptureKit", targets: ["CaptureKit"]),
        .library(name: "CaptureUI", targets: ["CaptureUI"]),
        .executable(name: "shimmer-capture", targets: ["ShimmerCapture"]),
    ],
    dependencies: [
        .package(path: "../.."),
    ],
    targets: [
        .target(
            name: "CaptureKit",
            dependencies: [
                .product(name: "ShimmerHostCore", package: "swift"),
                .product(name: "ShimmerLogAndStream", package: "swift"),
                .product(name: "ShimmerIf820", package: "swift"),
                .product(name: "ShimmerHostCoreBLE", package: "swift"),
            ],
            // The recorded sensor's answers: copies of conformance/traces, which a test keeps equal.
            resources: [.copy("Traces")],
            swiftSettings: swift5),
        .target(
            name: "CaptureUI",
            dependencies: [
                "CaptureKit", .product(name: "ShimmerHostCore", package: "swift"),
                .product(name: "ShimmerLogAndStream", package: "swift"),
            ],
            swiftSettings: swift5),
        .executableTarget(name: "ShimmerCapture", dependencies: ["CaptureUI", "CaptureKit"], path: "App", swiftSettings: swift5),
        .testTarget(
            name: "CaptureKitTests",
            dependencies: [
                "CaptureKit", .product(name: "ShimmerHostCore", package: "swift"),
                .product(name: "ShimmerLogAndStream", package: "swift"),
            ],
            swiftSettings: swift5),
    ]
)
