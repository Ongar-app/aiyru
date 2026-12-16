use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct ParsedUrl {
    pub host: String,
    pub pattern_match: HashMap<String, String>,
}

pub fn extract(url: &str) -> Option<ParsedUrl> {
    let url = url.trim().trim_end_matches('/');

    // YouTube: watch?v=ID
    let is_youtube = url.contains("youtube.com/") || url.contains("youtu.be/") || url.contains("youtube-nocookie.com/");
    if let Some(id) = extract_youtube_id(url).filter(|_| is_youtube) {
        let mut pm = HashMap::new();
        pm.insert("id".to_string(), id);
        return Some(ParsedUrl {
            host: "youtube".to_string(),
            pattern_match: pm,
        });
    }

    let parsed = reqwest::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    let host = host.trim_start_matches("www.");
    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|s| s.filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();

    let found = if matches!(host, "bilibili.com" | "m.bilibili.com" | "b23.tv" | "bilibili.tv") {
        extract_bilibili(host, &parsed, &segments).map(|pm| ("bilibili", pm))
    } else if host == "bsky.app" {
        match segments.as_slice() {
            ["profile", user, "post", post, ..] if is_code(post) && user.len() <= 253 => {
                let mut pm = one("user", user);
                pm.insert("post".into(), post.to_string());
                Some(("bluesky", pm))
            }
            _ => None,
        }
    } else if matches!(host, "dailymotion.com" | "dai.ly" | "geo.dailymotion.com") {
        extract_dailymotion(host, &parsed, &segments).map(|pm| ("dailymotion", pm))
    } else if host == "loom.com" {
        match segments.as_slice() {
            ["share" | "embed", id, ..] => {
                // В ссылке может быть название перед номером: берём последние 32 символа.
                let id = if id.len() > 32 { &id[id.len() - 32..] } else { id };
                (id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())).then(|| ("loom", one("id", id)))
            }
            _ => None,
        }
    } else if host == "newgrounds.com" {
        let digits = |s: &str| !s.is_empty() && s.len() <= 12 && s.chars().all(|c| c.is_ascii_digit());
        match segments.as_slice() {
            ["portal", "view", id, ..] if digits(id) => Some(("newgrounds", one("id", id))),
            ["audio", "listen", id, ..] if digits(id) => Some(("newgrounds", one("audioId", id))),
            _ => None,
        }
    } else if matches!(host, "ok.ru" | "m.ok.ru" | "odnoklassniki.ru") {
        match segments.as_slice() {
            ["video" | "videoembed", id, ..] if id.chars().all(|c| c.is_ascii_digit()) && !id.is_empty() => {
                Some(("ok", one("id", id)))
            }
            _ => None,
        }
    } else if host == "pin.it" {
        segments.first().filter(|s| is_code(s)).map(|s| ("pinterest", one("shortLink", s)))
    } else if host.starts_with("pinterest.") || host.contains(".pinterest.") {
        match segments.as_slice() {
            ["pin", id, ..] if is_code(id) => Some(("pinterest", one("id", id))),
            ["url_shortener", s, ..] if is_code(s) => Some(("pinterest", one("shortLink", s))),
            _ => None,
        }
    } else if host == "reddit.com" || host.ends_with(".reddit.com") || host == "redd.it" || host == "v.redd.it" {
        extract_reddit(host, &segments).map(|pm| ("reddit", pm))
    } else if host == "rutube.ru" || host == "m.rutube.ru" {
        extract_rutube(&parsed, &segments).map(|pm| ("rutube", pm))
    } else if host == "snapchat.com" || host.ends_with(".snapchat.com") {
        extract_snapchat(host, &segments).map(|pm| ("snapchat", pm))
    } else if matches!(host, "soundcloud.com" | "m.soundcloud.com" | "on.soundcloud.com") {
        extract_soundcloud(host, &segments).map(|pm| ("soundcloud", pm))
    } else if host == "streamable.com" {
        match segments.as_slice() {
            ["o" | "e" | "s", id, ..] | [id] if is_code(id) && id.len() <= 12 => Some(("streamable", one("id", id))),
            _ => None,
        }
    } else if host == "tumblr.com" || host.ends_with(".tumblr.com") {
        extract_tumblr(host, &segments).map(|pm| ("tumblr", pm))
    } else if host == "twitch.tv" || host.ends_with(".twitch.tv") {
        let clip = match segments.as_slice() {
            [slug] if host == "clips.twitch.tv" => Some(*slug),
            [_, "clip", slug, ..] => Some(*slug),
            _ => None,
        };
        clip.filter(|s| is_code(s) && s.len() <= 100).map(|s| ("twitch", one("clip", s)))
    } else if matches!(host, "twitter.com" | "x.com" | "mobile.twitter.com" | "mobile.x.com" | "vxtwitter.com" | "fixvx.com" | "fxtwitter.com" | "fixupx.com") {
        extract_twitter(&parsed, &segments).map(|pm| ("twitter", pm))
    } else if host == "vimeo.com" || host == "player.vimeo.com" {
        extract_vimeo(&segments).map(|pm| ("vimeo", pm))
    } else if is_facebook_host(host) {
        extract_facebook(host, &parsed, &segments).map(|pm| ("facebook", pm))
    } else if host == "instagram.com" || host == "ddinstagram.com" || host == "m.instagram.com" {
        extract_instagram(&segments).map(|pm| ("instagram", pm))
    } else if matches!(host, "threads.com" | "threads.net") {
        extract_threads(&segments).map(|pm| ("threads", pm))
    } else if host == "tiktok.com" || host.ends_with(".tiktok.com") {
        extract_tiktok(host, &segments).map(|pm| ("tiktok", pm))
    } else if is_vk_host(host) {
        extract_vk(&parsed, &segments).map(|pm| ("vk", pm))
    } else {
        None
    };
    found.map(|(h, pm)| ParsedUrl { host: h.to_string(), pattern_match: pm })
}

