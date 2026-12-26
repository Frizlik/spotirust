pub const STYLE: &str = r#"
:root {
  --background-base: #121212;
  --background-highlight: #1f1f1f;
  --background-press: #000000;
  --background-elevated-base: #1f1f1f;
  --background-elevated-highlight: #2a2a2a;
  --background-elevated-press: #191919;
  --background-tinted-base: rgba(255, 255, 255, 0.1);
  --background-tinted-highlight: rgba(255, 255, 255, 0.14);
  --background-tinted-press: rgba(255, 255, 255, 0.21);
  --text-base: #ffffff;
  --text-subdued: #b3b3b3;
  --text-bright-accent: #1ed760;
  --essential-base: #ffffff;
  --essential-subdued: #7c7c7c;
  --essential-bright-accent: #1ed760;
  --bright-accent-hover: #3be477;
  --bright-accent-press: #1abc54;
  --progress-active: #1db954;
  --decorative-subdued: #292929;
  --panel-gap: 8px;
  --now-playing-bar-height: 72px;
  --encore-productive: cubic-bezier(0.3, 0, 0, 1);
  --encore-body-font-stack: 'SpotifyMixUI', 'Circular', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
  --encore-title-font-stack: 'SpotifyMixUITitle', 'Circular', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
}

* { box-sizing: border-box; margin: 0; padding: 0; font-family: var(--encore-body-font-stack); }
html, body { background: #000000; color: var(--text-base); user-select: none; -webkit-tap-highlight-color: transparent; overflow: hidden; height: 100%; width: 100%; -webkit-font-smoothing: antialiased; }
.shell { display: flex; flex-direction: column; height: 100vh; width: 100vw; background: #000000; position: relative; }

/* === OVERLAY SCROLLBARS (ENCORE SPOTIFY DESKTOP) === */
::-webkit-scrollbar { width: 8px; height: 8px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb { background: #ffffff4d; border-radius: 10px; }
::-webkit-scrollbar-thumb:hover { background: #ffffff80; }
::-webkit-scrollbar-thumb:active { background: #ffffffb3; }

/* === АНИМИРОВАННЫЙ ЗЕЛЁНЫЙ ЭКВАЛАЙЗЕР === */
.eq-bars { display: inline-flex; align-items: flex-end; justify-content: center; gap: 2px; width: 14px; height: 14px; }
.eq-bars span { display: block; width: 3px; height: 4px; background: var(--essential-bright-accent); border-radius: 1px; }
.eq-bars.playing span:nth-child(1) { animation: spEq1 0.85s ease-in-out infinite; }
.eq-bars.playing span:nth-child(2) { animation: spEq2 0.68s ease-in-out infinite; }
.eq-bars.playing span:nth-child(3) { animation: spEq3 0.95s ease-in-out infinite; }
@keyframes spEq1 { 0%, 100% { height: 4px; } 50% { height: 13px; } }
@keyframes spEq2 { 0%, 100% { height: 12px; } 45% { height: 4px; } 80% { height: 14px; } }
@keyframes spEq3 { 0%, 100% { height: 6px; } 35% { height: 14px; } 70% { height: 5px; } }

/* === 1. ВЕРХНЯЯ ПАНЕЛЬ (TOPBAR 64px) === */
.topbar { height: 64px; padding: 8px 16px; display: flex; align-items: center; justify-content: space-between; gap: 12px; background: #000000; flex-shrink: 0; position: relative; z-index: 30; }
.topbar-left { display: flex; align-items: center; gap: 8px; min-width: 140px; }
.nav-arrow { width: 32px; height: 32px; border-radius: 9999px; background: var(--background-base); border: none; color: var(--essential-base); display: flex; align-items: center; justify-content: center; cursor: pointer; transition: background-color 0.15s var(--encore-productive), opacity 0.15s var(--encore-productive); }
.nav-arrow:hover:not(:disabled) { background: var(--background-highlight); }
.nav-arrow:active:not(:disabled) { background: var(--background-press); }
.nav-arrow:disabled { opacity: 0.35; cursor: default; }

.topbar-center { flex: 1; max-width: 602px; display: flex; align-items: center; justify-content: center; gap: 8px; }
.home-circle { width: 48px; height: 48px; border-radius: 9999px; background: var(--background-elevated-base); border: none; color: var(--text-subdued); display: flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0; transition: transform 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.home-circle:hover { background: var(--background-elevated-highlight); color: var(--text-base); transform: scale(1.04); }
.home-circle:active { background: var(--background-elevated-press); transform: scale(1); }
.home-circle.active { color: var(--text-base); background: var(--background-elevated-base); }
.home-circle.active:hover { background: var(--background-elevated-highlight); }

.top-search-wrap { flex: 1; display: flex; align-items: center; height: 48px; min-width: 320px; max-width: 546px; background: var(--background-elevated-base); border-radius: 500px; padding: 0 14px; gap: 10px; border: none; box-shadow: inset 0 0 0 0 transparent; transition: background-color 0.22s var(--encore-productive), box-shadow 0.22s var(--encore-productive), color 0.22s var(--encore-productive); color: var(--text-subdued); }
.top-search-wrap:hover { background: var(--background-elevated-highlight); box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.1); color: var(--text-base); }
.top-search-wrap:focus-within { background: var(--background-elevated-highlight); box-shadow: inset 0 0 0 2px #ffffff; color: var(--text-base); }
.top-search-input { flex: 1; min-width: 0; background: transparent; border: none; color: var(--text-base); font-size: 14px; font-weight: 400; outline: none; }
.top-search-input::placeholder { color: var(--text-subdued); }
.search-divider { width: 1px; height: 24px; background: var(--essential-subdued); opacity: 0.4; flex-shrink: 0; }
.top-search-box { position: relative; flex: 1; max-width: 474px; display: flex; }
.top-search-box .top-search-wrap { width: 100%; max-width: none; }
.search-dropdown { position: absolute; top: 54px; left: 0; right: 0; background: #242424; border-radius: 8px; padding: 8px; box-shadow: 0 16px 32px rgba(0, 0, 0, 0.55); z-index: 250; display: flex; flex-direction: column; gap: 2px; max-height: 440px; overflow-y: auto; border: 1px solid rgba(255, 255, 255, 0.08); }
.search-dd-head { font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.06em; color: var(--text-subdued); padding: 6px 10px 4px; }
.search-dd-row { display: flex; align-items: center; gap: 10px; padding: 7px 10px; border-radius: 6px; cursor: pointer; background: transparent; border: none; color: var(--text-base); text-align: left; width: 100%; transition: background-color 0.12s var(--encore-productive); }
.search-dd-row:hover { background: rgba(255, 255, 255, 0.1); }
.search-dd-img { width: 40px; height: 40px; border-radius: 4px; object-fit: cover; background: #333; flex-shrink: 0; }
.search-dd-img.round { border-radius: 9999px; }
.search-dd-meta { min-width: 0; flex: 1; }
.search-dd-title { font-size: 14px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.search-dd-sub { font-size: 12px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.icon-btn { background: none; border: none; color: var(--text-subdued); cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 6px; border-radius: 9999px; transition: color 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); }
.icon-btn:hover { color: var(--text-base); background: var(--background-tinted-base); }
.icon-btn:active { background: var(--background-tinted-press); transform: scale(0.96); }
.icon-btn.on { color: var(--essential-bright-accent); }

.topbar-right { display: flex; align-items: center; gap: 10px; justify-content: flex-end; min-width: 140px; position: relative; }
.green-pill-btn { background: var(--essential-bright-accent); color: #000000; border: none; border-radius: 9999px; padding: 8px 18px; font-weight: 700; font-size: 13px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: transform 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive); white-space: nowrap; }
.green-pill-btn:hover { background: var(--bright-accent-hover); transform: scale(1.04); }
.green-pill-btn:active { background: var(--bright-accent-press); transform: scale(1); }
.white-pill-btn { background: var(--essential-base); color: #000000; border: none; border-radius: 9999px; padding: 8px 20px; font-weight: 700; font-size: 13px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: transform 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive); white-space: nowrap; }
.white-pill-btn:hover { background: #f0f0f0; transform: scale(1.04); }
.white-pill-btn:active { background: #c7c7c7; transform: scale(1); }
.update-pill { background: #2e77d0; color: #ffffff; border: none; border-radius: 9999px; padding: 7px 14px; font-weight: 700; font-size: 12px; cursor: pointer; display: inline-flex; align-items: center; gap: 5px; transition: filter 0.15s var(--encore-productive), transform 0.15s var(--encore-productive); }
.update-pill:hover { filter: brightness(1.12); transform: scale(1.03); }

.avatar-circle { width: 40px; height: 40px; border-radius: 9999px; background: var(--essential-bright-accent); color: #000000; border: 4px solid var(--background-elevated-base); font-weight: 800; font-size: 14px; cursor: pointer; display: flex; align-items: center; justify-content: center; transition: transform 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive); }
.avatar-circle:hover { transform: scale(1.04); border-color: var(--background-elevated-highlight); }

.profile-menu { position: absolute; top: 48px; right: 0; width: 224px; background: #282828; border-radius: 4px; padding: 4px; box-shadow: 0 16px 24px rgba(0, 0, 0, 0.3), 0 6px 8px rgba(0, 0, 0, 0.2); z-index: 200; }
.menu-item { width: 100%; min-height: 40px; text-align: left; background: none; border: none; color: rgba(255, 255, 255, 0.9); font-size: 14px; font-weight: 400; padding: 8px 12px; border-radius: 2px; cursor: pointer; display: flex; align-items: center; justify-content: space-between; gap: 8px; transition: background-color 0.1s var(--encore-productive), color 0.1s var(--encore-productive); }
.menu-item:hover { background: rgba(255, 255, 255, 0.1); color: var(--text-base); }
.menu-sep { height: 1px; background: rgba(255, 255, 255, 0.1); margin: 2px 0; }

/* === 2. 3-КОЛОНОЧНЫЙ КАРКАС (GAP 8px НА #000000) === */
.workspace { display: flex; flex: 1; min-height: 0; gap: var(--panel-gap); padding: 0 var(--panel-gap); }

/* === ЛЕВАЯ КОЛОНКА (МОЯ МЕДИАТЕКА, 288px / СВОРАЧИВАЕМАЯ 72px) === */
.left-col { display: none; width: 288px; flex-shrink: 0; background: var(--background-base); border-radius: 8px; flex-direction: column; overflow: hidden; transition: width 0.2s var(--encore-productive); }
.left-col.collapsed { width: 72px; align-items: center; }
.left-header { padding: 14px 16px 10px; display: flex; align-items: center; justify-content: space-between; gap: 8px; color: var(--text-subdued); width: 100%; }
.left-title-btn { background: none; border: none; color: var(--text-subdued); display: inline-flex; align-items: center; gap: 10px; font-size: 15px; font-weight: 700; cursor: pointer; transition: color 0.15s var(--encore-productive); }
.left-title-btn:hover { color: var(--text-base); }
.left-pills { display: flex; gap: 8px; padding: 2px 14px 10px; overflow-x: auto; flex-shrink: 0; width: 100%; }
.left-tools { display: flex; align-items: center; gap: 6px; padding: 0 12px 8px; flex-shrink: 0; width: 100%; }
.left-filter-input { flex: 1; min-width: 0; background: var(--background-tinted-base); border: none; border-radius: 4px; padding: 6px 10px; color: var(--text-base); font-size: 12px; outline: none; transition: background-color 0.15s var(--encore-productive); }
.left-filter-input:focus { background: var(--background-tinted-highlight); }
.left-filter-input::placeholder { color: var(--text-subdued); }
.sort-select { background: transparent; color: var(--text-subdued); border: none; font-size: 12px; font-weight: 500; outline: none; cursor: pointer; padding: 4px 2px; transition: color 0.15s var(--encore-productive); }
.sort-select:hover { color: var(--text-base); }
.sort-select option { background: #282828; color: var(--text-base); }
.left-list { flex: 1; overflow-y: auto; padding: 0 8px 12px; width: 100%; }
.left-col.collapsed .left-list { padding: 0 6px 12px; }
.left-col.collapsed .row { justify-content: center; padding: 6px; }

/* === ЦЕНТРАЛЬНАЯ КОЛОНКА === */
.center-col { flex: 1; min-width: 0; background: var(--background-base); border-radius: 8px; display: flex; flex-direction: column; overflow: hidden; position: relative; }
.center-scroll { flex: 1; overflow-y: auto; padding: 0 0 36px; }
.center-pad { padding: 8px 24px 0; }
.pill { background: var(--background-tinted-base); color: var(--text-base); border: none; border-radius: 9999px; padding: 7px 14px; font-size: 13px; font-weight: 500; cursor: pointer; white-space: nowrap; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.pill:hover { background: var(--background-tinted-highlight); }
.pill:active { background: var(--background-tinted-press); }
.pill.active { background: var(--essential-base); color: #000000; font-weight: 700; }

/* === ПРАВАЯ КОЛОНКА (СЕЙЧАС ИГРАЕТ / ОЧЕРЕДЬ, 300px) === */
.right-col { display: none; width: 300px; flex-shrink: 0; background: var(--background-base); border-radius: 8px; flex-direction: column; padding: 16px; overflow-y: auto; gap: 16px; }
.right-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.right-heading { font-size: 14px; font-weight: 700; color: var(--text-base); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.right-cover { width: 100%; aspect-ratio: 1 / 1; border-radius: 8px; object-fit: cover; background: #282828; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
.right-track-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; }
.right-track-title { font-family: var(--encore-title-font-stack); font-size: 22px; font-weight: 700; line-height: 1.2; letter-spacing: -0.02em; }
.right-track-artist { font-size: 14px; color: var(--text-subdued); margin-top: 4px; cursor: pointer; display: inline-block; transition: color 0.15s var(--encore-productive); }
.right-track-artist:hover { color: var(--text-base); text-decoration: underline; }

.about-artist-card { background: var(--background-elevated-base); border-radius: 8px; overflow: hidden; cursor: pointer; transition: background-color 0.2s var(--encore-productive); }
.about-artist-card:hover { background: var(--background-elevated-highlight); }
.about-artist-banner { position: relative; height: 170px; background: #282828; overflow: hidden; }
.about-artist-banner img { width: 100%; height: 100%; object-fit: cover; }
.about-artist-banner::after { content: ''; position: absolute; inset: 0; background: linear-gradient(180deg, rgba(0, 0, 0, 0.45) 0%, rgba(0, 0, 0, 0.05) 55%, rgba(18, 18, 18, 0.88) 100%); }
.about-artist-tag { position: absolute; top: 12px; left: 12px; z-index: 2; font-size: 13px; font-weight: 700; color: var(--text-base); }
.about-artist-body { padding: 14px; display: flex; flex-direction: column; gap: 6px; }
.about-artist-name { font-size: 16px; font-weight: 700; color: var(--text-base); }
.about-artist-stat { font-size: 13px; color: var(--text-subdued); }

.upnext-card { background: var(--background-elevated-base); border-radius: 8px; padding: 14px; display: flex; flex-direction: column; gap: 8px; }
.upnext-head { display: flex; justify-content: space-between; align-items: center; font-size: 13px; font-weight: 700; }

/* === ГЛАВНАЯ: ГРАДИЕНТ + БЫСТРАЯ СЕТКА 2x4 === */
.home-grad { padding: 16px 24px 8px; background-image: linear-gradient(rgba(29, 185, 84, 0.24) 0%, var(--background-base) 256px); }
.home-pills { display: flex; gap: 8px; margin-bottom: 16px; flex-wrap: wrap; }
.home-eyebrow { font-size: 12px; font-weight: 500; color: var(--text-subdued); margin-bottom: 2px; }
.quick-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin-bottom: 18px; }
.quick-tile { display: flex; align-items: center; gap: 12px; height: 56px; border-radius: 4px; background: var(--background-tinted-base); overflow: hidden; cursor: pointer; position: relative; padding-right: 48px; transition: background-color 0.3s var(--encore-productive); }
.quick-tile:hover { background: rgba(255, 255, 255, 0.2); }
.quick-tile img, .quick-tile-box { width: 56px; height: 56px; object-fit: cover; flex-shrink: 0; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
.quick-tile-liked { background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; }
.quick-tile-wave { background: linear-gradient(135deg, #1db954, #0d4b2d 70%, #121212); display: flex; align-items: center; justify-content: center; color: #ffffff; }
.quick-tile-name { font-size: 14px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.quick-play { position: absolute; right: 8px; width: 40px; height: 40px; border-radius: 9999px; background: var(--essential-bright-accent); color: #000000; display: flex; align-items: center; justify-content: center; opacity: 0; transform: scale(0.92); box-shadow: 0 8px 8px rgba(0, 0, 0, 0.3); transition: opacity 0.2s ease-out, transform 0.2s ease-out, background-color 0.15s var(--encore-productive); }
.quick-tile:hover .quick-play { opacity: 1; transform: scale(1); }
.quick-play:hover, .quick-tile:hover .quick-play:hover { background: var(--bright-accent-hover); transform: scale(1.04); }
.quick-play:active, .quick-tile:hover .quick-play:active { background: var(--bright-accent-press); transform: scale(1); }

/* === КАРТОЧКИ И КАРУСЕЛИ === */
.section-head { display: flex; align-items: center; justify-content: space-between; margin: 24px 0 12px; }
.section-title { font-family: var(--encore-title-font-stack); font-size: 22px; font-weight: 700; letter-spacing: -0.04em; }
.show-all { font-size: 13px; font-weight: 700; color: var(--text-subdued); cursor: pointer; background: none; border: none; transition: color 0.15s var(--encore-productive); }
.show-all:hover { color: var(--text-base); text-decoration: underline; }
.h-scroll { display: flex; gap: 14px; overflow-x: auto; padding-bottom: 10px; }
.card { width: 176px; flex-shrink: 0; cursor: pointer; background: #181818; padding: 14px; border-radius: 8px; transition: background-color 0.3s var(--encore-productive); position: relative; }
.card:hover { background: #282828; }
.card-img-wrap { position: relative; width: 148px; height: 148px; }
.card img { width: 148px; height: 148px; border-radius: 6px; object-fit: cover; background: #282828; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
.card.artist-card img { border-radius: 9999px; }
.card-play { position: absolute; right: 8px; bottom: 8px; width: 48px; height: 48px; border-radius: 9999px; background: #1ed760; color: #000000; display: flex; align-items: center; justify-content: center; box-shadow: 0 8px 8px rgba(0, 0, 0, 0.3); opacity: 0; transform: translateY(8px); transition: transform 0.2s ease-out, opacity 0.2s ease-out, background-color 0.15s var(--encore-productive); }
.card:hover .card-play, .top-result-card:hover .card-play { opacity: 1; transform: translateY(0); }
.card-play:hover, .card:hover .card-play:hover, .top-result-card:hover .card-play:hover { background: #3be477; transform: scale(1.04); }
.card-play:active, .card:hover .card-play:active, .top-result-card:hover .card-play:active { background: #1abc54; transform: scale(1); }
.card-name { font-size: 14px; font-weight: 700; margin-top: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.card-sub { font-size: 13px; color: var(--text-subdued); margin-top: 4px; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; line-height: 1.38; }

/* === ПОИСК: ПЛИТКИ ЖАНРОВ (16:9) + ЛУЧШИЙ РЕЗУЛЬТАТ === */
.genre-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(192px, 1fr)); gap: 20px; margin-top: 16px; }
.genre-tile { position: relative; aspect-ratio: 16 / 9; border-radius: 8px; padding: 16px; overflow: hidden; cursor: pointer; transition: transform 0.15s var(--encore-productive), filter 0.15s var(--encore-productive); }
.genre-tile:hover { transform: scale(1.02); filter: brightness(1.06); }
.genre-title { font-family: var(--encore-title-font-stack); font-size: 20px; font-weight: 700; letter-spacing: -0.04em; color: #ffffff; position: relative; z-index: 2; max-width: 72%; line-height: 1.2; }
.genre-art { position: absolute; right: 0; bottom: 0; width: 92px; height: 92px; border-radius: 4px; transform: rotate(25deg) translate(18%, -2%); box-shadow: 0 2px 4px rgba(0, 0, 0, 0.2); background: rgba(0, 0, 0, 0.22); border: 1px solid rgba(255, 255, 255, 0.14); display: flex; align-items: center; justify-content: center; color: rgba(255, 255, 255, 0.88); }

.search-top-grid { display: grid; grid-template-columns: minmax(260px, 390px) 1fr; gap: 20px; margin-top: 16px; }
.top-result-card { background: #181818; border-radius: 8px; padding: 20px; position: relative; cursor: pointer; transition: background-color 0.3s var(--encore-productive); display: flex; flex-direction: column; gap: 14px; }
.top-result-card:hover { background: #282828; }
.top-result-img { width: 92px; height: 92px; object-fit: cover; border-radius: 6px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); background: #282828; }
.top-result-img.round { border-radius: 9999px; }
.top-result-title { font-family: var(--encore-title-font-stack); font-size: 32px; font-weight: 700; letter-spacing: -0.04em; line-height: 1.1; }
.top-result-card .card-play { right: 20px; bottom: 20px; width: 48px; height: 48px; }

/* === ШАПКИ ПЛЕЙЛИСТА / АЛЬБОМА / ИСПОЛНИТЕЛЯ === */
.pl-hero { display: flex; align-items: flex-end; gap: 24px; padding: 30px 24px 24px; }
.pl-hero-cover, .pl-hero-liked { width: 192px; height: 192px; border-radius: 4px; box-shadow: 0 4px 60px rgba(0, 0, 0, 0.5); flex-shrink: 0; }
.pl-hero-cover { object-fit: cover; background: #282828; }
.pl-hero-liked { background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; }
.pl-hero-meta { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.pl-hero-type { font-size: 12px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.7px; color: var(--text-base); }
.pl-hero-title { font-family: var(--encore-title-font-stack); font-size: 48px; font-weight: 900; letter-spacing: -0.04em; line-height: 1.06; overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.pl-hero-desc { font-size: 13px; color: rgba(255, 255, 255, 0.75); }
.pl-hero-sub { font-size: 13px; color: #e2e2e2; font-weight: 500; display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }

.action-bar { display: flex; align-items: center; gap: 16px; padding: 20px 24px 16px; flex-wrap: wrap; }
.big-play-btn { width: 56px; height: 56px; border-radius: 9999px; background: #1ed760; color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; box-shadow: 0 8px 8px rgba(0, 0, 0, 0.3); transition: transform 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive); flex-shrink: 0; }
.big-play-btn:hover { background: #3be477; transform: scale(1.04); }
.big-play-btn:active { background: #1abc54; transform: scale(1); }
.follow-btn { background: transparent; color: var(--text-base); border: 1px solid rgba(255, 255, 255, 0.35); border-radius: 9999px; padding: 7px 16px; font-size: 13px; font-weight: 700; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: border-color 0.15s var(--encore-productive), transform 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.follow-btn:hover { border-color: var(--essential-base); transform: scale(1.04); }
.follow-btn:active { transform: scale(1); }
.follow-btn.on { border-color: var(--essential-bright-accent); color: var(--text-bright-accent); }
.pl-filter-input { margin-left: auto; background: var(--background-tinted-base); border: none; border-radius: 4px; padding: 7px 12px; color: var(--text-base); font-size: 13px; outline: none; width: 210px; box-shadow: inset 0 0 0 1px transparent; transition: background-color 0.15s var(--encore-productive), box-shadow 0.15s var(--encore-productive); }
.pl-filter-input:focus { box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.35); background: var(--background-tinted-highlight); }

/* === ПРОФИЛЬ АРТИСТА 1-В-1 SPOTIFY === */
.artist-sticky-bar { position: sticky; top: 0; z-index: 25; height: 0; overflow: hidden; opacity: 0; padding: 0 24px; display: flex; align-items: center; gap: 14px; transition: opacity 0.2s var(--encore-productive), height 0.2s var(--encore-productive); box-shadow: 0 8px 20px rgba(0, 0, 0, 0.45); pointer-events: none; }
.artist-sticky-bar.visible { height: 64px; opacity: 1; pointer-events: auto; }
.artist-hero-spotify { display: flex; align-items: flex-end; gap: 28px; padding: 34px 28px 28px; min-height: 280px; }
.artist-hero-avatar { width: 220px; height: 220px; border-radius: 9999px; object-fit: cover; flex-shrink: 0; box-shadow: 0 4px 60px rgba(0, 0, 0, 0.5); background: #282828; }
.artist-hero-avatar-fallback { display: flex; align-items: center; justify-content: center; font-size: 84px; font-weight: 900; color: #ffffff; background: linear-gradient(135deg, #1db954, #1e3264); }
.artist-hero-info { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.artist-hero-name-xl { font-family: var(--encore-title-font-stack); font-size: 74px; font-weight: 900; letter-spacing: -0.04em; line-height: 1.02; color: var(--text-base); text-shadow: 0 4px 24px rgba(0, 0, 0, 0.45); overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.verified-row { display: flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 600; color: var(--text-base); }
.artist-hero-stats { font-size: 15px; font-weight: 500; color: #ececec; margin-top: 4px; }
.latest-release-thumb { width: 38px; height: 48px; border-radius: 6px; overflow: hidden; border: 2px solid rgba(255, 255, 255, 0.45); cursor: pointer; flex-shrink: 0; transition: transform 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive); }
.latest-release-thumb:hover { transform: scale(1.06); border-color: #ffffff; }
.latest-release-thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
.explicit-badge { display: inline-flex; align-items: center; justify-content: center; width: 14px; height: 14px; font-size: 8px; font-weight: 700; line-height: 1; color: #121212; background: rgba(255, 255, 255, 0.6); border-radius: 2px; flex-shrink: 0; }
.this-is-cover, .artist-radio-cover { position: relative; width: 148px; height: 148px; border-radius: 6px; overflow: hidden; background: linear-gradient(135deg, #1db954 0%, #191414 100%); box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
.artist-radio-cover { background: linear-gradient(135deg, #2e77d0 0%, #5038a0 55%, #121212 100%); }
.this-is-cover img, .artist-radio-cover img { width: 100%; height: 100%; object-fit: cover; opacity: 0.72; }
.this-is-tag { position: absolute; top: 10px; left: 10px; font-size: 10px; font-weight: 900; letter-spacing: 1px; background: var(--essential-bright-accent); color: #000000; padding: 2px 6px; border-radius: 3px; }
.artist-radio-cover .this-is-tag { background: #ffffff; color: #000000; }
.this-is-name { position: absolute; left: 10px; right: 10px; bottom: 10px; font-size: 16px; font-weight: 900; color: #ffffff; text-shadow: 0 2px 10px rgba(0, 0, 0, 0.85); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.artist-bio-card { background: var(--background-elevated-base); border-radius: 8px; padding: 18px 20px; margin-top: 10px; max-width: 760px; color: #d6d6d6; font-size: 14px; line-height: 1.62; }
.artist-error-box { background: #181818; border: 1px solid rgba(255, 107, 107, 0.3); border-radius: 8px; padding: 22px; max-width: 480px; display: flex; flex-direction: column; gap: 12px; }

/* === ТАБЛИЦА ТРЕКОВ 1-В-1 SPOTIFY (STICKY HEADER + 56px ROWS) === */
.track-table-head { position: sticky; top: 0; z-index: 12; height: 36px; display: grid; grid-template-columns: 36px minmax(200px, 2.4fr) minmax(120px, 1.3fr) 96px 118px; gap: 12px; align-items: center; background: var(--background-base); border-bottom: 1px solid rgba(255, 255, 255, 0.1); color: var(--text-subdued); font-size: 12px; font-weight: 500; letter-spacing: 0.04em; margin: 0 0 8px; padding: 0 28px; transition: background-color 0.15s var(--encore-productive), box-shadow 0.15s var(--encore-productive); }
.track-table-head.stuck { background: #1a1a1a; border-bottom-color: rgba(255, 255, 255, 0.12); box-shadow: 0 6px 16px rgba(0, 0, 0, 0.45); }
.track-table-head.compact { grid-template-columns: 36px minmax(200px, 2.4fr) minmax(100px, 1fr) 110px; }
.track-table-head.album-mode { grid-template-columns: 36px 1fr 110px; }

.track-row { height: 56px; display: grid; grid-template-columns: 36px minmax(200px, 2.4fr) minmax(120px, 1.3fr) 96px 118px; gap: 12px; align-items: center; border-radius: 4px; margin: 0 12px; padding: 0 16px; cursor: pointer; transition: background-color 0.12s var(--encore-productive); }
.track-row.compact { grid-template-columns: 36px minmax(200px, 2.4fr) minmax(100px, 1fr) 110px; }
.track-row.album-mode { grid-template-columns: 36px 1fr 110px; }
.track-row:hover { background: rgba(255, 255, 255, 0.1); }
.track-row.playing { background: rgba(29, 185, 84, 0.12); }
.track-row.playing:hover { background: rgba(255, 255, 255, 0.14); }

.track-num-cell { position: relative; display: flex; align-items: center; justify-content: center; height: 22px; color: var(--text-subdued); font-size: 14px; font-variant-numeric: tabular-nums; }
.track-row .row-play-hover { display: none; color: var(--text-base); }
.track-row:hover .row-num-idle { display: none; }
.track-row:hover .row-play-hover { display: inline-flex; }

.track-main { display: flex; align-items: center; gap: 12px; min-width: 0; }
.track-album, .track-date, .track-plays { font-size: 13px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }
.track-plays { text-align: right; }
.track-actions-cell { display: flex; align-items: center; justify-content: flex-end; gap: 10px; }
.row-action-btn { opacity: 0; background: none; border: none; color: var(--text-subdued); cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 3px; transition: opacity 0.12s var(--encore-productive), color 0.12s var(--encore-productive); }
.row-action-btn.liked { opacity: 1; color: var(--essential-bright-accent); }
.track-row:hover .row-action-btn { opacity: 1; }
.row-action-btn:hover { color: var(--text-base); }
.artist-link { color: var(--text-subdued); cursor: pointer; transition: color 0.12s var(--encore-productive); }
.artist-link:hover { color: var(--text-base); text-decoration: underline; }

.row { display: flex; align-items: center; gap: 12px; padding: 8px; border-radius: 6px; cursor: pointer; transition: background-color 0.15s var(--encore-productive); }
.row:hover { background: var(--background-highlight); }
.row.selected { background: var(--background-tinted-base); }
.row.selected:hover { background: var(--background-tinted-highlight); }
.cover { width: 44px; height: 44px; border-radius: 4px; object-fit: cover; background: #282828; flex-shrink: 0; }
.cover.round { border-radius: 9999px; }
.liked-box { width: 44px; height: 44px; border-radius: 4px; background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; flex-shrink: 0; }
.meta { flex: 1; min-width: 0; }
.title { font-size: 14px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--text-base); }
.title.active { color: var(--text-bright-accent); }
.sub { font-size: 13px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; margin-top: 2px; display: flex; align-items: center; gap: 5px; }
.dur { font-size: 13px; color: var(--text-subdued); text-align: right; font-variant-numeric: tabular-nums; min-width: 38px; }

/* === ЭКРАН «ПЛЕЕР И ТЕКСТ» + РЕЖИМ КЛИПА (IMMERSIVE) === */
.imm-stage { position: relative; flex: 1; min-height: 0; height: 100%; display: flex; flex-direction: column; overflow: hidden; border-radius: 8px; }
.imm-bg-video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0.42; filter: saturate(1.1) blur(1px); pointer-events: none; z-index: 0; }
.imm-bg-scrim { position: absolute; inset: 0; background: linear-gradient(180deg, rgba(10, 9, 12, 0.45) 0%, rgba(10, 9, 12, 0.72) 100%); pointer-events: none; z-index: 0; }
.imm-viz-canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; z-index: 1; transition: opacity 0.28s var(--encore-productive); }
.imm-viz-canvas.with-clip { opacity: 0.16; }
.imm-viz-canvas.dim { opacity: 0.12; }
.imm-viz-canvas.hidden { opacity: 0; }

.imm-topbar { position: relative; z-index: 5; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 14px 20px; flex-shrink: 0; }
.imm-top-left, .imm-top-right { display: flex; align-items: center; gap: 8px; min-width: 0; }
.imm-viz-ctrl { display: inline-flex; align-items: center; gap: 7px; height: 32px; padding: 0 11px; border-radius: 9999px; border: 1px solid rgba(255, 255, 255, 0.14); background: rgba(20, 18, 22, 0.56); backdrop-filter: blur(12px); color: rgba(255, 255, 255, 0.82); }
.imm-viz-label { font-size: 11px; font-weight: 700; color: rgba(255, 255, 255, 0.72); white-space: nowrap; }
.imm-viz-range { width: 68px; height: 4px; flex: none; }
.imm-viz-val { font-size: 11px; font-weight: 700; color: #ffffff; min-width: 30px; text-align: right; font-variant-numeric: tabular-nums; }
.imm-source-tag { font-size: 11px; font-weight: 600; color: rgba(255, 255, 255, 0.65); padding: 4px 10px; border-radius: 9999px; background: rgba(255, 255, 255, 0.08); white-space: nowrap; }
.imm-pill-btn { display: inline-flex; align-items: center; gap: 6px; border: 1px solid rgba(255, 255, 255, 0.14); background: rgba(20, 18, 22, 0.56); backdrop-filter: blur(12px); color: #ffffff; border-radius: 9999px; padding: 6px 14px; font-size: 12px; font-weight: 700; cursor: pointer; white-space: nowrap; transition: background-color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); }
.imm-pill-btn:hover { background: rgba(255, 255, 255, 0.16); transform: scale(1.02); }
.imm-pill-btn.strong { background: rgba(0, 0, 0, 0.65); border-color: rgba(255, 255, 255, 0.26); }
.imm-icon-btn { width: 32px; height: 32px; border-radius: 9999px; border: 1px solid rgba(255, 255, 255, 0.14); background: rgba(20, 18, 22, 0.56); backdrop-filter: blur(12px); color: rgba(255, 255, 255, 0.85); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive); }
.imm-icon-btn:hover { background: rgba(255, 255, 255, 0.16); color: #ffffff; }
.imm-icon-btn.on { color: #1db954; border-color: rgba(29, 185, 84, 0.55); background: rgba(29, 185, 84, 0.18); }

.imm-tabs { display: flex; align-items: center; gap: 4px; padding: 4px; border-radius: 9999px; background: rgba(20, 18, 22, 0.62); backdrop-filter: blur(14px); border: 1px solid rgba(255, 255, 255, 0.1); }
.imm-tab { border: none; background: transparent; color: rgba(255, 255, 255, 0.72); border-radius: 9999px; padding: 6px 14px; font-size: 12px; font-weight: 700; cursor: pointer; white-space: nowrap; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.imm-tab:hover { color: #ffffff; }
.imm-tab.active { background: #ffffff; color: #000000; }

.imm-body { position: relative; z-index: 4; flex: 1; min-height: 0; display: flex; overflow: hidden; padding: 0 28px 24px; }
.imm-split { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(300px, 410px) 1fr; gap: 36px; align-items: stretch; width: 100%; }
.imm-player-col { display: flex; align-items: center; justify-content: center; min-width: 0; }
.imm-player-card { width: 100%; max-width: 390px; background: rgba(24, 14, 18, 0.68); backdrop-filter: blur(22px); border: 1px solid rgba(255, 255, 255, 0.12); border-radius: 18px; padding: 20px; display: flex; flex-direction: column; gap: 18px; box-shadow: 0 24px 60px rgba(0, 0, 0, 0.52); }
.imm-card-head { display: flex; align-items: flex-start; gap: 14px; }
.imm-cover-wrap { position: relative; width: 88px; height: 88px; flex-shrink: 0; border-radius: 10px; overflow: hidden; background: #262626; box-shadow: 0 10px 26px rgba(0, 0, 0, 0.55); }
.imm-cover { width: 100%; height: 100%; object-fit: cover; display: block; }
.imm-live-badge { position: absolute; top: 6px; left: 6px; display: inline-flex; align-items: center; gap: 4px; padding: 2px 6px; border-radius: 9999px; background: rgba(0, 0, 0, 0.68); color: #ffffff; font-size: 9px; font-weight: 700; white-space: nowrap; }
.imm-live-dot { width: 5px; height: 5px; border-radius: 9999px; background: #b3b3b3; }
.imm-live-dot.playing { background: #ff5b6b; box-shadow: 0 0 6px #ff5b6b; }
.imm-card-meta { flex: 1; min-width: 0; padding-top: 2px; }
.imm-track-title { font-family: var(--encore-title-font-stack); font-size: 19px; font-weight: 800; color: #ffffff; line-height: 1.22; letter-spacing: -0.02em; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
.imm-track-artist { font-size: 13px; color: rgba(255, 255, 255, 0.78); margin-top: 4px; cursor: pointer; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.imm-track-artist:hover { color: #ffffff; text-decoration: underline; }
.imm-track-album { font-size: 11px; color: rgba(255, 255, 255, 0.5); margin-top: 2px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.imm-card-toggles { display: flex; flex-direction: column; gap: 6px; flex-shrink: 0; }
.imm-mini-btn { width: 28px; height: 28px; border-radius: 9999px; border: none; background: rgba(255, 255, 255, 0.08); color: rgba(255, 255, 255, 0.76); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; transition: background-color 0.14s var(--encore-productive), color 0.14s var(--encore-productive); }
.imm-mini-btn:hover { background: rgba(255, 255, 255, 0.18); color: #ffffff; }
.imm-mini-btn.on { color: #1db954; background: rgba(29, 185, 84, 0.18); }

.imm-scrub-wrap { display: flex; flex-direction: column; gap: 6px; }
.imm-scrub { width: 100%; height: 4px; flex: none; }
.imm-scrub-wrap:hover .sp-range { --slider-fill: #ffffff; }
.imm-scrub-wrap:hover .sp-range::-webkit-slider-thumb { opacity: 1; }
.imm-time-row { display: flex; justify-content: space-between; font-size: 11px; color: rgba(255, 255, 255, 0.65); font-variant-numeric: tabular-nums; }
.imm-controls { display: flex; align-items: center; justify-content: center; gap: 28px; }
.imm-play-btn { width: 44px; height: 44px; border-radius: 9999px; background: #ffffff; color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; box-shadow: 0 8px 20px rgba(0, 0, 0, 0.45); transition: transform 0.14s var(--encore-productive), background-color 0.14s var(--encore-productive); }
.imm-play-btn:hover { transform: scale(1.06); background: #f2f2f2; }

.imm-lyrics-col { overflow-y: auto; padding: 36vh 16px 40vh 4px; min-height: 0; }
.imm-lyrics-col::-webkit-scrollbar { width: 6px; }
.imm-lyrics-col::-webkit-scrollbar-thumb { background: rgba(255, 255, 255, 0.18); border-radius: 9999px; }
.imm-lyrics-col::-webkit-scrollbar-thumb:hover { background: rgba(255, 255, 255, 0.36); }
.imm-lyrics-list { max-width: 680px; display: flex; flex-direction: column; gap: 18px; }
.imm-lyric-line { font-size: 27px; font-weight: 800; line-height: 1.32; color: rgba(255, 255, 255, 0.36); cursor: pointer; transition: color 0.2s var(--encore-productive), transform 0.2s var(--encore-productive), text-shadow 0.2s var(--encore-productive); transform-origin: left center; }
.imm-lyric-line:hover { color: rgba(255, 255, 255, 0.82); }
.imm-lyric-line.past { color: rgba(255, 255, 255, 0.56); }
.imm-lyric-line.active { color: #ffffff; transform: scale(1.03); text-shadow: 0 0 28px rgba(255, 255, 255, 0.42); }
.imm-empty-note { font-size: 16px; font-weight: 600; color: rgba(255, 255, 255, 0.72); line-height: 1.5; max-width: 520px; }

/* Режим клипа (16:9) */
.imm-clip-stage { flex: 1; min-height: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 18px; width: 100%; }
.imm-clip-box { position: relative; width: 100%; max-width: 820px; aspect-ratio: 16 / 9; border-radius: 16px; overflow: hidden; background: #000000; box-shadow: 0 26px 70px rgba(0, 0, 0, 0.65); border: 1px solid rgba(255, 255, 255, 0.14); }
.imm-clip-video { width: 100%; height: 100%; object-fit: cover; display: block; }
.imm-clip-overlay-top { position: absolute; top: 14px; right: 14px; display: flex; gap: 8px; z-index: 3; }
.imm-clip-overlay-bottom { position: absolute; left: 16px; right: 16px; bottom: 14px; z-index: 3; padding: 10px 14px; border-radius: 10px; background: linear-gradient(180deg, rgba(0,0,0,0.45), rgba(0,0,0,0.78)); backdrop-filter: blur(8px); }
.imm-clip-title { font-size: 14px; font-weight: 800; color: #ffffff; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.imm-clip-ch { font-size: 12px; color: rgba(255, 255, 255, 0.7); margin-top: 2px; }
.imm-clip-lyric-strip { width: 100%; max-width: 820px; height: 48px; overflow: hidden; display: flex; align-items: center; justify-content: center; position: relative; }
.imm-clip-lyric-item { display: none; font-size: 19px; font-weight: 800; color: #ffffff; text-align: center; text-shadow: 0 0 22px rgba(255, 255, 255, 0.35); cursor: pointer; }
.imm-clip-lyric-item.active { display: block; }
.imm-clip-placeholder { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; text-align: center; max-width: 480px; padding: 36px; border-radius: 16px; background: rgba(20, 18, 22, 0.65); backdrop-filter: blur(18px); border: 1px solid rgba(255, 255, 255, 0.12); color: rgba(255, 255, 255, 0.9); }
.imm-clip-spinner { width: 32px; height: 32px; border-radius: 9999px; border: 3px solid rgba(255, 255, 255, 0.2); border-top-color: #1db954; animation: sp-spin 0.8s linear infinite; }
@keyframes sp-spin { to { transform: rotate(360deg); } }

/* Вкладка очереди внутри иммерсивного экрана */
.imm-queue-wrap { flex: 1; min-height: 0; display: flex; justify-content: center; overflow-y: auto; width: 100%; }
.imm-queue-panel { width: 100%; max-width: 640px; background: rgba(20, 18, 22, 0.68); backdrop-filter: blur(22px); border: 1px solid rgba(255, 255, 255, 0.12); border-radius: 16px; padding: 20px; align-self: flex-start; }

/* Кнопка «Переключить на клип» в правой колонке */
.clip-switch-btn { display: inline-flex; align-items: center; justify-content: center; gap: 8px; width: 100%; padding: 8px 12px; border-radius: 9999px; border: 1px solid rgba(255, 255, 255, 0.16); background: rgba(255, 255, 255, 0.06); color: #ffffff; font-size: 12px; font-weight: 700; cursor: pointer; transition: background-color 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); }
.clip-switch-btn:hover { background: rgba(255, 255, 255, 0.14); border-color: rgba(255, 255, 255, 0.3); transform: scale(1.01); }

/* === ЭКРАН ТЕКСТА ПЕСНИ (LEGACY + MINI CARD) === */
.lyric-line { font-family: var(--encore-title-font-stack); font-size: 28px; font-weight: 700; line-height: 1.38; color: rgba(255, 255, 255, 0.42); cursor: pointer; transition: color 0.18s var(--encore-productive), transform 0.18s var(--encore-productive); transform-origin: left center; }
.lyric-line:hover { color: rgba(255, 255, 255, 0.86); }
.lyric-line.past { color: rgba(255, 255, 255, 0.72); }
.lyric-line.active { color: #ffffff; transform: scale(1.02); }
.lyric-plain { max-width: 760px; font-size: 21px; font-weight: 700; line-height: 1.65; color: rgba(255, 255, 255, 0.92); white-space: pre-wrap; }
.lyrics-card-mini { background: linear-gradient(135deg, #24576b, #1a3744); border-radius: 8px; padding: 14px; display: flex; flex-direction: column; gap: 8px; cursor: pointer; transition: filter 0.15s var(--encore-productive); }
.lyrics-card-mini:hover { filter: brightness(1.1); }
.lyrics-card-mini-text { font-size: 13px; font-weight: 700; line-height: 1.48; color: rgba(255, 255, 255, 0.9); display: -webkit-box; -webkit-line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden; white-space: pre-wrap; }

/* === НАСТРОЙКИ === */
.settings-wrap { max-width: 760px; padding: 28px 32px 60px; display: flex; flex-direction: column; gap: 22px; }
.settings-card { background: #181818; border-radius: 8px; padding: 20px 22px; display: flex; flex-direction: column; gap: 14px; border: 1px solid var(--decorative-subdued); }
.settings-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
.settings-label { font-size: 15px; font-weight: 700; color: var(--text-base); }
.settings-desc { font-size: 13px; color: var(--text-subdued); margin-top: 3px; }
.toggle-switch { width: 44px; height: 24px; border-radius: 9999px; background: #535353; border: none; position: relative; cursor: pointer; transition: background-color 0.16s var(--encore-productive); flex-shrink: 0; }
.toggle-switch.on { background: var(--essential-bright-accent); }
.toggle-switch::after { content: ''; position: absolute; top: 3px; left: 3px; width: 18px; height: 18px; border-radius: 9999px; background: #ffffff; transition: transform 0.16s var(--encore-productive); }
.toggle-switch.on::after { transform: translateX(20px); }

/* === 3. НИЖНЯЯ ПАНЕЛЬ ПЛЕЕРА (NOW PLAYING BAR 72px) === */
.player-bar { height: var(--now-playing-bar-height); background: #000000; padding: 0 16px; display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-shrink: 0; }
.pb-left { width: 30%; min-width: 180px; display: flex; align-items: center; gap: 12px; }
.pb-center { width: 40%; max-width: 722px; display: flex; flex-direction: column; align-items: center; gap: 6px; }
.pb-btns { display: flex; align-items: center; gap: 16px; }
.pb-play { width: 32px; height: 32px; border-radius: 9999px; background: var(--essential-base); color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; transition: transform 0.12s var(--encore-productive), background-color 0.12s var(--encore-productive); }
.pb-play:hover { transform: scale(1.06); background: #f0f0f0; }
.pb-play:active { transform: scale(1); background: #c7c7c7; }
.pb-scrub-row { width: 100%; display: flex; align-items: center; gap: 8px; font-size: 11px; color: var(--text-subdued); font-variant-numeric: tabular-nums; }
.pb-right { width: 30%; min-width: 180px; display: flex; align-items: center; justify-content: flex-end; gap: 8px; }
.cf-badge { background: var(--background-tinted-base); color: var(--text-subdued); border: none; border-radius: 9999px; padding: 4px 10px; font-size: 11px; font-weight: 700; cursor: pointer; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.cf-badge:hover { background: var(--background-tinted-highlight); color: var(--text-base); }
.cf-badge.on { color: var(--text-bright-accent); background: rgba(30, 215, 96, 0.14); }

/* Прогресс-бар и слайдер громкости (1589.css) */
.sp-range { -webkit-appearance: none; appearance: none; height: 4px; border-radius: 2px; background: linear-gradient(to right, var(--slider-fill, #ffffff) var(--pct, 0%), rgba(255, 255, 255, 0.3) var(--pct, 0%)); outline: none; cursor: pointer; }
.sp-range.scrub { flex: 1; }
.sp-range.vol { width: 93px; }
.sp-range:hover, .sp-range:active, .pb-scrub-row:hover .sp-range { --slider-fill: #1db954; }
.sp-range::-webkit-slider-thumb { -webkit-appearance: none; appearance: none; width: 12px; height: 12px; border-radius: 50%; background: #ffffff; box-shadow: 0 2px 4px rgba(0, 0, 0, 0.5); opacity: 0; transition: opacity 0.12s var(--encore-productive); }
.sp-range:hover::-webkit-slider-thumb, .sp-range:active::-webkit-slider-thumb, .pb-scrub-row:hover .sp-range::-webkit-slider-thumb { opacity: 1; }
.sp-range::-moz-range-thumb { width: 12px; height: 12px; border: none; border-radius: 50%; background: #ffffff; box-shadow: 0 2px 4px rgba(0, 0, 0, 0.5); opacity: 0; transition: opacity 0.12s var(--encore-productive); }
.sp-range:hover::-moz-range-thumb, .sp-range:active::-moz-range-thumb, .pb-scrub-row:hover .sp-range::-moz-range-thumb { opacity: 1; }

.ctrl-btn { background: none; border: none; color: var(--text-subdued); cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 5px; transition: color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); position: relative; }
.ctrl-btn:hover { color: var(--text-base); }
.ctrl-btn:active { transform: scale(0.95); }
.ctrl-btn.on { color: var(--essential-bright-accent); }
.ctrl-btn.on::after { content: ''; position: absolute; bottom: -2px; left: 50%; transform: translateX(-50%); width: 4px; height: 4px; border-radius: 9999px; background: var(--essential-bright-accent); }

/* === КОНТЕКСТНОЕ МЕНЮ ТРЕКА === */
.ctx-backdrop { position: fixed; inset: 0; z-index: 250; }
.ctx-menu { position: fixed; width: 236px; background: #282828; border-radius: 4px; padding: 4px; box-shadow: 0 16px 24px rgba(0, 0, 0, 0.3), 0 6px 8px rgba(0, 0, 0, 0.2); z-index: 260; }

/* === СТАТУС-БАР И МОДАЛКИ === */
.status-bar { padding: 8px 14px; font-size: 12px; font-weight: 600; color: var(--text-bright-accent); background: rgba(30, 215, 96, 0.14); margin: 10px 20px 0; border-radius: 6px; flex-shrink: 0; }
.status-bar.err { color: #ff7b7b; background: rgba(255, 107, 107, 0.16); }
.modal-bg { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.82); display: flex; align-items: center; justify-content: center; z-index: 300; padding: 16px; }
.modal { background: #181818; border: 1px solid var(--decorative-subdued); border-radius: 12px; padding: 24px; width: 100%; max-width: 480px; display: flex; flex-direction: column; gap: 12px; max-height: 90vh; overflow-y: auto; box-shadow: 0 16px 32px rgba(0, 0, 0, 0.65); }
.modal h3 { font-family: var(--encore-title-font-stack); font-size: 19px; font-weight: 700; }
.modal p { font-size: 13px; color: var(--text-subdued); line-height: 1.5; }
.modal-input { width: 100%; padding: 11px 14px; border-radius: 6px; border: 1px solid #3e3e3e; background: var(--background-elevated-base); color: var(--text-base); font-size: 13px; outline: none; transition: border-color 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive); }
.modal-input:focus { border-color: var(--essential-bright-accent); background: var(--background-elevated-highlight); }
.modal-actions { display: flex; gap: 10px; justify-content: flex-end; margin-top: 4px; flex-wrap: wrap; }

/* === МОБИЛЬНЫЙ МИНИ-ПЛЕЕР, НАВИГАЦИЯ И FULLSCREEN NOW PLAYING (< 900px) === */
.mobile-mini-player { display: none; margin: 0 8px 6px; background: var(--background-elevated-highlight); border-radius: 8px; padding: 8px 10px 10px; align-items: center; gap: 10px; position: relative; overflow: hidden; cursor: pointer; flex-shrink: 0; }
.mobile-mini-bar { position: absolute; left: 0; right: 0; bottom: 0; height: 2px; background: rgba(255, 255, 255, 0.16); }
.mobile-mini-fill { height: 100%; width: 0%; background: #ffffff; transition: width 0.25s linear; }
.mobile-nav { display: none; height: 58px; background: linear-gradient(180deg, rgba(0, 0, 0, 0.85), #000000); border-top: 1px solid #1b1b1b; justify-content: space-around; align-items: center; flex-shrink: 0; }
.nav-item { display: flex; flex-direction: column; align-items: center; gap: 4px; font-size: 11px; color: var(--text-subdued); cursor: pointer; background: none; border: none; padding: 4px 16px; }
.nav-item.active { color: var(--text-base); font-weight: 700; }

.mob-np-overlay { position: fixed; inset: 0; z-index: 280; background: linear-gradient(180deg, #274450 0%, #141d22 50%, var(--background-base) 100%); display: flex; flex-direction: column; overflow-y: auto; padding: 18px 22px 36px; gap: 20px; }
.mob-np-top { display: flex; align-items: center; justify-content: space-between; }
.mob-np-cover { width: 100%; max-width: 360px; aspect-ratio: 1 / 1; border-radius: 8px; object-fit: cover; margin: 6px auto; box-shadow: 0 16px 40px rgba(0, 0, 0, 0.55); }
.mob-np-controls { display: flex; align-items: center; justify-content: space-between; max-width: 360px; width: 100%; margin: 0 auto; }
.mob-np-play { width: 62px; height: 62px; border-radius: 9999px; background: #ffffff; color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; transition: transform 0.12s var(--encore-productive); }
.mob-np-play:active { transform: scale(0.96); }

@media (min-width: 900px) {
  .left-col { display: flex; }
  .right-col.open { display: flex; }
}
@media (min-width: 1280px) {
  .pl-hero-cover, .pl-hero-liked { width: 232px; height: 232px; }
}
@media (max-width: 1180px) {
  .quick-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
}
@media (max-width: 899px) {
  .topbar { height: 56px; padding: 8px 12px; }
  .topbar-left, .topbar-right { min-width: auto; }
  .topbar-center { display: none; }
  .top-search-wrap { min-width: 0; max-width: 100%; }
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
  .track-table-head { padding: 0 16px; }
  .track-row { margin: 0 4px; padding: 0 12px; }
  .track-album, .track-date, .track-plays { display: none; }
  .lyrics-stage { padding: 24px 18px 90px; }
  .imm-topbar { flex-wrap: wrap; padding: 10px 12px; gap: 8px; }
  .imm-source-tag, .imm-viz-label { display: none; }
  .imm-viz-range { width: 54px; }
  .imm-body { padding: 0 12px 16px; overflow-y: auto; }
  .imm-split { grid-template-columns: 1fr; gap: 18px; align-items: start; }
  .imm-player-card { max-width: none; }
  .imm-lyrics-col { padding: 16px 6px 48px; }
  .imm-lyric-line { font-size: 22px; }
  .lyric-line { font-size: 22px; }
}
"#;
