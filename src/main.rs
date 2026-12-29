mod config;
mod ui;
mod routes;
mod processing;
mod plan;

use axum::{Router, routing::{get, post}};
use config::Config;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_http::cors::CorsLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tracing_subscriber::EnvFilter;

pub struct AppState {
    pub config: Arc<RwLock<Config>>,
    pub start_time: i64,
    /// Установлен ли ffmpeg (нужен, чтобы склеивать видео и звук).
    pub ffmpeg: bool,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    if let Err(e) = dotenvy::dotenv() {
        tracing::warn!(".env файл не найден: {}", e);
    }

    // aiyru issue-code 30 — выпустить премиум-код на 30 дней.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("issue-code") {
        let days: i64 = args.get(2).and_then(|d| d.parse().ok()).unwrap_or(30);
        match std::env::var("PREMIUM_SECRET").ok().filter(|s| s.len() >= 16) {
            Some(secret) => println!("{}", plan::issue_code(&secret, days)),
            None => {
                eprintln!("Задайте PREMIUM_SECRET (не короче 16 символов) в .env");
                std::process::exit(1);
            }
        }
        return;
    }

    let config = Config::from_env();
    if let Err(e) = config.validate() {
        tracing::error!("Ошибка валидации конфигурации: {}", e);
        std::process::exit(1);
    }

    if config.api_url.is_empty() {
        tracing::error!("API_URL не установлен");
        std::process::exit(1);
    }

    let start_time = chrono::Utc::now().timestamp_millis();
    let ffmpeg = routes::merge::ffmpeg_available().await;
    // Временные файлы с сервера удаляются сами: остатки прошлого запуска сразу, новые по расписанию.
    routes::merge::start_cleanup();
    if ffmpeg {
        tracing::info!("ffmpeg найден: видео и звук будут склеиваться в один файл");
    } else {
        tracing::warn!(
            "ffmpeg не найден ({}): видео со звуком будет только в обычном качестве. \
             Установите ffmpeg (Windows: winget install Gyan.FFmpeg) и перезапустите Aiyru",
            routes::merge::ffmpeg_path()
        );
    }
    let state = Arc::new(AppState {
        config: Arc::new(RwLock::new(config.clone())),
        start_time,
        ffmpeg,
    });

    let cors = CorsLayer::very_permissive();

    let app = Router::new()
        .route("/", get(routes::root_handler))
        .route("/", post(routes::main_handler))
        .route("/session", post(routes::session_handler))
        .route("/tunnel", get(routes::tunnel_handler))
        .route("/merge/start", post(routes::merge::start_handler))
        .route("/merge/status", get(routes::merge::status_handler))
        .route("/merge/file", get(routes::merge::file_handler))
        .route("/montage/probe", post(routes::montage::probe_handler))
        .route("/montage/start", post(routes::montage::start_handler))
        .route("/montage/status", get(routes::montage::status_handler))
        .route("/montage/file", get(routes::montage::file_handler))
        .route("/montage/media", get(routes::montage::media_handler))
        .route("/montage/frame", get(routes::montage::frame_handler))
        .route("/montage/say", post(routes::montage::say_handler))
        .route("/files/media", get(routes::files::media_handler))
        .route("/voices/sample", get(routes::dub::sample_handler))
        .route("/montage", get(routes::page_handler))
        .route("/offer", get(routes::page_handler))
        .route("/rightholders", get(routes::page_handler))
        .route("/premium", get(routes::page_handler))
        .route("/library", get(routes::page_handler))
        .route("/guide", get(routes::page_handler))
        .route("/plan", get(routes::plan_handler))
        .route("/playlist", post(routes::playlist_handler))
        .route("/subtitles", get(routes::subtitles::handler))
        .route("/weather", get(routes::weather::weather_handler))
        .route("/assets/:name", get(routes::assets::asset_handler))
        .route("/manifest.webmanifest", get(routes::pwa::manifest_handler))
        .route("/sw.js", get(routes::pwa::sw_handler))
        // Ссылки YouTube длинные (до 2–3 КБ каждая), а в задании склейки их две.
        .layer(RequestBodyLimitLayer::new(64 * 1024))
        // Пересказ может прийти с текстом распознанной речи: ему можно больше.
        .route("/summary", post(routes::summary::handler).layer(RequestBodyLimitLayer::new(2 * 1024 * 1024)))
        // Свой звук или музыка для монтажа: файл приходит телом запроса.
        // Своё видео или звук: вход для всех функций наравне со ссылкой.
        .route("/files/upload", post(routes::files::upload_handler).layer(RequestBodyLimitLayer::new(routes::files::max_upload() as usize + 1024)))
        .route("/montage/upload", post(routes::montage::upload_handler).layer(RequestBodyLimitLayer::new(routes::montage::MAX_UPLOAD + 1024)))
        .layer(cors)
        .with_state(state.clone());

    let addr = format!("{}:{}", config.listen_address, config.api_port);
    tracing::info!("Запуск Aiyru API на {} (сборка {})", addr, env!("AIYRU_COMMIT"));
    match processing::services::common::youtube_proxy() {
        Some(p) => tracing::info!("YouTube идёт через прокси {}", p),
        None => tracing::info!("YouTube идёт напрямую (YOUTUBE_PROXY не задан)"),
    }

    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!(
                "Не удалось занять адрес {}: {}. Скорее всего, Aiyru уже запущен в другом окне: закройте его и запустите снова.",
                addr, e
            );
            std::process::exit(1);
        }
    };
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>())
        .await
        .unwrap();
}