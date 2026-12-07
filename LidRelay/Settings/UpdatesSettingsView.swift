import SwiftUI

/// The "Updates" preferences tab (design 4), wired to Sparkle via
/// `UpdaterService`: a status block with a real Check Now button, an
/// automatic-check toggle, and the update channel. View shell — excluded from
/// the coverage gate.
struct UpdatesSettingsView: View {
    @ObservedObject var settings: AppSettings

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                SettingsGroup { statusRow }

                SettingsGroupLabel(text: "自动更新")
                SettingsGroup {
                    SettingsRow(
                        "自动检查更新",
                        subtitle: "续行每天在后台检查一次更新。",
                        first: true,
                        isOn: autoCheckBinding
                    )
                }

                SettingsGroupLabel(text: "更新渠道")
                SettingsGroup {
                    SettingsRow(
                        "接收更新的渠道",
                        subtitle: "测试版的稳定性可能较低。",
                        first: true
                    ) {
                        Picker("接收更新的渠道", selection: channelBinding) {
                            ForEach(UpdateChannel.allCases) { channel in
                                Text(channel.displayName).tag(channel)
                            }
                        }
                        .labelsHidden().fixedSize()
                    }
                }
            }
            .padding(20)
        }
    }

    private var statusRow: some View {
        HStack(spacing: 14) {
            Image("AppGlyph")
                .resizable().frame(width: 52, height: 52)
                .shadow(color: .black.opacity(0.18), radius: 3, y: 2)
                .accessibilityHidden(true)  // decorative
            VStack(alignment: .leading, spacing: 2) {
                Text("当前版本 \(version)")
                    .font(.system(size: 14, weight: .semibold))
                Text("上次检查 · \(lastCheckedText)")
                    .font(.system(size: 12)).foregroundStyle(.secondary)
            }
            Spacer(minLength: 12)
            Button("检查更新") { UpdaterService.shared.checkForUpdates() }
                .buttonStyle(.borderedProminent)
                .disabled(!UpdaterService.shared.canCheckForUpdates)
        }
        .padding(16)
    }

    private var autoCheckBinding: Binding<Bool> {
        Binding(
            get: { settings.autoCheckUpdates },
            set: {
                settings.autoCheckUpdates = $0
                UpdaterService.shared.automaticallyChecksForUpdates = $0
            }
        )
    }

    private var channelBinding: Binding<UpdateChannel> {
        Binding(get: { settings.updateChannel }, set: { settings.updateChannel = $0 })
    }

    private var lastCheckedText: String {
        guard let date = UpdaterService.shared.lastUpdateCheckDate else { return "尚未检查" }
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "zh-Hans")
        formatter.dateStyle = .medium
        formatter.timeStyle = .short
        return formatter.string(from: date)
    }

    private var version: String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "1.0"
        let build = info?["CFBundleVersion"] as? String ?? "1"
        return "\(short) (\(build))"
    }
}
