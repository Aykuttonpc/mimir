import SwiftUI

struct NewGroupView: View {
    let onCreated: (Conversation) -> Void

    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var friends: [Friend] = []
    @State private var chosen: Set<String> = []
    @State private var name = ""
    @State private var pomodoro = false
    @State private var busy = false
    @State private var error: String?

    private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        NavigationStack {
            MimirList {
                ErrorText(message: error)
                Section {
                    TextField("Grup adı", text: $name)
                    Toggle(isOn: $pomodoro) { Label("Pomodoro grubu", image: "Kuyu") }
                } footer: {
                    Text("Pomodoro grubunda hep açık çalışma odası, ortak sayaç ve haftalık yarış olur. Sonradan değiştirilemez.")
                }
                Section {
                    if friends.isEmpty { Text("Önce arkadaş ekle").foregroundStyle(Theme.quiet) }
                    ForEach(friends) { friend in
                        Button {
                            if chosen.remove(friend.userId) == nil { chosen.insert(friend.userId) }
                        } label: {
                            HStack {
                                Text(friend.username).foregroundStyle(Theme.text)
                                Spacer()
                                if chosen.contains(friend.userId) { Image(systemName: "checkmark").foregroundStyle(Theme.accent) }
                            }
                        }
                    }
                } header: {
                    Text("Üyeler")
                } footer: {
                    Text("Grup baştan uçtan uca şifreli açılır. Uygulaması eski olan üye, güncelleyince kendiliğinden katılır.")
                }
            }
            .navigationTitle("Yeni grup")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Vazgeç") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Oluştur") { Task { await create() } }
                        .disabled(busy || trimmed.isEmpty || chosen.isEmpty)
                }
            }
            .task {
                do { friends = try await session.core.call("friends") } catch { self.error = error.localizedDescription }
            }
        }
    }

    private func create() async {
        busy = true
        defer { busy = false }
        do {
            let id: String = try await session.core.call(
                "createGroup", ["name": trimmed, "members": Array(chosen), "pomodoro": pomodoro])
            session.changed()
            dismiss()
            onCreated(Conversation(id: id, title: trimmed, direct: false, pomodoro: pomodoro,
                                   peer: nil, encrypted: true, lastText: nil, lastAtMs: nil, unread: 0))
        } catch {
            self.error = GroupProblem.text(error)
        }
    }
}
