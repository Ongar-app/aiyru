//! Субтитры YouTube: скачать в SRT, VTT или текстом, в том числе с авто-переводом
//! YouTube на казахский, русский или английский (перевод — в Премиуме).
//!
//! GET /subtitles?url=<baseUrl дорожки>&fmt=srt|vtt|txt&tlang=kk&name=<имя файла>

use axum::{
    extract::Query,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Deserialize)]
pub struct SubsQuery {
    url: String,
    fmt: Option<String>,
    tlang: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Ссылка на дорожку должна вести на сам YouTube.
pub fn track_url(url: &str) -> Option<reqwest::Url> {
    let u = reqwest::Url::parse(url).ok()?;
    let host = u.host_str()?;
    (u.scheme() == "https" && (host == "www.youtube.com" || host == "youtube.com") && u.path() == "/api/timedtext").then_some(u)
}

/// Разбирает ответ YouTube в формате json3.
pub fn parse_json3(v: &Value) -> Vec<Cue> {
    let mut cues: Vec<Cue> = v
        .get("events")
        .and_then(|e| e.as_array())
        .map(|events| {
            events
                .iter()
                .filter_map(|e| {
                    let segs = e.get("segs")?.as_array()?;
                    let text: String = segs.iter().filter_map(|s| s.get("utf8").and_then(|t| t.as_str())).collect();
                    let text = text.trim().to_string();
                    if text.is_empty() {
                        return None;
                    }
                    let start = e.get("tStartMs")?.as_u64()?;
                    let dur = e.get("dDurationMs").and_then(|d| d.as_u64()).unwrap_or(2000);
                    Some(Cue { start_ms: start, end_ms: start + dur, text })
                })
                .collect()
        })
        .unwrap_or_default();
    cues.sort_by_key(|c| c.start_ms);
    // Автоматические субтитры идут внахлёст: обрезаем каждую строку до начала следующей.
    for i in 1..cues.len() {
        let next = cues[i].start_ms;
        if cues[i - 1].end_ms > next && next > cues[i - 1].start_ms {
            cues[i - 1].end_ms = next;
        }
    }
    cues
}

fn stamp(ms: u64, sep: char) -> String {
    format!("{:02}:{:02}:{:02}{sep}{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn to_srt(cues: &[Cue]) -> String {
    cues.iter()
        .enumerate()
        .map(|(i, c)| format!("{}\n{} --> {}\n{}\n", i + 1, stamp(c.start_ms, ','), stamp(c.end_ms, ','), c.text))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn to_vtt(cues: &[Cue]) -> String {
    let body: String = cues
        .iter()
        .map(|c| format!("{} --> {}\n{}\n\n", stamp(c.start_ms, '.'), stamp(c.end_ms, '.'), c.text))
        .collect();
    format!("WEBVTT\n\n{body}")
}

/// Сплошной текст (расшифровка): строки без времени, повторы подряд убраны.
pub fn to_text(cues: &[Cue]) -> String {
    let mut out: Vec<&str> = Vec::new();
    for c in cues {
        for line in c.text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if out.last() != Some(&line) {
                out.push(line);
            }
        }
    }
    out.join("\n") + "\n"
}

/// Скачивает дорожку субтитров (с переводом YouTube, если задан tlang).
pub async fn fetch_cues(mut url: reqwest::Url, tlang: Option<&str>) -> Result<Vec<Cue>, (StatusCode, &'static str)> {
    {
        // Свои fmt и tlang вместо тех, что были в ссылке.
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(k, _)| k != "fmt" && k != "tlang")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        let mut qp = url.query_pairs_mut();
        qp.clear();
        for (k, v) in &kept {
            qp.append_pair(k, v);
        }
        qp.append_pair("fmt", "json3");
        if let Some(l) = tlang {
            qp.append_pair("tlang", l);
        }
    }

    let http = match crate::processing::services::common::via_youtube_proxy(reqwest::Client::builder())
        .user_agent(crate::processing::services::youtube::DOWNLOAD_USER_AGENT)
        .timeout(Duration::from_secs(20))
        .build()
    {
        Ok(h) => h,
        Err(_) => return Err((StatusCode::INTERNAL_SERVER_ERROR, "Ошибка сети.")),
    };
    let res = match http.get(url).send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("субтитры: {e}");
            return Err((StatusCode::BAD_GATEWAY, "YouTube не ответил."));
        }
    };
    if !res.status().is_success() {
        tracing::warn!("субтитры: YouTube ответил {}", res.status());
        return Err((StatusCode::BAD_GATEWAY, "YouTube не отдал субтитры."));
    }
    let text = res.text().await.unwrap_or_default();
    let cues = serde_json::from_str::<Value>(&text).map(|v| parse_json3(&v)).unwrap_or_default();
    if cues.is_empty() {
        tracing::warn!("субтитры: пустой ответ ({} байт)", text.len());
        return Err((StatusCode::BAD_GATEWAY, "YouTube отдал пустые субтитры."));
    }

    Ok(cues)
}

