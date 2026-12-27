import AppKit
import SwiftUI

final class PanelModel: ObservableObject {
    enum Mode: Equatable {
        case recording, handsFree, finishing
        case message(String, action: String?)
    }

    @Published var mode = Mode.recording
    /// The microphone delivers. Until then the meter is dim, so nobody speaks into a microphone that is still off.
    @Published var isLive = false
    @Published var isEdit = false
    /// Words that are settled, and the last ones, which may still change.
    @Published private(set) var sure = ""
    @Published private(set) var unsure = ""
    @Published var language = ""
    @Published var started = Date()
    var keySymbol = "⌥"
    @Published var spot = PanelSpot()
    /// Of what is drawn, which is smaller than the window.
    var drawnSize = CGSize.zero

    /// When each level is to be drawn. Audio comes in pieces of 100 ms, so they are spread over that time. Not published:
    /// the meter reads them for every frame it draws.
    private(set) var levels: [(time: TimeInterval, value: Float)] = []

    func reset(edit: Bool) {
        (isLive, isEdit, sure, unsure, language) = (false, edit, "", "", "")
        levels = []
        started = Date()
    }

    func add(_ new: [Float], at now: TimeInterval = Date().timeIntervalSinceReferenceDate) {
        let from = max(now, (levels.last?.time ?? 0) + 0.02)
        for (i, value) in new.enumerated() { levels.append((from + Double(i) * 0.02, value)) }
        if levels.count > 400 { levels.removeFirst(levels.count - 200) }
    }

    func show(_ text: String, unsure count: Int) {
        let scalars = text.unicodeScalars
        let cut = scalars.index(scalars.endIndex, offsetBy: -min(count, scalars.count))
        sure = String(scalars[..<cut])
        unsure = String(scalars[cut...])
    }

    /// Loudest moment in the 40 ms before `time`.
    func level(at time: TimeInterval) -> CGFloat {
        var loudest: Float = 0
        for l in levels.reversed() where l.time <= time {
            if l.time < time - 0.04 { break }
            loudest = max(loudest, l.value)
        }
        return CGFloat(loudest)
    }
}

/// The panel that shows that samo listens and what it hears. It is only there during a dictation, and it never takes
/// the focus from the app the user dictates into. It can be dragged to any edge of the screen.
final class PanelController {
    let model = PanelModel()
    var onMove: (PanelSpot) -> Void = { _ in }
    var onStop: () -> Void = {}
    var onCancel: () -> Void = {}

    private var window: NSPanel?
    private var action: () -> Void = {}
    private var hiding: DispatchWorkItem?
    /// From the corner of the window to the mouse, during a drag.
    private var grip: CGSize?

    static let size = NSSize(width: 520, height: 180)

    var showsMessage: Bool {
        if case .message = model.mode { window?.isVisible == true } else { false }
    }

    /// The first panel takes some 30 ms longer to make than later ones, so that is done before the key is pressed.
    func prepare() {
        if window == nil { window = makeWindow() }
    }

    func showRecording(edit: Bool) {
        model.reset(edit: edit)
        show(.recording, move: true) // a message may still be up on another screen
    }

    func showHandsFree() { show(.handsFree) }
    func showFinishing() { show(.finishing) }

