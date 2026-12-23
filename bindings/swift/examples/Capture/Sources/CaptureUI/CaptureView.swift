// Shimmer Capture's window (bindings/CAPTURE.md), for macOS and iOS: the devices found, the chosen
// device and its commands, a row of figures per device connected, and the plot, the Reception chart
// and the event log. Choosing a device in the list or by its row chooses it in both.

import CaptureKit
import ShimmerHostCore
import ShimmerLogAndStream
import SwiftUI

public struct CaptureView: View {
    @ObservedObject var model: CaptureModel

    public init(model: CaptureModel) {
        self.model = model
    }

    public var body: some View {
        NavigationSplitView {
            DevicesView(model: model)
                .navigationTitle("Shimmer Capture")
                .navigationSplitViewColumnWidth(min: 230, ideal: 270, max: 400)
        } detail: {
            VStack(spacing: 0) {
                Group {
                    if let target = model.chosenTarget {
                        let session = model.session(for: target.id)
                        DeviceControls(model: model, target: target, session: session,
                                       f: session.flatMap { model.figures[$0.id] })
                    } else {
                        Text("Choose a device: Scan BLE finds the Shimmers in range, and the recorded sensor needs no hardware.")
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .padding(10)
                Divider()
                DeviceTable(model: model)
                    .frame(minHeight: 120, idealHeight: 160, maxHeight: 240)
                Divider()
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

/// The devices: a BLE scan, the serial ports of paired devices (macOS), the recorded sensor, and
/// those connected. Choosing one shows it; double-click or Return (macOS) connects it.
struct DevicesView: View {
    @ObservedObject var model: CaptureModel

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
            List(model.devices, selection: $model.chosen) { target in
                VStack(alignment: .leading, spacing: 2) {
                    Text(target.name).lineLimit(1)
                    Text(caption(target)).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                .tag(target.id)
            }
            #if os(macOS)
                .contextMenu(forSelectionType: Target.ID.self) { ids in
                    if let target = target(ids) {
                        if live(target) {
                            Button("Disconnect") { model.session(for: target.id).map(model.disconnect) }
                        } else {
                            Button("Connect") { model.connect(target) }
                        }
                    }
                } primaryAction: { ids in
                    if let target = target(ids) { model.connect(target) }
                }
            #endif
        }
        .padding(10)
    }

    private func target(_ ids: Set<Target.ID>) -> Target? {
        ids.first.flatMap { id in model.devices.first { $0.id == id } }
    }

    private func figures(_ target: Target) -> DeviceFigures? {
        model.session(for: target.id).flatMap { model.figures[$0.id] }
    }

    private func live(_ target: Target) -> Bool { figures(target).map { !$0.ended } ?? false }

    /// The transport, and the state once connected: `BLE`, `Classic · STREAMING`.
    private func caption(_ target: Target) -> String {
        target.transport.rawValue + (figures(target).map { " · " + stateText($0) } ?? "")
    }
}

/// The State figure: the library's state, CONNECTING until the handshake is done, and ENDED once
/// the session is over.
func stateText(_ f: DeviceFigures) -> String {
    if f.connecting && f.state != .ready { return "CONNECTING" }
    if f.ended { return "ENDED" }
    return f.state.map(stateName) ?? "-"
}

/// A row of figures per device, as bindings/CAPTURE.md names them.
struct DeviceTable: View {
    @ObservedObject var model: CaptureModel

    /// A device's figures as the table shows them.
    struct Row: Identifiable {
        var id: Target.ID
        var f: DeviceFigures

        var device: String { f.name }
        var link: String { f.link }
        var state: String { stateText(f) }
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
        let rows = model.sessions.compactMap { s in model.figures[s.id].map { Row(id: s.target.id, f: $0) } }
        Table(rows, selection: $model.chosen) {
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

/// The chosen device: what it is, its state, battery and status, and its commands. Connect while it
/// is not connected (or its session has ended), Disconnect while it is. The commands are in three
/// parts, as the web page's tabs: the stream, the device in general, and the tests.
struct DeviceControls: View {
    @ObservedObject var model: CaptureModel
    let target: Target
    let session: DeviceSession?
    let f: DeviceFigures?
    @SwiftUI.State private var part = Part.stream
    @SwiftUI.State private var rate = 51.2
    @SwiftUI.State private var testSeconds = 5
    @SwiftUI.State private var suite = 0
    @SwiftUI.State private var driftSeconds = 10.0
    @SwiftUI.State private var showingReport = false
    @SwiftUI.State private var showingConfiguration = false
    @SwiftUI.State private var showingCalibration = false
    @SwiftUI.State private var showingSdCard = false
    @SwiftUI.State private var showingNames = false
    @SwiftUI.State private var showingEvents = false
    @SwiftUI.State private var showingModule = false
    @SwiftUI.State private var driftSaved: String?

    enum Part: String, CaseIterable, Identifiable {
        case stream = "Stream", general = "General", tests = "Tests"
        var id: Self { self }
    }

    private var ready: Bool { f?.ready ?? false }
    private var streaming: Bool { f?.streaming ?? false }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                Text(target.name).font(.headline)
                Text(f.map(stateText) ?? "NOT CONNECTED").font(.caption.bold()).foregroundStyle(.secondary)
                Text(f.map { $0.hardware ?? $0.link } ?? target.transport.rawValue)
                    .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                if let mac = f?.macAddress { Text("MAC \(mac)").font(.caption.monospaced()).foregroundStyle(.secondary) }
            }
            HStack(spacing: 16) {
                if let b = f?.batteryDetail {
                    Text(String(format: "Battery %.2f V, %@, charger 0x%02X", b.volts,
                                b.percent < 0 ? "not a battery" : String(format: "%.0f %%", b.percent), b.chargerStatus))
                } else {
                    Text("Battery -")
                }
                Text("Status: \(f?.statusText ?? "-")").lineLimit(1)
                // The status's two audio flags, where the firmware records audio; and what the probes
                // at READY said of the firmware.
                if let f, let flags = audioFlagsText(f) { Text(flags).lineLimit(1) }
                if let f {
                    Text("Event markers: \(probeText(f.eventChannel)). Audio recording: \(probeText(f.audio)).")
                        .lineLimit(1)
                }
            }
            .font(.caption)
            HStack {
                if let session, let f, !f.ended {
                    Button("Disconnect") { model.disconnect(session) }
                } else {
                    Button("Connect") { model.connect(target) }
                }
                Button("Read battery") { session?.readBattery() }.disabled(!(ready || streaming))
                Button("Read status") { session?.readStatus() }.disabled(!(ready || streaming))
                Button("Configure...") { showingConfiguration = true }.disabled(!(ready || streaming))
                Button("Calibration...") { showingCalibration = true }.disabled(!(ready || streaming))
                Group {
                    Button("SD card...") { showingSdCard = true }.disabled(!ready)
                    Button("Names...") { showingNames = true }.disabled(!ready)
                    Button("Events and audio...") { showingEvents = true }.disabled(!(ready || streaming))
                    Button("Module...") { showingModule = true }.disabled(!ready)
                }
                Spacer()
                Picker("Commands", selection: $part) {
                    ForEach(Part.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .fixedSize()
            }
            Group {
                switch part {
                case .stream: streamPart
                case .general: generalPart
                case .tests: testsPart
                }
            }
            .frame(minHeight: 88, alignment: .top)
            Text("Recordings: \(model.recordingFolder.path)").font(.caption2).foregroundStyle(.secondary).lineLimit(1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .sheet(isPresented: $showingReport) {
            if let session, let r = f?.factoryTest {
                FactoryReportView(model: model, session: session, result: r)
            }
        }
        .sheet(isPresented: $showingConfiguration) {
            if let session {
                ConfigurationView(model: model, session: session)
            }
        }
        .sheet(isPresented: $showingCalibration) {
            if let session {
                CalibrationView(model: model, session: session)
            }
        }
        .sheet(isPresented: $showingSdCard) {
            if let session {
                SdCardView(model: model, card: model.sdCard(for: session))
            }
        }
        .sheet(isPresented: $showingNames) {
            if let session {
                NamesView(card: model.namesCard(for: session))
            }
        }
        .sheet(isPresented: $showingEvents) {
            if let session {
                EventsView(model: model, card: model.eventsCard(for: session))
            }
        }
        .sheet(isPresented: $showingModule) {
            if let session {
                ModuleUpdateView(session: session)
            }
        }
    }

    private var streamPart: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Button("Start") { session?.startStreaming() }.disabled(!ready)
                Button("Stop") { session?.stopStreaming() }.disabled(!streaming)
                if let session, f?.recording != nil, streaming {
                    Button("Stop recording (\(f?.recordedRows ?? 0))") { session.stopRecording() }
                } else {
                    Button("Record to CSV") { session.map(model.startRecording) }.disabled(!streaming)
                }
            }
            HStack {
                Picker("Sampling rate", selection: $rate) {
                    ForEach(CaptureModel.samplingRates, id: \.self) { Text(String(format: "%g Hz", $0)).tag($0) }
                }
                .fixedSize()
                Button("Write") { session?.setSamplingRate(rate) }.disabled(!ready)
                Text(f?.configurationResult ?? "").font(.caption).lineLimit(1)
            }
            HStack {
                Button("Start logging") { session?.startLogging() }.disabled(!ready)
                    .help("The device logs to its own SD card, on its own: stream meanwhile (start logging, then the "
                        + "stream), disconnect, and stop it later. It logs only if it can (an SD card in and usable, not "
                        + "docked or on USB), so the status is read after each command.")
                Button("Stop logging") { session?.stopLogging() }.disabled(!ready)
                Button("Update SD configuration file") { session?.updateSdLogConfig() }.disabled(!ready)
                    .help("The device rewrites the configuration file on its SD card if its configuration changed since.")
                Text("SD logging \(f?.status.map { $0.sdLogging ? "on" : "off" } ?? "-")").font(.caption)
            }
        }
    }

    private var generalPart: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Button("Read clock") { session?.readClock() }.disabled(!ready)
                Button("Set clock from this computer") { session?.setClock() }.disabled(!ready)
                    .help("The device keeps its clock in UTC, as Consensys and the dock software write it.")
                if let c = f?.clock {
                    Text("\(c.deviceMs.dateText), \(clockDifference(c.offsetMs)) from this computer's "
                        + "(round trip \(formatted(c.roundTripMs, 0)) ms)")
                        .font(.caption.monospaced()).lineLimit(1)
                }
            }
            HStack {
                Button("Toggle red LED") { session?.toggleLed() }.disabled(!(ready || streaming))
                    .help("The firmware's red-LED override, to tell this device from others. It stays on across a "
                        + "disconnect, until toggled again or the device loses power.")
                Text("Red LED \(f?.status.map { $0.redLedOn ? "on" : "off" } ?? "-")").font(.caption)
            }
            HStack {
                Button("Read Bluetooth module") { session?.readBluetoothModule() }.disabled(!ready)
                Text(f?.bluetoothModuleLabel ?? "").font(.caption).lineLimit(1)
            }
        }
    }

    private var testsPart: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Picker("Data-rate test (throughput)", selection: $testSeconds) {
                    ForEach(CaptureModel.dataRateSeconds, id: \.self) { Text("\($0) s").tag($0) }
                }
                .fixedSize()
                Button("Run") { session?.startDataRateTest(seconds: testSeconds) }.disabled(!ready)
                    .help("The firmware's own throughput test: the device sends test packets as fast as the link carries them")
                Text(dataRateText).font(.caption).lineLimit(2)
            }
            HStack {
                Picker("Factory self-test", selection: $suite) {
                    ForEach(factoryTestSuites.indices, id: \.self) { Text(factoryTestSuites[$0]).tag($0) }
                }
                .fixedSize()
                Button("Run") { session?.startFactoryTest(suite: suite) }.disabled(!ready)
                    .help("The suite the firmware runs on the production line. It holds the device until its report ends "
                        + "(about 15 s for the chips, 18 s for the LEDs, 35 s for everything, 75 s for the LED operating "
                        + "states) and cannot be stopped. Everything and the chips write a file to the SD card.")
                if f?.factoryTesting == true {
                    ProgressView().controlSize(.small)
                    Text("Running: the device answers nothing else until its report ends").font(.caption)
                } else if let r = f?.factoryTest {
                    Text(factoryTestSummary(r)).font(.caption.bold()).foregroundStyle(verdictColor(r))
                    Button("Report") { showingReport = true }.disabled(r.report.isEmpty)
                }
            }
            HStack {
                Picker("Clock drift every", selection: $driftSeconds) {
                    ForEach(CaptureModel.driftSeconds, id: \.self) { Text("\(Int($0)) s").tag($0) }
                }
                .fixedSize()
                if f?.measuringDrift == true {
                    Button("Stop") { session?.stopDrift() }
                } else {
                    Button("Start") { session?.startDrift(seconds: driftSeconds) }.disabled(!ready)
                        .help("Reads the device's clock at each interval against this computer's and fits the drift by "
                            + "least squares. Pauses while the device is not READY. Expect a usable figure within an hour or two.")
                }
                Button("Save CSV") {
                    do {
                        driftSaved = try session?.saveDrift(folder: model.recordingFolder).lastPathComponent
                    } catch {
                        driftSaved = "not saved: \(error)"
                    }
                }
                .disabled(f?.drift?.samples.isEmpty ?? true)
                Text(driftText).font(.caption.monospaced()).lineLimit(1)
            }
        }
    }

