import AVFoundation
import AppKit
import Combine

/// Ties the parts together: key, microphone, speech engine, panel, pasting. Runs on the main thread.
final class DictationController: ObservableObject {
    enum Phase { case idle, recording, finishing }

    /// One press of the key, from the first moment to the pasted text.
    private struct Take {
        let id: UInt64
        /// The spoken words are an instruction for the selected text.
        let edit: Bool
        let started: TimeInterval
        let app: String?
        var released: TimeInterval?
        var context: Task<FieldContext, Never>?
        /// Set when the user cancelled; the text is then only kept for "Undo".
        var cancelled = false
        var undone = false
        var result: (text: String, language: String, seconds: Double)?
    }

    /// Where the last dictation went, to continue from there in apps that don't say what is before the cursor.
    private struct Landing {
        let text: String
        let app: String?
        let time: TimeInterval
    }

    let models = ModelStore()
    let history: HistoryStore
    var onPhase: (Phase) -> Void = { _ in }

    @Published private(set) var engineReady = false
    @Published private(set) var microphoneAllowed = false
    @Published private(set) var accessibilityAllowed = false
    @Published private(set) var problem: String?
    /// How long the microphone took to start, last time.
    @Published private(set) var microphoneDelay: Double?

    private let settings: SettingsStore
    private let recorder = Recorder()
    private let hotKey = HotKeyMonitor()
    private let sounds = Sounds()
    private let panel = PanelController()
    private var engine: SpeechEngine!
    private var lastID: UInt64 = 0
    private var take: Take?
    private var landing: Landing?
    private var phase = Phase.idle {
        didSet { if phase != oldValue { onPhase(phase) } }
    }
    private var permissionTimer: Timer?
    private var changes: AnyCancellable?

    init(settings: SettingsStore) {
        self.settings = settings
        history = HistoryStore(folder: models.directory.deletingLastPathComponent())
        engine = SpeechEngine { [weak self] in self?.handle($0) }
    }

    /// For snapshots: nothing is started, the state is given.
    init(settings: SettingsStore, history: HistoryStore, ready: Bool) {
        self.settings = settings
        self.history = history
        engineReady = ready
        microphoneAllowed = ready
        accessibilityAllowed = ready
    }

    var isSetUp: Bool { microphoneAllowed && accessibilityAllowed && engineReady }

    var statusLine: String {
        if models.progress != nil { return "Downloading the language model…" }
        if !microphoneAllowed { return "samo may not use the microphone yet" }
        if !accessibilityAllowed { return "samo may not notice the key or paste yet" }
        if !engineReady { return problem ?? "Loading…" }
        return "Hold \(settings.value.key.name) and speak"
    }

