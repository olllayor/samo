import CSamo
import Foundation

/// Tells TelemetryDeck, once a day at most, that samo was used. Only if the user agreed.
/// What is sent: core/src/usage.rs. Runs on the main thread.
final class Usage {
    /// Nil in a copy of samo that can't count.
    static let url = take(samo_usage_url()).flatMap(URL.init)

    /// Random, there while the user agrees.
    private static let idKey = "usageID"
    /// The last day that was counted, in UTC as TelemetryDeck's days are.
    private static let dayKey = "usageDay"

    private let saved = UserDefaults.standard
    private let session = URLSession(configuration: .ephemeral)
    private var sending = false

    /// The user's answer, at the start and when it changes. Without a yes the id is forgotten.
    func allow(_ yes: Bool) {
        guard yes else {
            saved.removeObject(forKey: Self.idKey)
            saved.removeObject(forKey: Self.dayKey)
            return
        }
        if saved.string(forKey: Self.idKey) == nil { saved.set(UUID().uuidString, forKey: Self.idKey) }
        if saved.string(forKey: Self.dayKey) == nil { used() } // the install
    }

    /// samo was used now. If the message doesn't get through, the next use tries again.
    func used() {
        guard !sending, let url = Self.url, let id = saved.string(forKey: Self.idKey) else { return }
        let now = ISO8601DateFormatter().string(from: Date())
        let day = String(now.prefix(10))
        let last = saved.string(forKey: Self.dayKey)
        let v = ProcessInfo.processInfo.operatingSystemVersion
        guard last != day, let message = take(samo_usage_message(id, last == nil, now, "macOS \(v.majorVersion).\(v.minorVersion)"))
        else { return }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.httpBody = Data(message.utf8)
        request.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        // otherwise macOS adds the user's languages and more about the system
        request.setValue("*", forHTTPHeaderField: "Accept-Language")
        request.setValue("samo", forHTTPHeaderField: "User-Agent")
        sending = true
        session.dataTask(with: request) { [weak self] _, response, _ in
            DispatchQueue.main.async {
                guard let self else { return }
                self.sending = false
                // the user may have said no, or no and yes again, in the meantime
                guard (response as? HTTPURLResponse)?.statusCode == 200, self.saved.string(forKey: Self.idKey) == id else { return }
                self.saved.set(day, forKey: Self.dayKey)
            }
        }.resume()
    }
}
