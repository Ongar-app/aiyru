//! Склейка видео и звука в обычный файл через ffmpeg.
//!
//! YouTube отдаёт картинку и звук отдельными «потоковыми» файлами (DASH).
//! Многие плееры такие файлы не открывают, поэтому здесь они скачиваются
//! во временную папку и перепаковываются ffmpeg без перекодирования.
//!
//! Длинное видео качается и склеивается минутами, поэтому работа идёт в фоне:
//! POST /merge/start  → { id }
//! GET  /merge/status?id=… → этап и прогресс
//! GET  /merge/file?id=…   → готовый файл

use axum::{
    extract::Query,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

use super::{attachment, convert, effects, source};

/// Сколько держать готовый, но не забранный файл (или ошибку), прежде чем удалить.
const DONE_TTL: Duration = Duration::from_secs(15 * 60);
/// Предел для любого задания, даже если оно ещё идёт: потом папка удаляется.
const MAX_JOB_AGE: Duration = Duration::from_secs(3 * 60 * 60);
/// Как часто проверять, что пора удалить.
const CLEANUP_EVERY: Duration = Duration::from_secs(60);
/// Начало имени временных папок Aiyru.
const TEMP_PREFIX: &str = "aiyru-";

/// Путь к ffmpeg: переменная FFMPEG_PATH или просто "ffmpeg" из PATH.
pub fn ffmpeg_path() -> String {
    std::env::var("FFMPEG_PATH").unwrap_or_else(|_| "ffmpeg".to_string())
}

/// Есть ли ffmpeg на этом компьютере.
pub async fn ffmpeg_available() -> bool {
    tokio::process::Command::new(ffmpeg_path())
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Временная папка, которая удаляется сама, когда больше не нужна.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Downloading,
    Merging,
    /// Обрезка или конвертация после склейки (Премиум).
    Converting,
    Ready,
    Failed,
}

struct Job {
    stage: Stage,
    error: Option<String>,
    filename: String,
    audio_only: bool,
    out_path: PathBuf,
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    created: Instant,
    /// Когда задание закончилось (готово или ошибка).
    finished: Option<Instant>,
    dir: Option<TempDir>,
    hls: bool,
    /// Что сделать с файлом после склейки.
    edit: Option<convert::Edit>,
    /// GIF, стикер, 9:16 или вшитые субтитры: делается после обрезки.
    effect: Option<effects::Effect>,
    /// Какие куски исходника остались после обрезки или монтажа, мс: (начало, конец).
    /// Пусто — видео целиком. По ним субтитры сдвигаются к речи.
    ranges: Vec<(u64, Option<u64>)>,
    /// Сколько миллисекунд уже обработано при конвертации.
    converted: Arc<AtomicU64>,
    mime: &'static str,
}

fn jobs() -> &'static Mutex<HashMap<String, Job>> {
    static JOBS: OnceLock<Mutex<HashMap<String, Job>>> = OnceLock::new();
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Нужно ли уже удалить задание вместе с его файлами.
fn expired(j: &Job) -> bool {
    j.created.elapsed() > MAX_JOB_AGE || j.finished.map_or(false, |t| t.elapsed() > DONE_TTL)
}

/// Убирает старые задания; их папки удаляются вместе с ними.
fn purge_expired() {
    let removed: Vec<Job> = {
        let mut map = jobs().lock().unwrap();
        let ids: Vec<String> = map.iter().filter(|(_, j)| expired(j)).map(|(id, _)| id.clone()).collect();
        ids.iter().filter_map(|id| map.remove(id)).collect()
    };
    if !removed.is_empty() {
        tracing::info!("удалено старых временных файлов: {}", removed.len());
    }
    drop(removed); // папки удаляются здесь, уже без блокировки
}

/// Удаляет папки, оставшиеся от прошлого запуска (например, после закрытия окна),
/// и запускает регулярную уборку. Файлы пользователей на сервере не хранятся:
/// готовый файл удаляется сразу после передачи, незабранный — через 15 минут.
pub fn start_cleanup() {
    let tmp = std::env::temp_dir();
    if let Ok(entries) = std::fs::read_dir(&tmp) {
        for e in entries.flatten() {
            let name = e.file_name();
            if name.to_string_lossy().starts_with(TEMP_PREFIX) && e.path().is_dir() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    tokio::spawn(async {
        let mut tick = tokio::time::interval(CLEANUP_EVERY);
        loop {
            tick.tick().await;
            purge_expired();
            super::montage::purge_expired();
            super::files::purge_expired();
        }
    });
}

fn set_stage(id: &str, stage: Stage, error: Option<String>) {
    if let Some(job) = jobs().lock().unwrap().get_mut(id) {
        // Файл склеен, но его ещё надо обработать: страница пока ждёт.
        let pending = job.edit.is_some() || job.effect.is_some();
        let stage = if stage == Stage::Ready && pending { Stage::Converting } else { stage };
        job.stage = stage;
        job.error = error;
        if matches!(stage, Stage::Ready | Stage::Failed) {
            job.finished = Some(Instant::now());
        }
        if stage == Stage::Failed {
            job.dir = None; // удаляем временные файлы сразу
        }
    }
}

async fn download_to(
    url: &str,
    path: &Path,
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
) -> Result<(), String> {
    // Свой загруженный файл: на том же диске, копировать не нужно, хватит жёсткой ссылки.
    if super::files::is_file_link(url) {
        let from = super::files::path_of(url).ok_or("файл больше не хранится на сервере: загрузите его снова")?;
        let size = std::fs::metadata(&from).map(|m| m.len()).unwrap_or(0);
        if std::fs::hard_link(&from, path).is_ok() {
            total.fetch_add(size, Ordering::Relaxed);
            done.fetch_add(size, Ordering::Relaxed);
            return Ok(());
        }
    }
    let src = source::open(url).await.map_err(|c| format!("сервис ответил {}", c))?;
    if !src.status.is_success() {
        return Err(format!("сервис ответил {}", src.status));
    }
    let expected = src.length;
    if let Some(len) = expected {
        total.fetch_add(len, Ordering::Relaxed);
    }
    let mut file = tokio::fs::File::create(path).await.map_err(|e| e.to_string())?;
    let mut body = src.body;
    let mut got: u64 = 0;
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        got += chunk.len() as u64;
        done.fetch_add(chunk.len() as u64, Ordering::Relaxed);
    }
    file.flush().await.map_err(|e| e.to_string())?;
    if let Some(len) = expected {
        if got != len {
            return Err(format!("скачалось {} байт из {}", got, len));
        }
    }
    Ok(())
}

async fn run_job(id: String, video: Option<String>, audio: Option<String>, whole: bool, dir: PathBuf) {
    let (done, total, filename, out_path) = {
        let map = jobs().lock().unwrap();
        let Some(j) = map.get(&id) else { return };
        (j.done.clone(), j.total.clone(), j.filename.clone(), j.out_path.clone())
    };
    let v_path = dir.join("video");
    let a_path = dir.join("audio");

    tracing::info!("merge[{}]: скачиваю {}", id, filename);
    let v_job = async {
        match &video {
            Some(u) => download_to(u, &v_path, done.clone(), total.clone())
                .await
                .map_err(|e| format!("видео: {}", e)),
            None => Ok(()),
        }
    };
    let a_job = async {
        match &audio {
            Some(u) => download_to(u, &a_path, done.clone(), total.clone())
                .await
                .map_err(|e| format!("звук: {}", e)),
            None => Ok(()),
        }
    };
    if let Err(e) = tokio::try_join!(v_job, a_job) {
        tracing::warn!("merge[{}]: скачивание не удалось: {}", id, e);
        let msg = if e.contains("загрузите его снова") {
            "Файл больше не хранится на сервере: загрузите его снова.".to_string()
        } else if e.contains("403") {
            "YouTube перестал отдавать файл (ответ 403). Попробуйте ещё раз через минуту.".to_string()
        } else {
            format!("Не удалось скачать файл: {}", e)
        };
        set_stage(&id, Stage::Failed, Some(msg));
        return;
    }

    // Свой файл целиком: склеивать нечего, дальше его обрежут или обработают.
    let own_video = video.as_deref().map_or(false, super::files::is_file_link);
    let own_audio = audio.as_deref().map_or(false, super::files::is_file_link);
    if own_video && audio.is_none() && whole {
        if let Err(e) = tokio::fs::rename(&v_path, &out_path).await {
            tracing::warn!("merge[{}]: не переместить файл: {}", id, e);
            set_stage(&id, Stage::Failed, Some("Не удалось подготовить файл.".into()));
            return;
        }
        set_stage(&id, Stage::Ready, None);
        return;
    }

    set_stage(&id, Stage::Merging, None);
    tracing::info!("merge[{}]: склеиваю {}", id, filename);
    let mut cmd = tokio::process::Command::new(ffmpeg_path());
    cmd.arg("-hide_banner").arg("-loglevel").arg("error").arg("-y");
    if video.is_some() {
        cmd.arg("-i").arg(&v_path);
    }
    if audio.is_some() {
        cmd.arg("-i").arg(&a_path);
    }
    if video.is_some() {
        cmd.args(["-map", "0:v:0"]);
        if audio.is_some() {
            cmd.args(["-map", "1:a:0"]);
        } else if whole {
            // Обычный файл со звуком (не YouTube): звук оставляем, если он есть.
            cmd.args(["-map", "0:a:0?"]);
        }
    } else {
        cmd.args(["-map", "0:a:0", "-vn"]);
    }
    if video.is_none() && own_audio {
        // Звук из своего файла может быть в любом формате (WAV, OGG): в M4A его надо перекодировать.
        cmd.args(["-c:a", "aac", "-b:a", "192k"]);
    } else {
        cmd.args(["-c", "copy"]);
    }
    cmd.args(["-movflags", "+faststart"]).arg(&out_path);

    match cmd.output().await {
        Err(e) => {
            tracing::error!("merge[{}]: ffmpeg не запускается ({}): {}", id, ffmpeg_path(), e);
            set_stage(&id, Stage::Failed, Some("ffmpeg не установлен.".into()));
        }
        Ok(o) if !o.status.success() => {
            tracing::warn!("merge[{}]: ffmpeg ошибка: {}", id, String::from_utf8_lossy(&o.stderr));
            set_stage(&id, Stage::Failed, Some("ffmpeg не смог склеить файл.".into()));
        }
        Ok(_) => {
            // Исходники больше не нужны, оставляем только результат.
            let _ = tokio::fs::remove_file(&v_path).await;
            let _ = tokio::fs::remove_file(&a_path).await;
            tracing::info!("merge[{}]: готово {}", id, filename);
            set_stage(&id, Stage::Ready, None);
        }
    }
}

/// Плейлист HLS берём только с серверов YouTube и только по https.
async fn is_youtube_hls(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    let host_ok = u.host_str().map_or(false, |h| {
        h == "youtube.com" || h.ends_with(".youtube.com") || h.ends_with(".googlevideo.com")
    });
    // Плейлисты других сервисов разрешены, если их только что выдал сам сервис.
    let host_ok = host_ok || crate::processing::services::common::is_hls_allowed(url);
    u.scheme() == "https" && host_ok && super::safe_url::check(url).await.is_ok()
}

async fn run_hls_job(id: String, url: String, mode: String) {
    let (filename, out_path) = {
        let map = jobs().lock().unwrap();
        let Some(j) = map.get(&id) else { return };
        (j.filename.clone(), j.out_path.clone())
    };
    tracing::info!("merge[{}]: скачиваю через HLS {}", id, filename);

    // Заголовки, которые попросил сервис (User-Agent, Referer).
    let extra = crate::processing::services::common::headers_for(&url);
    let user_agent = extra
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| crate::processing::services::youtube::DOWNLOAD_USER_AGENT.to_string());
    let other: String = extra
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("user-agent"))
        .map(|(k, v)| format!("{}: {}\r\n", k, v))
        .collect();

    let mut cmd = tokio::process::Command::new(ffmpeg_path());
    cmd.arg("-hide_banner").arg("-loglevel").arg("error").arg("-y")
        .arg("-user_agent").arg(&user_agent);
    if !other.is_empty() {
        cmd.arg("-headers").arg(&other);
    }
    // Плейлист YouTube и его части качаем через тот же прокси, что и сведения о видео:
    // ссылки привязаны к адресу, с которого их получили.
    let yt = reqwest::Url::parse(&url).ok()
        .and_then(|u| u.host_str().map(crate::processing::services::common::is_youtube_host))
        .unwrap_or(false);
    if let (true, Some(proxy)) = (yt, crate::processing::services::common::youtube_proxy()) {
        cmd.arg("-http_proxy").arg(&proxy);
    }
    cmd.arg("-i").arg(&url);
    match mode.as_str() {
        "audio" => { cmd.arg("-vn"); }
        "mute" => { cmd.arg("-an"); }
        _ => {}
    }
    cmd.args(["-c", "copy", "-movflags", "+faststart"]).arg(&out_path);

    match cmd.output().await {
        Err(e) => {
            tracing::error!("merge[{}]: ffmpeg не запускается ({}): {}", id, ffmpeg_path(), e);
            set_stage(&id, Stage::Failed, Some("ffmpeg не установлен.".into()));
        }
        Ok(o) if !o.status.success() => {
            let err = String::from_utf8_lossy(&o.stderr).to_string();
            tracing::warn!("merge[{}]: ffmpeg ошибка: {}", id, err);
            let msg = if err.contains("403") {
                "Сервис не отдал части видео (ответ 403). Попробуйте ещё раз через минуту."
            } else {
                "ffmpeg не смог скачать видео."
            };
            set_stage(&id, Stage::Failed, Some(msg.into()));
        }
        Ok(_) => {
            tracing::info!("merge[{}]: готово {}", id, filename);
            set_stage(&id, Stage::Ready, None);
        }
    }
}

