//! 全局设置：读写 settings.json，并对 API 返回脱敏视图。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::drivers::{is_valid_engine, is_valid_permission_mode};
use crate::paths::Paths;
use crate::providers::{mask_key, preset, ProviderConfig, PRESETS};
use crate::store::{read_json, write_json};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_engine")]
    pub default_engine: String,
    #[serde(default = "default_provider")]
    pub default_provider: String,
    #[serde(default)]
    pub default_model: String,
    #[serde(default = "default_max_live")]
    pub max_live: usize,
    #[serde(default = "default_bridge_modes")]
    pub bridge_permission_modes: Vec<String>,
    #[serde(default)]
    pub claude_bin: String,
    #[serde(default)]
    pub codex_bin: String,
    #[serde(default)]
    pub providers: BTreeMap<String, ProviderConfig>,
    #[serde(default = "default_skill_dirs")]
    pub extra_skill_dirs: Vec<String>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_awake")]
    pub keep_awake: String,
    #[serde(default)]
    pub notify_webhook: String,
    #[serde(default = "default_permission")]
    pub default_permission_mode: String,
}

fn default_engine() -> String { "claude".into() }
fn default_provider() -> String { "deepseek".into() }
fn default_max_live() -> usize { 8 }
fn default_bridge_modes() -> Vec<String> { vec!["default".into()] }
fn default_skill_dirs() -> Vec<String> {
    vec!["~/.agents/skills".into(), "~/.claude/skills".into(), "~/.codex/skills".into()]
}
fn default_theme() -> String { "dark".into() }
fn default_awake() -> String { "auto".into() }
fn default_permission() -> String { "default".into() }

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_engine: default_engine(),
            default_provider: default_provider(),
            default_model: String::new(),
            max_live: default_max_live(),
            bridge_permission_modes: default_bridge_modes(),
            claude_bin: String::new(),
            codex_bin: String::new(),
            providers: BTreeMap::new(),
            extra_skill_dirs: default_skill_dirs(),
            theme: default_theme(),
            keep_awake: default_awake(),
            notify_webhook: String::new(),
            default_permission_mode: default_permission(),
        }
    }
}

impl Settings {
    pub fn load(paths: &Paths) -> Self {
        let mut s: Settings = read_json(&paths.settings_file()).unwrap_or_default();
        s.normalize();
        s
    }

    pub fn normalize(&mut self) {
        if self.max_live == 0 || self.max_live > 64 {
            self.max_live = 8;
        }
        if self.default_permission_mode.is_empty() {
            self.default_permission_mode = "default".into();
        }
        if self.bridge_permission_modes.is_empty() {
            self.bridge_permission_modes = default_bridge_modes();
        }
        for p in PRESETS {
            self.providers.entry(p.id.to_string()).or_default();
        }
    }

    pub fn save(&self, paths: &Paths) -> std::io::Result<()> {
        write_json(&paths.settings_file(), self, true)
    }

    pub fn provider(&self, id: &str) -> ProviderConfig {
        self.providers.get(id).cloned().unwrap_or_default()
    }

    /// 面向浏览器的脱敏视图：绝不返回完整 API Key。
    pub fn public_view(&self) -> Value {
        let providers: Vec<Value> = PRESETS
            .iter()
            .map(|p| {
                let cfg = self.provider(p.id);
                let key = cfg.effective_api_key(p);
                json!({
                    "id": p.id,
                    "name": p.name,
                    "name_en": p.name_en,
                    "base_url": if cfg.base_url.trim().is_empty() { p.base_url } else { cfg.base_url.trim() },
                    "default_base_url": p.base_url,
                    "env_key": if cfg.api_key_env.trim().is_empty() { p.env_key } else { cfg.api_key_env.trim() },
                    "docs_url": p.docs_url,
                    "description": p.description,
                    "enabled": cfg.enabled,
                    "configured": key.is_some() && !cfg.effective_base_url(p).is_empty(),
                    "has_key": key.is_some(),
                    "api_key_masked": mask_key(&key.unwrap_or_default()),
                    "models": cfg.effective_models(p),
                    "custom_models": cfg.models,
                    "default_model": cfg.default_model,
                })
            })
            .collect();
        json!({
            "default_engine": self.default_engine,
            "default_provider": self.default_provider,
            "default_model": self.default_model,
            "max_live": self.max_live,
            "bridge_permission_modes": self.bridge_permission_modes,
            "claude_bin": self.claude_bin,
            "codex_bin": self.codex_bin,
            "extra_skill_dirs": self.extra_skill_dirs,
            "theme": self.theme,
            "keep_awake": self.keep_awake,
            "notify_webhook": self.notify_webhook,
            "default_permission_mode": self.default_permission_mode,
            "providers": providers,
        })
    }

