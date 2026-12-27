import PhotosUI
import SwiftUI

struct ChatView: View {
    let conversationId: String
    let title: String
    let peer: String?
    let direct: Bool
    let pomodoro: Bool
    let startsEncrypted: Bool

    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var renamed: String?
    @State private var showsGroup = false
    @State private var messages: [Message] = []
    @State private var hasOlder = false
    @State private var draft = ""
    @State private var editing: Message?
    @State private var error: String?
    @State private var trust: String?
    @State private var showsSecurity = false
    /// Grubun durumu; ağ yokken nil kalır.
    @State private var guardView: GroupSecurity?
    @State private var startsEncrypting = false
    @State private var nowEncrypted: Bool?
    @State private var picked: PhotosPickerItem?
    @State private var showsDraft = false

    private static let pageSize = 60

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(spacing: 8) {
                    if hasOlder {
                        Button("Daha eski mesajlar") { Task { await loadOlder() } }.font(.footnote)
                    }
                    ForEach(messages) { message in
                        if message.status == "notice" {
                            NoticeLine(text: message.body).id(message.id)
                        } else {
                            MessageBubble(message: message)
                                .id(message.id)
                                .contextMenu { actions(for: message) }
                        }
                    }
                }
                .padding()
            }
            .defaultScrollAnchor(.bottom)
            .onChange(of: messages.last?.id) { _, last in
                if let last { proxy.scrollTo(last, anchor: .bottom) }
            }
        }
        .safeAreaInset(edge: .top) {
            VStack(spacing: 0) {
                if pomodoro { tabs }
                if let warning { banner(warning) }
            }
        }
        .safeAreaInset(edge: .bottom) { composer }
        .navigationTitle(renamed ?? title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if direct {
                Button { GroupCalls.shared.dial(conversationId, title: title) } label: { Image(systemName: "phone") }
                    .accessibilityLabel("\(title) kişisini ara")
                Button { showsSecurity = true } label: {
                    Image(systemName: trust == "changed" || trust == "none" ? "lock.trianglebadge.exclamationmark" : "lock.fill")
                }
                .accessibilityLabel("Güvenlik")
            } else {
                Button { GroupCalls.shared.open(conversationId, title: title) } label: { Image(systemName: "phone") }
                    .accessibilityLabel("Grup araması")
                Button { showsSecurity = true } label: {
                    Image(systemName: groupLock)
                }
                .accessibilityLabel("Güvenlik: \(groupState)")
                Button { showsGroup = true } label: { Image(systemName: "info.circle") }
                    .accessibilityLabel("Grup bilgisi")
            }
        }
        .sheet(isPresented: $showsGroup) { GroupView(conversationId: conversationId, title: renamed ?? title) }
        .sheet(isPresented: $showsSecurity, onDismiss: { startsEncrypting = false; Task { await checkTrust() } }) {
            if direct {
                if let peer { SecurityView(peer: peer, title: title) }
            } else {
                GroupSecurityView(conversationId: conversationId, title: renamed ?? title, startsEncrypting: startsEncrypting)
            }
        }
        .onChange(of: picked) { _, item in if item != nil { showsDraft = true } }
        .sheet(isPresented: $showsDraft, onDismiss: { picked = nil }) {
            if let picked { PhotoDraft(item: picked, title: renamed ?? title, send: sendPhoto) }
        }
        .task(id: session.revision) { await load(); await followGroup() }
        .task { await checkTrust() }
    }

    private var needsApproval: Bool {
        guard direct, let peer else { return false }
        return trust == "changed" || trust == "newDevice" || session.blocked.contains(peer)
    }

    private var encrypted: Bool { nowEncrypted ?? startsEncrypted }
    private var offersEncryption: Bool { !direct && !encrypted && guardView?.canEncrypt == true }
    private var keyless: Bool { guardView?.joined == false }

    private var groupState: String {
        if !encrypted { return "Grup sohbeti uçtan uca şifreli değil" }
        return keyless ? "Bu cihaz grubun anahtarını bekliyor" : "Mesajlar uçtan uca şifreli"
    }

    private var groupLock: String {
        if !encrypted { return "lock.open" }
        return keyless || guardView?.waiting.isEmpty == false ? "lock.trianglebadge.exclamationmark" : "lock.fill"
    }

    private var warning: String? {
        guard direct else { return guardView?.warning(me: session.me?.id) }
        guard needsApproval else { return nil }
        return trust == "changed"
            ? "\(title) başka bir cihaza geçmiş. Güvenlik kodunu karşılaştırıp onaylamadan mesaj gönderilmez."
            : "\(title) onaylamadığın bir cihaz kullanıyor. O cihazdan gelenler onayını bekliyor."
    }

    /// Oda ve Planlama'da aynı sekmeleri ortak sayfa çizer.
    private var tabs: some View {
        HStack(spacing: 0) {
            NavigationLink(value: RoomTarget(id: conversationId, title: title)) { tab("Oda") }
            tab("Sohbet", selected: true)
                .foregroundStyle(.primary)
                .accessibilityAddTraits(.isSelected)
            NavigationLink(value: RoomTarget(id: conversationId, title: title, plan: true)) { tab("Planlama") }
        }
        .buttonStyle(.plain)
        .foregroundStyle(.secondary)
        .background(.bar)
    }

    private func tab(_ name: String, selected: Bool = false) -> some View {
        Text(name)
            .font(.subheadline.weight(selected ? .semibold : .regular))
            .frame(maxWidth: .infinity, minHeight: 44)
            .contentShape(Rectangle())
            .overlay(alignment: .bottom) { if selected { Rectangle().fill(.tint).frame(height: 2) } }
    }

    private func banner(_ text: String) -> some View {
        HStack {
            Text(text)
                .font(.footnote)
            Spacer()
            Button(offersEncryption ? "Şifrelemeyi aç" : "İncele") {
                startsEncrypting = offersEncryption
                showsSecurity = true
            }
        }
        .padding()
        .background(.bar)
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: 4) {
            ErrorText(message: error)
            if !direct {
                Label(groupState, systemImage: groupLock)
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            if editing != nil {
                HStack {
                    Text("Mesajı düzenliyorsun").font(.caption)
                    Spacer()
                    Button("Vazgeç") { editing = nil; draft = "" }.font(.caption)
                }
            }
            HStack {
                if editing == nil {
                    PhotosPicker(selection: $picked, matching: .images) {
                        Image(systemName: "photo").font(.title3).frame(width: 44, height: 44)
                    }
                    .accessibilityLabel("Fotoğraf gönder")
                }
                TextField("Mesaj", text: $draft, axis: .vertical)
                    .textFieldStyle(.roundedBorder)
                    .lineLimit(1...4)
                Button { submit() } label: {
                    Image(systemName: "arrow.up.circle.fill").font(.title2)
                }
                .accessibilityLabel("Gönder")
                .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(.bar)
    }

    @ViewBuilder
    private func actions(for message: Message) -> some View {
        if message.status != "unreadable" && message.photo == nil {
            Button("Kopyala", systemImage: "doc.on.doc") { UIPasteboard.general.string = message.body }
        }
        if message.mine && message.status == "failed" {
            Button("Tekrar dene", systemImage: "arrow.clockwise") { perform("retry", ["id": message.id]) }
            Button("Sil", systemImage: "trash", role: .destructive) { perform("delete", ["id": message.id]) }
        }
        if message.mine && message.status == "sent" {
            if message.photo == nil {
                Button("Düzenle", systemImage: "pencil") { editing = message; draft = message.body }
            }
            Button("Sil", systemImage: "trash", role: .destructive) { perform("delete", ["id": message.id]) }
        }
    }

    private func submit() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        guard text.count <= 4000 else { error = "Mesaj çok uzun."; return }
        draft = ""
        if let editing {
            self.editing = nil
            perform("edit", ["id": editing.id, "text": text])
        } else {
            perform("send", ["conversationId": conversationId, "text": text])
        }
    }

    private func sendPhoto(_ jpeg: Data) async throws {
        let id: String = try await session.core.call(
            "addPhoto", ["conversationId": conversationId, "data": jpeg.base64EncodedString()])
        perform("retry", ["id": id])
        await load()
    }

    // Gönderilemeyen mesaj kayıtta "gönderilemedi" olarak durur; liste her durumda yeniden okunur.
    private func perform(_ command: String, _ args: [String: Any]) {
        Task {
            var failure: String?
            do {
                try await session.core.run(command, args)
            } catch let problem as CoreError where problem.code == "needsApproval" {
                failure = direct ? problem.message : GroupProblem.text(problem)
                showsSecurity = true
            } catch {
                failure = direct ? error.localizedDescription : GroupProblem.text(error)
            }
            await load()
            error = failure
        }
    }

    private func page(before: Int64?) async throws -> [Message] {
        let page: [Message] = try await session.core.call(
            "messages", ["conversationId": conversationId, "before": before ?? NSNull()])
        return page.sorted { $0.createdAtMs < $1.createdAtMs }
    }

    private func load() async {
        do {
            let oldest = messages.first?.createdAtMs
            var fresh = try await page(before: nil)
            var more = fresh.count >= Self.pageSize
            while more, let oldest, let first = fresh.first, first.createdAtMs > oldest {
                let older = try await page(before: first.createdAtMs)
                more = older.count >= Self.pageSize
                fresh = older + fresh
            }
            if fresh != messages { messages = fresh }
            hasOlder = more
            error = nil
            try? await session.core.run("markRead", ["conversationId": conversationId])
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// Grup silindiyse ya da çıkarıldıysan sohbet kapanır; adı değiştiyse başlık yenilenir.
    private func followGroup() async {
        guard !direct, let all: [Conversation] = try? await session.core.call("conversations") else { return }
        if let group = all.first(where: { $0.id == conversationId }) {
            renamed = group.title
            nowEncrypted = group.encrypted
            await checkGroup()
        } else {
            showsGroup = false
            dismiss()
        }
    }

    private func loadOlder() async {
        guard let first = messages.first else { return }
        do {
            let older = try await page(before: first.createdAtMs)
            hasOlder = older.count >= Self.pageSize
            messages = older + messages
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// Yolunda giden grup yalnızca açılışta sorulur; onay ya da anahtar beklenirken her haberde.
    private func checkGroup() async {
        if let known = guardView, known.encrypted == encrypted, session.blocked.isEmpty,
           !encrypted || (known.joined && !known.members.contains { $0.needsApproval || $0.left || $0.waiting }) { return }
        await askGroup()
    }

    private func askGroup() async {
        if let view: GroupSecurity = try? await session.core.call("groupSecurity", ["conversationId": conversationId]) {
            guardView = view
            nowEncrypted = view.encrypted
        }
    }

    private func checkTrust() async {
        guard direct else { return await askGroup() }
        guard let peer else { return }
        // Ağ yokken son durum bilinmez; kilit simgesi olduğu gibi kalır.
        if let view: Security = try? await session.core.call("security", ["userId": peer]) { trust = view.trust }
    }
}

/// Kişinin yazmadığı satır: üyelik ve anahtar değişiklikleri.
private struct NoticeLine: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 6)
    }
}

private struct MessageBubble: View {
    let message: Message

    var body: some View {
        HStack {
            if message.mine { Spacer(minLength: 40) }
            VStack(alignment: message.mine ? .trailing : .leading, spacing: 2) {
                if let photo = message.photo {
                    PhotoBubble(message: message, photo: photo)
                } else {
                    Text(message.status == "unreadable" ? "Bu mesaj bu cihazda açılamıyor." : message.body)
                        .italic(message.status == "unreadable")
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(message.mine ? Color.accentColor : Color(.secondarySystemBackground),
                                    in: RoundedRectangle(cornerRadius: 16))
                        .foregroundStyle(message.mine ? Color.white : Color.primary)
                }
                Text(note)
                    .font(.caption2)
                    .foregroundStyle(message.status == "failed" ? Color.red : Color.secondary)
            }
            if !message.mine { Spacer(minLength: 40) }
        }
    }

    private var note: String {
        switch message.status {
        case "sending": return "gönderiliyor"
        case "failed": return "gönderilemedi · basılı tutup tekrar dene"
        default: return Timestamp.short(message.createdAtMs) + (message.edited ? " · düzenlendi" : "")
        }
    }
}