/// Обрезает или конвертирует склеенный файл, если это попросили.
async fn apply_edit(id: &str) {
    let (input, edit, audio_only, progress, filename) = {
        let map = jobs().lock().unwrap();
        let Some(j) = map.get(id) else { return };
        if j.stage != Stage::Converting {
            return;
        }
        let Some(edit) = j.edit.clone() else { return };
        (j.out_path.clone(), edit, j.audio_only, j.converted.clone(), j.filename.clone())
    };
    let out = edit.output(audio_only);
    let output = input.with_file_name(format!("edited.{}", out.ext));
    tracing::info!("merge[{}]: обрабатываю {} ({:?})", id, filename, edit);
    match convert::run(&input, &output, &edit, audio_only, progress).await {
        Ok(()) => {
            let _ = tokio::fs::remove_file(&input).await;
            if let Some(j) = jobs().lock().unwrap().get_mut(id) {
                j.out_path = output;
                j.filename = convert::rename(&j.filename, out.ext);
                j.audio_only = out.audio_only;
                j.mime = out.mime;
                j.edit = None;
            }
            tracing::info!("merge[{}]: обработано", id);
            set_stage(id, Stage::Ready, None);
        }
        Err(e) => {
            tracing::warn!("merge[{}]: ffmpeg не смог обработать файл: {}", id, e);
            if let Some(j) = jobs().lock().unwrap().get_mut(id) {
                j.edit = None;
            }
            set_stage(id, Stage::Failed, Some("Не удалось обрезать или конвертировать файл.".into()));
        }
    }
}