/// bilibili.com/video/BV.., ?p=2, b23.tv/SHORT, bilibili.tv/en/video/ID.
fn extract_bilibili(host: &str, url: &reqwest::Url, seg: &[&str]) -> Option<HashMap<String, String>> {
    if host == "b23.tv" {
        return seg.first().filter(|s| is_code(s)).map(|s| one("comShortLink", s));
    }
    if host == "bilibili.tv" {
        let id = match seg {
            [_, "video", id, ..] | ["video", id, ..] => *id,
            _ => return None,
        };
        return id.chars().all(|c| c.is_ascii_digit()).then(|| one("tvId", id));
    }
    match seg {
        ["video", id, ..] if is_code(id) => {
            let mut pm = one("comId", id);
            if let Some((_, p)) = url.query_pairs().find(|(k, _)| k == "p") {
                if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() {
                    pm.insert("partId".into(), p.into_owned());
                }
            }
            Some(pm)
        }
        _ => None,
    }
}

/// dailymotion.com/video/xID, /embed/video/xID, dai.ly/xID, geo.dailymotion.com/player.html?video=xID.
fn extract_dailymotion(host: &str, url: &reqwest::Url, seg: &[&str]) -> Option<HashMap<String, String>> {
    let id = if host == "dai.ly" {
        seg.first().map(|s| s.to_string())
    } else if host == "geo.dailymotion.com" {
        url.query_pairs().find(|(k, _)| k == "video").map(|(_, v)| v.into_owned())
    } else {
        match seg {
            ["video", id, ..] | ["embed", "video", id, ..] => Some(id.to_string()),
            _ => None,
        }
    }?;
    // Номер видео идёт до первого "_" (дальше может быть название).
    let id = id.split('_').next()?.to_string();
    (is_code(&id) && id.len() <= 20).then(|| one("id", &id))
}

fn extract_reddit(host: &str, seg: &[&str]) -> Option<HashMap<String, String>> {
    let id_ok = |s: &str| !s.is_empty() && s.len() <= 12 && s.chars().all(|c| c.is_ascii_alphanumeric());
    if host == "v.redd.it" {
        return seg.first().filter(|s| id_ok(s)).map(|s| one("shortId", s));
    }
    if host == "redd.it" {
        return seg.first().filter(|s| id_ok(s)).map(|s| one("id", s));
    }
    let with_sub = |sub: &str, id: &str| {
        let mut pm = one("id", id);
        pm.insert("sub".into(), sub.trim_start_matches("u_").to_string());
        pm
    };
    match seg {
        ["comments", id, ..] if id_ok(id) => Some(one("id", id)),
        ["r", sub, "comments", id, ..] if id_ok(id) => Some(with_sub(sub, id)),
        ["user" | "u", user, "comments", id, ..] if id_ok(id) => Some(with_sub(user, id)),
        ["r", sub, "s", share, ..] if is_code(share) => {
            let mut pm = one("shareId", share);
            pm.insert("sub".into(), sub.to_string());
            Some(pm)
        }
        ["video", id, ..] if id_ok(id) => Some(one("shortId", id)),
        _ => None,
    }
}

