//! 集成测试：配置校验、HTTP 路由、鉴权、会话、任务、定时任务与静态资源安全。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tower::ServiceExt;

use agent_round_table::app::App;
use agent_round_table::brand;
use agent_round_table::config::Settings;
use agent_round_table::http::build_router;
use agent_round_table::paths::Paths;
use agent_round_table::providers::{mask_key, PRESETS};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("{prefix}-{}-{}-{}", std::process::id(), nanos, n));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn web_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web")
}

fn make_app() -> (Arc<App>, TempDir) {
    let tmp = TempDir::new("agent-round-table-test");
    let paths = Paths::new(tmp.path.join("data"));
    let app = App::new(paths, web_dir(), "test-instance".into(), vec![]);
    (app, tmp)
}

async fn send(
    router: &Router,
    method: Method,
    path: &str,
    csrf: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "127.0.0.1:8779");
    if let Some(token) = csrf {
        builder = builder.header(brand::CSRF_HEADER, token);
    }
    let req = if let Some(b) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let resp = router.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), 8 * 1024 * 1024).await.unwrap();
    let value = serde_json::from_slice::<Value>(&bytes)
        .unwrap_or_else(|_| json!({"raw": String::from_utf8_lossy(&bytes).to_string()}));
    (status, headers, value)
}

async fn get_csrf(router: &Router) -> String {
    let (status, _, v) = send(router, Method::POST, "/api/session", None, None).await;
    assert_eq!(status, StatusCode::OK);
    v["csrf"].as_str().unwrap().to_string()
}

#[test]
fn provider_presets_cover_domestic_platforms() {
    let ids: Vec<&str> = PRESETS.iter().map(|p| p.id).collect();
    for expected in [
        "deepseek", "qwen", "kimi", "zhipu", "doubao", "minimax", "baidu", "hunyuan",
        "spark", "siliconflow", "gemini", "grok", "custom",
    ] {
        assert!(ids.contains(&expected), "缺少平台预设：{expected}");
    }
    assert_eq!(ids.len(), 13);
    for p in PRESETS {
        assert!(!p.name.is_empty());
        if p.id != "custom" {
            assert!(p.base_url.starts_with("https://"), "平台 {} 缺少 https 地址", p.id);
            assert!(!p.models.is_empty(), "平台 {} 缺少预设模型", p.id);
        }
        assert!(!p.env_key.is_empty());
    }
}

#[test]
fn mask_key_hides_secret() {
    assert!(mask_key("").is_empty());
    let masked = mask_key("sk-1234567890abcdef");
    assert!(masked.contains("****"));
    assert!(!masked.contains("1234567890abcdef"));
}

