//! HTTP 层：路由、鉴权中间件、SSE 事件流、静态资源。

pub mod static_files;

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use futures_util::stream;
use serde_json::{json, Value};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt as _;

use crate::app::App;
use crate::brand;
use crate::error::AppError;
use crate::services::agents::AgentStore;
use crate::services::{env, git, playbooks};

pub fn build_router(app: Arc<App>) -> Router {
    let public = Router::new()
        .route("/api/health", get(health))
        .route("/api/session", post(session_bootstrap));

    let bridge = Router::new()
        .route("/api/local/sessions", get(local_sessions).post(local_sessions_create))
        .route("/api/local/sessions/{sid}/peek", get(local_session_peek))
        .route("/api/local/sessions/{sid}/deliver", post(local_session_deliver))
        .route_layer(middleware::from_fn_with_state(app.clone(), bridge_auth));

    let human = Router::new()
        .route("/api/bootstrap", get(bootstrap))
        .route("/api/models", get(models_catalog))
        .route("/api/settings", get(settings_get).patch(settings_patch))
        .route("/api/providers", get(providers_list))
        .route("/api/providers/{pid}", patch(provider_patch))
        .route("/api/providers/{pid}/test", post(provider_test))
        .route("/api/projects", get(projects_list).post(projects_add))
        .route("/api/projects/{pid}", delete(projects_delete))
        .route("/api/projects/{pid}/git/status", get(project_git_status))
        .route("/api/projects/{pid}/git/diff", get(project_git_diff))
        .route("/api/projects/{pid}/git/tree", get(project_git_tree))
        .route("/api/projects/{pid}/git/file", get(project_git_file))
        .route("/api/sessions", get(sessions_list).post(sessions_create))
        .route(
            "/api/sessions/{sid}",
            get(session_get).patch(session_patch).delete(session_delete),
        )
        .route("/api/sessions/{sid}/history", get(session_history))
        .route("/api/sessions/{sid}/messages", post(session_messages))
        .route("/api/sessions/{sid}/interrupt", post(session_interrupt))
        .route("/api/sessions/{sid}/clear", post(session_clear))
        .route("/api/sessions/{sid}/compact", post(session_compact))
        .route("/api/sessions/{sid}/queue/clear", post(session_queue_clear))
        .route("/api/sessions/{sid}/peek", get(session_peek))
        .route("/api/skills", get(skills_list))
        .route("/api/skills/external", get(skills_external))
        .route("/api/skills/bridge/sync", post(skills_bridge_sync))
        .route("/api/skills/bridge/unsync", post(skills_bridge_unsync))
        .route("/api/agent-packs", get(agent_packs_list))
        .route("/api/agent-packs/{pid}/preview", get(agent_pack_preview))
        .route("/api/agent-packs/{pid}/install", post(agent_pack_install))
        .route("/api/agent-packs/{pid}/uninstall", post(agent_pack_uninstall))
        .route("/api/agents", get(agents_list))
        .route("/api/playbooks", get(playbooks_list))
        .route("/api/playbooks/{pid}", get(playbooks_get))
        .route("/api/notifications", get(notifications_list))
        .route("/api/notifications/read", post(notifications_read))
        .route("/api/notifications/clear-read", post(notifications_clear_read))
        .route("/api/notifications/test", post(notifications_test))
        .route("/api/missions", get(missions_list).post(missions_create))
        .route("/api/missions/insights", get(missions_insights))
        .route("/api/missions/{mid}", patch(missions_patch).delete(missions_delete))
        .route("/api/scheduled-tasks", get(scheduled_list).post(scheduled_create))
        .route(
            "/api/scheduled-tasks/{tid}",
            patch(scheduled_patch).delete(scheduled_delete),
        )
        .route("/api/scheduled-tasks/{tid}/run", post(scheduled_run))
        .route("/api/env/readiness", get(env_readiness))
        .route("/api/env/reprobe", post(env_readiness))
        .route("/api/system/status", get(system_status))
        .route("/api/chief/restore", post(chief_restore))
        .route("/api/events", get(events_stream))
        .route_layer(middleware::from_fn_with_state(app.clone(), human_auth));

    Router::new()
        .merge(public)
        .merge(bridge)
        .merge(human)
        .fallback(static_files::static_handler)
        .layer(middleware::from_fn(security_headers))
        .layer(axum::extract::DefaultBodyLimit::max(4 * 1024 * 1024))
        .with_state(app)
}

// ---------------------------------------------------------------- 中间件

