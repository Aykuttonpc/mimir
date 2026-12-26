import SwiftUI

struct ConversationsView: View {
    @EnvironmentObject private var session: Session
    @State private var conversations: [Conversation] = []
    @State private var error: String?
    @State private var loaded = false

    var body: some View {
        NavigationStack {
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
            .navigationDestination(for: Conversation.self) { conversation in
                ChatView(conversationId: conversation.id, title: conversation.title,
                         peer: conversation.peer, direct: conversation.direct)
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
        HStack {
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
