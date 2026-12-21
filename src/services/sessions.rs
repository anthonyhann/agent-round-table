//! 会话管理：会话元数据、历史记录、并发轮次与消息队列。

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, RwLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::brand;
use crate::drivers::{is_valid_engine, is_valid_permission_mode};
use crate::events::EventBus;
use crate::paths::Paths;
use crate::providers::preset;
use crate::services::projects::{now_ts, random_hex};
use crate::store::{ensure_dir, read_json, write_json};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionMeta {
    pub id: String,
    pub title: String,
    pub project_id: String,
    pub cwd: String,
    pub engine: String,
    pub provider: String,
    pub model: String,
    pub permission_mode: String,
    #[serde(default)]
    pub native_session_id: Option<String>,
    #[serde(default)]
    pub bridge_token_sha256: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub is_chief: bool,
    #[serde(default = "idle_status")]
    pub status: String,
}

fn idle_status() -> String { "idle".into() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolActivity {
    pub name: String,
    pub input: String,
    pub output: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolActivity>,
    pub ts: i64,
}

struct ActiveTurn {
    cancel: CancellationToken,
}

pub struct SessionManager {
    pub paths: Paths,
    pub bus: EventBus,
    sessions: RwLock<HashMap<String, SessionMeta>>,
    histories: RwLock<HashMap<String, Vec<ChatMessage>>>,
    active: Mutex<HashMap<String, ActiveTurn>>,
    queues: Mutex<HashMap<String, VecDeque<String>>>,
}

pub struct CreateParams {
    pub title: String,
    pub project_id: String,
    pub cwd: String,
    pub engine: String,
    pub provider: String,
    pub model: String,
    pub permission_mode: String,
    pub is_chief: bool,
}

impl SessionManager {
    pub fn new(paths: Paths, bus: EventBus) -> Self {
        let _ = ensure_dir(&paths.sessions_dir());
        let mgr = Self {
            paths,
            bus,
            sessions: RwLock::new(HashMap::new()),
            histories: RwLock::new(HashMap::new()),
            active: Mutex::new(HashMap::new()),
            queues: Mutex::new(HashMap::new()),
        };
        mgr.load_all();
        mgr
    }

    fn load_all(&self) {
        let Ok(entries) = std::fs::read_dir(self.paths.sessions_dir()) else { return };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let Some(meta) = read_json::<SessionMeta>(&dir.join("meta.json")) else { continue };
            if meta.id.is_empty() || !dir.join("meta.json").exists() {
                continue;
            }
            // 重启后不可能有存活轮次，统一归一为 idle
            let mut meta = meta;
            meta.status = "idle".into();
            let history: Vec<ChatMessage> = read_json(&dir.join("history.json")).unwrap_or_default();
            if let Ok(mut sessions) = self.sessions.write() {
                sessions.insert(meta.id.clone(), meta.clone());
            }
            if let Ok(mut histories) = self.histories.write() {
                histories.insert(meta.id.clone(), history);
            }
        }
    }

    pub fn is_valid_sid(sid: &str) -> bool {
        sid.len() == 17 && sid.starts_with('s') && sid[1..].chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    }

    pub fn list(&self) -> Vec<SessionMeta> {
        let mut items: Vec<SessionMeta> = self.sessions.read().map(|m| m.values().cloned().collect()).unwrap_or_default();
        items.sort_by(|a, b| {
            b.is_chief.cmp(&a.is_chief)
                .then_with(|| b.archived.cmp(&a.archived))
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        items
    }

    pub fn get(&self, sid: &str) -> Option<SessionMeta> {
        self.sessions.read().ok()?.get(sid).cloned()
    }

    pub fn create(&self, p: CreateParams) -> Result<(SessionMeta, String), String> {
        if !is_valid_engine(&p.engine) {
            return Err("引擎只能是 claude / codex / api".into());
        }
        if !is_valid_permission_mode(&p.permission_mode) {
            return Err("不支持的权限模式".into());
        }
        if p.engine == "api" && preset(&p.provider).is_none() {
            return Err(format!("未知模型平台：{}", p.provider));
        }
        let sid = format!("s{}", random_hex(8));
        let token = random_hex(32);
        let token_hash = hex::encode(Sha256::digest(token.as_bytes()));
        let now = now_ts();
        let title = if p.title.trim().is_empty() { "新会话".to_string() } else { p.title.trim().to_string() };
        if title.chars().count() > 100 {
            return Err("会话标题过长".into());
        }
        let meta = SessionMeta {
            id: sid.clone(),
            title,
            project_id: p.project_id,
            cwd: p.cwd,
            engine: p.engine,
            provider: p.provider,
            model: p.model,
            permission_mode: p.permission_mode,
            native_session_id: None,
            bridge_token_sha256: Some(token_hash),
            created_at: now,
            updated_at: now,
            archived: false,
            is_chief: p.is_chief,
            status: "idle".into(),
        };
        let dir = self.paths.session_dir(&sid);
        ensure_dir(&dir).map_err(|e| format!("创建会话目录失败：{e}"))?;
        write_json(&dir.join("meta.json"), &meta, true).map_err(|e| format!("保存会话失败：{e}"))?;
        write_json(&dir.join("history.json"), &Vec::<ChatMessage>::new(), true)
            .map_err(|e| format!("保存会话历史失败：{e}"))?;
        if let Ok(mut sessions) = self.sessions.write() {
            sessions.insert(sid.clone(), meta.clone());
        }
        if let Ok(mut histories) = self.histories.write() {
            histories.insert(sid.clone(), Vec::new());
        }
        self.bus.publish(json!({"type": "session.created", "session": self.summary(&meta)}));
        Ok((meta, token))
    }

    fn persist_meta(&self, meta: &SessionMeta) {
        let _ = write_json(&self.paths.session_meta(&meta.id), meta, true);
    }

    fn persist_history(&self, sid: &str) {
        let history = self.histories.read().ok().and_then(|h| h.get(sid).cloned()).unwrap_or_default();
        let _ = write_json(&self.paths.session_history(sid), &history, true);
    }

    pub fn append_message(
        &self,
        sid: &str,
        role: &str,
        content: &str,
        reasoning: Option<String>,
        tools: Vec<ToolActivity>,
    ) -> Result<ChatMessage, String> {
        if self.get(sid).is_none() {
            return Err("会话不存在".into());
        }
        let msg = ChatMessage {
            id: format!("m{}", random_hex(8)),
            role: role.to_string(),
            content: content.to_string(),
            reasoning,
            tools,
            ts: now_ts(),
        };
        if let Ok(mut histories) = self.histories.write() {
            histories.entry(sid.to_string()).or_default().push(msg.clone());
        }
        self.persist_history(sid);
        if let Ok(mut sessions) = self.sessions.write() {
            if let Some(m) = sessions.get_mut(sid) {
                m.updated_at = now_ts();
            }
        }
        Ok(msg)
    }

    pub fn history(&self, sid: &str) -> Vec<ChatMessage> {
        self.histories.read().ok().and_then(|h| h.get(sid).cloned()).unwrap_or_default()
    }

    pub fn clear_history(&self, sid: &str) {
        if let Ok(mut histories) = self.histories.write() {
            histories.insert(sid.to_string(), Vec::new());
        }
        self.persist_history(sid);
    }

    pub fn clear_native_session(&self, sid: &str) {
        let updated = if let Ok(mut sessions) = self.sessions.write() {
            sessions.get_mut(sid).and_then(|m| {
                m.native_session_id = None;
                m.updated_at = now_ts();
                Some(m.clone())
            })
        } else {
            None
        };
        if let Some(meta) = updated {
            self.persist_meta(&meta);
            self.bus.publish(json!({"type": "session.updated", "session": self.summary(&meta)}));
        }
    }

    pub fn set_native_session(&self, sid: &str, native: &str) {
        if let Ok(mut sessions) = self.sessions.write() {
            if let Some(m) = sessions.get_mut(sid) {
                if m.native_session_id.as_deref() != Some(native) {
                    m.native_session_id = Some(native.to_string());
                    m.updated_at = now_ts();
                    let meta = m.clone();
                    drop(sessions);
                    self.persist_meta(&meta);
                    self.bus.publish(json!({"type": "session.updated", "session": self.summary(&meta)}));
                }
            }
        }
    }

    pub fn patch(&self, sid: &str, body: &Value) -> Result<SessionMeta, String> {
        let mut sessions = self.sessions.write().map_err(|_| "会话存储不可用")?;
        let meta = sessions.get_mut(sid).ok_or("会话不存在")?;
        if let Some(title) = body.get("title").and_then(|v| v.as_str()) {
            let t = title.trim();
            if t.is_empty() || t.chars().count() > 100 {
                return Err("标题不能为空且不超过 100 字".into());
            }
            meta.title = t.to_string();
        }
        if let Some(engine) = body.get("engine").and_then(|v| v.as_str()) {
            if !is_valid_engine(engine) {
                return Err("引擎只能是 claude / codex / api".into());
            }
            if meta.engine != engine {
                meta.engine = engine.to_string();
                meta.native_session_id = None;
            }
        }
        if let Some(provider) = body.get("provider").and_then(|v| v.as_str()) {
            if preset(provider).is_none() {
                return Err(format!("未知模型平台：{provider}"));
            }
            if meta.provider != provider {
                meta.provider = provider.to_string();
            }
        }
        if let Some(model) = body.get("model").and_then(|v| v.as_str()) {
            if model.len() > 200 || model.contains('\n') {
                return Err("模型名称非法".into());
            }
            meta.model = model.trim().to_string();
        }
        if let Some(mode) = body.get("permission_mode").and_then(|v| v.as_str()) {
            if !is_valid_permission_mode(mode) {
                return Err("不支持的权限模式".into());
            }
            meta.permission_mode = mode.to_string();
        }
        if let Some(archived) = body.get("archived").and_then(|v| v.as_bool()) {
            meta.archived = archived;
        }
        meta.updated_at = now_ts();
        let out = meta.clone();
        drop(sessions);
        self.persist_meta(&out);
        self.bus.publish(json!({"type": "session.updated", "session": self.summary(&out)}));
        Ok(out)
    }

    pub fn delete(&self, sid: &str) -> bool {
        let existed = if let Ok(mut sessions) = self.sessions.write() {
            sessions.remove(sid).is_some()
        } else {
            false
        };
        if existed {
            self.cancel_active(sid);
            if let Ok(mut histories) = self.histories.write() {
                histories.remove(sid);
            }
            let _ = std::fs::remove_dir_all(self.paths.session_dir(sid));
            self.bus.publish(json!({"type": "session.deleted", "sid": sid}));
        }
        existed
    }

    pub fn set_status(&self, sid: &str, status: &str) {
        let updated = if let Ok(mut sessions) = self.sessions.write() {
            if let Some(m) = sessions.get_mut(sid) {
                if m.status != status {
                    m.status = status.to_string();
                    Some(m.clone())
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        if let Some(meta) = updated {
            self.persist_meta(&meta);
            self.bus.publish(json!({"type": "session.updated", "session": self.summary(&meta)}));
        }
    }

    pub fn try_begin_turn(&self, sid: &str, cancel: CancellationToken) -> bool {
        let Ok(mut active) = self.active.lock() else { return false };
        if active.contains_key(sid) {
            return false;
        }
        active.insert(sid.to_string(), ActiveTurn { cancel });
        true
    }

    pub fn is_active(&self, sid: &str) -> bool {
        self.active.lock().map(|a| a.contains_key(sid)).unwrap_or(false)
    }

    pub fn end_turn(&self, sid: &str) {
        if let Ok(mut active) = self.active.lock() {
            active.remove(sid);
        }
    }

    pub fn cancel_active(&self, sid: &str) {
        if let Ok(active) = self.active.lock() {
            if let Some(turn) = active.get(sid) {
                turn.cancel.cancel();
            }
        }
    }

    pub fn enqueue(&self, sid: &str, text: &str) -> usize {
        if let Ok(mut queues) = self.queues.lock() {
            let q = queues.entry(sid.to_string()).or_default();
            if q.len() < 20 {
                q.push_back(text.to_string());
            }
            return q.len();
        }
        0
    }

    pub fn pop_queue(&self, sid: &str) -> Option<String> {
        if let Ok(mut queues) = self.queues.lock() {
            if let Some(q) = queues.get_mut(sid) {
                let item = q.pop_front();
                if q.is_empty() {
                    queues.remove(sid);
                }
                return item;
            }
        }
        None
    }

    pub fn clear_queue(&self, sid: &str) -> usize {
        if let Ok(mut queues) = self.queues.lock() {
            return queues.remove(sid).map(|q| q.len()).unwrap_or(0);
        }
        0
    }

    pub fn queue_len(&self, sid: &str) -> usize {
        self.queues.lock().ok().and_then(|q| q.get(sid).map(|v| v.len())).unwrap_or(0)
    }

    pub fn summary(&self, meta: &SessionMeta) -> Value {
        let history = self.history(&meta.id);
        let last = history.last();
        let preview: String = last
            .map(|m| m.content.chars().take(80).collect())
            .unwrap_or_default();
        let status = if self.is_active(&meta.id) { "busy".to_string() } else { meta.status.clone() };
        json!({
            "id": meta.id,
            "title": meta.title,
            "project_id": meta.project_id,
            "cwd": meta.cwd,
            "engine": meta.engine,
            "provider": meta.provider,
            "model": meta.model,
            "permission_mode": meta.permission_mode,
            "created_at": meta.created_at,
            "updated_at": meta.updated_at,
            "archived": meta.archived,
            "is_chief": meta.is_chief,
            "status": status,
            "queue": self.queue_len(&meta.id),
            "message_count": history.len(),
            "preview": preview,
            "last_role": last.map(|m| m.role.clone()),
        })
    }

    pub fn summaries(&self) -> Vec<Value> {
        self.list().iter().map(|m| self.summary(m)).collect()
    }

    pub fn peek(&self, sid: &str, limit: usize) -> Option<Value> {
        let meta = self.get(sid)?;
        let history = self.history(sid);
        let skip = history.len().saturating_sub(limit);
        Some(json!({
            "session": self.summary(&meta),
            "messages": history[skip..],
        }))
    }

    pub fn find_by_target(&self, target: &str) -> Option<SessionMeta> {
        let t = target.trim();
        if let Some(stripped) = t.strip_prefix("studio-") {
            if let Some(m) = self.get(stripped) {
                return Some(m);
            }
        }
        if let Some(m) = self.get(t) {
            return Some(m);
        }
        let list = self.list();
        if let Some(m) = list.iter().find(|m| m.title == t) {
            return Some(m.clone());
        }
        list.iter().find(|m| m.title.contains(t)).cloned()
    }

    /// 首次启动时创建置顶主控会话。
    pub fn ensure_chief(&self, p: CreateParams) -> Option<SessionMeta> {
        if let Some(existing) = self.list().into_iter().find(|s| s.is_chief && !s.archived) {
            return Some(existing);
        }
        match self.create(p) {
            Ok((meta, _)) => {
                let _ = self.append_message(
                    &meta.id,
                    "assistant",
                    &format!(
                        "你好，我是「{}」主控。我可以帮你创建并统筹本机所有 AI 会话、装配岗位专员包、管理主流模型平台与 Mission 任务。\n\n当前数据保存在本机 `{}`，你的项目文件不会被擅自修改。想先从哪件事开始？",
                        brand::CHIEF_SESSION_TITLE,
                        self.paths.data_dir.display()
                    ),
                    None,
                    vec![],
                );
                self.bus.publish(json!({"type": "message.appended", "sid": meta.id, "message": self.history(&meta.id).last()}));
                Some(meta)
            }
            Err(_) => None,
        }
    }
}
