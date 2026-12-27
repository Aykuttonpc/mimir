import Foundation
import MimirCore

struct CoreError: LocalizedError, Decodable {
    let code: String
    let message: String
    var errorDescription: String? { message }
}

enum CoreUpdate {
    case online, signedOut, friends, upgradeRequired
    /// Hesabın başka bir cihazı bunu kaldırdı; kayıt yerinde durur.
    case deviceRemoved
    /// Hesabın cihazları değişti.
    case devices
    case offline(String)
    case changed(blocked: [String])
    case typing(conversationId: String, userId: String, typing: Bool)
    /// Ürettiğin QR ya da bağlantı kullanıldı; `friends` değilse istek yanıtını bekliyor.
    case friendCode(username: String, friends: Bool)
    /// Pomodoro odası; içeriğini odayı çizen sayfa okur.
    case room(String)
    /// Bir sohbetin aramasındakiler değişti ya da aramadaki birinden sinyal geldi.
    case call(String)
    /// Bu hesabı şu anda çaldıran aramaların tamamı; boşsa zil susar.
    case ringing([RingingCall])
    /// Birebir arama yanıtlandı ya da kapandı.
    case settled(conversationId: String, reason: String)
}

/// PC sürümüyle ortak Rust çekirdeği: ağ, şifreleme ve cihazdaki şifreli kayıt.
final class Core: @unchecked Sendable {
    /// C geri çağrısı bağlam taşıyamadığı için alıcı burada durur; açılıştan önce bir kez atanır.
    nonisolated(unsafe) static var onUpdate: (CoreUpdate) -> Void = { _ in }

    private static let keyAccount = "store-key"
    private let handle: OpaquePointer
    private let queue = DispatchQueue(label: "mimir.core", qos: .userInitiated, attributes: .concurrent)