    private func verdictColor(_ r: FactoryTestResult) -> Color {
        if r.outcome == .complete { return r.verdict == .fail ? .red : r.verdict == .pass ? .green : .secondary }
        return r.outcome == .refused ? .orange : .red
    }

    private var driftText: String {
        guard let d = f?.drift else { return driftSaved ?? "" }
        let slope = d.slope
        let fit = slope.isNaN ? "3 samples first" : String(format: "%.2f ppm, %.3f s a day", slope * 1e6, slope * 86400)
        return "\(fit); \(d.current.count) samples over \(formatted(d.seconds, 0)) s" + (d.fit > 0 ? ", fit \(d.fit + 1)" : "")
            + (driftSaved.map { "; saved \($0)" } ?? "")
    }

    private var dataRateText: String {
        guard let f else { return "" }
        var text = f.dataRate ?? ""
        if let steady = f.dataRateSteadyKiBs { text += String(format: ", steady %.2f KiB/s from 1 s", steady) }
        if let message = f.dataRateMessage { text += " - \(message)" }
        return text
    }
}

/// A factory test's report, as the device printed it, with PASS, FAIL and WARNING picked out; to
/// copy, or save beside the recordings.
struct FactoryReportView: View {
    @ObservedObject var model: CaptureModel
    let session: DeviceSession
    let result: FactoryTestResult
    @Environment(\.dismiss) private var dismiss
    @SwiftUI.State private var saved: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("\(session.target.name): \(factoryTestSummary(result))").font(.headline)
                Spacer()
            }
            ScrollView {
                Text(highlighted)
                    .font(.system(.caption, design: .monospaced))
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(8)
            }
            .background(Color.secondary.opacity(0.08))
            HStack {
                Button("Copy") { copy(result.report) }
                Button("Save") {
                    do {
                        saved = "Saved to \(try session.saveFactoryReport(folder: model.recordingFolder).path)"
                    } catch {
                        saved = "Not saved: \(error)"
                    }
                }
                Text(saved ?? "").font(.caption).foregroundStyle(.secondary).lineLimit(1)
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(16)
        .frame(minWidth: 620, minHeight: 480)
    }

    private var highlighted: AttributedString {
        var text = AttributedString(result.report)
        for (word, color) in [("PASS", Color.green), ("FAIL", .red), ("WARNING", .orange)] {
            var from = text.startIndex
            while let range = text[from...].range(of: word) {
                text[range].foregroundColor = color
                text[range].font = .system(.caption, design: .monospaced).bold()
                from = range.upperBound
            }
        }
        return text
    }

    private func copy(_ text: String) {
        #if os(macOS)
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(text, forType: .string)
        #else
            UIPasteboard.general.string = text
        #endif
    }
}

