import { gateway } from "@/api/gateway";
import type {
    GatewayRequest,
    GatewayView,
    RequestTermination,
} from "@/domain/gateway";
import type { RunGatewayAction } from "@/pages/gateway/hooks/useGateway";

const terminationLabels = {
    pending: "处理中",
    completed: "模型已完成",
    streamEnded: "流已结束，未收到完成事件",
    cancelled: "已取消",
    upstreamError: "请求失败",
    invalidResponse: "模型响应未完成",
} satisfies Record<RequestTermination, string>;

const timeFormat = new Intl.DateTimeFormat("zh-CN", {
    month: "numeric",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
});
const tokenLabel = (tokens: number | null) =>
    tokens === null ? "未知" : tokens.toLocaleString();
const rateLabel = (completed: number, failed: number) =>
    completed + failed === 0
        ? "—"
        : `${Math.round((completed / (completed + failed)) * 100)}%`;
const durationLabel = (durationMs: number) =>
    durationMs === 0 ? "—" : `${durationMs.toLocaleString()} ms`;
const averageDuration = (total: number, completed: number, failed: number) =>
    completed + failed === 0
        ? "—"
        : durationLabel(Math.round(total / (completed + failed)));

function RequestLine({ request }: { request: GatewayRequest }) {
    return (
        <div className="gateway-item">
            <div className="gateway-item-title">
                <strong className="gateway-wrap">{request.alias}</strong>
                <span>{terminationLabels[request.termination]}</span>
            </div>
            <p className="help-text gateway-wrap">
                {request.providerName}
                {request.accountName && ` · ${request.accountName}`} ·{" "}
                {request.upstreamModel}
            </p>
            <p className="help-text">
                {timeFormat.format(request.time)}
                {request.status > 0 && ` · HTTP ${request.status}`}
                {request.termination !== "pending" &&
                    ` · ${request.durationMs.toLocaleString()} ms`}
            </p>
            {request.termination !== "pending" && (
                <p className="help-text">
                    Token 输入 {tokenLabel(request.inputTokens)}，输出{" "}
                    {tokenLabel(request.outputTokens)}
                </p>
            )}
            {request.termination !== "pending" && (
                <p className="help-text">
                    缓存读 {tokenLabel(request.cacheReadTokens)}，写{" "}
                    {tokenLabel(request.cacheWriteTokens)} · Reasoning{" "}
                    {tokenLabel(request.reasoningTokens)}
                </p>
            )}
            {request.reason && (
                <p className="gateway-error">{request.reason}</p>
            )}
        </div>
    );
}

