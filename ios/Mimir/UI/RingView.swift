import Combine
import SwiftUI

/// Gelen arama ayrı pencerede durur: açık sayfaların ve süren aramanın da üstünde görünsün.
@MainActor
final class RingWindow {
    static let shared = RingWindow()

    private var window: UIWindow?
    private var watch: AnyCancellable?

    func follow(_ ring: CallRing) {
        watch = ring.$calls.sink { [weak self] calls in
            if calls.isEmpty { self?.hide() } else { self?.show(ring) }
        }
    }

    // Pencere anahtar yapılmaz; oda sayfası anahtar pencereye park eder.
    private func show(_ ring: CallRing) {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard window == nil, let scene = scenes.first(where: { $0.activationState != .unattached }) else { return }
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        let made = UIWindow(windowScene: scene)
        made.windowLevel = .alert
        // Tema seçimi pencereye verilir; bu pencere sonradan açılır.
        made.overrideUserInterfaceStyle = scene.windows.first?.overrideUserInterfaceStyle ?? .unspecified
        made.rootViewController = UIHostingController(rootView: RingView(ring: ring))
        made.isHidden = false
        window = made
        UIAccessibility.post(notification: .screenChanged, argument: nil)
    }

    private func hide() {
        window?.isHidden = true
        window = nil
    }
}

struct RingView: View {
    @ObservedObject var ring: CallRing
    @ObservedObject private var calls = GroupCalls.shared

    var body: some View {
        if let call = ring.calls.first {
            VStack(spacing: 12) {
                Spacer()
                AvatarView(name: call.callerUsername, size: 96)
                Text("\(call.callerUsername) seni arıyor").font(.mimirTitle).foregroundStyle(Theme.text).multilineTextAlignment(.center)
                if let other = calls.active {
                    Text("Açarsan \"\(other.title)\" aramasından ayrılırsın.").font(.footnote).foregroundStyle(Theme.quiet)
                }
                Spacer()
                HStack {
                    choice("Reddet", "phone.down.fill", Theme.error, Theme.onError) { calls.decline(call) }
                    Spacer()
                    choice("Aç", "phone.fill", Theme.ok, Theme.onOk) { calls.accept(call) }
                }
                .frame(maxWidth: 280)
            }
            .padding(24)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(WellBackdrop())
            .accessibilityAddTraits(.isModal)
        }
    }

    private func choice(_ label: String, _ icon: String, _ color: Color, _ ink: Color, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 8) {
                Image(systemName: icon)
                    .font(.title)
                    .foregroundStyle(ink)
                    .frame(width: 72, height: 72)
                    .background(color, in: Circle())
                Text(label).font(.footnote).foregroundStyle(Theme.text)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}
