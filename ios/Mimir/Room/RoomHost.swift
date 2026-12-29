import SwiftUI
import WebKit

struct RoomTarget: Hashable {
    let id: String
    let title: String
    /// Planlama sekmesiyle açılır.
    var plan = false

    /// Odasız açılış: sayfa yalnızca Mimir'in Hikâyesi'ni gösterir.
    static let story = RoomTarget(id: "", title: "Mimir’in Hikâyesi")
}

/// Pomodoro odasını çizen sayfayı barındırır. Tek ve kalıcıdır:
/// odadan çıkınca mola sesi ve sayaç sürsün diye.
@MainActor
final class RoomHost: NSObject {
    static let shared = RoomHost()

    private var core: Core?
    private var userId = ""
    private var web: WKWebView?
    private var ready = false
    private var target: RoomTarget?
    private var queue: [String] = []
    private let alarms = RoomAlarms()
    private var lastSpeaking = ""
    /// Hikâye sayfanın içinden kapatıldı.
    fileprivate var closeStory: (() -> Void)?
    /// Sayfadaki Sohbet sekmesi.
    fileprivate var openChat: (() -> Void)?

    func bind(core: Core, userId: String) {
        if self.userId != userId { close() }
        self.core = core
        self.userId = userId
    }

    func signOut() {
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
        lastSpeaking = ""
        alarms.clear()
        GroupCalls.shared.room(open: nil)
    }

    // MARK: Ekran

    fileprivate func attach(to container: UIView, _ target: RoomTarget) {
        let view = page()
        view.frame = container.bounds
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        container.addSubview(view)
        self.target = target
        GroupCalls.shared.room(open: target == .story ? nil : target.id)
        if ready { show(target) }
    }

    fileprivate func detach(from container: UIView) {
        guard let web, web.superview === container else { return }
        target = nil
        GroupCalls.shared.room(open: nil)
        run("Phone.close()")
        park(web)
    }

    // Pencerede olmayan sayfayı sistem uyutur; mola sesi için ekranın arkasında durur.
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
        view.navigationDelegate = self
        view.load(URLRequest(url: RoomPages.start))
        web = view
        park(view)
        return view
    }

    private func show(_ target: RoomTarget) {
        if target == .story { return run("Phone.story(\(Self.json(["id": userId])))") }
        let options = Self.json(["me": ["id": userId], "id": target.id, "title": target.title,
                                 "view": target.plan ? "plan" : "room"])
        run("Phone.open(\(options))")
    }

    private func run(_ script: String) {
        if ready { web?.evaluateJavaScript(script) }
    }

    private static func json(_ value: Any) -> String {
        (try? JSONSerialization.data(withJSONObject: value)).map { String(decoding: $0, as: UTF8.self) } ?? "null"
    }

    // MARK: Canlı olaylar

    /// Oda sayfası da kimin konuştuğunu gösterir.
    func speaking(_ conversationId: String, _ users: [String]) {
        let now = Self.json(["type": "voice", "conversationId": conversationId, "speaking": users])
        guard ready, now != lastSpeaking else { return }
        lastSpeaking = now
        run("Phone.push(\(now))")
    }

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

    private func answer(_ id: Int, _ command: String, _ args: [String: Any]) async {
        guard let core else { return }
        let reply = await core.raw(command, Self.json(args))
        // Hikâye odayı yalnızca seviye için okur; mola sesi kurulmaz.
        if command == "room", target != .story { alarms.follow(reply: reply) }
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
        case "closeStory":
            if target == .story { closeStory?() }
        case "openChat":
            openChat?()
        case "youtube":
            let video = args["video"] as? String ?? ""
            let seconds = (args["seconds"] as? NSNumber)?.intValue ?? 0
            if video.range(of: "^[A-Za-z0-9_-]{11}$", options: .regularExpression) != nil,
               let page = URL(string: "https://www.youtube.com/watch?v=\(video)&t=\(seconds)s") {
                UIApplication.shared.open(page)
            }
        case "openCall":
            guard let id = args["conversationId"] as? String else { return }
            GroupCalls.shared.open(id, title: args["title"] as? String ?? "")
        case "bell":
            RoomAlarms.silent = args["silent"] as? Bool ?? false
            refreshAlarms()
        default:
            guard let id = request["id"] as? Int else { return }
            Task { await answer(id, command, args) }
        }
    }
}

extension RoomHost: WKNavigationDelegate {
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
        decisionHandler(action.request.url?.scheme == RoomPages.scheme ? .allow : .cancel)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        ready = false
        webView.load(URLRequest(url: RoomPages.start))
    }
}

/// Sayfa yalnızca paketteki dosyalardan oluşur.
private final class RoomPages: NSObject, WKURLSchemeHandler {
    static let scheme = "mimir-oda"
    static let start = URL(string: "mimir-oda://localhost/room.html")!
    private static let types = ["html": "text/html", "css": "text/css", "js": "text/javascript", "webp": "image/webp",
                                "glb": "model/gltf-binary"]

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
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        RoomPage(target: target)
            .id(target)
            .ignoresSafeArea(.container, edges: .bottom)
            .background(Theme.bg.ignoresSafeArea())
            .navigationTitle(target.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar(.hidden, for: .tabBar)
            .onAppear { RoomHost.shared.openChat = { dismiss() } }
            .onDisappear { RoomHost.shared.openChat = nil }
    }
}

/// Gezinme çubuğu durur ki kenardan kaydırarak geri dönülebilsin.
struct StoryView: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        RoomView(target: .story)
            .onAppear { RoomHost.shared.closeStory = { dismiss() } }
            .onDisappear { RoomHost.shared.closeStory = nil }
    }
}

#if DEBUG
extension RoomHost {
    /// Derleme denetimi: sayfa açılıyor ve gerekenler var mı?
    func check() async {
        _ = page()
        for _ in 0..<360 where !ready { try? await Task.sleep(for: .milliseconds(250)) }
        let script = """
            const picture = new Image();
            picture.src = "odul/goz.webp";
            await picture.decode().catch(() => {});
            return JSON.stringify({secure: isSecureContext, id: typeof crypto.randomUUID, picture: picture.naturalWidth > 0});
            """
        let result = ready ? (try? await web?.callAsyncJavaScript(script, contentWorld: .page)) as? String : nil
        let file = URL.documentsDirectory.appendingPathComponent("oda.json")
        try? Data((result ?? "sayfa açılmadı").utf8).write(to: file)
    }
}
#endif