    private static func fileURL() throws -> URL {
        var directory = try FileManager.default
            .url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
            .appendingPathComponent("Mimir", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        // Anahtar bu cihazdan çıkmaz; yedekten dönen kayıt açılamazdı.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try directory.setResourceValues(values)
        return directory.appendingPathComponent("mimir.db")
    }

    private static func key(for file: URL) throws -> Data {
        if let key = Keychain.load(keyAccount), key.count == 32 { return key }
        // Eski kaydın üstüne yeni anahtarla yazmak onu sessizce kullanılmaz ederdi.
        guard !FileManager.default.fileExists(atPath: file.path) else {
            throw CoreError(code: "startup", message: "Mesajların anahtarı bu cihazda bulunamadı.")
        }
        var bytes = [UInt8](repeating: 0, count: 32)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else {
            throw CoreError(code: "startup", message: "Güvenli anahtar üretilemedi.")
        }
        let key = Data(bytes)
        Keychain.save(key, account: keyAccount)
        guard Keychain.load(keyAccount) == key else {
            throw CoreError(code: "startup", message: "Anahtar, Anahtar Zinciri'ne yazılamadı.")
        }
        return key
    }

    convenience init() throws {
        let file = try Self.fileURL()
        try self.init(file: file, key: try Self.key(for: file), server: APIClient.baseURL)
    }

    init(file: URL, key: Data, server: URL) throws {
        var opened: OpaquePointer?
        let failure = mimir_open(server.absoluteString, file.path, [UInt8](key), { json in
            guard let json else { return }
            Core.receive(Data(bytes: json, count: strlen(json)))
        }, &opened)
        if let failure {
            defer { mimir_free(failure) }
            throw CoreError(code: "startup", message: String(cString: failure))
        }
        guard let opened else { throw CoreError(code: "startup", message: "Kayıt açılamadı.") }
        handle = opened
    }

    /// Yalnızca kayıt açılamadığında: çalışan bir oturumun yolu çıkış yapmaktır.
    static func erase() throws {
        let file = try fileURL()
        for suffix in ["", "-wal", "-shm"] where FileManager.default.fileExists(atPath: file.path + suffix) {
            try FileManager.default.removeItem(atPath: file.path + suffix)
        }
        Keychain.delete(keyAccount)
    }

    private struct Reply<T: Decodable>: Decodable {
        let ok: T?
        let error: CoreError?
    }

    /// Yanıt `{"ok":…}` ya da `{"error":…}` metnidir.
    func raw(_ command: String, _ body: String) async -> String {
        await withCheckedContinuation { done in
            queue.async { [handle] in
                guard let text = mimir_call(handle, command, body) else {
                    return done.resume(returning: #"{"error":{"code":"other","message":"Beklenmeyen boş yanıt."}}"#)
                }
                defer { mimir_free(text) }
                done.resume(returning: String(cString: text))
            }
        }
    }

    /// Beklemeyen komutlar (`callStart`, `callEvent`) için: ağa da kayda da dokunmazlar, sıraları korunur.
    func now<T: Decodable>(_ command: String, _ args: [String: Any]) throws -> T? {
        let body = String(decoding: try JSONSerialization.data(withJSONObject: args), as: UTF8.self)
        guard let text = mimir_call(handle, command, body) else { return nil }
        defer { mimir_free(text) }
        return try Self.unwrap(String(cString: text))
    }

    /// Çekirdeğin `null` yanıtı nil olur.
    func query<T: Decodable>(_ command: String, _ args: [String: Any] = [:]) async throws -> T? {
        let body = String(decoding: try JSONSerialization.data(withJSONObject: args), as: UTF8.self)
        return try Self.unwrap(await raw(command, body))
    }

    private static func unwrap<T: Decodable>(_ text: String) throws -> T? {
        let reply = try JSONDecoder().decode(Reply<T>.self, from: Data(text.utf8))
        if let error = reply.error { throw error }
        return reply.ok
    }

    func call<T: Decodable>(_ command: String, _ args: [String: Any] = [:]) async throws -> T {
        guard let value: T = try await query(command, args) else {
            throw CoreError(code: "other", message: "Beklenmeyen boş yanıt.")
        }
        return value
    }

    func run(_ command: String, _ args: [String: Any] = [:]) async throws {
        let _: AnyValue? = try await query(command, args)
    }

    /// Sonucu kullanılmayan komutların her türden yanıtını kabul eder.
    struct AnyValue: Decodable {
        init(from decoder: Decoder) throws {}
    }

    private static func receive(_ data: Data) {
        struct Raw: Decodable {
            let type: String
            let message: String?
            let blocked: [String]?
            let conversationId: String?
            let userId: String?
            let typing: Bool?
            let username: String?
            let friends: Bool?
            let calls: [RingingCall]?
            let reason: String?
        }
        guard let raw = try? JSONDecoder().decode(Raw.self, from: data) else { return }
        switch raw.type {
        case "online": onUpdate(.online)
        case "offline": onUpdate(.offline(raw.message ?? "Bağlantı yok"))
        case "signedOut": onUpdate(.signedOut)
        case "deviceRemoved": onUpdate(.deviceRemoved)
        case "devices": onUpdate(.devices)
        case "friends": onUpdate(.friends)
        case "typing":
            guard let conversation = raw.conversationId, let user = raw.userId else { return }
            onUpdate(.typing(conversationId: conversation, userId: user, typing: raw.typing ?? false))
        case "friendCode": onUpdate(.friendCode(username: raw.username ?? "", friends: raw.friends ?? false))
        case "upgradeRequired": onUpdate(.upgradeRequired)
        case "changed": onUpdate(.changed(blocked: raw.blocked ?? []))
        case "room", "cheer", "notice": onUpdate(.room(String(decoding: data, as: UTF8.self)))
        case "call", "signal": onUpdate(.call(String(decoding: data, as: UTF8.self)))
        case "ringing": onUpdate(.ringing(raw.calls ?? []))
        case "settled":
            if let id = raw.conversationId { onUpdate(.settled(conversationId: id, reason: raw.reason ?? "")) }
        default: break
        }
    }
}