extension Double {
    /// Milliseconds since the Unix epoch, in this computer's local time, to the millisecond.
    var dateText: String {
        let format = DateFormatter()
        format.dateFormat = "yyyy-MM-dd HH:mm:ss.SSS"
        return format.string(from: Date(timeIntervalSince1970: self / 1000))
    }
}

/// The device's configuration, edited as the Java driver edits it (bindings/CAPTURE.md): every
/// sensor it can turn on, every setting the library lists, what the configuration as it stands
/// breaks; then written, or taken afresh.
struct ConfigurationView: View {
    @ObservedObject var model: CaptureModel
    let session: DeviceSession
    @Environment(\.dismiss) private var dismiss
    @SwiftUI.State private var edit: Configuration?
    /// Bumped on every change: the edit is a reference, which SwiftUI does not watch.
    @SwiftUI.State private var revision = 0
    @SwiftUI.State private var notes: [String] = []
    @SwiftUI.State private var refused: String?
    @SwiftUI.State private var writing = false
    /// How many bytes the firmware's own checks changed of the edit, at the last Write.
    @SwiftUI.State private var corrected: Int?
    /// Raw audio records speech: Write is asking first.
    @SwiftUI.State private var confirmingSpeech = false
    /// The two ExG register banks as typed, shown afresh after every change.
    @SwiftUI.State private var banks = ["", ""]
    /// The ExG card's Advanced, folded by default.
    @SwiftUI.State private var exgAdvanced = false

    private var f: DeviceFigures? { model.figures[session.id] }