#[test]
fn settings_validation_and_provider_patch() {
    let tmp = TempDir::new("agent-round-table-settings");
    let paths = Paths::new(tmp.path.join("data"));
    std::fs::create_dir_all(&paths.data_dir).unwrap();
    let mut s = Settings::load(&paths);

    // 非法引擎被拒绝
    assert!(s.apply_patch(&json!({"default_engine": "unknown"})).is_err());
    // 合法补丁生效
    s.apply_patch(&json!({"default_engine": "api", "default_provider": "deepseek", "theme": "light"}))
        .unwrap();
    assert_eq!(s.default_engine, "api");
    assert_eq!(s.theme, "light");
    // 未知设置项被拒绝
    assert!(s.apply_patch(&json!({"evil_key": 1})).is_err());

    // 平台配置：Key 落盘但公开视图脱敏
    s.apply_provider_patch(
        "deepseek",
        &json!({
            "api_key": "sk-secret-value-123456",
            "base_url": "https://api.deepseek.com/v1",
            "default_model": "deepseek-chat",
            "models": [{"id": "my-model", "name": "自定义模型"}],
        }),
    )
    .unwrap();
    let view = s.public_view();
    let deepseek = view["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "deepseek")
        .unwrap();
    assert_eq!(deepseek["configured"], json!(true));
    assert!(!view.to_string().contains("sk-secret-value-123456"));
    assert!(deepseek["api_key_masked"].as_str().unwrap().contains("****"));
    assert_eq!(deepseek["custom_models"][0]["id"], json!("my-model"));
    assert!(deepseek["models"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["id"] == "my-model"));

    // 回传掩码值不会覆盖原密钥
    s.apply_provider_patch("deepseek", &json!({"api_key": deepseek["api_key_masked"].clone()}))
        .unwrap();
    assert_eq!(s.provider("deepseek").api_key, "sk-secret-value-123456");

    // 非法 Base URL 被拒绝
    assert!(s
        .apply_provider_patch("deepseek", &json!({"base_url": "ftp://example.com"}))
        .is_err());
    // 未知平台被拒绝
    assert!(s.apply_provider_patch("not-a-provider", &json!({})).is_err());

    // 持久化后重新加载仍保持
    s.save(&paths).unwrap();
    let reloaded = Settings::load(&paths);
    assert_eq!(reloaded.default_engine, "api");
    assert_eq!(reloaded.provider("deepseek").api_key, "sk-secret-value-123456");
}

#[tokio::test]
async fn http_health_and_auth_gate() {
    let (app, _tmp) = make_app();
    let router = build_router(app);

    let (status, headers, health) = send(&router, Method::GET, "/api/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["ok"], json!(true));
    assert_eq!(health["brand"]["zh"], json!("圆桌派"));
    assert_eq!(health["app"], json!("agent-round-table"));
    // 安全响应头
    assert_eq!(headers.get("x-frame-options").unwrap(), "DENY");
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert!(headers.get("content-security-policy").is_some());

    // 非本机 Host 被拒绝
    let req = Request::builder()
        .uri("/api/bootstrap")
        .header(header::HOST, "evil.example.com")
        .body(Body::empty())
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // 缺少 CSRF 令牌被拒绝
    let (status, _, _) = send(&router, Method::GET, "/api/bootstrap", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // 携带 CSRF 令牌可获取引导数据
    let csrf = get_csrf(&router).await;
    let (status, _, boot) = send(&router, Method::GET, "/api/bootstrap", Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(boot["brand"]["zh"], json!("圆桌派"));
    assert!(boot["data_dir"].as_str().unwrap().contains("agent-round-table-test"));
    assert_eq!(boot["agent_packs"].as_array().unwrap().len(), 5);
    assert_eq!(boot["playbooks"].as_array().unwrap().len(), 6);
    assert!(boot["projects"].as_array().unwrap().iter().any(|p| p["is_default"] == json!(true)));
}

#[tokio::test]
async fn http_settings_and_provider_flow() {
    let (app, _tmp) = make_app();
    let router = build_router(app);
    let csrf = get_csrf(&router).await;

    // 非法设置返回 400
    let (status, _, body) = send(
        &router,
        Method::PATCH,
        "/api/settings",
        Some(&csrf),
        Some(json!({"default_engine": "nope"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"]["message"].is_string());

    // 数据目录不能通过设置接口修改
    let (status, _, _) = send(
        &router,
        Method::PATCH,
        "/api/settings",
        Some(&csrf),
        Some(json!({"data_dir": "/etc"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 配置 deepseek
    let (status, _, updated) = send(
        &router,
        Method::PATCH,
        "/api/providers/deepseek",
        Some(&csrf),
        Some(json!({
            "api_key": "sk-test-deepseek-123456",
            "default_model": "deepseek-chat",
            "enabled": true,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["configured"], json!(true));
    assert!(!updated.to_string().contains("sk-test-deepseek-123456"));
    assert!(updated["api_key_masked"].as_str().unwrap().contains("****"));

    // 模型目录包含 deepseek 且已配置
    let (status, _, models) = send(&router, Method::GET, "/api/models", Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
    let ds = models["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "deepseek")
        .unwrap();
    assert_eq!(ds["configured"], json!(true));
    assert!(ds["models"].as_array().unwrap().len() >= 2);

    // 环境就绪检测
    let (status, _, readiness) = send(&router, Method::GET, "/api/env/readiness", Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(readiness["any_provider_ready"], json!(true));
    assert_eq!(readiness["engines"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn http_project_session_lifecycle() {
    let (app, _tmp) = make_app();
    let router = build_router(app);
    let csrf = get_csrf(&router).await;

    let project_dir = TempDir::new("agent-round-table-project");
    let (status, _, created) = send(
        &router,
        Method::POST,
        "/api/projects",
        Some(&csrf),
        Some(json!({"name": "演示项目", "path": project_dir.path.to_string_lossy()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let project_id = created["project"]["id"].as_str().unwrap().to_string();

    // 空标题使用默认值，创建会话
    let (status, _, session) = send(
        &router,
        Method::POST,
        "/api/sessions",
        Some(&csrf),
        Some(json!({
            "project_id": project_id,
            "engine": "api",
            "provider": "deepseek",
            "model": "deepseek-chat",
            "description": "集成测试会话"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let sid = session["id"].as_str().unwrap().to_string();
    assert!(sid.starts_with('s'));
    assert_eq!(session["engine"], json!("api"));
    assert_eq!(session["model"], json!("deepseek-chat"));
    assert!(session.get("bridge_token").is_some());

    // 查询会话详情
    let (status, _, detail) = send(&router, Method::GET, &format!("/api/sessions/{sid}"), Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["session"]["id"], json!(sid));
    assert_eq!(detail["messages"].as_array().unwrap().len(), 0);

    // 修改标题与归档
    let (status, _, patched) = send(
        &router,
        Method::PATCH,
        &format!("/api/sessions/{sid}"),
        Some(&csrf),
        Some(json!({"title": "已改名", "archived": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["session"]["title"], json!("已改名"));
    assert_eq!(patched["session"]["archived"], json!(true));

    // 归档会话不可发消息
    let (status, _, _) = send(
        &router,
        Method::POST,
        &format!("/api/sessions/{sid}/messages"),
        Some(&csrf),
        Some(json!({"text": "你好"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 删除会话
    let (status, _, _) = send(&router, Method::DELETE, &format!("/api/sessions/{sid}"), Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(&router, Method::GET, &format!("/api/sessions/{sid}"), Some(&csrf), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 删除项目
    let (status, _, _) = send(&router, Method::DELETE, &format!("/api/projects/{project_id}"), Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn bridge_channel_is_isolated() {
    let (app, _tmp) = make_app();
    let router = build_router(app);

    // 无桥接头被拒绝
    let (status, _, _) = send(&router, Method::GET, "/api/local/sessions", None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 带桥接头可列出会话
    let req = Request::builder()
        .uri("/api/local/sessions")
        .header(header::HOST, "127.0.0.1:8779")
        .header(brand::BRIDGE_HEADER, "1")
        .body(Body::empty())
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 桥接创建会话：绕过权限的权限模式被拒绝
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/local/sessions")
        .header(header::HOST, "127.0.0.1:8779")
        .header(brand::BRIDGE_HEADER, "1")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"title": "桥接会话", "cwd": std::env::temp_dir().to_string_lossy(), "permission_mode": "bypassPermissions"})
                .to_string(),
        ))
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // 默认权限模式可以创建
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/local/sessions")
        .header(header::HOST, "127.0.0.1:8779")
        .header(brand::BRIDGE_HEADER, "1")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"title": "桥接会话", "cwd": std::env::temp_dir().to_string_lossy()}).to_string(),
        ))
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // 桥接通道不能访问人类接口
    let req = Request::builder()
        .uri("/api/settings")
        .header(header::HOST, "127.0.0.1:8779")
        .header(brand::BRIDGE_HEADER, "1")
        .body(Body::empty())
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn notifications_missions_scheduled_and_packs() {
    let (app, _tmp) = make_app();
    let router = build_router(app);
    let csrf = get_csrf(&router).await;

    // 通知
    let (status, _, _) = send(&router, Method::POST, "/api/notifications/test", Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, list) = send(&router, Method::GET, "/api/notifications", Some(&csrf), None).await;
    assert!(list["unread"].as_u64().unwrap() >= 1);
    let (status, _, _) = send(&router, Method::POST, "/api/notifications/read", Some(&csrf), Some(json!({"ids": ["all"]}))).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, list) = send(&router, Method::GET, "/api/notifications", Some(&csrf), None).await;
    assert_eq!(list["unread"], json!(0));
    let (status, _, _) = send(&router, Method::POST, "/api/notifications/clear-read", Some(&csrf), Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);

    // Mission
    let (status, _, mission) = send(
        &router,
        Method::POST,
        "/api/missions",
        Some(&csrf),
        Some(json!({"title": "重构接口", "goal": "补齐测试", "status": "planning"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let mid = mission["mission"]["id"].as_str().unwrap().to_string();
    let (status, _, patched) = send(
        &router,
        Method::PATCH,
        &format!("/api/missions/{mid}"),
        Some(&csrf),
        Some(json!({"status": "in_progress", "note": "第一步完成"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let patched = &patched["mission"];
    assert_eq!(patched["status"], json!("in_progress"));
    assert_eq!(patched["progress"].as_u64().unwrap(), 40);
    assert!(patched["notes"][0].as_str().unwrap().contains("第一步完成"));
    let (_, _, insights) = send(&router, Method::GET, "/api/missions/insights", Some(&csrf), None).await;
    assert_eq!(insights["total"], json!(1));
    assert_eq!(insights["active"], json!(1));
    // 非法状态被拒绝
    let (status, _, _) = send(
        &router,
        Method::PATCH,
        &format!("/api/missions/{mid}"),
        Some(&csrf),
        Some(json!({"status": "bogus"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send(&router, Method::DELETE, &format!("/api/missions/{mid}"), Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);

    // 定时任务
    let (status, _, task) = send(
        &router,
        Method::POST,
        "/api/scheduled-tasks",
        Some(&csrf),
        Some(json!({"name": "巡检", "command": "echo ok", "interval_minutes": 30})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let tid = task["task"]["id"].as_str().unwrap().to_string();
    let (status, _, patched) = send(
        &router,
        Method::PATCH,
        &format!("/api/scheduled-tasks/{tid}"),
        Some(&csrf),
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["task"]["enabled"], json!(false));
    // 非法间隔被拒绝
    let (status, _, _) = send(
        &router,
        Method::POST,
        "/api/scheduled-tasks",
        Some(&csrf),
        Some(json!({"name": "坏任务", "command": "echo", "interval_minutes": 0})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send(&router, Method::DELETE, &format!("/api/scheduled-tasks/{tid}"), Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);

    // 专员包（只读预览，不触碰用户主目录）
    let (_, _, packs) = send(&router, Method::GET, "/api/agent-packs", Some(&csrf), None).await;
    assert_eq!(packs["packs"].as_array().unwrap().len(), 5);
    let (status, _, preview) = send(&router, Method::GET, "/api/agent-packs/rd/preview", Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(preview["roles"].as_array().unwrap().len() >= 5);
    let (status, _, _) = send(&router, Method::GET, "/api/agent-packs/not-exist/preview", Some(&csrf), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 蓝图
    let (_, _, playbooks) = send(&router, Method::GET, "/api/playbooks", Some(&csrf), None).await;
    assert_eq!(playbooks["playbooks"].as_array().unwrap().len(), 6);
    let (status, _, rd) = send(&router, Method::GET, "/api/playbooks/rd", Some(&csrf), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(rd["content"].as_str().unwrap().contains("研发"));
    let (status, _, _) = send(&router, Method::GET, "/api/playbooks/nope", Some(&csrf), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn static_files_serve_index_and_block_traversal() {
    let (app, _tmp) = make_app();
    let router = build_router(app);

    // 首页可访问
    let req = Request::builder()
        .uri("/")
        .header(header::HOST, "127.0.0.1:8779")
        .body(Body::empty())
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 2 * 1024 * 1024).await.unwrap();
    let html = String::from_utf8_lossy(&bytes);
    assert!(html.contains("圆桌派"));
    assert!(html.contains("assets/js/app.js"));

    // 编码路径穿越被拒绝
    for path in ["/%2e%2e/Cargo.toml", "/..%2fCargo.toml", "/assets/../../Cargo.toml"] {
        let req = Request::builder()
            .uri(path)
            .header(header::HOST, "127.0.0.1:8779")
            .body(Body::empty())
            .unwrap();
        let resp = router.clone().oneshot(req).await.unwrap();
        assert_ne!(resp.status(), StatusCode::OK, "路径穿越未被拦截：{path}");
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("[package]"));
    }

    // 静态 JS 可访问且带正确 MIME
    let req = Request::builder()
        .uri("/assets/js/app.js")
        .header(header::HOST, "127.0.0.1:8779")
        .body(Body::empty())
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap().to_string();
    assert!(ct.contains("javascript"), "MIME 类型异常：{ct}");
}
