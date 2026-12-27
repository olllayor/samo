import AppKit
import ApplicationServices
import CSamo

/// A word the user changed in a dictation. Found by `corrections` in core/src/text.rs.
struct Correction: Decodable, Equatable {
    var from: String
    var to: String
    /// Has a capital that its place in the sentence does not explain.
    var name: Bool

    /// `old`: the field right after the dictation went into it. Nil: the dictation is not in the field (any more).
    static func find(old: String, now: String, dictated: String) -> [Correction]? {
        take(samo_corrections(old, now, dictated)).flatMap { try? JSONDecoder().decode([Correction].self, from: Data($0.utf8)) }
    }
}

/// Looks at the field a dictation went into for a while, to notice what the user corrects there. Runs on the main thread.
/// Apps that don't tell what is in their fields teach samo nothing.
final class CorrectionWatcher {
    var onCorrections: ([Correction], _ language: String) -> Void = { _, _ in }
    /// When the user last typed or clicked.
    var lastInput: () -> TimeInterval = { 0 }

    private static let every: Duration = .milliseconds(500)
    /// Shorter pauses can be in the middle of a word.
    private static let pause: TimeInterval = 0.4
    /// After this long without typing the correction is done.
    private static let settled: TimeInterval = 4
    private static let longest: TimeInterval = 120
    /// In longer texts, looking twice a second would be a burden for the app.
    private static let maxLength = 50_000

    private var task: Task<Void, Never>?
    private var found: [Correction] = []
    private var language = ""

    func watch(_ dictated: String, language: String) {
        finish()
        self.language = language
        task = Task { @MainActor [weak self] in
            guard let element = await Task.detached(operation: { FieldContext.focusedElement() }).value else { return }
            let start = ProcessInfo.processInfo.systemUptime
            var old: String?
            while true {
                try? await Task.sleep(for: Self.every)
                let now = await Task.detached { Self.text(of: element) }.value
                guard let self, !Task.isCancelled else { return }
                let time = ProcessInfo.processInfo.systemUptime
                guard let now, time - start < Self.longest else { break }
                guard let old else {
                    if Correction.find(old: now, now: now, dictated: dictated) != nil {
                        old = now
                    } else if time - start > 2 {
                        break // the app shows something else than what was pasted
                    }
                    continue
                }
                guard let corrections = Correction.find(old: old, now: now, dictated: dictated) else { break } // sent or deleted
                let quiet = time - self.lastInput()
                if quiet > Self.pause { self.found = corrections }
                if quiet > Self.settled, !self.found.isEmpty { break }
            }
            self?.finish()
        }
    }

    /// Stops looking. What was corrected until now counts.
    func finish() {
        task?.cancel()
        task = nil
        let corrections = found
        found = []
        if !corrections.isEmpty { onCorrections(corrections, language) }
    }

    private static func text(of element: AXUIElement) -> String? {
        var count: CFTypeRef?
        AXUIElementCopyAttributeValue(element, kAXNumberOfCharactersAttribute as CFString, &count)
        if let count = count as? Int, count > maxLength { return nil }
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, kAXValueAttribute as CFString, &value) == .success,
              let text = value as? String, text.utf16.count <= maxLength
        else { return nil }
        return text
    }
}

/// Tells names from everyday words with the dictionaries in macOS.
enum Spelling {
    /// Nil: not worth learning. Otherwise whether to always write `to` for `from`.
    ///
    /// Everyday words are never learned: "their" for "there" is right once and wrong the next time. And when an everyday
    /// word was heard, samo only listens for the right one, because the next time the everyday word may be meant.
    static func judge(_ c: Correction, language: String, languages: [String]) -> Bool? {
        let hasDictionary = dictionary(language) != nil
        guard !isEveryday(c.to, languages), hasDictionary || c.name else { return nil }
        let always = hasDictionary && !isEveryday(c.from, languages)
        let onlyCapitals = c.from.caseInsensitiveCompare(c.to) == .orderedSame
        return onlyCapitals && !always ? nil : always
    }

    /// In small letters, because names are in the dictionaries too, with their capital. Only dictionaries in the script of
    /// the words count: the English one takes anything in Cyrillic for correct.
    private static func isEveryday(_ words: String, _ languages: [String]) -> Bool {
        let latin = isLatin(words)
        return languages.filter { hasLatinScript($0) == latin }.compactMap(dictionary).contains { dictionary in
            NSSpellChecker.shared.checkSpelling(
                of: words.lowercased(), startingAt: 0, language: dictionary, wrap: false, inSpellDocumentWithTag: 0,
                wordCount: nil).location == NSNotFound
        }
    }

    private static func isLatin(_ words: String) -> Bool {
        !words.unicodeScalars.contains { $0.properties.isAlphabetic && $0.value >= 0x250 }
    }

    private static func hasLatinScript(_ language: String) -> Bool {
        Locale.Language(identifier: language).maximalIdentifier.contains("Latn")
    }

    private static func dictionary(_ language: String) -> String? {
        let code = language.prefix { $0 != "-" && $0 != "_" }
        return NSSpellChecker.shared.availableLanguages.first { $0.prefix { $0 != "-" && $0 != "_" } == code }
    }
}