/// Делает GIF, стикер, вертикальное видео или вшивает субтитры, если это попросили.
async fn apply_effect(id: &str) {
    let (input, effect, ranges, progress, filename) = {
        let map = jobs().lock().unwrap();
        let Some(j) = map.get(id) else { return };
        if j.stage != Stage::Converting {
            return;
        }
        let Some(effect) = j.effect.clone() else { return };
        (j.out_path.clone(), effect, j.ranges.clone(), j.converted.clone(), j.filename.clone())
    };
    let out = effect.output();
    let output = input.with_file_name(format!("effect.{}", out.ext));
    tracing::info!("merge[{}]: делаю {:?} из {}", id, effect, filename);
    let res = effects::run(&input, &output, &effect, &ranges, progress).await;
    if let Some(j) = jobs().lock().unwrap().get_mut(id) {
        j.effect = None;
        if res.is_ok() {
            j.out_path = output;
            j.filename = convert::rename(&j.filename, out.ext);
            j.mime = out.mime;
        }
    }
    match res {
        Ok(()) => {
            let _ = tokio::fs::remove_file(&input).await;
            tracing::info!("merge[{}]: готово", id);
            set_stage(id, Stage::Ready, None);
        }
        Err(e) => {
            tracing::warn!("merge[{}]: обработка не удалась: {}", id, e);
            let msg = if effect.is_transcript() {
                format!("Не удалось получить текст: {e}.")
            } else if let Some(why) = e.strip_prefix("автосубтитры: ") {
                format!("Не удалось сделать автосубтитры: {why}.")
            } else if e.starts_with("озвучка") {
                format!("Не удалось озвучить: {e}.")
            } else if e.contains("субтитр") || e.contains("YouTube") {
                format!("Не удалось вшить субтитры: {e}")
            } else {
                "Не удалось обработать видео.".to_string()
            };
            set_stage(id, Stage::Failed, Some(msg));
        }
    }
}

