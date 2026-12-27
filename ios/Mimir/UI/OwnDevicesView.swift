import SwiftUI

/// Öbür cihazımın onayı. İki cihazda da aynı ekran, aynı kod ve tek dokunuş vardır.
struct OwnDevicesView: View {
    static let removal = "Cihaz hesabından çıkarılır, oturumu kapanır ve şifreli gruplarının anahtarı yenilenir. O cihaz aynı kayıtla geri dönemez."

    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var devices: [Device]?
    @State private var error: String?
    @State private var approved: String?
    @State private var removing: Device?
    @State private var isBusy = false

    private var waiting: [Device] { (devices ?? []).filter { !$0.trusted && !$0.thisDevice } }

    var body: some View {
        NavigationStack {
            MimirList {
                ErrorText(message: error)
                if devices == nil {
                    if error == nil { ProgressView() }
                } else if waiting.isEmpty {
                    if let approved {
                        Text("\(approved) onaylandı. Öbür cihazında da bu kodu onayladıysan mesajların ikisine birden gelir; onaylamadıysan orada da \"İncele\"ye dokun.")
                    } else {
                        Text("Onay bekleyen cihazın yok.")
                    }
                } else {
                    Text("Öbür cihazında da Mimir'i aç. Orada aynı kod görünüyorsa iki cihazda da onayla.")
                    ForEach(waiting) { device in section(device) }
                    Text("Öbür cihazında kod görünmüyorsa oradaki Mimir'i güncelle. Tanımadığın cihazı kaldır ve parolanı değiştir.")
                        .font(.footnote)
                        .foregroundStyle(Theme.quiet)
                }
            }
            .disabled(isBusy)
            .navigationTitle("Bu cihaz senin mi?")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("Kapat") { dismiss() } }
            .task { await load() }
            .confirmationDialog(Self.removal, isPresented: $removing.isPresent(), titleVisibility: .visible,
                                presenting: removing) { device in
                Button("\(device.label) cihazını kaldır", role: .destructive) {
                    perform("removeOwnDevice", ["deviceId": device.deviceId])
                }
            }
        }
    }

    private func section(_ device: Device) -> some View {
        Section(device.label) {
            if let code = device.code {
                Text(code).font(.title3.monospaced()).textSelection(.enabled)
            }
            Button("Kodlar aynı, onayla") {
                perform("approveOwnDevice", ["deviceId": device.deviceId, "curve25519": device.curve25519],
                        approving: device.label)
            }
            .disabled(device.code == nil)
            Button("Bu cihaz benim değil, kaldır", role: .destructive) { removing = device }
                .foregroundStyle(Theme.error)
        }
    }

    private func perform(_ command: String, _ args: [String: Any], approving label: String? = nil) {
        Task {
            isBusy = true
            defer { isBusy = false }
            do {
                try await session.core.run(command, args)
                if let label {
                    approved = label
                    if let me = session.me?.id { session.approved(me) }
                    // Onayı bekleyen mesajlar kuyrukta durur; şimdi çekilir.
                    try? await session.core.run("sync")
                    session.changed()
                }
                await load()
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    private func load() async {
        guard let id = session.me?.id else { return }
        do {
            let view: Security = try await session.core.call("security", ["userId": id])
            devices = view.devices
            error = nil
        } catch is CancellationError {
        } catch {
            self.error = error.localizedDescription
        }
        await session.checkOwnDevices()
    }
}

/// Onay bekleyen cihaz hangi sekmede olunursa olunsun görünür.
struct OwnDeviceBar: View {
    let review: () -> Void

    var body: some View {
        HStack {
            Text("Hesabında onayını bekleyen bir cihaz var. O cihaz senin mesajlarını şimdilik alamıyor.")
                .font(.footnote)
            Spacer()
            Button("İncele", action: review).buttonStyle(OutlineButton())
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .foregroundStyle(Theme.warnText)
        .background(Theme.warnBg)
    }
}

extension Binding {
    /// Seçili öğeye bağlı onay penceresi için: pencere kapanınca seçim de kalkar.
    func isPresent<Item>() -> Binding<Bool> where Value == Item? {
        Binding<Bool>(get: { wrappedValue != nil }, set: { if !$0 { wrappedValue = nil } })
    }
}
