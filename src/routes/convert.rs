//! Обработка готового файла перед отдачей (Премиум): вырезать фрагмент
//! или несколько фрагментов и склеить их (простой монтаж),
//! перевести в mp3/m4a, сжать видео под WhatsApp и Telegram,
//! повернуть перевёрнутую картинку или отразить её зеркально.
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
/// Сколько фрагментов можно склеить в один файл.
pub const MAX_SEGMENTS: usize = 20;

/// Один фрагмент для монтажа.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct Segment {
    /// Начало, секунды (пусто — с начала видео).
    pub start: Option<f64>,
    /// Конец, секунды (пусто — до конца видео).
    pub end: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct Edit {
    /// Начало фрагмента, секунды.
    pub start: Option<f64>,
    /// Конец фрагмента, секунды.
    pub end: Option<f64>,
    /// "mp3_320", "mp3_128", "m4a", "compress" или пусто.
    pub format: Option<String>,
    /// Монтаж: несколько фрагментов, которые склеиваются по порядку.
    /// Если задан, `start` и `end` не используются.
    #[serde(default)]
    pub segments: Option<Vec<Segment>>,
    /// Поворот картинки: "180", "cw" (вправо), "ccw" (влево), "mirror" (зеркально) или пусто.
    #[serde(default)]
    pub rotate: Option<String>,
}

/// Фильтр ffmpeg для поворота. None: такого поворота нет.
fn rotate_filter(rotate: &str) -> Option<&'static str> {
    match rotate {
        "180" => Some("hflip,vflip"),
        "cw" => Some("transpose=clock"),
        "ccw" => Some("transpose=cclock"),
        "mirror" => Some("hflip"),
        _ => None,
    }
}

/// Что получится после обработки.
pub struct Output {
    pub ext: &'static str,
    pub mime: &'static str,
    pub audio_only: bool,
}

/// Проверяет одно «с … по …». Ноль и пусто — «с начала» / «до конца».
fn check_range(start: Option<f64>, end: Option<f64>) -> Result<(Option<f64>, Option<f64>), &'static str> {
    let start = start.filter(|s| *s > 0.0);
    let end = end.filter(|e| *e > 0.0);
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
    Ok((start, end))
}

impl Edit {
    /// Проверяет значения. Пустая обработка (ничего не выбрано) — None.
    pub fn validated(self) -> Result<Option<Edit>, &'static str> {
        let (mut start, mut end) = check_range(self.start, self.end)?;
        let mut segments = match self.segments {
            Some(list) if list.len() > MAX_SEGMENTS => return Err("Слишком много фрагментов: не больше 20."),
            Some(list) => list
                .into_iter()
                .map(|g| check_range(g.start, g.end).map(|(start, end)| Segment { start, end }))
                .collect::<Result<Vec<_>, _>>()?,
            None => Vec::new(),
        };
        // Из пустых строк фрагментов ничего не вырезается.
        segments.retain(|g| g.start.is_some() || g.end.is_some());
        let total: f64 = segments.iter().map(|g| g.end.unwrap_or(0.0) - g.start.unwrap_or(0.0)).sum();
        if total > MAX_FRAGMENT {
            return Err("Фрагменты вместе длиннее 3 часов.");
        }
        // Один фрагмент — обычная обрезка.
        if segments.len() == 1 {
            start = segments[0].start;
            end = segments[0].end;
            segments.clear();
        } else if !segments.is_empty() {
            start = None;
            end = None;
        }
        let segments = if segments.is_empty() { None } else { Some(segments) };
        let format = self.format.filter(|f| !f.is_empty() && f != "none");
        if let Some(f) = &format {
            if !matches!(f.as_str(), "mp3_320" | "mp3_128" | "m4a" | "compress") {
                return Err("Неизвестный формат.");
            }
        }
        let rotate = self.rotate.filter(|r| !r.is_empty());
        if rotate.as_deref().map_or(false, |r| rotate_filter(r).is_none()) {
            return Err("Неизвестный поворот.");
        }
        if start.is_none() && end.is_none() && format.is_none() && segments.is_none() && rotate.is_none() {
            return Ok(None);
        }
        Ok(Some(Edit { start, end, format, segments, rotate }))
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

