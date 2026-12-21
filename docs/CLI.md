# 命令行使用说明

`agent-round-table` 是单二进制程序，同时承担服务端与运维 CLI 角色。

## 启动服务

```bash
agent-round-table serve [选项]
```

| 选项 | 说明 | 默认值 |
| --- | --- | --- |
| `--port <端口>` | 监听端口（传 0 由系统分配） | `8779` |
| `--host <地址>` | 监听地址 | `127.0.0.1` |
| `--data-dir <目录>` | 数据目录 | `~/.agent-round-table` |
| `--web-dir <目录>` | 前端静态资源目录 | 当前目录或可执行文件旁的 `web/` |
| `--no-chief` | 不自动创建默认主控会话 | 关闭 |
| `--allow-host <主机>` | 追加允许的 Host（逗号分隔） | 仅本机 |
| `--instance-id <ID>` | 覆盖实例 ID | 随机 8 字节十六进制 |

服务启动后会写入 `~/.agent-round-table/desktop-state.json`（包含实际端口与访问地址），CLI 的会话类命令据此发现服务。

## 诊断

```bash
agent-round-table doctor          # 文本形式展示引擎与已配置平台
agent-round-table doctor --json   # JSON 输出，便于脚本消费
agent-round-table providers       # 列出所有模型平台及模型清单
```

## 专员包管理

```bash
agent-round-table pack list                       # 列出专员包
agent-round-table pack preview rd                 # 预览某包内容
agent-round-table pack install rd                 # 装配（写入 ~/.agent-round-table/agents 并软链到 ~/.claude/agents）
agent-round-table pack uninstall rd               # 卸载（保留其他包共享的角色）
```

可选包 ID：`rd`（研发）、`pm`（产品）、`qa`（测试）、`ops`（运营）、`general`（通用）。

## 会话命令（需服务已启动）

这些命令通过本机桥接通道访问运行中的服务，默认使用桌面状态文件中的地址；可用 `--base http://127.0.0.1:8779` 显式指定。

```bash
agent-round-table sessions                        # 列出会话
agent-round-table peek self --limit 15            # 查看会话最近消息（self 读取 AGENT_ROUND_TABLE_SESSION）
agent-round-table new "帮我梳理项目结构"           # 新建会话并发送首条消息
agent-round-table new --project ~/code/demo --engine api --provider deepseek --model deepseek-chat "实现登录页"
agent-round-table send <会话ID|标题> "继续" --from ci
agent-round-table watch <会话ID|标题> --timeout 180 # 等待会话当前轮次结束
```

目标参数可以是会话 ID（`s...`）、完整标题或标题片段。

## 退出码

| 退出码 | 含义 |
| --- | --- |
| 0 | 成功 |
| 1 | 运行错误（连接失败、HTTP 错误等） |
| 2 | 参数错误或未知命令 |
| 6 | watch 等待超时 |
