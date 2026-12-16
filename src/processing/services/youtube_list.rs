//! Список видео плейлиста или канала YouTube (для «скачать всё одной кнопкой»).
//!
//! Плейлист открывается через InnerTube `browse` с browseId `VL<id плейлиста>`.
//! У канала есть скрытый плейлист «все загрузки»: его id — это id канала,
//! где `UC` в начале заменено на `UU`. Канал по @имени сначала находим через
//! `navigation/resolve_url`. Так делает и yt-dlp (yt_dlp/extractor/youtube/_tab.py).

use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

const WEB_VERSION: &str = "2.20260708.00.00";
const WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Что спросили: плейлист или канал.
#[derive(Debug, PartialEq)]
pub enum ListRef {
    Playlist(String),
    /// Id канала UC…
    Channel(String),
    /// @имя, /c/имя или /user/имя: id канала ещё надо узнать.
    ChannelUrl(String),
}

fn valid_list_id(id: &str) -> bool {
    (2..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Распознаёт ссылку на плейлист или канал YouTube.
pub fn parse(url: &str) -> Option<ListRef> {
    let u = url.trim();
    let lower = u.to_ascii_lowercase();
    if !(lower.contains("youtube.com/") || lower.contains("youtu.be/")) {
        return None;
    }
    if let Some(pos) = u.find("list=") {
        let rest = &u[pos + 5..];
        let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
        // RD… — «микс», бесконечный список, который YouTube строит на лету.
        if valid_list_id(&id) && !id.starts_with("RD") {
            return Some(ListRef::Playlist(id));
        }
    }
    let path_start = lower.find("youtube.com/").map(|p| p + 12)?;
    let path = &u[path_start..];
    let path = path.split(['?', '#']).next().unwrap_or("");
    let mut seg = path.split('/').filter(|s| !s.is_empty());
    match seg.next() {
        Some(s) if s.starts_with('@') && s.len() > 1 => Some(ListRef::ChannelUrl(format!("https://www.youtube.com/{s}"))),
        Some("channel") => seg
            .next()
            .filter(|id| id.starts_with("UC") && valid_list_id(id))
            .map(|id| ListRef::Channel(id.to_string())),
        Some(kind @ ("c" | "user")) => seg.next().map(|n| ListRef::ChannelUrl(format!("https://www.youtube.com/{kind}/{n}"))),
        _ => None,
    }
}

fn context() -> Value {
    json!({ "client": { "clientName": "WEB", "clientVersion": WEB_VERSION, "hl": "en", "gl": "US" } })
}

async fn innertube(http: &Client, endpoint: &str, mut body: Value) -> Result<Value, &'static str> {
    body["context"] = context();
    let res = http
        .post(format!("https://www.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false"))
        .header("X-YouTube-Client-Name", "1")
        .header("X-YouTube-Client-Version", WEB_VERSION)
        .header("Origin", "https://www.youtube.com")
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            tracing::warn!("youtube {endpoint}: {e}");
            "error.api.fetch.critical"
        })?;
    let status = res.status();
    if !status.is_success() {
        tracing::warn!("youtube {endpoint}: HTTP {status}");
        return Err(if status.as_u16() == 404 { "error.api.playlist.not_found" } else { "error.api.fetch.fail" });
    }
    res.json().await.map_err(|_| "error.api.fetch.fail")
}

/// Текст из {"runs":[{"text":…}]}, {"simpleText":…} или {"content":…}.
fn text(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        return Some(s.to_string());
    }
    if let Some(s) = v.get("simpleText").or_else(|| v.get("content")).and_then(|s| s.as_str()) {
        return Some(s.to_string());
    }
    let runs = v.get("runs")?.as_array()?;
    Some(runs.iter().filter_map(|r| r.get("text").and_then(|t| t.as_str())).collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub seconds: Option<u64>,
}

/// Обходит весь ответ и собирает видео, ссылку на продолжение и название.
fn walk(v: &Value, items: &mut Vec<Item>, cont: &mut Option<String>, title: &mut Option<String>) {
    match v {
        Value::Object(map) => {
            if let Some(r) = map.get("playlistVideoRenderer") {
                if let Some(id) = r.get("videoId").and_then(|s| s.as_str()) {
                    // У удалённых и закрытых видео нет кнопки воспроизведения: пропускаем.
                    if r.get("isPlayable").and_then(|b| b.as_bool()) != Some(false) {
                        items.push(Item {
                            id: id.to_string(),
                            title: r.get("title").and_then(text).unwrap_or_default(),
                            seconds: r.get("lengthSeconds").and_then(|s| s.as_str()).and_then(|s| s.parse().ok()),
                        });
                    }
                }
            }
            if let Some(r) = map.get("lockupViewModel") {
                if r.get("contentType").and_then(|s| s.as_str()) == Some("LOCKUP_CONTENT_TYPE_VIDEO") {
                    if let Some(id) = r.get("contentId").and_then(|s| s.as_str()) {
                        items.push(Item {
                            id: id.to_string(),
                            title: r.pointer("/metadata/lockupMetadataViewModel/title").and_then(text).unwrap_or_default(),
                            seconds: None,
                        });
                    }
                }
            }
            if cont.is_none() {
                if let Some(t) = map.get("continuationCommand").and_then(|c| c.get("token")).and_then(|t| t.as_str()) {
                    *cont = Some(t.to_string());
                }
            }
            if title.is_none() {
                if let Some(t) = map.get("playlistMetadataRenderer").and_then(|m| m.get("title")).and_then(text) {
                    *title = Some(t);
                }
            }
            for (k, child) in map {
                if k != "playlistVideoRenderer" && k != "lockupViewModel" {
                    walk(child, items, cont, title);
                }
            }
        }
        Value::Array(arr) => arr.iter().for_each(|c| walk(c, items, cont, title)),
        _ => {}
    }
}

