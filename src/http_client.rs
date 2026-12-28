//! Единый глобальный HTTP-клиент (`OnceLock<reqwest::Client>`) с connection pooling,
//! HTTP/2, сжатием `gzip` + `brotli` и жёсткими таймаутами для всех сетевых модулей SpotiRust.

use crate::auth::WEB_UA;
use reqwest::Client;
use std::sync::OnceLock;
use std::time::Duration;

/// Быстрый клиент для поиска аудио, текстов (LRCLIB / Genius), SoundCloud и карточек артистов:
/// жёсткие таймауты `connect_timeout = 3s`, `timeout = 5s` не дают зависшему провайдеру тормозить старт трека.
pub fn fast_search_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(WEB_UA)
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(16)
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

/// Основной API-клиент для медиатеки (Spotify Web API / GraphQL Pathfinder / общие запросы):
/// HTTP/2 + pooling + gzip/brotli, `connect_timeout = 3s`, `timeout = 12s`.
pub fn api_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(WEB_UA)
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(16)
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

/// Клиент для длительных аудио-стримов (Range-прокси, скачивание треков в кэш):
/// без общего `timeout` (чтобы не рвать длинный трек), с быстрым `connect_timeout = 3s`
/// и отключённым HTTP-сжатием (`no_gzip/no_deflate/no_brotli`), чтобы `Content-Length`
/// всегда точно совпадал с байтами потока (фикс iOS HTML5 код 2).
pub fn stream_client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(WEB_UA)
            .no_gzip()
            .no_deflate()
            .no_brotli()
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(16)
            .connect_timeout(Duration::from_secs(3))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}
