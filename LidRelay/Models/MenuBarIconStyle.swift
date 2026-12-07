import Foundation

enum MenuBarIconStyle: String, CaseIterable, Identifiable {
    // The raw values are persisted in existing users' preferences.
    case clamshell = "coffeeType1"
    case play = "coffeeType2"
    case pulse = "coffeeType3"

    var id: String { rawValue }

    var displayName: String {
        switch self {
        case .clamshell: return "合盖续跑"
        case .play: return "播放"
        case .pulse: return "脉冲"
        }
    }
}
