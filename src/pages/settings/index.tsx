// 编辑外观、菜单栏、保活默认值和系统集成设置。
import { ChevronRight, Globe } from "lucide-react";
import { useState } from "react";
import { Toggle } from "@/components/Toggle";
import { durationPresets } from "@/data/durations";
import type {
    RelayNestCapabilities,
    RelayNestSettings,
} from "@/domain/relayNest";
import {
    appearanceOptions,
    batteryOptions,
    iconOptions,
} from "@/pages/settings/data/options";
import "./styles.css";

interface SettingsProps {
    settings: RelayNestSettings;
    capabilities: RelayNestCapabilities;
    busy: boolean;
    onOpenGateway: () => void;
    onChange: (
        settings: Partial<RelayNestSettings>,
        errorMessage?: string,
    ) => Promise<boolean>;
}

export default function Settings({
    settings,
    capabilities,
    busy,
    onOpenGateway,
    onChange,
}: SettingsProps) {
    const [hotkeyDraft, setHotkeyDraft] = useState<string>();
    const [incompleteHotkey, setIncompleteHotkey] = useState(false);
    const durationValue = settings.defaultDurationSeconds ?? "";
    const hasCustomDefault =
        settings.defaultDurationSeconds !== null &&
        !durationPresets.some(
            ({ seconds }) => seconds === settings.defaultDurationSeconds,
        );

    function update<K extends keyof RelayNestSettings>(
        key: K,
        value: RelayNestSettings[K],
    ) {
        if (!busy && settings[key] !== value) void onChange({ [key]: value });
    }

    async function applyHotkey(input: string) {
        if (busy || !capabilities.hotkey) return;

        const hotkey = input.trim();
        if (hotkey === settings.hotkey) {
            setHotkeyDraft(undefined);
            setIncompleteHotkey(false);
            return;
        }

        const keys = hotkey.split("+").map((key) => key.trim());
        const lastKey = keys.at(-1) ?? "";
        if (
            hotkey &&
            (keys.length < 2 ||
                keys.some((key) => !key) ||
                /^(?:command(?:orcontrol)?|cmd(?:orctrl)?|control|ctrl|alt|option|shift|super|meta)$/i.test(
                    lastKey,
                ))
        ) {
            setIncompleteHotkey(true);
            return;
        }

        if (
            await onChange(
                { hotkey },
                "无法更新全局快捷键。请检查按键组合后重试。",
            )
        ) {
            setHotkeyDraft(undefined);
        }
    }

    return (
        <div className="settings-content" aria-busy={busy}>
            <button
                type="button"
                className="button secondary settings-gateway-entry"
                disabled={busy}
                onClick={onOpenGateway}
            >
                <Globe size={16} aria-hidden="true" />
                本地网关
                <ChevronRight size={16} aria-hidden="true" />
            </button>
            <section aria-labelledby="appearance-heading">
                <h2 id="appearance-heading" className="section-heading">
                    外观与菜单栏
                </h2>
                <div className="control-group">
                    <fieldset className="setting-options">
                        <legend>颜色模式</legend>
                        <div className="segment-group">
                            {appearanceOptions.map(({ value, label }) => (
                                <label key={value} className="segment">
                                    <input
                                        type="radio"
                                        name="appearance"
                                        checked={settings.appearance === value}
                                        disabled={busy}
                                        onChange={() =>
                                            update("appearance", value)
                                        }
                                    />
                                    <span>{label}</span>
                                </label>
                            ))}
                        </div>
                    </fieldset>
                    <fieldset className="setting-options">
                        <legend>托盘图标</legend>
                        <div className="segment-group">
                            {iconOptions.map(({ value, label, icon: Icon }) => (
                                <label key={value} className="segment">
                                    <input
                                        type="radio"
                                        name="icon-style"
                                        checked={settings.iconStyle === value}
                                        disabled={busy}
                                        onChange={() =>
                                            update("iconStyle", value)
                                        }
                                    />
                                    <span>
                                        <Icon size={15} aria-hidden="true" />
                                        {label}
                                    </span>
                                </label>
                            ))}
                        </div>
                    </fieldset>
                    {capabilities.trayCountdown && (
                        <Toggle
                            checked={settings.showCountdown}
                            disabled={busy}
                            onChange={(checked) =>
                                update("showCountdown", checked)
                            }
                        >
                            菜单栏显示倒计时
                        </Toggle>
                    )}
                    <Toggle
                        checked={settings.hideCountdownSeconds}
                        disabled={busy}
                        onChange={(checked) =>
                            update("hideCountdownSeconds", checked)
                        }
                    >
                        倒计时隐藏秒数
                    </Toggle>
                </div>
            </section>

            <section aria-labelledby="session-settings-heading">
                <h2 id="session-settings-heading" className="section-heading">
                    保活
                </h2>
                <div className="control-group">
                    <label className="control-row setting-row">
                        <span>默认保活时长</span>
                        <select
                            className="select-input"
                            value={durationValue}
                            disabled={busy}
                            onChange={(event) => {
                                const selected = durationPresets.find(
                                    ({ seconds }) =>
                                        String(seconds ?? "") ===
                                        event.currentTarget.value,
                                );
                                if (selected)
                                    update(
                                        "defaultDurationSeconds",
                                        selected.seconds,
                                    );
                            }}
                        >
                            {durationPresets.map(({ label, seconds }) => (
                                <option key={label} value={seconds ?? ""}>
                                    {label}
                                </option>
                            ))}
                            {hasCustomDefault && (
                                <option
                                    value={durationValue}
                                >{`${Number(durationValue) / 60} 分钟`}</option>
                            )}
                        </select>
                    </label>
                    <label className="control-row setting-row">
                        <span>
                            低电量时停止保活
                            {!capabilities.battery && (
                                <small>当前设备不支持</small>
                            )}
                        </span>
                        <select
                            className="select-input"
                            value={settings.batteryThreshold}
                            disabled={busy || !capabilities.battery}
                            onChange={(event) => {
                                const value = Number(event.currentTarget.value);
                                if (batteryOptions.includes(value))
                                    update("batteryThreshold", value);
                            }}
                        >
                            {batteryOptions.map((value) => (
                                <option key={value} value={value}>
                                    {value === 0 ? "关闭" : `${value}%`}
                                </option>
                            ))}
                        </select>
                    </label>
                    <div className="hotkey-setting">
                        <label htmlFor="hotkey-input">
                            开启或停止保活的快捷键
                        </label>
                        <input
                            id="hotkey-input"
                            className="text-input"
                            type="text"
                            spellCheck={false}
                            autoComplete="off"
                            value={hotkeyDraft ?? settings.hotkey}
                            maxLength={80}
                            placeholder="CommandOrControl+Shift+K"
                            aria-describedby="hotkey-hint"
                            aria-invalid={incompleteHotkey}
                            readOnly={busy}
                            disabled={!capabilities.hotkey}
                            onChange={(event) => {
                                setHotkeyDraft(event.currentTarget.value);
                                setIncompleteHotkey(false);
                            }}
                            onBlur={(event) =>
                                void applyHotkey(event.currentTarget.value)
                            }
                            onKeyDown={(event) => {
                                if (
                                    event.key === "Enter" &&
                                    !event.nativeEvent.isComposing
                                ) {
                                    event.preventDefault();
                                    void applyHotkey(event.currentTarget.value);
                                }
                                if (event.key === "Escape") {
                                    setHotkeyDraft(undefined);
                                    setIncompleteHotkey(false);
                                }
                            }}
                        />
                        <p
                            id="hotkey-hint"
                            className={
                                incompleteHotkey
                                    ? "help-text hotkey-error"
                                    : "help-text"
                            }
                            aria-live="polite"
                        >
                            {incompleteHotkey
                                ? "请输入修饰键和一个按键，用 + 连接。"
                                : capabilities.hotkey
                                  ? "按回车或离开输入框后生效，留空关闭快捷键。"
                                  : "当前设备不支持全局快捷键。"}
                        </p>
                    </div>
                </div>
            </section>

            {(capabilities.login || capabilities.dock) && (
                <section aria-labelledby="system-settings-heading">
                    <h2
                        id="system-settings-heading"
                        className="section-heading"
                    >
                        启动与显示
                    </h2>
                    <div className="control-group">
                        {capabilities.login && (
                            <Toggle
                                checked={settings.startAtLogin}
                                disabled={busy}
                                onChange={(checked) =>
                                    update("startAtLogin", checked)
                                }
                            >
                                登录时启动
                            </Toggle>
                        )}
                        {capabilities.dock && (
                            <Toggle
                                checked={settings.showInDock}
                                disabled={busy}
                                onChange={(checked) =>
                                    update("showInDock", checked)
                                }
                            >
                                在程序坞显示
                            </Toggle>
                        )}
                    </div>
                </section>
            )}
        </div>
    );
}
