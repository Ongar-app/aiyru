//! Dailymotion: берём гостевой токен приложения для iPhone, спрашиваем GraphQL
//! ссылку на плейлист HLS и выбираем качество. Скачивает и склеивает ffmpeg.

use serde_json::{json, Value};
use std::sync::Mutex;

use super::common;

const USER_AGENT: &str = "dailymotion/240213162706 CFNetwork/1492.0.1 Darwin/23.3.0";
const BASIC_AUTH: &str = "Basic MGQyZDgyNjQwOWFmOWU3MmRiNWQ6ODcxNmJmYTVjYmEwMmUwMGJkYTVmYTg1NTliNDIwMzQ3NzIyYWMzYQ==";

static TOKEN: Mutex<Option<(String, i64)>> = Mutex::new(None);

async fn get_token(http: &reqwest::Client) -> Option<String> {
    let now = chrono::Utc::now().timestamp();
    if let Some((t, exp)) = TOKEN.lock().ok().and_then(|g| g.clone()) {
        if exp - 30 > now {
            return Some(t);
        }
    }
    let resp = http
        .post("https://graphql.api.dailymotion.com/oauth/token")
        .header("Authorization", BASIC_AUTH)
        .header("Content-Type", "application/x-www-form-urlencoded; charset=utf-8")
        .body("traffic_segment=&grant_type=client_credentials")
        .send()
        .await;
    let resp = match resp {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("dailymotion: запрос токена не прошёл: {}", e);
            return None;
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let token = body["access_token"].as_str()?.to_string();
    let exp = now + body["expires_in"].as_i64().unwrap_or(3600);
    tracing::info!("dailymotion: получен гостевой токен (HTTP {})", status);
    if let Ok(mut g) = TOKEN.lock() {
        *g = Some((token.clone(), exp));
    }
    Some(token)
}

pub async fn dailymotion_handler(id: &str, quality: &str) -> Value {
    let http = match common::client(USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let Some(token) = get_token(&http).await else {
        return json!({ "error": "fetch.fail" });
    };

    let query = "query Media($xid: String!, $password: String) { media(xid: $xid, password: $password) { __typename ... on Video { xid hlsURL duration title channel { displayName } } } }";
    let resp = match http
        .post("https://graphql.api.dailymotion.com/")
        .header("Authorization", format!("Bearer {}", token))
        .header("X-DM-AppInfo-Version", "7.16.0_240213162706")
        .header("X-DM-AppInfo-Type", "iosapp")
        .header("X-DM-AppInfo-Id", "com.dailymotion.dailymotion")
        .json(&json!({ "operationName": "Media", "query": query, "variables": { "xid": id } }))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("dailymotion {}: запрос не прошёл: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let media = &body["data"]["media"];
    let hls = media["hlsURL"].as_str().unwrap_or("");
    if media["__typename"] != "Video" || hls.is_empty() {
        tracing::warn!("dailymotion {}: HTTP {}, видео нет: {}", id, status, common::snippet(&text));
        return json!({ "error": "content.video.unavailable" });
    }
    tracing::info!("dailymotion {}: HTTP {}, «{}»", id, status, media["title"].as_str().unwrap_or(""));

    let master = match http.get(hls).send().await {
        Ok(r) => r.text().await.unwrap_or_default(),
        Err(e) => {
            tracing::warn!("dailymotion {}: плейлист не открылся: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let variants = common::hls_variants(&master, hls);
    let Some(v) = common::pick_hls(&variants, quality, true) else {
        tracing::warn!("dailymotion {}: в плейлисте нет вариантов: {}", id, common::snippet(&master));
        return json!({ "error": "fetch.empty" });
    };
    tracing::info!("dailymotion {}: вариантов {}, выбрано {}x{}", id, variants.len(), v.width, v.height);
    common::allow_hls(&v.url, vec![]);

    json!({
        "urls": v.url,
        "isHLS": true,
        "filename": format!("dailymotion_{}_{}p.mp4", id, if v.width > 0 { v.width.min(v.height) } else { v.height }),
        "audioFilename": format!("dailymotion_{}_audio", id),
        "fileMetadata": { "title": media["title"], "artist": media["channel"]["displayName"] },
    })
}
