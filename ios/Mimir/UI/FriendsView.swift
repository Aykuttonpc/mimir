import SwiftUI

struct FriendsView: View {
    @EnvironmentObject private var session: Session
    @State private var requests: [FriendRequest] = []
    @State private var friendKey = ""
    @State private var error: String?
    @State private var openChat: OpenChat?
    @State private var leaving: Friend?
    @State private var makesCode = false
    @State private var asksNewKey = false
    /// Yenilenmiş anahtar; oturumdaki eskisinin yerini tutar.
    @State private var freshKey: String?

    private var friends: [Friend] { session.friends }

    private struct OpenChat: Hashable {
        let conversationId: String
        let title: String
        let peer: String
    }

    var body: some View {
        NavigationStack {
            MimirList {
                ErrorText(message: error)

                Section("Arkadaş ekle") {
                    HStack {
                        TextField("Arkadaş anahtarı", text: $friendKey)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        Button("Gönder") { Task { await sendRequest() } }
                            .disabled(friendKey.trimmingCharacters(in: .whitespaces).isEmpty)
                    }
                    Button("QR ya da bağlantı oluştur", systemImage: "qrcode") { makesCode = true }
                    if let mine = freshKey ?? session.me?.friendKey {
                        LabeledContent("Benim anahtarım") {
                            Text(mine).font(.body.monospaced()).textSelection(.enabled)
                        }
                        Button("Anahtarı yenile") { asksNewKey = true }
                    }
                }

                let incoming = requests.filter(\.isIncoming)
                if !incoming.isEmpty {
                    Section("Gelen istekler") {
                        ForEach(incoming) { request in
                            HStack {
                                Text(request.otherUsername)
                                Spacer()
                                Button("Kabul") { Task { await respond(request, accept: true) } }
                                    .buttonStyle(PrimaryButton(wide: false))
                                Button("Reddet") { Task { await respond(request, accept: false) } }
                                    .buttonStyle(OutlineButton())
                            }
                        }
                    }
                }

                let outgoing = requests.filter { !$0.isIncoming }
                if !outgoing.isEmpty {
                    Section("Gönderdiğin istekler") {
                        ForEach(outgoing) { LabeledContent($0.otherUsername, value: "Onayını bekliyor") }
                    }
                }

                Section("Arkadaşlar") {
                    if friends.isEmpty {
                        Text("Henüz arkadaş yok").foregroundStyle(Theme.quiet)
                    }
                    ForEach(friends) { friend in
                        Button {
                            Task { await startChat(with: friend) }
                        } label: {
                            HStack {
                                AvatarView(name: friend.username)
                                    .overlay(alignment: .bottomTrailing) {
                                        Circle()
                                            .fill(friend.isOnline ? Theme.ok : Theme.edge)
                                            .strokeBorder(Theme.raised, lineWidth: 2)
                                            .frame(width: 13, height: 13)
                                    }
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(friend.username).font(.body.weight(.semibold)).foregroundStyle(Theme.text)
                                    if let presence = friend.presence {
                                        Text(presence).font(.caption).foregroundStyle(Theme.quiet)
                                    }
                                }
                            }
                        }
                        .swipeActions {
                            Button("Çıkar") { leaving = friend }.tint(Theme.error)
                        }
                    }
                }
            }
            .navigationTitle("Arkadaşlar")
            .navigationDestination(item: $openChat) { chat in
                ChatView(conversationId: chat.conversationId, title: chat.title, peer: chat.peer, direct: true, pomodoro: false,
                         startsEncrypted: true)
            }
            .alert("Arkadaşlıktan çıkar", isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }),
                   presenting: leaving) { friend in
                Button("Çıkar", role: .destructive) { Task { await remove(friend) } }
                Button("Vazgeç", role: .cancel) {}
            } message: { friend in
                Text("\(friend.username) listenden çıkar. Var olan sohbetiniz durur.")
            }
            .sheet(isPresented: $makesCode, onDismiss: { Task { await load() } }) { FriendCodeView() }
            .confirmationDialog("Eski anahtarı bilen kimse artık seni ekleyemez. Arkadaşların ve bekleyen istekler değişmez.",
                                isPresented: $asksNewKey, titleVisibility: .visible) {
                Button("Yenile", role: .destructive) { Task { await renewKey() } }
            }
            .refreshable { await load() }
            .task(id: session.revision) { await load() }
        }
    }

    private func load() async {
        do {
            try await session.loadFriends()
            requests = try await session.core.call("friendRequests")
            let profile: Profile = try await session.core.call("profile")
            freshKey = profile.friendKey
            error = nil
        } catch is CancellationError {
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func renewKey() async {
        do {
            freshKey = try await session.core.call("regenerateFriendKey")
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func sendRequest() async {
        do {
            try await session.core.run("addFriend", ["input": friendKey.trimmingCharacters(in: .whitespaces)])
            friendKey = ""
            await load()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func respond(_ request: FriendRequest, accept: Bool) async {
        do {
            try await session.core.run(accept ? "acceptFriend" : "rejectFriend", ["id": request.id])
            await load()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func remove(_ friend: Friend) async {
        do {
            try await session.core.run("removeFriend", ["userId": friend.userId])
            await load()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func startChat(with friend: Friend) async {
        do {
            let id: String = try await session.core.call("openDirect", ["userId": friend.userId])
            openChat = OpenChat(conversationId: id, title: friend.username, peer: friend.userId)
        } catch {
            self.error = error.localizedDescription
        }
    }
}
