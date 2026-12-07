import SwiftUI

struct DurationSettingsView: View {
    @ObservedObject var settings: AppSettings

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                SettingsGroupLabel(text: "显示器")
                SettingsGroup {
                    SettingsRow(
                        "保持屏幕常亮",
                        subtitle: "关闭后，保活期间屏幕仍可自动熄灭。",
                        first: true,
                        isOn: $settings.keepDisplayAwake
                    )
                }

                SettingsGroupLabel(text: "倒计时")
                SettingsGroup {
                    SettingsRow("在菜单栏图标旁显示倒计时", first: true, isOn: $settings.showCountdown)
                    SettingsRow(
                        "隐藏倒计时中的秒数",
                        subtitle: "倒计时只显示小时和分钟。",
                        isOn: $settings.hideCountdownSeconds
                    )
                    SettingsRow("默认保活时长", subtitle: "使用快捷键开启保活时采用此时长。") {
                        Picker("默认保活时长", selection: defaultDurationBinding) {
                            ForEach(CaffeineDuration.standardPresets, id: \.self) { preset in
                                Text(preset.displayName).tag(preset)
                            }
                        }
                        .labelsHidden().fixedSize()
                    }
                }

                SettingsGroupLabel(text: "电池")
                SettingsGroup {
                    BatteryThresholdRow(settings: settings)
                }
            }
            .padding(20)
        }
    }

    private var defaultDurationBinding: Binding<CaffeineDuration> {
        Binding(
            get: { settings.defaultDuration },
            set: { settings.defaultDuration = $0 }
        )
    }
}

private struct BatteryThresholdRow: View {
    @ObservedObject var settings: AppSettings
    private let provider: BatteryProvider = SystemBatteryProvider()

    var body: some View {
        let snapshot = provider.currentBattery()
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("低于此电量时停止保活").font(.system(size: 13))
                Spacer()
                Text(BatteryThresholdFormatter.label(
                    hasBattery: snapshot.hasBattery,
                    percent: settings.sleepBelowBatteryPercent
                ))
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(snapshot.hasBattery ? Color.accentColor : Color.secondary)
            }
            Slider(value: percentBinding, in: 0...50, step: 5)
                .disabled(!snapshot.hasBattery)
                .accessibilityLabel("低于此电量时停止保活")
                .accessibilityValue(BatteryThresholdFormatter.label(
                    hasBattery: snapshot.hasBattery,
                    percent: settings.sleepBelowBatteryPercent
                ))
            Text(snapshot.hasBattery
                 ? "使用电池时，低于此电量会结束当前保活会话。"
                 : "未检测到电池。")
                .font(.system(size: 11))
                .foregroundStyle(snapshot.hasBattery ? Color.secondary : Color.red)
        }
        .padding(14)
    }

    private var percentBinding: Binding<Double> {
        Binding(
            get: { Double(settings.sleepBelowBatteryPercent) },
            set: { settings.sleepBelowBatteryPercent = Int($0) }
        )
    }
}
