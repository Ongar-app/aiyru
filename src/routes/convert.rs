//! Обработка готового файла перед отдачей (Премиум): вырезать фрагмент,
//! перевести в mp3/m4a, сжать видео под WhatsApp и Telegram.
//!
//! Работает над файлом, который уже скачало и склеило задание /merge,
//! в той же временной папке, поэтому на сервере ничего не задерживается.

use serde::Deserialize;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};

/// Самый длинный фрагмент, который можно вырезать.
const MAX_FRAGMENT: f64 = 3.0 * 3600.0;

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct Edit {
    /// Начало фрагмента, секунды.
    pub start: Option<f64>,
    /// Конец фрагмента, секунды.
    pub end: Option<f64>,
    /// "mp3_320", "mp3_128", "m4a", "compress" или пусто.
    pub format: Option<String>,
}

/// Что получится после обработки.
pub struct Output {
    pub ext: &'static str,
    pub mime: &'static str,
    pub audio_only: bool,
}

impl Edit {
    /// Проверяет значения. Пустая обработка (ничего не выбрано) — None.
    pub fn validated(self) -> Result<Option<Edit>, &'static str> {
        let start = self.start.filter(|s| *s > 0.0);
        let end = self.end.filter(|e| *e > 0.0);
        if start.map_or(false, |s| !s.is_finite()) || end.map_or(false, |e| !e.is_finite()) {
            return Err("Неверное время фрагмента.");
        }
        if let (Some(s), Some(e)) = (start, end) {
            if e <= s {
                return Err("Конец фрагмента должен быть позже начала.");
            }
            if e - s > MAX_FRAGMENT {
                return Err("Фрагмент длиннее 3 часов.");
            }
        }
        let format = self.format.filter(|f| !f.is_empty() && f != "none");
        if let Some(f) = &format {
            if !matches!(f.as_str(), "mp3_320" | "mp3_128" | "m4a" | "compress") {
                return Err("Неизвестный формат.");
            }
        }
        if start.is_none() && end.is_none() && format.is_none() {
            return Ok(None);
        }
        Ok(Some(Edit { start, end, format }))
    }

    pub fn output(&self, audio_only: bool) -> Output {
        match self.format.as_deref() {
            Some("mp3_320") | Some("mp3_128") => Output { ext: "mp3", mime: "audio/mpeg", audio_only: true },
            Some("m4a") => Output { ext: "m4a", mime: "audio/mp4", audio_only: true },
            _ if audio_only => Output { ext: "m4a", mime: "audio/mp4", audio_only: true },
            _ => Output { ext: "mp4", mime: "video/mp4", audio_only: false },
        }
    }

    /// Аргументы ffmpeg до входного файла: перемотка к началу фрагмента (быстро и точно при перекодировании).
    fn input_args(&self) -> Vec<String> {
        self.start.map(|s| vec!["-ss".to_string(), format!("{s:.3}")]).unwrap_or_default()
    }

    /// Аргументы ffmpeg после входного файла.
    fn args(&self, audio_only: bool) -> Vec<String> {
        let mut a: Vec<String> = Vec::new();
        if let Some(e) = self.end {
            a.extend(["-t".into(), format!("{:.3}", e - self.start.unwrap_or(0.0))]);
        }
        let mut push = |xs: &[&str]| a.extend(xs.iter().map(|x| x.to_string()));
        match self.format.as_deref() {
            Some("mp3_320") => push(&["-vn", "-c:a", "libmp3lame", "-b:a", "320k"]),
            Some("mp3_128") => push(&["-vn", "-c:a", "libmp3lame", "-b:a", "128k"]),
            Some("m4a") => push(&["-vn", "-c:a", "aac", "-b:a", "192k"]),
            // Не больше 720p, H.264 и AAC: так файл открывается везде и весит в разы меньше.
            Some("compress") if !audio_only => push(&[
                "-vf", "scale=-2:'min(720,ih)'", "-c:v", "libx264", "-preset", "veryfast", "-crf", "28",
                "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "96k", "-movflags", "+faststart",
            ]),
            Some("compress") => push(&["-vn", "-c:a", "aac", "-b:a", "96k"]),
            // Только фрагмент: перекодируем, чтобы он начинался точно с выбранной секунды.
            _ if audio_only => push(&["-vn", "-c:a", "aac", "-b:a", "192k"]),
            _ => push(&[
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
                "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart",
            ]),
        }
        a
    }
}

