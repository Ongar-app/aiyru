//! Общие помощники для сервисов: браузерный User-Agent, разбор cookie,
//! короткие выдержки из ответов для журнала и заголовки для скачивания файлов.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Обычный браузер на Windows: так сайты отвечают охотнее всего.
pub const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

/// HTTP-клиент с таймаутом. Редиректы по умолчанию проходит сам.
pub fn client(user_agent: &str) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(user_agent)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

/// Клиент, который не идёт по редиректам (чтобы прочитать, куда ведёт короткая ссылка).
pub fn client_no_redirect(user_agent: &str) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(user_agent)
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

// ---------- Прокси для YouTube ----------
//
// YouTube не пускает адреса дата-центров (облачные серверы): отвечает «докажите, что вы не робот».
// Если задана переменная YOUTUBE_PROXY (например, http://127.0.0.1:8086 — Cloudflare WARP
// через wireproxy), все запросы к YouTube и его файлам идут через неё. Ссылки на файлы
// YouTube привязаны к адресу, с которого их получили, поэтому через прокси идёт всё:
// и запрос сведений о видео, и само скачивание.

/// Адрес прокси для YouTube из YOUTUBE_PROXY, если задан.
pub fn youtube_proxy() -> Option<String> {
    std::env::var("YOUTUBE_PROXY").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Адрес YouTube или его серверов с файлами.
pub fn is_youtube_host(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    ["youtube.com", "youtu.be", "youtube-nocookie.com", "googlevideo.com", "ytimg.com"]
        .iter()
        .any(|d| h == *d || h.ends_with(&format!(".{d}")))
}

/// Пускает клиент через прокси YouTube, если он задан.
pub fn via_youtube_proxy(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    match youtube_proxy().map(|p| reqwest::Proxy::all(p.as_str())) {
        Some(Ok(proxy)) => builder.proxy(proxy),
        Some(Err(e)) => {
            tracing::warn!("YOUTUBE_PROXY задан неверно ({}), иду напрямую", e);
            builder
        }
        None => builder,
    }
}

/// Собирает cookie из ответа в строку для заголовка "Cookie: a=1; b=2".
pub fn cookies_from(resp: &reqwest::Response) -> Vec<(String, String)> {
    resp.headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| {
            let pair = v.split(';').next()?;
            let (name, value) = pair.split_once('=')?;
            let (name, value) = (name.trim(), value.trim());
            (!name.is_empty() && !value.is_empty()).then(|| (name.to_string(), value.to_string()))
        })
        .collect()
}

