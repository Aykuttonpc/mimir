import AVFoundation
import Combine
import Network
import UIKit
import UserNotifications
import WebRTC

/// Aramanın kurallarını yürüten ortak çekirdek. Oturum çekirdekte tektir; yenisi eskisinin yerine geçer.
@MainActor
final class CoreRules: CallRules {
    private let core: Core

    init(core: Core, session: String, muted: Bool) throws {
        self.core = core
        let _: Core.AnyValue? = try core.now("callStart", ["session": session, "muted": muted])
    }

    func handle(_ event: CallEvent) throws -> CallStep {
        try core.now("callEvent", ["event": event.json]) ?? CallStep()
    }
}

@MainActor
final class CoreCallServer: CallServer {
    struct Room: Decodable {
        var conversationId: String?
        var participants: [Participant]?
    }

    private let core: Core
    private let conversationId: String

    init(core: Core, conversationId: String) {
        self.core = core
        self.conversationId = conversationId
    }

    func join(_ session: String) async -> JoinReply {
        do {
            let room: Room? = try await core.query("joinCall", args(session))
            return .joined(room?.participants ?? [])
        } catch let error as CoreError where error.code != "network" {
            return .refused(error.message)
        } catch {
            return .offline(error.localizedDescription)
        }
    }

    func beat(_ session: String, muted: Bool, camera: Bool, screen: Bool) async -> BeatReply {
        do {
            let more: [String: Any] = ["muted": muted, "camera": camera, "screen": screen]
            let room: Room? = try await core.query("beatCall", args(session).merging(more) { $1 })
            return .alive(room?.participants ?? [])
        } catch let error as CoreError {
            switch error.code {
            case "camera_full", "screen_busy", "replaced", "ended": return .refused(code: error.code)
            case "gone": return .gone
            default: return .failed
            }
        } catch {
            return .failed
        }
    }

    func leave(_ session: String) async { try? await core.run("leaveCall", args(session)) }

    func send(_ session: String, toUser: String, toSession: String, body: String) async -> SendOutcome {
        guard let signal = try? JSONSerialization.jsonObject(with: Data(body.utf8)) else { return .failed }
        do {
            let more: [String: Any] = ["toUser": toUser, "toSession": toSession, "signal": signal]
            try await core.run("signalCall", args(session).merging(more) { $1 })
            return .sent
        } catch let error as CoreError where error.code == "needsApproval" {
            return .needsApproval
        } catch {
            return .failed
        }
    }

    private func args(_ session: String) -> [String: Any] { ["conversationId": conversationId, "session": session] }
}

/// Grup aramalarının ve birebir aramaların uygulamadaki tek girişi. Ekrandan bağımsızdır: ekran kapansa da arama sürer.
@MainActor
final class GroupCalls: ObservableObject {
    static let shared = GroupCalls()

    final class Active {
        let conversationId: String
        let title: String
        /// Birebir arama.
        let direct: Bool
        let engine: GroupCallEngine
        let camera: CameraFeed
        let screen: ScreenReceiver

        init(conversationId: String, title: String, direct: Bool, engine: GroupCallEngine, camera: CameraFeed, screen: ScreenReceiver) {
            self.conversationId = conversationId
            self.title = title
            self.direct = direct
            self.engine = engine
            self.camera = camera
            self.screen = screen
        }
    }

    struct Target: Identifiable, Equatable {
        let id: String
        let title: String
        var direct = false
    }

    /// Açık arama ekranı; boşsa arama arkada sürer.
    @Published var shown: Target?
    @Published private(set) var active: Active?
    @Published private(set) var call = GroupCallEngine.State()
    /// Sohbetlere göre aramadakiler; katılmadan önce de gösterilir.
    @Published private(set) var rosters: [String: [Participant]] = [:]
    /// Kullanıcıya bir kez gösterilecek kısa bilgi.
    @Published private(set) var notice: String?
    /// Bilgi, kullanıcı dokunana kadar durur.
    @Published private(set) var noticeStays = false
    /// Katılınmakta olan sohbet.
    @Published private(set) var joining: String?

    let audio = CallAudio()
    let ring: CallRing

    private var core: Core?
    private var userId = ""
    private var watch: AnyCancellable?
    private var onScreen = false
    private var roomOpen: String?
    private var turn: (at: ContinuousClock.Instant, servers: [RTCIceServer])?
    private var hideNotice: Task<Void, Never>?
    private let network = NWPathMonitor()
    private var path: String?

