@testable import RelayNestNative
import XCTest

final class HelperManifestTests: XCTestCase {
    func testLaunchDaemonAndHelperUseTheRegisteredIdentity() throws {
        let nativeDirectory = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
        let daemon = try plist(in: nativeDirectory, name: LidSleepHelper.plistName)
        let helper = try plist(in: nativeDirectory, name: "RelayNestHelper-Info.plist")
        let executable = try XCTUnwrap(helper["CFBundleName"] as? String)

        XCTAssertEqual(daemon["Label"] as? String, LidSleepHelper.label)
        XCTAssertEqual(daemon["MachServices"] as? [String: Bool], [LidSleepHelper.label: true])
        XCTAssertEqual(daemon["AssociatedBundleIdentifiers"] as? [String], [LidSleepHelper.appIdentifier])
        XCTAssertEqual(daemon["BundleProgram"] as? String, "Contents/MacOS/\(executable)")
        XCTAssertEqual(helper["CFBundleIdentifier"] as? String, LidSleepHelper.label)
        XCTAssertEqual(daemon["RunAtLoad"] as? Bool, true)
        XCTAssertEqual(daemon["KeepAlive"] as? [String: Bool], ["SuccessfulExit": false])
        XCTAssertEqual(daemon["ExitTimeOut"] as? Int, 30)
    }

    private func plist(in directory: URL, name: String) throws -> [String: Any] {
        let data = try Data(contentsOf: directory.appendingPathComponent(name))
        let plist = try PropertyListSerialization.propertyList(from: data, format: nil)
        return try XCTUnwrap(plist as? [String: Any])
    }
}
