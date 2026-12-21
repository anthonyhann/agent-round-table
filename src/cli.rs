//! 命令行入口：serve / doctor / providers / pack / sessions / send / peek / new / watch。

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use serde_json::{json, Value};

use crate::app::App;
use crate::brand;
use crate::paths::{default_data_dir, Paths};
use crate::services::agents::AgentStore;
use crate::services::env;
use crate::store::ensure_dir;

struct Args {
    cmd: String,
    flags: Vec<(String, Option<String>)>,
    positional: Vec<String>,
}

fn parse_args(argv: Vec<String>) -> Args {
    let mut cmd = String::new();
    let mut flags: Vec<(String, Option<String>)> = Vec::new();
    let mut positional = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if a.starts_with("--") {
            let key = a.trim_start_matches("--").to_string();
            if let Some((k, v)) = key.split_once('=') {
                flags.push((k.to_string(), Some(v.to_string())));
            } else {
                let next_val = argv.get(i + 1).filter(|n| !n.starts_with('-')).cloned();
                // 布尔型参数不吞掉下一个位置参数：仅对已知取值参数消费下一个 token
                let takes_value = matches!(
                    key.as_str(),
                    "port" | "host" | "data-dir" | "allow-host" | "web-dir" | "instance-id" | "project" | "title" | "engine" | "model" | "provider" | "permission" | "from" | "timeout" | "limit" | "base"
                );
                if takes_value {
                    flags.push((key, next_val));
                    if argv.get(i + 1).map(|s| !s.starts_with('-')).unwrap_or(false) {
                        i += 1;
                    }
                } else {
                    flags.push((key, None));
                }
            }
        } else if cmd.is_empty() {
            cmd = a.clone();
        } else {
            positional.push(a.clone());
        }
        i += 1;
    }
    Args { cmd, flags, positional }
}

impl Args {
    fn flag(&self, name: &str) -> Option<&str> {
        self.flags.iter().find(|(k, _)| k == name).and_then(|(_, v)| v.as_deref())
    }
    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == name)
    }
    fn data_paths(&self) -> Paths {
        let dir = self
            .flag("data-dir")
            .map(PathBuf::from)
            .unwrap_or_else(default_data_dir);
        let _ = ensure_dir(&dir);
        Paths::new(dir)
    }
}

