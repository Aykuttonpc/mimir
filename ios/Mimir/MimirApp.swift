import SwiftUI

@main
struct MimirApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var session = Session()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(session)
                .task { await session.restore() }
            #if DEBUG
                .task { if ProcessInfo.processInfo.environment["MIMIR_ODA_DENETIMI"] != nil { await RoomHost.shared.check() } }
            #endif
        }
    }
}
