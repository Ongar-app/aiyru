//! Loom: записи экрана по ссылке loom.com/share/ID.

use serde_json::{json, Value};

use super::common;

async fn ask(http: &reqwest::Client, id: &str, kind: &str, body: Value) -> Option<String> {
    let resp = http
        .post(format!("https://www.loom.com/api/campaigns/sessions/{}/{}", id, kind))
        .header("Origin", "https://www.loom.com")
        .header("Referer", format!("https://www.loom.com/share/{}", id))
        .header("Cookie", format!("loom_referral_video={};", id))
        .header("x-loom-request-source", "loom_web_be851af")
        .json(&body)
        .send()
        .await;
    let resp = match resp {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("loom {} [{}]: запрос не прошёл: {}", id, kind, e);
            return None;
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let url = v["url"].as_str().filter(|u| u.contains(".mp4")).map(|s| s.to_string());
    if url.is_some() {
        tracing::info!("loom {} [{}]: HTTP {}, ссылка на mp4 получена", id, kind, status);
    } else {
        tracing::info!("loom {} [{}]: HTTP {}, ссылки нет: {}", id, kind, status, common::snippet(&text));
    }
    url
}

pub async fn loom_handler(id: &str) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let mut url = ask(&http, id, "transcoded-url", json!({
        "force_original": false, "password": null, "anonID": null, "deviceID": null
    })).await;
    if url.is_none() {
        url = ask(&http, id, "raw-url", json!({
            "anonID": common::random_uuid(), "client_name": "web", "client_version": "be851af",
            "deviceID": null, "force_original": false, "password": null,
            "supported_mime_types": ["video/mp4"]
        })).await;
    }
    match url {
        Some(u) => json!({ "urls": u, "filename": format!("loom_{}.mp4", id), "audioFilename": format!("loom_{}_audio", id) }),
        None => json!({ "error": "fetch.empty" }),
    }
}
