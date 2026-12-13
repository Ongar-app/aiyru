use serde_json::{json, Value};

pub struct MatchActionInput {
    pub r: Value,
    pub host: String,
    pub audio_format: String,
    pub is_audio_only: bool,
    pub is_audio_muted: bool,
    pub disable_metadata: bool,
    pub filename_style: String,
    pub convert_gif: bool,
    pub audio_bitrate: String,
    pub always_proxy: bool,
    pub local_processing: String,
}

pub fn match_action(input: MatchActionInput) -> Value {
    let r = &input.r;
    let host = input.host.as_str();

    // Если сервис вернул ошибку
    if let Some(error) = r.get("error").and_then(|v| v.as_str()) {
        return json!({
            "status": "error",
            "error": { "code": format!("error.api.{}", error) }
        });
    }

    // Несколько файлов (карусель Instagram, фото-пост TikTok): отдаём списком.
    if let Some(picker) = r.get("picker").and_then(|p| p.as_array()).filter(|p| !p.is_empty()) {
        return json!({
            "status": "picker",
            "picker": picker,
        });
    }

    let urls = r.get("urls").cloned().unwrap_or(json!([]));
    let filename = r.get("filename").and_then(|v| v.as_str()).unwrap_or("video.mp4");
    let is_hls = r.get("isHLS").and_then(|v| v.as_bool()).unwrap_or(false);
    let stream_type = r.get("type").and_then(|v| v.as_str()).unwrap_or("proxy");

    // Определяем action
    let action = if r.get("isPhoto").and_then(|v| v.as_bool()).unwrap_or(false) {
        "photo"
    } else if r.get("isGif").and_then(|v| v.as_bool()).unwrap_or(false) && input.convert_gif {
        "gif"
    } else if input.is_audio_only {
        "audio"
    } else if input.is_audio_muted {
        "muteVideo"
    } else if is_hls {
        "hls"
    } else {
        "video"
    };

    // Определяем responseType и params
    let (response_type, params) = match action {
        "audio" => {
            // Сервисы без поддержки аудио
            let audio_ignore = ["facebook", "tumblr", "pinterest", "streamable", "snapchat", "twitch"];
            if audio_ignore.contains(&host) {
                return json!({
                    "status": "error",
                    "error": { "code": "error.api.service.audio_not_supported" }
                });
            }

            let audio_url = if urls.is_array() {
                urls.as_array().and_then(|a| a.get(1)).cloned().unwrap_or(urls.clone())
            } else {
                urls.clone()
            };

            let audio_format = if input.audio_format == "best" {
                r.get("bestAudio").and_then(|v| v.as_str()).unwrap_or("m4a")
            } else {
                input.audio_format.as_str()
            };

            let process_type = if input.audio_format == "best" && r.get("bestAudio").is_some() {
                if host == "soundcloud" { "audio" } else { "proxy" }
            } else {
                "audio"
            };

            ("tunnel", json!({
                "type": process_type,
                "url": audio_url,
                "audioBitrate": input.audio_bitrate,
                "audioCopy": input.audio_format == "best",
                "audioFormat": audio_format,
                "isHLS": is_hls,
            }))
        }
        "video" => {
            match host {
                "youtube" => ("tunnel", json!({ "type": stream_type })),
                "bilibili" => ("tunnel", json!({ "type": "merge" })),
                "rutube" | "vimeo" => {
                    if urls.is_array() {
                        ("tunnel", json!({ "type": "merge" }))
                    } else if r.get("subtitles").is_some() {
                        ("tunnel", json!({ "type": "remux" }))
                    } else {
                        ("redirect", json!({ "url": urls }))
                    }
                }
                "twitter" => {
                    if stream_type == "remux" {
                        ("tunnel", json!({ "type": "remux" }))
                    } else {
                        ("redirect", json!({ "url": urls }))
                    }
                }
                "vk" | "tiktok" => {
                    if r.get("subtitles").is_some() {
                        ("tunnel", json!({ "type": "remux" }))
                    } else {
                        ("tunnel", json!({ "type": "proxy" }))
                    }
                }
                "facebook" | "instagram" | "tumblr" | "pinterest" | "streamable" | "snapchat" | "twitch" => {
                    ("redirect", json!({ "url": urls }))
                }
                _ => ("tunnel", json!({ "type": "proxy" })),
            }
        }
        "muteVideo" => {
            let mute_type = if urls.is_array() && !is_hls { "proxy" } else { "mute" };
            ("tunnel", json!({
                "type": mute_type,
                "url": if urls.is_array() { urls.as_array().and_then(|a| a.first()).cloned().unwrap_or(urls.clone()) } else { urls.clone() },
                "isHLS": is_hls,
            }))
        }
        "hls" => {
            let hls_type = if urls.is_array() { "merge" } else { "remux" };
            ("tunnel", json!({
                "type": hls_type,
                "isHLS": true,
            }))
        }
        "photo" => ("tunnel", json!({ "type": "proxy" })),
        "gif" => ("tunnel", json!({ "type": "gif" })),
        _ => {
            return json!({
                "status": "error",
                "error": { "code": "error.api.fetch.empty" }
            });
        }
    };

    // alwaysProxy превращает redirect в tunnel
    let (final_response_type, final_params) = if input.always_proxy && response_type == "redirect" {
        ("tunnel", json!({ "type": "proxy", "url": params.get("url").cloned().unwrap_or(urls.clone()) }))
    } else {
        (response_type, params)
    };

    // localProcessing
    let extra_types = ["merge", "remux", "mute", "audio", "gif"];
    let is_preferred_with_extra = input.local_processing == "preferred"
        && final_params.get("type").and_then(|v| v.as_str()).map_or(false, |t| extra_types.contains(&t));

    let final_response_type = if input.local_processing == "forced" || is_preferred_with_extra {
        "local-processing"
    } else {
        final_response_type
    };

    // Формируем финальный ответ
    match final_response_type {
        "redirect" => {
            json!({
                "status": "redirect",
                "url": final_params.get("url").unwrap_or(&urls),
                "filename": filename,
            })
        }
        "tunnel" => {
            // В реальном коде здесь создаётся tunnel URL через create_stream
            // Пока возвращаем прямой URL для тестирования
            json!({
                "status": "tunnel",
                "url": final_params.get("url").unwrap_or(&urls),
                "filename": filename,
            })
        }
        "local-processing" => {
            json!({
                "status": "local-processing",
                "type": final_params.get("type").unwrap_or(&json!("merge")),
                "service": host,
                "tunnel": if urls.is_array() { urls } else { json!([urls]) },
                "output": {
                    "type": "video/mp4",
                    "filename": filename,
                    "metadata": r.get("fileMetadata"),
                },
                "audio": if input.is_audio_only {
                    Some(json!({
                        "copy": final_params.get("audioCopy").and_then(|v| v.as_bool()).unwrap_or(false),
                        "format": final_params.get("audioFormat").and_then(|v| v.as_str()).unwrap_or("mp3"),
                        "bitrate": input.audio_bitrate,
                    }))
                } else {
                    None
                },
                "isHLS": is_hls,
            })
        }
        _ => json!({
            "status": "error",
            "error": { "code": "error.api.generic" }
        }),
    }
}