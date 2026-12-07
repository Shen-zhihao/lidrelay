import AppKit

/// Explains "Stay awake with lid closed" before its one-time approval.
@MainActor
enum LidModePrompt {
    /// `true` to go ahead.
    static func confirm() -> Bool {
        let alert = NSAlert()
        alert.messageText = "允许合盖后保持唤醒？"
        alert.informativeText = """
        首次使用时，请在系统设置中允许续行在后台运行。合盖保活只在保活会话期间生效。\
        使用电池时电量低于 \(LidSleepPolicy.minimumBatteryPercent)% 或 Mac 温度过高时，合盖保活会自动暂停。

        保活期间请保持通风，避免把 Mac 放进包里。
        """
        alert.addButton(withTitle: "继续")
        alert.addButton(withTitle: "取消")
        NSApp.activate()
        return alert.runModal() == .alertFirstButtonReturn
    }

    /// Shown when the helper can't be registered at all (e.g. an unsigned build).
    static func showUnavailable() {
        let alert = NSAlert()
        alert.messageText = "合盖保活暂不可用"
        alert.informativeText = "续行无法注册后台辅助程序。请确认应用和辅助程序均已使用同一 Apple 团队的证书签名。"
        alert.addButton(withTitle: "好")
        NSApp.activate()
        alert.runModal()
    }
}