pub async fn run(argv: Vec<String>) -> ExitCode {
    let args = parse_args(argv);
    match args.cmd.as_str() {
        "" | "help" | "--help" | "-h" => {
            print_help();
            ExitCode::SUCCESS
        }
        "version" | "--version" | "-V" => {
            println!("{} ({}) v{}", brand::BRAND_ZH, brand::BRAND_NAME, brand::VERSION);
            ExitCode::SUCCESS
        }
        "serve" | "start" | "server" => match serve(&args).await {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("启动失败：{e}");
                ExitCode::from(1)
            }
        },
        "doctor" => {
            let paths = args.data_paths();
            let settings = crate::config::Settings::load(&paths);
            let report = env::readiness(&settings);
            if args.has("json") {
                println!("{}", serde_json::to_string_pretty(&json!({
                    "brand": brand::public_brand(),
                    "data_dir": paths.data_dir.to_string_lossy(),
                    "readiness": report,
                })).unwrap_or_default());
            } else {
                println!("{} ({}) v{} 诊断", brand::BRAND_ZH, brand::BRAND_NAME, brand::VERSION);
                println!("数据目录：{}", paths.data_dir.display());
                if let Some(engines) = report.get("engines").and_then(|v| v.as_array()) {
                    for e in engines {
                        let ok = e.get("available").and_then(|v| v.as_bool()).unwrap_or(false);
                        println!(
                            "  {} {} ({})",
                            if ok { "✓" } else { "✗" },
                            e.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                            e.get("binary").and_then(|v| v.as_str()).unwrap_or("")
                        );
                    }
                }
                if let Some(providers) = report.get("providers").and_then(|v| v.as_array()) {
                    for p in providers {
                        let ready = p.get("ready").and_then(|v| v.as_bool()).unwrap_or(false);
                        if ready {
                            println!("  ✓ {}（已配置）", p.get("name").and_then(|v| v.as_str()).unwrap_or(""));
                        }
                    }
                }
                println!("已配置平台：{}", report.get("any_provider_ready").and_then(|v| v.as_bool()).unwrap_or(false));
            }
            ExitCode::SUCCESS
        }
        "providers" => {
            let paths = args.data_paths();
            let settings = crate::config::Settings::load(&paths);
            for p in crate::providers::PRESETS {
                let cfg = settings.provider(p.id);
                let ready = cfg.effective_api_key(p).is_some() && !cfg.effective_base_url(p).is_empty();
                println!(
                    "{:<14} {:<22} {} ({})",
                    p.id,
                    p.name,
                    if ready { "✓ 已配置" } else { "未配置" },
                    cfg.effective_base_url(p)
                );
                for m in cfg.effective_models(p) {
                    println!("    - {:<36} {}", m.id, m.name);
                }
            }
            ExitCode::SUCCESS
        }
        "pack" => {
            let paths = args.data_paths();
            let store = AgentStore::load(&paths);
            let sub = args.positional.first().map(|s| s.as_str()).unwrap_or("list");
            let result = match sub {
                "list" => Ok(json!({"packs": store.list_packs()})),
                "preview" => args
                    .positional
                    .get(1)
                    .ok_or("用法：agent-round-table pack preview <pack_id>".to_string())
                    .and_then(|id| store.preview_pack(id)),
                "install" => args
                    .positional
                    .get(1)
                    .ok_or("用法：agent-round-table pack install <pack_id>".to_string())
                    .and_then(|id| store.install_pack(id)),
                "uninstall" => args
                    .positional
                    .get(1)
                    .ok_or("用法：agent-round-table pack uninstall <pack_id>".to_string())
                    .and_then(|id| store.uninstall_pack(id)),
                other => Err(format!("未知 pack 子命令：{other}")),
            };
            match result {
                Ok(v) => {
                    println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("错误：{e}");
                    ExitCode::from(1)
                }
            }
        }
        "sessions" | "ls" => {
            let base = discover_base(&args);
            cli_http(&args, |c| async move {
            let v: Value = http_get(&c, &format!("{base}/api/local/sessions")).await?;
            let sessions = v.get("sessions").and_then(|s| s.as_array()).cloned().unwrap_or_default();
            if sessions.is_empty() {
                println!("（暂无会话）");
            }
            for s in sessions {
                println!(
                    "{}  {:<8} {:<8} {}  {}",
                    s.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                    s.get("status").and_then(|v| v.as_str()).unwrap_or(""),
                    s.get("engine").and_then(|v| v.as_str()).unwrap_or(""),
                    s.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                    s.get("queue").and_then(|v| v.as_u64()).map(|q| if q > 0 { format!("[排队 {q}]") } else { String::new() }).unwrap_or_default()
                );
            }
            Ok(())
        })
        .await
        }
        "peek" => {
            let target = args.positional.first().cloned().unwrap_or_else(|| "self".into());
            let limit = args.flag("limit").and_then(|v| v.parse::<usize>().ok()).unwrap_or(15);
            let base = discover_base(&args);
            cli_http(&args, |c| async move {
                let sid = resolve_target(&c, &base, &target).await?;
                let v: Value = http_get(&c, &format!("{base}/api/local/sessions/{sid}/peek?limit={limit}")).await?;
                if let Some(msgs) = v.get("messages").and_then(|m| m.as_array()) {
                    for m in msgs {
                        println!(
                            "[{}] {}: {}",
                            m.get("ts").and_then(|t| t.as_i64()).unwrap_or(0),
                            m.get("role").and_then(|r| r.as_str()).unwrap_or(""),
                            m.get("content").and_then(|c| c.as_str()).unwrap_or("")
                        );
                    }
                }
                Ok(())
            })
            .await
        }
        "new" => {
            let prompt = args.positional.join(" ");
            let title = args.flag("title").unwrap_or("新会话").to_string();
            let engine = args.flag("engine").map(|s| s.to_string());
            let model = args.flag("model").map(|s| s.to_string());
            let provider = args.flag("provider").map(|s| s.to_string());
            let permission = args.flag("permission").map(|s| s.to_string());
            let project = args.flag("project").map(|s| s.to_string());
            let base = discover_base(&args);
            cli_http(&args, move |c| async move {
                let cwd = match project {
                    Some(p) => {
                        let expanded = if let Some(rest) = p.strip_prefix("~/") {
                            crate::paths::home_dir().join(rest)
                        } else {
                            PathBuf::from(p)
                        };
                        std::fs::canonicalize(&expanded).map_err(|e| format!("项目目录不存在：{e}"))?.to_string_lossy().to_string()
                    }
                    None => std::env::current_dir().map_err(|e| format!("无法获取当前目录：{e}"))?.to_string_lossy().to_string(),
                };
                let mut body = json!({"title": title, "cwd": cwd});
                if let Some(obj) = body.as_object_mut() {
                    if let Some(v) = engine { obj.insert("engine".into(), json!(v)); }
                    if let Some(v) = model { obj.insert("model".into(), json!(v)); }
                    if let Some(v) = provider { obj.insert("provider".into(), json!(v)); }
                    if let Some(v) = permission { obj.insert("permission_mode".into(), json!(v)); }
                    if !prompt.trim().is_empty() { obj.insert("message".into(), json!(prompt)); }
                }
                let out: Value = http_post(&c, &format!("{base}/api/local/sessions"), &body).await?;
                println!("{}", serde_json::to_string_pretty(&json!({
                    "id": out.get("id"), "title": out.get("title"), "engine": out.get("engine"), "model": out.get("model"),
                })).unwrap_or_default());
                Ok(())
            })
            .await
        }
        "send" => {
            if args.positional.len() < 2 {
                eprintln!("用法：agent-round-table send <目标> <消息>");
                return ExitCode::from(2);
            }
            let target = args.positional[0].clone();
            let text = args.positional[1..].join(" ");
            let from = args.flag("from").unwrap_or("").to_string();
            let base = discover_base(&args);
            cli_http(&args, move |c| async move {
                let sid = resolve_target(&c, &base, &target).await?;
                let out: Value = http_post(
                    &c,
                    &format!("{base}/api/local/sessions/{sid}/deliver"),
                    &json!({"text": text, "from": from}),
                )
                .await?;
                println!("{}", serde_json::to_string(&out).unwrap_or_default());
                Ok(())
            })
            .await
        }
        "watch" => {
            let target = args.positional.first().cloned().unwrap_or_else(|| "self".into());
            let timeout = args.flag("timeout").and_then(|v| v.parse::<u64>().ok()).unwrap_or(180);
            let base = discover_base(&args);
            cli_http(&args, move |c| async move {
                let sid = resolve_target(&c, &base, &target).await?;
                let start = std::time::Instant::now();
                loop {
                    let v: Value = http_get(&c, &format!("{base}/api/local/sessions/{sid}/peek?limit=1")).await?;
                    let status = v.pointer("/session/status").and_then(|s| s.as_str()).unwrap_or("idle").to_string();
                    if status != "busy" {
                        println!("会话 {sid} 当前状态：{status}");
                        return Ok(());
                    }
                    if start.elapsed() >= Duration::from_secs(timeout) {
                        eprintln!("等待超时（{timeout} 秒）");
                        std::process::exit(6);
                    }
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            })
            .await
        }
        other => {
            eprintln!("未知命令：{other}（运行 agent-round-table help 查看用法）");
            ExitCode::from(2)
        }
    }
}