async fn human_auth(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok());
    if !app.auth.host_allowed(host) {
        return AppError::forbidden("host_not_allowed", "Host 不在本机访问白名单内").into_response();
    }
    let path = req.uri().path();
    let method = req.method().clone();
    let exempt = method == Method::GET && path == "/api/skills";
    if !exempt {
        let csrf = req
            .headers()
            .get(brand::CSRF_HEADER)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !app.auth.verify_csrf(csrf) {
            return AppError::unauthorized("缺少或无效的页面会话令牌，请刷新页面重新建立会话").into_response();
        }
    }
    next.run(req).await
}

async fn bridge_auth(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok());
    if !app.auth.host_allowed(host) {
        return AppError::forbidden("host_not_allowed", "Host 不在本机访问白名单内").into_response();
    }
    let bridge = req
        .headers()
        .get(brand::BRIDGE_HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if bridge != "1" {
        return AppError::forbidden("forbidden_channel", "本机桥接通道需要 X-Agent-Round-Table-Bridge 请求头").into_response();
    }
    next.run(req).await
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; connect-src 'self'; script-src 'self'",
        ),
    );
    resp
}

// ---------------------------------------------------------------- 公共接口

async fn health(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({
        "ok": true,
        "app": brand::APP_ID,
        "version": brand::VERSION,
        "instance_id": app.instance_id,
        "brand": brand::public_brand(),
    }))
}

async fn session_bootstrap(State(app): State<Arc<App>>, headers: axum::http::HeaderMap) -> Result<Json<Value>, AppError> {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    if !app.auth.host_allowed(host) {
        return Err(AppError::forbidden("host_not_allowed", "Host 不在本机访问白名单内"));
    }
    let (_token, csrf) = app.auth.issue();
    Ok(Json(app.auth.public_payload(&csrf)))
}

// ---------------------------------------------------------------- 引导与设置

async fn bootstrap(State(app): State<Arc<App>>) -> Json<Value> {
    let settings = app.settings_snapshot();
    let readiness = env::readiness(&settings);
    Json(json!({
        "brand": brand::public_brand(),
        "instance_id": app.instance_id,
        "data_dir": app.paths.data_dir.to_string_lossy(),
        "settings": settings.public_view(),
        "models": app.models_catalog(),
        "sessions": app.sessions.summaries(),
        "projects": app.projects.public_list(),
        "notifications": app.notifications.view(100),
        "missions": app.missions.list(),
        "missions_insights": app.missions.insights(),
        "scheduled": app.scheduled.list(),
        "agent_packs": app.agents.list_packs(),
        "installed_roles": app.agents.list_installed_roles(),
        "skills": app.skills.scan(),
        "bridged_skills": app.skills.bridged(),
        "playbooks": playbooks::list(),
        "readiness": readiness,
        "system": env::system_status(app.start_time),
    }))
}

async fn models_catalog(State(app): State<Arc<App>>) -> Json<Value> {
    Json(app.models_catalog())
}

async fn settings_get(State(app): State<Arc<App>>) -> Json<Value> {
    Json(app.settings_snapshot().public_view())
}

async fn settings_patch(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Result<Json<Value>, AppError> {
    Ok(Json(app.update_settings(&body)?))
}

async fn providers_list(State(app): State<Arc<App>>) -> Json<Value> {
    let view = app.settings_snapshot().public_view();
    Json(json!({"providers": view.get("providers").cloned().unwrap_or(json!([]))}))
}

async fn provider_patch(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(app.update_provider(&pid, &body)?))
}

async fn provider_test(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(app.probe_provider(&pid).await?))
}

// ---------------------------------------------------------------- 项目与 Git

async fn projects_list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"projects": app.projects.public_list()}))
}

async fn projects_add(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let path = body.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
    if path.is_empty() {
        return Err(AppError::bad_request("请填写项目目录"));
    }
    let p = app.projects.add(name, path).map_err(AppError::bad_request)?;
    Ok((StatusCode::CREATED, Json(json!({"project": p}))))
}

async fn projects_delete(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
) -> Result<Json<Value>, AppError> {
    let removed = app.projects.delete(&pid).map_err(AppError::bad_request)?;
    if !removed {
        return Err(AppError::not_found("项目不存在"));
    }
    Ok(Json(json!({"ok": true})))
}

fn project_cwd(app: &App, pid: &str) -> Result<std::path::PathBuf, AppError> {
    app.projects
        .get(pid)
        .map(|p| std::path::PathBuf::from(p.path))
        .ok_or_else(|| AppError::not_found("项目不存在"))
}

