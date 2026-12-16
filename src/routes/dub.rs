//! Озвучка перевода (Премиум): субтитры (в том числе переведённые YouTube
//! на казахский или русский) читаются голосом Piper и кладутся поверх видео,
//! а оригинальный звук приглушается, пока звучит голос.
//!
//! Piper работает на самом сервере и бесплатен. install.sh ставит его в
//! piper-venv/ и скачивает голоса в voices/. Пути можно поменять:
//! PIPER_PYTHON, PIPER_VOICES, PIPER_SCRIPT.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::subtitles::Cue;

/// Самое большое число фраз в одной озвучке (примерно 1,5–2 часа речи).
const MAX_PHRASES: usize = 2500;
/// Фраза склеивается из строк субтитров, пока пауза между ними короче этого.
const JOIN_GAP_MS: u64 = 700;
/// …и пока фраза не длиннее стольких символов.
const JOIN_MAX_CHARS: usize = 220;
/// Голос не ускоряется сильнее этого: дальше речь трудно понять.
const MIN_LENGTH_SCALE: f32 = 0.72;

struct VoiceFile {
    id: &'static str,
    file: &'static str,
    speaker: Option<u32>,
}

/// Голоса: язык_пол. Казахские — из многоголосой модели ISSAI (KazakhTTS).
const VOICES: &[VoiceFile] = &[
    VoiceFile { id: "kk_f", file: "kk_KZ-issai-high.onnx", speaker: Some(3) },
    VoiceFile { id: "kk_m", file: "kk_KZ-issai-high.onnx", speaker: Some(1) },
    VoiceFile { id: "ru_f", file: "ru_RU-irina-medium.onnx", speaker: None },
    VoiceFile { id: "ru_m", file: "ru_RU-dmitri-medium.onnx", speaker: None },
];

fn env_path(name: &str, default: &str) -> PathBuf {
    std::env::var(name).map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(default))
}
fn python() -> PathBuf {
    env_path("PIPER_PYTHON", "piper-venv/bin/python")
}
fn script() -> PathBuf {
    env_path("PIPER_SCRIPT", "deploy/tts.py")
}
fn voices_dir() -> PathBuf {
    env_path("PIPER_VOICES", "voices")
}

fn voice(id: &str) -> Option<&'static VoiceFile> {
    VOICES.iter().find(|v| v.id == id)
}

pub fn known(id: &str) -> bool {
    voice(id).is_some()
}

/// Какие голоса установлены на этом сервере (для страницы).
pub fn available() -> Vec<&'static str> {
    if !python().exists() || !script().exists() {
        return Vec::new();
    }
    let dir = voices_dir();
    VOICES.iter().filter(|v| dir.join(v.file).exists()).map(|v| v.id).collect()
}

#[derive(Debug, Clone, PartialEq)]
struct Phrase {
    start_ms: u64,
    end_ms: u64,
    text: String,
}

/// Склеивает короткие строки субтитров во фразы: так голос звучит естественнее.
fn phrases(cues: &[Cue]) -> Vec<Phrase> {
    let mut out: Vec<Phrase> = Vec::new();
    for c in cues {
        let text = c.text.split_whitespace().collect::<Vec<_>>().join(" ");
        // Пометки вроде [Музыка] или [Аплодисменты] не читаем.
        let text = strip_brackets(&text);
        if text.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            let ends_sentence = last.text.ends_with(['.', '!', '?', '…']);
            if !ends_sentence && c.start_ms <= last.end_ms + JOIN_GAP_MS && last.text.chars().count() + text.chars().count() < JOIN_MAX_CHARS {
                last.text.push(' ');
                last.text.push_str(&text);
                last.end_ms = last.end_ms.max(c.end_ms);
                continue;
            }
        }
        out.push(Phrase { start_ms: c.start_ms, end_ms: c.end_ms, text });
    }
    out
}