    var body: some View {
        let _ = revision
        let changed = edit.map { changedBytes($0.bytes, from: session.deviceConfiguration()) } ?? 0
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text("Configure \(session.target.name)").font(.headline)
                Text(changed == 0 ? "no changes" : "\(changed) bytes changed").font(.caption)
                    .foregroundStyle(changed == 0 ? Color.secondary : Color.orange)
                Spacer()
                if writing { ProgressView().controlSize(.small) }
                if let corrected { Text("the firmware's checks changed \(corrected) byte(s);").font(.caption) }
                Text(f?.configurationResult ?? "").font(.caption).lineLimit(1)
            }
            if let c = edit {
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        Text("Sensors").font(.subheadline.bold())
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 200), alignment: .leading)], alignment: .leading) {
                            // On an ExG board the ExG card below shows the ExG sensors, as its modes.
                            ForEach(listedSensors(c), id: \.self) { key in
                                Toggle(sensorName(key), isOn: Binding(
                                    get: { (try? c.sensorEnabled(key)) ?? false },
                                    set: { on in change(sensorName(key)) { try c.setSensorEnabled(key, on) } }))
                            }
                        }
                        heldSensorList(c)
                        if showsExgCard(c) { exgCard(c) }
                        rateList(c)
                        if !notes.isEmpty { Text("Also changed: \(notes.joined(separator: "; "))").font(.caption) }
                        let problems = c.problems
                        if !problems.isEmpty {
                            Text("As it stands: \(problems.joined(separator: "; "))").font(.caption).foregroundStyle(.orange)
                        }
                        if let refused { Text(refused).font(.caption).foregroundStyle(.red) }
                        Text("Settings").font(.subheadline.bold())
                        // On an ExG board the card shows the ExG settings, so the list leaves them out.
                        ForEach(listedSettings(c), id: \.key) { setting in settingRow(c, setting) }
                        // The settings the library holds back, and why: the event channel, audio and the TCXO.
                        ForEach(heldSettings(c), id: \.key) { held in
                            Text("\(held.name): \(held.why)").font(.caption).foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.trailing, 8)
                }
            } else {
                Text("The device's configuration is not read yet.").foregroundStyle(.secondary)
            }
            HStack {
                Button("Revert") { take() }
                Spacer()
                Button("Close") { dismiss() }
                Button("Write") {
                    // The firmware's own checks made on the edit first; then the question, where raw
                    // audio records speech; then the write.
                    guard let c = edit, let checked = session.checkEdit(c) else { return }
                    corrected = checked.corrected
                    revision += 1
                    if checked.asksSpeech {
                        confirmingSpeech = true
                    } else {
                        writing = true
                        session.writeConfiguration(c.bytes)
                    }
                }
                .keyboardShortcut(.defaultAction)
                .disabled(changed == 0 || writing || f?.ready != true)
            }
            Text("Nothing reaches the device until Write, which makes the firmware's own checks on the edit (what the "
                + "device would correct when it takes it), writes the ExG registers if they changed, then the "
                + "configuration, and reads it back. The device refuses a write while it is logging. Where the "
                + "firmware has them, Button Mode, What Else Starts Logging and Record TTL Input are the event "
                + "markers' settings, and Audio Recording and Sound Level the microphone's.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .padding(16)
        .frame(minWidth: 680, minHeight: 560)
        .onAppear { take() }
        .onChange(of: f?.configurationWrites) { _ in
            writing = false
            take()
        }
        // The probes decide which settings the device has: the configuration is taken afresh after them.
        .onChange(of: f?.eventChannel) { _ in take() }
        .onChange(of: f?.audio) { _ in take() }
        .alert("Raw audio records speech", isPresented: $confirmingSpeech) {
            Button("Write", role: .destructive) {
                guard let c = edit else { return }
                writing = true
                session.writeConfiguration(c.bytes)
            }
            Button("Cancel", role: .cancel) {
                session.note(.info, "configuration: not written; raw audio records speech, and the answer was no")
            }
        } message: {
            Text(speechQuestion)
        }
    }

    /// What the board does not carry, held with the library's reason (`sensorUnavailable`); the ExG
    /// sensors left to the card where it shows.
    private func heldSensorList(_ c: Configuration) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(heldSensors(c), id: \.key) { held in
                Toggle(isOn: .constant(false)) { Text(held.name) }
                    .disabled(true)
                    .help(held.why)
                Text(held.why).font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// Each enabled sensor's own rate against the sampling rate, as the library gives them
    /// (`rateRows`). Only the figures: whether a slower one is a fault shows in the problems.
    private func rateList(_ c: Configuration) -> some View {
        let rate = c.samplingRate
        return VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(c.rateRows.enumerated()), id: \.offset) { item in
                Text(rateRowText(item.element, samplingRate: rate)).font(.caption)
                    .foregroundStyle(item.element.covers ? Color.secondary : Color.orange)
            }
        }
    }

    /// A setting as its label and its control; a read-only one shown, not changed, with why.
    private func settingRow(_ c: Configuration, _ setting: Setting) -> some View {
        HStack {
            Text(plainLabel(setting.label)).frame(width: 260, alignment: .leading)
            control(c, setting)
                .disabled(setting.readOnly != nil)
                .help(setting.readOnly ?? "")
        }
    }

    /// The ExG card (bindings/CAPTURE.md, "The ExG card"): Off and the board's modes, what the chips
    /// hold, the gain and resolution, the rest of the ExG settings and the two chips' register banks
    /// under Advanced. Every value is the edit's, so the card, the sensors and the banks agree.
    private func exgCard(_ c: Configuration) -> some View {
        let choices = exgChoices(c)
        let settings = exgSettings(c)
        return VStack(alignment: .leading, spacing: 8) {
            Text("ECG/EMG (ExG)").font(.subheadline.bold())
            Picker("Mode", selection: Binding(
                get: { c.exgMode },
                set: { (i: Int) in
                    let label = choices.first { $0.index == i }?.label ?? "\(i)"
                    change("ExG \(label)") { try c.setExgMode(i) }
                }
            )) {
                ForEach(choices, id: \.index) { choice in Text(choice.label).tag(choice.index) }
            }
            .fixedSize()
            Text(exgHolds(c)).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            ForEach(settings.front, id: \.key) { setting in settingRow(c, setting) }
            DisclosureGroup("Advanced", isExpanded: $exgAdvanced) {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(settings.advanced, id: \.key) { setting in settingRow(c, setting) }
                    ForEach(0..<2, id: \.self) { chip in
                        HStack {
                            Text("Chip \(chip + 1) registers").frame(width: 260, alignment: .leading)
                            TextField("", text: $banks[chip])
                                .font(.system(.body, design: .monospaced))
                                .frame(maxWidth: 320)
                                .onSubmit { editBank(chip) }
                        }
                    }
                }
                .padding(.top, 4)
            }
        }
        .padding(10)
        .overlay(RoundedRectangle(cornerRadius: 8).stroke(Color.secondary.opacity(0.4)))
    }

    /// Chip `chip`'s bank as typed, set in the edit itself. Text that is not 10 bytes of hex is
    /// refused, with why, and changes nothing.
    private func editBank(_ chip: Int) {
        change("ExG chip \(chip + 1)'s registers") { () throws -> [String] in
            guard let c = edit else {
                throw ExgBankRefused(description: "no configuration to edit")
            }
            try setExgBank(c, chip: chip, hex: banks[chip])
            return []
        }
    }

    @ViewBuilder
    private func control(_ c: Configuration, _ setting: Setting) -> some View {
        if !setting.options.isEmpty {
            let value = (try? c.get(setting.key)) ?? 0
            Picker("", selection: Binding(
                get: { value },
                set: { v in change(plainLabel(setting.label)) { try c.set(setting.key, to: v) } }
            )) {
                ForEach(setting.options, id: \.value) { Text($0.label).tag($0.value) }
                if !setting.options.contains(where: { $0.value == value }) { Text("\(value) (not an option)").tag(value) }
            }
            .labelsHidden()
            .fixedSize()
        } else if setting.isText {
            TextField("", text: Binding(
                get: { (try? c.getText(setting.key)) ?? "" },
                set: { t in change(plainLabel(setting.label)) { try c.setText(setting.key, to: t) } }))
                .frame(maxWidth: 260)
        } else {
            TextField("", value: Binding(
                get: { (try? c.get(setting.key)) ?? 0 },
                set: { v in change(plainLabel(setting.label)) { try c.set(setting.key, to: v) } }), format: .number)
                .frame(maxWidth: 160)
        }
    }

    /// An edit: what else it changed, or why it was refused, which leaves the configuration as it was.
    private func change(_ what: String, _ run: () throws -> [String]) {
        do {
            notes = try run()
            refused = nil
        } catch {
            notes = []
            refused = "\(what): \(error)"
        }
        showBanks()
        revision += 1
    }

    /// The register banks as the edit now holds them.
    private func showBanks() {
        let bytes = edit?.bytes ?? Data()
        banks = [exgBankHex(bytes, chip: 0), exgBankHex(bytes, chip: 1)]
    }

    private func change(_ what: String, _ run: () throws -> Void) {
        change(what) { () throws -> [String] in
            try run()
            return []
        }
    }

    private func take() {
        edit = session.editConfiguration()
        notes = []
        refused = nil
        showBanks()
        revision += 1
    }
}

