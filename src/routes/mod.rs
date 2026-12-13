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

const MAX_REDIRECTS: usize = 5;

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
        let html = ui::get_html_interface(
            "0.1.0",
            &config.api_url,
            &config.enabled_services.iter().cloned().collect::<Vec<_>>(),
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
                "services": config.enabled_services
            },
            "git": {
                "commit": "unknown",
                "branch": "main",
                "remote": "https://github.com/your-repo/aiyru"
            }
        });
        (StatusCode::OK, Json(response)).into_response()
    }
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

// GET /tunnel — проксирование файлов
pub async fn tunnel_handler(
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let url = match params.get("url").cloned() {
        Some(u) => u,
        None => {
            return (StatusCode::BAD_REQUEST, axum::body::Body::empty()).into_response();
        }
    };

    // Ходим только на публичные адреса; каждый редирект проверяем заново.
    let mut current = url;
    let mut fetched = None;
    for _ in 0..=MAX_REDIRECTS {
        let (target, host, addr) = match safe_url::check(&current).await {
            Ok(v) => v,
            Err(reason) => {
                tracing::warn!("tunnel: отклонена ссылка ({})", reason);
                return StatusCode::FORBIDDEN.into_response();
            }
        };
        let client = match reqwest::Client::builder()
            .user_agent(processing::services::youtube::DOWNLOAD_USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, addr)
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
        {
            Ok(c) => c,
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
        let chunked = is_googlevideo(&target);
        let mut request = client.get(target.clone());
        if chunked {
            // YouTube отдаёт файлы быстро только кусками, поэтому качаем по частям.
            request = request.header(reqwest::header::RANGE, format!("bytes=0-{}", CHUNK_SIZE - 1));
        }
        let resp = match request.send().await {
            Ok(r) => r,
            Err(_) => return StatusCode::BAD_GATEWAY.into_response(),
        };
        if resp.status().is_redirection() {
            let next = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|loc| target.join(loc).ok());
            match next {
                Some(n) => {
                    current = n.to_string();
                    continue;
                }
                None => return StatusCode::BAD_GATEWAY.into_response(),
            }
        }
        fetched = Some((resp, client, target, chunked));
        break;
    }
    let Some((response, client, final_url, chunked)) = fetched else {
        return StatusCode::BAD_GATEWAY.into_response();
    };

    if !response.status().is_success() {
        tracing::warn!("tunnel: источник ответил {}", response.status());
    }

    if chunked && response.status() == StatusCode::PARTIAL_CONTENT {
        if let Some(total) = content_range_total(&response) {
            return chunked_response(response, client, final_url, total, params.get("filename"));
        }
    }

    let status = response.status();
    let content_type = response.headers().get(reqwest::header::CONTENT_TYPE).cloned();
    let content_length = response.headers().get(reqwest::header::CONTENT_LENGTH).cloned();

    let mut builder = Response::builder().status(status);
    if let Some(ct) = content_type {
        builder = builder.header(reqwest::header::CONTENT_TYPE, ct);
    }
    if let Some(cl) = content_length {
        builder = builder.header(reqwest::header::CONTENT_LENGTH, cl);
    }
    if let Some(name) = params.get("filename").map(|n| safe_filename(n)).filter(|n| !n.is_empty()) {
        builder = builder.header(
            reqwest::header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", name),
        );
    }

    match builder.body(axum::body::Body::from_stream(response.bytes_stream())) {
        Ok(body) => body.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

const CHUNK_SIZE: u64 = 10 * 1024 * 1024;

fn is_googlevideo(url: &reqwest::Url) -> bool {
    url.host_str().map_or(false, |h| h.ends_with(".googlevideo.com"))
}

/// Достаёт полный размер файла из заголовка "Content-Range: bytes 0-99/12345".
fn content_range_total(resp: &reqwest::Response) -> Option<u64> {
    resp.headers()
        .get(reqwest::header::CONTENT_RANGE)?
        .to_str()
        .ok()?
        .rsplit('/')
        .next()?
        .parse()
        .ok()
}

type ByteStream = std::pin::Pin<
    Box<dyn futures_util::Stream<Item = reqwest::Result<axum::body::Bytes>> + Send>,
>;

/// Отдаёт файл целиком, по очереди скачивая его куски по CHUNK_SIZE.
fn chunked_response(
    first: reqwest::Response,
    client: reqwest::Client,
    url: reqwest::Url,
    total: u64,
    filename: Option<&String>,
) -> Response {
    use futures_util::StreamExt;

    let content_type = first.headers().get(reqwest::header::CONTENT_TYPE).cloned();
    let rest = futures_util::stream::unfold(CHUNK_SIZE.min(total), move |start| {
        let client = client.clone();
        let url = url.clone();
        async move {
            if start >= total {
                return None;
            }
            let end = (start + CHUNK_SIZE).min(total) - 1;
            let part: ByteStream = match client
                .get(url)
                .header(reqwest::header::RANGE, format!("bytes={}-{}", start, end))
                .send()
                .await
                .and_then(|r| r.error_for_status())
            {
                Ok(r) => Box::pin(r.bytes_stream()),
                Err(e) => {
                    tracing::warn!("tunnel: кусок {}-{} не скачался: {}", start, end, e);
                    Box::pin(futures_util::stream::once(async move { Err(e) }))
                }
            };
            Some((part, end + 1))
        }
    })
    .flatten();
    let body = first.bytes_stream().chain(rest);

    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(reqwest::header::CONTENT_LENGTH, total);
    if let Some(ct) = content_type {
        builder = builder.header(reqwest::header::CONTENT_TYPE, ct);
    }
    if let Some(name) = filename.map(|n| safe_filename(n)).filter(|n| !n.is_empty()) {
        builder = builder.header(
            reqwest::header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", name),
        );
    }
    match builder.body(axum::body::Body::from_stream(body)) {
        Ok(b) => b.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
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
