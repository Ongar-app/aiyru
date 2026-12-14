use axum::{
    extract::State,
    http::{StatusCode, HeaderMap, header},
    response::{IntoResponse, Response, Json},
};
use serde_json::json;
use std::sync::Arc;
use crate::ui;
use crate::processing;
use crate::AppState;

mod safe_url;
mod source;
pub mod merge;
pub mod assets;
mod blocklist;
pub mod weather;
pub mod pwa;

// GET / — HTML или JSON
pub async fn root_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    let config = state.config.read().await;
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if accept.contains("text/html") {
        let version = format!("0.1.0 · {}", env!("AIYRU_COMMIT"));
        let html = ui::get_html_interface(
            &version,
            &config.api_url,
            &config.enabled_services.iter().cloned().collect::<Vec<_>>(),
            state.ffmpeg,
            &std::env::var("CONTACT_EMAIL").unwrap_or_default(),
        );
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            html,
        )
            .into_response()
    } else {
        let response = json!({
            "aiyru": {
                "version": "0.1.0",
                "url": config.api_url,
                "startTime": state.start_time.to_string(),
                "services": config.enabled_services,
                "ffmpeg": state.ffmpeg
            },
            "git": {
                "commit": env!("AIYRU_COMMIT"),
                "branch": "main",
                "remote": "https://github.com/your-repo/aiyru"
            }
        });
        (StatusCode::OK, Json(response)).into_response()
    }
}

// GET /offer и /rightholders — та же страница, открытая на нужном разделе.
pub async fn page_handler(state: State<Arc<AppState>>) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(header::ACCEPT, header::HeaderValue::from_static("text/html"));
    root_handler(state, headers).await
}

// POST / — основной обработчик
pub async fn main_handler(
    State(state): State<Arc<AppState>>,
    Json(request): Json<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    let url = match request.get("url").and_then(|v| v.as_str()) {
        Some(u) => u.to_string(),
        None => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "status": "error",
                    "error": { "code": "error.api.link.missing" }
                })),
            );
        }
    };

    if blocklist::is_blocked(&url) {
        tracing::info!("ссылка в списке убранных по жалобе: {}", url);
        return (
            StatusCode::OK,
            Json(json!({
                "status": "error",
                "error": { "code": "error.api.content.blocked" }
            })),
        );
    }

    let config = state.config.read().await;
    let result = processing::process_request(&url, &request, &config).await;

    (StatusCode::OK, Json(result))
}

// POST /session — заглушка
pub async fn session_handler() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::OK,
        Json(json!({
            "status": "error",
            "error": { "code": "error.api.auth.not_configured" }
        })),
    )
}

// GET /tunnel — скачивание файла через сервер
pub async fn tunnel_handler(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let Some(url) = params.get("url") else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let src = match source::open(url).await {
        Ok(s) => s,
        Err(code) => return code.into_response(),
    };

    let mut builder = Response::builder().status(src.status);
    if let Some(ct) = src.content_type {
        builder = builder.header(header::CONTENT_TYPE, ct);
    }
    if let Some(len) = src.length {
        builder = builder.header(header::CONTENT_LENGTH, len);
    }
    if let Some(cd) = params.get("filename").and_then(|n| attachment(n)) {
        builder = builder.header(header::CONTENT_DISPOSITION, cd);
    }
    match builder.body(axum::body::Body::from_stream(src.body)) {
        Ok(body) => body.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Заголовок Content-Disposition для скачивания под нужным именем.
pub(crate) fn attachment(name: &str) -> Option<String> {
    let name = safe_filename(name);
    (!name.is_empty()).then(|| format!("attachment; filename=\"{}\"", name))
}

/// Оставляет в имени файла только безопасные символы.
fn safe_filename(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(120)
        .collect::<String>()
        .trim_start_matches('.')
        .to_string()
}