fn extract_rutube(url: &reqwest::Url, seg: &[&str]) -> Option<HashMap<String, String>> {
    let hex = |s: &str| s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit());
    match seg {
        ["video", "private", id, ..] if hex(id) => {
            let mut pm = one("id", id);
            if let Some((_, k)) = url.query_pairs().find(|(k, _)| k == "p") {
                if is_code(&k) {
                    pm.insert("key".into(), k.into_owned());
                }
            }
            Some(pm)
        }
        ["video" | "shorts", id, ..] | ["play", "embed", id, ..] if hex(id) => Some(one("id", id)),
        ["yappy", id, ..] if is_code(id) => Some(one("yappyId", id)),
        _ => None,
    }
}

fn extract_snapchat(host: &str, seg: &[&str]) -> Option<HashMap<String, String>> {
    let user_ok = |s: &str| !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if host == "t.snapchat.com" {
        return seg.first().filter(|s| is_code(s)).map(|s| one("shortLink", s));
    }
    let story = |user: &str, sid: Option<&&str>| {
        let mut pm = one("username", user);
        if let Some(s) = sid.filter(|s| is_code(s)) {
            pm.insert("storyId".into(), s.to_string());
        }
        pm
    };
    match seg {
        ["spotlight" | "o", id, ..] if is_code(id) => Some(one("spotlightId", id)),
        ["add" | "u", user, rest @ ..] if user_ok(user) => Some(story(user, rest.first())),
        ["t", short, ..] if is_code(short) => Some(one("shortLink", short)),
        _ => None,
    }
}

fn extract_soundcloud(host: &str, seg: &[&str]) -> Option<HashMap<String, String>> {
    if host == "on.soundcloud.com" {
        return seg.first().filter(|s| is_code(s)).map(|s| one("shortLink", s));
    }
    // Служебные разделы сайта, а не треки.
    const RESERVED: &[&str] = &["discover", "you", "search", "stream", "charts", "upload", "settings", "pages", "messages", "notifications", "mobile", "tags"];
    const NOT_TRACK: &[&str] = &["sets", "tracks", "likes", "reposts", "albums", "popular-tracks", "followers", "following", "comments"];
    match seg {
        [author, song, rest @ ..] if is_code(author) && is_code(song) && !RESERVED.contains(author) && !NOT_TRACK.contains(song) => {
            let mut pm = one("author", author);
            pm.insert("song".into(), song.to_string());
            if let Some(k) = rest.first().and_then(|k| k.strip_prefix("s-")).filter(|k| is_code(k)) {
                pm.insert("accessKey".into(), k.to_string());
            }
            Some(pm)
        }
        _ => None,
    }
}

fn extract_tumblr(host: &str, seg: &[&str]) -> Option<HashMap<String, String>> {
    let digits = |s: &str| !s.is_empty() && s.len() <= 24 && s.chars().all(|c| c.is_ascii_digit());
    let pm = |blog: &str, id: &str| {
        let mut m = one("id", id);
        m.insert("user".into(), blog.to_string());
        m
    };
    let sub = host.strip_suffix(".tumblr.com").filter(|s| *s != "www" && *s != "at" && !s.contains('.'));
    match (sub, seg) {
        (Some(blog), ["post", id, ..]) if digits(id) => Some(pm(blog, id)),
        (None, ["blog", "view", blog, id, ..]) if digits(id) && is_code(blog) => Some(pm(blog, id)),
        (None, [blog, id, ..]) if digits(id) && is_code(blog) => Some(pm(blog, id)),
        _ => None,
    }
}

fn extract_twitter(url: &reqwest::Url, seg: &[&str]) -> Option<HashMap<String, String>> {
    let digits = |s: &str| !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_digit());
    match seg {
        [_, "status" | "statuses", id, rest @ ..] if digits(id) => {
            let mut pm = one("id", id);
            if let ["video" | "photo", n, ..] = rest {
                if let Ok(n) = n.parse::<usize>() {
                    pm.insert("index".into(), n.to_string());
                }
            }
            Some(pm)
        }
        ["i", "bookmarks"] => url
            .query_pairs()
            .find(|(k, _)| k == "post_id")
            .map(|(_, v)| v.into_owned())
            .filter(|v| digits(v))
            .map(|v| one("id", &v)),
        _ => None,
    }
}

