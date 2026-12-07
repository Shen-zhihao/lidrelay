// 展示保活会话、时长选择、显示器操作和合盖控制。
import { useState } from "react";
import { LaptopMinimal, Monitor, Moon, Power } from "lucide-react";
import { relayNest } from "@/api/relayNest";
import { durationPresets } from "@/data/durations";
import type { RelayNestSettings, RelayNestState } from "@/domain/relayNest";
import { DurationChoices } from "@/components/DurationChoices";
import { SessionCard } from "@/components/SessionCard";
import { Toggle } from "@/components/Toggle";
import type { RunRelayNestAction } from "@/hooks/useRelayNest";
import { useSessionControls } from "@/hooks/useSessionControls";
import { CustomDuration } from "./components/CustomDuration";
import "./styles.css";

interface KeepAwakeProps {
    state: RelayNestState;
    busy: boolean;
    run: RunRelayNestAction;
}

export default function KeepAwake({ state, busy, run }: KeepAwakeProps) {
    const { settings, capabilities, lidStatus } = state;
    const [customOpen, setCustomOpen] = useState(false);
    const { selected, controlsDisabled, chooseDuration, toggleSession } =
        useSessionControls(state, busy, run);
    const customSelected = !durationPresets.some(
        ({ seconds }) => seconds === selected,
    );

    function updateSetting(
        setting: "keepDisplayAwake" | "stayAwakeWithLidClosed",
        enabled: boolean,
    ) {
        const nextSettings: RelayNestSettings = {
            ...settings,
            [setting]: enabled,
        };
        void run(
            () => relayNest.saveSettings(nextSettings),
            "无法更新设置，请重试。",
        );
    }

    return (
        <div className="control-page">
            <SessionCard
                state={state}
                selectedDuration={selected}
                disabled={controlsDisabled}
                onToggle={toggleSession}
            />

            <DurationChoices
                title="保活时长"
                presets={durationPresets}
                selected={selected}
                disabled={controlsDisabled}
                onSelect={(seconds) => void chooseDuration(seconds)}
            >
                <button
                    type="button"
                    className="duration-button"
                    aria-haspopup="dialog"
                    aria-pressed={customSelected}
                    disabled={controlsDisabled}
                    onClick={() => setCustomOpen(true)}
                >
                    自定义…
                </button>
            </DurationChoices>

            <section className="control-group" aria-label="保活选项">
                <Toggle
                    checked={settings.keepDisplayAwake}
                    disabled={controlsDisabled}
                    onChange={(checked) =>
                        updateSetting("keepDisplayAwake", checked)
                    }
                >
                    <Monitor size={16} /> 保持屏幕常亮
                </Toggle>
                <div className="lid-option">
                    <Toggle
                        checked={settings.stayAwakeWithLidClosed}
                        disabled={controlsDisabled || !capabilities.lid}
                        onChange={(checked) =>
                            updateSetting("stayAwakeWithLidClosed", checked)
                        }
                    >
                        <LaptopMinimal size={17} /> 合盖后保持唤醒
                    </Toggle>
                    <p className="help-text lid-status" aria-live="polite">
                        {capabilities.lid
                            ? lidStatus
                            : "当前设备不支持合盖保活"}
                    </p>
                    {capabilities.lid && settings.stayAwakeWithLidClosed && (
                        <div className="lid-actions">
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() =>
                                    void run(
                                        relayNest.registerLid,
                                        "无法注册合盖保活，请检查系统设置。",
                                    )
                                }
                            >
                                注册后台项目
                            </button>
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() =>
                                    void run(
                                        relayNest.openLidSettings,
                                        "无法打开系统设置。",
                                    )
                                }
                            >
                                打开系统设置
                            </button>
                        </div>
                    )}
                </div>
            </section>

            {(capabilities.displayOff || capabilities.screensaver) && (
                <div className="shortcut-actions" aria-label="显示器操作">
                    {capabilities.displayOff && (
                        <button
                            type="button"
                            className="button secondary"
                            disabled={busy}
                            onClick={() =>
                                void run(
                                    () => relayNest.displayOff(selected),
                                    "无法关闭屏幕，请重试。",
                                )
                            }
                        >
                            <Monitor size={16} /> 关闭屏幕
                        </button>
                    )}
                    {capabilities.screensaver && (
                        <button
                            type="button"
                            className="button secondary"
                            disabled={busy}
                            onClick={() =>
                                void run(
                                    relayNest.screensaver,
                                    "无法启动屏幕保护程序，请重试。",
                                )
                            }
                        >
                            <Moon size={15} /> 屏幕保护
                        </button>
                    )}
                </div>
            )}

            <footer className="control-footer">
                <button
                    type="button"
                    className="text-button quit-button"
                    disabled={busy}
                    onClick={() =>
                        void run(relayNest.quitApp, "无法退出续流，请重试。")
                    }
                >
                    <Power size={14} /> 退出续流
                </button>
            </footer>
            {customOpen && (
                <CustomDuration
                    initialSeconds={customSelected ? selected : null}
                    onSubmit={chooseDuration}
                    onClose={() => setCustomOpen(false)}
                />
            )}
        </div>
    );
}
