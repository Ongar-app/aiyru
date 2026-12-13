mod config;
mod ui;
mod routes;
mod processing;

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
    let state = Arc::new(AppState {
        config: Arc::new(RwLock::new(config.clone())),
        start_time,
    });

    let cors = CorsLayer::very_permissive();

    let app = Router::new()
        .route("/", get(routes::root_handler))
        .route("/", post(routes::main_handler))
        .route("/session", post(routes::session_handler))
        .route("/tunnel", get(routes::tunnel_handler))
        .layer(cors)
        .layer(RequestBodyLimitLayer::new(1024))
        .with_state(state.clone());

    let addr = format!("{}:{}", config.listen_address, config.api_port);
    tracing::info!("Запуск Aiyru API на {}", addr);

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}