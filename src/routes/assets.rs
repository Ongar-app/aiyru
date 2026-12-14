//! Шрифты, эмблема и значки приложения, встроенные в программу (отдельные файлы рядом не нужны).
//! Шрифты Lora и Commissioner (лицензия SIL OFL) — те же, что на alshekey.kz.

use axum::{
    extract::Path,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};

const LORA_BOLD: &[u8] = include_bytes!("../../assets/fonts/Lora-Bold.woff2");
const COMM_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Commissioner-Regular.woff2");
const COMM_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Commissioner-Medium.woff2");
pub const EMBLEM_SVG: &str = include_str!("../../assets/emblem.svg");

// GET /assets/:name
pub async fn asset_handler(Path(name): Path<String>) -> Response {
    let (ct, body): (&str, &'static [u8]) = match name.as_str() {
        "lora-bold.woff2" => ("font/woff2", LORA_BOLD),
        "commissioner-regular.woff2" => ("font/woff2", COMM_REGULAR),
        "commissioner-medium.woff2" => ("font/woff2", COMM_MEDIUM),
        "emblem.svg" => ("image/svg+xml", EMBLEM_SVG.as_bytes()),
        "favicon.svg" => ("image/svg+xml", favicon().as_bytes()),
        "icon-180.png" => ("image/png", super::pwa::ICON_180),
        "icon-192.png" => ("image/png", super::pwa::ICON_192),
        "icon-512.png" => ("image/png", super::pwa::ICON_512),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, ct),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        body,
    )
        .into_response()
}

/// Значок вкладки: та же эмблема на коричневом круге, чтобы была видна на светлом фоне.
fn favicon() -> &'static str {
    static F: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    F.get_or_init(|| {
        EMBLEM_SVG.replacen("</defs>", "</defs><circle cx=\"32\" cy=\"32\" r=\"32\" fill=\"#653728\"/>", 1)
    })
}
