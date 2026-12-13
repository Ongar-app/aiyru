//! bilibili.com и bilibili.tv.
//!
//! bilibili отдаёт картинку и звук отдельно (DASH), поэтому дальше их склеивает ffmpeg.
//! Файлы отдаются только с Referer сайта.

use serde_json::{json, Value};

use super::common;

/// С этим User-Agent bilibili сразу кладёт в страницу данные о файлах.
const PAGE_USER_AGENT: &str = "facebookexternalhit/1.1 (+http://www.facebook.com/externalhit_uatext.php)";

fn download_headers(referer: &str) -> Vec<(String, String)> {
    vec![
        ("Referer".into(), referer.into()),
        ("User-Agent".into(), common::BROWSER_USER_AGENT.into()),
    ]
}

/// Лучший поток: с ссылкой, не выше нужного качества, по битрейту. Для видео — h264, если есть.
fn best(list: &Value, quality: Option<&str>, prefer_avc: bool) -> Option<Value> {
    let items: Vec<&Value> = list
        .as_array()?
        .iter()
        .filter(|v| v["baseUrl"].is_string() || v["base_url"].is_string() || v["url"].is_string())
        .collect();
    let limit: u64 = match quality {
        Some("max") | None => u64::MAX,
        Some(q) => q.parse().unwrap_or(1080),
    };
    let side = |v: &Value| {
        let (w, h) = (v["width"].as_u64().unwrap_or(0), v["height"].as_u64().unwrap_or(0));
        if w > 0 && h > 0 { w.min(h) } else { h }
    };
    let is_avc = |v: &Value| {
        v["codecs"].as_str().map_or(false, |c| c.starts_with("avc")) || v["codecid"].as_u64() == Some(7)
    };
    let pool: Vec<&Value> = if prefer_avc && items.iter().any(|v| is_avc(v)) {
        items.iter().copied().filter(|v| is_avc(v)).collect()
    } else {
        items
    };
    let bw = |v: &&Value| v["bandwidth"].as_u64().unwrap_or(0);
    pool.iter()
        .copied()
        .filter(|v| side(v) <= limit)
        .max_by_key(bw)
        .or_else(|| pool.iter().copied().min_by_key(bw))
        .cloned()
}

fn url_of(v: &Value) -> String {
    v["baseUrl"].as_str().or(v["base_url"].as_str()).or(v["url"].as_str()).unwrap_or("").to_string()
}

/// b23.tv/XXXX → BV-номер.
async fn resolve_short(short: &str) -> Option<String> {
    let http = common::client_no_redirect(common::BROWSER_USER_AGENT).ok()?;
    let resp = http.get(format!("https://b23.tv/{}", short)).send().await.ok()?;
    let location = resp.headers().get(reqwest::header::LOCATION)?.to_str().ok()?.to_string();
    tracing::info!("bilibili: короткая ссылка {}: HTTP {}, ведёт на {}", short, resp.status(), location.split('?').next().unwrap_or(""));
    let p = crate::processing::url::extract(&location)?;
    p.pattern_match.get("comId").cloned()
}

