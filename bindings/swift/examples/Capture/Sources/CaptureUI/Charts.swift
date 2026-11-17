// The plot (the chosen device's channels, in panels by name, and its event markers on every panel)
// and the Reception chart (a point a second for each device), drawn with Canvas.

import CaptureKit
import SwiftUI

let palette: [Color] = [.blue, .red, .green, .orange, .purple, .teal, .pink, .brown, .indigo, .mint]

struct PlotView: View {
    @ObservedObject var model: CaptureModel
    @State private var seconds = 10.0
    @State private var raw = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Picker("Window", selection: $seconds) {
                    ForEach([5.0, 10.0, 30.0], id: \.self) { Text("\(Int($0)) s").tag($0) }
                }
                .fixedSize()
                Picker("Values", selection: $raw) {
                    Text("Calibrated").tag(false)
                    Text("Raw").tag(true)
                }
                .fixedSize()
                Button("Clear") { model.selected?.clearPlot() }
                Spacer()
                Text(model.chosenTarget.map { $0.name + (model.selected == nil ? ": not connected" : "") } ?? "No device chosen")
                    .foregroundStyle(.secondary)
            }
            TimelineView(.periodic(from: .now, by: 0.1)) { _ in
                let panels = model.selected?.plot(seconds: seconds, raw: raw) ?? []
                ScrollView {
                    VStack(spacing: 8) {
                        ForEach(panels) { PanelChart(data: $0, seconds: seconds) }
                    }
                }
            }
        }
        .padding(10)
    }
}

/// One panel: its lines, scaled to fit, with the range and a legend.
struct PanelChart: View {
    let data: PanelData
    let seconds: Double

    var body: some View {
        let ys = data.lines.flatMap { $0.points.map(\.y) }.filter(\.isFinite)
        let low = ys.min() ?? 0
        let high = ys.max() ?? 1
        let pad = (high - low) * 0.05 + (high == low ? 0.1 : 0)
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(data.panel.rawValue).font(.caption.bold())
                ForEach(Array(data.lines.enumerated()), id: \.offset) { i, line in
                    Text(line.name).font(.caption2).foregroundStyle(palette[i % palette.count])
                }
                Spacer()
                Text(String(format: "%.4g to %.4g %@", low, high, data.lines.first?.units ?? "")).font(.caption2)
            }
            Canvas { context, size in
                for (i, line) in data.lines.enumerated() {
                    var path = Path()
                    for (k, p) in line.points.enumerated() where p.y.isFinite {
                        let point = CGPoint(
                            x: size.width * p.x / seconds,
                            y: size.height * (1 - (p.y - (low - pad)) / ((high + pad) - (low - pad))))
                        if k == 0 { path.move(to: point) } else { path.addLine(to: point) }
                    }
                    context.stroke(path, with: .color(palette[i % palette.count]), lineWidth: 1)
                }
                // The event markers: a dashed line each, coloured for its input, with the library's
                // words beside it where they do not sit on the last label drawn.
                let xs = data.markers.map { size.width * $0.x / seconds }
                let labelled = markerLabelled(xs)
                for (k, m) in data.markers.enumerated() {
                    var line = Path()
                    line.move(to: CGPoint(x: xs[k], y: 0))
                    line.addLine(to: CGPoint(x: xs[k], y: size.height))
                    context.stroke(line, with: .color(markerColor(m.input)), style: StrokeStyle(lineWidth: 1, dash: [4, 3]))
                    if labelled[k] {
                        context.draw(Text(m.label).font(.system(size: 10)), at: CGPoint(x: xs[k] + 3, y: 2), anchor: .topLeading)
                    }
                }
            }
            .frame(height: 110)
            .background(Color.gray.opacity(0.06))
        }
    }
}

/// An event marker's colour, for its input: the button, the TTL input, or another (none).
func markerColor(_ input: MarkerInput) -> Color {
    switch input {
    case .button: return .orange
    case .ttl: return .purple
    case .other: return .gray
    }
}

/// A point a second for each device: the samples received in that second, and the reception.
struct ReceptionView: View {
    @ObservedObject var model: CaptureModel

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Samples received each second (lines), and reception under 100 % (marks), for the last ten minutes")
                .font(.caption).foregroundStyle(.secondary)
            let series = model.sessions.compactMap { s in model.reception[s.id].map { (s.target.name, $0) } }
            let top = max(1, series.flatMap { $0.1.map(\.rate) }.max() ?? 1) * 1.1
            HStack {
                ForEach(Array(series.enumerated()), id: \.offset) { i, s in
                    Text(s.0).font(.caption).foregroundStyle(palette[i % palette.count])
                }
            }
            Canvas { context, size in
                let span = Double(CaptureModel.receptionPoints)
                let end = series.compactMap { $0.1.last?.at }.max() ?? 0
                for (i, s) in series.enumerated() {
                    var path = Path()
                    for (k, p) in s.1.enumerated() {
                        let x = size.width * (1 - (end - p.at) / span)
                        let point = CGPoint(x: x, y: size.height * (1 - p.rate / top))
                        if k == 0 { path.move(to: point) } else { path.addLine(to: point) }
                        if p.missing > 0 {
                            context.fill(Path(ellipseIn: CGRect(x: x - 2, y: size.height - 6, width: 4, height: 4)), with: .color(.red))
                        }
                    }
                    context.stroke(path, with: .color(palette[i % palette.count]), lineWidth: 1.5)
                }
            }
            .background(Color.gray.opacity(0.06))
            Text(String(format: "top %.0f samples/s", top)).font(.caption2).foregroundStyle(.secondary)
        }
        .padding(10)
    }
}
