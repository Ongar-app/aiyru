//! Bluesky: видео (HLS, склеивает ffmpeg), фото и GIF из постов.

use serde_json::{json, Value};

use super::common;

pub async fn bluesky_handler(user: &str, post: &str, quality: &str, is_audio_only: bool) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let uri = format!("at://{}/app.bsky.feed.post/{}", user, post);
    let resp = match http
        .get("https://public.api.bsky.app/xrpc/app.bsky.feed.getPostThread")
        .query(&[("uri", uri.as_str()), ("depth", "0"), ("parentHeight", "0")])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("bluesky {}/{}: запрос не прошёл: {}", user, post, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if let Some(err) = body["error"].as_str() {
        tracing::warn!("bluesky {}/{}: HTTP {}, ошибка {} «{}»", user, post, status, err, body["message"].as_str().unwrap_or(""));
        return json!({ "error": if err == "InvalidRequest" { "link.unsupported" } else { "content.post.unavailable" } });
    }

    let embed = &body["thread"]["post"]["embed"];
    let kind = embed["$type"].as_str().unwrap_or("");
    tracing::info!("bluesky {}/{}: HTTP {}, вложение: {}", user, post, status, if kind.is_empty() { "нет" } else { kind });
    let safe_user = user.replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-', "_");
    let base = format!("bluesky_{}_{}", safe_user, post);

    // В посте с цитатой медиа лежит внутри "media".
    let media = if kind == "app.bsky.embed.recordWithMedia#view" { &embed["media"] } else { embed };
    let media_kind = media["$type"].as_str().unwrap_or("");

    match media_kind {
        "app.bsky.embed.video#view" => video(&http, media, &base, quality).await,
        "app.bsky.embed.images#view" => {
            if is_audio_only {
                return json!({ "error": "content.no_audio" });
            }
            let images: Vec<String> = media["images"]
                .as_array()
                .map(|l| l.iter().filter_map(|i| i["fullsize"].as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            match images.len() {
                0 => json!({ "error": "fetch.empty" }),
                1 => json!({ "urls": images[0], "isPhoto": true, "filename": format!("{}.jpg", base) }),
                _ => json!({
                    "picker": images.iter().enumerate().map(|(i, u)| json!({
                        "type": "photo", "url": u, "filename": format!("{}_{}.jpg", base, i + 1)
                    })).collect::<Vec<_>>(),
                }),
            }
        }
        "app.bsky.embed.external#view" => {
            // GIF с Tenor.
            let Some(mut u) = media["external"]["uri"].as_str().and_then(|s| reqwest::Url::parse(s).ok()) else {
                return json!({ "error": "fetch.empty" });
            };
            if u.host_str() != Some("media.tenor.com") {
                tracing::warn!("bluesky {}/{}: во вложении ссылка на сайт, а не видео", user, post);
                return json!({ "error": "fetch.empty" });
            }
            u.set_query(None);
            json!({ "urls": u.to_string(), "isPhoto": true, "filename": format!("{}.gif", base) })
        }
        _ => json!({ "error": "fetch.empty" }),
    }
}

async fn video(http: &reqwest::Client, media: &Value, base: &str, quality: &str) -> Value {
    let Some(playlist) = media["playlist"].as_str().filter(|p| p.starts_with("https://video.bsky.app/")) else {
        return json!({ "error": "fetch.empty" });
    };
    let master_url = playlist.replace("video.bsky.app/watch/", "video.cdn.bsky.app/hls/");
    let master = match http.get(&master_url).send().await {
        Ok(r) if r.status().is_success() => r.text().await.unwrap_or_default(),
        Ok(r) => {
            tracing::warn!("bluesky: плейлист ответил {}", r.status());
            return json!({ "error": "fetch.empty" });
        }
        Err(e) => {
            tracing::warn!("bluesky: плейлист не открылся: {}", e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let variants = common::hls_variants(&master, &master_url);
    let Some(v) = common::pick_hls(&variants, quality, false) else {
        tracing::warn!("bluesky: в плейлисте нет вариантов качества");
        return json!({ "error": "fetch.empty" });
    };
    tracing::info!("bluesky: вариантов качества {}, выбрано {}x{}", variants.len(), v.width, v.height);
    common::allow_hls(&v.url, vec![]);
    json!({
        "urls": v.url,
        "isHLS": true,
        "filename": format!("{}.mp4", base),
        "audioFilename": format!("{}_audio", base),
    })
}
