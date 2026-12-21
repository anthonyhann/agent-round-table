//! Claude Code CLI 驱动（stream-json 协议）。

use std::process::Stdio;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

use super::{resolve_bin, truncate_chars, DriverEvent, TurnRequest};
use crate::brand;

pub async fn run(req: TurnRequest, tx: UnboundedSender<DriverEvent>) -> Result<(), String> {
    let bin = resolve_bin(&req.claude_bin, "claude");
    let mut cmd = Command::new(&bin);
    cmd.arg("-p").arg(&req.prompt);
    cmd.arg("--output-format").arg("stream-json").arg("--verbose");
    if !req.model.trim().is_empty() {
        cmd.arg("--model").arg(req.model.trim());
    }
    if !req.permission_mode.trim().is_empty() {
        cmd.arg("--permission-mode").arg(req.permission_mode.trim());
    }
    if let Some(native) = req.native_session_id.as_deref() {
        if !native.is_empty() {
            cmd.arg("--resume").arg(native);
        }
    }
    cmd.current_dir(&req.cwd);
    cmd.env(brand::SESSION_ENV_VAR, format!("studio-{}", req.sid));
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动 Claude Code（{bin}）：{e}。请先安装并登录 claude CLI，或在设置中指定可执行文件路径。"))?;
    let pid = child.id();
    let stdout = child.stdout.take().ok_or("无法获取 Claude 输出管道")?;
    let mut stderr = child.stderr.take().ok_or("无法获取 Claude 错误管道")?;

    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = tokio::io::AsyncReadExt::read_to_end(&mut stderr, &mut buf).await;
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let cancel = req.cancel.clone();
    let mut saw_result = false;
    let mut saw_output = false;

    loop {
        let next = tokio::select! {
            _ = cancel.cancelled() => {
                if let Some(pid) = pid {
                    #[cfg(unix)]
                    unsafe { libc::kill(pid as i32, libc::SIGTERM); }
                }
                let _ = child.start_kill();
                let _ = child.wait().await;
                return Err("已中断".into());
            }
            line = lines.next_line() => line,
        };
        let Some(line) = next.map_err(|e| format!("读取 Claude 输出失败：{e}"))? else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(ev) = serde_json::from_str::<Value>(line) else { continue };
        saw_output = true;
        match ev.get("type").and_then(|v| v.as_str()).unwrap_or("") {
            "system" => {
                if let Some(sid) = ev.get("session_id").and_then(|v| v.as_str()) {
                    let _ = tx.send(DriverEvent::NativeSession(sid.to_string()));
                }
            }
            "assistant" => {
                if let Some(blocks) = ev.pointer("/message/content").and_then(|v| v.as_array()) {
                    for block in blocks {
                        match block.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                            "text" => {
                                if let Some(t) = block.get("text").and_then(|v| v.as_str()) {
                                    if !t.is_empty() {
                                        let _ = tx.send(DriverEvent::AssistantMessage(t.to_string()));
                                    }
                                }
                            }
                            "tool_use" => {
                                let name = block.get("name").and_then(|v| v.as_str()).unwrap_or("tool").to_string();
                                let input = block.get("input").map(|v| truncate_chars(&v.to_string(), 2000)).unwrap_or_default();
                                let _ = tx.send(DriverEvent::ToolUse { name, input });
                            }
                            _ => {}
                        }
                    }
                }
            }
            "user" => {
                if let Some(blocks) = ev.pointer("/message/content").and_then(|v| v.as_array()) {
                    for block in blocks {
                        if block.get("type").and_then(|v| v.as_str()) == Some("tool_result") {
                            let content = block.get("content").cloned().unwrap_or(Value::Null);
                            let text = match content {
                                Value::String(s) => s,
                                Value::Array(items) => items
                                    .iter()
                                    .filter_map(|x| x.get("text").and_then(|t| t.as_str()))
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                                other => other.to_string(),
                            };
                            let _ = tx.send(DriverEvent::ToolResult {
                                name: "tool".into(),
                                output: truncate_chars(&text, 2000),
                            });
                        }
                    }
                }
            }
            "result" => {
                saw_result = true;
                if let Some(sid) = ev.get("session_id").and_then(|v| v.as_str()) {
                    let _ = tx.send(DriverEvent::NativeSession(sid.to_string()));
                }
                let is_error = ev.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false)
                    || ev.get("subtype").and_then(|v| v.as_str()) == Some("error");
                if is_error {
                    let msg = ev
                        .get("result")
                        .or_else(|| ev.get("error"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Claude 执行失败");
                    let _ = tx.send(DriverEvent::Error(msg.to_string()));
                }
            }
            _ => {}
        }
    }

    let status = child.wait().await.map_err(|e| format!("等待 Claude 退出失败：{e}"))?;
    let err_bytes = stderr_task.await.unwrap_or_default();
    if !status.success() && !saw_result {
        let detail = truncate_chars(&String::from_utf8_lossy(&err_bytes), 800);
        let message = if detail.trim().is_empty() {
            format!("Claude 退出码 {status}")
        } else {
            format!("Claude 执行失败（{}）：{detail}", status.code().unwrap_or(-1))
        };
        let _ = tx.send(DriverEvent::Error(message.clone()));
        return Err(message);
    }
    if !saw_output && !status.success() {
        let _ = tx.send(DriverEvent::Error("Claude 未产生输出".into()));
    }
    Ok(())
}
