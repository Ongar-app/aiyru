//! Всё, что нужно, чтобы Aiyru можно было установить на телефон или компьютер
//! как приложение (PWA): описание приложения, значки и service worker.

use axum::{
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};

pub const ICON_180: &[u8] = include_bytes!("../../assets/icons/icon-180.png");
pub const ICON_192: &[u8] = include_bytes!("../../assets/icons/icon-192.png");
pub const ICON_512: &[u8] = include_bytes!("../../assets/icons/icon-512.png");
const SW_JS: &str = include_str!("../../assets/sw.js");

// GET /manifest.webmanifest
pub async fn manifest_handler() -> Response {
    let manifest = serde_json::json!({
        "id": "/",
        "name": "Aiyru",
        "short_name": "Aiyru",
        "description": "Aiyru — извлекаем видео по ссылке / сілтеме арқылы бейне жүктеу / download videos by link",
        "lang": "ru",
        "start_url": "/",
        "scope": "/",
        "display": "standalone",
        "orientation": "any",
        "background_color": "#FFF8F2",
        "theme_color": "#FFF8F2",
        "categories": ["utilities", "multimedia"],
        // «Поделиться → Aiyru» на Android: ссылка приходит на главную в ?url= / ?text=.
        "share_target": { "action": "/", "method": "GET", "params": { "title": "title", "text": "text", "url": "url" } },
        "icons": [
            { "src": "/assets/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any" },
            { "src": "/assets/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any" },
            { "src": "/assets/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "maskable" },
            { "src": "/assets/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
        ]
    });
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/manifest+json"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        manifest.to_string(),
    )
        .into_response()
}

// GET /sw.js — лежит в корне, чтобы работать для всего сайта.
// Номер сборки внутри: после обновления Aiyru старая оболочка в кэше заменяется.
pub async fn sw_handler() -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        SW_JS.replace("{{BUILD}}", env!("AIYRU_COMMIT")),
    )
        .into_response()
}
