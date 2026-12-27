import SwiftUI

struct RootView: View {
    @EnvironmentObject private var session: Session
    @ObservedObject private var calls = GroupCalls.shared
    @State private var showsOwnDevices = false

    var body: some View {
        if session.isRestoring {
            ProgressView()
        } else if let problem = session.startupError {
            StartupProblemView(message: problem)
        } else if session.isOutdated {
            UpdateView()
        } else if session.isRemoved {
            RemovedView()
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
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(spacing: 0) {
                    ActiveCallBar()
                    if session.ownDeviceWaiting { OwnDeviceBar { showsOwnDevices = true } }
                }
            }
            .sheet(isPresented: $showsOwnDevices) { OwnDevicesView() }
            .overlay(alignment: .top) { Notice() }
            .onAppear { RingWindow.shared.follow(calls.ring) }
            .fullScreenCover(item: $calls.shown) { CallScreen(target: $0) }
        }
    }
}

private struct UpdateView: View {
    @Environment(\.openURL) private var openURL
    @EnvironmentObject private var session: Session

    var body: some View {
        VStack(spacing: 16) {
            Text("Güncelleme gerekli").font(.headline)
            Text("Bu sürüm artık çalışmıyor. TestFlight'tan yeni sürümü kur; mesajların ve oturumun yerinde kalır.")
                .multilineTextAlignment(.center)
            Button("TestFlight'ı aç") { openURL(URL(string: "itms-beta://")!) }
                .buttonStyle(.borderedProminent)
            Button("Yeniden dene") { Task { await session.checkVersion() } }
        }
        .padding()
    }
}

/// Kaldırılan cihazdaki kayıt sunucunun sözüyle silinmez; buna kullanıcı karar verir.
private struct RemovedView: View {
    @EnvironmentObject private var session: Session
    @State private var asks = false
    @State private var error: String?

    var body: some View {
        VStack(spacing: 16) {
            Text("Bu cihaz hesabından kaldırıldı").font(.headline)
            Text("Hesabının başka bir cihazı bu iPhone'u kaldırdı. Buradan mesaj alınıp gönderilemez.")
                .multilineTextAlignment(.center)
            Text("Eski mesajların bu iPhone'da duruyor ama artık açılamıyor. Yeniden girmek için önce onları silmelisin; iPhone hesabına yeni bir cihaz olarak eklenir. Kaldıran sen değilsen parolanı değiştir.")
                .font(.footnote)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
            ErrorText(message: error)
            Button("Mesajları sil ve yeniden gir", role: .destructive) { asks = true }
                .buttonStyle(.bordered)
        }
        .padding()
        .confirmationDialog("Bu iPhone'daki mesajlar kalıcı olarak silinir. Öbür cihazlarındakiler durur.",
                            isPresented: $asks, titleVisibility: .visible) {
            Button("Sil ve yeniden gir", role: .destructive) {
                Task {
                    do { try await session.eraseRemoved() } catch { self.error = error.localizedDescription }
                }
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
