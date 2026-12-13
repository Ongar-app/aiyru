//! VK и VK Видео.
//!
//! Берём анонимный токен от имени приложения VK Видео для iPhone (как делают
//! открытые загрузчики) и спрашиваем у API ссылки на mp4 разного качества.
//! Сами файлы потом качаются с тем же User-Agent.

use rand::Rng;
use serde_json::{json, Value};
use std::sync::Mutex;

use super::common;

const AUTH_URL: &str = "https://api.vk.ru/method/auth.getAnonymToken";
const VIDEO_API_URL: &str = "https://api.vkvideo.ru/method/video.get";
const CLIENT_ID: &str = "51552953";
const CLIENT_SECRET: &str = "qgr0yWwXCrsxA1jnRtRX";
const API_VERSION: &str = "5.274";

/// User-Agent приложения VK Видео: с ним отвечает API и отдаются файлы.
pub const VK_USER_AGENT: &str = "com.vk.vkvideo.prod/1955 (iPhone, iOS 16.7.15, iPhone10,4, Scale/2.0) SAK/1.135";

const RESOLUTIONS: &[u32] = &[2160, 1440, 1080, 720, 480, 360, 240, 144];

#[derive(Clone, Default)]
struct Token {
    token: String,
    expires_at: i64,
    device_id: String,
}

static TOKEN: Mutex<Option<Token>> = Mutex::new(None);

fn random_device_id() -> String {
    let b: [u8; 16] = rand::thread_rng().gen();
    let h: String = b.iter().map(|x| format!("{:02X}", x)).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

async fn get_token(http: &reqwest::Client) -> Result<Token, &'static str> {
    let now = chrono::Utc::now().timestamp();
    if let Some(t) = TOKEN.lock().ok().and_then(|g| g.clone()) {
        if t.expires_at - 10 > now {
            return Ok(t);
        }
    }

    let device_id = random_device_id();
    let resp = http
        .get(AUTH_URL)
        .query(&[
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
            ("device_id", device_id.as_str()),
            ("v", API_VERSION),
        ])
        .send()
        .await
        .map_err(|e| {
            tracing::warn!("vk: запрос токена не прошёл: {}", e.without_url());
            "fetch.critical"
        })?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let token = body["response"]["token"].as_str().unwrap_or("");
    let expires_at = body["response"]["expired_at"].as_i64().unwrap_or(0);
    if token.is_empty() {
        tracing::warn!("vk: токен не выдан, HTTP {}: {}", status, common::snippet(&text));
        return Err("fetch.fail");
    }
    tracing::info!("vk: получен анонимный токен (HTTP {})", status);
    let t = Token { token: token.to_string(), expires_at, device_id };
    if let Ok(mut g) = TOKEN.lock() {
        *g = Some(t.clone());
    }
    Ok(t)
}

fn forget_token() {
    if let Ok(mut g) = TOKEN.lock() {
        *g = None;
    }
}

/// Выбирает лучшее качество, не выше запрошенного.
fn pick_quality(files: &Value, quality: &str) -> Option<(u32, String)> {
    let limit: u32 = if quality == "max" { RESOLUTIONS[0] } else { quality.parse().unwrap_or(1080) };
    let available = || RESOLUTIONS.iter().filter_map(|r| {
        files[format!("mp4_{}", r)].as_str().filter(|s| !s.is_empty()).map(|u| (*r, u.to_string()))
    });
    // Если всё выше лимита (например, есть только 1080, а просили 360), берём самое низкое.
    available().find(|(r, _)| *r <= limit).or_else(|| available().last())
}

