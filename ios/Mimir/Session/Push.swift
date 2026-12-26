import UIKit
import UserNotifications

/// Bildirim adresini hesaba bağlar. Apple'a içerik gitmez; sunucu yalnızca sabit bir metin yollar.
@MainActor
final class Push {
    static let shared = Push()

    private var core: Core?
    private var token: String?

    func bind(core: Core) {
        self.core = core
        // İzin, adres gelince istenir; bildirimi olmayan pakette kullanıcı boşuna sorulmaz.
        UIApplication.shared.registerForRemoteNotifications()
    }

    func received(_ token: String) {
        self.token = token
        Task {
            _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
        }
        send()
    }

    /// Bağlantı yokken gönderilemeyen adres, bağlantı gelince yinelenir.
    func send() {
        guard let core, let token else { return }
        Task { try? await core.run("registerPush", ["token": token, "platform": "Ios"]) }
    }

    func signOut() async {
        if let core, let token { try? await core.run("unregisterPush", ["token": token]) }
        forget()
    }

    func forget() {
        core = nil
        token = nil
        UIApplication.shared.unregisterForRemoteNotifications()
    }
}