fn strip_brackets(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in s.chars() {
        match ch {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Простой WAV (PCM 16 бит), как его пишет Piper.
struct Wav {
    rate: u32,
    channels: u16,
    samples: Vec<i16>,
}

fn read_wav(path: &Path) -> Result<Wav, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() < 12 || &buf[0..4] != b"RIFF" || &buf[8..12] != b"WAVE" {
        return Err("не WAV".into());
    }
    let (mut rate, mut channels, mut bits) = (0u32, 0u16, 0u16);
    let mut pos = 12;
    while pos + 8 <= buf.len() {
        let id = &buf[pos..pos + 4];
        let size = u32::from_le_bytes([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]]) as usize;
        let body = pos + 8;
        let end = (body + size).min(buf.len());
        if id == b"fmt " && size >= 16 {
            channels = u16::from_le_bytes([buf[body + 2], buf[body + 3]]);
            rate = u32::from_le_bytes([buf[body + 4], buf[body + 5], buf[body + 6], buf[body + 7]]);
            bits = u16::from_le_bytes([buf[body + 14], buf[body + 15]]);
        } else if id == b"data" {
            if bits != 16 || rate == 0 || channels == 0 {
                return Err("неожиданный формат WAV".into());
            }
            let samples = buf[body..end].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            return Ok(Wav { rate, channels, samples });
        }
        pos = body + size + (size & 1);
    }
    Err("в WAV нет звука".into())
}

/// Пишет WAV по кусочкам: длинная дорожка не держится в памяти целиком.
struct WavWriter {
    f: std::io::BufWriter<std::fs::File>,
    written: u64,
}

impl WavWriter {
    fn create(path: &Path, rate: u32, channels: u16) -> std::io::Result<Self> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
        let block = channels * 2;
        f.write_all(b"RIFF\0\0\0\0WAVEfmt ")?;
        f.write_all(&16u32.to_le_bytes())?;
        f.write_all(&1u16.to_le_bytes())?;
        f.write_all(&channels.to_le_bytes())?;
        f.write_all(&rate.to_le_bytes())?;
        f.write_all(&(rate * block as u32).to_le_bytes())?;
        f.write_all(&block.to_le_bytes())?;
        f.write_all(&16u16.to_le_bytes())?;
        f.write_all(b"data\0\0\0\0")?;
        Ok(WavWriter { f, written: 0 })
    }
    fn silence(&mut self, samples: u64) -> std::io::Result<()> {
        let zeros = [0u8; 8192];
        let mut left = samples * 2;
        while left > 0 {
            let n = left.min(zeros.len() as u64) as usize;
            self.f.write_all(&zeros[..n])?;
            left -= n as u64;
        }
        self.written += samples;
        Ok(())
    }
    fn samples(&mut self, s: &[i16]) -> std::io::Result<()> {
        for x in s {
            self.f.write_all(&x.to_le_bytes())?;
        }
        self.written += s.len() as u64;
        Ok(())
    }
    fn finish(self) -> std::io::Result<()> {
        let data = (self.written * 2) as u32;
        let mut f = self.f.into_inner().map_err(|e| e.into_error())?;
        f.seek(SeekFrom::Start(4))?;
        f.write_all(&(36 + data).to_le_bytes())?;
        f.seek(SeekFrom::Start(40))?;
        f.write_all(&data.to_le_bytes())?;
        f.flush()
    }
}

/// Озвучивает фразы одним запуском Piper (модель грузится один раз).
async fn synthesize(v: &VoiceFile, items: &[(String, PathBuf, f32)]) -> Result<(), String> {
    let job = serde_json::json!({
        "model": voices_dir().join(v.file),
        "speaker": v.speaker,
        "items": items.iter().map(|(text, file, scale)| serde_json::json!({ "text": text, "file": file, "length_scale": scale })).collect::<Vec<_>>(),
    });
    let mut child = tokio::process::Command::new(python())
        .arg("-I")
        .arg(script())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Piper не запускается: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin.write_all(job.to_string().as_bytes()).await.map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().await.map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("Piper: {}", String::from_utf8_lossy(&out.stderr).chars().rev().take(400).collect::<String>().chars().rev().collect::<String>()))
    }
}