    private init() {
        let tone = RingTone()
        // Uygulama öndeyken çalar; arkadayken haberi sistem bildirimi verir.
        ring = CallRing(play: { if UIApplication.shared.applicationState == .active { tone.play() } }, hush: { tone.stop() })
        ring.onMissed = { [weak self] in self?.missed($0) }
        audio.onHeld = { [weak self] held in self?.active?.engine.setHeld(held) }
        network.pathUpdateHandler = { [weak self] path in
            let now = path.status == .satisfied ? path.availableInterfaces.first.map { "\($0.type)-\($0.name)" } ?? "ağ" : nil
            Task { @MainActor in self?.moved(to: now) }
        }
        network.start(queue: .main)
        NotificationCenter.default.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in self?.wentBackground() }
        }
        NotificationCenter.default.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in self?.refreshRinging() }
        }
    }

    func bind(core: Core, userId: String) {
        self.core = core
        if self.userId != userId { rosters = [:] }
        self.userId = userId
        turn = nil
    }

    /// Çıkıştan önce: aramadakiler ayrıldığımızı hemen görsün.
    func signOut() async {
        shown = nil
        ring.show([])
        if let engine = active?.engine {
            engine.leave()
            await engine.left()
        }
        core = nil
        userId = ""
        turn = nil
        rosters = [:]
    }

    func open(_ id: String, title: String, direct: Bool = false) {
        shown = Target(id: id, title: title, direct: direct)
        refresh(id)
    }

    /// Arkadaşı arar. Başka arama sürüyorsa önce sorulur.
    func dial(_ id: String, title: String) {
        open(id, title: title, direct: true)
        if active == nil { Task { await join(id, title: title, direct: true) } }
    }

    func join(_ id: String, title: String, direct: Bool = false) async {
        guard let core, joining == nil, !same(active?.conversationId, id) else { return }
        joining = id
        defer { joining = nil }
        ring.drop(id)
        guard await Self.allowed(.audio) else {
            return say("Aramaya katılmak için mikrofon izni gerekiyor. Ayarlar'dan açabilirsin.")
        }
        if let engine = active?.engine {
            engine.leave()
            await engine.left()
        }
        // Mikrofon yalnızca arama modunda ve ses oturumu hazırken açılır.
        guard await audio.start() else {
            await audio.stop()
            return say("Ses açılamadı. Süren bir telefon görüşmesi varsa bitirip yeniden dene.")
        }
        // Beklerken çıkış yapılmış olabilir.
        guard self.core === core else { return await audio.stop() }
        await begin(core, id, title, direct)
    }

    private func begin(_ core: Core, _ id: String, _ title: String, _ direct: Bool) async {
        let factory = PeerMedia.factory
        let camera = CameraFeed(factory: factory)
        let receiver = ScreenReceiver()
        let media = PeerMedia(factory: factory, servers: { [weak self] in await self?.servers() ?? [] },
                              camera: camera, screen: ScreenFeed(factory: factory, receiver: receiver))
        let engine = GroupCallEngine(server: CoreCallServer(core: core, conversationId: id), media: media) { session, muted in
            try CoreRules(core: core, session: session, muted: muted)
        }
        let mine = Active(conversationId: id, title: title, direct: direct, engine: engine, camera: camera, screen: receiver)
        engine.onRefused = { [weak self, weak receiver] source, code in
            let text = Self.refusal(source, code)
            if source == .screen { receiver?.drop(text) }
            self?.say(text)
        }
        camera.onLost = { [weak self, weak engine] in
            engine?.setCamera(false)
            self?.say("Kamera kapandı: başka bir uygulama kullanıyor olabilir.")
        }
        // Yayını kullanıcı sistem penceresinden başlatır; uzantı bağlanınca paylaşım istenir.
        receiver.onChange = { [weak engine] open in engine?.setScreen(open) }
        if ScreenSharing.available, let path = ScreenWire.socketPath() { receiver.listen(path) }
        active = mine
        call = engine.state
        listen()
        UIApplication.shared.isIdleTimerDisabled = onScreen
        watch = engine.$state.sink { [weak self] state in self?.changed(mine, state) }
        await engine.start()
    }

    private func changed(_ mine: Active, _ state: GroupCallEngine.State) {
        guard active === mine else { return }
        call = state
        RoomHost.shared.speaking(mine.conversationId, state.speaking.map { speaker in
            speaker == GroupCallEngine.me ? userId : state.view?.peers.first { $0.session == speaker }?.userId ?? speaker
        })
        guard state.ended else { return }
        watch = nil
        active = nil
        mine.screen.stop()
        UIApplication.shared.isIdleTimerDisabled = false
        if let reason = state.reason { say(reason) }
        // Biten birebir aramanın ekranında yapılacak iş kalmaz.
        if mine.direct, same(shown?.id, mine.conversationId) { shown = nil }
        Task { if active == nil, joining == nil { await audio.stop() } }
    }

    func leave() {
        active?.engine.leave()
        shown = nil
    }

    func setMuted(_ muted: Bool) { active?.engine.setMuted(muted) }
    func switchCamera() { Task { await active?.camera.switchCamera() } }

    func setCamera(_ on: Bool) async {
        guard let engine = active?.engine else { return }
        if on, await !Self.allowed(.video) {
            return say("Kamera izni kapalı. Ayarlar'dan açabilirsin.")
        }
        // İzin penceresi açıkken arama bitmiş olabilir.
        if active?.engine === engine { engine.setCamera(on) }
    }

    func stopScreen() { active?.engine.setScreen(false) }

    /// Telefon görüşmesi bitince sistem haber vermezse kullanıcı kendisi sürdürür.
    func resume() async {
        if await audio.resume() {
            active?.engine.setHeld(false)
        } else {
            say("Ses açılamadı. Telefon görüşmesi sürüyor olabilir.")
        }
    }

    func show(_ showing: Showing, pinned: String?) {
        onScreen = showing != .hidden
        listen()
        UIApplication.shared.isIdleTimerDisabled = active != nil && onScreen
        active?.engine.show(showing, pinned: pinned)
    }

    /// Oda sayfası da konuşanı gösterir; ses düzeyi yalnızca bir gösteren varken ölçülür.
    func room(open id: String?) {
        roomOpen = id
        listen()
    }

    private func listen() {
        active?.engine.listening = onScreen || (roomOpen != nil && same(roomOpen, active?.conversationId))
    }

    func say(_ text: String, stays: Bool = false) {
        notice = text
        noticeStays = stays
        UIAccessibility.post(notification: .announcement, argument: text)
        hideNotice?.cancel()
        guard !stays else { return }
        hideNotice = Task {
            try? await Task.sleep(for: .seconds(5))
            if !Task.isCancelled { notice = nil }
        }
    }

    func dismissNotice() {
        notice = nil
        noticeStays = false
    }

    // MARK: Gelen arama

    func accept(_ call: RingingCall) {
        ring.drop(call.conversationId)
        Task {
            if shown == nil { await Self.closeSheets() }
            open(call.conversationId, title: call.callerUsername, direct: true)
            await join(call.conversationId, title: call.callerUsername, direct: true)
        }
    }

    func decline(_ call: RingingCall) {
        ring.drop(call.conversationId)
        guard let core else { return }
        Task { try? await core.run("declineCall", ["conversationId": call.conversationId]) }
    }

    func ringing(_ calls: [RingingCall]) {
        ring.show(calls.filter { !same($0.conversationId, active?.conversationId) && !same($0.conversationId, joining) })
    }

    func settled(_ id: String, _ reason: String) {
        if ring.settle(id, reason) != nil { return }
        guard reason != "answered", let active, same(active.conversationId, id) else { return }
        active.engine.settled()
        if let text = Self.farewell(reason, active.title) { say(text) }
    }

    /// Kopukken biten arama bildirilmez; bağlanınca liste yeniden gelir.
    func offline() { ring.show([]) }

    // Uyuyan uygulamanın bağlantısı kopmuş olabilir; bildirime dokunan kullanıcı beklemesin.
    private func refreshRinging() {
        guard let core else { return }
        let version = ring.version
        Task {
            guard let calls: [RingingCall] = try? await core.query("ringingCalls"),
                  self.core === core, ring.version == version else { return }
            ringing(calls)
        }
    }

    private func missed(_ call: RingingCall) {
        say("Cevapsız arama: \(call.callerUsername)", stays: true)
        guard UIApplication.shared.applicationState != .active else { return }
        // Arayanın adı kilit ekranında görünmesin.
        let content = UNMutableNotificationContent()
        content.title = "Mimir"
        content.body = "Cevapsız araman var."
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: "cevapsiz-\(call.id)", content: content, trigger: nil))
    }

    // Üstünde sayfa açıkken sistem arama ekranını göstermez.
    static func closeSheets() async {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        let covered = windows.compactMap(\.rootViewController).filter { $0.presentedViewController != nil }
        guard !covered.isEmpty else { return }
        covered.forEach { $0.dismiss(animated: false) }
        try? await Task.sleep(for: .milliseconds(300))
    }

    static func farewell(_ reason: String, _ name: String) -> String? {
        switch reason {
        case "declined": "\(name) aramayı reddetti."
        case "missed": "\(name) yanıt vermedi."
        case "ended": "\(name) ile arama bitti."
        default: nil
        }
    }

    // MARK: Sunucu

    func refresh(_ id: String) {
        guard let core else { return }
        Task {
            guard let room: CoreCallServer.Room = try? await core.query("groupCall", ["conversationId": id]) else { return }
            roster(id, room.participants ?? [])
        }
    }

    /// Bağlantı koptuğu sırada giren çıkanlar bildirilmez; durum yeniden okunur.
    func online() {
        Set(rosters.keys).union([active?.conversationId].compactMap { $0?.lowercased() }).forEach { refresh($0) }
    }

    func participants(_ id: String) -> [Participant] { rosters[id.lowercased()] ?? [] }

    func receive(_ text: String) {
        struct Update: Decodable {
            let type: String
            let state: CoreCallServer.Room?
        }
        let data = Data(text.utf8)
        guard let update = try? JSONDecoder().decode(Update.self, from: data) else { return }
        if update.type == "call" {
            if let state = update.state, let id = state.conversationId { roster(id, state.participants ?? []) }
            return
        }
        guard let event = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let signal = event["signal"] as? [String: Any], let active,
              same(signal["conversationId"] as? String, active.conversationId),
              let user = signal["fromUserId"] as? String, let session = signal["fromSession"] as? String,
              let inner = signal["signal"], let body = try? JSONSerialization.data(withJSONObject: inner) else { return }
        active.engine.signal(fromUser: user, fromSession: session, body: String(decoding: body, as: UTF8.self))
    }

    private func roster(_ id: String, _ people: [Participant]) {
        rosters[id.lowercased()] = people
        if let active, same(active.conversationId, id) { active.engine.roster(people) }
    }

    // Her kişi için ayrı sorulmaz; alınamadıysa sonraki bağlantı yeniden dener.
    private func servers() async -> [RTCIceServer] {
        struct Turn: Decodable {
            let urls: [String]
            let username: String?
            let credential: String?
        }
        if let turn, turn.at.duration(to: .now) < .seconds(300) { return turn.servers }
        guard let core, let reply: Turn = try? await core.query("turnCredentials"), !reply.urls.isEmpty else { return [] }
        let servers = [RTCIceServer(urlStrings: reply.urls, username: reply.username, credential: reply.credential)]
        turn = (.now, servers)
        return servers
    }

    // MARK: Telefonun durumu

    private func moved(to now: String?) {
        defer { if now != nil { path = now } }
        if let now, let path, now != path { active?.engine.networkChanged() }
    }

    // Sistem arka planda kamerayı zaten durdurur; karşıda donmuş görüntü kalmasın.
    private func wentBackground() {
        guard let engine = active?.engine, let view = call.view, view.camera || view.cameraPending else { return }
        engine.setCamera(false)
        say("Uygulama arka plana geçince kameran kapandı.")
    }

    private static func allowed(_ media: AVMediaType) async -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: media) {
        case .authorized: true
        case .notDetermined: await AVCaptureDevice.requestAccess(for: media)
        default: false
        }
    }

    private func same(_ a: String?, _ b: String?) -> Bool { a?.lowercased() == b?.lowercased() }

    static func refusal(_ source: CallSource, _ code: String) -> String {
        switch (source, code) {
        case (_, "camera_full"): "Aynı anda en fazla 4 kamera açılabilir."
        case (_, "screen_busy"): "Şu anda başka biri ekranını paylaşıyor."
        case (.camera, _): "Kamera açılamadı."
        case (.screen, _): "Ekran paylaşımı başlatılamadı."
        }
    }
}

/// Ekran paylaşımı ayrı bir yayın uzantısı ister; pakette yoksa ya da ortak klasör imzaya
/// eklenmemişse düğmesi hiç gösterilmez.
enum ScreenSharing {
    static let extensionId = "com.aykutcincik.mimir.ekran"

    static let available: Bool = {
        guard let plugins = Bundle.main.builtInPlugInsURL,
              FileManager.default.fileExists(atPath: plugins.appendingPathComponent("MimirEkran.appex").path) else { return false }
        return ScreenWire.socketPath() != nil
    }()
}
