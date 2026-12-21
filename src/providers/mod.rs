//! 模型平台预设与配置（国产平台、Gemini、Grok 及自定义 OpenAI 兼容端点）。

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
}

impl ModelInfo {
    pub fn new(id: &str, name: &str) -> Self {
        Self { id: id.to_string(), name: name.to_string() }
    }
}

#[derive(Clone, Debug)]
pub struct ProviderPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub name_en: &'static str,
    pub base_url: &'static str,
    pub env_key: &'static str,
    pub docs_url: &'static str,
    pub description: &'static str,
    pub models: &'static [(&'static str, &'static str)],
}

pub const PRESETS: &[ProviderPreset] = &[
    ProviderPreset {
        id: "deepseek",
        name: "深度求索 DeepSeek",
        name_en: "DeepSeek",
        base_url: "https://api.deepseek.com/v1",
        env_key: "DEEPSEEK_API_KEY",
        docs_url: "https://platform.deepseek.com",
        description: "DeepSeek-V3 通用对话与 R1 深度推理模型，性价比高。",
        models: &[
            ("deepseek-chat", "DeepSeek-V3 通用对话"),
            ("deepseek-reasoner", "DeepSeek-R1 深度思考"),
        ],
    },
    ProviderPreset {
        id: "qwen",
        name: "通义千问（阿里云百炼）",
        name_en: "Qwen",
        base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
        env_key: "DASHSCOPE_API_KEY",
        docs_url: "https://bailian.console.aliyun.com",
        description: "阿里云通义千问 Qwen 系列，兼容 OpenAI 协议。",
        models: &[
            ("qwen-max", "通义千问 Max"),
            ("qwen-plus", "通义千问 Plus"),
            ("qwen-turbo", "通义千问 Turbo"),
            ("qwen3-coder-plus", "通义千问3 Coder Plus"),
            ("qwq-plus", "QwQ 深度推理"),
        ],
    },
    ProviderPreset {
        id: "kimi",
        name: "月之暗面 Kimi",
        name_en: "Moonshot Kimi",
        base_url: "https://api.moonshot.cn/v1",
        env_key: "MOONSHOT_API_KEY",
        docs_url: "https://platform.moonshot.cn",
        description: "Kimi 长上下文与 K2 代码/智能体模型。",
        models: &[
            ("kimi-k2-turbo-preview", "Kimi K2 Turbo"),
            ("kimi-k2-0905-preview", "Kimi K2 0905"),
            ("moonshot-v1-128k", "Moonshot 128K"),
        ],
    },
    ProviderPreset {
        id: "zhipu",
        name: "智谱 GLM",
        name_en: "Zhipu GLM",
        base_url: "https://open.bigmodel.cn/api/paas/v4",
        env_key: "ZHIPUAI_API_KEY",
        docs_url: "https://open.bigmodel.cn",
        description: "智谱清言 GLM 系列通用与推理模型。",
        models: &[
            ("glm-4.6", "GLM-4.6"),
            ("glm-4.5", "GLM-4.5"),
            ("glm-4.5-air", "GLM-4.5 Air 轻量版"),
            ("glm-4-plus", "GLM-4 Plus"),
        ],
    },
    ProviderPreset {
        id: "doubao",
        name: "豆包（火山方舟）",
        name_en: "Doubao / Ark",
        base_url: "https://ark.cn-beijing.volces.com/api/v3",
        env_key: "ARK_API_KEY",
        docs_url: "https://console.volcengine.com/ark",
        description: "字节跳动豆包 Seed 系列，火山方舟平台提供。",
        models: &[
            ("doubao-seed-1-6-250615", "豆包 Seed 1.6"),
            ("doubao-seed-1-6-thinking-250715", "豆包 Seed 1.6 思考版"),
            ("doubao-1-5-pro-32k-250115", "豆包 1.5 Pro 32K"),
        ],
    },
    ProviderPreset {
        id: "minimax",
        name: "MiniMax",
        name_en: "MiniMax",
        base_url: "https://api.minimaxi.com/v1",
        env_key: "MINIMAX_API_KEY",
        docs_url: "https://platform.minimaxi.com",
        description: "MiniMax 大语言模型与推理模型。",
        models: &[
            ("MiniMax-M2", "MiniMax M2"),
            ("MiniMax-Text-01", "MiniMax Text 01"),
            ("abab6.5s-chat", "abab6.5s"),
        ],
    },
    ProviderPreset {
        id: "baidu",
        name: "百度文心千帆",
        name_en: "Baidu Qianfan",
        base_url: "https://qianfan.baidubce.com/v2",
        env_key: "QIANFAN_API_KEY",
        docs_url: "https://qianfan.cloud.baidu.com",
        description: "百度智能云千帆平台，文心 ERNIE 系列模型。",
        models: &[
            ("ernie-4.5-turbo-128k", "文心 4.5 Turbo 128K"),
            ("ernie-4.5-8k-preview", "文心 4.5 8K"),
            ("ernie-x1-turbo-32k", "文心 X1 Turbo"),
        ],
    },
    ProviderPreset {
        id: "hunyuan",
        name: "腾讯混元",
        name_en: "Tencent Hunyuan",
        base_url: "https://api.hunyuan.cloud.tencent.com/v1",
        env_key: "HUNYUAN_API_KEY",
        docs_url: "https://cloud.tencent.com/product/hunyuan",
        description: "腾讯混元大模型 OpenAI 兼容接口。",
        models: &[
            ("hunyuan-turbos-latest", "混元 TurboS"),
            ("hunyuan-t1-latest", "混元 T1 深度思考"),
            ("hunyuan-large", "混元 Large"),
        ],
    },
    ProviderPreset {
        id: "spark",
        name: "讯飞星火",
        name_en: "iFlytek Spark",
        base_url: "https://spark-api-open.xf-yun.com/v1",
        env_key: "SPARK_API_KEY",
        docs_url: "https://xinghuo.xfyun.cn",
        description: "科大讯飞星火认知大模型 HTTP 接口。",
        models: &[
            ("4.0Ultra", "星火 4.0 Ultra"),
            ("generalv3.5", "星火 3.5"),
            ("max-32k", "星火 Max 32K"),
        ],
    },
    ProviderPreset {
        id: "siliconflow",
        name: "硅基流动 SiliconFlow",
        name_en: "SiliconFlow",
        base_url: "https://api.siliconflow.cn/v1",
        env_key: "SILICONFLOW_API_KEY",
        docs_url: "https://cloud.siliconflow.cn",
        description: "聚合托管多种国产开源模型（DeepSeek / Qwen / Kimi 等）的一站式平台。",
        models: &[
            ("deepseek-ai/DeepSeek-V3", "DeepSeek-V3"),
            ("deepseek-ai/DeepSeek-R1", "DeepSeek-R1"),
            ("Qwen/Qwen3-235B-A22B", "Qwen3 235B"),
            ("moonshotai/Kimi-K2-Instruct", "Kimi K2 Instruct"),
        ],
    },
    ProviderPreset {
        id: "gemini",
        name: "Google Gemini",
        name_en: "Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        env_key: "GEMINI_API_KEY",
        docs_url: "https://aistudio.google.com/apikey",
        description: "Google Gemini 系列多模态与长上下文模型，通过官方 OpenAI 兼容端点接入。",
        models: &[
            ("gemini-2.5-pro", "Gemini 2.5 Pro"),
            ("gemini-2.5-flash", "Gemini 2.5 Flash"),
            ("gemini-2.0-flash", "Gemini 2.0 Flash"),
        ],
    },
    ProviderPreset {
        id: "grok",
        name: "xAI Grok",
        name_en: "Grok",
        base_url: "https://api.x.ai/v1",
        env_key: "XAI_API_KEY",
        docs_url: "https://console.x.ai",
        description: "xAI Grok 系列推理与通用模型，提供 OpenAI 兼容 API。",
        models: &[
            ("grok-4", "Grok 4"),
            ("grok-4-fast", "Grok 4 Fast"),
            ("grok-3", "Grok 3"),
            ("grok-3-mini", "Grok 3 Mini"),
        ],
    },
    ProviderPreset {
        id: "custom",
        name: "自定义 OpenAI 兼容端点",
        name_en: "Custom OpenAI-compatible",
        base_url: "",
        env_key: "CUSTOM_LLM_API_KEY",
        docs_url: "",
        description: "任意兼容 OpenAI /chat/completions 协议的第三方或私有化模型服务（如 Ollama、vLLM、LM Studio）。",
        models: &[],
    },
];

