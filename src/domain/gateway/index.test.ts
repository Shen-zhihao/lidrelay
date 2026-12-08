import { strict as assert } from "node:assert";
import { test } from "node:test";
import {
    parseGatewayActivity,
    parseGatewayPreview,
    parseGatewayToken,
    parseGatewayView,
} from "./index.ts";

const status = {
    state: "running",
    port: 48445,
    error: null,
    requestCount: 1,
    lastRequest: {
        id: 1,
        time: 1700000000000,
        alias: "work/test",
        providerId: "test",
        providerName: "测试",
        upstreamModel: "test-model",
        upstreamRequestId: null,
        status: 200,
        durationMs: 123,
        termination: "cancelled",
        billing: "apiKey",
        inputTokens: null,
        outputTokens: null,
        cacheReadTokens: 5,
        cacheWriteTokens: 2,
        reasoningTokens: 1,
    },
};
const usage = {
    requests: 1,
    completed: 0,
    failed: 1,
    inputTokens: null,
    outputTokens: null,
    cacheReadTokens: 5,
    cacheWriteTokens: 2,
    reasoningTokens: 1,
    totalDurationMs: 123,
    billing: [],
    providers: [
        {
            providerId: "test",
            providerName: "测试",
            requests: 1,
            completed: 0,
            failed: 1,
            inputTokens: null,
            outputTokens: null,
            totalDurationMs: 123,
        },
    ],
    models: [
        {
            alias: "work/test",
            providerId: "test",
            upstreamModel: "test-model",
            requests: 1,
            completed: 0,
            failed: 1,
            inputTokens: null,
            outputTokens: null,
            totalDurationMs: 123,
        },
    ],
    recent: [status.lastRequest],
};
const chatgpt = {
    revision: 0,
    account: null,
    models: [],
    login: "idle",
    loginError: null,
};
const snapshot = {
    status,
    config: { schemaVersion: 1, listenPort: 48445, providers: [], routes: [] },
    configError: null,
    credentials: [],
    credentialError: null,
    tokenSaved: true,
    chatgpt,
    usage,
};

test("a cancelled request remains cancelled and unknown tokens stay null", () => {
    const state = parseGatewayView(snapshot);
    assert.equal(state.status.lastRequest?.termination, "cancelled");
    assert.equal(state.usage.outputTokens, null);
    assert.equal(state.usage.cacheReadTokens, 5);
    assert.equal(state.status.lastRequest?.reasoningTokens, 1);
    assert.equal(state.usage.providers[0].totalDurationMs, 123);
    assert.equal(state.usage.models[0].alias, "work/test");
    assert.equal(state.chatgpt.account, null);
});

test("a port error and a failed login stay visible in the activity payload", () => {
    const activity = parseGatewayActivity({
        status: { ...status, state: "error", error: "端口已被占用" },
        usage,
        chatgptRevision: 1,
        login: "failed",
        loginError: "无法刷新授权",
    });
    assert.equal(activity.status.error, "端口已被占用");
    assert.equal(activity.loginError, "无法刷新授权");
});

test("invalid nested IPC status and numeric values are rejected", () => {
    assert.throws(
        () =>
            parseGatewayView({
                ...snapshot,
                status: { ...status, state: "ready" },
            }),
        TypeError,
    );
    assert.throws(
        () => parseGatewayView({ ...snapshot, status: { ...status, port: 0 } }),
        TypeError,
    );
    assert.throws(
        () =>
            parseGatewayView({
                ...snapshot,
                usage: { ...usage, inputTokens: -1 },
            }),
        TypeError,
    );
});

test("client preview and explicit token commands validate their payloads", () => {
    const preview = parseGatewayPreview({
        id: "preview-42",
        path: "/tmp/relaynest.config.toml",
        fields: ["model"],
        remove: true,
    });
    assert.equal(preview.remove, true);
    assert.throws(
        () =>
            parseGatewayPreview({
                id: 3,
                path: "/tmp/file",
                fields: ["model"],
                remove: false,
            }),
        TypeError,
    );
    assert.throws(() => parseGatewayToken({ secret: "surprise" }), TypeError);
});
