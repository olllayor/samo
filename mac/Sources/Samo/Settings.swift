import Foundation

struct Replacement: Codable, Equatable, Identifiable {
    var id = UUID()
    var from = ""
    var to = ""
}

struct Settings: Codable, Equatable {
    var languages = ["en"]
    var key = HotKey.rightOption
    var preview = true
    var removeFillers = true
    var spokenLineBreaks = true
    var vocabulary = ""
    var replacements: [Replacement] = []

    var vocabularyList: [String] {
        vocabulary.split(whereSeparator: { $0 == "," || $0.isNewline })
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty }
    }
}

/// Saved in the user defaults on every change.
final class SettingsStore: ObservableObject {
    private static let key = "settings"

    @Published var value: Settings {
        didSet {
            guard value != oldValue, let data = try? JSONEncoder().encode(value) else { return }
            UserDefaults.standard.set(data, forKey: Self.key)
        }
    }

    init() {
        let data = UserDefaults.standard.data(forKey: Self.key)
        value = data.flatMap { try? JSONDecoder().decode(Settings.self, from: $0) } ?? Settings()
    }
}