pub fn preset(id: &str) -> Option<&'static ProviderPreset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// 持久化在 settings.json 里的单个平台配置。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub api_key_env: String,
    #[serde(default)]
    pub base_url: String,
    /// 用户追加/覆盖的模型清单；空则使用预设。
    #[serde(default)]
    pub models: Vec<ModelInfo>,
    #[serde(default)]
    pub default_model: String,
}

fn default_true() -> bool { true }

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            api_key: String::new(),
            api_key_env: String::new(),
            base_url: String::new(),
            models: Vec::new(),
            default_model: String::new(),
        }
    }
}

impl ProviderConfig {
    pub fn effective_base_url(&self, preset: &ProviderPreset) -> String {
        let raw = if self.base_url.trim().is_empty() { preset.base_url } else { self.base_url.trim() };
        raw.trim_end_matches('/').to_string()
    }

    /// 优先使用配置中的显式密钥，否则读取环境变量。
    pub fn effective_api_key(&self, preset: &ProviderPreset) -> Option<String> {
        if !self.api_key.trim().is_empty() {
            return Some(self.api_key.trim().to_string());
        }
        let env_name = if self.api_key_env.trim().is_empty() { preset.env_key } else { self.api_key_env.trim() };
        if env_name.is_empty() {
            return None;
        }
        std::env::var(env_name).ok().filter(|v| !v.trim().is_empty()).map(|v| v.trim().to_string())
    }

    pub fn effective_models(&self, preset: &ProviderPreset) -> Vec<ModelInfo> {
        let mut out: Vec<ModelInfo> = preset
            .models
            .iter()
            .map(|(id, name)| ModelInfo::new(id, name))
            .collect();
        for m in &self.models {
            if let Some(existing) = out.iter_mut().find(|x| x.id == m.id) {
                existing.name = m.name.clone();
            } else {
                out.push(m.clone());
            }
        }
        out
    }
}

pub fn mask_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        if chars.is_empty() { String::new() } else { "****".to_string() }
    } else {
        let head: String = chars[..4].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}****{tail}")
    }
}
