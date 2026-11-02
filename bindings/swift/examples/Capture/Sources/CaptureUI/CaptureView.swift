// Shimmer Capture's window (bindings/CAPTURE.md), for macOS and iOS: the devices found, a row of
// figures per device connected, the chosen device's commands, and the plot, the Reception chart
// and the event log.

import CaptureKit
import ShimmerLogAndStream
import SwiftUI

public struct CaptureView: View {
    @ObservedObject var model: CaptureModel

    public init(model: CaptureModel) {
        self.model = model
    }

    public var body: some View {
        NavigationSplitView {
            FindView(model: model)
                .navigationTitle("Shimmer Capture")
        } detail: {
            VStack(spacing: 0) {
                DeviceTable(model: model)
                    .frame(minHeight: 120, idealHeight: 180, maxHeight: 260)
                Divider()
                if let session = model.selected, let f = model.figures[session.id] {
                    DeviceControls(model: model, session: session, f: f)
                        .padding(10)
                    Divider()
                }
                TabView {
                    PlotView(model: model).tabItem { Label("Plot", systemImage: "waveform.path.ecg") }
                    ReceptionView(model: model).tabItem { Label("Reception", systemImage: "chart.xyaxis.line") }
                    LogView(model: model).tabItem { Label("Log", systemImage: "list.bullet.rectangle") }
                }
            }
            .toolbar {
                ToolbarItemGroup {
                    Button("Start all") { model.startAll() }
                    Button("Stop all") { model.stopAll() }
                    Button("Disconnect all") { model.disconnectAll() }
                    Button("Remove ended") { model.removeEnded() }
                }
            }
        }
    }
}

/// Finding devices: a BLE scan, the serial ports of paired devices (macOS), and the recorded sensor.
struct FindView: View {
    @ObservedObject var model: CaptureModel
    @SwiftUI.State private var chosen: Target.ID?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Button(model.scanning ? "Scanning..." : "Scan BLE") { Task { await model.scanBle() } }
                    .disabled(model.scanning)
                #if os(macOS)
                    Button("List Classic ports") { model.listClassic() }
                #endif
            }
            Text(model.findStatus).font(.caption).foregroundStyle(.secondary)
            List(model.found, selection: $chosen) { target in
                HStack {
                    Text(target.name)
                    Spacer()
                    Text(target.transport.rawValue).font(.caption).foregroundStyle(.secondary)
                }
                .tag(target.id)
                .contentShape(Rectangle())
                .onTapGesture(count: 2) { model.connect(target) }
            }
            Button("Connect") {
                if let target = model.found.first(where: { $0.id == chosen }) { model.connect(target) }
            }
            .disabled(chosen == nil)
            .keyboardShortcut(.defaultAction)
        }
        .padding(10)
    }
}

/// A row of figures per device, as bindings/CAPTURE.md names them.
struct DeviceTable: View {
    @ObservedObject var model: CaptureModel

    /// A device's figures as the table shows them.
    struct Row: Identifiable {
        var id: DeviceSession.ID
        var f: DeviceFigures

        var device: String { f.name }
        var link: String { f.link }
        var state: String {
            if f.connecting && f.state != .ready { return "CONNECTING" }
            if f.ended { return "ENDED" }
            return f.state.map { "\($0)".uppercased() } ?? "-"
        }
        var rate: String { formatted(f.rateHz, 1) }
        var rx: String { formatted(f.rxPerSecond, 0) }
        var samples: String { "\(f.samples)" }
        var missing: String { "\(f.missing)" }
        var reception: String { formatted(f.reception, 2) + " %" }
        var prr: String { formatted(f.prr, 1) }
        var delay: String { "\(formatted(f.delayMs, 0)) / \(formatted(f.worstDelayMs, 0))" }
        var lastSample: String { f.sinceLastMs.map { formatted($0, 0) + " ms" + (f.stalled ? " stalled" : "") } ?? "-" }
        var battery: String { formatted(f.battery, 0) + " %" }
        var linkLost: String { "\(f.linkLost)" }
        var errors: String { f.errors == 0 ? "0" : "\(f.errors): \(f.lastError ?? "")" }
        var dataRate: String { f.dataRate ?? "-" }
        var hardware: String { f.hardware ?? "-" }
    }

