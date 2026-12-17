//! Монтаж (Премиум): один ролик из кусков разных видео.
//!
//! Страница хранит список фрагментов (ссылка, начало, конец) и присылает его
//! целиком. Сервер сам заново получает файлы по каждой ссылке (прямые ссылки
//! сервисов быстро устаревают), вырезает куски прямо из сети (ffmpeg качает
//! только нужную часть), приводит их к одному размеру кадра и склеивает.
//!
//! POST /montage/probe {link}       → название, длина, ссылка для просмотра
//! GET  /montage/media?url=…        → файл для плеера с перемоткой (Range)
//! GET  /montage/frame?url=…&t=…    → кадр JPEG (когда прямого файла нет)
//! POST /montage/start {проект}     → { id }
//! GET  /montage/status?id=…        → этап и прогресс
//! GET  /montage/file?id=…          → готовый ролик (после отдачи удаляется)
//! POST /montage/upload             → свой звук или музыка (тело запроса — файл) → { id }
//! POST /montage/say {text, voice}  → послушать реплику (WAV)
//!
//! Поверх склеенного ролика кладутся реплики, озвученные Piper (каждая со своего
//! места на шкале), и свои звуки или музыка. Пока звучит голос, звук видео и музыка
//! приглушаются.

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};

use super::{attachment, blocklist, merge::ffmpeg_path, safe_url};
use crate::processing::services::common;
use crate::AppState;

/// Больше фрагментов в одном ролике не берём.
pub const MAX_CLIPS: usize = 30;
/// Самый длинный готовый ролик, секунд.
pub const MAX_TOTAL: f64 = 30.0 * 60.0;
/// Больше реплик и звуков не берём.
const MAX_VOICES: usize = 300;
const MAX_SOUNDS: usize = 20;
const MAX_TEXTS: usize = 50;
/// Длина затемнения между фрагментами, секунд.
const FADE: f64 = 0.35;
/// Самая длинная реплика, знаков.
const MAX_LINE: usize = 600;
/// Самый большой загружаемый звук.
pub const MAX_UPLOAD: usize = 60 * 1024 * 1024;
/// Сколько хранится загруженный звук.
const UPLOAD_TTL: Duration = Duration::from_secs(4 * 60 * 60);
/// Самый короткий фрагмент, секунд.
const MIN_CLIP: f64 = 0.3;
/// Кадров в секунду в готовом ролике.
const FPS: u32 = 30;
/// Сколько роликов собирается одновременно: монтаж нагружает процессор.
const PARALLEL: usize = 2;
/// Сколько ждать сведений о видео от ffmpeg.
const PROBE_TIMEOUT: Duration = Duration::from_secs(40);
/// Часть файла для плеера за один запрос.
const MEDIA_CHUNK: u64 = 4 * 1024 * 1024;
/// Готовый, но не забранный ролик хранится столько.
const DONE_TTL: Duration = Duration::from_secs(20 * 60);
/// Предел для любого задания.
const MAX_JOB_AGE: Duration = Duration::from_secs(3 * 60 * 60);

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Clip {
    pub link: String,
    #[serde(default)]
    pub start: f64,
    /// Пусто — до конца видео.
    pub end: Option<f64>,
    /// Громкость звука фрагмента: 0 — без звука, 1 — как есть, до 2.
    pub volume: Option<f64>,
}

/// Реплика для озвучки: текст звучит с секунды `at` готового ролика.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct VoiceLine {
    pub at: f64,
    pub text: String,
    /// kk_f, kk_m, ru_f, ru_m
    pub voice: String,
}

/// Свой звук или музыка: загруженный файл звучит с секунды `at`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Sound {
    pub file: String,
    #[serde(default)]
    pub at: f64,
    /// С какой секунды самого файла начать.
    #[serde(default)]
    pub from: f64,
    /// Сколько секунд звучать. Пусто — весь файл (или до конца ролика при повторе).
    pub dur: Option<f64>,
    pub volume: Option<f64>,
    /// Повторять до конца ролика (фоновая музыка).
    #[serde(default, rename = "loop")]
    pub repeat: bool,
}

/// Надпись поверх ролика с секунды `at` на `dur` секунд.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Caption {
    pub at: f64,
    pub dur: f64,
    pub text: String,
    /// "top", "center" или "bottom" (по умолчанию).
    #[serde(default)]
    pub pos: String,
    /// "s", "m" (по умолчанию) или "l".
    #[serde(default)]
    pub size: String,
    /// "box" — на тёмной плашке (по умолчанию), "outline" — с обводкой.
    #[serde(default)]
    pub style: String,
}

/// Логотип в углу на весь ролик.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Logo {
    pub file: String,
    /// "tl", "tr" (по умолчанию), "bl", "br".
    #[serde(default)]
    pub pos: String,
    /// Ширина логотипа — доля ширины кадра (0.05–0.4).
    pub size: Option<f64>,
    pub opacity: Option<f64>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Project {
    #[serde(default)]
    pub texts: Vec<Caption>,
    pub logo: Option<Logo>,
    /// "fade" — плавное затемнение между фрагментами.
    #[serde(default)]
    pub transition: String,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub voices: Vec<VoiceLine>,
    #[serde(default)]
    pub sounds: Vec<Sound>,
    /// Приглушать звук видео и музыку, пока звучит голос (по умолчанию да).
    pub duck: Option<bool>,
    /// "16:9" (по умолчанию), "9:16" или "1:1".
    #[serde(default)]
    pub format: String,
    /// Как вписать кадр другой формы: "blur" (размытый фон, по умолчанию), "crop" или "pad".
    #[serde(default)]
    pub fit: String,
    /// "720" (по умолчанию) или "1080".
    #[serde(default)]
    pub quality: String,
    pub filename: Option<String>,
}

impl Project {
    pub fn validated(mut self) -> Result<Project, &'static str> {
        if self.clips.is_empty() {
            return Err("Добавьте хотя бы один фрагмент.");
        }
        if self.clips.len() > MAX_CLIPS {
            return Err("Слишком много фрагментов: не больше 30.");
        }
        let mut known = 0.0;
        for c in &mut self.clips {
            c.link = c.link.trim().to_string();
            let own = super::files::is_file_link(&c.link);
            if !own && !(c.link.starts_with("https://") || c.link.starts_with("http://")) || c.link.len() > 2048 {
                return Err("У фрагмента неверная ссылка.");
            }
            if !c.start.is_finite() || c.start < 0.0 {
                return Err("Неверное начало фрагмента.");
            }
            if let Some(e) = c.end {
                if !e.is_finite() || e < c.start + MIN_CLIP {
                    return Err("Конец фрагмента должен быть позже начала.");
                }
                known += e - c.start;
            }
            match c.volume {
                Some(v) if !v.is_finite() || !(0.0..=2.0).contains(&v) => return Err("Громкость — от 0 до 200%."),
                _ => {}
            }
        }
        if known > MAX_TOTAL {
            return Err("Ролик длиннее 30 минут: сократите фрагменты.");
        }
        if self.voices.len() > MAX_VOICES {
            return Err("Слишком много реплик для озвучки: не больше 300.");
        }
        for v in &mut self.voices {
            v.text = v.text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !v.at.is_finite() || v.at < 0.0 || v.at > MAX_TOTAL {
                return Err("Неверное время реплики.");
            }
            if v.text.chars().count() > MAX_LINE {
                return Err("Реплика слишком длинная: не больше 600 знаков.");
            }
            if !super::dub::known(&v.voice) {
                return Err("Неизвестный голос.");
            }
        }
        self.voices.retain(|v| !v.text.is_empty());
        if self.sounds.len() > MAX_SOUNDS {
            return Err("Слишком много звуков: не больше 20.");
        }
        for x in &self.sounds {
            let ok_num = |v: f64| v.is_finite() && v >= 0.0;
            if !valid_id(&x.file) || !ok_num(x.at) || !ok_num(x.from) || x.at > MAX_TOTAL {
                return Err("Неверные данные звука.");
            }
            if x.dur.map_or(false, |d| !d.is_finite() || d <= 0.0) {
                return Err("Длина звука должна быть больше нуля.");
            }
            if x.volume.map_or(false, |v| !v.is_finite() || !(0.0..=2.0).contains(&v)) {
                return Err("Громкость — от 0 до 200%.");
            }
        }
        if self.texts.len() > MAX_TEXTS {
            return Err("Слишком много надписей: не больше 50.");
        }
        for c in &mut self.texts {
            c.text = c.text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
            if !c.at.is_finite() || c.at < 0.0 || !c.dur.is_finite() || c.dur < 0.3 || c.at > MAX_TOTAL {
                return Err("Неверное время надписи.");
            }
            if c.text.chars().count() > 200 {
                return Err("Надпись слишком длинная: не больше 200 знаков.");
            }
            if !matches!(c.pos.as_str(), "" | "top" | "center" | "bottom") || !matches!(c.size.as_str(), "" | "s" | "m" | "l")
                || !matches!(c.style.as_str(), "" | "box" | "outline") {
                return Err("Неверный вид надписи.");
            }
        }
        self.texts.retain(|c| !c.text.is_empty());
        if let Some(l) = &self.logo {
            if !valid_id(&l.file) || !matches!(l.pos.as_str(), "" | "tl" | "tr" | "bl" | "br")
                || l.size.map_or(false, |v| !v.is_finite() || !(0.05..=0.4).contains(&v))
                || l.opacity.map_or(false, |v| !v.is_finite() || !(0.1..=1.0).contains(&v)) {
                return Err("Неверные данные логотипа.");
            }
        }
        if !matches!(self.transition.as_str(), "" | "none" | "fade") {
            return Err("Неизвестный переход.");
        }
        if !matches!(self.format.as_str(), "" | "16:9" | "9:16" | "1:1") {
            return Err("Неизвестный формат кадра.");
        }
        if !matches!(self.fit.as_str(), "" | "blur" | "crop" | "pad") {
            return Err("Неизвестный способ вписать кадр.");
        }
        if !matches!(self.quality.as_str(), "" | "720" | "1080") {
            return Err("Качество — 720 или 1080.");
        }
        Ok(self)
    }

    /// Размер кадра готового ролика.
    pub fn size(&self) -> (u32, u32) {
        let base = if self.quality == "1080" { 1080 } else { 720 };
        let long = base * 16 / 9;
        match self.format.as_str() {
            "9:16" => (base, long),
            "1:1" => (base, base),
            _ => (long, base),
        }
    }
}

