//! «Сделать из видео» (Премиум): GIF, стикеры для Telegram и WhatsApp,
//! вертикальное видео 9:16 для Reels, Shorts и TikTok, вшитые субтитры,
//! озвучка перевода голосом Piper (см. dub.rs), текст из видео (см. stt.rs).
//!
//! Работает после склейки и обрезки, над тем же файлом во временной папке
//! задания, поэтому на сервере ничего не задерживается.

use serde::Deserialize;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};

use super::{dub, stt, subtitles, translate};

fn yes() -> bool {
    true
}

/// Самый длинный GIF, секунды: дальше файл становится огромным.
const GIF_MAX: f64 = 15.0;
/// Видеостикер Telegram: не длиннее 3 секунд.
const TG_STICKER_MAX: f64 = 2.9;
/// Анимированный стикер WhatsApp: короткий, чтобы уложиться в 500 КБ.
const WA_STICKER_MAX: f64 = 5.0;

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
pub struct Subs {
    /// Ссылка на дорожку субтитров YouTube (как в /subtitles). Пусто для автосубтитров.
    #[serde(default)]
    pub url: String,
    /// Автосубтитры: распознать речь самого видео (своё видео, TikTok, Instagram…).
    #[serde(default)]
    pub auto: bool,
    /// Для автосубтитров: язык речи (kk, ru…). Пусто — определить самому.
    pub lang: Option<String>,
    /// Перевести на этот язык (kk, ru, en…).
    pub tlang: Option<String>,
    /// Вшить в картинку. false — субтитры нужны только для озвучки.
    #[serde(default = "yes")]
    pub burn: bool,
    /// Вид субтитров: "classic" (по умолчанию), "box", "yellow", "big".
    pub style: Option<String>,
    /// Для автосубтитров: ИИ расставит заглавные буквы и знаки препинания.
    #[serde(default)]
    pub fix: bool,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct Effect {
    /// "gif", "sticker_tg", "sticker_wa", "vertical", "vertical_blur",
    /// "transcript" (текст из видео, результат — SRT) или пусто.
    pub kind: Option<String>,
    /// Субтитры: вшить в картинку и/или озвучить.
    pub subs: Option<Subs>,
    /// Озвучить субтитры этим голосом: kk_f, kk_m, ru_f, ru_m.
    pub dub: Option<String>,
    /// Для "transcript": язык речи (kk, ru, en…). Пусто — определить самому.
    pub lang: Option<String>,
}

/// Что получится после обработки.
pub struct Output {
    pub ext: &'static str,
    pub mime: &'static str,
}

impl Effect {
    /// Проверяет значения. Ничего не выбрано — None.
    pub fn validated(self) -> Result<Option<Effect>, &'static str> {
        let kind = self.kind.filter(|k| !k.is_empty() && k != "none");
        if let Some(k) = &kind {
            if !matches!(k.as_str(), "gif" | "sticker_tg" | "sticker_wa" | "vertical" | "vertical_blur" | "transcript") {
                return Err("Неизвестная обработка.");
            }
        }
        let subs = match self.subs {
            Some(s) if !s.url.is_empty() || s.auto => {
                if !s.auto && subtitles::track_url(&s.url).is_none() {
                    return Err("Неверная ссылка на субтитры.");
                }
                let tlang = s.tlang.filter(|l| !l.is_empty());
                if let Some(l) = &tlang {
                    if !(2..=8).contains(&l.len()) || !l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                        return Err("Неверный язык перевода.");
                    }
                    if s.auto && !translate::known_target(l) {
                        return Err("Неверный язык перевода.");
                    }
                }
                let lang = s.lang.filter(|l| !l.is_empty() && s.auto);
                if lang.as_deref().map_or(false, |l| !stt::valid_lang(l)) {
                    return Err("Неверный язык речи.");
                }
                let style = s.style.filter(|x| !x.is_empty() && x != "classic");
                if style.as_deref().map_or(false, |x| !matches!(x, "box" | "yellow" | "big")) {
                    return Err("Неизвестный вид субтитров.");
                }
                let url = if s.auto { String::new() } else { s.url };
                Some(Subs { url, auto: s.auto, lang, tlang, burn: s.burn, style, fix: s.fix && s.auto })
            }
            _ => None,
        };
        if kind.as_deref() == Some("transcript") {
            let lang = self.lang.filter(|l| !l.is_empty());
            if lang.as_deref().map_or(false, |l| !stt::valid_lang(l)) {
                return Err("Неверный язык речи.");
            }
            return Ok(Some(Effect { kind, subs: None, dub: None, lang }));
        }
        let dub = self.dub.filter(|d| !d.is_empty() && d != "none");
        if let Some(d) = &dub {
            if !dub::known(d) {
                return Err("Неизвестный голос.");
            }
            if subs.is_none() {
                return Err("Для озвучки выберите субтитры.");
            }
        }
        // Субтитры, которые не вшиваются и не озвучиваются, не нужны.
        let subs = subs.filter(|s| s.burn || dub.is_some());
        if matches!(kind.as_deref(), Some("sticker_tg" | "sticker_wa")) {
            if subs.as_ref().map_or(false, |s| s.burn) {
                return Err("На стикер субтитры не вшиваются.");
            }
            if dub.is_some() {
                return Err("Стикеры без звука: озвучка к ним не добавляется.");
            }
        }
        if dub.is_some() && kind.as_deref() == Some("gif") {
            return Err("GIF без звука: озвучка к нему не добавляется.");
        }
        if kind.is_none() && subs.is_none() {
            return Ok(None);
        }
        Ok(Some(Effect { kind, subs, dub, lang: None }))
    }

    /// Текст из видео: картинка для него не нужна, хватит звука.
    pub fn is_transcript(&self) -> bool {
        self.kind.as_deref() == Some("transcript")
    }

    pub fn output(&self) -> Output {
        match self.kind.as_deref() {
            Some("gif") => Output { ext: "gif", mime: "image/gif" },
            Some("sticker_tg") => Output { ext: "webm", mime: "video/webm" },
            Some("sticker_wa") => Output { ext: "webp", mime: "image/webp" },
            Some("transcript") => Output { ext: "srt", mime: "application/x-subrip; charset=utf-8" },
            _ => Output { ext: "mp4", mime: "video/mp4" },
        }
    }

    /// Длина результата, если у обработки есть предел.
    fn max_len(&self) -> Option<f64> {
        match self.kind.as_deref() {
            Some("gif") => Some(GIF_MAX),
            Some("sticker_tg") => Some(TG_STICKER_MAX),
            Some("sticker_wa") => Some(WA_STICKER_MAX),
            _ => None,
        }
    }

    /// Фильтр субтитров: файл subs.srt лежит в папке, где запускается ffmpeg.
    fn subs_filter(&self) -> Option<String> {
        self.subs.as_ref().filter(|s| s.burn)?;
        // Размер — в долях высоты кадра (у SRT высота считается равной 288):
        // на вертикальном видео строка уже, поэтому шрифт меньше и выше от края.
        let (size, margin) = match self.kind.as_deref() {
            Some("vertical" | "vertical_blur") => (11, 70),
            Some("gif") => (18, 12),
            _ => (17, 16),
        };
        let style = self.subs.as_ref().and_then(|s| s.style.as_deref()).unwrap_or("classic");
        Some(format!("subtitles=filename=subs.srt:charenc=UTF-8:force_style='{}'", ass_style(style, size, margin)))
    }

    /// Аргументы ffmpeg после входного файла.
    fn args(&self) -> Vec<String> {
        let subs = self.subs_filter();
        let with_subs = |base: &str| match &subs {
            Some(s) if base.is_empty() => s.clone(),
            Some(s) => format!("{base},{s}"),
            None => base.to_string(),
        };
        let mut a: Vec<String> = Vec::new();
        if let Some(t) = self.max_len() {
            a.extend(["-t".into(), format!("{t:.3}")]);
        }
        let mut push = |xs: &[&str]| a.extend(xs.iter().map(|x| x.to_string()));
        // Обычное видео H.264 + AAC: открывается везде, в том числе в Instagram и TikTok.
        let mp4 = ["-c:v", "libx264", "-preset", "veryfast", "-crf", "21", "-pix_fmt", "yuv420p",
                   "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart"];
        match self.kind.as_deref() {
            Some("gif") => {
                let f = format!(
                    "{},split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4",
                    with_subs("fps=12,scale='min(480,iw)':-1:flags=lanczos")
                );
                push(&["-an", "-filter_complex", &f, "-loop", "0"]);
            }
            // Telegram: WebM VP9, одна сторона ровно 512, без звука, до 256 КБ.
            Some("sticker_tg") => push(&[
                "-an", "-vf", "fps=30,scale='if(gte(iw,ih),512,-2)':'if(gte(iw,ih),-2,512)'",
                "-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", "-crf", "38", "-b:v", "550k", "-maxrate", "650k",
                "-bufsize", "1300k", "-deadline", "good", "-cpu-used", "4", "-row-mt", "1",
            ]),
            // WhatsApp: анимированный WebP ровно 512×512 с прозрачными полями.
            Some("sticker_wa") => push(&[
                "-an", "-vf",
                "fps=15,scale=512:512:force_original_aspect_ratio=decrease,format=rgba,pad=512:512:(ow-iw)/2:(oh-ih)/2:color=0x00000000",
                "-c:v", "libwebp_anim", "-lossless", "0", "-quality", "40", "-compression_level", "4", "-loop", "0",
            ]),
            // 9:16 обрезкой по центру кадра.
            Some("vertical") => {
                let f = with_subs("crop='min(iw,ih*9/16)':'min(ih,iw*16/9)',scale=1080:1920,setsar=1");
                push(&["-vf", &f]);
                push(&mp4);
            }
            // 9:16 целиком: кадр по центру, сверху и снизу — он же, размытый.
            Some("vertical_blur") => {
                let f = format!(
                    "[0:v]split[bg][fg];[bg]scale=270:480:force_original_aspect_ratio=increase,crop=270:480,boxblur=10:2,scale=1080:1920[b];\
                     [fg]scale=1080:1920:force_original_aspect_ratio=decrease[f];[b][f]overlay=(W-w)/2:(H-h)/2,{}[v]",
                    with_subs("setsar=1")
                );
                push(&["-filter_complex", &f, "-map", "[v]", "-map", "0:a?"]);
                push(&mp4);
            }
            // Только субтитры поверх обычного видео.
            _ => {
                let f = with_subs("");
                push(&["-vf", &f]);
                push(&mp4);
            }
        }
        a
    }
}