/// The device's calibrations (bindings/CAPTURE.md): each inertial sensor's at each range, as the
/// library reads them; one edited, then written, or the defaults put in.
struct CalibrationView: View {
    @ObservedObject var model: CaptureModel
    let session: DeviceSession
    @Environment(\.dismiss) private var dismiss
    @SwiftUI.State private var calibrations: [Calibration] = []
    @SwiftUI.State private var sensorId = 0
    @SwiftUI.State private var range = 0
    /// The fields: offset (3), sensitivity (3), alignment (9).
    @SwiftUI.State private var fields: [Double] = Array(repeating: 0, count: 15)
    @SwiftUI.State private var writing = false
    /// The library's warnings about the calibrations the device holds (`calibrationWarnings`).
    @SwiftUI.State private var warnings: [CalibrationWarning] = []

    private var f: DeviceFigures? { model.figures[session.id] }
    private var chosen: Calibration? { calibrations.first { $0.sensorId == sensorId && $0.range == range } }
    private var sensors: [Calibration] {
        calibrations.reduce(into: []) { out, c in if !out.contains(where: { $0.sensorId == c.sensorId }) { out.append(c) } }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text("Calibration of \(session.target.name)").font(.headline)
                Spacer()
                if writing { ProgressView().controlSize(.small) }
                Text(f?.configurationResult ?? "").font(.caption).lineLimit(1)
            }
            // A Shimmer3's low-noise accelerometer still on the pre-2025 default, as the library warns
            // of it: the values are shown and used as stored.
            ForEach(warnings, id: \.key) { warning in
                Text(warning.message).font(.caption).foregroundStyle(.orange).fixedSize(horizontal: false, vertical: true)
            }
            if calibrations.isEmpty {
                Text("The device's calibrations are not read yet.").foregroundStyle(.secondary)
            } else {
                HStack {
                    Picker("Sensor", selection: $sensorId) {
                        ForEach(sensors, id: \.sensorId) { Text(sensorName($0.sensor)).tag($0.sensorId) }
                    }
                    .fixedSize()
                    Picker("Range", selection: $range) {
                        ForEach(calibrations.filter { $0.sensorId == sensorId }, id: \.range) { c in
                            Text(c.rangeLabel + (c.range == rangeInUse(c.sensor) ? " (in use)" : "")).tag(c.range)
                        }
                    }
                    .fixedSize()
                }
                if let c = chosen {
                    Text(state(c)).font(.caption.bold()).foregroundStyle(c.own ? Color.green : Color.secondary)
                    Grid(alignment: .leading, horizontalSpacing: 8, verticalSpacing: 6) {
                        row("Offset", 0..<3)
                        row("Sensitivity", 3..<6)
                        row("Alignment", 6..<9)
                        row("", 9..<12)
                        row("", 12..<15)
                    }
                }
            }
            HStack {
                Button("Put the defaults in") { if let c = chosen { fields = c.defaults.values } }.disabled(chosen == nil)
                Button("Revert") { show() }.disabled(chosen == nil)
                Spacer()
                Button("Close") { dismiss() }
                Button("Write") {
                    guard let c = chosen else { return }
                    writing = true
                    session.writeCalibration(sensorId: c.sensorId, range: c.range, CalibrationValues(
                        offset: Array(fields[0..<3]), sensitivity: Array(fields[3..<6]), alignment: Array(fields[6..<15])))
                }
                .keyboardShortcut(.defaultAction)
                .disabled(chosen == nil || writing || f?.ready != true)
            }
            Text("An offset per axis (raw counts), a sensitivity per axis (counts per unit) and the alignment, row by row. "
                + "Write writes them as the Java driver does, rounded to what the device stores. The device rebuilds its "
                + "calibrations from its configuration when a configuration is written: write a calibration after it.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .padding(16)
        .frame(minWidth: 620, minHeight: 360)
        .onAppear { take(choose: true) }
        .onChange(of: sensorId) { _ in
            let of = calibrations.filter { $0.sensorId == sensorId }
            let inUse = of.first.flatMap { rangeInUse($0.sensor) }
            range = of.contains { $0.range == inUse } ? inUse! : of.first?.range ?? 0
            show()
        }
        .onChange(of: range) { _ in show() }
        .onChange(of: f?.configurationWrites) { _ in
            writing = false
            take(choose: false)
        }
    }

    private func row(_ label: String, _ at: Range<Int>) -> some View {
        GridRow {
            Text(label).foregroundStyle(.secondary)
            ForEach(Array(at), id: \.self) { i in
                TextField("", value: $fields[i], format: .number.grouping(.never)).frame(width: 110)
            }
        }
    }

    private func state(_ c: Calibration) -> String {
        guard c.own else { return "The defaults: not calibrated at this range" }
        let when = c.calibratedAtMs > 0 ? ", calibrated \(c.calibratedAtMs.dateText)" : ""
        return "The device's own, from \(calibrationSource(c.source))\(when)"
    }

    private func rangeInUse(_ sensor: String) -> Int? {
        guard let key = rangeSettings[sensor], let c = session.editConfiguration() else { return nil }
        return (try? c.get(key)).map(Int.init)
    }