/// Откуда брать файлы одного видео.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    /// Картинка (или картинка со звуком).
    pub video: String,
    /// Звук отдельным файлом (YouTube).
    pub audio: Option<String>,
    /// Плейлист HLS: ffmpeg сам собирает части.
    pub hls: bool,
    /// Обычный файл для просмотра в браузере, если есть.
    pub preview: Option<String>,
    /// В файле для просмотра нет звука.
    pub preview_silent: bool,
    pub title: Option<String>,
}

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        _ => Vec::new(),
    }
}

fn is_picture(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".webp", ".heic", ".gif"].iter().any(|e| n.ends_with(e))
}
fn is_sound(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".mp3", ".m4a", ".opus", ".ogg", ".wav", ".aac", ".flac"].iter().any(|e| n.ends_with(e))
}

/// Разбирает ответ обработчика ссылки (тот же, что видит страница).
pub fn media_from(v: &Value) -> Result<Media, String> {
    let status = v["status"].as_str().unwrap_or("");
    if status == "error" {
        return Err(v["error"]["code"].as_str().unwrap_or("error.api.generic").to_string());
    }
    let title = v.pointer("/output/metadata/title").and_then(Value::as_str).map(String::from);
    let filename = v["filename"].as_str().or_else(|| v.pointer("/output/filename").and_then(Value::as_str)).unwrap_or("");
    let (urls, name) = match status {
        "picker" => {
            let item = v["picker"]
                .as_array()
                .and_then(|a| a.iter().find(|i| i["type"] == "video"))
                .ok_or("error.montage.no_video")?;
            (strings(&item["url"]), item["filename"].as_str().unwrap_or("").to_string())
        }
        "local-processing" => (strings(&v["tunnel"]), filename.to_string()),
        _ => (strings(&v["url"]), filename.to_string()),
    };
    if is_picture(&name) || is_sound(&name) || v["audioOnly"] == true || v["type"] == "audio" {
        return Err("error.montage.no_video".into());
    }
    let hls = v["hls"] == true || v["isHLS"] == true;
    let mut it = urls.into_iter();
    let video = it.next().ok_or("error.api.fetch.empty")?;
    let audio = it.next();
    let progressive = v.pointer("/progressive/url").and_then(Value::as_str).map(String::from);
    let (preview, preview_silent) = match (hls, progressive) {
        (true, _) => (None, false),
        (false, Some(p)) => (Some(p), false),
        (false, None) => (Some(video.clone()), audio.is_some() || v["type"] == "mute"),
    };
    Ok(Media { video, audio, hls, preview, preview_silent, title })
}

/// Получает свежие ссылки на файлы видео, как это делает главная страница.
async fn resolve(state: &AppState, link: &str, quality: &str) -> Result<Media, String> {
    // Своё видео, загруженное на сервер: ffmpeg читает его прямо с диска.
    if super::files::is_file_link(link) {
        let (path, name, video) = super::files::info_of(link).ok_or("error.files.gone")?;
        if !video {
            return Err("error.montage.no_video".into());
        }
        return Ok(Media {
            video: path.to_string_lossy().into_owned(),
            audio: None,
            hls: false,
            preview: Some(link.to_string()),
            preview_silent: false,
            title: Some(name),
        });
    }
    if blocklist::is_blocked(link) {
        return Err("error.api.content.blocked".into());
    }
    let params = json!({ "downloadMode": "auto", "videoQuality": quality });
    let config = state.config.read().await;
    let v = crate::processing::process_request(link, &params, &config).await;
    drop(config);
    let m = media_from(&v)?;
    // Ссылки отдал сам сервис, но в ffmpeg идут только публичные адреса.
    for u in std::iter::once(&m.video).chain(m.audio.iter()) {
        if safe_url::check(u).await.is_err() {
            return Err("error.api.fetch.fail".into());
        }
    }
    Ok(m)
}

/// Аргументы ffmpeg перед `-i` для ссылки: заголовки сервиса, прокси YouTube, повторы при сбоях.
pub fn input_args(url: &str) -> Vec<String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Vec::new(); // файл на сервере (загрузки и проверки)
    }
    let extra = common::headers_for(url);
    let ua = extra
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| crate::processing::services::youtube::DOWNLOAD_USER_AGENT.to_string());
    let other: String = extra
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("user-agent"))
        .map(|(k, v)| format!("{}: {}\r\n", k, v))
        .collect();
    let mut a: Vec<String> = vec!["-user_agent".into(), ua];
    if !other.is_empty() {
        a.extend(["-headers".into(), other]);
    }
    let yt = reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(common::is_youtube_host)).unwrap_or(false);
    if let (true, Some(p)) = (yt, common::youtube_proxy()) {
        a.extend(["-http_proxy".into(), p]);
    }
    for x in ["-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_delay_max", "5", "-rw_timeout", "30000000"] {
        a.push(x.into());
    }
    a
}

/// Длина видео (секунды) и есть ли в файле звук: ffmpeg читает только начало файла.
pub async fn probe(url: &str) -> Result<(Option<f64>, bool), String> {
    let mut cmd = tokio::process::Command::new(ffmpeg_path());
    cmd.arg("-hide_banner").args(input_args(url)).arg("-i").arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let out = tokio::time::timeout(PROBE_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "сервис долго не отвечает".to_string())?
        .map_err(|e| format!("ffmpeg не запускается: {e}"))?;
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.contains("Stream #") {
        if err.contains("403") {
            return Err("сервис не отдал файл (403)".into());
        }
        return Err("не удалось открыть видео".into());
    }
    Ok((parse_duration(&err), err.contains("Audio:")))
}

/// "Duration: 00:01:02.50," → 62.5
fn parse_duration(s: &str) -> Option<f64> {
    let rest = s.split("Duration: ").nth(1)?;
    let hms = rest.split(',').next()?.trim();
    let mut parts = hms.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    let d = h * 3600.0 + m * 60.0 + sec;
    (d > 0.0).then_some(d)
}

