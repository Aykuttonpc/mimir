import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var session: Session

    var body: some View {
        NavigationStack {
            Form {
                if let me = session.me {
                    Section("Hesap") {
                        LabeledContent("Kullanıcı adı", value: me.username)
                        LabeledContent("E-posta", value: me.email)
                    }
                }
                Section {
                    Button("Çıkış yap", role: .destructive) {
                        Task { await session.logout() }
                    }
                }
            }
            .navigationTitle("Ayarlar")
        }
    }
}
