# 架构说明

圆桌派 v2 是一次彻底的重写：后端从 Python 迁移为 **Rust（axum + tokio）**，前端重写为无构建步骤的原生 ES Modules SPA，并把品牌、协议与数据目录统一为独立的 `agent-round-table` 体系。

## 1. 总览

```
浏览器 SPA (web/)
   │  fetch / SSE (X-Agent-Round-Table-CSRF)
   ▼
axum 路由 (src/http/mod.rs)
   ├── 公共路由  /api/health, POST /api/session
   ├── 桥接路由  /api/local/*  (X-Agent-Round-Table-Bridge: 1)
   ├── 人类路由  /api/**       (Host 白名单 + CSRF)
   └── 静态资源  (src/http/static_files.rs)
   ▼
App 组合根 (src/app.rs)
   ├── 设置 / 模型目录 / 环境就绪检测
   ├── SessionManager + 轮次执行循环 + 排队
   ├── 驱动层 drivers/：claude | codex | api
   ├── 服务层 services/：projects / notifications / missions /
   │   scheduled / agents / skills / playbooks / git / env
   └── EventBus → SSE 事件流 (/api/events)
   ▼
数据目录 ~/.agent-round-table/ (JSON 文件持久化，原子写入)
```

## 2. 模块划分

| 文件 | 职责 |
| --- | --- |
| `src/brand.rs` | 品牌与协议常量（名称、默认端口、请求头、环境变量名、主控会话标题） |
| `src/paths.rs` | 数据目录布局与 `safe_join` 路径约束 |
| `src/store.rs` | 目录权限（0700）、原子写文件、JSON 读写、MIME 推断 |
| `src/config.rs` | `Settings` 结构、白名单补丁校验、模型平台配置补丁与脱敏视图 |
| `src/providers/mod.rs` | 13 个模型平台预设（国产平台、Gemini、Grok、自定义，含地址、环境变量、模型清单）与 Key 掩码 |
| `src/auth.rs` | CSRF 令牌签发/校验、Host 白名单、`desktop-state.json` 写入 |
| `src/events.rs` | tokio broadcast 事件总线（容量 1024） |
| `src/error.rs` | 统一错误类型与 JSON 错误响应 |
| `src/drivers/` | 三种执行引擎驱动，统一 `DriverEvent` 事件模型 |
| `src/services/` | 领域服务：会话、项目、通知、Mission、定时任务、专员包、技能、蓝图、Git、环境检测 |
| `src/http/` | 路由定义、鉴权中间件、安全响应头、静态资源安全服务 |
| `src/app.rs` | 应用状态、设置更新、会话创建/发消息/轮次执行/中断/调度循环 |
| `src/cli.rs` | 命令行子命令解析与运维命令 |

## 3. 执行引擎

所有驱动接收统一的 `TurnRequest`（会话、工作目录、历史消息、模型、权限模式、原生会话 ID 等），并产出 `DriverEvent`：

- `Delta` / `Reasoning`：流式文本与思考过程
- `ToolUse` / `ToolResult`：工具调用开始与结果
- `NativeSession`：引擎原生会话 ID（用于续聊）
- `AssistantMessage`：本轮最终文本
- `Error`：执行错误

### Claude Code 驱动

- 启动 `claude -p --output-format stream-json --verbose ...`
- 按行解析 `system` / `assistant` / `user`（`tool_result`）/ `result` 事件
- 通过 `--resume <native_session_id>` 续聊；中断时发送 SIGTERM 并取消令牌

### Codex 驱动

- 启动 `codex exec --json ...`，支持 `resume`、`--cd`、`--sandbox`、`--model`
- 解析 `thread.started`、`item.*` 与 `error` 事件

### OpenAI 兼容驱动（模型平台）

