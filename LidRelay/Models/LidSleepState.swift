import Foundation

/// What "Stay awake with lid closed" is doing right now.
enum LidSleepState: Equatable {
    /// The switch is off or no session is running: the lid sleeps the Mac as usual.
    case off
    /// Closing the lid won't put the Mac to sleep.
    case active
    /// The switch is on, but a safety rule lets the Mac sleep for now.
    case paused(LidSleepPauseReason)
    /// The privileged helper isn't allowed yet (System Settings › Login Items).
    case needsApproval
    /// The helper couldn't change the setting; the lid still sleeps the Mac.
    case unavailable
    /// Lid mode ended but sleep couldn't be turned back on yet; retrying.
    case restoreFailed
}

enum LidSleepPauseReason: Equatable {
    case lowBattery
    case tooHot
}

extension LidSleepState {
    /// The line under the switch; `nil` when there's nothing to say.
    var caption: String? {
        let sleepsAnyway = "合盖后 Mac 将进入睡眠。"
        switch self {
        case .off, .active:
            return nil
        case .needsApproval:
            return "请前往系统设置，允许续行在后台运行。"
        case .paused(.lowBattery):
            return "电量低于 \(LidSleepPolicy.minimumBatteryPercent)%，合盖保活已暂停。\(sleepsAnyway)"
        case .paused(.tooHot):
            return "Mac 温度过高，合盖保活已暂停。\(sleepsAnyway)"
        case .unavailable:
            return "合盖保活暂不可用。\(sleepsAnyway)"
        case .restoreFailed:
            return "暂时无法恢复系统睡眠，正在重试。"
        }
    }

    /// Warnings mean the lid will sleep the Mac after all; the approval hint doesn't.
    var captionIsWarning: Bool {
        switch self {
        case .paused, .unavailable, .restoreFailed: return true
        case .off, .active, .needsApproval: return false
        }
    }
}

/// Everything that decides `LidSleepState`.
struct LidSleepConditions: Equatable {
    var enabled: Bool
    var sessionActive: Bool
    var helperApproved: Bool
    var power: PowerStatus
    var thermal: ProcessInfo.ThermalState
}

enum LidSleepPolicy {
    /// On battery, below this charge the lid may put the Mac to sleep again.
    static let minimumBatteryPercent = 20

    static func state(for conditions: LidSleepConditions) -> LidSleepState {
        guard conditions.enabled, conditions.sessionActive else { return .off }
        guard conditions.helperApproved else { return .needsApproval }
        if conditions.thermal == .serious || conditions.thermal == .critical { return .paused(.tooHot) }
        if conditions.power.onBattery, conditions.power.batteryPercent < minimumBatteryPercent {
            return .paused(.lowBattery)
        }
        return .active
    }
}
