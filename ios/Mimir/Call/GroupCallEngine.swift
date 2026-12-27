import Foundation
import WebRTC

enum JoinReply {
    case joined([Participant])
    case refused(String)
    /// Geçici sorun; süren aramaya dönülüyorsa yeniden denenir.
    case offline(String)
}

enum BeatReply {
    case alive([Participant])
    case refused(code: String)
    case gone, failed
}

/// Aramanın sunucusu. Sinyaller burada mühürlenir.
@MainActor
protocol CallServer: AnyObject {
    func join(_ session: String) async -> JoinReply
    func beat(_ session: String, muted: Bool, camera: Bool, screen: Bool) async -> BeatReply
    func leave(_ session: String) async
    func send(_ session: String, toUser: String, toSession: String, body: String) async -> SendOutcome
}

/// Tek oturumun kuralları (ortak çekirdekteki `CallCore`).
@MainActor
protocol CallRules: AnyObject {
    func handle(_ event: CallEvent) throws -> CallStep
}

struct LinkVideo {
    let camera: RTCVideoTrack?
    let screen: RTCVideoTrack?
}

/// Tek kişiyle kurulan bağlantı.
@MainActor
protocol MediaLink: AnyObject {
    /// Karşının görüntü kanalları; açıklamalar yerleşmeden boştur.
    var video: LinkVideo? { get }
    func offer() async throws -> String
    func answer(_ sdp: String) async throws -> String
    func accept(_ sdp: String) async throws
    func send(_ plan: SendPlan)
    /// Karşının anlık ses düzeyi, 0..1.
    func level() async -> Double
    func close()
}

/// Mikrofon, kamera, ekran ve bağlantılar.
@MainActor
protocol CallMedia: AnyObject {
    func link(onState: @escaping @MainActor (LinkState) -> Void) -> MediaLink
    /// Yakalama başlamadıysa `false`.
    func start(_ source: CallSource) async -> Bool
    func stop(_ source: CallSource)
    func setMuted(_ muted: Bool)
    /// Telefon görüşmesi sırasında ötekilerin sesi de kesilir.
    func setDeaf(_ deaf: Bool)
    func ownLevel() async -> Double
    func close()
}

/// Bir grup aramasını yürütür: kuralları ortak çekirdek verir, burası uygular.
/// Bütün durum ana iş parçacığında ve sırayla değişir.
@MainActor
final class GroupCallEngine: ObservableObject {
    static let me = "ben"

    struct State {
        var joining = true
        var ended = false
        /// Kullanıcı kendisi ayrılmadıysa aramanın neden bittiği.
        var reason: String?
        var muted = false
        var held = false
        /// İlk katılış bitene kadar boştur.
        var view: CallView?
        var videos: [String: LinkVideo] = [:]
        /// Konuşan oturumlar; kendimiz `me`.
        var speaking: Set<String> = []
    }

    struct Pace {
        var tick = Duration.milliseconds(400)
        var level = Duration.milliseconds(500)
        var rejoin = Duration.seconds(3)
        var tries = 30
    }

    @Published private(set) var state = State()

    /// Kamera ya da ekran kullanıcı istemeden kapandı ya da hiç açılamadı.
    var onRefused: (CallSource, _ code: String) -> Void = { _, _ in }
    /// Konuşanı gösteren bir ekran açık mı; değilse ses düzeyi boşuna ölçülmez.
    var listening = true

    private let server: CallServer
    private let media: CallMedia
    private let newRules: (_ session: String, _ muted: Bool) throws -> CallRules
    private let newSession: () -> String
    private let pace: Pace

    private var round: Round?
    private var showing = Showing.full
    private var pinned: String?
    private var farewell: Task<Void, Never>?

    var session: String? { round?.session }

    init(server: CallServer, media: CallMedia, pace: Pace = Pace(),
         newSession: @escaping () -> String = { UUID().uuidString.lowercased() },
         newRules: @escaping (_ session: String, _ muted: Bool) throws -> CallRules) {
        self.server = server
        self.media = media
        self.pace = pace
        self.newSession = newSession
        self.newRules = newRules
    }

    func start() async {
        guard round == nil, !state.ended else { return }
        await enter(again: false)
    }

    func leave() { finish(nil) }

