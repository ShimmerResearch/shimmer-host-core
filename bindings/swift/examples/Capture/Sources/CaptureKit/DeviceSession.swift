// One device in Shimmer Capture: its link, the library's protocol over it, and the latest of
// everything it reported, for the device table, the plot and the files.
//
// The protocol is not thread-safe, so every call into it happens on the session's own serial
// queue: the link's bytes, the timer that drives its timeouts, and the commands the window sends.
// The window reads what it shows with `figures()` and `plot(...)`, which copy it out.

import Foundation
import ShimmerHostCore
import ShimmerHostCoreBLE
import ShimmerIf820
import ShimmerLogAndStream

public final class DeviceSession: Identifiable, @unchecked Sendable {
    public let id = UUID()
    public let target: Target
    /// What the app logs: called on the session's queue.
    public var onLog: (@Sendable (LogEntry) -> Void)?

    private let queue: DispatchQueue
    // Everything below is read and changed only on `queue`.
    private var link: Link?
    private var p: LogAndStreamProtocol?
    private var timer: DispatchSourceTimer?
    private var f = DeviceFigures()
    private var stats = ReceptionStats()
    private var channels: [Channel] = []
    private var index: (timestamp: Int?, arrival: Int?, prr: Int?, battery: Int?) = (nil, nil, nil, nil)
    private var ring = SampleRing(capacity: 1)
    private var recording: Recording?
    private var steadyFrom: (bytes: Int, elapsedMs: Int)?
    private var disconnecting = false
    /// The module's update under way: the library's update, the channel, and who waits for its end.
    private var moduleUpdate: (If820Update, ModuleUpdateChannel, CheckedContinuation<ModuleUpdateResult, Never>)?
    /// Bumped at each of the update's steps: a tick scheduled before it is passed over.
    private var moduleTick = 0
    /// The session's end, held while the update runs.
    private var endDuringUpdate: String?
    /// The configuration to write once the ExG registers before it are written.
    private var configurationAfterExg: Data?
    /// The library's calibration warnings were logged on this connection.
    private var calibrationWarned = false
    /// A clock read under way: when it was sent (this host's wall clock), and whether for the drift.
    private var clockAsked: (sentMs: Double, forDrift: Bool)?
    private var driftTimer: DispatchSourceTimer?
    /// The SD call awaited, and where a download's bytes go: one at a time.
    private var sdWaiter: CheckedContinuation<SdResult, Never>?
    private var sdOnData: ((UInt64, Data) -> Void)?
    /// A call awaited to the first event `match` takes: a names call's result, a command's.
    private var eventWaiter: (match: (Event) -> Bool, c: CheckedContinuation<Event?, Never>)?
    /// The event markers the device sent on this connection, the newest first.
    private var markers = EventMarkerList()
    /// The event markers on the plot, on the ring's time axis.
    private var plotMarkers = PlotMarkerList()
    /// Where the raw Timestamp is in a sample's values.
    private var rawTimestamp: Int?
    /// The latest sample of the stream under way: its raw Timestamp and its time on the ring's axis;
    /// nil before the stream's first sample and while the device is not streaming.
    private var latestSample: (ticks: Int, time: Double)?
    private let epoch: Double

    public init(target: Target, epoch: Double = monotonicSeconds()) {
        self.target = target
        self.epoch = epoch
        queue = DispatchQueue(label: "com.shimmerresearch.capture.\(target.name)")
        f.name = target.name
        f.link = target.transport.rawValue
    }

    // MARK: Commands

    /// For a test: the link to use instead of the target's.
    var testLink: Link?

    /// Opens the link and runs the handshake; throws if either fails, the link closed again.
    public func connect() async throws {
        let link = try testLink ?? makeLink(target)
        queue.sync {
            self.link = link
            f.connecting = true
            f.ended = false
            f.lastError = nil
            disconnecting = false
            calibrationWarned = false
            p = LogAndStreamProtocol()
            // On a Mac, a Shimmer3R's first command over BLE waits for the link's quiet spell.
            p?.firstStreamQuiet = target.transport == .ble && BleLink.firstStreamQuiet
        }
        say(.info, "connecting over \(target.transport.rawValue)")
        do {
            try await link.open(
                onBytes: { [weak self] data in self?.queue.async { self?.received(data) } },
                onLost: { [weak self] why in self?.queue.async { self?.lost(why) } })
        } catch {
            queue.sync {
                f.connecting = false
                f.ended = true
                self.link = nil
            }
            say(.error, "the link did not open: \(error)")
            throw error
        }
        queue.sync {
            f.link = link.summary
            startTimer()
            call { try $0.connect() }
        }
        let ready = await wait(seconds: 30) { $0.state == .ready || $0.state == .failed || $0.ended }
        queue.sync { f.connecting = false }
        guard ready, queue.sync(execute: { f.state == .ready }) else {
            let why = queue.sync { f.lastError } ?? "no handshake within 30 s"
            await disconnect()
            throw LinkError(why)
        }
        await probe()
    }

    /// Asked once, at READY (bindings/CAPTURE.md): whether the firmware records audio, then whether
    /// it has the event markers. Neither changes the device. What each said is in the figures, and
    /// decides which settings a configuration taken after them has.
    private func probe() async {
        await ask({ try $0.probeAudio() }) { $0.type == .audioSupport }
        await ask({ try $0.probeEventChannel() }) { $0.type == .eventStreamResult }
    }

