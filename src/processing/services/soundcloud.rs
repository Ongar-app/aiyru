//! SoundCloud: треки (в том числе закрытые по ссылке с ключом s-XXXX и короткие on.soundcloud.com).
//!
//! client_id берём со страницы сайта. Порядок форматов: mp3 файлом, затем AAC, mp3 или opus через HLS.

use serde_json::{json, Value};
use std::sync::Mutex;

use super::common;

static CLIENT_ID: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);

async fn client_id(http: &reqwest::Client) -> Option<String> {
    if let Some((id, t)) = CLIENT_ID.lock().ok().and_then(|g| g.clone()) {
        if t.elapsed().as_secs() < 6 * 3600 {
            return Some(id);
        }
    }
    let html = match http.get("https://soundcloud.com/").send().await {
        Ok(r) => r.text().await.unwrap_or_default(),
        Err(e) => {
            tracing::warn!("soundcloud: главная страница не открылась: {}", e);
            return None;
        }
    };
    let mut id = regex::Regex::new(r#""hydratable"\s*:\s*"apiClient"\s*,\s*"data"\s*:\s*\{\s*"id"\s*:\s*"([^"]+)""#)
        .ok()?
        .captures(&html)
        .map(|c| c[1].to_string());
    if id.is_none() {
        let scripts: Vec<String> = regex::Regex::new(r#"<script[^>]+src="(https://a-v2\.sndcdn\.com/[^"]+)""#)
            .ok()?
            .captures_iter(&html)
            .map(|c| c[1].to_string())
            .collect();
        let re = regex::Regex::new(r#"client_id:"([A-Za-z0-9]{32})""#).ok()?;
        for s in scripts.iter().rev() {
            if let Ok(r) = http.get(s).send().await {
                let js = r.text().await.unwrap_or_default();
                if let Some(c) = re.captures(&js) {
                    id = Some(c[1].to_string());
                    break;
                }
            }
        }
    }
    tracing::info!("soundcloud: client_id {}", if id.is_some() { "найден" } else { "не найден" });
    let id = id?;
    if let Ok(mut g) = CLIENT_ID.lock() {
        *g = Some((id.clone(), std::time::Instant::now()));
    }
    Some(id)
}

/// Выбор файла: (preset, protocol) в порядке предпочтения.
fn pick(transcodings: &[Value]) -> Option<&Value> {
    let order = [("mp3", "progressive"), ("aac", "hls"), ("mp3", "hls"), ("opus", "hls")];
    order.iter().find_map(|(preset, proto)| {
        transcodings.iter().find(|t| {
            let p = t["format"]["protocol"].as_str().unwrap_or("");
            t["snipped"].as_bool() != Some(true)
                && !p.contains("encrypted")
                && p == *proto
                && t["preset"].as_str().map_or(false, |s| s.starts_with(&format!("{}_", preset)))
        })
    })
}

pub async fn soundcloud_handler(author: Option<&str>, song: Option<&str>, key: Option<&str>, short: Option<&str>) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let link = match (author, song, short) {
        (Some(a), Some(s), _) => match key {
            Some(k) => format!("https://soundcloud.com/{}/{}/s-{}", a, s, k),
            None => format!("https://soundcloud.com/{}/{}", a, s),
        },
        (_, _, Some(sh)) => match http.get(format!("https://on.soundcloud.com/{}", sh)).send().await {
            Ok(r) => {
                let u = r.url().clone();
                tracing::info!("soundcloud: короткая ссылка {} ведёт на {}", sh, u.path());
                format!("https://soundcloud.com{}", u.path())
            }
            Err(_) => return json!({ "error": "fetch.short_link" }),
        },
        _ => return json!({ "error": "link.unsupported" }),
    };

    let Some(cid) = client_id(&http).await else {
        return json!({ "error": "fetch.fail" });
    };
    let resp = match http
        .get("https://api-v2.soundcloud.com/resolve")
        .query(&[("url", link.as_str()), ("client_id", cid.as_str())])
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("soundcloud: запрос не прошёл: {}", e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let track: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if track["kind"] != "track" {
        tracing::warn!("soundcloud: HTTP {}, это не трек: {}", status, common::snippet(&text));
        return json!({ "error": if track["kind"].is_string() { "link.unsupported" } else { "fetch.empty" } });
    }
    match track["policy"].as_str() {
        Some("BLOCK") => return json!({ "error": "content.video.region" }),
        Some("SNIP") => return json!({ "error": "soundcloud.paid" }),
        _ => {}
    }
    let transcodings = track["media"]["transcodings"].as_array().cloned().unwrap_or_default();
    let Some(t) = pick(&transcodings) else {
        tracing::warn!("soundcloud: нет подходящего формата");
        return json!({ "error": "fetch.empty" });
    };
    let preset = t["preset"].as_str().unwrap_or("").split('_').next().unwrap_or("mp3").to_string();
    let proto = t["format"]["protocol"].as_str().unwrap_or("").to_string();
    tracing::info!("soundcloud: «{}», формат {} ({})", track["title"].as_str().unwrap_or(""), preset, proto);

    let mut req = http.get(t["url"].as_str().unwrap_or("")).query(&[("client_id", cid.as_str())]);
    if let Some(auth) = track["track_authorization"].as_str() {
        req = req.query(&[("track_authorization", auth)]);
    }
    let file: Value = match req.send().await {
        Ok(r) => r.json().await.unwrap_or(Value::Null),
        Err(_) => Value::Null,
    };
    let Some(url) = file["url"].as_str().map(|s| s.to_string()) else {
        tracing::warn!("soundcloud: ссылка на файл не выдана");
        return json!({ "error": "fetch.empty" });
    };
    let name = format!("soundcloud_{}", track["id"]);
    if proto == "hls" {
        common::allow_hls(&url, vec![]);
        json!({ "urls": url, "isHLS": true, "isAudioOnly": true, "filename": format!("{}.m4a", name), "audioFilename": name })
    } else {
        json!({ "urls": url, "isAudioOnly": true, "bestAudio": "mp3", "filename": format!("{}.mp3", name) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_mp3_file_then_aac() {
        let t = vec![
            json!({ "preset": "opus_0_0", "format": { "protocol": "hls" }, "url": "o" }),
            json!({ "preset": "aac_160k", "format": { "protocol": "hls" }, "url": "a" }),
            json!({ "preset": "mp3_1_0", "format": { "protocol": "progressive" }, "url": "m" }),
        ];
        assert_eq!(pick(&t).unwrap()["url"], "m");
        assert_eq!(pick(&t[..2]).unwrap()["url"], "a");
        let enc = vec![json!({ "preset": "aac_1", "format": { "protocol": "ctr-encrypted-hls" }, "url": "x" })];
        assert!(pick(&enc).is_none());
    }
}
