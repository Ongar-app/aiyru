use std::collections::HashMap;

pub fn testers() -> HashMap<&'static str, Box<dyn Fn(&HashMap<String, String>) -> bool + Send + Sync>> {
    let mut map: HashMap<&'static str, Box<dyn Fn(&HashMap<String, String>) -> bool + Send + Sync>> = HashMap::new();

    map.insert("youtube", Box::new(|p| {
        p.get("id").map_or(false, |v| v.len() <= 11)
    }));

    map.insert("bilibili", Box::new(|p| {
        p.get("comId").map_or(false, |v| v.len() <= 12)
            || p.get("comShortLink").map_or(false, |v| v.len() <= 16)
            || p.get("tvId").map_or(false, |v| v.len() <= 24)
    }));

    map.insert("bluesky", Box::new(|p| {
        p.get("user").map_or(false, |v| v.len() <= 253) && p.get("post").map_or(false, |v| v.len() <= 20)
    }));

    map.insert("dailymotion", Box::new(|p| p.get("id").map_or(false, |v| v.len() <= 20)));

    map.insert("loom", Box::new(|p| p.get("id").map_or(false, |v| v.len() <= 32)));
    map.insert("newgrounds", Box::new(|p| {
        p.get("id").map_or(false, |v| v.len() <= 12) || p.get("audioId").map_or(false, |v| v.len() <= 12)
    }));
    map.insert("ok", Box::new(|p| p.get("id").map_or(false, |v| v.len() <= 16)));
    map.insert("pinterest", Box::new(|p| {
        p.get("id").map_or(false, |v| v.len() <= 128) || p.get("shortLink").map_or(false, |v| v.len() <= 32)
    }));

    map.insert("reddit", Box::new(|p| {
        p.get("id").map_or(false, |v| v.len() <= 12)
            || p.get("shareId").map_or(false, |v| v.len() <= 16)
            || p.get("shortId").map_or(false, |v| v.len() <= 16)
    }));
    map.insert("rutube", Box::new(|p| {
        p.get("id").map_or(false, |v| v.len() == 32) || p.get("yappyId").map_or(false, |v| v.len() <= 64)
    }));
    map.insert("snapchat", Box::new(|p| {
        p.get("spotlightId").map_or(false, |v| v.len() <= 128)
            || p.get("username").map_or(false, |v| v.len() <= 32)
            || p.get("shortLink").map_or(false, |v| v.len() <= 16)
    }));
    map.insert("soundcloud", Box::new(|p| {
        (p.get("author").map_or(false, |v| v.len() <= 255) && p.get("song").map_or(false, |v| v.len() <= 255))
            || p.get("shortLink").map_or(false, |v| v.len() <= 32)
    }));

    map.insert("streamable", Box::new(|p| p.get("id").map_or(false, |v| v.len() <= 12)));
    map.insert("tumblr", Box::new(|p| p.get("id").map_or(false, |v| v.len() <= 24) && p.get("user").map_or(false, |v| v.len() <= 64)));
    map.insert("twitch", Box::new(|p| p.get("clip").map_or(false, |v| v.len() <= 100)));
    map.insert("twitter", Box::new(|p| p.get("id").map_or(false, |v| v.len() <= 20)));
    map.insert("vimeo", Box::new(|p| p.get("id").map_or(false, |v| v.len() <= 12)));

    map.insert("facebook", Box::new(|p| {
        p.get("id").map_or(false, |v| v.len() <= 20) || p.get("shortLink").map_or(false, |v| v.len() <= 20)
    }));

    map.insert("instagram", Box::new(|p| {
        p.get("postId").map_or(false, |v| v.len() <= 48)
            || p.get("shareId").map_or(false, |v| v.len() <= 16)
            || (p.get("username").map_or(false, |v| v.len() <= 30) && p.get("storyId").map_or(false, |v| v.len() <= 24))
    }));

    map.insert("threads", Box::new(|p| {
        p.get("postId").map_or(false, |v| v.len() <= 48) || p.get("shareId").map_or(false, |v| v.len() <= 32)
    }));

    map.insert("tiktok", Box::new(|p| {
        p.get("postId").map_or(false, |v| v.len() <= 21) || p.get("shortLink").map_or(false, |v| v.len() <= 21)
    }));

    map.insert("vk", Box::new(|p| {
        p.get("ownerId").map_or(false, |v| v.len() <= 13) && p.get("videoId").map_or(false, |v| v.len() <= 12)
    }));

    map
}