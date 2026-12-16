use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::config::Config;

/// Клиент YouTube, от имени которого делается запрос.
/// Значения взяты из yt-dlp: эти клиенты не требуют PO-токена и расшифровки подписи.
struct YtClient {
    /// Короткое имя для журнала.
    label: &'static str,
    name: &'static str,
    name_id: u32,
    version: &'static str,
    user_agent: &'static str,
    device_make: Option<&'static str>,
    device_model: Option<&'static str>,
    os_name: Option<&'static str>,
    os_version: Option<&'static str>,
    android_sdk: Option<u32>,
}

/// User-Agent, с которым потом скачиваются сами файлы.
pub const DOWNLOAD_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

const CLIENTS: &[YtClient] = &[
    YtClient {
        label: "visionos",
        name: "VISIONOS",
        name_id: 101,
        version: "1.02",
        user_agent: DOWNLOAD_USER_AGENT,
        device_make: Some("Apple"),
        device_model: Some("RealityDevice17,1"),
        os_name: Some("visionOS"),
        os_version: Some("26.5.23O471"),
        android_sdk: None,
    },
    YtClient {
        label: "android_vr",
        name: "ANDROID_VR",
        name_id: 28,
        version: "1.65.10",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        device_make: Some("Oculus"),
        device_model: Some("Quest 3"),
        os_name: Some("Android"),
        os_version: Some("12L"),
        android_sdk: Some(32),
    },
];

fn client_context(c: &YtClient) -> serde_json::Value {
    let mut client = json!({
        "clientName": c.name,
        "clientVersion": c.version,
        "userAgent": c.user_agent,
        "hl": "en",
        "gl": "US",
    });
    let obj = client.as_object_mut().unwrap();
    if let Some(v) = c.device_make { obj.insert("deviceMake".into(), json!(v)); }
    if let Some(v) = c.device_model { obj.insert("deviceModel".into(), json!(v)); }
    if let Some(v) = c.os_name { obj.insert("osName".into(), json!(v)); }
    if let Some(v) = c.os_version { obj.insert("osVersion".into(), json!(v)); }
    if let Some(v) = c.android_sdk { obj.insert("androidSdkVersion".into(), json!(v)); }
    client
}

