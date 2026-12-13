use std::collections::HashMap;

pub fn testers() -> HashMap<&'static str, Box<dyn Fn(&HashMap<String, String>) -> bool + Send + Sync>> {
    let mut map: HashMap<&'static str, Box<dyn Fn(&HashMap<String, String>) -> bool + Send + Sync>> = HashMap::new();

    map.insert("youtube", Box::new(|p| {
        p.get("id").map_or(false, |v| v.len() <= 11)
    }));

    map
}