/// Вид субтитров для libass (цвета — &HAABBGGRR, AA=00 непрозрачно).
fn ass_style(style: &str, size: u32, margin: u32) -> String {
    let font = "FontName=DejaVu Sans,Bold=1";
    match style {
        // Белый текст на полупрозрачной тёмной плашке.
        "box" => format!("{font},FontSize={size},PrimaryColour=&H00FFFFFF,OutlineColour=&H90000000,BackColour=&H90000000,BorderStyle=3,Outline=5,Shadow=0,MarginV={margin}"),
        // Жёлтый с чёрной обводкой, как в кино и на YouTube.
        "yellow" => format!("{font},FontSize={size},PrimaryColour=&H0000E6FF,OutlineColour=&H00000000,BorderStyle=1,Outline=2,Shadow=1,MarginV={margin}"),
        // Крупно, ЗАГЛАВНЫМИ, с толстой обводкой, ближе к середине кадра — как в Reels и TikTok.
        "big" => format!(
            "{font},FontSize={},PrimaryColour=&H00FFFFFF,OutlineColour=&H00000000,BorderStyle=1,Outline=3,Shadow=2,MarginV={}",
            size * 3 / 2,
            margin * 4
        ),
        _ => format!("{font},FontSize={size},PrimaryColour=&H00FFFFFF,OutlineColour=&H00000000,BackColour=&H80000000,BorderStyle=1,Outline=2,Shadow=1,MarginV={margin}"),
    }
}