/// Имя файла с новым расширением.
pub fn rename(filename: &str, ext: &str) -> String {
    let base = filename.rsplit_once('.').map(|(b, _)| b).unwrap_or(filename);
    format!("{base}.{ext}")
}

/// Запускает ffmpeg. В `progress` пишет, сколько миллисекунд уже обработано.
pub async fn run(input: &Path, output: &Path, edit: &Edit, audio_only: bool, progress: Arc<AtomicU64>) -> Result<(), String> {
    let mut cmd = tokio::process::Command::new(super::merge::ffmpeg_path());
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-nostats", "-progress", "pipe:1"])
        .args(edit.input_args())
        .arg("-i")
        .arg(input)
        .args(edit.args(audio_only))
        .arg(output)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|e| format!("ffmpeg не запускается: {e}"))?;
    let stdout = child.stdout.take();
    let reader = async {
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<u64>().ok()) {
                    progress.store(us / 1000, Ordering::Relaxed);
                }
            }
        }
    };
    let (_, out) = tokio::join!(reader, child.wait_with_output());
    let out = out.map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).chars().take(500).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(start: Option<f64>, end: Option<f64>, format: Option<&str>) -> Edit {
        Edit { start, end, format: format.map(str::to_string) }
    }

    #[test]
    fn validates() {
        assert_eq!(e(None, None, None).validated(), Ok(None));
        assert_eq!(e(Some(0.0), None, Some("none")).validated(), Ok(None));
        assert!(e(Some(10.0), Some(5.0), None).validated().is_err());
        assert!(e(None, None, Some("exe")).validated().is_err());
        assert!(e(Some(f64::INFINITY), None, None).validated().is_err());
        assert_eq!(e(Some(5.0), Some(9.0), Some("mp3_320")).validated().unwrap().unwrap().start, Some(5.0));
    }

    #[test]
    fn outputs() {
        assert_eq!(e(None, None, Some("mp3_320")).output(false).ext, "mp3");
        assert_eq!(e(Some(1.0), None, None).output(false).ext, "mp4");
        assert_eq!(e(Some(1.0), None, None).output(true).ext, "m4a");
        assert_eq!(rename("Песня.mp4", "mp3"), "Песня.mp3");
        assert_eq!(rename("noext", "mp4"), "noext.mp4");
    }

    /// Настоящий ffmpeg: проверяется, только если он установлен.
    #[tokio::test]
    async fn trims_and_converts_with_ffmpeg() {
        if !crate::routes::merge::ffmpeg_available().await {
            return;
        }
        let dir = std::env::temp_dir().join(format!("aiyru-test-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("in.mp4");
        let ok = std::process::Command::new(crate::routes::merge::ffmpeg_path())
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=4:size=160x120:rate=10",
                   "-f", "lavfi", "-i", "sine=duration=4", "-c:v", "libx264", "-c:a", "aac", "-shortest"])
            .arg(&src)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            for (edit, audio) in [
                (e(Some(1.0), Some(2.5), Some("mp3_320")), true),
                (e(Some(1.0), None, None), false),
                (e(None, None, Some("compress")), false),
            ] {
                let out = edit.output(false);
                assert_eq!(out.audio_only, audio);
                let dst = dir.join(format!("out.{}", out.ext));
                let progress = Arc::new(AtomicU64::new(0));
                run(&src, &dst, &edit, false, progress.clone()).await.unwrap();
                assert!(std::fs::metadata(&dst).unwrap().len() > 1000, "{edit:?}");
                assert!(progress.load(Ordering::Relaxed) > 0);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
