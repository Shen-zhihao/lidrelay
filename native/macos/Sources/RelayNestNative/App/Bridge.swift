import AppKit
import CoreGraphics
import Foundation
import IOKit.pwr_mgt
import os.log
import ServiceManagement

@MainActor
@_cdecl("relaynest_menu_bar_bottom")
func relaynestMenuBarBottom(_ screenX: Double, _ screenY: Double) -> Double {
    let screens = NSScreen.screens
    guard let primary = screens.first else { return .nan }
    let point = CGPoint(x: screenX, y: primary.frame.maxY - screenY)
    guard let screen = screens.first(where: { $0.frame.contains(point) }) else { return .nan }
    let screenTop = primary.frame.maxY - screen.frame.maxY
    // Borderless app windows may get a larger work-area inset than the
    // actual visible menu bar. Take the edge from WindowServer when available.
    let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]] ?? []
    let menuLevel = Int(CGWindowLevelForKey(.mainMenuWindow))
    for window in windows {
        guard window[kCGWindowLayer as String] as? Int == menuLevel,
              let data = window[kCGWindowBounds as String] as? NSDictionary,
              let bounds = CGRect(dictionaryRepresentation: data),
              abs(bounds.minY - screenTop) <= 1,
              bounds.width >= screen.frame.width - 2,
              bounds.contains(CGPoint(x: screenX, y: screenY))
        else { continue }
        return bounds.maxY
    }
    return primary.frame.maxY - screen.visibleFrame.maxY
}

@MainActor
@_cdecl("relaynest_position_menu_panel")
func relaynestPositionMenuPanel(_ handle: UnsafeMutableRawPointer, _ panelX: Double, _ panelY: Double) -> Bool {
    guard let screen = NSScreen.screens.first else { return false }
    let window = Unmanaged<NSWindow>.fromOpaque(handle).takeUnretainedValue()
    window.level = .popUpMenu
    let origin = CGPoint(x: panelX, y: screen.frame.maxY - panelY - window.frame.height)
    window.setFrameOrigin(origin)
    return true
}

private enum RelayNestLidStatus: Int32 {
    case off = 0
    case unsupported
    case untrustedBuild
    case needsApproval
    case ready
    case enabling
    case active
    case lowBattery
    case restoreFailed
    case tooHot
    case unavailable

    init(controllerState: LidSleepState) {
        switch controllerState {
        case .off: self = .enabling
        case .active: self = .active
        case .paused(.lowBattery): self = .lowBattery
        case .paused(.tooHot): self = .tooHot
        case .needsApproval: self = .needsApproval
        case .unavailable: self = .unavailable
        case .restoreFailed: self = .restoreFailed
        }
    }
}

// Called by the Tauri event loop on the main thread. The signed app process
// itself owns these assertions and the authenticated launchd connection.
@MainActor
private final class RelayNestLid {
    static let shared = RelayNestLid()

    let hasLid = LidMonitor.hasLid
    private let canAuthenticate = Bundle.main.bundleIdentifier == LidSleepHelper.appIdentifier
        && LidSleepHelper.ownTeamIdentifier() != nil
    private var enabled = false
    private var active = false
    private var lidMonitor: LidMonitor?
    private var batteryMonitor: BatteryMonitor?
    private var thermalObserver: NSObjectProtocol?
    private lazy var helper = LidSleepHelperClient()
    private lazy var controller = LidSleepController(
        conditions: { [unowned self] in
            LidSleepConditions(
                enabled: self.enabled,
                sessionActive: self.active,
                helperApproved: self.enabled && self.helper.isApproved,
                power: SystemBatteryProvider().currentPowerStatus(),
                thermal: ProcessInfo.processInfo.thermalState
            )
        },
        helper: helper,
        display: PMSetDisplaySleeper(),
        system: PMSetSystemSleeper(),
        closedLidShouldSleep: { Clamshell.current()?.shouldSleep ?? false },
        sleepDisabledNow: { RootDomain.sleepDisabled }
    )

    func sync(enabled: Bool, active: Bool) {
        self.enabled = enabled
        self.active = active
        guard hasLid, canAuthenticate else { return }
        if enabled, lidMonitor == nil {
            installObservers()
        }
        if lidMonitor != nil {
            controller.refresh()
        }
    }

    func status() -> RelayNestLidStatus {
        guard hasLid else { return .unsupported }
        guard canAuthenticate else { return enabled ? .untrustedBuild : .off }
        // A pending release remains visible if the switch or session is now off.
        if lidMonitor != nil, controller.state == .restoreFailed { return .restoreFailed }
        guard enabled else { return .off }
        guard helper.isApproved else { return .needsApproval }
        guard active else { return .ready }
        return RelayNestLidStatus(controllerState: controller.state)
    }

    func register() -> Int32 {
        guard hasLid else { return 1 }
        guard canAuthenticate else { return 2 }
        switch helper.register() {
        case .approved, .needsApproval: return 0
        case .failed: return 3
        }
    }

