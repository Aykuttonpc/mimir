import Foundation

struct APIError: LocalizedError {
    let status: Int
    let key: String?

    var errorDescription: String? {
        switch key {
        case "invalid_or_expired_invitation": return "Davet kodu geçersiz ya da süresi dolmuş."
        case "registration_failed": return "Bu e-posta ya da kullanıcı adı kullanılıyor."
        case let key?: return "\(key) (\(status))"
        case nil where status == 400: return "Bilgilerden biri kabul edilmedi. Alanları kontrol et."
        case nil: return "Sunucu hatası (\(status))"
        }
    }
}

/// Oturum açmadan önceki tek istek kayıttır; gerisini ortak çekirdek yürütür.
enum APIClient {
    static let baseURL = URL(string: "https://aykutonpc.com/mimir/")!

    static func register(_ body: RegisterRequest) async throws -> RegisterResponse {
        var request = URLRequest(url: baseURL.appendingPathComponent("api/auth/register"))
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue(appVersion, forHTTPHeaderField: "X-App-Version")
        request.setValue("ios", forHTTPHeaderField: "X-App-Platform")
        request.httpBody = try JSONEncoder().encode(body)
        let (data, response) = try await URLSession(configuration: .ephemeral).data(for: request)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard (200..<300).contains(status) else {
            throw APIError(status: status, key: (try? JSONDecoder().decode(ApiErrorBody.self, from: data))?.error)
        }
        return try JSONDecoder().decode(RegisterResponse.self, from: data)
    }

    private static let appVersion: String =
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0.0.0"
}
