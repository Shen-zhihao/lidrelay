@testable import LidRelay
import XCTest

final class MenuBarIconStyleTests: XCTestCase {
    func testAllCasesHaveDistinctDisplayNames() {
        let names = MenuBarIconStyle.allCases.map(\.displayName)
        XCTAssertEqual(names, ["合盖续跑", "播放", "脉冲"])
    }

    func testIdMatchesRawValueForEveryCase() {
        XCTAssertEqual(MenuBarIconStyle.allCases.map(\.rawValue), ["coffeeType1", "coffeeType2", "coffeeType3"])
        for style in MenuBarIconStyle.allCases {
            XCTAssertEqual(style.id, style.rawValue)
        }
    }
}
