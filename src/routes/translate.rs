//! Перевод и знаки препинания для автосубтитров с помощью Claude (нужен ANTHROPIC_API_KEY).
//!
//! Распознанная речь приходит строками без заглавных букв и знаков препинания.
//! Claude получает строки пачками в виде JSON и возвращает ровно столько же строк:
//! время каждой строки остаётся прежним, меняется только текст.

use serde_json::{json, Value};

use super::subtitles::Cue;
use super::summary;

/// Строк в одном запросе: так перевод держит связь между соседними строками,
/// а ответ не становится слишком длинным.
const BATCH: usize = 60;

pub fn available() -> bool {
    summary::api_key().is_some()
}

fn language_name(lang: &str) -> &'static str {
    match lang {
        "kk" => "Kazakh (қазақ тілі, Cyrillic script)",
        "ru" => "Russian",
        "en" => "English",
        "tr" => "Turkish",
        "uz" => "Uzbek",
        "ky" => "Kyrgyz",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "zh" => "Chinese (Simplified)",
        "ar" => "Arabic",
        _ => "the same language as the input",
    }
}

/// Языки, на которые можно перевести автосубтитры.
pub fn known_target(lang: &str) -> bool {
    matches!(lang, "kk" | "ru" | "en" | "tr" | "uz" | "ky" | "de" | "fr" | "es" | "zh" | "ar")
}

const SYSTEM: &str = "You edit subtitles for Aiyru, a video editor. The lines come from automatic \
speech recognition, so they have no capital letters or punctuation and may contain recognition \
mistakes. You receive a JSON array of subtitle lines in order and return a JSON object with a \
`lines` array of exactly the same length: line N of the answer is the text of line N of the input. \
Never merge, split, drop or reorder lines, even if a sentence continues on the next line. \
Keep each line short, like the original. Keep names, numbers and terms. Do not add comments.";

fn prompt(lines: &[&str], to: Option<&str>) -> String {
    let task = match to {
        Some(l) => format!(
            "Translate every line into {}. Write natural spoken language with correct capital letters and punctuation.",
            language_name(l)
        ),
        None => "Keep the language and the words. Add capital letters and punctuation and fix obvious recognition mistakes.".to_string(),
    };
    format!("{task}\n\n<lines>\n{}\n</lines>", serde_json::to_string(lines).unwrap_or_default())
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": { "lines": { "type": "array", "items": { "type": "string" } } },
        "required": ["lines"],
        "additionalProperties": false
    })
}

/// Достаёт строки из ответа; None, если их число не совпало.
fn parse(answer: &str, want: usize) -> Option<Vec<String>> {
    let v: Value = serde_json::from_str(answer.trim()).ok()?;
    let lines: Vec<String> = v.get("lines")?.as_array()?.iter().map(|x| x.as_str().unwrap_or("").trim().to_string()).collect();
    (lines.len() == want).then_some(lines)
}

/// Переводит строки на `to` или, если `to` пусто, только расставляет знаки препинания.
pub async fn cues(mut cues: Vec<Cue>, to: Option<&str>) -> Result<Vec<Cue>, String> {
    for chunk in cues.chunks_mut(BATCH) {
        let lines: Vec<&str> = chunk.iter().map(|c| c.text.as_str()).collect();
        let max_tokens = (lines.iter().map(|l| l.len()).sum::<usize>() * 3 + 2000).min(32000) as u32;
        let p = prompt(&lines, to);
        let mut got = None;
        // Если строк вернулось не столько, сколько отправили, просим ещё раз.
        for _ in 0..2 {
            let answer = summary::ask(SYSTEM, &p, max_tokens, Some(schema())).await?;
            got = parse(&answer, lines.len());
            if got.is_some() {
                break;
            }
            tracing::warn!("перевод: ИИ вернул другое число строк, повторяю");
        }
        let got = got.ok_or("ИИ вернул субтитры не полностью")?;
        for (c, text) in chunk.iter_mut().zip(got) {
            if !text.is_empty() {
                c.text = text;
            }
        }
    }
    Ok(cues)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_reads_batches() {
        let p = prompt(&["сәлем қалайсың", "жақсы"], Some("ru"));
        assert!(p.contains("Russian") && p.contains(r#"["сәлем қалайсың","жақсы"]"#));
        assert!(prompt(&["x"], None).contains("Keep the language"));
        assert_eq!(parse(r#"{"lines": ["Привет, как дела?", "Хорошо."]}"#, 2), Some(vec!["Привет, как дела?".into(), "Хорошо.".into()]));
        assert_eq!(parse(r#"{"lines": ["одна строка"]}"#, 2), None);
        assert_eq!(parse("не JSON", 1), None);
        assert!(known_target("kk") && !known_target("xx"));
    }
}
