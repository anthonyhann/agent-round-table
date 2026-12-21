//! Mission 任务台：研发/产品/运营等专题任务的轻量看板。

use std::path::PathBuf;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::events::EventBus;
use crate::paths::Paths;
use crate::services::projects::{now_ts, random_hex};
use crate::store::{read_json, write_json};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mission {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub goal: String,
    pub status: String,
    #[serde(default)]
    pub owner_session: Option<String>,
    #[serde(default)]
    pub progress: u8,
    #[serde(default)]
    pub notes: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

const STATUSES: &[&str] = &["planning", "in_progress", "review", "done", "closed"];

pub struct MissionStore {
    file: PathBuf,
    items: RwLock<Vec<Mission>>,
    bus: EventBus,
}

impl MissionStore {
    pub fn load(paths: &Paths, bus: EventBus) -> Self {
        let items: Vec<Mission> = read_json(&paths.missions_file()).unwrap_or_default();
        Self { file: paths.missions_file(), items: RwLock::new(items), bus }
    }

    fn persist(&self) {
        if let Ok(items) = self.items.read() {
            let _ = write_json(&self.file, &*items, false);
        }
    }

    pub fn list(&self) -> Vec<Mission> {
        self.items.read().map(|v| v.clone()).unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<Mission> {
        self.items.read().ok()?.iter().find(|m| m.id == id).cloned()
    }

    pub fn create(&self, body: &Value) -> Result<Mission, String> {
        let title = body.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if title.is_empty() || title.chars().count() > 120 {
            return Err("任务标题不能为空且不超过 120 字".into());
        }
        let goal = body.get("goal").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if goal.chars().count() > 4000 {
            return Err("目标描述过长".into());
        }
        let status = body.get("status").and_then(|v| v.as_str()).unwrap_or("planning").to_string();
        if !STATUSES.contains(&status.as_str()) {
            return Err("任务状态非法".into());
        }
        let now = now_ts();
        let mission = Mission {
            id: format!("rd-{}", random_hex(6)),
            title,
            goal,
            status,
            owner_session: body.get("owner_session").and_then(|v| v.as_str()).map(|s| s.to_string()),
            progress: 0,
            notes: Vec::new(),
            created_at: now,
            updated_at: now,
        };
        if let Ok(mut items) = self.items.write() {
            items.insert(0, mission.clone());
            drop(items);
            self.persist();
            self.bus.publish(json!({"type": "missions.updated"}));
            return Ok(mission);
        }
        Err("任务存储不可用".into())
    }

    pub fn patch(&self, id: &str, body: &Value) -> Result<Mission, String> {
        let mut items = self.items.write().map_err(|_| "任务存储不可用")?;
        let m = items.iter_mut().find(|m| m.id == id).ok_or("任务不存在")?;
        if let Some(t) = body.get("title").and_then(|v| v.as_str()) {
            let t = t.trim();
            if t.is_empty() || t.chars().count() > 120 {
                return Err("任务标题非法".into());
            }
            m.title = t.to_string();
        }
        if let Some(g) = body.get("goal").and_then(|v| v.as_str()) {
            if g.chars().count() > 4000 {
                return Err("目标描述过长".into());
            }
            m.goal = g.to_string();
        }
        if let Some(s) = body.get("status").and_then(|v| v.as_str()) {
            if !STATUSES.contains(&s) {
                return Err("任务状态非法".into());
            }
            m.status = s.to_string();
            m.progress = match s {
                "in_progress" => m.progress.max(40),
                "review" => m.progress.max(80),
                "done" | "closed" => 100,
                _ => m.progress,
            };
        }
        if let Some(p) = body.get("progress").and_then(|v| v.as_u64()) {
            m.progress = p.min(100) as u8;
        }
        if let Some(o) = body.get("owner_session") {
            m.owner_session = o.as_str().map(|s| s.to_string());
        }
        if let Some(note) = body.get("note").and_then(|v| v.as_str()) {
            if !note.trim().is_empty() {
                m.notes.push(format!("[{}] {}", chrono::Local::now().format("%m-%d %H:%M"), note.trim()));
            }
        }
        m.updated_at = now_ts();
        let out = m.clone();
        drop(items);
        self.persist();
        self.bus.publish(json!({"type": "missions.updated"}));
        Ok(out)
    }

    pub fn delete(&self, id: &str) -> bool {
        let removed = if let Ok(mut items) = self.items.write() {
            let before = items.len();
            items.retain(|m| m.id != id);
            items.len() != before
        } else {
            false
        };
        if removed {
            self.persist();
            self.bus.publish(json!({"type": "missions.updated"}));
        }
        removed
    }

    pub fn insights(&self) -> Value {
        let items = self.list();
        let mut by_status = serde_json::Map::new();
        for s in STATUSES {
            let count = items.iter().filter(|m| m.status == *s).count();
            by_status.insert((*s).to_string(), json!(count));
        }
        let active = items.iter().filter(|m| !matches!(m.status.as_str(), "done" | "closed")).count();
        json!({"total": items.len(), "active": active, "by_status": by_status})
    }
}
