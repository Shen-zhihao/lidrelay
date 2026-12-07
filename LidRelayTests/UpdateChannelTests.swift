@testable import LidRelay
import XCTest

final class UpdateChannelTests: XCTestCase {
    func testRawValuesRoundTrip() {
        XCTAssertEqual(UpdateChannel(rawValue: "stable"), .stable)
        XCTAssertEqual(UpdateChannel(rawValue: "beta"), .beta)
        XCTAssertNil(UpdateChannel(rawValue: "nope"))
    }

    func testDisplayNames() {
        XCTAssertEqual(UpdateChannel.stable.displayName, "正式版")
        XCTAssertEqual(UpdateChannel.beta.displayName, "测试版")
    }

    func testIdMatchesRawValue() {
        XCTAssertEqual(UpdateChannel.beta.id, "beta")
    }

    func testAllCasesOrder() {
        XCTAssertEqual(UpdateChannel.allCases, [.stable, .beta])
    }
}