    /// A probe made and awaited to the event `until` takes, as `await(_:until:)` awaits a call; not
    /// made on a session that has ended or is no longer READY, since the library refuses a call out
    /// of place unsent.
    private func ask(
        _ body: @escaping (LogAndStreamProtocol) throws -> Output, until: @escaping (Event) -> Bool
    ) async {
        _ = await withCheckedContinuation { (c: CheckedContinuation<Event?, Never>) in
            queue.async {
                guard self.p != nil, self.eventWaiter == nil, self.f.state == .ready, !self.f.ended else {
                    return c.resume(returning: nil)
                }
                self.eventWaiter = (until, c)
                self.call(body)
            }
        }
    }

    public func readBattery() { queue.async { self.call { try $0.readBattery() } } }
    public func readStatus() { queue.async { self.call { try $0.readStatus() } } }

    public func startStreaming() {
        queue.async {
            self.stats = ReceptionStats(samplingRateHz: self.f.rateHz, now: self.now())
            self.ring.clear()
            self.call { try $0.startStreaming() }
        }
    }

    public func stopStreaming() { queue.async { self.call { try $0.stopStreaming() } } }

    public func setSamplingRate(_ hz: Double) {
        queue.async {
            self.f.configurationResult = "writing \(hz) Hz"
            self.call { try $0.setSamplingRate(hz) }
        }
    }

    /// The device's configuration to edit (`Configuration`), from what the handshake read; nil before.
    /// Nothing reaches the device until `writeConfiguration`.
    public func editConfiguration() -> Configuration? {
        queue.sync { f.hardware == nil ? nil : p?.editConfiguration() }
    }

    /// The device's hardware, firmware and expansion board, as the handshake read them; nil before.
    /// A configuration made from other bytes (`Configuration(_:device:)`: an ExG register bank
    /// edited by hand) is made for it.
    public func deviceIdentity() -> DeviceIdentity? {
        queue.sync { f.hardware == nil ? nil : p?.deviceIdentity }
    }

    /// The library's warnings about the calibrations the device holds (`calibrationWarnings`): today
    /// a Shimmer3's low-noise accelerometer still on the pre-2025 default. The values stay as stored.
    public func calibrationWarnings() -> [CalibrationWarning] {
        queue.sync { f.hardware == nil ? [] : p?.calibrationWarnings ?? [] }
    }

    /// The device's calibrations, each sensor and range, as the library last read them.
    public func calibrations() -> [Calibration] {
        queue.sync { f.hardware == nil ? [] : p?.calibrations ?? [] }
    }

    /// Writes one sensor's calibration at one range, as the Java driver writes one; read back.
    public func writeCalibration(sensorId: Int, range: Int, _ values: CalibrationValues) {
        queue.async {
            self.f.configurationResult = "writing the calibration"
            self.call {
                try $0.writeCalibration(
                    sensorId: UInt32(sensorId), range: UInt32(range), offset: values.offset,
                    sensitivity: values.sensitivity, alignment: values.alignment)
            }
        }
    }

    /// The configuration the device holds.
    public func deviceConfiguration() -> Data {
        queue.sync { p?.configuration ?? Data() }
    }

    /// Writes configuration bytes (an edit's): the ExG registers first if they changed, which the
    /// chips take from their own command, then the configuration, read back as the handshake reads it.
    public func writeConfiguration(_ bytes: Data) {
        queue.async {
            guard let p = self.p else { return }
            self.f.configurationResult = "writing the configuration"
            let exg = bytes.count >= 30 ? Data(bytes[10..<30]) : Data()
            if !exg.isEmpty, exg != Data(p.configuration.dropFirst(10).prefix(20)) {
                self.configurationAfterExg = bytes
                self.call { try $0.writeExgRegisters(exg) }
            } else {
                self.call { try $0.writeConfiguration(bytes) }
            }
        }
    }

    /// The first part of the editor's Write, before anything is sent: the firmware's own checks made
    /// on the edit (`applyFirmwareRules`: what the device would correct when it takes it, so that
    /// what is written is what reads back), and whether Write must ask first, since raw audio
    /// records speech: where the edit's Audio Recording keeps raw audio and the device's own
    /// configuration does not already. How many bytes the checks changed; nil if not connected.
    public func checkEdit(_ edit: Configuration) -> (corrected: Int, asksSpeech: Bool)? {
        let checked: (corrected: Int, asksSpeech: Bool)? = queue.sync { () -> (corrected: Int, asksSpeech: Bool)? in
            guard let p = self.p, let corrected = try? edit.applyFirmwareRules(of: p) else { return nil }
            var already = false
            if let own = p.editConfiguration() { already = recordsSpeech(own) }
            return (corrected: corrected, asksSpeech: recordsSpeech(edit) && !already)
        }
        if let checked {
            say(.info, "configuration: the firmware's checks changed \(checked.corrected) byte(s) of the edit")
        }
        return checked
    }