/// Язык голоса озвучки: kk_f2 → kk.
fn voice_lang(voice: &str) -> &str {
    voice.split('_').next().unwrap_or("")
}

/// Автосубтитры: речь самого файла → строки, при нужде перевод или знаки препинания.
async fn auto_cues(input: &Path, dir: &Path, s: &Subs, dub: Option<&str>, progress: Arc<AtomicU64>) -> Result<Vec<subtitles::Cue>, String> {
    let (cues, speech) = stt::transcribe_lang(input, dir, s.lang.as_deref(), progress).await?;
    // Голос другого языка, чем речь: субтитры переводятся на язык голоса.
    let mut to = s.tlang.clone();
    if let Some(v) = dub {
        let vl = voice_lang(v);
        let have = to.as_deref().or(speech.as_deref());
        if have != Some(vl) {
            if to.is_some() {
                return Err("язык голоса не совпадает с языком перевода".into());
            }
            to = Some(vl.to_string());
        }
    }
    if to.as_deref().is_some_and(|t| Some(t) == speech.as_deref()) {
        to = None; // переводить на тот же язык не нужно
    }
    if to.is_none() && !s.fix {
        return Ok(cues);
    }
    if !translate::available() {
        return Err(if to.is_some() {
            "для перевода нужен ключ ANTHROPIC_API_KEY в .env".into()
        } else {
            "для знаков препинания нужен ключ ANTHROPIC_API_KEY в .env".into()
        });
    }
    translate::cues(cues, to.as_deref()).await
}

