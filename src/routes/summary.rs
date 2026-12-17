//! Краткий пересказ видео с помощью Claude (Anthropic API). Премиум.
//!
//! Текст видео берётся из его субтитров (как «Текст (расшифровка)»), затем
//! один запрос к Claude пишет пересказ на языке страницы.
//! Нужен ANTHROPIC_API_KEY в .env; без него кнопка пересказа не показывается.
//! Модель можно сменить переменной ANTHROPIC_MODEL.
//!
//! POST /summary { "url": <baseUrl дорожки субтитров>, "lang": "kk"|"ru"|"en", "title": … }
//! или { "text": <расшифровка, например распознанная речь>, "lang": …, "title": … }

use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

use super::subtitles;

const DEFAULT_MODEL: &str = "claude-opus-5-5";
/// Около 3–4 часов речи. Длиннее не обрезаем молча, а честно отказываем.
const MAX_TRANSCRIPT_CHARS: usize = 400_000;

pub fn api_key() -> Option<String> {
    std::env::var("ANTHROPIC_API_KEY").ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
}

fn model() -> String {
    std::env::var("ANTHROPIC_MODEL").ok().map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).unwrap_or_else(|| DEFAULT_MODEL.into())
}

#[derive(Deserialize)]
pub struct SummaryRequest {
    /// Дорожка субтитров YouTube.
    url: Option<String>,
    /// Или сразу текст: расшифровка, которую сделал распознаватель речи.
    text: Option<String>,
    lang: Option<String>,
    title: Option<String>,
}

fn fail(code: StatusCode, msg: &str) -> Response {
    (code, Json(json!({ "error": msg }))).into_response()
}

fn language_name(lang: &str) -> &'static str {
    match lang {
        "kk" => "Kazakh (қазақ тілі, Cyrillic script)",
        "en" => "English",
        _ => "Russian",
    }
}

const SYSTEM: &str = "You summarise video transcripts for the users of Aiyru, a video downloader. \
The transcript comes from the video's subtitles and may be auto-generated, so it can contain \
recognition mistakes and no punctuation; read through them. Write in the language you are asked for. \
Start with one or two sentences on what the video is about, then 3 to 7 short bullet points with the \
main ideas or steps, in the order they appear. Use plain text with \"• \" for bullets, no headings and \
no other markdown. Keep names, numbers and terms as they are in the video. Do not add facts that are \
not in the transcript. If the transcript is too short or unclear to summarise, say so in one sentence.";

/// Текст ответа Claude: только блоки text (без размышлений и служебных блоков).
fn answer_text(v: &Value) -> String {
    v.get("content")
        .and_then(|c| c.as_array())
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
                .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
        .trim()
        .to_string()
}

// POST /summary
pub async fn handler(headers: HeaderMap, Json(req): Json<SummaryRequest>) -> Response {
    let Some(key) = api_key() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "Пересказ не настроен: нет ANTHROPIC_API_KEY.");
    };
    if !crate::plan::from_headers(&headers).premium {
        return fail(StatusCode::FORBIDDEN, "Краткий пересказ доступен в Премиуме.");
    }
    let transcript = match (req.text.filter(|t| !t.trim().is_empty()), req.url.as_deref()) {
        (Some(text), _) => text,
        (None, Some(u)) => {
            let Some(url) = subtitles::track_url(u) else {
                return fail(StatusCode::BAD_REQUEST, "Неверная ссылка на субтитры.");
            };
            match subtitles::fetch_cues(url, None).await {
                Ok(c) => subtitles::to_text(&c),
                Err((code, msg)) => return fail(code, msg),
            }
        }
        (None, None) => return fail(StatusCode::BAD_REQUEST, "Нет текста для пересказа."),
    };
    if transcript.chars().count() > MAX_TRANSCRIPT_CHARS {
        return fail(StatusCode::PAYLOAD_TOO_LARGE, "Видео слишком длинное для пересказа.");
    }
    let lang = req.lang.as_deref().unwrap_or("ru");
    let title = req.title.unwrap_or_default();
    let prompt = format!(
        "Video title: {}\n\n<transcript>\n{}</transcript>\n\nWrite the summary in {}.",
        if title.is_empty() { "(unknown)" } else { &title },
        transcript,
        language_name(lang)
    );

    let http = match reqwest::Client::builder().timeout(Duration::from_secs(180)).build() {
        Ok(h) => h,
        Err(_) => return fail(StatusCode::INTERNAL_SERVER_ERROR, "Ошибка сети."),
    };
    let body = json!({
        "model": model(),
        "max_tokens": 4000,
        "system": SYSTEM,
        "messages": [{ "role": "user", "content": prompt }],
        // Пересказ — простая задача: меньше размышлений, быстрее и дешевле.
        "output_config": { "effort": "low" },
        // Если фильтры безопасности откажут, API само повторит запрос на подходящей модели.
        "fallbacks": "default",
    });
    let res = http
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key)
        .header("anthropic-version", "2026-10-21")
        .header("anthropic-beta", "server-side-fallback-2026-07-01")
        .json(&body)
        .send()
        .await;
    let res = match res {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("пересказ: Anthropic API не ответил: {e}");
            return fail(StatusCode::BAD_GATEWAY, "Сервис пересказа не ответил. Попробуйте позже.");
        }
    };
    let status = res.status();
    let v: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let msg = v.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("");
        tracing::warn!("пересказ: Anthropic API ответил {status}: {msg}");
        let text = match status.as_u16() {
            401 | 403 => "Ключ ANTHROPIC_API_KEY не подходит. Проверьте его в .env.",
            429 => "Слишком много запросов к пересказу. Попробуйте через минуту.",
            400 if msg.contains("credit") => "На счёте Anthropic закончились деньги.",
            _ => "Сервис пересказа ответил ошибкой. Посмотрите окно Aiyru.",
        };
        return fail(StatusCode::BAD_GATEWAY, text);
    }
    if v.get("stop_reason").and_then(|s| s.as_str()) == Some("refusal") {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Пересказ этого видео недоступен.");
    }
    let summary = answer_text(&v);
    if summary.is_empty() {
        return fail(StatusCode::BAD_GATEWAY, "Сервис пересказа вернул пустой ответ.");
    }
    if let Some(u) = v.get("usage") {
        tracing::info!(
            "пересказ готов: {} символов, токены вход {} / выход {}",
            summary.chars().count(),
            u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
            u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0)
        );
    }
    Json(json!({ "summary": summary })).into_response()
}