async fn project_git_status(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
) -> Result<Json<Value>, AppError> {
    let cwd = project_cwd(&app, &pid)?;
    let v = git::status(&cwd).await.map_err(|e| AppError::bad_request(e))?;
    Ok(Json(v))
}

async fn project_git_diff(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<Value>, AppError> {
    let cwd = project_cwd(&app, &pid)?;
    let rel = q.get("path").map(|s| s.as_str());
    let v = git::diff(&cwd, rel).await.map_err(|e| AppError::bad_request(e))?;
    Ok(Json(v))
}

async fn project_git_tree(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
) -> Result<Json<Value>, AppError> {
    let cwd = project_cwd(&app, &pid)?;
    let v = git::tree(&cwd).await.map_err(|e| AppError::bad_request(e))?;
    Ok(Json(v))
}

async fn project_git_file(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<Value>, AppError> {
    let cwd = project_cwd(&app, &pid)?;
    let rel = q.get("path").ok_or_else(|| AppError::bad_request("缺少 path 参数"))?;
    let v = git::file(&cwd, rel).await.map_err(|e| AppError::bad_request(e))?;
    Ok(Json(v))
}

// ---------------------------------------------------------------- 会话

async fn sessions_list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"sessions": app.sessions.summaries()}))
}

async fn sessions_create(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let out = app.create_session(&body, false)?;
    if let Some(prompt) = body.get("message").or_else(|| body.get("prompt")).and_then(|v| v.as_str()) {
        if !prompt.trim().is_empty() {
            let sid = out.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let _ = app.send_message(&sid, prompt).await;
        }
    }
    Ok((StatusCode::CREATED, Json(out)))
}

async fn session_get(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
) -> Result<Json<Value>, AppError> {
    let meta = app.sessions.get(&sid).ok_or_else(|| AppError::not_found("会话不存在"))?;
    Ok(Json(json!({
        "session": app.sessions.summary(&meta),
        "messages": app.sessions.history(&sid),
    })))
}

async fn session_patch(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let meta = app.sessions.patch(&sid, &body).map_err(|e| {
        if e == "会话不存在" { AppError::not_found(e) } else { AppError::bad_request(e) }
    })?;
    Ok(Json(json!({"session": app.sessions.summary(&meta)})))
}

async fn session_delete(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
) -> Result<Json<Value>, AppError> {
    if !app.sessions.delete(&sid) {
        return Err(AppError::not_found("会话不存在"));
    }
    Ok(Json(json!({"ok": true})))
}

async fn session_history(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
) -> Result<Json<Value>, AppError> {
    if app.sessions.get(&sid).is_none() {
        return Err(AppError::not_found("会话不存在"));
    }
    Ok(Json(json!({"sid": sid, "messages": app.sessions.history(&sid)})))
}

async fn session_messages(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let text = body
        .get("text")
        .or_else(|| body.get("message"))
        .or_else(|| body.get("content"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::bad_request("缺少消息内容 text"))?;
    Ok(Json(app.send_message(&sid, text).await?))
}

async fn session_interrupt(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(app.interrupt(&sid)?))
}

async fn session_clear(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
) -> Result<Json<Value>, AppError> {
    if app.sessions.get(&sid).is_none() {
        return Err(AppError::not_found("会话不存在"));
    }
    app.sessions.clear_history(&sid);
    app.sessions.clear_native_session(&sid);
    let msg = app.sessions.append_message(&sid, "system", "上下文已清空。", None, vec![]).map_err(AppError::internal)?;
    app.bus.publish(json!({"type": "session.cleared", "sid": sid}));
    app.bus.publish(json!({"type": "message.appended", "sid": sid, "message": msg}));
    Ok(Json(json!({"ok": true})))
}

async fn session_compact(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
) -> Result<Json<Value>, AppError> {
    if app.sessions.get(&sid).is_none() {
        return Err(AppError::not_found("会话不存在"));
    }
    app.sessions.clear_native_session(&sid);
    let msg = app
        .sessions
        .append_message(&sid, "system", "已压缩上下文：下一轮将开启新的原生会话，历史记录仍保留在当前会话中。", None, vec![])
        .map_err(AppError::internal)?;
    app.bus.publish(json!({"type": "message.appended", "sid": sid, "message": msg}));
    Ok(Json(json!({"ok": true})))
}

