//! 分级通知中心（P0 / P1 / P2）。

use std::path::PathBuf;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::events::EventBus;
use crate::paths::Paths;
use crate::services::projects::{now_ts, random_hex};
use crate::store::{read_json, write_json};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Notification {
    pub id: String,
    pub level: String,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub sid: Option<String>,
    #[serde(default)]
    pub read: bool,
    pub ts: i64,
}

pub struct NotificationStore {
    file: PathBuf,
    items: RwLock<Vec<Notification>>,
    bus: EventBus,
}

impl NotificationStore {
    pub fn load(paths: &Paths, bus: EventBus) -> Self {
        let items: Vec<Notification> = read_json(&paths.notifications_file()).unwrap_or_default();
        Self { file: paths.notifications_file(), items: RwLock::new(items), bus }
    }

    fn persist(&self) {
        if let Ok(items) = self.items.read() {
            let _ = write_json(&self.file, &*items, false);
        }
    }

    pub fn push(&self, level: &str, title: &str, body: &str, sid: Option<String>) -> Notification {
        let item = Notification {
            id: format!("n{}", random_hex(8)),
            level: level.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            sid,
            read: false,
            ts: now_ts(),
        };
        if let Ok(mut items) = self.items.write() {
            items.insert(0, item.clone());
            if items.len() > 500 {
                items.truncate(500);
            }
        }
        self.persist();
        self.bus.publish(json!({"type": "notification.created", "notification": item}));
        item
    }

    pub fn list(&self, limit: usize) -> Vec<Notification> {
        let items = self.items.read().map(|v| v.clone()).unwrap_or_default();
        items.into_iter().take(limit).collect()
    }

    pub fn unread_count(&self) -> usize {
        self.items.read().map(|v| v.iter().filter(|n| !n.read).count()).unwrap_or(0)
    }

    pub fn mark_read(&self, ids: &[String]) -> usize {
        let mut changed = 0;
        if let Ok(mut items) = self.items.write() {
            for n in items.iter_mut() {
                if !n.read && (ids.is_empty() || ids.iter().any(|id| id == "all" || id == &n.id)) {
                    n.read = true;
                    changed += 1;
                }
            }
        }
        if changed > 0 {
            self.persist();
            self.bus.publish(json!({"type": "notifications.updated"}));
        }
        changed
    }

    pub fn clear_read(&self) -> usize {
        let before = self.items.read().map(|v| v.len()).unwrap_or(0);
        if let Ok(mut items) = self.items.write() {
            items.retain(|n| !n.read);
        }
        let after = self.items.read().map(|v| v.len()).unwrap_or(0);
        if before != after {
            self.persist();
            self.bus.publish(json!({"type": "notifications.updated"}));
        }
        before - after
    }

    pub fn view(&self, limit: usize) -> Value {
        json!({
            "items": self.list(limit),
            "unread": self.unread_count(),
        })
    }
}
