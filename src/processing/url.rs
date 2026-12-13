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
        let id = &url[pos + 8..pos + 19];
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
        let id = &url[pos + 8..pos + 19];
        if is_valid_youtube_id(id) {
            return Some(id.to_string());
        }
    }

    // https://music.youtube.com/watch?v=ID
    if url.contains("music.youtube.com") {
        if let Some(pos) = url.find("watch?v=") {
            let id = &url[pos + 8..pos + 19];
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