export function GatewayActivity({
    view,
    busy,
    run,
}: {
    view: GatewayView;
    busy: boolean;
    run: RunGatewayAction;
}) {
    const finished = view.usage.completed + view.usage.failed;
    const successRate =
        finished === 0 ? "—" : `${Math.round((view.usage.completed / finished) * 100)}%`;
    const average = averageDuration(
        view.usage.totalDurationMs,
        view.usage.completed,
        view.usage.failed,
    );

    return (
        <>
            <section
                className="gateway-fields control-group"
                aria-label="最近请求"
            >
                <h2 className="section-heading">最近请求</h2>
                {view.status.lastRequest ? (
                    <RequestLine request={view.status.lastRequest} />
                ) : (
                    <p className="help-text">暂无请求。</p>
                )}
            </section>
            <details className="gateway-disclosure control-group">
                <summary>
                    请求记录与用量{" "}
                    <span className="help-text">
                        {view.usage.requests} 次投递
                    </span>
                </summary>
                <div className="gateway-fields">
                    <p className="help-text">
                        统计自续流本次启动，Token 只累计上游已返回的数值。
                    </p>
                    <dl className="gateway-usage-list">
                        <div>
                            <dt>完成率</dt>
                            <dd>{successRate}</dd>
                        </div>
                        <div>
                            <dt>平均耗时</dt>
                            <dd>{average}</dd>
                        </div>
                        <div>
                            <dt>完成</dt>
                            <dd>{view.usage.completed.toLocaleString()}</dd>
                        </div>
                        <div>
                            <dt>失败或取消</dt>
                            <dd>{view.usage.failed.toLocaleString()}</dd>
                        </div>
                        <div>
                            <dt>Token 输入 / 输出</dt>
                            <dd>
                                {tokenLabel(view.usage.inputTokens)} /{" "}
                                {tokenLabel(view.usage.outputTokens)}
                            </dd>
                        </div>
                        <div>
                            <dt>缓存读 / 写</dt>
                            <dd>
                                {tokenLabel(view.usage.cacheReadTokens)} /{" "}
                                {tokenLabel(view.usage.cacheWriteTokens)}
                            </dd>
                        </div>
                        <div>
                            <dt>Reasoning</dt>
                            <dd>{tokenLabel(view.usage.reasoningTokens)}</dd>
                        </div>
                        {view.usage.billing.map((billing) => (
                            <div key={billing.billing}>
                                <dt>
                                    {billing.billing === "apiKey"
                                        ? "API Key"
                                        : "ChatGPT 套餐"}
                                </dt>
                                <dd>
                                    {billing.requests} 次投递
                                    <br />
                                    已知输入 {tokenLabel(billing.inputTokens)}
                                    ，输出 {tokenLabel(billing.outputTokens)}
                                </dd>
                            </div>
                        ))}
                    </dl>
                    {view.usage.providers.length > 0 && (
                        <div className="gateway-fields">
                            <h3 className="gateway-usage-heading">
                                按供应商
                            </h3>
                            {view.usage.providers.map((provider) => (
                                <div
                                    className="gateway-item"
                                    key={provider.providerId}
                                >
                                    <div className="gateway-item-title">
                                        <strong className="gateway-wrap">
                                            {provider.providerName}
                                        </strong>
                                        <span className="help-text">
                                            {rateLabel(
                                                provider.completed,
                                                provider.failed,
                                            )}
                                        </span>
                                    </div>
                                    <p className="help-text">
                                        {provider.requests} 次投递 · 平均{" "}
                                        {averageDuration(
                                            provider.totalDurationMs,
                                            provider.completed,
                                            provider.failed,
                                        )}
                                    </p>
                                    <p className="help-text">
                                        Token 输入{" "}
                                        {tokenLabel(provider.inputTokens)}，输出{" "}
                                        {tokenLabel(provider.outputTokens)}
                                    </p>
                                    <p className="help-text">
                                        缓存读{" "}
                                        {tokenLabel(provider.cacheReadTokens)}，写{" "}
                                        {tokenLabel(provider.cacheWriteTokens)} ·
                                        Reasoning{" "}
                                        {tokenLabel(provider.reasoningTokens)}
                                    </p>
                                </div>
                            ))}
                        </div>
                    )}
                    {view.usage.models.length > 0 && (
                        <div className="gateway-fields">
                            <h3 className="gateway-usage-heading">按模型</h3>
                            {view.usage.models.map((model) => (
                                <div
                                    className="gateway-item"
                                    key={`${model.providerId}/${model.alias}/${model.upstreamModel}`}
                                >
                                    <div className="gateway-item-title">
                                        <code className="gateway-wrap">
                                            {model.alias}
                                        </code>
                                        <span className="help-text">
                                            {rateLabel(
                                                model.completed,
                                                model.failed,
                                            )}
                                        </span>
                                    </div>
                                    <p className="help-text gateway-wrap">
                                        {model.providerId} ·{" "}
                                        {model.upstreamModel} ·{" "}
                                        {model.requests} 次投递 · 平均{" "}
                                        {averageDuration(
                                            model.totalDurationMs,
                                            model.completed,
                                            model.failed,
                                        )}
                                    </p>
                                    <p className="help-text">
                                        Token 输入{" "}
                                        {tokenLabel(model.inputTokens)}，输出{" "}
                                        {tokenLabel(model.outputTokens)}
                                    </p>
                                    <p className="help-text">
                                        缓存读 {tokenLabel(model.cacheReadTokens)}，写{" "}
                                        {tokenLabel(model.cacheWriteTokens)} ·
                                        Reasoning{" "}
                                        {tokenLabel(model.reasoningTokens)}
                                    </p>
                                </div>
                            ))}
                        </div>
                    )}
                    {view.usage.billing.some(
                        ({ billing }) => billing === "chatgptPlan",
                    ) && (
                        <button
                            type="button"
                            className="text-button gateway-start"
                            disabled={busy}
                            onClick={() => void run(gateway.openChatgptUsage)}
                        >
                            管理 ChatGPT 套餐用量
                        </button>
                    )}
                    {view.usage.recent.map((request) => (
                        <RequestLine key={request.id} request={request} />
                    ))}
                </div>
            </details>
        </>
    );
}
