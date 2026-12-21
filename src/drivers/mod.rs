//! 引擎驱动：Claude Code CLI、Codex CLI 与 OpenAI 兼容 HTTP 模型平台。

pub mod api;
pub mod claude;
pub mod codex;

use std::path::Path;

use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use crate::providers::ProviderConfig;

#[derive(Clone, Debug)]
pub struct ChatMsg {
    pub role: String,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct TurnRequest {
    pub sid: String,
    pub cwd: std::path::PathBuf,
    pub prompt: String,
    pub model: String,
    pub provider_id: String,
    pub provider: ProviderConfig,
    pub permission_mode: String,
    pub native_session_id: Option<String>,
    pub history: Vec<ChatMsg>,
    pub claude_bin: String,
    pub codex_bin: String,
    pub cancel: CancellationToken,
}

#[derive(Clone, Debug)]
pub enum DriverEvent {
    Delta(String),
    Reasoning(String),
    AssistantMessage(String),
    ToolUse { name: String, input: String },
    ToolResult { name: String, output: String },
    NativeSession(String),
    Error(String),
}

pub const ENGINES: [&str; 3] = ["claude", "codex", "api"];
pub const PERMISSION_MODES: [&str; 4] = ["default", "acceptEdits", "plan", "bypassPermissions"];

pub fn is_valid_engine(v: &str) -> bool {
    ENGINES.contains(&v)
}

pub fn is_valid_permission_mode(v: &str) -> bool {
    PERMISSION_MODES.contains(&v)
}

pub fn resolve_bin(configured: &str, default_name: &str) -> String {
    let c = configured.trim();
    if !c.is_empty() {
        return c.to_string();
    }
    // PATH 探测
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(default_name);
            if candidate.is_file() {
                return candidate.to_string_lossy().to_string();
            }
        }
    }
    default_name.to_string()
}

pub fn truncate_chars(s: &str, limit: usize) -> String {
    if s.chars().count() <= limit {
        s.to_string()
    } else {
        s.chars().take(limit).collect::<String>() + "…(已截断)"
    }
}

pub fn which_available(name: &str) -> bool {
    if name.contains('/') {
        return Path::new(name).is_file();
    }
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

pub async fn run_turn(
    engine: &str,
    req: TurnRequest,
    tx: UnboundedSender<DriverEvent>,
) -> Result<(), String> {
    match engine {
        "claude" => claude::run(req, tx).await,
        "codex" => codex::run(req, tx).await,
        "api" => api::run(req, tx).await,
        other => Err(format!("未知引擎：{other}")),
    }
}
