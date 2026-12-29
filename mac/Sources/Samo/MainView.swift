import ServiceManagement
import SwiftUI

/// The window: setup until everything works, then home, words and settings.
struct MainView: View {
    enum Page: String, CaseIterable, Identifiable {
        case home = "Home", words = "Words", settings = "Settings"
        var id: String { rawValue }
        var symbol: String {
            switch self {
            case .home: "waveform"
            case .words: "character.book.closed"
            case .settings: "gearshape"
            }
        }
    }

    @ObservedObject var settings: SettingsStore
    @ObservedObject var controller: DictationController
    @ObservedObject var models: ModelStore
    @ObservedObject var history: HistoryStore
    @State var page: Page? = .home

    var body: some View {
        if settings.value.setupDone {
            NavigationSplitView {
                List(Page.allCases, selection: $page) { Label($0.rawValue, systemImage: $0.symbol).tag($0) }
                    .navigationSplitViewColumnWidth(170)
            } detail: {
                switch page ?? .home {
                case .home: HomeView(settings: settings, controller: controller, models: models, history: history)
                case .words: WordsView(settings: settings)
                case .settings: SettingsView(settings: settings, controller: controller, models: models, history: history)
                }
            }
            .frame(minWidth: 720, minHeight: 520)
        } else {
            SetupView(settings: settings, controller: controller, models: models)
                .frame(minWidth: 720, minHeight: 520)
        }
    }
}

struct KeyCap: View {
    var text: String

    var body: some View {
        Text(text)
            .font(.system(.body, design: .rounded).weight(.medium))
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .background(.quaternary.opacity(0.6), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
            .overlay { RoundedRectangle(cornerRadius: 6, style: .continuous).strokeBorder(.quaternary) }
    }
}

/// The text below a form section. Forms align it to the right on their own.
struct Footnote: View {
    var text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.callout)
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, 10) // in line with the header
    }
}

/// The box around a group, with an edge that also shows in dark mode.
private struct Card: ViewModifier {
    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: 12, style: .continuous)
        content
            .background(.quaternary.opacity(0.35), in: shape)
            .overlay { shape.strokeBorder(.quaternary) }
    }
}

/// Until the user closes it. samo shares nothing before this was on the screen.
private struct SharingNotice: View {
    @ObservedObject var settings: SettingsStore

    var body: some View {
        if Usage.url != nil, !settings.value.knowsSharing, settings.value.shareUse != false {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("samo shares how it is used").font(.headline)
                    Text("This shows us where people get stuck, and when samo fails or freezes. It never has what you say or write.")
                        .font(.callout).foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                    Link("What is shared", destination: URL(string: "https://github.com/olllayor/samo/blob/main/docs/privacy.md#usage-statistics")!)
                        .font(.callout)
                }
                Spacer()
                Button("Turn off") { settings.value.shareUse = false }
                Button("OK") { settings.value.knowsSharing = true }
            }
            .onAppear { if settings.value.shareUse == nil { settings.value.shareUse = true } }
        }
    }
}

// MARK: Setup

/// All of the setup on one page. The last step is a real dictation, so when it is done, samo is known to work.
struct SetupView: View {
    @ObservedObject var settings: SettingsStore
    @ObservedObject var controller: DictationController
    @ObservedObject var models: ModelStore
    @State private var practice = ""
    @FocusState private var practicing: Bool

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                HStack(spacing: 14) {
                    Image(nsImage: NSApp.applicationIconImage)
                        .resizable()
                        .frame(width: 72, height: 72)
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 6) {
                        Text("Set up samo").font(.largeTitle.bold())
                        Text("Everything runs on this Mac. There is no account, and your voice is never saved or sent.")
                            .foregroundStyle(.secondary)
                    }
                }
                SharingNotice(settings: settings)
                VStack(spacing: 0) {
                    step("Microphone", "To hear you while you hold the key", done: controller.microphoneAllowed) {
                        Button("Allow…", action: controller.askForMicrophone)
                    }
                    Divider()
                    step("Accessibility", "To notice the key in other apps and paste the text", done: controller.accessibilityAllowed) {
                        Button("Allow…", action: controller.askForAccessibility)
                    }
                    Divider()
                    step("Language", models.problem ?? controller.problem ?? "Downloaded once, then samo works offline",
                         done: controller.engineReady && models.progress == nil && models.problem == nil) {
                        if let progress = models.progress {
                            ProgressView(value: progress).frame(width: 110)
                        } else if models.problem != nil || controller.problem != nil {
                            Button("Try again", action: controller.configure)
                        } else {
                            ProgressView().controlSize(.small)
                        }
                    }
                    LanguagePicker(settings: settings, models: models)
                        .padding(.leading, 34)
                        .padding(.bottom, 12)
                }
                .padding(.horizontal, 14)
                .modifier(Card())

                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 6) {
                        Text("Now try it. Hold")
                        KeyCap(text: settings.value.key == .fn ? "fn" : settings.value.key.name + " " + settings.value.key.symbol)
                        Text("and say a sentence, then let go.")
                    }
                    .font(.title3)
                    TextEditor(text: $practice)
                        .font(.title3)
                        .focused($practicing)
                        .scrollContentBackground(.hidden)
                        .scrollIndicators(.never)
                        .padding(8)
                        .frame(height: 84)
                        .modifier(Card())
                        .accessibilityLabel("Practice field")
                }
                .disabled(!controller.isSetUp)
                .opacity(controller.isSetUp ? 1 : 0.45)

                HStack {
                    Spacer()
                    Button(practice.isEmpty ? "Skip the test" : "Start using samo") { settings.value.setupDone = true }
                        .keyboardShortcut(practice.isEmpty ? nil : .defaultAction)
                        .controlSize(.large)
                        .disabled(!controller.isSetUp)
                }
            }
            .padding(32)
            .frame(maxWidth: 640)
            .frame(maxWidth: .infinity)
        }
        .onChange(of: controller.isSetUp, initial: true) { _, ready in if ready { practicing = true } }
    }

    private func step(_ title: String, _ reason: String, done: Bool, @ViewBuilder action: () -> some View) -> some View {
        HStack(spacing: 12) {
            Image(systemName: done ? "checkmark.circle.fill" : "circle")
                .font(.title2)
                .foregroundStyle(done ? AnyShapeStyle(.green) : AnyShapeStyle(.tertiary))
                .accessibilityLabel(done ? "Done" : "To do")
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.headline)
                Text(reason).font(.callout).foregroundStyle(.secondary)
            }
            Spacer()
            if !done { action() }
        }
        .padding(.vertical, 12)
    }
}

