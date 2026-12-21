//! 应用组合根：装配各服务、驱动会话轮次、调度后台定时任务。

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::auth::AuthState;
use crate::brand;
use crate::config::Settings;
use crate::drivers::{is_valid_engine, is_valid_permission_mode, ChatMsg, DriverEvent, TurnRequest};
use crate::error::AppError;
use crate::events::EventBus;
use crate::paths::Paths;
use crate::providers::preset;
use crate::services::agents::AgentStore;
use crate::services::missions::MissionStore;
use crate::services::notifications::NotificationStore;
use crate::services::projects::{now_ts, ProjectStore};
use crate::services::scheduled::{run_shell, ScheduledManager};
use crate::services::sessions::{CreateParams, SessionManager, ToolActivity};
use crate::services::skills::SkillsIndex;
use crate::store::ensure_dir;

pub struct App {
    pub paths: Paths,
    pub web_dir: PathBuf,
    pub settings: RwLock<Settings>,
    pub auth: AuthState,
    pub bus: EventBus,
    pub sessions: SessionManager,
    pub projects: ProjectStore,
    pub notifications: NotificationStore,
    pub missions: MissionStore,
    pub scheduled: ScheduledManager,
    pub agents: AgentStore,
    pub skills: SkillsIndex,
    pub start_time: i64,
    pub instance_id: String,
    pub http_client: reqwest::Client,
    scheduled_running: Mutex<std::collections::HashSet<String>>,
}

impl App {
    pub fn new(paths: Paths, web_dir: PathBuf, instance_id: String, allow_hosts: Vec<String>) -> Arc<Self> {
        let _ = ensure_dir(&paths.data_dir);
        let _ = ensure_dir(&paths.logs_dir());
        let _ = ensure_dir(&paths.run_dir());
        let settings = Settings::load(&paths);
        let _ = settings.save(&paths);
        let bus = EventBus::new();
        let sessions = SessionManager::new(Paths::new(&paths.data_dir), bus.clone());
        let projects = ProjectStore::load(&paths);
        let notifications = NotificationStore::load(&paths, bus.clone());
        let missions = MissionStore::load(&paths, bus.clone());
        let scheduled = ScheduledManager::load(&paths, bus.clone());
        let agents = AgentStore::load(&paths);
        let skills = SkillsIndex::load(&paths, settings.extra_skill_dirs.clone());
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        Arc::new(Self {
            paths,
            web_dir,
            settings: RwLock::new(settings),
            auth: AuthState::new(allow_hosts),
            bus,
            sessions,
            projects,
            notifications,
            missions,
            scheduled,
            agents,
            skills,
            start_time: now_ts(),
            instance_id,
            http_client: client,
            scheduled_running: Mutex::new(std::collections::HashSet::new()),
        })
    }

