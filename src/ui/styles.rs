pub const STYLE: &str = r#"
* { box-sizing: border-box; margin: 0; padding: 0; font-family: 'Circular', 'Spotify Mix', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; }
html, body { background: #000000; color: #FFFFFF; user-select: none; -webkit-tap-highlight-color: transparent; overflow: hidden; height: 100%; width: 100%; }
.shell { display: flex; flex-direction: column; height: 100vh; width: 100vw; background: #000000; position: relative; }

/* === КАСТОМНЫЕ ТОНКИЕ СКРОЛЛБАРЫ SPOTIFY === */
::-webkit-scrollbar { width: 8px; height: 8px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb { background: rgba(130, 130, 130, 0.25); border-radius: 4px; }
*:hover::-webkit-scrollbar-thumb { background: rgba(160, 160, 160, 0.45); }
::-webkit-scrollbar-thumb:hover { background: rgba(200, 200, 200, 0.65); }

/* === АНИМИРОВАННЫЙ ЗЕЛЁНЫЙ ЭКВАЛАЙЗЕР === */
.eq-bars { display: inline-flex; align-items: flex-end; justify-content: center; gap: 2px; width: 14px; height: 14px; }
.eq-bars span { display: block; width: 3px; height: 4px; background: #1DB954; border-radius: 1px; }
.eq-bars.playing span:nth-child(1) { animation: spEq1 0.85s ease-in-out infinite; }
.eq-bars.playing span:nth-child(2) { animation: spEq2 0.68s ease-in-out infinite; }
.eq-bars.playing span:nth-child(3) { animation: spEq3 0.95s ease-in-out infinite; }
@keyframes spEq1 { 0%, 100% { height: 4px; } 50% { height: 13px; } }
@keyframes spEq2 { 0%, 100% { height: 12px; } 45% { height: 4px; } 80% { height: 14px; } }
@keyframes spEq3 { 0%, 100% { height: 6px; } 35% { height: 14px; } 70% { height: 5px; } }

/* === 1. ВЕРХНЯЯ ПАНЕЛЬ (TOPBAR 64px) === */
.topbar { height: 64px; padding: 8px 16px; display: flex; align-items: center; justify-content: space-between; gap: 12px; background: #000000; flex-shrink: 0; position: relative; z-index: 30; }
.topbar-left { display: flex; align-items: center; gap: 8px; min-width: 140px; }
.nav-arrow { width: 32px; height: 32px; border-radius: 999px; background: #121212; border: none; color: #FFFFFF; display: flex; align-items: center; justify-content: center; cursor: pointer; transition: background 0.15s, opacity 0.15s; }
.nav-arrow:hover:not(:disabled) { background: #1f1f1f; }
.nav-arrow:disabled { opacity: 0.35; cursor: default; }

.topbar-center { flex: 1; max-width: 560px; display: flex; align-items: center; gap: 8px; }
.home-circle { width: 46px; height: 46px; border-radius: 999px; background: #1f1f1f; border: none; color: #b3b3b3; display: flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0; transition: transform 0.12s, background 0.15s, color 0.15s; }
.home-circle:hover { background: #2a2a2a; color: #fff; transform: scale(1.04); }
.home-circle.active { color: #fff; background: #282828; }

.top-search-wrap { flex: 1; display: flex; align-items: center; background: #1f1f1f; border-radius: 999px; padding: 0 14px; height: 46px; gap: 10px; border: 2px solid transparent; transition: border-color 0.16s, background 0.16s; color: #b3b3b3; }
.top-search-wrap:hover { background: #262626; color: #fff; }
.top-search-wrap:focus-within { border-color: #ffffff; background: #262626; color: #fff; }
.top-search-input { flex: 1; min-width: 0; background: transparent; border: none; color: #fff; font-size: 14px; font-weight: 500; outline: none; }
.top-search-input::placeholder { color: #b3b3b3; }
.search-divider { width: 1px; height: 22px; background: rgba(255,255,255,0.16); flex-shrink: 0; }
.icon-btn { background: none; border: none; color: #b3b3b3; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 5px; border-radius: 999px; transition: color 0.14s, background 0.14s, transform 0.1s; }
.icon-btn:hover { color: #fff; background: rgba(255,255,255,0.08); }
.icon-btn.on { color: #1DB954; }

.topbar-right { display: flex; align-items: center; gap: 10px; justify-content: flex-end; min-width: 140px; position: relative; }
.green-pill-btn { background: #1DB954; color: #000000; border: none; border-radius: 999px; padding: 8px 18px; font-weight: 700; font-size: 13px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: transform 0.1s, background 0.15s; white-space: nowrap; }
.green-pill-btn:hover { background: #1ED760; transform: scale(1.03); }
.white-pill-btn { background: #FFFFFF; color: #000000; border: none; border-radius: 999px; padding: 8px 18px; font-weight: 700; font-size: 13px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: transform 0.1s; white-space: nowrap; }
.white-pill-btn:hover { transform: scale(1.03); }
.update-pill { background: #2e77d0; color: #fff; border: none; border-radius: 999px; padding: 7px 14px; font-weight: 700; font-size: 12px; cursor: pointer; display: inline-flex; align-items: center; gap: 5px; }
.update-pill:hover { filter: brightness(1.12); }

.avatar-circle { width: 38px; height: 38px; border-radius: 999px; background: #1DB954; color: #000; border: 4px solid #1f1f1f; font-weight: 800; font-size: 14px; cursor: pointer; display: flex; align-items: center; justify-content: center; transition: transform 0.12s; }
.avatar-circle:hover { transform: scale(1.05); }

.profile-menu { position: absolute; top: 48px; right: 0; width: 224px; background: #282828; border-radius: 6px; padding: 4px; box-shadow: 0 16px 32px rgba(0,0,0,0.65); z-index: 200; border: 1px solid rgba(255,255,255,0.08); }
.menu-item { width: 100%; text-align: left; background: none; border: none; color: #eaeaea; font-size: 13px; font-weight: 500; padding: 10px 12px; border-radius: 4px; cursor: pointer; display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.menu-item:hover { background: rgba(255,255,255,0.1); color: #fff; }
.menu-sep { height: 1px; background: rgba(255,255,255,0.1); margin: 4px 0; }

/* === 2. 3-КОЛОНОЧНЫЙ КАРКАС (GAP 8px НА #000000) === */
.workspace { display: flex; flex: 1; min-height: 0; gap: 8px; padding: 0 8px; }

/* === ЛЕВАЯ КОЛОНКА (МОЯ МЕДИАТЕКА, 300px / СВОРАЧИВАЕМАЯ 72px) === */
.left-col { display: none; width: 300px; flex-shrink: 0; background: #121212; border-radius: 8px; flex-direction: column; overflow: hidden; transition: width 0.18s ease; }
.left-col.collapsed { width: 72px; align-items: center; }
.left-header { padding: 14px 16px 10px; display: flex; align-items: center; justify-content: space-between; gap: 8px; color: #b3b3b3; width: 100%; }
.left-title-btn { background: none; border: none; color: #b3b3b3; display: inline-flex; align-items: center; gap: 10px; font-size: 15px; font-weight: 700; cursor: pointer; }
.left-title-btn:hover { color: #fff; }
.left-pills { display: flex; gap: 6px; padding: 2px 14px 10px; overflow-x: auto; flex-shrink: 0; width: 100%; }
.left-tools { display: flex; align-items: center; gap: 6px; padding: 0 12px 8px; flex-shrink: 0; width: 100%; }
.left-filter-input { flex: 1; min-width: 0; background: rgba(255,255,255,0.08); border: none; border-radius: 6px; padding: 6px 10px; color: #fff; font-size: 12px; outline: none; }
.left-filter-input::placeholder { color: #9a9a9a; }
.sort-select { background: transparent; color: #b3b3b3; border: none; font-size: 12px; font-weight: 600; outline: none; cursor: pointer; padding: 4px 2px; }
.sort-select option { background: #282828; color: #fff; }
.left-list { flex: 1; overflow-y: auto; padding: 0 8px 12px; width: 100%; }
.left-col.collapsed .left-list { padding: 0 6px 12px; }
.left-col.collapsed .row { justify-content: center; padding: 6px; }

/* === ЦЕНТРАЛЬНАЯ КОЛОНКА === */
.center-col { flex: 1; min-width: 0; background: #121212; border-radius: 8px; display: flex; flex-direction: column; overflow: hidden; position: relative; }
.center-scroll { flex: 1; overflow-y: auto; padding: 0 0 36px; }
.center-pad { padding: 8px 24px 0; }
.pill { background: rgba(255,255,255,0.09); color: #fff; border: none; border-radius: 999px; padding: 7px 14px; font-size: 13px; font-weight: 600; cursor: pointer; white-space: nowrap; transition: background 0.14s, color 0.14s; }
.pill:hover { background: rgba(255,255,255,0.16); }
.pill.active { background: #ffffff; color: #000000; font-weight: 700; }

/* === ПРАВАЯ КОЛОНКА (СЕЙЧАС ИГРАЕТ / ОЧЕРЕДЬ) === */
.right-col { display: none; width: 304px; flex-shrink: 0; background: #121212; border-radius: 8px; flex-direction: column; padding: 14px 16px; overflow-y: auto; gap: 14px; }
.right-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.right-heading { font-size: 14px; font-weight: 700; color: #fff; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.right-cover { width: 100%; aspect-ratio: 1 / 1; border-radius: 8px; object-fit: cover; background: #282828; box-shadow: 0 10px 26px rgba(0,0,0,0.55); }
.right-track-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; }
.right-track-title { font-size: 21px; font-weight: 800; line-height: 1.22; }
.right-track-artist { font-size: 14px; color: #b3b3b3; margin-top: 4px; cursor: pointer; display: inline-block; }
.right-track-artist:hover { color: #fff; text-decoration: underline; }

.about-artist-card { background: #1f1f1f; border-radius: 8px; overflow: hidden; cursor: pointer; transition: background 0.15s; }
.about-artist-card:hover { background: #262626; }
.about-artist-banner { position: relative; height: 170px; background: #282828; overflow: hidden; }
.about-artist-banner img { width: 100%; height: 100%; object-fit: cover; }
.about-artist-banner::after { content: ''; position: absolute; inset: 0; background: linear-gradient(180deg, rgba(0,0,0,0.45) 0%, rgba(0,0,0,0.05) 55%, rgba(18,18,18,0.88) 100%); }
.about-artist-tag { position: absolute; top: 12px; left: 12px; z-index: 2; font-size: 13px; font-weight: 700; color: #fff; }
.about-artist-body { padding: 14px; display: flex; flex-direction: column; gap: 6px; }
.about-artist-name { font-size: 16px; font-weight: 800; color: #fff; }
.about-artist-stat { font-size: 13px; color: #b3b3b3; }

.upnext-card { background: #1f1f1f; border-radius: 8px; padding: 14px; display: flex; flex-direction: column; gap: 8px; }
.upnext-head { display: flex; justify-content: space-between; align-items: center; font-size: 13px; font-weight: 700; }

/* === ГЛАВНАЯ: ГРАДИЕНТ + БЫСТРАЯ СЕТКА 2x4 === */
.home-grad { padding: 14px 24px 8px; background: linear-gradient(180deg, rgba(29, 185, 84, 0.22) 0%, rgba(18, 18, 18, 0) 240px); }
.home-pills { display: flex; gap: 8px; margin-bottom: 16px; flex-wrap: wrap; }
.home-eyebrow { font-size: 12px; font-weight: 600; color: #b3b3b3; margin-bottom: 2px; }
.quick-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin-bottom: 18px; }
.quick-tile { display: flex; align-items: center; gap: 12px; background: rgba(255,255,255,0.07); border-radius: 4px; overflow: hidden; cursor: pointer; position: relative; height: 56px; padding-right: 46px; transition: background 0.16s; }
.quick-tile:hover { background: rgba(255,255,255,0.18); }
.quick-tile img, .quick-tile-box { width: 56px; height: 56px; object-fit: cover; flex-shrink: 0; }
.quick-tile-liked { background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; }
.quick-tile-wave { background: linear-gradient(135deg, #1DB954, #0d4b2d 70%, #121212); display: flex; align-items: center; justify-content: center; color: #fff; }
.quick-tile-name { font-size: 14px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.quick-play { position: absolute; right: 10px; width: 38px; height: 38px; border-radius: 999px; background: #1DB954; color: #000; display: flex; align-items: center; justify-content: center; opacity: 0; transform: scale(0.92); box-shadow: 0 6px 14px rgba(0,0,0,0.55); transition: opacity 0.16s, transform 0.16s, background 0.15s; }
.quick-tile:hover .quick-play { opacity: 1; transform: scale(1); }
.quick-play:hover { background: #1ED760; transform: scale(1.06); }

/* === КАРТОЧКИ И КАРУСЕЛИ === */
.section-head { display: flex; align-items: center; justify-content: space-between; margin: 24px 0 12px; }
.section-title { font-size: 22px; font-weight: 800; letter-spacing: -0.4px; }
.show-all { font-size: 13px; font-weight: 700; color: #b3b3b3; cursor: pointer; background: none; border: none; }
.show-all:hover { color: #fff; text-decoration: underline; }
.h-scroll { display: flex; gap: 14px; overflow-x: auto; padding-bottom: 10px; }
.card { width: 172px; flex-shrink: 0; cursor: pointer; background: #181818; padding: 12px; border-radius: 8px; transition: background 0.18s; position: relative; }
.card:hover { background: #282828; }
.card-img-wrap { position: relative; width: 148px; height: 148px; }
.card img { width: 148px; height: 148px; border-radius: 6px; object-fit: cover; background: #282828; box-shadow: 0 8px 24px rgba(0,0,0,0.5); }
.card.artist-card img { border-radius: 999px; }
.card-play { position: absolute; right: 8px; bottom: 8px; width: 46px; height: 46px; border-radius: 999px; background: #1DB954; color: #000; display: flex; align-items: center; justify-content: center; box-shadow: 0 8px 18px rgba(0,0,0,0.65); opacity: 0; transform: translateY(8px); transition: opacity 0.18s, transform 0.18s, background 0.15s; }
.card:hover .card-play { opacity: 1; transform: translateY(0); }
.card-play:hover { background: #1ED760; transform: scale(1.05); }
.card-name { font-size: 14px; font-weight: 700; margin-top: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.card-sub { font-size: 12px; color: #a7a7a7; margin-top: 4px; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; line-height: 1.38; }

/* === ПОИСК: ПЛИТКИ ЖАНРОВ + ЛУЧШИЙ РЕЗУЛЬТАТ === */
.genre-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(185px, 1fr)); gap: 16px; margin-top: 14px; }
.genre-tile { position: relative; height: 112px; border-radius: 8px; padding: 16px; overflow: hidden; cursor: pointer; transition: transform 0.15s, filter 0.15s; }
.genre-tile:hover { transform: scale(1.02); filter: brightness(1.08); }
.genre-title { font-size: 19px; font-weight: 800; color: #fff; position: relative; z-index: 2; max-width: 75%; }
.genre-art { position: absolute; right: -12px; bottom: -10px; width: 82px; height: 82px; border-radius: 6px; transform: rotate(24deg); box-shadow: 0 6px 16px rgba(0,0,0,0.35); background: rgba(0,0,0,0.22); border: 1px solid rgba(255,255,255,0.16); display: flex; align-items: center; justify-content: center; color: rgba(255,255,255,0.85); }

.search-top-grid { display: grid; grid-template-columns: minmax(260px, 390px) 1fr; gap: 20px; margin-top: 16px; }
.top-result-card { background: #181818; border-radius: 8px; padding: 20px; position: relative; cursor: pointer; transition: background 0.18s; display: flex; flex-direction: column; gap: 14px; }
.top-result-card:hover { background: #282828; }
.top-result-img { width: 92px; height: 92px; object-fit: cover; border-radius: 6px; box-shadow: 0 8px 24px rgba(0,0,0,0.55); background: #282828; }
.top-result-img.round { border-radius: 999px; }
.top-result-title { font-size: 30px; font-weight: 900; letter-spacing: -0.7px; line-height: 1.1; }
.top-result-card .card-play { right: 20px; bottom: 20px; width: 48px; height: 48px; }

/* === ШАПКИ ПЛЕЙЛИСТА / АЛЬБОМА / ИСПОЛНИТЕЛЯ === */
.pl-hero { display: flex; align-items: flex-end; gap: 24px; padding: 30px 24px 24px; }
.pl-hero-cover { width: 192px; height: 192px; border-radius: 4px; object-fit: cover; box-shadow: 0 12px 42px rgba(0,0,0,0.65); flex-shrink: 0; background: #282828; }
.pl-hero-liked { width: 192px; height: 192px; border-radius: 4px; background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; box-shadow: 0 12px 42px rgba(0,0,0,0.65); flex-shrink: 0; }
.pl-hero-meta { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.pl-hero-type { font-size: 12px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.7px; color: #f0f0f0; }
.pl-hero-title { font-size: 46px; font-weight: 900; letter-spacing: -1.4px; line-height: 1.06; overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.pl-hero-desc { font-size: 13px; color: rgba(255,255,255,0.75); }
.pl-hero-sub { font-size: 13px; color: #e2e2e2; font-weight: 600; display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }

.action-bar { display: flex; align-items: center; gap: 16px; padding: 18px 24px 14px; flex-wrap: wrap; }
.big-play-btn { width: 56px; height: 56px; border-radius: 999px; background: #1DB954; color: #000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; box-shadow: 0 8px 20px rgba(0,0,0,0.45); transition: transform 0.12s, background 0.15s; flex-shrink: 0; }
.big-play-btn:hover { background: #1ED760; transform: scale(1.05); }
.follow-btn { background: transparent; color: #fff; border: 1px solid rgba(255,255,255,0.42); border-radius: 999px; padding: 8px 18px; font-size: 13px; font-weight: 700; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: border-color 0.14s, transform 0.1s; }
.follow-btn:hover { border-color: #fff; transform: scale(1.02); }
.follow-btn.on { border-color: #1DB954; color: #1DB954; }
.pl-filter-input { margin-left: auto; background: rgba(255,255,255,0.09); border: 1px solid transparent; border-radius: 6px; padding: 7px 12px; color: #fff; font-size: 13px; outline: none; width: 210px; }
.pl-filter-input:focus { border-color: rgba(255,255,255,0.35); background: rgba(255,255,255,0.14); }

/* === ПРОФИЛЬ АРТИСТА 1-В-1 SPOTIFY === */
.artist-sticky-bar { position: sticky; top: 0; z-index: 25; height: 0; overflow: hidden; opacity: 0; padding: 0 24px; display: flex; align-items: center; gap: 14px; transition: opacity 0.18s ease, height 0.18s ease; box-shadow: 0 8px 20px rgba(0,0,0,0.45); pointer-events: none; }
.artist-sticky-bar.visible { height: 64px; opacity: 1; pointer-events: auto; }
.artist-hero-spotify { display: flex; align-items: flex-end; gap: 28px; padding: 34px 28px 28px; min-height: 280px; }
.artist-hero-avatar { width: 220px; height: 220px; border-radius: 999px; object-fit: cover; flex-shrink: 0; box-shadow: 0 12px 42px rgba(0,0,0,0.62); background: #282828; }
.artist-hero-avatar-fallback { display: flex; align-items: center; justify-content: center; font-size: 84px; font-weight: 900; color: #fff; background: linear-gradient(135deg,#1DB954,#1e3264); }
.artist-hero-info { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.artist-hero-name-xl { font-size: 74px; font-weight: 900; letter-spacing: -2.6px; line-height: 1.02; color: #fff; text-shadow: 0 4px 24px rgba(0,0,0,0.45); overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.verified-row { display: flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 600; color: #fff; }
.artist-hero-stats { font-size: 15px; font-weight: 500; color: #ececec; margin-top: 4px; }
.latest-release-thumb { width: 38px; height: 48px; border-radius: 6px; overflow: hidden; border: 2px solid rgba(255,255,255,0.45); cursor: pointer; flex-shrink: 0; transition: transform 0.14s, border-color 0.14s; }
.latest-release-thumb:hover { transform: scale(1.07); border-color: #fff; }
.latest-release-thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
.explicit-badge { display: inline-flex; align-items: center; justify-content: center; width: 16px; height: 16px; border-radius: 2px; background: rgba(255,255,255,0.62); color: #121212; font-size: 10px; font-weight: 900; flex-shrink: 0; }
.this-is-cover, .artist-radio-cover { position: relative; width: 148px; height: 148px; border-radius: 6px; overflow: hidden; background: linear-gradient(135deg, #1DB954 0%, #191414 100%); box-shadow: 0 8px 24px rgba(0,0,0,0.5); }
.artist-radio-cover { background: linear-gradient(135deg, #2e77d0 0%, #5038a0 55%, #121212 100%); }
.this-is-cover img, .artist-radio-cover img { width: 100%; height: 100%; object-fit: cover; opacity: 0.72; }
.this-is-tag { position: absolute; top: 10px; left: 10px; font-size: 10px; font-weight: 900; letter-spacing: 1px; background: #1DB954; color: #000; padding: 2px 6px; border-radius: 3px; }
.artist-radio-cover .this-is-tag { background: #fff; color: #000; }
.this-is-name { position: absolute; left: 10px; right: 10px; bottom: 10px; font-size: 16px; font-weight: 900; color: #fff; text-shadow: 0 2px 10px rgba(0,0,0,0.85); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.artist-bio-card { background: #1f1f1f; border-radius: 8px; padding: 18px 20px; margin-top: 10px; max-width: 760px; color: #d6d6d6; font-size: 14px; line-height: 1.62; }
.artist-error-box { background: #181818; border: 1px solid rgba(255,107,107,0.3); border-radius: 10px; padding: 22px; max-width: 480px; display: flex; flex-direction: column; gap: 12px; }

/* === ТАБЛИЦА ТРЕКОВ 1-В-1 SPOTIFY === */
.track-table-head { display: grid; grid-template-columns: 36px minmax(200px, 2.4fr) minmax(120px, 1.3fr) 96px 118px; gap: 12px; align-items: center; padding: 8px 16px; border-bottom: 1px solid rgba(255,255,255,0.1); color: #b3b3b3; font-size: 12px; font-weight: 600; letter-spacing: 0.4px; margin: 0 12px 6px; }
.track-table-head.compact { grid-template-columns: 36px minmax(200px, 2.4fr) minmax(100px, 1fr) 110px; }
.track-table-head.album-mode { grid-template-columns: 36px 1fr 110px; }

.track-row { display: grid; grid-template-columns: 36px minmax(200px, 2.4fr) minmax(120px, 1.3fr) 96px 118px; gap: 12px; align-items: center; padding: 7px 16px; margin: 0 12px; border-radius: 4px; cursor: pointer; transition: background 0.12s; }
.track-row.compact { grid-template-columns: 36px minmax(200px, 2.4fr) minmax(100px, 1fr) 110px; }
.track-row.album-mode { grid-template-columns: 36px 1fr 110px; }
.track-row:hover { background: rgba(255,255,255,0.1); }
.track-row.playing { background: rgba(29,185,84,0.12); }

.track-num-cell { position: relative; display: flex; align-items: center; justify-content: center; height: 22px; color: #b3b3b3; font-size: 14px; font-variant-numeric: tabular-nums; }
.track-row .row-play-hover { display: none; color: #fff; }
.track-row:hover .row-num-idle { display: none; }
.track-row:hover .row-play-hover { display: inline-flex; }

.track-main { display: flex; align-items: center; gap: 12px; min-width: 0; }
.track-album, .track-date, .track-plays { font-size: 13px; color: #b3b3b3; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }
.track-plays { text-align: right; }
.track-actions-cell { display: flex; align-items: center; justify-content: flex-end; gap: 10px; }
.row-action-btn { opacity: 0; background: none; border: none; color: #b3b3b3; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 3px; transition: opacity 0.12s, color 0.12s; }
.row-action-btn.liked { opacity: 1; color: #1DB954; }
.track-row:hover .row-action-btn { opacity: 1; }
.row-action-btn:hover { color: #fff; }
.artist-link { color: #b3b3b3; cursor: pointer; }
.artist-link:hover { color: #fff; text-decoration: underline; }

.row { display: flex; align-items: center; gap: 12px; padding: 7px 8px; border-radius: 6px; cursor: pointer; transition: background 0.12s; }
.row:hover { background: rgba(255,255,255,0.08); }
.row.selected { background: rgba(255,255,255,0.15); }
.cover { width: 44px; height: 44px; border-radius: 4px; object-fit: cover; background: #282828; flex-shrink: 0; }
.cover.round { border-radius: 999px; }
.liked-box { width: 44px; height: 44px; border-radius: 4px; background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; flex-shrink: 0; }
.meta { flex: 1; min-width: 0; }
.title { font-size: 14px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: #fff; }
.title.active { color: #1DB954; }
.sub { font-size: 12px; color: #a7a7a7; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; margin-top: 2px; display: flex; align-items: center; gap: 5px; }
.dur { font-size: 13px; color: #b3b3b3; text-align: right; font-variant-numeric: tabular-nums; min-width: 38px; }

/* === ЭКРАН ТЕКСТА ПЕСНИ (LYRICS) === */
.lyrics-stage { min-height: 100%; padding: 34px 42px 120px; background: linear-gradient(180deg, #1f5366 0%, #163643 44%, #121212 100%); }
.lyrics-header { display: flex; align-items: center; gap: 16px; margin-bottom: 28px; }
.lyrics-header img { width: 64px; height: 64px; border-radius: 6px; object-fit: cover; box-shadow: 0 8px 24px rgba(0,0,0,0.45); }
.lyrics-badge { display: inline-block; font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.7px; background: rgba(255,255,255,0.14); color: #fff; padding: 3px 10px; border-radius: 999px; margin-top: 6px; }
.lyrics-body { max-width: 780px; display: flex; flex-direction: column; gap: 14px; }
.lyric-line { font-size: 28px; font-weight: 800; line-height: 1.38; color: rgba(255,255,255,0.42); cursor: pointer; transition: color 0.18s ease, transform 0.18s ease; transform-origin: left center; }
.lyric-line:hover { color: rgba(255,255,255,0.86); }
.lyric-line.past { color: rgba(255,255,255,0.72); }
.lyric-line.active { color: #ffffff; transform: scale(1.02); }
.lyric-plain { max-width: 760px; font-size: 21px; font-weight: 700; line-height: 1.65; color: rgba(255,255,255,0.92); white-space: pre-wrap; }
.lyrics-card-mini { background: linear-gradient(135deg, #24576b, #1a3744); border-radius: 8px; padding: 14px; display: flex; flex-direction: column; gap: 8px; cursor: pointer; transition: filter 0.15s; }
.lyrics-card-mini:hover { filter: brightness(1.1); }
.lyrics-card-mini-text { font-size: 13px; font-weight: 700; line-height: 1.48; color: rgba(255,255,255,0.9); display: -webkit-box; -webkit-line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden; white-space: pre-wrap; }

/* === НАСТРОЙКИ === */
.settings-wrap { max-width: 760px; padding: 28px 32px 60px; display: flex; flex-direction: column; gap: 22px; }
.settings-card { background: #181818; border-radius: 8px; padding: 20px 22px; display: flex; flex-direction: column; gap: 14px; border: 1px solid rgba(255,255,255,0.06); }
.settings-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
.settings-label { font-size: 15px; font-weight: 700; color: #fff; }
.settings-desc { font-size: 13px; color: #a7a7a7; margin-top: 3px; }
.toggle-switch { width: 44px; height: 24px; border-radius: 999px; background: #535353; border: none; position: relative; cursor: pointer; transition: background 0.16s; flex-shrink: 0; }
.toggle-switch.on { background: #1DB954; }
.toggle-switch::after { content: ''; position: absolute; top: 3px; left: 3px; width: 18px; height: 18px; border-radius: 999px; background: #fff; transition: transform 0.16s; }
.toggle-switch.on::after { transform: translateX(20px); }

/* === 3. НИЖНЯЯ ПАНЕЛЬ ПЛЕЕРА (PLAYER BAR 80px) === */
.player-bar { height: 80px; background: #000000; padding: 0 16px; display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-shrink: 0; border-top: 1px solid #161616; }
.pb-left { width: 30%; min-width: 180px; display: flex; align-items: center; gap: 12px; }
.pb-center { width: 40%; max-width: 620px; display: flex; flex-direction: column; align-items: center; gap: 6px; }
.pb-btns { display: flex; align-items: center; gap: 18px; }
.pb-play { width: 36px; height: 36px; border-radius: 999px; background: #ffffff; color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; transition: transform 0.1s; }
.pb-play:hover { transform: scale(1.07); }
.pb-scrub-row { width: 100%; display: flex; align-items: center; gap: 8px; font-size: 11px; color: #a7a7a7; font-variant-numeric: tabular-nums; }
.pb-right { width: 30%; display: flex; align-items: center; justify-content: flex-end; gap: 8px; }
.cf-badge { background: rgba(255,255,255,0.1); color: #d8d8d8; border: none; border-radius: 999px; padding: 4px 10px; font-size: 11px; font-weight: 700; cursor: pointer; }
.cf-badge:hover { background: rgba(255,255,255,0.18); color: #fff; }
.cf-badge.on { color: #1DB954; background: rgba(29,185,84,0.14); }

/* Кастомные слайдеры Spotify (белая полоса -> зелёная #1DB954 при наведении + белый бегунок) */
.sp-range { -webkit-appearance: none; appearance: none; height: 4px; border-radius: 999px; background: #4d4d4d; outline: none; cursor: pointer; }
.sp-range.scrub { flex: 1; }
.sp-range.vol { width: 96px; }
.sp-range::-webkit-slider-thumb { -webkit-appearance: none; appearance: none; width: 12px; height: 12px; border-radius: 999px; background: #ffffff; opacity: 0; transition: opacity 0.12s; box-shadow: 0 2px 6px rgba(0,0,0,0.5); }
.sp-range:hover::-webkit-slider-thumb, .sp-range:active::-webkit-slider-thumb { opacity: 1; }
.sp-range { accent-color: #ffffff; }
.sp-range:hover { accent-color: #1DB954; }

.ctrl-btn { background: none; border: none; color: #b3b3b3; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 5px; transition: color 0.14s, transform 0.1s; position: relative; }
.ctrl-btn:hover { color: #fff; }
.ctrl-btn.on { color: #1DB954; }
.ctrl-btn.on::after { content: ''; position: absolute; bottom: -2px; left: 50%; transform: translateX(-50%); width: 4px; height: 4px; border-radius: 999px; background: #1DB954; }

/* === КОНТЕКСТНОЕ МЕНЮ ТРЕКА === */
.ctx-backdrop { position: fixed; inset: 0; z-index: 250; }
.ctx-menu { position: fixed; width: 236px; background: #282828; border-radius: 6px; padding: 4px; box-shadow: 0 16px 36px rgba(0,0,0,0.72); border: 1px solid rgba(255,255,255,0.08); z-index: 260; }

/* === СТАТУС-БАР И МОДАЛКИ === */
.status-bar { padding: 8px 14px; font-size: 12px; font-weight: 600; color: #1DB954; background: rgba(29,185,84,0.14); margin: 10px 20px 0; border-radius: 6px; flex-shrink: 0; }
.status-bar.err { color: #ff7b7b; background: rgba(255,107,107,0.16); }
.modal-bg { position: fixed; inset: 0; background: rgba(0,0,0,0.82); display: flex; align-items: center; justify-content: center; z-index: 300; padding: 16px; }
.modal { background: #181818; border: 1px solid #2e2e2e; border-radius: 12px; padding: 24px; width: 100%; max-width: 480px; display: flex; flex-direction: column; gap: 12px; max-height: 90vh; overflow-y: auto; }
.modal h3 { font-size: 19px; font-weight: 800; }
.modal p { font-size: 13px; color: #b3b3b3; line-height: 1.5; }
.modal-input { width: 100%; padding: 11px 14px; border-radius: 8px; border: 1px solid #333; background: #242424; color: #fff; font-size: 13px; outline: none; }
.modal-input:focus { border-color: #1DB954; }
.modal-actions { display: flex; gap: 10px; justify-content: flex-end; margin-top: 4px; flex-wrap: wrap; }

/* === МОБИЛЬНЫЙ МИНИ-ПЛЕЕР, НАВИГАЦИЯ И FULLSCREEN NOW PLAYING (< 900px) === */
.mobile-mini-player { display: none; margin: 0 8px 6px; background: #2a2a2a; border-radius: 8px; padding: 8px 10px 10px; align-items: center; gap: 10px; position: relative; overflow: hidden; cursor: pointer; flex-shrink: 0; }
.mobile-mini-bar { position: absolute; left: 0; right: 0; bottom: 0; height: 2px; background: rgba(255,255,255,0.16); }
.mobile-mini-fill { height: 100%; width: 0%; background: #ffffff; transition: width 0.25s linear; }
.mobile-nav { display: none; height: 58px; background: linear-gradient(180deg, rgba(0,0,0,0.85), #000000); border-top: 1px solid #1b1b1b; justify-content: space-around; align-items: center; flex-shrink: 0; }
.nav-item { display: flex; flex-direction: column; align-items: center; gap: 4px; font-size: 11px; color: #b3b3b3; cursor: pointer; background: none; border: none; padding: 4px 16px; }
.nav-item.active { color: #ffffff; font-weight: 700; }

.mob-np-overlay { position: fixed; inset: 0; z-index: 280; background: linear-gradient(180deg, #274450 0%, #141d22 50%, #121212 100%); display: flex; flex-direction: column; overflow-y: auto; padding: 18px 22px 36px; gap: 20px; }
.mob-np-top { display: flex; align-items: center; justify-content: space-between; }
.mob-np-cover { width: 100%; max-width: 360px; aspect-ratio: 1 / 1; border-radius: 8px; object-fit: cover; margin: 6px auto; box-shadow: 0 16px 40px rgba(0,0,0,0.55); }
.mob-np-controls { display: flex; align-items: center; justify-content: space-between; max-width: 360px; width: 100%; margin: 0 auto; }
.mob-np-play { width: 62px; height: 62px; border-radius: 999px; background: #fff; color: #000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; }

@media (min-width: 900px) {
  .left-col { display: flex; }
  .right-col.open { display: flex; }
}
@media (max-width: 1180px) {
  .quick-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
}
@media (max-width: 899px) {
  .topbar { height: 56px; padding: 8px 12px; }
  .topbar-left, .topbar-right { min-width: auto; }
  .topbar-center { display: none; }
  .player-bar { display: none; }
  .mobile-mini-player { display: flex; }
  .mobile-nav { display: flex; }
  .quick-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .search-top-grid { grid-template-columns: 1fr; }
  .pl-hero { flex-direction: column; align-items: flex-start; padding: 20px 16px; }
  .pl-hero-cover, .pl-hero-liked { width: 140px; height: 140px; }
  .pl-hero-title { font-size: 28px; }
  .artist-hero-spotify { flex-direction: column; align-items: flex-start; gap: 16px; padding: 22px 16px; min-height: auto; }
  .artist-hero-avatar { width: 140px; height: 140px; }
  .artist-hero-name-xl { font-size: 38px; letter-spacing: -1px; }
  .track-table-head, .track-row, .track-table-head.compact, .track-row.compact { grid-template-columns: 28px 1fr 78px; }
  .track-album, .track-date, .track-plays { display: none; }
  .lyrics-stage { padding: 24px 18px 90px; }
  .lyric-line { font-size: 22px; }
}
"#;
