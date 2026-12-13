//! Tumblr: видео и музыка, загруженные на сам Tumblr.

use serde_json::{json, Value};

use super::common;

const API_KEY: &str = "jrsCWX1XDuVxAFO4GkK147syAoN8BJZ5voz8tS80bPcj26Vc5Z";
const APP_UA: &str = "Tumblr/iPhone/33.3/333010/17.3.1/tumblr";

pub async fn tumblr_handler(blog: &str, id: &str, is_audio_only: bool) -> Value {
    let http = match common::client(APP_UA) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let domain = format!("{}.tumblr.com", blog);
    let resp = match http
        .get(format!("https://api-http2.tumblr.com/v2/blog/{}/posts/{}/permalink", domain, id))
        .query(&[("api_key", API_KEY), ("fields[blogs]", "uuid,name,avatar")])
        .header("X-Version", "iPhone/33.3/333010/17.3.1/tumblr")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("tumblr {}/{}: запрос не прошёл: {}", blog, id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let element = &body["response"]["timeline"]["elements"][0];
    if element.is_null() {
        tracing::warn!("tumblr {}/{}: HTTP {}, поста нет: {}", blog, id, status, common::snippet(&text));
        return json!({ "error": "fetch.empty" });
    }
    // Блоки самого поста и блоки из цепочки репостов.
    let mut blocks: Vec<&Value> = element["content"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    for t in element["trail"].as_array().into_iter().flatten() {
        blocks.extend(t["content"].as_array().into_iter().flatten());
    }
    let find = |kind: &str| blocks.iter().find(|b| b["type"] == kind && b["provider"] == "tumblr").copied();
    tracing::info!(
        "tumblr {}/{}: HTTP {}, блоков {}, видео: {}, музыка: {}",
        blog, id, status, blocks.len(), find("video").is_some(), find("audio").is_some()
    );

    if let Some(a) = find("audio") {
        if let Some(u) = a["media"]["url"].as_str() {
            return json!({ "urls": u, "isAudioOnly": true, "bestAudio": "mp3", "filename": format!("tumblr_{}.mp3", id) });
        }
    }
    if let Some(v) = find("video") {
        if let Some(u) = v["media"]["url"].as_str() {
            return json!({ "urls": u, "filename": format!("tumblr_{}.mp4", id), "audioFilename": format!("tumblr_{}_audio", id) });
        }
    }
    if is_audio_only {
        return json!({ "error": "content.no_audio" });
    }
    // Картинки поста.
    let images: Vec<String> = blocks
        .iter()
        .filter(|b| b["type"] == "image")
        .filter_map(|b| b["media"][0]["url"].as_str().map(|s| s.to_string()))
        .collect();
    match images.len() {
        0 => json!({ "error": "link.unsupported" }),
        1 => json!({ "urls": images[0], "isPhoto": true, "filename": format!("tumblr_{}.jpg", id) }),
        _ => json!({ "picker": images.iter().enumerate().map(|(i, u)| json!({
            "type": "photo", "url": u, "filename": format!("tumblr_{}_{}.jpg", id, i + 1)
        })).collect::<Vec<_>>() }),
    }
}
