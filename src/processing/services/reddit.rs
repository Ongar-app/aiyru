//! Reddit: видео (v.redd.it) и GIF из постов.
//!
//! У видео Reddit картинка и звук лежат отдельно: ищем файл звука рядом с видео
//! и склеиваем ffmpeg. Если звука нет, отдаём видео как есть.

use serde_json::{json, Value};

use super::common;

/// Короткие ссылки (/r/x/s/ID, v.redd.it/ID) → номер поста.
async fn resolve(url: &str) -> Option<String> {
    let http = common::client(common::BROWSER_USER_AGENT).ok()?;
    let resp = http.get(url).send().await.ok()?;
    let final_url = resp.url().to_string();
    tracing::info!("reddit: ссылка {} привела к {}", url, final_url.split('?').next().unwrap_or(""));
    let p = crate::processing::url::extract(&final_url)?;
    p.pattern_match.get("id").cloned()
}

async fn exists(http: &reqwest::Client, url: &str) -> bool {
    match http.head(url).send().await {
        Ok(r) => r.status().is_success(),
        Err(_) => false,
    }
}

pub async fn reddit_handler(
    id: Option<&str>,
    sub: Option<&str>,
    share_id: Option<&str>,
    short_id: Option<&str>,
) -> Value {
    let id = match (id, share_id, short_id) {
        (Some(id), _, _) => id.to_string(),
        (None, Some(share), _) => {
            match resolve(&format!("https://www.reddit.com/r/{}/s/{}", sub.unwrap_or("all"), share)).await {
                Some(id) => id,
                None => return json!({ "error": "fetch.short_link" }),
            }
        }
        (None, None, Some(short)) => match resolve(&format!("https://www.reddit.com/video/{}", short)).await {
            Some(id) => id,
            None => return json!({ "error": "fetch.short_link" }),
        },
        _ => return json!({ "error": "link.unsupported" }),
    };

    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let resp = match http
        .get(format!("https://www.reddit.com/comments/{}.json", id))
        .header("Accept", "application/json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("reddit {}: запрос не прошёл: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let post = &body[0]["data"]["children"][0]["data"];
    if post.is_null() {
        tracing::warn!("reddit {}: HTTP {}, поста нет: {}", id, status, common::snippet(&text));
        return json!({ "error": if status.as_u16() == 403 || status.as_u16() == 429 { "reddit.blocked" } else { "fetch.fail" } });
    }
    let name = match sub {
        Some(s) => format!("reddit_{}_{}", s.to_lowercase(), id),
        None => format!("reddit_{}", id),
    };

    if let Some(gif) = post["url"].as_str().filter(|u| u.ends_with(".gif")) {
        tracing::info!("reddit {}: HTTP {}, это GIF", id, status);
        return json!({ "urls": gif, "isPhoto": true, "filename": format!("{}.gif", name) });
    }

    let rv = if post["secure_media"]["reddit_video"].is_object() {
        &post["secure_media"]["reddit_video"]
    } else {
        // Репост: видео лежит в исходном посте.
        &post["crosspost_parent_list"][0]["secure_media"]["reddit_video"]
    };
    let Some(fallback) = rv["fallback_url"].as_str() else {
        tracing::warn!("reddit {}: HTTP {}, в посте нет видео Reddit", id, status);
        return json!({ "error": "fetch.empty" });
    };
    let video = fallback.split('?').next().unwrap_or(fallback).to_string();
    tracing::info!("reddit {}: HTTP {}, видео {}x{}", id, status, rv["width"], rv["height"]);

    // Где может лежать звук: имена файлов менялись со временем.
    let base = video.rsplit_once('/').map(|(b, _)| b.to_string()).unwrap_or_default();
    let candidates = [
        format!("{}/DASH_AUDIO_128.mp4", base),
        format!("{}/DASH_AUDIO_64.mp4", base),
        format!("{}/DASH_audio.mp4", base),
        format!("{}/audio", base),
    ];
    let mut audio = None;
    for c in candidates {
        if exists(&http, &c).await {
            audio = Some(c);
            break;
        }
    }
    tracing::info!("reddit {}: звук {}", id, audio.as_deref().map(|a| a.rsplit('/').next().unwrap_or("")).unwrap_or("не найден"));

    match audio {
        Some(a) => json!({
            "urls": [video, a],
            "type": "merge",
            "filename": format!("{}.mp4", name),
            "audioFilename": format!("{}_audio", name),
        }),
        None => json!({ "urls": video, "filename": format!("{}.mp4", name) }),
    }
}
