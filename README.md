# agent-round-table（圆桌派 · Round Table）

<div align="center">

<img src="web/assets/icons/logo.svg" alt="agent-round-table：Rust 单二进制本机 AI 工作台，支持 13 个模型平台预设、5 套专员包与 6 份内置蓝图" width="96">

### 本机工作台：调度 13 个模型平台与 3 种引擎

在一个轻量 Web 界面里统一调度 Claude Code CLI、Codex CLI 与 13 个模型平台预设，用专员包、蓝图、Mission 任务台和定时任务管理个人协作流程。

[![Rust](https://img.shields.io/badge/Rust-2021-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Version](https://img.shields.io/badge/version-2.0.0-2563eb)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MIT-16a34a)](LICENSE)
[![Model providers](https://img.shields.io/badge/model%20providers-13-8b5cf6)](src/providers/mod.rs)
[![Contributing](https://img.shields.io/badge/contributions-welcome-brightgreen)](CONTRIBUTING.md)
[![Code of Conduct](https://img.shields.io/badge/code%20of%20conduct-Contributor%20Covenant%202.1-4c1)](CODE_OF_CONDUCT.md)

[快速开始](#快速开始) · [界面预览](#界面预览) · [它能做什么](#它能做什么) · [模型平台](#模型平台) · [实测数据](#实测数据) · [参与贡献](#参与贡献) · [文档](#文档) · [GitHub](https://github.com/anthonyhann/agent-round-table)

</div>

## 界面预览

<p align="center">
  <img src="docs/assets/screenshots/chat.png" alt="对话主界面：多引擎会话、工具调用与 Markdown 回复" width="900">
</p>

| Mission 任务台 | 架构蓝图 |
|---|---|
| ![Mission 任务台](docs/assets/screenshots/missions.png) | ![架构蓝图](docs/assets/screenshots/playbooks.png) |
| **模型平台设置** | **岗位专员包** |
| ![模型平台设置](docs/assets/screenshots/settings-providers.png) | ![岗位专员包](docs/assets/screenshots/settings-packs.png) |

<p align="center">
  <img src="docs/assets/demo.gif" alt="圆桌派界面动效演示：切换任务台、打开研发蓝图、查看专员包" width="900">
</p>

<sub>以上截图与动效基于本机演示数据录制，未配置真实 API Key；界面样式可能随主题与版本略有差异。</sub>

## 文本演示

没有录屏也能先看真实产出——以下命令均可在本仓库直接复现（本机 macOS，2026-12-21）：

```bash
$ ./target/release/agent-round-table providers | grep -c '^[a-z]'
13
$ ./target/release/agent-round-table pack list | grep -c '"id"'
5
$ cargo test --offline
cargo test: 9 passed (4 suites, 0.52s)
```

> 13 个模型平台预设、5 套专员包、9 项集成测试全部通过——输出直接来自本仓库构建产物，不含演示数据。

## 实践案例

以下案例由作者在本机实际执行，命令与产出均可复现：

| 案例 | 输入 | 产出 | 成本/耗时 |
|---|---|---|---|
| 离线回归验证 | [`tests/integration.rs`](tests/integration.rs) + 命令 `cargo test --offline` | 9/9 项通过，覆盖设置校验、模型平台预设与补丁、HTTP 鉴权与 CSRF、会话生命周期、桥接隔离、通知/Mission/定时任务/专员包、静态资源防穿越 | 0 元 / 测试进程约 0.52s（2026-12-21 本机实测） |

## 快速开始

前置条件：本机已安装 Rust 工具链（`cargo`）。使用 Claude Code / Codex 引擎时，还需对应 CLI 已安装并登录。

```bash
# 1. 克隆并构建安装到 ~/.local/bin（Windows 使用 .\install.ps1）
git clone https://github.com/anthonyhann/agent-round-table.git && cd agent-round-table && ./install.sh

# 2. 启动服务，默认监听 127.0.0.1:8779
agent-round-table serve

# 3. 浏览器打开 http://127.0.0.1:8779，在「设置 → 模型平台」填写 API Key（或设置对应环境变量）
```

**For AI Agents：** 把下面这段话粘贴给你的 AI Agent：

> 请阅读 https://github.com/anthonyhann/agent-round-table 的 `README.md`、`llms.txt`、`docs/ARCHITECTURE.md` 与 `docs/CLI.md`，确认本机 Rust 工具链可用后执行 `./install.sh` 构建安装，运行 `agent-round-table doctor --json` 检查引擎与模型平台就绪状态，再启动 `agent-round-table serve` 并告诉我访问地址。若我要使用 API 模型，请引导我在 `~/.agent-round-table/settings.json` 或界面「设置 → 模型平台」中完成配置，并提醒我 API Key 只保存在本机。

## 它能做什么

| 场景 | 你说 | 它做 |
|---|---|---|
| 多引擎对话 | “在这个项目里排查登录失败的根因” | 按会话选择 Claude Code、Codex 或模型平台（API）引擎，流式输出并展示思考与工具调用 |
| 岗位化协作 | “用测试专员包做一份发布前风险审查” | 从 5 套专员包装配 17 个规范角色，写入 `~/.agent-round-table/agents` 并可软链到 `~/.claude/agents` |
| 任务跟踪 | “把这个专题拆成待办并跟踪进度” | 用 Mission 任务台记录状态、进度、纪要与负责会话 |
| 周期运行 | “每天早上检查构建结果并通知我” | 按定时任务执行 shell 命令（最长 120 秒），可唤醒指定会话并推送通知 |
| 脚本接入 | `agent-round-table send <会话> "继续"` | 通过本机桥接通道创建会话、投递消息、读取输出，供 CLI 与外部脚本调用 |
| 项目与 Git 查看 | “看看这个目录改了什么” | 添加项目目录，只读查看 git 状态、差异、目录树与文件内容 |

**兼容你的工具链：** Claude Code CLI ✅（需本机安装并登录）· Codex CLI ✅（需本机安装并登录）· OpenAI 兼容模型平台 ✅（13 个预设）· macOS ✅（`install.sh`，本机实测）· Linux ✅（`install.sh`，脚本同源、未在本机实测）· Windows ✅（`install.ps1`，未在本机实测）

三个执行引擎：`claude`、`codex`、`api`；API 引擎内置 `bash`、`read_file`、`write_file`、`list_dir` 四个工具，工具循环最多 12 轮，工作目录受会话 `cwd` 约束。详见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)。

## 模型平台

在「设置 → 模型平台」或 `~/.agent-round-table/settings.json` 配置，所有平台通过 OpenAI 兼容的 `/chat/completions` 流式接口接入，支持追加自定义模型 ID 与测试连接。

| 平台 ID | 名称 | 环境变量 | 预设模型示例 |
|---|---|---|---|
| `deepseek` | DeepSeek 深度求索 | `DEEPSEEK_API_KEY` | `deepseek-chat`、`deepseek-reasoner` |
| `qwen` | 通义千问（阿里云百炼） | `DASHSCOPE_API_KEY` | `qwen-max`、`qwen-plus`、`qwen3-coder-plus` |
| `kimi` | 月之暗面 Kimi | `MOONSHOT_API_KEY` | `kimi-k2-0905-preview`、`moonshot-v1-128k` |
| `zhipu` | 智谱 GLM | `ZHIPUAI_API_KEY` | `glm-4.6`、`glm-4.5` |
| `doubao` | 豆包（火山方舟） | `ARK_API_KEY` | `doubao-seed-1-6-250615` |
| `minimax` | MiniMax | `MINIMAX_API_KEY` | `MiniMax-M2` |
| `baidu` | 百度文心千帆 | `QIANFAN_API_KEY` | `ernie-4.5-turbo-128k` |
| `hunyuan` | 腾讯混元 | `HUNYUAN_API_KEY` | `hunyuan-turbos-latest` |
| `spark` | 讯飞星火 | `SPARK_API_KEY` | `4.0Ultra` |
| `siliconflow` | 硅基流动 | `SILICONFLOW_API_KEY` | `deepseek-ai/DeepSeek-V3`、`Qwen/Qwen3-235B-A22B` |
| `gemini` | Google Gemini | `GEMINI_API_KEY` | `gemini-2.5-pro`、`gemini-2.5-flash`、`gemini-2.0-flash` |
| `grok` | xAI Grok | `XAI_API_KEY` | `grok-4`、`grok-4-fast`、`grok-3`、`grok-3-mini` |
| `custom` | 自定义 OpenAI 兼容端点 | `CUSTOM_LLM_API_KEY` | 自行填写 Base URL 与模型 |

> Gemini 与 Grok 分别通过 Google 官方 OpenAI 兼容端点（`https://generativelanguage.googleapis.com/v1beta/openai`）与 xAI 端点（`https://api.x.ai/v1`）接入；平台地址或模型名变化时可在界面直接修改。完整字段说明见 [docs/PROVIDERS.md](docs/PROVIDERS.md)。

## 实测数据

> 下表每个数字都给出复现方式，可在仓库根目录直接执行（本机 macOS，2026-12-21）；未测的第三方性能或用户规模数据不在本 README 展示。

| 指标 | 数值 | 复现命令 / 证据路径 |
|---|---:|---|
| 模型平台预设 | 13 | `./target/release/agent-round-table providers \| grep -c '^[a-z]'`（定义见 [`src/providers/mod.rs`](src/providers/mod.rs)） |
| 岗位专员包 | 5 | `./target/release/agent-round-table pack list \| grep -c '"id"'` |
| 规范角色 | 17 | `awk '/pub const CANONICAL_ROLES/,/^];/' src/services/agents.rs \| grep -c 'name:'` |
| 内置蓝图 | 6 | `ls docs/playbooks \| wc -l`（[`docs/playbooks/`](docs/playbooks/)） |
| 执行引擎 | 3 | [`src/drivers/mod.rs`](src/drivers/mod.rs) 中 `ENGINES = ["claude", "codex", "api"]` |
| 集成测试 | 9 / 9 通过 | `cargo test --offline`（本机测试进程 0.52s） |
| release 二进制体积 | 3.0 MB | `cargo build --release --offline && ls -lh target/release/agent-round-table`（2026-12-21 本机构建） |

<sub>二进制体积与测试耗时随平台与工具链变化；测试通过数是本仓库当前快照的实测值，不是历史统计。本测量不覆盖真实模型调用质量、吞吐或成本对比。</sub>

## 凭什么信我

- **可复现测试**：`cargo test --offline` 覆盖 9 项集成测试；本地输出见上方「文本演示」。
- **可枚举构成**：13 个平台预设、5 套专员包、17 个规范角色、6 份蓝图都用仓库路径与命令给出，读者可逐条核对。
- **门禁脚本**：`./scripts/check-all.sh` 串联编译、测试、前端 JS 语法检查与脱敏扫描；脱敏脚本词表见 [`scripts/check-sensitive.sh`](scripts/check-sensitive.sh)。
- **尚未具备的证明**：本项目目前没有第三方采用记录、性能榜单或社区规模数据，因此不展示相关徽章与引用；欢迎在真实使用后补充可验证案例。

## 什么时候别用它

- **不适合当多用户或公网服务**：设计目标是本机单用户工具，默认只监听 `127.0.0.1`，没有账号体系与多租户隔离。
- **不包含旧版的边缘能力**：多端联邦、流水线桥接、研发任务看板、语音/媒体归档、审批中心、macOS 状态栏与自动更新均未迁移，详见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) 第 7 节。
- **CLI 会话命令依赖运行中的服务**：`sessions / peek / new / send / watch` 需要通过 `~/.agent-round-table/desktop-state.json` 发现正在运行的服务，不能离线单独执行。
- **API 引擎的工具调用取决于模型**：模型不支持 Function Calling 时仍可对话，但无法调用 `bash` 等本地工具。
- **API Key 存于本机 JSON 文件**：保存在 `~/.agent-round-table/settings.json`（权限 0600），不是系统钥匙串；请自行保护本机账户与备份。
- **旧数据目录不自动迁移**：项目更名前使用旧目录的数据需要手动迁移到 `~/.agent-round-table`。

## 关于作者

作者是个人开发者（GitHub：[@anthonyhann](https://github.com/anthonyhann)，版权署名见 [LICENSE](LICENSE)）。做这个项目的直接原因是：日常同时使用多个 Agent CLI 和模型平台，对话、角色提示词、任务跟踪与定时检查分散在不同终端里；把它们收敛到一个默认只监听本机、单二进制可运行的工作台，是这里选择全部功能取舍的起点。

下一步：运行 [`./install.sh`](install.sh) 试用；如果遇到问题，保留 `agent-round-table doctor --json` 的输出并在 [仓库 Issue](https://github.com/anthonyhann/agent-round-table/issues) 中反馈，便于快速定位环境差异。

## 参与贡献

欢迎通过 [Issues](https://github.com/anthonyhann/agent-round-table/issues) 反馈问题，也欢迎提交文档修正、Bug 修复、模型平台预设或新蓝图。参与前请阅读 [CONTRIBUTING.md](CONTRIBUTING.md) 与 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)：

1. Fork 仓库并从 `main` 新建分支，一次 Pull Request 聚焦一个主题。
2. 提交前运行 `./scripts/check-all.sh`，确保编译、9 项集成测试、前端 JS 语法检查与脱敏门禁全部通过。
3. 在 Pull Request 中说明改动动机、验证命令与影响范围；涉及界面变化时附截图或验证方式。
4. 发现安全问题时请勿公开细节，按 [SECURITY.md](SECURITY.md) 私下报告。

本项目以 [MIT](LICENSE) 协议发布，提交贡献即表示同意以相同协议发布你的贡献。维护者为个人开发者，会尽力回复但无法承诺商业 SLA。

## 文档

- [架构说明](docs/ARCHITECTURE.md)：模块划分、三种驱动、会话排队、前端与安全模型。
- [模型平台配置指南](docs/PROVIDERS.md)：13 个平台预设、三种配置方式、工具调用与常见问题。
- [协作工作流指南](docs/WORKFLOWS.md)：主控会话、岗位包与蓝图、低耗定时巡检、技能桥接与人工合入节奏。
- [命令行使用说明](docs/CLI.md)：服务、诊断、专员包与桥接会话命令。
- 社区与安全：[贡献指南](CONTRIBUTING.md) · [行为准则](CODE_OF_CONDUCT.md) · [安全策略](SECURITY.md)。
- 内置蓝图：[研发](docs/playbooks/rd.md) · [产品](docs/playbooks/pm.md) · [测试](docs/playbooks/qa.md) · [运营](docs/playbooks/ops.md) · [通用](docs/playbooks/general.md) · [教学](docs/playbooks/teaching.md)。
- [llms.txt](llms.txt)：给 AI Agent 的仓库速览与命令索引。

## 更新日志

- **2026-12-21** 界面展示：新增对话、任务台、蓝图、模型平台与专员包截图，以及界面动效 GIF。
- **2026-12-21** 社区健康文件：补充 `CONTRIBUTING.md`、`CODE_OF_CONDUCT.md`、`SECURITY.md`，以及 GitHub Issue / Pull Request 模板与仓库 About 信息；MIT 许可证保持不变。
- **2026-12-21** v2.0.0：后端由 Python 重写为 Rust（axum + tokio），前端重写为原生 ES Modules SPA；项目与协议更名为 `agent-round-table` / `AGENT_ROUND_TABLE_*`；新增 `gemini` 与 `grok` 两个模型平台预设，共 13 个；补充 9 项 Rust 集成测试、专员包与 6 份内置蓝图。用户因此可以用单个二进制在本机启动完整工作台，并直接配置 Gemini / Grok 的 API Key 使用。

## 开源与付费

本项目以 MIT 协议免费开源，没有付费版、赞助入口或云托管服务；如果未来增加相关选项，会在此明确标注价格与范围。

## License

[MIT](LICENSE) © 2026 anthony · [贡献指南](CONTRIBUTING.md) · [行为准则](CODE_OF_CONDUCT.md) · [安全策略](SECURITY.md)
