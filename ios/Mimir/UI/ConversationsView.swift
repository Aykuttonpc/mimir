import SwiftUI

struct ConversationsView: View {
    @EnvironmentObject private var session: Session
    @State private var conversations: [ConversationDto] = []
    @State private var error: String?
    @State private var loaded = false

    var body: some View {
        NavigationStack {
            List {
                ErrorText(message: error)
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
            .navigationDestination(for: ConversationDto.self) { conversation in
                ChatView(conversationId: conversation.id, title: conversation.displayName,
                         isGroup: conversation.isGroup)
            }
            .refreshable { await load() }
            .task { await load() }
        }
    }

    private func load() async {
        do {
            conversations = try await session.api.get("api/conversations")
            error = nil
        } catch is CancellationError {
        } catch {
            self.error = error.localizedDescription
        }
        loaded = true
    }
}

private struct ConversationRow: View {
    let conversation: ConversationDto

    var body: some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Text(conversation.displayName).font(.headline)
                if let last = conversation.lastMessageContent {
                    Text((conversation.lastMessageFromMe ? "Sen: " : "") + last)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 4) {
                Text(Timestamp.short(conversation.lastMessageAt))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                if conversation.unreadCount > 0 {
                    Text("\(conversation.unreadCount)")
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
