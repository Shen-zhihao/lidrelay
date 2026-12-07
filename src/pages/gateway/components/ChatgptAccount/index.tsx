import { useState } from "react";
import { gateway } from "@/api/gateway";
import type { AccountState, GatewayView } from "@/domain/gateway";
import type { RunGatewayAction } from "@/pages/gateway/hooks/useGateway";

interface ChatgptAccountProps {
    view: GatewayView;
    busy: boolean;
    run: RunGatewayAction;
    update: (action: () => Promise<GatewayView>) => Promise<boolean>;
}

const stateLabels = {
    signedOut: "未授权",
    authorized: "已授权",
    missingScope: "缺少套餐权限",
    expired: "已过期",
} satisfies Record<AccountState, string>;

export function ChatgptAccount({
    view,
    busy,
    run,
    update,
}: ChatgptAccountProps) {
    const [notice, setNotice] = useState("");
    const [confirming, setConfirming] = useState<string>();
    const { account, accounts, models, login, loginError } = view.chatgpt;
    const authorizing = login === "authorizing";

    function signIn(accountId: string | null) {
        setNotice("");
        void update(() => gateway.beginChatgptLogin(accountId));
    }

    async function signOut(accountId: string) {
        if (await run(() => gateway.signOutChatgpt(accountId), setNotice)) {
            setConfirming(undefined);
            await update(gateway.getState);
        }
    }

    return (
        <details className="gateway-disclosure control-group">
            <summary>
                ChatGPT 套餐{" "}
                <span className="help-text">
                    {authorizing
                        ? "等待授权"
                        : stateLabels[account?.state ?? "signedOut"]}
                </span>
            </summary>
            <div className="gateway-fields">
                {authorizing && <p role="status">请在系统浏览器中完成授权。</p>}
                {login === "cancelled" && <p role="status">已取消授权。</p>}
                {loginError && (
                    <p className="gateway-error" role="alert">
                        {loginError}
                    </p>
                )}
                {accounts.map((saved) => {
                    const selected = saved.id === account?.id;
                    return (
                        <div className="gateway-item" key={saved.id}>
                            <div className="gateway-item-title">
                                <strong className="gateway-wrap">
                                    {saved.displayName}
                                </strong>
                                <span className="help-text">
                                    {stateLabels[saved.state]}
                                </span>
                            </div>
                            {(saved.plan || selected) && (
                                <p className="help-text">
                                    {[saved.plan, selected ? "当前账号" : ""]
                                        .filter(Boolean)
                                        .join(" · ")}
                                </p>
                            )}
                            <div className="gateway-actions">
                                {saved.state === "authorized" && !selected && (
                                    <button
                                        type="button"
                                        className="button secondary"
                                        disabled={busy || authorizing}
                                        onClick={() =>
                                            void update(() =>
                                                gateway.selectChatgptAccount(
                                                    saved.id,
                                                ),
                                            )
                                        }
                                    >
                                        使用此账号
                                    </button>
                                )}
                                {(saved.state !== "authorized" || selected) && (
                                    <button
                                        type="button"
                                        className="text-button"
                                        disabled={busy || authorizing}
                                        onClick={() => signIn(saved.id)}
                                    >
                                        重新授权
                                    </button>
                                )}
                                {saved.state !== "signedOut" && (
                                    <button
                                        type="button"
                                        className="text-button"
                                        disabled={busy || authorizing}
                                        onClick={() => setConfirming(saved.id)}
                                    >
                                        退出授权…
                                    </button>
                                )}
                            </div>
                            {confirming === saved.id && (
                                <div className="gateway-confirm gateway-fields">
                                    <p>退出此账号，停止使用它的套餐额度？</p>
                                    <div className="gateway-actions">
                                        <button
                                            type="button"
                                            className="button secondary"
                                            disabled={busy}
                                            onClick={() =>
                                                void signOut(saved.id)
                                            }
                                        >
                                            确认退出
                                        </button>
                                        <button
                                            type="button"
                                            className="text-button"
                                            onClick={() =>
                                                setConfirming(undefined)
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
                <div className="gateway-actions">
                    {authorizing ? (
                        <button
                            type="button"
                            className="button secondary"
                            disabled={busy}
                            onClick={() =>
                                void update(gateway.cancelChatgptLogin)
                            }
                        >
                            取消授权
                        </button>
                    ) : (
                        <button
                            type="button"
                            className="button secondary gateway-chatgpt-button"
                            disabled={busy}
                            onClick={() => signIn(null)}
                        >
                            Continue with ChatGPT
                        </button>
                    )}
                    {account?.state === "authorized" && (
                        <button
                            type="button"
                            className="text-button"
                            disabled={busy || authorizing}
                            onClick={() =>
                                void update(gateway.refreshChatgptModels)
                            }
                        >
                            刷新模型
                        </button>
                    )}
                    <button
                        type="button"
                        className="text-button"
                        disabled={busy}
                        onClick={() => void run(gateway.openChatgptUsage)}
                    >
                        管理套餐用量
                    </button>
                </div>
                {account?.state === "authorized" &&
                    (models.length > 0 ? (
                        <p className="help-text">
                            {models.length} 个可用模型，调用消耗 ChatGPT
                            套餐额度。
                        </p>
                    ) : (
                        <p className="help-text">
                            模型目录为空。请刷新模型后重试。
                        </p>
                    ))}
                {notice && <p role="status">{notice}</p>}
            </div>
        </details>
    );
}
