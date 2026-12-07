import { useState } from "react";
import { ArrowDown, ArrowUp, X } from "lucide-react";
import { gateway } from "@/api/gateway";
import type { GatewayView, ModelRoute } from "@/domain/gateway";

interface GatewayGroupsProps {
    view: GatewayView;
    busy: boolean;
    update: (action: () => Promise<GatewayView>) => Promise<boolean>;
}

export function GatewayGroups({ view, busy, update }: GatewayGroupsProps) {
    const [editor, setEditor] = useState<{
        route: ModelRoute;
        originalAlias: string | null;
    }>();
    const [removing, setRemoving] = useState<string>();
    const groups = view.config.routes.filter(
        (route) => route.members.length > 0,
    );
    const models = view.config.routes.filter(
        (route) => route.enabled && route.members.length === 0,
    );
    const alias = editor?.route.alias.slice("group/".length) ?? "";
    const currentBilling = view.config.providers.find(
        (provider) =>
            provider.id ===
            models.find((model) => model.alias === editor?.route.members[0])
                ?.providerId,
    )?.kind;
    const choices = models.filter(
        (model) =>
            !editor?.route.members.includes(model.alias) &&
            (!currentBilling ||
                view.config.providers.some(
                    (provider) =>
                        provider.id === model.providerId &&
                        provider.kind === currentBilling,
                )),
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

    function moveMember(members: string[], index: number, destination: number) {
        const ordered = Array.from(members);
        [ordered[index], ordered[destination]] = [
            ordered[destination],
            ordered[index],
        ];
        updateRoute({ members: ordered });
    }

    async function saveGroup(route: ModelRoute, originalAlias: string | null) {
        if (
            await update(() =>
                gateway.saveConfig({ kind: "saveRoute", originalAlias, route }),
            )
        )
            setEditor(undefined);
    }

    return (
        <details className="gateway-disclosure control-group">
            <summary>
                路由组 <span className="help-text">{groups.length} 个</span>
            </summary>
            <div className="gateway-fields">
                {groups.map((group) => (
                    <div className="gateway-item" key={group.alias}>
                        <div className="gateway-item-title">
                            <code className="gateway-wrap">{group.alias}</code>
                            <span className="help-text">
                                {group.enabled ? "已启用" : "已停用"}
                            </span>
                        </div>
                        <ol className="gateway-members">
                            {group.members.map((member) => (
                                <li className="gateway-wrap" key={member}>
                                    {member}
                                </li>
                            ))}
                        </ol>
                        <div className="gateway-actions">
                            <button
                                type="button"
                                className="text-button"
                                disabled={busy}
                                onClick={() => {
                                    setEditor({
                                        route: group,
                                        originalAlias: group.alias,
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
                                onClick={() => setRemoving(group.alias)}
                            >
                                移除…
                            </button>
                        </div>
                        {removing === group.alias && (
                            <div className="gateway-fields gateway-confirm">
                                <p>移除路由组 {group.alias}？</p>
                                <div className="gateway-actions">
                                    <button
                                        type="button"
                                        className="button secondary"
                                        disabled={busy}
                                        onClick={() =>
                                            void update(() =>
                                                gateway.saveConfig({
                                                    kind: "deleteRoute",
                                                    alias: group.alias,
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
                    (models.length ? (
                        <button
                            type="button"
                            className="button secondary gateway-start"
                            disabled={busy}
                            onClick={() =>
                                setEditor({
                                    originalAlias: null,
                                    route: {
                                        alias: "group/",
                                        providerId: "",
                                        upstreamModel: "",
                                        enabled: true,
                                        members: [],
                                    },
                                })
                            }
                        >
                            添加路由组
                        </button>
                    ) : (
                        <p className="help-text">先启用可加入路由组的模型。</p>
                    ))}
                {editor && (
                    <form
                        className="gateway-fields gateway-editor"
                        onSubmit={(event) => {
                            event.preventDefault();
                            void saveGroup(editor.route, editor.originalAlias);
                        }}
                    >
                        <label>
                            路由组别名
                            <input
                                className="text-input"
                                value={alias}
                                placeholder="fast（本机别名为 group/fast）"
                                required
                                maxLength={114}
                                onChange={(event) =>
                                    updateRoute({
                                        alias: `group/${event.currentTarget.value}`,
                                    })
                                }
                            />
                        </label>
                        <p className="help-text">
                            按列表顺序调用同一种计费方式的模型。收到限流拒绝或确认尚未连接时，才会尝试下一项。
                        </p>
                        {editor.route.members.length > 0 && (
                            <ol className="gateway-members">
                                {editor.route.members.map(
                                    (member, index, members) => (
                                        <li
                                            className="gateway-wrap"
                                            key={member}
                                        >
                                            <div className="gateway-item-title">
                                                <span>{member}</span>
                                                <div className="gateway-actions">
                                                    <button
                                                        type="button"
                                                        className="button icon-button"
                                                        aria-label={`上移 ${member}`}
                                                        disabled={
                                                            busy || index === 0
                                                        }
                                                        onClick={() =>
                                                            moveMember(
                                                                members,
                                                                index,
                                                                index - 1,
                                                            )
                                                        }
                                                    >
                                                        <ArrowUp size={14} />
                                                    </button>
                                                    <button
                                                        type="button"
                                                        className="button icon-button"
                                                        aria-label={`下移 ${member}`}
                                                        disabled={
                                                            busy ||
                                                            index ===
                                                                members.length -
                                                                    1
                                                        }
                                                        onClick={() =>
                                                            moveMember(
                                                                members,
                                                                index,
                                                                index + 1,
                                                            )
                                                        }
                                                    >
                                                        <ArrowDown size={14} />
                                                    </button>
                                                    <button
                                                        type="button"
                                                        className="button icon-button"
                                                        aria-label={`移除 ${member}`}
                                                        disabled={busy}
                                                        onClick={() =>
                                                            updateRoute({
                                                                members:
                                                                    members.filter(
                                                                        (
                                                                            alias,
                                                                        ) =>
                                                                            alias !==
                                                                            member,
                                                                    ),
                                                            })
                                                        }
                                                    >
                                                        <X size={14} />
                                                    </button>
                                                </div>
                                            </div>
                                        </li>
                                    ),
                                )}
                            </ol>
                        )}
                        <label>
                            添加候选模型
                            <select
                                className="select-input"
                                value=""
                                disabled={busy || choices.length === 0}
                                onChange={(event) => {
                                    const selected = choices.find(
                                        ({ alias }) =>
                                            alias === event.currentTarget.value,
                                    );
                                    if (selected)
                                        updateRoute({
                                            members: [
                                                ...editor.route.members,
                                                selected.alias,
                                            ],
                                        });
                                }}
                            >
                                <option value="">
                                    {choices.length
                                        ? "选择模型"
                                        : "暂无可添加模型"}
                                </option>
                                {choices.map(({ alias }) => (
                                    <option key={alias} value={alias}>
                                        {alias}
                                    </option>
                                ))}
                            </select>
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
                            启用此路由组
                        </label>
                        <div className="gateway-actions">
                            <button
                                className="button secondary"
                                disabled={busy || !editor.route.members.length}
                            >
                                保存路由组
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
