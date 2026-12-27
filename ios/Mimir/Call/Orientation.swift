import UIKit

/// Uygulama dik durur; yalnızca arama ekranı telefonla birlikte döner.
final class AppDelegate: NSObject, UIApplicationDelegate {
    @MainActor static var turns = false {
        didSet {
            guard turns != oldValue else { return }
            for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                if !turns { scene.requestGeometryUpdate(.iOS(interfaceOrientations: .portrait)) { _ in } }
                var top = scene.keyWindow?.rootViewController
                while let now = top {
                    now.setNeedsUpdateOfSupportedInterfaceOrientations()
                    top = now.presentedViewController
                }
            }
        }
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        Push.shared.received(deviceToken.map { String(format: "%02x", $0) }.joined())
    }

    func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask {
        Self.turns ? .allButUpsideDown : .portrait
    }
}
