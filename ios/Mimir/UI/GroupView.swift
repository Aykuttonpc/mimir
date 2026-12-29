import SwiftUI

struct GroupView: View {
    let conversationId: String
    let title: String

    @EnvironmentObject private var session: Session
    @Environment(\.dismiss) private var dismiss
    @State private var group: GroupDetail?
    @State private var friends: [Friend] = []
    @State private var name = ""
    @State private var busy = false
    @State private var error: String?
    @State private var approving: Friend?
    @State private var asksLeave = false
    @State private var removing: GroupMember?
    @State private var asksDelete = false
    @State private var showsSecurity = false

    private var members: [GroupMember] { group?.members ?? [] }
    private var role: String? { members.first { $0.userId == session.me?.id }?.role }
    private var manages: Bool { role == "Owner" || role == "Admin" }
    private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var addable: [Friend] { friends.filter { friend in !members.contains { $0.userId == friend.userId } } }

    var body: some View {
        NavigationStack {
            MimirList {
                ErrorText(message: error)
                if manages {
                    Section("Grubun adı") {
                        HStack {
                            TextField("Grup adı", text: $name)
                            Button("Kaydet") { perform("renameGroup", ["name": trimmed]) }
                                .disabled(trimmed.isEmpty || trimmed.count > 100 || trimmed == group?.name)
                        }
                    }
                }
                Section {
                    Button("Şifreleme ve güvenlik", systemImage: "lock") { showsSecurity = true }
                }
                Section("Üyeler (\(members.count))") {
                    ForEach(members) { member in row(member) }
                }
                if manages && !addable.isEmpty {
                    Section("Üye ekle") {
                        ForEach(addable) { friend in
                            Button(friend.username, systemImage: "plus") { add(friend) }
                        }
                    }
                }
            }
            // Uzun üye listesinde de görünür kalsın.
            .safeAreaInset(edge: .bottom) { if role != nil { exits } }
            .disabled(busy)
            .navigationTitle("Grup bilgisi")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Bitti") { dismiss() } } }
            .task { await load() }
            .confirmationDialog("Üye gruptan çıkarılır ve yeni mesajları göremez.", isPresented: $removing.isPresent(),
                                titleVisibility: .visible, presenting: removing) { member in
                Button("\(member.username) kişisini çıkar", role: .destructive) { perform("removeMember", ["userId": member.userId]) }
            }
            .sheet(isPresented: $showsSecurity) { GroupSecurityView(conversationId: conversationId, title: title) }
            .sheet(item: $approving) { friend in SecurityView(peer: friend.userId, title: friend.username) }
        }
    }

    private var exits: some View {
        HStack(spacing: 24) {
            if members.count > 1 {
                Button("Gruptan çık", role: .destructive) { asksLeave = true }
                    .foregroundStyle(Theme.error)
                    .confirmationDialog(role == "Owner"
                                        ? "Sahiplik bir yöneticiye, yoksa en eski üyeye geçer. Grubun mesajları cihazlarından silinir."
                                        : "Grubun mesajları cihazlarından silinir.",
                                        isPresented: $asksLeave, titleVisibility: .visible) {
                        Button("Çık", role: .destructive) { perform("leaveGroup", closes: true) }
                    }
            }
            if role == "Owner" {
                Button("Grubu sil", role: .destructive) { asksDelete = true }
                    .foregroundStyle(Theme.error)
                    .confirmationDialog("“\(group?.name ?? title)” ve bütün mesajları herkes için silinir. Geri alınamaz.",
                                        isPresented: $asksDelete, titleVisibility: .visible) {
                        Button("Herkes için sil", role: .destructive) { perform("deleteGroup", closes: true) }
                    }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 14)
        .background(.bar)
    }

    private func row(_ member: GroupMember) -> some View {
        HStack {
            AvatarView(name: member.username, size: 32)
            Text(member.userId == session.me?.id ? "\(member.username) (sen)" : member.username)
            Spacer()
            if member.role != "Member" {
                Text(member.role == "Owner" ? "Sahibi" : "Yönetici").font(.caption).foregroundStyle(Theme.quiet)
            }
        }
        .swipeActions {
            if manages && member.role != "Owner" && member.userId != session.me?.id {
                Button("Çıkar", role: .destructive) { removing = member }
            }
        }
    }

    private func perform(_ command: String, _ args: [String: Any] = [:], closes: Bool = false) {
        Task {
            busy = true
            defer { busy = false }
            do {
                try await session.core.run(command, args.merging(["conversationId": conversationId]) { $1 })
                session.changed()
                if closes { dismiss() } else { await load() }
            } catch {
                self.error = GroupProblem.text(error)
            }
        }
    }

    /// Eklenecek kişinin cihazı onay bekliyorsa önce o, yoksa gruptaki bekleyen gösterilir.
    private func add(_ friend: Friend) {
        Task {
            busy = true
            defer { busy = false }
            do {
                try await session.core.run("addMembers", ["conversationId": conversationId, "userIds": [friend.userId]])
                session.changed()
                await load()
            } catch let problem as CoreError where problem.code == "needsApproval" {
                error = GroupProblem.text(problem)
                if let view: Security = try? await session.core.call("security", ["userId": friend.userId]),
                   view.devices.contains(where: { !$0.trusted }) {
                    approving = friend
                } else {
                    showsSecurity = true
                }
            } catch {
                self.error = GroupProblem.text(error)
            }
        }
    }

    private func load() async {
        do {
            let fresh: GroupDetail = try await session.core.call("group", ["conversationId": conversationId])
            group = fresh
            name = fresh.name ?? ""
            friends = try await session.core.call("friends")
            error = nil
        } catch is CancellationError {
        } catch {
            self.error = error.localizedDescription
        }
    }
}
