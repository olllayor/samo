import CSamo
import Foundation

/// Sends what core/src/usage.rs counted, and notices when samo freezes. Does nothing before `open`.
final class Usage {
    /// Nil in a copy of samo that can't count.
    static let url = take(samo_usage_url()).flatMap(URL.init)

    private var core: OpaquePointer? // lives as long as samo
    private let session = URLSession(configuration: .ephemeral)

    /// `alone`: no other copy of samo was running a moment ago.
    func open(_ file: URL, alone: Bool) {
        core = samo_usage_open(file.path, alone)
    }

    func close() { samo_usage_close(core) }
    func allow(_ yes: Bool) { samo_usage_allow(core, yes) }
    func count(_ what: String) { samo_usage_count(core, what) }
    func step(_ what: String) { samo_usage_step(core, what) }
    /// 0: idle, 1: listening, 2: writing.
    func doing(_ what: UInt8) { samo_usage_doing(core, what) }

    /// Sends what there is to tell, if anything.
    func send() {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        let region = Locale.current.region?.identifier ?? ""
        guard let core, let url = Self.url,
              let message = take(samo_usage_next(core, "macOS \(v.majorVersion).\(v.minorVersion)", region)) else { return }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.httpBody = Data(message.utf8)
        request.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        // otherwise macOS adds the user's languages and more about the system
        request.setValue("*", forHTTPHeaderField: "Accept-Language")
        request.setValue("samo", forHTTPHeaderField: "User-Agent")
        session.dataTask(with: request) { _, response, _ in
            samo_usage_sent(core, (response as? HTTPURLResponse)?.statusCode == 200)
        }.resume()
    }

    /// Every few seconds, asks the main thread for a sign of life. Sleep of the Mac does not count.
    func watchForFreezes() {
        guard let core else { return }
        Thread.detachNewThread {
            while true {
                Thread.sleep(forTimeInterval: 2)
                let alive = DispatchSemaphore(value: 0)
                DispatchQueue.main.async { alive.signal() }
                if alive.wait(timeout: .now() + 2) == .timedOut {
                    samo_usage_froze(core)
                    alive.wait()
                }
            }
        }
    }
}
