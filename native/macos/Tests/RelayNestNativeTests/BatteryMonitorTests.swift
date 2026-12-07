@testable import RelayNestNative
import XCTest

final class BatteryMonitorTests: XCTestCase {
    /// Unplugging or a new charge reading must reach the lid-sleep policy.
    func testReportsEveryPowerChange() {
        var changes = 0
        let monitor = BatteryMonitor { changes += 1 }
        let context = Unmanaged.passUnretained(monitor).toOpaque()
        BatteryMonitor.handleNotification(context)
        BatteryMonitor.handleNotification(context)
        XCTAssertEqual(changes, 2)
    }

    func testHandleNotificationWithNilContextIsNoOp() {
        BatteryMonitor.handleNotification(nil)
    }

    func testPowerSourceTrampolineInvokesReferencedMonitor() {
        var fired = false
        let monitor = BatteryMonitor { fired = true }
        batteryPowerSourceDidChange(Unmanaged.passUnretained(monitor).toOpaque())
        XCTAssertTrue(fired)
    }

    func testStartThenStopObservingIsIdempotent() {
        let monitor = BatteryMonitor {}
        monitor.startObserving()
        monitor.startObserving()
        monitor.stopObserving()
        monitor.stopObserving()
    }
}