    /// Çıkış yaparken: sunucu ayrıldığımızı öğrenmeden oturum kapanmasın.
    func left() async { await farewell?.value }

    func setMuted(_ muted: Bool) {
        guard !state.ended else { return }
        state.muted = muted
        applyMute()
    }

    /// Telefon görüşmesi araya girince ses iki yönde de durur; seçilen sessizlik durumu bozulmaz.
    func setHeld(_ held: Bool) {
        guard !state.ended, state.held != held else { return }
        state.held = held
        media.setDeaf(held)
        applyMute()
    }

    func setCamera(_ on: Bool) { round?.handle(.setCamera(on)) }
    func setScreen(_ on: Bool) { round?.handle(.setScreen(on)) }
    func settled() { round?.handle(.settled) }
    func networkChanged() { round?.handle(.networkChanged) }
    func roster(_ participants: [Participant]) { round?.handle(.roster(participants)) }

    func signal(fromUser: String, fromSession: String, body: String) {
        round?.handle(.signal(fromUser: fromUser, fromSession: fromSession, body: body))
    }

    func show(_ showing: Showing, pinned: String?) {
        self.showing = showing
        self.pinned = pinned
        round?.handle(.setShowing(showing, pinned: pinned))
    }

    private var quiet: Bool { state.muted || state.held }

    private func applyMute() {
        media.setMuted(quiet)
        round?.handle(.setMuted(quiet))
    }

    private func enter(again: Bool) async {
        let mine: Round
        do {
            let session = newSession()
            mine = Round(self, session: session, rules: try newRules(session, quiet))
        } catch {
            return finish(error.localizedDescription)
        }
        round = mine
        media.setMuted(quiet)
        state.joining = true
        state.view = nil
        state.videos = [:]
        state.speaking = []
        mine.handle(.setShowing(showing, pinned: pinned))
        var tries = 0
        while true {
            let reply = await server.join(mine.session)
            guard round === mine else {
                // İstek yoldayken ayrıldık: sunucuda boş bir katılımcı kalmasın.
                if case .refused = reply { return }
                return await server.leave(mine.session)
            }
            switch reply {
            case .joined(let participants): return mine.joined(participants)
            case .refused(let message): return finish(message)
            case .offline(let message):
                tries += 1
                if !again || tries >= pace.tries { return finish(message) }
                try? await Task.sleep(for: pace.rejoin)
                if round !== mine { return }
            }
        }
    }

    private func finish(_ reason: String?) {
        guard !state.ended else { return }
        let last = round
        round = nil
        last?.close()
        media.close()
        var now = state
        now.joining = false
        now.ended = true
        now.reason = reason
        now.view = nil
        now.videos = [:]
        now.speaking = []
        if let last, last.live {
            farewell = Task { [server] in await server.leave(last.session) }
        }
        state = now
    }

    /// Sunucudaki tek oturum. Oturum düşünce yenisi kurulur; eskisinden geç gelen sonuçlar yok sayılır.
    @MainActor
    private final class Round {
        let session: String
        private(set) var live = false

        // Arama biterken döngü kırılır; yoldaki işler motoru yaşatır.
        private let engine: GroupCallEngine
        private let rules: CallRules
        private var links: [Int64: MediaLink] = [:]
        private var wanted: Set<CallSource> = []
        private var work: [Task<Void, Never>] = []
        private var step = CallStep()

        init(_ engine: GroupCallEngine, session: String, rules: CallRules) {
            self.engine = engine
            self.session = session
            self.rules = rules
        }

        private var current: Bool { engine.round === self }

        func joined(_ participants: [Participant]) {
            live = true
            engine.state.joining = false
            handle(.joined(participants))
            publish()
            repeating(engine.pace.tick) { $0.handle(.tick) }
            repeating(engine.pace.level) { if $0.engine.listening { await $0.listen() } }
        }

        private func repeating(_ pause: Duration, _ body: @escaping @MainActor (Round) async -> Void) {
            work.append(Task { [weak self] in
                while !Task.isCancelled {
                    try? await Task.sleep(for: pause)
                    guard !Task.isCancelled, let self, self.current else { return }
                    await body(self)
                }
            })
        }

