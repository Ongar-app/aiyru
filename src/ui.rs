//! Веб-страница Aiyru. Разметка, тексты на трёх языках и код страницы лежат в
//! папке assets/ и встраиваются в программу при сборке.

/// Сервисы, для которых уже есть рабочий код скачивания.
const WORKING_SERVICES: &[&str] = &["bilibili", "bluesky", "dailymotion", "facebook", "instagram", "loom", "newgrounds", "ok", "pinterest", "reddit", "rutube", "snapchat", "soundcloud", "streamable", "threads", "tiktok", "tumblr", "twitch", "twitter", "vimeo", "vk", "youtube"];

const PAGE: &str = include_str!("../assets/page.html");
const I18N_JS: &str = include_str!("../assets/i18n.js");
const APP_JS: &str = include_str!("../assets/app.js");
const LIBRARY_JS: &str = include_str!("../assets/library.js");
const MONTAGE_JS: &str = include_str!("../assets/montage.js");
const GUIDE_JS: &str = include_str!("../assets/guide.js");

/// Вращающийся портал: светящееся ядро, вихрь и три орбиты с «планетами» цветов сервисов.
/// Стоит дважды: в правой колонке на компьютере и в углу фона на телефоне.
const PORTAL: &str = r#"<div class="portal" aria-hidden="true"><div class="vortex"></div><div class="core"></div><div class="tilt t1"><div class="ring r1"><i style="--c:#FF0033"></i><i class="o2" style="--c:#25F4EE"></i></div></div><div class="tilt t2"><div class="ring r2"><i style="--c:#E1306C"></i><i class="o2" style="--c:#0077FF"></i></div></div><div class="tilt t3"><div class="ring r3"><i style="--c:#FF5500"></i><i class="o2" style="--c:#9146FF"></i><i class="o3" style="--c:#FFFC00"></i></div></div></div>"#;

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
        "soundcloud" => "SoundCloud", "streamable" => "Streamable", "threads" => "Threads", "tiktok" => "TikTok",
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
            format!(r#"<li class="{cls}" data-id="{}">{name} <span class="tag"></span></li>"#, escape_html(s))
        })
        .collect::<Vec<_>>()
        .join("\n");

    PAGE.replace("{{PORTAL}}", PORTAL)
        .replace("{{VERSION}}", &escape_html(version))
        .replace("{{API_URL}}", &escape_html(api_url))
        .replace("{{COUNT}}", &services.len().to_string())
        .replace("{{SERVICES}}", &services_html)
        .replace("{{FFMPEG}}", if ffmpeg { "true" } else { "false" })
        .replace("{{CONTACT_EMAIL}}", &js_string(contact_email.trim()))
        .replace("{{I18N_JS}}", I18N_JS)
        .replace("{{APP_JS}}", APP_JS)
        .replace("{{LIBRARY_JS}}", LIBRARY_JS)
        .replace("{{MONTAGE_JS}}", MONTAGE_JS)
        .replace("{{GUIDE_JS}}", GUIDE_JS)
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
