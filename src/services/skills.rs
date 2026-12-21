//! 技能（Skills）只读发现与外部技能桥接。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde_json::{json, Value};

use crate::paths::Paths;
use crate::store::{read_json, write_json};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    pub path: String,
    pub source: String,
}

pub struct SkillsIndex {
    paths: Paths,
    extra_dirs: Vec<PathBuf>,
    bridged: RwLock<Vec<String>>,
}

impl SkillsIndex {
    pub fn load(paths: &Paths, extra_dirs: Vec<String>) -> Self {
        let dirs = extra_dirs.into_iter().map(|d| expand_home(&d)).collect();
        let bridge_file = paths.skills_dir().join("bridge.json");
        let bridged: Vec<String> = read_json(&bridge_file).unwrap_or_default();
        let _ = crate::store::ensure_dir(&paths.skills_dir());
        Self { paths: Paths::new(paths.data_dir.clone()), extra_dirs: dirs, bridged: RwLock::new(bridged) }
    }

    pub fn scan(&self) -> Vec<SkillInfo> {
        let mut roots: Vec<(PathBuf, &str)> = vec![(self.paths.skills_dir(), "local")];
        for extra in &self.extra_dirs {
            roots.push((extra.clone(), "external"));
        }
        let mut seen_paths = BTreeSet::new();
        let mut out = Vec::new();
        for (root, source) in roots {
            if !root.is_dir() {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&root) else { continue };
            for entry in entries.flatten() {
                let dir = entry.path();
                let skill_md = if dir.is_dir() { dir.join("SKILL.md") } else if dir.extension().and_then(|e| e.to_str()) == Some("md") { dir.clone() } else { continue };
                if !skill_md.is_file() {
                    continue;
                }
                let key = skill_md.to_string_lossy().to_string();
                if !seen_paths.insert(key) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&skill_md) else { continue };
                let fallback_name = dir
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "skill".into());
                let (name, description) = parse_frontmatter(&text, &fallback_name);
                out.push(SkillInfo {
                    name,
                    description,
                    path: skill_md.to_string_lossy().to_string(),
                    source: source.to_string(),
                });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    pub fn bridged(&self) -> Vec<String> {
        self.bridged.read().map(|v| v.clone()).unwrap_or_default()
    }

    fn bridge_file(&self) -> PathBuf { self.paths.skills_dir().join("bridge.json") }

    /// 将选中的技能以软链方式同步到 `~/.claude/skills/` 与 `~/.codex/skills/`（绝不覆盖已有条目）。
    pub fn sync(&self, names: &[String]) -> Result<Value, String> {
        let skills = self.scan();
        let mut linked = Vec::new();
        let mut skipped = Vec::new();
        for name in names {
            let Some(skill) = skills.iter().find(|s| &s.name == name) else {
                skipped.push(json!({"name": name, "reason": "技能不存在"}));
                continue;
            };
            let src_dir = Path::new(&skill.path).parent().map(|p| p.to_path_buf());
            let Some(src_dir) = src_dir else { continue };
            let mut ok = true;
            for target_root in [
                crate::paths::home_dir().join(".claude").join("skills"),
                crate::paths::home_dir().join(".codex").join("skills"),
            ] {
                let _ = crate::store::ensure_dir(&target_root);
                let link = target_root.join(&skill.name);
                if link.exists() || std::fs::symlink_metadata(&link).is_ok() {
                    continue;
                }
                #[cfg(unix)]
                {
                    if std::os::unix::fs::symlink(&src_dir, &link).is_err() {
                        ok = false;
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = std::fs::create_dir_all(&link);
                    let _ = std::fs::copy(&skill.path, link.join("SKILL.md"));
                }
            }
            if ok {
                linked.push(skill.name.clone());
            }
        }
        if let Ok(mut bridged) = self.bridged.write() {
            for n in &linked {
                if !bridged.contains(n) {
                    bridged.push(n.clone());
                }
            }
            let _ = write_json(&self.bridge_file(), &*bridged, false);
        }
        Ok(json!({"linked": linked, "skipped": skipped, "bridged": self.bridged()}))
    }

    pub fn unsync(&self, names: &[String]) -> Value {
        let bridged = self.bridged();
        let mut removed = Vec::new();
        let targets: Vec<String> = if names.is_empty() { bridged.clone() } else { names.to_vec() };
        for name in &targets {
            for target_root in [
                crate::paths::home_dir().join(".claude").join("skills"),
                crate::paths::home_dir().join(".codex").join("skills"),
            ] {
                let link = target_root.join(name);
                if let Ok(meta) = std::fs::symlink_metadata(&link) {
                    if meta.file_type().is_symlink() {
                        let _ = std::fs::remove_file(&link);
                    }
                }
            }
            removed.push(name.clone());
        }
        if let Ok(mut bridged) = self.bridged.write() {
            bridged.retain(|n| !removed.contains(n));
            let _ = write_json(&self.bridge_file(), &*bridged, false);
        }
        json!({"removed": removed, "bridged": self.bridged()})
    }
}

fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        crate::paths::home_dir().join(rest)
    } else if path == "~" {
        crate::paths::home_dir()
    } else {
        PathBuf::from(path)
    }
}

fn parse_frontmatter(text: &str, fallback: &str) -> (String, String) {
    let mut name = fallback.to_string();
    let mut description = String::new();
    let trimmed = text.trim_start();
    if let Some(rest) = trimmed.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let block = &rest[..end];
            for line in block.lines() {
                if let Some(v) = line.strip_prefix("name:") {
                    let v = v.trim().trim_matches('"').trim_matches('\'');
                    if !v.is_empty() {
                        name = v.to_string();
                    }
                } else if let Some(v) = line.strip_prefix("description:") {
                    description = v.trim().trim_matches('"').trim_matches('\'').to_string();
                }
            }
        }
    }
    if description.is_empty() {
        description = text
            .lines()
            .find(|l| !l.trim().is_empty() && !l.trim().starts_with("---") && !l.contains("name:") && !l.contains("description:"))
            .map(|l| l.trim_start_matches('#').trim().to_string())
            .unwrap_or_default();
    }
    (name, description.chars().take(200).collect())
}
