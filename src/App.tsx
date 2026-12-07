import { useState } from "react";
import { ArrowLeft, RotateCcw, Settings2, X } from "lucide-react";
import { relayNest } from "@/api/relayNest";
import { appName } from "@/data/application";
import { useRelayNest } from "@/hooks/useRelayNest";
import KeepAwake from "@/pages/keepAwake";
import Settings from "@/pages/settings";

export default function App() {
    const { state, busy, error, run, refresh, clearError } = useRelayNest();
    const [settingsOpen, setSettingsOpen] = useState(false);

    return (
        <div
            className="app-window"
            data-appearance={state?.settings.appearance}
        >
            <header className="window-header">
                {settingsOpen ? (
                    <div className="window-heading">
                        <button
                            className="button icon-button back-button"
                            type="button"
                            aria-label="返回保活"
                            disabled={busy}
                            onClick={() => {
                                clearError();
                                setSettingsOpen(false);
                            }}
                        >
                            <ArrowLeft size={18} />
                        </button>
                        <h1>设置</h1>
                    </div>
                ) : (
                    <div className="brand">
                        <img
                            src="/relaynest.png"
                            width="36"
                            height="36"
                            alt=""
                        />
                        <h1>{appName}</h1>
                    </div>
                )}
                {!settingsOpen && state && (
                    <button
                        className="button header-button"
                        type="button"
                        disabled={busy}
                        onClick={() => {
                            clearError();
                            setSettingsOpen(true);
                        }}
                    >
                        <Settings2 size={16} /> 设置
                    </button>
                )}
            </header>

            {state && error && (
                <div className="error-banner" role="alert">
                    <span>{error}</span>
                    <button
                        className="button icon-button"
                        type="button"
                        aria-label="关闭提示"
                        onClick={clearError}
                    >
                        <X size={15} />
                    </button>
                </div>
            )}

            {state ? (
                <main
                    className="window-content"
                    key={settingsOpen ? "settings" : "control"}
                >
                    {settingsOpen ? (
                        <Settings
                            settings={state.settings}
                            capabilities={state.capabilities}
                            busy={busy}
                            onChange={(
                                changes,
                                errorMessage = "无法更新设置，请重试。",
                            ) =>
                                run(
                                    () =>
                                        relayNest.saveSettings({
                                            ...state.settings,
                                            ...changes,
                                        }),
                                    errorMessage,
                                )
                            }
                        />
                    ) : (
                        <KeepAwake state={state} busy={busy} run={run} />
                    )}
                </main>
            ) : (
                <main className="loading-view">
                    {error ? (
                        <>
                            <p role="alert">{error}</p>
                            <button
                                type="button"
                                className="button secondary"
                                disabled={busy}
                                onClick={() => void refresh()}
                            >
                                <RotateCcw size={15} /> 重试
                            </button>
                        </>
                    ) : (
                        <p role="status">正在加载保活状态…</p>
                    )}
                </main>
            )}
        </div>
    );
}
