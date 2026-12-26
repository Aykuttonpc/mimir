import WebRTC
import XCTest
@testable import Mimir

/// Gerçek WebRTC ve gerçek çekirdekle iki uygulama aynı aramada; görüntü sahte, sunucu bellekte, ses kapalı.
@MainActor
final class TwoPeerCallTests: XCTestCase {
    private static let camera: UInt8 = 200, screen: UInt8 = 70

    /// Sunucunun arama kurallarını uygular; sinyalleri karşıdaki motora elden taşır.
    @MainActor
    private final class FakeCall {
        var engines: [String: GroupCallEngine] = [:]
        var twist: (String) -> String = { $0 }
        private var people: [Participant] = []

        func update(_ session: String, _ person: Participant?) -> [Participant] {
            if let at = people.firstIndex(where: { $0.sessionId == session }) {
                if let person { people[at] = person } else { people.remove(at: at) }
            } else if let person {
                people.append(person)
            }
            // Olaylar gerçekte ağdan gelir; yanıtın içinden çağrılmaz.
            let now = people
            for engine in engines.values { Task { engine.roster(now) } }
            return now
        }

        func has(_ session: String) -> Bool { people.contains { $0.sessionId == session } }
        func busy(_ session: String) -> Bool { people.contains { $0.sessionId != session && $0.screen } }
    }

    private final class FakeServer: CallServer {
        let call: FakeCall
        let name: String

        init(_ call: FakeCall, _ name: String) {
            self.call = call
            self.name = name
        }

        func join(_ session: String) async -> JoinReply {
            .joined(call.update(session, Participant(userId: name, username: name, sessionId: session)))
        }

        func beat(_ session: String, muted: Bool, camera: Bool, screen: Bool) async -> BeatReply {
            guard call.has(session) else { return .gone }
            if screen, call.busy(session) { return .refused(code: "screen_busy") }
            return .alive(call.update(session, Participant(userId: name, username: name, sessionId: session,
                                                           muted: muted, camera: camera, screen: screen)))
        }

        func leave(_ session: String) async { _ = call.update(session, nil) }

        func send(_ session: String, toUser: String, toSession: String, body: String) async -> SendOutcome {
            guard let engine = call.engines[toUser] else { return .failed }
            let from = name, text = call.twist(body)
            Task { engine.signal(fromUser: from, fromSession: session, body: text) }
            return .sent
        }
    }

    private final class FakeVideo: VideoFeed {
        private(set) var track: RTCVideoTrack?
        private let factory: RTCPeerConnectionFactory
        private let size: (Int32, Int32)
        private let luma: UInt8
        private var work: Task<Void, Never>?

        init(_ factory: RTCPeerConnectionFactory, _ width: Int32, _ height: Int32, _ luma: UInt8) {
            self.factory = factory
            size = (width, height)
            self.luma = luma
        }

        func start() async -> Bool {
            let source = factory.videoSource()
            let capturer = RTCVideoCapturer(delegate: source)
            let buffer = RTCMutableI420Buffer(width: size.0, height: size.1)
            memset(buffer.mutableDataY, Int32(luma), Int(buffer.strideY * size.1))
            memset(buffer.mutableDataU, 128, Int(buffer.strideU * buffer.chromaHeight))
            memset(buffer.mutableDataV, 128, Int(buffer.strideV * buffer.chromaHeight))
            track = factory.videoTrack(with: source, trackId: UUID().uuidString)
            work = Task {
                while !Task.isCancelled {
                    let now = Int64(DispatchTime.now().uptimeNanoseconds)
                    source.capturer(capturer, didCapture: RTCVideoFrame(buffer: buffer, rotation: ._0, timeStampNs: now))
                    try? await Task.sleep(for: .milliseconds(50))
                }
            }
            return true
        }

        func stop() {
            work?.cancel()
            track = nil
        }
    }

    private final class Viewer: NSObject, RTCVideoRenderer, @unchecked Sendable {
        private let lock = NSLock()
        private var seen = (count: 0, luma: 0, width: 0, height: 0)
        var last: (count: Int, luma: Int, width: Int, height: Int) { lock.withLock { seen } }

        func setSize(_ size: CGSize) {}

        func renderFrame(_ frame: RTCVideoFrame?) {
            guard let frame else { return }
            let buffer = frame.buffer.toI420()
            let middle = Int(buffer.strideY) * Int(buffer.height / 2) + Int(buffer.width / 2)
            let luma = Int(buffer.dataY[middle])
            lock.withLock { seen = (seen.count + 1, luma, Int(frame.width), Int(frame.height)) }
        }
    }

    @MainActor
    private final class Person {
        let engine: GroupCallEngine
        let camera: FakeVideo
        let screen: FakeVideo
        var refused: [String] = []

