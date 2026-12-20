import Foundation

@MainActor
final class Session: ObservableObject {
    @Published private(set) var me: MeDto?
    @Published private(set) var isRestoring = true

    let api = APIClient()

    private var tokens: AuthResponse?
    private var refreshTask: Task<Bool, Never>?
    private static let tokenAccount = "tokens"

    init() {
        api.accessToken = { [weak self] in self?.currentAccessToken }
        api.refresh = { [weak self] in await self?.refreshTokens() ?? false }
    }

    // APIClient ana aktör dışından okur; değer yalnızca ana aktörde yazılır.
    private nonisolated(unsafe) var currentAccessToken: String?

    func restore() async {
        defer { isRestoring = false }
        guard let data = Keychain.load(Self.tokenAccount),
              let saved = try? JSONDecoder().decode(AuthResponse.self, from: data) else { return }
        setTokens(saved)
        await loadMe()
    }

    func login(usernameOrEmail: String, password: String) async throws {
        let auth: AuthResponse = try await api.post(
            "api/auth/login",
            body: LoginRequest(usernameOrEmail: usernameOrEmail, password: password),
            auth: false
        )
        setTokens(auth)
        me = try await api.get("api/me")
    }

    func register(_ request: RegisterRequest) async throws -> RegisterResponse {
        try await api.post("api/auth/register", body: request, auth: false)
    }

    func logout() async {
        if let refreshToken = tokens?.refreshToken {
            try? await api.send("POST", "api/auth/logout", body: RefreshRequest(refreshToken: refreshToken), auth: false)
        }
        clear()
    }

    private func loadMe() async {
        do {
            me = try await api.get("api/me")
        } catch let error as APIError where error.status == 401 {
            clear()
        } catch {
            // Ağ yokken oturumu düşürme; kullanıcı yeniden deneyebilir.
        }
    }

    private func refreshTokens() async -> Bool {
        if let running = refreshTask { return await running.value }
        guard let refreshToken = tokens?.refreshToken else { return false }

        let task = Task<Bool, Never> { [api] in
            do {
                let auth: AuthResponse = try await api.post(
                    "api/auth/refresh",
                    body: RefreshRequest(refreshToken: refreshToken),
                    auth: false
                )
                self.setTokens(auth)
                return true
            } catch let error as APIError where error.status == 400 || error.status == 401 {
                self.clear()
                return false
            } catch {
                return false
            }
        }
        refreshTask = task
        let result = await task.value
        refreshTask = nil
        return result
    }

    private func setTokens(_ auth: AuthResponse) {
        tokens = auth
        currentAccessToken = auth.accessToken
        if let data = try? JSONEncoder().encode(auth) {
            Keychain.save(data, account: Self.tokenAccount)
        }
    }

    private func clear() {
        tokens = nil
        currentAccessToken = nil
        me = nil
        Keychain.delete(Self.tokenAccount)
    }
}