fn err(code: StatusCode, msg: &'static str) -> Response {
    (code, [(header::CONTENT_TYPE, "text/plain; charset=utf-8")], msg).into_response()
}

// GET /subtitles
pub async fn handler(headers: HeaderMap, Query(q): Query<SubsQuery>) -> Response {
    let Some(url) = track_url(&q.url) else {
        return err(StatusCode::BAD_REQUEST, "Неверная ссылка на субтитры.");
    };
    let tlang = q.tlang.filter(|l| !l.is_empty());
    if let Some(l) = &tlang {
        if !(2..=8).contains(&l.len()) || !l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return err(StatusCode::BAD_REQUEST, "Неверный язык перевода.");
        }
        if !crate::plan::from_headers(&headers).premium {
            return err(StatusCode::FORBIDDEN, "Авто-перевод субтитров доступен в Премиуме.");
        }
    }
    let cues = match fetch_cues(url, tlang.as_deref()).await {
        Ok(c) => c,
        Err((code, msg)) => return err(code, msg),
    };

    let fmt = q.fmt.as_deref().unwrap_or("srt");
    let (body, ext, mime) = match fmt {
        "vtt" => (to_vtt(&cues), "vtt", "text/vtt; charset=utf-8"),
        "txt" => (to_text(&cues), "txt", "text/plain; charset=utf-8"),
        _ => (to_srt(&cues), "srt", "application/x-subrip; charset=utf-8"),
    };
    let base = q.name.as_deref().unwrap_or("subtitles");
    let base = base.rsplit_once('.').map(|(b, _)| b).unwrap_or(base);
    let filename = match &tlang {
        Some(l) => format!("{base}.{l}.{ext}"),
        None => format!("{base}.{ext}"),
    };
    let mut b = Response::builder().status(StatusCode::OK).header(header::CONTENT_TYPE, mime);
    if let Some(cd) = super::attachment(&filename) {
        b = b.header(header::CONTENT_DISPOSITION, cd);
    }
    b.body(axum::body::Body::from(body)).map(IntoResponse::into_response).unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_youtube_tracks() {
        assert!(track_url("https://www.youtube.com/api/timedtext?v=x&lang=en").is_some());
        assert!(track_url("http://www.youtube.com/api/timedtext?v=x").is_none());
        assert!(track_url("https://evil.com/api/timedtext").is_none());
        assert!(track_url("https://www.youtube.com/watch?v=x").is_none());
    }

    #[test]
    fn converts_json3() {
        let v = json!({ "events": [
            { "tStartMs": 0, "dDurationMs": 5000, "segs": [{ "utf8": "Сәлем" }, { "utf8": " әлем" }] },
            { "tStartMs": 3000, "dDurationMs": 2500, "aAppend": 1, "segs": [{ "utf8": "\n" }] },
            { "tStartMs": 3500, "dDurationMs": 61000, "segs": [{ "utf8": "Екінші" }] },
            { "tStartMs": 9000 }
        ]});
        let cues = parse_json3(&v);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0], Cue { start_ms: 0, end_ms: 3500, text: "Сәлем әлем".into() });
        assert_eq!(to_srt(&cues), "1\n00:00:00,000 --> 00:00:03,500\nСәлем әлем\n\n2\n00:00:03,500 --> 00:01:04,500\nЕкінші\n");
        assert!(to_vtt(&cues).starts_with("WEBVTT\n\n00:00:00.000 --> 00:00:03.500\n"));
        assert_eq!(to_text(&cues), "Сәлем әлем\nЕкінші\n");
    }
}
