import SwiftUI

/// Renkler, yazılar ve ölçüler `docs/gorsel-dil.md` ile aynıdır; PC ve Android de oradan alır.
enum Theme {
    static let bg = Color(uiColor: Ink.bg)
    static let panel = Color(uiColor: Ink.panel)
    static let raised = Color(uiColor: Ink.pair(0xfffdf8, 0x1b2530))
    static let hover = Color(uiColor: Ink.hover)
    static let line = Color(uiColor: Ink.pair(0xdbd0ba, 0x293542))
    static let edge = Color(uiColor: Ink.pair(0x8a7f68, 0x61738a))
    static let text = Color(uiColor: Ink.text)
    static let quiet = Color(uiColor: Ink.quiet)
    static let primary = Color(uiColor: Ink.pair(0x1f4468, 0x8fbbe6))
    static let onPrimary = Color(uiColor: Ink.pair(0xffffff, 0x06213c))
    static let mine = Color(uiColor: Ink.pair(0xd3e2f1, 0x1f3d5e))
    static let accent = Color(uiColor: Ink.accent)
    static let onAccent = Color(uiColor: Ink.pair(0xffffff, 0x2a1d05))
    static let error = Color(uiColor: Ink.pair(0xa3271f, 0xf49a92))
    static let onError = Color(uiColor: Ink.pair(0xffffff, 0x0d1319))
    static let ok = Color(uiColor: Ink.pair(0x28603f, 0x8fcaa5))
    static let onOk = Color(uiColor: Ink.pair(0xffffff, 0x0d1319))
    static let warnBg = Color(uiColor: Ink.pair(0xf4e2bd, 0x4a3617))
    static let warnText = Color(uiColor: Ink.pair(0x3d2a0a, 0xf7e6c4))
    static let water = Color(uiColor: UIColor {
        $0.userInterfaceStyle == .dark
            ? UIColor(red: 77 / 255, green: 159 / 255, blue: 216 / 255, alpha: 0.18)
            : UIColor(red: 125 / 255, green: 180 / 255, blue: 221 / 255, alpha: 0.2)
    })

    static let field = CGFloat(10)
    static let card = CGFloat(14)

    /// Sistem çubukları SwiftUI'den biçimlenemiyor.
    @MainActor
    static func styleBars() {
        let ink = Ink.text
        let bar = UINavigationBarAppearance()
        bar.configureWithOpaqueBackground()
        bar.backgroundColor = Ink.bg
        bar.shadowColor = .clear
        bar.titleTextAttributes = [.foregroundColor: ink, .font: serif(18, .headline)]
        bar.largeTitleTextAttributes = [.foregroundColor: ink, .font: serif(34, .largeTitle)]
        UINavigationBar.appearance().standardAppearance = bar
        UINavigationBar.appearance().compactAppearance = bar
        UINavigationBar.appearance().scrollEdgeAppearance = bar

        let tabs = UITabBarAppearance()
        tabs.configureWithOpaqueBackground()
        tabs.backgroundColor = Ink.panel
        tabs.shadowColor = .clear
        for item in [tabs.stackedLayoutAppearance, tabs.inlineLayoutAppearance, tabs.compactInlineLayoutAppearance] {
            item.normal.iconColor = Ink.quiet
            item.normal.titleTextAttributes = [.foregroundColor: Ink.quiet]
            item.selected.iconColor = Ink.accent
            item.selected.titleTextAttributes = [.foregroundColor: Ink.accent]
        }
        UITabBar.appearance().standardAppearance = tabs
        UITabBar.appearance().scrollEdgeAppearance = tabs

        let segments = UISegmentedControl.appearance()
        segments.backgroundColor = Ink.panel
        segments.selectedSegmentTintColor = Ink.hover
        segments.setTitleTextAttributes([.foregroundColor: Ink.quiet], for: .normal)
        segments.setTitleTextAttributes([.foregroundColor: ink], for: .selected)
    }

    private static func serif(_ size: CGFloat, _ style: UIFont.TextStyle) -> UIFont {
        let base = UIFont.systemFont(ofSize: size, weight: .semibold)
        let font = base.fontDescriptor.withDesign(.serif).map { UIFont(descriptor: $0, size: size) } ?? base
        return UIFontMetrics(forTextStyle: style).scaledFont(for: font)
    }

    /// Renk addan çıkar; aynı kişi her cihazda aynı renktedir.
    static func hue(_ name: String) -> Int {
        name.unicodeScalars.reduce(0) { ($0 * 31 + Int($1.value)) % 360 }
    }

    /// hsl(ton, %45, %32)
    static func avatar(_ name: String) -> Color {
        Color(hue: Double(hue(name)) / 360, saturation: 0.6207, brightness: 0.464)
    }
}

/// Sistem çubukları da ister; bu yüzden UIKit rengi olarak durur.
private enum Ink {
    static let bg = pair(0xf8f4ea, 0x0d1319)
    static let panel = pair(0xefe8d9, 0x131b23)
    static let hover = pair(0xe6dcc7, 0x253241)
    static let text = pair(0x1b1d22, 0xece6d8)
    static let quiet = pair(0x5f5747, 0xa9a598)
    static let accent = pair(0x7a5216, 0xe5c07b)

