//! Склейка видео и звука в обычный файл через ffmpeg.
//!
//! YouTube отдаёт картинку и звук отдельными «потоковыми» файлами (DASH).
//! Многие плееры такие файлы не открывают, поэтому здесь они скачиваются
//! во временную папку и перепаковываются ffmpeg без перекодирования.

use axum::{
    extract::Query,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

use super::{attachment, source};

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

async fn download_to(url: &str, path: &Path) -> Result<(), String> {
    let src = source::open(url).await.map_err(|c| format!("источник ответил {}", c))?;
    if !src.status.is_success() {
        return Err(format!("источник ответил {}", src.status));
    }
    let mut file = tokio::fs::File::create(path).await.map_err(|e| e.to_string())?;
    let mut body = src.body;
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
    }
    file.flush().await.map_err(|e| e.to_string())?;
    Ok(())
}

fn fail(status: StatusCode, msg: &str) -> Response {
    (status, [(header::CONTENT_TYPE, "text/plain; charset=utf-8")], msg.to_string()).into_response()
}

// GET /merge?video=...&audio=...&filename=...
// Можно передать только video или только audio: тогда файл просто перепаковывается.
pub async fn merge_handler(Query(params): Query<HashMap<String, String>>) -> Response {
    let video = params.get("video").filter(|s| !s.is_empty());
    let audio = params.get("audio").filter(|s| !s.is_empty());
    if video.is_none() && audio.is_none() {
        return fail(StatusCode::BAD_REQUEST, "нет ссылок");
    }
    let filename = params.get("filename").cloned().unwrap_or_else(|| {
        if video.is_some() { "video.mp4".into() } else { "audio.m4a".into() }
    });
    let audio_only = video.is_none();

    let dir = TempDir(std::env::temp_dir().join(format!("aiyru-{}", nanoid::nanoid!(10))));
    if let Err(e) = tokio::fs::create_dir_all(&dir.0).await {
        tracing::error!("merge: не создать временную папку: {}", e);
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "не удалось создать временную папку");
    }
    let v_path = dir.0.join("video");
    let a_path = dir.0.join("audio");
    let out_path = dir.0.join(if audio_only { "out.m4a" } else { "out.mp4" });

    tracing::info!("merge: скачиваю {}", filename);
    let v_job = async {
        match video {
            Some(u) => download_to(u, &v_path).await,
            None => Ok(()),
        }
    };
    let a_job = async {
        match audio {
            Some(u) => download_to(u, &a_path).await,
            None => Ok(()),
        }
    };
    if let Err(e) = tokio::try_join!(v_job, a_job) {
        tracing::warn!("merge: скачивание не удалось: {}", e);
        return fail(StatusCode::BAD_GATEWAY, "не удалось скачать файл с сервиса");
    }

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
        }
    } else {
        cmd.args(["-map", "0:a:0", "-vn"]);
    }
    cmd.args(["-c", "copy", "-movflags", "+faststart"]).arg(&out_path);

    tracing::info!("merge: склеиваю {}", filename);
    let output = match cmd.output().await {
        Ok(o) => o,
        Err(e) => {
            tracing::error!("merge: ffmpeg не запускается ({}): {}", ffmpeg_path(), e);
            return fail(StatusCode::NOT_IMPLEMENTED, "ffmpeg не установлен");
        }
    };
    if !output.status.success() {
        tracing::warn!("merge: ffmpeg ошибка: {}", String::from_utf8_lossy(&output.stderr));
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "ffmpeg не смог склеить файл");
    }

    let file = match tokio::fs::File::open(&out_path).await {
        Ok(f) => f,
        Err(_) => return fail(StatusCode::INTERNAL_SERVER_ERROR, "файл не получился"),
    };
    let len = file.metadata().await.map(|m| m.len()).ok();
    tracing::info!("merge: готово {} ({} байт)", filename, len.unwrap_or(0));

    // Папка удаляется, когда файл отдан целиком (или скачивание прервано).
    let stream = tokio_util::io::ReaderStream::new(file);
    let body = futures_util::stream::unfold((stream, Some(dir)), |(mut s, d)| async move {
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
        .header(header::CONTENT_TYPE, if audio_only { "audio/mp4" } else { "video/mp4" });
    if let Some(len) = len {
        builder = builder.header(header::CONTENT_LENGTH, len);
    }
    if let Some(cd) = attachment(&filename) {
        builder = builder.header(header::CONTENT_DISPOSITION, cd);
    }
    match builder.body(axum::body::Body::from_stream(body)) {
        Ok(b) => b,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