    /// Фильтр масштаба (если нужен) и кодеки для результата.
    fn codecs(&self, audio_only: bool) -> (Option<&'static str>, &'static [&'static str]) {
        match self.format.as_deref() {
            Some("mp3_320") => (None, &["-c:a", "libmp3lame", "-b:a", "320k"]),
            Some("mp3_128") => (None, &["-c:a", "libmp3lame", "-b:a", "128k"]),
            Some("m4a") => (None, &["-c:a", "aac", "-b:a", "192k"]),
            // Не больше 720p, H.264 и AAC: так файл открывается везде и весит в разы меньше.
            Some("compress") if !audio_only => (
                Some("scale=-2:'min(720,ih)'"),
                &["-c:v", "libx264", "-preset", "veryfast", "-crf", "28", "-pix_fmt", "yuv420p",
                  "-c:a", "aac", "-b:a", "96k", "-movflags", "+faststart"],
            ),
            Some("compress") => (None, &["-c:a", "aac", "-b:a", "96k"]),
            // Только фрагмент: перекодируем, чтобы он начинался точно с выбранной секунды.
            _ if audio_only => (None, &["-c:a", "aac", "-b:a", "192k"]),
            // Только поворот: видео остаётся целиком, поэтому сжимаем чуть сильнее, чтобы длинная запись не разрослась.
            _ if self.start.is_none() && self.end.is_none() && self.segments.is_none() => (
                None,
                &["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p",
                  "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"],
            ),
            _ => (None, &["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
                          "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart"]),
        }
    }

    /// Фильтры картинки: сначала поворот, потом масштаб (он считается уже от повёрнутого кадра).
    fn video_filter(&self, scale: Option<&str>) -> Option<String> {
        let rotate = self.rotate.as_deref().and_then(rotate_filter);
        let filters: Vec<&str> = rotate.into_iter().chain(scale).collect();
        (!filters.is_empty()).then(|| filters.join(","))
    }

    /// Аргументы ffmpeg после входного файла.
    fn args(&self, audio_only: bool) -> Vec<String> {
        let mut a: Vec<String> = Vec::new();
        if let Some(e) = self.end {
            a.extend(["-t".into(), format!("{:.3}", e - self.start.unwrap_or(0.0))]);
        }
        if self.output(audio_only).audio_only {
            a.push("-vn".into());
        }
        let (vf, codecs) = self.codecs(audio_only);
        if let Some(vf) = self.video_filter(vf).filter(|_| !self.output(audio_only).audio_only) {
            a.extend(["-vf".into(), vf]);
        }
        a.extend(codecs.iter().map(|x| x.to_string()));
        a
    }

    /// Монтаж: каждый фрагмент — отдельный вход того же файла (с быстрой перемоткой),
    /// потом фильтр concat склеивает их по порядку. `has_audio` — есть ли в файле звук.
    fn montage_args(&self, input: &Path, audio_only: bool, has_audio: bool) -> Vec<std::ffi::OsString> {
        let segments = self.segments.as_deref().unwrap_or_default();
        let mut a: Vec<std::ffi::OsString> = Vec::new();
        for g in segments {
            if let Some(s) = g.start {
                a.extend(["-ss".into(), format!("{s:.3}").into()]);
            }
            if let Some(e) = g.end {
                a.extend(["-t".into(), format!("{:.3}", e - g.start.unwrap_or(0.0)).into()]);
            }
            a.extend(["-i".into(), input.as_os_str().to_owned()]);
        }
        let video = !self.output(audio_only).audio_only;
        let audio = has_audio || !video;
        let (vf, codecs) = self.codecs(audio_only);
        let vf = self.video_filter(vf);
        a.extend(["-filter_complex".into(), concat_graph(segments.len(), video, audio, vf.as_deref()).into()]);
        if video {
            a.extend(["-map".into(), "[v]".into()]);
        }
        if audio {
            a.extend(["-map".into(), "[a]".into()]);
        }
        a.extend(codecs.iter().map(|x| x.into()));
        a
    }
}

/// Граф ffmpeg, который склеивает входы 0..n по порядку в [v] и [a].
fn concat_graph(n: usize, video: bool, audio: bool, vf: Option<&str>) -> String {
    let mut g = String::new();
    for i in 0..n {
        if video {
            g.push_str(&format!("[{i}:v:0]"));
        }
        if audio {
            g.push_str(&format!("[{i}:a:0]"));
        }
    }
    let vout = if vf.is_some() { "[vc]" } else { "[v]" };
    g.push_str(&format!(
        "concat=n={n}:v={}:a={}{}{}",
        video as u8,
        audio as u8,
        if video { vout } else { "" },
        if audio { "[a]" } else { "" }
    ));
    if let (true, Some(vf)) = (video, vf) {
        g.push_str(&format!(";[vc]{vf}[v]"));
    }
    g
}

/// Есть ли в файле звуковая дорожка (ffmpeg печатает список дорожек).
async fn has_audio(input: &Path) -> bool {
    let out = tokio::process::Command::new(super::merge::ffmpeg_path())
        .arg("-hide_banner")
        .arg("-i")
        .arg(input)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await;
    // Без выходного файла ffmpeg завершается с ошибкой, но дорожки уже перечислены.
    out.map(|o| String::from_utf8_lossy(&o.stderr).contains("Audio:")).unwrap_or(true)
}

/// Имя файла с новым расширением.
pub fn rename(filename: &str, ext: &str) -> String {
    let base = filename.rsplit_once('.').map(|(b, _)| b).unwrap_or(filename);
    format!("{base}.{ext}")
}

/// Запускает ffmpeg. В `progress` пишет, сколько миллисекунд уже обработано.
pub async fn run(input: &Path, output: &Path, edit: &Edit, audio_only: bool, progress: Arc<AtomicU64>) -> Result<(), String> {
    let mut cmd = tokio::process::Command::new(super::merge::ffmpeg_path());
    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-nostats", "-progress", "pipe:1"]);
    if edit.segments.is_some() {
        let audio = audio_only || has_audio(input).await;
        cmd.args(edit.montage_args(input, audio_only, audio));
    } else {
        cmd.args(edit.input_args()).arg("-i").arg(input).args(edit.args(audio_only));
    }
    cmd.arg(output)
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
        Edit { start, end, format: format.map(str::to_string), segments: None, rotate: None }
    }

