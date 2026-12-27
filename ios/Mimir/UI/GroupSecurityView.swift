import SwiftUI

/// Şifreli grubun durumu (ADR-028): kim okuyabiliyor, kimin onayı bekleniyor, ne zaman açılabilir.
struct GroupSecurityView: View {
    let conversationId: String
    let title: String
    /// Sohbetteki çağrıdan gelindiyse onay penceresi hemen açılır.
    var startsEncrypting = false

    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var view: GroupSecurity?
    @State private var error: String?
    @State private var isBusy = false
    @State private var asksEncrypt = false
    @State private var asksReset = false
    @State private var approving: SecuredMember?

    var body: some View {
        NavigationStack {
            MimirList {
                ErrorText(message: error)
                if let view {
                    Section {
                        Label(view.text, systemImage: view.isSafe ? "lock.fill" : "lock.open")
                            .foregroundStyle(view.isSafe ? Theme.ok : Theme.text)
                    }
                    Section(view.encrypted ? "Mesajları okuyabilenler" : "Üyeler") {
                        ForEach(view.members) { member in row(member, in: view) }
                    }
                    if view.canEncrypt || view.canReset { decisions(view) }
                    Section {} footer: {
                        Text("Grubun adı, üyeleri, mesajların ne zaman ve kimden geldiği, aramada kimlerin olduğu ve Pomodoro odası sunucuya görünür.")
                    }
                } else if error == nil {
                    ProgressView()
                }
            }
            .disabled(isBusy)
            .navigationTitle("Grubun güvenliği")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("Kapat") { dismiss() } }
            .task {
                await load()
                if startsEncrypting, let view, view.canEncrypt, view.waiting.isEmpty { asksEncrypt = true }
            }
            .sheet(item: $approving, onDismiss: { Task { await load() } }) { member in
                // Kendi cihazımda karşılaştırılan, kişi kodu değil iki cihazın ortak kodudur.
                if member.userId == session.me?.id {
                    OwnDevicesView()
                } else {
                    SecurityView(peer: member.userId, title: member.username)
                }
            }
        }
    }

    private func row(_ member: SecuredMember, in view: GroupSecurity) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(member.userId == session.me?.id ? "\(member.username) (sen)" : member.username)
                Text(note(member, in: view)).font(.caption).foregroundStyle(Theme.quiet)
            }
            Spacer()
            if member.needsApproval {
                Button("İncele") { approving = member }.buttonStyle(OutlineButton())
            }
        }
    }

    private func note(_ member: SecuredMember, in view: GroupSecurity) -> String {
        if member.left { return "Gruptan ayrıldı. Sıradaki mesajdan önce anahtar yenilenir." }
        if member.needsApproval {
            return member.userId == session.me?.id ? "Öbür cihazın onayını bekliyor" : "Cihazı onayını bekliyor"
        }
        if member.waiting { return "Uygulamasını güncelleyince katılacak" }
        if view.encrypted {
            return member.devices > 0 ? "Mesajları \(member.devices) cihazda okuyabilir" : "Mesajları henüz okuyamıyor"
        }
        guard let blocker = view.blockers.first(where: { $0.username == member.username }) else { return "Hazır" }
        if let label = blocker.label { return "\(label): uygulama güncellenmeli" }
        return "Henüz hiçbir cihazda oturumu yok"
    }

    private func decisions(_ view: GroupSecurity) -> some View {
        Section {
            if view.canEncrypt {
                Button("Şifrelemeyi aç") { asksEncrypt = true }
                    .disabled(view.members.contains { $0.needsApproval })
                    .confirmationDialog("Grup şu kişilerle şifrelenecek: \(names(view)). Önceki mesajlar şifresiz kalır. Bu geri alınamaz; eski sürüm kullanan cihaz güncellenene kadar bu grupta yazamaz ve okuyamaz.",
                                        isPresented: $asksEncrypt, titleVisibility: .visible) {
                        Button("Şifrelemeyi aç") { decide("encryptGroup") }
                    }
            }
            if view.canReset {
                Button("Şifrelemeyi baştan kur", role: .destructive) { asksReset = true }
                    .foregroundStyle(Theme.error)
                    .confirmationDialog("Grup yeni bir anahtarla kurulur. İçinde olacaklar: \(names(view)). Yalnızca mesajlar açılmıyorsa gerekir; henüz okunmamış mesajlar açılamayabilir.",
                                        isPresented: $asksReset, titleVisibility: .visible) {
                        Button("Baştan kur", role: .destructive) { decide("resetGroup") }
                    }
            }
        }
    }

    private func names(_ view: GroupSecurity) -> String {
        view.members.filter { !$0.left }
            .map { $0.userId == session.me?.id ? "sen" : $0.username }
            .joined(separator: ", ")
    }

    private func decide(_ command: String) {
        Task {
            isBusy = true
            defer { isBusy = false }
            var failure: String?
            do {
                try await session.core.run(command, ["conversationId": conversationId])
            } catch {
                failure = GroupProblem.text(error)
            }
            session.changed()
            await load()
            if let failure { error = failure }
        }
    }

    private func load() async {
        do {
            view = try await session.core.call("groupSecurity", ["conversationId": conversationId])
            error = nil
        } catch is CancellationError {
        } catch {
            self.error = GroupProblem.text(error)
        }
    }
}

/// Çekirdeğin onay ve cihaz hataları birebir sohbete göre yazılıdır; grupta kimin beklendiği söylenir.
enum GroupProblem {
    static func text(_ error: Error) -> String {
        switch (error as? CoreError)?.code {
        case "needsApproval": return "Gruptaki birinin yeni ya da değişmiş bir cihazı var. Önce onu onayla."
        case "noDevices": return "Bu kişinin şifreli mesaj alabilen bir cihazı yok. Uygulamaya girince eklenebilir."
        default: return error.localizedDescription
        }
    }
}

extension GroupSecurity {
    var isSafe: Bool { encrypted && joined }
    var waiting: [SecuredMember] { members.filter(\.needsApproval) }

    /// Sohbetin üstündeki uyarı; her şey yolundaysa nil.
    func warning(me: String?) -> String? {
        if !encrypted { return canEncrypt ? "Bu grup uçtan uca şifreli değil. Bütün üyeler hazır." : nil }
        if !joined { return text }
        guard !waiting.isEmpty else {
            let late = members.filter(\.waiting).map(\.username).joined(separator: ", ")
            return late.isEmpty ? nil : "Uygulamasını güncelleyince katılacak: \(late)."
        }
        let names = waiting.map { $0.userId == me ? "kendi cihazın" : $0.username }.joined(separator: ", ")
        return "Onayını bekleyen cihaz var: \(names). Onaylayana kadar bu gruba yazamayabilirsin, o cihazdan gelenler de bekler."
    }
}
