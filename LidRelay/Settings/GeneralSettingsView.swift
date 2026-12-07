import KeyboardShortcuts
import SwiftUI

struct GeneralSettingsView: View {
    @ObservedObject var settings: AppSettings
    let loginItem: LoginItemManager
    let onDockVisibilityChange: (Bool) -> Void

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                SettingsGroupLabel(text: "外观")
                SettingsGroup {
                    SettingsRow(
                        "颜色模式",
                        subtitle: "可跟随 macOS 的浅色或深色设置。",
                        first: true
                    ) {
                        MacSegmentedControl(
                            selection: appearanceModeBinding,
                            values: AppearanceMode.allCases
                        ) { mode, selected in
                            HStack(spacing: 5) {
                                if let icon = icon(for: mode) {
                                    Image(systemName: icon).font(.system(size: 11))
                                }
                                Text(mode.displayName).font(.system(size: 12, weight: .medium))
                            }
                            .foregroundStyle(selected ? Color.primary : Color.secondary)
                        }
                    }
                }

                SettingsGroupLabel(text: "菜单栏")
                SettingsGroup {
                    SettingsRow(
                        "菜单栏图标",
                        subtitle: "选择续行在菜单栏中的图标样式。",
                        first: true
                    ) {
                        MenuBarGlyphPicker(selection: appearanceBinding)
                    }
                    SettingsRow("全局快捷键") {
                        KeyboardShortcuts.Recorder(for: .toggleCaffeine)
                            .accessibilityLabel("开启或停止保活的全局快捷键")
                    }
                }

                SettingsGroupLabel(text: "启动与显示")
                SettingsGroup {
                    SettingsRow("登录时启动", first: true, isOn: startAtLoginBinding)
                    SettingsRow("在程序坞显示图标", isOn: showInDockBinding)
                    SettingsRow(
                        "启动时显示使用提示",
                        isOn: $settings.showInstructionMessage
                    )
                }
            }
            .padding(20)
        }
    }

    private func icon(for mode: AppearanceMode) -> String? {
        switch mode {
        case .auto: return nil
        case .light: return "sun.max.fill"
        case .dark: return "moon.fill"
        }
    }

    private var actions: GeneralSettingsActions {
        GeneralSettingsActions(
            settings: settings,
            loginItem: loginItem,
            onDockVisibilityChange: onDockVisibilityChange
        )
    }

    private var appearanceBinding: Binding<MenuBarIconStyle> {
        Binding(get: { settings.iconStyle }, set: { actions.setIconStyle($0) })
    }

    private var appearanceModeBinding: Binding<AppearanceMode> {
        Binding(get: { settings.appearanceMode }, set: { settings.appearanceMode = $0 })
    }

    private var startAtLoginBinding: Binding<Bool> {
        Binding(get: { settings.startAtLogin }, set: { actions.setStartAtLogin($0) })
    }

    private var showInDockBinding: Binding<Bool> {
        Binding(get: { settings.showIconInDock }, set: { actions.setShowInDock($0) })
    }
}