pub fn cookie_header(cookies: &[(String, String)]) -> String {
    cookies
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Начало ответа в одну строку, чтобы было видно в окне программы, что ответил сайт.
pub fn snippet(text: &str) -> String {
    text.chars()
        .take(300)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

// ---------- Заголовки для скачивания самих файлов ----------
//
// Некоторые сайты отдают файл только «своим»: TikTok хочет cookie со страницы ролика,
// VK — свой User-Agent. Сервис запоминает здесь, с какими заголовками качать ссылку,
// а /tunnel и /merge их подставляют. Cookie не попадают в адрес страницы.

const KEEP_FOR: Duration = Duration::from_secs(6 * 60 * 60);

type Headers = Vec<(String, String)>;

fn registry() -> &'static Mutex<HashMap<String, (Instant, Headers)>> {
    static MAP: OnceLock<Mutex<HashMap<String, (Instant, Headers)>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Запомнить заголовки для ссылки на файл.
pub fn remember_headers(url: &str, headers: Headers) {
    if url.is_empty() || headers.is_empty() {
        return;
    }
    if let Ok(mut map) = registry().lock() {
        let now = Instant::now();
        map.retain(|_, (t, _)| now.duration_since(*t) < KEEP_FOR);
        map.insert(url.to_string(), (now, headers));
    }
}

/// Заголовки, с которыми надо качать эту ссылку (если сервис их оставил).
pub fn headers_for(url: &str) -> Headers {
    registry()
        .lock()
        .ok()
        .and_then(|map| {
            map.get(url)
                .filter(|(t, _)| t.elapsed() < KEEP_FOR)
                .map(|(_, h)| h.clone())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_headers_per_url() {
        remember_headers("https://a.example/1", vec![("referer".into(), "x".into())]);
        assert_eq!(headers_for("https://a.example/1")[0].1, "x");
        assert!(headers_for("https://a.example/2").is_empty());
    }
}

// ---------- HLS (плейлисты .m3u8) ----------

/// Плейлисты HLS, которые разрешено качать через ffmpeg (их выдал сервис).
fn hls_allowed() -> &'static Mutex<HashMap<String, Instant>> {
    static MAP: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Разрешить скачивание плейлиста (и запомнить заголовки для него).
pub fn allow_hls(url: &str, headers: Headers) {
    if let Ok(mut map) = hls_allowed().lock() {
        let now = Instant::now();
        map.retain(|_, t| now.duration_since(*t) < KEEP_FOR);
        map.insert(url.to_string(), now);
    }
    remember_headers(url, headers);
}

pub fn is_hls_allowed(url: &str) -> bool {
    hls_allowed()
        .lock()
        .ok()
        .map_or(false, |m| m.get(url).map_or(false, |t| t.elapsed() < KEEP_FOR))
}

/// Вариант качества из главного плейлиста HLS.
#[derive(Debug, Clone, PartialEq)]
pub struct HlsVariant {
    pub url: String,
    pub bandwidth: u64,
    pub width: u32,
    pub height: u32,
    pub codecs: String,
}

/// Разбирает главный плейлист HLS: строки #EXT-X-STREAM-INF и адрес под каждой.
pub fn hls_variants(master: &str, base: &str) -> Vec<HlsVariant> {
    let base = reqwest::Url::parse(base).ok();
    let mut out = Vec::new();
    let mut pending: Option<HlsVariant> = None;
    for line in master.lines().map(|l| l.trim()) {
        if let Some(attrs) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let get = |name: &str| -> Option<String> {
                let key = format!("{}=", name);
                let mut rest = attrs;
                loop {
                    let pos = rest.find(&key)?;
                    // Ключ должен стоять в начале или после запятой (BANDWIDTH, а не AVERAGE-BANDWIDTH).
                    let ok = pos == 0 || rest.as_bytes()[pos - 1] == b',';
                    let after = &rest[pos + key.len()..];
                    if ok {
                        return Some(if let Some(q) = after.strip_prefix('"') {
                            q.split('"').next().unwrap_or("").to_string()
                        } else {
                            after.split(',').next().unwrap_or("").to_string()
                        });
                    }
                    rest = after;
                }
            };
            let (w, h) = get("RESOLUTION")
                .and_then(|r| r.split_once('x').map(|(a, b)| (a.parse().unwrap_or(0), b.parse().unwrap_or(0))))
                .unwrap_or((0, 0));
            pending = Some(HlsVariant {
                url: String::new(),
                bandwidth: get("BANDWIDTH").and_then(|b| b.parse().ok()).unwrap_or(0),
                width: w,
                height: h,
                codecs: get("CODECS").unwrap_or_default(),
            });
        } else if !line.is_empty() && !line.starts_with('#') {
            if let Some(mut v) = pending.take() {
                v.url = match &base {
                    Some(b) => b.join(line).map(|u| u.to_string()).unwrap_or_else(|_| line.to_string()),
                    None => line.to_string(),
                };
                out.push(v);
            }
        }
    }
    out
}

/// Лучший вариант не выше нужного качества (по меньшей стороне кадра).
pub fn pick_hls(variants: &[HlsVariant], quality: &str, only_h264: bool) -> Option<HlsVariant> {
    let limit: u32 = if quality == "max" { u32::MAX } else { quality.parse().unwrap_or(1080) };
    let ok_codec = |v: &&HlsVariant| !only_h264 || v.codecs.is_empty() || v.codecs.contains("avc1");
    let side = |v: &HlsVariant| if v.width > 0 && v.height > 0 { v.width.min(v.height) } else { v.height };
    variants
        .iter()
        .filter(ok_codec)
        .filter(|v| side(v) <= limit)
        .max_by_key(|v| v.bandwidth)
        .or_else(|| variants.iter().filter(ok_codec).min_by_key(|v| v.bandwidth))
        .cloned()
}

#[cfg(test)]
mod hls_tests {
    use super::*;

    #[test]
    fn parses_master_playlist() {
        let m = "#EXTM3U\n#EXT-X-STREAM-INF:AVERAGE-BANDWIDTH=1,BANDWIDTH=800000,RESOLUTION=640x360,CODECS=\"avc1.4d401e,mp4a.40.2\"\n360/video.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,CODECS=\"avc1.4d401f,mp4a.40.2\"\nhttps://cdn.example/720.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,CODECS=\"hvc1,mp4a.40.2\"\n1080.m3u8\n";
        let v = hls_variants(m, "https://site.example/hls/master.m3u8");
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].bandwidth, 800000);
        assert_eq!(v[0].url, "https://site.example/hls/360/video.m3u8");
        assert_eq!(v[1].url, "https://cdn.example/720.m3u8");
        assert_eq!(pick_hls(&v, "1080", true).unwrap().height, 720);
        assert_eq!(pick_hls(&v, "max", false).unwrap().height, 1080);
        assert_eq!(pick_hls(&v, "480", true).unwrap().height, 360);
        assert_eq!(pick_hls(&v, "144", true).unwrap().height, 360);
    }
}

/// Случайный идентификатор вида XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX.
pub fn random_uuid() -> String {
    use rand::Rng;
    let b: [u8; 16] = rand::thread_rng().gen();
    let h: String = b.iter().map(|x| format!("{:02x}", x)).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// Раскодирует HTML-сущности, которые встречаются в атрибутах (&quot; &amp; и т.п.).
pub fn html_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod youtube_host_tests {
    use super::is_youtube_host;

    #[test]
    fn knows_youtube_hosts() {
        assert!(is_youtube_host("www.youtube.com"));
        assert!(is_youtube_host("rr3---sn-abc.googlevideo.com"));
        assert!(is_youtube_host("youtu.be"));
        assert!(is_youtube_host("i.ytimg.com"));
        assert!(!is_youtube_host("notyoutube.com"));
        assert!(!is_youtube_host("vk.com"));
    }
}