    static func pair(_ light: UInt32, _ dark: UInt32) -> UIColor {
        UIColor { UIColor(hex: $0.userInterfaceStyle == .dark ? dark : light) }
    }
}

private extension UIColor {
    convenience init(hex: UInt32) {
        self.init(red: CGFloat(hex >> 16 & 0xff) / 255, green: CGFloat(hex >> 8 & 0xff) / 255,
                  blue: CGFloat(hex & 0xff) / 255, alpha: 1)
    }
}

extension Font {
    /// Giriş 34, pencere başlığı ve boş ekran 22, sohbet başlığı ve bölüm 18.
    static let mimirBrand = Font.system(.largeTitle, design: .serif, weight: .semibold)
    static let mimirTitle = Font.system(.title2, design: .serif, weight: .semibold)
    static let mimirHeading = Font.system(.headline, design: .serif, weight: .semibold)
}

/// Mavi yalnızca basılacak şeydir; ekranda bir tane dolu düğme olur.
struct PrimaryButton: ButtonStyle {
    var wide = true
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.body.weight(.semibold))
            .foregroundStyle(isEnabled ? Theme.onPrimary : Theme.quiet)
            .tint(isEnabled ? Theme.onPrimary : Theme.quiet)
            .padding(.horizontal, 16)
            .frame(maxWidth: wide ? .infinity : nil, minHeight: wide ? 48 : 40)
            .background(isEnabled ? Theme.primary : Theme.hover, in: RoundedRectangle(cornerRadius: Theme.field))
            .contentShape(Rectangle())
            .opacity(configuration.isPressed ? 0.8 : 1)
    }
}

struct OutlineButton: ButtonStyle {
    var wide = false
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(configuration.role == .destructive ? Theme.error : Theme.text)
            .padding(.horizontal, 14)
            .frame(maxWidth: wide ? .infinity : nil, minHeight: wide ? 48 : 36)
            .background(configuration.isPressed ? Theme.hover : .clear, in: RoundedRectangle(cornerRadius: Theme.field))
            .overlay { RoundedRectangle(cornerRadius: Theme.field).strokeBorder(Theme.edge) }
            .contentShape(Rectangle())
            .opacity(isEnabled ? 1 : 0.45)
    }
}

/// Kuyunun suyu: giriş, zil ve bilgi ekranlarının zemini.
struct WellBackdrop: View {
    var body: some View {
        GeometryReader { box in
            ZStack {
                Theme.bg
                RadialGradient(colors: [Theme.water, .clear], center: UnitPoint(x: 0.5, y: 0.24),
                               startRadius: 0, endRadius: max(box.size.width, box.size.height) * 0.6)
            }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }
}

struct WellPicture: View {
    var size = CGFloat(168)

    var body: some View {
        Image("KuyuBuyuk")
            .resizable()
            .scaledToFit()
            .frame(width: size, height: size)
            .shadow(color: .black.opacity(0.28), radius: 11, y: 14)
            .accessibilityHidden(true)
    }
}

/// Boş ekran: kuyu ve tek cümle.
struct EmptyWell: View {
    let text: String

    var body: some View {
        VStack(spacing: 16) {
            WellPicture()
            Text(text).font(.mimirTitle).foregroundStyle(Theme.text).multilineTextAlignment(.center)
        }
        .padding(32)
    }
}

/// Sistemin gri zemini yerine Mimir'in zemini ve kartları.
struct MimirList<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        List {
            Group { content() }
                .listRowBackground(Theme.raised)
                .listRowSeparatorTint(Theme.line)
        }
        .listStyle(.insetGrouped)
        .textCase(nil)
        .toggleStyle(SwitchToggleStyle(tint: Theme.primary))
        .scrollContentBackground(.hidden)
        .background(Theme.bg.ignoresSafeArea())
    }
}

/// Uygulamanın kendisi hakkında konuşan ekranlar: su zemini, kuyu, kısa metin.
struct WellPage<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        ZStack {
            WellBackdrop()
            ScrollView {
                VStack(spacing: 16) {
                    WellPicture()
                    content()
                }
                .frame(maxWidth: 420)
                .padding(24)
                .frame(maxWidth: .infinity)
            }
            .scrollBounceBehavior(.basedOnSize)
            .defaultScrollAnchor(.center)
        }
    }
}

extension View {
    func mimirField() -> some View {
        padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.field))
            .overlay { RoundedRectangle(cornerRadius: Theme.field).strokeBorder(Theme.edge) }
    }
}

extension View {
    /// Liste satırındaki geniş düğme: satırın yuvarlak kutusu düğmeyi kırpmasın.
    func bareRow() -> some View {
        listRowInsets(EdgeInsets()).listRowBackground(Color.clear).listRowSeparator(.hidden)
    }
}
