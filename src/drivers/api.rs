//! OpenAI 兼容模型平台驱动：流式对话 + 本机工具调用循环。

use std::collections::BTreeMap;
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc::UnboundedSender;

use super::{truncate_chars, DriverEvent, TurnRequest};
use crate::paths::safe_join;
use crate::providers::preset;

pub async fn run(req: TurnRequest, tx: UnboundedSender<DriverEvent>) -> Result<(), String> {
    let p = preset(&req.provider_id).ok_or_else(|| format!("未知模型平台：{}", req.provider_id))?;
    let base = req.provider.effective_base_url(p);
    if base.is_empty() {
        return Err(format!("{} 未配置接口地址（base_url），请到设置中填写。", p.name));
    }
    let key = req.provider.effective_api_key(p).ok_or_else(|| {
        format!(
            "{} 未配置 API Key。请在「设置 → 模型平台」填写密钥，或设置环境变量 {}。",
            p.name, p.env_key
        )
    })?;
    let model = resolve_model(&req, p);
    if model.is_empty() {
        return Err(format!("{} 尚未配置可用模型，请到设置中填写模型 ID。", p.name));
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))?;

    let system_prompt = format!(
        "你是「圆桌派」中的 AI 助手，正在用户的工作目录中协作。工作目录：{}。\n\
         你可以调用工具：bash（执行命令）、read_file（读取文件）、write_file（写入文件）、list_dir（列目录）。\n\
         请用简洁的中文回答，修改代码时说明改动文件与原因；不要编造未经验证的结果。",
        req.cwd.display()
    );

    let mut messages: Vec<Value> = vec![json!({"role": "system", "content": system_prompt})];
    let history: Vec<_> = req.history.iter().rev().take(40).collect();
    for m in history.into_iter().rev() {
        if m.role == "user" || m.role == "assistant" {
            if !m.content.trim().is_empty() {
                messages.push(json!({"role": m.role, "content": m.content}));
            }
        }
    }
    let last_is_prompt = req
        .history
        .last()
        .map(|m| m.role == "user" && m.content == req.prompt)
        .unwrap_or(false);
    if !last_is_prompt {
        messages.push(json!({"role": "user", "content": req.prompt}));
    }

    let tools = tool_defs();
    let url = format!("{base}/chat/completions");

    for _round in 0..12 {
        if req.cancel.is_cancelled() {
            return Err("已中断".into());
        }
        let body = json!({
            "model": model,
            "messages": messages,
            "stream": true,
            "tools": tools,
            "tool_choice": "auto",
        });
        let send_fut = client
            .post(&url)
            .header("Authorization", format!("Bearer {key}"))
            .header("Content-Type", "application/json")
            .json(&body)
            .send();
        let response = tokio::select! {
            _ = req.cancel.cancelled() => return Err("已中断".into()),
            r = send_fut => r.map_err(|e| format!("{} 请求失败：{e}", p.name))?,
        };
        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(format!(
                "{} 返回 HTTP {}：{}",
                p.name,
                status.as_u16(),
                truncate_chars(text.trim(), 500)
            ));
        }

        let mut stream = response.bytes_stream();
        let mut buffer: Vec<u8> = Vec::new();
        let mut content = String::new();
        let mut reasoning = String::new();
        let mut tool_calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();

        loop {
            let next = tokio::select! {
                _ = req.cancel.cancelled() => return Err("已中断".into()),
                chunk = stream.next() => chunk,
            };
            let Some(chunk) = next else { break };
            let chunk = chunk.map_err(|e| format!("{} 流式读取失败：{e}", p.name))?;
            buffer.extend_from_slice(&chunk);
            while let Some(pos) = buffer.iter().position(|b| *b == b'\n') {
                let line_bytes: Vec<u8> = buffer.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&line_bytes);
                let line = line.trim();
                let Some(data) = line.strip_prefix("data:") else { continue };
                let data = data.trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                let Ok(ev) = serde_json::from_str::<Value>(data) else { continue };
                if let Some(err) = ev.get("error") {
                    let msg = err
                        .get("message")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| err.to_string());
                    return Err(format!("{} 返回错误：{}", p.name, truncate_chars(&msg, 400)));
                }
                let Some(delta) = ev.pointer("/choices/0/delta") else { continue };
                if let Some(t) = delta.get("content").and_then(|v| v.as_str()) {
                    if !t.is_empty() {
                        content.push_str(t);
                        let _ = tx.send(DriverEvent::Delta(t.to_string()));
                    }
                }
                if let Some(t) = delta
                    .get("reasoning_content")
                    .or_else(|| delta.get("reasoning"))
                    .and_then(|v| v.as_str())
                {
                    if !t.is_empty() {
                        reasoning.push_str(t);
                        let _ = tx.send(DriverEvent::Reasoning(t.to_string()));
                    }
                }
                if let Some(calls) = delta.get("tool_calls").and_then(|v| v.as_array()) {
                    for (fallback_idx, call) in calls.iter().enumerate() {
                        let idx = call.get("index").and_then(|v| v.as_u64()).unwrap_or(fallback_idx as u64) as usize;
                        let entry = tool_calls.entry(idx).or_insert_with(|| (String::new(), String::new(), String::new()));
                        if let Some(id) = call.get("id").and_then(|v| v.as_str()) {
                            if !id.is_empty() {
                                entry.0 = id.to_string();
                            }
                        }
                        if let Some(name) = call.pointer("/function/name").and_then(|v| v.as_str()) {
                            if !name.is_empty() {
                                entry.1 = name.to_string();
                            }
                        }
                        if let Some(args) = call.pointer("/function/arguments").and_then(|v| v.as_str()) {
                            entry.2.push_str(args);
                        }
                    }
                }
            }
        }

        if tool_calls.is_empty() {
            break;
        }

        let calls_json: Vec<Value> = tool_calls
            .values()
            .enumerate()
            .map(|(i, (id, name, args))| {
                let call_id = if id.is_empty() { format!("call_{i}") } else { id.clone() };
                json!({
                    "id": call_id,
                    "type": "function",
                    "function": { "name": name, "arguments": if args.is_empty() { "{}" } else { args } }
                })
            })
            .collect();
        let assistant_content = if content.is_empty() { Value::Null } else { Value::String(content.clone()) };
        messages.push(json!({
            "role": "assistant",
            "content": assistant_content,
            "tool_calls": calls_json,
        }));

        for (i, (id, name, args)) in tool_calls.values().enumerate() {
            let call_id = if id.is_empty() { format!("call_{i}") } else { id.clone() };
            let _ = tx.send(DriverEvent::ToolUse {
                name: name.clone(),
                input: truncate_chars(args, 1000),
            });
            let output = execute_tool(name, args, &req.cwd).await;
            let _ = tx.send(DriverEvent::ToolResult {
                name: name.clone(),
                output: truncate_chars(&output, 2000),
            });
            messages.push(json!({
                "role": "tool",
                "tool_call_id": call_id,
                "content": truncate_chars(&output, 24000),
            }));
        }
    }

    Ok(())
}