    /// 应用设置补丁；只接受白名单字段并做边界校验。
    pub fn apply_patch(&mut self, patch: &Value) -> Result<(), String> {
        let obj = patch.as_object().ok_or("设置补丁必须是 JSON 对象")?;
        for (k, v) in obj {
            match k.as_str() {
                "default_engine" => {
                    let s = v.as_str().ok_or("default_engine 必须是字符串")?;
                    if !is_valid_engine(s) {
                        return Err("default_engine 只能是 claude / codex / api".into());
                    }
                    self.default_engine = s.into();
                }
                "default_provider" => {
                    let s = v.as_str().ok_or("default_provider 必须是字符串")?;
                    if preset(s).is_none() {
                        return Err(format!("未知模型平台：{s}"));
                    }
                    self.default_provider = s.into();
                }
                "default_model" => {
                    let s = v.as_str().ok_or("default_model 必须是字符串")?;
                    if s.len() > 200 || s.contains('\n') {
                        return Err("default_model 非法".into());
                    }
                    self.default_model = s.into();
                }
                "max_live" => {
                    let n = v.as_u64().ok_or("max_live 必须是数字")?;
                    if n == 0 || n > 64 {
                        return Err("max_live 取值范围 1-64".into());
                    }
                    self.max_live = n as usize;
                }
                "claude_bin" => self.claude_bin = validate_bin(v)?,
                "codex_bin" => self.codex_bin = validate_bin(v)?,
                "theme" => {
                    let s = v.as_str().ok_or("theme 必须是字符串")?;
                    if !matches!(s, "dark" | "light" | "midnight") {
                        return Err("theme 只能是 dark / light / midnight".into());
                    }
                    self.theme = s.into();
                }
                "keep_awake" => {
                    let s = v.as_str().ok_or("keep_awake 必须是字符串")?;
                    if !matches!(s, "auto" | "always" | "off") {
                        return Err("keep_awake 只能是 auto / always / off".into());
                    }
                    self.keep_awake = s.into();
                }
                "notify_webhook" => {
                    let s = v.as_str().ok_or("notify_webhook 必须是字符串")?;
                    if s.len() > 500 || !(s.is_empty() || s.starts_with("http://") || s.starts_with("https://")) {
                        return Err("notify_webhook 必须为空或 http(s) 地址".into());
                    }
                    self.notify_webhook = s.into();
                }
                "extra_skill_dirs" => {
                    let arr = v.as_array().ok_or("extra_skill_dirs 必须是数组")?;
                    let mut dirs = Vec::new();
                    for item in arr {
                        let s = item.as_str().ok_or("extra_skill_dirs 元素必须是字符串")?;
                        if s.len() > 500 || s.contains('\0') {
                            return Err("技能目录路径非法".into());
                        }
                        dirs.push(s.to_string());
                    }
                    self.extra_skill_dirs = dirs;
                }
                "bridge_permission_modes" => {
                    let arr = v.as_array().ok_or("bridge_permission_modes 必须是数组")?;
                    let mut modes = Vec::new();
                    for item in arr {
                        let s = item.as_str().ok_or("bridge_permission_modes 元素必须是字符串")?;
                        if !is_valid_permission_mode(s) {
                            return Err(format!("不支持的权限模式：{s}"));
                        }
                        if !modes.iter().any(|m| m == s) {
                            modes.push(s.to_string());
                        }
                    }
                    if modes.is_empty() {
                        return Err("至少需要保留一种桥接权限模式".into());
                    }
                    self.bridge_permission_modes = modes;
                }
                "default_permission_mode" => {
                    let s = v.as_str().ok_or("default_permission_mode 必须是字符串")?;
                    if !is_valid_permission_mode(s) {
                        return Err("不支持的权限模式".into());
                    }
                    self.default_permission_mode = s.into();
                }
                other => return Err(format!("不支持的设置项：{other}")),
            }
        }
        self.normalize();
        Ok(())
    }