        func handle(_ event: CallEvent) {
            guard current else { return }
            do {
                step = try rules.handle(event)
            } catch {
                return engine.finish("Arama sürdürülemedi: \(error.localizedDescription)")
            }
            for action in step.actions where current { perform(action) }
        }

        func close() {
            work.forEach { $0.cancel() }
            work = []
            links.values.forEach { $0.close() }
            links = [:]
            for source in wanted { engine.media.stop(source) }
            wanted = []
        }

        private func perform(_ action: CallAction) {
            let engine = self.engine, session = self.session
            switch action {
            case .createOffer(let link): describe(link) { try await $0.offer() }
            case .createAnswer(let link, let sdp): describe(link) { try await $0.answer(sdp) }
            case .applyAnswer(let id, let sdp):
                guard let link = links[id] else { return }
                Task {
                    do {
                        try await link.accept(sdp)
                        publish()
                    } catch {
                        if links[id] === link { handle(.link(id, .failed)) }
                    }
                }
            case .closeLink(let id): links.removeValue(forKey: id)?.close()
            case .send(let ticket, let user, let to, let body):
                Task { handle(.sendDone(ticket: ticket, await engine.server.send(session, toUser: user, toSession: to, body: body))) }
            case .beat(let ticket, let muted, let camera, let screen):
                Task {
                    switch await engine.server.beat(session, muted: muted, camera: camera, screen: screen) {
                    case .alive(let people): handle(.beatOk(ticket: ticket, people))
                    case .refused(let code): handle(.beatRefused(ticket: ticket, code: code))
                    case .gone: handle(.beatGone(ticket: ticket))
                    case .failed: handle(.beatFailed(ticket: ticket))
                    }
                }
            case .start(let source): start(source)
            case .stop(let source):
                wanted.remove(source)
                engine.media.stop(source)
                publish()
            case .refused(let source, let code): engine.onRefused(source, code)
            case .rejoin:
                live = false
                engine.round = nil
                close()
                // Çağrı bitmeden yeni oturum kurulmasın; araya giren ayrılış geçerli kalır.
                Task { if !engine.state.ended, engine.round == nil { await engine.enter(again: true) } }
            case .replaced: engine.finish("Aramaya başka bir cihazından girdin, burada kapandı.")
            case .end: engine.finish("Bağlantı uzun süre gelmedi, arama kapandı.")
            case .hungUp: engine.finish(nil)
            case .changed: publish()
            }
        }

        private func describe(_ id: Int64, _ make: @escaping @MainActor (MediaLink) async throws -> String) {
            let link = engine.media.link { [weak self] state in
                guard let self, self.links[id] != nil else { return }
                self.handle(.link(id, state))
            }
            links[id] = link
            Task {
                let sdp = try? await make(link)
                guard links[id] === link else { return }
                if let sdp { handle(.localSdp(link: id, sdp: sdp)) } else { handle(.localSdpFailed(link: id)) }
                publish()
            }
        }

        private func start(_ source: CallSource) {
            wanted.insert(source)
            Task {
                let started = await engine.media.start(source)
                if !wanted.contains(source) {
                    // Başlarken vazgeçildiyse yakalama açık kalmasın.
                    engine.media.stop(source)
                } else if !started {
                    handle(source == .camera ? .setCamera(false) : .setScreen(false))
                    engine.onRefused(source, "failed")
                } else {
                    // Hatlar, kaynağın kanalı oluşunca bağlanır.
                    publish()
                }
            }
        }

        private func publish() {
            guard current, live else { return }
            for plan in step.plan { links[plan.link]?.send(plan) }
            var videos: [String: LinkVideo] = [:]
            for peer in step.view.peers {
                if let link = peer.link, let video = links[link]?.video { videos[peer.session] = video }
            }
            var now = engine.state
            now.view = step.view
            now.videos = videos
            engine.state = now
        }

        private func listen() async {
            guard let view = engine.state.view else { return }
            var loud: Set<String> = []
            if !view.muted, await engine.media.ownLevel() > 0.02 { loud.insert(GroupCallEngine.me) }
            for peer in view.peers where !peer.muted {
                if let id = peer.link, let link = links[id], await link.level() > 0.02 { loud.insert(peer.session) }
            }
            if current, loud != engine.state.speaking { engine.state.speaking = loud }
        }
    }
}
