//! Своё видео или звук с телефона или компьютера: вход для всех функций наравне со ссылкой.
//!
//! POST /files/upload?name=… — тело запроса: сам файл → { id, link, name, duration, video, audio, size }
//! GET  /files/media?id=…    — файл для плеера, с перемоткой (Range)
//!
//! Загруженный файл дальше называется ссылкой `file:<id>`: её понимают склейка
//! (/merge/start), обрезка, эффекты, текст из видео и монтаж. Файл хранится во
//! временной папке и удаляется сам через UPLOAD_TTL. Записи камер и другие видео,
//! которые браузер не проигрывает из-за упаковки, при загрузке становятся обычным MP4.

use axum::{
    extract::Query,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use futures_util::StreamExt;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use super::merge::ffmpeg_path;

/// Начало ссылки на загруженный файл.
pub const PREFIX: &str = "file:";
/// Сколько хранится загруженный файл.
const UPLOAD_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// Часть файла для плеера за один запрос.
const MEDIA_CHUNK: u64 = 4 * 1024 * 1024;
/// Сколько ждать сведений о файле от ffmpeg.
const PROBE_TIMEOUT: Duration = Duration::from_secs(40);
/// Сколько ждать переупаковки в MP4.
const REPACK_TIMEOUT: Duration = Duration::from_secs(15 * 60);

fn env_mb(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).filter(|v| *v > 0).unwrap_or(default) * 1024 * 1024
}

/// Самый большой файл: UPLOAD_MAX_MB, по умолчанию 1 ГБ.
pub fn max_upload() -> u64 {
    env_mb("UPLOAD_MAX_MB", 1024)
}

/// Сколько всего места могут занять загрузки: UPLOAD_TOTAL_MB, по умолчанию 10 ГБ.
fn max_total() -> u64 {
    env_mb("UPLOAD_TOTAL_MB", 10 * 1024)
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Upload {
    dir: Dir,
    name: String,
    size: u64,
    video: bool,
    created: Instant,
}

impl Upload {
    fn path(&self) -> PathBuf {
        self.dir.0.join("file")
    }
}

fn uploads() -> &'static Mutex<HashMap<String, Upload>> {
    static U: OnceLock<Mutex<HashMap<String, Upload>>> = OnceLock::new();
    U.get_or_init(|| Mutex::new(HashMap::new()))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Это ссылка на загруженный файл (`file:<id>`)? Тогда её id.
pub fn id_of(link: &str) -> Option<&str> {
    link.strip_prefix(PREFIX).filter(|id| valid_id(id))
}

/// Ссылка вида `file:<id>`, даже если файла уже нет.
pub fn is_file_link(link: &str) -> bool {
    id_of(link).is_some()
}

/// Путь к загруженному файлу на сервере, если он ещё хранится.
pub fn path_of(link: &str) -> Option<PathBuf> {
    let id = id_of(link)?;
    let map = uploads().lock().unwrap();
    map.get(id).map(Upload::path).filter(|p| p.exists())
}

/// Сведения о загруженном файле: (путь, имя, есть ли картинка).
pub fn info_of(link: &str) -> Option<(PathBuf, String, bool)> {
    let id = id_of(link)?;
    let map = uploads().lock().unwrap();
    map.get(id).map(|u| (u.path(), u.name.clone(), u.video)).filter(|(p, _, _)| p.exists())
}

/// Убирает старые загрузки; их папки удаляются вместе с ними.
pub fn purge_expired() {
    let removed: Vec<Upload> = {
        let mut map = uploads().lock().unwrap();
        let ids: Vec<String> = map.iter().filter(|(_, u)| u.created.elapsed() > UPLOAD_TTL).map(|(id, _)| id.clone()).collect();
        ids.iter().filter_map(|id| map.remove(id)).collect()
    };
    drop(removed);
}

/// Имя файла без путей и странных знаков, не длиннее 120 знаков.
fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let s: String = base.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '<' | '>' | ':' | '|' | '?' | '*')).take(120).collect();
    let s = s.trim().trim_start_matches('.').to_string();
    if s.is_empty() { "video.mp4".into() } else { s }
}

