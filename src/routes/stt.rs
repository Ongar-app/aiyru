//! Текст из любого видео (Премиум): распознавание речи faster-whisper прямо на сервере.
//! Нужно, когда у видео нет субтитров: TikTok, Instagram, VK, свои записи.
//!
//! install.sh ставит faster-whisper в piper-venv/ и модель в whisper/kk-turbo:
//! Whisper Large-v3 Turbo, дообученная на казахской речи (на FLEURS ошибок в словах
//! 7,5% против 74% у прежней small; русский тоже распознаёт лучше, 7% против 11%).
//! Пока новая модель не скачана, работает прежняя whisper/small.
//! Пути и модель можно поменять: PIPER_PYTHON, STT_SCRIPT, WHISPER_MODEL.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};

use super::subtitles::Cue;

/// Самая длинная запись, секунды: на 4 ядрах распознавание идёт примерно в реальном времени.
const MAX_SECONDS: u64 = 2 * 3600;

fn env_path(name: &str, default: &str) -> PathBuf {
    std::env::var(name).map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(default))
}
fn python() -> PathBuf {
    env_path("PIPER_PYTHON", "piper-venv/bin/python")
}
fn script() -> PathBuf {
    env_path("STT_SCRIPT", "deploy/stt.py")
}
fn model() -> PathBuf {
    if let Ok(m) = std::env::var("WHISPER_MODEL") {
        return PathBuf::from(m);
    }
    let kk = PathBuf::from("whisper/kk-turbo");
    if kk.join("model.bin").exists() {
        kk
    } else {
        PathBuf::from("whisper/small")
    }
}

/// Установлено ли распознавание речи на этом сервере.
pub fn available() -> bool {
    python().exists() && script().exists() && model().join("model.bin").exists()
}

/// Язык речи: пусто — определить самому.
pub fn valid_lang(l: &str) -> bool {
    (2..=3).contains(&l.len()) && l.chars().all(|c| c.is_ascii_lowercase())
}

/// Распознаёт речь в файле. В `progress` пишет, до какой миллисекунды дошло.
pub async fn transcribe(input: &Path, dir: &Path, lang: Option<&str>, progress: Arc<AtomicU64>) -> Result<Vec<Cue>, String> {
    transcribe_lang(input, dir, lang, progress).await.map(|(cues, _)| cues)
}

/// То же, и язык речи: заданный или тот, что определил распознаватель.
pub async fn transcribe_lang(input: &Path, dir: &Path, lang: Option<&str>, progress: Arc<AtomicU64>) -> Result<(Vec<Cue>, Option<String>), String> {
    if !available() {
        return Err("распознавание речи не установлено на сервере".into());
    }
    // Звук 16 кГц моно float32: так Python не нужен свой декодер.
    let audio = dir.join("audio.f32");
    let out = tokio::process::Command::new(super::merge::ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(input)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "f32le"])
        .arg(&audio)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("ffmpeg не запускается: {e}"))?;
    if !out.status.success() {
        return Err("в файле нет звука".into());
    }
    let seconds = std::fs::metadata(&audio).map(|m| m.len() / 4 / 16000).unwrap_or(0);
    if seconds == 0 {
        let _ = tokio::fs::remove_file(&audio).await;
        return Err("в файле нет звука".into());
    }
    if seconds > MAX_SECONDS {
        let _ = tokio::fs::remove_file(&audio).await;
        return Err("запись длиннее 2 часов: выберите фрагмент".into());
    }

    let job = serde_json::json!({ "model": model(), "audio": audio, "lang": lang });
    let mut child = tokio::process::Command::new(python())
        .arg("-I")
        .arg(script())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("распознавание не запускается: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin.write_all(job.to_string().as_bytes()).await.map_err(|e| e.to_string())?;
    }
    let stdout = child.stdout.take();
    let read = async {
        let mut cues = Vec::new();
        let mut found = None;
        if let Some(out) = stdout {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(c) = parse_line(&line) {
                    progress.store(c.end_ms, Ordering::Relaxed);
                    cues.push(c);
                } else if found.is_none() {
                    found = parse_lang(&line);
                }
            }
        }
        (cues, found)
    };
    let ((cues, found), out) = tokio::join!(read, child.wait_with_output());
    let _ = tokio::fs::remove_file(&audio).await;
    let out = out.map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        tracing::warn!("распознавание речи: {}", err.chars().rev().take(600).collect::<String>().chars().rev().collect::<String>());
        return Err("распознавание речи не удалось".into());
    }
    if cues.is_empty() {
        return Err("речь не найдена".into());
    }
    let found = by_letters(&cues, found.as_deref()).or(found);
    Ok((cues, lang.map(str::to_string).or(found)))
}

