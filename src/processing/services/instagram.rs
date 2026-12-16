//! Instagram: посты, рилсы, карусели (без входа в аккаунт).
//!
//! Instagram часто меняет правила для гостей, поэтому пробуем по очереди
//! несколько способов и пишем в журнал, что ответил каждый:
//!   1. мобильное API (как приложение для Android);
//!   2. GraphQL сайта, как гость;
//!   3. страница для встраивания поста (embed).
//! Истории (stories) без входа недоступны.

use regex::Regex;
use serde_json::{json, Value};

use super::common::{self, BROWSER_USER_AGENT};
use crate::processing::url;

const WEB_APP_ID: &str = "936619743392459";
const MOBILE_USER_AGENT: &str = "Instagram 275.0.0.27.98 Android (33/13; 280dpi; 720x1423; Xiaomi; Redmi 7; onclite; qcom; en_US; 458229237)";
const GRAPHQL_DOC_ID: &str = "27130156389949648";
const GRAPHQL_NAME: &str = "PolarisLoggedOutDesktopWWWPostRootContentQuery";

/// Короткий код поста (DMx...) → числовой номер, который нужен API.
fn shortcode_to_pk(code: &str) -> Option<u128> {
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    // У закрытых постов к коду дописаны ещё 28 символов.
    let code = if code.len() > 28 { &code[..code.len() - 28] } else { code };
    let mut n: u128 = 0;
    for c in code.chars() {
        let d = ALPHABET.find(c)? as u128;
        n = n.checked_mul(64)?.checked_add(d)?;
    }
    Some(n)
}

/// Ссылка вида instagram.com/share/XXXX → настоящая ссылка на пост.
async fn resolve_share(share_id: &str) -> Option<String> {
    // С обычным браузерным User-Agent вместо редиректа приходит страница.
    let http = common::client_no_redirect("curl/7.88.1").ok()?;
    let resp = http.get(format!("https://www.instagram.com/share/{}/", share_id)).send().await.ok()?;
    let status = resp.status();
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    tracing::info!("instagram: ссылка share/{}: HTTP {}, ведёт на {:?}", share_id, status, location);
    let p = url::extract(location.as_deref()?)?;
    (p.host == "instagram").then(|| p.pattern_match.get("postId").cloned()).flatten()
}