#[derive(Deserialize)]
pub struct StartRequest {
    video: Option<String>,
    audio: Option<String>,
    /// Плейлист HLS: тогда ffmpeg сам скачивает и склеивает части.
    hls: Option<String>,
    /// Для HLS: "video" (по умолчанию), "audio" или "mute".
    mode: Option<String>,
    filename: Option<String>,
    /// Только video: это обычный файл со звуком, звук не отбрасывать.
    #[serde(default)]
    whole: bool,
    /// Вырезать фрагмент или конвертировать (Премиум).
    edit: Option<convert::Edit>,
    /// GIF, стикер, 9:16, субтитры в кадре (Премиум).
    effect: Option<effects::Effect>,
}

// POST /merge/start
pub async fn start_handler(headers: HeaderMap, Json(req): Json<StartRequest>) -> Response {
    let edit = match req.edit.map(convert::Edit::validated).transpose() {
        Ok(e) => e.flatten(),
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response(),
    };
    if edit.is_some() && !crate::plan::from_headers(&headers).premium {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "Обрезка и конвертация доступны в Премиуме." }))).into_response();
    }
    let effect = match req.effect.map(effects::Effect::validated).transpose() {
        Ok(e) => e.flatten(),
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response(),
    };
    if effect.is_some() && !crate::plan::from_headers(&headers).premium {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "GIF, стикеры, 9:16, субтитры в кадре, озвучка и текст из видео доступны в Премиуме." }))).into_response();
    }
    let ms = |s: Option<f64>| s.map(|s| (s * 1000.0) as u64);
    let ranges: Vec<(u64, Option<u64>)> = match &edit {
        Some(e) => match &e.segments {
            Some(segs) => segs.iter().map(|g| (ms(g.start).unwrap_or(0), ms(g.end))).collect(),
            None if e.start.is_some() || e.end.is_some() => vec![(ms(e.start).unwrap_or(0), ms(e.end))],
            None => Vec::new(),
        },
        None => Vec::new(),
    };
    let video = req.video.filter(|s| !s.is_empty());
    let audio = req.audio.filter(|s| !s.is_empty());
    let hls = req.hls.filter(|s| !s.is_empty());
    if video.is_none() && audio.is_none() && hls.is_none() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Нет ссылок." }))).into_response();
    }
    let mode = req.mode.unwrap_or_else(|| "video".into());
    if let Some(u) = &hls {
        if !is_youtube_hls(u).await {
            return (StatusCode::FORBIDDEN, Json(json!({ "error": "Такой плейлист не поддерживается." }))).into_response();
        }
    }
    let audio_only = if hls.is_some() { mode == "audio" } else { video.is_none() };
    let to_audio = edit.as_ref().map_or(false, |e| e.output(audio_only).audio_only);
    if effect.as_ref().map_or(false, |e| !e.is_transcript()) && (audio_only || to_audio) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Для этого нужен файл с картинкой, а не только звук." }))).into_response();
    }
    let silent = if hls.is_some() { mode == "mute" } else { audio.is_none() && !req.whole };
    if silent && effect.as_ref().map_or(false, |e| e.dub.is_some()) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Для озвучки выберите «Видео», а не «Видео без звука»." }))).into_response();
    }
    let filename = req.filename.unwrap_or_else(|| {
        if audio_only { "audio.m4a".into() } else { "video.mp4".into() }
    });

    let id = nanoid::nanoid!(12);
    let dir = std::env::temp_dir().join(format!("{}{}", TEMP_PREFIX, id));
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        tracing::error!("merge: не создать временную папку: {}", e);
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "Не удалось создать временную папку." })))
            .into_response();
    }

    purge_expired();
    {
        let mut map = jobs().lock().unwrap();
        map.insert(
            id.clone(),
            Job {
                stage: Stage::Downloading,
                error: None,
                filename,
                audio_only,
                out_path: dir.join(if audio_only { "out.m4a" } else { "out.mp4" }),
                done: Arc::new(AtomicU64::new(0)),
                total: Arc::new(AtomicU64::new(0)),
                created: Instant::now(),
                finished: None,
                dir: Some(TempDir(dir.clone())),
                hls: hls.is_some(),
                edit,
                effect,
                ranges,
                converted: Arc::new(AtomicU64::new(0)),
                mime: if audio_only { "audio/mp4" } else { "video/mp4" },
            },
        );
    }
    let job_id = id.clone();
    let whole = req.whole;
    tokio::spawn(async move {
        match hls {
            Some(u) => run_hls_job(job_id.clone(), u, mode).await,
            None => run_job(job_id.clone(), video, audio, whole, dir).await,
        }
        apply_edit(&job_id).await;
        apply_effect(&job_id).await;
    });
    Json(json!({ "id": id })).into_response()
}