async fn cli_http<F, Fut>(_args: &Args, f: F) -> ExitCode
where
    F: FnOnce(reqwest::Client) -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_default();
    match f(client).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("错误：{e}");
            ExitCode::from(1)
        }
    }
}

fn discover_base(args: &Args) -> String {
    if let Some(base) = args.flag("base") {
        return base.trim_end_matches('/').to_string();
    }
    let paths = args.data_paths();
    if let Ok(text) = std::fs::read_to_string(paths.state_file()) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if let Some(base) = v.get("base_url").and_then(|b| b.as_str()) {
                return base.trim_end_matches('/').to_string();
            }
            if let Some(port) = v.get("port").and_then(|p| p.as_u64()) {
                return format!("http://127.0.0.1:{port}");
            }
        }
    }
    format!("http://127.0.0.1:{}", brand::DEFAULT_DIRECT_PORT)
}

fn bridge_client_headers(req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    let mut req = req.header(brand::BRIDGE_HEADER, "1");
    if let Ok(token) = std::env::var(brand::BRIDGE_TOKEN_ENV_VAR) {
        if !token.trim().is_empty() {
            req = req.header(brand::CALLER_TOKEN_HEADER, token.trim());
        }
    }
    req
}

async fn http_get(client: &reqwest::Client, url: &str) -> Result<Value, String> {
    let resp = bridge_client_headers(client.get(url))
        .send()
        .await
        .map_err(|e| format!("连接服务失败（{url}）：{e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("HTTP {}：{}", status.as_u16(), text.chars().take(300).collect::<String>()));
    }
    serde_json::from_str(&text).map_err(|e| format!("响应解析失败：{e}"))
}

async fn http_post(client: &reqwest::Client, url: &str, body: &Value) -> Result<Value, String> {
    let resp = bridge_client_headers(client.post(url).json(body))
        .send()
        .await
        .map_err(|e| format!("连接服务失败（{url}）：{e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("HTTP {}：{}", status.as_u16(), text.chars().take(300).collect::<String>()));
    }
    serde_json::from_str(&text).map_err(|e| format!("响应解析失败：{e}"))
}

async fn resolve_target(client: &reqwest::Client, base: &str, target: &str) -> Result<String, String> {
    if target == "self" {
        let env_sid = std::env::var(brand::SESSION_ENV_VAR).map_err(|_| "当前环境没有会话身份，请显式指定会话 ID 或标题".to_string())?;
        let sid = env_sid.trim().trim_start_matches("studio-").to_string();
        if sid.is_empty() {
            return Err("会话身份为空".into());
        }
        return Ok(sid);
    }
    let direct = target.trim_start_matches("studio-");
    if crate::services::sessions::SessionManager::is_valid_sid(direct) {
        return Ok(direct.to_string());
    }
    let v: Value = http_get(client, &format!("{base}/api/local/sessions")).await?;
    let sessions = v.get("sessions").and_then(|s| s.as_array()).cloned().unwrap_or_default();
    if let Some(s) = sessions.iter().find(|s| s.get("title").and_then(|t| t.as_str()).map(|t| t == target).unwrap_or(false)) {
        return Ok(s.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string());
    }
    if let Some(s) = sessions.iter().find(|s| s.get("title").and_then(|t| t.as_str()).map(|t| t.contains(target)).unwrap_or(false)) {
        return Ok(s.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string());
    }
    Err(format!("找不到目标会话：{target}"))
}

async fn serve(args: &Args) -> Result<(), String> {
    let paths = args.data_paths();
    let port: u16 = args.flag("port").and_then(|v| v.parse().ok()).unwrap_or(brand::DEFAULT_DIRECT_PORT);
    let host = args.flag("host").unwrap_or("127.0.0.1").to_string();
    let web_dir = args
        .flag("web-dir")
        .map(PathBuf::from)
        .or_else(|| {
            let local = std::env::current_dir().ok().map(|d| d.join("web"));
            local.filter(|d| d.is_dir())
        })
        .or_else(|| {
            let exe_dir = std::env::current_exe().ok()?.parent().map(|p| p.to_path_buf())?;
            let candidate = exe_dir.join("web");
            if candidate.is_dir() { Some(candidate) } else { None }
        })
        .unwrap_or_else(|| PathBuf::from("web"));
    if !web_dir.is_dir() {
        eprintln!("警告：未找到前端目录 {}，静态页面将不可用。", web_dir.display());
    }
    let allow_hosts: Vec<String> = args
        .flag("allow-host")
        .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
        .unwrap_or_default();
    let instance_id = args
        .flag("instance-id")
        .map(|s| s.to_string())
        .unwrap_or_else(|| crate::services::projects::random_hex(8));
    let app = App::new(paths.clone(), std::fs::canonicalize(&web_dir).unwrap_or(web_dir), instance_id.clone(), allow_hosts);
    if !args.has("no-chief") {
        app.ensure_chief();
    }
    app.spawn_scheduler();

    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await.map_err(|e| format!("无法监听 {addr}：{e}"))?;
    let local_addr = listener.local_addr().map_err(|e| format!("无法获取监听地址：{e}"))?;
    let actual_port = local_addr.port();
    let _ = crate::auth::write_desktop_state(&paths.state_file(), actual_port, &instance_id);
    let router = crate::http::build_router(app.clone());
    println!(
        "{} · {} v{} 已启动 → http://127.0.0.1:{}",
        brand::BRAND_ZH,
        brand::BRAND_NAME,
        brand::VERSION,
        actual_port
    );
    println!("数据目录：{}", paths.data_dir.display());
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            println!("\n收到退出信号，正在关闭…");
        })
        .await
        .map_err(|e| format!("服务异常退出：{e}"))?;
    Ok(())
}

fn print_help() {
    println!(
        "{} · {} v{}\n{}\n\n用法：\n  agent-round-table serve [--port 8779] [--host 127.0.0.1] [--data-dir DIR] [--no-chief] [--allow-host H] [--web-dir DIR]\n  agent-round-table doctor [--json] [--data-dir DIR]\n  agent-round-table providers [--data-dir DIR]\n  agent-round-table pack list|preview <id>|install <id>|uninstall <id>\n  agent-round-table sessions\n  agent-round-table peek <会话ID|标题> [--limit 15]\n  agent-round-table new [--project DIR] [--title 标题] [--engine claude|codex|api] [--provider deepseek|qwen|...] [--model 模型] [--permission default] <首条消息>\n  agent-round-table send <会话ID|标题> <消息> [--from 来源]\n  agent-round-table watch <会话ID|标题> [--timeout 180]\n  agent-round-table version\n\n模型平台：{}",
        brand::BRAND_ZH,
        brand::BRAND_NAME,
        brand::VERSION,
        brand::BRAND_TAGLINE,
        crate::providers::PRESETS.iter().map(|p| p.name).collect::<Vec<_>>().join(" / ")
    );
}
