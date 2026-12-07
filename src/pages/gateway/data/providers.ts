// 常用 API 供应商预设，只填充地址和协议，不包含任何凭据。
import type { GatewayProtocol } from "@/domain/gateway";

export interface ProviderPreset {
    id: string;
    name: string;
    baseUrl: string;
    protocol: GatewayProtocol;
    note: string;
}

export const providerPresets: ProviderPreset[] = [
    {
        id: "openai",
        name: "OpenAI",
        baseUrl: "https://api.openai.com/v1",
        protocol: "responses",
        note: "官方 API Key，原生 Responses 上游。",
    },
    {
        id: "anthropic",
        name: "Anthropic",
        baseUrl: "https://api.anthropic.com/v1",
        protocol: "messages",
        note: "官方 API Key，原生 Messages 上游；Claude 消费者订阅不在此复用。",
    },
    {
        id: "openrouter",
        name: "OpenRouter",
        baseUrl: "https://openrouter.ai/api/v1",
        protocol: "chatCompletions",
        note: "OpenAI 兼容聚合入口，模型名以 OpenRouter 目录为准。",
    },
    {
        id: "deepseek",
        name: "DeepSeek",
        baseUrl: "https://api.deepseek.com/v1",
        protocol: "chatCompletions",
        note: "OpenAI 兼容接口。",
    },
    {
        id: "moonshot",
        name: "Moonshot / Kimi",
        baseUrl: "https://api.moonshot.cn/v1",
        protocol: "chatCompletions",
        note: "OpenAI 兼容接口；Coding Plan 的专用地址以官方文档为准。",
    },
    {
        id: "zhipu",
        name: "智谱 GLM",
        baseUrl: "https://open.bigmodel.cn/api/paas/v4",
        protocol: "chatCompletions",
        note: "OpenAI 兼容接口；Coding Plan 的专用地址以官方文档为准。",
    },
    {
        id: "dashscope",
        name: "阿里云百炼 / Qwen",
        baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1",
        protocol: "chatCompletions",
        note: "OpenAI 兼容接口；Qwen Code 的专用地址以官方文档为准。",
    },
    {
        id: "ark",
        name: "火山方舟",
        baseUrl: "https://ark.cn-beijing.volces.com/api/v3",
        protocol: "chatCompletions",
        note: "OpenAI 兼容接口，模型名填写方舟的 Endpoint ID 或模型 ID。",
    },
    {
        id: "siliconflow",
        name: "硅基流动",
        baseUrl: "https://api.siliconflow.cn/v1",
        protocol: "chatCompletions",
        note: "OpenAI 兼容接口。",
    },
    {
        id: "groq",
        name: "Groq",
        baseUrl: "https://api.groq.com/openai/v1",
        protocol: "chatCompletions",
        note: "OpenAI 兼容接口。",
    },
    {
        id: "xai",
        name: "xAI",
        baseUrl: "https://api.x.ai/v1",
        protocol: "chatCompletions",
        note: "OpenAI 兼容接口。",
    },
];