        init(_ name: String, _ call: FakeCall) throws {
            let factory = PeerMedia.factory
            camera = FakeVideo(factory, 640, 360, TwoPeerCallTests.camera)
            screen = FakeVideo(factory, 1280, 720, TwoPeerCallTests.screen)
            let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).db")
            let core = try Core(file: file, key: Data(repeating: 7, count: 32), server: URL(string: "http://127.0.0.1:9/")!)
            engine = GroupCallEngine(
                server: FakeServer(call, name),
                media: PeerMedia(factory: factory, servers: { [] }, camera: camera, screen: screen, holdsMicrophone: false),
                newRules: { session, muted in try CoreRules(core: core, session: session, muted: muted) })
            call.engines[name] = engine
            engine.onRefused = { [weak self] source, code in self?.refused.append("\(source) \(code)") }
        }

        var other: CallPeer? { engine.state.view?.peers.first }
        var connected: Bool { other?.status == .connected }
        var video: LinkVideo? { other.flatMap { engine.state.videos[$0.session] } }
    }

    private func pair(_ call: FakeCall) async throws -> (Person, Person) {
        let ali = try Person("ali", call), berk = try Person("berk", call)
        await ali.engine.start()
        await berk.engine.start()
        return (ali, berk)
    }

    private func watch(_ track: @autoclosure @MainActor () -> RTCVideoTrack?, _ luma: UInt8, _ why: String) async throws -> Viewer {
        await until("\(why) kanalı gelmedi", seconds: 30) { track() != nil }
        let viewer = Viewer()
        try XCTUnwrap(track()).add(viewer)
        await until("\(why) görüntüsü gelmedi", seconds: 45) { viewer.last.count >= 5 && abs(viewer.last.luma - Int(luma)) <= 12 }
        return viewer
    }

    func testKameraVeEkranDogruHattanGelir() async throws {
        let (ali, berk) = try await pair(FakeCall())
        await until("bağlantı kurulmadı", seconds: 45) { ali.connected && berk.connected }
        XCTAssertNil(ali.camera.track, "kamera istenmeden açıldı")

        ali.engine.setCamera(true)
        await until("kamera açık görünmedi", seconds: 15) { berk.other?.camera == true }
        let camera = try await watch(berk.video?.camera, Self.camera, "kamera")
        XCTAssertLessThanOrEqual(camera.last.width, 640)

        ali.engine.setScreen(true)
        await until("ekran açık görünmedi", seconds: 15) { berk.other?.screen == true }
        let screen = try await watch(berk.video?.screen, Self.screen, "ekran")
        XCTAssertEqual(screen.last.width, 1280, "ekranın çözünürlüğü düştü")

        berk.engine.setScreen(true)
        await until("ikinci ekran reddedilmedi", seconds: 15) { berk.refused.contains("screen screen_busy") }
        XCTAssertNil(berk.screen.track)

        ali.engine.setCamera(false)
        await until("kamera kapanmadı", seconds: 15) { berk.other?.camera == false && ali.camera.track == nil }
        try await Task.sleep(for: .seconds(1))
        let count = camera.last.count
        try await Task.sleep(for: .milliseconds(1500))
        XCTAssertEqual(camera.last.count, count, "kapalı kameradan kare geldi")

        ali.engine.leave()
        await until("ayrılan kişi listede kaldı", seconds: 15) { berk.engine.state.view?.peers.isEmpty == true }
        XCTAssertNil(ali.screen.track)
        XCTAssertFalse(berk.engine.state.ended)
        berk.engine.leave()
    }

    func testAgDegisinceGoruntuGeriGelir() async throws {
        let (ali, berk) = try await pair(FakeCall())
        await until("bağlantı kurulmadı", seconds: 45) { ali.connected && berk.connected }
        ali.engine.setCamera(true)
        _ = try await watch(berk.video?.camera, Self.camera, "kamera")
        let old = berk.other?.link
        ali.engine.networkChanged()
        await until("yeni bağlantı kurulmadı", seconds: 45) { ali.connected && berk.connected && berk.other?.link != old }
        _ = try await watch(berk.video?.camera, Self.camera, "kamera")
        ali.engine.leave()
        berk.engine.leave()
    }

    func testParmakIziDegistirilenAramaBaglanmaz() async throws {
        let call = FakeCall()
        var twisted = 0
        call.twist = { body in
            guard let mark = body.range(of: "a=fingerprint:sha-256 ") else { return body }
            let end = body.index(mark.upperBound, offsetBy: 2)
            twisted += 1
            return body.replacingCharacters(in: mark.upperBound..<end, with: body[mark.upperBound..<end] == "00" ? "01" : "00")
        }
        let (ali, berk) = try await pair(call)
        for _ in 0..<120 {
            XCTAssertFalse(ali.connected || berk.connected, "araya giren biriyle bağlantı kuruldu")
            try await Task.sleep(for: .milliseconds(100))
        }
        XCTAssertGreaterThanOrEqual(twisted, 2)
        ali.engine.leave()
        berk.engine.leave()
    }
}