struct LanguagePicker: View {
    @ObservedObject var settings: SettingsStore
    @ObservedObject var models: ModelStore

    var body: some View {
        HStack(spacing: 6) {
            ForEach(settings.value.languages, id: \.self) { code in
                HStack(spacing: 4) {
                    Text(models.name(of: code))
                    if settings.value.languages.count > 1 {
                        Button { settings.value.languages.removeAll { $0 == code } } label: {
                            Image(systemName: "xmark").font(.system(size: 9, weight: .bold))
                        }
                        .buttonStyle(.plain)
                        .foregroundStyle(.secondary)
                        .accessibilityLabel("Remove \(models.name(of: code))")
                    }
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
                .background(.quaternary.opacity(0.6), in: Capsule())
            }
            Menu("Add") {
                ForEach(models.languages.filter { !settings.value.languages.contains($0.code) }, id: \.self) { language in
                    Button(language.name) { settings.value.add(language: language.code) }
                }
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
            Spacer(minLength: 0)
        }
    }
}

// MARK: Home

struct HomeView: View {
    @ObservedObject var settings: SettingsStore
    @ObservedObject var controller: DictationController
    @ObservedObject var models: ModelStore
    @ObservedObject var history: HistoryStore
    @State private var search = ""

    /// "Today", "Yesterday", then the date.
    private static let dayName: DateFormatter = {
        let f = DateFormatter()
        f.dateStyle = .long
        f.doesRelativeDateFormatting = true
        return f
    }()

    private var days: [(day: Date, items: [Dictation])] {
        let found = search.isEmpty ? history.items : history.items.filter { $0.text.localizedCaseInsensitiveContains(search) }
        let byDay = Dictionary(grouping: found) { Calendar.current.startOfDay(for: $0.date) }
        return byDay.sorted { $0.key > $1.key }.map { ($0.key, $0.value) }
    }

    var body: some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 18) {
                    if controller.isSetUp, models.progress == nil, models.problem == nil { howTo } else { trouble }
                    if let code = settings.value.languageOffer { offer(code) }
                    SharingNotice(settings: settings)
                    if !history.items.isEmpty { numbers }
                }
                .padding(.vertical, 8)
                .listRowSeparator(.hidden)
            }
            ForEach(days, id: \.day) { day in
                Section(Self.dayName.string(from: day.day)) {
                    ForEach(day.items) { HistoryRow(item: $0, history: history) }
                }
            }
            if history.items.isEmpty {
                Text("What you dictate shows up here, so nothing is lost when a paste goes wrong.")
                    .foregroundStyle(.secondary)
                    .listRowSeparator(.hidden)
            } else if days.isEmpty {
                Text("Nothing found for “\(search)”").foregroundStyle(.secondary).listRowSeparator(.hidden)
            }
        }
        .listStyle(.inset)
        .searchable(text: $search, prompt: "Search dictations")
        .navigationTitle("Home")
    }

    private var howTo: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text("Hold")
                KeyCap(text: settings.value.key == .fn ? "fn" : settings.value.key.name + " " + settings.value.key.symbol)
                Text("and speak")
            }
            .font(.title2.weight(.semibold))
            Text("Tap it twice to keep listening without holding. Esc cancels. ⌃⌘V pastes the last one again.")
                .foregroundStyle(.secondary)
        }
    }

    private func offer(_ code: String) -> some View {
        HStack {
            Label("You also speak \(models.name(of: code)). Add it?", systemImage: "globe").font(.title3)
            Spacer()
            Button("No thanks") { settings.value.languageOffer = nil }
            Button("Add") { controller.add(language: code) }.buttonStyle(.borderedProminent)
        }
    }

    private var trouble: some View {
        HStack {
            Label(controller.statusLine, systemImage: "exclamationmark.triangle.fill").font(.title3)
            Spacer()
            if models.progress != nil {
                ProgressView(value: models.progress).frame(width: 110)
            } else if !controller.microphoneAllowed {
                Button("Allow…", action: controller.askForMicrophone)
            } else if !controller.accessibilityAllowed {
                Button("Allow…", action: controller.askForAccessibility)
            } else if models.problem != nil || controller.problem != nil {
                Button("Try again", action: controller.configure)
            }
        }
    }

    private var numbers: some View {
        HStack(spacing: 32) {
            number(history.words.formatted(), "words")
            if let speed = history.wordsPerMinute { number("\(speed)", "words a minute") }
            if let wait = history.typicalWait {
                number(wait.formatted(.number.precision(.fractionLength(2))) + " s", "from letting go to text")
            }
        }
    }

    private func number(_ value: String, _ name: String) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(value).font(.title.weight(.semibold).monospacedDigit())
            Text(name).font(.callout).foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}

