import XCTest
@testable import Mimir

/// Çekirdeğin kararlarını uygulayan taraf; kuralların kendisi crypto/tests/call.rs'te sınanır.
@MainActor
final class GroupCallEngineTests: XCTestCase {
    private final class Rules: CallRules {
        let session: String
        let muted: Bool
        var events: [CallEvent] = []
        var answers: [[CallAction]] = []

        init(_ session: String, _ muted: Bool) {
            self.session = session
            self.muted = muted
        }

        func handle(_ event: CallEvent) throws -> CallStep {
            var step = CallStep()
            step.view.muted = muted
            if event == .tick { return step }
            events.append(event)
            if !answers.isEmpty { step.actions = answers.removeFirst() }
            return step
        }
    }

    private final class Server: CallServer {
        var calls: [String] = []
        var joins: () async -> JoinReply = { .joined([]) }
        var beats: BeatReply = .alive([])
        var sends = SendOutcome.sent

        func join(_ session: String) async -> JoinReply {
            calls.append("join \(session)")
            return await joins()
        }

        func beat(_ session: String, muted: Bool, camera: Bool, screen: Bool) async -> BeatReply { beats }
        func leave(_ session: String) async { calls.append("leave \(session)") }

        func send(_ session: String, toUser: String, toSession: String, body: String) async -> SendOutcome {
            calls.append("send \(toSession) \(body)")
            return sends
        }
    }

    private final class Link: MediaLink {
        let onState: @MainActor (LinkState) -> Void
        let fails: Bool
        var closed = false
        let video: LinkVideo? = nil

        init(fails: Bool, onState: @escaping @MainActor (LinkState) -> Void) {
            self.fails = fails
            self.onState = onState
        }

        func offer() async throws -> String { try made("teklif") }
        func answer(_ sdp: String) async throws -> String { try made("yanıt") }
        func accept(_ sdp: String) async throws { _ = try made("") }
        func send(_ plan: SendPlan) {}
        func level() async -> Double { 0 }
        func close() { closed = true }

        private func made(_ text: String) throws -> String {
            if fails { throw LinkError.failed }
            return text
        }
    }

    private final class Media: CallMedia {
        var links: [Link] = []
        var calls: [String] = []
        var fails = false
        var starts: () async -> Bool = { true }
        var muted = false
        var deaf = false
        var closed = false

        func link(onState: @escaping @MainActor (LinkState) -> Void) -> MediaLink {
            let link = Link(fails: fails, onState: onState)
            links.append(link)
            return link
        }

        func start(_ source: CallSource) async -> Bool {
            calls.append("start \(source)")
            return await starts()
        }

        func stop(_ source: CallSource) { calls.append("stop \(source)") }
        func setMuted(_ muted: Bool) { self.muted = muted }
        func setDeaf(_ deaf: Bool) { self.deaf = deaf }
        func ownLevel() async -> Double { 0 }
        func close() { closed = true }
    }

    /// Sınamanın elle açtığı kapı.
    @MainActor
    private final class Gate<T> {
        private var value: T?
        func open(_ value: T) { self.value = value }
        func wait() async -> T {
            while true {
                if let value { return value }
                try? await Task.sleep(for: .milliseconds(5))
            }
        }
    }

    private let server = Server()
    private let media = Media()
    private var rules: [Rules] = []
    private var refused: [String] = []

    private func engine() -> GroupCallEngine {
        var pace = GroupCallEngine.Pace()
        pace.rejoin = .milliseconds(5)
        pace.tries = 5
        var count = 0
        let engine = GroupCallEngine(server: server, media: media, pace: pace, newSession: {
            count += 1
            return "s\(count)"
        }, newRules: { session, muted in
            let made = Rules(session, muted)
            self.rules.append(made)
            return made
        })
        engine.onRefused = { source, code in self.refused.append("\(source) \(code)") }
        return engine
    }

    /// Aramaya girer; çekirdeğin sonraki olaya vereceği cevap `answer`.
    private func joined(_ answer: CallAction...) async -> GroupCallEngine {
        let engine = self.engine()
        await engine.start()
        if !answer.isEmpty { rules.last!.answers.append(answer) }
        return engine
    }

