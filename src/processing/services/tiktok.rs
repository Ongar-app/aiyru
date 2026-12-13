//! TikTok: видео и фото-карусели.
//!
//! Открываем страницу ролика как обычный браузер и достаём из неё JSON
//! (__UNIVERSAL_DATA_FOR_REHYDRATION__). Файл потом надо качать с теми же cookie,
//! которые TikTok выдал вместе со страницей, иначе он отвечает 403.

use serde_json::{json, Value};

use super::common::{self, BROWSER_USER_AGENT};
use crate::processing::url;

const DATA_MARKER: &str = r#"<script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">"#;

/// Короткая ссылка (vt.tiktok.com/XXXX) → номер ролика.
async fn resolve_short(short: &str) -> Result<String, &'static str> {
    let http = common::client_no_redirect(BROWSER_USER_AGENT).map_err(|_| "fetch.critical")?;
    let mut current = format!("https://vt.tiktok.com/{}/", short);
    for _ in 0..4 {
        let resp = match http.get(&current).send().await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("tiktok: короткая ссылка {}: запрос не прошёл: {}", short, e);
                return Err("fetch.critical");
            }
        };
        let status = resp.status();
        let location = resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let body = resp.text().await.unwrap_or_default();
        // Иногда вместо редиректа приходит <a href="https://www.tiktok.com/...">.
        let target = location.or_else(|| {
            body.split("href=\"").nth(1).and_then(|s| s.split('"').next()).map(|s| s.replace("&amp;", "&"))
        });
        tracing::info!("tiktok: короткая ссылка {}: HTTP {}, ведёт на {:?}", short, status, target);
        let Some(target) = target else { break };
        if let Some(p) = url::extract(&target) {
            if p.host == "tiktok" {
                if let Some(id) = p.pattern_match.get("postId") {
                    return Ok(id.clone());
                }
            }
        }
        current = target;
    }
    Err("fetch.short_link")
}

pub async fn tiktok_handler(post_id: Option<&str>, short_link: Option<&str>, is_audio_only: bool) -> Value {
    let post_id = match (post_id, short_link) {
        (Some(id), _) => id.to_string(),
        (None, Some(short)) => match resolve_short(short).await {
            Ok(id) => id,
            Err(code) => return json!({ "error": code }),
        },
        _ => return json!({ "error": "link.unsupported" }),
    };

    let http = match common::client(BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };

    // Адрес всегда /video/, даже для фото-каруселей.
    let page_url = format!("https://www.tiktok.com/@i/video/{}", post_id);
    let resp = match http
        .get(&page_url)
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("tiktok {}: страница не открылась: {}", post_id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let cookies = common::cookies_from(&resp);
    let html = resp.text().await.unwrap_or_default();
    tracing::info!(
        "tiktok {}: HTTP {}, страница {} байт, cookie: {}",
        post_id,
        status,
        html.len(),
        cookies.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", ")
    );

    let Some(json_text) = html.split(DATA_MARKER).nth(1).and_then(|s| s.split("</script>").next()) else {
        tracing::warn!("tiktok {}: на странице нет данных ролика. Начало ответа: {}", post_id, common::snippet(&html));
        return json!({ "error": "fetch.fail" });
    };
    let data: Value = match serde_json::from_str(json_text) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("tiktok {}: данные ролика не разобрать: {}", post_id, e);
            return json!({ "error": "fetch.fail" });
        }
    };

    let detail = &data["__DEFAULT_SCOPE__"]["webapp.video-detail"];
    if detail.is_null() {
        tracing::warn!("tiktok {}: в данных нет webapp.video-detail", post_id);
        return json!({ "error": "fetch.fail" });
    }
    let status_msg = detail["statusMsg"].as_str().unwrap_or("");
    if !status_msg.is_empty() {
        tracing::warn!("tiktok {}: TikTok ответил «{}» (код {})", post_id, status_msg, detail["statusCode"]);
        return json!({ "error": "content.post.unavailable" });
    }
    let item = &detail["itemInfo"]["itemStruct"];
    if item["isContentClassified"].as_bool() == Some(true) {
        tracing::warn!("tiktok {}: ролик 18+, без входа не отдают", post_id);
        return json!({ "error": "content.post.age" });
    }
    if item["author"].is_null() {
        tracing::warn!("tiktok {}: пустые данные ролика", post_id);
        return json!({ "error": "fetch.empty" });
    }

    let author = item["author"]["uniqueId"].as_str().unwrap_or("user");
    let base = format!("tiktok_{}_{}", author, post_id);

    // Файлы TikTok отдаёт только с cookie страницы и Referer.
    let mut download_headers = vec![("Referer".to_string(), "https://www.tiktok.com/".to_string())];
    if !cookies.is_empty() {
        download_headers.push(("Cookie".to_string(), common::cookie_header(&cookies)));
    }
    download_headers.push(("User-Agent".to_string(), BROWSER_USER_AGENT.to_string()));
    let remember = |u: &str| common::remember_headers(u, download_headers.clone());

    // Фото-карусель.
    let images: Vec<String> = item["imagePost"]["images"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|img| {
                    let urls = img["imageURL"]["urlList"].as_array()?;
                    urls.iter()
                        .filter_map(|u| u.as_str())
                        .find(|u| u.contains(".jpeg?"))
                        .or_else(|| urls.first().and_then(|u| u.as_str()))
                        .map(|s| s.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    let music = item["music"]["playUrl"].as_str().filter(|s| !s.is_empty()).map(|s| s.to_string());

    if !images.is_empty() {
        tracing::info!("tiktok {}: фото-карусель, картинок: {}, музыка: {}", post_id, images.len(), music.is_some());
        let mut picker: Vec<Value> = Vec::new();
        if !is_audio_only {
            for (i, u) in images.iter().enumerate() {
                remember(u);
                picker.push(json!({ "type": "photo", "url": u, "filename": format!("{}_photo_{}.jpg", base, i + 1) }));
            }
        }
        if let Some(m) = &music {
            remember(m);
            let ext = if m.contains("audio_mpeg") || m.contains(".mp3") { "mp3" } else { "m4a" };
            picker.push(json!({ "type": "audio", "url": m, "filename": format!("{}_audio.{}", base, ext) }));
        }
        if picker.is_empty() {
            return json!({ "error": "fetch.empty" });
        }
        return json!({ "picker": picker, "filename": format!("{}.jpg", base) });
    }

    // Обычное видео. Сначала playAddr (h264, открывается везде), потом запасные варианты.
    let video = &item["video"];
    let play = video["playAddr"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| video["downloadAddr"].as_str().filter(|s| !s.is_empty()))
        .or_else(|| {
            video["bitrateInfo"].as_array().and_then(|list| {
                list.iter()
                    .filter_map(|b| b["PlayAddr"]["UrlList"].as_array()?.first()?.as_str())
                    .next()
            })
        })
        .map(|s| s.to_string());

    let Some(play) = play else {
        tracing::warn!("tiktok {}: в данных нет ссылки на видео", post_id);
        return json!({ "error": "fetch.empty" });
    };
    tracing::info!(
        "tiktok {}: видео найдено ({}x{}), автор @{}",
        post_id,
        video["width"],
        video["height"],
        author
    );
    remember(&play);

    json!({
        "urls": play,
        "filename": format!("{}.mp4", base),
        "audioFilename": format!("{}_audio", base),
        "fileMetadata": { "title": item["desc"], "artist": author },
    })
}
