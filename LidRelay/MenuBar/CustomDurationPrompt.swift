import AppKit

@MainActor
enum CustomDurationPrompt {
    static func ask() -> CaffeineDuration? {
        let range = "1 至 \(CustomDurationParser.maxMinutes.formatted()) 分钟"
        var message = "请输入保活时长，范围为 \(range)，最长 \(CustomDurationParser.maxDays) 天。"
        var text = "60"

        // Ask again on invalid input instead of silently starting nothing.
        while true {
            let alert = NSAlert()
            alert.messageText = "自定义时长"
            alert.informativeText = message
            alert.addButton(withTitle: "开始")
            alert.addButton(withTitle: "取消")

            let input = NSTextField(frame: NSRect(x: 0, y: 0, width: 220, height: 24))
            input.stringValue = text
            alert.accessoryView = input
            alert.window.initialFirstResponder = input

            guard alert.runModal() == .alertFirstButtonReturn else { return nil }
            if let duration = CustomDurationParser.parse(input.stringValue) { return duration }
            text = input.stringValue
            message = "请输入 \(range) 范围内的整数。"
        }
    }
}
