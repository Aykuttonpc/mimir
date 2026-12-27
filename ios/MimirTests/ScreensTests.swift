import SwiftUI
import XCTest
@testable import Mimir

/// Ekranların açık ve koyu resmi çıkar; görünüm derlemeden sonra gözle denetlenir.
@MainActor
final class ScreensTests: XCTestCase {
    func testEkranlarCizilir() async throws {
        let session = Session()
        let ring = CallRing(play: {}, hush: {})
        ring.show([RingingCall(conversationId: "c", callerUsername: "Umut", atMs: 1)])
        defer { ring.show([]) }

        try await draw("giris", LoginView().environmentObject(session))
        try await draw("kayit", NavigationStack { RegisterView() }.environmentObject(session))
        try await draw("bos", MainTabs().environmentObject(session))
        try await draw("ayarlar", SettingsView().environmentObject(session))
        try await draw("arkadaslar", FriendsView().environmentObject(session))
        try await draw("zil", RingView(ring: ring))
        try await draw("arama", CallScreen(target: GroupCalls.Target(id: "c", title: "Umut", direct: true)))
        try await draw("sohbetler", conversations)
        try await draw("mesajlar", messages)
    }

    private var conversations: some View {
        let now = Int64(Date.now.timeIntervalSince1970 * 1000)
        func row(_ title: String, _ last: String, _ unread: Int, direct: Bool = true, pomodoro: Bool = false) -> Conversation {
            Conversation(id: title, title: title, direct: direct, pomodoro: pomodoro, peer: nil, encrypted: true,
                         lastText: last, lastAtMs: now, unread: unread)
        }
        return NavigationStack {
            List {
                ForEach([row("Çalışma odası", "Bir tur daha mı?", 3, direct: false, pomodoro: true),
                         row("Ayşe", "Yarın görüşürüz", 0), row("Umut", "Tamamdır", 12),
                         row("Kitap kulübü", "Yeni bölüm geldi", 0, direct: false)]) {
                    ConversationRow(conversation: $0, calling: $0.title == "Ayşe" ? 1 : 0)
                }
                .listRowBackground(Theme.bg)
                .listRowSeparator(.hidden)
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .background(Theme.bg.ignoresSafeArea())
            .navigationTitle("Sohbetler")
        }
    }

    private var messages: some View {
        func message(_ id: String, _ body: String, mine: Bool = false, status: String = "received") -> Message {
            Message(id: id, sender: "Ayşe", mine: mine, body: body, status: status, edited: false,
                    createdAtMs: 1_790_000_000_000, photo: nil)
        }
        return VStack(spacing: 8) {
            NoticeLine(text: "Umut gruba katıldı")
            MessageBubble(message: message("1", "Kuyunun başında mısın?"), sender: "Ayşe")
            MessageBubble(message: message("2", "Geldim, ilk turu başlatıyorum.", mine: true, status: "sent"), sender: nil)
            MessageBubble(message: message("3", "Bu gitmedi", mine: true, status: "failed"), sender: nil)
            Spacer()
        }
        .padding()
        .background(Theme.bg.ignoresSafeArea())
    }

    private func draw(_ name: String, _ view: some View) async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        for (suffix, style) in [("acik", UIUserInterfaceStyle.light), ("koyu", .dark)] {
            let window = UIWindow(windowScene: scene)
            window.overrideUserInterfaceStyle = style
            window.windowLevel = .alert + 1
            window.rootViewController = UIHostingController(rootView: view)
            window.isHidden = false
            defer { window.isHidden = true }
            try await Task.sleep(for: .milliseconds(700))
            let image = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in
                XCTAssertTrue(window.drawHierarchy(in: window.bounds, afterScreenUpdates: true), name)
            }
            if let folder = ProcessInfo.processInfo.environment["EKRAN_KLASORU"] {
                try XCTUnwrap(image.pngData()).write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(name)-\(suffix).png"))
            }
        }
    }
}
