import Foundation

@MainActor
final class Session: ObservableObject {
    @Published private(set) var me: Me? {
        didSet {
            guard let me, let opened else { return }
            RoomHost.shared.bind(core: opened, userId: me.id)
            GroupCalls.shared.bind(core: opened, userId: me.id)
            Push.shared.bind(core: opened)
            Avatars.shared.bind(core: opened)
        }
    }
    @Published private(set) var isRestoring = true
    @Published private(set) var startupError: String?
    @Published private(set) var offline: String?
    /// Sunucu bu sürümü artık kabul etmiyor.
    @Published private(set) var isOutdated = false
    /// Yerel kayıt her değiştiğinde artar; açık ekranlar buna göre yeniden okur.
    @Published private(set) var revision = 0
    /// Onaylanmamış cihazdan mesajı bekleyen kişiler.
    @Published private(set) var blocked: Set<String> = []

    private var opened: Core?

    var core: Core {
        get throws {
            guard let opened else { throw CoreError(code: "startup", message: startupError ?? "Kayıt açılmadı.") }
            return opened
        }
    }

    func restore() async {
        guard opened == nil else { return }
        defer { isRestoring = false }
        // Eski sürümün oturumu; çekirdek kendi oturumunu şifreli kayıtta tutar.
        Keychain.delete("tokens")
        Core.onUpdate = { [weak self] update in
            Task { @MainActor in self?.apply(update) }
        }
        do {
            let core = try await Task.detached { try Core() }.value
            opened = core
            startupError = nil
            me = try await core.query("me")
            Task { await checkVersion() }
        } catch {
            startupError = error.localizedDescription
        }
    }

    /// Çevrimdışıyken yanıt gelmez; o durumda engel sunucunun kendisidir.
    func checkVersion() async {
        guard let version: AppVersion = try? await core.call("version") else { return }
        isOutdated = version.required
    }

    func eraseAndRestart() async {
        do {
            try Core.erase()
            await restore()
        } catch {
            startupError = error.localizedDescription
        }
    }

    func login(username: String, password: String) async throws {
        me = try await core.call("login", ["username": username, "password": password])
    }

    func logout() async throws {
        await GroupCalls.shared.signOut()
        RoomHost.shared.signOut()
        await Push.shared.signOut()
        Avatars.shared.forget()
        try await core.run("logout")
        me = nil
        blocked = []
    }

    func approved(_ user: String) {
        blocked.remove(user)
    }

    func changed() {
        revision += 1
    }

    private func apply(_ update: CoreUpdate) {
        switch update {
        case .online:
            offline = nil
            isOutdated = false
            RoomHost.shared.online()
            Push.shared.send()
            Task { await Avatars.shared.load() }
            GroupCalls.shared.online()
        case .upgradeRequired: isOutdated = true
        case .offline(let message): offline = message
        case .signedOut:
            me = nil
            RoomHost.shared.signOut()
            Push.shared.forget()
            Avatars.shared.forget()
            Task { await GroupCalls.shared.signOut() }
        case .room(let event): RoomHost.shared.receive(event)
        case .call(let event):
            GroupCalls.shared.receive(event)
            RoomHost.shared.receive(event)
        case .friends:
            revision += 1
            Task { await Avatars.shared.load() }
        case .changed(let waiting):
            blocked.formUnion(waiting)
            revision += 1
        }
    }
}
