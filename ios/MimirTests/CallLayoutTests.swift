import AVFoundation
import XCTest
@testable import Mimir

final class CallLayoutTests: XCTestCase {
    private let box = CGSize(width: 1000, height: 600)

    func testKutularAlaniEnIyiDoldurur() {
        func columns(_ count: Int, _ width: CGFloat, _ height: CGFloat) -> Int {
            CallLayout.columns(count, CGSize(width: width, height: height))
        }
        XCTAssertEqual(columns(1, 400, 800), 1)
        XCTAssertEqual(columns(2, 400, 800), 1)
        XCTAssertEqual(columns(4, 400, 700), 2)
        XCTAssertEqual(columns(8, 400, 800), 2)
        XCTAssertEqual(columns(2, 800, 400), 2)
        XCTAssertEqual(columns(8, 800, 400), 4)
        XCTAssertEqual(columns(5, 0, 0), 1)
    }

    func testYalnizcaAziKesilecekGoruntuDoldurur() {
        let tile = CGSize(width: 160, height: 90)
        XCTAssertTrue(CallLayout.fills(CGSize(width: 640, height: 360), tile))
        XCTAssertTrue(CallLayout.fills(CGSize(width: 640, height: 480), tile))
        XCTAssertFalse(CallLayout.fills(CGSize(width: 360, height: 640), tile))
        XCTAssertTrue(CallLayout.fills(.zero, tile))
    }

    func testSiganBoyOraniKorur() {
        XCTAssertEqual(CallLayout.fit(CGSize(width: 1280, height: 640), in: box), CGSize(width: 1000, height: 500))
        XCTAssertEqual(CallLayout.fit(CGSize(width: 640, height: 1280), in: box), CGSize(width: 300, height: 600))
    }

    func testYakinlasmaParmaginAltiniYerindeTutar() {
        let zoom = Zoom().by(2, center: CGPoint(x: 100, y: 50), content: box, box: box)
        XCTAssertEqual(zoom.scale, 2)
        XCTAssertEqual((100 - zoom.x) / zoom.scale, 100, accuracy: 0.01)
        XCTAssertEqual((50 - zoom.y) / zoom.scale, 50, accuracy: 0.01)
    }

    func testGoruntuKutununDisinaKacmaz() {
        let far = Zoom(scale: 2).by(1, pan: CGSize(width: 9000, height: -9000), content: box, box: box)
        XCTAssertEqual(far, Zoom(scale: 2, x: 500, y: -300))
        XCTAssertEqual(Zoom().by(100, content: box, box: box).scale, Zoom.most)
        let back = far.by(0.01, content: box, box: box)
        XCTAssertEqual(back.scale, 1)
        XCTAssertEqual(back.x, 0, accuracy: 0.01)
        XCTAssertEqual(back.y, 0, accuracy: 0.01)
    }

    func testSesYonleri() {
        let mic = AudioRoute.Port(type: .builtInMic, id: "mic", name: "iPhone")
        let buds = AudioRoute.Port(type: .bluetoothHFP, id: "bt", name: "Kulaklığım")
        let wire = AudioRoute.Port(type: .headsetMic, id: "tel", name: "Kulaklık")
        XCTAssertEqual(AudioRoute.options(inputs: [mic]).map(\.name), ["Hoparlör", "Ahize"])
        XCTAssertEqual(AudioRoute.options(inputs: [mic, wire]).map(\.name), ["Hoparlör", "Kulaklık"])
        let all = AudioRoute.options(inputs: [mic, buds])
        XCTAssertEqual(all.map(\.name), ["Hoparlör", "Ahize", "Kulaklığım"])
        XCTAssertEqual(AudioRoute.current(output: buds, options: all)?.kind, .bluetooth)
        XCTAssertEqual(AudioRoute.current(output: .init(type: .builtInReceiver, id: "x", name: ""), options: all)?.kind, .earpiece)
        XCTAssertNil(AudioRoute.current(output: nil, options: all))
    }

    func testKutuHerSeyiSoyler() {
        XCTAssertEqual(CallTile(session: "s", name: "Ali", muted: true, sharing: true, status: "bağlanıyor…").description,
                       "Ali, bağlanıyor…, mikrofonu kapalı, ekranını paylaşıyor")
    }
}
