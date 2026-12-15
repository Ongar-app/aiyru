//! Веб-страница Aiyru. Разметка, тексты на трёх языках и код страницы лежат в
//! папке assets/ и встраиваются в программу при сборке.

/// Сервисы, для которых уже есть рабочий код скачивания.
const WORKING_SERVICES: &[&str] = &["bilibili", "bluesky", "dailymotion", "facebook", "instagram", "loom", "newgrounds", "ok", "pinterest", "reddit", "rutube", "snapchat", "soundcloud", "streamable", "tiktok", "tumblr", "twitch", "twitter", "vimeo", "vk", "youtube"];

const PAGE: &str = include_str!("../assets/page.html");
const I18N_JS: &str = include_str!("../assets/i18n.js");
const APP_JS: &str = include_str!("../assets/app.js");
const LIBRARY_JS: &str = include_str!("../assets/library.js");

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Название сервиса так, как его пишут сами сервисы.
fn display_name(id: &str) -> String {
    match id {
        "bilibili" => "Bilibili", "bluesky" => "Bluesky", "dailymotion" => "Dailymotion",
        "facebook" => "Facebook", "instagram" => "Instagram", "loom" => "Loom",
        "newgrounds" => "Newgrounds", "ok" => "Одноклассники", "pinterest" => "Pinterest",
        "reddit" => "Reddit", "rutube" => "Rutube", "snapchat" => "Snapchat",
        "soundcloud" => "SoundCloud", "streamable" => "Streamable", "tiktok" => "TikTok",
        "tumblr" => "Tumblr", "twitch" => "Twitch", "twitter" => "X (Twitter)",
        "vimeo" => "Vimeo", "vk" => "VK", "youtube" => "YouTube",
        other => return escape_html(other),
    }
    .to_string()
}

/// Строка JavaScript в кавычках, безопасная внутри <script>.
fn js_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()).replace("</", "<\\/")
}

pub fn get_html_interface(version: &str, api_url: &str, services: &[String], ffmpeg: bool, contact_email: &str) -> String {
    let mut sorted: Vec<&String> = services.iter().collect();
    sorted.sort_by_key(|s| display_name(s).to_lowercase());
    let services_html = sorted
        .iter()
        .map(|s| {
            let name = display_name(s);
            let cls = if WORKING_SERVICES.contains(&s.as_str()) { "ok" } else { "soon" };
            format!(r#"<li class="{cls}">{name} <span class="tag"></span></li>"#)
        })
        .collect::<Vec<_>>()
        .join("\n");

    PAGE.replace("{{VERSION}}", &escape_html(version))
        .replace("{{API_URL}}", &escape_html(api_url))
        .replace("{{COUNT}}", &services.len().to_string())
        .replace("{{SERVICES}}", &services_html)
        .replace("{{FFMPEG}}", if ffmpeg { "true" } else { "false" })
        .replace("{{CONTACT_EMAIL}}", &js_string(contact_email.trim()))
        .replace("{{I18N_JS}}", I18N_JS)
        .replace("{{APP_JS}}", APP_JS)
        .replace("{{LIBRARY_JS}}", LIBRARY_JS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_is_filled() {
        let html = get_html_interface("1", "http://x", &["youtube".into()], true, "a@b.kz</script>");
        assert!(!html.contains("{{"));
        assert!(html.contains("YouTube"));
        assert!(!html.contains("a@b.kz</script>"));
    }
}
