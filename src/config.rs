use std::collections::HashSet;
use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub api_url: String,
    pub api_port: u16,
    pub listen_address: String,
    pub cors_wildcard: bool,
    pub cors_url: Option<String>,
    pub enabled_services: HashSet<String>,
    pub stream_lifespan: u64,
    pub duration_limit: u64,
    pub rate_limit_window: u64,
    pub rate_limit_max: u32,
    pub tunnel_port: u16,
    pub session_enabled: bool,
    pub jwt_lifetime: u64,
}

impl Config {
    pub fn from_env() -> Self {
        let all_services: HashSet<String> = [
            "bilibili","bluesky","dailymotion","facebook","instagram",
            "loom","newgrounds","ok","pinterest","reddit","rutube",
            "snapchat","soundcloud","streamable","threads","tiktok","tumblr",
            "twitch","twitter","vimeo","vk","youtube",
        ].iter().map(|s| s.to_string()).collect();

        let disabled: Vec<String> = env::var("DISABLED_SERVICES")
            .map(|s| s.split(',').map(|x| x.trim().to_string()).collect())
            .unwrap_or_default();
        let enabled = all_services.iter()
            .filter(|s| !disabled.contains(s)).cloned().collect();

        let cors_wildcard = env::var("CORS_WILDCARD").map(|v| v != "0").unwrap_or(true);
        let session_enabled = env::var("TURNSTILE_SITEKEY").is_ok()
            && env::var("TURNSTILE_SECRET").is_ok()
            && env::var("JWT_SECRET").is_ok();

        Self {
            api_url: env::var("API_URL").unwrap_or_default(),
            api_port: env::var("API_PORT").unwrap_or_else(|_| "9000".to_string()).parse().unwrap_or(9000),
            listen_address: env::var("API_LISTEN_ADDRESS").unwrap_or_else(|_| "0.0.0.0".into()),
            cors_wildcard,
            cors_url: env::var("CORS_URL").ok(),
            enabled_services: enabled,
            stream_lifespan: env::var("TUNNEL_LIFESPAN").unwrap_or_else(|_| "90".to_string()).parse().unwrap_or(90),
            duration_limit: env::var("DURATION_LIMIT").unwrap_or_else(|_| "10800".to_string()).parse().unwrap_or(10800),
            rate_limit_window: env::var("RATELIMIT_WINDOW").unwrap_or_else(|_| "60".to_string()).parse().unwrap_or(60),
            rate_limit_max: env::var("RATELIMIT_MAX").unwrap_or_else(|_| "20".to_string()).parse().unwrap_or(20),
            tunnel_port: 0,
            session_enabled,
            jwt_lifetime: env::var("JWT_EXPIRY").unwrap_or_else(|_| "120".to_string()).parse().unwrap_or(120),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.session_enabled {
            let secret = env::var("JWT_SECRET").unwrap_or_default();
            if secret.len() < 16 {
                return Err("JWT_SECRET слишком короткий (минимум 16 символов)".into());
            }
        }
        Ok(())
    }
}