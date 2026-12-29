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
        let chat: Bool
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
        /// The full stop at the end was left out. It is needed after all when another sentence follows.
        let open: Bool
    }

    /// Where people leave out the last full stop.
    private static let chatApps: Set = [
        "com.apple.MobileSMS", "com.tinyspeck.slackmacgap", "ru.keepcoder.Telegram", "com.tdesktop.Telegram",
        "net.whatsapp.WhatsApp", "com.hnc.Discord", "org.whispersystems.signal-desktop", "com.microsoft.teams2",
        "com.facebook.archon",
    ]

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
    private let watcher = CorrectionWatcher()
    let usage = Usage()
    private var engine: SpeechEngine!
    private var lastID: UInt64 = 0
    private var take: Take?
    private var landing: Landing?
    /// How often each language was heard that is not switched on, since samo was opened.
    private var heard: [String: Int] = [:]
    /// To be offered as soon as the panel is free.
    private var offer: String?
    /// The user took the offer, and the language is not ready yet.
    private var adding: String?
    private var phase = Phase.idle {
        didSet {
            guard phase != oldValue else { return }
            usage.doing(phase == .idle ? 0 : phase == .recording ? 1 : 2)
            onPhase(phase)
        }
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
        if let problem = models.problem { return problem }
        if !engineReady { return problem ?? "Loading…" }
        return "Hold \(settings.value.key.name) and speak"
    }

    /// `alone`: no other copy of samo was running a moment ago.
    func start(alone: Bool) {
        usage.open(models.directory.deletingLastPathComponent().appendingPathComponent("usage.json"), alone: alone)
        panel.prepare()
        hotKey.onStart = { [weak self] edit in self?.begin(edit: edit) }
        hotKey.onHandsFree = { [weak self] in
            self?.usage.count("handsFree")
            self?.panel.showHandsFree()
        }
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
        panel.onMove = { [weak self] in self?.settings.value.spot = $0 }
        watcher.lastInput = { [weak self] in self?.hotKey.lastInput ?? 0 }
        watcher.onCorrections = { [weak self] in self?.learn($0, language: $1) }
        refreshPermissions()
        // macOS does not say when the user changes these in System Settings
        permissionTimer = .scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            self?.refreshPermissions()
            self?.reportUse()
        }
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
        models.onFailure = { [weak self] in self?.usage.count("downloadFailures") }
        usage.watchForFreezes()
    }

    private func apply(_ s: Settings) {
        hotKey.key = s.key
        panel.model.spot = s.spot
        panel.model.keySymbol = s.key.symbol
        history.keep(days: s.historyDays)
        usage.allow(s.shareUse == true)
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

    private func reportUse() {
        if microphoneAllowed { usage.step("microphone") }
        if accessibilityAllowed { usage.step("accessibility") }
        if engineReady { usage.step("language") }
        if settings.value.shareUse == true { usage.send() } // a no reaches `usage` a moment later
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
        watcher.finish()
        lastID += 1
        let id = lastID
        let front = NSWorkspace.shared.frontmostApplication
        var new = Take(
            id: id, edit: edit, started: ProcessInfo.processInfo.systemUptime,
            app: front?.localizedName, chat: Self.chatApps.contains(front?.bundleIdentifier ?? ""))
        // the selection has to be read before anything else can change it
        if edit { new.context = Task.detached(priority: .userInitiated) { FieldContext.read() } }
        take = new
        phase = .recording
        panel.showRecording(edit: edit)
        if edit || settings.value.polish { DispatchQueue.global().async { Polisher.warmUp() } }

        let engine = engine!
        let readsScreen = settings.value.screenNames && !edit
        recorder.start(
            microphone: settings.value.microphone,
            before: {
                engine.start(id: id)
                // while the user begins to speak, so it costs no time
                if readsScreen { Task.detached(priority: .userInitiated) { engine.screen(id: id, text: Screen.read()) } }
            },
            callbacks: .init(
                onLive: { [weak self] in DispatchQueue.main.async { self?.microphoneIsLive(id) } },
                onAudio: { [weak self] samples, levels in
                    engine.push(samples)
                    DispatchQueue.main.async { self?.panel.model.add(levels) }
                },
                onDone: { engine.finish() },
                onFailure: { [weak self] error in
                    engine.cancel()
                    DispatchQueue.main.async {
                        self?.usage.count("microphoneFailures")
                        self?.fail(id, error.localizedDescription)
                    }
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
        if byUser { usage.count("cancelled") }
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
            models.clearProblem()
            if let code = adding, take == nil { // not over an "Undo"
                panel.show(message: "You can speak \(models.name(of: code)) now")
            }
            adding = nil
        case .missing(let packs):
            // with a model loaded from before, dictation goes on as it was
            models.install(packs) { [weak self] in self?.configure() }
        case .language(let id, let code):
            if id == take?.id { panel.model.language = code }
        case .partial(let id, let text, let unsure):
            if id == take?.id, phase == .recording { panel.model.show(text, unsure: unsure) }
        case .final(let id, let text, let language, let seconds):
            guard take?.id == id else { return }
            take?.result = (text, language, seconds)
            if take?.cancelled == false || take?.undone == true { deliver() }
        case .unlisted(let code):
            heard[code, default: 0] += 1
            // once can be a mistake, or somebody else in the room
            if heard[code, default: 0] >= 2, !settings.value.offeredLanguages.contains(code) { offer = code }
            offerLanguage()
        case .error(let id, let message):
            usage.count("recognitionFailures")
            if id == 0 {
                engineReady = false
                adding = nil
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
            usage.count("nothingHeard")
            fail(done.id, "No speech heard")
            return
        }
        let polish = settings.value.polish
        Task { @MainActor in
            let field = continued(await context.value, app: done.app)
            var text: String
            var open = false
            var dot = "" // the one left out before
            if done.edit {
                guard !field.selection.isEmpty else {
                    usage.count("voiceEditFailures")
                    fail(done.id, "Select some text first, then say how to change it")
                    return
                }
                guard let edited = await Polisher.edit(field.selection, instruction: result.text) else {
                    usage.count("voiceEditFailures")
                    fail(done.id, "The text could not be changed")
                    return
                }
                text = edited
            } else {
                let good = polish ? await Polisher.polish(result.text) : result.text
                text = field.fit(good, language: result.language)
                if follows(done.app)?.open == true { dot = "." }
                if done.chat, settings.value.casualChat, text.hasSuffix("."), !text.hasSuffix("..") {
                    text.removeLast()
                    open = true
                }
            }
            guard take?.id == done.id else { return } // cancelled, or a new one began meanwhile
            take = nil
            phase = .idle
            let inserted = put(dot + text, app: done.app, open: open)
            if inserted, !done.edit, settings.value.learnCorrections { watcher.watch(text, language: result.language) }
            let wait = ProcessInfo.processInfo.systemUptime - (done.released ?? ProcessInfo.processInfo.systemUptime)
            history.add(.init(
                text: text.trimmingCharacters(in: .whitespacesAndNewlines), language: result.language,
                seconds: result.seconds, wait: wait, app: done.app))
            usage.count("dictations")
            if done.edit { usage.count("voiceEdits") }
            if wait > 1 { usage.count("slowResults") }
        }
    }

    /// `field`, and when the app didn't say what is before the cursor, the last dictation, if the cursor is still behind it.
    private func continued(_ field: FieldContext, app: String?) -> FieldContext {
        guard let landing = follows(app), field.before.isEmpty || landing.open else { return field }
        var field = field
        field.before = landing.text.suffix(60) + (landing.open ? "." : "")
        return field
    }

    /// The last dictation, if the cursor is still behind it.
    private func follows(_ app: String?) -> Landing? {
        guard let landing, landing.app == app, landing.time > hotKey.lastInput else { return nil }
        return landing
    }

    /// Whether the text went into the app.
    @discardableResult
    private func put(_ text: String, app: String?, open: Bool = false) -> Bool {
        switch Inserter.insert(text) {
        case .inserted:
            landing = Landing(text: text, app: app, time: ProcessInfo.processInfo.systemUptime, open: open)
            panel.hide()
            offerLanguage()
            return true
        case .copied(let reason):
            usage.count("copiedInstead")
            panel.show(message: reason)
            return false
        }
    }

    // MARK: Languages

    /// Once in the panel for each language, after a dictation. On the home page it stays until the user answers.
    private func offerLanguage() {
        guard let code = offer, phase == .idle, !panel.showsMessage else { return }
        offer = nil
        guard !settings.value.languages.contains(code) else { return }
        settings.value.offeredLanguages.append(code)
        settings.value.languageOffer = code
        panel.show(message: "You also speak \(models.name(of: code))", action: "Add", seconds: 8) { [weak self] in
            self?.add(language: code)
        }
    }

    func add(language code: String) {
        settings.value.add(language: code)
        adding = code
        panel.show(message: "Adding \(models.name(of: code))…")
    }

    // MARK: Learning

    private func learn(_ corrections: [Correction], language: String) {
        let old = settings.value
        var new = old
        var learned: [String] = []
        for c in corrections {
            guard let always = Spelling.judge(c, language: language, languages: old.languages) else { continue }
            new.learn(c.to, insteadOf: c.from, always: always)
            learned.append("“\(c.to)”")
        }
        guard new != old else { return }
        settings.value = new
        guard phase == .idle else { return } // the panel is busy with the next dictation
        panel.show(message: "Learned \(learned.joined(separator: ", "))", action: "Undo", seconds: 4) { [weak self] in
            guard let self, settings.value.vocabulary == new.vocabulary, settings.value.replacements == new.replacements else { return }
            settings.value.vocabulary = old.vocabulary
            settings.value.replacements = old.replacements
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
            usage.count("pastedAgain")
            let dot = follows(app)?.open == true ? "." : ""
            put(dot + field.fit(last.text, language: last.language), app: app)
        }
    }
}