/// Казахская модель часто называет язык неверно (казахскую речь — en),
/// поэтому язык кириллического текста узнаём по буквам: ә, ғ, қ, ң, ө, ұ, ү, һ
/// есть только в казахском; кириллица без них — русский. Другие кириллические
/// языки (украинский, киргизский…) модель называет сама, их не трогаем.
fn by_letters(cues: &[Cue], found: Option<&str>) -> Option<String> {
    const OTHER: [&str; 11] = ["uk", "be", "bg", "sr", "mk", "ky", "uz", "tg", "mn", "tt", "ba"];
    if found.is_some_and(|f| OTHER.contains(&f)) {
        return None;
    }
    let (mut letters, mut cyr, mut kk) = (0usize, 0usize, 0usize);
    for ch in cues.iter().flat_map(|c| c.text.chars()).filter(|c| c.is_alphabetic()) {
        letters += 1;
        if ('\u{0400}'..='\u{04FF}').contains(&ch) {
            cyr += 1;
            if "әғқңөұүһӘҒҚҢӨҰҮҺ".contains(ch) {
                kk += 1;
            }
        }
    }
    if letters == 0 || cyr * 2 < letters {
        return None;
    }
    // В казахском тексте такие буквы — примерно каждая десятая; 1% отсекает случайные.
    Some(if kk * 100 >= cyr { "kk" } else { "ru" }.to_string())
}

/// Первая строка помощника: {"lang": "kk"}.
fn parse_lang(line: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    v.get("lang")?.as_str().filter(|l| valid_lang(l)).map(str::to_string)
}

/// Строка помощника: {"s": 1.2, "e": 3.4, "t": "текст"}.
fn parse_line(line: &str) -> Option<Cue> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let text = v.get("t")?.as_str()?.trim().to_string();
    if text.is_empty() {
        return None;
    }
    let ms = |k: &str| v.get(k).and_then(|x| x.as_f64()).map(|s| (s.max(0.0) * 1000.0) as u64);
    let start_ms = ms("s")?;
    let end_ms = ms("e").unwrap_or(start_ms + 2000).max(start_ms + 300);
    Some(Cue { start_ms, end_ms, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_helper_lines() {
        assert_eq!(parse_line(r#"{"s": 1.25, "e": 3.5, "t": " Сәлем "}"#), Some(Cue { start_ms: 1250, end_ms: 3500, text: "Сәлем".into() }));
        assert_eq!(parse_line(r#"{"lang": "kk"}"#), None);
        assert_eq!(parse_lang(r#"{"lang": "kk"}"#), Some("kk".into()));
        let cue = |t: &str| Cue { start_ms: 0, end_ms: 1, text: t.into() };
        assert_eq!(by_letters(&[cue("тағамдарында негізінен нан көкөністер және ет")], Some("en")), Some("kk".into()));
        assert_eq!(by_letters(&[cue("сафари это вероятно самая большая приманка")], Some("ru")), Some("ru".into()));
        assert_eq!(by_letters(&[cue("hello world")], Some("en")), None);
        assert_eq!(by_letters(&[cue("сафари це, мабуть, найбільша приманка")], Some("uk")), None);
        assert_eq!(parse_lang(r#"{"s": 1, "t": "x"}"#), None);
        assert_eq!(parse_line("мусор"), None);
        assert!(valid_lang("kk") && !valid_lang("KK") && !valid_lang("k"));
    }

    /// Настоящий faster-whisper: проверяется, только если он установлен.
    #[tokio::test]
    async fn transcribes_speech() {
        if !available() || !super::super::dub::available().contains(&"ru_f") {
            return;
        }
        let dir = std::env::temp_dir().join(format!("aiyru-test-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let cues = [Cue { start_ms: 0, end_ms: 4000, text: "Добрый день. Сегодня мы скачаем видео.".into() }];
        let wav = super::super::dub::make_track(&cues, "ru_f", &dir).await.unwrap();
        let got = transcribe(&wav, &dir, None, Arc::new(AtomicU64::new(0))).await.unwrap();
        let text: String = got.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
        assert!(text.contains("добрый день") && text.contains("видео"), "{text}");
        assert!(!dir.join("audio.f32").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