/// Фильтр картинки: кадр любой формы → ровно w×h, 30 кадров/с, длина ровно `dur`.
pub fn video_filter(fit: &str, w: u32, h: u32, dur: f64, extra: &str) -> String {
    let tail = format!("setsar=1,fps={FPS},format=yuv420p,tpad=stop_mode=clone:stop_duration={dur:.3}{extra}");
    match fit {
        "crop" => format!("[0:v]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},{tail}[v]"),
        "pad" => format!(
            "[0:v]scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,{tail}[v]"
        ),
        _ => {
            let (bw, bh) = (w / 4 / 2 * 2, h / 4 / 2 * 2);
            format!(
                "[0:v]split[bg][fg];[bg]scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh},boxblur=10:2,scale={w}:{h}[b];\
                 [fg]scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2[f];[b][f]overlay=(W-w)/2:(H-h)/2,{tail}[v]"
            )
        }
    }
}

/// Фрагмент, готовый к сборке.
#[derive(Debug, Clone)]
pub struct Piece {
    pub media: Media,
    pub start: f64,
    pub dur: f64,
    /// Есть ли у фрагмента звук.
    pub has_audio: bool,
    pub volume: f64,
    /// Плавно появиться из чёрного и уйти в чёрное (переход между фрагментами).
    pub fade_in: bool,
    pub fade_out: bool,
}

/// Запускает ffmpeg и пишет в `progress` обработанные миллисекунды (плюс `base`).
async fn run_ffmpeg(mut cmd: tokio::process::Command, progress: &AtomicU64, base: u64) -> Result<(), String> {
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|e| format!("ffmpeg не запускается: {e}"))?;
    let stdout = child.stdout.take();
    let reader = async {
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<u64>().ok()) {
                    progress.store(base + us / 1000, Ordering::Relaxed);
                }
            }
        }
    };
    let (_, out) = tokio::join!(reader, child.wait_with_output());
    let out = out.map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.chars().rev().take(600).collect::<String>().chars().rev().collect())
    }
}

fn ffmpeg_cmd() -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(ffmpeg_path());
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-nostats", "-progress", "pipe:1"]);
    cmd
}

/// Затемнение в начале и конце куска: (для картинки, для звука), каждое начинается с запятой.
fn fades(p: &Piece) -> (String, String) {
    let d = FADE.min(p.dur / 3.0);
    let out_at = (p.dur - d).max(0.0);
    let (mut v, mut a) = (String::new(), String::new());
    if p.fade_in {
        v.push_str(&format!(",fade=t=in:st=0:d={d:.3}"));
        a.push_str(&format!(",afade=t=in:st=0:d={d:.3}"));
    }
    if p.fade_out {
        v.push_str(&format!(",fade=t=out:st={out_at:.3}:d={d:.3}"));
        a.push_str(&format!(",afade=t=out:st={out_at:.3}:d={d:.3}"));
    }
    (v, a)
}

/// Вырезает кусок и приводит его к общему виду: H.264 w×h 30 к/с, звук AAC 48 кГц стерео.
pub async fn render_piece(p: &Piece, fit: &str, (w, h): (u32, u32), out: &Path, progress: &AtomicU64, base: u64) -> Result<(), String> {
    let mut cmd = ffmpeg_cmd();
    let span = |cmd: &mut tokio::process::Command, url: &str| {
        cmd.args(input_args(url));
        if p.start > 0.0 {
            cmd.arg("-ss").arg(format!("{:.3}", p.start));
        }
        // Чуть с запасом: точная длина задаётся на выходе.
        cmd.arg("-t").arg(format!("{:.3}", p.dur + 0.5)).arg("-i").arg(url);
    };
    span(&mut cmd, &p.media.video);
    let audio_in = match (&p.media.audio, p.has_audio && p.volume > 0.0) {
        (Some(a), true) => {
            span(&mut cmd, a);
            Some("1:a:0")
        }
        (None, true) => Some("0:a:0"),
        _ => None,
    };
    let (vfade, afade) = fades(p);
    let mut graph = video_filter(fit, w, h, p.dur, &vfade);
    match audio_in {
        Some(a) => graph.push_str(&format!(
            ";[{a}]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,volume={:.2},apad{afade}[a]",
            p.volume
        )),
        None => {
            // Тишина: у всех кусков должна быть звуковая дорожка, иначе склейка собьётся.
            // Вход 1: отдельный звук сюда не добавлялся.
            cmd.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]);
            graph.push_str(";[1:a]anull[a]");
        }
    }
    cmd.arg("-filter_complex").arg(graph)
        .args(["-map", "[v]", "-map", "[a]", "-t"]).arg(format!("{:.3}", p.dur))
        .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p", "-g", "60",
               "-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-ac", "2", "-video_track_timescale", "15360"])
        .arg(out);
    run_ffmpeg(cmd, progress, base).await
}

