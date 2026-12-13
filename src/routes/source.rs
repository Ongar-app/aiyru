//! Скачивание файла по ссылке: только публичные адреса, редиректы проверяются,
//! файлы YouTube качаются кусками.

use axum::http::StatusCode;
use futures_util::StreamExt;

use super::safe_url;
use crate::processing::services::{common, youtube::DOWNLOAD_USER_AGENT};

const MAX_REDIRECTS: usize = 5;
const CHUNK_SIZE: u64 = 10 * 1024 * 1024;

pub type ByteStream = std::pin::Pin<
    Box<dyn futures_util::Stream<Item = reqwest::Result<axum::body::Bytes>> + Send>,
>;

pub struct Source {
    pub status: StatusCode,
    pub content_type: Option<reqwest::header::HeaderValue>,
    /// Полный размер файла, если известен.
    pub length: Option<u64>,
    pub body: ByteStream,
}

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

pub async fn open(raw: &str) -> Result<Source, StatusCode> {
    // Заголовки, которые сервис попросил для этой ссылки (cookie TikTok, User-Agent VK).
    let extra = common::headers_for(raw);
    let mut current = raw.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let (target, host, addr) = safe_url::check(&current).await.map_err(|reason| {
            tracing::warn!("source: отклонена ссылка ({})", reason);
            StatusCode::FORBIDDEN
        })?;
        let client = reqwest::Client::builder()
            .user_agent(DOWNLOAD_USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, addr)
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let chunked = is_googlevideo(&target);
        let mut request = client.get(target.clone());
        for (name, value) in &extra {
            request = request.header(name.as_str(), value.as_str());
        }
        if chunked {
            // YouTube отдаёт файлы быстро только кусками, поэтому качаем по частям.
            request = request.header(reqwest::header::RANGE, format!("bytes=0-{}", CHUNK_SIZE - 1));
        }
        let resp = request.send().await.map_err(|e| {
            tracing::warn!("source: запрос не прошёл: {}", e);
            StatusCode::BAD_GATEWAY
        })?;

        if resp.status().is_redirection() {
            current = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|loc| target.join(loc).ok())
                .ok_or(StatusCode::BAD_GATEWAY)?
                .to_string();
            continue;
        }
        if !resp.status().is_success() {
            tracing::warn!(
                "source: {} ответил {}",
                target.host_str().unwrap_or("?"),
                resp.status()
            );
        }

        let content_type = resp.headers().get(reqwest::header::CONTENT_TYPE).cloned();
        if chunked && resp.status() == StatusCode::PARTIAL_CONTENT {
            if let Some(total) = content_range_total(&resp) {
                return Ok(Source {
                    status: StatusCode::OK,
                    content_type,
                    length: Some(total),
                    body: chunked_stream(resp, client, target, total),
                });
            }
        }
        return Ok(Source {
            status: resp.status(),
            content_type,
            length: resp.content_length(),
            body: Box::pin(resp.bytes_stream()),
        });
    }
    Err(StatusCode::BAD_GATEWAY)
}

/// Склеивает первый кусок и следующие, которые докачиваются по CHUNK_SIZE.
fn chunked_stream(
    first: reqwest::Response,
    client: reqwest::Client,
    url: reqwest::Url,
    total: u64,
) -> ByteStream {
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
                    tracing::warn!("source: кусок {}-{} не скачался: {}", start, end, e);
                    Box::pin(futures_util::stream::once(async move { Err(e) }))
                }
            };
            Some((part, end + 1))
        }
    })
    .flatten();
    Box::pin(first.bytes_stream().chain(rest))
}
