import Foundation

struct APIError: LocalizedError {
    let status: Int
    let key: String?

    var errorDescription: String? {
        if let key { return "\(key) (\(status))" }
        return "Sunucu hatası (\(status))"
    }
}

/// Mimir REST istemcisi. Token'ı ve yenilemeyi Session sağlar.
final class APIClient {
    static let baseURL = URL(string: "https://aykutonpc.com/mimir/")!

    var accessToken: () -> String? = { nil }
    /// 401 sonrası çağrılır; yenileme başarılıysa istek bir kez tekrarlanır.
    var refresh: () async -> Bool = { false }

    private let urlSession = URLSession(configuration: .ephemeral)
    private let encoder = JSONEncoder()
    private let decoder = JSONDecoder()

    func get<T: Decodable>(_ path: String, query: [String: String] = [:], auth: Bool = true) async throws -> T {
        let data = try await raw("GET", path, query: query, body: nil, auth: auth)
        return try decoder.decode(T.self, from: data)
    }

    func post<T: Decodable>(_ path: String, body: (any Encodable)? = nil, auth: Bool = true) async throws -> T {
        let data = try await raw("POST", path, query: [:], body: body, auth: auth)
        return try decoder.decode(T.self, from: data)
    }

    func send(_ method: String, _ path: String, body: (any Encodable)? = nil, auth: Bool = true) async throws {
        _ = try await raw(method, path, query: [:], body: body, auth: auth)
    }

    private func raw(
        _ method: String,
        _ path: String,
        query: [String: String],
        body: (any Encodable)?,
        auth: Bool,
        isRetry: Bool = false
    ) async throws -> Data {
        var components = URLComponents(url: Self.baseURL.appendingPathComponent(path), resolvingAgainstBaseURL: false)!
        if !query.isEmpty {
            components.queryItems = query.map { URLQueryItem(name: $0.key, value: $0.value) }
        }
        var request = URLRequest(url: components.url!)
        request.httpMethod = method
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue(Self.appVersion, forHTTPHeaderField: "X-App-Version")
        request.setValue("ios", forHTTPHeaderField: "X-App-Platform")
        if auth, let token = accessToken() {
            request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        if let body {
            request.httpBody = try encoder.encode(body)
        }

        let (data, response) = try await urlSession.data(for: request)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0

        if status == 401, auth, !isRetry, await refresh() {
            return try await raw(method, path, query: query, body: body, auth: auth, isRetry: true)
        }
        guard (200..<300).contains(status) else {
            let key = (try? decoder.decode(ApiErrorBody.self, from: data))?.error
            throw APIError(status: status, key: key)
        }
        return data
    }

    private static let appVersion: String =
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0.0.0"
}
