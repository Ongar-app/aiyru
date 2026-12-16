//! Threads (threads.com, бывший threads.net): видео, фото и карусели из постов.
//!
//! Ни yt-dlp, ни cobalt Threads не умеют, поэтому код написан с нуля по
//! открытым описаниям того, как сайт отдаёт посты гостям:
//!   1. страница поста: сайт кладёт данные поста в JSON внутри <script>;
//!   2. GraphQL сайта, как гость: токен LSD с главной страницы и запрос поста по номеру.
//! Пост устроен так же, как в Instagram (video_versions, image_versions2,
//! carousel_media), поэтому файлы разбирает общий код из instagram.rs.
//! Номер запроса GraphQL (doc_id) Meta иногда меняет: его можно задать
//! переменной THREADS_DOC_ID, не дожидаясь обновления программы.

use regex::Regex;
use serde_json::{json, Value};

use super::common::{self, BROWSER_USER_AGENT};
use super::instagram::media_files;
use crate::processing::url;

const SITE: &str = "https://www.threads.com";
const APP_ID: &str = "238260118697367";
const DOC_ID: &str = "27268419409422049";
/// Поисковым роботам Threads отдаёт страницу вместе с данными поста.
const CRAWLER_USER_AGENT: &str = "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)";

/// Короткий код поста → числовой номер (тот же алфавит, что у Instagram).
fn code_to_id(code: &str) -> Option<u128> {
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut n: u128 = 0;
    for c in code.chars() {
        let d = ALPHABET.find(c)? as u128;
        n = n.checked_mul(64)?.checked_add(d)?;
    }
    Some(n)
}

/// Есть ли в объекте поста хоть какие-то файлы.
fn has_media(post: &Value) -> bool {
    post["video_versions"].as_array().map_or(false, |a| !a.is_empty())
        || post["image_versions2"]["candidates"].as_array().map_or(false, |a| !a.is_empty())
        || post["carousel_media"].as_array().map_or(false, |a| !a.is_empty())
}

/// Ищет в любом JSON объект поста с нужным кодом. Сначала тот, где есть файлы.
fn find_post(root: &Value, code: &str) -> Option<Value> {
    let mut found: Option<Value> = None;
    let mut stack = vec![root];
    while let Some(v) = stack.pop() {
        match v {
            Value::Object(map) => {
                if map.get("code").and_then(|c| c.as_str()) == Some(code) {
                    if has_media(v) {
                        return Some(v.clone());
                    }
                    if found.is_none() {
                        found = Some(v.clone());
                    }
                }
                stack.extend(map.values());
            }
            Value::Array(list) => stack.extend(list.iter()),
            _ => {}
        }
    }
    found
}

/// Файлы поста. Если в самом посте их нет, а он цитирует или репостит
/// другой пост с видео или фото, берём файлы оттуда.
fn files_of(post: &Value, code: &str) -> Vec<(String, String, String)> {
    let name = format!("threads_{}", code);
    let files = media_files(post, &name);
    if !files.is_empty() {
        return files;
    }
    let share = &post["text_post_app_info"]["share_info"];
    for inner in [&share["quoted_post"], &share["reposted_post"]] {
        if inner.is_object() {
            let files = media_files(inner, &name);
            if !files.is_empty() {
                return files;
            }
        }
    }
    Vec::new()
}

/// Ссылка threads.com/share/XXXX → код поста.
async fn resolve_share(share_id: &str) -> Option<String> {
    let http = common::client_no_redirect("curl/8.7.1").ok()?;
    let resp = http.get(format!("{}/share/{}/", SITE, share_id)).send().await.ok()?;
    let status = resp.status();
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    tracing::info!("threads: ссылка share/{}: HTTP {}, ведёт на {:?}", share_id, status, location);
    let location = location?;
    let full = if location.starts_with('/') { format!("{}{}", SITE, location) } else { location };
    let p = url::extract(&full)?;
    (p.host == "threads").then(|| p.pattern_match.get("postId").cloned()).flatten()
}

/// JSON из всех <script type="application/json"> страницы.
fn page_json(html: &str) -> Vec<Value> {
    let Ok(re) = Regex::new(r#"(?s)<script[^>]*type="application/json"[^>]*>(.*?)</script>"#) else {
        return Vec::new();
    };
    re.captures_iter(html)
        .filter(|c| c[1].contains("\"code\""))
        .filter_map(|c| serde_json::from_str::<Value>(&c[1]).ok())
        .collect()
}

