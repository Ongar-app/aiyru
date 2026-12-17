//! Тарифы Aiyru: бесплатный и премиум.
//!
//! Премиум открывается кодом. Код подписан секретом сервера (PREMIUM_SECRET),
//! поэтому подделать его нельзя, а хранить купленные коды в базе не нужно:
//! срок действия записан в самом коде. Выпустить код:
//! `aiyru issue-code 30` (на 30 дней).
//!
//! Пока оплаты нет, PREMIUM_MODE=all (по умолчанию) открывает премиум всем,
//! чтобы новые функции можно было проверить. PREMIUM_MODE=codes включает
//! настоящие тарифы.

use axum::http::HeaderMap;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;

/// Лучшее качество видео на бесплатном тарифе.
pub const FREE_MAX_QUALITY: u32 = 1080;

/// Что даёт премиум. Те же имена страница использует для значков 👑.
pub const PREMIUM_FEATURES: &[&str] = &[
    "unlimited", // без дневного лимита
    "quality4k", // 1440p, 4K, 8K
    "playlist",  // весь плейлист или канал одной кнопкой
    "trim",      // вырезать фрагмент
    "convert",   // mp3 320, сжатие под WhatsApp/Telegram
    "translate", // авто-перевод субтитров
    "effects",   // GIF, стикеры, 9:16, субтитры в кадре
    "dub",       // озвучка перевода голосом
    "transcript", // текст из любого видео
    "summary",   // краткий пересказ (ИИ)
    "montage",   // редактор «Монтаж»
];

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub premium: bool,
    /// День (с 1970-01-01), до которого включительно действует код.
    pub until_day: Option<i64>,
    /// "all" — премиум у всех на время проверки, "code" — по коду, "free".
    pub source: &'static str,
}

fn open_for_all() -> bool {
    std::env::var("PREMIUM_MODE").map(|v| v.trim() != "codes").unwrap_or(true)
}

fn secret() -> Option<String> {
    std::env::var("PREMIUM_SECRET").ok().filter(|s| s.len() >= 16)
}

fn today() -> i64 {
    chrono::Utc::now().timestamp().div_euclid(86_400)
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(msg);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

fn signature(secret: &str, day: i64, nonce: &str) -> String {
    let mac = hmac_sha256(secret.as_bytes(), format!("aiyru-premium:{day}:{nonce}").as_bytes());
    mac[..6].iter().map(|b| format!("{b:02X}")).collect()
}

/// Код вида AY-20800-7F3A2C-1A2B3C4D5E6F: день окончания, случайная часть, подпись.
pub fn issue_code(secret: &str, days: i64) -> String {
    let until = today() + days.max(1) - 1;
    let nonce = format!("{:06X}", rand::random::<u32>() & 0xFF_FFFF);
    format!("AY-{until}-{nonce}-{}", signature(secret, until, &nonce))
}

/// Проверяет код и возвращает последний день его действия.
pub fn check_code(secret: &str, code: &str) -> Option<i64> {
    let code = code.trim().to_ascii_uppercase();
    let mut parts = code.split('-');
    let (Some("AY"), Some(day), Some(nonce), Some(sig), None) =
        (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let day: i64 = day.parse().ok()?;
    if nonce.len() != 6 || !nonce.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    // Сравнение без раннего выхода: по времени ответа подпись не подобрать.
    let want = signature(secret, day, nonce);
    let same = want.len() == sig.len()
        && want.bytes().zip(sig.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0;
    (same && day >= today()).then_some(day)
}

/// Тариф по коду, который страница присылает в заголовке X-Aiyru-Code.
pub fn from_headers(headers: &HeaderMap) -> Plan {
    from_code(headers.get("x-aiyru-code").and_then(|v| v.to_str().ok()).unwrap_or(""))
}

/// Тариф по коду (для ссылок, где заголовок не передать, например картинок).
pub fn from_code(code: &str) -> Plan {
    if open_for_all() {
        return Plan { premium: true, until_day: None, source: "all" };
    }
    match (secret(), code.is_empty()) {
        (Some(s), false) => match check_code(&s, code) {
            Some(day) => Plan { premium: true, until_day: Some(day), source: "code" },
            None => free(),
        },
        _ => free(),
    }
}

fn free() -> Plan {
    Plan { premium: false, until_day: None, source: "free" }
}

/// Сколько скачиваний в день можно на бесплатном тарифе (0 — без ограничения).
pub fn free_daily_limit() -> u32 {
    std::env::var("FREE_DAILY_LIMIT").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(30)
}

/// Счётчик скачиваний за сегодня по адресу пользователя. Хранится только в памяти.
static USAGE: Mutex<Option<(i64, HashMap<String, u32>)>> = Mutex::new(None);

pub fn used_today(client: &str) -> u32 {
    let guard = USAGE.lock().unwrap_or_else(|e| e.into_inner());
    match &*guard {
        Some((day, map)) if *day == today() => map.get(client).copied().unwrap_or(0),
        _ => 0,
    }
}

/// Исчерпан ли дневной лимит бесплатных скачиваний (limit = 0 — без ограничения).
pub fn limit_reached(client: &str, limit: u32) -> bool {
    limit > 0 && used_today(client) >= limit
}

/// Засчитывает удачное скачивание. Ошибки и неверные ссылки в лимит не идут.
pub fn count_download(client: &str) {
    let mut guard = USAGE.lock().unwrap_or_else(|e| e.into_inner());
    let day = today();
    if guard.as_ref().map(|(d, _)| *d) != Some(day) {
        *guard = Some((day, HashMap::new()));
    }
    if let Some((_, map)) = guard.as_mut() {
        *map.entry(client.to_string()).or_insert(0) += 1;
    }
}

/// Адрес пользователя. За обратным прокси (TRUST_PROXY=1) берётся из его заголовков.
pub fn client_id(headers: &HeaderMap, peer: Option<std::net::SocketAddr>) -> String {
    if std::env::var("TRUST_PROXY").map(|v| v == "1").unwrap_or(false) {
        for name in ["cf-connecting-ip", "x-real-ip", "x-forwarded-for"] {
            if let Some(ip) = headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(',').next())
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                return ip.to_string();
            }
        }
    }
    peer.map(|p| p.ip().to_string()).unwrap_or_else(|| "local".into())
}

/// Качество, которое можно на этом тарифе. Второе значение — было ли оно снижено.
pub fn allowed_quality<'a>(plan: &Plan, wanted: &'a str) -> (&'a str, bool) {
    if plan.premium {
        return (wanted, false);
    }
    let too_high = match wanted {
        "max" => true,
        q => q.parse::<u32>().map(|n| n > FREE_MAX_QUALITY).unwrap_or(false),
    };
    if too_high { ("1080", true) } else { (wanted, false) }
}

