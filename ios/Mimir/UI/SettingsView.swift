import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var session: Session
    @State private var devices: [Device]?
    @State private var error: String?
    @State private var asksLogout = false
    @State private var reviews = false
    @State private var removing: Device?

    var body: some View {
        NavigationStack {
            Form {
                if let me = session.me {
                    Section {
                        ProfileHeader(name: me.username)
                    } header: {
                        Text("Profil")
                    } footer: {
                        Text("Fotoğrafını yalnızca arkadaşların görür. Mesajların gibi cihazında şifrelenir, sunucu açamaz.")
                    }
                    Section {
                        NavigationLink("Mimir’in Hikâyesi") { StoryView() }
                    } footer: {
                        Text("On bölümlük üç boyutlu bir anlatı")
                    }
                    Section("Hesap") {
                        NavigationLink("Parola değiştir") { PasswordView() }
                        if me.isAdmin {
                            NavigationLink("Yönetim") { AdminView() }
                        }
                    }
                }
                Section("Cihazların") {
                    if let devices {
                        ForEach(devices) { device in row(device) }
                    } else {
                        Text("Bağlantı yok, cihazlar gösterilemiyor.").foregroundStyle(.secondary)
                    }
                    ErrorText(message: error)
                }
                Section {
                    Button("Çıkış yap", role: .destructive) { asksLogout = true }
                }
            }
            .navigationTitle("Ayarlar")
            .task { await load() }
            .refreshable { await load() }
            .sheet(isPresented: $reviews, onDismiss: { Task { await load() } }) { OwnDevicesView() }
            .confirmationDialog(OwnDevicesView.removal, isPresented: $removing.isPresent(), titleVisibility: .visible,
                                presenting: removing) { device in
                Button("\(device.label) cihazını kaldır", role: .destructive) {
                    perform("removeOwnDevice", ["deviceId": device.deviceId])
                }
            }
            .confirmationDialog("Bu iPhone'daki mesajlar kalıcı olarak silinir. Diğer cihazlarındakiler durur.",
                                isPresented: $asksLogout, titleVisibility: .visible) {
                Button("Çık ve sil", role: .destructive) {
                    Task {
                        do { try await session.logout() } catch { self.error = error.localizedDescription }
                    }
                }
            }
        }
    }

    private func row(_ device: Device) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(device.label)
            Text(device.thisDevice ? "Bu iPhone" : device.trusted ? "Onaylı" : "Onayını bekliyor")
                .font(.caption)
                .foregroundStyle(.secondary)
            if !device.thisDevice {
                HStack {
                    if !device.trusted {
                        Button("İncele") { reviews = true }
                    } else {
                        Button("Kaldır", role: .destructive) { removing = device }
                    }
                }
                .buttonStyle(.bordered)
            }
        }
    }

    private func perform(_ command: String, _ args: [String: Any]) {
        Task {
            do {
                try await session.core.run(command, args)
                error = nil
            } catch {
                self.error = error.localizedDescription
            }
            await load()
            await session.checkOwnDevices()
        }
    }

    private func load() async {
        guard let id = session.me?.id else { return }
        let view: Security? = try? await session.core.call("security", ["userId": id])
        devices = view?.devices
    }
}
