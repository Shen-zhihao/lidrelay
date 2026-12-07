// 展示从系统状态栏打开的保活快捷面板。
import { useEffect, useState } from "react";
import { AppWindow, LaptopMinimal, Power, RotateCcw, X } from "lucide-react";
import { relayNest } from "@/api/relayNest";
import { DurationChoices } from "@/components/DurationChoices";
import { SessionCard } from "@/components/SessionCard";
import { appName } from "@/data/application";
import { useRelayNest } from "@/hooks/useRelayNest";
import { useSessionControls } from "@/hooks/useSessionControls";
import { trayDurationPresets } from "./data/durations";
import "./styles.css";

export default function TrayPanel() {
    const { state, busy, error, run, refresh, clearError } = useRelayNest();
    const { selected, controlsDisabled, chooseDuration, toggleSession } =
        useSessionControls(state, busy, run);
    const [hideError, setHideError] = useState("");

    useEffect(() => {
        function handleEscape(event: KeyboardEvent) {
            if (
                event.key !== "Escape" ||
                event.repeat ||
                event.defaultPrevented
            )
                return;

            event.preventDefault();
            void relayNest
                .hideTrayPanel()
                .catch(() => setHideError("无法关闭快捷面板，请重试。"));
        }

        window.addEventListener("keydown", handleEscape);
        return () => window.removeEventListener("keydown", handleEscape);
    }, []);

    const message = hideError || error;

    return (
        <div
            className="app-window tray-panel"
            data-appearance={state?.settings.appearance}
        >
            <header className="window-header">
                <div className="brand">
                    <img src="/relaynest.png" width="32" height="32" alt="" />
                    <h1>{appName}</h1>
                </div>
            </header>

            <main className="window-content tray-panel-content">
                {message && (
                    <div className="error-banner" role="alert">
                        <span>{message}</span>
                        <button
                            type="button"
                            className="button icon-button"
                            aria-label="关闭提示"
                            onClick={() => {
                                setHideError("");
                                clearError();
                            }}
                        >
                            <X size={15} />
                        </button>
                    </div>
                )}

                {state ? (
                    <>
                        <SessionCard
                            state={state}
                            selectedDuration={selected}
                            disabled={controlsDisabled}
                            onToggle={toggleSession}
                        />
                        <DurationChoices
                            title="快捷时长"
                            presets={trayDurationPresets}
                            selected={selected}
                            disabled={controlsDisabled}
                            onSelect={(seconds) => void chooseDuration(seconds)}
                        />
                        {state.capabilities.lid && state.lidStatus && (
                            <p className="tray-lid-status" aria-live="polite">
                                <LaptopMinimal size={16} aria-hidden="true" />
                                {state.lidStatus}
                            </p>
                        )}
                    </>
                ) : (
                    <div className="loading-view">
                        {error ? (
                            <button
                                type="button"
                                className="button secondary"
                                disabled={busy}
                                onClick={() => void refresh()}
                            >
                                <RotateCcw size={15} /> 重试
                            </button>
                        ) : (
                            <p role="status">正在加载保活状态…</p>
                        )}
                    </div>
                )}
            </main>

            <footer className="tray-panel-footer">
                <button
                    type="button"
                    className="button secondary"
                    disabled={busy}
                    onClick={() => {
                        setHideError("");
                        void run(
                            relayNest.openMainWindow,
                            "无法打开续流，请重试。",
                        );
                    }}
                >
                    <AppWindow size={16} aria-hidden="true" /> 打开续流
                </button>
                <button
                    type="button"
                    className="button secondary"
                    disabled={busy}
                    onClick={() => {
                        setHideError("");
                        void run(relayNest.quitApp, "无法退出续流，请重试。");
                    }}
                >
                    <Power size={15} aria-hidden="true" /> 退出续流
                </button>
            </footer>
        </div>
    );
}