/// vimeo.com/ID, /ID/KEY, /video/ID, /channels/x/ID, /groups/x/videos/ID, player.vimeo.com/video/ID.
fn extract_vimeo(seg: &[&str]) -> Option<HashMap<String, String>> {
    let digits = |s: &str| !s.is_empty() && s.len() <= 12 && s.chars().all(|c| c.is_ascii_digit());
    let (id, pass) = match seg {
        ["video", id, rest @ ..] if digits(id) => (*id, rest.first().copied()),
        ["channels", _, id, ..] if digits(id) => (*id, None),
        ["groups", _, "videos", id, ..] if digits(id) => (*id, None),
        [id, rest @ ..] if digits(id) => (*id, rest.first().copied()),
        _ => return None,
    };
    let mut pm = one("id", id);
    if let Some(p) = pass.filter(|p| p.len() == 10 && p.chars().all(|c| c.is_ascii_hexdigit())) {
        pm.insert("password".into(), p.to_string());
    }
    Some(pm)
}

fn is_facebook_host(host: &str) -> bool {
    matches!(host, "facebook.com" | "m.facebook.com" | "web.facebook.com" | "fb.watch" | "fb.com")
}

/// facebook.com/reel/ID, /USER/videos/ID, /USER/videos/TEXT/ID, /watch/?v=ID, /video.php?v=ID,
/// /share/v/ID, /share/r/ID, fb.watch/SHORT.
fn extract_facebook(host: &str, url: &reqwest::Url, seg: &[&str]) -> Option<HashMap<String, String>> {
    let numeric = |s: &str| !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_digit());
    if host == "fb.watch" {
        return seg.first().filter(|s| is_code(s)).map(|s| one("shortLink", s));
    }
    let v = url.query_pairs().find(|(k, _)| k == "v").map(|(_, v)| v.into_owned());
    match seg {
        ["reel", id, ..] if numeric(id) => Some(one("id", id)),
        ["share", kind @ ("v" | "r"), id, ..] if is_code(id) => {
            let mut pm = one("id", id);
            pm.insert("shareType".into(), kind.to_string());
            Some(pm)
        }
        [_user, "videos", .., id] if numeric(id) => Some(one("id", id)),
        ["watch", ..] | ["video.php"] => v.filter(|v| numeric(v)).map(|v| {
            let mut pm = one("id", &v);
            pm.insert("watch".into(), "1".into());
            pm
        }),
        _ => None,
    }
}

fn one(key: &str, value: &str) -> HashMap<String, String> {
    let mut pm = HashMap::new();
    pm.insert(key.to_string(), value.to_string());
    pm
}

fn is_code(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// instagram.com/p/ID, /reel/ID, /reels/ID, /tv/ID, /user/p/ID, /share/ID, /share/reel/ID,
/// /stories/user/ID (истории без входа не скачать, но ссылку узнаём).
fn extract_instagram(seg: &[&str]) -> Option<HashMap<String, String>> {
    let kinds = ["p", "reel", "reels", "tv"];
    match seg {
        [k, id, ..] if kinds.contains(k) && is_code(id) => Some(one("postId", id)),
        ["share", k, id, ..] if kinds.contains(k) && is_code(id) => Some(one("shareId", id)),
        ["share", id, ..] if is_code(id) => Some(one("shareId", id)),
        [_user, k, id, ..] if kinds.contains(k) && is_code(id) => Some(one("postId", id)),
        ["stories", user, id, ..] if is_code(user) || user.contains('.') => {
            let mut pm = one("storyId", id);
            pm.insert("username".into(), user.to_string());
            Some(pm)
        }
        _ => None,
    }
}

/// threads.com/@user/post/CODE (и threads.net), /t/CODE, /share/ID.
fn extract_threads(seg: &[&str]) -> Option<HashMap<String, String>> {
    match seg {
        [user, "post", code, ..] if user.starts_with('@') && is_code(code) => {
            let mut pm = one("postId", code);
            let name = &user[1..];
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_') {
                pm.insert("user".into(), name.to_string());
            }
            Some(pm)
        }
        ["t", code, ..] if is_code(code) => Some(one("postId", code)),
        ["share", id, ..] if is_code(id) => Some(one("shareId", id)),
        _ => None,
    }
}