fn max_items() -> usize {
    std::env::var("PLAYLIST_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(500)
}

/// Список видео: {"title": …, "items": [{"id","title","seconds"}], "truncated": bool}.
pub async fn fetch(list: ListRef) -> Result<Value, &'static str> {
    let http = super::common::via_youtube_proxy(Client::builder())
        .user_agent(WEB_UA)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "error.api.fetch.critical")?;

    let playlist_id = match list {
        ListRef::Playlist(id) => id,
        ListRef::Channel(id) => format!("UU{}", &id[2..]),
        ListRef::ChannelUrl(url) => {
            let r = innertube(&http, "navigation/resolve_url", json!({ "url": url })).await?;
            let id = r
                .pointer("/endpoint/browseEndpoint/browseId")
                .and_then(|s| s.as_str())
                .filter(|s| s.starts_with("UC"))
                .ok_or("error.api.playlist.not_found")?;
            format!("UU{}", &id[2..])
        }
    };

    let limit = max_items();
    let mut items: Vec<Item> = Vec::new();
    let mut title = None;
    let mut body = json!({ "browseId": format!("VL{playlist_id}") });
    // Каждая страница — около 100 видео.
    for _ in 0..(limit / 100 + 2) {
        let r = innertube(&http, "browse", body).await?;
        let mut cont = None;
        let before = items.len();
        walk(&r, &mut items, &mut cont, &mut title);
        if items.len() >= limit || items.len() == before {
            break;
        }
        match cont {
            Some(token) => body = json!({ "continuation": token }),
            None => break,
        }
    }
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert(i.id.clone()));
    if items.is_empty() {
        return Err("error.api.playlist.empty");
    }
    let truncated = items.len() > limit;
    items.truncate(limit);
    Ok(json!({
        "status": "playlist",
        "title": title.unwrap_or_else(|| "YouTube".into()),
        "truncated": truncated,
        "items": items.iter().map(|i| json!({ "id": i.id, "title": i.title, "seconds": i.seconds })).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_links() {
        assert_eq!(parse("https://www.youtube.com/playlist?list=PLabc_DEF-123"), Some(ListRef::Playlist("PLabc_DEF-123".into())));
        assert_eq!(parse("https://youtube.com/watch?v=dQw4w9WgXcQ&list=PLx1&index=2"), Some(ListRef::Playlist("PLx1".into())));
        assert_eq!(parse("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ"), None);
        assert_eq!(parse("https://www.youtube.com/@kanal/videos"), Some(ListRef::ChannelUrl("https://www.youtube.com/@kanal".into())));
        assert_eq!(parse("https://www.youtube.com/channel/UC1234567890abcdefghij"), Some(ListRef::Channel("UC1234567890abcdefghij".into())));
        assert_eq!(parse("https://m.youtube.com/c/Name?x=1"), Some(ListRef::ChannelUrl("https://www.youtube.com/c/Name".into())));
        assert_eq!(parse("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(parse("https://vimeo.com/@x"), None);
    }

    #[test]
    fn walks_browse_response() {
        let r = json!({
            "metadata": { "playlistMetadataRenderer": { "title": "Мой плейлист" } },
            "contents": [{ "a": { "contents": [
                { "playlistVideoRenderer": { "videoId": "aaaaaaaaaaa", "title": { "runs": [{ "text": "Первое" }] }, "lengthSeconds": "61" } },
                { "playlistVideoRenderer": { "videoId": "bbbbbbbbbbb", "title": { "simpleText": "Удалено" }, "isPlayable": false } },
                { "lockupViewModel": { "contentType": "LOCKUP_CONTENT_TYPE_VIDEO", "contentId": "ccccccccccc",
                    "metadata": { "lockupMetadataViewModel": { "title": { "content": "Третье" } } } } },
                { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "NEXT" } } } }
            ] } }]
        });
        let (mut items, mut cont, mut title) = (vec![], None, None);
        walk(&r, &mut items, &mut cont, &mut title);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0], Item { id: "aaaaaaaaaaa".into(), title: "Первое".into(), seconds: Some(61) });
        assert_eq!(items[1].title, "Третье");
        assert_eq!(cont.as_deref(), Some("NEXT"));
        assert_eq!(title.as_deref(), Some("Мой плейлист"));
    }
}
