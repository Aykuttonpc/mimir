import SwiftUI

struct ChatView: View {
    let conversationId: String
    let title: String

    @EnvironmentObject private var session: Session
    @State private var messages: [MessageDto] = []
    @State private var draft = ""
    @State private var error: String?
    @State private var isSending = false

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(spacing: 8) {
                    ForEach(messages) { message in
                        MessageBubble(message: message, isMine: message.senderId == session.me?.id)
                            .id(message.id)
                    }
                }
                .padding()
            }
            .onChange(of: messages.last?.id) { last in
                if let last { proxy.scrollTo(last, anchor: .bottom) }
            }
        }
        .safeAreaInset(edge: .bottom) { composer }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .task { await poll() }
    }

    private var composer: some View {
        VStack(spacing: 4) {
            ErrorText(message: error)
            HStack {
                TextField("Mesaj", text: $draft, axis: .vertical)
                    .textFieldStyle(.roundedBorder)
                    .lineLimit(1...4)
                Button {
                    Task { await send() }
                } label: {
                    Image(systemName: "arrow.up.circle.fill").font(.title2)
                }
                .disabled(isSending || draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(.bar)
    }

    // Gerçek zamanlı bağlantı gelene kadar ekran açıkken düzenli yoklama.
    private func poll() async {
        while !Task.isCancelled {
            await load()
            try? await Task.sleep(nanoseconds: 3_000_000_000)
        }
    }

    private func load() async {
        do {
            let page: [MessageDto] = try await session.api.get("api/messages/\(conversationId)", query: ["limit": "50"])
            let sorted = page.sorted { $0.createdAt < $1.createdAt }
            if sorted != messages {
                let hadNew = sorted.last?.id != messages.last?.id
                messages = sorted
                if hadNew {
                    try? await session.api.send("POST", "api/conversations/\(conversationId)/read")
                }
            }
            error = nil
        } catch is CancellationError {
        } catch let urlError as URLError where urlError.code == .cancelled {
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func send() async {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        isSending = true
        defer { isSending = false }
        do {
            let sent: MessageDto = try await session.api.post(
                "api/messages/\(conversationId)",
                body: SendMessageRequest(content: text)
            )
            draft = ""
            if !messages.contains(where: { $0.id == sent.id }) {
                messages.append(sent)
            }
        } catch {
            self.error = error.localizedDescription
        }
    }
}

private struct MessageBubble: View {
    let message: MessageDto
    let isMine: Bool

    var body: some View {
        HStack {
            if isMine { Spacer(minLength: 40) }
            VStack(alignment: isMine ? .trailing : .leading, spacing: 2) {
                Text(message.deletedAt == nil ? message.content : "Bu mesaj silindi")
                    .italic(message.deletedAt != nil)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(isMine ? Color.accentColor : Color(.secondarySystemBackground),
                                in: RoundedRectangle(cornerRadius: 16))
                    .foregroundStyle(isMine ? Color.white : Color.primary)
                Text(Timestamp.short(message.createdAt) + (message.editedAt != nil ? " · düzenlendi" : ""))
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            if !isMine { Spacer(minLength: 40) }
        }
    }
}
