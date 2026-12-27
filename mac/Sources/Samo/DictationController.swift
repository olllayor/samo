import AVFoundation
import AppKit
import Combine

/// Ties the parts together: key, microphone, speech engine, on-screen panel, typing. Runs on the main thread.
final class DictationController: ObservableObject {
    enum Phase { case idle, recording, finishing }

    /// Words are often still being spoken when the key comes up.
    private static let tail: TimeInterval = 0.15

    let models = ModelStore()
    var onPhase: (Phase) -> Void = { _ in }

    @Published private(set) var engineReady = false
    @Published private(set) var microphoneAllowed = false
    @Published private(set) var accessibilityAllowed = false
    @Published private(set) var problem: String?
    /// Kept in memory only, newest first.
    private(set) var recent: [String] = []

    private let settings: SettingsStore
    private let recorder = Recorder()
    private let hotKey = HotKeyMonitor()
    private let panel = PanelController()
    private var engine: SpeechEngine!
    private var current: UInt64 = 0
    private var phase = Phase.idle {
        didSet { if phase != oldValue { onPhase(phase) } }
    }
    private var permissionTimer: Timer?
    private var changes: AnyCancellable?

    init(settings: SettingsStore) {
        self.settings = settings
        engine = SpeechEngine { [weak self] in self?.handle($0) }
    }

    var isSetUp: Bool { microphoneAllowed && accessibilityAllowed && engineReady }

    var statusLine: String {
        if models.progress != nil { return "Downloading the language model…" }
        if !accessibilityAllowed || !microphoneAllowed { return "Permissions needed, see Settings" }
        if !engineReady { return problem ?? "Loading…" }
        return "Hold \(settings.value.key.name) and speak"
    }

    func start() {
        recorder.onAudio = { [weak self, engine] samples, level in
            engine?.push(samples)
            DispatchQueue.main.async { self?.panel.model.level = level }
        }
        hotKey.onAction = { [weak self] action in
            // the event tap has to return quickly, and starting the microphone takes a while
            DispatchQueue.main.async { self?.perform(action) }
        }
        refreshPermissions()
        // macOS does not say when the user changes these in System Settings
        permissionTimer = .scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in self?.refreshPermissions() }
        hotKey.key = settings.value.key
        configure()
        changes = settings.$value.dropFirst().removeDuplicates()
            .debounce(for: .milliseconds(600), scheduler: DispatchQueue.main)
            .sink { [weak self] value in
                self?.hotKey.key = value.key
                self?.configure()
            }
    }

    // MARK: Permissions

    func askForMicrophone() {
        if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
            AVCaptureDevice.requestAccess(for: .audio) { [weak self] _ in
                DispatchQueue.main.async { self?.refreshPermissions() }
            }
        } else {
            openPrivacySettings("Privacy_Microphone")
        }
    }

    func askForAccessibility() {
        let prompt = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
        if !AXIsProcessTrustedWithOptions([prompt: true] as CFDictionary) {
            openPrivacySettings("Privacy_Accessibility")
        }
    }

    private func openPrivacySettings(_ pane: String) {
        guard let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(pane)") else { return }
        NSWorkspace.shared.open(url)
    }

    private func refreshPermissions() {
        let microphone = AVCaptureDevice.authorizationStatus(for: .audio) == .authorized
        let accessibility = AXIsProcessTrusted()
        if microphone != microphoneAllowed { microphoneAllowed = microphone }
        if accessibility != accessibilityAllowed { accessibilityAllowed = accessibility }
        if accessibility && !hotKey.isRunning { hotKey.start() }
    }

    // MARK: Dictation

    func configure() {
        engine.configure(settings.value, modelsDir: models.directory)
    }

    private func perform(_ action: HotKeyLogic.Action) {
        switch action {
        case .start: begin()
        case .finish: end()
        case .cancel: cancel()
        }
    }

    private func begin() {
        guard phase != .recording else { return }
        guard engineReady, microphoneAllowed else {
            hotKey.reset()
            panel.show(message: statusLine)
            return
        }
        current += 1
        engine.start(id: current)
        do {
            try recorder.start()
        } catch {
            engine.cancel()
            hotKey.reset()
            phase = .idle
            panel.show(message: error.localizedDescription)
            return
        }
        phase = .recording
        let id = current
        // not for a quick accidental tap
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { [weak self] in
            guard let self, self.phase == .recording, self.current == id else { return }
            self.panel.showRecording()
        }
    }

    private func end() {
        guard phase == .recording else { return }
        phase = .finishing
        panel.showFinishing()
        let id = current
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.tail) { [weak self] in
            guard let self, self.current == id, self.phase == .finishing else { return }
            self.recorder.stop()
            self.engine.finish()
        }
    }

    private func cancel() {
        guard phase != .idle else { return }
        recorder.stop()
        engine.cancel()
        current += 1 // events still on their way are for an old id
        phase = .idle
        panel.hide()
    }

    private func handle(_ event: EngineEvent) {
        switch event {
        case .ready:
            engineReady = true
            problem = nil
        case .missing(let packs):
            engineReady = false
            models.install(packs) { [weak self] in self?.configure() }
        case .partial(let id, let text):
            if id == current, phase == .recording { panel.model.text = text }
        case .final(let id, let text):
            guard id == current, phase == .finishing else { return }
            phase = .idle
            deliver(text)
        case .error(let id, let message):
            if id == 0 {
                engineReady = false
                problem = message
            } else if id == current {
                recorder.stop()
                hotKey.reset()
                phase = .idle
                panel.show(message: message)
            }
        }
    }

    private func deliver(_ text: String) {
        guard !text.isEmpty else {
            panel.show(message: "No speech heard")
            return
        }
        recent.insert(text, at: 0)
        recent = Array(recent.prefix(10))
        switch Inserter.insert(text) {
        case .inserted: panel.hide()
        case .copied(let reason): panel.show(message: reason)
        }
    }
}