/// Склеивает готовые куски без перекодирования (они уже одинаковые).
pub async fn join_pieces(parts: &[PathBuf], out: &Path) -> Result<(), String> {
    let dir = out.parent().ok_or("нет папки")?;
    let list = dir.join("list.txt");
    let body: String = parts
        .iter()
        .map(|p| format!("file '{}'\n", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
        .collect();
    tokio::fs::write(&list, body).await.map_err(|e| e.to_string())?;
    let mut cmd = ffmpeg_cmd();
    cmd.current_dir(dir)
        .args(["-f", "concat", "-safe", "0", "-i", "list.txt", "-c", "copy", "-movflags", "+faststart"])
        .arg(out);
    let r = run_ffmpeg(cmd, &AtomicU64::new(0), 0).await;
    let _ = tokio::fs::remove_file(&list).await;
    r
}

/// Дорожки голоса: по одной на каждый выбранный голос (реплики разных голосов могут звучать вместе).
async fn voice_tracks(lines: &[VoiceLine], total: f64, dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut by_voice: Vec<(String, Vec<(u64, String)>)> = Vec::new();
    for l in lines.iter().filter(|l| l.at < total) {
        let at = (l.at * 1000.0) as u64;
        match by_voice.iter_mut().find(|(v, _)| *v == l.voice) {
            Some((_, list)) => list.push((at, l.text.clone())),
            None => by_voice.push((l.voice.clone(), vec![(at, l.text.clone())])),
        }
    }
    let mut out = Vec::new();
    for (voice, list) in by_voice {
        out.push(super::dub::make_lines(&list, &voice, dir, &format!("voice-{voice}.wav")).await?);
    }
    Ok(out)
}

/// Аргументы ffmpeg для сведения: вход 0 — склеенный ролик, потом голоса, потом звуки.
/// Картинка копируется, звук собирается заново и длится ровно как ролик.
pub fn mix_args(video: &Path, voices: &[PathBuf], sounds: &[(PathBuf, Sound)], total: f64, duck: bool, pic: Option<&Picture>) -> Vec<String> {
    let mut a: Vec<String> = vec!["-i".into(), video.to_string_lossy().into()];
    for v in voices {
        a.extend(["-i".into(), v.to_string_lossy().into()]);
    }
    for (path, x) in sounds {
        if x.repeat {
            a.extend(["-stream_loop".into(), "-1".into()]);
        }
        a.extend(["-i".into(), path.to_string_lossy().into()]);
    }
    let st = "aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo";
    let mut g: Vec<String> = vec![format!("[0:a]{st}[base]")];
    // Голоса — одна дорожка [vo].
    let nv = voices.len();
    for i in 0..nv {
        g.push(format!("[{}:a]{st}[v{i}]", i + 1));
    }
    if nv > 0 {
        let ins: String = (0..nv).map(|i| format!("[v{i}]")).collect();
        g.push(format!("{ins}amix=inputs={nv}:duration=longest:normalize=0,volume=1.6,asplit=2[vo][k0]"));
        // Ключ приглушения длится до конца ролика, иначе звук оборвётся на последней реплике.
        g.push("[k0]apad[key]".into());
    }
    // Звуки: вырезать нужную часть, громкость, сдвиг на своё место.
    let mut bed = vec!["[base]".to_string()];
    for (k, (_, x)) in sounds.iter().enumerate() {
        let input = 1 + nv + k;
        let left = (total - x.at).max(0.0);
        let dur = match (x.dur, x.repeat) {
            (Some(d), _) => d.min(left),
            (None, _) => left,
        };
        let ms = (x.at * 1000.0).round() as u64;
        g.push(format!(
            "[{input}:a]atrim=start={:.3}:duration={dur:.3},asetpts=PTS-STARTPTS,{st},volume={:.2},afade=t=out:st={:.3}:d=0.4,adelay={ms}|{ms}[s{k}]",
            x.from,
            x.volume.unwrap_or(1.0),
            (dur - 0.4).max(0.0)
        ));
        bed.push(format!("[s{k}]"));
    }
    let bed_out = if bed.len() > 1 {
        g.push(format!("{}amix=inputs={}:duration=first:normalize=0[bed]", bed.concat(), bed.len()));
        "[bed]"
    } else {
        "[base]"
    };
    if nv > 0 {
        let under = if duck {
            g.push(format!("{bed_out}[key]sidechaincompress=threshold=0.02:ratio=8:attack=20:release=500:makeup=1[under]"));
            "[under]"
        } else {
            g.push("[key]anullsink".into());
            bed_out
        };
        g.push(format!("{under}[vo]amix=inputs=2:duration=first:normalize=0,alimiter=limit=0.95[a]"));
    } else {
        g.push(format!("{bed_out}alimiter=limit=0.95[a]"));
    }
    // Надписи и логотип: картинка перекодируется, иначе копируется как есть.
    let vmap = match pic.filter(|p| !p.is_empty()) {
        Some(p) => {
            let mut chain = "[0:v]".to_string();
            if let Some((path, l)) = &p.logo {
                let input = 1 + nv + sounds.len();
                a.extend(["-loop".into(), "1".into(), "-i".into(), path.to_string_lossy().into()]);
                let lw = ((p.w as f64 * l.size.unwrap_or(0.18)) as u32).max(16) / 2 * 2;
                let m = (p.w.min(p.h) as f64 * 0.04) as u32;
                let (x, y) = match l.pos.as_str() {
                    "tl" => (format!("{m}"), format!("{m}")),
                    "bl" => (format!("{m}"), format!("H-h-{m}")),
                    "br" => (format!("W-w-{m}"), format!("H-h-{m}")),
                    _ => (format!("W-w-{m}"), format!("{m}")),
                };
                g.push(format!("[{input}:v]scale={lw}:-2,format=rgba,colorchannelmixer=aa={:.2}[lg]", l.opacity.unwrap_or(0.9)));
                g.push(format!("[0:v][lg]overlay={x}:{y}:shortest=1[vl]"));
                chain = "[vl]".into();
            }
            let texts: Vec<String> = p.texts.iter().enumerate().map(|(i, c)| caption_filter(i, c, p.w, p.h, p.font)).collect();
            if texts.is_empty() {
                g.push(format!("{chain}null[vout]"));
            } else {
                g.push(format!("{chain}{}[vout]", texts.join(",")));
            }
            vec!["-map", "[vout]", "-map", "[a]", "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p"]
        }
        None => vec!["-map", "0:v:0", "-map", "[a]", "-c:v", "copy"],
    };
    a.extend(["-filter_complex".into(), g.join(";")]);
    for x in vmap.into_iter().chain(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"]) {
        a.push(x.into());
    }
    a.extend(["-t".into(), format!("{total:.3}")]);
    a
}

/// Что положить поверх картинки.
pub struct Picture {
    pub texts: Vec<Caption>,
    pub logo: Option<(PathBuf, Logo)>,
    pub w: u32,
    pub h: u32,
    /// В папке задания лежит font.ttf (иначе шрифт ищет сам ffmpeg).
    pub font: bool,
}

impl Picture {
    fn is_empty(&self) -> bool {
        self.texts.is_empty() && self.logo.is_none()
    }
}

/// drawtext для надписи `i`: текст лежит в файле t{i}.txt в папке, где запускается ffmpeg
/// (так не нужно экранировать кавычки, двоеточия и пути Windows).
pub fn caption_filter(i: usize, c: &Caption, w: u32, h: u32, font: bool) -> String {
    let base = w.min(h) as f64;
    let size = (base * match c.size.as_str() { "s" => 0.045, "l" => 0.085, _ => 0.06 }) as u32;
    let y = match c.pos.as_str() {
        "top" => format!("{}", (h as f64 * 0.07) as u32),
        "center" => "(h-text_h)/2".to_string(),
        _ => format!("h-text_h-{}", (h as f64 * 0.09) as u32),
    };
    let look = if c.style == "outline" {
        format!("borderw={}:bordercolor=black@0.9", (size / 14).max(2))
    } else {
        format!("box=1:boxcolor=black@0.55:boxborderw={}", (size / 3).max(6))
    };
    let (a, b) = (c.at, c.at + c.dur);
    let fade = 0.25f64.min(c.dur / 3.0);
    let face = if font { "fontfile=font.ttf" } else { "font=Sans" };
    format!(
        "drawtext={face}:textfile=t{i}.txt:fontsize={size}:fontcolor=white:line_spacing={}:x=(w-text_w)/2:y={y}:{look}:\
         enable='between(t,{a:.3},{b:.3})':alpha='if(lt(t,{fa:.3}),(t-{a:.3})/{fade:.3},if(gt(t,{fb:.3}),({b:.3}-t)/{fade:.3},1))'",
        size / 4,
        fa = a + fade,
        fb = b - fade,
    )
}

/// Шрифт для надписей с казахскими и русскими буквами: MONTAGE_FONT или известные места.
fn font_file() -> Option<PathBuf> {
    let mut list: Vec<PathBuf> = std::env::var("MONTAGE_FONT").ok().map(PathBuf::from).into_iter().collect();
    for f in ["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
              "C:\\Windows\\Fonts\\arialbd.ttf", "/System/Library/Fonts/Supplemental/Arial Bold.ttf"] {
        list.push(PathBuf::from(f));
    }
    list.into_iter().find(|p| p.exists())
}

/// Кладёт тексты надписей и шрифт в папку задания.
async fn prepare_picture(project: &Project, dir: &Path) -> Result<Option<Picture>, String> {
    let logo = match &project.logo {
        Some(l) => Some((upload_path(&l.file).ok_or("логотип больше не хранится на сервере: загрузите его снова")?, l.clone())),
        None => None,
    };
    if project.texts.is_empty() && logo.is_none() {
        return Ok(None);
    }
    for (i, c) in project.texts.iter().enumerate() {
        tokio::fs::write(dir.join(format!("t{i}.txt")), &c.text).await.map_err(|e| e.to_string())?;
    }
    let font = match font_file() {
        Some(f) => tokio::fs::copy(&f, dir.join("font.ttf")).await.is_ok(),
        None => false,
    };
    let (w, h) = project.size();
    Ok(Some(Picture { texts: project.texts.clone(), logo, w, h, font }))
}

// ---------- свои звуки ----------

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

struct Upload {
    dir: Dir,
    created: Instant,
}

fn uploads() -> &'static Mutex<HashMap<String, Upload>> {
    static U: OnceLock<Mutex<HashMap<String, Upload>>> = OnceLock::new();
    U.get_or_init(|| Mutex::new(HashMap::new()))
}

fn upload_path(id: &str) -> Option<PathBuf> {
    let map = uploads().lock().unwrap();
    map.get(id).map(|u| u.dir.0.join("sound")).filter(|p| p.exists())
}

// POST /montage/upload — тело запроса: сам файл (звук или видео со звуком).
pub async fn upload_handler(headers: HeaderMap, Query(q): Query<HashMap<String, String>>, body: axum::body::Body) -> Response {
    let image = q.get("kind").map_or(false, |k| k == "image");
    if !premium(&headers) {
        return bad(StatusCode::FORBIDDEN, "Монтаж доступен в Премиуме.");
    }
    let id = nanoid::nanoid!(12);
    let dir = std::env::temp_dir().join(format!("aiyru-u{id}"));
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return bad(StatusCode::INTERNAL_SERVER_ERROR, "Не удалось сохранить файл.");
    }
    let guard = Dir(dir.clone());
    let path = dir.join("sound");
    let Ok(mut file) = tokio::fs::File::create(&path).await else {
        return bad(StatusCode::INTERNAL_SERVER_ERROR, "Не удалось сохранить файл.");
    };
    let mut stream = body.into_data_stream();
    let mut got = 0usize;
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else { return bad(StatusCode::BAD_REQUEST, "Файл не загрузился до конца.") };
        got += chunk.len();
        if got > MAX_UPLOAD {
            return bad(StatusCode::PAYLOAD_TOO_LARGE, "Файл больше 60 МБ.");
        }
        if tokio::io::AsyncWriteExt::write_all(&mut file, &chunk).await.is_err() {
            return bad(StatusCode::INTERNAL_SERVER_ERROR, "Не удалось сохранить файл.");
        }
    }
    drop(file);
    let (duration, audio) = if image {
        if !is_picture_file(&path).await {
            return bad(StatusCode::BAD_REQUEST, "Это не картинка (нужен PNG или JPG).");
        }
        (None, false)
    } else {
        match probe(&path.to_string_lossy()).await {
            Ok(x) => x,
            Err(_) => return bad(StatusCode::BAD_REQUEST, "Это не звук и не видео."),
        }
    };
    if !image && !audio {
        return bad(StatusCode::BAD_REQUEST, "В файле нет звука.");
    }
    purge_expired();
    uploads().lock().unwrap().insert(id.clone(), Upload { dir: guard, created: Instant::now() });
    Json(json!({ "id": id, "duration": duration })).into_response()
}