    fn seg(start: f64, end: f64) -> Segment {
        Segment { start: Some(start), end: Some(end) }
    }

    fn montage(segs: Vec<Segment>, format: Option<&str>) -> Edit {
        Edit { segments: Some(segs), ..e(None, None, format) }
    }

    #[test]
    fn validates_montage() {
        // Два фрагмента остаются монтажом.
        let m = montage(vec![seg(1.0, 2.0), seg(5.0, 6.0)], None).validated().unwrap().unwrap();
        assert_eq!(m.segments.as_ref().unwrap().len(), 2);
        assert_eq!(m.start, None);
        // Один фрагмент — обычная обрезка.
        let one = montage(vec![seg(3.0, 4.0), Segment { start: None, end: None }], None).validated().unwrap().unwrap();
        assert_eq!((one.start, one.end, one.segments), (Some(3.0), Some(4.0), None));
        // Пустые строки — ничего не выбрано.
        assert_eq!(montage(vec![Segment { start: None, end: None }], None).validated(), Ok(None));
        assert!(montage(vec![seg(1.0, 2.0), seg(6.0, 5.0)], None).validated().is_err());
        assert!(montage(vec![seg(1.0, 2.0); MAX_SEGMENTS + 1], None).validated().is_err());
        assert!(montage(vec![seg(0.0, 7200.0), seg(7200.0, 14400.0)], None).validated().is_err());
    }

