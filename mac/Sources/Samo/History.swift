import Foundation

struct Dictation: Codable, Identifiable, Equatable {
    var id = UUID()
    var date = Date()
    var text: String
    var language: String
    /// How long the user spoke.
    var seconds: Double
    /// From letting go of the key to the text being there.
    var wait: Double
    var app: String?

    var words: Int { text.split(whereSeparator: \.isWhitespace).count }
}

/// Past dictations, as text, in a file only this user can read. Never the audio.
final class HistoryStore: ObservableObject {
    @Published private(set) var items: [Dictation] = [] // newest first
    private let file: URL?
    private var days = 30

    init(folder: URL?) {
        file = folder?.appendingPathComponent("history.json")
        if let file, let data = try? Data(contentsOf: file) {
            items = (try? JSONDecoder().decode([Dictation].self, from: data)) ?? []
        }
    }

    /// For snapshots.
    init(sample: [Dictation]) {
        items = sample
        file = nil
    }

    /// 0 days: only until samo quits, so that "paste last" still works.
    func keep(days: Int) {
        self.days = days
        save()
    }

    func add(_ d: Dictation) {
        items.insert(d, at: 0)
        save()
    }

    func remove(_ d: Dictation) {
        items.removeAll { $0.id == d.id }
        save()
    }

    func removeAll() {
        items = []
        save()
    }

    private func save() {
        if days > 0 {
            let oldest = Date().addingTimeInterval(-Double(days) * 86_400)
            if items.contains(where: { $0.date < oldest }) { items.removeAll { $0.date < oldest } }
        }
        guard let file else { return }
        guard days > 0, !items.isEmpty else {
            try? FileManager.default.removeItem(at: file)
            return
        }
        guard let data = try? JSONEncoder().encode(items) else { return }
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try? data.write(to: file, options: .atomic)
        try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    }

    // MARK: Numbers for the home screen

    var words: Int { items.reduce(0) { $0 + $1.words } }

    var wordsPerMinute: Int? {
        let long = items.filter { $0.seconds >= 3 }
        let minutes = long.reduce(0) { $0 + $1.seconds } / 60
        return minutes > 0 ? Int((Double(long.reduce(0) { $0 + $1.words }) / minutes).rounded()) : nil
    }

    /// The middle one of the last 50, so that a single slow one does not hide the rest.
    var typicalWait: Double? {
        let waits = items.prefix(50).map(\.wait).sorted()
        return waits.isEmpty ? nil : waits[waits.count / 2]
    }
}
