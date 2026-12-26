import SwiftUI
import WebKit

struct RoomTarget: Hashable {
    let id: String
    let title: String
    let pomodoro: Bool
}

/// Pomodoro odası ve grup aramasını çizen sayfayı barındırır. Tek ve kalıcıdır:
/// odadan çıkınca arama sürsün diye.
@MainActor
final class RoomHost: NSObject, ObservableObject {
    static let shared = RoomHost()

    struct Voice: Equatable {
        var active = false
        var muted = false
        var conversationId = ""
        var title = ""
    }

    @Published private(set) var voice = Voice()

    private var core: Core?
    private var userId = ""
    private var web: WKWebView?
    private var ready = false
    private var target: RoomTarget?
    private var queue: [String] = []
    private let alarms = RoomAlarms()

    func bind(core: Core, userId: String) {
        if self.userId != userId { close() }
        self.core = core
        self.userId = userId
    }

    /// Çıkıştan önce: aramadakiler ayrıldığımızı hemen görsün.
    func signOut() async {
        if voice.active, let web {
            _ = try? await web.callAsyncJavaScript("await Phone.leaveCall()", contentWorld: .page)
        }
        close()
        userId = ""
        core = nil
    }

    private func close() {
        web?.configuration.userContentController.removeAllScriptMessageHandlers()
        web?.removeFromSuperview()
        web = nil
        ready = false
        target = nil
        queue = []
        alarms.clear()
        follow(Voice())
    }

    // MARK: Ekran

    fileprivate func attach(to container: UIView, _ target: RoomTarget) {
        let view = page()
        view.frame = container.bounds
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        container.addSubview(view)
        self.target = target
        if ready { show(target) }
    }

    fileprivate func detach(from container: UIView) {
        guard let web, web.superview === container else { return }
        target = nil
        run("Phone.close()")
        park(web)
    }

    func leaveCall() { run("Phone.leaveCall()") }

    // Pencerede olmayan sayfayı sistem uyutur; arama ve mola sesi için ekranın arkasında durur.
    private func park(_ view: WKWebView) {
        let window = UIApplication.shared.connectedScenes
            .compactMap { ($0 as? UIWindowScene)?.keyWindow }.first
        if let window { window.insertSubview(view, at: 0) } else { view.removeFromSuperview() }
    }

    private func page() -> WKWebView {
        if let web { return web }
        let configuration = WKWebViewConfiguration()
        configuration.setURLSchemeHandler(RoomPages(), forURLScheme: RoomPages.scheme)
        configuration.allowsInlineMediaPlayback = true
        configuration.mediaTypesRequiringUserActionForPlayback = []
        configuration.userContentController.add(self, name: "mimir")
        let view = WKWebView(frame: UIScreen.main.bounds, configuration: configuration)
        view.isOpaque = false
        view.backgroundColor = .clear
        view.uiDelegate = self
        view.navigationDelegate = self
        view.load(URLRequest(url: RoomPages.start))
        web = view
        park(view)
        return view
    }

    private func show(_ target: RoomTarget) {
        run("Phone.open(\(Self.json(["me": ["id": userId], "id": target.id, "title": target.title, "pomodoro": target.pomodoro])))")
    }

    private func run(_ script: String) {
        if ready { web?.evaluateJavaScript(script) }
    }

    private static func json(_ value: Any) -> String {
        (try? JSONSerialization.data(withJSONObject: value)).map { String(decoding: $0, as: UTF8.self) } ?? "null"
    }

    // MARK: Canlı olaylar

    /// Çekirdeğin oda ve arama olayları sayfaya olduğu gibi geçer.
    func receive(_ text: String) {
        let event = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any] ?? [:]
        let type = event["type"] as? String
        // Oda hiç açılmamış olsa da mola sesi çalsın.
        if type == "notice", UIApplication.shared.applicationState == .active { _ = page() }
        let script = "Phone.push(\(text))"
        if ready { run(script) } else if web != nil { queue.append(script) }
        if type == "room", let id = event["conversationId"] as? String, id == alarms.conversation { refreshAlarms() }
    }

    func online() {
        receive(#"{"type":"online"}"#)
        refreshAlarms()
    }

    // Sayacı başkası durdurur ya da atlatırsa kurulu mola sesleri de değişmeli.
    private func refreshAlarms() {
        guard let core, let id = alarms.conversation else { return }
        Task {
            let reply = await core.raw("room", Self.json(["conversationId": id, "action": "state"]))
            alarms.follow(reply: reply)
        }
    }

    private func follow(_ now: Voice) {
        voice = now
        UIApplication.shared.isIdleTimerDisabled = now.active
    }

    private func answer(_ id: Int, _ command: String, _ args: [String: Any]) async {
        guard let core else { return }
        let reply = await core.raw(command, Self.json(args))
        if command == "room" { alarms.follow(reply: reply) }
        run("Phone.reply(\(id), \(reply))")
    }
}

