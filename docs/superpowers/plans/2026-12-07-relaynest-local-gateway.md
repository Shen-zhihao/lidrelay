# 续流本地模型网关实施计划

> 执行时按任务逐项验证。使用 writing-plans 的施工清单跟踪，选择 subagent-driven-development 或 executing-plans 执行。本文同时记录设计约束和验收规格。

**目标** 在续流内提供本机模型网关，让 Codex、后续接入的 Claude Code 和 OpenCode 通过统一的本机地址选择模型。首版跑通 API Key 上游和 ChatGPT 官方套餐授权。

**架构** React 和 TypeScript 负责设置界面。Tauri IPC 连接 Rust 网关控制器。Rust 负责监听、路由、流式响应、凭据和 Agent 配置。macOS 的 Swift 合盖辅助程序继续负责电源管理。

**技术栈** Tauri 2、React、TypeScript、Vite、pnpm、Rust。HTTP 服务用 axum 和 Tokio，上游请求用 reqwest 流式处理。依赖选用与现有工具链兼容的版本，作为应用的直接依赖声明。

**参考基线** 续流 `e96db1a`，Magpie `cd85c2761`。Magpie 的 Go 源码用于核对行为和测试场景。直接引入其代码时随代码保留 MIT 版权声明和许可文本。[续流入口](../../../src-tauri/src/app.rs) · [Magpie 源码](https://github.com/yetone/magpie/tree/cd85c27616c83a447211d67f119fb29d21fb4abd)

## 交付范围

| 阶段       | 可交付结果                                                                                                    | 验收                                                        |
| ---------- | ------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| 第一阶段 A | 启停本机网关，配置原生 Responses 的 API Key 上游，按模型别名转发，生成 Codex CLI 独立配置档                   | Codex 通过续流完成流式文本、本地工具调用和同会话追问        |
| 第一阶段 B | ChatGPT 官方授权、账号选择、刷新和退出。已授权套餐与 API Key 上游共用网关和模型列表                           | 符合条件的账号能走官方 Responses API，完成同样的 Codex 任务 |
| 第二阶段   | Codex 桌面端显式接入，Claude Code CLI 与 OpenCode 适配。增加 Messages 和 Chat Completions，逐对验证跨协议转换 | 各客户端能独立接入和撤销，同一条工具调用在选定上游上跑完整  |
| 第三阶段   | 有序路由组、请求记录和基础用量视图                                                                            | 第一候选失败时按规则择路，客户端能辨认实际命中的模型和账号  |

本计划的网络边界是本机模型 API。账号授权、模型调用和模型目录允许按已配置地址出站。局域网共享、远程 Magpie、系统代理或 TUN、订阅插件、智能意图路由、跨设备同步和完整账单各自留作后续范围。

施工顺序为任务 1–3 → 任务 5 的 API Key 页面与验收 → 任务 4 → 任务 5 的 ChatGPT 页面与验收 → 任务 6–7。完成 A 后可以独立测试本机网关。

## 全局约束

- 推理入口固定绑定 IPv4 回环地址 `127.0.0.1`，默认端口建议 `48445`。端口可在停止状态修改，冲突时提示用户更换。启动与停止由完整窗口控制，关闭窗口仍可保活并继续代理，真正退出应用时释放网关。
- 上游 API Key、ChatGPT 凭据和本机令牌保存在系统凭据库。应用数据文件只记非敏感配置和凭据引用。Agent 使用单独的**本机令牌**，上游凭据留在 Rust。配置编辑页可接收用户新输入的密钥，状态、事件和调用记录只返回是否已保存。
- 设置独立写到应用配置目录的 `gateway.json`，沿用 Rust 原子的临时文件替换。网关配置损坏时仅网关页报错，续流仍能打开并保活。配置页继续使用现有简体中文布局。
- 首版使用用户明确选定的上游。网关每次推理请求只发送一次，客户端取消时释放对应上游响应流。自动切换在第三阶段单独验收，套餐与 API Key 计费路径各自控制。
- macOS 作为首个实机验收平台。Rust 网关和 React UI 使用跨平台接口。Windows 的凭据库、CLI 配置位置和打包需要单独实测，再标为支持。Linux 按已有构建能力逐项验证。

## 关键设计

### 设置和凭据

| 数据         | 字段                                                                                    | 持有方                                                         |
| ------------ | --------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| 网关配置     | `schemaVersion`、`listenPort`、`providers`、`routes`                                    | `gateway.json`                                                 |
| 供应商       | `id`、`name`、`kind`（`apiKey` 或 `chatgptPlan`）、`baseUrl`、`credentialRef`           | Rust 配置。套餐的推理地址由官方协议固定                        |
| 模型映射     | `alias`、`providerId`、`upstreamModel`、`enabled`                                       | Rust 配置。`alias` 唯一，采用 `provider/model`，改名由用户发起 |
| 套餐授权     | 按已验证的 `issuer + sub + issued client ID` 区分账号，保存授权范围、到期时间和轮换凭据 | 账号元数据限本机，token 进系统凭据库                           |
| 本机网关访问 | 创建或旋转随机令牌时由用户明确操作                                                      | 系统凭据库，按连接的 Agent 需要显式交付                        |

每次请求在完成鉴权和路由时取得当时的配置快照。保存新配置后，新请求取新快照，在途流沿用原上游。按平台使用系统凭据库，macOS 先接 Keychain。凭据服务拒绝访问时显示可操作的错误，选择其他已可用的供应商仍可工作。[现有原子保存](../../../src-tauri/src/settings.rs) · [Rust 凭据库参考](https://docs.rs/crate/keyring/latest)

### HTTP 契约

| 请求                 | 成功行为                                                                | 错误与边界                                                                                              |
| -------------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `GET /v1/models`     | 返回 OpenAI 兼容列表，`data[].id` 为启用且可路由的别名                  | 本机令牌缺失或无效返回 `401`                                                                            |
| `POST /v1/responses` | 按 `model` 精确命中映射，替换出站模型名。协议一致时透传原生 JSON 或 SSE | 非法请求 `400`，未知或不可用模型 `404`，请求体超过默认 32 MiB `413`，上游无法连接 `502`，上游超时 `504` |

- API 接受 `Authorization: Bearer <本机令牌>`。在读取正文和创建上游请求前做鉴权。检查 HTTP Host 是网关回环地址及端口。客户端带浏览器 Origin 时拒绝该入口。Tauri 前端用 IPC，OAuth 回调另走短时监听。
- API Key 上游填写完整 API 基地址，例如 `https://api.example.com/v1`。保留已配置路径前缀并追加 `responses`。地址用 URL 类型校验，HTTPS 为默认，只允许用户显式配置的 HTTP loopback 上游。出站凭据按已选上游重新设置。转发白名单可包含 `Content-Type`、`Retry-After` 和脱敏的上游请求 ID。连接相关头和可能失效的长度、编码头由 HTTP 库生成。
- 关闭 reqwest 自动重试和重定向。上游 `429` 或明确的 `4xx/5xx` 状态保留。上游非结构化错误转为兼容的 JSON 错误，给界面返回稳定提示。上游正文、凭据、OAuth 回调查询串从日志中排除。
- `reqwest::Response::bytes_stream()` 接 axum 的流式 Body，保留 SSE 数据、分片 UTF-8、工具事件和实际终止事件。下游断连时释放上游流。收到 HTTP 200 或流关闭只代表传输状态。展示「模型已完成」时，以观察到真实的完成事件为准。
- 端口成功绑定才报告运行。停止时关闭监听、取消在途请求并释放端口。网关和保活的状态各自管理，网关的启停通过完整窗口中的独立开关操作。[axum 服务](https://docs.rs/axum/latest/axum/fn.serve.html) · [reqwest 流式响应](https://docs.rs/reqwest/latest/reqwest/struct.Response.html#method.bytes_stream)

### 完整窗口

从续流设置增加「本地网关」入口。页面包括网关开关和地址、供应商和模型列表、Codex 接入、最近一次请求结果。托盘保活窗口使用现有入口。接入和恢复配置前显示目标文件与将改的字段。账号授权交给系统浏览器，回到续流后显示已授权账号和可选模型。

Tauri 新 IPC 从 `src/api/gateway/index.ts` 封装。跨 IPC 的输入和返回值集中在 `src/domain/gateway/index.ts` 校验。Rust 凭据写入与文件变更命令只接受 `main` 窗口调用，并校验数据。[现有 IPC 入口](../../../src-tauri/src/app.rs) · [Tauri 能力配置](https://v2.tauri.app/security/capabilities/)

## 审查重点

| 易出错的场景                                             | 预期结果                                           | 对应任务     |
| -------------------------------------------------------- | -------------------------------------------------- | ------------ |
| 端口已占用、连点启停、退出时仍有 SSE                     | 只有一个监听，启停有确定结果，停止释放连接和端口   | 任务 1、2    |
| 修改模型名或取消请求                                     | 只改出站模型，保持工具和流语义，取消传播到上游     | 任务 2       |
| 已有同名 Codex 配置档、用户在安装后手动编辑              | 显示冲突，保留用户文件和无关字段                   | 任务 3、6    |
| OAuth 回调重放、授权范围不足、同时刷新或退出             | 拒绝无效授权，账号隔离，保存最新轮换令牌           | 任务 4       |
| 前端把传输成功当成模型完成，或在失败时把套餐切到付费 Key | 用已观察的真实事件更新状态，保持用户指定的计费路径 | 任务 2、5、7 |

## 任务 1 网关状态、配置与凭据

**文件** `src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/src/gateway/mod.rs`、`config.rs`、`credentials.rs`，接入 `src-tauri/src/main.rs` 和 `app.rs`。后续同名子文件均放在 `src-tauri/src/gateway/`。

**接口** `GatewayConfig::validate(&self)` 校验端口、供应商 ID、别名和模型引用。 `GatewayController::start(&self, config)` 和 `stop(&self)` 返回 `GatewayStatus`。状态包含 `stopped`、`starting`、`running`、`stopping` 和 `error`。凭据边界提供 `get(ref)`、`put(ref, value)`、`delete(ref)`，测试可用内存实现。

- [ ] 先在 `gateway::config::tests` 写重复别名、非法地址、损坏配置、存储拒绝的测试。端口用测试占用的回环套接字重现冲突。
- [ ] 实现校验、持久化和监听生命周期。启停请求串行处理。退出时取消网关，再走现有应用退出流程。
- [ ] 运行 `cargo test --manifest-path src-tauri/Cargo.toml gateway::`。默认关闭、占用时不误报在线、停止后原端口可再绑定、损坏网关配置时保活可用均通过。

## 任务 2 Responses 代理和测试上游

**文件** `gateway/http.rs`、`gateway/responses.rs`、`gateway/tests.rs`。

**接口** `gateway::http::router(state) -> axum::Router` 暴露上表两个入口。 `GatewayConfig::resolve_model(alias) -> ModelRoute` 给出上游和原始模型。 `GatewayRequestSummary` 记录请求时间、模型别名、实际发送的模型、上游 ID、HTTP 状态、用时和终止类型。

- [ ] 用临时端口启动假上游。先写验证访问控制和模型映射的失败测试。缺令牌、恶意 Host/Origin、未知模型和无效 JSON 的上游命中次数均为 0。
- [ ] 实现原生 Responses 请求映射和流式透传，覆盖 JSON 兼容错误、SSE 工具调用事件和断连处理。
- [ ] 用同步屏障卡住假上游的终止事件，先断言客户端已收到第一段文本。另验工具 `call_id` 往返、UTF-8 跨包、`429`、`5xx`、中途断流、取消后上游停止，以及停止网关时有活跃 SSE 的端口释放。每个请求记录一次上游投递。
- [ ] 执行任务 1 同一条 Cargo 命令，使用本机假上游完成全部检查。

## 任务 3 Codex CLI 独立接入

**文件** `gateway/agents/codex.rs` 和对应测试，`gateway/agents/mod.rs` 只暴露适配器入口。

**接口** `preview_codex_profile(codex_home, base_url, model) -> ConfigChange` 生成预览，`apply_codex_profile(change)` 与 `remove_codex_profile(change)` 对续流拥有的文件应用和撤销。预览保存目标文件原版本，执行时比较当前版本。

- [ ] 先写假 `CODEX_HOME` 测试，覆盖空目录、已有同名文件、预览后外部修改、写入失败、重复应用和恢复。对原 `config.toml` 和 `auth.json` 做校验和比较。
- [ ] 默认 `CODEX_HOME` 为 `~/.codex`，显式环境设置优先。生成 `relaynest.config.toml`。首版令牌通过 `env_key` 从选定终端或测试进程读取。通过 `codex --profile relaynest` 启用该配置档。
- [ ] 用两个本机假上游对照。普通 Codex 命中原测试端点 A，`codex exec --profile relaynest` 命中续流后的 B。记录实际 CLI 版本。语法基线为独立配置档已受支持的 Codex 版本；旧配置导致冲突时提示更新或迁移，保持原文件。
- [ ] 首版写入明确的单模型别名。多模型选择时才生成续流自有 `model_catalog_json`，验证目录 `slug`、配置 `model` 和请求别名一致。

计划中的独立配置档模板如下。端口和模型以预览结果为准。[Codex 配置档说明](https://learn.chatgpt.com/docs/config-file/config-advanced#profiles) · [Codex 配置字段](https://learn.chatgpt.com/docs/config-file/config-reference)

```toml
model = "work/openai"
model_provider = "relaynest"

[model_providers.relaynest]
name = "RelayNest"
base_url = "http://127.0.0.1:48445/v1"
wire_api = "responses"
supports_websockets = false
requires_openai_auth = false
env_key = "RELAYNEST_GATEWAY_TOKEN"

[model_providers.relaynest.capabilities]
remote_compaction = "unsupported"
```

## 任务 4 ChatGPT 套餐授权

**文件** `gateway/providers/chatgpt.rs`、`gateway/providers/chatgpt_oauth.rs` 和同目录测试。对外使用官方 **Sign in with ChatGPT** 接口。

**接口** `begin_chatgpt_login` 启动浏览器授权并返回待授权状态，`chatgpt_account_status` 返回账号显示名、授权状态和可用模型，`sign_out_chatgpt` 返回登出结果。OAuth 流接入凭据存储，推理复用任务 2 的流式网关。

- [ ] 先写假 OAuth 服务测试，覆盖错误 state、nonce 与受众不符、token 签名不符、回调重放、用户取消、scope 不足和账号切换。
- [ ] 使用系统浏览器、回环回调 `http://127.0.0.1:<临时端口>/auth/callback`、PKCE S256、state 和 nonce。初次按官方动态注册流程获得客户端 ID，重登复用已授权 ID。按官方 JWKS 验证签名、issuer、audience、到期时间和 nonce。验证套餐调用所需范围后激活账号。
- [ ] 按账号读取和刷新凭据。用同一账号的并发请求验证 refresh 串行，只保存最新的一组轮换凭据。退出时停止使用该账号凭据并请求官方撤销，撤销状态未知时让用户看到明确结果。账号身份和访问 token 分开处理。
- [ ] 取官方模型目录中可展示的已授权模型，将 `slug` 映射为本地模型。官方推理地址固定 `https://api.openai.com/v1/responses`。套餐请求使用 `store=false`、`stream=true` 和完整 `input`。按官方预览规则适配字段与本地工具，不能安全转换的请求给出明确错误。HTTP 增量历史只有 `previous_response_id` 时给出能力错误，完整历史由客户端负责。
- [ ] 用真实授权账号验收，且已有 API Key 上游的行为重复通过。记录授权成功、模型可见、本地工具调用、同会话追问和取消。额外验证未授权、额度不足和不可用模型有独立提示。[授权](https://developers.openai.com/siwc/token-sharing-open-source/sign-in) · [账号与刷新](https://developers.openai.com/siwc/token-sharing-open-source/profiles-and-sessions) · [推理与目录](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference) · [预览能力边界](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations)

## 任务 5 网关页面和真实客户端验收

**文件** `src/pages/gateway/index.tsx`、`src/pages/gateway/components/`、`src/api/gateway/index.ts`、`src/domain/gateway/index.ts`、`src/App.tsx`、`src-tauri/src/app.rs`。

**接口** 使用 `get_gateway_state`、`start_gateway`、`stop_gateway`、`save_gateway_config`，以及任务 3、4 的接入和授权操作。 `save_gateway_provider` 保存供应商，更新凭据时可单独接收新 API Key，界面只读取凭据是否存在。 `reveal_gateway_token` 仅在主窗口发起显式查看操作时返回本机令牌。账号卡显示「已授权」「缺少套餐权限」「已过期」和退出结果。依当前官方指南提供登录按钮和用量入口。

- [ ] 先写 TS 边界测试和模拟 IPC 的页面验收。覆盖启停、端口占用、账号未授权、配置冲突、刷新失败和取消在途请求。
- [ ] 复用现有导航和状态组件。错误显示业务原因，保留用户未成功保存的表单。显示实际命中的上游和终止类型。
- [ ] 在 macOS 签名测试包中跑真实 Codex。用临时空目录完成一次只读工具调用和一次追问。然后取消一次进行中的响应。检查续流实际命中的上游、连接释放和原配置校验和。关闭完整窗口后仍可调用，退出续流后端口释放。
- [ ] 用现有测试命令确认保活、合盖辅助程序和打包回归。阶段结论记录「实机通过的客户端版本」和功能边界。[官方登录交互](https://developers.openai.com/siwc/ui-ux-guidelines)

## 任务 6 桌面 Agent 和协议转换

**文件** `gateway/agents/codex.rs`、`gateway/agents/claude_code.rs`、`gateway/agents/open_code.rs`、`gateway/protocol/chat.rs`、`gateway/protocol/messages.rs` 和对应夹具。

- [ ] Codex 桌面端先在设置展示配置路径和预览。经用户启用写共享用户配置，只管理续流对应的 Provider 表及相关字段。记录原值与本次写入值，撤销只恢复仍等于本次写入的字段。其它改动提示冲突并保留。重启桌面客户端，用新会话验证模型选择和求值。
- [ ] Claude Code CLI 配置网关根 URL、独立本机令牌和模型，用 `/v1/messages` 实测。OpenCode 先用受支持版本的自定义 Provider 和静态模型列表，跑通 `/v1/chat/completions`。每个适配器记录适用版本、配置优先级和重新加载方式。发现不支持自定义地址的客户端时，界面显示当前接入能力。
- [ ] 逐对实现跨协议转换。先写单轮文本、流式增量、函数调用参数和结果关联、结束原因与错误的样本。验证工具调用 ID 在多轮保持一致。保留原生上游直通，按已通过测试的协议对声明支持。
- [ ] 用临时配置目录分别启动客户端，测试接入、冲突、恢复、重启和重复执行。Claude 的上游使用官方支持的 API Key 或云服务，Claude Code 客户端仍可按其公开接口连接网关。[Claude Code 网关配置](https://code.claude.com/docs/en/llm-gateway-connect) · [Anthropic 凭据说明](https://code.claude.com/docs/en/legal-and-compliance#authentication-and-credential-use) · [OpenCode 自定义模型](https://opencode.ai/docs/models#compatible)

## 任务 7 路由组与基础用量

**文件** `gateway/routing.rs`、`gateway/usage.rs`，以及本地网关页的路由和用量组件。

- [ ] 先拟定有序组 `group/<id>` 的配置和故障分类。组成员引用已配置模型。只在明确属于可切换的失败、且已经向客户端提交的模型输出为零时触发下一候选。客户端取消、输入无效、流已提交或结果未知分别结束请求。
- [ ] 统计每次调用的时间、命中上游、请求状态、耗时和已知 token 数。未知用量显示为未知，估算费用标记口径。订阅用量提供官方查询入口，套餐与计费 API 分开记录。
- [ ] 用两个假上游验证有序命中、首个候选 `429` 后切换、已输出一段后报错不会切换、客户端取消不会发第二次请求、未知 token 不显示为 0。

## 合并前验收

```bash
pnpm lint
pnpm typecheck
pnpm test
pnpm build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets --no-deps -- -D warnings
Scripts/test-macos.sh
```

| 验收项     | 通过条件                                                                                       |
| ---------- | ---------------------------------------------------------------------------------------------- |
| 本机边界   | 网关只监听 `127.0.0.1`，缺少令牌、错误 Host 或浏览器 Origin 均不能触发上游调用                 |
| 可重复接入 | 临时 Codex 配置普通启动走原端点，独立配置档走续流，应用和撤销前后原文件校验和一致              |
| 流式及取消 | 阻塞终止事件之前已收到增量。工具执行结果能回填，多轮追问能完成。取消后上游连接释放             |
| 账号使用   | ChatGPT 官方授权的可用模型可以真实完成推理。配置和日志无上游凭据。退出及额度不足有清楚状态     |
| 现有功能   | 托盘面板、主窗口即时设置、普通保活和原生合盖测试通过。签名包的主程序与辅助程序通过原有签名检查 |

每个开发阶段记录通过的客户端版本和实际测试结论。签名本机包可使用个人团队开发证书；公开安装包沿用续流已有发布要求。安装和清理旧包放在验证新版可启动之后。

## Magpie 对照入口

- HTTP 路由、Responses、Messages 和 Chat Completions 的入口。[gateway.go](https://github.com/yetone/magpie/blob/cd85c27616c83a447211d67f119fb29d21fb4abd/internal/gateway/gateway.go#L1388)
- 官方 ChatGPT 授权与套餐请求适配。[chatgpt_api.go](https://github.com/yetone/magpie/blob/cd85c27616c83a447211d67f119fb29d21fb4abd/internal/provider/chatgpt_api.go#L742)
- Codex 独立配置档及 Agent 拆除行为。[codex_profile.go](https://github.com/yetone/magpie/blob/cd85c27616c83a447211d67f119fb29d21fb4abd/internal/agent/codex_profile.go#L15) · [applied.go](https://github.com/yetone/magpie/blob/cd85c27616c83a447211d67f119fb29d21fb4abd/internal/agent/applied.go#L950)
- 路由组的数据结构和用量字段。[group.go](https://github.com/yetone/magpie/blob/cd85c27616c83a447211d67f119fb29d21fb4abd/internal/provider/group.go#L208) · [usage.go](https://github.com/yetone/magpie/blob/cd85c27616c83a447211d67f119fb29d21fb4abd/internal/usage/usage.go#L30)

## 实施与验收记录

### 第一阶段 A

- macOS arm64 使用真实 `codex-cli 0.174.0` 和两套本机假上游。默认配置命中原端点 A，`--profile relaynest` 命中端点 B。B 完成流式输出、`cat` 读取临时夹具、原会话追问和客户端取消。写入和撤销后 `config.toml` 与 `auth.json` 的字节一致。
- 本机网关测试覆盖回环鉴权、端口冲突、32 MiB 体积限制、UTF-8 跨分片、SSE 完成事件、取消和停止后的端口释放。页面用模拟 IPC 验证启停、端口占用、配置冲突和取消状态。
- macOS 调试测试包沿用已有本地开发签名。主程序与辅助程序通过签名校验，签名团队一致。测试包已在临时用户目录启动，放入损坏的 `gateway.json` 后也可启动。签名窗口关闭后的代理、界面退出和已安装合盖辅助程序仍需实机联调。

### 第一阶段 B

- 通过本机假 OAuth 和推理服务验证 PKCE、回调一次性使用、ID token 签名、受众和 nonce、账号隔离、并发刷新、撤销确认和套餐模型的同网关转发。浏览器授权由使用者发起，符合条件的账号仍需完成官方套餐实机推理验收。

### 第二阶段

- macOS arm64 使用真实 Claude Code `2.1.337` 和 OpenCode `1.19.6`。续流生成的接入脚本分别跑通原生 Messages 和 Chat Completions。脚本只影响通过它启动的进程，OpenCode 使用已验收的 1.x 配置契约。
- 协议转换已验证 Messages → Responses 和 Chat Completions → Responses。覆盖文本、流式函数参数、工具结果跨轮关联和结束原因。上游与客户端使用同一协议时直通。
- Codex 桌面配置为预览。临时目录测试覆盖字段级恢复和外部修改保护。真实桌面客户端重启后的模型选择和本地会话仍需验收。Windows 与 Linux 打包和客户端接入仍需实机验证。

### 第三阶段

- 有序组只接受同一种计费方式。两套假上游验证 429 后切换、已输出后失败保留原流、客户端取消以及未知结果时避免第二次投递。用量统计保留本次运行的累计值和最近 20 次投递，未知 Token 显示为未知。

### 复验命令

在 macOS 上，可将 `RELAYNEST_TEST_CODEX`、`RELAYNEST_TEST_CLAUDE`、`RELAYNEST_TEST_OPENCODE` 指向对应的官方 CLI 可执行文件，再运行下面的临时目录验收。测试使用本机假上游和测试令牌。

```bash
cargo test --locked --manifest-path src-tauri/Cargo.toml gateway::tests::acceptance:: -- --ignored --nocapture
```
