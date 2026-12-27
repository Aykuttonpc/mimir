import PhotosUI
import SwiftUI

/// Profil fotoğrafları, kullanıcı adına göre. Adlar sunucuda tektir.
@MainActor
final class Avatars: ObservableObject {
    static let shared = Avatars()

    struct Entry: Decodable {
        let username: String
        let version: String
        let jpeg: Data
    }

    @Published private(set) var images: [String: UIImage] = [:]
    private var versions: [String: String] = [:]
    private var core: Core?

    func bind(core: Core) {
        self.core = core
        Task {
            // Önce telefonda saklananlar; ekran bağlantıyı beklemez.
            await load(refresh: false)
            await load()
        }
    }

    func forget() {
        core = nil
        images = [:]
        versions = [:]
    }

    func load(refresh: Bool = true) async {
        guard let core, let all: [Entry] = try? await core.call("avatars", ["refresh": refresh]) else { return }
        // Yanıt gelene dek çıkış yapılmış olabilir.
        guard self.core != nil else { return }
        var fresh: [String: UIImage] = [:]
        for entry in all {
            fresh[entry.username] = versions[entry.username] == entry.version ? images[entry.username] : UIImage(data: entry.jpeg)
        }
        images = fresh
        versions = Dictionary(all.map { ($0.username, $0.version) }) { $1 }
    }

    func set(_ picked: Data) async throws {
        guard let core else { return }
        guard let jpeg = Self.small(picked) else { throw CoreError(code: "image", message: "Bu dosya bir resim olarak açılamadı.") }
        try await core.run("setAvatar", ["jpeg": jpeg.base64EncodedString()])
        await load()
    }

    func remove() async throws {
        try await core?.run("removeAvatar")
        await load()
    }

    /// Ortadan 256×256 kare. Yeniden çizildiği için çekim yeri gibi bilgiler telefondan çıkmaz.
    private static func small(_ data: Data) -> Data? {
        guard let image = UIImage(data: data), image.size.width > 0, image.size.height > 0 else { return nil }
        let side = CGFloat(256)
        let scale = side / min(image.size.width, image.size.height)
        let size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        return UIGraphicsImageRenderer(size: CGSize(width: side, height: side), format: format).jpegData(withCompressionQuality: 0.85) { context in
            UIColor.white.setFill()
            context.fill(CGRect(x: 0, y: 0, width: side, height: side))
            image.draw(in: CGRect(x: (side - size.width) / 2, y: (side - size.height) / 2, width: size.width, height: size.height))
        }
    }
}

/// Fotoğraf, yoksa adın baş harfi. Ad yanında yazdığı için ekran okuyucuya söylenmez.
struct AvatarView: View {
    let name: String
    var size: CGFloat = 40
    /// Birinin adını taşıyan grup onun fotoğrafıyla görünmesin.
    var group = false
    @ObservedObject private var avatars = Avatars.shared

    var body: some View {
        Group {
            if !group, let image = avatars.images[name] {
                Image(uiImage: image).resizable().scaledToFill()
            } else {
                Text(name.prefix(1).uppercased(with: Locale(identifier: "tr_TR")))
                    .font(.system(size: size * 0.42, weight: .semibold, design: .serif))
                    .foregroundStyle(.white)
                    .frame(width: size, height: size)
                    .background(Theme.avatar(name))
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .accessibilityHidden(true)
    }
}

/// Ayarların başındaki profil: fotoğraf ve ad.
struct ProfileHeader: View {
    let name: String
    @ObservedObject private var avatars = Avatars.shared
    @State private var picked: PhotosPickerItem?
    @State private var error: String?
    @State private var busy = false

    var body: some View {
        HStack(spacing: 16) {
            AvatarView(name: name, size: 76)
            VStack(alignment: .leading, spacing: 8) {
                Text(name).font(.mimirTitle).foregroundStyle(Theme.text)
                HStack {
                    PhotosPicker(avatars.images[name] == nil ? "Fotoğraf seç" : "Değiştir", selection: $picked, matching: .images)
                    if avatars.images[name] != nil {
                        Button("Kaldır", role: .destructive) { perform { try await avatars.remove() } }
                    }
                }
                .buttonStyle(OutlineButton())
                .disabled(busy)
            }
        }
        .padding(.vertical, 6)
        .onChange(of: picked) { _, item in
            guard let item else { return }
            picked = nil
            perform {
                guard let data = try await item.loadTransferable(type: Data.self) else {
                    throw CoreError(code: "image", message: "Fotoğraf okunamadı.")
                }
                try await avatars.set(data)
            }
        }
        ErrorText(message: error)
    }

    private func perform(_ work: @escaping @MainActor () async throws -> Void) {
        Task {
            busy = true
            defer { busy = false }
            do {
                try await work()
                error = nil
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}
