import SwiftUI

extension Friend {
    /// Son görülmesini paylaşmayan kişi için boştur.
    var presence: String? {
        if isOnline { return "çevrimiçi" }
        guard let lastSeenAtMs else { return nil }
        return "son görülme: " + Self.ago(Date(timeIntervalSince1970: Double(lastSeenAtMs) / 1000))
    }

    /// "şimdi", "5 dk önce", "2 saat önce", "Dün 14:32", "12 Mar 09:21"
    static func ago(_ date: Date, now: Date = .now, calendar: Calendar = .current) -> String {
        let minutes = Int(now.timeIntervalSince(date) / 60)
        if minutes < 1 { return "şimdi" }
        if minutes < 60 { return "\(minutes) dk önce" }
        if minutes < 24 * 60 { return "\(minutes / 60) saat önce" }
        let time = date.formatted(date: .omitted, time: .shortened)
        let yesterday = calendar.date(byAdding: .day, value: -1, to: now).map { calendar.isDate(date, inSameDayAs: $0) } ?? false
        return yesterday ? "Dün \(time)" : "\(date.formatted(.dateTime.day().month(.abbreviated))) \(time)"
    }
}

/// Yazarken karşı tarafa haber verir; duraklayınca, gönderince ve ekrandan çıkınca geri alır.
@MainActor
final class TypingSender {
    private static let pause: Duration = .milliseconds(2500)
    /// Alan taraf haberi yarım dakikada unutur; süren yazma arada yenilenir.
    private static let repeats: TimeInterval = 10
    private var sent: (core: Core, conversationId: String, at: Date)?
    private var waiting: Task<Void, Never>?

    func typed(_ text: String, in conversationId: String, core: Core) {
        waiting?.cancel()
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return stop() }
        if sent.map({ Date.now.timeIntervalSince($0.at) > Self.repeats }) ?? true {
            sent = (core, conversationId, .now)
            tell(core, conversationId, true)
        }
        waiting = Task { [weak self] in
            guard (try? await Task.sleep(for: Self.pause)) != nil else { return }
            self?.stop()
        }
    }

    func stop() {
        waiting?.cancel()
        guard let sent else { return }
        self.sent = nil
        tell(sent.core, sent.conversationId, false)
    }

    /// Ağa dokunmaz ve sırası korunur; haber açık bağlantıdan gider.
    private func tell(_ core: Core, _ conversationId: String, _ typing: Bool) {
        let _: Core.AnyValue? = try? core.now("typing", ["conversationId": conversationId, "typing": typing])
    }
}
