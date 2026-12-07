// 管理本机网关、模型供应商、客户端接入和请求用量。
import { RotateCcw, X } from "lucide-react";
import { gateway } from "@/api/gateway";
import { ChatgptAccount } from "@/pages/gateway/components/ChatgptAccount";
import { GatewayActivity } from "@/pages/gateway/components/GatewayActivity";
import { GatewayAgents } from "@/pages/gateway/components/GatewayAgents";
import { GatewayConnection } from "@/pages/gateway/components/GatewayConnection";
import { GatewayGroups } from "@/pages/gateway/components/GatewayGroups";
import { GatewayModels } from "@/pages/gateway/components/GatewayModels";
import { GatewayProviders } from "@/pages/gateway/components/GatewayProviders";
import { useGateway } from "@/pages/gateway/hooks/useGateway";
import "./styles.css";

export default function Gateway() {
    const { view, busy, error, refreshError, update, run, clearError } =
        useGateway();

    return (
        <div className="gateway-page" aria-busy={busy}>
            {error && (
                <div className="error-banner gateway-banner" role="alert">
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
            {view?.configError ? (
                <section className="control-group gateway-fields">
                    <p role="alert">{view.configError}</p>
                    <button
                        type="button"
                        className="button secondary gateway-start"
                        disabled={busy}
                        onClick={() => void update(gateway.getState)}
                    >
                        <RotateCcw size={15} aria-hidden="true" /> 重新读取配置
                    </button>
                </section>
            ) : view ? (
                <>
                    {view.credentialError && (
                        <p className="gateway-error" role="alert">
                            {view.credentialError}
                        </p>
                    )}
                    {refreshError && (
                        <p className="gateway-error" role="status">
                            请求状态暂未更新，正在显示上次结果。
                        </p>
                    )}
                    <GatewayConnection
                        view={view}
                        busy={busy}
                        run={run}
                        update={update}
                    />
                    <GatewayProviders view={view} busy={busy} update={update} />
                    <ChatgptAccount
                        view={view}
                        busy={busy}
                        run={run}
                        update={update}
                    />
                    <GatewayModels view={view} busy={busy} update={update} />
                    <GatewayGroups view={view} busy={busy} update={update} />
                    <GatewayAgents view={view} busy={busy} run={run} />
                    <GatewayActivity view={view} busy={busy} run={run} />
                </>
            ) : error ? (
                <button
                    type="button"
                    className="button secondary gateway-start"
                    disabled={busy}
                    onClick={() => void update(gateway.getState)}
                >
                    <RotateCcw size={15} aria-hidden="true" /> 重试
                </button>
            ) : (
                <p className="help-text" role="status">
                    正在读取网关设置…
                </p>
            )}
        </div>
    );
}