    func show(message: String, action title: String? = nil, seconds: Double = 2.5, action: @escaping () -> Void = {}) {
        self.action = action
        show(.message(message, action: title))
        let work = DispatchWorkItem { [weak self] in self?.hide() }
        hiding = work
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: work)
    }

    func hide() {
        hiding?.cancel()
        guard let window, window.isVisible else { return }
        drop() // the key can be let go before the mouse
        window.ignoresMouseEvents = true
        let work = DispatchWorkItem { window.orderOut(nil) }
        hiding = work
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.12
            window.animator().alphaValue = 0
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.13, execute: work)
    }

    private func show(_ mode: PanelModel.Mode, move moves: Bool = false) {
        hiding?.cancel()
        model.mode = mode
        var window = window ?? makeWindow()
        if moves || !window.isVisible || window.ignoresMouseEvents { // it ignores them while it fades out
            drop()
            // A new one each time: when any full screen app closes, macOS takes the panel out of the spaces of all the
            // others, and showing it again does not bring it back there. Setting collectionBehavior again doesn't either.
            window.close()
            window = makeWindow()
            move(window)
        }
        self.window = window
        // set without animation: when it shows up counts, and a fade would only delay it
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0
            window.animator().alphaValue = 1
        }
        window.orderFrontRegardless()
    }

    /// Where the panel may be, on the screen with the mouse.
    private func area() -> NSRect? {
        let mouse = NSEvent.mouseLocation
        let screen = NSScreen.screens.first { NSMouseInRect(mouse, $0.frame, false) } ?? NSScreen.main
        guard let area = screen?.visibleFrame.insetBy(dx: 0, dy: 8) else { return nil }
        return area
    }

    private func move(_ window: NSPanel) {
        guard let area = area() else { return }
        window.setFrameOrigin(NSPoint(
            x: area.minX + (area.width - Self.size.width) * model.spot.x,
            y: area.minY + (area.height - Self.size.height) * model.spot.y))
    }

    /// `start`: where in the window the mouse went down, from the top left. The first event comes when it has moved already.
    private func drag(from start: CGPoint) {
        guard let window, !window.ignoresMouseEvents else { return }
        let mouse = NSEvent.mouseLocation
        let grip = grip ?? CGSize(width: start.x, height: window.frame.height - start.y)
        self.grip = grip
        window.setFrameOrigin(NSPoint(x: mouse.x - grip.width, y: mouse.y - grip.height))
    }

    /// Ends a drag: the panel goes to the nearest edge and stays there from now on.
    private func drop() {
        guard grip != nil, let window, let area = area() else { return }
        grip = nil
        let (frame, drawn) = (window.frame, model.drawnSize)
        let panel = CGRect(
            origin: CGPoint(
                x: frame.minX + (frame.width - drawn.width) * model.spot.x,
                y: frame.minY + (frame.height - drawn.height) * model.spot.y),
            size: drawn)
        model.spot = PanelSpot(nearest: panel, in: area)
        move(window)
        onMove(model.spot)
    }

    private func makeWindow() -> NSPanel {
        let panel = NSPanel(
            contentRect: NSRect(origin: .zero, size: Self.size),
            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.level = .statusBar
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        panel.isReleasedWhenClosed = false
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false // the view draws its own, which follows its shape
        panel.hidesOnDeactivate = false
        // ignoresMouseEvents is not set before the panel hides: as long as nobody did, clicks beside what is drawn go
        // to the app below
        panel.contentView = ClickThroughHost(rootView: PanelView(
            model: model,
            stop: { [weak self] in self?.onStop() }, cancel: { [weak self] in self?.onCancel() },
            act: { [weak self] in self?.action() },
            // a drag can outlive its window
            drag: { [weak self, weak panel] in if let self, panel === self.window { self.drag(from: $0) } },
            drop: { [weak self, weak panel] in if let self, panel === self.window { self.drop() } }))
        return panel
    }
}

/// Buttons react to the first click although the panel is never the active window.
private final class ClickThroughHost<Content: View>: NSHostingView<Content> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

