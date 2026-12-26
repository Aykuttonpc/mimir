import SwiftUI

struct ConversationsView: View {
    @EnvironmentObject private var session: Session
    @State private var conversations: [Conversation] = []
    @State private var error: String?
    @State private var loaded = false
    @State private var path = NavigationPath()
    @State private var createsGroup = false

    var body: some View {
        NavigationStack(path: $path) {
            List {
                ErrorText(message: error ?? session.offline)
                ForEach(conversations) { conversation in
                    NavigationLink(value: conversation) {
                        ConversationRow(conversation: conversation)
                    }
                }
            }
            .overlay {
                if loaded && conversations.isEmpty && error == nil {
                    Text("Henüz sohbet yok").foregroundStyle(.secondary)
                }
            }
            .navigationTitle("Sohbetler")
            .toolbar {
                Button { createsGroup = true } label: { Image(systemName: "person.3") }
                    .accessibilityLabel("Yeni grup")
            }
            .sheet(isPresented: $createsGroup) {
                NewGroupView { group in
                    path.append(group)
                    if group.pomodoro { path.append(RoomTarget(id: group.id, title: group.title)) }
                }
            }
            .navigationDestination(for: RoomTarget.self) { RoomView(target: $0) }
            .navigationDestination(for: Conversation.self) { conversation in
                ChatView(conversationId: conversation.id, title: conversation.title,
                         peer: conversation.peer, direct: conversation.direct, pomodoro: conversation.pomodoro,
                         startsEncrypted: conversation.encrypted)
            }
            .refreshable { await load("refreshConversations") }
            .task(id: session.revision) { await load("conversations") }
        }
    }

    private func load(_ command: String) async {
        do {
            conversations = try await session.core.call(command)
            error = nil
        } catch is CancellationError {
        } catch {
            self.error = error.localizedDescription
        }
        loaded = true
    }
}

private struct ConversationRow: View {
    let conversation: Conversation

    var body: some View {
        HStack(spacing: 12) {
            if conversation.pomodoro {
                Image("Kuyu").frame(width: 40, height: 40)
            } else {
                AvatarView(name: conversation.title, group: !conversation.direct)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(conversation.title).font(.headline)
                if let last = conversation.lastText {
                    Text(last)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 4) {
                Text(Timestamp.short(conversation.lastAtMs))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                if conversation.unread > 0 {
                    Text("\(conversation.unread)")
                        .font(.caption2.bold())
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(Color.accentColor, in: Capsule())
                        .foregroundStyle(.white)
                }
            }
        }
    }
}
