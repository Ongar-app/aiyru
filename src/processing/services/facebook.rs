//! Facebook: видео, рилсы, ссылки share/ и fb.watch (без входа в аккаунт).
//!
//! Открываем страницу видео как обычный браузер и ищем в ней прямые ссылки
//! на mp4 (browser_native_hd_url / browser_native_sd_url). В этих файлах
//! картинка и звук уже вместе.

use serde_json::{json, Value};

use super::common::{self, BROWSER_USER_AGENT};

/// Ключи в коде страницы, где лежат ссылки на mp4, от лучшего к худшему.
const URL_KEYS: &[&str] = &[
    "browser_native_hd_url",
    "playable_url_quality_hd",
    "hd_src",
    "browser_native_sd_url",
    "playable_url",
    "sd_src",
];

/// Ищет "ключ":"ссылка" и раскодирует ссылку (\/ и % внутри строки JSON).
fn find_url(html: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\":\"", key);
    let start = html.find(&needle)? + needle.len() - 1;
    let rest = &html[start..];
    // Конец строки JSON: первая кавычка, перед которой нет обратной косой черты.
    let bytes = rest.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => break,
            _ => i += 1,
        }
    }
    let raw = rest.get(..=i)?;
    let url: String = serde_json::from_str(raw).ok()?;
    url.starts_with("http").then_some(url)
}

/// fb.watch/XXXX → настоящая ссылка на видео.
async fn resolve_short(short: &str) -> Option<String> {
    let http = common::client_no_redirect(BROWSER_USER_AGENT).ok()?;
    let resp = http.get(format!("https://fb.watch/{}/", short)).send().await.ok()?;
    let status = resp.status();
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    tracing::info!("facebook: короткая ссылка {}: HTTP {}, ведёт на {:?}", short, status, location);
    location.filter(|l| l.starts_with("https://"))
}

pub async fn facebook_handler(
    id: Option<&str>,
    share_type: Option<&str>,
    short_link: Option<&str>,
    is_watch: bool,
) -> Value {
    let page_url = match (id, share_type, short_link) {
        (Some(id), Some(kind), _) => format!("https://www.facebook.com/share/{}/{}/", kind, id),
        (Some(id), None, _) if is_watch => format!("https://www.facebook.com/watch/?v={}", id),
        (Some(id), None, _) => format!("https://www.facebook.com/reel/{}", id),
        (None, _, Some(short)) => match resolve_short(short).await {
            Some(u) => u,
            None => return json!({ "error": "fetch.short_link" }),
        },
        _ => return json!({ "error": "link.unsupported" }),
    };
    let name_id = id.or(short_link).unwrap_or("video");

    let http = match common::client(BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let resp = match http
        .get(&page_url)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.5")
        .header("Sec-Fetch-Mode", "navigate")
        .header("Sec-Fetch-Site", "none")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("facebook {}: страница не открылась: {}", name_id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let final_url = resp.url().to_string();
    let html = resp.text().await.unwrap_or_default();
    tracing::info!(
        "facebook {}: HTTP {}, страница {} байт, открылась как {}",
        name_id,
        status,
        html.len(),
        final_url.split('?').next().unwrap_or("")
    );
    if final_url.contains("/login") || final_url.contains("/checkpoint") {
        tracing::warn!("facebook {}: Facebook просит войти в аккаунт: видео закрытое или гостей не пускают", name_id);
        return json!({ "error": "facebook.login" });
    }

    let found: Vec<(&str, String)> = URL_KEYS
        .iter()
        .filter_map(|k| find_url(&html, k).map(|u| (*k, u)))
        .collect();
    tracing::info!(
        "facebook {}: найдены ссылки: {}",
        name_id,
        if found.is_empty() { "нет".to_string() } else { found.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ") }
    );
    let Some((key, url)) = found.into_iter().next() else {
        if (html.contains("login_form") || html.contains("/login/")) && html.len() < 200_000 {
            tracing::warn!("facebook {}: вместо видео пришла страница входа", name_id);
            return json!({ "error": "facebook.login" });
        }
        tracing::warn!("facebook {}: на странице нет ссылок на видео. Начало ответа: {}", name_id, common::snippet(&html));
        return json!({ "error": "fetch.empty" });
    };
    let quality = if key.contains("hd") { "hd" } else { "sd" };
    let base = format!("facebook_{}", name_id);

    json!({
        "urls": url,
        "filename": format!("{}_{}.mp4", base, quality),
        "audioFilename": format!("{}_audio", base),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_escaped_urls() {
        let html = r#"..."browser_native_sd_url":"https:\/\/video.xx.fbcdn.net\/v\/a.mp4?x=1&y=\"2\"","browser_native_hd_url":null,"playable_url":"https:\/\/b.mp4"..."#;
        assert_eq!(
            find_url(html, "browser_native_sd_url").unwrap(),
            "https://video.xx.fbcdn.net/v/a.mp4?x=1&y=\"2\""
        );
        assert!(find_url(html, "browser_native_hd_url").is_none());
        assert_eq!(find_url(html, "playable_url").unwrap(), "https://b.mp4");
    }
}