/// Переносит субтитры на время готового файла: после обрезки или монтажа
/// остались только куски `ranges` (мс), склеенные по порядку.
fn remap(cues: Vec<subtitles::Cue>, ranges: &[(u64, Option<u64>)]) -> Vec<subtitles::Cue> {
    if ranges.is_empty() {
        return cues;
    }
    let mut out = Vec::new();
    let mut at = 0u64; // где в готовом файле начинается текущий кусок
    for &(start, end) in ranges {
        let end = end.unwrap_or(u64::MAX);
        for c in &cues {
            if c.end_ms <= start || c.start_ms >= end {
                continue;
            }
            out.push(subtitles::Cue {
                start_ms: at + c.start_ms.max(start) - start,
                end_ms: at + c.end_ms.min(end) - start,
                text: c.text.clone(),
            });
        }
        at = at.saturating_add(end.saturating_sub(start));
    }
    out
}

/// Запускает обработку. `ranges` — какие куски исходника вошли в файл
/// (чтобы субтитры совпали с речью). В `progress` пишет обработанные миллисекунды.
pub async fn run(input: &Path, output: &Path, effect: &Effect, ranges: &[(u64, Option<u64>)], progress: Arc<AtomicU64>) -> Result<(), String> {
    let dir = input.parent().ok_or("нет папки")?;
    // Текст из видео: распознанная речь сразу становится файлом SRT.
    if effect.is_transcript() {
        let cues = stt::transcribe(input, dir, effect.lang.as_deref(), progress).await?;
        return tokio::fs::write(output, subtitles::to_srt(&cues)).await.map_err(|e| e.to_string());
    }
    let mut cues = Vec::new();
    if let Some(s) = effect.subs.as_ref().filter(|s| s.auto) {
        // Файл уже обрезан: распознаём его самого, время сдвигать не нужно.
        cues = auto_cues(input, dir, s, effect.dub.as_deref(), progress.clone()).await.map_err(|e| format!("автосубтитры: {e}"))?;
    } else if let Some(s) = &effect.subs {
        let url = subtitles::track_url(&s.url).ok_or("неверная ссылка на субтитры")?;
        cues = remap(subtitles::fetch_cues(url, s.tlang.as_deref()).await.map_err(|(_, m)| m.to_string())?, ranges);
        if cues.is_empty() {
            return Err("в этом фрагменте нет субтитров".into());
        }
    }
    // Сначала озвучка: голос поверх оригинала, картинка копируется как есть.
    let mut input = input.to_path_buf();
    if let Some(voice) = &effect.dub {
        let track = dub::make_track(&cues, voice, dir).await.map_err(|e| format!("озвучка: {e}"))?;
        let dubbed = dir.join("dubbed.mp4");
        ffmpeg(dir, &[input.as_os_str(), track.as_os_str()], &dub::mix_args(), &dubbed, progress.clone()).await?;
        let _ = tokio::fs::remove_file(&track).await;
        if effect.kind.is_none() && !effect.subs.as_ref().map_or(false, |s| s.burn) {
            return tokio::fs::rename(&dubbed, output).await.map_err(|e| e.to_string());
        }
        input = dubbed;
    }
    if let Some(s) = effect.subs.as_ref().filter(|s| s.burn) {
        // Крупный вид — заглавными буквами, как в коротких роликах.
        if s.style.as_deref() == Some("big") {
            for c in &mut cues {
                c.text = c.text.to_uppercase();
            }
        }
        tokio::fs::write(dir.join("subs.srt"), subtitles::to_srt(&cues)).await.map_err(|e| e.to_string())?;
    }
    encode(&input, output, effect, progress).await
}