/// Картинка ли это (PNG, JPG, WebP): ffmpeg видит в ней один кадр.
async fn is_picture_file(path: &Path) -> bool {
    let out = tokio::process::Command::new(ffmpeg_path())
        .arg("-hide_banner").arg("-i").arg(path)
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).kill_on_drop(true)
        .output().await;
    out.map(|o| {
        let e = String::from_utf8_lossy(&o.stderr);
        e.contains("Video: png") || e.contains("Video: mjpeg") || e.contains("Video: webp")
    })
    .unwrap_or(false)
}

#[derive(Deserialize)]
pub struct SayRequest {
    text: String,
    voice: String,
}

// POST /montage/say — одна реплика, чтобы послушать голос до сборки.
pub async fn say_handler(headers: HeaderMap, Json(req): Json<SayRequest>) -> Response {
    if !premium(&headers) {
        return bad(StatusCode::FORBIDDEN, "Монтаж доступен в Премиуме.");
    }
    let text: String = req.text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text.chars().count() > MAX_LINE || !super::dub::known(&req.voice) {
        return bad(StatusCode::BAD_REQUEST, "Нужен текст до 600 знаков и голос.");
    }
    let dir = std::env::temp_dir().join(format!("aiyru-s{}", nanoid::nanoid!(10)));
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let _guard = Dir(dir.clone());
    match super::dub::make_lines(&[(0, text)], &req.voice, &dir, "say.wav").await {
        Ok(p) => match tokio::fs::read(&p).await {
            Ok(bytes) => ([(header::CONTENT_TYPE, "audio/wav")], bytes).into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        Err(e) => bad(StatusCode::SERVICE_UNAVAILABLE, &format!("Не удалось озвучить: {e}.")),
    }
}

// ---------- задания ----------

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Queued,
    Preparing,
    Rendering,
    Joining,
    Voicing,
    Mixing,
    Ready,
    Failed,
}

struct Job {
    stage: Stage,
    /// Номер фрагмента, над которым идёт работа (с 1).
    step: usize,
    steps: usize,
    done_ms: Arc<AtomicU64>,
    total_ms: u64,
    error: Option<String>,
    out: PathBuf,
    filename: String,
    dir: Option<Dir>,
    created: Instant,
    finished: Option<Instant>,
}

fn jobs() -> &'static Mutex<HashMap<String, Job>> {
    static JOBS: OnceLock<Mutex<HashMap<String, Job>>> = OnceLock::new();
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn slots() -> &'static tokio::sync::Semaphore {
    static S: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    S.get_or_init(|| tokio::sync::Semaphore::new(PARALLEL))
}

/// Убирает старые задания вместе с файлами (вызывается из общей уборки).
pub fn purge_expired() {
    let removed: Vec<Job> = {
        let mut map = jobs().lock().unwrap();
        let ids: Vec<String> = map
            .iter()
            .filter(|(_, j)| j.created.elapsed() > MAX_JOB_AGE || j.finished.map_or(false, |t| t.elapsed() > DONE_TTL))
            .map(|(id, _)| id.clone())
            .collect();
        ids.iter().filter_map(|id| map.remove(id)).collect()
    };
    drop(removed);
    let old: Vec<Upload> = {
        let mut map = uploads().lock().unwrap();
        let ids: Vec<String> = map.iter().filter(|(_, u)| u.created.elapsed() > UPLOAD_TTL).map(|(id, _)| id.clone()).collect();
        ids.iter().filter_map(|id| map.remove(id)).collect()
    };
    drop(old);
}

fn update(id: &str, f: impl FnOnce(&mut Job)) {
    if let Some(j) = jobs().lock().unwrap().get_mut(id) {
        f(j);
    }
}

fn fail(id: &str, msg: String) {
    tracing::warn!("montage[{id}]: {msg}");
    update(id, |j| {
        j.stage = Stage::Failed;
        j.error = Some(msg);
        j.finished = Some(Instant::now());
        j.dir = None;
    });
}

/// Понятная причина, если сервис не отдал видео.
fn link_error(code: &str) -> &'static str {
    match code {
        "error.api.content.blocked" => "видео убрано по жалобе правообладателя",
        "error.montage.no_video" => "по ссылке нет видео (фото или только звук)",
        "error.api.service.unsupported" | "error.api.link.unsupported" | "error.api.link.invalid" => "ссылка не поддерживается",
        c if c.contains("youtube.login") || c.contains("age") => "видео доступно только после входа в аккаунт",
        "error.files.gone" => "файл больше не хранится на сервере, загрузите его снова",
        _ => "сервис не отдал видео",
    }
}

