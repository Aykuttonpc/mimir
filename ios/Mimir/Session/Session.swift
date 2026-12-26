import Foundation

@MainActor
final class Session: ObservableObject {
    @Published private(set) var me: Me?
    @Published private(set) var isRestoring = true
    @Published private(set) var startupError: String?
    @Published private(set) var offline: String?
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
        } catch {
            startupError = error.localizedDescription
        }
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
        case .online: offline = nil
        case .offline(let message): offline = message
        case .signedOut: me = nil
        case .friends: revision += 1
        case .changed(let waiting):
            blocked.formUnion(waiting)
            revision += 1
        }
    }
}