/// Что внутри файла.
#[derive(Debug, Default, PartialEq)]
pub struct Probe {
    pub duration: Option<f64>,
    /// Есть картинка (обложка песни не считается).
    pub video: bool,
    pub audio: bool,
    /// Упаковка, как её называет ffmpeg: «mpeg», «avi», «mov,mp4,…».
    pub format: String,
    /// Первые дорожки: «h264», «aac»; пусто, если дорожки нет.
    pub v_codec: String,
    pub a_codec: String,
}

/// Упаковки, которые браузер не открывает, хотя сама картинка ему знакома.
const REPACK_FORMATS: [&str; 8] = ["mpeg", "mpegts", "avi", "flv", "asf", "h264", "hevc", "dhav"];

impl Probe {
    /// Достаточно переложить картинку в MP4 без пережатия, чтобы браузер её показал?
    fn needs_repack(&self) -> bool {
        let phone_sound = ["pcm_alaw", "pcm_mulaw", "adpcm_", "amr_", "g72"].iter().any(|c| self.a_codec.starts_with(c));
        matches!(self.v_codec.as_str(), "h264" | "hevc") && (REPACK_FORMATS.contains(&self.format.as_str()) || phone_sound)
    }
}

/// «  Stream #0:0[0x1e1]: Video: h264 (High), …» → «h264»
fn codec_of(line: &str, kind: &str) -> String {
    line.split(kind).nth(1).unwrap_or("").trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect()
}

/// Разбирает то, что ffmpeg пишет о файле.
pub fn parse_probe(err: &str) -> Option<Probe> {
    if !err.contains("Stream #") {
        return None;
    }
    let mut p = Probe::default();
    for line in err.lines().filter(|l| l.trim_start().starts_with("Stream #")) {
        if line.contains("Video:") && !line.contains("attached pic") {
            if !p.video {
                p.v_codec = codec_of(line, "Video:");
            }
            p.video = true;
        }
        if line.contains("Audio:") {
            if !p.audio {
                p.a_codec = codec_of(line, "Audio:");
            }
            p.audio = true;
        }
    }
    p.format = err.split("Input #0, ").nth(1).and_then(|r| r.split(", from").next()).unwrap_or("").to_string();
    p.duration = err.split("Duration: ").nth(1).and_then(|rest| {
        let hms = rest.split(',').next()?.trim();
        let mut parts = hms.split(':');
        let h: f64 = parts.next()?.parse().ok()?;
        let m: f64 = parts.next()?.parse().ok()?;
        let s: f64 = parts.next()?.parse().ok()?;
        let d = h * 3600.0 + m * 60.0 + s;
        (d > 0.0).then_some(d)
    });
    Some(p)
}

async fn probe(path: &Path) -> Option<Probe> {
    let mut cmd = tokio::process::Command::new(ffmpeg_path());
    cmd.arg("-hide_banner").arg("-i").arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let out = tokio::time::timeout(PROBE_TIMEOUT, cmd.output()).await.ok()?.ok()?;
    parse_probe(&String::from_utf8_lossy(&out.stderr))
}

/// Перекладывает видео в MP4: картинка без пережатия, звук в AAC. Не вышло: файл остаётся как был.
async fn repack(path: &Path, p: &Probe) -> Option<Probe> {
    if p.format == "mpeg" {
        let file = path.to_path_buf();
        match tokio::task::spawn_blocking(move || super::camera::repair(&file)).await {
            Ok(Ok(0)) => {}
            Ok(Ok(n)) => tracing::info!("files: запись камеры, исправлено меток: {n}"),
            e => tracing::warn!("files: не удалось исправить запись камеры: {e:?}"),
        }
    }
    let out = path.with_extension("mp4");
    let mut cmd = tokio::process::Command::new(ffmpeg_path());
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-fflags", "+genpts", "-i"]).arg(path)
        .args(["-map", "0:v:0", "-map", "0:a:0?", "-c:v", "copy"]);
    if p.v_codec == "hevc" {
        // С этой меткой H.265 понимают Safari и Edge.
        cmd.args(["-tag:v", "hvc1"]);
    }
    cmd.args(["-c:a", "aac", "-aac_coder", "fast", "-b:a", "128k", "-af", "aresample=async=1", "-movflags", "+faststart", "-f", "mp4"])
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let ok = matches!(tokio::time::timeout(REPACK_TIMEOUT, cmd.status()).await, Ok(Ok(s)) if s.success());
    let fresh = if ok { probe(&out).await.filter(|n| n.video && (n.audio || !p.audio)) } else { None };
    if fresh.is_none() || tokio::fs::rename(&out, path).await.is_err() {
        tracing::warn!("files: не удалось переложить {} в MP4", p.format);
        let _ = tokio::fs::remove_file(&out).await;
        return None;
    }
    fresh
}