async fn run_job(state: Arc<AppState>, id: String, project: Project, dir: PathBuf) {
    let _permit = slots().acquire().await;
    update(&id, |j| j.stage = Stage::Preparing);
    let quality = if project.quality == "1080" { "1080" } else { "720" };
    let progress = jobs().lock().unwrap().get(&id).map(|j| j.done_ms.clone());
    let Some(progress) = progress else { return };

    // 1. Свежие ссылки и длина каждого фрагмента.
    let mut pieces = Vec::new();
    for (i, c) in project.clips.iter().enumerate() {
        update(&id, |j| j.step = i + 1);
        let n = i + 1;
        let media = match resolve(&state, &c.link, quality).await {
            Ok(m) => m,
            Err(code) => return fail(&id, format!("Фрагмент {n}: {}.", link_error(&code))),
        };
        let (duration, has_audio) = match probe(&media.video).await {
            Ok((d, a)) => (d, a || media.audio.is_some()),
            Err(e) => return fail(&id, format!("Фрагмент {n}: {e}.")),
        };
        let end = match (c.end, duration) {
            (Some(e), Some(d)) => e.min(d),
            (Some(e), None) => e,
            (None, Some(d)) => d,
            (None, None) => return fail(&id, format!("Фрагмент {n}: не удалось узнать длину видео, укажите конец.")),
        };
        let dur = end - c.start;
        if dur < MIN_CLIP {
            return fail(&id, format!("Фрагмент {n}: начало позже конца видео."));
        }
        let fade = project.transition == "fade";
        let last = i + 1 == project.clips.len();
        pieces.push(Piece { media, start: c.start, dur, has_audio, volume: c.volume.unwrap_or(1.0), fade_in: fade && i > 0, fade_out: fade && !last });
    }
    let total: f64 = pieces.iter().map(|p| p.dur).sum();
    if total > MAX_TOTAL {
        return fail(&id, "Ролик длиннее 30 минут: сократите фрагменты.".into());
    }
    update(&id, |j| {
        j.total_ms = (total * 1000.0) as u64;
        j.stage = Stage::Rendering;
    });

    // 2. Каждый кусок — к одному размеру и формату.
    let size = project.size();
    let mut parts = Vec::new();
    let mut base = 0u64;
    for (i, p) in pieces.iter().enumerate() {
        update(&id, |j| j.step = i + 1);
        let out = dir.join(format!("c{i:02}.mp4"));
        if let Err(e) = render_piece(p, &project.fit, size, &out, &progress, base).await {
            tracing::warn!("montage[{id}]: фрагмент {}: {e}", i + 1);
            let why = if e.contains("403") { "сервис перестал отдавать файл (403), попробуйте ещё раз" } else { "ffmpeg не смог его обработать" };
            return fail(&id, format!("Фрагмент {}: {why}.", i + 1));
        }
        base += (p.dur * 1000.0) as u64;
        progress.store(base, Ordering::Relaxed);
        parts.push(out);
    }

    // 3. Склейка.
    update(&id, |j| j.stage = Stage::Joining);
    let out = jobs().lock().unwrap().get(&id).map(|j| j.out.clone());
    let Some(out) = out else { return };
    let layered = !project.voices.is_empty() || !project.sounds.is_empty() || !project.texts.is_empty() || project.logo.is_some();
    let joined = if layered { dir.join("joined.mp4") } else { out.clone() };
    if let Err(e) = join_pieces(&parts, &joined).await {
        tracing::warn!("montage[{id}]: склейка: {e}");
        return fail(&id, "Не удалось склеить фрагменты.".into());
    }
    for p in &parts {
        let _ = tokio::fs::remove_file(p).await;
    }

    // 4. Озвучка и свои звуки поверх.
    if layered {
        if !project.voices.is_empty() {
            update(&id, |j| j.stage = Stage::Voicing);
        }
        let voices = match voice_tracks(&project.voices, total, &dir).await {
            Ok(v) => v,
            Err(e) => return fail(&id, format!("Не удалось озвучить текст: {e}.")),
        };
        let mut sounds = Vec::new();
        for (i, x) in project.sounds.iter().enumerate() {
            let Some(path) = upload_path(&x.file) else {
                return fail(&id, format!("Звук {} больше не хранится на сервере: загрузите его снова.", i + 1));
            };
            if x.at < total {
                sounds.push((path, x.clone()));
            }
        }
        let pic = match prepare_picture(&project, &dir).await {
            Ok(p) => p,
            Err(e) => return fail(&id, format!("Не удалось подготовить надписи: {e}.")),
        };
        update(&id, |j| j.stage = Stage::Mixing);
        progress.store(0, Ordering::Relaxed);
        let mut cmd = ffmpeg_cmd();
        cmd.current_dir(&dir).args(mix_args(&joined, &voices, &sounds, total, project.duck.unwrap_or(true), pic.as_ref())).arg(&out);
        if let Err(e) = run_ffmpeg(cmd, &progress, 0).await {
            tracing::warn!("montage[{id}]: сведение звука: {e}");
            return fail(&id, "Не удалось наложить голос и звуки.".into());
        }
        let _ = tokio::fs::remove_file(&joined).await;
    }
    tracing::info!("montage[{id}]: готово, {:.1} с", total);
    update(&id, |j| {
        j.stage = Stage::Ready;
        j.finished = Some(Instant::now());
    });
}

fn bad(code: StatusCode, msg: &str) -> Response {
    (code, Json(json!({ "error": msg }))).into_response()
}

fn premium(headers: &HeaderMap) -> bool {
    crate::plan::from_headers(headers).premium
}

// POST /montage/start
pub async fn start_handler(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(project): Json<Project>) -> Response {
    if !premium(&headers) {
        return bad(StatusCode::FORBIDDEN, "Монтаж доступен в Премиуме.");
    }
    if !state.ffmpeg {
        return bad(StatusCode::SERVICE_UNAVAILABLE, "На сервере не установлен ffmpeg.");
    }
    let project = match project.validated() {
        Ok(p) => p,
        Err(msg) => return bad(StatusCode::BAD_REQUEST, msg),
    };
    let id = nanoid::nanoid!(12);
    let dir = std::env::temp_dir().join(format!("aiyru-m{id}"));
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return bad(StatusCode::INTERNAL_SERVER_ERROR, "Не удалось создать временную папку.");
    }
    purge_expired();
    let filename = project
        .filename
        .clone()
        .filter(|f| !f.trim().is_empty())
        .map(|f| if f.to_ascii_lowercase().ends_with(".mp4") { f } else { format!("{f}.mp4") })
        .unwrap_or_else(|| "aiyru-montage.mp4".into());
    jobs().lock().unwrap().insert(
        id.clone(),
        Job {
            stage: Stage::Queued,
            step: 0,
            steps: project.clips.len(),
            done_ms: Arc::new(AtomicU64::new(0)),
            total_ms: 0,
            error: None,
            out: dir.join("montage.mp4"),
            filename,
            dir: Some(Dir(dir.clone())),
            created: Instant::now(),
            finished: None,
        },
    );
    tracing::info!("montage[{id}]: {} фрагм., {:?} {}", project.clips.len(), project.size(), project.fit);
    tokio::spawn(run_job(state, id.clone(), project, dir));
    Json(json!({ "id": id })).into_response()
}

#[derive(Deserialize)]
pub struct IdQuery {
    id: String,
}

// GET /montage/status?id=…
pub async fn status_handler(Query(q): Query<IdQuery>) -> Response {
    let map = jobs().lock().unwrap();
    let Some(j) = map.get(&q.id) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "stage": "failed", "error": "Задание не найдено. Начните заново." }))).into_response();
    };
    let stage = match j.stage {
        Stage::Queued => "queued",
        Stage::Preparing => "preparing",
        Stage::Rendering => "rendering",
        Stage::Joining => "joining",
        Stage::Voicing => "voicing",
        Stage::Mixing => "mixing",
        Stage::Ready => "ready",
        Stage::Failed => "failed",
    };
    let size = (j.stage == Stage::Ready).then(|| std::fs::metadata(&j.out).map(|m| m.len()).ok()).flatten();
    Json(json!({
        "stage": stage,
        "step": j.step,
        "steps": j.steps,
        "done": j.done_ms.load(Ordering::Relaxed) as f64 / 1000.0,
        "total": j.total_ms as f64 / 1000.0,
        "size": size,
        "error": j.error,
    }))
    .into_response()
}

// GET /montage/file?id=…
pub async fn file_handler(Query(q): Query<IdQuery>) -> Response {
    let job = {
        let mut map = jobs().lock().unwrap();
        match map.get(&q.id) {
            Some(j) if j.stage == Stage::Ready => map.remove(&q.id),
            _ => None,
        }
    };
    let Some(mut job) = job else {
        return (StatusCode::NOT_FOUND, "Файл не готов или уже скачан.").into_response();
    };
    let Ok(file) = tokio::fs::File::open(&job.out).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Файл не найден.").into_response();
    };
    let len = file.metadata().await.map(|m| m.len()).ok();
    let dir = job.dir.take();
    // Папка удаляется, когда файл отдан целиком (или скачивание прервано).
    let stream = tokio_util::io::ReaderStream::new(file);
    let body = futures_util::stream::unfold((stream, dir), |(mut s, d)| async move {
        match s.next().await {
            Some(item) => Some((item, (s, d))),
            None => None,
        }
    });
    let mut b = Response::builder().status(StatusCode::OK).header(header::CONTENT_TYPE, "video/mp4");
    if let Some(len) = len {
        b = b.header(header::CONTENT_LENGTH, len);
    }
    if let Some(cd) = attachment(&job.filename) {
        b = b.header(header::CONTENT_DISPOSITION, cd);
    }
    b.body(axum::body::Body::from_stream(body)).unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

// ---------- просмотр ----------

#[derive(Deserialize)]
pub struct ProbeRequest {
    link: String,
}

// POST /montage/probe {link}
pub async fn probe_handler(State(state): State<Arc<AppState>>, headers: HeaderMap, Json(req): Json<ProbeRequest>) -> Response {
    if !premium(&headers) {
        return bad(StatusCode::FORBIDDEN, "Монтаж доступен в Премиуме.");
    }
    let link = req.link.trim();
    let own = super::files::is_file_link(link);
    if !own && !(link.starts_with("https://") || link.starts_with("http://")) {
        return bad(StatusCode::BAD_REQUEST, "Неверная ссылка.");
    }
    let media = match resolve(&state, link, "720").await {
        Ok(m) => m,
        Err(code) => return Json(json!({ "status": "error", "code": code, "error": link_error(&code) })).into_response(),
    };
    let (duration, _) = probe(&media.video).await.unwrap_or((None, true));
    Json(json!({
        "status": "ok",
        "title": media.title,
        "duration": duration,
        "preview": media.preview,
        "previewSilent": media.preview_silent,
        // Для кадров-подсказок, когда видео нельзя открыть в браузере.
        "frames": if own { link.to_string() } else { media.video.clone() },
    }))
    .into_response()
}