private struct HistoryRow: View {
    var item: Dictation
    var history: HistoryStore
    @State private var hovering = false
    @State private var copied = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(item.date.formatted(date: .omitted, time: .shortened))
                .font(.callout.monospacedDigit())
                .foregroundStyle(.secondary)
                .frame(width: 64, alignment: .leading)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.text).textSelection(.enabled)
                if let app = item.app { Text(app).font(.caption).foregroundStyle(.secondary) }
            }
            Spacer(minLength: 0)
            HStack(spacing: 10) {
                Button(action: copy) { Image(systemName: copied ? "checkmark" : "doc.on.doc") }
                    .help("Copy")
                    .accessibilityLabel("Copy")
                Button { history.remove(item) } label: { Image(systemName: "trash") }
                    .help("Delete")
                    .accessibilityLabel("Delete")
            }
            .buttonStyle(.borderless)
            .opacity(hovering || copied ? 1 : 0)
        }
        .padding(.vertical, 5)
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
        .contextMenu {
            Button("Copy", action: copy)
            Button("Delete") { history.remove(item) }
        }
    }

    private func copy() {
        Inserter.copy(item.text)
        copied = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) { copied = false }
    }
}

// MARK: Words

struct WordsView: View {
    @ObservedObject var settings: SettingsStore
    @State private var word = ""

    var body: some View {
        Form {
            Section {
                HStack {
                    TextField("Add a name or term", text: $word, prompt: Text("Add a name or term")).labelsHidden().onSubmit(add)
                    Button("Add", action: add).disabled(word.trimmingCharacters(in: .whitespaces).isEmpty)
                }
                ForEach(settings.value.vocabulary, id: \.self) { item in
                    HStack {
                        Text(item)
                        Spacer()
                        remove("Remove \(item)") { settings.value.vocabulary.removeAll { $0 == item } }
                    }
                }
            } header: {
                Text("Names and terms")
            } footer: {
                Footnote("samo listens for these. Add people, products and places it gets wrong, or correct them right after dictating and samo adds them itself.")
            }
            Section {
                ForEach($settings.value.replacements) { $r in
                    HStack(alignment: .firstTextBaseline) {
                        TextField("You say", text: $r.from, prompt: Text("my address"))
                        Image(systemName: "arrow.right").foregroundStyle(.secondary)
                        TextField("samo writes", text: $r.to, prompt: Text("12 Long Street, Tashkent"), axis: .vertical)
                            .lineLimit(1...6)
                        remove("Remove replacement") { settings.value.replacements.removeAll { $0.id == r.id } }
                    }
                    .labelsHidden()
                }
                Button("Add a replacement") { settings.value.replacements.append(Replacement()) }
            } header: {
                Text("Replacements")
            } footer: {
                Footnote("Say a few words, get a whole text. Also good for a word that samo keeps spelling the wrong way.")
            }
        }
        .formStyle(.grouped)
        .navigationTitle("Words")
    }

    private func add() {
        let new = word.trimmingCharacters(in: .whitespaces)
        if !new.isEmpty, !settings.value.vocabulary.contains(new) { settings.value.vocabulary.insert(new, at: 0) }
        word = ""
    }

    private func remove(_ name: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: "minus.circle") }
            .buttonStyle(.borderless)
            .help(name)
            .accessibilityLabel(name)
    }
}
