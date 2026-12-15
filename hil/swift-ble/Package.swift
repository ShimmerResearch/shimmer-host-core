// swift-tools-version:6.0
// shimmer-hil: the hardware-in-the-loop suite through the Swift binding, over BLE (macOS). Its own
// package, not the binding's: macOS ends a command-line tool that uses Bluetooth unless the tool
// carries an Info.plist saying why, and embedding one takes linker flags a package that others
// depend on may not have.
import Foundation
import PackageDescription

let infoPlist = URL(fileURLWithPath: Context.packageDirectory).appendingPathComponent("Info.plist").path

let package = Package(
    name: "ShimmerHIL",
    platforms: [.macOS(.v11)],
    products: [
        .executable(name: "shimmer-hil", targets: ["ShimmerHIL"]),
    ],
    dependencies: [
        .package(path: "../../bindings/swift"),
    ],
    targets: [
        // A tool that runs one test at a time on the main actor: Swift 5's concurrency checking.
        .executableTarget(
            name: "ShimmerHIL",
            dependencies: [
                .product(name: "ShimmerHostCore", package: "swift"),
                .product(name: "ShimmerLogAndStream", package: "swift"),
                .product(name: "ShimmerHostCoreBLE", package: "swift"),
            ],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-Xlinker", "-sectcreate", "-Xlinker", "__TEXT", "-Xlinker", "__info_plist", "-Xlinker", infoPlist]),
            ]),
    ]
)
