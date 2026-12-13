//! Одноклассники (ok.ru): видео, загруженные на сам сайт.

use serde_json::{json, Value};

use super::common;

fn height(name: &str) -> u32 {
    match name {
        "ultra" => 2160,
        "quad" => 1440,
        "full" => 1080,
        "hd" => 720,
        "sd" => 480,
        "low" => 360,
        "lowest" => 240,
        "mobile" => 144,
        _ => 0,
    }
}

pub async fn ok_handler(id: &str, quality: &str) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };
    let resp = match http.get(format!("https://ok.ru/video/{}", id)).send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("ok {}: страница не открылась: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let html = resp.text().await.unwrap_or_default();
    tracing::info!("ok {}: HTTP {}, страница {} байт", id, status, html.len());

    let re = regex::Regex::new(r#"data-module="OKVideo"[^>]*?data-options="(\{[^"]*\})""#).unwrap();
    let Some(options) = re.captures(&html).map(|c| common::html_unescape(&c[1])) else {
        tracing::warn!("ok {}: на странице нет плеера", id);
        return json!({ "error": "fetch.empty" });
    };
    let options: Value = serde_json::from_str(&options).unwrap_or(Value::Null);
    let meta: Value = options["flashvars"]["metadata"]
        .as_str()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);
    if meta.is_null() {
        tracing::warn!("ok {}: нет данных о видео в плеере", id);
        return json!({ "error": "fetch.empty" });
    }
    let provider = meta["provider"].as_str().unwrap_or("");
    if provider != "UPLOADED_ODKL" {
        tracing::warn!("ok {}: видео с другого сайта ({}), ok.ru его не хранит", id, provider);
        return json!({ "error": "link.unsupported" });
    }
    if meta["movie"]["is_live"].as_bool() == Some(true) {
        return json!({ "error": "content.video.live" });
    }

    let videos: Vec<&Value> = meta["videos"]
        .as_array()
        .map(|l| l.iter().filter(|v| v["disallowed"].as_bool() != Some(true) && v["url"].is_string()).collect())
        .unwrap_or_default();
    tracing::info!(
        "ok {}: «{}», качества: {}",
        id,
        meta["movie"]["title"].as_str().unwrap_or(""),
        videos.iter().filter_map(|v| v["name"].as_str()).collect::<Vec<_>>().join(", ")
    );
    let limit: u32 = if quality == "max" { u32::MAX } else { quality.parse().unwrap_or(1080) };
    let h = |v: &Value| height(v["name"].as_str().unwrap_or(""));
    let best = videos
        .iter()
        .copied()
        .filter(|v| h(v) <= limit)
        .max_by_key(|v| h(v))
        .or_else(|| videos.iter().copied().min_by_key(|v| h(v)));
    let Some(v) = best else {
        return json!({ "error": "fetch.empty" });
    };
    json!({
        "urls": v["url"],
        "filename": format!("ok_{}_{}p.mp4", id, h(v)),
        "audioFilename": format!("ok_{}_audio", id),
        "fileMetadata": { "title": meta["movie"]["title"] },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_player_options() {
        let html = r#"<div data-module="OKVideo" data-options="{&quot;flashvars&quot;:{&quot;metadata&quot;:&quot;{}&quot;}}" data-x="1">"#;
        let re = regex::Regex::new(r#"data-module="OKVideo"[^>]*?data-options="(\{[^"]*\})""#).unwrap();
        let o: Value = serde_json::from_str(&common::html_unescape(&re.captures(html).unwrap()[1])).unwrap();
        assert_eq!(o["flashvars"]["metadata"], "{}");
        assert_eq!(height("full"), 1080);
    }
}