    private func has(_ event: CallEvent, file: StaticString = #filePath, line: UInt = #line) async {
        await until("\(event) gelmedi", file: file, line: line) { self.rules.last!.events.contains(event) }
    }

    func testTeklifHazirlanirVeGonderilir() async {
        let engine = await joined(.createOffer(link: 7))
        XCTAssertFalse(engine.state.joining)
        engine.roster([])
        await has(.localSdp(link: 7, sdp: "teklif"))

        rules.last!.answers.append([.send(ticket: 3, toUser: "ali", toSession: "karsi", body: "{}")])
        media.links[0].onState(.connected)
        await has(.link(7, .connected))
        await has(.sendDone(ticket: 3, .sent))
        XCTAssertTrue(server.calls.contains("send karsi {}"))
        engine.leave()
    }

    func testYanitHazirlanamazsaCekirdekOgrenir() async {
        media.fails = true
        let engine = await joined(.createAnswer(link: 1, sdp: "uzak"))
        engine.roster([])
        await has(.localSdpFailed(link: 1))
        rules.last!.answers.append([.applyAnswer(link: 1, sdp: "yanıt")])
        engine.roster([])
        await has(.link(1, .failed))
        engine.leave()
    }

    func testUlasmayanSinyalBasarisizSayilir() async {
        server.sends = .failed
        let engine = await joined(.send(ticket: 1, toUser: "ali", toSession: "karsi", body: "{}"))
        engine.roster([])
        await has(.sendDone(ticket: 1, .failed))
        engine.leave()
    }

    func testSunucuYanitlariCekirdegeDogruGecer() async {
        let engine = await joined()
        let expected: [(BeatReply, CallEvent)] = [
            (.alive([]), .beatOk(ticket: 1, [])), (.refused(code: "camera_full"), .beatRefused(ticket: 1, code: "camera_full")),
            (.refused(code: "replaced"), .beatRefused(ticket: 1, code: "replaced")),
            (.refused(code: "ended"), .beatRefused(ticket: 1, code: "ended")),
            (.gone, .beatGone(ticket: 1)), (.failed, .beatFailed(ticket: 1)),
        ]
        for (reply, event) in expected {
            server.beats = reply
            rules.last!.answers.append([.beat(ticket: 1, muted: false, camera: true, screen: false)])
            engine.roster([])
            await has(event)
        }
        engine.leave()
    }

    func testAcilamayanKameraGeriAlinirVeSoylenir() async {
        media.starts = { false }
        let engine = await joined(.start(.camera))
        engine.setCamera(true)
        await has(.setCamera(false))
        XCTAssertEqual(refused, ["camera failed"])
        engine.leave()
    }

    func testBaslarkenVazgecilenEkranAcikKalmaz() async {
        let gate = Gate<Bool>()
        media.starts = { await gate.wait() }
        let engine = await joined(.start(.screen))
        engine.setScreen(true)
        await until("başlamadı") { self.media.calls == ["start screen"] }
        rules.last!.answers.append([.stop(.screen)])
        engine.setScreen(false)
        gate.open(true)
        await until("yakalama açık kaldı") { self.media.calls == ["start screen", "stop screen", "stop screen"] }
        XCTAssertEqual(refused, [])
        engine.leave()
    }

    func testAyrilincaHerSeyKapanir() async {
        let engine = await joined(.createOffer(link: 1), .start(.camera))
        engine.roster([])
        await has(.localSdp(link: 1, sdp: "teklif"))
        engine.leave()
        engine.leave()
        await engine.left()
        XCTAssertTrue(engine.state.ended)
        XCTAssertNil(engine.state.reason)
        XCTAssertNil(engine.session)
        XCTAssertTrue(media.closed && media.links[0].closed)
        XCTAssertTrue(media.calls.contains("stop camera"))
        XCTAssertEqual(server.calls, ["join s1", "leave s1"])

        let before = rules[0].events.count
        engine.setCamera(true)
        XCTAssertEqual(rules[0].events.count, before)
    }

    func testKatilirkenAyrilanSunucudaKalmaz() async {
        let gate = Gate<JoinReply>()
        server.joins = { await gate.wait() }
        let engine = self.engine()
        let start = Task { await engine.start() }
        await until("katılma istenmedi") { self.server.calls == ["join s1"] }
        engine.leave()
        XCTAssertTrue(engine.state.ended)
        gate.open(.joined([]))
        await start.value
        XCTAssertEqual(server.calls, ["join s1", "leave s1"])
    }

