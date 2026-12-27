import CSamo
import Foundation

enum EngineEvent: Equatable {
    case ready
    case missing([String])
    case language(id: UInt64, code: String)
    /// The last `unsure` Unicode scalars may still change.
    case partial(id: UInt64, text: String, unsure: Int)
    case final(id: UInt64, text: String, language: String, seconds: Double)
    /// The dictation was surely in a language that is not switched on. Comes after `final`.
    case unlisted(code: String)
    case error(id: UInt64, message: String)

    private struct Raw: Decodable {
        var type: String
        var id: UInt64?
        var text: String?
        var message: String?
        var packs: [String]?
        var language: String?
        var unsure: Int?
        var audio_seconds: Double?
    }

    init?(json: Data) {
        guard let raw = try? JSONDecoder().decode(Raw.self, from: json) else { return nil }
        switch raw.type {
        case "ready": self = .ready
        case "missing": self = .missing(raw.packs ?? [])
        case "language": self = .language(id: raw.id ?? 0, code: raw.language ?? "")
        case "partial": self = .partial(id: raw.id ?? 0, text: raw.text ?? "", unsure: raw.unsure ?? 0)
        case "final":
            self = .final(
                id: raw.id ?? 0, text: raw.text ?? "", language: raw.language ?? "", seconds: raw.audio_seconds ?? 0)
        case "unlisted": self = .unlisted(code: raw.language ?? "")
        case "error": self = .error(id: raw.id ?? 0, message: raw.message ?? "Unknown error")
        default: return nil
        }
    }
}

/// The Rust speech core (samo.h). Calls return at once; events arrive on the main queue.
final class SpeechEngine {
    private final class Sink {
        let handler: (EngineEvent) -> Void
        init(_ handler: @escaping (EngineEvent) -> Void) { self.handler = handler }
    }

    private struct Config: Encodable {
        var models_dir: String
        var languages: [String]
        var preview: Bool
        var vocabulary: [String]
        var replacements: [[String: String]]
        var remove_fillers: Bool
        var spoken_commands: Bool
        var threads: Int
    }

    private let engine: OpaquePointer?
    private let sink: Sink // kept alive as long as the engine, which holds a plain pointer to it

    init(onEvent: @escaping (EngineEvent) -> Void) {
        sink = Sink(onEvent)
        engine = samo_engine_new({ context, json in
            guard let context, let json else { return }
            let sink = Unmanaged<Sink>.fromOpaque(context).takeUnretainedValue()
            guard let event = EngineEvent(json: Data(bytes: json, count: strlen(json))) else { return }
            DispatchQueue.main.async { sink.handler(event) }
        }, Unmanaged.passUnretained(sink).toOpaque())
    }

    deinit { samo_engine_free(engine) }

    func configure(_ s: Settings, modelsDir: URL) {
        let config = Config(
            models_dir: modelsDir.path,
            languages: s.languages,
            preview: s.preview,
            vocabulary: s.vocabulary,
            replacements: s.replacements.map { ["from": $0.from, "to": $0.to] },
            remove_fillers: s.removeFillers,
            spoken_commands: s.spokenCommands,
            threads: Self.performanceCores
        )
        guard let data = try? JSONEncoder().encode(config) else { return }
        if let problem = take(samo_engine_configure(engine, String(decoding: data, as: UTF8.self))) {
            sink.handler(.error(id: 0, message: problem))
        }
    }

    func start(id: UInt64) { samo_engine_start(engine, id) }
    func push(_ samples: UnsafeBufferPointer<Float>) { samo_engine_push(engine, samples.baseAddress, samples.count) }
    func screen(id: UInt64, text: String) { samo_engine_screen(engine, id, text) }
    func finish() { samo_engine_finish(engine) }
    func cancel() { samo_engine_cancel(engine) }

    /// Steps wait for their slowest thread, so efficiency cores would slow it down.
    private static let performanceCores: Int = {
        var n: Int32 = 0
        var size = MemoryLayout<Int32>.size
        let ok = sysctlbyname("hw.perflevel0.physicalcpu", &n, &size, nil, 0) == 0
        return ok && n > 0 ? min(Int(n), 4) : 4
    }()
}

/// Copies and frees a string returned by the core.
func take(_ s: UnsafeMutablePointer<CChar>?) -> String? {
    guard let s else { return nil }
    defer { samo_string_free(s) }
    return String(cString: s)
}