    var body: some View {
        let rows = model.sessions.compactMap { s in model.figures[s.id].map { Row(id: s.id, f: $0) } }
        Table(rows, selection: $model.selection) {
            Group {
                TableColumn("Device", value: \Row.device).width(min: 110, ideal: 150)
                TableColumn("Link", value: \Row.link).width(min: 80, ideal: 120)
                TableColumn("State", value: \Row.state).width(min: 70, ideal: 95)
                TableColumn("Rate Hz", value: \Row.rate).width(55)
                TableColumn("Rx /s", value: \Row.rx).width(45)
                TableColumn("Samples", value: \Row.samples).width(60)
                TableColumn("Missing", value: \Row.missing).width(55)
                TableColumn("Reception", value: \Row.reception).width(70)
            }
            Group {
                TableColumn("PRR", value: \Row.prr).width(45)
                TableColumn("Delay ms", value: \Row.delay).width(75)
                TableColumn("Last sample", value: \Row.lastSample).width(90)
                TableColumn("Battery", value: \Row.battery).width(55)
                TableColumn("Link lost", value: \Row.linkLost).width(55)
                TableColumn("Errors", value: \Row.errors).width(min: 45, ideal: 60)
                TableColumn("Data rate", value: \Row.dataRate).width(min: 90, ideal: 130)
                TableColumn("Hardware / firmware", value: \Row.hardware).width(min: 150, ideal: 380)
            }
        }
    }
}

/// The chosen device: what it is, its battery and status, and its commands.
struct DeviceControls: View {
    @ObservedObject var model: CaptureModel
    let session: DeviceSession
    let f: DeviceFigures
    @SwiftUI.State private var rate = 51.2
    @SwiftUI.State private var testSeconds = 5

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                Text(f.name).font(.headline)
                Text(f.hardware ?? f.link).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            HStack(spacing: 16) {
                if let b = f.batteryDetail {
                    Text(String(format: "Battery %.2f V, %@, charger 0x%02X", b.volts,
                                b.percent < 0 ? "not a battery" : String(format: "%.0f %%", b.percent), b.chargerStatus))
                }
                if let status = f.statusText { Text("Status: \(status)").lineLimit(1) }
            }
            .font(.caption)
            HStack {
                Button("Read battery") { session.readBattery() }.disabled(!(f.ready || f.streaming))
                Button("Read status") { session.readStatus() }.disabled(!(f.ready || f.streaming))
                Button("Start") { session.startStreaming() }.disabled(!f.ready)
                Button("Stop") { session.stopStreaming() }.disabled(!f.streaming)
                if f.recording == nil || !f.streaming {
                    Button("Record to CSV") { model.startRecording(session) }.disabled(!f.streaming)
                } else {
                    Button("Stop recording (\(f.recordedRows))") { session.stopRecording() }
                }
                Button("Disconnect") { model.disconnect(session) }.disabled(f.ended)
            }
            HStack {
                Picker("Sampling rate", selection: $rate) {
                    ForEach(CaptureModel.samplingRates, id: \.self) { Text(String(format: "%g Hz", $0)).tag($0) }
                }
                .fixedSize()
                Button("Write") { session.setSamplingRate(rate) }.disabled(!f.ready)
                Text(f.configurationResult ?? "").font(.caption).lineLimit(1)
            }
            HStack {
                Picker("Data-rate test", selection: $testSeconds) {
                    ForEach(CaptureModel.dataRateSeconds, id: \.self) { Text("\($0) s").tag($0) }
                }
                .fixedSize()
                Button("Run") { session.startDataRateTest(seconds: testSeconds) }.disabled(!f.ready)
                Text(dataRateText).font(.caption).lineLimit(2)
            }
            Text("Recordings: \(model.recordingFolder.path)").font(.caption2).foregroundStyle(.secondary).lineLimit(1)
        }
    }

    private var dataRateText: String {
        var text = f.dataRate ?? ""
        if let steady = f.dataRateSteadyKiBs { text += String(format: ", steady %.2f KiB/s from 1 s", steady) }
        if let message = f.dataRateMessage { text += " - \(message)" }
        return text
    }
}