    func testDoluAramaNedeniniSoyler() async {
        server.joins = { .refused("Arama dolu.") }
        let engine = await joined()
        XCTAssertTrue(engine.state.ended && media.closed)
        XCTAssertEqual(engine.state.reason, "Arama dolu.")
    }

    func testIlkKatilistaAgYoksaBeklenmez() async {
        server.joins = { .offline("Sunucuya ulaşılamadı.") }
        let engine = await joined()
        XCTAssertEqual(engine.state.reason, "Sunucuya ulaşılamadı.")
        XCTAssertEqual(server.calls, ["join s1"])
    }

    func testDusenOturumYeniKimlikleVeSessizligiKorunarakDoner() async {
        let engine = await joined(.createOffer(link: 1), .start(.camera))
        engine.setMuted(true)
        var tries = 0
        server.joins = {
            tries += 1
            return tries < 3 ? .offline("ağ yok") : .joined([])
        }
        rules[0].answers = [[.rejoin]]
        engine.roster([])
        XCTAssertTrue(media.links[0].closed && media.calls.contains("stop camera"))
        // Kapanan bağlantıdan geç gelen haber yeni oturuma karışmaz.
        media.links[0].onState(.connected)
        await until("dönmedi") { engine.session == "s2" && !engine.state.joining }
        XCTAssertFalse(engine.state.ended)
        XCTAssertTrue(rules[1].muted && media.muted)
        XCTAssertFalse(rules[1].events.contains(.link(1, .connected)))
        engine.leave()
    }

    func testHepCevrimdisiKalanAramaSonundaKapanir() async {
        let engine = await joined(.rejoin)
        server.joins = { .offline("Sunucuya ulaşılamadı.") }
        engine.roster([])
        await until("kapanmadı") { engine.state.ended }
        XCTAssertEqual(engine.state.reason, "Sunucuya ulaşılamadı.")
    }

    func testBaskaCihazdanGirilenAramaGeriDonmez() async {
        let engine = await joined(.replaced)
        engine.roster([])
        XCTAssertTrue(engine.state.ended && media.closed)
        XCTAssertEqual(engine.state.reason, "Aramaya başka bir cihazından girdin, burada kapandı.")
        XCTAssertEqual(rules.count, 1)
    }

    func testBitenBirebirAramaSebepsizKapanirVeGeriDonmez() async {
        let engine = await joined(.hungUp)
        engine.settled()
        XCTAssertEqual(rules[0].events.last, .settled)
        XCTAssertTrue(engine.state.ended && media.closed)
        XCTAssertNil(engine.state.reason)
        XCTAssertEqual(rules.count, 1)
    }

    func testTelefonGorusmesiSecilenSessizligiBozmaz() async {
        let engine = await joined()
        engine.setHeld(true)
        XCTAssertTrue(media.muted && media.deaf)
        XCTAssertEqual(rules[0].events.last, .setMuted(true))
        XCTAssertFalse(engine.state.muted)
        engine.setHeld(false)
        XCTAssertFalse(media.muted || media.deaf)
        engine.setMuted(true)
        engine.setHeld(true)
        engine.setHeld(false)
        XCTAssertTrue(media.muted)
        XCTAssertFalse(media.deaf)
        engine.leave()
    }

    func testKisiListesiCekirdegeUlasir() async {
        let engine = await joined()
        let people = [Participant(userId: "u", username: "ali", sessionId: "s9")]
        engine.roster(people)
        XCTAssertEqual(rules[0].events.last, .roster(people))
        engine.leave()
    }
}

extension XCTestCase {
    /// Koşul sağlanana kadar bekler; ana iş parçacığını tutmaz.
    @MainActor
    func until(_ why: String, seconds: Double = 5, file: StaticString = #filePath, line: UInt = #line,
               _ done: @MainActor () -> Bool) async {
        let end = Date(timeIntervalSinceNow: seconds)
        while !done() {
            guard Date() < end else { return XCTFail(why, file: file, line: line) }
            try? await Task.sleep(for: .milliseconds(20))
        }
    }
}