/// Способ 1: страница поста.
async fn try_page(code: &str, user: Option<&str>) -> Option<Value> {
    let page = match user {
        Some(u) => format!("{}/@{}/post/{}", SITE, u, code),
        None => format!("{}/t/{}", SITE, code),
    };
    let mut fallback = None;
    for (label, ua) in [("робот", CRAWLER_USER_AGENT), ("браузер", BROWSER_USER_AGENT)] {
        let Ok(http) = common::client(ua) else { continue };
        let resp = match http
            .get(&page)
            .header("Accept", "text/html,application/xhtml+xml")
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("threads {} [страница, {}]: запрос не прошёл: {}", code, label, e);
                continue;
            }
        };
        let status = resp.status();
        let html = resp.text().await.unwrap_or_default();
        let post = page_json(&html).iter().find_map(|v| find_post(v, code));
        match post {
            Some(p) if has_media(&p) || p["text_post_app_info"]["share_info"].is_object() => {
                tracing::info!("threads {} [страница, {}]: HTTP {}, пост получен", code, label, status);
                return Some(p);
            }
            Some(p) => {
                tracing::info!("threads {} [страница, {}]: HTTP {}, пост без файлов", code, label, status);
                fallback.get_or_insert(p);
            }
            None => {
                tracing::info!("threads {} [страница, {}]: HTTP {}, {} байт, данных поста нет", code, label, status, html.len());
            }
        }
    }
    fallback
}

