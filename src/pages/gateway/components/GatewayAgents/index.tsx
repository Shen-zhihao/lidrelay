import { useState } from "react";
import { gateway } from "@/api/gateway";
import type {
    GatewayAgent,
    GatewayPreview,
    GatewayProtocol,
    GatewayProvider,
    GatewayView,
} from "@/domain/gateway";
import type { RunGatewayAction } from "@/pages/gateway/hooks/useGateway";

interface GatewayAgentsProps {
    view: GatewayView;
    busy: boolean;
    run: RunGatewayAction;
}

const clients: {
    id: GatewayAgent;
    name: string;
    protocol: GatewayProtocol;
    detail: string;
}[] = [
    {
        id: "codexCli",
        name: "Codex CLI",
        protocol: "responses",
        detail: "Codex 0.134 或更新版本。设置 RELAYNEST_GATEWAY_TOKEN 后，运行 codex --profile relaynest。",
    },
    {
        id: "codexDesktop",
        name: "Codex 桌面端（预览）",
        protocol: "responses",
        detail: "macOS 本地会话。保存后完全退出并重开 Codex，钥匙串可能询问访问权限。",
    },
    {
        id: "claudeCode",
        name: "Claude Code CLI",
        protocol: "messages",
        detail: "在同一终端设置 RELAYNEST_GATEWAY_TOKEN，再通过接入脚本启动。上游使用 Anthropic API Key 或兼容 Messages 的服务，不读取 Claude 消费者订阅凭据。",
    },
    {
        id: "openCode",
        name: "OpenCode CLI 1.x",
        protocol: "chatCompletions",
        detail: "在同一终端设置 RELAYNEST_GATEWAY_TOKEN，再通过接入脚本启动。更新别名后重新生成脚本。",
    },
];

function providerServes(provider: GatewayProvider, protocol: GatewayProtocol) {
    if (provider.kind !== "apiKey") return protocol === "responses";
    const endpoint =
        protocol === "responses"
            ? provider.endpoints.responses
            : protocol === "chatCompletions"
              ? provider.endpoints.chatCompletions
              : provider.endpoints.messages;
    return endpoint.trim().length > 0 || provider.protocol === protocol;
}

function providerUpstream(
    provider: GatewayProvider,
    client: GatewayProtocol,
): GatewayProtocol | null {
    if (providerServes(provider, client)) return client;
    if (providerServes(provider, "responses")) return "responses";
    return null;
}

export function GatewayAgents({ view, busy, run }: GatewayAgentsProps) {
    const [modelDraft, setModelDraft] = useState("");
    const [preview, setPreview] = useState<GatewayPreview>();
    const [notice, setNotice] = useState("");
    const [launcher, setLauncher] = useState("");
    const [client, setClient] = useState(clients[0]);
    const agent = client.id;
    const models = view.config.routes.filter((route) => {
        if (!route.enabled) return false;
        const targets =
            route.members.length > 0
                ? view.config.routes.filter(({ alias }) =>
                      route.members.includes(alias),
                  )
                : [route];
        return targets.some((target) => {
            const provider = view.config.providers.find(
                ({ id }) => id === target.providerId,
            );
            return (
                provider !== undefined &&
                providerUpstream(provider, client.protocol) !== null
            );
        });
    });
    const model = models.some(({ alias }) => alias === modelDraft)
        ? modelDraft
        : (models[0]?.alias ?? "");

    function previewChange(remove: boolean) {
        setNotice("");
        setPreview(undefined);
        void run(
            () => gateway.previewAgent(agent, model || null, remove),
            setPreview,
        );
    }

    async function applyChange(change: GatewayPreview) {
        if (await run(() => gateway.applyAgent(change.id))) {
            setNotice(
                change.remove
                    ? `已撤销 ${client.name} 接入。`
                    : `已写入 ${client.name} 配置。`,
            );
            setLauncher(
                !change.remove &&
                    (agent === "claudeCode" || agent === "openCode")
                    ? `sh '${change.path.replaceAll("'", "'\\''")}'`
                    : "",
            );
            setPreview(undefined);
        }
    }

    return (
        <details className="gateway-disclosure control-group">
            <summary>客户端接入</summary>
            <div className="gateway-fields">
                <label>
                    客户端
                    <select
                        className="select-input"
                        value={agent}
                        disabled={busy}
                        onChange={(event) => {
                            const chosen = clients.find(
                                ({ id }) => id === event.currentTarget.value,
                            );
                            if (chosen) {
                                setClient(chosen);
                                setPreview(undefined);
                                setNotice("");
                                setLauncher("");
                            }
                        }}
                    >
                        {clients.map(({ id, name }) => (
                            <option key={id} value={id}>
                                {name}
                            </option>
                        ))}
                    </select>
                </label>
                <label>
                    模型别名
                    <select
                        className="select-input"
                        disabled={busy || models.length === 0}
                        value={model}
                        onChange={(event) => {
                            setModelDraft(event.currentTarget.value);
                            setPreview(undefined);
                        }}
                    >
                        {models.length === 0 && (
                            <option value="">请先启用模型</option>
                        )}
                        {models.map(({ alias }) => (
                            <option key={alias} value={alias}>
                                {alias}
                            </option>
                        ))}
                    </select>
                </label>
                <div className="gateway-actions">
                    <button
                        type="button"
                        className="button secondary"
                        disabled={busy || !view.tokenSaved || !model}
                        onClick={() => previewChange(false)}
                    >
                        预览接入…
                    </button>
                    <button
                        type="button"
                        className="text-button"
                        disabled={busy}
                        onClick={() => previewChange(true)}
                    >
                        预览撤销…
                    </button>
                </div>
                <p className="help-text">{client.detail}</p>
                {launcher && (
                    <code className="gateway-wrap gateway-connect-command">
                        {launcher}
                    </code>
                )}
                {preview && (
                    <div className="gateway-fields gateway-confirm">
                        <h3>
                            {preview.remove ? "确认撤销接入" : "确认写入配置"}
                        </h3>
                        <code className="gateway-wrap">{preview.path}</code>
                        <ul>
                            {preview.fields.map((field) => (
                                <li className="gateway-wrap" key={field}>
                                    {field}
                                </li>
                            ))}
                        </ul>
                        <div className="gateway-actions">
                            <button
                                type="button"
                                className="button secondary"
                                disabled={busy}
                                onClick={() => void applyChange(preview)}
                            >
                                {preview.remove ? "确认撤销" : "确认写入"}
                            </button>
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() => setPreview(undefined)}
                            >
                                取消
                            </button>
                        </div>
                    </div>
                )}
                {notice && (
                    <p className="help-text" role="status">
                        {notice}
                    </p>
                )}
            </div>
        </details>
    );
}
