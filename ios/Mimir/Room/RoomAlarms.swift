import Foundation
import UserNotifications

/// Anlık bildirim gecikebilir ya da kapalı olabilir; uygulama arkadayken de vaktinde duyulsun diye
/// sıradaki mola ve odak başlangıçları sesli yerel bildirim olarak kurulur.
@MainActor
final class RoomAlarms {
    private struct State: Decodable {
        let conversationId: String
        let phase: String
        let round: Int
        let roundsPerSet: Int
        let stopAfterRound: Int
        let secondsLeft: Double
        let paused: Bool
        let focusMinutes: Int
        let shortBreakMinutes: Int
        let longBreakMinutes: Int
        let seated: Bool
    }

    private struct Reply: Decodable { let ok: State? }

    private static let count = 8
    private static let ids = (0..<count).map { "oda-\($0)" }
    private let center = UNUserNotificationCenter.current()
    private(set) var conversation: String?

    /// Odadaki 🔔 düğmesi; uygulama arkadayken de geçerli olsun.
    static var silent: Bool {
        get { UserDefaults.standard.bool(forKey: "oda-sessiz") }
        set { UserDefaults.standard.set(newValue, forKey: "oda-sessiz") }
    }

    func clear() {
        conversation = nil
        center.removePendingNotificationRequests(withIdentifiers: Self.ids)
    }

    func follow(reply: String) {
        guard let state = try? JSONDecoder().decode(Reply.self, from: Data(reply.utf8)).ok else { return }
        guard state.seated else {
            if state.conversationId == conversation { clear() }
            return
        }
        conversation = state.conversationId
        center.removePendingNotificationRequests(withIdentifiers: Self.ids)
        guard state.phase != "Idle", !state.paused else { return }
        let requests = Self.requests(state)
        Task {
            guard (try? await center.requestAuthorization(options: [.alert, .sound])) == true else { return }
            // İzin sorulurken oda değişmiş olabilir.
            guard conversation == state.conversationId else { return }
            for request in requests { try? await center.add(request) }
        }
    }

    private static func requests(_ state: State) -> [UNNotificationRequest] {
        var requests: [UNNotificationRequest] = []
        var phase = state.phase
        var round = state.round
        var at = max(1, state.secondsLeft)
        let started = Date()
        for id in ids {
            let content = UNMutableNotificationContent()
            content.sound = silent ? nil : .default
            var minutes = 0
            if phase != "Focus" {
                phase = "Focus"
                round += 1
                minutes = state.focusMinutes
                content.title = "Odak başladı"
                content.body = "\(round). tur: \(minutes) dakika odak."
            } else if state.stopAfterRound > 0, round >= state.stopAfterRound {
                content.title = "Oturum bitti"
                content.body = "Planlanan turların hepsi bitti. Eline sağlık!"
            } else {
                let long = round % max(1, state.roundsPerSet) == 0
                phase = long ? "LongBreak" : "ShortBreak"
                minutes = long ? state.longBreakMinutes : state.shortBreakMinutes
                content.title = "Mola başladı"
                content.body = "\(long ? "Uzun mola" : "Mola"): \(minutes) dakika. Hedefin bitti mi?"
            }
            let trigger = UNTimeIntervalNotificationTrigger(timeInterval: max(1, at - Date().timeIntervalSince(started)), repeats: false)
            requests.append(UNNotificationRequest(identifier: id, content: content, trigger: trigger))
            if minutes == 0 { break }
            at += Double(minutes * 60)
        }
        return requests
    }
}
