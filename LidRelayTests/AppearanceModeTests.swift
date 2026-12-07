import AppKit
@testable import LidRelay
import XCTest

final class AppearanceModeTests: XCTestCase {
    func testRawValuesRoundTrip() {
        XCTAssertEqual(AppearanceMode(rawValue: "auto"), .auto)
        XCTAssertEqual(AppearanceMode(rawValue: "light"), .light)
        XCTAssertEqual(AppearanceMode(rawValue: "dark"), .dark)
        XCTAssertNil(AppearanceMode(rawValue: "nope"))
    }

    func testDisplayNames() {
        XCTAssertEqual(AppearanceMode.auto.displayName, "跟随系统")
        XCTAssertEqual(AppearanceMode.light.displayName, "浅色")
        XCTAssertEqual(AppearanceMode.dark.displayName, "深色")
    }

    func testIdentifiableUsesRawValue() {
        XCTAssertEqual(AppearanceMode.dark.id, "dark")
    }

    func testAutoInheritsSystemAppearance() {
        XCTAssertNil(AppearanceMode.auto.nsAppearance)
    }

    func testLightAndDarkMapToConcreteAppearances() {
        XCTAssertEqual(AppearanceMode.light.nsAppearance?.name, .aqua)
        XCTAssertEqual(AppearanceMode.dark.nsAppearance?.name, .darkAqua)
    }

    func testAllCasesPresent() {
        XCTAssertEqual(AppearanceMode.allCases, [.auto, .light, .dark])
    }
}
