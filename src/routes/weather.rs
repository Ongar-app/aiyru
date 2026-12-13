//! Погода для шапки страницы (так же, как в SecureGov Cabinet): Open-Meteo, без ключа.
//!
//! Город задаётся в .env: WEATHER_CITY, WEATHER_LAT, WEATHER_LON (по умолчанию Астана).
//! WEATHER_OFF=1 выключает погоду. Ответ сервиса кэшируется на 30 минут.

use axum::response::{IntoResponse, Json, Response};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";
const TTL_OK: Duration = Duration::from_secs(30 * 60);
const TTL_ERR: Duration = Duration::from_secs(10 * 60);

struct Cache {
    at: Option<Instant>,
    data: Value,
    ok: bool,
}

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Cache { at: None, data: Value::Null, ok: false }))
}

struct Place {
    city: String,
    lat: f64,
    lon: f64,
}

fn place() -> Option<Place> {
    if std::env::var("WEATHER_OFF").map(|v| v == "1").unwrap_or(false) {
        return None;
    }
    let num = |k: &str, d: f64| std::env::var(k).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(d);
    Some(Place {
        city: std::env::var("WEATHER_CITY").unwrap_or_else(|_| "Астана".into()),
        lat: num("WEATHER_LAT", 51.1801),
        lon: num("WEATHER_LON", 71.4460),
    })
}

async fn fetch(p: &Place) -> Result<Value, String> {
    let url = format!(
        "{FORECAST}?latitude={:.4}&longitude={:.4}\
&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m,is_day\
&wind_speed_unit=ms&timezone=auto",
        p.lat, p.lon
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(&url).send().await.map_err(|e| format!("нет связи с сервисом погоды: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("сервис погоды ответил {}", resp.status()));
    }
    let v: Value = resp.json().await.map_err(|e| e.to_string())?;
    let cur = v.get("current").filter(|c| c.is_object()).ok_or("пустой ответ сервиса погоды")?;
    let n = |k: &str| cur.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
    Ok(json!({
        "temp": n("temperature_2m"),
        "feels": n("apparent_temperature"),
        "hum": n("relative_humidity_2m"),
        "wind": n("wind_speed_10m"),
        "code": n("weather_code") as i64,
        "day": n("is_day") >= 1.0,
        "at": cur.get("time").cloned().unwrap_or(Value::Null),
    }))
}

// GET /weather
pub async fn weather_handler() -> Response {
    let Some(p) = place() else {
        return Json(json!({ "off": true })).into_response();
    };
    let mut c = cache().lock().await;
    let ttl = if c.ok { TTL_OK } else { TTL_ERR };
    if c.at.map_or(true, |t| t.elapsed() > ttl) {
        match fetch(&p).await {
            Ok(now) => {
                c.data = now;
                c.ok = true;
            }
            Err(e) => {
                tracing::warn!("погода: {}", e);
                c.data = Value::Null;
                c.ok = false;
            }
        }
        c.at = Some(Instant::now());
    }
    Json(json!({ "city": p.city, "now": c.data })).into_response()
}
