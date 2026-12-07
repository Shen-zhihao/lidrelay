@testable import LidRelay
import XCTest

final class MenuBarIconStyleTests: XCTestCase {
    func testAllCasesHaveDistinctDisplayNames() {
        let names = MenuBarIconStyle.allCases.map(\.displayName)
        XCTAssertEqual(names, ["咖啡杯样式一", "咖啡杯样式二", "咖啡杯样式三"])
    }

    func testIdMatchesRawValueForEveryCase() {
        for style in MenuBarIconStyle.allCases {
            XCTAssertEqual(style.id, style.rawValue)
        }
    }
}
