import Foundation

struct Replacement: Codable, Equatable, Identifiable {
    var id = UUID()
    var from = ""
    var to = ""
}

enum PanelPlace: String, Codable, CaseIterable, Identifiable {
    case bottom, top, left, right
    var id: String { rawValue }
}

/// Where the panel sits: at an edge of the screen, and how far along it, from 0 (left or bottom) to 1.
struct PanelSpot: Equatable {
    var place = PanelPlace.bottom
    var along = 0.5

    var isAtSide: Bool { place == .left || place == .right }
    /// As parts of the room that is free around the panel, from the bottom left. Works on a screen of any size.
    var x: Double { isAtSide ? (place == .left ? 0 : 1) : along }
    var y: Double { isAtSide ? along : (place == .bottom ? 0 : 1) }

    init(place: PanelPlace = .bottom, along: Double = 0.5) {
        (self.place, self.along) = (place, along)
    }

    /// At the edge of `area` that is nearest to `panel`.
    init(nearest panel: CGRect, in area: CGRect) {
        let gaps: [(PanelPlace, CGFloat)] = [
            (.bottom, panel.minY - area.minY), (.top, area.maxY - panel.maxY),
            (.left, panel.minX - area.minX), (.right, area.maxX - panel.maxX),
        ]
        place = gaps.min { $0.1 < $1.1 }!.0
        let (from, room) = place == .left || place == .right
            ? (panel.minY - area.minY, area.height - panel.height)
            : (panel.minX - area.minX, area.width - panel.width)
        along = min(max(from / max(room, 1), 0), 1)
    }
}

struct Settings: Codable, Equatable {
    var languages = ["en"]
    /// A language the user speaks that is not switched on. Shown on the home page until they answer.
    var languageOffer: String?
    /// Every language that was ever offered, so that none is offered twice.
    var offeredLanguages: [String] = []
    var key = HotKey.rightOption
    /// Unique id of the input device. Nil: choose automatically.
    var microphone: String?
    var preview = true
    var sounds = true
    var place = PanelPlace.bottom
    /// See `PanelSpot`.
    var along = 0.5
    var removeFillers = true
    var spokenCommands = true
    /// Let the language model that comes with macOS repair grammar and false starts.
    var polish = false
    /// Listen for the names that are in the window in front.
    var screenNames = true
    /// Remember names the user corrects in a dictation.
    var learnCorrections = true
    /// Leave out the last full stop in chat apps.
    var casualChat = true
    var vocabulary: [String] = []
    var replacements: [Replacement] = []
    /// Days to keep the text of dictations. 0: not at all.
    var historyDays = 30
    var setupDone = false
    /// Share how samo is used, see `Usage`. Nil: the user was not told about it yet, so nothing is shared.
    var shareUse: Bool?
    /// The user has seen the notice about it and closed it.
    var knowsSharing = false

    init() {}

    /// A setting that is missing or unreadable gets its default, so an update never loses the others.
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let old = try decoder.container(keyedBy: OldKeys.self)
        let d = Settings()
        func read<T: Decodable>(_ key: CodingKeys, _ fallback: T) -> T {
            (try? c.decodeIfPresent(T.self, forKey: key)) ?? fallback
        }
        languages = read(.languages, d.languages)
        if languages.isEmpty { languages = d.languages }
        languageOffer = read(.languageOffer, "")
        if languageOffer == "" { languageOffer = nil }
        offeredLanguages = read(.offeredLanguages, d.offeredLanguages)
        key = read(.key, d.key)
        microphone = read(.microphone, "")
        if microphone == "" { microphone = nil }
        preview = read(.preview, d.preview)
        sounds = read(.sounds, d.sounds)
        place = read(.place, d.place)
        along = read(.along, d.along)
        removeFillers = read(.removeFillers, d.removeFillers)
        spokenCommands = read(.spokenCommands, (try? old.decode(Bool.self, forKey: .spokenLineBreaks)) ?? d.spokenCommands)
        polish = read(.polish, d.polish)
        screenNames = read(.screenNames, d.screenNames)
        learnCorrections = read(.learnCorrections, d.learnCorrections)
        casualChat = read(.casualChat, d.casualChat)
        vocabulary = read(.vocabulary, Self.words(in: (try? old.decode(String.self, forKey: .vocabulary)) ?? ""))
        replacements = read(.replacements, d.replacements)
        historyDays = read(.historyDays, d.historyDays)
        setupDone = read(.setupDone, d.setupDone)
        shareUse = read(.shareUse, try? old.decode(Bool.self, forKey: .countUse))
        knowsSharing = read(.knowsSharing, d.knowsSharing)
    }

    var spot: PanelSpot {
        get { PanelSpot(place: place, along: along) }
        set { (place, along) = (newValue.place, newValue.along) }
    }

    mutating func add(language code: String) {
        if !languages.contains(code) { languages.append(code) }
        if languageOffer == code { languageOffer = nil }
    }

    /// Remembers that `to` is the right spelling. `always`: also write it wherever `from` is heard.
    mutating func learn(_ to: String, insteadOf from: String, always: Bool) {
        func same(_ a: String, _ b: String) -> Bool { a.caseInsensitiveCompare(b) == .orderedSame }
        // the last correction counts, so nothing may lead back to the old spelling
        vocabulary.removeAll { same($0, from) || same($0, to) }
        vocabulary.insert(to, at: 0)
        for i in replacements.indices where same(replacements[i].to, from) { replacements[i].to = to }
        replacements.removeAll { same($0.from, from) || $0.from == to || (same($0.from, to) && !same($0.to, to)) }
        if always { replacements.append(Replacement(from: from, to: to)) }
    }

    /// As version 0.1.0 of 27 December 2026 first saved them: `vocabulary` was one text with commas or line breaks.
    private enum OldKeys: String, CodingKey { case spokenLineBreaks, vocabulary, countUse }

    private static func words(in text: String) -> [String] {
        text.split { $0 == "," || $0.isNewline }.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
    }
}

/// Saved in the user defaults on every change.
final class SettingsStore: ObservableObject {
    private static let key = "settings"
    private let save: Bool

    @Published var value: Settings {
        didSet {
            guard save, value != oldValue, let data = try? JSONEncoder().encode(value) else { return }
            UserDefaults.standard.set(data, forKey: Self.key)
        }
    }

    init() {
        let data = UserDefaults.standard.data(forKey: Self.key)
        value = data.flatMap { try? JSONDecoder().decode(Settings.self, from: $0) } ?? Settings()
        save = true
    }

    /// For snapshots: a value that is never saved.
    init(fixed: Settings) {
        value = fixed
        save = false
    }
}
