//! HTTP 统一错误类型：JSON 信封 `{"error":{"code","message",...}}`。

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

#[derive(Debug)]
pub struct AppError {
    pub status: u16,
    pub code: String,
    pub message: String,
    pub extra: Option<Value>,
}

impl AppError {
    pub fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        Self { status, code: code.to_string(), message: message.into(), extra: None }
    }
    pub fn bad_request(message: impl Into<String>) -> Self { Self::new(400, "bad_request", message) }
    pub fn unauthorized(message: impl Into<String>) -> Self { Self::new(401, "unauthorized", message) }
    pub fn forbidden(code: &str, message: impl Into<String>) -> Self { Self::new(403, code, message) }
    pub fn not_found(message: impl Into<String>) -> Self { Self::new(404, "not_found", message) }
    pub fn conflict(message: impl Into<String>) -> Self { Self::new(409, "conflict", message) }
    pub fn too_large(message: impl Into<String>) -> Self { Self::new(413, "too_large", message) }
    pub fn internal(message: impl Into<String>) -> Self { Self::new(500, "internal_error", message) }
    pub fn method_not_allowed() -> Self { Self::new(405, "method_not_allowed", "不支持该 HTTP 方法") }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut err = json!({"code": self.code, "message": self.message});
        if let Some(Value::Object(extra)) = self.extra {
            for (k, v) in extra {
                err[k] = v;
            }
        }
        (status, Json(json!({"error": err}))).into_response()
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::internal(format!("IO 错误：{e}"))
    }
}
