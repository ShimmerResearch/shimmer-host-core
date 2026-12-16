// swift-tools-version:6.0
import PackageDescription

let package = Package(
    name: "SwiftUsbHIL",
    platforms: [.macOS(.v11)],
    dependencies: [.package(path: "../../bindings/swift")],
    targets: [
        .executableTarget(name: "SwiftUsbHIL", dependencies: [
            .product(name: "ShimmerHostCore", package: "swift"),
            .product(name: "ShimmerLogAndStream", package: "swift"),
        ], swiftSettings: [.swiftLanguageMode(.v5)]),
    ]
)
