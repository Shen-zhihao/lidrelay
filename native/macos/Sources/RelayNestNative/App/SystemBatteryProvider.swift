import Foundation
import IOKit.ps

/// Live battery readings via IOKit. Parsing lives in `BatterySnapshotParser`.
struct SystemBatteryProvider {
    func currentPowerStatus() -> PowerStatus {
        let snapshot = IOPSCopyPowerSourcesInfo().takeRetainedValue()
        let type = IOPSGetProvidingPowerSourceType(snapshot)?.takeUnretainedValue() as String?
        return BatterySnapshotParser.powerStatus(providingType: type, descriptions: Self.powerSourceDescriptions())
    }

    static func powerSourceDescriptions() -> [[String: AnyObject]] {
        let snapshot = IOPSCopyPowerSourcesInfo().takeRetainedValue()
        let sources = IOPSCopyPowerSourcesList(snapshot).takeRetainedValue() as [CFTypeRef]
        return sources.compactMap {
            IOPSGetPowerSourceDescription(snapshot, $0)?.takeUnretainedValue() as? [String: AnyObject]
        }
    }
}