/// Сам ffmpeg. Субтитры, если нужны, уже лежат рядом с входным файлом в subs.srt.
async fn encode(input: &Path, output: &Path, effect: &Effect, progress: Arc<AtomicU64>) -> Result<(), String> {
    let dir = input.parent().ok_or("нет папки")?;
    let res = ffmpeg(dir, &[input.as_os_str()], &effect.args(), output, progress).await;
    let _ = tokio::fs::remove_file(dir.join("subs.srt")).await;
    res
}

/// Запускает ffmpeg в папке задания: так фильтр субтитров находит subs.srt
/// без сложного экранирования пути.
async fn ffmpeg(dir: &Path, inputs: &[&std::ffi::OsStr], args: &[String], output: &Path, progress: Arc<AtomicU64>) -> Result<(), String> {
    progress.store(0, Ordering::Relaxed);
    let mut cmd = tokio::process::Command::new(super::merge::ffmpeg_path());
    cmd.current_dir(dir).args(["-hide_banner", "-loglevel", "error", "-y", "-nostats", "-progress", "pipe:1"]);
    for i in inputs {
        cmd.arg("-i").arg(i);
    }
    cmd.args(args)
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

    fn fx(kind: Option<&str>, subs: Option<&str>) -> Effect {
        Effect {
            kind: kind.map(str::to_string),
            subs: subs.map(|u| Subs { url: u.to_string(), tlang: Some("kk".into()), burn: true, ..Default::default() }),
            dub: None,
            lang: None,
        }
    }
    const TRACK: &str = "https://www.youtube.com/api/timedtext?v=x&lang=en";

    #[test]
    fn validates() {
        assert_eq!(fx(None, None).validated(), Ok(None));
        assert_eq!(fx(Some("none"), Some("")).validated(), Ok(None));
        assert!(fx(Some("exe"), None).validated().is_err());
        assert!(fx(None, Some("https://evil.com/api/timedtext")).validated().is_err());
        assert!(fx(Some("sticker_tg"), Some(TRACK)).validated().is_err());
        assert!(fx(Some("vertical"), Some(TRACK)).validated().unwrap().is_some());
        assert_eq!(fx(Some("gif"), None).validated().unwrap().unwrap().output().ext, "gif");
        assert_eq!(fx(None, Some(TRACK)).validated().unwrap().unwrap().output().ext, "mp4");
        // Озвучка: нужны субтитры, а GIF и стикеры без звука.
        let dubbed = |kind: Option<&str>, subs: Option<&str>| Effect { dub: Some("kk_f".into()), ..fx(kind, subs) };
        assert!(dubbed(None, None).validated().is_err());
        assert!(dubbed(Some("gif"), Some(TRACK)).validated().is_err());
        assert!(Effect { dub: Some("xx".into()), ..fx(None, Some(TRACK)) }.validated().is_err());
        let only_voice = Effect { subs: Some(Subs { url: TRACK.into(), tlang: None, burn: false, ..Default::default() }), ..dubbed(Some("vertical"), None) };
        assert!(only_voice.validated().unwrap().unwrap().subs_filter().is_none());
        // Субтитры без вшивания и без озвучки ничего не делают.
        let idle = Effect { subs: Some(Subs { url: TRACK.into(), tlang: None, burn: false, ..Default::default() }), ..fx(None, None) };
        assert_eq!(idle.validated(), Ok(None));
        // Текст из видео: только язык речи, субтитры и голос не нужны.
        let tr = Effect { lang: Some("kk".into()), ..fx(Some("transcript"), Some(TRACK)) }.validated().unwrap().unwrap();
        assert!(tr.is_transcript() && tr.subs.is_none());
        assert_eq!(tr.output().ext, "srt");
        assert!(Effect { lang: Some("KK!".into()), ..fx(Some("transcript"), None) }.validated().is_err());
    }

    #[test]
    fn remaps_subtitles() {
        let c = |s, e| subtitles::Cue { start_ms: s, end_ms: e, text: "x".into() };
        let cues = vec![c(0, 900), c(500, 1500), c(2000, 3000), c(10_000, 11_000)];
        assert_eq!(remap(cues.clone(), &[]), cues);
        // Один фрагмент с 1 секунды до конца.
        assert_eq!(remap(cues.clone(), &[(1000, None)]), vec![c(0, 500), c(1000, 2000), c(9000, 10_000)]);
        // Монтаж: 2–3 с, потом 10–10.5 с.
        assert_eq!(remap(cues, &[(2000, Some(3000)), (10_000, Some(10_500))]), vec![c(0, 1000), c(1000, 1500)]);
    }

    /// Настоящий ffmpeg: проверяется, только если он установлен.
    #[tokio::test]
    async fn makes_every_kind_with_ffmpeg() {
        if !crate::routes::merge::ffmpeg_available().await {
            return;
        }
        let dir = std::env::temp_dir().join(format!("aiyru-test-{}", nanoid::nanoid!(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("in.mp4");
        let ok = std::process::Command::new(crate::routes::merge::ffmpeg_path())
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=duration=4:size=320x180:rate=15",
                   "-f", "lavfi", "-i", "sine=duration=4", "-c:v", "libx264", "-c:a", "aac", "-shortest"])
            .arg(&src)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            for kind in ["gif", "sticker_tg", "sticker_wa", "vertical", "vertical_blur"] {
                let effect = fx(Some(kind), None);
                let dst = dir.join(format!("out-{kind}.{}", effect.output().ext));
                let progress = Arc::new(AtomicU64::new(0));
                run(&src, &dst, &effect, &[], progress.clone()).await.unwrap_or_else(|e| panic!("{kind}: {e}"));
                assert!(std::fs::metadata(&dst).unwrap().len() > 1000, "{kind}");
            }
            // Вшитые субтитры (казахские буквы), на обычном и вертикальном видео.
            for kind in [None, Some("vertical_blur"), Some("gif")] {
                std::fs::write(dir.join("subs.srt"), "1\n00:00:00,000 --> 00:00:03,000\nСәлем, әлем! Қазақ тілі\n").unwrap();
                let effect = fx(kind, Some(TRACK));
                let dst = dir.join(format!("subs-{}.{}", kind.unwrap_or("plain"), effect.output().ext));
                encode(&src, &dst, &effect, Arc::new(AtomicU64::new(0))).await.unwrap_or_else(|e| panic!("subs {kind:?}: {e}"));
                assert!(std::fs::metadata(&dst).unwrap().len() > 1000);
                assert!(!dir.join("subs.srt").exists());
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_subtitles() {
        let auto = |style: Option<&str>, tlang: Option<&str>, lang: Option<&str>| Effect {
            subs: Some(Subs { auto: true, burn: true, style: style.map(str::to_string), tlang: tlang.map(str::to_string), lang: lang.map(str::to_string), fix: true, ..Default::default() }),
            ..Default::default()
        };
        let ok = auto(Some("big"), Some("ru"), Some("kk")).validated().unwrap().unwrap();
        let s = ok.subs.as_ref().unwrap();
        assert!(s.auto && s.fix && s.url.is_empty() && s.style.as_deref() == Some("big"));
        assert!(ok.subs_filter().unwrap().contains("FontSize=25"));
        assert!(auto(Some("neon"), None, None).validated().is_err());
        assert!(auto(None, Some("xx"), None).validated().is_err());
        assert!(auto(None, None, Some("KK")).validated().is_err());
        // Озвучка автосубтитров без вшивания.
        let mut voice = auto(None, None, None);
        voice.subs.as_mut().unwrap().burn = false;
        voice.dub = Some("kk_f2".into());
        assert!(voice.validated().unwrap().is_some());
        assert_eq!(voice_lang("ru_child"), "ru");
        assert!(ass_style("box", 17, 16).contains("BorderStyle=3"));
        assert!(ass_style("yellow", 17, 16).contains("&H0000E6FF"));
    }
}
