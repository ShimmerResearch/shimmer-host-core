// The event log: filtered, saved to a file, and the devices' summary copied for a bug report.

import CaptureKit
import SwiftUI
import UniformTypeIdentifiers

#if os(macOS)
    import AppKit
#else
    import UIKit
#endif

struct LogView: View {
    @ObservedObject var model: CaptureModel
    @State private var minimum: LogEntry.Level = .info
    @State private var saving = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Picker("Show", selection: $minimum) {
                    Text("All").tag(LogEntry.Level.info)
                    Text("Warnings+").tag(LogEntry.Level.warning)
                    Text("Errors").tag(LogEntry.Level.error)
                }
                .fixedSize()
                Button("Save log") { saving = true }
                Button("Copy summary") { copy(model.summary()) }
            }
            ScrollViewReader { proxy in
                List(model.log.filter { $0.level >= minimum }) { entry in
                    Text(entry.line)
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(entry.level == .error ? .red : entry.level == .warning ? .orange : .primary)
                        .textSelection(.enabled)
                        .id(entry.id)
                }
                .onChange(of: model.log.count) { _ in
                    if let last = model.log.last { proxy.scrollTo(last.id, anchor: .bottom) }
                }
            }
        }
        .padding(10)
        .fileExporter(
            isPresented: $saving, document: TextFile(text: model.logText(minimum: minimum)),
            contentType: .plainText, defaultFilename: "shimmer-capture-log.txt"
        ) { _ in }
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

struct TextFile: FileDocument {
    static var readableContentTypes: [UTType] { [.plainText] }
    var text: String

    init(text: String) {
        self.text = text
    }

    init(configuration: ReadConfiguration) throws {
        text = String(decoding: configuration.file.regularFileContents ?? Data(), as: UTF8.self)
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: Data(text.utf8))
    }
}
