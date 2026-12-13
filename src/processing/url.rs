use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct ParsedUrl {
    pub host: String,
    pub pattern_match: HashMap<String, String>,
}

pub fn extract(url: &str) -> Option<ParsedUrl> {
    let url = url.trim().trim_end_matches('/');

    // YouTube: watch?v=ID
    if let Some(id) = extract_youtube_id(url) {
        let mut pm = HashMap::new();
        pm.insert("id".to_string(), id);
        return Some(ParsedUrl {
            host: "youtube".to_string(),
            pattern_match: pm,
        });
    }

    None
}

fn extract_youtube_id(url: &str) -> Option<String> {
    // https://www.youtube.com/watch?v=ID
    if let Some(pos) = url.find("watch?v=") {
        let id = url.get(pos + 8..pos + 19).unwrap_or("");
        if is_valid_youtube_id(id) {
            return Some(id.to_string());
        }
    }

    // https://youtu.be/ID
    if let Some(pos) = url.find("youtu.be/") {
        let start = pos + 9;
        let end = url[start..]
            .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
            .map(|i| start + i)
            .unwrap_or(url.len());
        let id = &url[start..end];
        if is_valid_youtube_id(id) {
            return Some(id.to_string());
        }
    }

    // https://www.youtube.com/shorts/ID
    if let Some(pos) = url.find("/shorts/") {
        let id = url.get(pos + 8..pos + 19).unwrap_or("");
        if is_valid_youtube_id(id) {
            return Some(id.to_string());
        }
    }

    // https://music.youtube.com/watch?v=ID
    if url.contains("music.youtube.com") {
        if let Some(pos) = url.find("watch?v=") {
            let id = url.get(pos + 8..pos + 19).unwrap_or("");
            if is_valid_youtube_id(id) {
                return Some(id.to_string());
            }
        }
    }

    None
}

fn is_valid_youtube_id(id: &str) -> bool {
    id.len() == 11 && id.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

pub fn normalize_url(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_or_broken_links_do_not_crash() {
        assert!(extract("https://www.youtube.com/watch?v=abc").is_none());
        assert!(extract("https://www.youtube.com/shorts/x").is_none());
        assert!(extract("https://www.youtube.com/watch?v=абвгдежзийк").is_none());
    }

    #[test]
    fn valid_links_are_parsed() {
        for u in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
        ] {
            let p = extract(u).expect(u);
            assert_eq!(p.host, "youtube");
            assert_eq!(p.pattern_match["id"], "dQw4w9WgXcQ");
        }
    }
}
