import Foundation
import os.log

/// `pmset displaysleepnow`: every display sleeps right away and the Mac keeps
/// running. Needs no admin rights. A failure only shows up as the exit status,
/// which arrives after `run()` returns, so it is logged rather than thrown.
struct PMSetDisplaySleeper: DisplaySleeping {
    private static let log = Logger(subsystem: LidSleepHelper.appIdentifier, category: "display")

    func sleepDisplayNow() throws {
        let pmset = Process()
        pmset.executableURL = URL(fileURLWithPath: "/usr/bin/pmset")
        pmset.arguments = ["displaysleepnow"]
        pmset.terminationHandler = { process in
            guard process.terminationStatus != 0 else { return }
            Self.log.error("pmset displaysleepnow exited with status \(process.terminationStatus)")
        }
        try pmset.run()
    }
}

/// `pmset sleepnow`, like choosing Sleep from the Apple menu. The console user may
/// run it without admin rights; a failure shows up only in the exit status.
struct PMSetSystemSleeper: SystemSleeping {
    private static let log = Logger(subsystem: LidSleepHelper.appIdentifier, category: "lid")

    func sleepNow() throws {
        let pmset = Process()
        pmset.executableURL = URL(fileURLWithPath: "/usr/bin/pmset")
        pmset.arguments = ["sleepnow"]
        pmset.terminationHandler = { process in
            guard process.terminationStatus != 0 else { return }
            Self.log.error("pmset sleepnow exited with status \(process.terminationStatus)")
        }
        try pmset.run()
    }
}