/// "bytes=100-" → (100, None)
fn parse_range(v: &str) -> Option<(u64, Option<u64>)> {
    let r = v.strip_prefix("bytes=")?;
    if r.contains(',') {
        return None;
    }
    let (a, b) = r.split_once('-')?;
    let a: u64 = a.trim().parse().ok()?;
    let b = b.trim();
    let b = if b.is_empty() { None } else { Some(b.parse().ok()?) };
    match b {
        Some(b) if b < a => None,
        _ => Some((a, b)),
    }
}

// GET /montage/media?url=… — как /tunnel, но с перемоткой: плееру отдаются части файла.
pub async fn media_handler(headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(url) = q.get("url") else { return StatusCode::BAD_REQUEST.into_response() };
    if super::files::is_file_link(url) {
        return super::files::serve(url, &headers).await;
    }
    let (start, end) = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_range)
        .unwrap_or((0, None));
    let end = end.unwrap_or(u64::MAX).min(start + MEDIA_CHUNK - 1);
    let resp = match super::source::open_range(url, start, end).await {
        Ok(r) => r,
        Err(code) => return code.into_response(),
    };
    let mut b = Response::builder().status(resp.status().as_u16()).header(header::ACCEPT_RANGES, "bytes");
    // Некоторые хранилища отдают видео как «двоичный файл»: плееру нужно знать, что это видео.
    let generic = resp.headers().get(reqwest::header::CONTENT_TYPE).map_or(true, |v| v.as_bytes().starts_with(b"application/octet-stream"));
    if generic {
        b = b.header(header::CONTENT_TYPE, "video/mp4");
    }
    for name in [reqwest::header::CONTENT_TYPE, reqwest::header::CONTENT_LENGTH, reqwest::header::CONTENT_RANGE] {
        if generic && name == reqwest::header::CONTENT_TYPE {
            continue;
        }
        if let Some(v) = resp.headers().get(&name) {
            b = b.header(name.as_str(), v.as_bytes());
        }
    }
    let body = resp.bytes_stream().map(|r| r.map_err(std::io::Error::other));
    b.body(axum::body::Body::from_stream(body)).unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

