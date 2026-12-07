import { useState } from "react";
import { Globe, KeyRound } from "lucide-react";
import { gateway } from "@/api/gateway";
import { Toggle } from "@/components/Toggle";
import type { GatewayView } from "@/domain/gateway";
import type { RunGatewayAction } from "@/pages/gateway/hooks/useGateway";

interface GatewayConnectionProps {
    view: GatewayView;
    busy: boolean;
    run: RunGatewayAction;
    update: (action: () => Promise<GatewayView>) => Promise<boolean>;
}

const statusLabels = {
    stopped: "已停止",
    starting: "正在启动",
    running: "运行中",
    stopping: "正在停止",
    error: "启动失败",
} as const;

export function GatewayConnection({
    view,
    busy,
    run,
    update,
}: GatewayConnectionProps) {
    const [portDraft, setPortDraft] = useState<string>();
    const [token, setToken] = useState<string>();
    const [rotating, setRotating] = useState(false);
    const running = view.status.state === "running";
    const switching =
        view.status.state === "starting" || view.status.state === "stopping";
    const port = portDraft ?? String(view.config.listenPort);
    const parsedPort = /^\d+$/.test(port) ? Number(port) : 0;
    const canSavePort =
        parsedPort >= 1 &&
        parsedPort <= 65535 &&
        parsedPort !== view.config.listenPort;
    const address = `http://127.0.0.1:${view.status.port}/v1`;

    async function savePort() {
        if (
            await update(() =>
                gateway.saveConfig({ kind: "port", listenPort: parsedPort }),
            )
        )
            setPortDraft(undefined);
    }

    async function rotateToken() {
        if (await update(gateway.rotateToken)) {
            setRotating(false);
            setToken(undefined);
        }
    }

    return (
        <section
            className="gateway-connection control-group"
            aria-label="网关连接"
        >
            <Toggle
                checked={running}
                disabled={busy || switching || (!running && !view.tokenSaved)}
                onChange={(enabled) =>
                    void update(enabled ? gateway.start : gateway.stop)
                }
            >
                <Globe size={17} aria-hidden="true" /> 启用网关
            </Toggle>
            <div className="gateway-endpoint">
                <span
                    className="gateway-state"
                    data-running={running}
                    role="status"
                >
                    {statusLabels[view.status.state]}
                </span>
                <label>
                    <span className="gateway-label">API 地址</span>
                    <input
                        type="text"
                        className="text-input gateway-mono"
                        value={address}
                        readOnly
                        onFocus={(event) => event.currentTarget.select()}
                    />
                </label>
                {view.status.error && (
                    <p className="gateway-error" role="alert">
                        {view.status.error}
                    </p>
                )}
                <form
                    className="gateway-row"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (canSavePort) void savePort();
                    }}
                >
                    <label htmlFor="gateway-port">监听端口</label>
                    <input
                        id="gateway-port"
                        className="text-input gateway-port"
                        inputMode="numeric"
                        pattern="[0-9]+"
                        value={port}
                        maxLength={5}
                        disabled={busy || running || switching}
                        onChange={(event) =>
                            setPortDraft(event.currentTarget.value)
                        }
                    />
                    <button
                        className="button secondary"
                        disabled={busy || running || switching || !canSavePort}
                    >
                        保存端口
                    </button>
                </form>
                {running && (
                    <p className="help-text">
                        关闭窗口后继续运行。退出续流会停止网关。
                    </p>
                )}
            </div>
            <div className="gateway-fields">
                <div className="gateway-row">
                    <KeyRound size={15} aria-hidden="true" />
                    <strong>本机令牌</strong>
                    <span className="help-text">
                        {view.tokenSaved ? "已保存" : "启动前请先创建"}
                    </span>
                </div>
                <div className="gateway-actions">
                    {view.tokenSaved ? (
                        <>
                            <button
                                type="button"
                                className="button secondary"
                                disabled={busy}
                                onClick={() =>
                                    token
                                        ? setToken(undefined)
                                        : void run(
                                              gateway.revealToken,
                                              setToken,
                                          )
                                }
                            >
                                {token ? "隐藏令牌" : "查看令牌"}
                            </button>
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() => setRotating(true)}
                            >
                                换发令牌…
                            </button>
                        </>
                    ) : (
                        <button
                            type="button"
                            className="button secondary"
                            disabled={busy}
                            onClick={() => void rotateToken()}
                        >
                            创建令牌
                        </button>
                    )}
                </div>
                {token && (
                    <input
                        className="text-input gateway-mono"
                        aria-label="本机令牌"
                        readOnly
                        value={token}
                        onFocus={(event) => event.currentTarget.select()}
                    />
                )}
                {rotating && (
                    <div
                        className="gateway-fields gateway-confirm"
                        role="group"
                        aria-label="确认换发本机令牌"
                    >
                        <p>换发后，已接入的客户端需要改用新令牌。</p>
                        <div className="gateway-actions">
                            <button
                                type="button"
                                className="button secondary"
                                disabled={busy}
                                onClick={() => void rotateToken()}
                            >
                                确认换发
                            </button>
                            <button
                                type="button"
                                className="text-button"
                                onClick={() => setRotating(false)}
                            >
                                取消
                            </button>
                        </div>
                    </div>
                )}
            </div>
        </section>
    );
}
