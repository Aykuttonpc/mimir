import SwiftUI

/// Davet üretme ve üyelik onayı; yetkiyi sunucu denetler.
struct AdminView: View {
    @EnvironmentObject private var session: Session
    @Environment(\.openURL) private var openURL
    @State private var pending: [PendingUser] = []
    @State private var invitations: [Invitation] = []
    @State private var monitor: URL?
    @State private var created: NewInvitation?
    @State private var note = ""
    @State private var days = 7
    @State private var error: String?
    @State private var isBusy = false
    @State private var rejecting: PendingUser?

    var body: some View {
        MimirList {
            ErrorText(message: error)
            Section("Onay bekleyenler (\(pending.count))") {
                if pending.isEmpty {
                    Text("Bekleyen kullanıcı yok.").foregroundStyle(Theme.quiet)
                }
                ForEach(pending) { user in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(user.username)
                        Text(user.email).font(.caption).foregroundStyle(Theme.quiet)
                        HStack {
                            Button("Onayla") { perform("decideUser", ["userId": user.id, "approve": true]) }
                            Button("Reddet", role: .destructive) { rejecting = user }
                        }
                        .buttonStyle(OutlineButton())
                    }
                }
            }
            Section("Yeni davet") {
                TextField("Kimin için? (isteğe bağlı)", text: $note)
                Stepper("\(days) gün geçerli", value: $days, in: 1...30)
                Button("Davet oluştur") { Task { await create() } }
            }
            if let created {
                Section {
                    Text(created.token).font(.footnote.monospaced()).textSelection(.enabled)
                    ShareLink("Paylaş", item: "Mimir davet kodun:\n\(created.token)\n\nUygulamada kayıt ekranına yapıştır.")
                } header: {
                    Text("Davet kodu")
                } footer: {
                    Text("Bu kod yalnızca şimdi görünür.")
                }
            }
            Section("Davetler") {
                ForEach(invitations) { invitation in
                    HStack {
                        VStack(alignment: .leading) {
                            Text(invitation.note ?? "Notsuz davet")
                            Text(status(invitation)).font(.caption).foregroundStyle(Theme.quiet)
                        }
                        Spacer()
                        if invitation.status == "Active" {
                            Button("İptal et", role: .destructive) { perform("revokeInvitation", ["id": invitation.id]) }
                                .buttonStyle(.borderless)
                                .foregroundStyle(Theme.error)
                        }
                    }
                }
            }
            if let monitor {
                Section {
                    Button("Sunucu izlemeyi aç") { openURL(monitor) }
                } footer: {
                    Text("Grafana tarayıcıda açılır, VPN gerekir.")
                }
            }
        }
        .disabled(isBusy)
        .navigationTitle("Yönetim")
        .task { await load() }
        .refreshable { await load() }
        .confirmationDialog("\(rejecting?.username ?? "") hesabını kullanamaz.",
                            isPresented: Binding(get: { rejecting != nil }, set: { if !$0 { rejecting = nil } }),
                            titleVisibility: .visible, presenting: rejecting) { user in
            Button("Reddet", role: .destructive) { perform("decideUser", ["userId": user.id, "approve": false]) }
        }
    }

    private func status(_ invitation: Invitation) -> String {
        switch invitation.status {
        case "Active":
            let date = Date(timeIntervalSince1970: Double(invitation.expiresAtMs) / 1000)
            return "\(date.formatted(date: .abbreviated, time: .omitted)) tarihine kadar geçerli"
        case "Used": return "\(invitation.redeemedBy ?? "Biri") kullandı"
        default: return "Geçersiz"
        }
    }

    private func load() async {
        do {
            pending = try await session.core.call("pendingUsers")
            invitations = try await session.core.call("invitations")
            let address = try? await session.core.call("monitorUrl") as String
            monitor = address.flatMap { URL(string: $0) }
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func create() async {
        isBusy = true
        defer { isBusy = false }
        do {
            created = try await session.core.call("createInvitation", ["note": note, "days": days])
            note = ""
            await load()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func perform(_ command: String, _ args: [String: Any]) {
        Task {
            isBusy = true
            defer { isBusy = false }
            var failure: String?
            do {
                try await session.core.run(command, args)
            } catch {
                failure = error.localizedDescription
            }
            await load()
            if let failure { error = failure }
        }
    }
}