/// tiktok.com/@user/video/ID, /@user/photo/ID, /v/ID.html, /t/SHORT, vt.tiktok.com/SHORT.
fn extract_tiktok(host: &str, seg: &[&str]) -> Option<HashMap<String, String>> {
    let numeric = |s: &str| !s.is_empty() && s.len() <= 21 && s.chars().all(|c| c.is_ascii_digit());
    match seg {
        [_user, "video" | "photo", id, ..] if numeric(id) => Some(one("postId", id)),
        ["i18n", "share", "video", id, ..] if numeric(id) => Some(one("postId", id)),
        ["v", file, ..] => {
            let id = file.trim_end_matches(".html");
            numeric(id).then(|| one("postId", id))
        }
        ["t", short, ..] if is_code(short) => Some(one("shortLink", short)),
        [short] if (host.starts_with("vt.") || host.starts_with("vm.")) && is_code(short) => {
            Some(one("shortLink", short))
        }
        _ => None,
    }
}

fn is_vk_host(host: &str) -> bool {
    let h = host.trim_start_matches("m.");
    matches!(h, "vk.com" | "vk.ru" | "vkvideo.ru" | "vkontakte.ru")
}

/// vk.com/video-123_456, /clip-123_456, /video123_456_KEY, а также ?z=video-123_456.
fn extract_vk(url: &reqwest::Url, seg: &[&str]) -> Option<HashMap<String, String>> {
    let re = regex::Regex::new(r"^(?:video|clip)(-?\d{1,12})_(\d{1,12})(?:_([0-9a-fA-F]{1,24}))?").ok()?;
    let z = url
        .query_pairs()
        .find(|(k, _)| k == "z")
        .map(|(_, v)| v.into_owned());
    let candidates = z.into_iter().chain(seg.iter().map(|s| s.to_string()));
    for c in candidates {
        if let Some(m) = re.captures(&c) {
            let mut pm = one("ownerId", &m[1]);
            pm.insert("videoId".into(), m[2].to_string());
            if let Some(k) = m.get(3) {
                pm.insert("accessKey".into(), k.as_str().to_string());
            }
            return Some(pm);
        }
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

    fn get(u: &str, key: &str) -> (String, String) {
        let p = extract(u).expect(u);
        (p.host.clone(), p.pattern_match.get(key).cloned().unwrap_or_default())
    }

    #[test]
    fn bilibili_bluesky_dailymotion_links() {
        let p = extract("https://www.bilibili.com/video/BV1xx411c7mD/?p=2&spm=1").unwrap();
        assert_eq!((p.host.as_str(), p.pattern_match["comId"].as_str(), p.pattern_match["partId"].as_str()), ("bilibili", "BV1xx411c7mD", "2"));
        assert_eq!(get("https://b23.tv/AbC12", "comShortLink"), ("bilibili".into(), "AbC12".into()));
        assert_eq!(get("https://www.bilibili.tv/en/video/2009839870", "tvId").1, "2009839870");
        let p = extract("https://bsky.app/profile/someone.bsky.social/post/3l2abcxyz").unwrap();
        assert_eq!((p.host.as_str(), p.pattern_match["user"].as_str(), p.pattern_match["post"].as_str()), ("bluesky", "someone.bsky.social", "3l2abcxyz"));
        assert_eq!(get("https://www.dailymotion.com/video/x8abcd1", "id"), ("dailymotion".into(), "x8abcd1".into()));
        assert_eq!(get("https://dai.ly/x8abcd1", "id").1, "x8abcd1");
        assert_eq!(get("https://www.dailymotion.com/embed/video/x8abcd1_title", "id").1, "x8abcd1");
    }

    #[test]
    fn loom_newgrounds_ok_pinterest_links() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(get(&format!("https://www.loom.com/share/{}", id), "id"), ("loom".into(), id.into()));
        assert_eq!(get(&format!("https://www.loom.com/share/my-title-{}?sid=1", id), "id").1, id);
        assert_eq!(get("https://www.newgrounds.com/portal/view/123456", "id"), ("newgrounds".into(), "123456".into()));
        assert_eq!(get("https://www.newgrounds.com/audio/listen/98765", "audioId").1, "98765");
        assert_eq!(get("https://ok.ru/video/1234567890", "id"), ("ok".into(), "1234567890".into()));
        assert_eq!(get("https://m.ok.ru/videoembed/12345", "id").1, "12345");
        assert_eq!(get("https://www.pinterest.com/pin/123456789/", "id"), ("pinterest".into(), "123456789".into()));
        assert_eq!(get("https://ru.pinterest.com/pin/title--123456789/", "id").1, "title--123456789");
        assert_eq!(get("https://pin.it/AbCd12", "shortLink"), ("pinterest".into(), "AbCd12".into()));
    }

    #[test]
    fn reddit_rutube_snapchat_soundcloud_links() {
        let p = extract("https://www.reddit.com/r/Videos/comments/1abc2de/some_title/").unwrap();
        assert_eq!((p.host.as_str(), p.pattern_match["id"].as_str(), p.pattern_match["sub"].as_str()), ("reddit", "1abc2de", "Videos"));
        assert_eq!(get("https://old.reddit.com/comments/1abc2de", "id").1, "1abc2de");
        assert_eq!(get("https://www.reddit.com/r/Videos/s/AbCdEf123", "shareId").1, "AbCdEf123");
        assert_eq!(get("https://v.redd.it/abc123xyz", "shortId").1, "abc123xyz");
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(get(&format!("https://rutube.ru/video/{}/", id), "id"), ("rutube".into(), id.into()));
        assert_eq!(get(&format!("https://rutube.ru/video/private/{}/?p=KeY_1", id), "key").1, "KeY_1");
        assert_eq!(get(&format!("https://rutube.ru/shorts/{}", id), "id").1, id);
        assert_eq!(get("https://www.snapchat.com/spotlight/W7_EDlXWTBiXAEEniNoMPwAAYc", "spotlightId").1, "W7_EDlXWTBiXAEEniNoMPwAAYc");
        assert_eq!(get("https://www.snapchat.com/add/some.user", "username"), ("snapchat".into(), "some.user".into()));
        assert_eq!(get("https://t.snapchat.com/AbC123", "shortLink").1, "AbC123");
        let p = extract("https://soundcloud.com/artist-name/track-name/s-AbC12").unwrap();
        assert_eq!((p.pattern_match["author"].as_str(), p.pattern_match["song"].as_str(), p.pattern_match["accessKey"].as_str()), ("artist-name", "track-name", "AbC12"));
        assert_eq!(get("https://on.soundcloud.com/AbCdE", "shortLink"), ("soundcloud".into(), "AbCdE".into()));
        assert!(extract("https://soundcloud.com/artist-name/sets").is_none());
    }

    #[test]
    fn streamable_tumblr_twitch_twitter_vimeo_links() {
        assert_eq!(get("https://streamable.com/abc12", "id"), ("streamable".into(), "abc12".into()));
        assert_eq!(get("https://streamable.com/e/abc12", "id").1, "abc12");
        let p = extract("https://someblog.tumblr.com/post/123456789/some-title").unwrap();
        assert_eq!((p.host.as_str(), p.pattern_match["user"].as_str(), p.pattern_match["id"].as_str()), ("tumblr", "someblog", "123456789"));
        assert_eq!(get("https://www.tumblr.com/someblog/123456789", "user").1, "someblog");
        assert_eq!(get("https://clips.twitch.tv/FunnyClipSlug-abc", "clip"), ("twitch".into(), "FunnyClipSlug-abc".into()));
        assert_eq!(get("https://www.twitch.tv/streamer/clip/FunnyClipSlug-abc?x=1", "clip").1, "FunnyClipSlug-abc");
        assert_eq!(get("https://x.com/user/status/1866548458491846706", "id"), ("twitter".into(), "1866548458491846706".into()));
        assert_eq!(get("https://twitter.com/user/status/1866548458491846706/video/2", "index").1, "2");
        assert_eq!(get("https://vimeo.com/76979871", "id"), ("vimeo".into(), "76979871".into()));
        assert_eq!(get("https://vimeo.com/76979871/abcdef1234", "password").1, "abcdef1234");
        assert_eq!(get("https://player.vimeo.com/video/76979871", "id").1, "76979871");
        assert_eq!(get("https://vimeo.com/channels/staffpicks/76979871", "id").1, "76979871");
    }

    #[test]
    fn facebook_links() {
        for u in [
            "https://www.facebook.com/reel/1234567890123",
            "https://www.facebook.com/someone/videos/1234567890123/",
            "https://m.facebook.com/someone/videos/some-title/1234567890123",
            "https://www.facebook.com/watch/?v=1234567890123",
            "https://web.facebook.com/video.php?v=1234567890123",
        ] {
            assert_eq!(get(u, "id"), ("facebook".into(), "1234567890123".into()), "{}", u);
        }
        let p = extract("https://www.facebook.com/share/v/1AbCdEf9/").unwrap();
        assert_eq!(p.pattern_match["shareType"], "v");
        assert_eq!(p.pattern_match["id"], "1AbCdEf9");
        assert_eq!(get("https://fb.watch/abcDEF123/", "shortLink").1, "abcDEF123");
        assert!(extract("https://www.facebook.com/someone").is_none());
    }

    #[test]
    fn instagram_links() {
        for u in [
            "https://www.instagram.com/p/DAbc123_-x/",
            "https://instagram.com/reel/DAbc123_-x/?igsh=xyz",
            "https://www.instagram.com/reels/DAbc123_-x",
            "https://www.instagram.com/someone/p/DAbc123_-x/",
        ] {
            assert_eq!(get(u, "postId"), ("instagram".into(), "DAbc123_-x".into()));
        }
        assert_eq!(get("https://www.instagram.com/share/reel/BAx9z/", "shareId").1, "BAx9z");
        assert_eq!(get("https://www.instagram.com/stories/some.user/3456/", "storyId").1, "3456");
        assert!(extract("https://www.instagram.com/someone/").is_none());
    }

    #[test]
    fn threads_links() {
        for u in [
            "https://www.threads.net/@some.user/post/DAbc123_-x",
            "https://www.threads.com/@some.user/post/DAbc123_-x/?xmt=AQF",
            "https://threads.com/@some.user/post/DAbc123_-x/media",
            "https://www.threads.net/t/DAbc123_-x/",
        ] {
            assert_eq!(get(u, "postId"), ("threads".into(), "DAbc123_-x".into()), "{}", u);
        }
        assert_eq!(get("https://www.threads.com/@some.user/post/DAbc123_-x", "user").1, "some.user");
        assert_eq!(get("https://www.threads.com/share/AbC12x/", "shareId").1, "AbC12x");
        assert!(extract("https://www.threads.com/@some.user").is_none());
    }

    #[test]
    fn tiktok_links() {
        assert_eq!(
            get("https://www.tiktok.com/@user.name/video/7412345678901234567?is_from_webapp=1", "postId"),
            ("tiktok".into(), "7412345678901234567".into())
        );
        assert_eq!(get("https://www.tiktok.com/@u/photo/7412345678901234567", "postId").1, "7412345678901234567");
        assert_eq!(get("https://vt.tiktok.com/ZSabc123/", "shortLink").1, "ZSabc123");
        assert_eq!(get("https://vm.tiktok.com/ZMabc123", "shortLink").1, "ZMabc123");
        assert_eq!(get("https://www.tiktok.com/t/ZTabc123/", "shortLink").1, "ZTabc123");
        assert_eq!(get("https://m.tiktok.com/v/7412345678901234567.html", "postId").1, "7412345678901234567");
    }

    #[test]
    fn vk_links() {
        let p = extract("https://vk.com/video-12345_456239017").unwrap();
        assert_eq!(p.host, "vk");
        assert_eq!(p.pattern_match["ownerId"], "-12345");
        assert_eq!(p.pattern_match["videoId"], "456239017");
        let p = extract("https://vkvideo.ru/video123_456?list=ln-abc").unwrap();
        assert_eq!(p.pattern_match["ownerId"], "123");
        let p = extract("https://vk.com/clip-1_2").unwrap();
        assert_eq!(p.pattern_match["videoId"], "2");
        let p = extract("https://vk.com/video-1_2_abcdef12").unwrap();
        assert_eq!(p.pattern_match["accessKey"], "abcdef12");
        let p = extract("https://vk.com/feed?z=video-77_88%2Fpl_cat_trends").unwrap();
        assert_eq!(p.pattern_match["ownerId"], "-77");
        assert_eq!(p.pattern_match["videoId"], "88");
        let p = extract("https://m.vk.com/video-1_2").unwrap();
        assert_eq!(p.host, "vk");
        assert!(extract("https://vk.com/id1").is_none());
    }
}