async fn session_queue_clear(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
) -> Result<Json<Value>, AppError> {
    if app.sessions.get(&sid).is_none() {
        return Err(AppError::not_found("会话不存在"));
    }
    let cleared = app.sessions.clear_queue(&sid);
    app.bus.publish(json!({"type": "queue.updated", "sid": sid, "count": 0}));
    Ok(Json(json!({"ok": true, "cleared": cleared})))
}

async fn session_peek(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<Value>, AppError> {
    let limit = q.get("limit").and_then(|v| v.parse::<usize>().ok()).unwrap_or(20).clamp(1, 200);
    app.sessions.peek(&sid, limit).ok_or_else(|| AppError::not_found("会话不存在")).map(Json)
}

// ---------------------------------------------------------------- 技能

async fn skills_list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"skills": app.skills.scan()}))
}

async fn skills_external(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"skills": app.skills.scan(), "bridged": app.skills.bridged()}))
}

fn parse_names(body: &Value) -> Result<Vec<String>, AppError> {
    let arr = body
        .get("names")
        .and_then(|v| v.as_array())
        .ok_or_else(|| AppError::bad_request("缺少 names 数组"))?;
    let mut out = Vec::new();
    for item in arr {
        let s = item.as_str().ok_or_else(|| AppError::bad_request("names 元素必须是字符串"))?;
        if s.len() > 128 || s.contains('/') || s.contains('\\') || s.contains("..") {
            return Err(AppError::bad_request("技能名称非法"));
        }
        out.push(s.to_string());
    }
    Ok(out)
}

async fn skills_bridge_sync(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let names = parse_names(&body)?;
    let result = app.skills.sync(&names).map_err(AppError::internal)?;
    Ok(Json(result))
}

async fn skills_bridge_unsync(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let names = parse_names(&body)?;
    Ok(Json(app.skills.unsync(&names)))
}

// ---------------------------------------------------------------- 专员包

async fn agent_packs_list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"packs": app.agents.list_packs(), "installed_roles": app.agents.list_installed_roles()}))
}

fn pack_error(e: String) -> AppError {
    if e.starts_with("未知专员包") {
        AppError::not_found(e)
    } else {
        AppError::bad_request(e)
    }
}

async fn agent_pack_preview(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
) -> Result<Json<Value>, AppError> {
    app.agents.preview_pack(&pid).map(Json).map_err(pack_error)
}

async fn agent_pack_install(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
) -> Result<Json<Value>, AppError> {
    let out = app.agents.install_pack(&pid).map_err(pack_error)?;
    app.bus.publish(json!({"type": "agent_packs.updated"}));
    Ok(Json(out))
}

async fn agent_pack_uninstall(
    State(app): State<Arc<App>>,
    Path(pid): Path<String>,
) -> Result<Json<Value>, AppError> {
    let out = app.agents.uninstall_pack(&pid).map_err(pack_error)?;
    app.bus.publish(json!({"type": "agent_packs.updated"}));
    Ok(Json(out))
}

async fn agents_list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"agents": AgentStore::list_installed_roles(&app.agents)}))
}

// ---------------------------------------------------------------- 蓝图

async fn playbooks_list() -> Json<Value> {
    Json(json!({"playbooks": playbooks::list()}))
}

async fn playbooks_get(Path(pid): Path<String>) -> Result<Json<Value>, AppError> {
    playbooks::get(&pid).map(Json).ok_or_else(|| AppError::not_found("蓝图不存在"))
}

// ---------------------------------------------------------------- 通知中心

async fn notifications_list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(app.notifications.view(200))
}

async fn notifications_read(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Json<Value> {
    let ids: Vec<String> = body
        .get("ids")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let changed = app.notifications.mark_read(&ids);
    Json(json!({"ok": true, "changed": changed, "unread": app.notifications.unread_count()}))
}

async fn notifications_clear_read(State(app): State<Arc<App>>) -> Json<Value> {
    let removed = app.notifications.clear_read();
    Json(json!({"ok": true, "removed": removed}))
}

async fn notifications_test(State(app): State<Arc<App>>) -> Json<Value> {
    let n = app.notifications.push("p2", "测试通知", "这是一条来自圆桌派通知中心的测试消息。", None);
    Json(json!({"ok": true, "notification": n}))
}

// ---------------------------------------------------------------- Missions

async fn missions_list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"missions": app.missions.list(), "insights": app.missions.insights()}))
}

async fn missions_insights(State(app): State<Arc<App>>) -> Json<Value> {
    Json(app.missions.insights())
}

async fn missions_create(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let m = app.missions.create(&body).map_err(AppError::bad_request)?;
    Ok((StatusCode::CREATED, Json(json!({"mission": m}))))
}