async fn com_download(id: &str, part: Option<&str>, quality: &str) -> Value {
    let http = match common::client(PAGE_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let mut page = format!("https://www.bilibili.com/video/{}", id);
    if let Some(p) = part {
        page.push_str(&format!("?p={}", p));
    }
    let resp = match http.get(&page).send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("bilibili {}: страница не открылась: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let html = resp.text().await.unwrap_or_default();
    tracing::info!("bilibili {}: HTTP {}, страница {} байт", id, status, html.len());

    let Some(raw) = html.split("<script>window.__playinfo__=").nth(1).and_then(|s| s.split("</script>").next()) else {
        tracing::warn!("bilibili {}: на странице нет данных о файлах. Начало ответа: {}", id, common::snippet(&html));
        return json!({ "error": "fetch.empty" });
    };
    let data: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let dash = &data["data"]["dash"];
    let (Some(v), Some(a)) = (best(&dash["video"], Some(quality), true), best(&dash["audio"], None, false)) else {
        tracing::warn!("bilibili {}: нет потоков видео или звука", id);
        return json!({ "error": "fetch.empty" });
    };
    let (vu, au) = (url_of(&v), url_of(&a));
    tracing::info!("bilibili {}: видео {}x{} ({}), звук найден", id, v["width"], v["height"], v["codecs"].as_str().unwrap_or("?"));
    let referer = "https://www.bilibili.com/";
    common::remember_headers(&vu, download_headers(referer));
    common::remember_headers(&au, download_headers(referer));

    let base = match part {
        Some(p) => format!("bilibili_{}_{}", id, p),
        None => format!("bilibili_{}", id),
    };
    json!({
        "urls": [vu, au],
        "filename": format!("{}_{}x{}.mp4", base, v["width"], v["height"]),
        "audioFilename": format!("{}_audio", base),
        "type": "merge",
    })
}

async fn tv_download(id: &str, quality: &str) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let resp = match http
        .get("https://api.bilibili.tv/intl/gateway/web/playurl")
        .query(&[
            ("s_locale", "en_US"), ("platform", "web"), ("qn", "64"), ("type", "0"),
            ("device", "wap"), ("tf", "0"), ("aid", id),
        ])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("bilibili.tv {}: запрос не прошёл: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let playurl = &body["data"]["playurl"];
    let videos: Vec<Value> = playurl["video"]
        .as_array()
        .map(|l| l.iter().map(|s| s["video_resource"].clone()).collect())
        .unwrap_or_default();
    let (Some(v), Some(a)) = (best(&Value::Array(videos), Some(quality), true), best(&playurl["audio_resource"], None, false)) else {
        tracing::warn!("bilibili.tv {}: HTTP {}, файлов нет: {}", id, status, common::snippet(&text));
        return json!({ "error": "fetch.empty" });
    };
    let (vu, au) = (url_of(&v), url_of(&a));
    tracing::info!("bilibili.tv {}: HTTP {}, видео {}x{}", id, status, v["width"], v["height"]);
    common::remember_headers(&vu, download_headers("https://www.bilibili.tv/"));
    common::remember_headers(&au, download_headers("https://www.bilibili.tv/"));
    json!({
        "urls": [vu, au],
        "filename": format!("bilibili_tv_{}.mp4", id),
        "audioFilename": format!("bilibili_tv_{}_audio", id),
        "type": "merge",
    })
}

pub async fn bilibili_handler(
    com_id: Option<&str>,
    tv_id: Option<&str>,
    short: Option<&str>,
    part: Option<&str>,
    quality: &str,
) -> Value {
    if let Some(id) = tv_id {
        return tv_download(id, quality).await;
    }
    let id = match (com_id, short) {
        (Some(id), _) => id.to_string(),
        (None, Some(s)) => match resolve_short(s).await {
            Some(id) => id,
            None => return json!({ "error": "fetch.short_link" }),
        },
        _ => return json!({ "error": "link.unsupported" }),
    };
    com_download(&id, part, quality).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_h264_under_limit() {
        let list = json!([
            { "baseUrl": "a", "bandwidth": 900, "width": 1920, "height": 1080, "codecs": "avc1.640032" },
            { "baseUrl": "b", "bandwidth": 500, "width": 1280, "height": 720, "codecs": "avc1.64001F" },
            { "baseUrl": "c", "bandwidth": 800, "width": 1920, "height": 1080, "codecs": "hev1.1.6" },
        ]);
        assert_eq!(url_of(&best(&list, Some("1080"), true).unwrap()), "a");
        assert_eq!(url_of(&best(&list, Some("720"), true).unwrap()), "b");
        assert_eq!(url_of(&best(&list, Some("360"), true).unwrap()), "b");
    }
}
