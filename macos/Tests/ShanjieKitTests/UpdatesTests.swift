import Foundation
import XCTest
@testable import ShanjieKit

/// docs/spec/macos-autokey.md §2: when the input method launches autokey 更新.app. Nothing is launched here: `launch` records.
@MainActor
final class UpdatesTests: XCTestCase {
    private let day = Updates.interval
    private let now = Date(timeIntervalSince1970: 1_800_000_000)
    final class Log { var events: [String] = [] }

    private func updates(_ store: MemoryUpdateStore) -> (Updates, Log) {
        let u = Updates(store: store), log = Log()
        u.launch = { log.events.append("\($0)") }
        u.closeSettings = { then in log.events.append("close"); then() }
        return (u, log)
    }

    func testVersionText() {
        XCTAssertEqual(Updates.versionText("0.4.7"), "0.4.7")
        for v in ["0.0.0", "", nil] { XCTAssertEqual(Updates.versionText(v), "開發版") }
    }

    func testShouldCheck() {
        func check(_ on: Bool, _ last: TimeInterval?) -> Bool { Updates.shouldCheck(enabled: on, lastCheck: last.map { now.addingTimeInterval($0) }, now: now) }
        XCTAssertFalse(check(false, nil))
        XCTAssertFalse(check(false, -10 * day))
        XCTAssertTrue(check(true, nil))
        XCTAssertFalse(check(true, -day + 60))
        XCTAssertTrue(check(true, -day))
        XCTAssertTrue(check(true, day), "the clock was set back")
    }

    func testOnceADayWhileOnAndTheChoiceIsKept() {
        let store = MemoryUpdateStore()
        let (u, log) = updates(store)
        XCTAssertTrue(u.autoCheck, "on by default")
        u.setAutoCheck(false)
        u.tick(now: now)
        XCTAssertEqual(log.events, [])
        XCTAssertFalse(updates(store).0.autoCheck)
        u.setAutoCheck(true)
        for h in 0..<48 { u.tick(now: now.addingTimeInterval(Double(h) * 3600)) }
        XCTAssertEqual(log.events, ["daily", "daily"])
        // A restart does not check again the same day.
        let (again, log2) = updates(store)
        again.tick(now: now.addingTimeInterval(25 * 3600))
        XCTAssertEqual(log2.events, [])
    }

    func testCheckNowClosesTheSettingsFirstAndCountsForTheDay() {
        let store = MemoryUpdateStore()
        let (u, log) = updates(store)
        u.setAutoCheck(false)
        u.checkNow(now: now)
        XCTAssertEqual(log.events, ["close", "asked"])
        XCTAssertEqual(store.lastCheck, now)
        u.setAutoCheck(true)
        u.tick(now: now.addingTimeInterval(60))
        XCTAssertEqual(log.events, ["close", "asked"])
    }
}