async fn missions_patch(
    State(app): State<Arc<App>>,
    Path(mid): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let m = app.missions.patch(&mid, &body).map_err(|e| {
        if e == "任务不存在" { AppError::not_found(e) } else { AppError::bad_request(e) }
    })?;
    Ok(Json(json!({"mission": m})))
}

async fn missions_delete(
    State(app): State<Arc<App>>,
    Path(mid): Path<String>,
) -> Result<Json<Value>, AppError> {
    if !app.missions.delete(&mid) {
        return Err(AppError::not_found("任务不存在"));
    }
    Ok(Json(json!({"ok": true})))
}

// ---------------------------------------------------------------- 定时任务

async fn scheduled_list(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"tasks": app.scheduled.list()}))
}

async fn scheduled_create(
    State(app): State<Arc<App>>,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let t = app.scheduled.create(&body).map_err(AppError::bad_request)?;
    Ok((StatusCode::CREATED, Json(json!({"task": t}))))
}

async fn scheduled_patch(
    State(app): State<Arc<App>>,
    Path(tid): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let t = app.scheduled.patch(&tid, &body).map_err(|e| {
        if e == "定时任务不存在" { AppError::not_found(e) } else { AppError::bad_request(e) }
    })?;
    Ok(Json(json!({"task": t})))
}

async fn scheduled_delete(
    State(app): State<Arc<App>>,
    Path(tid): Path<String>,
) -> Result<Json<Value>, AppError> {
    if !app.scheduled.delete(&tid) {
        return Err(AppError::not_found("定时任务不存在"));
    }
    Ok(Json(json!({"ok": true})))
}

async fn scheduled_run(
    State(app): State<Arc<App>>,
    Path(tid): Path<String>,
) -> Result<Json<Value>, AppError> {
    Ok(Json(app.trigger_scheduled(&tid)?))
}

// ---------------------------------------------------------------- 环境 / 系统

async fn env_readiness(State(app): State<Arc<App>>) -> Json<Value> {
    Json(env::readiness(&app.settings_snapshot()))
}

async fn system_status(State(app): State<Arc<App>>) -> Json<Value> {
    Json(env::system_status(app.start_time))
}

async fn chief_restore(State(app): State<Arc<App>>) -> Json<Value> {
    app.ensure_chief();
    Json(json!({"ok": true, "sessions": app.sessions.summaries()}))
}

// ---------------------------------------------------------------- SSE

async fn events_stream(State(app): State<Arc<App>>) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let rx = app.bus.subscribe();
    let hello = stream::once(async {
        Ok::<Event, Infallible>(Event::default().data(json!({"type": "hello", "app": brand::APP_ID}).to_string()))
    });
    let live = BroadcastStream::new(rx).filter_map(|item| match item {
        Ok(value) => Some(Ok(Event::default().data(value.to_string()))),
        Err(_) => None,
    });
    let merged = futures_util::StreamExt::chain(hello, live);
    Sse::new(merged).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("keep-alive"))
}

// ---------------------------------------------------------------- 本机桥接
// 本机桥接通道只开放 4 条非审批协作接口：列表 / 查看 / 投递 / 新建。

async fn local_sessions(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"sessions": app.sessions.summaries()}))
}

async fn local_session_peek(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<Value>, AppError> {
    let limit = q.get("limit").and_then(|v| v.parse::<usize>().ok()).unwrap_or(15).clamp(1, 100);
    app.sessions.peek(&sid, limit).ok_or_else(|| AppError::not_found("会话不存在")).map(Json)
}

async fn local_session_deliver(
    State(app): State<Arc<App>>,
    Path(sid): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let text = body
        .get("text")
        .or_else(|| body.get("message"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::bad_request("缺少消息内容 text"))?
        .to_string();
    let sender = body.get("from").and_then(|v| v.as_str()).unwrap_or("");
    let text = if sender.is_empty() { text } else { format!("[来自 {sender}] {text}") };
    let out = app.send_message(&sid, &text).await?;
    Ok(Json(out))
}

async fn local_sessions_create(
    State(app): State<Arc<App>>,
    Json(mut body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let prompt = body
        .get("message")
        .or_else(|| body.get("prompt"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(obj) = body.as_object_mut() {
        obj.remove("message");
        obj.remove("prompt");
    }
    let out = app.create_session(&body, true)?;
    if let Some(text) = prompt {
        if !text.trim().is_empty() {
            let sid = out.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let _ = app.send_message(&sid, &text).await;
        }
    }
    Ok((StatusCode::CREATED, Json(out)))
}