/// «запись.avi» → «запись.mp4»
fn mp4_name(name: &str) -> String {
    let base = name.rsplit_once('.').map_or(name, |(b, _)| b);
    format!("{base}.mp4")
}

fn bad(code: StatusCode, msg: &str) -> Response {
    (code, Json(json!({ "error": msg }))).into_response()
}

fn mb(n: u64) -> u64 {
    n / 1024 / 1024
}

// POST /files/upload?name=… — тело запроса: сам файл.
pub async fn upload_handler(Query(q): Query<HashMap<String, String>>, headers: HeaderMap, body: axum::body::Body) -> Response {
    let max = max_upload();
    let declared = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if declared.map_or(false, |n| n > max) {
        return bad(StatusCode::PAYLOAD_TOO_LARGE, &format!("Файл больше {} МБ.", mb(max)));
    }
    purge_expired();
    let used: u64 = uploads().lock().unwrap().values().map(|u| u.size).sum();
    if used + declared.unwrap_or(0) > max_total() {
        return bad(StatusCode::SERVICE_UNAVAILABLE, "На сервере сейчас мало места для файлов. Попробуйте через час.");
    }
    let id = nanoid::nanoid!(12);
    let dir = std::env::temp_dir().join(format!("aiyru-f{id}"));
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return bad(StatusCode::INTERNAL_SERVER_ERROR, "Не удалось сохранить файл.");
    }
    let guard = Dir(dir.clone());
    let path = dir.join("file");
    let Ok(mut file) = tokio::fs::File::create(&path).await else {
        return bad(StatusCode::INTERNAL_SERVER_ERROR, "Не удалось сохранить файл.");
    };
    let mut stream = body.into_data_stream();
    let mut got = 0u64;
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else { return bad(StatusCode::BAD_REQUEST, "Файл не загрузился до конца.") };
        got += chunk.len() as u64;
        if got > max {
            return bad(StatusCode::PAYLOAD_TOO_LARGE, &format!("Файл больше {} МБ.", mb(max)));
        }
        if tokio::io::AsyncWriteExt::write_all(&mut file, &chunk).await.is_err() {
            return bad(StatusCode::INTERNAL_SERVER_ERROR, "Не удалось сохранить файл.");
        }
    }
    drop(file);
    if got == 0 {
        return bad(StatusCode::BAD_REQUEST, "Файл пустой.");
    }
    let Some(mut p) = probe(&path).await else {
        return bad(StatusCode::BAD_REQUEST, "Это не видео и не звук.");
    };
    if !p.video && !p.audio {
        return bad(StatusCode::BAD_REQUEST, "Это не видео и не звук.");
    }
    let mut name = clean_name(q.get("name").map(String::as_str).unwrap_or(""));
    if p.needs_repack() {
        if let Some(fresh) = repack(&path, &p).await {
            p = fresh;
            name = mp4_name(&name);
            got = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(got);
        }
    }
    tracing::info!("files[{id}]: загружен файл {} МБ, видео: {}, звук: {}", mb(got), p.video, p.audio);
    uploads().lock().unwrap().insert(id.clone(), Upload { dir: guard, name: name.clone(), size: got, video: p.video, created: Instant::now() });
    Json(json!({
        "id": id,
        "link": format!("{PREFIX}{id}"),
        "name": name,
        "size": got,
        "duration": p.duration,
        "video": p.video,
        "audio": p.audio,
    }))
    .into_response()
}

/// Тип файла по имени: плееру браузера нужно знать, что это видео или звук.
fn mime_of(name: &str, video: bool) -> &'static str {
    let n = name.to_ascii_lowercase();
    let ext = n.rsplit('.').next().unwrap_or("");
    match ext {
        "webm" => if video { "video/webm" } else { "audio/webm" },
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        _ => if video { "video/mp4" } else { "audio/mp4" },
    }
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

