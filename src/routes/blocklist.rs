//! Ссылки, убранные по жалобе правообладателя.
//!
//! Файл blocked-links.txt рядом с программой (или путь из BLOCKLIST_PATH):
//! по одной записи в строке — ссылка целиком или её часть, например номер
//! видео YouTube `dQw4w9WgXcQ`. Строки с # — комментарии. Файл читается
//! заново при каждом запросе, поэтому перезапускать Aiyru не нужно.

fn path() -> String {
    std::env::var("BLOCKLIST_PATH").unwrap_or_else(|_| "blocked-links.txt".into())
}

/// Совпадает ли ссылка с одной из записей списка.
pub fn is_blocked(url: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(path()) else {
        return false;
    };
    matches(&text, url)
}

fn matches(list: &str, url: &str) -> bool {
    list.lines()
        .map(str::trim)
        .filter(|l| l.chars().count() >= 5 && !l.starts_with('#')) // слишком короткая запись заблокировала бы всё
        .any(|l| url.contains(l))
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn blocks_by_part_of_link() {
        let list = "# жалоба от 13.12.2026\n dQw4w9WgXcQ \n\n";
        assert!(matches(list, "https://youtu.be/dQw4w9WgXcQ?si=1"));
        assert!(!matches(list, "https://youtu.be/other"));
        assert!(!matches("# только комментарий", "https://youtu.be/x"));
        assert!(!matches("be", "https://youtu.be/x"));
    }
}
