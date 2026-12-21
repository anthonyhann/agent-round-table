//! 定时后台任务：0-token 定时执行本机命令，异常可写入通知中心或唤醒指定会话。

use std::path::PathBuf;
use std::sync::RwLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::events::EventBus;
use crate::paths::Paths;
use crate::services::projects::{now_ts, random_hex};
use crate::store::{read_json, write_json};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScheduledTask {
    pub id: String,
    pub name: String,
    pub command: String,
    pub interval_minutes: u64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub target_session: Option<String>,
    #[serde(default)]
    pub wake_prompt: String,
    #[serde(default)]
    pub last_run_at: Option<i64>,
    #[serde(default)]
    pub last_status: Option<String>,
    #[serde(default)]
    pub last_output: String,
    #[serde(default)]
    pub notify_on_success: bool,
    pub created_at: i64,
}

fn default_true() -> bool { true }

pub struct ScheduledManager {
    file: PathBuf,
    tasks: RwLock<Vec<ScheduledTask>>,
    bus: EventBus,
}

impl ScheduledManager {
    pub fn load(paths: &Paths, bus: EventBus) -> Self {
        let tasks: Vec<ScheduledTask> = read_json(&paths.scheduled_file()).unwrap_or_default();
        Self { file: paths.scheduled_file(), tasks: RwLock::new(tasks), bus }
    }

    fn persist(&self) {
        if let Ok(t) = self.tasks.read() {
            let _ = write_json(&self.file, &*t, false);
        }
    }

    pub fn list(&self) -> Vec<ScheduledTask> {
        self.tasks.read().map(|v| v.clone()).unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<ScheduledTask> {
        self.tasks.read().ok()?.iter().find(|t| t.id == id).cloned()
    }

    pub fn create(&self, body: &Value) -> Result<ScheduledTask, String> {
        let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if name.is_empty() || name.chars().count() > 80 {
            return Err("任务名称不能为空且不超过 80 字".into());
        }
        let command = body.get("command").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if command.is_empty() || command.len() > 4000 {
            return Err("命令不能为空且不超过 4000 字节".into());
        }
        let interval = body.get("interval_minutes").and_then(|v| v.as_u64()).unwrap_or(30);
        if interval == 0 || interval > 7 * 24 * 60 {
            return Err("执行间隔应在 1 分钟到 7 天之间".into());
        }
        let now = now_ts();
        let task = ScheduledTask {
            id: format!("st{}", random_hex(4)),
            name,
            command,
            interval_minutes: interval,
            enabled: body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
            target_session: body.get("target_session").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string()),
            wake_prompt: body.get("wake_prompt").and_then(|v| v.as_str()).unwrap_or("").trim().to_string(),
            last_run_at: Some(now),
            last_status: None,
            last_output: String::new(),
            notify_on_success: body.get("notify_on_success").and_then(|v| v.as_bool()).unwrap_or(false),
            created_at: now,
        };
        if let Ok(mut tasks) = self.tasks.write() {
            tasks.insert(0, task.clone());
        }
        self.persist();
        self.bus.publish(json!({"type": "scheduled.updated"}));
        Ok(task)
    }

    pub fn patch(&self, id: &str, body: &Value) -> Result<ScheduledTask, String> {
        let mut tasks = self.tasks.write().map_err(|_| "任务存储不可用")?;
        let task = tasks.iter_mut().find(|t| t.id == id).ok_or("定时任务不存在")?;
        if let Some(name) = body.get("name").and_then(|v| v.as_str()) {
            let n = name.trim();
            if n.is_empty() || n.chars().count() > 80 {
                return Err("任务名称非法".into());
            }
            task.name = n.to_string();
        }
        if let Some(cmd) = body.get("command").and_then(|v| v.as_str()) {
            let c = cmd.trim();
            if c.is_empty() || c.len() > 4000 {
                return Err("命令非法".into());
            }
            task.command = c.to_string();
        }
        if let Some(interval) = body.get("interval_minutes").and_then(|v| v.as_u64()) {
            if interval == 0 || interval > 7 * 24 * 60 {
                return Err("执行间隔超出范围".into());
            }
            task.interval_minutes = interval;
        }
        if let Some(enabled) = body.get("enabled").and_then(|v| v.as_bool()) {
            task.enabled = enabled;
        }
        if let Some(target) = body.get("target_session") {
            task.target_session = target.as_str().filter(|s| !s.is_empty()).map(|s| s.to_string());
        }
        if let Some(prompt) = body.get("wake_prompt").and_then(|v| v.as_str()) {
            task.wake_prompt = prompt.trim().to_string();
        }
        if let Some(v) = body.get("notify_on_success").and_then(|v| v.as_bool()) {
            task.notify_on_success = v;
        }
        let out = task.clone();
        drop(tasks);
        self.persist();
        self.bus.publish(json!({"type": "scheduled.updated"}));
        Ok(out)
    }

    pub fn delete(&self, id: &str) -> bool {
        let removed = if let Ok(mut tasks) = self.tasks.write() {
            let before = tasks.len();
            tasks.retain(|t| t.id != id);
            tasks.len() != before
        } else {
            false
        };
        if removed {
            self.persist();
            self.bus.publish(json!({"type": "scheduled.updated"}));
        }
        removed
    }

    /// 返回所有到点且未在运行的任务 ID。
    pub fn due_ids(&self, now: i64) -> Vec<String> {
        let Ok(tasks) = self.tasks.read() else { return Vec::new() };
        tasks
            .iter()
            .filter(|t| t.enabled)
            .filter(|t| match t.last_run_at {
                None => true,
                Some(last) => now - last >= (t.interval_minutes as i64) * 60,
            })
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn mark_running(&self, id: &str) -> Option<ScheduledTask> {
        let mut tasks = self.tasks.write().ok()?;
        let task = tasks.iter_mut().find(|t| t.id == id)?;
        task.last_status = Some("running".into());
        task.last_run_at = Some(now_ts());
        let out = task.clone();
        drop(tasks);
        self.persist();
        self.bus.publish(json!({"type": "scheduled.updated"}));
        Some(out)
    }

    pub fn mark_finished(&self, id: &str, ok: bool, output: &str) -> Option<ScheduledTask> {
        let mut tasks = self.tasks.write().ok()?;
        let task = tasks.iter_mut().find(|t| t.id == id)?;
        task.last_status = Some(if ok { "ok".into() } else { "failed".into() });
        let chars: Vec<char> = output.chars().collect();
        task.last_output = if chars.len() > 4000 {
            chars[chars.len() - 4000..].iter().collect()
        } else {
            output.to_string()
        };
        let out = task.clone();
        drop(tasks);
        self.persist();
        self.bus.publish(json!({"type": "scheduled.updated"}));
        Some(out)
    }
}

/// 在 shell 中执行命令，带 120 秒超时，返回 (是否成功, 合并输出)。
pub async fn run_shell(command: &str) -> (bool, String) {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = tokio::process::Command::new("cmd");
        c.arg("/C").arg(command);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = tokio::process::Command::new("sh");
        c.arg("-c").arg(command);
        c
    };
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);
    match tokio::time::timeout(Duration::from_secs(120), cmd.output()).await {
        Ok(Ok(out)) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let merged = if stderr.trim().is_empty() {
                stdout.to_string()
            } else {
                format!("{stdout}\n[stderr]\n{stderr}")
            };
            (out.status.success(), merged)
        }
        Ok(Err(e)) => (false, format!("启动命令失败：{e}")),
        Err(_) => (false, "命令执行超时（120 秒）".into()),
    }
}