    /// The editor's Write (bindings/CAPTURE.md): the firmware's checks made on the edit, the
    /// question asked where raw audio records speech (`confirmSpeech`: nothing is written if it
    /// answers no), then the edit written (`writeConfiguration`).
    public func writeEdit(_ edit: Configuration, confirmSpeech: () -> Bool) -> ConfigurationWrite {
        guard let checked = checkEdit(edit) else { return .notConnected }
        if checked.asksSpeech && !confirmSpeech() {
            say(.info, "configuration: not written; raw audio records speech, and the answer was no")
            return .declined
        }
        writeConfiguration(edit.bytes)
        return .written(corrected: checked.corrected)
    }

    /// The event markers the device sent on this connection, the newest first, and how many the link
    /// lost.
    public func eventMarkers() -> EventMarkerList {
        queue.sync { markers }
    }

    /// Empties the list of event markers.
    public func clearEventMarkers() {
        queue.sync { markers.clear() }
    }

    /// Shows an event file's records in the list in place of the live ones (`EventMarkerList.showFile`).
    public func showEventFile(_ name: String, records: [EventRecord], offsetTicks: Int) {
        queue.sync { markers.showFile(name, records: records, offsetTicks: offsetTicks) }
    }

    public func startDataRateTest(seconds: Int) {
        queue.async {
            self.f.dataRate = "starting"
            self.f.dataRateMessage = nil
            self.f.dataRateSteadyKiBs = nil
            self.steadyFrom = nil
            self.call { try $0.startDataRateTest(durationMs: UInt32(seconds * 1000)) }
        }
    }

    /// Runs the firmware's factory self-test with one of its suites (`factoryTestSuites`). The device
    /// answers nothing else until its report ends.
    public func startFactoryTest(suite: Int) {
        queue.async {
            self.say(.info, "factory test: \(factoryTestSuites[suite]); the device answers nothing else until it ends")
            self.call { try $0.startFactoryTest(suite: UInt32(suite)) }
        }
    }

    /// Saves the last factory test's report as a text file in `folder`; its URL.
    public func saveFactoryReport(folder: URL) throws -> URL {
        let (report, at) = queue.sync { (f.factoryTest?.report, f.factoryTestAt) }
        guard let report, let at else { throw LinkError("no factory test has run") }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appendingPathComponent(
            deviceFileName("shimmer-factory-test", device: target.name, started: at, extension: "txt"))
        try report.write(to: url, atomically: true, encoding: .utf8)
        say(.info, "saved the factory test's report to \(url.lastPathComponent)")
        return url
    }

    /// Tells the device to log to its SD card (its clock set first, unless it logs already), then
    /// reads the status, which alone says whether it logs: it does only if it can.
    public func startLogging() { queue.async { self.call { try $0.startLogging() } } }

    /// Tells the device to stop logging to its SD card, then reads the status.
    public func stopLogging() { queue.async { self.call { try $0.stopLogging() } } }

    /// Has the device rewrite its SD card's configuration file, if its configuration changed since.
    public func updateSdLogConfig() { queue.async { self.call { try $0.updateSdLogConfig() } } }

    /// An SD card call (`sdFreeSpace`, `sdListDirectory`, `sdFileInfo`, `sdDelete`, `sdDownload`),
    /// awaited to its result, which every one ends with: a refusal, the link lost or the protocol
    /// failing included. A download's bytes go to `onData` as they come, in order, on the session's
    /// queue. One at a time.
    public func sd(
        _ body: @escaping (LogAndStreamProtocol) throws -> Output, onData: ((UInt64, Data) -> Void)? = nil
    ) async -> SdResult {
        await withCheckedContinuation { c in
            queue.async {
                guard self.p != nil, self.sdWaiter == nil else {
                    let why = self.p == nil ? "not connected" : "another SD call is under way"
                    c.resume(returning: SdResult(values: [0, 0, -1], entries: [], message: "SD card: \(why)"))
                    return
                }
                self.sdWaiter = c
                self.sdOnData = onData
                self.call(body)
            }
        }
    }

    /// A call awaited to the first event `until` takes; nil if the link is lost, the protocol fails
    /// or the call is refused first. One at a time.
    public func await(
        _ body: @escaping (LogAndStreamProtocol) throws -> Output, until: @escaping (Event) -> Bool
    ) async -> Event? {
        await withCheckedContinuation { c in
            queue.async {
                guard self.p != nil, self.eventWaiter == nil else { return c.resume(returning: nil) }
                self.eventWaiter = (until, c)
                self.call(body)
            }
        }
    }

    /// The name record last read; what the library says of a name on this device (its limit, why
    /// not, the name it makes); and this hardware's stock name.
    public func names() -> NameRecord? { queue.sync { p?.names } }

    /// The platform that wrote the name record last read (`namesPlatform`), whether the record is
    /// valid or not; nil before one is read.
    public func namesPlatform() -> NamePlatform? { queue.sync { p?.namesPlatform } }

    public func nameCheck(_ field: NameField, _ text: String) -> (limit: Int, problem: String?, preview: String) {
        queue.sync {
            guard let p else { return (0, "not connected", "") }
            return (p.nameLimit(field), p.nameProblem(field, text), p.namePreview(field, text))
        }
    }

    public func stockName(_ field: NameField) -> String { queue.sync { p?.stockName(field) ?? "" } }

    /// Stops the download under way, if one is: its `sd` returns a result that is not complete.
    public func sdAbort() { queue.async { self.call { try $0.sdAbort() } } }

    /// Where a file from the card goes for Consensys to import it (`sdBackupPath`).
    public func sdBackupPath(_ cardPath: String, importStamp: String) -> String {
        queue.sync { p?.sdBackupPath(cardPath, importStamp: importStamp) ?? "" }
    }