    #[test]
    fn concat_graphs() {
        assert_eq!(concat_graph(2, true, true, None), "[0:v:0][0:a:0][1:v:0][1:a:0]concat=n=2:v=1:a=1[v][a]");
        assert_eq!(concat_graph(2, false, true, None), "[0:a:0][1:a:0]concat=n=2:v=0:a=1[a]");
        assert_eq!(concat_graph(2, true, false, None), "[0:v:0][1:v:0]concat=n=2:v=1:a=0[v]");
        assert_eq!(
            concat_graph(2, true, true, Some("scale=-2:'min(720,ih)'")),
            "[0:v:0][0:a:0][1:v:0][1:a:0]concat=n=2:v=1:a=1[vc][a];[vc]scale=-2:'min(720,ih)'[v]"
        );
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

    fn turn(rotate: &str, edit: Edit) -> Edit {
        Edit { rotate: Some(rotate.into()), ..edit }
    }

    #[test]
    fn rotates() {
        assert_eq!(turn("", e(None, None, None)).validated(), Ok(None));
        assert!(turn("45", e(None, None, None)).validated().is_err());
        assert!(turn("180", e(None, None, None)).validated().unwrap().is_some());
        let args = turn("cw", e(None, None, Some("compress"))).args(false).join(" ");
        assert!(args.contains("-vf transpose=clock,scale=-2:'min(720,ih)'"), "{args}");
        // У звука картинки нет, поворачивать нечего.
        assert!(!turn("180", e(None, None, Some("mp3_128"))).args(false).contains(&"-vf".to_string()));
        assert!(!turn("180", e(None, None, None)).args(true).contains(&"-vf".to_string()));
    }

    /// Первый кадр в серых точках 16×16.
    fn frame(path: &Path) -> Vec<u8> {
        std::process::Command::new(crate::routes::merge::ffmpeg_path())
            .args(["-loglevel", "error", "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-vf", "scale=16:16,format=gray", "-f", "rawvideo", "-"])
            .output()
            .unwrap()
            .stdout
    }

    /// Светлый левый верхний угол должен оказаться там, куда его повернули.
    #[tokio::test]
    async fn turns_picture_with_ffmpeg() {
        if !crate::routes::merge::ffmpeg_available().await {
            return;
        }
        let dir = std::env::temp_dir().join(format!("aiyru-turn-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("in.mp4");
        let made = std::process::Command::new(crate::routes::merge::ffmpeg_path())
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i",
                   "color=black:size=160x120:rate=10:duration=2,drawbox=x=0:y=0:w=80:h=60:color=white:t=fill", "-c:v", "libx264"])
            .arg(&src)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if made {
            let two = montage(vec![seg(0.0, 1.0), seg(1.0, 2.0)], None);
            // (поворот, где светлый угол: x, y)
            for (edit, x, y) in [
                (turn("180", e(None, None, None)), 12, 12),
                (turn("cw", e(None, None, None)), 12, 4),
                (turn("ccw", e(None, None, None)), 4, 12),
                (turn("mirror", e(None, None, None)), 12, 4),
                (turn("180", two), 12, 12),
            ] {
                let dst = dir.join("out.mp4");
                run(&src, &dst, &edit, false, Arc::new(AtomicU64::new(0))).await.unwrap();
                let f = frame(&dst);
                assert_eq!(f.len(), 256);
                for (cx, cy) in [(4, 4), (12, 4), (4, 12), (12, 12)] {
                    assert_eq!(f[cy * 16 + cx] > 128, (cx, cy) == (x, y), "{edit:?} угол {cx},{cy}");
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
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
                (montage(vec![seg(0.5, 1.5), seg(3.0, 4.0)], None), false),
                (montage(vec![seg(0.5, 1.5), seg(2.0, 3.0)], Some("compress")), false),
                (montage(vec![seg(0.5, 1.5), seg(2.0, 3.0)], Some("mp3_128")), true),
            ] {
                let out = edit.output(false);
                assert_eq!(out.audio_only, audio);
                let dst = dir.join(format!("out.{}", out.ext));
                let progress = Arc::new(AtomicU64::new(0));
                run(&src, &dst, &edit, false, progress.clone()).await.unwrap();
                assert!(std::fs::metadata(&dst).unwrap().len() > 1000, "{edit:?}");
                assert!(progress.load(Ordering::Relaxed) > 0);
                if edit.segments.is_some() {
                    // Два фрагмента по секунде — около двух секунд.
                    let ms = progress.load(Ordering::Relaxed);
                    assert!((1700..=2400).contains(&ms), "{edit:?}: {ms} мс");
                }
            }
            // Видео без звука тоже склеивается.
            let mute = dir.join("mute.mp4");
            let made = std::process::Command::new(crate::routes::merge::ffmpeg_path())
                .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=3:size=160x120:rate=10", "-c:v", "libx264"])
                .arg(&mute)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if made {
                assert!(!has_audio(&mute).await);
                assert!(has_audio(&src).await);
                let dst = dir.join("mute-out.mp4");
                let edit = montage(vec![seg(0.0, 1.0), seg(2.0, 3.0)], None);
                run(&mute, &dst, &edit, false, Arc::new(AtomicU64::new(0))).await.unwrap();
                assert!(std::fs::metadata(&dst).unwrap().len() > 1000);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
