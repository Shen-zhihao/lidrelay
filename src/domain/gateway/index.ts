export type GatewayRunState =
    "stopped" | "starting" | "running" | "stopping" | "error";
export type ProviderKind = "apiKey" | "chatgptPlan";
export type GatewayProtocol = "responses" | "chatCompletions" | "messages";
export type GatewayAuth = "auto" | "bearer" | "xApiKey" | "both";
export type RequestTermination =
    | "pending"
    | "completed"
    | "streamEnded"
    | "cancelled"
    | "upstreamError"
    | "invalidResponse";
export type LoginState =
    "idle" | "authorizing" | "done" | "failed" | "cancelled";
export type AccountState =
    "signedOut" | "authorized" | "missingScope" | "expired";
export type GatewayAgent =
    "codexCli" | "codexDesktop" | "claudeCode" | "openCode";

export interface ProviderDraft {
    id: string;
    name: string;
    baseUrl: string;
    protocol: GatewayProtocol;
    auth: GatewayAuth;
    endpoints: GatewayProviderEndpoints;
}

export interface GatewayProviderEndpoints {
    responses: string;
    chatCompletions: string;
    messages: string;
}

export interface GatewayProviderModel {
    id: string;
    name: string;
}

export interface GatewayProvider extends ProviderDraft {
    kind: ProviderKind;
    models: GatewayProviderModel[];
}

export interface ModelRoute {
    alias: string;
    providerId: string;
    upstreamModel: string;
    enabled: boolean;
    members: string[];
}

export type GatewayChange =
    | { kind: "port"; listenPort: number }
    | { kind: "saveRoute"; originalAlias: string | null; route: ModelRoute }
    | { kind: "deleteRoute"; alias: string };

export interface GatewayConfig {
    schemaVersion: number;
    listenPort: number;
    providers: GatewayProvider[];
    routes: ModelRoute[];
}

export interface GatewayRequest {
    id: number;
    time: number;
    alias: string;
    providerId: string;
    providerName: string;
    upstreamModel: string;
    upstreamRequestId: string | null;
    status: number;
    durationMs: number;
    termination: RequestTermination;
    billing: ProviderKind;
    inputTokens: number | null;
    outputTokens: number | null;
    cacheReadTokens: number | null;
    cacheWriteTokens: number | null;
    reasoningTokens: number | null;
    reason: string | null;
    accountName: string | null;
}

export interface GatewayStatus {
    state: GatewayRunState;
    port: number;
    error: string | null;
    requestCount: number;
    lastRequest: GatewayRequest | null;
}

export interface BillingUsage {
    billing: ProviderKind;
    requests: number;
    knownTokenRequests: number;
    inputTokens: number | null;
    outputTokens: number | null;
    cacheReadTokens: number | null;
    cacheWriteTokens: number | null;
    reasoningTokens: number | null;
}

export interface GatewayProviderUsage {
    providerId: string;
    providerName: string;
    requests: number;
    completed: number;
    failed: number;
    inputTokens: number | null;
    outputTokens: number | null;
    cacheReadTokens: number | null;
    cacheWriteTokens: number | null;
    reasoningTokens: number | null;
    totalDurationMs: number;
}

export interface GatewayModelUsage {
    alias: string;
    providerId: string;
    upstreamModel: string;
    requests: number;
    completed: number;
    failed: number;
    inputTokens: number | null;
    outputTokens: number | null;
    cacheReadTokens: number | null;
    cacheWriteTokens: number | null;
    reasoningTokens: number | null;
    totalDurationMs: number;
}

export interface GatewayUsage {
    requests: number;
    completed: number;
    failed: number;
    inputTokens: number | null;
    outputTokens: number | null;
    cacheReadTokens: number | null;
    cacheWriteTokens: number | null;
    reasoningTokens: number | null;
    totalDurationMs: number;
    billing: BillingUsage[];
    providers: GatewayProviderUsage[];
    models: GatewayModelUsage[];
    recent: GatewayRequest[];
}

export interface ChatgptAccount {
    id: string;
    displayName: string;
    plan: string;
    state: AccountState;
    expiresAt: number;
}

export interface ChatgptStatus {
    revision: number;
    account: ChatgptAccount | null;
    accounts: ChatgptAccount[];
    models: { slug: string; name: string }[];
    login: LoginState;
    loginError: string | null;
}

export interface GatewayView {
    status: GatewayStatus;
    config: GatewayConfig;
    configError: string | null;
    credentials: { providerId: string; saved: boolean }[];
    credentialError: string | null;
    tokenSaved: boolean;
    chatgpt: ChatgptStatus;
    usage: GatewayUsage;
}

export interface GatewayActivity {
    chatgptRevision: number;
    status: GatewayStatus;
    usage: GatewayUsage;
    login: LoginState;
    loginError: string | null;
}

export interface GatewayPreview {
    id: string;
    path: string;
    fields: string[];
    remove: boolean;
}

function invalid(): never {
    throw new TypeError("Invalid gateway IPC payload");
}

