import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var session: Session
    @State private var devices: [Device]?
    @State private var error: String?
    @State private var asksLogout = false
    @State private var reviews = false
    @State private var removing: Device?
    @State private var profile: Profile?
    @AppStorage(Appearance.key) private var appearance = Appearance.system

    var body: some View {
        NavigationStack {
            MimirList {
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
                Section("Görünüm") {
                    Picker("Tema", selection: $appearance) {
                        ForEach(Appearance.allCases) { Text($0.label).tag($0) }
                    }
                    .pickerStyle(.segmented)
                }
                privacy
                Section("Cihazların") {
                    if let devices {
                        ForEach(devices) { device in row(device) }
                    } else {
                        Text("Bağlantı yok, cihazlar gösterilemiyor.").foregroundStyle(Theme.quiet)
                    }
                    ErrorText(message: error)
                }
                Section {
                    Button("Çıkış yap", role: .destructive) { asksLogout = true }.foregroundStyle(Theme.error)
                    NavigationLink("Hesabı sil") { DeleteAccountView() }.foregroundStyle(Theme.error)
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

    private var privacy: some View {
        Section {
            if profile != nil {
                Toggle("Son görülme ve çevrimiçi", isOn: shares(\.shareLastSeen, "shareLastSeen"))
                Toggle("Okundu bilgisi", isOn: shares(\.shareReadReceipts, "shareReadReceipts"))
            } else {
                Text("Bağlantı yok, ayarlar gösterilemiyor.").foregroundStyle(Theme.quiet)
            }
        } header: {
            Text("Gizlilik")
        } footer: {
            Text("Son görülme kapalıyken arkadaşların ne zaman çevrimiçi olduğunu görmez; sunucu da saklamaz. Okundu bilgisi kapalıyken mesajları okuduğun karşı tarafa bildirilmez.")
        }
    }

    private func shares(_ field: WritableKeyPath<Profile, Bool>, _ name: String) -> Binding<Bool> {
        Binding(get: { profile?[keyPath: field] ?? false }, set: { on in
            profile?[keyPath: field] = on
            Task {
                do {
                    var args: [String: Any] = ["shareLastSeen": NSNull(), "shareReadReceipts": NSNull()]
                    args[name] = on
                    try await session.core.run("setPrivacy", args)
                    error = nil
                } catch {
                    profile?[keyPath: field] = !on
                    self.error = error.localizedDescription
                }
            }
        })
    }

    private func row(_ device: Device) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(device.label)
            Text(device.thisDevice ? "Bu iPhone" : device.trusted ? "Onaylı" : "Onayını bekliyor")
                .font(.caption)
                .foregroundStyle(Theme.quiet)
            if !device.thisDevice {
                HStack {
                    if !device.trusted {
                        Button("İncele") { reviews = true }
                    } else {
                        Button("Kaldır", role: .destructive) { removing = device }
                    }
                }
                .buttonStyle(OutlineButton())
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
        profile = try? await session.core.call("profile")
    }
}