    func start() {
        panel.prepare()
        hotKey.onStart = { [weak self] edit in self?.begin(edit: edit) }
        hotKey.onHandsFree = { [weak self] in self?.panel.showHandsFree() }
        hotKey.onFinish = { [weak self] in self?.end() }
        hotKey.onCancel = { [weak self] byUser in self?.cancel(byUser: byUser) }
        // not while the event tap waits for an answer
        hotKey.onPasteLast = { [weak self] in DispatchQueue.main.async { self?.pasteLast() } }
        panel.onStop = { [weak self] in
            self?.hotKey.reset()
            self?.end()
        }
        panel.onCancel = { [weak self] in
            self?.hotKey.reset()
            self?.cancel(byUser: true)
        }
        refreshPermissions()
        // macOS does not say when the user changes these in System Settings
        permissionTimer = .scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in self?.refreshPermissions() }
        permissionTimer?.tolerance = 0.5
        apply(settings.value)
        configure()
        changes = settings.$value.dropFirst().removeDuplicates()
            .debounce(for: .milliseconds(400), scheduler: DispatchQueue.main)
            .scan((settings.value, settings.value)) { ($0.1, $1) }
            .sink { [weak self] old, new in
                self?.apply(new)
                if Self.engineSettings(old) != Self.engineSettings(new) { self?.configure() }
            }
    }

    private func apply(_ s: Settings) {
        hotKey.key = s.key
        panel.place = s.place
        panel.model.keySymbol = s.key.symbol
        history.keep(days: s.historyDays)
    }

    /// Only what the engine uses, so that switching sounds off does not load the models again.
    private static func engineSettings(_ s: Settings) -> Settings {
        var e = Settings()
        (e.languages, e.preview, e.vocabulary) = (s.languages, s.preview, s.vocabulary)
        (e.replacements, e.removeFillers, e.spokenCommands) = (s.replacements, s.removeFillers, s.spokenCommands)
        return e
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

    private func begin(edit: Bool) {
        guard engineReady, microphoneAllowed else {
            hotKey.reset()
            panel.show(message: statusLine)
            return
        }
        if edit, case .unavailable(let reason) = Polisher.availability {
            hotKey.reset()
            panel.show(message: "Editing by voice: \(reason)")
            return
        }
        lastID += 1
        let id = lastID
        var new = Take(
            id: id, edit: edit, started: ProcessInfo.processInfo.systemUptime,
            app: NSWorkspace.shared.frontmostApplication?.localizedName)
        // the selection has to be read before anything else can change it
        if edit { new.context = Task.detached(priority: .userInitiated) { FieldContext.read() } }
        take = new
        phase = .recording
        panel.showRecording(edit: edit)
        if edit || settings.value.polish { DispatchQueue.global().async { Polisher.warmUp() } }

        let engine = engine!
        recorder.start(
            microphone: settings.value.microphone,
            before: { engine.start(id: id) },
            callbacks: .init(
                onLive: { [weak self] in DispatchQueue.main.async { self?.microphoneIsLive(id) } },
                onAudio: { [weak self] samples, levels in
                    engine.push(samples)
                    DispatchQueue.main.async { self?.panel.model.add(levels) }
                },
                onDone: { engine.finish() },
                onFailure: { [weak self] error in
                    engine.cancel()
                    DispatchQueue.main.async { self?.fail(id, error.localizedDescription) }
                }))
    }

    private func microphoneIsLive(_ id: UInt64) {
        guard let take, take.id == id, phase == .recording else { return }
        microphoneDelay = ProcessInfo.processInfo.systemUptime - take.started
        panel.model.isLive = true
        if settings.value.sounds { sounds.playStart() }
    }

    private func end() {
        guard phase == .recording, var ending = take else { return }
        let now = ProcessInfo.processInfo.systemUptime
        ending.released = now
        // read what is around the cursor while the last words are recognized, so it costs no time
        if ending.context == nil { ending.context = Task.detached(priority: .userInitiated) { FieldContext.read() } }
        take = ending
        phase = .finishing
        panel.showFinishing()
        recorder.finish(at: now)
        if settings.value.sounds { sounds.playStop() }
    }

    private func cancel(byUser: Bool) {
        guard phase != .idle, var cancelled = take else { return }
        let engine = engine!
        phase = .idle
        let spoke = ProcessInfo.processInfo.systemUptime - cancelled.started > 1
        guard byUser, spoke, !cancelled.edit else {
            take = nil
            recorder.cancel { engine.cancel() }
            panel.hide()
            return
        }
        // recognize it all the same, so that "Undo" has something to give back
        cancelled.cancelled = true
        if cancelled.released == nil { recorder.cancel { engine.finish() } }
        take = cancelled
        let id = cancelled.id
        panel.show(message: "Cancelled", action: "Undo", seconds: 4) { [weak self] in self?.undoCancel(id) }
    }

    private func undoCancel(_ id: UInt64) {
        guard var back = take, back.id == id, back.cancelled else { return }
        back.undone = true
        back.released = ProcessInfo.processInfo.systemUptime
        back.context = Task.detached(priority: .userInitiated) { FieldContext.read() }
        take = back
        panel.showFinishing()
        if back.result != nil { deliver() }
    }

    private func fail(_ id: UInt64, _ message: String) {
        guard take?.id == id else { return }
        take = nil
        hotKey.reset()
        phase = .idle
        panel.show(message: message)
    }

    private func handle(_ event: EngineEvent) {
        switch event {
        case .ready:
            engineReady = true
            problem = nil
        case .missing(let packs):
            engineReady = false
            models.install(packs) { [weak self] in self?.configure() }
        case .language(let id, let code):
            if id == take?.id { panel.model.language = code }
        case .partial(let id, let text, let unsure):
            if id == take?.id, phase == .recording { panel.model.show(text, unsure: unsure) }
        case .final(let id, let text, let language, let seconds):
            guard take?.id == id else { return }
            take?.result = (text, language, seconds)
            if take?.cancelled == false || take?.undone == true { deliver() }
        case .error(let id, let message):
            if id == 0 {
                engineReady = false
                problem = message
            } else {
                let engine = engine!
                recorder.cancel { engine.cancel() }
                fail(id, message)
            }
        }
    }

    // MARK: Delivery

    private func deliver() {
        guard let done = take, let result = done.result, let context = done.context else { return }
        guard !result.text.isEmpty else {
            fail(done.id, "No speech heard")
            return
        }
        let polish = settings.value.polish
        Task { @MainActor in
            let field = continued(await context.value, app: done.app)
            let text: String
            if done.edit {
                guard !field.selection.isEmpty else {
                    fail(done.id, "Select some text first, then say how to change it")
                    return
                }
                guard let edited = await Polisher.edit(field.selection, instruction: result.text) else {
                    fail(done.id, "The text could not be changed")
                    return
                }
                text = edited
            } else {
                let good = polish ? await Polisher.polish(result.text) : result.text
                text = field.fit(good, language: result.language)
            }
            guard take?.id == done.id else { return } // cancelled, or a new one began meanwhile
            take = nil
            phase = .idle
            put(text, app: done.app)
            let now = ProcessInfo.processInfo.systemUptime
            history.add(.init(
                text: text.trimmingCharacters(in: .whitespacesAndNewlines), language: result.language,
                seconds: result.seconds, wait: now - (done.released ?? now), app: done.app))
        }
    }

    /// `field`, and when the app didn't say what is before the cursor, the last dictation, if the cursor is still behind it.
    private func continued(_ field: FieldContext, app: String?) -> FieldContext {
        guard field.before.isEmpty, let landing, landing.app == app, landing.time > hotKey.lastInput else { return field }
        var field = field
        field.before = String(landing.text.suffix(60))
        return field
    }

    private func put(_ text: String, app: String?) {
        switch Inserter.insert(text) {
        case .inserted:
            landing = Landing(text: text, app: app, time: ProcessInfo.processInfo.systemUptime)
            panel.hide()
        case .copied(let reason):
            panel.show(message: reason)
        }
    }

    private func pasteLast() {
        guard phase == .idle else { return }
        guard let last = history.items.first else {
            panel.show(message: "Nothing dictated yet")
            return
        }
        let app = NSWorkspace.shared.frontmostApplication?.localizedName
        Task { @MainActor in
            let field = continued(await Task.detached(priority: .userInitiated) { FieldContext.read() }.value, app: app)
            guard phase == .idle else { return } // a dictation began meanwhile
            put(field.fit(last.text, language: last.language), app: app)
        }
    }
}
