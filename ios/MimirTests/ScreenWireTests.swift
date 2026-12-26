import CoreVideo
import XCTest
@testable import Mimir

@MainActor
final class ScreenWireTests: XCTestCase {
    private final class Inbox: @unchecked Sendable {
        private let lock = NSLock()
        private var frames: [ScreenFrame] = []
        private var texts: [String] = []
        private var opens: [Bool] = []
        var last: ScreenFrame? { lock.withLock { frames.last } }
        var reason: String? { lock.withLock { texts.last } }
        var changes: [Bool] { lock.withLock { opens } }
        func add(_ frame: ScreenFrame) { lock.withLock { frames.append(frame) } }
        func add(_ text: String) { lock.withLock { texts.append(text) } }
        func add(_ open: Bool) { lock.withLock { opens.append(open) } }
    }

    // Simülatörün geçici klasörü yerel soket adresine sığmayacak kadar uzundur.
    private let path = "/tmp/mimir-\(UUID().uuidString.prefix(8))"

    func testBoyutKuculurVeCiftKalir() {
        XCTAssertTrue(ScreenWire.fit(1179, 2556) == (590, 1280))
        XCTAssertTrue(ScreenWire.fit(101, 51) == (102, 52) || ScreenWire.fit(101, 51) == (100, 50))
        XCTAssertTrue(ScreenWire.fit(640, 360) == (640, 360))
    }

    func testBozukBaslikReddedilir() {
        let head = ScreenWire.head(width: 590, height: 1280, orientation: 6)
        XCTAssertEqual(head.count, ScreenWire.header)
        XCTAssertTrue(ScreenWire.parse(head).map { $0 == (590, 1280, 6) } ?? false)
        XCTAssertNil(ScreenWire.parse(head.dropLast()))
        XCTAssertNil(ScreenWire.parse(ScreenWire.head(width: 100_000, height: 100_000, orientation: 1)))
        XCTAssertNil(ScreenWire.parse(ScreenWire.head(width: 591, height: 1280, orientation: 1)))
        XCTAssertNil(ScreenWire.parse(Data(repeating: 0, count: 16)))
    }

    func testKareUygulamayaGecerVeNedeniUzantiyaDoner() async throws {
        let receiver = ScreenReceiver(), inbox = Inbox()
        receiver.onChange = { inbox.add($0) }
        XCTAssertTrue(receiver.listen(path))
        let sender = ScreenSender()
        sender.onClosed = { inbox.add($0) }
        XCTAssertTrue(sender.connect(path))
        await until("yayın görülmedi") { inbox.changes == [true] }
        receiver.setOnFrame { inbox.add($0) }

        sender.send(try picture(1180, 2556, luma: 90), orientation: 6, at: 1)
        await until("kare gelmedi") { inbox.last != nil }
        let frame = try XCTUnwrap(inbox.last)
        XCTAssertEqual(frame.height, 1280)
        XCTAssertEqual(frame.orientation, 6)
        XCTAssertEqual(frame.pixels.count, ScreenWire.size(frame.width, frame.height))
        XCTAssertEqual(Double(frame.pixels[frame.width * 640 + frame.width / 2]), 90, accuracy: 3)

        receiver.drop("neden")
        await until("neden ulaşmadı") { inbox.reason == "neden" }
        await until("kapanış görülmedi") { inbox.changes == [true, false] }
        receiver.stop()
        XCTAssertFalse(ScreenSender().connect(path), "arama bitince yayın kabul edildi")
    }

    func testAramaBitinceYayinDaBiter() async {
        let receiver = ScreenReceiver(), inbox = Inbox()
        XCTAssertTrue(receiver.listen(path))
        let sender = ScreenSender()
        sender.onClosed = { inbox.add($0) }
        XCTAssertTrue(sender.connect(path))
        await until("bağlanmadı") { receiver.connected }
        receiver.stop()
        await until("yayın sürdü") { inbox.reason == ScreenWire.stopped }
        await until("bağlantı açık kaldı") { !receiver.connected }
    }

    private func picture(_ width: Int, _ height: Int, luma: UInt8) throws -> CVPixelBuffer {
        var made: CVPixelBuffer?
        let attributes = [kCVPixelBufferIOSurfacePropertiesKey: [:] as CFDictionary] as CFDictionary
        CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, attributes, &made)
        let picture = try XCTUnwrap(made)
        CVPixelBufferLockBaseAddress(picture, [])
        for (plane, value) in [(0, luma), (1, UInt8(128))] {
            memset(CVPixelBufferGetBaseAddressOfPlane(picture, plane), Int32(value),
                   CVPixelBufferGetBytesPerRowOfPlane(picture, plane) * CVPixelBufferGetHeightOfPlane(picture, plane))
        }
        CVPixelBufferUnlockBaseAddress(picture, [])
        return picture
    }
}