    func shutdown() {
        guard lidMonitor != nil else { return }
        controller.appWillTerminate()
        lidMonitor?.stop()
        batteryMonitor?.stopObserving()
        if let thermalObserver {
            NotificationCenter.default.removeObserver(thermalObserver)
        }
        // The helper restores sleep when the app exits and its XPC connection closes.
    }

    private func installObservers() {
        helper.onInterrupted = { [weak self] in self?.controller.helperInterrupted() }
        helper.onInvalidated = { [weak self] in self?.controller.helperInvalidated() }

        let lidMonitor = LidMonitor { [weak self] in
            self?.controller.lidDidClose(externalDisplayCount: LidMonitor.externalDisplayCount())
        }
        lidMonitor.start()
        self.lidMonitor = lidMonitor

        let batteryMonitor = BatteryMonitor { [weak self] in self?.controller.refresh() }
        batteryMonitor.startObserving()
        self.batteryMonitor = batteryMonitor

        thermalObserver = NotificationCenter.default.addObserver(
            forName: ProcessInfo.thermalStateDidChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.controller.refresh() }
        }
    }
}

@MainActor
private enum RelayNestAssertions {
    private static var system: IOPMAssertionID = 0
    private static var display: IOPMAssertionID = 0

    static func set(active: Bool, keepDisplay: Bool) -> Bool {
        guard active else {
            let releasedDisplay = release(&display)
            let releasedSystem = release(&system)
            return releasedDisplay && releasedSystem
        }
        let needsSystem = system == 0
        guard !needsSystem || acquire(kIOPMAssertPreventUserIdleSystemSleep, &system) else { return false }
        if !keepDisplay {
            return release(&display)
        }
        guard display == 0 else { return true }
        if acquire(kIOPMAssertPreventUserIdleDisplaySleep, &display) {
            return true
        }
        if needsSystem {
            _ = release(&system)
        }
        return false
    }

    private static func acquire(_ type: String, _ id: inout IOPMAssertionID) -> Bool {
        var assertion: IOPMAssertionID = 0
        guard IOPMAssertionCreateWithName(
            type as CFString,
            IOPMAssertionLevel(kIOPMAssertionLevelOn),
            "RelayNest keeping the Mac awake" as CFString,
            &assertion
        ) == kIOReturnSuccess else { return false }
        id = assertion
        return true
    }

    private static func release(_ id: inout IOPMAssertionID) -> Bool {
        guard id != 0 else { return true }
        let result = IOPMAssertionRelease(id)
        guard result == kIOReturnSuccess || result == kIOReturnNotFound else { return false }
        id = 0
        return true
    }
}

@MainActor
@_cdecl("relaynest_has_lid")
func relaynestHasLid() -> Bool {
    RelayNestLid.shared.hasLid
}

@MainActor
@_cdecl("relaynest_lid_status")
func relaynestLidStatus() -> Int32 {
    RelayNestLid.shared.status().rawValue
}

@MainActor
@_cdecl("relaynest_sync_lid")
func relaynestSyncLid(_ enabled: Bool, _ active: Bool) {
    RelayNestLid.shared.sync(enabled: enabled, active: active)
}

@MainActor
@_cdecl("relaynest_register_lid")
func relaynestRegisterLid() -> Int32 {
    RelayNestLid.shared.register()
}

@MainActor
@_cdecl("relaynest_open_lid_settings")
func relaynestOpenLidSettings() {
    SMAppService.openSystemSettingsLoginItems()
}

@MainActor
@_cdecl("relaynest_set_awake")
func relaynestSetAwake(_ active: Bool, _ keepDisplay: Bool) -> Bool {
    RelayNestAssertions.set(active: active, keepDisplay: keepDisplay)
}

@_cdecl("relaynest_battery")
func relaynestBattery() -> Int32 {
    let power = SystemBatteryProvider().currentPowerStatus()
    return power.onBattery ? Int32(clamping: power.batteryPercent) : -1
}

@MainActor
@_cdecl("relaynest_set_login")
func relaynestSetLogin(_ enabled: Bool) -> Bool {
    let service = SMAppService.mainApp
    do {
        if enabled, service.status != .enabled && service.status != .requiresApproval {
            try service.register()
        } else if !enabled, service.status == .enabled || service.status == .requiresApproval {
            try service.unregister()
        }
        return true
    } catch {
        if enabled, service.status == .requiresApproval {
            return true
        }
        let log = Logger(subsystem: LidSleepHelper.appIdentifier, category: "login")
        log.error("Login item update failed: \(String(describing: error), privacy: .public)")
        return false
    }
}

@MainActor
@_cdecl("relaynest_shutdown")
func relaynestShutdown() {
    RelayNestLid.shared.shutdown()
    _ = RelayNestAssertions.set(active: false, keepDisplay: false)
}
