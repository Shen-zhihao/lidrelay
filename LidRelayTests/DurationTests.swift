@testable import LidRelay
import XCTest

final class DurationTests: XCTestCase {
    func testForeverHasNoTimeInterval() {
        XCTAssertNil(CaffeineDuration.forever.timeInterval)
    }

    func testMinutesConvertsToSeconds() {
        XCTAssertEqual(CaffeineDuration.minutes(30).timeInterval, 1800)
        XCTAssertEqual(CaffeineDuration.minutes(5).timeInterval, 300)
    }

    func testHoursConvertsToSeconds() {
        XCTAssertEqual(CaffeineDuration.hours(2).timeInterval, 7200)
    }

    func testCustomSecondsPassThrough() {
        XCTAssertEqual(CaffeineDuration.custom(seconds: 90).timeInterval, 90)
    }

    func testCustomDisplayNameShowsWholeMinutes() {
        XCTAssertEqual(CaffeineDuration.custom(seconds: 90).displayName, "自定义（1 分钟）")
        XCTAssertEqual(CaffeineDuration.custom(seconds: 600).displayName, "自定义（10 分钟）")
    }

    func testPresetsHaveStableDisplayNames() {
        XCTAssertEqual(CaffeineDuration.minutes(5).displayName, "5 分钟")
        XCTAssertEqual(CaffeineDuration.minutes(45).displayName, "45 分钟")
        XCTAssertEqual(CaffeineDuration.hours(1).displayName, "1 小时")
        XCTAssertEqual(CaffeineDuration.hours(12).displayName, "12 小时")
        XCTAssertEqual(CaffeineDuration.forever.displayName, "不限时")
    }

    func testChipLabels() {
        XCTAssertEqual(CaffeineDuration.forever.chipLabel, "∞")
        XCTAssertEqual(CaffeineDuration.minutes(5).chipLabel, "5 分钟")
        XCTAssertEqual(CaffeineDuration.minutes(45).chipLabel, "45 分钟")
        XCTAssertEqual(CaffeineDuration.hours(1).chipLabel, "1 小时")
        XCTAssertEqual(CaffeineDuration.hours(12).chipLabel, "12 小时")
        XCTAssertEqual(CaffeineDuration.custom(seconds: 600).chipLabel, "···")
    }

    func testStandardPresetsListMatchesMenu() {
        let names = CaffeineDuration.standardPresets.map(\.displayName)
        XCTAssertEqual(names, [
            "不限时", "5 分钟", "10 分钟", "15 分钟", "30 分钟", "45 分钟",
            "1 小时", "2 小时", "4 小时", "6 小时", "12 小时"
        ])
    }
}
