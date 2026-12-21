//! 本机通道鉴权：
//! - 人类浏览器通道：POST /api/session 签发 CSRF 令牌；后续请求必须携带 `X-Agent-Round-Table-CSRF`，
//!   且 Host 必须属于本机回环或显式白名单；
//! - 本机桥接通道（供 CLI 使用）：必须携带 `X-Agent-Round-Table-Bridge: 1`，仅开放 4 条非审批协作接口。

use std::collections::HashSet;
use std::sync::RwLock;

use rand::RngCore;
use serde_json::json;

use crate::brand;

#[derive(Default)]
pub struct AuthState {
    tokens: RwLock<HashSet<String>>,
    pub allow_hosts: Vec<String>,
}

impl AuthState {
    pub fn new(allow_hosts: Vec<String>) -> Self {
        Self { tokens: RwLock::new(HashSet::new()), allow_hosts }
    }

    pub fn issue(&self) -> (String, String) {
        let mut rng = rand::thread_rng();
        let mut bytes = [0u8; 24];
        rng.fill_bytes(&mut bytes);
        let token = hex::encode(bytes);
        let csrf = hex::encode(bytes);
        if let Ok(mut set) = self.tokens.write() {
            // 控制内存占用：最多保留 64 个活跃页面令牌
            if set.len() > 64 {
                if let Some(first) = set.iter().next().cloned() {
                    set.remove(&first);
                }
            }
            set.insert(csrf.clone());
        }
        (token, csrf)
    }

    pub fn verify_csrf(&self, token: &str) -> bool {
        if token.is_empty() {
            return false;
        }
        self.tokens.read().map(|set| set.contains(token)).unwrap_or(false)
    }

    pub fn revoke_all(&self) {
        if let Ok(mut set) = self.tokens.write() {
            set.clear();
        }
    }

    /// Host 白名单校验：仅本机回环或 `--allow-host` 指定的主机名。
    pub fn host_allowed(&self, host_header: Option<&str>) -> bool {
        let Some(raw) = host_header else { return false };
        if raw.is_empty() || raw.contains('@') || raw.contains('/') || raw.chars().any(|c| c.is_whitespace()) {
            return false;
        }
        let host_only = split_host(raw);
        if matches!(host_only.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1") {
            return true;
        }
        self.allow_hosts.iter().any(|h| h.eq_ignore_ascii_case(raw) || h.eq_ignore_ascii_case(&host_only))
    }

    pub fn public_payload(&self, csrf: &str) -> serde_json::Value {
        json!({
            "csrf": csrf,
            "app": brand::APP_ID,
            "version": brand::VERSION,
        })
    }
}

pub fn split_host(host_header: &str) -> String {
    let h = host_header.trim();
    if let Some(stripped) = h.strip_prefix('[') {
        // IPv6 [::1]:port
        if let Some(end) = stripped.find(']') {
            return format!("[{}]", &stripped[..end]);
        }
        return h.to_string();
    }
    match h.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host.to_string(),
        _ => h.to_string(),
    }
}

/// 本机桌面状态文件，供 CLI 发现端口与实例指纹。
pub fn write_desktop_state(path: &std::path::Path, port: u16, instance_id: &str) -> std::io::Result<()> {
    crate::store::write_json(
        path,
        &json!({
            "pid": std::process::id(),
            "port": port,
            "base_url": format!("http://127.0.0.1:{port}"),
            "instance_id": instance_id,
            "app": brand::APP_ID,
        }),
        true,
    )
}
