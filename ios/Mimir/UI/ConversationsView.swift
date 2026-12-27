import SwiftUI

struct ConversationsView: View {
    @EnvironmentObject private var session: Session
    @State private var conversations: [Conversation] = []
    @State private var error: String?
    @State private var loaded = false
    @State private var path = NavigationPath()
    @State private var createsGroup = false
    @State private var query = ""
    @ObservedObject private var calls = GroupCalls.shared

    private var wanted: String { query.trimmingCharacters(in: .whitespaces) }
    private var matching: [Conversation] {
        guard !wanted.isEmpty else { return conversations }
        return conversations.filter {
            $0.title.localizedCaseInsensitiveContains(wanted) || $0.lastText?.localizedCaseInsensitiveContains(wanted) == true
        }
    }

    var body: some View {
        NavigationStack(path: $path) {
            List {
                Group {
                    ErrorText(message: error ?? session.offline)
                    ForEach(matching) { conversation in
                        NavigationLink(value: conversation) {
                            ConversationRow(conversation: conversation, calling: calls.participants(conversation.id).count)
                        }
                    }
                }
                .listRowBackground(Theme.bg)
                .listRowSeparator(.hidden)
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .background(Theme.bg.ignoresSafeArea())
            .overlay {
                if loaded && conversations.isEmpty && error == nil {
                    EmptyWell(text: "Henüz sohbet yok")
                } else if !conversations.isEmpty && matching.isEmpty {
                    ContentUnavailableView.search(text: wanted)
                }
            }
            .navigationTitle("Sohbetler")
            .searchable(text: $query, prompt: "Sohbetlerde ara")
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

struct ConversationRow: View {
    let conversation: Conversation
    /// Süren aramadaki kişi sayısı
    let calling: Int

    var body: some View {
        HStack(spacing: 12) {
            if conversation.pomodoro {
                Image("Kuyu").frame(width: 40, height: 40)
            } else {
                AvatarView(name: conversation.title, group: !conversation.direct)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(conversation.title).font(.body.weight(.semibold)).foregroundStyle(Theme.text).lineLimit(1)
                if calling > 0 {
                    // Listedeki Label simgeye satır başı kadar yer ayırır.
                    HStack(spacing: 6) {
                        Image(systemName: "phone.fill").accessibilityHidden(true)
                        Text("\(calling) kişi aramada")
                    }
                        .font(.subheadline)
                        .foregroundStyle(Theme.ok)
                } else if let last = conversation.lastText {
                    Text(last)
                        .font(.subheadline)
                        .foregroundStyle(Theme.quiet)
                        .lineLimit(1)
                }
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 4) {
                Text(Timestamp.short(conversation.lastAtMs))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(Theme.quiet)
                if conversation.unread > 0 {
                    Text("\(conversation.unread)")
                        .font(.caption.bold().monospacedDigit())
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(Theme.accent, in: Capsule())
                        .foregroundStyle(Theme.onAccent)
                }
            }
        }
    }
}
