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