function object(input: unknown): Record<string, unknown> {
    if (typeof input !== "object" || input === null || Array.isArray(input))
        invalid();
    return Object.fromEntries(Object.entries(input));
}

function text(input: unknown): string {
    return typeof input === "string" ? input : invalid();
}

function boolean(input: unknown): boolean {
    return typeof input === "boolean" ? input : invalid();
}

function count(input: unknown, maximum = Number.MAX_SAFE_INTEGER): number {
    return typeof input === "number" &&
        Number.isSafeInteger(input) &&
        input >= 0 &&
        input <= maximum
        ? input
        : invalid();
}

function port(input: unknown): number {
    return count(input, 65535) || invalid();
}

function optional<Type>(
    input: unknown,
    parse: (value: unknown) => Type,
): Type | null {
    return input === null ? null : parse(input);
}

function list<Type>(input: unknown, parse: (value: unknown) => Type): Type[] {
    return Array.isArray(input) ? input.map(parse) : invalid();
}

function variant<const Choice extends string>(
    input: unknown,
    ...choices: Choice[]
): Choice {
    return choices.find((choice) => input === choice) ?? invalid();
}

function billing(input: unknown): ProviderKind {
    return variant(input, "apiKey", "chatgptPlan");
}

function login(input: unknown): LoginState {
    return variant(input, "idle", "authorizing", "done", "failed", "cancelled");
}

function request(input: unknown): GatewayRequest {
    const entry = object(input);
    return {
        id: count(entry.id),
        time: count(entry.time),
        alias: text(entry.alias),
        providerId: text(entry.providerId),
        providerName: text(entry.providerName),
        upstreamModel: text(entry.upstreamModel),
        upstreamRequestId: optional(entry.upstreamRequestId, text),
        status: count(entry.status, 599),
        durationMs: count(entry.durationMs),
        termination: variant(
            entry.termination,
            "pending",
            "completed",
            "streamEnded",
            "cancelled",
            "upstreamError",
            "invalidResponse",
        ),
        billing: billing(entry.billing),
        inputTokens: optional(entry.inputTokens, count),
        outputTokens: optional(entry.outputTokens, count),
        cacheReadTokens: optional(entry.cacheReadTokens ?? null, count),
        cacheWriteTokens: optional(entry.cacheWriteTokens ?? null, count),
        reasoningTokens: optional(entry.reasoningTokens ?? null, count),
        reason: optional(entry.reason ?? null, text),
        accountName: optional(entry.accountName ?? null, text),
    };
}

function status(input: unknown): GatewayStatus {
    const entry = object(input);
    return {
        state: variant(
            entry.state,
            "stopped",
            "starting",
            "running",
            "stopping",
            "error",
        ),
        port: port(entry.port),
        error: optional(entry.error, text),
        requestCount: count(entry.requestCount),
        lastRequest: optional(entry.lastRequest, request),
    };
}

function config(input: unknown): GatewayConfig {
    const entry = object(input);
    if (entry.schemaVersion !== 1) invalid();
    return {
        schemaVersion: entry.schemaVersion,
        listenPort: port(entry.listenPort),
        providers: list(entry.providers, (input) => {
            const provider = object(input);
            return {
                id: text(provider.id),
                name: text(provider.name),
                baseUrl: text(provider.baseUrl),
                kind: billing(provider.kind),
                protocol: variant(
                    provider.protocol ?? "responses",
                    "responses",
                    "chatCompletions",
                    "messages",
                ),
                models: list(provider.models ?? [], (input) => {
                    const model = object(input);
                    return { id: text(model.id), name: text(model.name) };
                }),
                endpoints: endpoints(provider.endpoints ?? {}),
                auth: variant(
                    provider.auth ?? "auto",
                    "auto",
                    "bearer",
                    "xApiKey",
                    "both",
                ),
            };
        }),
        routes: list(entry.routes, (input) => {
            const route = object(input);
            return {
                alias: text(route.alias),
                providerId: text(route.providerId),
                upstreamModel: text(route.upstreamModel),
                enabled: boolean(route.enabled),
                members: list(route.members, text),
            };
        }),
    };
}

function endpoints(input: unknown): GatewayProviderEndpoints {
    const entry = object(input);
    const value = (field: unknown) =>
        field === undefined || field === null ? "" : text(field);
    return {
        responses: value(entry.responses),
        chatCompletions: value(entry.chatCompletions),
        messages: value(entry.messages),
    };
}

function account(input: unknown): ChatgptAccount {
    const entry = object(input);
    return {
        id: text(entry.id),
        displayName: text(entry.displayName),
        plan: text(entry.plan),
        state: variant(
            entry.state,
            "signedOut",
            "authorized",
            "missingScope",
            "expired",
        ),
        expiresAt: count(entry.expiresAt),
    };
}

function chatgpt(input: unknown): ChatgptStatus {
    const entry = object(input);
    return {
        revision: count(entry.revision),
        account: optional(entry.account, account),
        accounts: list(entry.accounts ?? [], account),
        models: list(entry.models, (input) => {
            const model = object(input);
            return { slug: text(model.slug), name: text(model.name) };
        }),
        login: login(entry.login),
        loginError: optional(entry.loginError, text),
    };
}

