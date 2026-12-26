import SwiftUI

struct FriendsView: View {
    @EnvironmentObject private var session: Session
    @State private var friends: [FriendDto] = []
    @State private var requests: [FriendRequestDto] = []
    @State private var friendKey = ""
    @State private var error: String?
    @State private var openChat: OpenChat?

    private struct OpenChat: Hashable {
        let conversationId: String
        let title: String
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
                                Circle()
                                    .fill(friend.isOnline == true ? Color.green : Color.gray.opacity(0.4))
                                    .frame(width: 8, height: 8)
                                Text(friend.username).foregroundStyle(.primary)
                            }
                        }
                    }
                }
            }
            .navigationTitle("Arkadaşlar")
            .navigationDestination(item: $openChat) { chat in
                ChatView(conversationId: chat.conversationId, title: chat.title, isGroup: false)
            }
            .refreshable { await load() }
            .task { await load() }
        }
    }

    private func load() async {
        do {
            async let friendList: [FriendDto] = session.api.get("api/friends")
            async let pending: [FriendRequestDto] = session.api.get("api/friends/requests/pending")
            (friends, requests) = try await (friendList, pending)
            error = nil
        } catch is CancellationError {
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func sendRequest() async {
        do {
            let _: FriendRequestDto = try await session.api.post(
                "api/friends/requests",
                body: SendFriendRequestRequest(friendKey: friendKey.trimmingCharacters(in: .whitespaces))
            )
            friendKey = ""
            await load()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func respond(_ request: FriendRequestDto, accept: Bool) async {
        do {
            try await session.api.send("POST", "api/friends/requests/\(request.id)/\(accept ? "accept" : "reject")")
            await load()
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func startChat(with friend: FriendDto) async {
        do {
            let created: CreateConversationResponse = try await session.api.post(
                "api/conversations",
                body: CreateConversationRequest(type: "Dm", name: nil, memberIds: [friend.userId])
            )
            openChat = OpenChat(conversationId: created.id, title: friend.username)
        } catch {
            self.error = error.localizedDescription
        }
    }
}
