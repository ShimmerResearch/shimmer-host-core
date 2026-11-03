// Shimmer Capture, the app: CaptureUI's window. The same files are the app in the Swift package
// (macOS, build-app.sh) and in ShimmerCapture.xcodeproj (iOS and macOS).
//
// With --check and devices' names (BLE names, /dev/cu.* ports, or `recorded`), it opens no window:
// it runs the check of bindings/CAPTURE.md on each device in turn, prints it, and exits 1 if
// anything failed. On a real unit the check leaves out the sampling-rate write, which changes it,
// and the factory test, which writes to its SD card.

import CaptureKit
import CaptureUI
import Foundation
import SwiftUI

@main
enum Launcher {
    static func main() {
        let arguments = Array(CommandLine.arguments.dropFirst())
        guard let i = arguments.firstIndex(of: "--check") else {
            ShimmerCaptureApp.main()
            return
        }
        setvbuf(stdout, nil, _IOLBF, 0)
        let names = Array(arguments[(i + 1)...])
        Task {
            var failed = names.isEmpty
            for name in names {
                let target = name == "recorded" ? Target.recorded
                    : name.hasPrefix("/dev/") ? Target(name: name, transport: .classic, address: name)
                    : Target(name: name, transport: .ble, address: name)
                print("\n\(target.name) (\(target.transport.rawValue))")
                let problems = await CaptureCheck.run(
                    target, folder: CaptureModel.defaultFolder(), streamSeconds: target.transport == .recorded ? 3 : 10,
                    writeRate: target.transport == .recorded, factoryTest: target.transport == .recorded,
                    say: { print($0) })
                print(problems.isEmpty ? "PASS \(target.name)" : "FAIL \(target.name): \(problems.joined(separator: "; "))")
                failed = failed || !problems.isEmpty
            }
            exit(failed ? 1 : 0)
        }
        dispatchMain()
    }
}

struct ShimmerCaptureApp: App {
    @StateObject private var model = CaptureModel()

    var body: some Scene {
        WindowGroup {
            CaptureView(model: model)
                #if os(macOS)
                    .frame(minWidth: 1100, minHeight: 760)
                #endif
        }
    }
}
