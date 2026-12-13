//! Snapchat: Spotlight и публичные истории.

use serde_json::{json, Value};

use super::common;

async fn page(http: &reqwest::Client, url: &str) -> Option<String> {
    match http.get(url).send().await {
        Ok(r) => {
            let status = r.status();
            let html = r.text().await.unwrap_or_default();
            tracing::info!("snapchat: {} → HTTP {}, {} байт", url, status, html.len());
            Some(html)
        }
        Err(e) => {
            tracing::warn!("snapchat: {} не открылась: {}", url, e);
            None
        }
    }
}

fn next_data(html: &str) -> Value {
    html.split(r#"<script id="__NEXT_DATA__" type="application/json">"#)
        .nth(1)
        .and_then(|s| s.split("</script>").next())
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null)
}

fn snap_file(snap: &Value, name: &str) -> Option<(String, String, String)> {
    let url = snap["snapUrls"]["mediaUrl"].as_str()?.to_string();
    if snap["snapMediaType"].as_i64() == Some(0) {
        Some(("photo".into(), url, format!("{}.jpg", name)))
    } else {
        Some(("video".into(), url, format!("{}.mp4", name)))
    }
}

async fn spotlight(http: &reqwest::Client, id: &str) -> Value {
    let Some(html) = page(http, &format!("https://www.snapchat.com/spotlight/{}", id)).await else {
        return json!({ "error": "fetch.critical" });
    };
    let re = regex::Regex::new(r#"<link[^>]*rel="preload"[^>]*href="([^"]+)"[^>]*as="video""#).unwrap();
    let url = re
        .captures(&html)
        .map(|c| common::html_unescape(&c[1]))
        .or_else(|| {
            // Запасной путь: ссылка на видео в данных страницы.
            let d = next_data(&html);
            let s = d.to_string();
            regex::Regex::new(r#""mediaUrl":"(https://[^"]+\.sc-cdn\.net/[^"]+)""#)
                .ok()?
                .captures(&s)
                .map(|c| c[1].to_string())
        });
    match url {
        Some(u) => {
            tracing::info!("snapchat spotlight {}: видео найдено", id);
            json!({ "urls": u, "filename": format!("snapchat_{}.mp4", id), "audioFilename": format!("snapchat_{}_audio", id) })
        }
        None => {
            tracing::warn!("snapchat spotlight {}: на странице нет видео", id);
            json!({ "error": "fetch.empty" })
        }
    }
}

async fn story(http: &reqwest::Client, user: &str, story_id: Option<&str>) -> Value {
    let url = match story_id {
        Some(s) => format!("https://www.snapchat.com/add/{}/{}", user, s),
        None => format!("https://www.snapchat.com/add/{}", user),
    };
    let Some(html) = page(http, &url).await else {
        return json!({ "error": "fetch.critical" });
    };
    let data = next_data(&html);
    let props = &data["props"]["pageProps"];

    if let Some(sid) = story_id {
        let found = props["story"]["snapList"]
            .as_array()
            .and_then(|l| l.iter().find(|s| s["snapId"]["value"] == sid))
            .and_then(|s| snap_file(s, &format!("snapchat_{}", sid)));
        if let Some((kind, u, name)) = found {
            tracing::info!("snapchat {}: найдена история ({})", user, kind);
            return json!({ "urls": u, "filename": name, "isPhoto": kind == "photo" });
        }
    }
    let snaps = props["story"]["snapList"]
        .as_array()
        .or_else(|| props["curatedHighlights"][0]["snapList"].as_array())
        .cloned()
        .unwrap_or_default();
    let files: Vec<Value> = snaps
        .iter()
        .enumerate()
        .filter_map(|(i, s)| snap_file(s, &format!("snapchat_{}_{}", user, i + 1)))
        .map(|(kind, u, name)| json!({ "type": kind, "url": u, "filename": name }))
        .collect();
    tracing::info!("snapchat {}: историй найдено {}", user, files.len());
    match files.len() {
        0 => json!({ "error": "fetch.empty" }),
        1 => json!({ "urls": files[0]["url"], "filename": files[0]["filename"], "isPhoto": files[0]["type"] == "photo" }),
        _ => json!({ "picker": files }),
    }
}

pub async fn snapchat_handler(
    spotlight_id: Option<&str>,
    user: Option<&str>,
    story_id: Option<&str>,
    short: Option<&str>,
) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    if let Some(s) = short {
        // Короткая ссылка: смотрим, куда она ведёт, и разбираем заново.
        let resolved = match http.get(format!("https://t.snapchat.com/{}", s)).send().await {
            Ok(r) => r.url().to_string(),
            Err(e) => {
                tracing::warn!("snapchat: короткая ссылка {} не открылась: {}", s, e);
                return json!({ "error": "fetch.short_link" });
            }
        };
        tracing::info!("snapchat: короткая ссылка {} ведёт на {}", s, resolved.split('?').next().unwrap_or(""));
        let Some(p) = crate::processing::url::extract(&resolved).filter(|p| p.host == "snapchat" && !p.pattern_match.contains_key("shortLink")) else {
            return json!({ "error": "fetch.short_link" });
        };
        let pm = p.pattern_match;
        return match (pm.get("spotlightId"), pm.get("username")) {
            (Some(id), _) => spotlight(&http, id).await,
            (None, Some(u)) => story(&http, u, pm.get("storyId").map(|s| s.as_str())).await,
            _ => json!({ "error": "fetch.short_link" }),
        };
    }
    match (spotlight_id, user) {
        (Some(id), _) => spotlight(&http, id).await,
        (None, Some(u)) => story(&http, u, story_id).await,
        _ => json!({ "error": "link.unsupported" }),
    }
}