struct PanelView: View {
    @ObservedObject var model: PanelModel
    var stop: () -> Void = {}
    var cancel: () -> Void = {}
    var act: () -> Void = {}
    var drag: (CGPoint) -> Void = { _ in }
    var drop: () -> Void = {}

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let (size, spot) = (PanelController.size, model.spot)
        capsule
            // only where it starts counts: the window moves along, so the mouse stays at the same place in it
            .gesture(DragGesture(minimumDistance: 3, coordinateSpace: .global)
                .onChanged { drag($0.startLocation) }
                .onEnded { _ in drop() })
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .onGeometryChange(for: CGSize.self) { $0.size } action: { model.drawnSize = $0 }
            // it grows away from the edge it is at
            .alignmentGuide(.leading) { ($0.width - size.width) * spot.x }
            .alignmentGuide(.top) { ($0.height - size.height) * (1 - spot.y) }
            .frame(width: size.width, height: size.height, alignment: .topLeading)
            .environment(\.colorScheme, .dark)
    }

    private var hasText: Bool {
        if case .message = model.mode { return false }
        return !model.sure.isEmpty || !model.unsure.isEmpty
    }

    private var textWidth: CGFloat { model.spot.isAtSide ? 270 : 460 }

    private var capsule: some View {
        VStack(alignment: .leading, spacing: 8) {
            if hasText { transcript }
            controls.frame(width: hasText ? textWidth : nil)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .foregroundStyle(.white)
        .background {
            RoundedRectangle(cornerRadius: 20, style: .continuous)
                .fill(Color(white: 0.09).opacity(0.94))
                .overlay {
                    RoundedRectangle(cornerRadius: 20, style: .continuous).strokeBorder(.white.opacity(0.12), lineWidth: 1)
                }
                .shadow(color: .black.opacity(0.3), radius: 10, y: 3)
        }
        .animation(reduceMotion ? nil : .smooth(duration: 0.18), value: hasText)
        .animation(reduceMotion ? nil : .smooth(duration: 0.18), value: model.mode)
    }

    /// The last lines of what was heard. Words that may still change are dimmer.
    private var transcript: some View {
        let limit = 170
        let room = max(limit - model.unsure.count, 0)
        let cut = model.sure.count > room
        // from the start of a word
        let sure = cut ? "…" + model.sure.suffix(room).drop { !$0.isWhitespace }.drop(while: \.isWhitespace) : model.sure
        return (Text(sure) + Text(model.unsure).foregroundColor(.white.opacity(0.55)))
            .font(.system(size: 14))
            .lineSpacing(2)
            .lineLimit(model.spot.isAtSide ? 5 : 3)
            .truncationMode(.head)
            .fixedSize(horizontal: false, vertical: true)
            .frame(width: textWidth, alignment: .leading)
            .accessibilityLabel("Heard so far")
            .accessibilityValue(model.sure + model.unsure)
    }

    @ViewBuilder private var controls: some View {
        switch model.mode {
        case .recording:
            HStack(spacing: 10) {
                meter
                if model.isEdit { label("Say how to change it") }
                if hasText { Spacer(minLength: 0) }
                languageTag
            }
        case .handsFree:
            HStack(spacing: 10) {
                button("xmark", "Cancel", filled: false, cancel)
                meter
                TimelineView(.periodic(from: model.started, by: 1)) { time in
                    let seconds = max(Int(time.date.timeIntervalSince(model.started)), 0)
                    Text(String(format: "%d:%02d", seconds / 60, seconds % 60))
                        .font(.system(size: 12, weight: .medium).monospacedDigit())
                        .foregroundStyle(.white.opacity(0.7))
                }
                languageTag
                if hasText { Spacer(minLength: 0) }
                button("checkmark", "Finish", filled: true, stop)
            }
        case .finishing:
            HStack(spacing: 10) {
                meter.opacity(0.45)
                if model.isEdit { label("Changing the text…") }
                if hasText { Spacer(minLength: 0) }
            }
        case .message(let text, let action):
            HStack(spacing: 12) {
                Text(text).font(.system(size: 13)).lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
                if let action {
                    Button(action, action: act)
                        .buttonStyle(.plain)
                        .font(.system(size: 13, weight: .semibold))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(.white.opacity(0.18), in: Capsule())
                }
            }
        }
    }

    private var meter: some View {
        Meter(model: model, isRunning: model.mode != .finishing, scrolls: !reduceMotion)
            .frame(width: 76, height: 22)
            .opacity(model.isLive ? 1 : 0.35)
            .accessibilityLabel(model.isLive ? "Listening" : "Starting the microphone")
    }

    private func label(_ text: String) -> some View {
        Text(text).font(.system(size: 12)).foregroundStyle(.white.opacity(0.7))
    }

    @ViewBuilder private var languageTag: some View {
        if !model.language.isEmpty {
            Text(model.language.prefix(2).uppercased())
                .font(.system(size: 10, weight: .semibold))
                .foregroundStyle(.white.opacity(0.7))
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(.white.opacity(0.12), in: Capsule())
        }
    }

    private func button(_ symbol: String, _ name: String, filled: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 11, weight: .bold))
                .foregroundStyle(filled ? .black : .white)
                .frame(width: 24, height: 24)
                .background(filled ? AnyShapeStyle(.white) : AnyShapeStyle(.white.opacity(0.16)), in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name)
        .help(name)
    }
}

/// The voice as bars that move from right to left. Drawn in one go for each frame, which is far cheaper than a view for
/// every bar.
private struct Meter: View {
    let model: PanelModel
    var isRunning: Bool
    var scrolls: Bool

    private static let step = 0.05 // seconds of sound for each bar

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 60, paused: !isRunning)) { timeline in
            Canvas { context, size in
                let now = timeline.date.timeIntervalSinceReferenceDate
                let (width, gap) = (3.0, 2.5)
                let count = Int(size.width / (width + gap))
                // each bar stays with its piece of sound and slides on
                let slot = (now / Self.step).rounded(.down)
                let slide = scrolls ? (now / Self.step - slot) * (width + gap) : 0
                for i in 0...count {
                    let level = scrolls
                        ? model.level(at: (slot - Double(i)) * Self.step)
                        : model.level(at: now) * (1 - abs(CGFloat(i) / CGFloat(count) * 2 - 1) * 0.7)
                    let height = 3 + (size.height - 3) * level
                    let x = size.width - Double(i) * (width + gap) - slide
                    let bar = CGRect(x: x, y: (size.height - height) / 2, width: width, height: height)
                    context.fill(Path(roundedRect: bar, cornerRadius: width / 2), with: .color(.white))
                }
            }
        }
        .mask {
            LinearGradient(
                stops: [.init(color: .clear, location: 0), .init(color: .white, location: 0.25), .init(color: .white, location: 1)],
                startPoint: .leading, endPoint: .trailing)
        }
    }
}
