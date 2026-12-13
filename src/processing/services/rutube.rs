//! Rutube: видео, shorts, закрытые видео по ссылке с ключом. Скачивает ffmpeg через HLS.

use serde_json::{json, Value};

use super::common;

pub async fn rutube_handler(id: Option<&str>, key: Option<&str>, yappy: Option<&str>, quality: &str) -> Value {
    let http = match common::client(common::BROWSER_USER_AGENT) {
        Ok(c) => c,
        Err(_) => return json!({ "error": "fetch.critical" }),
    };

    if let Some(y) = yappy {
        let body: Value = match http
            .get("https://rutube.ru/pangolin/api/web/yappy/v4/yappypage/")
            .query(&[("client", "wdp"), ("videoId", y), ("page", "1"), ("page_size", "1")])
            .send()
            .await
        {
            Ok(r) => r.json().await.unwrap_or(Value::Null),
            Err(e) => {
                tracing::warn!("rutube yappy {}: запрос не прошёл: {}", y, e);
                return json!({ "error": "fetch.critical" });
            }
        };
        let link = body["results"]
            .as_array()
            .and_then(|l| l.iter().find(|r| r["id"] == y))
            .and_then(|r| r["link"].as_str());
        tracing::info!("rutube yappy {}: {}", y, if link.is_some() { "файл найден" } else { "файла нет" });
        return match link {
            Some(l) => json!({ "urls": l, "filename": format!("rutube_yappy_{}.mp4", y) }),
            None => json!({ "error": "fetch.empty" }),
        };
    }

    let Some(id) = id else { return json!({ "error": "link.unsupported" }) };
    let mut req = http
        .get(format!("https://rutube.ru/api/play/options/{}/", id))
        .query(&[("no_404", "true"), ("referer", ""), ("pver", "v2")]);
    if let Some(k) = key {
        req = req.query(&[("p", k)]);
    }
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("rutube {}: запрос не прошёл: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let play: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if play["detail"]["type"] == "blocking_rule" {
        tracing::warn!("rutube {}: видео недоступно в вашей стране", id);
        return json!({ "error": "content.video.region" });
    }
    if play["live_streams"]["hls"].is_array() && play["live_streams"]["hls"].as_array().map_or(false, |a| !a.is_empty()) {
        return json!({ "error": "content.video.live" });
    }
    let Some(m3u8) = play["video_balancer"]["m3u8"].as_str() else {
        tracing::warn!("rutube {}: HTTP {}, видео нет: {}", id, status, common::snippet(&text));
        return json!({ "error": "content.video.unavailable" });
    };
    tracing::info!("rutube {}: HTTP {}, «{}»", id, status, play["title"].as_str().unwrap_or(""));

    let master = match http.get(m3u8).send().await {
        Ok(r) => r.text().await.unwrap_or_default(),
        Err(e) => {
            tracing::warn!("rutube {}: плейлист не открылся: {}", id, e);
            return json!({ "error": "fetch.critical" });
        }
    };
    let variants = common::hls_variants(&master, m3u8);
    let Some(v) = common::pick_hls(&variants, quality, false) else {
        tracing::warn!("rutube {}: в плейлисте нет вариантов", id);
        return json!({ "error": "fetch.empty" });
    };
    tracing::info!("rutube {}: вариантов {}, выбрано {}x{}", id, variants.len(), v.width, v.height);
    common::allow_hls(&v.url, vec![]);
    json!({
        "urls": v.url,
        "isHLS": true,
        "filename": format!("rutube_{}_{}p.mp4", id, v.height),
        "audioFilename": format!("rutube_{}_audio", id),
        "fileMetadata": { "title": play["title"], "artist": play["author"]["name"] },
    })
}