    /// The calibrations read afresh; with `choose`, the first sensor at its range in use.
    private func take(choose: Bool) {
        calibrations = session.calibrations()
        warnings = session.calibrationWarnings()
        if choose || chosen == nil, let first = calibrations.first {
            sensorId = first.sensorId
            let inUse = rangeInUse(first.sensor)
            range = calibrations.contains { $0.sensorId == sensorId && $0.range == inUse } ? inUse! : first.range
        }
        show()
    }

    private func show() {
        if let c = chosen { fields = c.inForce.values }
    }
}

/// A Shimmer3R's SD card over Bluetooth (bindings/CAPTURE.md): its folders and free space; the files
/// ticked downloaded, each verified; the verified deleted, with the folders they leave empty.
struct SdCardView: View {
    @ObservedObject var model: CaptureModel
    @ObservedObject var card: SdCard
    @Environment(\.dismiss) private var dismiss
    @SwiftUI.State private var problem: String?
    @SwiftUI.State private var confirmingDelete = false

    private var folder: URL { model.recordingFolder.appendingPathComponent("SD card", isDirectory: true) }
    private var downloading: Bool { card.progress != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text("SD card of \(card.session.target.name)").font(.headline)
                Spacer()
                if card.busy && !downloading { ProgressView().controlSize(.small) }
                if let free = card.free {
                    Text("\(byteCount(UInt64(free[0]) * 1024)) free of \(byteCount(UInt64(free[1]) * 1024))").font(.caption)
                }
            }
            HStack(spacing: 2) {
                Button("card") { open("/") }.buttonStyle(.borderless)
                let parts = card.at == "/" ? [] : card.at.split(separator: "/").map(String.init)
                ForEach(parts.indices, id: \.self) { i in
                    Text("/").foregroundStyle(.secondary)
                    Button(parts[i]) { open(parts[...i].joined(separator: "/")) }.buttonStyle(.borderless)
                }
            }
            .font(.callout.monospaced())
            .disabled(card.busy)
            List {
                ForEach(card.entries, id: \.name) { e in row(e) }
            }
            .frame(minHeight: 220)
            .overlay {
                if card.free == nil {
                    Text(card.busy ? "Reading the card..." : "The card is not read.").foregroundStyle(.secondary)
                } else if card.entries.isEmpty {
                    Text("This folder is empty.").foregroundStyle(.secondary)
                }
            }
            if let p = card.progress {
                ProgressView(value: Double(p.done), total: Double(max(1, p.total)))
                Text("file \(p.index + 1) of \(p.count): \(p.path), \(byteCount(p.done)) of \(byteCount(p.total))"
                    + (p.bytesPerSecond > 0
                        ? String(format: ", %.1f KiB/s, ", p.bytesPerSecond / 1024) + "\(Int(p.secondsLeft.rounded())) s left" : ""))
                    .font(.caption.monospaced()).lineLimit(1)
            } else if let r = card.run {
                Text("Last download: \(r.done.count) of \(r.files.count) file(s) done, \(r.verified.count) verified and not yet deleted"
                    + (r.consensys ? "; \(r.companionsLeft) companion file(s) (events/, audio/) left on the card" : ""))
                    .font(.caption)
                ForEach(r.unlisted, id: \.self) { Text($0).font(.caption).foregroundStyle(.red).lineLimit(2) }
            }
            if let problem { Text(problem).font(.caption).foregroundStyle(.red).lineLimit(2) }
            HStack {
                Button("Download selected") { act { await card.download(into: folder) } }
                    .disabled(card.busy || card.selected.isEmpty)
                Button("Resume") { act { await card.resume() } }.disabled(card.busy || !card.resumable)
                Button("Abort") { card.abort() }.disabled(!downloading)
                Button("Delete verified from the card") { confirmingDelete = true }
                    .disabled(card.busy || (card.run?.verified.isEmpty ?? true))
                Toggle("Consensys backup layout", isOn: $card.consensys).disabled(card.busy)
                Spacer()
                Button("Close") { dismiss() }.keyboardShortcut(.cancelAction)
            }
            Text("Into \(folder.path). LogAndStream v1.01.011 or later, and not while streaming, logging or docked; "
                + "about 10 to 30 KB/s. With the Consensys backup layout the files go under <date and time>/<MAC>/, which "
                + "Consensys' Import Data From Backup Directory takes. A file downloaded whole, its size the card's, and read "
                + "by the library as a logged file is verified; only verified files can be deleted, and folders left empty "
                + "go with them. Where the device has the event markers or records audio, each data file's event file, WAV "
                + "and fingerprint file (events/, audio/) come with it without the layout, each read by the library to be "
                + "verified; with it, they stay on the card, which Consensys' importer needs.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .padding(16)
        .frame(minWidth: 640, minHeight: 460)
        .onAppear { if card.free == nil { act { await card.open() } } }
        .confirmationDialog(
            "Delete \(card.run?.verified.count ?? 0) verified file(s) from the card?", isPresented: $confirmingDelete
        ) {
            Button("Delete", role: .destructive) { act { await card.deleteVerified() } }
        } message: {
            Text("They are in \(folder.path).")
        }
    }

    private func row(_ e: SdEntry) -> some View {
        let path = SdCard.child(card.at, e.name)
        return HStack {
            Toggle("", isOn: Binding(
                get: { card.selected.contains(path) },
                set: { if $0 { card.selected.insert(path) } else { card.selected.remove(path) } }))
                .labelsHidden()
                .disabled(card.busy || e.nameTruncated)
            if e.directory {
                Button("\(e.name)/") { open(path) }.buttonStyle(.borderless).fontWeight(.semibold)
            } else {
                Text(e.name)
            }
            Spacer()
            if card.run?.verified.contains(path) == true { Text("verified").font(.caption).foregroundStyle(.green) }
            if !e.directory { Text(byteCount(e.size)).font(.caption.monospaced()).foregroundStyle(.secondary) }
            if e.modifiedMs > 0 {
                Text(Double(e.modifiedMs).dateText.prefix(16) + "").font(.caption.monospaced()).foregroundStyle(.secondary)
            }
        }
        .font(.callout.monospaced())
    }

    private func open(_ path: String) { act { await card.openFolder(path) } }

    private func act(_ body: @escaping () async -> String?) {
        problem = nil
        Task { problem = await body() }
    }
}

