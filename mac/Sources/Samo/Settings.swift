import Foundation

struct Replacement: Codable, Equatable, Identifiable {
    var id = UUID()
    var from = ""
    var to = ""
}

enum PanelPlace: String, Codable, CaseIterable, Identifiable {
    case bottom, top
    var id: String { rawValue }
}

struct Settings: Codable, Equatable {
    var languages = ["en"]
    var key = HotKey.rightOption
    /// Unique id of the input device. Nil: choose automatically.
    var microphone: String?
    var preview = true
    var sounds = true
    var place = PanelPlace.bottom
    var removeFillers = true
    var spokenCommands = true
    /// Let the language model that comes with macOS repair grammar and false starts.
    var polish = false
    var vocabulary: [String] = []
    var replacements: [Replacement] = []
    /// Days to keep the text of dictations. 0: not at all.
    var historyDays = 30
    var setupDone = false

    init() {}

    /// A setting that is missing or unreadable gets its default, so an update never loses the others.
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let d = Settings()
        func read<T: Decodable>(_ key: CodingKeys, _ fallback: T) -> T {
            (try? c.decodeIfPresent(T.self, forKey: key)) ?? fallback
        }
        languages = read(.languages, d.languages)
        if languages.isEmpty { languages = d.languages }
        key = read(.key, d.key)
        microphone = read(.microphone, "")
        if microphone == "" { microphone = nil }
        preview = read(.preview, d.preview)
        sounds = read(.sounds, d.sounds)
        place = read(.place, d.place)
        removeFillers = read(.removeFillers, d.removeFillers)
        spokenCommands = read(.spokenCommands, d.spokenCommands)
        polish = read(.polish, d.polish)
        vocabulary = read(.vocabulary, d.vocabulary)
        replacements = read(.replacements, d.replacements)
        historyDays = read(.historyDays, d.historyDays)
        setupDone = read(.setupDone, d.setupDone)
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
