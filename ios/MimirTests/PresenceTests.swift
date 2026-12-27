import XCTest
@testable import Mimir

final class PresenceTests: XCTestCase {
    func testSonGorulmeOkunurYazilir() throws {
        let calendar = Calendar.current
        let noon = try XCTUnwrap(calendar.date(from: DateComponents(year: 2026, month: 5, day: 20, hour: 12)))
        func ago(_ seconds: TimeInterval) -> String { Friend.ago(noon.addingTimeInterval(-seconds), now: noon) }
        XCTAssertEqual(ago(20), "şimdi")
        XCTAssertEqual(ago(5 * 60), "5 dk önce")
        XCTAssertEqual(ago(3 * 3600), "3 saat önce")
        XCTAssertTrue(ago(30 * 3600).hasPrefix("Dün "))
        XCTAssertFalse(ago(72 * 3600).hasPrefix("Dün "))
    }

    func testSonGorulmesiniGizleyenBosKalir() throws {
        func friend(_ rest: String) throws -> Friend {
            try JSONDecoder().decode(Friend.self, from: Data(#"{"userId":"a","username":"b",\#(rest)}"#.utf8))
        }
        XCTAssertNil(try friend(#""isOnline":false"#).presence)
        XCTAssertEqual(try friend(#""isOnline":true,"lastSeenAtMs":1"#).presence, "çevrimiçi")
    }
}