    /// A data path's companion of a kind (`sdCompanionPath`): a folder's folder, or a file's file
    /// with one of the kind's extensions; nil where there is none, or no session.
    public func sdCompanionPath(_ dataPath: String, kind: Int, fileExtension: Int? = nil) -> String? {
        queue.sync { p?.sdCompanionPath(dataPath, kind: kind, fileExtension: fileExtension) }
    }

    /// The data file a file written beside one goes with (`sdDataPathForCompanion`); nil for any
    /// other path, or no session.
    public func sdDataPathForCompanion(_ path: String) -> String? {
        queue.sync { p?.sdDataPath(forCompanion: path) }
    }

    /// Reads the device's clock (`ClockReading`, in the figures).
    public func readClock() { queue.async { self.askClock(forDrift: false) } }

    /// Sets the device's clock from this host's, then reads it back.
    public func setClock() {
        queue.async {
            self.call { try $0.setRealTimeClock() }
            self.say(.info, "the clock set from this computer's")
            self.askClock(forDrift: false)
        }
    }

    /// Flips the firmware's red-LED override, then reads the status, which says whether it is on.
    public func toggleLed() { queue.async { self.call { try $0.toggleLed() } } }

    /// Reads the Bluetooth module's own version text (in the figures).
    public func readBluetoothModule() { queue.async { self.call { try $0.readBluetoothModuleVersion() } } }

    /// Reads the device's clock every `seconds` while it is READY, and fits its drift; a new
    /// measurement each time.
    public func startDrift(seconds: Double) {
        queue.async {
            self.driftTimer?.cancel()
            self.f.drift = ClockDrift()
            self.f.measuringDrift = true
            self.say(.info, "clock drift: measuring every \(formatted(seconds, seconds < 1 ? 1 : 0)) s")
            let timer = DispatchSource.makeTimerSource(queue: self.queue)
            timer.schedule(deadline: .now(), repeating: seconds)
            timer.setEventHandler { [weak self] in
                // Paused while the device is not READY, or a read is under way.
                guard let self, self.f.ready, self.clockAsked == nil else { return }
                self.askClock(forDrift: true)
            }
            timer.resume()
            self.driftTimer = timer
        }
    }

    public func stopDrift() { queue.async { self.endDrift("stopped") } }

    /// Saves the clock drift's samples as CSV in `folder`; its URL.
    public func saveDrift(folder: URL) throws -> URL {
        guard let drift = queue.sync(execute: { f.drift }), !drift.samples.isEmpty else {
            throw LinkError("no clock drift measured")
        }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appendingPathComponent(
            deviceFileName("shimmer-clock-drift", device: target.name, started: drift.startedAt, extension: "csv"))
        try drift.csv().write(to: url, atomically: true, encoding: .utf8)
        say(.info, "saved \(drift.samples.count) clock-drift samples to \(url.lastPathComponent)")
        return url
    }

    /// Records the stream to a new CSV file in `folder`, until it is stopped or the stream ends.
    public func startRecording(folder: URL) throws {
        try queue.sync {
            guard f.streaming, !channels.isEmpty else { throw LinkError("not streaming") }
            recording?.close()
            recording = try Recording(
                folder: folder, platform: (f.hardware ?? "").hasPrefix("Shimmer3R") ? "Shimmer3R" : "Shimmer3",
                macAddress: f.macAddress, channels: channels)
            f.recording = recording?.url
            f.recordedRows = 0
        }
        say(.info, "recording to \(queue.sync { f.recording?.lastPathComponent ?? "" })")
    }

    public func stopRecording() {
        queue.async { self.closeRecording("stopped") }
    }

    /// Stops a stream, then tells the library the link is lost and closes it. A module update under way
    /// is cancelled first.
    public func disconnect() async {
        cancelModuleUpdate()
        let streaming = queue.sync { () -> Bool in
            disconnecting = true
            return f.streaming
        }
        if streaming {
            stopStreaming()
            _ = await wait(seconds: 5) { $0.state != .streaming && $0.state != .stopping }
        }
        let link = queue.sync { () -> Link? in
            call(own: true) { try $0.linkLost(reason: "disconnected") }
            closeRecording("disconnected")
            endDrift("disconnected")
            endSd("disconnected")
            endEventWait()
            timer?.cancel()
            timer = nil
            f.ended = true
            defer { self.link = nil }
            return self.link
        }
        await link?.close()
        say(.info, "disconnected")
    }

    // MARK: The Bluetooth module's update (bindings/CAPTURE.md, bindings/HOST.md)

    /// Why this device's module cannot be updated now; nil if it can.
    public func moduleUpdateBlocked() -> String? {
        queue.sync { () -> String? in
            guard let p, let link, f.state == .ready, !f.ended else { return "not connected" }
            if moduleUpdate != nil { return "the Bluetooth module's update is running" }
            if link.moduleUpdate() == nil { return "only over BLE" }
            return moduleUnsupported(p)
        }
    }

    /// Why the library says this device's module may not be updated, as the card shows it
    /// (`moduleRefusalLine`: a refusal a firmware update would mend says so); nil if it may. On
    /// `queue`.
    private func moduleUnsupported(_ p: LogAndStreamProtocol) -> String? {
        guard let why = p.if820Unsupported else { return nil }
        do {
            let reason: If820Unsupported = try p.if820UnsupportedReason
            return moduleRefusalLine(why, reason)
        } catch {
            // No reason's code: the library's words as they are.
            return why
        }
    }