/// Делает дорожку озвучки `dir/dub.wav` по субтитрам (уже на времени готового файла).
pub async fn make_track(cues: &[Cue], voice_id: &str, dir: &Path) -> Result<PathBuf, String> {
    let list = phrases(cues);
    if list.is_empty() {
        return Err("нет текста для озвучки".into());
    }
    if list.len() > MAX_PHRASES {
        return Err("видео слишком длинное для озвучки: выберите фрагмент".into());
    }
    render_phrases(&list, voice_id, dir, "dub.wav").await
}

/// Дорожка из готовых реплик (время начала в мс, текст): каждая звучит со своего места,
/// реплики не склеиваются. Если реплика не успевает до следующей, голос говорит быстрее.
pub async fn make_lines(lines: &[(u64, String)], voice_id: &str, dir: &Path, name: &str) -> Result<PathBuf, String> {
    let mut list: Vec<Phrase> = lines
        .iter()
        .map(|(at, text)| Phrase { start_ms: *at, end_ms: at + 60_000, text: text.split_whitespace().collect::<Vec<_>>().join(" ") })
        .filter(|p| !p.text.is_empty())
        .collect();
    list.sort_by_key(|p| p.start_ms);
    if list.is_empty() {
        return Err("нет текста для озвучки".into());
    }
    render_phrases(&list, voice_id, dir, name).await
}

async fn render_phrases(list: &[Phrase], voice_id: &str, dir: &Path, name: &str) -> Result<PathBuf, String> {
    let v = voice(voice_id).ok_or("неизвестный голос")?;
    if !available().contains(&voice_id) {
        return Err("озвучка не установлена на сервере".into());
    }
    let tts = dir.join(format!("tts-{}", name.trim_end_matches(".wav")));
    tokio::fs::create_dir_all(&tts).await.map_err(|e| e.to_string())?;
    let file = |i: usize| tts.join(format!("{i:05}.wav"));
    let items: Vec<(String, PathBuf, f32)> = list.iter().enumerate().map(|(i, p)| (p.text.clone(), file(i), 1.0)).collect();
    synthesize(v, &items).await?;

    // Сколько времени есть у фразы: до начала следующей.
    let window = |i: usize| -> u64 {
        let p = &list[i];
        match list.get(i + 1) {
            Some(n) => n.start_ms.saturating_sub(p.start_ms).max(300),
            None => (p.end_ms - p.start_ms) + 1500,
        }
    };
    // Не влезает — говорим быстрее (второй проход только для таких фраз).
    let mut redo = Vec::new();
    for i in 0..list.len() {
        let w = read_wav(&file(i))?;
        let ms = w.samples.len() as u64 * 1000 / (w.rate as u64 * w.channels as u64);
        if ms > window(i) * 105 / 100 {
            let scale = (window(i) as f32 / ms as f32).max(MIN_LENGTH_SCALE);
            redo.push((list[i].text.clone(), file(i), scale));
        }
    }
    if !redo.is_empty() {
        synthesize(v, &redo).await?;
    }

    // Собираем одну дорожку: каждая фраза со своего времени, без наложений.
    let out = dir.join(name);
    let first = read_wav(&file(0))?;
    let (rate, channels) = (first.rate, first.channels);
    let per_ms = |ms: u64| ms * rate as u64 * channels as u64 / 1000;
    let mut w = WavWriter::create(&out, rate, channels).map_err(|e| e.to_string())?;
    for (i, p) in list.iter().enumerate() {
        let wav = read_wav(&file(i))?;
        let at = per_ms(p.start_ms);
        if at > w.written {
            w.silence(at - w.written).map_err(|e| e.to_string())?;
        }
        w.samples(&wav.samples).map_err(|e| e.to_string())?;
    }
    w.finish().map_err(|e| e.to_string())?;
    let _ = tokio::fs::remove_dir_all(&tts).await;
    Ok(out)
}