#[derive(Debug, Deserialize, Default)]
struct ResponseContext {
    #[serde(rename = "visitorData")]
    visitor_data: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PlayerResponse {
    #[serde(rename = "videoDetails")]
    video_details: Option<VideoDetails>,
    #[serde(rename = "streamingData")]
    streaming_data: Option<StreamingData>,
    #[serde(rename = "playabilityStatus")]
    playability_status: Option<PlayabilityStatus>,
    #[serde(rename = "responseContext", default)]
    response_context: Option<ResponseContext>,
    #[serde(default)]
    captions: Option<serde_json::Value>,
}

/// Языки, на которые предлагаем авто-перевод субтитров.
const TRANSLATE_TO: &[&str] = &["kk", "ru", "en"];

/// Субтитры видео: дорожки и языки для авто-перевода YouTube.
fn subtitles_of(r: &PlayerResponse) -> Option<serde_json::Value> {
    let list = r.captions.as_ref()?.get("playerCaptionsTracklistRenderer")?;
    let name = |v: &serde_json::Value| -> String {
        v.get("simpleText").and_then(|s| s.as_str()).map(str::to_string).unwrap_or_else(|| {
            v.get("runs").and_then(|r| r.as_array()).map(|runs| {
                runs.iter().filter_map(|x| x.get("text").and_then(|t| t.as_str())).collect()
            }).unwrap_or_default()
        })
    };
    let tracks: Vec<serde_json::Value> = list.get("captionTracks")?.as_array()?.iter().filter_map(|t| {
        let url = t.get("baseUrl")?.as_str()?;
        let url = if url.starts_with('/') { format!("https://www.youtube.com{url}") } else { url.to_string() };
        Some(json!({
            "url": url,
            "lang": t.get("languageCode").and_then(|l| l.as_str()).unwrap_or(""),
            "name": t.get("name").map(name).unwrap_or_default(),
            "auto": t.get("kind").and_then(|k| k.as_str()) == Some("asr"),
            "translatable": t.get("isTranslatable").and_then(|b| b.as_bool()).unwrap_or(false),
        }))
    }).collect();
    if tracks.is_empty() {
        return None;
    }
    let available: Vec<&str> = list.get("translationLanguages").and_then(|l| l.as_array())
        .map(|l| l.iter().filter_map(|x| x.get("languageCode").and_then(|c| c.as_str())).collect())
        .unwrap_or_default();
    let translate: Vec<&str> = TRANSLATE_TO.iter().copied()
        .filter(|l| available.is_empty() || available.contains(l))
        .collect();
    Some(json!({ "tracks": tracks, "translate": translate }))
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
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

#[derive(Debug, Deserialize, Clone, Default)]
#[serde(default)]
struct Format {
    itag: u32,
    url: Option<String>,
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
    bitrate: Option<u64>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(rename = "contentLength")]
    content_length: Option<String>,
    #[serde(rename = "audioQuality")]
    audio_quality: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PlayabilityStatus {
    status: String,
    reason: Option<String>,
}

/// Что удалось получить от YouTube.
struct Fetched {
    response: PlayerResponse,
    /// false — прямые ссылки на файлы YouTube не отдаёт (403), нужно качать через HLS.
    direct_ok: bool,
}

/// Проверяет, что YouTube действительно отдаёт файл, а не только его начало:
/// без PO-токена первые 1–2 МБ приходят, а дальше 403.
async fn probe_direct(response: &PlayerResponse) -> bool {
    let Some(f) = response
        .streaming_data
        .as_ref()
        .and_then(|d| d.adaptive_formats.as_ref())
        .and_then(|fs| {
            fs.iter()
                .filter(|f| f.url.is_some())
                .max_by_key(|f| f.content_length.as_deref().and_then(|l| l.parse::<u64>().ok()).unwrap_or(0))
        })
    else {
        return false;
    };
    let len: u64 = f.content_length.as_deref().and_then(|l| l.parse().ok()).unwrap_or(0);
    let offset = len * 3 / 4;
    let Ok(http) = super::common::via_youtube_proxy(Client::builder())
        .user_agent(DOWNLOAD_USER_AGENT)
        .timeout(std::time::Duration::from_secs(15))
        .build()
    else {
        return false;
    };
    match http
        .get(f.url.as_deref().unwrap_or_default())
        .header(reqwest::header::RANGE, format!("bytes={}-{}", offset, offset + 1023))
        .send()
        .await
    {
        Ok(r) => {
            tracing::info!("youtube: проверка прямой ссылки (байт {}): HTTP {}", offset, r.status());
            r.status().is_success()
        }
        Err(e) => {
            tracing::warn!("youtube: проверка прямой ссылки не прошла: {}", e);
            false
        }
    }
}

/// Пробует клиентов по очереди и возвращает первый ответ, где файлы реально скачиваются.
/// Каждая попытка пишется в журнал, чтобы было видно, что ответил YouTube.
async fn fetch_player(video_id: &str) -> Result<Fetched, &'static str> {
    let mut visitor_data: Option<String> = None;
    let mut last_error = "fetch.empty";
    // Ответ, где прямые ссылки не работают, но есть HLS: запасной вариант.
    let mut hls_fallback: Option<PlayerResponse> = None;

    for c in CLIENTS {
        // Если YouTube заподозрил робота, повторяем тем же клиентом с visitorData.
        for attempt in 0..2 {
            if attempt == 1 && visitor_data.is_none() {
                break;
            }
            let http = super::common::via_youtube_proxy(Client::builder())
                .user_agent(c.user_agent)
                .timeout(std::time::Duration::from_secs(20))
                .build()
                .map_err(|_| "fetch.critical")?;

            let body = json!({
                "videoId": video_id,
                "context": { "client": client_context(c) },
                "contentCheckOk": true,
                "racyCheckOk": true,
                "playbackContext": { "contentPlaybackContext": { "html5Preference": "HTML5_PREF_WANTS" } },
            });

            let mut req = http
                .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
                .header("X-YouTube-Client-Name", c.name_id.to_string())
                .header("X-YouTube-Client-Version", c.version)
                .header("Origin", "https://www.youtube.com")
                .json(&body);
            if let Some(v) = &visitor_data {
                req = req.header("X-Goog-Visitor-Id", v);
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!("youtube[{}] {}: запрос не прошёл: {}", c.label, video_id, e);
                    last_error = "fetch.critical";
                    break;
                }
            };
            let http_status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let parsed: PlayerResponse = match serde_json::from_str(&text) {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!(
                        "youtube[{}] {}: HTTP {}, непонятный ответ ({}): {}",
                        c.label, video_id, http_status, e, text.chars().take(300).collect::<String>()
                    );
                    last_error = "fetch.critical";
                    break;
                }
            };

            let had_visitor = visitor_data.is_some();
            if visitor_data.is_none() {
                visitor_data = parsed.response_context.as_ref().and_then(|r| r.visitor_data.clone());
            }

            let (status, reason) = parsed
                .playability_status
                .as_ref()
                .map(|p| (p.status.clone(), p.reason.clone().unwrap_or_default()))
                .unwrap_or_else(|| ("NONE".into(), String::new()));
            let urls = parsed
                .streaming_data
                .as_ref()
                .map(|d| d.adaptive_formats.iter().flatten().filter(|f| f.url.is_some()).count())
                .unwrap_or(0);
            let has_hls = parsed.streaming_data.as_ref().map_or(false, |d| d.hls_manifest_url.is_some());
            tracing::info!(
                "youtube[{}] {}: HTTP {}, статус {} {:?}, файлов со ссылками: {}, HLS: {}{}",
                c.label, video_id, http_status, status, reason, urls,
                if has_hls { "есть" } else { "нет" },
                if had_visitor { " (с visitorData)" } else { "" }
            );

            if status == "OK" && (urls > 0 || has_hls) {
                if urls > 0 && probe_direct(&parsed).await {
                    return Ok(Fetched { response: parsed, direct_ok: true });
                }
                tracing::warn!("youtube[{}] {}: прямые ссылки не работают", c.label, video_id);
                if has_hls && hls_fallback.is_none() {
                    hls_fallback = Some(parsed);
                }
                last_error = "youtube.blocked";
                break;
            }
            last_error = playability_error(&status, &reason);
            if last_error != "youtube.bot_check" || had_visitor {
                break;
            }
        }
    }

    if let Some(response) = hls_fallback {
        tracing::info!("youtube {}: скачиваю через HLS", video_id);
        return Ok(Fetched { response, direct_ok: false });
    }
    Err(last_error)
}

