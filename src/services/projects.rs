//! 项目注册表。默认包含「圆桌派主控区」工作区项目。

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::paths::Paths;
use crate::store::{ensure_dir, read_json, write_json};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub created_at: i64,
    #[serde(default)]
    pub is_default: bool,
}

pub struct ProjectStore {
    file: PathBuf,
    workspace_dir: PathBuf,
    items: RwLock<Vec<Project>>,
}

impl ProjectStore {
    pub fn load(paths: &Paths) -> Self {
        let mut items: Vec<Project> = read_json(&paths.projects_file()).unwrap_or_default();
        let workspace = paths.workspace_dir();
        let _ = ensure_dir(&workspace);
        let ws_str = workspace.to_string_lossy().to_string();
        if !items.iter().any(|p| p.path == ws_str) {
            items.insert(0, Project {
                id: "p000000000000".into(),
                name: crate::brand::CHIEF_WORKSPACE_NAME.to_string(),
                path: ws_str,
                created_at: now_ts(),
                is_default: true,
            });
        }
        let store = Self { file: paths.projects_file(), workspace_dir: workspace, items: RwLock::new(items) };
        let _ = store.persist();
        store
    }

    fn persist(&self) -> std::io::Result<()> {
        let items = self.items.read().map(|v| v.clone()).unwrap_or_default();
        write_json(&self.file, &items, false)
    }

    pub fn workspace_dir(&self) -> &Path { &self.workspace_dir }

    pub fn list(&self) -> Vec<Project> {
        self.items.read().map(|v| v.clone()).unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<Project> {
        self.items.read().ok()?.iter().find(|p| p.id == id).cloned()
    }

    pub fn add(&self, name: &str, path: &str) -> Result<Project, String> {
        let raw = if path.starts_with('~') {
            let home = crate::paths::home_dir();
            path.replacen('~', &home.to_string_lossy(), 1)
        } else {
            path.to_string()
        };
        let p = Path::new(&raw);
        if !p.is_dir() {
            return Err(format!("目录不存在：{raw}"));
        }
        let canon = std::fs::canonicalize(p).map_err(|e| format!("无法解析目录：{e}"))?;
        let canon_str = canon.to_string_lossy().to_string();
        if let Ok(mut items) = self.items.write() {
            if let Some(existing) = items.iter().find(|x| x.path == canon_str) {
                return Ok(existing.clone());
            }
            let name = if name.trim().is_empty() {
                canon.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "项目".into())
            } else {
                name.trim().to_string()
            };
            if name.chars().count() > 60 {
                return Err("项目名称过长".into());
            }
            let project = Project {
                id: format!("p{}", random_hex(12)),
                name,
                path: canon_str,
                created_at: now_ts(),
                is_default: false,
            };
            items.push(project.clone());
            drop(items);
            let _ = self.persist();
            return Ok(project);
        }
        Err("项目存储不可用".into())
    }

    pub fn delete(&self, id: &str) -> Result<bool, String> {
        let mut items = self.items.write().map_err(|_| "项目存储不可用")?;
        let Some(pos) = items.iter().position(|p| p.id == id) else {
            return Ok(false);
        };
        if items[pos].is_default {
            return Err("默认主控区项目不可删除".into());
        }
        items.remove(pos);
        drop(items);
        let _ = self.persist();
        Ok(true)
    }

    pub fn public_list(&self) -> Vec<serde_json::Value> {
        self.list()
            .into_iter()
            .map(|p| json!({
                "id": p.id, "name": p.name, "path": p.path,
                "created_at": p.created_at, "is_default": p.is_default,
            }))
            .collect()
    }
}

pub fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn random_hex(n_bytes: usize) -> String {
    use rand::RngCore;
    let mut bytes = vec![0u8; n_bytes];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}
