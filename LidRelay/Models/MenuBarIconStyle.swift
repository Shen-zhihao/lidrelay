import Foundation

enum MenuBarIconStyle: String, CaseIterable, Identifiable {
    case coffeeType1
    case coffeeType2
    case coffeeType3

    var id: String { rawValue }

    var displayName: String {
        switch self {
        case .coffeeType1: return "咖啡杯样式一"
        case .coffeeType2: return "咖啡杯样式二"
        case .coffeeType3: return "咖啡杯样式三"
        }
    }
}