/// Переводит ответ YouTube в код ошибки, понятный странице.
fn playability_error(status: &str, reason: &str) -> &'static str {
    let r = reason.to_lowercase();
    if r.contains("bot") {
        "youtube.bot_check"
    } else if r.contains("age") || status == "AGE_CHECK_REQUIRED" {
        "content.video.age"
    } else if r.contains("country") || r.contains("region") {
        "content.video.region"
    } else if r.contains("private") {
        "content.video.private"
    } else if status == "LIVE_STREAM_OFFLINE" || r.contains("live") {
        "content.video.live"
    } else if status == "OK" {
        "fetch.empty"
    } else {
        "content.video.unavailable"
    }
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
    let (player_response, direct_ok) = match fetch_player(video_id).await {
        Ok(f) => (f.response, f.direct_ok),
        Err(code) => return Ok(json!({ "error": code })),
    };
    let subtitles = subtitles_of(&player_response);
    let mut out = build(player_response, direct_ok, video_id, quality, codec, container, is_audio_only, is_audio_muted, youtube_hls)?;
    if let (Some(subs), Some(obj)) = (subtitles, out.as_object_mut()) {
        if !obj.contains_key("error") {
            obj.insert("subtitles".into(), subs);
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn build(
    player_response: PlayerResponse,
    direct_ok: bool,
    video_id: &str,
    quality: &str,
    codec: &str,
    container: &str,
    is_audio_only: bool,
    is_audio_muted: bool,
    youtube_hls: bool,
) -> Result<serde_json::Value, String> {
    let streaming_data = player_response.streaming_data.ok_or("fetch.empty")?;

    // HLS: если попросили, или если прямые ссылки не работают.
    if (youtube_hls || !direct_ok) && streaming_data.hls_manifest_url.is_some() {
        let suffix = if is_audio_only { "_audio.m4a" } else { ".mp4" };
        return Ok(json!({
            "urls": streaming_data.hls_manifest_url,
            "filename": format!("youtube_{}{}", video_id, suffix),
            "audioFilename": format!("youtube_{}_audio", video_id),
            "isHLS": true,
            "type": "remux",
        }));
    }

    // Обычный файл, где картинка и звук уже вместе (обычно 360p). Подходит, если нет ffmpeg.
    let progressive = streaming_data
        .formats
        .iter()
        .flatten()
        .filter(|f| f.url.is_some() && f.mime_type.as_deref().map_or(false, |m| m.starts_with("video/mp4")))
        .max_by_key(|f| f.bitrate.unwrap_or(0))
        .map(|f| json!({
            "url": f.url,
            "filename": format!("youtube_{}_{}x{}.mp4", video_id, f.width.unwrap_or(0), f.height.unwrap_or(0)),
        }));
    let adaptive_formats = streaming_data.adaptive_formats.unwrap_or_default();

    // Только аудио
    if is_audio_only {
        let audio = adaptive_formats.iter()
            .filter(|f| f.is_audio() && f.url.is_some())
            .max_by_key(|f| audio_rank(f));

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
        .filter(|f| f.is_audio() && f.url.is_some())
        .max_by_key(|f| audio_rank(f));

    match (video, audio) {
        (Some(v), Some(a)) => {
            let width = v.width.unwrap_or(0);
            let height = v.height.unwrap_or(0);
            Ok(json!({
                "urls": [v.url, a.url],
                "filename": format!("youtube_{}_{}x{}.mp4", video_id, width, height),
                "audioFilename": format!("youtube_{}_audio", video_id),
                "type": "merge",
                "progressive": progressive,
                "fileMetadata": {
                    "title": player_response.video_details.as_ref().map(|v| v.title.clone()),
                    "artist": player_response.video_details.as_ref().map(|v| v.author.clone()),
                },
            }))
        }
        _ => match progressive {
            Some(p) => Ok(json!({
                "urls": p["url"],
                "filename": p["filename"],
                "type": "proxy",
            })),
            None => Ok(json!({ "error": "fetch.empty" })),
        },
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
        .filter(|f| f.is_video() && f.url.is_some())
        .filter(|f| {
            let mime = f.mime_type.as_deref().unwrap_or("");
            match codec {
                "av1" => mime.contains("av01"),
                "vp9" => mime.contains("vp9"),
                // h264 (avc1) открывается любым плеером, в том числе стандартным в Windows.
                _ => mime.contains("avc1"),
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
            // Для вертикальных видео (Shorts) качество — это меньшая сторона кадра.
            match (f.width, f.height) {
                (Some(w), Some(h)) => w.min(h) <= target_height,
                (_, Some(h)) => h <= target_height,
                _ => true,
            }
        })
        .max_by_key(|f| f.bitrate.unwrap_or(0))
        .cloned()
}
impl Format {
    fn is_video(&self) -> bool {
        self.mime_type.as_deref().map_or(false, |m| m.starts_with("video/"))
    }
    fn is_audio(&self) -> bool {
        self.mime_type.as_deref().map_or(false, |m| m.starts_with("audio/"))
    }
}

/// Сначала m4a (его понимает любой плеер), потом по битрейту.
fn audio_rank(f: &Format) -> (bool, u64) {
    (
        f.mime_type.as_deref().map_or(false, |m| m.starts_with("audio/mp4")),
        f.bitrate.unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "responseContext": {"visitorData": "abc"},
        "playabilityStatus": {"status": "OK"},
        "videoDetails": {"videoId": "kJSmjHsrSpM", "title": "t", "author": "a"},
        "streamingData": {"adaptiveFormats": [
            {"itag": 137, "url": "https://v.googlevideo.com/1080", "mimeType": "video/mp4; codecs=\"avc1.640028\"", "bitrate": 4000000, "width": 1080, "height": 1920},
            {"itag": 313, "url": "https://v.googlevideo.com/2160", "mimeType": "video/webm; codecs=\"vp9\"", "bitrate": 9000000, "width": 2160, "height": 3840},
            {"itag": 136, "url": "https://v.googlevideo.com/720", "mimeType": "video/mp4; codecs=\"avc1.4d401f\"", "bitrate": 2000000, "width": 720, "height": 1280},
            {"itag": 251, "url": "https://v.googlevideo.com/opus", "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 160000},
            {"itag": 140, "url": "https://v.googlevideo.com/m4a", "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 130000}
        ]}
    }"#;

    #[test]
    fn parses_real_shaped_response() {
        let r: PlayerResponse = serde_json::from_str(SAMPLE).unwrap();
        assert_eq!(r.response_context.unwrap().visitor_data.as_deref(), Some("abc"));
        let f = r.streaming_data.unwrap().adaptive_formats.unwrap();

        // Вертикальное видео 1080x1920 подходит под «1080p».
        let v = select_video(&f, "1080", "h264", "auto").unwrap();
        assert_eq!(v.itag, 137);
        let v = select_video(&f, "720", "h264", "auto").unwrap();
        assert_eq!(v.itag, 136);

        // Звук: предпочитаем m4a.
        let a = f.iter().filter(|f| f.is_audio()).max_by_key(|f| audio_rank(f)).unwrap();
        assert_eq!(a.itag, 140);
    }

    #[test]
    fn explains_why_youtube_refused() {
        assert_eq!(playability_error("LOGIN_REQUIRED", "Sign in to confirm you're not a bot"), "youtube.bot_check");
        assert_eq!(playability_error("LOGIN_REQUIRED", "Sign in to confirm your age"), "content.video.age");
        assert_eq!(playability_error("ERROR", "Video unavailable"), "content.video.unavailable");
        assert_eq!(playability_error("UNPLAYABLE", "The uploader has not made this video available in your country"), "content.video.region");
    }
}
