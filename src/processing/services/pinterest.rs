//! Pinterest: видео и картинки из пинов, короткие ссылки pin.it.

use serde_json::{json, Value};

use super::common;

async fn resolve_short(short: &str) -> Option<String> {
    let http = common::client_no_redirect(common::BROWSER_USER_AGENT).ok()?;
    let resp = http
        .get(format!("https://api.pinterest.com/url_shortener/{}/redirect/", short))
        .send()
        .await
        .ok()?;
    let location = resp.headers().get(reqwest::header::LOCATION)?.to_str().ok()?.to_string();
    tracing::info!("pinterest: короткая ссылка {}: HTTP {}, ведёт на {}", short, resp.status(), location.split('?').next().unwrap_or(""));
    let p = crate::processing::url::extract(&location)?;
    p.pattern_match.get("id").cloned()
}

pub async fn pinterest_handler(id: Option<&str>, short: Option<&str>, is_audio_only: bool) -> Value {
    let id = match (id, short) {
        (Some(id), _) => id.to_string(),
        (None, Some(s)) => match resolve_short(s).await {
            Some(id) => id,
            None => return json!({ "error": "fetch.short_link" }),
        },
        _ => return json!({ "error": "link.unsupported" }),
    };
    // Ссылки вида /pin/название--12345/: номер после "--".
    let id = id.rsplit("--").next().unwrap_or(&id).to_string();

    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let resp = match http.get(format!("https://www.pinterest.com/pin/{}/", id)).send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("pinterest {}: страница не открылась: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let html = resp.text().await.unwrap_or_default();
    tracing::info!("pinterest {}: HTTP {}, страница {} байт", id, status, html.len());
    if regex::Regex::new(r#""__typename"\s*:\s*"PinNotFound""#).unwrap().is_match(&html) {
        tracing::warn!("pinterest {}: пин не найден", id);
        return json!({ "error": "content.post.unavailable" });
    }

    let video = regex::Regex::new(r#""url":"(https://v1\.pinimg\.com/videos/[^"]*?\.mp4)""#)
        .unwrap()
        .captures_iter(&html)
        .map(|c| c[1].to_string())
        .next();
    if let Some(v) = video {
        tracing::info!("pinterest {}: найдено видео", id);
        return json!({ "urls": v, "filename": format!("pinterest_{}.mp4", id), "audioFilename": format!("pinterest_{}_audio", id) });
    }
    if is_audio_only {
        return json!({ "error": "content.no_audio" });
    }
    let image = regex::Regex::new(r#"src="(https://i\.pinimg\.com/[^"]*?\.(?:jpg|gif|png))""#)
        .unwrap()
        .captures_iter(&html)
        .map(|c| c[1].to_string())
        // Самая большая версия картинки лежит в папке originals.
        .max_by_key(|u| (u.contains("/originals/"), u.len()));
    match image {
        Some(u) => {
            tracing::info!("pinterest {}: найдена картинка", id);
            let ext = u.rsplit('.').next().unwrap_or("jpg").to_string();
            json!({ "urls": u, "isPhoto": true, "filename": format!("pinterest_{}.{}", id, ext) })
        }
        None => {
            tracing::warn!("pinterest {}: на странице нет ни видео, ни картинки", id);
            json!({ "error": "fetch.empty" })
        }
    }
}
