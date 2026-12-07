@testable import LidRelay
import XCTest

final class AppBundleTests: XCTestCase {
    func testSourceBuildHasNoDefaultUpdateFeedOrVerificationKey() {
        let info = Bundle.main.infoDictionary ?? [:]
        XCTAssertTrue((info["SUFeedURL"] as? String ?? "").isEmpty)
        XCTAssertTrue((info["SUPublicEDKey"] as? String ?? "").isEmpty)
    }

    func testAppEmbedsTheLidHelperUnderItsRegisteredIdentity() throws {
        let app = Bundle.main
        XCTAssertEqual(app.bundleIdentifier, LidSleepHelper.appIdentifier)

        let plistURL = app.bundleURL.appendingPathComponent("Contents/Library/LaunchDaemons")
            .appendingPathComponent(LidSleepHelper.plistName)
        let data = try Data(contentsOf: plistURL)
        let contents = try PropertyListSerialization.propertyList(from: data, format: nil)
        let daemon = try XCTUnwrap(contents as? [String: Any])
        XCTAssertEqual(daemon["Label"] as? String, LidSleepHelper.label)
        XCTAssertEqual(daemon["MachServices"] as? [String: Bool], [LidSleepHelper.label: true])
        XCTAssertEqual(daemon["AssociatedBundleIdentifiers"] as? [String], [LidSleepHelper.appIdentifier])

        let program = try XCTUnwrap(daemon["BundleProgram"] as? String)
        XCTAssertTrue(FileManager.default.isExecutableFile(atPath: app.bundleURL.appendingPathComponent(program).path))
    }
}