    /// Updates the Bluetooth module of a Shimmer3R on LogAndStream v1.01.022 or later with `image`,
    /// over the link's update channel: the library's update, each of its steps to the channel and
    /// each answer back. Throws if refused before anything is sent; otherwise returns the result,
    /// complete or not. Once the update has dropped the link, or the module has taken the image (it
    /// restarts, dropping the link), the session has ended: connect again.
    public func updateModule(image: Data) async throws -> ModuleUpdateResult {
        let refused: String? = queue.sync { () -> String? in
            guard let p, let link, f.state == .ready, !f.ended, eventWaiter == nil, sdWaiter == nil else {
                return "the update needs the device READY with nothing under way"
            }
            if moduleUpdate != nil { return "the Bluetooth module's update is running" }
            if let why = moduleUnsupported(p) { return why }
            guard link.moduleUpdate() != nil else { return "this link has no Bluetooth module update channel" }
            return nil
        }
        if let refused { throw LinkError(refused) }
        say(.info, "updating the Bluetooth module with \(image.count) bytes")
        return await withCheckedContinuation { (c: CheckedContinuation<ModuleUpdateResult, Never>) in
            queue.async {
                guard let channel = self.link?.moduleUpdate() else {
                    c.resume(returning: self.moduleRefusal("the link went"))
                    return
                }
                self.moduleUpdate = (If820Update(image: image), channel, c)
                self.f.updatingModule = true
                self.f.moduleSent = 0
                self.f.moduleTotal = image.count
                self.f.moduleStatus = nil
                self.feedModule { try $0.start(monotonicMs()) }
            }
        }
    }

    /// Cancels the module's update: before VERIFY the module keeps its firmware; after, it runs on.
    public func cancelModuleUpdate() {
        queue.async { self.feedModule { try $0.cancel(monotonicMs()) } }
    }

    /// A result for an update that never began.
    private func moduleRefusal(_ why: String) -> ModuleUpdateResult {
        ModuleUpdateResult(
            complete: false, cancelled: false, transient: true, status: nil, message: why, bytes: 0, crc32: 0,
            chunk: 0, service: nil, durationMs: 0)
    }

    /// The update's next steps, done in order; nothing once it has ended (a channel's late news). On
    /// `queue`.
    private func feedModule(_ next: (If820Update) throws -> [If820Update.Step]) {
        guard let update = moduleUpdate else { return }
        let (u, channel, _) = update
        let steps: [If820Update.Step]
        do {
            steps = try next(u)
        } catch {
            endModuleUpdate(moduleRefusal("the library failed: \(error)"))
            return
        }
        for step in steps {
            switch step {
            case .open(let attempt), .reconnect(let attempt):
                let reconnecting = step != .open(attempt: attempt)
                Task {
                    do {
                        let service =
                            reconnecting
                            ? try await channel.reconnect()
                            : try await channel.open(
                                onStatus: { [weak self] b in self?.queue.async { self?.feedModule { try $0.status(b, monotonicMs()) } } },
                                onLost: { [weak self] in self?.queue.async { self?.feedModule { try $0.linkLost(monotonicMs()) } } })
                        self.queue.async {
                            self.feedModule { try $0.opened(attempt: attempt, service: service == .secure ? .secure : .plain, monotonicMs()) }
                        }
                    } catch {
                        let transient = (error as? UpdateChannelError)?.transient ?? true
                        self.queue.async {
                            self.feedModule { try $0.openFailed(attempt: attempt, why: "\(error)", transient: transient, monotonicMs()) }
                        }
                    }
                }
            case .drop:
                channel.drop()
            case .write(let id, let toData, let bytes):
                Task {
                    let ok: Bool
                    do {
                        try await channel.write(toData: toData, bytes)
                        ok = true
                    } catch {
                        ok = false
                    }
                    self.queue.async { self.feedModule { try $0.written(id: id, ok: ok, monotonicMs()) } }
                }
            case .progress(let sent, let total):
                f.moduleSent = sent
                f.moduleTotal = total
            case .status(let text):
                f.moduleStatus = text
                say(.info, text)
            case .finished(let result):
                endModuleUpdate(result)
                return
            }
        }
        moduleTick += 1
        if let deadline = u.nextDeadline {
            let tick = moduleTick
            let wait = Double(deadline > monotonicMs() ? deadline - monotonicMs() : 0) / 1000
            queue.asyncAfter(deadline: .now() + wait) {
                guard self.moduleTick == tick else { return }
                self.feedModule { try $0.tick(monotonicMs()) }
            }
        }
    }

    /// The update is over: its channel closed, the protocol going on, or the session's end, held
    /// while it ran, taken now. On `queue`.
    private func endModuleUpdate(_ result: ModuleUpdateResult) {
        guard let update = moduleUpdate else { return }
        let (_, channel, done) = update
        moduleUpdate = nil
        moduleTick += 1
        f.updatingModule = false
        f.moduleResult = result
        f.moduleStatus = result.message
        say(result.complete ? .info : .warning, "the module's update: \(result.message)")
        Task { await channel.close() }
        done.resume(returning: result)
        if let why = endDuringUpdate {
            endDuringUpdate = nil
            lost(why)
        }
    }

