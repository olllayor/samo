import CSamo
import Foundation

struct Pack: Decodable, Identifiable {
    struct Language: Decodable, Hashable { var code, name: String }
    var id: String
    var file: String
    var url: URL
    var bytes: Int64
    var languages: [Language]
}

/// The language models: what exists, and downloading what is missing. Only this and Usage.swift use the network.
final class ModelStore: ObservableObject {
    private struct Catalog: Decodable { var shared, packs: [Pack] }

    let directory: URL
    let languages: [Pack.Language]
    private let all: [String: Pack]

    /// 0...1 while downloading.
    @Published private(set) var progress: Double?
    @Published private(set) var problem: String?
    var onFailure: () -> Void = {}

    private var task: Task<Void, Never>?

    init() {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        directory = support.appendingPathComponent("samo/models", isDirectory: true)
        let json = Data((take(samo_catalog()) ?? "").utf8)
        let catalog = (try? JSONDecoder().decode(Catalog.self, from: json)) ?? Catalog(shared: [], packs: [])
        all = Dictionary(uniqueKeysWithValues: (catalog.shared + catalog.packs).map { ($0.id, $0) })
        var seen = Set<String>()
        languages = catalog.packs.flatMap(\.languages).filter { seen.insert($0.code).inserted }.sorted { $0.name < $1.name }
    }

    func name(of code: String) -> String { languages.first { $0.code == code }?.name ?? code }

    /// What failed is no longer needed.
    func clearProblem() { if problem != nil { problem = nil } }

    /// Downloads and installs packs, then calls `done` on the main actor. A download already running is replaced.
    func install(_ ids: [String], done: @escaping @MainActor () -> Void) {
        task?.cancel()
        let packs = ids.compactMap { all[$0] }
        let total = Double(max(packs.reduce(0) { $0 + $1.bytes }, 1))
        progress = 0
        problem = nil
        task = Task { @MainActor [self, directory] in
            var finished = 0.0
            do {
                for pack in packs {
                    let before = finished
                    let file = try await Download().run(pack.url) { [weak self] written in
                        self?.progress = min((before + Double(written)) / total, 1)
                    }
                    defer { try? FileManager.default.removeItem(at: file) }
                    let failure = await Task.detached { // checking and unpacking take a moment
                        take(samo_install_pack(file.path, pack.id, directory.path))
                    }.value
                    try Task.checkCancellation()
                    if let failure { throw Failure(message: failure) }
                    finished += Double(pack.bytes)
                }
                progress = nil
                done()
            } catch {
                if Task.isCancelled { return } // a newer download owns the state now
                progress = nil
                onFailure()
                problem = "The language model could not be downloaded. \(error.localizedDescription)"
            }
        }
    }

    private struct Failure: LocalizedError {
        var message: String
        var errorDescription: String? { message }
    }
}

/// One file download with progress on the main queue.
private final class Download: NSObject, URLSessionDownloadDelegate {
    private var continuation: CheckedContinuation<URL, Error>?
    private var onProgress: (Int64) -> Void = { _ in }
    private var result: Result<URL, Error>?

    func run(_ url: URL, onProgress: @escaping (Int64) -> Void) async throws -> URL {
        self.onProgress = onProgress
        let session = URLSession(configuration: .ephemeral, delegate: self, delegateQueue: .main)
        defer { session.finishTasksAndInvalidate() }
        let task = session.downloadTask(with: url)
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation {
                continuation = $0
                task.resume()
            }
        } onCancel: {
            task.cancel()
        }
    }

    func urlSession(_ s: URLSession, downloadTask: URLSessionDownloadTask, didWriteData: Int64,
                    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        onProgress(totalBytesWritten)
    }

    func urlSession(_ s: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        let status = (downloadTask.response as? HTTPURLResponse)?.statusCode ?? 0
        guard status == 200 else {
            result = .failure(URLError(.badServerResponse))
            return
        }
        // the system deletes `location` when this method returns
        let kept = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        result = Result {
            try FileManager.default.moveItem(at: location, to: kept)
            return kept
        }
    }

    func urlSession(_ s: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        continuation?.resume(with: error.map { .failure($0) } ?? result ?? .failure(URLError(.unknown)))
        continuation = nil
    }
}