// GET /montage/frame?url=…&t=12.5 — один кадр JPEG (для HLS, где плеера нет).
pub async fn frame_handler(headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    if !premium(&headers) && q.get("code").map_or(true, |c| !crate::plan::from_code(c).premium) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(url) = q.get("url") else { return StatusCode::BAD_REQUEST.into_response() };
    let t: f64 = q.get("t").and_then(|v| v.parse().ok()).filter(|t: &f64| t.is_finite() && *t >= 0.0).unwrap_or(0.0);
    // Свой файл читается с диска сервера, ссылки — только с публичных адресов.
    let own = super::files::path_of(url).map(|p| p.to_string_lossy().into_owned());
    if own.is_none() && safe_url::check(url).await.is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let url = own.as_ref().unwrap_or(url);
    let mut cmd = tokio::process::Command::new(ffmpeg_path());
    cmd.args(["-hide_banner", "-loglevel", "error"]).args(input_args(url))
        .arg("-ss").arg(format!("{t:.2}")).arg("-i").arg(url)
        .args(["-frames:v", "1", "-vf", "scale=320:-2", "-q:v", "6", "-f", "image2pipe", "-c:v", "mjpeg", "pipe:1"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    match tokio::time::timeout(PROBE_TIMEOUT, cmd.output()).await {
        Ok(Ok(o)) if o.status.success() && !o.stdout.is_empty() => (
            [(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=3600")],
            o.stdout,
        )
            .into_response(),
        _ => StatusCode::BAD_GATEWAY.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(start: f64, end: Option<f64>) -> Clip {
        Clip { link: "https://youtu.be/x".into(), start, end, volume: None }
    }
    fn project(clips: Vec<Clip>) -> Project {
        Project { clips, voices: vec![], sounds: vec![], duck: None, texts: vec![], logo: None, transition: String::new(), format: String::new(), fit: String::new(), quality: String::new(), filename: None }
    }

    #[test]
    fn validates_projects() {
        assert!(project(vec![]).validated().is_err());
        assert!(project(vec![clip(0.0, Some(5.0)), clip(3.0, None)]).validated().is_ok());
        assert!(project(vec![clip(5.0, Some(4.0))]).validated().is_err());
        assert!(project(vec![clip(f64::NAN, None)]).validated().is_err());
        assert!(project(vec![clip(0.0, Some(1000.0)), clip(0.0, Some(1000.0))]).validated().is_err());
        assert!(project(vec![clip(0.0, None); MAX_CLIPS + 1]).validated().is_err());
        let mut bad = clip(0.0, None);
        bad.link = "file:///etc/passwd".into();
        assert!(project(vec![bad]).validated().is_err());
        let mut p = project(vec![clip(0.0, None)]);
        p.format = "4:3".into();
        assert!(p.validated().is_err());
    }

    #[test]
    fn frame_sizes() {
        let mut p = project(vec![clip(0.0, None)]);
        assert_eq!(p.size(), (1280, 720));
        p.format = "9:16".into();
        assert_eq!(p.size(), (720, 1280));
        p.quality = "1080".into();
        assert_eq!(p.size(), (1080, 1920));
        p.format = "1:1".into();
        assert_eq!(p.size(), (1080, 1080));
    }

    #[test]
    fn reads_service_answers() {
        // YouTube: картинка и звук отдельно, есть обычный файл для просмотра.
        let yt = json!({ "status": "local-processing", "type": "merge", "tunnel": ["https://v", "https://a"],
                         "output": { "filename": "youtube_x.mp4", "metadata": { "title": "Кино" } }, "progressive": { "url": "https://p" } });
        let m = media_from(&yt).unwrap();
        assert_eq!((m.video.as_str(), m.audio.as_deref(), m.preview.as_deref(), m.title.as_deref()), ("https://v", Some("https://a"), Some("https://p"), Some("Кино")));
        // HLS: просмотра нет.
        let hls = json!({ "status": "local-processing", "type": "remux", "tunnel": ["https://m3u8"], "hls": true, "output": { "filename": "x.mp4" } });
        let m = media_from(&hls).unwrap();
        assert!(m.hls && m.preview.is_none() && m.audio.is_none());
        // Обычный файл со звуком.
        let one = json!({ "status": "tunnel", "url": "https://f.mp4", "filename": "tiktok.mp4" });
        let m = media_from(&one).unwrap();
        assert_eq!((m.preview.as_deref(), m.preview_silent), (Some("https://f.mp4"), false));
        // Пост с фото и видео: берём видео.
        let pick = json!({ "status": "picker", "picker": [{ "type": "photo", "url": "https://p.jpg" }, { "type": "video", "url": "https://v.mp4" }] });
        assert_eq!(media_from(&pick).unwrap().video, "https://v.mp4");
        // Фото и музыка не годятся.
        assert!(media_from(&json!({ "status": "tunnel", "url": "https://x", "filename": "a.jpg" })).is_err());
        assert!(media_from(&json!({ "status": "tunnel", "url": "https://x", "filename": "a.mp3" })).is_err());
        assert_eq!(media_from(&json!({ "status": "error", "error": { "code": "error.api.fetch.fail" } })).unwrap_err(), "error.api.fetch.fail");
    }

    #[test]
    fn parses_ranges_and_durations() {
        assert_eq!(parse_range("bytes=0-"), Some((0, None)));
        assert_eq!(parse_range("bytes=100-199"), Some((100, Some(199))));
        assert_eq!(parse_range("bytes=5-1"), None);
        assert_eq!(parse_range("bytes=0-1,5-6"), None);
        assert_eq!(parse_duration("  Duration: 00:01:02.50, start: 0"), Some(62.5));
        assert_eq!(parse_duration("Duration: N/A, bitrate"), None);
    }

    /// Настоящий ffmpeg: два разных видео (широкое со звуком и узкое без звука) → один ролик 9:16.
    #[tokio::test]
    async fn renders_montage_with_ffmpeg() {
        if !crate::routes::merge::ffmpeg_available().await {
            return;
        }
        let dir = std::env::temp_dir().join(format!("aiyru-test-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let wide = dir.join("wide.mp4");
        let tall = dir.join("tall.mp4");
        let mk = |args: &[&str], out: &Path| {
            std::process::Command::new(ffmpeg_path()).args(["-loglevel", "error", "-y"]).args(args).arg(out).status().unwrap().success()
        };
        assert!(mk(&["-f", "lavfi", "-i", "testsrc=duration=6:size=320x180:rate=25", "-f", "lavfi", "-i", "sine=duration=6",
                    "-c:v", "libx264", "-c:a", "aac", "-shortest"], &wide));
        assert!(mk(&["-f", "lavfi", "-i", "testsrc2=duration=4:size=180x320:rate=24", "-c:v", "libx264"], &tall));
        let (d, a) = probe(wide.to_str().unwrap()).await.unwrap();
        assert!(a && (d.unwrap() - 6.0).abs() < 0.2);
        let (_, a) = probe(tall.to_str().unwrap()).await.unwrap();
        assert!(!a);
        let media = |p: &Path| Media { video: p.to_string_lossy().into(), audio: None, hls: false, preview: None, preview_silent: false, title: None };
        let pieces = [
            Piece { media: media(&wide), start: 1.0, dur: 2.0, has_audio: true, volume: 1.0, fade_in: false, fade_out: false },
            Piece { media: media(&tall), start: 0.5, dur: 1.5, has_audio: false, volume: 1.0, fade_in: true, fade_out: true },
            // Конец дальше длины видео: последний кадр держится до нужной длины.
            Piece { media: media(&wide), start: 5.0, dur: 1.5, has_audio: true, volume: 0.5, fade_in: true, fade_out: false },
        ];
        let progress = AtomicU64::new(0);
        let mut parts = Vec::new();
        for (fit, (i, p)) in ["blur", "crop", "pad"].iter().zip(pieces.iter().enumerate()) {
            let out = dir.join(format!("c{i}.mp4"));
            render_piece(p, fit, (360, 640), &out, &progress, 0).await.unwrap();
            parts.push(out);
        }
        let out = dir.join("montage.mp4");
        join_pieces(&parts, &out).await.unwrap();
        let info = std::process::Command::new(ffmpeg_path()).arg("-hide_banner").arg("-i").arg(&out).output().unwrap();
        let err = String::from_utf8_lossy(&info.stderr);
        let d = parse_duration(&err).unwrap();
        assert!((d - 5.0).abs() < 0.25, "длина {d}");
        assert!(err.contains("360x640") && err.contains("Audio:"), "{err}");
        if std::env::var("AIYRU_KEEP_TEST").is_ok() {
            eprintln!("KEEP {}", out.display());
            return;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Кусок прямо из сети (ffmpeg качает только нужную часть): AIYRU_NET_URL=https://…mp4
    #[tokio::test]
    async fn cuts_piece_from_network() {
        let Ok(url) = std::env::var("AIYRU_NET_URL") else { return };
        let dir = std::env::temp_dir().join(format!("aiyru-test-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let (d, a) = probe(&url).await.unwrap();
        assert!(d.unwrap() > 5.0);
        let media = Media { video: url, audio: None, hls: false, preview: None, preview_silent: false, title: None };
        let out = dir.join("c.mp4");
        render_piece(&Piece { media, start: 10.0, dur: 3.0, has_audio: a, volume: 1.0, fade_in: false, fade_out: false }, "blur", (720, 1280), &out, &AtomicU64::new(0), 0).await.unwrap();
        assert!(std::fs::metadata(&out).unwrap().len() > 10_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mix_graph() {
        let x = Sound { file: "a".into(), at: 2.0, from: 1.0, dur: None, volume: Some(0.3), repeat: true };
        let a = mix_args(Path::new("j.mp4"), &[PathBuf::from("v.wav")], &[(PathBuf::from("m.mp3"), x)], 10.0, true, None);
        let g = &a[a.iter().position(|s| s == "-filter_complex").unwrap() + 1];
        assert!(g.contains("[2:a]atrim=start=1.000:duration=8.000"), "{g}");
        assert!(g.contains("adelay=2000|2000"));
        assert!(g.contains("sidechaincompress"));
        assert!(a.windows(2).any(|w| w[0] == "-stream_loop"));
        let plain = mix_args(Path::new("j.mp4"), &[PathBuf::from("v.wav")], &[], 10.0, false, None);
        let g = &plain[plain.iter().position(|s| s == "-filter_complex").unwrap() + 1];
        assert!(!g.contains("sidechain") && g.contains("[base][vo]amix"), "{g}");
    }

    /// Голос (если Piper установлен) и музыка поверх ролика.
    #[tokio::test]
    async fn mixes_voice_and_music() {
        if !crate::routes::merge::ffmpeg_available().await {
            return;
        }
        let dir = std::env::temp_dir().join(format!("aiyru-test-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("joined.mp4");
        let music = dir.join("music.m4a");
        let mk = |args: &[&str], out: &Path| {
            std::process::Command::new(ffmpeg_path()).args(["-loglevel", "error", "-y"]).args(args).arg(out).status().unwrap().success()
        };
        assert!(mk(&["-f", "lavfi", "-i", "testsrc=duration=8:size=320x180:rate=30", "-f", "lavfi", "-i", "sine=duration=8:frequency=300",
                    "-c:v", "libx264", "-c:a", "aac", "-shortest"], &video));
        assert!(mk(&["-f", "lavfi", "-i", "sine=duration=3:frequency=800", "-c:a", "aac"], &music));
        let lines = [
            VoiceLine { at: 0.5, text: "Сәлеметсіз бе! Бұл монтаж.".into(), voice: "kk_f".into() },
            VoiceLine { at: 4.0, text: "А это русский голос.".into(), voice: "ru_m".into() },
            VoiceLine { at: 30.0, text: "после конца".into(), voice: "ru_m".into() },
        ];
        let piper = super::super::dub::available().len() == 4;
        let voices = if piper { voice_tracks(&lines, 8.0, &dir).await.unwrap() } else { Vec::new() };
        assert_eq!(voices.len(), if piper { 2 } else { 0 });
        let x = Sound { file: "a".into(), at: 1.0, from: 0.0, dur: None, volume: Some(0.5), repeat: true };
        let out = dir.join("out.mp4");
        let mut cmd = ffmpeg_cmd();
        // Надпись и логотип тоже: шрифт кладётся в папку, как в настоящем задании.
        let logo = dir.join("logo.png");
        assert!(mk(&["-f", "lavfi", "-i", "color=c=red:s=64x32", "-frames:v", "1"], &logo));
        std::fs::write(dir.join("t0.txt"), "Сәлем, әлем!\nАлматы: 2026").unwrap();
        let font = font_file().map(|f| std::fs::copy(f, dir.join("font.ttf")).is_ok()).unwrap_or(false);
        let cap = Caption { at: 1.0, dur: 3.0, text: String::new(), pos: String::new(), size: "l".into(), style: String::new() };
        let lg = Logo { file: "x".into(), pos: "br".into(), size: Some(0.2), opacity: Some(0.8) };
        let pic = Picture { texts: vec![cap], logo: Some((logo, lg)), w: 320, h: 180, font };
        cmd.current_dir(&dir).args(mix_args(&video, &voices, &[(music, x)], 8.0, true, Some(&pic))).arg(&out);
        run_ffmpeg(cmd, &AtomicU64::new(0), 0).await.unwrap();
        let info = std::process::Command::new(ffmpeg_path()).arg("-hide_banner").arg("-i").arg(&out).output().unwrap();
        let d = parse_duration(&String::from_utf8_lossy(&info.stderr)).unwrap();
        assert!((d - 8.0).abs() < 0.2, "{d}");
        // Звук идёт до самого конца, а не обрывается вместе с последней репликой.
        let tail = std::process::Command::new(ffmpeg_path()).args(["-hide_banner", "-ss", "7.2", "-i"]).arg(&out)
            .args(["-vn", "-af", "volumedetect", "-f", "null", "-"]).output().unwrap();
        assert!(String::from_utf8_lossy(&tail.stderr).contains("mean_volume"));
        if std::env::var("AIYRU_KEEP_TEST").is_ok() {
            eprintln!("KEEP {}", out.display());
            return;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
