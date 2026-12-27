import AppKit
import SwiftUI

final class PanelModel: ObservableObject {
    enum Mode: Equatable { case recording, finishing, message(String) }
    @Published var mode = Mode.recording
    @Published var text = ""
    @Published var level: Float = 0
}

/// The small panel at the bottom of the screen. It never takes the focus from the app the user dictates into.
final class PanelController {
    let model = PanelModel()
    private let panel: NSPanel
    private var hiding: DispatchWorkItem?

    init() {
        panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 460, height: 130),
            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.level = .statusBar
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.hidesOnDeactivate = false
        panel.contentView = NSHostingView(rootView: PanelView(model: model))
    }

    func showRecording() {
        model.text = ""
        model.level = 0
        show(.recording)
    }

    func showFinishing() {
        if panel.isVisible { show(.finishing) }
    }

    func show(message: String) {
        show(.message(message))
        let work = DispatchWorkItem { [weak self] in self?.hide() }
        hiding = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5, execute: work)
    }

    func hide() {
        hiding?.cancel()
        panel.orderOut(nil)
    }

    private func show(_ mode: PanelModel.Mode) {
        hiding?.cancel()
        model.mode = mode
        let mouse = NSEvent.mouseLocation
        let screen = NSScreen.screens.first { NSMouseInRect(mouse, $0.frame, false) } ?? NSScreen.main
        if let area = screen?.visibleFrame {
            panel.setFrameOrigin(NSPoint(x: area.midX - panel.frame.width / 2, y: area.minY + 24))
        }
        panel.orderFrontRegardless()
    }
}

private struct PanelView: View {
    @ObservedObject var model: PanelModel

    var body: some View {
        VStack {
            Spacer(minLength: 0)
            HStack(spacing: 10) {
                switch model.mode {
                case .recording:
                    Meter(level: CGFloat(model.level))
                    if !model.text.isEmpty { preview }
                case .finishing:
                    ProgressView().controlSize(.small)
                    if !model.text.isEmpty { preview }
                case .message(let message):
                    Text(message).lineLimit(2)
                }
            }
            .font(.system(size: 13))
            .foregroundStyle(.white)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .background(Color.black.opacity(0.85), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .environment(\.colorScheme, .dark)
    }

    /// The end of the text matters while speaking.
    private var preview: some View {
        Text(model.text.count > 150 ? "…" + model.text.suffix(150) : model.text)
            .lineLimit(3)
            .frame(maxWidth: 360, alignment: .leading)
            .fixedSize(horizontal: false, vertical: true)
    }
}

private struct Meter: View {
    var level: CGFloat
    private let shape: [CGFloat] = [0.45, 0.75, 1, 0.75, 0.45]

    var body: some View {
        HStack(spacing: 3) {
            ForEach(shape.indices, id: \.self) { i in
                Capsule().frame(width: 3, height: 4 + 18 * level * shape[i])
            }
        }
        .frame(height: 22)
        .animation(.easeOut(duration: 0.12), value: level)
        .accessibilityLabel("Recording")
    }
}
