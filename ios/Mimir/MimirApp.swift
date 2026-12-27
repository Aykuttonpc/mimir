import SwiftUI

@main
struct MimirApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var session = Session()
    @AppStorage(Appearance.key) private var appearance = Appearance.system

    init() { Theme.styleBars() }

    var body: some Scene {
        WindowGroup {
            RootView()
                .tint(Theme.primary)
                .environmentObject(session)
                .task { await session.restore() }
                .task(id: appearance) { appearance.apply() }
                .alert("Kodun kullanıldı", isPresented: $session.friendNews.isPresent(), presenting: session.friendNews) { _ in
                    Button("Tamam") {}
                } message: { Text($0) }
            #if DEBUG
                .task { if ProcessInfo.processInfo.environment["MIMIR_ODA_DENETIMI"] != nil { await RoomHost.shared.check() } }
            #endif
        }
    }
}