function usage(input: unknown): GatewayUsage {
    const entry = object(input);
    return {
        requests: count(entry.requests),
        completed: count(entry.completed),
        failed: count(entry.failed),
        inputTokens: optional(entry.inputTokens, count),
        outputTokens: optional(entry.outputTokens, count),
        cacheReadTokens: optional(entry.cacheReadTokens ?? null, count),
        cacheWriteTokens: optional(entry.cacheWriteTokens ?? null, count),
        reasoningTokens: optional(entry.reasoningTokens ?? null, count),
        totalDurationMs: count(entry.totalDurationMs ?? 0),
        recent: list(entry.recent, request),
        billing: list(entry.billing, (input) => {
            const billingUsage = object(input);
            return {
                billing: billing(billingUsage.billing),
                requests: count(billingUsage.requests),
                knownTokenRequests: count(billingUsage.knownTokenRequests),
                inputTokens: optional(billingUsage.inputTokens, count),
                outputTokens: optional(billingUsage.outputTokens, count),
                cacheReadTokens: optional(
                    billingUsage.cacheReadTokens ?? null,
                    count,
                ),
                cacheWriteTokens: optional(
                    billingUsage.cacheWriteTokens ?? null,
                    count,
                ),
                reasoningTokens: optional(
                    billingUsage.reasoningTokens ?? null,
                    count,
                ),
            };
        }),
        providers: list(entry.providers ?? [], (input) => {
            const providerUsage = object(input);
            return {
                providerId: text(providerUsage.providerId),
                providerName: text(providerUsage.providerName),
                requests: count(providerUsage.requests),
                completed: count(providerUsage.completed),
                failed: count(providerUsage.failed),
                inputTokens: optional(providerUsage.inputTokens, count),
                outputTokens: optional(providerUsage.outputTokens, count),
                cacheReadTokens: optional(
                    providerUsage.cacheReadTokens ?? null,
                    count,
                ),
                cacheWriteTokens: optional(
                    providerUsage.cacheWriteTokens ?? null,
                    count,
                ),
                reasoningTokens: optional(
                    providerUsage.reasoningTokens ?? null,
                    count,
                ),
                totalDurationMs: count(providerUsage.totalDurationMs ?? 0),
            };
        }),
        models: list(entry.models ?? [], (input) => {
            const modelUsage = object(input);
            return {
                alias: text(modelUsage.alias),
                providerId: text(modelUsage.providerId),
                upstreamModel: text(modelUsage.upstreamModel),
                requests: count(modelUsage.requests),
                completed: count(modelUsage.completed),
                failed: count(modelUsage.failed),
                inputTokens: optional(modelUsage.inputTokens, count),
                outputTokens: optional(modelUsage.outputTokens, count),
                cacheReadTokens: optional(modelUsage.cacheReadTokens ?? null, count),
                cacheWriteTokens: optional(
                    modelUsage.cacheWriteTokens ?? null,
                    count,
                ),
                reasoningTokens: optional(
                    modelUsage.reasoningTokens ?? null,
                    count,
                ),
                totalDurationMs: count(modelUsage.totalDurationMs ?? 0),
            };
        }),
    };
}

export function parseGatewayView(input: unknown): GatewayView {
    const entry = object(input);
    return {
        status: status(entry.status),
        config: config(entry.config),
        configError: optional(entry.configError, text),
        credentials: list(entry.credentials, (input) => {
            const credential = object(input);
            return {
                providerId: text(credential.providerId),
                saved: boolean(credential.saved),
            };
        }),
        credentialError: optional(entry.credentialError, text),
        tokenSaved: boolean(entry.tokenSaved),
        chatgpt: chatgpt(entry.chatgpt),
        usage: usage(entry.usage),
    };
}

export function parseGatewayActivity(input: unknown): GatewayActivity {
    const entry = object(input);
    return {
        chatgptRevision: count(entry.chatgptRevision),
        status: status(entry.status),
        usage: usage(entry.usage),
        login: login(entry.login),
        loginError: optional(entry.loginError, text),
    };
}

export function parseGatewayPreview(input: unknown): GatewayPreview {
    const entry = object(input);
    return {
        id: text(entry.id),
        path: text(entry.path),
        fields: list(entry.fields, text),
        remove: boolean(entry.remove),
    };
}

export function parseGatewayToken(input: unknown): string {
    const token = text(input);
    return /^[A-Za-z0-9_-]{43}$/.test(token) ? token : invalid();
}

export function parseGatewayNotice(input: unknown): string {
    return text(object(input).message);
}

export function gatewayErrorMessage(error: unknown): string {
    if (
        typeof error === "object" &&
        error !== null &&
        "message" in error &&
        typeof error.message === "string" &&
        !(error instanceof Error)
    ) {
        return error.message;
    }
    return "无法完成网关操作，请重试。";
}