/// The device's names (bindings/CAPTURE.md): the name record read, the four names edited, each
/// previewed as the device will show it and checked as it would take it, written and read back; the
/// stock names restored; the reboot on disconnect armed.
struct NamesView: View {
    @ObservedObject var card: NamesCard
    @Environment(\.dismiss) private var dismiss
    @SwiftUI.State private var problem: String?

    private static let labels: [(NameField, String)] = [
        (.btClassic, "Bluetooth Classic"), (.ble, "BLE"), (.usbProduct, "USB product"), (.usbManufacturer, "USB manufacturer"),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text("Names of \(card.session.target.name)").font(.headline)
                Spacer()
                if card.busy { ProgressView().controlSize(.small) }
                if let writtenBy = card.writtenBy { Text(writtenBy).font(.caption).foregroundStyle(.secondary) }
                Text(state).font(.caption.bold()).foregroundStyle(card.record?.valid == false ? Color.orange : Color.secondary)
            }
            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 8) {
                ForEach(Self.labels, id: \.0) { field, label in
                    let check = card.check(field)
                    GridRow {
                        Text(label).foregroundStyle(.secondary)
                        VStack(alignment: .leading, spacing: 2) {
                            TextField("", text: Binding(get: { card.typed[field] }, set: { card.typed[field] = $0 }))
                                .textFieldStyle(.roundedBorder)
                                .font(.body.monospaced())
                                .frame(width: 260)
                                .disabled(card.busy || card.record == nil)
                            if let why = check.problem, card.record != nil {
                                Text(why).font(.caption).foregroundStyle(.red)
                                    .frame(width: 260, alignment: .leading).fixedSize(horizontal: false, vertical: true)
                            } else if card.record != nil {
                                Text(check.preview).font(.caption.monospaced()).foregroundStyle(.secondary)
                            }
                        }
                        Text("up to \(check.limit)").font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
            if let r = card.result {
                Text(r.message).font(.caption).foregroundStyle(r.complete ? Color.secondary : Color.red).lineLimit(3)
            }
            if let problem, problem != card.result?.message { Text(problem).font(.caption).foregroundStyle(.red) }
            HStack {
                Button("Read") { act { await card.read() } }.disabled(card.busy)
                Button("Restore the stock names") { act { await card.restoreStock() } }.disabled(card.busy || card.record == nil)
                Button("Reboot on disconnect") { act { await card.armReboot() } }.disabled(card.busy)
                Spacer()
                Button("Close") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Write") { act { await card.write() } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(card.busy || !card.writable)
            }
            Text("The names the device advertises over Bluetooth Classic and BLE and presents over USB, from the name "
                + "record in its expansion board's memory (Shimmer3R LogAndStream v1.01.009 or later, Shimmer3 v1.01.004 "
                + "or later). Each is a prefix the device completes with the last four digits of its MAC, as shown under "
                + "it; printable ASCII, no commas. Write writes them and reads them back; the device refuses it while "
                + "logging. It takes new names at its next Bluetooth start: Reboot on disconnect has it restart when you "
                + "disconnect, unless it is logging then.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .padding(16)
        .frame(minWidth: 560, minHeight: 340)
        .onAppear { if card.record == nil { act { await card.read() } } }
    }

    private var state: String {
        guard let r = card.record else { return "NOT READ" }
        return !r.valid ? "NOT VALID: THE STOCK NAMES IN USE" : card.stock ? "THE STOCK NAMES" : "THE DEVICE'S OWN NAMES"
    }

    private func act(_ body: @escaping () async -> String?) {
        problem = nil
        Task { problem = await body() }
    }
}

/// The event markers and audio recording (bindings/CAPTURE.md): whether the firmware has each, as
/// the probes at READY found; the event markers turned on and off, and each record listed as it
/// arrives, the newest first; the event channel's status and the audio recorder's status read; the
/// list saved as CSV; an event file, a WAV or a fingerprint file opened from this host.
struct EventsView: View {
    @ObservedObject var model: CaptureModel
    @ObservedObject var card: EventsCard
    @Environment(\.dismiss) private var dismiss
    @SwiftUI.State private var problem: String?
    @SwiftUI.State private var picking = false
    @SwiftUI.State private var saved: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text("Event markers and audio of \(card.session.target.name)").font(.headline)
                Spacer()
                if card.busy { ProgressView().controlSize(.small) }
            }
            Text("The firmware has the event markers: \(probeText(card.eventChannel)). It records audio: "
                + "\(probeText(card.audio)). The event markers are \(card.markersOn ? "on" : "off").")
                .font(.caption.bold())
            if let flags = card.audioFlags { Text(flags).font(.caption) }
            // Each from READY, and only where its probe said yes.
            HStack {
                Button("Event markers on") { act { await card.setMarkers(true) } }.disabled(!events)
                Button("Event markers off") { act { await card.setMarkers(false) } }.disabled(!events)
                Button("Read event status") { act { await card.readEventStatus() } }.disabled(!events)
                Button("Read audio status") { act { await card.readAudioStatus() } }.disabled(!audio)
            }
            Group {
                if let r = card.streamResult {
                    Text(r.message).font(.caption).foregroundStyle(r.complete ? Color.secondary : Color.red).lineLimit(3)
                }
                if let status = card.eventStatus { Text("Event status: \(status)").font(.caption).lineLimit(3) }
                if let status = card.audioStatus { Text("Audio status: \(status)").font(.caption).lineLimit(3) }
                if let problem, problem != card.streamResult?.message, problem != card.eventStatus,
                   problem != card.audioStatus, problem != card.opened?.lines.first
                {
                    Text(problem).font(.caption).foregroundStyle(.red)
                }
            }
            HStack {
                Text(card.markers.file.map { "The event file \($0): \(card.markers.all.count) record(s), the newest first" }
                    ?? "\(card.markers.records.count) record(s) listed, the newest first; \(card.markers.lost) lost on the link")
                    .font(.caption)
                Spacer()
                Button("Open a file...") { picking = true }
                Button("Save as CSV") { save() }.disabled(card.markers.all.isEmpty)
                Button("Clear") { card.clear() }
            }
            if let saved { Text(saved).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
            if let opened = card.opened {
                ScrollView {
                    Text(opened.lines.joined(separator: "\n"))
                        .font(.caption.monospaced())
                        .foregroundStyle(opened.refused ? Color.red : Color.primary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .textSelection(.enabled)
                }
                .frame(maxHeight: 120)
            }
            List {
                ForEach(card.markers.records.indices, id: \.self) { i in
                    let r = card.markers.records[i]
                    HStack {
                        Text("\(r.seq)").frame(width: 60, alignment: .trailing)
                        Text("\(eventSeconds(r.ticks)) s").frame(width: 170, alignment: .trailing)
                        Text(r.message)
                        Spacer()
                    }
                    .font(.callout.monospaced())
                }
            }
            .frame(minHeight: 200)
            HStack {
                Spacer()
                Button("Close") { dismiss() }.keyboardShortcut(.cancelAction)
            }
            Text("A Shimmer3R on LogAndStream v1.01.026 or later records the user button's presses and the TTL "
                + "input's edges, each with its own time, and its microphone, beside its data while it logs to its SD "
                + "card; the app asks once, at READY, whether the firmware has each. With the event markers on, the "
                + "device sends every record on this connection, in any state, until they are turned off or the link "
                + "drops: the inputs' state first. Each is listed with its sequence number, its time on the device's "
                + "clock in seconds, and what it is; a gap in the sequence numbers is records the link lost. While the "
                + "device streams, each edge and each loss of edges is drawn on the plot at its time. The settings are "
                + "in Configure. Every command here needs the device READY, and its probe to have said yes. Save as CSV "
                + "writes every record since Clear into the recordings' folder. Open a file reads an event file (no "
                + "extension: its records replace the list until a record arrives live), a WAV (.WAV) or a fingerprint "
                + "file (.AFP), copied off the card or downloaded with its session.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .padding(16)
        .frame(minWidth: 640, minHeight: 560)
        .fileImporter(isPresented: $picking, allowedContentTypes: [.item]) { result in
            switch result {
            case .success(let url):
                let scoped = url.startAccessingSecurityScopedResource()
                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                do {
                    problem = card.open(name: url.lastPathComponent, data: try Data(contentsOf: url))
                } catch {
                    problem = "\(url.lastPathComponent) could not be read: \(error.localizedDescription)"
                }
            case .failure(let error):
                problem = error.localizedDescription
            }
        }
        .task {
            while !Task.isCancelled {
                await card.refresh()
                try? await Task.sleep(nanoseconds: 200_000_000)
            }
        }
    }

    /// Whether the event markers' commands can be made now, and the audio status read.
    private var events: Bool { !card.busy && card.ready && card.eventChannel == true }
    private var audio: Bool { !card.busy && card.ready && card.audio == true }

    private func save() {
        do {
            saved = "Saved to \(try card.saveCsv(folder: model.recordingFolder).path)"
            problem = nil
        } catch {
            problem = "\(error)"
        }
    }

    private func act(_ body: @escaping () async -> String?) {
        problem = nil
        Task { problem = await body() }
    }
}

/// The Bluetooth module: its version, and its update with an image picked (nothing is bundled), over
/// BLE (bindings/CAPTURE.md).
struct ModuleUpdateView: View {
    let session: DeviceSession
    @Environment(\.dismiss) private var dismiss
    @SwiftUI.State private var f: DeviceFigures
    @SwiftUI.State private var image: (name: String, bytes: Data)?
    /// The image chosen as the card names it (`moduleImageLine`): its name, size and CRC-32.
    @SwiftUI.State private var imageLine: String?
    @SwiftUI.State private var picking = false
    @SwiftUI.State private var confirming = false
    @SwiftUI.State private var problem: String?

    init(session: DeviceSession) {
        self.session = session
        _f = SwiftUI.State(initialValue: session.figures())
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text("Bluetooth module of \(session.target.name)").font(.headline)
                Spacer()
                if f.updatingModule { ProgressView().controlSize(.small) }
            }
            HStack {
                Text("Version: \(f.bluetoothModuleLabel ?? "not read")").font(.body.monospaced()).lineLimit(2)
                Spacer()
                Button("Read version") { session.readBluetoothModule() }.disabled(!f.ready || f.updatingModule)
            }
            HStack {
                Button("Choose the image...") { picking = true }.disabled(f.updatingModule)
                Text(imageLine ?? "no image chosen")
                    .font(.caption).foregroundStyle(.secondary)
            }
            if f.updatingModule || f.moduleResult != nil {
                ProgressView(value: Double(f.moduleSent), total: Double(max(1, f.moduleTotal)))
                Text(f.moduleStatus ?? "").font(.caption).foregroundStyle(
                    f.moduleResult.map { $0.complete || $0.cancelled ? Color.secondary : Color.red } ?? Color.secondary
                ).lineLimit(3)
            }
            if let problem { Text(problem).font(.caption).foregroundStyle(.red) }
            HStack {
                Spacer()
                Button("Close") { dismiss() }.keyboardShortcut(.cancelAction).disabled(f.updatingModule)
                if f.updatingModule {
                    Button("Cancel the update") { session.cancelModuleUpdate() }
                } else {
                    Button("Update") { confirming = true }
                        .keyboardShortcut(.defaultAction)
                        .disabled(image == nil || session.moduleUpdateBlocked() != nil)
                        .help(session.moduleUpdateBlocked() ?? "")
                }
            }
            Text("What the radio module says about itself, which is not the sensor's firmware. Update writes the "
                + "image you choose to a Shimmer3R's IF820 over BLE, through the module's own update service "
                + "(LogAndStream v1.01.022 or later). Cancel stops it before the image is verified, and the module "
                + "keeps its firmware; after that it runs to its end. Once the module takes the image it restarts, "
                + "which ends the session: connect again to read its new version.")
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .padding(16)
        .frame(minWidth: 520, minHeight: 300)
        .fileImporter(isPresented: $picking, allowedContentTypes: [.data]) { result in
            switch result {
            case .success(let url):
                let scoped = url.startAccessingSecurityScopedResource()
                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                do {
                    let bytes = try Data(contentsOf: url)
                    image = (url.lastPathComponent, bytes)
                    imageLine = moduleImageLine(url.lastPathComponent, bytes)
                    problem = nil
                } catch {
                    problem = "the image could not be read: \(error.localizedDescription)"
                }
            case .failure(let error):
                problem = error.localizedDescription
            }
        }
        .alert("Update the Bluetooth module?", isPresented: $confirming) {
            Button("Update", role: .destructive) {
                guard let image else { return }
                Task {
                    do {
                        _ = try await session.updateModule(image: image.bytes)
                    } catch {
                        problem = "\(error)"
                    }
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("\(session.target.name) takes \(image?.name ?? "the image") into its IF820.")
        }
        .task {
            while !Task.isCancelled {
                f = session.figures()
                try? await Task.sleep(nanoseconds: 200_000_000)
            }
        }
    }
}