/// Один запрос к Claude для других частей Aiyru (перевод субтитров).
/// `schema` — JSON Schema ответа (structured outputs): тогда ответ — ровно такой JSON.
/// Ошибки — по-русски, для пользователя.
pub async fn ask(system: &str, prompt: &str, max_tokens: u32, schema: Option<Value>) -> Result<String, String> {
    let key = api_key().ok_or("нужен ключ ANTHROPIC_API_KEY в .env")?;
    let http = reqwest::Client::builder().timeout(Duration::from_secs(300)).build().map_err(|_| "ошибка сети".to_string())?;
    let mut output_config = json!({ "effort": "low" });
    if let Some(schema) = schema {
        output_config["format"] = json!({ "type": "json_schema", "schema": schema });
    }
    let body = json!({
        "model": model(),
        "max_tokens": max_tokens,
        "system": system,
        "messages": [{ "role": "user", "content": prompt }],
        "output_config": output_config,
        "fallbacks": "default",
    });
    let res = http
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key)
        .header("anthropic-version", "2026-10-21")
        .header("anthropic-beta", "server-side-fallback-2026-07-01")
        .json(&body)
        .send()
        .await
        .map_err(|e| {
            tracing::warn!("Claude: Anthropic API не ответил: {e}");
            "сервис ИИ не ответил, попробуйте позже".to_string()
        })?;
    let status = res.status();
    let v: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let msg = v.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("");
        tracing::warn!("Claude: Anthropic API ответил {status}: {msg}");
        return Err(match status.as_u16() {
            401 | 403 => "ключ ANTHROPIC_API_KEY не подходит".into(),
            429 => "слишком много запросов к ИИ, попробуйте через минуту".into(),
            400 if msg.contains("credit") => "на счёте Anthropic закончились деньги".into(),
            _ => "сервис ИИ ответил ошибкой".into(),
        });
    }
    match v.get("stop_reason").and_then(|s| s.as_str()) {
        Some("refusal") => return Err("ИИ отказался обрабатывать этот текст".into()),
        Some("max_tokens") => return Err("ответ ИИ оборвался".into()),
        _ => {}
    }
    if let Some(u) = v.get("usage") {
        tracing::info!(
            "Claude: токены вход {} / выход {}",
            u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
            u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0)
        );
    }
    let text = answer_text(&v);
    if text.is_empty() {
        return Err("ИИ вернул пустой ответ".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_text_blocks() {
        let v = json!({ "content": [
            { "type": "thinking", "thinking": "" },
            { "type": "text", "text": "Видео о том, " },
            { "type": "text", "text": "как печь хлеб.\n" }
        ], "stop_reason": "end_turn" });
        assert_eq!(answer_text(&v), "Видео о том, как печь хлеб.");
        assert_eq!(answer_text(&json!({})), "");
    }
}