/// Способ 2: GraphQL сайта, как гость.
async fn try_graphql(code: &str, id: u128) -> Option<Value> {
    let http = common::client(BROWSER_USER_AGENT).ok()?;
    let home = match http
        .get(format!("{}/", SITE))
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("X-IG-App-ID", APP_ID)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("threads {} [GraphQL]: главная страница не открылась: {}", code, e);
            return None;
        }
    };
    let cookies = common::cookies_from(&home);
    let html = home.text().await.unwrap_or_default();
    let lsd = Regex::new(r#""LSD",\[\],\{"token":"([^"]+)""#)
        .ok()?
        .captures(&html)
        .map(|c| c[1].to_string())
        .or_else(|| Regex::new(r#""lsd":"([^"]+)""#).ok()?.captures(&html).map(|c| c[1].to_string()));
    let csrf = cookies.iter().find(|(k, _)| k == "csrftoken").map(|(_, v)| v.clone());
    tracing::info!(
        "threads {} [GraphQL]: главная {} байт, LSD: {}, csrftoken: {}",
        code,
        html.len(),
        if lsd.is_some() { "есть" } else { "нет" },
        if csrf.is_some() { "есть" } else { "нет" }
    );
    let lsd = lsd.unwrap_or_else(|| nanoid::nanoid!(11));

    let doc_id = std::env::var("THREADS_DOC_ID")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or_else(|| DOC_ID.to_string());
    let variables = json!({
        "postID": id.to_string(),
        "sort_order": "TOP",
        "__relay_internal__pv__BarcelonaIsLoggedInrelayprovider": false,
        "__relay_internal__pv__BarcelonaHasPostAuthorNotifControlsrelayprovider": true,
        "__relay_internal__pv__BarcelonaShouldShowFediverseM1Featuresrelayprovider": false,
        "__relay_internal__pv__BarcelonaHasInlineReplyComposerrelayprovider": false,
        "__relay_internal__pv__BarcelonaHasDearAlgoConsumptionrelayprovider": true,
        "__relay_internal__pv__BarcelonaHasEventBadgerelayprovider": false,
        "__relay_internal__pv__BarcelonaIsSearchDiscoveryEnabledrelayprovider": false,
        "__relay_internal__pv__BarcelonaHasCommunitiesrelayprovider": true,
        "__relay_internal__pv__BarcelonaHasGameScoreSharerelayprovider": true,
        "__relay_internal__pv__BarcelonaHasPublicViewCountCardrelayprovider": true,
        "__relay_internal__pv__BarcelonaHasCommunityEntityCardrelayprovider": false,
        "__relay_internal__pv__BarcelonaHasScorecardCommunityrelayprovider": false,
        "__relay_internal__pv__BarcelonaHasMusicrelayprovider": true,
        "__relay_internal__pv__BarcelonaHasNewspaperLinkStylerelayprovider": false,
        "__relay_internal__pv__BarcelonaHasMessagingrelayprovider": false,
        "__relay_internal__pv__BarcelonaHasGhostPostEmojiActivationrelayprovider": false,
        "__relay_internal__pv__BarcelonaOptionalCookiesEnabledrelayprovider": true,
        "__relay_internal__pv__BarcelonaHasDearAlgoWebProductionrelayprovider": false,
        "__relay_internal__pv__BarcelonaIsCrawlerrelayprovider": false,
        "__relay_internal__pv__BarcelonaHasCommunityTopContributorsrelayprovider": false,
        "__relay_internal__pv__BarcelonaCanSeeSponsoredContentrelayprovider": false,
        "__relay_internal__pv__BarcelonaShouldShowFediverseM075Featuresrelayprovider": false,
        "__relay_internal__pv__BarcelonaIsInternalUserrelayprovider": false,
    })
    .to_string();
    let mut req = http
        .post(format!("{}/graphql/query", SITE))
        .header("X-IG-App-ID", APP_ID)
        .header("X-ASBD-ID", "359341")
        .header("X-FB-LSD", lsd.as_str())
        .header("Origin", SITE)
        .header("Referer", format!("{}/t/{}", SITE, code))
        .header("Sec-Fetch-Site", "same-origin")
        .header("Accept", "*/*")
        .form(&[
            ("lsd", lsd.as_str()),
            ("doc_id", doc_id.as_str()),
            ("server_timestamps", "true"),
            ("variables", variables.as_str()),
        ]);
    if let Some(c) = &csrf {
        req = req.header("X-CSRFToken", c.as_str());
    }
    if !cookies.is_empty() {
        req = req.header("Cookie", common::cookie_header(&cookies));
    }
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("threads {} [GraphQL]: запрос не прошёл: {}", code, e);
            return None;
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    // Иногда перед JSON стоит защитная строка "for (;;);".
    let body: Value = serde_json::from_str(text.trim_start_matches("for (;;);")).unwrap_or(Value::Null);
    match find_post(&body, code) {
        Some(p) => {
            tracing::info!("threads {} [GraphQL, doc_id {}]: HTTP {}, пост получен", code, doc_id, status);
            Some(p)
        }
        None => {
            tracing::info!(
                "threads {} [GraphQL, doc_id {}]: HTTP {}, поста нет: {}",
                code,
                doc_id,
                status,
                common::snippet(&text)
            );
            None
        }
    }
}

pub async fn threads_handler(
    post_id: Option<&str>,
    user: Option<&str>,
    share_id: Option<&str>,
    is_audio_only: bool,
) -> Value {
    let code = match (post_id, share_id) {
        (Some(id), _) => id.to_string(),
        (None, Some(share)) => match resolve_share(share).await {
            Some(id) => id,
            None => return json!({ "error": "fetch.short_link" }),
        },
        _ => return json!({ "error": "link.unsupported" }),
    };
    let Some(id) = code_to_id(&code) else {
        return json!({ "error": "link.unsupported" });
    };
    let user = user.filter(|u| u.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_'));

    let mut files = Vec::new();
    let mut seen_post = false;
    if let Some(post) = try_page(&code, user).await {
        seen_post = true;
        files = files_of(&post, &code);
    }
    if files.is_empty() {
        if let Some(post) = try_graphql(&code, id).await {
            seen_post = true;
            files = files_of(&post, &code);
        }
    }
    if files.is_empty() {
        if seen_post {
            tracing::info!("threads {}: в посте только текст, файлов нет", code);
            return json!({ "error": "threads.no_media" });
        }
        tracing::warn!(
            "threads {}: ни один способ не дал файлов. Пост удалён, закрыт, или Threads временно не пускает гостей",
            code
        );
        return json!({ "error": "threads.blocked" });
    }
    tracing::info!(
        "threads {}: файлов: {} ({})",
        code,
        files.len(),
        files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ")
    );

    if is_audio_only {
        return match files.iter().find(|f| f.0 == "video") {
            Some((_, u, name)) => json!({ "urls": u, "filename": name }),
            None => json!({ "error": "content.no_audio" }),
        };
    }
    if files.len() == 1 {
        let (kind, u, name) = &files[0];
        return json!({ "urls": u, "filename": name, "isPhoto": kind == "photo" });
    }
    let picker: Vec<Value> = files
        .iter()
        .map(|(kind, u, name)| json!({ "type": kind, "url": u, "filename": name }))
        .collect();
    json!({ "picker": picker, "filename": format!("threads_{}.mp4", code) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_converts_to_number() {
        assert_eq!(code_to_id("B"), Some(1));
        assert_eq!(code_to_id("BA"), Some(64));
        assert!(code_to_id("bad!").is_none());
    }

    #[test]
    fn finds_post_in_page_json() {
        let html = r#"<html><script type="application/json" data-sjs>{"require":[["x",{"thread_items":[
            {"post":{"code":"PARENT","image_versions2":{"candidates":[{"url":"https://x/p.jpg"}]}}},
            {"post":{"code":"ABC_1","video_versions":[{"url":"https://x/s.mp4","width":360,"height":640},
                                                    {"url":"https://x/b.mp4","width":720,"height":1280}]}}]}]]}</script>
            <script type="application/json">{"other":1}</script></html>"#;
        let post = page_json(html).iter().find_map(|v| find_post(v, "ABC_1")).unwrap();
        let f = files_of(&post, "ABC_1");
        assert_eq!(f, vec![("video".into(), "https://x/b.mp4".into(), "threads_ABC_1.mp4".into())]);
    }

    #[test]
    fn carousel_and_quoted_post() {
        let carousel = json!({ "code": "C", "carousel_media": [
            { "image_versions2": { "candidates": [{ "url": "https://x/1.jpg" }] } },
            { "video_versions": [{ "url": "https://x/2.mp4" }] }
        ]});
        let f = files_of(&carousel, "C");
        assert_eq!(f.len(), 2);
        assert_eq!(f[0], ("photo".into(), "https://x/1.jpg".into(), "threads_C_1.jpg".into()));
        assert_eq!(f[1].0, "video");

        let quote = json!({ "code": "Q", "image_versions2": { "candidates": [] },
            "text_post_app_info": { "share_info": { "quoted_post": {
                "video_versions": [{ "url": "https://x/q.mp4" }] } } } });
        assert_eq!(files_of(&quote, "Q")[0].1, "https://x/q.mp4");

        let text_only = json!({ "code": "T", "image_versions2": { "candidates": [] } });
        assert!(files_of(&text_only, "T").is_empty());
    }
}
