//! Twitch: клипы (clips.twitch.tv/... и twitch.tv/канал/clip/...).

use serde_json::{json, Value};

use super::common;

const GQL: &str = "https://gql.twitch.tv/gql";
const CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";

pub async fn twitch_handler(slug: &str, quality: &str) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let query = format!(
        r#"{{ clip(slug: "{}") {{ id title durationSeconds broadcaster {{ login }} videoQualities {{ quality sourceURL }} }} }}"#,
        slug.replace('"', "")
    );
    let meta: Value = match http.post(GQL).header("Client-ID", CLIENT_ID).json(&json!({ "query": query })).send().await {
        Ok(r) => {
            let status = r.status();
            let v = r.json().await.unwrap_or(Value::Null);
            tracing::info!("twitch {}: данные клипа HTTP {}", slug, status);
            v
        }
        Err(e) => {
            tracing::warn!("twitch {}: запрос не прошёл: {}", slug, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let clip = &meta["data"]["clip"];
    let qualities = clip["videoQualities"].as_array().cloned().unwrap_or_default();
    if clip.is_null() || qualities.is_empty() {
        tracing::warn!("twitch {}: клип не найден: {}", slug, common::snippet(&meta.to_string()));
        return json!({ "error": "content.video.unavailable" });
    }

    let token: Value = match http
        .post(GQL)
        .header("Client-ID", CLIENT_ID)
        .json(&json!([{
            "operationName": "VideoAccessToken_Clip",
            "variables": { "slug": slug },
            "extensions": { "persistedQuery": { "version": 1, "sha256Hash": "36b89d2507fce29e5ca551df756d27c1cfe079e2609642b4390aa4c35796eb11" } }
        }]))
        .send()
        .await
    {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(e) => {
            tracing::warn!("twitch {}: токен не выдан: {}", slug, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let access = &token[0]["data"]["clip"]["playbackAccessToken"];
    let (Some(sig), Some(value)) = (access["signature"].as_str(), access["value"].as_str()) else {
        tracing::warn!("twitch {}: в ответе нет токена: {}", slug, common::snippet(&token.to_string()));
        return json!({ "error": "fetch.fail" });
    };

    let limit: u32 = if quality == "max" { u32::MAX } else { quality.parse().unwrap_or(1080) };
    let q = |v: &Value| v["quality"].as_str().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let best = qualities
        .iter()
        .filter(|v| q(v) <= limit)
        .max_by_key(|v| q(v))
        .or_else(|| qualities.iter().min_by_key(|v| q(v)))
        .unwrap();
    tracing::info!("twitch {}: «{}», выбрано {}p", slug, clip["title"].as_str().unwrap_or(""), q(best));
    let mut url = match reqwest::Url::parse(best["sourceURL"].as_str().unwrap_or("")) {
        Ok(u) => u,
        Err(_) => return json!({ "error": "fetch.empty" }),
    };
    url.query_pairs_mut().append_pair("sig", sig).append_pair("token", value);
    let id = clip["id"].as_str().unwrap_or(slug);
    json!({
        "urls": url.to_string(),
        "filename": format!("twitchclip_{}_{}p.mp4", id, q(best)),
        "audioFilename": format!("twitchclip_{}_audio", id),
        "fileMetadata": { "title": clip["title"], "artist": clip["broadcaster"]["login"] },
    })
}
