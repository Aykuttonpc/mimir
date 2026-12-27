import SwiftUI

struct PasswordView: View {
    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var current = ""
    @State private var next = ""
    @State private var again = ""
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        MimirList {
            Section {
                SecureField("Şu anki parolan", text: $current).textContentType(.password)
                SecureField("Yeni parola", text: $next).textContentType(.newPassword)
                SecureField("Yeni parola, tekrar", text: $again).textContentType(.newPassword)
            } footer: {
                Text("En az 8 karakter. Diğer cihazların yeni parolayla yeniden giriş yapmalı.")
            }
            ErrorText(message: error)
            Button("Değiştir") { Task { await change() } }
                .buttonStyle(PrimaryButton())
                .listRowInsets(EdgeInsets())
                .disabled(busy || current.isEmpty || next.count < 8)
        }
        .navigationTitle("Parola değiştir")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func change() async {
        guard next == again else { error = "Yeni parolalar aynı değil."; return }
        busy = true
        defer { busy = false }
        do {
            try await session.core.run("changePassword", ["current": current, "new": next])
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