- 直接向 `<base_url>/chat/completions` 发起流式请求（`stream: true`）
- 解析 SSE `choices[0].delta`：`content`、`reasoning_content`、`tool_calls`
- 最多 12 轮工具循环；内置四种工具：
  - `bash`：在会话 `cwd` 中执行命令（带超时限制）
  - `read_file` / `write_file` / `list_dir`：路径经 `safe_join` 约束在会话工作目录内

## 4. 会话与排队

- 会话 ID 为 `s` + 16 位十六进制；元数据与历史分别存储在 `sessions/` 下
- 每个会话同时只允许一个活跃轮次（`try_begin_turn`）；忙碌时新消息进入内存队列，轮次结束后自动消费下一条
- 执行过程通过 `EventBus` 实时广播：`turn.delta`、`turn.reasoning`、`turn.tool`、`message.appended`、`turn.done`、`queue.updated` 等
- 失败时推送通知（若设置 Webhook 则同步发送）
- 主控会话标题为「🧭 圆桌派」，首次启动自动创建并写入欢迎语；可通过 `/api/chief/restore` 恢复

## 5. 前端

- 无打包器：`web/index.html` 直接加载 `web/assets/js/app.js`（ES Modules）
- `store.js` 维护全局状态并处理 SSE 事件；`scheduleRender` 用 `requestAnimationFrame` 合并重渲染
- 事件流使用 `fetch` + `ReadableStream` 读取 SSE，以便携带 CSRF 头（`EventSource` 无法自定义请求头）
- Markdown 渲染使用本地 vendor 库（marked + DOMPurify + highlight.js），代码高亮在渲染后执行
- 输入框焦点与草稿保存在状态中，重渲染不丢失
- 三种主题：`dark` / `light` / `midnight`，保存在 localStorage 与设置中
- 视图：顶栏、侧栏（项目 + 会话）、对话、任务台、收件箱、蓝图，以及设置弹窗（模型平台 / 引擎与默认 / 专员包 / 技能桥接 / 定时任务 / 系统）

## 6. 安全模型

1. **网络面**：默认仅监听 `127.0.0.1`；Host 头白名单校验，防 DNS 重绑定
2. **写保护**：`POST /api/session` 签发 CSRF 令牌，所有人类接口的写方法需携带 `X-Agent-Round-Table-CSRF`
3. **桥接隔离**：`/api/local/*` 需要 `X-Agent-Round-Table-Bridge: 1`，仅提供会话列表/创建/查看/投递 4 个接口；创建会话受 `bridge_permission_modes` 限制
4. **文件边界**：静态资源与 Git 读取均做规范化路径校验，阻止 `..` 与软链逃逸
5. **密钥保护**：API Key 只落盘本机 `settings.json`（文件权限 0600），接口返回一律掩码；环境变量可作为替代来源
6. **响应头**：CSP、`X-Content-Type-Options: nosniff`、`X-Frame-Options: DENY`、`Referrer-Policy`

## 7. 与旧版本的差异（如实说明裁剪范围）

本次重构以「核心工作台 + 多模型平台」为主线，**没有**迁移旧版中以下较边缘的能力：

- 多端联邦（federation）与对等节点
- 流水线桥接（pipeline bridge）与研发任务看板（rd_tasks / rd_telemetry / rd_digest）
- 语音、媒体归档、审批中心（approval hub）、信用点（credit hub）、提示词推荐
- 桌面菜单栏应用（macOS 状态栏）与自动更新
- 旧版 Python 测试体系（已替换为 Rust 集成测试 + 前端语法检查 + 脱敏门禁）

保留了：会话与流式输出、多引擎驱动、项目目录与只读 Git 查看、通知中心、Mission 任务台、定时任务、专员包、技能桥接、内置蓝图、本机桥接 CLI、主题切换。

## 8. 脱敏约定

仓库内禁止出现旧品牌、内部协作平台与公司相关标识（详见 `scripts/check-sensitive.sh` 中的词表）。所有文档、注释、界面文案与提交信息使用中文；协议头、环境变量、数据目录统一使用 `Agent-Round-Table` / `agent-round-table` 前缀。
