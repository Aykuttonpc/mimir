import ImageIO
import PhotosUI
import SwiftUI

/// Fotoğrafı küçültüp yeniden kodlar; konum ve öteki bilgiler yeni dosyaya geçmez.
enum PhotoCoder {
    static let maxSide = 2048
    static let maxBytes = 2 * 1024 * 1024
    private static let maxPixels = 120_000_000

    static func shrink(_ data: Data) -> Data? {
        var side = maxSide
        while side >= 512 {
            guard let image = decode(data, side: side) else { return nil }
            for quality in [0.85, 0.72, 0.58] {
                if let jpeg = flatten(image).jpegData(compressionQuality: quality), jpeg.count <= maxBytes { return jpeg }
            }
            side /= 2
        }
        return nil
    }

    /// Boyut, piksel belleğe açılmadan denetlenir; yön bilgisi uygulanır.
    static func decode(_ data: Data, side: Int) -> UIImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
              let facts = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = facts[kCGImagePropertyPixelWidth] as? Int,
              let height = facts[kCGImagePropertyPixelHeight] as? Int,
              width > 0, height > 0, width <= maxPixels / height else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: side,
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary).map { UIImage(cgImage: $0) }
    }

    /// Renk bilgisi dosyadan atıldığı için pikseller standart renk uzayına çevrilir; saydam yerler beyaz olur.
    private static func flatten(_ image: UIImage) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        format.preferredRange = .standard
        return UIGraphicsImageRenderer(size: image.size, format: format).image { context in
            UIColor.white.setFill()
            context.fill(CGRect(origin: .zero, size: image.size))
            image.draw(at: .zero)
        }
    }
}

enum PhotoLoader {
    private static let previews: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.countLimit = 40
        return cache
    }()

    static func cached(_ id: String) -> UIImage? { previews.object(forKey: id as NSString) }

    static func load(_ id: String, side: Int, from core: Core) async throws -> UIImage {
        let text: String = try await core.call("photo", ["id": id])
        let image = await Task.detached(priority: .userInitiated) {
            Data(base64Encoded: text).flatMap { PhotoCoder.decode($0, side: side) }
        }.value
        guard let image else { throw CoreError(code: "gone", message: "Fotoğraf açılamadı.") }
        return image
    }

    static func preview(_ id: String, from core: Core) async throws -> UIImage {
        if let image = cached(id) { return image }
        let image = try await load(id, side: 900, from: core)
        previews.setObject(image, forKey: id as NSString)
        return image
    }
}

struct PhotoBubble: View {
    let message: Message
    let photo: MessagePhoto

    @EnvironmentObject private var session: Session
    @State private var image: UIImage?
    @State private var problem: String?
    @State private var gone = false
    @State private var attempt = 0
    @State private var opened = false

    var body: some View {
        Button {
            if image != nil { opened = true } else if problem != nil, !gone { problem = nil; attempt += 1 }
        } label: {
            ZStack {
                Theme.raised
                if let image {
                    Image(uiImage: image).resizable().scaledToFill()
                } else if let problem {
                    Text(problem).font(.footnote).foregroundStyle(Theme.quiet).multilineTextAlignment(.center).padding(8)
                } else {
                    ProgressView()
                }
            }
            .frame(width: size.width, height: size.height)
            .clipShape(RoundedRectangle(cornerRadius: Theme.card))
            .contentShape(RoundedRectangle(cornerRadius: Theme.card))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityHint(image != nil ? "Tam ekran açar" : "")
        .task(id: attempt) { await load() }
        .fullScreenCover(isPresented: $opened) { PhotoViewer(id: message.id, preview: image) }
    }

    private var label: String {
        let name = message.mine ? "Gönderdiğin fotoğraf" : "Gelen fotoğraf"
        if let problem { return "\(name). \(problem)" }
        return image == nil ? "\(name), yükleniyor" : name
    }

    private var size: CGSize {
        let width = CGFloat(max(photo.width, 1)), height = CGFloat(max(photo.height, 1))
        let scale = min(1, 240 / width, 300 / height)
        return CGSize(width: max(72, width * scale), height: max(48, height * scale))
    }

    private func load() async {
        guard image == nil else { return }
        do {
            image = try await PhotoLoader.preview(message.id, from: session.core)
        } catch {
            guard !Task.isCancelled else { return }
            gone = (error as? CoreError)?.code == "gone"
            problem = gone ? "Fotoğraf artık açılamıyor." : "Fotoğraf inmedi. Yeniden dene"
        }
    }
}

private struct PhotoViewer: View {
    let id: String
    let preview: UIImage?

    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var full: UIImage?

    var body: some View {
        ZStack(alignment: .topTrailing) {
            Color.black.ignoresSafeArea()
            if let image = full ?? preview {
                Image(uiImage: image)
                    .resizable()
                    .scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .accessibilityLabel("Fotoğraf")
            }
            Button { dismiss() } label: {
                Image(systemName: "xmark")
                    .font(.headline)
                    .foregroundStyle(Color.white)
                    .frame(width: 44, height: 44)
                    .background(Color.black.opacity(0.6), in: Circle())
            }
            .accessibilityLabel("Kapat")
            .padding()
        }
        .task {
            if let core = try? session.core { full = try? await PhotoLoader.load(id, side: PhotoCoder.maxSide, from: core) }
        }
    }
}

/// Seçilen fotoğrafı küçültür, önizletir ve onaylanınca gönderir.
struct PhotoDraft: View {
    let item: PhotosPickerItem
    let title: String
    /// Fotoğraf cihaza kaydedilince döner; yükleme arkada sürer.
    let send: (Data) async throws -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var ready: (data: Data, image: UIImage)?
    @State private var problem: String?
    @State private var isSending = false

    var body: some View {
        NavigationStack {
            VStack(spacing: 16) {
                if let ready {
                    Image(uiImage: ready.image)
                        .resizable()
                        .scaledToFit()
                        .clipShape(RoundedRectangle(cornerRadius: 14))
                        .accessibilityLabel("Göndereceğin fotoğraf")
                    Text(title).font(.footnote).foregroundStyle(Theme.quiet)
                } else if problem == nil {
                    ProgressView("Fotoğraf hazırlanıyor…")
                }
                ErrorText(message: problem)
            }
            .padding()
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Theme.bg.ignoresSafeArea())
            .navigationTitle("Fotoğraf gönder")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Vazgeç") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Gönder") { submit() }.disabled(ready == nil || isSending)
                }
            }
        }
        .interactiveDismissDisabled(isSending)
        .task { await prepare() }
    }

    private func prepare() async {
        guard ready == nil else { return }
        do {
            guard let original = try await item.loadTransferable(type: Data.self) else {
                problem = "Bu fotoğraf açılamadı."
                return
            }
            let jpeg = await Task.detached(priority: .userInitiated) { PhotoCoder.shrink(original) }.value
            guard let jpeg, let image = PhotoCoder.decode(jpeg, side: 1200) else {
                problem = "Bu fotoğraf açılamadı."
                return
            }
            ready = (jpeg, image)
        } catch {
            problem = "Fotoğraf alınamadı. Bağlantını denetleyip yeniden seç."
        }
    }

    private func submit() {
        guard let ready, !isSending else { return }
        isSending = true
        problem = nil
        Task {
            do {
                try await send(ready.data)
                dismiss()
            } catch {
                problem = error.localizedDescription
                isSending = false
            }
        }
    }
}
