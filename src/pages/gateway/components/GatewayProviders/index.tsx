import { useState } from "react";
import { gateway } from "@/api/gateway";
import { providerPresets } from "@/pages/gateway/data/providers";
import type {
    GatewayAuth,
    GatewayProtocol,
    GatewayProviderEndpoints,
    GatewayView,
    ProviderDraft,
} from "@/domain/gateway";

interface GatewayProvidersProps {
    view: GatewayView;
    busy: boolean;
    update: (action: () => Promise<GatewayView>) => Promise<boolean>;
}

const protocolNames = {
    responses: "Responses",
    chatCompletions: "Chat Completions",
    messages: "Messages",
} satisfies Record<GatewayProtocol, string>;
const protocols = [
    "responses",
    "chatCompletions",
    "messages",
] satisfies GatewayProtocol[];
const authNames = {
    auto: "自动",
    bearer: "Authorization: Bearer",
    xApiKey: "x-api-key",
    both: "两者都发送",
} satisfies Record<GatewayAuth, string>;
const authModes = [
    "auto",
    "bearer",
    "xApiKey",
    "both",
] satisfies GatewayAuth[];
const emptyEndpoints: GatewayProviderEndpoints = {
    responses: "",
    chatCompletions: "",
    messages: "",
};
const blankProvider: ProviderDraft = {
    id: "",
    name: "",
    baseUrl: "",
    protocol: "responses",
    auth: "auto",
    endpoints: emptyEndpoints,
};

