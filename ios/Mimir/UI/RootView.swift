import SwiftUI

struct RootView: View {
    @EnvironmentObject private var session: Session

    var body: some View {
        if session.isRestoring {
            ProgressView()
        } else if session.me == nil {
            LoginView()
        } else {
            TabView {
                ConversationsView()
                    .tabItem { Label("Sohbetler", systemImage: "bubble.left.and.bubble.right") }
                FriendsView()
                    .tabItem { Label("Arkadaşlar", systemImage: "person.2") }
                SettingsView()
                    .tabItem { Label("Ayarlar", systemImage: "gearshape") }
            }
        }
    }
}

struct ErrorText: View {
    let message: String?

    var body: some View {
        if let message {
            Text(message)
                .font(.footnote)
                .foregroundStyle(.red)
        }
    }
}

enum Timestamp {
    private static let parser: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return f
    }()

    /// Sunucu 7 haneli kesir gönderir; ayrıştırıcı bunu kabul etmediği için kesir atılır.
    static func date(_ iso: String) -> Date? {
        let trimmed = iso.replacingOccurrences(of: #"\.\d+"#, with: "", options: .regularExpression)
        return parser.date(from: trimmed)
    }

    static func short(_ iso: String?) -> String {
        guard let iso, let date = date(iso) else { return "" }
        if Calendar.current.isDateInToday(date) {
            return date.formatted(date: .omitted, time: .shortened)
        }
        return date.formatted(date: .abbreviated, time: .omitted)
    }
}
