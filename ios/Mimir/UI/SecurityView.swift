import SwiftUI

/// Karşı tarafın cihazları ve iki kişinin karşılaştıracağı güvenlik kodu.
struct SecurityView: View {
    let peer: String
    let title: String

    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var view: Security?
    @State private var error: String?
    @State private var isBusy = false

    var body: some View {
        NavigationStack {
            MimirList {
                ErrorText(message: error)
                if let view {
                    Section {
                        if let code = view.safetyNumber {
                            Text(code).font(.body.monospaced()).textSelection(.enabled)
                        } else {
                            Text("Karşı tarafın şifreli mesaj alabilen bir cihazı yok.")
                        }
                    } footer: {
                        if view.safetyNumber != nil {
                            Text("Bu kodu yüz yüze ya da telefonda karşılaştırın. İki tarafta aynıysa araya kimse girmemiştir.")
                        }
                    }
                    if !view.devices.isEmpty {
                        Section("Cihazlar") {
                            ForEach(view.devices) { device in
                                LabeledContent(device.label, value: device.trusted ? "Güveniliyor" : "Onay bekliyor")
                            }
                        }
                    }
                    let pending = view.devices.filter { !$0.trusted }.map(\.curve25519)
                    if !pending.isEmpty {
                        Button(pending.count > 1 ? "Kod aynı, cihazlara güven" : "Kod aynı, cihaza güven") {
                            Task { await trust(pending) }
                        }
                        .disabled(isBusy)
                    }
                } else if error == nil {
                    ProgressView()
                }
            }
            .navigationTitle("\(title) ile güvenlik")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("Kapat") { dismiss() } }
            .task { await load() }
        }
    }

    private func load() async {
        do {
            view = try await session.core.call("security", ["userId": peer])
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func trust(_ curves: [String]) async {
        isBusy = true
        defer { isBusy = false }
        do {
            try await session.core.run("trustDevices", ["userId": peer, "curves": curves])
            session.approved(peer)
            // Onayı bekleyen mesajlar kuyrukta durur; şimdi çekilir.
            try? await session.core.run("sync")
            session.changed()
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