export function GatewayProviders({
    view,
    busy,
    update,
}: GatewayProvidersProps) {
    const [editor, setEditor] = useState<{
        draft: ProviderDraft;
        editing: boolean;
    }>();
    const [apiKey, setApiKey] = useState("");
    const [removing, setRemoving] = useState<string>();
    const [presetId, setPresetId] = useState("");
    const providers = view.config.providers.filter(
        (provider) => provider.kind === "apiKey",
    );
    const preset = providerPresets.find(({ id }) => id === presetId);

    function editProvider(draft: ProviderDraft, editing: boolean) {
        setEditor({ draft, editing });
        setApiKey("");
        setRemoving(undefined);
        setPresetId("");
    }

    function updateDraft(changes: Partial<ProviderDraft>) {
        setEditor(
            (previous) =>
                previous && {
                    ...previous,
                    draft: { ...previous.draft, ...changes },
                },
        );
    }

    async function saveProvider(draft: ProviderDraft) {
        if (
            await update(() =>
                gateway.saveProvider(draft, apiKey.trim() || null),
            )
        ) {
            setEditor(undefined);
            setApiKey("");
        }
    }

    return (
        <details
            className="gateway-disclosure control-group"
            open={providers.length === 0 || undefined}
        >
            <summary>
                API Key 供应商{" "}
                <span className="help-text">{providers.length} 个</span>
            </summary>
            <div className="gateway-fields">
                {providers.map((provider) => {
                    const saved = view.credentials.some(
                        (credential) =>
                            credential.providerId === provider.id &&
                            credential.saved,
                    );
                    const used = view.config.routes.some(
                        (route) => route.providerId === provider.id,
                    );
                    return (
                        <div key={provider.id} className="gateway-item">
                            <div className="gateway-item-title">
                                <strong>{provider.name}</strong>
                                <span className="help-text">
                                    {saved ? "密钥已保存" : "缺少密钥"}
                                </span>
                            </div>
                            <p className="help-text gateway-wrap">
                                {protocolNames[provider.protocol]} ·{" "}
                                {provider.baseUrl}
                            </p>
                            <p className="help-text">
                                {provider.models.length > 0
                                    ? `模型目录 ${provider.models.length} 个`
                                    : "模型目录未拉取"}
                            </p>
                            <div className="gateway-actions">
                                <button
                                    type="button"
                                    className="text-button"
                                    disabled={busy || !saved}
                                    onClick={() =>
                                        void update(() =>
                                            gateway.fetchModels(provider.id),
                                        )
                                    }
                                >
                                    刷新模型目录
                                </button>
                                <button
                                    type="button"
                                    className="text-button"
                                    disabled={busy}
                                    onClick={() => editProvider(provider, true)}
                                >
                                    编辑
                                </button>
                                <button
                                    type="button"
                                    className="text-button"
                                    disabled={busy || used}
                                    onClick={() => setRemoving(provider.id)}
                                >
                                    移除…
                                </button>
                            </div>
                            {removing === provider.id && (
                                <div className="gateway-confirm gateway-fields">
                                    <p>
                                        移除 {provider.name} 及其保存的 API
                                        Key？
                                    </p>
                                    <div className="gateway-actions">
                                        <button
                                            type="button"
                                            className="button secondary"
                                            disabled={busy}
                                            onClick={() =>
                                                void update(() =>
                                                    gateway.deleteProvider(
                                                        provider.id,
                                                    ),
                                                ).then((saved) => {
                                                    if (saved)
                                                        setRemoving(undefined);
                                                })
                                            }
                                        >
                                            确认移除
                                        </button>
                                        <button
                                            type="button"
                                            className="text-button"
                                            onClick={() =>
                                                setRemoving(undefined)
                                            }
                                        >
                                            取消
                                        </button>
                                    </div>
                                </div>
                            )}
                        </div>
                    );
                })}
                {providers.length === 0 && !editor && (
                    <p className="help-text">
                        添加供应商后，可将上游模型映射为本机别名。
                    </p>
                )}
                {!editor && (
                    <button
                        type="button"
                        className="button secondary gateway-start"
                        disabled={busy}
                        onClick={() => editProvider(blankProvider, false)}
                    >
                        添加供应商
                    </button>
                )}
                {editor && (
                    <form
                        className="gateway-fields gateway-editor"
                        onSubmit={(event) => {
                            event.preventDefault();
                            void saveProvider(editor.draft);
                        }}
                    >
                        {!editor.editing && (
                            <label>
                                供应商预设
                                <select
                                    className="select-input"
                                    value={presetId}
                                    onChange={(event) => {
                                        const next = providerPresets.find(
                                            ({ id }) =>
                                                id === event.currentTarget.value,
                                        );
                                        setPresetId(next?.id ?? "");
                                        if (next) {
                                            updateDraft({
                                                id: next.id,
                                                name: next.name,
                                                baseUrl: next.baseUrl,
                                                protocol: next.protocol,
                                                auth: "auto",
                                                endpoints: emptyEndpoints,
                                            });
                                            setApiKey("");
                                        }
                                    }}
                                >
                                    <option value="">自定义</option>
                                    {providerPresets.map(({ id, name }) => (
                                        <option key={id} value={id}>
                                            {name}
                                        </option>
                                    ))}
                                </select>
                                {preset && (
                                    <span className="help-text">
                                        {preset.note}
                                    </span>
                                )}
                            </label>
                        )}
                        <label>
                            供应商名称
                            <input
                                className="text-input"
                                value={editor.draft.name}
                                required
                                maxLength={80}
                                onChange={(event) =>
                                    updateDraft({
                                        name: event.currentTarget.value,
                                    })
                                }
                            />
                        </label>
                        <label>
                            供应商 ID
                            <input
                                className="text-input"
                                value={editor.draft.id}
                                readOnly={editor.editing}
                                required
                                pattern="[A-Za-z0-9_\-]+"
                                maxLength={64}
                                placeholder="work"
                                onChange={(event) =>
                                    updateDraft({
                                        id: event.currentTarget.value,
                                    })
                                }
                            />
                        </label>
                        <label>
                            上游协议
                            <select
                                className="select-input"
                                value={editor.draft.protocol}
                                onChange={(event) => {
                                    const protocol = protocols.find(
                                        (choice) =>
                                            choice ===
                                            event.currentTarget.value,
                                    );
                                    if (protocol) updateDraft({ protocol });
                                }}
                            >
                                {protocols.map((protocol) => (
                                    <option key={protocol} value={protocol}>
                                        {protocolNames[protocol]}
                                    </option>
                                ))}
                            </select>
                        </label>
                        <label>
                            鉴权方式
                            <select
                                className="select-input"
                                value={editor.draft.auth}
                                onChange={(event) => {
                                    const auth = authModes.find(
                                        (choice) =>
                                            choice ===
                                            event.currentTarget.value,
                                    );
                                    if (auth) updateDraft({ auth });
                                }}
                            >
                                {authModes.map((auth) => (
                                    <option key={auth} value={auth}>
                                        {authNames[auth]}
                                    </option>
                                ))}
                            </select>
                            <span className="help-text">
                                自动：Messages 用 x-api-key，其它用 Bearer。
                            </span>
                        </label>
                        <label>
                            API 基地址
                            <input
                                className="text-input"
                                value={editor.draft.baseUrl}
                                type="url"
                                required
                                placeholder="https://api.example.com/v1"
                                onChange={(event) =>
                                    updateDraft({
                                        baseUrl: event.currentTarget.value,
                                    })
                                }
                            />
                        </label>
                        <details className="gateway-fields gateway-endpoint-options">
                            <summary>多协议地址（可选）</summary>
                            {(
                                [
                                    ["responses", "Responses 基地址"],
                                    ["chatCompletions", "Chat Completions 基地址"],
                                    ["messages", "Messages 基地址"],
                                ] as const
                            ).map(([field, label]) => (
                                <label key={field}>
                                    {label}
                                    <input
                                        className="text-input"
                                        type="url"
                                        value={editor.draft.endpoints[field]}
                                        placeholder="https://api.example.com/v1"
                                        onChange={(event) =>
                                            updateDraft({
                                                endpoints: {
                                                    ...editor.draft.endpoints,
                                                    [field]:
                                                        event.currentTarget.value,
                                                },
                                            })
                                        }
                                    />
                                </label>
                            ))}
                            <p className="help-text">
                                留空时沿用上面的 API
                                基地址和上游协议；客户端会优先走原生协议，没有原生端点时再由 Responses 转换。
                            </p>
                        </details>
                        <label>
                            {editor.editing ? "新 API Key（选填）" : "API Key"}
                            <input
                                className="text-input"
                                type="password"
                                autoComplete="off"
                                spellCheck={false}
                                value={apiKey}
                                required={!editor.editing}
                                onChange={(event) =>
                                    setApiKey(event.currentTarget.value)
                                }
                            />
                        </label>
                        {!editor.editing &&
                            providers.some(
                                (provider) =>
                                    provider.id === editor.draft.id.trim(),
                            ) && (
                                <p className="gateway-error">
                                    此 ID 已有供应商，请编辑已有供应商。
                                </p>
                            )}
                        <div className="gateway-actions">
                            <button
                                className="button secondary"
                                disabled={
                                    busy ||
                                    (!editor.editing &&
                                        providers.some(
                                            (provider) =>
                                                provider.id ===
                                                editor.draft.id.trim(),
                                        ))
                                }
                            >
                                保存供应商
                            </button>
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() => {
                                    setEditor(undefined);
                                    setApiKey("");
                                }}
                            >
                                取消
                            </button>
                        </div>
                    </form>
                )}
            </div>
        </details>
    );
}
