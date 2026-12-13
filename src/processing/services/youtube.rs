use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

use crate::config::Config;

#[derive(Debug, Serialize)]
struct PlayerRequest {
    #[serde(rename = "videoId")]
    video_id: String,
    context: PlayerContext,
    #[serde(rename = "contentCheckOk")]
    content_check_ok: bool,
    #[serde(rename = "racyCheckOk")]
    racy_check_ok: bool,
}

#[derive(Debug, Serialize)]
struct PlayerContext {
    client: ClientInfo,
}

#[derive(Debug, Serialize)]
struct ClientInfo {
    #[serde(rename = "clientName")]
    client_name: String,
    #[serde(rename = "clientVersion")]
    client_version: String,
    hl: String,
    gl: String,
    #[serde(rename = "userAgent")]
    user_agent: String,
}

#[derive(Debug, Deserialize)]
struct PlayerResponse {
    #[serde(rename = "videoDetails")]
    video_details: Option<VideoDetails>,
    #[serde(rename = "streamingData")]
    streaming_data: Option<StreamingData>,
    #[serde(rename = "playabilityStatus")]
    playability_status: Option<PlayabilityStatus>,
}

#[derive(Debug, Deserialize)]
struct VideoDetails {
    #[serde(rename = "videoId")]
    video_id: String,
    title: String,
    author: String,
    #[serde(rename = "lengthSeconds")]
    length_seconds: String,
}

#[derive(Debug, Deserialize)]
struct StreamingData {
    #[serde(rename = "hlsManifestUrl")]
    hls_manifest_url: Option<String>,
    formats: Option<Vec<Format>>,
    #[serde(rename = "adaptiveFormats")]
    adaptive_formats: Option<Vec<Format>>,
}

#[derive(Debug, Deserialize, Clone)]
struct Format {
    itag: u32,
    url: Option<String>,
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
    bitrate: Option<u64>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(rename = "hasVideo")]
    has_video: Option<bool>,
    #[serde(rename = "hasAudio")]
    has_audio: Option<bool>,
    #[serde(rename = "audioQuality")]
    audio_quality: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PlayabilityStatus {
    status: String,
    reason: Option<String>,
}

pub async fn youtube_handler(
    video_id: &str,
    quality: &str,
    codec: &str,
    container: &str,
    is_audio_only: bool,
    is_audio_muted: bool,
    youtube_hls: bool,
    _config: &Config,
) -> Result<serde_json::Value, String> {
    let client = Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36")
        .build()
        .map_err(|e| e.to_string())?;

    let request_body = PlayerRequest {
        video_id: video_id.to_string(),
        context: PlayerContext {
            client: ClientInfo {
                client_name: "WEB".to_string(),
                client_version: "2.20241202.07.00".to_string(),
                hl: "en".to_string(),
                gl: "US".to_string(),
                user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36".to_string(),
            },
        },
        content_check_ok: true,
        racy_check_ok: true,
    };

    let response = client
        .post("https://www.youtube.com/youtubei/v1/player?key=AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8")
        .json(&request_body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let player_response: PlayerResponse = response.json().await.map_err(|e| e.to_string())?;

    // Проверка доступности видео
    if let Some(ref status) = player_response.playability_status {
        if status.status != "OK" {
            return Ok(json!({ "error": "content.video.unavailable" }));
        }
    }

    let streaming_data = player_response.streaming_data.ok_or("fetch.empty")?;

    // HLS режим
    if youtube_hls && streaming_data.hls_manifest_url.is_some() {
        return Ok(json!({
            "urls": streaming_data.hls_manifest_url,
            "filename": format!("youtube_{}.mp4", video_id),
            "audioFilename": format!("youtube_{}_audio", video_id),
            "isHLS": true,
            "type": "remux",
        }));
    }

    let adaptive_formats = streaming_data.adaptive_formats.unwrap_or_default();

    // Только аудио
    if is_audio_only {
        let audio = adaptive_formats.iter()
            .filter(|f| f.has_audio.unwrap_or(false) && f.url.is_some())
            .max_by_key(|f| f.bitrate.unwrap_or(0));

        if let Some(format) = audio {
            return Ok(json!({
                "urls": format.url,
                "filename": format!("youtube_{}_audio.m4a", video_id),
                "audioFilename": format!("youtube_{}_audio", video_id),
                "isAudioOnly": true,
                "type": "audio",
                "bestAudio": "m4a",
            }));
        }
        return Ok(json!({ "error": "fetch.empty" }));
    }

    // Видео без аудио
    if is_audio_muted {
        let video = select_video(&adaptive_formats, quality, codec, container);
        if let Some(v) = video {
            let width = v.width.unwrap_or(0);
            let height = v.height.unwrap_or(0);
            return Ok(json!({
                "urls": v.url,
                "filename": format!("youtube_{}_{}x{}.mp4", video_id, width, height),
                "audioFilename": format!("youtube_{}_audio", video_id),
                "type": "mute",
            }));
        }
        return Ok(json!({ "error": "fetch.empty" }));
    }

    // Видео + аудио (нужен remux)
    let video = select_video(&adaptive_formats, quality, codec, container);
    let audio = adaptive_formats.iter()
        .filter(|f| f.has_audio.unwrap_or(false) && f.url.is_some())
        .max_by_key(|f| f.bitrate.unwrap_or(0));

    match (video, audio) {
        (Some(v), Some(a)) => {
            let width = v.width.unwrap_or(0);
            let height = v.height.unwrap_or(0);
            Ok(json!({
                "urls": [v.url, a.url],
                "filename": format!("youtube_{}_{}x{}.mp4", video_id, width, height),
                "audioFilename": format!("youtube_{}_audio", video_id),
                "type": "merge",
                "fileMetadata": {
                    "title": player_response.video_details.as_ref().map(|v| v.title.clone()),
                    "artist": player_response.video_details.as_ref().map(|v| v.author.clone()),
                },
            }))
        }
        _ => Ok(json!({ "error": "fetch.empty" })),
    }
}

fn select_video(formats: &[Format], quality: &str, codec: &str, container: &str) -> Option<Format> {
    let target_height: u32 = if quality == "max" {
        4320
    } else {
        quality.parse().unwrap_or(1080)
    };

    formats
        .iter()
        .filter(|f| f.has_video.unwrap_or(false) && f.url.is_some())
        .filter(|f| {
            let mime = f.mime_type.as_deref().unwrap_or("");
            match codec {
                "av1" => mime.contains("av01"),
                "vp9" => mime.contains("vp9"),
                _ => mime.contains("avc1") || mime.contains("mp4"),
            }
        })
        .filter(|f| {
            let mime = f.mime_type.as_deref().unwrap_or("");
            match container {
                "mp4" => mime.contains("mp4"),
                "webm" => mime.contains("webm"),
                "mkv" => mime.contains("mp4") || mime.contains("webm"),
                _ => true,
            }
        })
        .filter(|f| {
            if let Some(h) = f.height {
                h <= target_height
            } else {
                true
            }
        })
        .max_by_key(|f| f.bitrate.unwrap_or(0))
        .cloned()
}