//! 项目 Git 只读查询（状态 / Diff / 文件树 / 文件内容）。

use std::path::Path;
use std::process::Stdio;

use serde_json::{json, Value};

use crate::paths::safe_join;

async fn git(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let out = tokio::process::Command::new("git")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| format!("执行 git 失败：{e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

pub async fn status(cwd: &Path) -> Result<Value, String> {
    let branch = git(cwd, &["rev-parse", "--abbrev-ref", "HEAD"]).await.unwrap_or_default().trim().to_string();
    let raw = git(cwd, &["status", "--porcelain"]).await?;
    let files: Vec<Value> = raw
        .lines()
        .filter(|l| l.len() > 3)
        .map(|l| json!({"status": l[..2].trim(), "path": l[3..]}))
        .collect();
    Ok(json!({"branch": branch, "clean": files.is_empty(), "files": files}))
}

pub async fn diff(cwd: &Path, rel: Option<&str>) -> Result<Value, String> {
    let mut args = vec!["diff", "--no-color", "HEAD"];
    if let Some(p) = rel {
        if safe_join(cwd, p).is_none() {
            return Err("路径非法".into());
        }
        args.push("--");
        args.push(p);
    }
    let text = git(cwd, &args).await.unwrap_or_default();
    let truncated: String = text.chars().take(120_000).collect();
    Ok(json!({"diff": truncated}))
}

pub async fn tree(cwd: &Path) -> Result<Value, String> {
    let raw = git(cwd, &["ls-files"]).await?;
    let files: Vec<&str> = raw.lines().take(2000).collect();
    Ok(json!({"files": files}))
}

pub async fn file(cwd: &Path, rel: &str) -> Result<Value, String> {
    let Some(path) = safe_join(cwd, rel) else {
        return Err("路径非法".into());
    };
    let canon_root = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    let canon = std::fs::canonicalize(&path).map_err(|_| "文件不存在".to_string())?;
    if !canon.starts_with(&canon_root) {
        return Err("路径越界".into());
    }
    let bytes = tokio::fs::read(&canon).await.map_err(|e| format!("读取失败：{e}"))?;
    if bytes.len() > 512 * 1024 {
        return Err("文件过大，无法在阅读器中打开".into());
    }
    if bytes.contains(&0) {
        return Err("二进制文件不支持预览".into());
    }
    let text = String::from_utf8_lossy(&bytes).to_string();
    Ok(json!({"path": rel, "content": text, "size": bytes.len()}))
}
