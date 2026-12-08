import { useState } from "react";
import { gateway } from "@/api/gateway";
import type { GatewayView, ModelRoute } from "@/domain/gateway";

interface GatewayModelsProps {
    view: GatewayView;
    busy: boolean;
    update: (action: () => Promise<GatewayView>) => Promise<boolean>;
}

export function GatewayModels({ view, busy, update }: GatewayModelsProps) {
    const [editor, setEditor] = useState<{
        route: ModelRoute;
        originalAlias: string | null;
    }>();
    const [removing, setRemoving] = useState<string>();
    const providers = view.config.providers;
    const routes = view.config.routes.filter(
        (route) => route.members.length === 0,
    );
    const provider = providers.find(
        (provider) => provider.id === editor?.route.providerId,
    );

    function updateRoute(changes: Partial<ModelRoute>) {
        setEditor(
            (previous) =>
                previous && {
                    ...previous,
                    route: { ...previous.route, ...changes },
                },
        );
    }

    async function saveRoute(route: ModelRoute, originalAlias: string | null) {
        if (
            await update(() =>
                gateway.saveConfig({ kind: "saveRoute", originalAlias, route }),
            )
        )
            setEditor(undefined);
    }

    return (
        <details
            className="gateway-disclosure control-group"
            open={routes.length === 0 || undefined}
        >
            <summary>
                模型别名 <span className="help-text">{routes.length} 个</span>
            </summary>
            <div className="gateway-fields">
                {routes.map((route) => (
                    <div key={route.alias} className="gateway-item">
                        <div className="gateway-item-title">
                            <code className="gateway-wrap">{route.alias}</code>
                            <span className="help-text">
                                {route.enabled ? "已启用" : "已停用"}
                            </span>
                        </div>
                        <p className="help-text gateway-wrap">
                            {
                                providers.find(
                                    ({ id }) => id === route.providerId,
                                )?.name
                            }{" "}
                            · {route.upstreamModel}
                        </p>
                        <div className="gateway-actions">
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() => {
                                    setEditor({
                                        route,
                                        originalAlias: route.alias,
                                    });
                                    setRemoving(undefined);
                                }}
                            >
                                编辑
                            </button>
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() => setRemoving(route.alias)}
                            >
                                移除…
                            </button>
                        </div>
                        {removing === route.alias && (
                            <div className="gateway-fields gateway-confirm">
                                <p>移除模型 {route.alias}？</p>
                                <div className="gateway-actions">
                                    <button
                                        type="button"
                                        className="button secondary"
                                        disabled={busy}
                                        onClick={() =>
                                            void update(() =>
                                                gateway.saveConfig({
                                                    kind: "deleteRoute",
                                                    alias: route.alias,
                                                }),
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
                                        onClick={() => setRemoving(undefined)}
                                    >
                                        取消
                                    </button>
                                </div>
                            </div>
                        )}
                    </div>
                ))}
                {!editor &&
                    (providers.length > 0 ? (
                        <button
                            type="button"
                            className="button secondary gateway-start"
                            disabled={busy}
                            onClick={() =>
                                setEditor({
                                    originalAlias: null,
                                    route: {
                                        alias: "",
                                        providerId: providers[0].id,
                                        upstreamModel: "",
                                        enabled: true,
                                        members: [],
                                    },
                                })
                            }
                        >
                            添加模型
                        </button>
                    ) : (
                        <p className="help-text">
                            添加 API Key 供应商或授权 ChatGPT 套餐。
                        </p>
                    ))}
                {editor && (
                    <form
                        className="gateway-fields gateway-editor"
                        onSubmit={(event) => {
                            event.preventDefault();
                            void saveRoute(editor.route, editor.originalAlias);
                        }}
                    >
                        <label>
                            本机别名
                            <input
                                className="text-input"
                                value={editor.route.alias}
                                required
                                maxLength={120}
                                placeholder="work/model"
                                onChange={(event) =>
                                    updateRoute({
                                        alias: event.currentTarget.value,
                                    })
                                }
                            />
                        </label>
                        <label>
                            供应商
                            <select
                                className="select-input"
                                value={editor.route.providerId}
                                required
                                onChange={(event) =>
                                    updateRoute({
                                        providerId: event.currentTarget.value,
                                        upstreamModel: "",
                                    })
                                }
                            >
                                {providers.map(({ id, name }) => (
                                    <option key={id} value={id}>
                                        {name}
                                    </option>
                                ))}
                            </select>
                        </label>
                        <label>
                            上游模型
                            {provider?.kind === "apiKey" ? (
                                <>
                                    <input
                                        className="text-input"
                                        list={`gateway-provider-models-${editor.route.providerId}`}
                                        value={editor.route.upstreamModel}
                                        required
                                        onChange={(event) =>
                                            updateRoute({
                                                upstreamModel:
                                                    event.currentTarget.value,
                                            })
                                        }
                                    />
                                    {provider.models.length > 0 && (
                                        <datalist
                                            id={`gateway-provider-models-${editor.route.providerId}`}
                                        >
                                            {provider.models.map((model) => (
                                                <option
                                                    key={model.id}
                                                    value={model.id}
                                                >
                                                    {model.name}
                                                </option>
                                            ))}
                                        </datalist>
                                    )}
                                    <span className="help-text">
                                        {provider.models.length > 0
                                            ? "从供应商模型目录选择，或手动填写。"
                                            : "可先在供应商页拉取模型目录。"}
                                    </span>
                                </>
                            ) : (
                                <select
                                    className="select-input"
                                    value={editor.route.upstreamModel}
                                    required
                                    onChange={(event) =>
                                        updateRoute({
                                            upstreamModel:
                                                event.currentTarget.value,
                                        })
                                    }
                                >
                                    <option value="">选择已授权模型</option>
                                    {view.chatgpt.models.map(
                                        ({ slug, name }) => (
                                            <option key={slug} value={slug}>
                                                {name}
                                            </option>
                                        ),
                                    )}
                                </select>
                            )}
                        </label>
                        <label className="gateway-row">
                            <input
                                type="checkbox"
                                checked={editor.route.enabled}
                                onChange={(event) =>
                                    updateRoute({
                                        enabled: event.currentTarget.checked,
                                    })
                                }
                            />
                            启用此模型
                        </label>
                        <div className="gateway-actions">
                            <button
                                className="button secondary"
                                disabled={busy}
                            >
                                保存模型
                            </button>
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() => setEditor(undefined)}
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