    pub fn apply_provider_patch(&mut self, id: &str, patch: &Value) -> Result<(), String> {
        let preset_ref = preset(id).ok_or_else(|| format!("未知模型平台：{id}"))?;
        let obj = patch.as_object().ok_or("平台配置必须是 JSON 对象")?;
        let entry = self.providers.entry(id.to_string()).or_default();
        for (k, v) in obj {
            match k.as_str() {
                "enabled" => entry.enabled = v.as_bool().ok_or("enabled 必须是布尔值")?,
                "api_key" => {
                    let s = v.as_str().ok_or("api_key 必须是字符串")?;
                    if s.contains('\n') || s.len() > 500 {
                        return Err("api_key 非法".into());
                    }
                    // 前端回传掩码值时保持原密钥不变
                    if !s.contains("****") {
                        entry.api_key = s.trim().to_string();
                    }
                }
                "api_key_env" => {
                    let s = v.as_str().ok_or("api_key_env 必须是字符串")?;
                    if !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || s.len() > 80 {
                        return Err("api_key_env 必须是合法环境变量名".into());
                    }
                    entry.api_key_env = s.into();
                }
                "base_url" => {
                    let s = v.as_str().ok_or("base_url 必须是字符串")?;
                    let s = s.trim();
                    if s.len() > 300 || s.contains('\n') || s.contains(' ') {
                        return Err("base_url 非法".into());
                    }
                    if !s.is_empty()
                        && !s.starts_with("http://")
                        && !s.starts_with("https://")
                    {
                        return Err("base_url 必须为空或以 http(s):// 开头".into());
                    }
                    if id != "custom" && s.is_empty() {
                        entry.base_url = String::new();
                    } else {
                        entry.base_url = s.to_string();
                    }
                }
                "default_model" => {
                    let s = v.as_str().ok_or("default_model 必须是字符串")?;
                    if s.len() > 200 || s.contains('\n') {
                        return Err("default_model 非法".into());
                    }
                    entry.default_model = s.into();
                }
                "models" => {
                    let arr = v.as_array().ok_or("models 必须是数组")?;
                    let mut models = Vec::new();
                    for item in arr {
                        let mid = item
                            .get("id")
                            .and_then(|x| x.as_str())
                            .or_else(|| item.as_str())
                            .ok_or("模型必须是字符串或 {id,name} 对象")?;
                        if mid.trim().is_empty() || mid.len() > 200 || mid.contains('\n') {
                            return Err("模型 ID 非法".into());
                        }
                        let name = item
                            .get("name")
                            .and_then(|x| x.as_str())
                            .unwrap_or(mid)
                            .to_string();
                        models.push(crate::providers::ModelInfo::new(mid.trim(), &name));
                    }
                    entry.models = models;
                }
                other => return Err(format!("不支持的平台配置项：{other}")),
            }
        }
        let _ = preset_ref;
        Ok(())
    }
}

fn validate_bin(v: &Value) -> Result<String, String> {
    let s = v.as_str().ok_or("可执行文件路径必须是字符串")?;
    if s.len() > 500 || s.contains('\n') || s.contains('\0') {
        return Err("可执行文件路径非法".into());
    }
    Ok(s.trim().to_string())
}

pub fn settings_path_for_display(paths: &Paths) -> String {
    paths.settings_file().to_string_lossy().to_string()
}
