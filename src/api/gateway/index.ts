import { invoke } from "@tauri-apps/api/core";
import {
    parseGatewayActivity,
    parseGatewayNotice,
    parseGatewayPreview,
    parseGatewayToken,
    parseGatewayView,
} from "@/domain/gateway";
import type {
    GatewayAgent,
    GatewayChange,
    ProviderDraft,
} from "@/domain/gateway";

async function invokeView(command: string, args?: Record<string, unknown>) {
    return parseGatewayView(await invoke<unknown>(command, args));
}

export const gateway = {
    getState: () => invokeView("get_gateway_state"),
    getActivity: async () =>
        parseGatewayActivity(await invoke<unknown>("get_gateway_activity")),
    start: () => invokeView("start_gateway"),
    stop: () => invokeView("stop_gateway"),
    saveConfig: (edit: GatewayChange) =>
        invokeView("save_gateway_config", { edit }),
    saveProvider: (draft: ProviderDraft, apiKey: string | null) =>
        invokeView("save_gateway_provider", { draft, apiKey }),
    deleteProvider: (providerId: string) =>
        invokeView("delete_gateway_provider", { providerId }),
    fetchModels: (providerId: string) =>
        invokeView("fetch_gateway_models", { providerId }),
    revealToken: async () =>
        parseGatewayToken(await invoke<unknown>("reveal_gateway_token")),
    rotateToken: () => invokeView("rotate_gateway_token"),
    beginChatgptLogin: (accountId: string | null) =>
        invokeView("begin_chatgpt_login", { accountId }),
    cancelChatgptLogin: () => invokeView("cancel_chatgpt_login"),
    selectChatgptAccount: (accountId: string) =>
        invokeView("select_chatgpt_account", { accountId }),
    refreshChatgptModels: () => invokeView("refresh_chatgpt_models"),
    signOutChatgpt: async (accountId: string) =>
        parseGatewayNotice(
            await invoke<unknown>("sign_out_chatgpt", { accountId }),
        ),
    openChatgptUsage: () => invoke<void>("open_chatgpt_usage"),
    previewAgent: async (
        agent: GatewayAgent,
        model: string | null,
        remove: boolean,
    ) =>
        parseGatewayPreview(
            await invoke<unknown>("preview_gateway_agent", {
                agent,
                model,
                remove,
            }),
        ),
    applyAgent: (id: string) => invoke<void>("apply_gateway_agent", { id }),
};
