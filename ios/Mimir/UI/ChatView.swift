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
    @State private var deleting: Message?
    @State private var typing = TypingSender()
    @State private var names: [String: String] = [:]
    /// Üye listesi sorulmuş göndericiler; gruptan çıkmış olan her haberde yeniden sorulmasın.
    @State private var asked: Set<String> = []

    private static let pageSize = 60

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(spacing: 8) {
                    if hasOlder {
                        Button("Daha eski mesajlar") { Task { await loadOlder() } }.font(.footnote)
                    }
                    let named = namedMessages
                    ForEach(messages) { message in
                        if message.status == "notice" {
                            NoticeLine(text: message.body).id(message.id)
                        } else {
                            MessageBubble(message: message, sender: named.contains(message.id) ? name(of: message.sender) : nil)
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
        .background(Theme.bg.ignoresSafeArea())
        .safeAreaInset(edge: .top) {
            VStack(spacing: 0) {
                if pomodoro { tabs }
                if let warning { banner(warning) }
            }
        }
        .safeAreaInset(edge: .bottom) { composer }
        .navigationTitle(renamed ?? title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .principal) { heading } }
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
        .onChange(of: draft) { _, text in
            if editing == nil, let core = try? session.core { typing.typed(text, in: conversationId, core: core) }
        }
        .confirmationDialog("Mesaj senden ve karşı taraftan silinir. Geri alınamaz.", isPresented: $deleting.isPresent(),
                            titleVisibility: .visible, presenting: deleting) { message in
            Button("Mesajı sil", role: .destructive) { perform("delete", ["id": message.id]) }
        }
        .onDisappear { typing.stop() }
        .task(id: session.revision) { await load(); await loadNames(); await followGroup() }
        .task { await checkTrust() }
    }

    private var heading: some View {
        TimelineView(.everyMinute) { _ in
            VStack(spacing: 0) {
                Text(renamed ?? title).font(.mimirHeading).foregroundStyle(Theme.text).lineLimit(1)
                if let status { Text(status).font(.caption2).foregroundStyle(Theme.quiet).lineLimit(1) }
            }
            .accessibilityElement(children: .combine)
        }
    }

    /// Yazan varsa o, yoksa karşı tarafın son görülmesi.
    private var status: String? {
        let writers = (session.typing[conversationId] ?? [:]).keys.filter { $0 != session.me?.id }
        guard let first = writers.first else {
            return direct ? session.friends.first { $0.userId == peer }?.presence : nil
        }
        if direct { return "yazıyor…" }
        return writers.count == 1 ? "\(knownName(first) ?? "biri") yazıyor…" : "\(writers.count) kişi yazıyor…"
    }

    private func knownName(_ user: String) -> String? {
        names[user] ?? session.friends.first { $0.userId == user }?.username
    }

    private func name(of sender: String) -> String { knownName(sender) ?? "Grup üyesi" }

    /// Grupta art arda gelenlerin ilkinde gönderenin adı yazar.
    private var namedMessages: Set<String> {
        guard !direct else { return [] }
        var last: String?
        var named: Set<String> = []
        for message in messages {
            if message.status == "notice" { last = nil; continue }
            if !message.mine && message.sender != last { named.insert(message.id) }
            last = message.sender
        }
        return named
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
                .foregroundStyle(Theme.text)
                .accessibilityAddTraits(.isSelected)
            NavigationLink(value: RoomTarget(id: conversationId, title: title, plan: true)) { tab("Planlama") }
        }
        .buttonStyle(.plain)
        .foregroundStyle(Theme.quiet)
        .background(Theme.bg)
    }

    private func tab(_ name: String, selected: Bool = false) -> some View {
        Text(name)
            .font(.subheadline.weight(selected ? .semibold : .regular))
            .frame(maxWidth: .infinity, minHeight: 44)
            .contentShape(Rectangle())
            .overlay(alignment: .bottom) { if selected { Rectangle().fill(Theme.accent).frame(height: 2) } }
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
            .font(.footnote.weight(.semibold))
            .underline()
            .buttonStyle(.plain)
        }
        .padding(12)
        .foregroundStyle(Theme.warnText)
        .background(Theme.warnBg, in: RoundedRectangle(cornerRadius: Theme.card))
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(Theme.bg)
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: 4) {
            ErrorText(message: error)
            if !direct {
                Label(groupState, systemImage: groupLock)
                    .font(.caption2)
                    .foregroundStyle(Theme.quiet)
            }
            if editing != nil {
                HStack {
                    Text("Mesajı düzenliyorsun").font(.caption)
                    Spacer()
                    Button("Vazgeç") { editing = nil; draft = "" }.font(.caption)
                }
            }
            HStack(alignment: .bottom, spacing: 4) {
                if editing == nil {
                    PhotosPicker(selection: $picked, matching: .images) {
                        Image(systemName: "photo").font(.title3).frame(width: 44, height: 44)
                    }
                    .accessibilityLabel("Fotoğraf gönder")
                }
                TextField("Mesaj", text: $draft, axis: .vertical)
                    .lineLimit(1...4)
                    .mimirField()
                Button { submit() } label: {
                    Image(systemName: "arrow.up.circle.fill").font(.title).frame(width: 44, height: 44)
                }
                .accessibilityLabel("Gönder")
                .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(Theme.bg)
    }

    @ViewBuilder
    private func actions(for message: Message) -> some View {
        if message.status != "unreadable" && message.photo == nil {
            Button("Kopyala", systemImage: "doc.on.doc") { UIPasteboard.general.string = message.body }
        }
        if message.mine && message.status == "failed" {
            Button("Tekrar dene", systemImage: "arrow.clockwise") { perform("retry", ["id": message.id]) }
            Button("Sil", systemImage: "trash", role: .destructive) { deleting = message }
        }
        if message.mine && message.status == "sent" {
            if message.photo == nil {
                Button("Düzenle", systemImage: "pencil") { editing = message; draft = message.body }
            }
            Button("Sil", systemImage: "trash", role: .destructive) { deleting = message }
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

    private func loadNames() async {
        guard !direct else { return }
        let unknown = Set(messages.filter { !$0.mine && $0.status != "notice" }.map(\.sender)).subtracting(names.keys)
        guard !unknown.isSubset(of: asked),
              let group: GroupDetail = try? await session.core.call("group", ["conversationId": conversationId]) else { return }
        asked.formUnion(unknown)
        for member in group.members { names[member.userId] = member.username }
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
struct NoticeLine: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(Theme.quiet)
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity)
            .padding(.vertical, 6)
    }
}

struct MessageBubble: View {
    let message: Message
    let sender: String?

    var body: some View {
        HStack {
            if message.mine { Spacer(minLength: 40) }
            VStack(alignment: message.mine ? .trailing : .leading, spacing: 2) {
                if let sender {
                    Text(sender)
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(Theme.accent)
                        .padding(.leading, 12)
                }
                if let photo = message.photo {
                    PhotoBubble(message: message, photo: photo)
                } else {
                    Text(message.status == "unreadable" ? "Bu mesaj bu cihazda açılamıyor." : message.body)
                        .italic(message.status == "unreadable")
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .foregroundStyle(Theme.text)
                        .background(message.mine ? Theme.mine : Theme.raised, in: shape)
                }
                Text(note)
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(message.status == "failed" ? Theme.error : Theme.quiet)
            }
            if !message.mine { Spacer(minLength: 40) }
        }
    }

    /// Sahibine bakan köşe sivridir.
    private var shape: UnevenRoundedRectangle {
        UnevenRoundedRectangle(topLeadingRadius: Theme.card, bottomLeadingRadius: message.mine ? Theme.card : 4,
                               bottomTrailingRadius: message.mine ? 4 : Theme.card, topTrailingRadius: Theme.card)
    }

    private var note: String {
        switch message.status {
        case "sending": return "gönderiliyor"
        case "failed": return "gönderilemedi · basılı tutup tekrar dene"
        default: return Timestamp.short(message.createdAtMs) + (message.edited ? " · düzenlendi" : "")
        }
    }
}