    // MARK: What the window reads

    public func figures() -> DeviceFigures {
        queue.sync {
            var out = f
            out.samples = stats.samples
            out.missing = stats.missing
            out.reception = stats.reception
            out.delayMs = stats.delayMs
            out.worstDelayMs = stats.worstDelayMs
            out.sinceLastMs = stats.lastReceived.map { (now() - $0) * 1000 }
            out.stalled = f.streaming && (out.sinceLastMs ?? 0) > 1000
            out.recordedRows = recording?.rows ?? f.recordedRows
            return out
        }
    }

    /// Ends the reception window, a point a second for the Reception chart; also sets Rx /s.
    public func endWindow() -> ReceptionPoint {
        queue.sync {
            let point = stats.endWindow(now: now(), at: now())
            f.rxPerSecond = point.rate
            return point
        }
    }

    /// The plot's panels over the last `seconds`, calibrated or raw values, each with the event
    /// markers in the window.
    public func plot(seconds: Double, raw: Bool, pointsPerLine: Int = 1500) -> [PanelData] {
        queue.sync {
            let samples = ring.recent(seconds: seconds, limit: pointsPerLine)
            guard let first = samples.first else { return [] }
            let shown = plotMarkers.markers.compactMap { m -> PlotMarker? in
                let x = m.x - first.time
                return x >= 0 && x <= seconds ? PlotMarker(x: x, label: m.label, input: m.input) : nil
            }
            var panels: [PlotPanel: PanelData] = [:]
            for (i, c) in channels.enumerated() where (c.format == .raw) == raw {
                guard let panel = plotPanel(for: c.name) else { continue }
                let points = samples.map { (x: $0.time - first.time, y: $0.values[i]) }
                panels[panel, default: PanelData(panel: panel, lines: [], markers: shown)].lines.append((c.name, c.units, points))
            }
            return PlotPanel.allCases.compactMap { panels[$0] }
        }
    }

    /// Empties the plot: its samples and its event markers.
    public func clearPlot() {
        queue.async {
            self.ring.clear()
            self.plotMarkers.clear()
        }
    }

    /// Waits until `condition` holds of the figures, or `seconds` pass; whether it held.
    public func wait(seconds: Double, until condition: @escaping (DeviceFigures) -> Bool) async -> Bool {
        let end = monotonicSeconds() + seconds
        while monotonicSeconds() < end {
            if condition(figures()) { return true }
            try? await Task.sleep(nanoseconds: 20_000_000)
        }
        return condition(figures())
    }

    // MARK: The loop (on `queue`)

    private func now() -> Double { monotonicSeconds() - epoch }

