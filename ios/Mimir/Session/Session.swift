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

    /// Hesabın başka bir cihazı bu iPhone'u kaldırdı.
    @Published private(set) var isRemoved = false
    /// Hesapta bu iPhone'un onaylamadığı bir cihaz var.
    @Published private(set) var ownDeviceWaiting = false

    /// Son bilinen arkadaşlar; bağlantı ya da çevrimiçi durumu değişince yenilenir.
    @Published private(set) var friends: [Friend] = []
    /// Sohbetlerde şu anda yazanlar ve haberin geldiği an.
    @Published private(set) var typing: [String: [String: Date]] = [:]
    /// Arkadaşlık kodun kullanıldığında bir kez gösterilir.
    @Published var friendNews: String?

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
            if me == nil {
                let removed: Bool? = try? await core.call("deviceRemoved")
                isRemoved = removed ?? false
            } else {
                await checkOwnDevices()
            }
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

    func loadFriends() async throws {
        friends = try await core.call("friends")
    }

    // Karşı taraf koparsa "durdu" haberi hiç gelmez.
    private func heard(_ user: String, in conversation: String, typing now: Bool) {
        let at = Date.now
        typing[conversation, default: [:]][user] = now ? at : nil
        guard now else { return }
        Task {
            try? await Task.sleep(for: .seconds(30))
            if typing[conversation]?[user] == at { typing[conversation]?[user] = nil }
        }
    }

    private func forgetPeople() {
        friends = []
        typing = [:]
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
        do {
            me = try await core.call("login", ["username": username, "password": password])
        } catch let error as CoreError where error.code == "deviceRemoved" {
            isRemoved = true
            throw error
        }
        await checkOwnDevices()
    }

    func checkOwnDevices() async {
        guard me != nil, let waiting: Bool = try? await core.call("ownDevicesWaiting") else { return }
        ownDeviceWaiting = waiting
    }

    /// Kaldırılan cihazın kaydını yalnızca kullanıcı siler; yeni girişte yeni bir cihaz olur.
    func eraseRemoved() async throws {
        try await core.run("logout")
        blocked = []
        isRemoved = false
    }

    func logout() async throws {
        await leaveEverything()
        try await core.run("logout")
        signedOut()
    }

    /// Şifre yanlışsa süren arama ve oda bozulmaz; önce sunucu siler.
    func deleteAccount(password: String) async throws {
        try await core.run("deleteAccount", ["password": password])
        await leaveEverything()
        signedOut()
    }

    private func leaveEverything() async {
        await GroupCalls.shared.signOut()
        RoomHost.shared.signOut()
        await Push.shared.signOut()
        Avatars.shared.forget()
    }

    private func signedOut() {
        me = nil
        forgetPeople()
        blocked = []
        ownDeviceWaiting = false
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
            Task { try? await loadFriends() }
            Push.shared.send()
            Task { await Avatars.shared.load() }
            GroupCalls.shared.online()
        case .upgradeRequired: isOutdated = true
        case .offline(let message):
            offline = message
            typing = [:]
            GroupCalls.shared.offline()
        case .typing(let conversation, let user, let now): heard(user, in: conversation, typing: now)
        case .friendCode(let username, let friends):
            friendNews = friends ? "\(username) artık arkadaşın." : "\(username) sana istek gönderdi. Arkadaşlar sekmesinden yanıtlayabilirsin."
        case .ringing(let calls): GroupCalls.shared.ringing(calls)
        case .settled(let id, let reason): GroupCalls.shared.settled(id, reason)
        case .devices: Task { await checkOwnDevices() }
        case .signedOut, .deviceRemoved:
            if case .deviceRemoved = update { isRemoved = true }
            me = nil
            forgetPeople()
            ownDeviceWaiting = false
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
            Task { try? await loadFriends() }
            Task { await Avatars.shared.load() }
        case .changed(let waiting):
            blocked.formUnion(waiting)
            revision += 1
        }
    }
}
