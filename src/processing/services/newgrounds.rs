//! Newgrounds: видео (portal/view/ID) и музыка (audio/listen/ID).

use serde_json::{json, Value};

use super::common;

fn decode(s: &str) -> String {
    // Название и автор приходят закодированными как в адресе (%20 и т.п.).
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

async fn video(http: &reqwest::Client, id: &str, quality: &str) -> Value {
    let resp = match http
        .get(format!("https://www.newgrounds.com/portal/video/{}", id))
        .header("X-Requested-With", "XMLHttpRequest")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("newgrounds {}: запрос не прошёл: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let Some(sources) = body["sources"].as_object().filter(|s| !s.is_empty()) else {
        tracing::warn!("newgrounds {}: HTTP {}, файлов нет: {}", id, status, common::snippet(&text));
        return json!({ "error": "fetch.empty" });
    };
    tracing::info!("newgrounds {}: HTTP {}, качества: {}", id, status, sources.keys().cloned().collect::<Vec<_>>().join(", "));
    // Ключи вида "1080p", "720p", "4k". Берём лучшее не выше нужного.
    let height = |k: &str| if k == "4k" { 2160 } else { k.trim_end_matches('p').parse::<u32>().unwrap_or(0) };
    let limit: u32 = if quality == "max" { u32::MAX } else { quality.parse().unwrap_or(1080) };
    let mut keys: Vec<&String> = sources.keys().collect();
    keys.sort_by_key(|k| std::cmp::Reverse(height(k)));
    let key = keys.iter().find(|k| height(k) <= limit).or(keys.last()).map(|k| k.to_string()).unwrap_or_default();
    let Some(src) = sources[&key][0]["src"].as_str() else {
        return json!({ "error": "fetch.empty" });
    };
    json!({
        "urls": src,
        "filename": format!("newgrounds_{}_{}.mp4", id, key),
        "audioFilename": format!("newgrounds_{}_audio", id),
        "fileMetadata": { "title": decode(body["title"].as_str().unwrap_or("")), "artist": decode(body["author"].as_str().unwrap_or("")) },
    })
}

async fn music(http: &reqwest::Client, id: &str) -> Value {
    let resp = match http.get(format!("https://www.newgrounds.com/audio/listen/{}", id)).send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("newgrounds audio {}: запрос не прошёл: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let html = resp.text().await.unwrap_or_default();
    let params = html
        .split(",\"params\":{")
        .nth(1)
        .and_then(|s| s.split(",\"images\":").next())
        .and_then(|s| serde_json::from_str::<Value>(&format!("{{{}}}", s)).ok());
    let Some(url) = params.as_ref().and_then(|p| p["filename"].as_str()) else {
        tracing::warn!("newgrounds audio {}: HTTP {}, ссылки на файл нет", id, status);
        return json!({ "error": "fetch.empty" });
    };
    tracing::info!("newgrounds audio {}: HTTP {}, файл найден", id, status);
    json!({
        "urls": url,
        "filename": format!("newgrounds_{}.mp3", id),
        "isAudioOnly": true,
        "bestAudio": "mp3",
    })
}

pub async fn newgrounds_handler(id: Option<&str>, audio_id: Option<&str>, quality: &str) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    match (id, audio_id) {
        (Some(id), _) => video(&http, id, quality).await,
        (None, Some(a)) => music(&http, a).await,
        _ => json!({ "error": "link.unsupported" }),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes_titles() {
        assert_eq!(super::decode("Hello%20World+%26"), "Hello World &");
    }
}
