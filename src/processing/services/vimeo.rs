//! Vimeo: видео (в том числе по ссылке с паролем/ключом).
//!
//! Гостевой токен приложения Vimeo для Android, затем API /videos/ID.
//! Если прямых mp4 нет, берём плейлист HLS из настроек плеера.

use serde_json::{json, Value};
use std::sync::Mutex;

use super::common;

const APP_UA: &str = "com.vimeo.android.videoapp (Google, Pixel 7a, google, Android 16/36 Version 11.8.1) Kotlin VimeoNetworking/3.12.0";
const BASIC: &str = "Basic NzRmYTg5YjgxMWExY2JiNzUwZDg1MjhkMTYzZjQ4YWYyOGEyZGJlMTp4OGx2NFd3QnNvY1lkamI2UVZsdjdDYlNwSDUrdm50YzdNNThvWDcwN1JrenJGZC9tR1lReUNlRjRSVklZeWhYZVpRS0tBcU9YYzRoTGY2Z1dlVkJFYkdJc0dMRHpoZWFZbU0reDRqZ1dkZ1diZmdIdGUrNUM5RVBySlM0VG1qcw==";
const ACCEPT: &str = "application/vnd.vimeo.*+json; version=3.4.10";

static BEARER: Mutex<Option<String>> = Mutex::new(None);

async fn bearer(http: &reqwest::Client, refresh: bool) -> Option<String> {
    if !refresh {
        if let Some(b) = BEARER.lock().ok().and_then(|g| g.clone()) {
            return Some(b);
        }
    }
    let resp = http
        .post("https://api.vimeo.com/oauth/authorize/client")
        .header("Authorization", BASIC)
        .header("Accept", ACCEPT)
        .form(&[("scope", "private public create edit delete interact upload purchased stats"), ("grant_type", "client_credentials")])
        .send()
        .await
        .ok()?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let token = body["access_token"].as_str().map(|s| s.to_string());
    tracing::info!("vimeo: гостевой токен {} (HTTP {})", if token.is_some() { "получен" } else { "не выдан" }, status);
    if let (Some(t), Ok(mut g)) = (&token, BEARER.lock()) {
        *g = Some(t.clone());
    }
    token
}

async fn info(http: &reqwest::Client, token: &str, id: &str) -> Value {
    match http
        .get(format!("https://api.vimeo.com/videos/{}", id))
        .header("Authorization", format!("Bearer {}", token))
        .header("Accept", ACCEPT)
        .send()
        .await
    {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(e) => {
            tracing::warn!("vimeo {}: запрос не прошёл: {}", id, e);
            Value::Null
        }
    }
}

pub async fn vimeo_handler(id: &str, password: Option<&str>, quality: &str) -> Value {
    let http = match common::client(APP_UA) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let Some(mut token) = bearer(&http, false).await else {
        return json!({ "error": "fetch.fail" });
    };
    let full_id = match password {
        Some(p) => format!("{}:{}", id, p),
        None => id.to_string(),
    };
    let mut data = info(&http, &token, &full_id).await;
    if data["error_code"].as_i64() == Some(8003) {
        if let Some(t) = bearer(&http, true).await {
            token = t;
            data = info(&http, &token, &full_id).await;
        }
    }
    if data.is_null() || data["error_code"].is_number() || data["error"].is_string() {
        tracing::warn!("vimeo {}: видео не отдано: {}", id, common::snippet(&data.to_string()));
        return json!({ "error": "content.video.unavailable" });
    }
    tracing::info!("vimeo {}: «{}»", id, data["name"].as_str().unwrap_or(""));
    let meta = json!({ "title": data["name"], "artist": data["user"]["name"] });

    // Прямые mp4: ближайшее к нужному качество, но не выше.
    let limit: u32 = if quality == "max" { u32::MAX } else { quality.parse().unwrap_or(1080) };
    let files: Vec<&Value> = data["files"]
        .as_array()
        .map(|l| l.iter().filter(|f| f["rendition"].as_str().map_or(false, |r| r.ends_with('p')) && f["link"].is_string()).collect())
        .unwrap_or_default();
    let h = |f: &Value| f["rendition"].as_str().and_then(|r| r.trim_end_matches('p').parse::<u32>().ok()).unwrap_or(0);
    let best = files
        .iter()
        .copied()
        .filter(|f| h(f) <= limit)
        .max_by_key(|f| h(f))
        .or_else(|| files.iter().copied().min_by_key(|f| h(f)));
    if let Some(f) = best {
        tracing::info!("vimeo {}: прямых файлов {}, выбрано {}", id, files.len(), f["rendition"].as_str().unwrap_or(""));
        return json!({
            "urls": f["link"],
            "filename": format!("vimeo_{}_{}x{}.mp4", id, f["width"], f["height"]),
            "audioFilename": format!("vimeo_{}_audio", id),
            "fileMetadata": meta,
        });
    }

    // Запасной путь: HLS из настроек плеера.
    let Some(config_url) = data["config_url"].as_str() else {
        tracing::warn!("vimeo {}: нет ни файлов, ни настроек плеера", id);
        return json!({ "error": "fetch.empty" });
    };
    let config: Value = match http.get(config_url).send().await {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(_) => Value::Null,
    };
    let hls = &config["request"]["files"]["hls"];
    let cdn = hls["default_cdn"].as_str().unwrap_or("akfire_interconnect_quic");
    let master = hls["cdns"][cdn]["url"]
        .as_str()
        .or_else(|| hls["cdns"].as_object().and_then(|o| o.values().find_map(|v| v["url"].as_str())));
    let Some(master) = master else {
        tracing::warn!("vimeo {}: в настройках плеера нет HLS", id);
        return json!({ "error": "fetch.empty" });
    };
    tracing::info!("vimeo {}: прямых файлов нет, качаю через HLS ({})", id, cdn);
    // У Vimeo звук в плейлисте отдельной дорожкой: отдаём главный плейлист, ffmpeg выберет лучшее сам.
    common::allow_hls(master, vec![]);
    json!({
        "urls": master,
        "isHLS": true,
        "filename": format!("vimeo_{}.mp4", id),
        "audioFilename": format!("vimeo_{}_audio", id),
        "fileMetadata": meta,
    })
}
