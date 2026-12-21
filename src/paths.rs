use std::path::{Path, PathBuf};

use crate::brand::DATA_DIR_NAME;

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_data_dir() -> PathBuf {
    home_dir().join(DATA_DIR_NAME)
}

/// 测试或嵌入时通过显式参数传入数据目录，生产代码不读取测试用环境变量。
#[derive(Clone)]
pub struct Paths {
    pub data_dir: PathBuf,
}

impl Paths {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        let dir = data_dir.into();
        Self { data_dir: std::fs::canonicalize(&dir).unwrap_or(dir) }
    }

    pub fn settings_file(&self) -> PathBuf { self.data_dir.join("settings.json") }
    pub fn projects_file(&self) -> PathBuf { self.data_dir.join("projects.json") }
    pub fn notifications_file(&self) -> PathBuf { self.data_dir.join("notifications.json") }
    pub fn missions_file(&self) -> PathBuf { self.data_dir.join("missions.json") }
    pub fn scheduled_file(&self) -> PathBuf { self.data_dir.join("scheduled-tasks.json") }
    pub fn sessions_dir(&self) -> PathBuf { self.data_dir.join("sessions") }
    pub fn session_dir(&self, sid: &str) -> PathBuf { self.sessions_dir().join(sid) }
    pub fn session_meta(&self, sid: &str) -> PathBuf { self.session_dir(sid).join("meta.json") }
    pub fn session_history(&self, sid: &str) -> PathBuf { self.session_dir(sid).join("history.json") }
    pub fn uploads_dir(&self) -> PathBuf { self.data_dir.join("uploads") }
    pub fn agents_dir(&self) -> PathBuf { self.data_dir.join("agents") }
    pub fn workspace_dir(&self) -> PathBuf { self.data_dir.join("workspace") }
    pub fn run_dir(&self) -> PathBuf { self.data_dir.join("run") }
    pub fn logs_dir(&self) -> PathBuf { self.data_dir.join("logs") }
    pub fn skills_dir(&self) -> PathBuf { self.data_dir.join("skills") }
    pub fn state_file(&self) -> PathBuf { self.run_dir().join("desktop-state.json") }
    pub fn bin_path(&self) -> PathBuf { self.data_dir.join("bin") }
}

/// 将相对路径安全地拼接到根目录内，拒绝 `..`、绝对路径与空段。
pub fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains('\0') {
        return None;
    }
    let mut out = root.to_path_buf();
    for seg in rel.split(['/', '\\']) {
        if seg.is_empty() || seg == "." || seg == ".." {
            return None;
        }
        if seg.contains(':') {
            return None;
        }
        out.push(seg);
    }
    Some(out)
}