    pub fn settings_snapshot(&self) -> Settings {
        self.settings.read().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn update_settings(&self, patch: &Value) -> Result<Value, AppError> {
        let mut settings = self.settings.write().map_err(|_| AppError::internal("设置不可用"))?;
        settings.apply_patch(patch).map_err(AppError::bad_request)?;
        settings.save(&self.paths).map_err(|e| AppError::internal(format!("保存设置失败：{e}")))?;
        Ok(settings.public_view())
    }

    pub fn update_provider(&self, id: &str, patch: &Value) -> Result<Value, AppError> {
        let mut settings = self.settings.write().map_err(|_| AppError::internal("设置不可用"))?;
        settings.apply_provider_patch(id, patch).map_err(AppError::bad_request)?;
        settings.save(&self.paths).map_err(|e| AppError::internal(format!("保存设置失败：{e}")))?;
        let view = settings.public_view();
        Ok(view
            .get("providers")
            .and_then(|p| p.as_array())
            .and_then(|arr| arr.iter().find(|p| p.get("id").and_then(|v| v.as_str()) == Some(id)).cloned())
            .unwrap_or(Value::Null))
    }

    /// 探测模型平台连通性（列出可用模型），并支持使用临时保存的配置。
    pub async fn probe_provider(&self, id: &str) -> Result<Value, AppError> {
        let p = preset(id).ok_or_else(|| AppError::not_found(format!("未知模型平台：{id}")))?;
        let settings = self.settings_snapshot();
        let cfg = settings.provider(id);
        let base = cfg.effective_base_url(p);
        if base.is_empty() {
            return Err(AppError::bad_request("未配置接口地址（base_url）"));
        }
        let key = cfg.effective_api_key(p);
        let mut req = self.http_client.get(format!("{base}/models"));
        if let Some(k) = &key {
            req = req.header("Authorization", format!("Bearer {k}"));
        }
        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                if status.is_success() {
                    let models: Vec<String> = serde_json::from_str::<Value>(&body)
                        .ok()
                        .and_then(|v| v.get("data").and_then(|d| d.as_array()).cloned())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|m| m.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    Ok(json!({"ok": true, "status": status.as_u16(), "models": models}))
                } else {
                    let snippet: String = body.chars().take(400).collect();
                    Ok(json!({"ok": false, "status": status.as_u16(), "message": snippet}))
                }
            }
            Err(e) => Ok(json!({"ok": false, "status": 0, "message": format!("连接失败：{e}")})),
        }
    }

    pub fn models_catalog(&self) -> Value {
        let settings = self.settings_snapshot();
        let claude_bin = crate::drivers::resolve_bin(&settings.claude_bin, "claude");
        let codex_bin = crate::drivers::resolve_bin(&settings.codex_bin, "codex");
        let claude_available = crate::drivers::which_available(&claude_bin);
        let codex_available = crate::drivers::which_available(&codex_bin);
        let providers: Vec<Value> = crate::providers::PRESETS
            .iter()
            .map(|p| {
                let cfg = settings.provider(p.id);
                let key = cfg.effective_api_key(p);
                let models = cfg.effective_models(p);
                json!({
                    "id": p.id,
                    "name": p.name,
                    "enabled": cfg.enabled,
                    "configured": key.is_some() && !cfg.effective_base_url(p).is_empty(),
                    "default_model": if cfg.default_model.is_empty() {
                        models.first().map(|m| m.id.clone()).unwrap_or_default()
                    } else { cfg.default_model.clone() },
                    "models": models,
                })
            })
            .collect();
        json!({
            "engines": [
                {"id": "claude", "name": "Claude Code", "available": claude_available,
                 "models": []},
                {"id": "codex", "name": "Codex CLI", "available": codex_available,
                 "models": []},
            ],
            "providers": providers,
            "default_engine": settings.default_engine,
            "default_provider": settings.default_provider,
            "default_model": settings.default_model,
        })
    }

    pub fn create_session(&self, body: &Value, from_bridge: bool) -> Result<Value, AppError> {
        let settings = self.settings_snapshot();
        let title = body.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let project_id = body.get("project_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let project = if project_id.is_empty() {
            self.projects.list().into_iter().find(|p| p.is_default)
        } else {
            self.projects.get(&project_id)
        };
        let cwd = body
            .get("cwd")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| project.as_ref().map(|p| p.path.clone()))
            .ok_or_else(|| AppError::bad_request("未指定项目或工作目录"))?;
        let cwd_path = std::path::PathBuf::from(&cwd);
        if !cwd_path.is_dir() {
            return Err(AppError::bad_request(format!("工作目录不存在：{cwd}")));
        }
        let engine = body
            .get("engine")
            .and_then(|v| v.as_str())
            .unwrap_or(&settings.default_engine)
            .to_string();
        if !is_valid_engine(&engine) {
            return Err(AppError::bad_request("引擎只能是 claude / codex / api"));
        }
        let provider = body
            .get("provider")
            .and_then(|v| v.as_str())
            .unwrap_or(&settings.default_provider)
            .to_string();
        if preset(&provider).is_none() {
            return Err(AppError::bad_request(format!("未知模型平台：{provider}")));
        }
        let mut model = body
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or(&settings.default_model)
            .trim()
            .to_string();
        if engine == "api" && model.is_empty() {
            if let Some(p) = preset(&provider) {
                let cfg = settings.provider(&provider);
                if !cfg.default_model.trim().is_empty() {
                    model = cfg.default_model.clone();
                } else if let Some(m) = cfg.effective_models(p).first() {
                    model = m.id.clone();
                }
            }
        }
        let permission_mode = body
            .get("permission_mode")
            .and_then(|v| v.as_str())
            .unwrap_or(&settings.default_permission_mode)
            .to_string();
        if !is_valid_permission_mode(&permission_mode) {
            return Err(AppError::bad_request("不支持的权限模式"));
        }
        if from_bridge && !settings.bridge_permission_modes.iter().any(|m| m == &permission_mode) {
            return Err(AppError::forbidden(
                "permission_escalation_denied",
                format!("桥接通道不允许权限模式：{permission_mode}"),
            ));
        }
        let (meta, token) = self
            .sessions
            .create(CreateParams {
                title,
                project_id: project.as_ref().map(|p| p.id.clone()).unwrap_or_default(),
                cwd,
                engine,
                provider,
                model,
                permission_mode,
                is_chief: false,
            })
            .map_err(AppError::bad_request)?;
        let mut out = self.sessions.summary(&meta);
        if let Some(obj) = out.as_object_mut() {
            obj.insert("bridge_token".into(), json!(token));
        }
        Ok(out)
    }

    pub async fn send_message(self: &Arc<Self>, sid: &str, text: &str) -> Result<Value, AppError> {
        let meta = self.sessions.get(sid).ok_or_else(|| AppError::not_found("会话不存在"))?;
        if meta.archived {
            return Err(AppError::bad_request("会话已归档，请先恢复后再发送消息"));
        }
        if text.trim().is_empty() {
            return Err(AppError::bad_request("消息不能为空"));
        }
        if text.len() > 400_000 {
            return Err(AppError::too_large("消息内容过长"));
        }
        let cancel = CancellationToken::new();
        if !self.sessions.try_begin_turn(sid, cancel.clone()) {
            let count = self.sessions.enqueue(sid, text);
            self.bus.publish(json!({"type": "queue.updated", "sid": sid, "count": count}));
            return Ok(json!({"queued": true, "queue": count}));
        }
        let msg = self
            .sessions
            .append_message(sid, "user", text, None, vec![])
            .map_err(AppError::internal)?;
        self.bus.publish(json!({"type": "message.appended", "sid": sid, "message": msg}));
        let app = Arc::clone(self);
        let sid_owned = sid.to_string();
        let text_owned = text.to_string();
        tokio::spawn(async move {
            app.run_turn(sid_owned, text_owned, cancel).await;
        });
        Ok(json!({"queued": false, "message": msg}))
    }

    async fn run_turn(self: Arc<Self>, sid: String, mut prompt: String, cancel: CancellationToken) {
        self.sessions.set_status(&sid, "busy");
        let mut final_status = "idle".to_string();

        loop {
            let result = self.execute_turn(&sid, &prompt, cancel.clone()).await;
            if cancel.is_cancelled() {
                final_status = "idle".into();
                self.bus.publish(json!({"type": "turn.done", "sid": sid, "status": "canceled"}));
                self.sessions.clear_queue(&sid);
                break;
            }
            match result {
                Ok(()) => {
                    self.bus.publish(json!({"type": "turn.done", "sid": sid, "status": "done"}));
                    if let Some(next) = self.sessions.pop_queue(&sid) {
                        self.bus.publish(json!({"type": "queue.updated", "sid": sid, "count": self.sessions.queue_len(&sid)}));
                        if let Ok(msg) = self.sessions.append_message(&sid, "user", &next, None, vec![]) {
                            self.bus.publish(json!({"type": "message.appended", "sid": sid, "message": msg}));
                        }
                        prompt = next;
                        continue;
                    }
                    break;
                }
                Err(err) => {
                    final_status = "error".into();
                    self.bus.publish(json!({"type": "turn.done", "sid": sid, "status": "error", "error": err}));
                    let title = self.sessions.get(&sid).map(|m| m.title).unwrap_or_else(|| sid.clone());
                    self.notifications.push("p1", "会话执行失败", &format!("{title}：{err}"), Some(sid.clone()));
                    if let Some(settings) = self.settings.read().ok().map(|s| s.notify_webhook.clone()) {
                        if !settings.is_empty() {
                            let client = self.http_client.clone();
                            let payload = json!({"app": brand::APP_ID, "level": "p1", "title": "会话执行失败", "sid": sid, "message": err});
                            tokio::spawn(async move {
                                let _ = client.post(settings).json(&payload).send().await;
                            });
                        }
                    }
                    self.sessions.clear_queue(&sid);
                    break;
                }
            }
        }

        self.sessions.end_turn(&sid);
        self.sessions.set_status(&sid, &final_status);
        self.bus.publish(json!({"type": "queue.updated", "sid": sid, "count": 0}));
    }

    async fn execute_turn(
        self: &Arc<Self>,
        sid: &str,
        prompt: &str,
        cancel: CancellationToken,
    ) -> Result<(), String> {
        let meta = self.sessions.get(sid).ok_or_else(|| "会话不存在".to_string())?;
        let settings = self.settings_snapshot();
        let history = self.sessions.history(sid);
        let driver_history: Vec<ChatMsg> = history
            .iter()
            .filter(|m| m.role == "user" || m.role == "assistant")
            .map(|m| ChatMsg { role: m.role.clone(), content: m.content.clone() })
            .collect();
        let provider_cfg = settings.provider(&meta.provider);
        let req = TurnRequest {
            sid: sid.to_string(),
            cwd: PathBuf::from(&meta.cwd),
            prompt: prompt.to_string(),
            model: meta.model.clone(),
            provider_id: meta.provider.clone(),
            provider: provider_cfg,
            permission_mode: meta.permission_mode.clone(),
            native_session_id: meta.native_session_id.clone(),
            history: driver_history,
            claude_bin: settings.claude_bin.clone(),
            codex_bin: settings.codex_bin.clone(),
            cancel: cancel.clone(),
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<DriverEvent>();
        let engine = meta.engine.clone();
        let handle = tokio::spawn(async move { crate::drivers::run_turn(&engine, req, tx).await });

        let mut streamed = String::new();
        let mut reasoning = String::new();
        let mut tool_log: Vec<ToolActivity> = Vec::new();
        let mut appended_assistant = false;
        let mut driver_error: Option<String> = None;

        loop {
            tokio::select! {
                ev = rx.recv() => {
                    match ev {
                        Some(DriverEvent::Delta(text)) => {
                            streamed.push_str(&text);
                            self.bus.publish(json!({"type": "turn.delta", "sid": sid, "text": text}));
                        }
                        Some(DriverEvent::Reasoning(text)) => {
                            reasoning.push_str(&text);
                            self.bus.publish(json!({"type": "turn.reasoning", "sid": sid, "text": text}));
                        }
                        Some(DriverEvent::AssistantMessage(text)) => {
                            let r = if reasoning.trim().is_empty() { None } else { Some(reasoning.clone()) };
                            if let Ok(msg) = self.sessions.append_message(sid, "assistant", &text, r, vec![]) {
                                self.bus.publish(json!({"type": "message.appended", "sid": sid, "message": msg}));
                                appended_assistant = true;
                                reasoning.clear();
                            }
                        }
                        Some(DriverEvent::ToolUse { name, input }) => {
                            self.bus.publish(json!({"type": "turn.tool", "sid": sid, "phase": "start", "name": name, "input": input}));
                            tool_log.push(ToolActivity { name, input, output: String::new() });
                        }
                        Some(DriverEvent::ToolResult { name, output }) => {
                            self.bus.publish(json!({"type": "turn.tool", "sid": sid, "phase": "end", "name": name, "output": output}));
                            if let Some(last) = tool_log.iter_mut().rev().find(|t| t.output.is_empty()) {
                                last.output = output;
                            }
                        }
                        Some(DriverEvent::NativeSession(native)) => {
                            self.sessions.set_native_session(sid, &native);
                        }
                        Some(DriverEvent::Error(msg)) => {
                            if driver_error.is_none() {
                                driver_error = Some(msg);
                            }
                        }
                        None => break,
                    }
                }
                _ = cancel.cancelled() => {
                    // 驱动自身监听取消令牌并尽快结束；这里等同驱动退出后收尾。
                    break;
                }
            }
        }

        let driver_result = handle.await.unwrap_or_else(|e| Err(format!("驱动任务异常：{e}")));
        if !appended_assistant && !streamed.trim().is_empty() {
            let r = if reasoning.trim().is_empty() { None } else { Some(reasoning.clone()) };
            if let Ok(msg) = self.sessions.append_message(sid, "assistant", &streamed, r, tool_log) {
                self.bus.publish(json!({"type": "message.appended", "sid": sid, "message": msg}));
            }
        }
        if cancel.is_cancelled() {
            return Err("__canceled__".into());
        }
        match driver_result {
            Ok(()) => {
                if let Some(err) = driver_error {
                    if !appended_assistant && streamed.is_empty() {
                        return Err(err);
                    }
                }
                Ok(())
            }
            Err(e) => {
                if e == "__canceled__" || e == "已中断" {
                    return Err("__canceled__".into());
                }
                Err(driver_error.unwrap_or(e))
            }
        }
    }

    pub fn interrupt(&self, sid: &str) -> Result<Value, AppError> {
        if self.sessions.get(sid).is_none() {
            return Err(AppError::not_found("会话不存在"));
        }
        self.sessions.cancel_active(sid);
        let cleared = self.sessions.clear_queue(sid);
        self.bus.publish(json!({"type": "queue.updated", "sid": sid, "count": 0}));
        Ok(json!({"ok": true, "cleared_queue": cleared}))
    }

    pub fn ensure_chief(&self) {
        let settings = self.settings_snapshot();
        let claude_bin = crate::drivers::resolve_bin(&settings.claude_bin, "claude");
        let codex_bin = crate::drivers::resolve_bin(&settings.codex_bin, "codex");
        let claude_ok = crate::drivers::which_available(&claude_bin);
        let codex_ok = crate::drivers::which_available(&codex_bin);
        let any_provider = crate::providers::PRESETS.iter().any(|p| {
            let cfg = settings.provider(p.id);
            cfg.enabled && cfg.effective_api_key(p).is_some() && !cfg.effective_base_url(p).is_empty()
        });
        let engine = match settings.default_engine.as_str() {
            "claude" if claude_ok => "claude",
            "codex" if codex_ok => "codex",
            "api" if any_provider => "api",
            _ => {
                if claude_ok { "claude" }
                else if codex_ok { "codex" }
                else if any_provider { "api" }
                else { settings.default_engine.as_str() }
            }
        };
        let provider = if settings.default_provider.is_empty() { "deepseek".to_string() } else { settings.default_provider.clone() };
        let model = if engine == "api" {
            if !settings.default_model.is_empty() {
                settings.default_model.clone()
            } else {
                preset(&provider)
                    .map(|p| settings.provider(&provider).effective_models(p).first().map(|m| m.id.clone()).unwrap_or_default())
                    .unwrap_or_default()
            }
        } else {
            settings.default_model.clone()
        };
        let workspace = self.projects.workspace_dir().to_string_lossy().to_string();
        let project_id = self
            .projects
            .list()
            .into_iter()
            .find(|p| p.is_default)
            .map(|p| p.id)
            .unwrap_or_default();
        self.sessions.ensure_chief(CreateParams {
            title: brand::CHIEF_SESSION_TITLE.to_string(),
            project_id,
            cwd: workspace,
            engine: engine.to_string(),
            provider,
            model,
            permission_mode: settings.default_permission_mode.clone(),
            is_chief: true,
        });
    }

    pub fn spawn_scheduler(self: &Arc<Self>) {
        let app = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(5));
            loop {
                ticker.tick().await;
                let now = now_ts();
                let due = app.scheduled.due_ids(now);
                for id in due {
                    let should_run = {
                        let mut running = app.scheduled_running.lock().unwrap_or_else(|e| e.into_inner());
                        if running.contains(&id) { false } else { running.insert(id.clone()); true }
                    };
                    if !should_run {
                        continue;
                    }
                    let app2 = Arc::clone(&app);
                    tokio::spawn(async move {
                        app2.execute_scheduled(&id).await;
                        let mut running = app2.scheduled_running.lock().unwrap_or_else(|e| e.into_inner());
                        running.remove(&id);
                    });
                }
            }
        });
    }

    pub fn trigger_scheduled(self: &Arc<Self>, id: &str) -> Result<Value, AppError> {
        if self.scheduled.get(id).is_none() {
            return Err(AppError::not_found("定时任务不存在"));
        }
        let app2 = Arc::clone(self);
        let id_owned = id.to_string();
        tokio::spawn(async move {
            app2.execute_scheduled(&id_owned).await;
        });
        Ok(json!({"started": true}))
    }

    async fn execute_scheduled(self: &Arc<Self>, id: &str) {
        let Some(task) = self.scheduled.mark_running(id) else { return };
        let (ok, output) = run_shell(&task.command).await;
        let _ = self.scheduled.mark_finished(id, ok, &output);
        let tail: String = output.chars().rev().take(500).collect::<String>().chars().rev().collect();
        if !ok {
            self.notifications.push(
                "p1",
                &format!("定时任务失败：{}", task.name),
                &format!("退出状态异常。输出尾部：{}", tail),
                task.target_session.clone(),
            );
        } else if task.notify_on_success {
            self.notifications.push(
                "p2",
                &format!("定时任务完成：{}", task.name),
                &format!("输出尾部：{}", tail),
                task.target_session.clone(),
            );
        }
        if let Some(target) = &task.target_session {
            if self.sessions.get(target).is_some() {
                let prompt = if task.wake_prompt.trim().is_empty() {
                    format!("[定时任务 {}] 已执行命令 `{}`，状态：{}。输出尾部：\n{}", task.name, task.command, if ok { "成功" } else { "失败" }, tail)
                } else {
                    format!("[定时任务 {}] {}", task.name, task.wake_prompt)
                };
                let _ = self.send_message(target, &prompt).await;
            }
        }
    }
}
