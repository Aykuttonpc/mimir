import SwiftUI

enum Appearance: String, CaseIterable, Identifiable {
    case system, light, dark

    static let key = "tema"
    var id: String { rawValue }

    var label: String {
        switch self {
        case .system: return "Sistem"
        case .light: return "Açık"
        case .dark: return "Koyu"
        }
    }

    /// Pencereye verilir ki açık sayfalar ve oda da uysun.
    @MainActor
    func apply() {
        let style: UIUserInterfaceStyle = self == .system ? .unspecified : self == .dark ? .dark : .light
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            for window in scene.windows { window.overrideUserInterfaceStyle = style }
        }
    }
}
