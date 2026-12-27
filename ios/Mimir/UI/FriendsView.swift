import SwiftUI

struct FriendsView: View {
    @EnvironmentObject private var session: Session
    @State private var friends: [Friend] = []
    @State private var requests: [FriendRequest] = []
    @State private var friendKey = ""
    @State private var error: String?
    @State private var openChat: OpenChat?
    @State private var leaving: Friend?

    private struct OpenChat: Hashable {
        let conversationId: String
        let title: String
        let peer: String
    }

    var body: some View {
        NavigationStack {
            List {
                ErrorText(message: error)

                Section("Arkadaş ekle") {
                    HStack {
                        TextField("Arkadaş anahtarı", text: $friendKey)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        Button("Gönder") { Task { await sendRequest() } }
                            .disabled(friendKey.trimmingCharacters(in: .whitespaces).isEmpty)
                    }
                    if let mine = session.me?.friendKey {
                        LabeledContent("Benim anahtarım") {
                            Text(mine).font(.body.monospaced()).textSelection(.enabled)
                        }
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
                                    .buttonStyle(.borderedProminent)
                                Button("Reddet") { Task { await respond(request, accept: false) } }
                                    .buttonStyle(.bordered)
                            }
                        }
                    }
                }

                Section("Arkadaşlar") {
                    if friends.isEmpty {
                        Text("Henüz arkadaş yok").foregroundStyle(.secondary)
                    }
                    ForEach(friends) { friend in
                        Button {
                            Task { await startChat(with: friend) }
                        } label: {
                            HStack {
                                AvatarView(name: friend.username)
                                    .overlay(alignment: .bottomTrailing) {
                                        Circle()
                                            .fill(friend.isOnline ? Color.green : Color.gray)
                                            .frame(width: 11, height: 11)
                                    }
                                Text(friend.username).foregroundStyle(.primary)
                            }
                        }
                        .swipeActions {
                            Button("Çıkar") { leaving = friend }.tint(.red)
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
            .refreshable { await load() }
            .task(id: session.revision) { await load() }
        }
    }

    private func load() async {
        do {
            friends = try await session.core.call("friends")
            requests = try await session.core.call("friendRequests")
            error = nil
        } catch is CancellationError {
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
