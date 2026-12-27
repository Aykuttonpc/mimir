import SwiftUI

struct DeleteAccountView: View {
    @EnvironmentObject private var session: Session
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        MimirList {
            Section {
                Text("Profilin, arkadaşların, ders ve odak kayıtların, teslim edilmemiş mesajların ve bu iPhone'daki bütün sohbetler silinir. Gruplardan çıkarsın; sahibi olduğun grup başka bir üyeye geçer.")
            } header: {
                Text("Bu işlem geri alınamaz")
            } footer: {
                Text("Karşındakilerin cihazına ulaşmış mesajlar onlarda kalır; adın yerine “Silinmiş hesap” yazar. Sunucunun yedeklerindeki eski kayıtlar, yedekler yenilendikçe silinir.")
            }
            Section {
                SecureField("Parolan", text: $password).textContentType(.password)
            }
            ErrorText(message: error)
            Section {
                Button(busy ? "Siliniyor…" : "Hesabımı kalıcı olarak sil", role: .destructive) { Task { await erase() } }
                    .foregroundStyle(Theme.error)
                    .disabled(busy || password.isEmpty)
            }
        }
        .navigationTitle("Hesabı sil")
        .navigationBarTitleDisplayMode(.inline)
    }

    private func erase() async {
        busy = true
        defer { busy = false }
        do {
            try await session.deleteAccount(password: password)
        } catch {
            self.error = error.localizedDescription
        }
    }
}
