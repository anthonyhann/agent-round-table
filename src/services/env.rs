//! 环境就绪探测（引擎可执行文件、模型平台配置、系统状态）。

use serde_json::{json, Value};

use crate::config::Settings;
use crate::drivers::{resolve_bin, which_available};
use crate::providers::PRESETS;

pub fn readiness(settings: &Settings) -> Value {
    let claude_bin = resolve_bin(&settings.claude_bin, "claude");
    let codex_bin = resolve_bin(&settings.codex_bin, "codex");
    let claude_ok = which_available(&claude_bin);
    let codex_ok = which_available(&codex_bin);
    let providers: Vec<Value> = PRESETS
        .iter()
        .map(|p| {
            let cfg = settings.provider(p.id);
            let key_ok = cfg.effective_api_key(p).is_some();
            let base_ok = !cfg.effective_base_url(p).is_empty();
            json!({
                "id": p.id,
                "name": p.name,
                "enabled": cfg.enabled,
                "ready": cfg.enabled && key_ok && base_ok,
                "has_key": key_ok,
                "has_base_url": base_ok,
            })
        })
        .collect();
    let any_provider_ready = providers.iter().any(|p| p.get("ready").and_then(|v| v.as_bool()).unwrap_or(false));
    json!({
        "engines": [
            {"id": "claude", "name": "Claude Code CLI", "binary": claude_bin, "available": claude_ok,
             "hint": "npm i -g @anthropic-ai/claude-code && claude 登录"},
            {"id": "codex", "name": "Codex CLI", "binary": codex_bin, "available": codex_ok,
             "hint": "npm i -g @openai/codex && codex 登录"},
        ],
        "providers": providers,
        "any_engine_ready": claude_ok || codex_ok || any_provider_ready,
        "any_provider_ready": any_provider_ready,
    })
}

pub fn system_status(start_time: i64) -> Value {
    let mem = sys_memory();
    json!({
        "version": crate::brand::VERSION,
        "app": crate::brand::APP_ID,
        "started_at": start_time,
        "uptime_seconds": crate::services::projects::now_ts() - start_time,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "pid": std::process::id(),
        "memory": mem,
    })
}

fn sys_memory() -> Value {
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
            let mut total = 0u64;
            let mut avail = 0u64;
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    total = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0) * 1024;
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    avail = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0) * 1024;
                }
            }
            if total > 0 {
                return json!({"total_bytes": total, "available_bytes": avail, "used_percent": ((total - avail) * 100 / total)});
            }
        }
    }
    Value::Null
}
