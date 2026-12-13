//! Streamable: видео по ссылке streamable.com/ID.

use serde_json::{json, Value};

use super::common;

pub async fn streamable_handler(id: &str, quality: &str) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let resp = match http.get(format!("https://api.streamable.com/videos/{}", id)).send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("streamable {}: запрос не прошёл: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let video: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let files = &video["files"];
    tracing::info!(
        "streamable {}: HTTP {}, файлы: {}",
        id,
        status,
        files.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_else(|| "нет".into())
    );
    let want_hd = quality == "max" || quality.parse::<u32>().unwrap_or(1080) >= 720;
    let best = if want_hd && files["mp4"]["url"].is_string() { &files["mp4"] } else { &files["mp4-mobile"] };
    let best = if best["url"].is_string() { best } else { &files["mp4"] };
    let Some(url) = best["url"].as_str() else {
        return json!({ "error": if status.as_u16() == 404 { "content.video.unavailable" } else { "fetch.empty" } });
    };
    let url = if url.starts_with("//") { format!("https:{}", url) } else { url.to_string() };
    json!({
        "urls": url,
        "filename": format!("streamable_{}_{}x{}.mp4", id, best["width"], best["height"]),
        "audioFilename": format!("streamable_{}_audio", id),
        "fileMetadata": { "title": video["title"] },
    })
}