extension RoomHost: WKScriptMessageHandler {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let text = message.body as? String,
              let request = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any],
              let command = request["command"] as? String else { return }
        let args = request["args"] as? [String: Any] ?? [:]
        switch command {
        case "ready":
            ready = true
            if let target { show(target) }
            queue.forEach(run)
            queue = []
        case "voice":
            follow(Voice(active: args["active"] as? Bool ?? false, muted: args["muted"] as? Bool ?? false,
                         conversationId: args["conversationId"] as? String ?? "", title: args["title"] as? String ?? ""))
        case "bell":
            RoomAlarms.silent = args["silent"] as? Bool ?? false
            refreshAlarms()
        default:
            guard let id = request["id"] as? Int else { return }
            Task { await answer(id, command, args) }
        }
    }
}

extension RoomHost: WKUIDelegate, WKNavigationDelegate {
    func webView(_ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin,
                 initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType,
                 decisionHandler: @escaping @MainActor (WKPermissionDecision) -> Void) {
        decisionHandler(origin.protocol == RoomPages.scheme && type == .microphone ? .grant : .deny)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
        decisionHandler(action.request.url?.scheme == RoomPages.scheme ? .allow : .cancel)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        ready = false
        follow(Voice())
        webView.load(URLRequest(url: RoomPages.start))
    }
}

/// Sayfa yalnızca paketteki dosyalardan oluşur.
private final class RoomPages: NSObject, WKURLSchemeHandler {
    static let scheme = "mimir-oda"
    static let start = URL(string: "mimir-oda://localhost/room.html")!
    private static let types = ["html": "text/html", "css": "text/css", "js": "text/javascript", "webp": "image/webp"]

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url, let type = Self.types[url.pathExtension],
              let file = Bundle.main.url(forResource: url.lastPathComponent, withExtension: nil),
              let data = try? Data(contentsOf: file),
              let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1",
                                             headerFields: ["Content-Type": "\(type); charset=utf-8", "Content-Length": "\(data.count)"])
        else { return task.didFailWithError(URLError(.fileDoesNotExist)) }
        task.didReceive(response)
        task.didReceive(data)
        task.didFinish()
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}

private struct RoomPage: UIViewRepresentable {
    let target: RoomTarget

    func makeUIView(context: Context) -> UIView {
        let container = UIView()
        RoomHost.shared.attach(to: container, target)
        return container
    }

    func updateUIView(_ view: UIView, context: Context) {}

    static func dismantleUIView(_ view: UIView, coordinator: ()) {
        RoomHost.shared.detach(from: view)
    }
}

struct RoomView: View {
    let target: RoomTarget

    var body: some View {
        RoomPage(target: target)
            .id(target)
            .ignoresSafeArea(.container, edges: .bottom)
            .navigationTitle(target.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar(.hidden, for: .tabBar)
    }
}

/// Odadan çıkınca da aramada olduğu unutulmasın.
struct ActiveCallBar: View {
    @ObservedObject private var host = RoomHost.shared

    var body: some View {
        if host.voice.active {
            HStack {
                Text("\(host.voice.muted ? "🔇" : "🎙") Aramadasın: \(host.voice.title)")
                    .font(.footnote)
                    .lineLimit(1)
                Spacer()
                Button("Ayrıl") { host.leaveCall() }.font(.footnote.bold())
            }
            .padding(.horizontal)
            .padding(.vertical, 8)
            .background(.thinMaterial)
        }
    }
}

#if DEBUG
extension RoomHost {
    /// Derleme denetimi: sayfa açılıyor ve ses için gerekenler var mı?
    func check() async {
        _ = page()
        for _ in 0..<360 where !ready { try? await Task.sleep(for: .milliseconds(250)) }
        let script = """
            const picture = new Image();
            picture.src = "odul/goz.webp";
            await picture.decode().catch(() => {});
            return JSON.stringify({secure: isSecureContext, call: GroupCall.supported, id: typeof crypto.randomUUID, picture: picture.naturalWidth > 0});
            """
        let result = ready ? (try? await web?.callAsyncJavaScript(script, contentWorld: .page)) as? String : nil
        let file = URL.documentsDirectory.appendingPathComponent("oda.json")
        try? Data((result ?? "sayfa açılmadı").utf8).write(to: file)
    }
}
#endif