/// Отдаёт загруженный файл плееру частями (с перемоткой).
pub async fn serve(link: &str, headers: &HeaderMap) -> Response {
    let Some((path, name, video)) = info_of(link) else {
        return (StatusCode::NOT_FOUND, "Файл больше не хранится на сервере: загрузите его снова.").into_response();
    };
    let Ok(mut file) = tokio::fs::File::open(&path).await else { return StatusCode::NOT_FOUND.into_response() };
    let size = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        return StatusCode::NOT_FOUND.into_response();
    }
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).and_then(parse_range);
    let (start, end) = match range {
        Some((a, _)) if a >= size => {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{size}"))
                .body(axum::body::Body::empty())
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
        Some((a, b)) => (a, b.unwrap_or(size - 1).min(size - 1).min(a + MEDIA_CHUNK - 1)),
        None => (0, size - 1),
    };
    if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let len = end - start + 1;
    let body = axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(file.take(len)));
    let mut b = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_TYPE, mime_of(&name, video))
        .header(header::CONTENT_LENGTH, len)
        .header(header::CACHE_CONTROL, "private, max-age=3600");
    b = if range.is_some() {
        b.status(StatusCode::PARTIAL_CONTENT).header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}"))
    } else {
        b.status(StatusCode::OK)
    };
    b.body(body).unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

// GET /files/media?id=…
pub async fn media_handler(headers: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(id) = q.get("id") else { return StatusCode::BAD_REQUEST.into_response() };
    serve(&format!("{PREFIX}{id}"), &headers).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_names() {
        assert_eq!(id_of("file:abc_D-1"), Some("abc_D-1"));
        assert_eq!(id_of("file:../x"), None);
        assert_eq!(id_of("https://x"), None);
        assert_eq!(clean_name("C:\\Users\\me\\Видео 1.mov"), "Видео 1.mov");
        assert_eq!(clean_name("../.."), "video.mp4");
        assert_eq!(mime_of("a.MOV", true), "video/quicktime");
        assert_eq!(mime_of("a.webm", false), "audio/webm");
    }

    #[test]
    fn reads_probe() {
        let err = "Input #0, mov,mp4, from 'a.mp4':\n  Duration: 00:01:02.50, start: 0\n  Stream #0:0: Video: h264\n  Stream #0:1: Audio: aac\n";
        assert_eq!(parse_probe(err), Some(Probe {
            duration: Some(62.5), video: true, audio: true,
            format: "mov,mp4".into(), v_codec: "h264".into(), a_codec: "aac".into(),
        }));
        assert!(!parse_probe(err).unwrap().needs_repack());
        let cam = "Input #0, mpeg, from 'a.mp4':\n  Stream #0:0[0x1e1]: Video: h264 (High), yuv420p\n  Stream #0:1[0x1c0]: Audio: pcm_alaw, 8000 Hz\n";
        assert!(parse_probe(cam).unwrap().needs_repack());
        // Старый MPEG-2 с DVD без пережатия в MP4 не поможет.
        assert!(!parse_probe(&cam.replace("h264", "mpeg2video")).unwrap().needs_repack());
        assert_eq!(mp4_name("cam.1.avi"), "cam.1.mp4");
        let song = "  Duration: 00:03:00.00,\n  Stream #0:0: Audio: mp3\n  Stream #0:1: Video: mjpeg (attached pic)\n";
        assert_eq!(parse_probe(song), Some(Probe {
            duration: Some(180.0), video: false, audio: true, a_codec: "mp3".into(), v_codec: String::new(), format: String::new(),
        }));
        assert_eq!(parse_probe("Invalid data found"), None);
    }

    #[tokio::test]
    async fn serves_ranges() {
        let dir = std::env::temp_dir().join(format!("aiyru-ftest{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("file"), b"0123456789").unwrap();
        uploads().lock().unwrap().insert("t1".into(), Upload { dir: Dir(dir), name: "a.mp4".into(), size: 10, video: true, created: Instant::now() });
        assert!(path_of("file:t1").is_some());
        let mut h = HeaderMap::new();
        h.insert(header::RANGE, "bytes=2-4".parse().unwrap());
        let r = serve("file:t1", &h).await;
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.headers()[header::CONTENT_RANGE], "bytes 2-4/10");
        let body = axum::body::to_bytes(r.into_body(), 100).await.unwrap();
        assert_eq!(&body[..], b"234");
        let r = serve("file:t1", &HeaderMap::new()).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(serve("file:none", &HeaderMap::new()).await.status(), StatusCode::NOT_FOUND);
        uploads().lock().unwrap().remove("t1");
    }
}
