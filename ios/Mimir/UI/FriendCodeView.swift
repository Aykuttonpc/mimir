import SwiftUI

/// Tek kullanımlık QR ya da bağlantı üretir.
struct FriendCodeView: View {
    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var code: FriendCode?
    @State private var error: String?
    @State private var busy = false

    var body: some View {
        NavigationStack {
            MimirList {
                Section {
                    Button("QR göster", systemImage: "qrcode") { create(faceToFace: true) }
                    Button("Bağlantı oluştur", systemImage: "link") { create(faceToFace: false) }
                    ErrorText(message: error)
                } footer: {
                    Text("Yan yanaysanız QR'ı okutun, hemen arkadaş olursunuz. Uzaktaysa bağlantı gönder; kullanınca sana istek düşer.")
                }
                .disabled(busy)
                if let code { result(code) }
            }
            .navigationTitle("Arkadaş çağır")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Bitti") { dismiss() } } }
        }
    }

    private func result(_ code: FriendCode) -> some View {
        Section {
            if !code.qr.isEmpty {
                QRPicture(rows: code.qr)
                    .frame(width: 240, height: 240)
                    .frame(maxWidth: .infinity)
            } else if let url = URL(string: code.url) {
                Text(code.url).font(.footnote.monospaced()).textSelection(.enabled)
                ShareLink("Bağlantıyı paylaş", item: url)
            }
        } footer: {
            Text(code.qr.isEmpty ? "Tek kullanımlık, 24 saat geçerli."
                : "Tek kullanımlık, 5 dakika geçerli. Yenisini üretince bu geçersiz olur.")
        }
    }

    private func create(faceToFace: Bool) {
        Task {
            busy = true
            defer { busy = false }
            do {
                code = try await session.core.call("createFriendCode", ["faceToFace": faceToFace])
                error = nil
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}

/// Her temada beyaz zeminde siyahtır; yoksa telefonlar okuyamaz.
private struct QRPicture: View {
    let rows: [String]
    private static let quiet = 4

    var body: some View {
        Canvas { context, size in
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(.white))
            let cell = min(size.width, size.height) / CGFloat(rows.count + 2 * Self.quiet)
            var dark = Path()
            for (y, row) in rows.enumerated() {
                for (x, value) in row.enumerated() where value == "1" {
                    dark.addRect(CGRect(x: CGFloat(x + Self.quiet) * cell, y: CGFloat(y + Self.quiet) * cell, width: cell, height: cell))
                }
            }
            context.fill(dark, with: .color(.black), style: FillStyle(antialiased: false))
        }
        .accessibilityLabel("Arkadaşlık QR kodu")
        .accessibilityAddTraits(.isImage)
    }
}
