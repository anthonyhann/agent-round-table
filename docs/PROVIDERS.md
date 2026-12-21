# 模型平台配置指南

圆桌派的「模型平台（API）」引擎直接调用各平台的 OpenAI 兼容接口，不依赖额外 CLI。你可以在界面「设置 → 模型平台」中完成所有配置，也可以直接编辑 `~/.agent-round-table/settings.json`。

## 一、通用配置项

每个平台包含以下字段：

| 字段 | 说明 |
| --- | --- |
| `enabled` | 是否启用 |
| `api_key` | API Key（保存于本机，接口返回时掩码显示） |
| `api_key_env` | 环境变量名；未保存 Key 时从该环境变量读取 |
| `base_url` | 接口地址（OpenAI 兼容，通常以 `/v1` 结尾） |
| `models` | 自定义模型清单；为空时使用预设 |
| `default_model` | 默认模型 ID |

## 二、平台预设

| ID | 名称 | 默认 Base URL | 环境变量 | 预设模型 |
| --- | --- | --- | --- | --- |
| `deepseek` | DeepSeek 深度求索 | `https://api.deepseek.com/v1` | `DEEPSEEK_API_KEY` | `deepseek-chat`、`deepseek-reasoner` |
| `qwen` | 通义千问（阿里云百炼） | `https://dashscope.aliyuncs.com/compatible-mode/v1` | `DASHSCOPE_API_KEY` | `qwen-max`、`qwen-plus`、`qwen-turbo`、`qwen3-coder-plus`、`qwq-plus` |
| `kimi` | 月之暗面 Kimi | `https://api.moonshot.cn/v1` | `MOONSHOT_API_KEY` | `kimi-k2-turbo-preview`、`kimi-k2-0905-preview`、`moonshot-v1-128k` |
| `zhipu` | 智谱 GLM | `https://open.bigmodel.cn/api/paas/v4` | `ZHIPUAI_API_KEY` | `glm-4.6`、`glm-4.5`、`glm-4.5-air`、`glm-4-plus` |
| `doubao` | 豆包（火山方舟） | `https://ark.cn-beijing.volces.com/api/v3` | `ARK_API_KEY` | `doubao-seed-1-6-250615`、`doubao-seed-1-6-thinking-250715`、`doubao-1-5-pro-32k-250115` |
| `minimax` | MiniMax | `https://api.minimaxi.com/v1` | `MINIMAX_API_KEY` | `MiniMax-M2`、`MiniMax-Text-01`、`abab6.5s-chat` |
| `baidu` | 百度文心千帆 | `https://qianfan.baidubce.com/v2` | `QIANFAN_API_KEY` | `ernie-4.5-turbo-128k`、`ernie-4.5-8k-preview`、`ernie-x1-turbo-32k` |
| `hunyuan` | 腾讯混元 | `https://api.hunyuan.cloud.tencent.com/v1` | `HUNYUAN_API_KEY` | `hunyuan-turbos-latest`、`hunyuan-t1-latest`、`hunyuan-large` |
| `spark` | 讯飞星火 | `https://spark-api-open.xf-yun.com/v1` | `SPARK_API_KEY` | `4.0Ultra`、`generalv3.5`、`max-32k` |
| `siliconflow` | 硅基流动 | `https://api.siliconflow.cn/v1` | `SILICONFLOW_API_KEY` | `deepseek-ai/DeepSeek-V3`、`deepseek-ai/DeepSeek-R1`、`Qwen/Qwen3-235B-A22B`、`moonshotai/Kimi-K2-Instruct` |
| `gemini` | Google Gemini | `https://generativelanguage.googleapis.com/v1beta/openai` | `GEMINI_API_KEY` | `gemini-2.5-pro`、`gemini-2.5-flash`、`gemini-2.0-flash` |
| `grok` | xAI Grok | `https://api.x.ai/v1` | `XAI_API_KEY` | `grok-4`、`grok-4-fast`、`grok-3`、`grok-3-mini` |
| `custom` | 自定义 OpenAI 兼容接口 | 需自行填写 | `CUSTOM_LLM_API_KEY` | 自行填写 |

> 表格为当前代码预设（共 13 个，其中 Gemini 与 Grok 通过各自官方 OpenAI 兼容端点接入）；平台官方地址或模型名变化时，可在界面直接修改 Base URL 与模型清单。

## 三、三种配置方式

### 1. 界面配置（推荐）

1. 打开右上角「设置 → 模型平台」。
2. 找到目标平台，粘贴 API Key（可在「环境变量名」中改为自定义变量名）。
3. 如有需要修改 Base URL、默认模型，或在「自定义模型清单」中每行追加一个 `model-id` 或 `model-id | 显示名`。
4. 点击「保存配置」，再点击「测试连接」验证（测试会请求 `/models` 接口）。

### 2. 环境变量

不保存 Key，只设置环境变量名即可。例如：

```bash
export DEEPSEEK_API_KEY="sk-..."
./target/release/agent-round-table serve
```

### 3. 直接编辑 settings.json

```json
{
  "default_engine": "api",
  "default_provider": "deepseek",
  "providers": {
    "deepseek": {
      "enabled": true,
      "api_key": "sk-...",
      "base_url": "https://api.deepseek.com/v1",
      "models": [],
      "default_model": "deepseek-chat"
    }
  }
}
```

## 四、使用方式

- 新建会话时，引擎选择「模型平台（API）」，再选择平台与模型。
- 也可以在 CLI 中创建：

```bash
agent-round-table new --engine api --provider deepseek --model deepseek-chat "帮我总结这个目录的结构"
```

## 五、工具调用能力

使用模型平台时，模型可以通过 OpenAI 兼容的 `tools` 字段调用四个内置工具：

- `bash`：在工作目录中执行命令
- `read_file`：读取工作目录内文件
- `write_file`：写入工作目录内文件
- `list_dir`：列出工作目录内容

工具调用最多循环 12 轮，所有文件路径都被限制在会话工作目录内。如果模型平台不支持工具调用，对话仍可正常进行，只是无法执行本地操作。

## 六、常见问题

- **测试连接失败**：确认 Base URL 可访问、Key 有效、平台已启用。
- **流式输出为空**：确认平台支持 `stream: true` 与 SSE 格式。
- **无法调用工具**：确认所选模型支持 Function Calling，或换用平台中支持工具调用的模型。
- **Key 修改后不生效**：保存后重新进入会话即可；密钥留空表示保持原值。
