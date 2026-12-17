//! Скачивание файла по ссылке: только публичные адреса, редиректы проверяются,
//! файлы YouTube качаются кусками.

use axum::http::StatusCode;
use futures_util::StreamExt;

use super::safe_url;
use crate::processing::services::{common, youtube::DOWNLOAD_USER_AGENT};

const MAX_REDIRECTS: usize = 5;
const CHUNK_SIZE: u64 = 10 * 1024 * 1024;

pub type ByteStream = std::pin::Pin<
    Box<dyn futures_util::Stream<Item = std::io::Result<axum::body::Bytes>> + Send>,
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
    // Свой файл, загруженный на сервер (`file:<id>`): читаем с диска.
    if super::files::is_file_link(raw) {
        let path = super::files::path_of(raw).ok_or(StatusCode::NOT_FOUND)?;
        let file = tokio::fs::File::open(&path).await.map_err(|_| StatusCode::NOT_FOUND)?;
        let length = file.metadata().await.ok().map(|m| m.len());
        return Ok(Source {
            status: StatusCode::OK,
            content_type: None,
            length,
            body: Box::pin(tokio_util::io::ReaderStream::new(file)),
        });
    }
    let (resp, client, target) = request(raw, None).await?;
    let chunked = is_googlevideo(&target);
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
    Ok(Source {
        status: resp.status(),
        content_type,
        length: resp.content_length(),
        body: Box::pin(resp.bytes_stream().map(|r| r.map_err(std::io::Error::other))),
    })
}

/// Часть файла `start..=end` (для плеера, который перематывает видео).
/// Ответ сервиса возвращается как есть: 206 с Content-Range или 200, если он не умеет части.
pub async fn open_range(raw: &str, start: u64, end: u64) -> Result<reqwest::Response, StatusCode> {
    request(raw, Some((start, end))).await.map(|(resp, _, _)| resp)
}

/// Запрос с проверкой каждого редиректа. Без `range` файлы YouTube просятся первым куском.
async fn request(raw: &str, range: Option<(u64, u64)>) -> Result<(reqwest::Response, reqwest::Client, reqwest::Url), StatusCode> {
    // Заголовки, которые сервис попросил для этой ссылки (cookie TikTok, User-Agent VK).
    let extra = common::headers_for(raw);
    let mut current = raw.to_string();
    for _ in 0..=MAX_REDIRECTS {
        let (target, host, addr) = safe_url::check(&current).await.map_err(|reason| {
            tracing::warn!("source: отклонена ссылка ({})", reason);
            StatusCode::FORBIDDEN
        })?;
        let mut builder = reqwest::Client::builder();
        if common::is_youtube_host(&host) {
            builder = common::via_youtube_proxy(builder);
        }
        let client = builder
            .user_agent(DOWNLOAD_USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, addr)
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let mut request = client.get(target.clone());
        for (name, value) in &extra {
            request = request.header(name.as_str(), value.as_str());
        }
        match range {
            Some((start, end)) => {
                request = request.header(reqwest::header::RANGE, format!("bytes={}-{}", start, end));
            }
            // YouTube отдаёт файлы быстро только кусками, поэтому качаем по частям.
            None if is_googlevideo(&target) => {
                request = request.header(reqwest::header::RANGE, format!("bytes=0-{}", CHUNK_SIZE - 1));
            }
            None => {}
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
        return Ok((resp, client, target));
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
            let part: ByteStream = match fetch_chunk(&client, &url, start, end).await {
                Ok(bytes) => Box::pin(futures_util::stream::once(async move { Ok(bytes) })),
                Err(e) => Box::pin(futures_util::stream::once(async move { Err(e) })),
            };
            Some((part, end + 1))
        }
    })
    .flatten();
    Box::pin(first.bytes_stream().map(|r| r.map_err(std::io::Error::other)).chain(rest))
}

/// Скачивает один кусок целиком, при сбое повторяет до 4 раз.
async fn fetch_chunk(
    client: &reqwest::Client,
    url: &reqwest::Url,
    start: u64,
    end: u64,
) -> std::io::Result<axum::body::Bytes> {
    let expected = end - start + 1;
    let mut attempt: u64 = 0;
    loop {
        attempt += 1;
        let result = async {
            let resp = client
                .get(url.clone())
                .header(reqwest::header::RANGE, format!("bytes={}-{}", start, end))
                .send()
                .await?
                .error_for_status()?;
            resp.bytes().await
        }
        .await;
        let err = match result {
            Ok(b) if b.len() as u64 == expected => return Ok(b),
            Ok(b) => format!("пришло {} байт из {}", b.len(), expected),
            Err(e) => {
                if e.status() == Some(reqwest::StatusCode::FORBIDDEN) {
                    // 403 от YouTube повтором не лечится: сервис больше не принимает ссылку.
                    tracing::warn!("source: кусок {}-{}: YouTube ответил 403 (доступ запрещён)", start, end);
                    return Err(std::io::Error::other("403"));
                }
                e.to_string()
            }
        };
        tracing::warn!("source: кусок {}-{} не скачался (попытка {}): {}", start, end, attempt, err);
        if attempt >= 4 {
            return Err(std::io::Error::other(err));
        }
        tokio::time::sleep(std::time::Duration::from_millis(500 * attempt)).await;
    }
}
