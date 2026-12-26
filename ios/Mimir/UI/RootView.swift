import SwiftUI

struct RootView: View {
    @EnvironmentObject private var session: Session

    var body: some View {
        if session.isRestoring {
            ProgressView()
        } else if let problem = session.startupError {
            StartupProblemView(message: problem)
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

/// Kayıt açılamıyorsa tek çıkış yolu onu silmektir; bu ayrıca onaylanır.
private struct StartupProblemView: View {
    let message: String
    @EnvironmentObject private var session: Session
    @State private var asks = false

    var body: some View {
        VStack(spacing: 16) {
            Text("Mesajlar açılamadı").font(.headline)
            Text(message).multilineTextAlignment(.center)
            Button("Bu iPhone'daki verileri sil", role: .destructive) { asks = true }
        }
        .padding()
        .confirmationDialog("Bu iPhone'daki mesajlar kalıcı olarak silinir.", isPresented: $asks, titleVisibility: .visible) {
            Button("Sil ve yeniden başla", role: .destructive) { Task { await session.eraseAndRestart() } }
        }
    }
}

enum Timestamp {
    static func short(_ milliseconds: Int64?) -> String {
        guard let milliseconds else { return "" }
        let date = Date(timeIntervalSince1970: Double(milliseconds) / 1000)
        if Calendar.current.isDateInToday(date) {
            return date.formatted(date: .omitted, time: .shortened)
        }
        return date.formatted(date: .abbreviated, time: .omitted)
    }
}