/// Аргументы ffmpeg: видео копируется, голос поверх приглушённого оригинала.
/// Входы: 0 — видео, 1 — dub.wav.
pub fn mix_args() -> Vec<String> {
    let graph = "[1:a]aresample=48000,aformat=channel_layouts=stereo,asplit=2[d1][d2];\
                 [0:a]aresample=48000,aformat=channel_layouts=stereo[o];\
                 [o][d1]sidechaincompress=threshold=0.012:ratio=12:attack=20:release=450:makeup=1[bg];\
                 [bg]volume=0.8[bgq];[bgq][d2]amix=inputs=2:duration=first:normalize=0[a]";
    ["-filter_complex", graph, "-map", "0:v:0", "-map", "[a]", "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: u64, e: u64, t: &str) -> Cue {
        Cue { start_ms: s, end_ms: e, text: t.into() }
    }

    #[test]
    fn joins_short_lines_into_phrases() {
        let p = phrases(&[c(0, 1000, "бүгін біз"), c(1200, 2000, "жаңа бейнені"), c(2100, 2500, "көреміз."), c(2600, 3000, "[Музыка]"), c(5000, 6000, "Келесі")]);
        assert_eq!(p, vec![
            Phrase { start_ms: 0, end_ms: 2500, text: "бүгін біз жаңа бейнені көреміз.".into() },
            Phrase { start_ms: 5000, end_ms: 6000, text: "Келесі".into() },
        ]);
        assert_eq!(strip_brackets("a [x [y]] b"), "a b");
    }

    #[test]
    fn writes_and_reads_wav() {
        let dir = std::env::temp_dir().join(format!("aiyru-test-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("x.wav");
        let mut w = WavWriter::create(&p, 22050, 1).unwrap();
        w.silence(100).unwrap();
        w.samples(&[1, -2, 3]).unwrap();
        w.finish().unwrap();
        let r = read_wav(&p).unwrap();
        assert_eq!((r.rate, r.channels, r.samples.len()), (22050, 1, 103));
        assert_eq!(&r.samples[100..], &[1, -2, 3]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Настоящий Piper: проверяется, только если он установлен (PIPER_PYTHON, PIPER_VOICES).
    #[tokio::test]
    async fn dubs_with_piper() {
        if !available().contains(&"kk_f") || !crate::routes::merge::ffmpeg_available().await {
            return;
        }
        let dir = std::env::temp_dir().join(format!("aiyru-test-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let cues = [c(500, 2500, "Сәлеметсіз бе!"), c(3000, 3800, "Бұл өте ұзын сөйлем, ол бұл уақытқа сыймайды.")];
        let track = make_track(&cues, "kk_f", &dir).await.unwrap();
        let wav = read_wav(&track).unwrap();
        let ms = wav.samples.len() as u64 * 1000 / wav.rate as u64;
        assert!(ms > 3000 && ms < 9000, "{ms}");
        assert!(!dir.join("tts-dub").exists());
        // Голос поверх видео со звуком.
        let src = dir.join("in.mp4");
        let ok = std::process::Command::new(crate::routes::merge::ffmpeg_path())
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=6:size=320x180:rate=15",
                   "-f", "lavfi", "-i", "sine=duration=6", "-c:v", "libx264", "-c:a", "aac", "-shortest"])
            .arg(&src)
            .status()
            .unwrap();
        assert!(ok.success());
        let out = dir.join("out.mp4");
        let st = std::process::Command::new(crate::routes::merge::ffmpeg_path())
            .args(["-loglevel", "error", "-y", "-i"]).arg(&src).arg("-i").arg(&track)
            .args(mix_args()).arg(&out)
            .status()
            .unwrap();
        assert!(st.success());
        assert!(std::fs::metadata(&out).unwrap().len() > 10_000);
        if std::env::var("AIYRU_KEEP_TEST").is_ok() {
            eprintln!("KEEP {}", out.display());
            return;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
