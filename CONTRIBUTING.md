# 参与贡献

感谢你愿意改进 agent-round-table。无论是 Bug 反馈、文档修正、模型平台预设补充，还是新蓝图与功能建议，都欢迎通过 [GitHub Issues](https://github.com/anthonyhann/agent-round-table/issues) 或 Pull Request 参与。

## 行为准则

参与本项目即表示你同意遵守 [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md)。请保持友善、尊重不同经验与观点，对事不对人。

## 开发环境

- Rust 工具链（Rust 2021 edition，建议使用稳定版 `cargo`）。
- Node.js 可选：仅 `scripts/check-all.sh` 中的前端语法检查会调用 `node --input-type=module --check`；未安装时该步骤会跳过。
- 使用 Claude Code / Codex 引擎时，需要对应 CLI 已本机安装并登录；只改后端或前端界面时不需要配置真实 API Key。

## 本地验证

提交前请在仓库根目录运行：

```bash
cargo check --offline
cargo test --offline
./scripts/check-all.sh
```

`./scripts/check-all.sh` 会串联编译检查、9 项集成测试、前端 JS 语法检查和 `scripts/check-sensitive.sh` 脱敏门禁。如果新增了模型平台、接口或前端行为，请同步补充 `tests/integration.rs` 或对应文档。

## 代码与文档约定

- **语言**：文档、注释与提交信息使用中文；代码标识符沿用现有英文风格。
- **后端**：Rust 2021，保持模块边界清晰，错误显式处理，不引入未使用的依赖。
- **前端**：原生 ES Modules，无构建步骤；修改 `web/assets/js/` 后请用 `node --check` 检查语法，并确保界面文案与功能一致。
- **脱敏**：仓库不得包含任何公司、内部平台或旧品牌相关信息及个人信息；新增内容必须通过 `./scripts/check-sensitive.sh`。
- **数据与事实**：README 与文档中的数字、命令和路径必须可复现，不编造成绩、用户量或兼容性。
- **依赖变更**：如确需新增依赖，请在 PR 中说明用途与替代方案；新增模型平台预设优先复用 `src/providers/mod.rs` 中的现有结构。

## 提交与 PR 流程

1. 先搜索 [Issues](https://github.com/anthonyhann/agent-round-table/issues)，确认是否已有相同问题或建议。
2. Fork 仓库并从 `main` 创建分支，例如 `fix/session-timeout` 或 `feat/new-provider`。
3. 保持一次 PR 聚焦一个主题，避免顺手格式化无关文件。
4. 提交信息使用 Conventional Commits 风格，描述使用中文，例如：

   ```text
   fix: 修复会话列表切换时的状态残留
   feat: 新增某模型平台预设
   docs: 补充定时任务配置说明
   ```

5. 推送分支后创建 Pull Request，说明：
   - 改动动机与解决的问题；
   - 关键实现或取舍；
   - 本地验证命令与结果；
   - 是否涉及界面、配置格式或数据目录变化。
6. 涉及安全问题时不要公开提交 Issue 或 PR，请先按 [SECURITY.md](SECURITY.md) 私下报告。

## 报告问题

提交 Bug 时请尽量附上：

- 操作系统、Rust 工具链版本与项目版本（`agent-round-table --version`）；
- 执行的命令或界面操作路径；
- `agent-round-table doctor --json` 的输出（请先删除 API Key 等敏感信息）；
- 相关日志、报错文本或截图；
- 最小复现步骤与预期行为。

提交前请确认输出中不包含 API Key、个人路径或其他敏感信息。

## 许可证

本项目以 [MIT](LICENSE) 协议开源。提交 Pull Request 即表示你同意你的贡献以相同协议发布，并确认你拥有相应内容的提交权利。