/// Ответ GET /plan.
pub fn describe(plan: &Plan, client: &str) -> Value {
    let limit = free_daily_limit();
    let until = plan.until_day.and_then(|d| {
        chrono::DateTime::from_timestamp(d * 86_400, 0).map(|t| t.format("%Y-%m-%d").to_string())
    });
    json!({
        "premium": plan.premium,
        "source": plan.source,
        "until": until,
        "features": PREMIUM_FEATURES,
        "free": {
            "maxQuality": FREE_MAX_QUALITY,
            "dailyLimit": limit,
            "usedToday": used_today(client),
        },
        "codesEnabled": !open_for_all() && secret().is_some(),
        // Настроен ли ИИ-пересказ (ключ Anthropic в .env).
        "ai": crate::routes::summary::api_key().is_some(),
        // Какие голоса для озвучки перевода установлены (Piper).
        "dub": crate::routes::dub::available(),
        // Можно ли получить текст из любого видео (распознавание речи).
        "stt": crate::routes::stt::available(),
        // Самый большой свой файл, который можно загрузить, байт.
        "uploadMax": crate::routes::files::max_upload(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "0123456789abcdef-test";

    #[test]
    fn code_roundtrip() {
        let code = issue_code(S, 30);
        assert_eq!(check_code(S, &code), Some(today() + 29));
        assert_eq!(check_code(S, &code.to_lowercase()), Some(today() + 29));
        assert_eq!(check_code("another-secret-123456", &code), None);
        let mut forged = code.clone();
        forged.replace_range(3..8, &(today() + 999).to_string()[..5]);
        assert_eq!(check_code(S, &forged), None);
        assert_eq!(check_code(S, "AY-1-2-3"), None);
        assert_eq!(check_code(S, ""), None);
    }

    #[test]
    fn expired_code_is_rejected() {
        let day = today() - 1;
        let code = format!("AY-{day}-ABCDEF-{}", signature(S, day, "ABCDEF"));
        assert_eq!(check_code(S, &code), None);
    }

    #[test]
    fn hmac_known_vector() {
        // RFC 4231, тест 2.
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn free_quality_is_capped() {
        let p = free();
        assert_eq!(allowed_quality(&p, "2160"), ("1080", true));
        assert_eq!(allowed_quality(&p, "max"), ("1080", true));
        assert_eq!(allowed_quality(&p, "720"), ("720", false));
        let pr = Plan { premium: true, until_day: None, source: "all" };
        assert_eq!(allowed_quality(&pr, "2160"), ("2160", false));
    }

    #[test]
    fn daily_limit() {
        let who = "test-client-limit";
        assert!(!limit_reached(who, 2));
        count_download(who);
        count_download(who);
        assert!(limit_reached(who, 2));
        assert_eq!(used_today(who), 2);
        assert!(!limit_reached(who, 0));
    }
}
