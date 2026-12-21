//! 静态资源服务：严格目录约束、防穿越与防软链逃逸。

use std::sync::Arc;

use axum::extract::State;
use axum::http::{header, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

use crate::app::App;
use crate::error::AppError;

pub async fn static_handler(
    State(app): State<Arc<App>>,
    method: Method,
    uri: Uri,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return AppError::method_not_allowed().into_response();
    }
    let raw_path = uri.path();
    if raw_path.starts_with("/api/") || raw_path == "/api" {
        return AppError::not_found("接口不存在").into_response();
    }
    let decoded = match percent_encoding::percent_decode_str(raw_path.trim_start_matches('/')).decode_utf8() {
        Ok(c) => c.to_string(),
        Err(_) => return AppError::bad_request("路径编码非法").into_response(),
    };
    let rel = if decoded.is_empty() || decoded == "/" { "index.html".to_string() } else { decoded.trim_start_matches('/').to_string() };
    if rel.contains('\0') || rel.split(['/', '\\']).any(|seg| seg.is_empty() || seg == "." || seg == ".." || seg.contains(':')) {
        return AppError::not_found("资源不存在").into_response();
    }
    let Some(target) = crate::paths::safe_join(&app.web_dir, &rel) else {
        return AppError::not_found("资源不存在").into_response();
    };
    let Ok(root_canon) = std::fs::canonicalize(&app.web_dir) else {
        return AppError::not_found("资源不存在").into_response();
    };
    let Ok(canon) = std::fs::canonicalize(&target) else {
        return AppError::not_found("资源不存在").into_response();
    };
    if !canon.starts_with(&root_canon) || !canon.is_file() {
        return AppError::not_found("资源不存在").into_response();
    }
    let Ok(bytes) = tokio::fs::read(&canon).await else {
        return AppError::internal("读取资源失败").into_response();
    };
    let mime = mime_guess::from_path(&canon).first_or_octet_stream();
    let body = if method == Method::HEAD { Vec::new() } else { bytes };
    let mut resp = (StatusCode::OK, body).into_response();
    let headers = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(mime.as_ref()) {
        headers.insert(header::CONTENT_TYPE, v);
    } else {
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    resp
}
