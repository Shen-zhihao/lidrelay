@testable import LidRelay
import XCTest

final class BatteryThresholdFormatterTests: XCTestCase {
    func testNoBatteryShowsDash() {
        XCTAssertEqual(BatteryThresholdFormatter.label(hasBattery: false, percent: 30), "—")
    }

    func testZeroPercentShowsDisabled() {
        XCTAssertEqual(BatteryThresholdFormatter.label(hasBattery: true, percent: 0), "已关闭")
    }

    func testPositivePercentShowsValue() {
        XCTAssertEqual(BatteryThresholdFormatter.label(hasBattery: true, percent: 20), "20%")
    }
}