pub async fn vk_handler(owner_id: &str, video_id: &str, access_key: Option<&str>, quality: &str) -> Value {
    let http = match common::client(VK_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let id = match access_key {
        Some(k) => format!("{}_{}_{}", owner_id, video_id, k),
        None => format!("{}_{}", owner_id, video_id),
    };

    let mut body = Value::Null;
    for attempt in 0..2 {
        let token = match get_token(&http).await {
            Ok(t) => t,
            Err(code) => return json!({ "error": code }),
        };
        let resp = match http
            .post(VIDEO_API_URL)
            .form(&[
                ("anonymous_token", token.token.as_str()),
                ("device_id", token.device_id.as_str()),
                ("lang", "ru"),
                ("v", API_VERSION),
                ("videos", id.as_str()),
            ])
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("vk {}: запрос видео не прошёл: {}", id, e);
                return json!({ "error": "fetch.critical" });
            }
        };
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        body = serde_json::from_str(&text).unwrap_or(Value::Null);
        if let Some(err) = body.get("error") {
            tracing::warn!(
                "vk {}: API ответил ошибкой {} «{}»",
                id,
                err["error_code"],
                err["error_msg"].as_str().unwrap_or("")
            );
            // Токен протух: берём новый и пробуем ещё раз.
            if attempt == 0 && matches!(err["error_code"].as_i64(), Some(5) | Some(1116)) {
                forget_token();
                continue;
            }
            return json!({ "error": "fetch.fail" });
        }
        tracing::info!(
            "vk {}: HTTP {}, найдено видео: {}",
            id,
            status,
            body["response"]["items"].as_array().map_or(0, |a| a.len())
        );
        if body.is_null() {
            tracing::warn!("vk {}: непонятный ответ: {}", id, common::snippet(&text));
        }
        break;
    }

    let items = body["response"]["items"].as_array().cloned().unwrap_or_default();
    if items.len() != 1 {
        return json!({ "error": "fetch.empty" });
    }
    let video = &items[0];

    if let Some(r) = video.get("restriction").filter(|r| !r.is_null()) {
        let title = r["title"].as_str().unwrap_or("");
        tracing::warn!("vk {}: видео ограничено: «{}»", id, title);
        if title.ends_with("country") || title.ends_with("region.") || title.contains("стране") || title.contains("регион") {
            return json!({ "error": "content.video.region" });
        }
        if title == "Processing video" || title.contains("обрабатывается") {
            return json!({ "error": "fetch.empty" });
        }
        return json!({ "error": "content.video.unavailable" });
    }

    let files = &video["files"];
    let names: Vec<&str> = files.as_object().map(|o| o.keys().map(|k| k.as_str()).collect()).unwrap_or_default();
    tracing::info!("vk {}: «{}», файлы: {}", id, video["title"].as_str().unwrap_or(""), names.join(", "));

    let Some((res, url)) = pick_quality(files, quality) else {
        if let Some(ext) = files.get("external") {
            tracing::warn!("vk {}: это видео с другого сайта (external), VK его не хранит. Оригинал: {}", id, ext);
            return json!({ "error": "content.video.external" });
        }
        return json!({ "error": "fetch.empty" });
    };
    tracing::info!("vk {}: выбрано {}p", id, res);
    common::remember_headers(&url, vec![("User-Agent".into(), VK_USER_AGENT.into())]);

    json!({
        "urls": url,
        "filename": format!("vk_{}_{}p.mp4", id, res),
        "audioFilename": format!("vk_{}_audio", id),
        "fileMetadata": { "title": video["title"].as_str().map(|s| s.trim()) },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_best_quality_not_above_limit() {
        let files = json!({ "mp4_360": "a", "mp4_720": "b", "mp4_1080": "c", "hls": "h" });
        assert_eq!(pick_quality(&files, "720").unwrap().0, 720);
        assert_eq!(pick_quality(&files, "max").unwrap().0, 1080);
        assert_eq!(pick_quality(&files, "1440").unwrap().0, 1080);
        let only_hd = json!({ "mp4_1080": "c" });
        assert_eq!(pick_quality(&only_hd, "360").unwrap().0, 1080);
        assert!(pick_quality(&json!({ "hls": "h" }), "720").is_none());
    }

    #[test]
    fn device_id_looks_like_uuid() {
        let id = random_device_id();
        assert_eq!(id.len(), 36);
        assert_eq!(id.matches('-').count(), 4);
    }
}
