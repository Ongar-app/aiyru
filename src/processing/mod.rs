pub mod url;
pub mod patterns;
pub mod match_action;
pub mod services;

use serde_json::{json, Value};
use url::extract;
use patterns::testers;
use match_action::{match_action, MatchActionInput};
use crate::config::Config;

pub async fn process_request(
    url: &str,
    params: &Value,
    config: &Config,
) -> Value {
    // Парсинг URL
    let parsed = match extract(url) {
        Some(p) => p,
        None => {
            return json!({
                "status": "error",
                "error": { "code": "error.api.link.invalid" }
            });
        }
    };

    let host = parsed.host.as_str();
    let pattern_match = &parsed.pattern_match;
    tracing::info!("запрос: сервис {}, {:?}", host, pattern_match);

    // Проверка поддержки сервиса
    if !config.enabled_services.contains(host) {
        return json!({
            "status": "error",
            "error": { "code": "error.api.service.unsupported" }
        });
    }

    // Валидация паттерна
    let testers_map = testers();
    if let Some(tester) = testers_map.get(host) {
        if !tester(pattern_match) {
            return json!({
                "status": "error",
                "error": {
                    "code": "error.api.link.unsupported",
                    "context": { "service": host }
                }
            });
        }
    }

    // Извлечение параметров
    let video_quality = params.get("videoQuality").and_then(|v| v.as_str()).unwrap_or("1080");
    let youtube_codec = params.get("youtubeVideoCodec").and_then(|v| v.as_str()).unwrap_or("h264");
    let youtube_container = params.get("youtubeVideoContainer").and_then(|v| v.as_str()).unwrap_or("auto");
    let download_mode = params.get("downloadMode").and_then(|v| v.as_str()).unwrap_or("auto");
    let is_audio_only = download_mode == "audio";
    let is_audio_muted = download_mode == "mute";
    let youtube_hls = params.get("youtubeHLS").and_then(|v| v.as_bool()).unwrap_or(false);
    let audio_format = params.get("audioFormat").and_then(|v| v.as_str()).unwrap_or("mp3");
    let audio_bitrate = params.get("audioBitrate").and_then(|v| v.as_str()).unwrap_or("128");
    let convert_gif = params.get("convertGif").and_then(|v| v.as_bool()).unwrap_or(true);
    let always_proxy = params.get("alwaysProxy").and_then(|v| v.as_bool()).unwrap_or(false);
    let local_processing = params.get("localProcessing").and_then(|v| v.as_str()).unwrap_or("disabled");

    // Обработка в зависимости от сервиса
    let result = match host {
        "youtube" => {
            let video_id = pattern_match.get("id").map(|v| v.as_str()).unwrap_or("");
            services::youtube::youtube_handler(
                video_id,
                video_quality,
                youtube_codec,
                youtube_container,
                is_audio_only,
                is_audio_muted,
                youtube_hls,
                config,
            ).await
        }
        "bilibili" => Ok(services::bilibili::bilibili_handler(
            pattern_match.get("comId").map(|s| s.as_str()),
            pattern_match.get("tvId").map(|s| s.as_str()),
            pattern_match.get("comShortLink").map(|s| s.as_str()),
            pattern_match.get("partId").map(|s| s.as_str()),
            video_quality,
        ).await),
        "bluesky" => Ok(services::bluesky::bluesky_handler(
            pattern_match.get("user").map(|s| s.as_str()).unwrap_or(""),
            pattern_match.get("post").map(|s| s.as_str()).unwrap_or(""),
            video_quality,
            is_audio_only,
        ).await),
        "dailymotion" => Ok(services::dailymotion::dailymotion_handler(
            pattern_match.get("id").map(|s| s.as_str()).unwrap_or(""),
            video_quality,
        ).await),
        "loom" => Ok(services::loom::loom_handler(
            pattern_match.get("id").map(|s| s.as_str()).unwrap_or(""),
        ).await),
        "newgrounds" => Ok(services::newgrounds::newgrounds_handler(
            pattern_match.get("id").map(|s| s.as_str()),
            pattern_match.get("audioId").map(|s| s.as_str()),
            video_quality,
        ).await),
        "ok" => Ok(services::ok::ok_handler(
            pattern_match.get("id").map(|s| s.as_str()).unwrap_or(""),
            video_quality,
        ).await),
        "pinterest" => Ok(services::pinterest::pinterest_handler(
            pattern_match.get("id").map(|s| s.as_str()),
            pattern_match.get("shortLink").map(|s| s.as_str()),
            is_audio_only,
        ).await),
        "reddit" => Ok(services::reddit::reddit_handler(
            pattern_match.get("id").map(|s| s.as_str()),
            pattern_match.get("sub").map(|s| s.as_str()),
            pattern_match.get("shareId").map(|s| s.as_str()),
            pattern_match.get("shortId").map(|s| s.as_str()),
        ).await),
        "rutube" => Ok(services::rutube::rutube_handler(
            pattern_match.get("id").map(|s| s.as_str()),
            pattern_match.get("key").map(|s| s.as_str()),
            pattern_match.get("yappyId").map(|s| s.as_str()),
            video_quality,
        ).await),
        "snapchat" => Ok(services::snapchat::snapchat_handler(
            pattern_match.get("spotlightId").map(|s| s.as_str()),
            pattern_match.get("username").map(|s| s.as_str()),
            pattern_match.get("storyId").map(|s| s.as_str()),
            pattern_match.get("shortLink").map(|s| s.as_str()),
        ).await),
        "soundcloud" => Ok(services::soundcloud::soundcloud_handler(
            pattern_match.get("author").map(|s| s.as_str()),
            pattern_match.get("song").map(|s| s.as_str()),
            pattern_match.get("accessKey").map(|s| s.as_str()),
            pattern_match.get("shortLink").map(|s| s.as_str()),
        ).await),
        "streamable" => Ok(services::streamable::streamable_handler(
            pattern_match.get("id").map(|s| s.as_str()).unwrap_or(""),
            video_quality,
        ).await),
        "tumblr" => Ok(services::tumblr::tumblr_handler(
            pattern_match.get("user").map(|s| s.as_str()).unwrap_or(""),
            pattern_match.get("id").map(|s| s.as_str()).unwrap_or(""),
            is_audio_only,
        ).await),
        "twitch" => Ok(services::twitch::twitch_handler(
            pattern_match.get("clip").map(|s| s.as_str()).unwrap_or(""),
            video_quality,
        ).await),
        "twitter" => Ok(services::twitter::twitter_handler(
            pattern_match.get("id").map(|s| s.as_str()).unwrap_or(""),
            pattern_match.get("index").and_then(|s| s.parse().ok()),
            is_audio_only,
        ).await),
        "vimeo" => Ok(services::vimeo::vimeo_handler(
            pattern_match.get("id").map(|s| s.as_str()).unwrap_or(""),
            pattern_match.get("password").map(|s| s.as_str()),
            video_quality,
        ).await),
        "facebook" => Ok(services::facebook::facebook_handler(
            pattern_match.get("id").map(|s| s.as_str()),
            pattern_match.get("shareType").map(|s| s.as_str()),
            pattern_match.get("shortLink").map(|s| s.as_str()),
            pattern_match.contains_key("watch"),
        ).await),
        "instagram" => Ok(services::instagram::instagram_handler(
            pattern_match.get("postId").map(|s| s.as_str()),
            pattern_match.get("shareId").map(|s| s.as_str()),
            pattern_match.contains_key("storyId"),
            is_audio_only,
        ).await),
        "threads" => Ok(services::threads::threads_handler(
            pattern_match.get("postId").map(|s| s.as_str()),
            pattern_match.get("user").map(|s| s.as_str()),
            pattern_match.get("shareId").map(|s| s.as_str()),
            is_audio_only,
        ).await),
        "tiktok" => Ok(services::tiktok::tiktok_handler(
            pattern_match.get("postId").map(|s| s.as_str()),
            pattern_match.get("shortLink").map(|s| s.as_str()),
            is_audio_only,
        ).await),
        "vk" => Ok(services::vk::vk_handler(
            pattern_match.get("ownerId").map(|s| s.as_str()).unwrap_or(""),
            pattern_match.get("videoId").map(|s| s.as_str()).unwrap_or(""),
            pattern_match.get("accessKey").map(|s| s.as_str()),
            video_quality,
        ).await),
        _ => {
            Ok(json!({ "error": "fetch.empty" }))
        }
    };

    match result {
        Ok(r) => {
            let progressive = r.get("progressive").cloned().filter(|p| !p.is_null());
            let subtitles = r.get("subtitles").cloned().filter(|p| !p.is_null());
            let is_hls = r.get("isHLS").and_then(|v| v.as_bool()).unwrap_or(false);
            let audio_only_service = r.get("isAudioOnly").and_then(|v| v.as_bool()).unwrap_or(false);
            let input = MatchActionInput {
                r,
                host: host.to_string(),
                audio_format: audio_format.to_string(),
                is_audio_only,
                is_audio_muted,
                convert_gif,
                audio_bitrate: audio_bitrate.to_string(),
                always_proxy,
                local_processing: local_processing.to_string(),
            };
            let mut out = match_action(input);
            // Сервис отдаёт только звук (SoundCloud, музыка Newgrounds): страница покажет «Скачать звук».
            if let (true, Some(obj)) = (audio_only_service, out.as_object_mut()) {
                if obj.get("status").and_then(|s| s.as_str()) != Some("error") {
                    obj.insert("audioOnly".into(), json!(true));
                }
            }
            if let (true, Some(obj)) = (is_hls, out.as_object_mut()) {
                if obj.get("status").and_then(|s| s.as_str()) == Some("tunnel") {
                    obj.insert("hls".into(), json!(true));
                }
            }
            if let (Some(subs), Some(obj)) = (subtitles, out.as_object_mut()) {
                if obj.get("status").and_then(|s| s.as_str()) != Some("error") {
                    obj.insert("subtitles".into(), subs);
                }
            }
            if let (Some(p), Some(obj)) = (progressive, out.as_object_mut()) {
                if obj.get("status").and_then(|s| s.as_str()) != Some("error") {
                    obj.insert("progressive".into(), p);
                }
            }
            out
        }
        Err(_e) => {
            json!({
                "status": "error",
                "error": {
                    "code": "error.api.fetch.critical",
                    "context": { "service": host }
                }
            })
        }
    }
}