    private func startTimer() {
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now(), repeating: .milliseconds(20))
        timer.setEventHandler { [weak self] in
            // The protocol rests while the module's update runs: nothing of its own goes out beside it.
            guard let self, self.moduleUpdate == nil, let p = self.p, let deadline = p.nextDeadline,
                monotonicMs() >= deadline
            else { return }
            self.call(own: true) { try $0.tick() }
        }
        timer.resume()
        self.timer = timer
    }

    private func received(_ data: Data) {
        call(own: true) { try $0.receive(data) }
    }

    private func lost(_ why: String) {
        guard !disconnecting else { return }
        // The module's update drops the link itself when it stalls, and reconnects: the end waits.
        if moduleUpdate != nil {
            endDuringUpdate = why
            say(.info, "the link ended (\(why)); the module's update goes on")
            return
        }
        f.linkLost += 1
        say(.warning, why)
        call(own: true) { try $0.linkLost(reason: why) }
        closeRecording("the link was lost")
        endDrift("the link was lost")
        endSd("the link was lost")
        endEventWait()
        timer?.cancel()
        timer = nil
        f.ended = true
        link = nil
    }

    /// Makes a call into the protocol and handles what it produced. While the module's update runs
    /// every command is refused; `own` is the session's own call: the bytes received, a tick, a
    /// lost link.
    private func call(own: Bool = false, _ body: (LogAndStreamProtocol) throws -> Output) {
        guard let p else { return }
        guard own || moduleUpdate == nil else {
            say(.warning, "the Bluetooth module's update is running")
            return
        }
        do {
            let out = try body(p)
            for write in out.writes { link?.write(write) }
            for e in out.events { handle(e, p) }
        } catch {
            f.errors += 1
            f.lastError = "\(error)"
            say(.error, "\(error)")
            endSd("\(error)")
            endEventWait()
        }
    }

    private func endEventWait() {
        let waiter = eventWaiter
        eventWaiter = nil
        waiter?.c.resume(returning: nil)
    }

    /// The SD call awaited ends with `result`.
    private func endSd(_ result: SdResult) {
        let waiter = sdWaiter
        sdWaiter = nil
        sdOnData = nil
        waiter?.resume(returning: result)
    }

    private func endSd(_ why: String) {
        if sdWaiter != nil { endSd(SdResult(values: [0, 0, -1], entries: [], message: "SD card: \(why)")) }
    }

    private func handle(_ e: Event, _ p: LogAndStreamProtocol) {
        apply(e, p)
        // The call awaited ends with the event it waits for, after it is applied; or with an error.
        if let waiter = eventWaiter, waiter.match(e) {
            eventWaiter = nil
            waiter.c.resume(returning: e)
        } else if e.type == .error {
            endEventWait()
        }
    }

    private func apply(_ e: Event, _ p: LogAndStreamProtocol) {
        switch e.type {
        case .stateChanged:
            let was = f.state
            f.state = e.state
            if was == .streaming, e.state != .streaming { closeRecording("the stream stopped") }
            // A stream's markers are placed by its own samples: none before its first.
            if was != e.state, was == .streaming || e.state == .streaming { latestSample = nil }
        case .initialised:
            f.hardware = e.message
            f.rateHz = p.samplingRate
            channels = p.channels
            let calibrated = { (name: String) in p.channelIndex(name, format: .calibrated) }
            index = (calibrated("Timestamp"), calibrated("System_Timestamp"),
                     calibrated("Packet_Reception_Rate_Trial"), calibrated("Batt_Percentage"))
            rawTimestamp = p.channelIndex("Timestamp", format: .raw)
            ring = SampleRing(capacity: min(65536, Int((p.samplingRate.isNaN ? 128 : p.samplingRate) * 31)))
            f.macAddress = p.macAddress
            say(.info, e.message ?? "")
            // Once per connection: the library's calibration warnings (bindings/CAPTURE.md).
            if !calibrationWarned {
                calibrationWarned = true
                for w in p.calibrationWarnings { say(.warning, w.message) }
            }
        case .sample:
            let v = e.values
            let value = { (i: Int?) in i.map { v[$0] } ?? .nan }
            stats.sample(deviceMs: value(index.timestamp), arrivalMs: value(index.arrival), now: now())
            if let i = index.prr { f.prr = v[i] }
            if let i = index.battery { f.battery = v[i] }
            recording?.append(v, hostMs: wallMs())
            let time = value(index.arrival).isNaN ? now() : value(index.arrival) / 1000
            ring.append(time: time, values: v)
            if let i = rawTimestamp, v[i].isFinite { latestSample = (Int(v[i]), time) }
        case .error:
            f.errors += 1
            f.lastError = e.message
            say(.error, e.message ?? "")
        case .discarded:
            say(.warning, e.message ?? "")
        case .linkLost:
            break  // said by `lost` or `disconnect`
        case .dataRateProgress, .dataRateResult:
            guard let r = e.dataRate else { break }
            if steadyFrom == nil, r.elapsedMs >= 1000 { steadyFrom = (r.bytes, r.elapsedMs) }
            var figures = String(format: "%.2f KiB/s", r.kibPerSecond)
            if r.missingPackets > 0 || r.droppedBytes > 0 {
                figures += ", \(r.missingPackets) missing, \(r.droppedBytes) B dropped"
            }
            if e.type == .dataRateResult {
                f.dataRate = figures
                f.dataRateMessage = e.message
                if let from = steadyFrom, r.elapsedMs > from.elapsedMs {
                    f.dataRateSteadyKiBs = Double(r.bytes - from.bytes) / Double(r.elapsedMs - from.elapsedMs) * 1000 / 1024
                }
                say(r.complete && r.missingPackets == 0 && r.droppedBytes == 0 ? .info : .warning,
                    "data-rate test: \(e.message ?? figures)")
            } else {
                f.dataRate = figures + " ..."
            }
        case .configurationResult:
            let complete = e.values.first == 1
            f.configurationResult = e.message
            f.configurationComplete = complete
            f.rateHz = p.samplingRate
            // The library's message says what was written: "sampling rate 256 Hz: ...", "configuration: ...".
            say(complete ? .info : .warning, e.message ?? "a configuration write ended")
            if let next = configurationAfterExg {
                configurationAfterExg = nil
                if complete {
                    call { try $0.writeConfiguration(next) }
                    break
                }
            }
            f.configurationWrites += 1
        case .battery:
            f.batteryDetail = e.battery
            if let b = e.battery, f.battery.isNaN || index.battery == nil { f.battery = b.percent }
            say(.info, "battery: \(e.message ?? "")")
        case .status:
            f.status = e.status
            f.statusText = e.message
            say(.info, "status: \(e.message ?? "")")
        case .factoryTestResult:
            guard let r = e.factoryTest else { break }
            f.factoryTest = r
            f.factoryTestAt = Date()
            let passed = r.outcome == .complete && r.verdict != .fail
            say(passed ? .info : r.outcome == .refused ? .warning : .error, "factory test, \(factoryTestSummary(r))")
        case .realTimeClock:
            guard let deviceMs = e.realTimeClockMs, let asked = clockAsked else { break }
            clockAsked = nil
            let back = wallMs()
            let reading = ClockReading(deviceMs: Double(deviceMs), sentMs: asked.sentMs, backMs: back)
            f.clock = reading
            if asked.forDrift, f.measuringDrift, var drift = f.drift {
                if let step = drift.add(reading, wallMinusMonotonicMs: back - monotonicSeconds() * 1000) {
                    say(.warning, "this computer's clock stepped by \(clockDifference(step)): the drift's fit starts again")
                }
                f.drift = drift
            } else if !asked.forDrift {
                say(.info, "the clock: \(clockDifference(reading.offsetMs)) from this computer's (round trip "
                    + "\(formatted(reading.roundTripMs, 0)) ms)")
            }
        case .commandResult:
            let complete = e.values.first == 1
            switch e.values.count > 1 ? Int(e.values[1]) : -1 {
            case 0xA1:
                // The module's own text, and the library's label for it, which is what the app shows.
                if complete {
                    let text = e.message ?? ""
                    let label = p.bluetoothModuleLabel(text)
                    f.bluetoothModule = text.trimmingCharacters(in: .whitespacesAndNewlines)
                    f.bluetoothModuleLabel = bluetoothModuleShown(label)
                    say(.info, bluetoothModuleLogLine(label, text))
                } else {
                    say(.warning, "Bluetooth module: \(f.bluetoothModuleLabel ?? e.message ?? "")")
                }
            case 0x06:
                say(complete ? .info : .warning, e.message ?? "red LED toggle")
                if complete { call { try $0.readStatus() } }
            case 0x9C:
                say(complete ? .info : .warning, e.message ?? "SD configuration file update")
            case 0xB7:
                say(complete ? .info : .warning, e.message ?? "reboot on disconnect")
            default:
                say(complete ? .info : .warning, e.message ?? "\(e.type)")
            }
        case .loggingResult:
            say(e.values.first == 1 ? .info : .warning, e.message ?? "SD logging")
            call { try $0.readStatus() }
        case .sdResult:
            guard let r = e.sd else { break }
            // A listing says itself in the view; each other result is logged.
            if r.command != .listDirectory || !r.complete { say(r.complete ? .info : .warning, r.message) }
            endSd(r)
        case .sdData:
            if let offset = e.sdOffset, let bytes = e.packet { sdOnData?(offset, bytes) }
        case .namesResult:
            say(e.names?.complete == true ? .info : .warning, e.message ?? "names")
        case .factoryTestReportText:
            // The report as it comes (C ABI 27); the app shows it whole, from the result.
            break
        case .expansionBoardMemory, .dockResult, .occupancy, .activeSlot, .smartDockRestarted, .smartDockResult:
            // A dock's own (DockSession's) and a base's; a Bluetooth protocol makes none of them.
            break
        case .verisenseReady, .verisenseResult, .verisenseStream, .verisenseSyncData, .verisenseSyncResult,
            .verisenseCalibration, .verisensePpgLedTestFailed, .verisenseDebugReply, .verisensePayloadCrcErrors,
            .verisenseFactoryTestReportText, .verisenseFactoryTestReport, .verisenseOperationResult,
            .verisenseQueryResult, .verisenseThroughput, .verisenseHubFirmwareProgress, .verisenseHubFirmwareVersion:
            // A Verisense session's own; a Shimmer's protocol makes none.
            break
        case .spanSettings, .spectrum, .nodeData, .nodeStatus, .radioFrame, .powerOnReset, .spanResult:
            // A NeuroLynQ Span's own (SpanProtocol's); a Shimmer's protocol makes none.
            break
        case .eventStreamResult:
            // A probe's answer, or the event markers turned on or off.
            guard let r = e.eventStream else { break }
            f.eventChannel = p.eventChannel
            if r.complete {
                f.eventMarkersOn = r.enabled
                if r.enabled { markers.optedIn() }
            }
            say(r.enabled && !r.complete ? .warning : .info, r.message)
        case .eventRecord:
            guard let r = e.eventRecord else { break }
            markers.add(r)
            // Drawn while the device streams, from the stream's first sample on.
            if f.streaming, let latest = latestSample,
                let marker = plotMarker(r, latestTimestamp: latest.ticks, latestX: latest.time)
            {
                plotMarkers.add(marker)
            }
            say(.info, "event marker \(r.seq) at \(eventSeconds(r.ticks)) s: \(r.message)")
        case .eventChannelStatus:
            say(.info, "event status: \(e.message ?? "")")
        case .audioSupport:
            f.audio = p.audio
            say(.info, e.message ?? "audio recording")
        case .audioStatus:
            say(.info, "audio status: \(e.message ?? "")")
        }
    }

    private func wallMs() -> Double { Date().timeIntervalSince1970 * 1000 }

    private func askClock(forDrift: Bool) {
        guard clockAsked == nil else { return }
        clockAsked = (wallMs(), forDrift)
        call { try $0.readRealTimeClock() }
        if f.state != .ready { clockAsked = nil }  // refused: the protocol said why
    }

    private func endDrift(_ why: String) {
        guard f.measuringDrift else { return }
        driftTimer?.cancel()
        driftTimer = nil
        f.measuringDrift = false
        say(.info, "clock drift: \(why) after \(f.drift?.samples.count ?? 0) samples")
    }

    private func closeRecording(_ why: String) {
        guard let recording else { return }
        recording.close()
        f.recordedRows = recording.rows
        self.recording = nil
        say(.info, "saved \(recording.rows) samples to \(recording.url.lastPathComponent) (\(why))")
    }

    /// Logs a line as this device's: for what the window does with it (the SD card's files).
    public func note(_ level: LogEntry.Level, _ text: String) { say(level, text) }

    private func say(_ level: LogEntry.Level, _ text: String) {
        onLog?(LogEntry(device: target.name, level: level, text: text))
    }
}

/// Monotonic seconds, for arrival times and the figures' windows.
public func monotonicSeconds() -> Double {
    Double(clock_gettime_nsec_np(CLOCK_MONOTONIC)) / 1e9
}
