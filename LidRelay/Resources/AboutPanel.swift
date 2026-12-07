import AppKit
import SwiftUI

/// A centered About window with the app version, license, and project links.
/// The window is retained statically so reopening reuses it.
@MainActor
enum AboutPanel {
    private static var window: NSWindow?

    static func show() {
        let window = self.window ?? makeWindow()
        self.window = window
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
    }

    private static func makeWindow() -> NSWindow {
        let window = NSWindow(contentViewController: NSHostingController(rootView: AboutView()))
        window.title = "关于续行"
        window.styleMask = [.titled, .closable, .fullSizeContentView]
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.isMovableByWindowBackground = true
        window.isReleasedWhenClosed = false
        window.center()
        return window
    }
}

private struct AboutView: View {
    private static let repository = URL(string: "https://github.com/Shen-zhihao/lidrelay")

    private var version: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1.0"
    }
    private var build: String {
        Bundle.main.infoDictionary?["CFBundleVersion"] as? String ?? "1"
    }

    var body: some View {
        VStack(spacing: 4) {
            Image("AppGlyph")
                .resizable().frame(width: 104, height: 104)
                .shadow(color: .black.opacity(0.22), radius: 10, y: 8)
                .padding(.bottom, 14)
                .accessibilityHidden(true)  // decorative: the name is right below it

            Text("续行").font(.system(size: 22, weight: .bold))
            Text("版本 \(version) (\(build))")
                .font(.system(size: 12)).foregroundStyle(.secondary)

            Text("让 Mac 在合盖后保持唤醒，让正在运行的 Codex 等任务继续执行。")
                .font(.system(size: 13))
                .multilineTextAlignment(.center)
                .foregroundStyle(.primary)
                .padding(.top, 12)
                .frame(maxWidth: 236)

            if let repository = Self.repository {
                HStack(spacing: 8) {
                    Link("MIT 许可证", destination: repository.appendingPathComponent("blob/main/LICENSE"))
                    Link("反馈问题", destination: repository.appendingPathComponent("issues/new/choose"))
                    Link("GitHub", destination: repository)
                        .buttonStyle(.borderedProminent)
                }
                .padding(.top, 20)
            }
        }
        .padding(EdgeInsets(top: 44, leading: 24, bottom: 28, trailing: 24))
        .frame(width: 300)
    }
}