/// Способ 1: мобильное API.
async fn try_mobile_api(code: &str, pk: u128) -> Option<Value> {
    let http = common::client(MOBILE_USER_AGENT).ok()?;
    let resp = http
        .get(format!("https://i.instagram.com/api/v1/media/{}/info/", pk))
        .header("x-ig-app-locale", "en_US")
        .header("x-ig-device-locale", "en_US")
        .header("x-ig-mapped-locale", "en_US")
        .header("accept-language", "en-US")
        .header("x-fb-http-engine", "Liger")
        .header("x-fb-client-ip", "True")
        .header("x-fb-server-cluster", "True")
        .send()
        .await;
    let resp = match resp {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("instagram {} [мобильное API]: запрос не прошёл: {}", code, e);
            return None;
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let item = body["items"].get(0).cloned().filter(|v| v.is_object());
    if item.is_some() {
        tracing::info!("instagram {} [мобильное API]: HTTP {}, пост получен", code, status);
    } else {
        tracing::info!("instagram {} [мобильное API]: HTTP {}, поста нет: {}", code, status, common::snippet(&text));
    }
    item
}

/// Способ 2: GraphQL сайта, как гость (так сейчас делает yt-dlp).
async fn try_graphql(code: &str, pk: u128) -> Option<Value> {
    let http = common::client(BROWSER_USER_AGENT).ok()?;

    // Главная страница даёт токен LSD и cookie csrftoken.
    let home = match http
        .get("https://www.instagram.com/")
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("instagram {} [GraphQL]: главная страница не открылась: {}", code, e);
            return None;
        }
    };
    let cookies = common::cookies_from(&home);
    let html = home.text().await.unwrap_or_default();
    let lsd = Regex::new(r#"\["LSD",\[\],\{"token":"([^"]+)""#)
        .ok()?
        .captures(&html)
        .map(|c| c[1].to_string())
        .or_else(|| {
            Regex::new(r#""lsd":"([^"]+)""#).ok()?.captures(&html).map(|c| c[1].to_string())
        });
    let csrf = cookies.iter().find(|(k, _)| k == "csrftoken").map(|(_, v)| v.clone());
    tracing::info!(
        "instagram {} [GraphQL]: главная {} байт, LSD: {}, csrftoken: {}",
        code,
        html.len(),
        if lsd.is_some() { "есть" } else { "нет" },
        if csrf.is_some() { "есть" } else { "нет" }
    );
    let lsd = lsd.unwrap_or_else(|| nanoid::nanoid!(11));

    let variables = json!({ "media_id": pk.to_string() }).to_string();
    let mut req = http
        .post("https://www.instagram.com/api/graphql")
        .header("X-IG-App-ID", WEB_APP_ID)
        .header("X-ASBD-ID", "359341")
        .header("X-IG-WWW-Claim", "0")
        .header("Origin", "https://www.instagram.com")
        .header("Accept", "*/*")
        .header("X-FB-Friendly-Name", GRAPHQL_NAME)
        .header("X-FB-LSD", lsd.as_str())
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Referer", format!("https://www.instagram.com/p/{}/", code))
        .form(&[
            ("lsd", lsd.as_str()),
            ("fb_api_caller_class", "RelayModern"),
            ("fb_api_req_friendly_name", GRAPHQL_NAME),
            ("server_timestamps", "true"),
            ("variables", variables.as_str()),
            ("doc_id", GRAPHQL_DOC_ID),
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
            tracing::warn!("instagram {} [GraphQL]: запрос не прошёл: {}", code, e);
            return None;
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let product = body["data"]["xig_polaris_media"]["if_not_gated_logged_out"].clone();
    if product.is_object() {
        tracing::info!("instagram {} [GraphQL]: HTTP {}, пост получен", code, status);
        Some(product)
    } else {
        tracing::info!("instagram {} [GraphQL]: HTTP {}, поста нет: {}", code, status, common::snippet(&text));
        None
    }
}

/// Способ 3: страница встраивания поста. Отдаёт данные в старом формате (shortcode_media).
async fn try_embed(code: &str) -> Option<Value> {
    let http = common::client(BROWSER_USER_AGENT).ok()?;
    let resp = match http
        .get(format!("https://www.instagram.com/p/{}/embed/captioned/", code))
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Sec-Fetch-Dest", "document")
        .header("Sec-Fetch-Mode", "navigate")
        .header("Sec-Fetch-Site", "none")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("instagram {} [embed]: запрос не прошёл: {}", code, e);
            return None;
        }
    };
    let status = resp.status();
    let html = resp.text().await.unwrap_or_default();
    let found = Regex::new(r#""init",\[\],\[(.*?)\]\],"#)
        .ok()?
        .captures(&html)
        .and_then(|c| serde_json::from_str::<Value>(&c[1]).ok())
        .and_then(|v| v["contextJSON"].as_str().map(|s| s.to_string()))
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .map(|v| v["gql_data"]["shortcode_media"].clone())
        .filter(|v| v.is_object());
    if found.is_some() {
        tracing::info!("instagram {} [embed]: HTTP {}, пост получен", code, status);
    } else {
        tracing::info!("instagram {} [embed]: HTTP {}, {} байт, данных поста нет", code, status, html.len());
    }
    found
}

/// Самое большое видео из списка video_versions.
fn best_video(versions: &Value) -> Option<String> {
    versions
        .as_array()?
        .iter()
        .max_by_key(|v| v["width"].as_u64().unwrap_or(0) * v["height"].as_u64().unwrap_or(0))
        .and_then(|v| v["url"].as_str())
        .map(|s| s.to_string())
}

fn first_image(item: &Value) -> Option<String> {
    item["image_versions2"]["candidates"][0]["url"].as_str().map(|s| s.to_string())
}

/// Файлы поста в «новом» формате (мобильное API и GraphQL).
fn files_from_new(item: &Value, code: &str) -> Vec<(String, String, String)> {
    media_files(item, &format!("instagram_{}", code))
}

/// Файлы поста Meta (Instagram и Threads устроены одинаково): видео, фото или карусель.
/// Имена файлов: name.mp4 / name.jpg, а в карусели name_1, name_2...
pub(super) fn media_files(item: &Value, name: &str) -> Vec<(String, String, String)> {
    let one = |it: &Value, name: String| -> Option<(String, String, String)> {
        if let Some(v) = best_video(&it["video_versions"]) {
            Some(("video".into(), v, format!("{}.mp4", name)))
        } else {
            first_image(it).map(|u| ("photo".into(), u, format!("{}.jpg", name)))
        }
    };
    match item["carousel_media"].as_array() {
        Some(list) if !list.is_empty() => list
            .iter()
            .enumerate()
            .filter_map(|(i, it)| one(it, format!("{}_{}", name, i + 1)))
            .collect(),
        _ => one(item, name.to_string()).into_iter().collect(),
    }
}

/// Файлы поста в «старом» формате (embed).
fn files_from_old(media: &Value, code: &str) -> Vec<(String, String, String)> {
    let one = |n: &Value, name: String| -> Option<(String, String, String)> {
        if let Some(v) = n["video_url"].as_str() {
            Some(("video".into(), v.to_string(), format!("{}.mp4", name)))
        } else {
            n["display_url"].as_str().map(|u| ("photo".into(), u.to_string(), format!("{}.jpg", name)))
        }
    };
    match media["edge_sidecar_to_children"]["edges"].as_array() {
        Some(list) if !list.is_empty() => list
            .iter()
            .enumerate()
            .filter_map(|(i, e)| one(&e["node"], format!("instagram_{}_{}", code, i + 1)))
            .collect(),
        _ => one(media, format!("instagram_{}", code)).into_iter().collect(),
    }
}

pub async fn instagram_handler(
    post_id: Option<&str>,
    share_id: Option<&str>,
    is_story: bool,
    is_audio_only: bool,
) -> Value {
    if is_story {
        tracing::warn!("instagram: истории без входа в аккаунт не скачать");
        return json!({ "error": "instagram.story" });
    }
    let code = match (post_id, share_id) {
        (Some(id), _) => id.to_string(),
        (None, Some(share)) => match resolve_share(share).await {
            Some(id) => id,
            None => return json!({ "error": "fetch.short_link" }),
        },
        _ => return json!({ "error": "link.unsupported" }),
    };
    let Some(pk) = shortcode_to_pk(&code) else {
        return json!({ "error": "link.unsupported" });
    };

    let mut files = Vec::new();
    if let Some(item) = try_mobile_api(&code, pk).await {
        files = files_from_new(&item, &code);
    }
    if files.is_empty() {
        if let Some(item) = try_graphql(&code, pk).await {
            files = files_from_new(&item, &code);
        }
    }
    if files.is_empty() {
        if let Some(media) = try_embed(&code).await {
            files = files_from_old(&media, &code);
        }
    }
    if files.is_empty() {
        tracing::warn!(
            "instagram {}: ни один способ не дал файлов. Пост закрытый, 18+, или Instagram временно не пускает гостей",
            code
        );
        return json!({ "error": "instagram.blocked" });
    }
    tracing::info!(
        "instagram {}: файлов: {} ({})",
        code,
        files.len(),
        files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ")
    );

    if is_audio_only {
        // Звук можно вытащить только из первого видео поста.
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
    json!({ "picker": picker, "filename": format!("instagram_{}.mp4", code) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcode_converts_to_number() {
        assert_eq!(shortcode_to_pk("B"), Some(1));
        assert_eq!(shortcode_to_pk("BA"), Some(64));
        assert_eq!(shortcode_to_pk("_"), Some(63));
        assert!(shortcode_to_pk("bad!").is_none());
    }

    #[test]
    fn reads_carousel_and_single_video() {
        let carousel = json!({ "carousel_media": [
            { "image_versions2": { "candidates": [{ "url": "https://x/1.jpg" }] } },
            { "video_versions": [ { "url": "https://x/small.mp4", "width": 360, "height": 640 },
                                  { "url": "https://x/big.mp4", "width": 720, "height": 1280 } ],
              "image_versions2": { "candidates": [{ "url": "https://x/2.jpg" }] } }
        ]});
        let f = files_from_new(&carousel, "abc");
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].0, "photo");
        assert_eq!(f[1].1, "https://x/big.mp4");

        let old = json!({ "video_url": "https://x/v.mp4", "display_url": "https://x/t.jpg" });
        let f = files_from_old(&old, "abc");
        assert_eq!(f, vec![("video".into(), "https://x/v.mp4".into(), "instagram_abc.mp4".into())]);
    }
}