#[derive(Deserialize)]
pub struct IdQuery {
    id: String,
}

// GET /merge/status?id=…
pub async fn status_handler(Query(q): Query<IdQuery>) -> Response {
    let map = jobs().lock().unwrap();
    let Some(j) = map.get(&q.id) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "stage": "failed", "error": "Задание не найдено. Начните заново." })))
            .into_response();
    };
    let stage = match j.stage {
        Stage::Downloading => "downloading",
        Stage::Merging => "merging",
        Stage::Converting => "converting",
        Stage::Ready => "ready",
        Stage::Failed => "failed",
    };
    // Для HLS размер заранее не известен: показываем, сколько уже записано.
    let done = if j.hls && j.stage == Stage::Downloading {
        std::fs::metadata(&j.out_path).map(|m| m.len()).unwrap_or(0)
    } else {
        j.done.load(Ordering::Relaxed)
    };
    // Размер готового файла: по нему страница решает, можно ли открыть его в плеере.
    let size = if j.stage == Stage::Ready {
        std::fs::metadata(&j.out_path).map(|m| m.len()).ok()
    } else {
        None
    };
    Json(json!({
        "stage": stage,
        "done": done,
        "total": j.total.load(Ordering::Relaxed),
        "size": size,
        "audio": j.audio_only,
        "converted": j.converted.load(Ordering::Relaxed) as f64 / 1000.0,
        "error": j.error,
    }))
    .into_response()
}

// GET /merge/file?id=…
pub async fn file_handler(Query(q): Query<IdQuery>) -> Response {
    // Забираем задание: после отдачи файла папка удалится вместе с ним.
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
    let file = match tokio::fs::File::open(&job.out_path).await {
        Ok(f) => f,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "Файл не найден.").into_response(),
    };
    let len = file.metadata().await.map(|m| m.len()).ok();
    let dir = job.dir.take();

    // Папка удаляется, когда файл отдан целиком (или скачивание прервано).
    let stream = tokio_util::io::ReaderStream::new(file);
    let body = futures_util::stream::unfold((stream, dir), |(mut s, d)| async move {
        match s.next().await {
            Some(item) => Some((item, (s, d))),
            None => {
                drop(s);
                drop(d);
                None
            }
        }
    });

    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, job.mime);
    if let Some(len) = len {
        builder = builder.header(header::CONTENT_LENGTH, len);
    }
    if let Some(cd) = attachment(&job.filename) {
        builder = builder.header(header::CONTENT_DISPOSITION, cd);
    }
    match builder.body(axum::body::Body::from_stream(body)) {
        Ok(b) => b,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
