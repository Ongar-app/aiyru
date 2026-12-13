//! TikTok: видео и фото-карусели.
//!
//! Открываем страницу ролика как обычный браузер и достаём из неё JSON
//! (__UNIVERSAL_DATA_FOR_REHYDRATION__). Файл потом надо качать с теми же cookie,
//! которые TikTok выдал вместе со страницей, иначе он отвечает 403.

use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD};
use base64::engine::DecodePaddingMode;
use base64::{alphabet, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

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

/// Достаёт JSON с данными ролика из страницы.
fn extract_data_json(html: &str) -> Option<&str> {
    html.split(DATA_MARKER).nth(1).and_then(|s| s.split("</script>").next())
}

/// Открывает страницу ролика. Cookie из ответа добавляются в `cookies`,
/// `extra` (cookie проверки на робота) уходят только в этот запрос.
async fn fetch_page(
    http: &reqwest::Client,
    page_url: &str,
    post_id: &str,
    cookies: &mut Vec<(String, String)>,
    extra: &[(String, String)],
) -> Option<String> {
    let mut send: Vec<(String, String)> = cookies.clone();
    send.extend(extra.iter().cloned());
    let mut req = http
        .get(page_url)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Sec-Fetch-Mode", "navigate")
        .header("Sec-Fetch-Dest", "document")
        .header("Sec-Fetch-Site", "none")
        .header("Upgrade-Insecure-Requests", "1");
    if !send.is_empty() {
        req = req.header("Cookie", common::cookie_header(&send));
    }
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("tiktok {}: страница не открылась: {}", post_id, e);
            return None;
        }
    };
    let status = resp.status();
    let final_path = resp.url().path().to_string();
    for (name, value) in common::cookies_from(&resp) {
        cookies.retain(|(k, _)| *k != name);
        cookies.push((name, value));
    }
    let html = resp.text().await.unwrap_or_default();
    tracing::info!(
        "tiktok {}: HTTP {}, страница {} байт, cookie: {}",
        post_id,
        status,
        html.len(),
        cookies.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", ")
    );
    if final_path.starts_with("/login") {
        tracing::warn!("tiktok {}: TikTok перекинул на страницу входа", post_id);
    }
    Some(html)
}

/// Значение атрибута `attr` у тега с id="…".
fn attr_by_id(html: &str, id: &str, attr: &str) -> Option<String> {
    let needle = format!("id=\"{}\"", id);
    let pos = html.find(&needle)?;
    let start = html[..pos].rfind('<')?;
    let end = pos + html[pos..].find('>')?;
    let tag = &html[start..end];
    let key = format!(" {}=\"", attr);
    let from = tag.find(&key)? + key.len();
    let value = &tag[from..];
    Some(value[..value.find('"')?].to_string())
}

/// Решает задачку SlardarWAF (по образцу yt-dlp `_solve_challenge_and_set_cookies`).
/// В теге id="cs" лежит JSON в base64: нужно найти число i от 0 до 1 000 000, при котором
/// sha256(base64decode(v.a) + i) == base64decode(v.c). Ответ кладём в поле "d",
/// весь JSON в base64 отправляем cookie с именем из тега id="wci".
fn solve_waf_challenge(html: &str) -> Option<Vec<(String, String)>> {
    let lenient = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let raw = attr_by_id(html, "cs", "class")?;
    let decoded = lenient.decode(raw.trim().trim_end_matches('=')).ok()?;
    let mut data: Value = serde_json::from_slice(&decoded).ok()?;

    let expected = lenient.decode(data["v"]["c"].as_str()?.trim_end_matches('=')).ok()?;
    let seed = lenient.decode(data["v"]["a"].as_str()?.trim_end_matches('=')).ok()?;
    let mut base = Sha256::new();
    base.update(&seed);

    let answer = (0..=1_000_000u32).find(|i| {
        let mut h = base.clone();
        h.update(i.to_string().as_bytes());
        h.finalize().as_slice() == expected.as_slice()
    });
    let Some(answer) = answer else {
        tracing::warn!("tiktok: проверку на робота решить не удалось");
        return None;
    };
    data["d"] = Value::String(STANDARD.encode(answer.to_string()));
    let value = STANDARD.encode(serde_json::to_string(&data).ok()?);

    let name = attr_by_id(html, "wci", "class").unwrap_or_else(|| "_wafchallengeid".to_string());
    let mut out = vec![(name, value)];
    if let (Some(rci), Some(rs)) = (attr_by_id(html, "rci", "class"), attr_by_id(html, "rs", "class")) {
        out.push((rci, rs));
    }
    Some(out)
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
    let mut cookies: Vec<(String, String)> = Vec::new();
    let Some(mut html) = fetch_page(&http, &page_url, &post_id, &mut cookies, &[]).await else {
        return json!({ "error": "fetch.critical" });
    };

    // Вместо страницы TikTok может прислать «проверку на робота» (SlardarWAF):
    // маленькая страница с задачкой. Решаем её так же, как yt-dlp, и просим страницу ещё раз.
    for round in 1..=2 {
        if extract_data_json(&html).is_some() {
            break;
        }
        let Some(challenge) = solve_waf_challenge(&html) else {
            break;
        };
        tracing::info!("tiktok {}: TikTok прислал проверку на робота, решена (попытка {})", post_id, round);
        let Some(next) = fetch_page(&http, &page_url, &post_id, &mut cookies, &challenge).await else {
            return json!({ "error": "fetch.critical" });
        };
        html = next;
    }

    let Some(json_text) = extract_data_json(&html) else {
        if html.contains("SlardarWAF") || html.contains("Please wait...") {
            tracing::warn!(
                "tiktok {}: TikTok не пропускает (проверка на робота не пройдена). Начало ответа: {}",
                post_id,
                common::snippet(&html)
            );
        } else {
            tracing::warn!("tiktok {}: на странице нет данных ролика. Начало ответа: {}", post_id, common::snippet(&html));
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_waf_challenge() {
        let seed = b"some-seed";
        let mut h = Sha256::new();
        h.update(seed);
        h.update(b"4242");
        let challenge = json!({
            "v": { "a": STANDARD.encode(seed), "c": STANDARD.encode(h.finalize()) },
            "s": "x",
        });
        let cs = STANDARD.encode(challenge.to_string());
        let html = format!(
            r#"<html><p id="cs" class="{}"></p><p id="wci" class="_wafchallengeid"></p><p id="rci" class="waforiginalreid"></p><p id="rs" class="abc"></p>"#,
            cs.trim_end_matches('=')
        );
        let cookies = solve_waf_challenge(&html).expect("solved");
        assert_eq!(cookies[0].0, "_wafchallengeid");
        let back: Value = serde_json::from_slice(&STANDARD.decode(&cookies[0].1).unwrap()).unwrap();
        assert_eq!(back["d"], STANDARD.encode("4242"));
        assert_eq!(back["s"], "x");
        assert_eq!(cookies[1], ("waforiginalreid".to_string(), "abc".to_string()));
    }

    #[test]
    fn no_challenge_on_normal_page() {
        assert!(solve_waf_challenge("<html><body>hi</body></html>").is_none());
    }
}