fn resolve_model(req: &TurnRequest, p: &crate::providers::ProviderPreset) -> String {
    if !req.model.trim().is_empty() {
        return req.model.trim().to_string();
    }
    if !req.provider.default_model.trim().is_empty() {
        return req.provider.default_model.trim().to_string();
    }
    if let Some(m) = req.provider.effective_models(p).first() {
        return m.id.clone();
    }
    String::new()
}

fn tool_defs() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "bash",
                "description": "在项目工作目录执行一条 shell 命令，返回退出码与标准输出/错误输出。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": {"type": "string", "description": "要执行的 shell 命令"}
                    },
                    "required": ["command"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "读取项目工作目录内某个文件的内容。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string", "description": "相对工作目录的文件路径"}
                    },
                    "required": ["path"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "在项目工作目录内写入（创建或覆盖）一个文件。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string", "description": "相对工作目录的文件路径"},
                        "content": {"type": "string", "description": "完整文件内容"}
                    },
                    "required": ["path", "content"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_dir",
                "description": "列出项目工作目录内某个目录的文件清单。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string", "description": "相对工作目录的目录路径，默认 ."}
                    }
                }
            }
        }
    ])
}

async fn execute_tool(name: &str, raw_args: &str, cwd: &std::path::Path) -> String {
    let args: Value = serde_json::from_str(raw_args).unwrap_or_else(|_| json!({}));
    match name {
        "bash" => {
            let Some(command) = args.get("command").and_then(|v| v.as_str()) else {
                return "工具参数缺少 command".into();
            };
            let mut cmd = tokio::process::Command::new("sh");
            cmd.arg("-c").arg(command).current_dir(cwd);
            cmd.stdin(std::process::Stdio::null());
            cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
            cmd.kill_on_drop(true);
            match tokio::time::timeout(Duration::from_secs(60), cmd.output()).await {
                Ok(Ok(output)) => {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    let combined = format!(
                        "exit={}\n{}{}",
                        output.status.code().unwrap_or(-1),
                        stdout,
                        if stderr.is_empty() { String::new() } else { format!("\n[stderr]\n{stderr}") }
                    );
                    truncate_chars(&combined, 20000)
                }
                Ok(Err(e)) => format!("执行命令失败：{e}"),
                Err(_) => "命令执行超时（60 秒）".into(),
            }
        }
        "read_file" => {
            let Some(rel) = args.get("path").and_then(|v| v.as_str()) else {
                return "工具参数缺少 path".into();
            };
            let Some(path) = safe_join(cwd, rel) else {
                return "路径非法：只允许工作目录内的相对路径".into();
            };
            match tokio::fs::read(&path).await {
                Ok(bytes) => truncate_chars(&String::from_utf8_lossy(&bytes), 40000),
                Err(e) => format!("读取 {} 失败：{e}", path.display()),
            }
        }
        "write_file" => {
            let (Some(rel), Some(content)) = (
                args.get("path").and_then(|v| v.as_str()),
                args.get("content").and_then(|v| v.as_str()),
            ) else {
                return "工具参数缺少 path 或 content".into();
            };
            let Some(path) = safe_join(cwd, rel) else {
                return "路径非法：只允许工作目录内的相对路径".into();
            };
            if let Some(parent) = path.parent() {
                if let Err(e) = tokio::fs::create_dir_all(parent).await {
                    return format!("创建目录失败：{e}");
                }
            }
            match tokio::fs::File::create(&path).await {
                Ok(mut f) => match f.write_all(content.as_bytes()).await {
                    Ok(_) => format!("已写入 {}", path.display()),
                    Err(e) => format!("写入失败：{e}"),
                },
                Err(e) => format!("创建文件失败：{e}"),
            }
        }
        "list_dir" => {
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
            let Some(path) = safe_join(cwd, rel) else {
                return "路径非法：只允许工作目录内的相对路径".into();
            };
            match tokio::fs::read_dir(&path).await {
                Ok(mut rd) => {
                    let mut entries = Vec::new();
                    while let Ok(Some(entry)) = rd.next_entry().await {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let is_dir = entry.file_type().await.map(|t| t.is_dir()).unwrap_or(false);
                        entries.push(if is_dir { format!("{name}/") } else { name });
                    }
                    entries.sort();
                    entries.join("\n")
                }
                Err(e) => format!("列目录失败：{e}"),
            }
        }
        other => format!("未知工具：{other}"),
    }
}
