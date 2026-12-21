//! Codex CLI 驱动（`codex exec --json` 协议）。

use std::process::Stdio;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

use super::{resolve_bin, truncate_chars, DriverEvent, TurnRequest};
use crate::brand;

pub async fn run(req: TurnRequest, tx: UnboundedSender<DriverEvent>) -> Result<(), String> {
    let bin = resolve_bin(&req.codex_bin, "codex");
    let sandbox = match req.permission_mode.as_str() {
        "plan" => "read-only",
        "bypassPermissions" => "danger-full-access",
        _ => "workspace-write",
    };
    let mut cmd = Command::new(&bin);
    cmd.arg("exec");
    if let Some(native) = req.native_session_id.as_deref() {
        if !native.is_empty() {
            cmd.arg("resume").arg(native);
        }
    }
    cmd.arg("--json").arg("--skip-git-repo-check");
    if req.native_session_id.as_deref().unwrap_or("").is_empty() {
        cmd.arg("--cd").arg(&req.cwd);
        cmd.arg("--sandbox").arg(sandbox);
    }
    if !req.model.trim().is_empty() {
        cmd.arg("--model").arg(req.model.trim());
    }
    cmd.arg("--").arg(&req.prompt);
    cmd.current_dir(&req.cwd);
    cmd.env(brand::SESSION_ENV_VAR, format!("studio-{}", req.sid));
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd.kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动 Codex（{bin}）：{e}。请先安装 codex CLI，或在设置中指定可执行文件路径。"))?;
    let pid = child.id();
    let stdout = child.stdout.take().ok_or("无法获取 Codex 输出管道")?;
    let mut stderr = child.stderr.take().ok_or("无法获取 Codex 错误管道")?;
    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = tokio::io::AsyncReadExt::read_to_end(&mut stderr, &mut buf).await;
        buf
    });

    let mut lines = BufReader::new(stdout).lines();
    let cancel = req.cancel.clone();
    let mut saw_error: Option<String> = None;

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
        let Some(line) = next.map_err(|e| format!("读取 Codex 输出失败：{e}"))? else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(ev) = serde_json::from_str::<Value>(line) else { continue };
        let kind = ev.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match kind {
            "thread.started" => {
                if let Some(tid) = ev.get("thread_id").and_then(|v| v.as_str()) {
                    let _ = tx.send(DriverEvent::NativeSession(tid.to_string()));
                }
            }
            "item.completed" | "item.started" => {
                let Some(item) = ev.get("item") else { continue };
                let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let completed = kind == "item.completed";
                match item_type {
                    "agent_message" => {
                        if completed {
                            if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                                if !t.is_empty() {
                                    let _ = tx.send(DriverEvent::AssistantMessage(t.to_string()));
                                }
                            }
                        }
                    }
                    "reasoning" => {
                        if completed {
                            if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                                let _ = tx.send(DriverEvent::Reasoning(t.to_string()));
                            }
                        }
                    }
                    "command_execution" => {
                        let command = item.get("command").and_then(|v| v.as_str()).unwrap_or("");
                        if !completed {
                            let _ = tx.send(DriverEvent::ToolUse {
                                name: "bash".into(),
                                input: truncate_chars(command, 1000),
                            });
                        } else {
                            let out = item.get("aggregated_output").and_then(|v| v.as_str()).unwrap_or("");
                            let exit = item.get("exit_code").and_then(|v| v.as_i64());
                            let _ = tx.send(DriverEvent::ToolResult {
                                name: "bash".into(),
                                output: truncate_chars(&format!("exit={:?}\n{}", exit, out), 2000),
                            });
                        }
                    }
                    "file_change" => {
                        let changes = item.get("changes").map(|v| v.to_string()).unwrap_or_default();
                        if completed {
                            let _ = tx.send(DriverEvent::ToolResult {
                                name: "file_change".into(),
                                output: truncate_chars(&changes, 2000),
                            });
                        } else {
                            let _ = tx.send(DriverEvent::ToolUse { name: "file_change".into(), input: truncate_chars(&changes, 1000) });
                        }
                    }
                    _ => {}
                }
            }
            "error" | "turn.failed" => {
                let msg = ev
                    .get("message")
                    .or_else(|| ev.pointer("/error/message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Codex 执行失败")
                    .to_string();
                saw_error = Some(msg.clone());
                let _ = tx.send(DriverEvent::Error(msg));
            }
            _ => {}
        }
    }

    let status = child.wait().await.map_err(|e| format!("等待 Codex 退出失败：{e}"))?;
    let err_bytes = stderr_task.await.unwrap_or_default();
    if !status.success() {
        let detail = truncate_chars(&String::from_utf8_lossy(&err_bytes), 800);
        let message = saw_error.unwrap_or_else(|| {
            if detail.trim().is_empty() {
                format!("Codex 退出码 {status}")
            } else {
                format!("Codex 执行失败（{}）：{detail}", status.code().unwrap_or(-1))
            }
        });
        let _ = tx.send(DriverEvent::Error(message.clone()));
        return Err(message);
    }
    Ok(())
}
