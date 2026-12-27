import SwiftUI
import XCTest
@testable import Mimir

@MainActor
final class CallRingTests: XCTestCase {
    private var played = 0
    private var hushed = 0
    private var missed: [String] = []

    private func ring(tune: Duration = .seconds(60), limit: Duration = .seconds(60)) -> CallRing {
        let ring = CallRing(pace: .init(tune: tune, limit: limit), play: { self.played += 1 }, hush: { self.hushed += 1 })
        ring.onMissed = { self.missed.append($0.callerUsername) }
        return ring
    }

    private func call(_ id: String, _ name: String) -> RingingCall {
        RingingCall(conversationId: id, callerUsername: name, atMs: 1)
    }

    func testCalarVeSecilinceSusar() async {
        let ring = self.ring()
        ring.show([call("a", "ali")])
        await until("çalmadı") { self.played == 1 }
        ring.show([call("a", "ali"), call("b", "burak")])
        ring.drop("A")
        XCTAssertEqual(ring.calls.map(\.callerUsername), ["burak"])
        XCTAssertEqual(hushed, 0)
        ring.drop("b")
        XCTAssertEqual(hushed, 1)
        XCTAssertEqual(missed, [])
    }

    func testYalnizcaAcilmayanAramaCevapsizSayilir() {
        for (reason, expected) in [("missed", ["ali"]), ("cancelled", ["ali"]), ("answered", []), ("declined", [])] {
            missed = []
            let ring = self.ring()
            ring.show([call("a", "ali")])
            XCTAssertNil(ring.settle("baska", reason))
            XCTAssertNotNil(ring.settle("A", reason))
            XCTAssertTrue(ring.calls.isEmpty)
            XCTAssertEqual(missed, expected, reason)
        }
    }

    func testHaberGelmezseKendisiSusar() async {
        let ring = self.ring(tune: .milliseconds(5), limit: .milliseconds(40))
        ring.show([call("a", "ali")])
        await until("susmadı") { ring.calls.isEmpty }
        XCTAssertEqual(missed, ["ali"])
        XCTAssertGreaterThan(played, 1)
        XCTAssertEqual(hushed, 1)
    }

    func testCekirdeginDiliAnlasilir() throws {
        let action = try JSONDecoder().decode(CallAction.self, from: Data(#"{"type":"hungUp"}"#.utf8))
        XCTAssertEqual(action, .hungUp)
        XCTAssertEqual(CallEvent.settled.json as? [String: String], ["type": "settled"])
        let text = #"{"conversationId":"a","callerId":"u","callerUsername":"ali","atMs":1766833200000}"#
        XCTAssertEqual(try JSONDecoder().decode(RingingCall.self, from: Data(text.utf8)).callerUsername, "ali")
    }

    func testZilGecerliBirSesDosyasidir() throws {
        let wave = RingTone.wave()
        XCTAssertEqual(String(decoding: wave.prefix(4), as: UTF8.self), "RIFF")
        XCTAssertEqual(wave.count, 44 + 22_050 * 19 / 10 * 2)
    }

    private final class Pages: ObservableObject {
        @Published var sheet = false
        @Published var cover: GroupCalls.Target?
        var covered = false
    }

    private struct Page: View {
        @ObservedObject var pages: Pages

        var body: some View {
            Color.clear
                .overlay { Color.clear.sheet(isPresented: $pages.sheet) { Text("sayfa") } }
                .fullScreenCover(item: $pages.cover) { _ in Color.clear.onAppear { pages.covered = true } }
        }
    }

    /// Açık sayfa kapanmazsa sistem arama ekranını hiç göstermez.
    func testAcikSayfaAramaEkraniniEngellemez() async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let pages = Pages(), window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(rootView: Page(pages: pages))
        window.isHidden = false
        defer { window.isHidden = true }
        pages.sheet = true
        await until("sayfa açılmadı") { window.rootViewController?.presentedViewController != nil }
        try await Task.sleep(for: .seconds(1))
        await GroupCalls.closeSheets()
        XCTAssertFalse(pages.sheet)
        pages.cover = .init(id: "a", title: "ali", direct: true)
        await until("arama ekranı açılmadı") { pages.covered }
    }
}
