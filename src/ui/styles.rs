pub const STYLE: &str = r#"
:root {
  --bg-backdrop: #000000;
  --background-base: #121212;
  --background-card: #181818;
  --background-card-hover: #282828;
  --background-highlight: #1f1f1f;
  --background-press: #000000;
  --background-elevated-base: #1f1f1f;
  --background-elevated-highlight: #2a2a2a;
  --background-elevated-press: #191919;
  --surface-rgb: 18, 18, 18;
  --backdrop-rgb: 0, 0, 0;
  --card-rgb: 24, 24, 24;
  --elevated-rgb: 31, 31, 31;
  --ui-surface-alpha: 1;
  --ui-backdrop-blur: 0px;
  --background-tinted-base: rgba(255, 255, 255, 0.07);
  --background-tinted-highlight: rgba(255, 255, 255, 0.14);
  --background-tinted-press: rgba(255, 255, 255, 0.21);
  --text-base: #ffffff;
  --text-subdued: #b3b3b3;
  --text-muted: #a7a7a7;
  --text-bright-accent: #1ed760;
  --text-negative: #f3727f;
  --text-warning: #ffa42b;
  --text-positive: #1ed760;
  --text-announcement: #539df5;
  --essential-base: #ffffff;
  --essential-subdued: #7c7c7c;
  --essential-bright-accent: #1ed760;
  --essential-negative: #ed2c3f;
  --accent: #1db954;
  --accent-hover: #1ed760;
  --bright-accent: #1ed760;
  --bright-accent-hover: #3be477;
  --bright-accent-press: #1abc54;
  --progress-active: #1db954;
  --decorative-subdued: #292929;
  --dynamic-accent: #1db954;
  --dynamic-accent-hover: #1ed760;
  --dynamic-hero-tint: rgba(29, 185, 84, 0.22);
  --theme-hero-tint: rgba(29, 185, 84, 0.22);
  --panel-border: transparent;
  --panel-gap: 8px;
  --now-playing-bar-height: 80px;
  --encore-productive: cubic-bezier(0.3, 0, 0, 1);
  --encore-overlay-box-shadow: 0 4px 12px 0 rgba(0, 0, 0, 0.3);
  --encore-body-font-stack: -apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display", 'SpotifyMixUI', 'CircularSp', 'Inter', 'Segoe UI', Roboto, sans-serif;
  --encore-title-font-stack: -apple-system, BlinkMacSystemFont, "SF Pro Display", "SF Pro Text", 'SpotifyMixUITitle', 'CircularSpTitle', 'Inter', 'Segoe UI', Roboto, sans-serif;
}

/* === 6 ТЕМ ОФОРМЛЕНИЯ (data-theme НА КОРНЕВОМ КОНТЕЙНЕРЕ) === */
[data-theme="amoled"] {
  --bg-backdrop: #000000;
  --background-base: #000000;
  --background-card: #0a0a0a;
  --background-card-hover: #171717;
  --background-highlight: #121212;
  --background-elevated-base: #101010;
  --background-elevated-highlight: #1b1b1b;
  --background-elevated-press: #090909;
  --surface-rgb: 0, 0, 0;
  --backdrop-rgb: 0, 0, 0;
  --card-rgb: 10, 10, 10;
  --elevated-rgb: 16, 16, 16;
  --decorative-subdued: #1d1d1d;
  --panel-border: rgba(255, 255, 255, 0.08);
  --theme-hero-tint: rgba(29, 185, 84, 0.14);
}

[data-theme="ocean"] {
  --bg-backdrop: #060b14;
  --background-base: #0b1220;
  --background-card: #111c30;
  --background-card-hover: #192945;
  --background-highlight: #16243d;
  --background-elevated-base: #142238;
  --background-elevated-highlight: #1d3150;
  --background-elevated-press: #0e1829;
  --surface-rgb: 11, 18, 32;
  --backdrop-rgb: 6, 11, 20;
  --card-rgb: 17, 28, 48;
  --elevated-rgb: 20, 34, 56;
  --decorative-subdued: #1f3352;
  --panel-border: rgba(56, 189, 248, 0.10);
  --accent: #38bdf8;
  --accent-hover: #7dd3fc;
  --bright-accent: #38bdf8;
  --bright-accent-hover: #7dd3fc;
  --bright-accent-press: #0ea5e9;
  --essential-bright-accent: #38bdf8;
  --text-bright-accent: #7dd3fc;
  --progress-active: #38bdf8;
  --theme-hero-tint: rgba(56, 189, 248, 0.22);
}

[data-theme="crimson"] {
  --bg-backdrop: #090607;
  --background-base: #120d0f;
  --background-card: #1b1216;
  --background-card-hover: #291a20;
  --background-highlight: #22161b;
  --background-elevated-base: #21151a;
  --background-elevated-highlight: #301e26;
  --background-elevated-press: #180f13;
  --surface-rgb: 18, 13, 15;
  --backdrop-rgb: 9, 6, 7;
  --card-rgb: 27, 18, 22;
  --elevated-rgb: 33, 21, 26;
  --decorative-subdued: #332028;
  --panel-border: rgba(244, 63, 94, 0.11);
  --accent: #f43f5e;
  --accent-hover: #fb7185;
  --bright-accent: #f43f5e;
  --bright-accent-hover: #fb7185;
  --bright-accent-press: #e11d48;
  --essential-bright-accent: #f43f5e;
  --text-bright-accent: #fb7185;
  --progress-active: #f43f5e;
  --theme-hero-tint: rgba(244, 63, 94, 0.22);
}

[data-theme="amethyst"] {
  --bg-backdrop: #0a0710;
  --background-base: #130f1d;
  --background-card: #1c162b;
  --background-card-hover: #281f3d;
  --background-highlight: #231b36;
  --background-elevated-base: #221a35;
  --background-elevated-highlight: #30254a;
  --background-elevated-press: #181226;
  --surface-rgb: 19, 15, 29;
  --backdrop-rgb: 10, 7, 16;
  --card-rgb: 28, 22, 43;
  --elevated-rgb: 34, 26, 53;
  --decorative-subdued: #31254a;
  --panel-border: rgba(168, 85, 247, 0.12);
  --accent: #a855f7;
  --accent-hover: #c084fc;
  --bright-accent: #a855f7;
  --bright-accent-hover: #c084fc;
  --bright-accent-press: #9333ea;
  --essential-bright-accent: #a855f7;
  --text-bright-accent: #c084fc;
  --progress-active: #a855f7;
  --theme-hero-tint: rgba(168, 85, 247, 0.24);
}

body.dynamic-theme,
[data-theme="dynamic"] {
  --accent: var(--dynamic-accent);
  --accent-hover: var(--dynamic-accent-hover);
  --bright-accent: var(--dynamic-accent);
  --bright-accent-hover: var(--dynamic-accent-hover);
  --essential-bright-accent: var(--dynamic-accent);
  --text-bright-accent: var(--dynamic-accent);
  --progress-active: var(--dynamic-accent);
  --theme-hero-tint: var(--dynamic-hero-tint);
}

* { box-sizing: border-box; margin: 0; padding: 0; font-family: var(--encore-body-font-stack); }
html, body { background: var(--bg-backdrop); color: var(--text-base); -webkit-user-select: none; user-select: none; -webkit-tap-highlight-color: transparent; -webkit-touch-callout: none; overscroll-behavior: none; overflow: hidden; overflow-x: hidden; height: 100%; width: 100%; max-width: 100vw; touch-action: pan-y; -webkit-font-smoothing: antialiased; text-rendering: optimizeLegibility; }
input, textarea { -webkit-user-select: text; user-select: text; -webkit-touch-callout: default; }
.shell { display: flex; flex-direction: column; height: 100vh; height: 100dvh; width: 100%; max-width: 100vw; overflow: hidden; overflow-x: hidden; overscroll-behavior: none; background: var(--bg-backdrop); position: relative; transition: background-color 0.25s ease; }

/* === ГЛОБАЛЬНЫЙ ФОНОВЫЙ КЛИП + СТЕКЛЯННАЯ ПРОЗРАЧНОСТЬ ИНТЕРФЕЙСА === */
.global-bg-stage { position: fixed; inset: 0; z-index: 0; pointer-events: none; overflow: hidden; background: #000000; }
.global-bg-video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0.92; transform: scale(1.03); }
.global-bg-cover-fallback { position: absolute; inset: -48px; background-size: cover; background-position: center; filter: blur(48px) saturate(1.4) brightness(0.62); transform: scale(1.12); animation: spBgFloat 22s ease-in-out infinite alternate; }
.global-bg-scrim { position: absolute; inset: 0; background: radial-gradient(circle at 50% 35%, rgba(0, 0, 0, 0.26) 0%, rgba(0, 0, 0, 0.56) 100%); }
@keyframes spBgFloat {
  0% { transform: scale(1.12) translate3d(-1.5%, -1%, 0); }
  50% { transform: scale(1.18) translate3d(1.5%, 1%, 0); }
  100% { transform: scale(1.13) translate3d(-1%, 1.5%, 0); }
}

.shell.glass-ui { background: transparent; }
.shell.glass-ui .topbar { background: rgba(var(--backdrop-rgb), calc(var(--ui-surface-alpha) * 0.72)); backdrop-filter: blur(var(--ui-backdrop-blur)); -webkit-backdrop-filter: blur(var(--ui-backdrop-blur)); }
.shell.glass-ui .left-col,
.shell.glass-ui .center-col,
.shell.glass-ui .right-col { background: rgba(var(--surface-rgb), var(--ui-surface-alpha)); backdrop-filter: blur(var(--ui-backdrop-blur)); -webkit-backdrop-filter: blur(var(--ui-backdrop-blur)); border: 1px solid rgba(255, 255, 255, 0.08); }
.shell.glass-ui .player-bar { background: rgba(var(--backdrop-rgb), calc(var(--ui-surface-alpha) * 0.84)); backdrop-filter: blur(var(--ui-backdrop-blur)); -webkit-backdrop-filter: blur(var(--ui-backdrop-blur)); border-top: 1px solid rgba(255, 255, 255, 0.07); }
.shell.glass-ui .card,
.shell.glass-ui .settings-card,
.shell.glass-ui .top-result-card,
.shell.glass-ui .stats-kpi-card,
.shell.glass-ui .stats-section,
.shell.glass-ui .upnext-card,
.shell.glass-ui .about-artist-card { background: rgba(var(--card-rgb), calc(var(--ui-surface-alpha) * 0.88)); }
.shell.glass-ui .track-table-head { background: rgba(var(--surface-rgb), calc(var(--ui-surface-alpha) * 0.92)); backdrop-filter: blur(12px); }
.shell.glass-ui .home-grad { background-image: linear-gradient(var(--theme-hero-tint) 0%, transparent 256px); }

/* === ПОЛНОЭКРАННЫЙ РЕЖИМ ЭКРАНА «ПЛЕЕР И ТЕКСТ» === */
.shell.lyrics-fs .topbar,
.shell.lyrics-fs .left-col,
.shell.lyrics-fs .right-col,
.shell.lyrics-fs .player-bar,
.shell.lyrics-fs .mobile-nav,
.shell.lyrics-fs .mob-mini-shell,
.shell.lyrics-fs .mobile-mini-player,
.shell.lyrics-fs .mob-back-fab { display: none !important; }
.shell.lyrics-fs .workspace { padding: 0; gap: 0; }
.shell.lyrics-fs .center-col { border-radius: 0; border: none; }

/* === РЕЖИМ ВКЛАДКИ «КИНО»: ПОЛНОЕ СКРЫТИЕ НИЖНЕГО МУЗЫКАЛЬНОГО ПЛЕЕРА (100% ВЫСОТЫ КОНТЕНТУ) === */
.shell.cinema-mode .player-bar,
.shell.cinema-mode .dsp-popover,
.shell.cinema-mode .right-col,
.shell.cinema-mode .mob-mini-shell,
.shell.cinema-mode .mobile-mini-player { display: none !important; }
.shell.cinema-mode .workspace { flex: 1; min-height: 0; height: calc(100vh - 64px); height: calc(100dvh - 64px); padding-bottom: 8px; }
.shell.cinema-mode .sp-toast { bottom: 24px; }
.shell.cinema-player-open .topbar,
.shell.cinema-player-open .left-col,
.shell.cinema-player-open .right-col,
.shell.cinema-player-open .player-bar,
.shell.cinema-player-open .mobile-nav,
.shell.cinema-player-open .mob-mini-shell,
.shell.cinema-player-open .mob-back-fab,
.shell.cinema-player-open .mob-status-shield { display: none !important; }
.shell.cinema-player-open .workspace { position: static !important; z-index: auto !important; padding: 0 !important; gap: 0 !important; height: 100vh; height: 100dvh; }
.shell.cinema-player-open .center-col { position: static !important; border: none !important; border-radius: 0 !important; overflow: visible !important; }
.shell.cinema-player-open .center-scroll { animation: none !important; transform: none !important; overflow: visible !important; }

/* === OVERLAY SCROLLBARS (ENCORE SPOTIFY DESKTOP) === */
::-webkit-scrollbar { width: 8px; height: 8px; }
::-webkit-scrollbar-track { background: transparent; }
::-webkit-scrollbar-thumb { background: rgba(255, 255, 255, 0.3); border-radius: 10px; }
::-webkit-scrollbar-thumb:hover { background: rgba(255, 255, 255, 0.5); }
::-webkit-scrollbar-thumb:active { background: rgba(255, 255, 255, 0.7); }

/* === 3-BAR ANIMATED GREEN EQUALIZER (PAUSES CLEANLY WHEN PAUSED) === */
.eq-bars { display: inline-flex; align-items: flex-end; justify-content: center; gap: 2px; width: 13px; height: 13px; flex-shrink: 0; }
.eq-bars span { display: block; width: 2.5px; height: 5px; background: var(--accent); border-radius: 1.5px; transition: background-color 0.35s ease; }
.eq-bars span:nth-child(2) { height: 10px; }
.eq-bars span:nth-child(3) { height: 7px; }
.eq-bars.playing span:nth-child(1) { animation: spEq1 0.78s ease-in-out infinite; }
.eq-bars.playing span:nth-child(2) { animation: spEq2 0.62s ease-in-out infinite; }
.eq-bars.playing span:nth-child(3) { animation: spEq3 0.90s ease-in-out infinite; }
@keyframes spEq1 { 0%, 100% { height: 3px; } 45% { height: 13px; } 75% { height: 6px; } }
@keyframes spEq2 { 0%, 100% { height: 12px; } 40% { height: 4px; } 80% { height: 13px; } }
@keyframes spEq3 { 0%, 100% { height: 5px; } 35% { height: 13px; } 70% { height: 4px; } }
.title-row { display: flex; align-items: center; gap: 7px; min-width: 0; }
.mob-inline-eq { display: none; align-items: center; flex-shrink: 0; }

/* === SMOOTH COVERS, SHIMMER SKELETONS, HEART BOUNCE & SHEET GRABBER === */
.sp-img-fade { opacity: 0; transition: opacity 0.2s ease-out; }
.sp-img-fade.sp-img-ready, .sp-img-ready { opacity: 1; }
.cover-fallback { background: #282828; color: rgba(255, 255, 255, 0.34); display: flex; align-items: center; justify-content: center; }

@keyframes spHeartBounce {
  0% { transform: scale(1); }
  40% { transform: scale(1.25); }
  72% { transform: scale(0.94); }
  100% { transform: scale(1); }
}
.icon-btn.on svg, .row-action-btn.liked svg { animation: spHeartBounce 0.34s cubic-bezier(0.32, 0.72, 0, 1); }

@keyframes spPageIn {
  from { opacity: 0; transform: translateY(8px); }
  to { opacity: 1; transform: translateY(0); }
}
.center-scroll { animation: spPageIn 0.15s cubic-bezier(0.32, 0.72, 0, 1); }

@keyframes spShimmer {
  0% { background-position: -220% 0; }
  100% { background-position: 220% 0; }
}
.skel { background: linear-gradient(90deg, #1a1a1a 25%, #2a2a2a 50%, #1a1a1a 75%); background-size: 220% 100%; animation: spShimmer 1.35s ease-in-out infinite; border-radius: 6px; }
.skel-page { padding: 28px 24px 48px; display: flex; flex-direction: column; gap: 22px; }
.skel-hero { display: flex; align-items: flex-end; gap: 20px; }
.skel-hero-art { width: 176px; height: 176px; border-radius: 8px; flex-shrink: 0; }
.skel-hero-art.round { border-radius: 9999px; }
.skel-hero-lines { flex: 1; display: flex; flex-direction: column; gap: 10px; min-width: 0; }
.skel-rows { display: flex; flex-direction: column; gap: 12px; }
.skel-row { display: flex; align-items: center; gap: 12px; padding: 6px 4px; }
.skel-thumb { width: 46px; height: 46px; border-radius: 6px; flex-shrink: 0; }
.skel-row-lines { flex: 1; display: flex; flex-direction: column; gap: 7px; min-width: 0; }
.skel-line { height: 13px; border-radius: 9999px; }
.skel-line.title { height: 28px; width: 65%; }
.skel-line.med { width: 58%; }
.skel-line.short { width: 34%; height: 11px; }

.sheet-grabber { display: none; width: 38px; height: 4px; border-radius: 9999px; background: rgba(255, 255, 255, 0.3); margin: 0 auto 10px; flex-shrink: 0; }
@keyframes spSpin { to { transform: rotate(360deg); } }
.sp-btn-spinner { display: inline-block; width: 16px; height: 16px; border-radius: 9999px; border: 2px solid transparent; animation: spSpin 0.72s linear infinite; }
.sp-btn-spinner.light { border-color: rgba(255, 255, 255, 0.25); border-top-color: #ffffff; width: 18px; height: 18px; }
.sp-btn-spinner.dark { border-color: rgba(0, 0, 0, 0.22); border-top-color: #000000; width: 16px; height: 16px; }
.sp-btn-spinner.dark.lg { width: 24px; height: 24px; border-width: 2.5px; }

/* === CLICK-OUTSIDE BACKDROP FOR POPOVERS & MENUS === */
.menu-backdrop { position: fixed; inset: 0; z-index: 190; background: transparent; }

/* === 1. ВЕРХНЯЯ ПАНЕЛЬ (TOPBAR 64px — адаптивная) === */
.topbar { height: 64px; padding: 8px 16px; display: flex; align-items: center; justify-content: space-between; gap: 12px; background: var(--bg-backdrop); flex-shrink: 0; position: relative; z-index: 30; min-width: 0; }
.topbar-left { display: flex; align-items: center; gap: 8px; min-width: 0; flex-shrink: 0; }
.nav-arrow { width: 32px; height: 32px; border-radius: 9999px; background: var(--background-base); border: none; color: var(--essential-base); display: flex; align-items: center; justify-content: center; cursor: pointer; transition: background-color 0.15s var(--encore-productive), opacity 0.15s var(--encore-productive); }
.nav-arrow:hover:not(:disabled) { background: var(--background-highlight); }
.nav-arrow:active:not(:disabled) { background: var(--background-press); }
.nav-arrow:disabled { opacity: 0.35; cursor: default; }

.topbar-center { flex: 1 1 auto; min-width: 0; max-width: 560px; display: flex; align-items: center; justify-content: center; gap: 8px; }
.home-circle { width: 48px; height: 48px; border-radius: 9999px; background: var(--background-elevated-base); border: none; color: var(--text-subdued); display: flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0; transition: transform 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.home-circle:hover { background: var(--background-elevated-highlight); color: var(--text-base); transform: scale(1.04); }
.home-circle:active { background: var(--background-elevated-press); transform: scale(1); }
.home-circle.active { color: var(--text-base); background: var(--background-elevated-base); }
.home-circle.active:hover { background: var(--background-elevated-highlight); }

.top-search-box { position: relative; flex: 1 1 auto; min-width: 0; max-width: 474px; display: flex; }
.top-search-wrap { flex: 1 1 auto; display: flex; align-items: center; height: 48px; min-width: 0; width: 100%; max-width: 474px; background: var(--background-elevated-base); border-radius: 9999px; padding: 0 14px; gap: 10px; border: none; box-shadow: inset 0 0 0 1px transparent; transition: background-color 0.22s var(--encore-productive), box-shadow 0.22s var(--encore-productive), color 0.22s var(--encore-productive); color: var(--text-subdued); }
.top-search-box .top-search-wrap { max-width: none; }
.top-search-wrap:hover { background: var(--background-elevated-highlight); box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.12); color: var(--text-base); }
.top-search-wrap:focus-within { background: var(--background-elevated-highlight); box-shadow: inset 0 0 0 2px #ffffff; color: var(--text-base); }
.top-search-input { flex: 1; min-width: 0; background: transparent; border: none; color: var(--text-base); font-size: 14px; font-weight: 400; outline: none; }
.top-search-input::placeholder { color: var(--text-subdued); }
.search-divider { width: 1px; height: 24px; background: var(--essential-subdued); opacity: 0.4; flex-shrink: 0; }

.search-dropdown { position: absolute; top: 54px; left: 0; right: 0; background: #242424; border-radius: 8px; padding: 8px; box-shadow: 0 16px 32px rgba(0, 0, 0, 0.58); z-index: 250; display: flex; flex-direction: column; gap: 2px; max-height: 440px; overflow-y: auto; border: 1px solid rgba(255, 255, 255, 0.08); }
.search-dd-head { font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.06em; color: var(--text-subdued); padding: 6px 10px 4px; }
.search-dd-row { display: flex; align-items: center; gap: 10px; padding: 7px 10px; border-radius: 6px; cursor: pointer; background: transparent; border: none; color: var(--text-base); text-align: left; width: 100%; transition: background-color 0.12s var(--encore-productive); }
.search-dd-row:hover { background: rgba(255, 255, 255, 0.1); }
.search-dd-img { width: 40px; height: 40px; border-radius: 4px; object-fit: cover; background: #333333; flex-shrink: 0; }
.search-dd-img.round { border-radius: 9999px; }
.search-dd-meta { min-width: 0; flex: 1; }
.search-dd-title { font-size: 14px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.search-dd-sub { font-size: 12px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

.icon-btn { background: none; border: none; color: var(--text-subdued); cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 6px; border-radius: 9999px; transition: color 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); }
.icon-btn:hover { color: var(--text-base); background: var(--background-tinted-base); }
.icon-btn:active { background: var(--background-tinted-press); transform: scale(0.96); }
.icon-btn.on { color: var(--accent); }

.topbar-right { display: flex; align-items: center; gap: 8px; justify-content: flex-end; min-width: 0; flex-shrink: 0; position: relative; }
.topbar-right .icon-btn { width: 32px; height: 32px; padding: 0; }
.green-pill-btn { background: var(--bright-accent); color: #000000; border: none; border-radius: 9999px; padding: 8px 18px; font-weight: 700; font-size: 13px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: transform 0.15s var(--encore-productive), background-color 0.25s var(--encore-productive); white-space: nowrap; }
.green-pill-btn:hover { background: var(--bright-accent-hover); transform: scale(1.04); }
.green-pill-btn:active { background: var(--bright-accent-press); transform: scale(1); }
.white-pill-btn { background: var(--essential-base); color: #000000; border: none; border-radius: 9999px; padding: 8px 20px; font-weight: 700; font-size: 13px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: transform 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive); white-space: nowrap; }
.white-pill-btn:hover { background: #f0f0f0; transform: scale(1.04); }
.white-pill-btn:active { background: #c7c7c7; transform: scale(1); }
.update-pill { background: #2e77d0; color: #ffffff; border: none; border-radius: 9999px; padding: 7px 14px; font-weight: 700; font-size: 12px; cursor: pointer; display: inline-flex; align-items: center; gap: 5px; transition: filter 0.15s var(--encore-productive), transform 0.15s var(--encore-productive); }
.update-pill:hover { filter: brightness(1.12); transform: scale(1.03); }

/* 32px avatar inside 48px #1f1f1f halo (1-to-1 desktop Spotify topbar) */
.avatar-circle { width: 48px; height: 48px; border-radius: 9999px; background: var(--bright-accent); color: #000000; border: 8px solid var(--background-elevated-base); font-weight: 800; font-size: 13px; cursor: pointer; display: flex; align-items: center; justify-content: center; flex-shrink: 0; transition: transform 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive), background-color 0.35s ease; }
.avatar-circle:hover { transform: scale(1.04); border-color: var(--background-elevated-highlight); }

.profile-menu { position: absolute; top: 54px; right: 0; width: 224px; background: #282828; border-radius: 4px; padding: 4px; box-shadow: 0 16px 24px rgba(0, 0, 0, 0.35), 0 6px 8px rgba(0, 0, 0, 0.25); z-index: 210; }
.menu-item { width: 100%; min-height: 40px; text-align: left; background: none; border: none; color: rgba(255, 255, 255, 0.9); font-size: 14px; font-weight: 400; padding: 8px 12px; border-radius: 2px; cursor: pointer; display: flex; align-items: center; justify-content: space-between; gap: 8px; transition: background-color 0.1s var(--encore-productive), color 0.1s var(--encore-productive); }
.menu-item:hover { background: rgba(255, 255, 255, 0.1); color: var(--text-base); }
.menu-sep { height: 1px; background: rgba(255, 255, 255, 0.1); margin: 2px 0; }

/* === 2. 3-КОЛОНОЧНЫЙ КАРКАС (GAP 8px НА #000000) === */
.workspace { display: flex; flex: 1; min-height: 0; gap: var(--panel-gap); padding: 0 var(--panel-gap); position: relative; z-index: 2; }

/* === ЛЕВАЯ КОЛОНКА (МОЯ МЕДИАТЕКА, 280-320px / СВОРАЧИВАЕМАЯ 72px) === */
.left-col { display: none; width: clamp(280px, 22vw, 320px); flex-shrink: 0; background: var(--background-base); border: 1px solid var(--panel-border); border-radius: 8px; flex-direction: column; overflow: hidden; transition: width 0.2s var(--encore-productive), background-color 0.22s ease; }
.left-col.collapsed { width: 72px; align-items: center; }
.left-header { padding: 14px 16px 10px; display: flex; align-items: center; justify-content: space-between; gap: 8px; color: var(--text-subdued); width: 100%; }
.left-title-btn { background: none; border: none; color: var(--text-subdued); display: inline-flex; align-items: center; gap: 10px; font-size: 15px; font-weight: 700; cursor: pointer; transition: color 0.15s var(--encore-productive); }
.left-title-btn:hover { color: var(--text-base); }
.left-pills { display: flex; gap: 6px; padding: 2px 12px 10px; overflow-x: auto; flex-shrink: 0; width: 100%; scrollbar-width: none; }
.left-pills .pill { padding: 6px 10px; font-size: 12px; flex-shrink: 0; }
.left-pills::-webkit-scrollbar { display: none; }
.left-tools { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding: 0 12px 8px; flex-shrink: 0; width: 100%; position: relative; }
.left-search-wrap { display: flex; align-items: center; gap: 4px; flex: 1; min-width: 0; }
.left-search-toggle { width: 32px; height: 32px; border-radius: 9999px; background: transparent; border: none; color: var(--text-subdued); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.left-search-toggle:hover { background: var(--background-tinted-base); color: var(--text-base); }
.left-filter-input { flex: 1; min-width: 0; background: var(--background-tinted-base); border: none; border-radius: 4px; padding: 6px 10px; color: var(--text-base); font-size: 12px; outline: none; transition: background-color 0.15s var(--encore-productive), width 0.2s var(--encore-productive); }
.left-filter-input:focus { background: var(--background-tinted-highlight); }
.left-filter-input::placeholder { color: var(--text-subdued); }
.left-sort-wrap { position: relative; flex-shrink: 0; }
.left-sort-menu { position: absolute; top: 32px; right: 0; min-width: 170px; background: #282828; border-radius: 4px; padding: 4px; box-shadow: 0 12px 24px rgba(0, 0, 0, 0.48); z-index: 210; }
.sort-select { background: transparent; color: var(--text-subdued); border: none; font-size: 12px; font-weight: 500; outline: none; cursor: pointer; padding: 4px 2px; transition: color 0.15s var(--encore-productive); }
.sort-select:hover { color: var(--text-base); }
.sort-select option { background: #282828; color: var(--text-base); }
.left-list { flex: 1; overflow-y: auto; padding: 0 8px 12px; width: 100%; }
.left-col.collapsed .left-list { padding: 0 6px 12px; }
.left-col.collapsed .row { justify-content: center; padding: 6px; }

/* === ЦЕНТРАЛЬНАЯ КОЛОНКА === */
.center-col { flex: 1; min-width: 0; background: var(--background-base); border: 1px solid var(--panel-border); border-radius: 8px; display: flex; flex-direction: column; overflow: hidden; position: relative; transition: background-color 0.22s ease; }
.center-scroll { flex: 1; overflow-y: auto; padding: 0 0 36px; }
.center-pad { padding: 8px 24px 0; }
.pill { background: var(--background-tinted-base); color: var(--text-base); border: none; border-radius: 9999px; padding: 7px 14px; font-size: 13px; font-weight: 500; cursor: pointer; white-space: nowrap; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.pill:hover { background: var(--background-tinted-highlight); }
.pill:active { background: var(--background-tinted-press); }
.pill.active { background: var(--essential-base); color: #000000; font-weight: 700; }

/* === ПРАВАЯ КОЛОНКА (СЕЙЧАС ИГРАЕТ / ОЧЕРЕДЬ, 300-320px) === */
.right-col { display: none; width: clamp(300px, 23vw, 320px); flex-shrink: 0; background: var(--background-base); border: 1px solid var(--panel-border); border-radius: 8px; flex-direction: column; padding: 16px; overflow-y: auto; gap: 16px; transition: background-color 0.22s ease; }
.right-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.right-heading { font-size: 14px; font-weight: 700; color: var(--text-base); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.rp-tabs { display: flex; align-items: center; gap: 4px; border-bottom: 1px solid rgba(255, 255, 255, 0.08); padding-bottom: 8px; margin-top: -4px; }
.rp-tab { position: relative; background: none; border: none; color: var(--text-subdued); font-size: 13px; font-weight: 700; padding: 6px 10px; border-radius: 6px; cursor: pointer; white-space: nowrap; transition: color 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive); }
.rp-tab:hover { color: var(--text-base); background: rgba(255, 255, 255, 0.06); }
.rp-tab.active { color: var(--text-base); }
.rp-tab.active::after { content: ''; position: absolute; left: 10px; right: 10px; bottom: -9px; height: 2px; border-radius: 9999px; background: var(--accent); transition: background-color 0.35s ease; }
.rp-queue-actions { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.rp-shuffle-btn { display: inline-flex; align-items: center; gap: 5px; background: var(--background-tinted-base); color: var(--text-subdued); border: none; border-radius: 9999px; padding: 4px 10px; font-size: 11px; font-weight: 700; cursor: pointer; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.rp-shuffle-btn:hover { background: var(--background-tinted-highlight); color: var(--text-base); }
.right-cover { width: 100%; aspect-ratio: 1 / 1; border-radius: 8px; object-fit: cover; background: #282828; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
.right-track-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 10px; }
.right-track-actions { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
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
.home-grad { padding: 16px 24px 8px; background-image: linear-gradient(var(--theme-hero-tint) 0%, var(--background-base) 256px); transition: background-image 0.5s ease; }
body.dynamic-theme .home-grad,
[data-theme="dynamic"] .home-grad { background-image: linear-gradient(var(--dynamic-hero-tint) 0%, var(--background-base) 280px); }
.home-pills { display: flex; gap: 8px; margin-bottom: 16px; flex-wrap: wrap; }
.home-pills .pill { background: #232323; }
.home-pills .pill:hover { background: #2a2a2a; }
.home-pills .pill.active { background: #ffffff; color: #000000; }
.home-eyebrow { font-size: 12px; font-weight: 500; color: var(--text-subdued); margin-bottom: 2px; }
.quick-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin-bottom: 18px; }
.quick-tile { display: flex; align-items: center; gap: 12px; height: 56px; border-radius: 4px; background: rgba(255, 255, 255, 0.07); overflow: hidden; cursor: pointer; position: relative; padding-right: 48px; transition: background-color 0.25s var(--encore-productive), transform 0.1s ease-out, opacity 0.1s ease-out; }
.quick-tile img, .quick-tile-box { width: 56px; height: 56px; object-fit: cover; flex-shrink: 0; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
.quick-tile-liked { background: linear-gradient(135deg, #450af5, #8e8ee5 60%, #c4efd9); display: flex; align-items: center; justify-content: center; }
.quick-tile-wave { background: linear-gradient(135deg, var(--accent), #0d4b2d 70%, #121212); display: flex; align-items: center; justify-content: center; color: #ffffff; }
.quick-tile-name { font-size: 14px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.quick-play { position: absolute; right: 8px; width: 40px; height: 40px; border-radius: 9999px; background: var(--bright-accent); color: #000000; display: flex; align-items: center; justify-content: center; opacity: 0; transform: scale(0.92); box-shadow: 0 8px 16px rgba(0, 0, 0, 0.4); transition: opacity 0.2s ease-out, transform 0.2s ease-out, background-color 0.25s var(--encore-productive); }

/* === КАРТОЧКИ И КАРУСЕЛИ === */
.section-head { display: flex; align-items: center; justify-content: space-between; margin: 24px 0 12px; }
.section-title { font-family: var(--encore-title-font-stack); font-size: 22px; font-weight: 700; letter-spacing: -0.04em; }
.show-all { font-size: 13px; font-weight: 700; color: var(--text-subdued); cursor: pointer; background: none; border: none; transition: color 0.15s var(--encore-productive); }
.h-scroll { display: flex; gap: 14px; overflow-x: auto; padding-bottom: 10px; }
.card { width: 176px; flex-shrink: 0; cursor: pointer; background: var(--background-card); padding: 14px; border-radius: 8px; transition: background-color 0.2s var(--encore-productive), transform 0.1s ease-out, opacity 0.1s ease-out; position: relative; }
.card-img-wrap { position: relative; width: 148px; height: 148px; }
.card img { width: 148px; height: 148px; border-radius: 6px; object-fit: cover; background: #282828; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
.card.artist-card img { border-radius: 9999px; }
.card-play { position: absolute; right: 8px; bottom: 8px; width: 48px; height: 48px; border-radius: 9999px; background: var(--bright-accent); color: #000000; display: flex; align-items: center; justify-content: center; box-shadow: 0 8px 16px rgba(0, 0, 0, 0.4); opacity: 0; transform: translateY(8px); transition: transform 0.2s ease-out, opacity 0.2s ease-out, background-color 0.25s var(--encore-productive); }
.card-name { font-size: 14px; font-weight: 700; margin-top: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.card-sub { font-size: 13px; color: var(--text-subdued); margin-top: 4px; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; line-height: 1.38; }

/* === ПОИСК: ПЛИТКИ ЖАНРОВ (16:9) + ЛУЧШИЙ РЕЗУЛЬТАТ === */
.genre-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(192px, 1fr)); gap: 20px; margin-top: 16px; }
.genre-tile { position: relative; aspect-ratio: 16 / 9; border-radius: 8px; padding: 16px; overflow: hidden; cursor: pointer; transition: transform 0.12s ease-out, opacity 0.12s ease-out, filter 0.15s var(--encore-productive); }
.genre-title { font-family: var(--encore-title-font-stack); font-size: 20px; font-weight: 700; letter-spacing: -0.04em; color: #ffffff; position: relative; z-index: 2; max-width: 72%; line-height: 1.2; }
.genre-art { position: absolute; right: 0; bottom: 0; width: 92px; height: 92px; border-radius: 4px; transform: rotate(25deg) translate(18%, -2%); box-shadow: 0 2px 4px rgba(0, 0, 0, 0.2); background: rgba(0, 0, 0, 0.22); display: flex; align-items: center; justify-content: center; color: rgba(255, 255, 255, 0.88); }

.search-top-grid { display: grid; grid-template-columns: minmax(260px, 390px) 1fr; gap: 20px; margin-top: 16px; }
.top-result-card { background: var(--background-card); border-radius: 8px; padding: 20px; position: relative; cursor: pointer; transition: background-color 0.2s var(--encore-productive), transform 0.1s ease-out; display: flex; flex-direction: column; gap: 14px; }
.top-result-img { width: 92px; height: 92px; object-fit: cover; border-radius: 6px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); background: #282828; }
.top-result-img.round { border-radius: 9999px; }
.top-result-title { font-family: var(--encore-title-font-stack); font-size: 32px; font-weight: 700; letter-spacing: -0.04em; line-height: 1.1; }
.top-result-card .card-play { right: 20px; bottom: 20px; width: 48px; height: 48px; }

/* === ШАПКИ ПЛЕЙЛИСТА / АЛЬБОМА / ИСПОЛНИТЕЛЯ === */
.pl-hero { display: flex; align-items: flex-end; gap: 24px; padding: 30px 24px 24px; transition: background 0.5s ease; }
.pl-hero-cover, .pl-hero-liked { width: 192px; height: 192px; border-radius: 4px; box-shadow: 0 4px 60px rgba(0, 0, 0, 0.5); flex-shrink: 0; }
.pl-hero-cover { object-fit: cover; background: #282828; }
.pl-hero-liked { background: linear-gradient(135deg, #450af5, #c4efd9); display: flex; align-items: center; justify-content: center; }
.pl-hero-meta { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.pl-hero-type { font-size: 12px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.7px; color: var(--text-base); }
.pl-hero-title { font-family: var(--encore-title-font-stack); font-size: clamp(32px, 4.2vw, 56px); font-weight: 900; letter-spacing: -0.04em; line-height: 1.05; overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.pl-hero-desc { font-size: 13px; color: rgba(255, 255, 255, 0.75); }
.pl-hero-sub { font-size: 13px; color: #e2e2e2; font-weight: 500; display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }

.action-bar { display: flex; align-items: center; gap: 14px; padding: 20px 24px 16px; flex-wrap: wrap; }
.big-play-btn { width: 56px; height: 56px; border-radius: 9999px; background: var(--bright-accent); color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; box-shadow: 0 8px 16px rgba(0, 0, 0, 0.36); transition: transform 0.15s var(--encore-productive), background-color 0.25s var(--encore-productive); flex-shrink: 0; }
.big-play-btn:hover { background: var(--bright-accent-hover); transform: scale(1.04); }
.big-play-btn:active { background: var(--bright-accent-press); transform: scale(1); }
.follow-btn { background: transparent; color: var(--text-base); border: 1px solid rgba(255, 255, 255, 0.35); border-radius: 9999px; padding: 7px 16px; font-size: 13px; font-weight: 700; cursor: pointer; display: inline-flex; align-items: center; gap: 6px; transition: border-color 0.15s var(--encore-productive), transform 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.follow-btn:hover { border-color: var(--essential-base); transform: scale(1.04); }
.follow-btn:active { transform: scale(1); }
.follow-btn.on { border-color: var(--accent); color: var(--text-bright-accent); }
.pl-filter-input { margin-left: auto; background: var(--background-tinted-base); border: none; border-radius: 4px; padding: 7px 12px; color: var(--text-base); font-size: 13px; outline: none; width: 210px; box-shadow: inset 0 0 0 1px transparent; transition: background-color 0.15s var(--encore-productive), box-shadow 0.15s var(--encore-productive); }
.pl-filter-input:focus { box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.35); background: var(--background-tinted-highlight); }

/* === КНОПКИ «УБРАТЬ ДУБЛИКАТЫ» / «СКАЧАТЬ» И ОФЛАЙН-ИНДИКАТОРЫ === */
.action-pill-btn { background: rgba(255, 255, 255, 0.08); color: var(--text-base); border: 1px solid rgba(255, 255, 255, 0.14); border-radius: 9999px; padding: 7px 14px; font-size: 13px; font-weight: 700; cursor: pointer; display: inline-flex; align-items: center; gap: 7px; white-space: nowrap; transition: background-color 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive), color 0.15s var(--encore-productive); }
.action-pill-btn:hover { background: rgba(255, 255, 255, 0.15); border-color: rgba(255, 255, 255, 0.32); transform: scale(1.02); }
.action-pill-btn:active { transform: scale(0.99); }
.action-pill-btn.on { border-color: var(--accent); color: var(--bright-accent); background: rgba(29, 185, 84, 0.14); }
.action-pill-btn:disabled { opacity: 0.45; cursor: default; transform: none; }

.dl-btn { background: none; border: none; color: var(--text-subdued); cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 4px; border-radius: 9999px; opacity: 0; transition: opacity 0.12s var(--encore-productive), color 0.15s var(--encore-productive), transform 0.1s ease-out; }
.dl-btn.cached, .dl-btn.loading, .dl-btn.visible { opacity: 1; }
.dl-btn.cached { color: var(--accent); }
.dl-btn.loading { color: var(--bright-accent); animation: sp-pulse 1.1s ease-in-out infinite; }
@keyframes sp-pulse { 0%, 100% { opacity: 0.45; transform: scale(0.94); } 50% { opacity: 1; transform: scale(1.06); } }

/* === ПРОФИЛЬ АРТИСТА 1-В-1 SPOTIFY === */
.artist-sticky-bar { position: sticky; top: 0; z-index: 25; height: 0; overflow: hidden; opacity: 0; padding: 0 24px; display: flex; align-items: center; gap: 14px; transition: opacity 0.2s var(--encore-productive), height 0.2s var(--encore-productive); box-shadow: 0 8px 20px rgba(0, 0, 0, 0.45); pointer-events: none; }
.artist-sticky-bar.visible { height: 64px; opacity: 1; pointer-events: auto; }
.artist-hero-spotify { display: flex; align-items: flex-end; gap: 28px; padding: 34px 28px 28px; min-height: 280px; transition: background 0.5s ease; }
.artist-hero-avatar { width: 220px; height: 220px; border-radius: 9999px; object-fit: cover; flex-shrink: 0; box-shadow: 0 4px 60px rgba(0, 0, 0, 0.5); background: #282828; }
.artist-hero-avatar-fallback { display: flex; align-items: center; justify-content: center; font-size: 84px; font-weight: 900; color: #ffffff; background: linear-gradient(135deg, var(--accent), #1e3264); }
.artist-hero-info { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.artist-hero-name-xl { font-family: var(--encore-title-font-stack); font-size: clamp(44px, 5.5vw, 84px); font-weight: 900; letter-spacing: -0.04em; line-height: 1.04; color: var(--text-base); text-shadow: 0 4px 24px rgba(0, 0, 0, 0.45); overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.verified-row { display: flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 600; color: var(--text-base); }
.artist-hero-stats { font-size: 15px; font-weight: 500; color: #ececec; margin-top: 4px; }
.latest-release-thumb { width: 38px; height: 48px; border-radius: 6px; overflow: hidden; border: 2px solid rgba(255, 255, 255, 0.45); cursor: pointer; flex-shrink: 0; transition: transform 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive); }
.latest-release-thumb:hover { transform: scale(1.06); border-color: #ffffff; }
.latest-release-thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
.explicit-badge { display: inline-flex; align-items: center; justify-content: center; width: 14px; height: 14px; font-size: 8px; font-weight: 700; line-height: 1; color: #121212; background: rgba(255, 255, 255, 0.6); border-radius: 2px; flex-shrink: 0; }
.this-is-cover, .artist-radio-cover { position: relative; width: 148px; height: 148px; border-radius: 6px; overflow: hidden; background: linear-gradient(135deg, var(--accent) 0%, #191414 100%); box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
.artist-radio-cover { background: linear-gradient(135deg, #2e77d0 0%, #5038a0 55%, #121212 100%); }
.this-is-cover img, .artist-radio-cover img { width: 100%; height: 100%; object-fit: cover; opacity: 0.72; }
.this-is-tag { position: absolute; top: 10px; left: 10px; font-size: 10px; font-weight: 900; letter-spacing: 1px; background: var(--bright-accent); color: #000000; padding: 2px 6px; border-radius: 3px; }
.artist-radio-cover .this-is-tag { background: #ffffff; color: #000000; }
.this-is-name { position: absolute; left: 10px; right: 10px; bottom: 10px; font-size: 16px; font-weight: 900; color: #ffffff; text-shadow: 0 2px 10px rgba(0, 0, 0, 0.85); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.artist-bio-card { background: var(--background-elevated-base); border-radius: 8px; padding: 18px 20px; margin-top: 10px; max-width: 760px; color: #d6d6d6; font-size: 14px; line-height: 1.62; }
.artist-error-box { background: var(--background-card); border: 1px solid rgba(255, 107, 107, 0.3); border-radius: 8px; padding: 22px; max-width: 480px; display: flex; flex-direction: column; gap: 12px; }

/* === ТАБЛИЦА ТРЕКОВ 1-В-1 SPOTIFY (STICKY HEADER 36px + 56px ROWS + 40x40 COVERS) === */
.track-table-head { position: sticky; top: 0; z-index: 12; height: 36px; display: grid; grid-template-columns: 36px minmax(200px, 2.4fr) minmax(120px, 1.3fr) 96px 136px; gap: 12px; align-items: center; background: var(--background-base); border-bottom: 1px solid rgba(255, 255, 255, 0.1); color: var(--text-subdued); font-size: 12px; font-weight: 500; letter-spacing: 0.04em; margin: 0 0 8px; padding: 0 28px; transition: background-color 0.15s var(--encore-productive), box-shadow 0.15s var(--encore-productive); }
.track-table-head.stuck { background: #1a1a1a; border-bottom-color: rgba(255, 255, 255, 0.12); box-shadow: 0 6px 16px rgba(0, 0, 0, 0.45); }
.track-table-head.compact { grid-template-columns: 36px minmax(200px, 2.4fr) minmax(100px, 1fr) 126px; }
.track-table-head.album-mode { grid-template-columns: 36px 1fr 126px; }

.track-row { height: 56px; display: grid; grid-template-columns: 36px minmax(200px, 2.4fr) minmax(120px, 1.3fr) 96px 136px; gap: 12px; align-items: center; border-radius: 6px; margin: 0 12px; padding: 0 16px; cursor: pointer; transition: background-color 0.12s var(--encore-productive), transform 0.1s ease-out, opacity 0.1s ease-out; }
.track-row.compact { grid-template-columns: 36px minmax(200px, 2.4fr) minmax(100px, 1fr) 126px; }
.track-row.album-mode { grid-template-columns: 36px 1fr 126px; }
.track-row.playing { background: rgba(29, 185, 84, 0.12); }
.track-row .track-main .cover { width: 40px; height: 40px; border-radius: 4px; }

.track-num-cell { position: relative; display: flex; align-items: center; justify-content: center; height: 22px; color: var(--text-subdued); font-size: 14px; font-variant-numeric: tabular-nums; }
.track-row .row-play-hover { display: none; color: var(--text-base); }

.track-main { display: flex; align-items: center; gap: 12px; min-width: 0; }
.track-album, .track-date, .track-plays { font-size: 13px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }
.track-plays { text-align: right; }
.track-actions-cell { display: flex; align-items: center; justify-content: flex-end; gap: 8px; }
.row-action-btn { opacity: 0; background: none; border: none; color: var(--text-subdued); cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 3px; transition: opacity 0.12s var(--encore-productive), color 0.12s var(--encore-productive), transform 0.1s ease-out; }
.row-action-btn.liked { opacity: 1; color: var(--accent); }
.artist-link { color: var(--text-subdued); cursor: pointer; transition: color 0.12s var(--encore-productive); }

.row { display: flex; align-items: center; gap: 12px; padding: 8px; border-radius: 6px; cursor: pointer; transition: background-color 0.15s var(--encore-productive), transform 0.1s ease-out, opacity 0.1s ease-out; }
.row.selected { background: var(--background-tinted-base); }

/* === ТАКТИЛЬНЫЙ :active-ОТКЛИК НА ВСЕХ ПЛАТФОРМАХ === */
.track-row:active,
.row:active,
.card:active,
.quick-tile:active,
.genre-tile:active,
.top-result-card:active,
.nav-item:active,
.pill:active,
.action-pill-btn:active,
.green-pill-btn:active,
.white-pill-btn:active,
.big-play-btn:active,
.icon-btn:active,
.ctrl-btn:active,
.pb-icon:active,
.row-action-btn:active,
.mob-back-fab:active { transform: scale(0.97); opacity: 0.8; transition: transform 0.1s ease-out, opacity 0.1s ease-out; }

/* === ВСЕ :hover-ПРАВИЛА ИЗОЛИРОВАНЫ В @media (hover: hover), ЧТОБЫ iOS НЕ ТРАТИЛ 1-Й ТАП НА :hover === */
@media (hover: hover) and (pointer: fine) {
  .quick-tile:hover { background: rgba(255, 255, 255, 0.15); }
  .quick-tile:hover .quick-play { opacity: 1; transform: scale(1); }
  .quick-play:hover, .quick-tile:hover .quick-play:hover { background: var(--bright-accent-hover); transform: scale(1.04); }
  .show-all:hover { color: var(--text-base); text-decoration: underline; }
  .card:hover { background: var(--background-card-hover); }
  .card:hover .card-play, .top-result-card:hover .card-play { opacity: 1; transform: translateY(0); }
  .card-play:hover, .card:hover .card-play:hover, .top-result-card:hover .card-play:hover { background: var(--bright-accent-hover); transform: scale(1.04); }
  .genre-tile:hover { transform: scale(1.02); filter: brightness(1.06); }
  .top-result-card:hover { background: var(--background-card-hover); }
  .track-row:hover { background: rgba(255, 255, 255, 0.1); }
  .track-row.playing:hover { background: rgba(255, 255, 255, 0.14); }
  .track-row:hover .row-num-idle { display: none; }
  .track-row:hover .row-play-hover { display: inline-flex; }
  .track-row:hover .row-action-btn { opacity: 1; }
  .track-row:hover .dl-btn { opacity: 1; }
  .dl-btn:hover { color: var(--text-base); transform: scale(1.08); }
  .row-action-btn:hover { color: var(--text-base); }
  .artist-link:hover { color: var(--text-base); text-decoration: underline; }
  .row:hover { background: var(--background-highlight); }
  .row.selected:hover { background: var(--background-tinted-highlight); }
}
.cover { width: 44px; height: 44px; border-radius: 4px; object-fit: cover; background: #282828; flex-shrink: 0; }
.cover.round { border-radius: 9999px; }
.liked-box { width: 44px; height: 44px; border-radius: 4px; background: linear-gradient(135deg, #450af5, #c4efd9); display: flex; align-items: center; justify-content: center; flex-shrink: 0; }
.local-box { width: 44px; height: 44px; border-radius: 4px; background: linear-gradient(135deg, #0c7c59, #1db954 58%, #5eead4); color: #ffffff; display: flex; align-items: center; justify-content: center; flex-shrink: 0; }
.meta { flex: 1; min-width: 0; }
.title { font-size: 14px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--text-base); }
.title.active { color: var(--accent); }
.sub { font-size: 13px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; margin-top: 2px; display: flex; align-items: center; gap: 5px; }
.dur { font-size: 13px; color: var(--text-subdued); text-align: right; font-variant-numeric: tabular-nums; min-width: 38px; }

/* === ЭКРАН «ПЛЕЕР И ТЕКСТ» + РЕЖИМ КЛИПА (IMMERSIVE) === */
.imm-stage { position: relative; flex: 1; min-height: 0; height: 100%; display: flex; flex-direction: column; overflow: clip; border-radius: 8px; outline: none; container-type: inline-size; container-name: imm; }
.imm-stage.fullscreen { position: fixed; inset: 0; width: 100vw; height: 100vh; z-index: 9999; border-radius: 0; padding-top: env(safe-area-inset-top); padding-bottom: env(safe-area-inset-bottom); }
.imm-bg-cover { position: absolute; inset: -40px; background-size: cover; background-position: center; filter: blur(64px) saturate(1.45) brightness(0.38); transform: scale(1.15); pointer-events: none; z-index: 0; }
.imm-bg-video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0.42; filter: saturate(1.1) blur(1px); pointer-events: none; z-index: 0; }
.imm-bg-scrim { position: absolute; inset: 0; background: linear-gradient(180deg, rgba(10, 9, 12, 0.45) 0%, rgba(10, 9, 12, 0.72) 100%); pointer-events: none; z-index: 0; }
.imm-viz-canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; z-index: 1; transition: opacity 0.28s var(--encore-productive); }
.imm-viz-canvas.with-clip { opacity: 0.16; }
.imm-viz-canvas.dim { opacity: 0.12; }
.imm-viz-canvas.hidden { opacity: 0; }

.imm-topbar { position: relative; z-index: 5; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 10px; padding: 12px 16px; flex-shrink: 0; width: 100%; min-width: 0; }
.imm-top-left, .imm-top-right { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; min-width: 0; max-width: 100%; }
.imm-top-right { justify-content: flex-end; }
.imm-viz-ctrl { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 10px; border-radius: 9999px; border: 1px solid rgba(255, 255, 255, 0.14); background: rgba(20, 18, 22, 0.56); backdrop-filter: blur(12px); color: rgba(255, 255, 255, 0.82); flex-shrink: 0; }
.imm-viz-label { font-size: 11px; font-weight: 700; color: rgba(255, 255, 255, 0.72); white-space: nowrap; }
.imm-viz-range { width: 64px; height: 4px; flex: none; }
.imm-viz-val { font-size: 11px; font-weight: 700; color: #ffffff; min-width: 28px; text-align: right; font-variant-numeric: tabular-nums; }
.imm-source-tag { font-size: 11px; font-weight: 600; color: rgba(255, 255, 255, 0.65); padding: 4px 10px; border-radius: 9999px; background: rgba(255, 255, 255, 0.08); white-space: nowrap; max-width: 132px; overflow: hidden; text-overflow: ellipsis; }
.imm-pill-btn { display: inline-flex; align-items: center; gap: 5px; border: 1px solid rgba(255, 255, 255, 0.14); background: rgba(20, 18, 22, 0.56); backdrop-filter: blur(12px); color: #ffffff; border-radius: 9999px; padding: 6px 12px; font-size: 12px; font-weight: 700; cursor: pointer; white-space: nowrap; flex-shrink: 0; transition: background-color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); }
.imm-pill-btn:hover { background: rgba(255, 255, 255, 0.16); transform: scale(1.02); }
.imm-pill-btn.strong { background: rgba(0, 0, 0, 0.65); border-color: rgba(255, 255, 255, 0.26); }
.imm-icon-btn { width: 32px; height: 32px; border-radius: 9999px; border: 1px solid rgba(255, 255, 255, 0.14); background: rgba(20, 18, 22, 0.56); backdrop-filter: blur(12px); color: rgba(255, 255, 255, 0.85); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive); }
.imm-icon-btn:hover { background: rgba(255, 255, 255, 0.16); color: #ffffff; }
.imm-icon-btn.on { color: var(--accent); border-color: rgba(29, 185, 84, 0.55); background: rgba(29, 185, 84, 0.18); }

.imm-tabs { display: inline-flex; align-items: center; gap: 3px; padding: 3px; border-radius: 9999px; background: rgba(20, 18, 22, 0.62); backdrop-filter: blur(14px); border: 1px solid rgba(255, 255, 255, 0.1); max-width: 100%; flex-shrink: 0; }
.imm-tab { border: none; background: transparent; color: rgba(255, 255, 255, 0.72); border-radius: 9999px; padding: 6px 12px; font-size: 12px; font-weight: 700; cursor: pointer; white-space: nowrap; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.imm-tab:hover { color: #ffffff; }
.imm-tab.active { background: #ffffff; color: #000000; }

/* Авто-адаптация верхней панели иммерсивного экрана под любую ширину центральной колонки */
@container imm (max-width: 980px) {
  .imm-topbar { padding: 10px 14px; gap: 8px; }
  .imm-viz-label { display: none; }
  .imm-viz-range { width: 52px; }
  .imm-source-tag { max-width: 96px; }
  .imm-pill-btn { padding: 5px 10px; font-size: 11px; }
  .imm-tab { padding: 5px 10px; font-size: 11px; }
}
@container imm (max-width: 780px) {
  .imm-tabs { order: 3; width: 100%; justify-content: center; }
  .imm-source-tag { display: none; }
}
@container imm (max-width: 680px) {
  .imm-body { padding: 0 12px 0; overflow: hidden; display: flex; flex-direction: column; }
  .imm-split { display: flex; flex-direction: column; gap: 10px; overflow: hidden; }
  .imm-player-col { align-items: center; flex-shrink: 0; }
  .imm-lyrics-col { flex: 1; min-height: 0; padding: 14px 10px calc(140px + env(safe-area-inset-bottom)) 4px; overflow-y: auto; -webkit-overflow-scrolling: touch; }
  .imm-lyric-line { font-size: 21px; }
}

.imm-body { position: relative; z-index: 4; flex: 1; min-height: 0; display: flex; overflow: clip; padding: 0 24px 20px; }
.imm-split { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(260px, 390px) minmax(0, 1fr); gap: 28px; align-items: stretch; width: 100%; }
.imm-player-col { display: flex; flex-direction: column; align-items: center; justify-content: center; min-width: 0; }
.imm-player-card { width: 100%; max-width: 390px; background: rgba(24, 14, 18, 0.68); backdrop-filter: blur(22px); border: 1px solid rgba(255, 255, 255, 0.12); border-radius: 18px; padding: 20px; display: flex; flex-direction: column; gap: 18px; box-shadow: 0 24px 60px rgba(0, 0, 0, 0.52); }
.imm-card-head { display: flex; align-items: flex-start; gap: 14px; }
.imm-cover-wrap { position: relative; width: 88px; height: 88px; flex-shrink: 0; border-radius: 10px; overflow: hidden; background: #262626; box-shadow: 0 10px 26px rgba(0, 0, 0, 0.55); will-change: transform, box-shadow; transition: transform 0.12s var(--encore-productive), box-shadow 0.18s var(--encore-productive); }
.imm-cover { width: 100%; height: 100%; object-fit: cover; display: block; }
.imm-card-meta { flex: 1; min-width: 0; padding-top: 2px; }
.imm-track-title { font-family: var(--encore-title-font-stack); font-size: 19px; font-weight: 800; color: #ffffff; line-height: 1.22; letter-spacing: -0.02em; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
.imm-track-artist { font-size: 13px; color: rgba(255, 255, 255, 0.78); margin-top: 4px; cursor: pointer; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.imm-track-artist:hover { color: #ffffff; text-decoration: underline; }
.imm-track-album { font-size: 11px; color: rgba(255, 255, 255, 0.5); margin-top: 2px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.imm-card-toggles { display: flex; flex-direction: column; gap: 6px; flex-shrink: 0; }
.imm-mini-btn { width: 28px; height: 28px; border-radius: 9999px; border: none; background: rgba(255, 255, 255, 0.08); color: rgba(255, 255, 255, 0.76); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; transition: background-color 0.14s var(--encore-productive), color 0.14s var(--encore-productive); }
.imm-mini-btn:hover { background: rgba(255, 255, 255, 0.18); color: #ffffff; }
.imm-mini-btn.on { color: var(--accent); background: rgba(29, 185, 84, 0.18); }

.imm-scrub-wrap { display: flex; flex-direction: column; gap: 6px; touch-action: none; }
.imm-scrub { width: 100%; height: 4px; flex: none; touch-action: none; }
@media (hover: hover) {
    .imm-scrub-wrap:hover .sp-range { --slider-fill: #ffffff; }
    .imm-scrub-wrap:hover .sp-range::-webkit-slider-thumb { opacity: 1; }
}
.imm-time-row { display: flex; justify-content: space-between; font-size: 11px; color: rgba(255, 255, 255, 0.65); font-variant-numeric: tabular-nums; }
.imm-controls { display: flex; align-items: center; justify-content: center; gap: 28px; }
.imm-play-btn { width: 44px; height: 44px; border-radius: 9999px; background: #ffffff; color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; box-shadow: 0 8px 20px rgba(0, 0, 0, 0.45); transition: transform 0.14s var(--encore-productive), background-color 0.14s var(--encore-productive); }
.imm-play-btn:hover { transform: scale(1.06); background: #f2f2f2; }

.imm-lyrics-col { position: relative; overflow-y: auto; overflow-x: hidden; padding: 36vh 24px 40vh 4px; min-height: 0; min-width: 0; max-width: 100%; box-sizing: border-box; }
.imm-lyrics-col::-webkit-scrollbar { width: 6px; }
.imm-lyrics-col::-webkit-scrollbar-thumb { background: rgba(255, 255, 255, 0.18); border-radius: 9999px; }
.imm-lyrics-col::-webkit-scrollbar-thumb:hover { background: rgba(255, 255, 255, 0.36); }
.imm-lyrics-sync-bar { margin-top: 12px; display: inline-flex; align-items: center; justify-content: center; gap: 6px; padding: 5px 10px; border-radius: 9999px; background: rgba(16, 16, 18, 0.72); backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px); border: 1px solid rgba(255, 255, 255, 0.14); width: fit-content; max-width: 100%; flex-shrink: 0; }
.imm-sync-label { font-size: 11px; font-weight: 700; color: rgba(255, 255, 255, 0.6); padding: 0 2px; }
.imm-sync-btn { height: 24px; padding: 0 8px; border-radius: 9999px; border: none; background: rgba(255, 255, 255, 0.1); color: #ffffff; font-size: 11px; font-weight: 700; font-variant-numeric: tabular-nums; cursor: pointer; transition: background-color 0.15s ease, color 0.15s ease; }
.imm-sync-btn:hover { background: rgba(255, 255, 255, 0.22); }
.imm-sync-btn.active { background: var(--accent); color: #000000; }
.imm-lyrics-list { width: 100%; max-width: 680px; box-sizing: border-box; display: flex; flex-direction: column; gap: 18px; }
.imm-lyric-line { max-width: 100%; box-sizing: border-box; overflow-wrap: break-word; word-break: break-word; font-size: 27px; font-weight: 800; line-height: 1.32; color: rgba(255, 255, 255, 0.36); cursor: pointer; transition: color 0.2s var(--encore-productive), transform 0.2s var(--encore-productive), text-shadow 0.2s var(--encore-productive); transform-origin: left center; }
.imm-lyric-line:hover { color: rgba(255, 255, 255, 0.82); }
.imm-lyric-line.past { color: rgba(255, 255, 255, 0.56); }
.imm-lyric-line.active { color: #ffffff; transform: scale(1.02); text-shadow: 0 0 28px rgba(255, 255, 255, 0.42); }
.imm-lyric-tr { display: block; max-width: 100%; overflow-wrap: break-word; font-size: 16px; font-weight: 500; line-height: 1.35; color: rgba(255, 255, 255, 0.54); margin-top: 3px; transition: color 0.2s var(--encore-productive); }
.imm-lyric-line.past .imm-lyric-tr { color: rgba(255, 255, 255, 0.48); }
.imm-lyric-line.active .imm-lyric-tr { color: rgba(255, 255, 255, 0.82); text-shadow: none; }
.imm-empty-note { font-size: 16px; font-weight: 600; color: rgba(255, 255, 255, 0.72); line-height: 1.5; max-width: 520px; }

/* Режим клипа (16:9) */
.imm-clip-stage { flex: 1; min-height: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; width: 100%; }
.imm-clip-box { position: relative; width: 100%; max-width: 820px; aspect-ratio: 16 / 9; border-radius: 16px; overflow: hidden; background: #000000; box-shadow: 0 26px 70px rgba(0, 0, 0, 0.65); border: 1px solid rgba(255, 255, 255, 0.14); }
.imm-clip-video { width: 100%; height: 100%; object-fit: cover; display: block; background: #000000; }
.imm-clip-iframe { width: 100%; height: 100%; border: 0; display: block; background: #000000; }
.imm-clip-meta-bar { width: 100%; max-width: 820px; display: flex; flex-direction: column; gap: 2px; padding: 0 4px; box-sizing: border-box; }
.imm-clip-overlay-top { position: absolute; top: 14px; right: 14px; display: flex; gap: 8px; z-index: 3; }
.imm-clip-overlay-bottom { position: absolute; left: 16px; right: 16px; bottom: 14px; z-index: 3; padding: 10px 14px; border-radius: 10px; background: linear-gradient(180deg, rgba(0,0,0,0.45), rgba(0,0,0,0.78)); backdrop-filter: blur(8px); }
.imm-clip-title { font-size: 14px; font-weight: 800; color: #ffffff; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.imm-clip-ch { font-size: 12px; color: rgba(255, 255, 255, 0.7); margin-top: 2px; }
.imm-clip-lyric-strip { width: 100%; max-width: 820px; height: 48px; overflow: hidden; display: flex; align-items: center; justify-content: center; position: relative; }
.imm-clip-lyric-item { display: none; font-size: 19px; font-weight: 800; color: #ffffff; text-align: center; text-shadow: 0 0 22px rgba(255, 255, 255, 0.35); cursor: pointer; }
.imm-clip-lyric-item.active { display: block; }
.imm-clip-placeholder { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; text-align: center; max-width: 480px; padding: 36px; border-radius: 16px; background: rgba(20, 18, 22, 0.65); backdrop-filter: blur(18px); border: 1px solid rgba(255, 255, 255, 0.12); color: rgba(255, 255, 255, 0.9); }
.imm-clip-spinner { width: 32px; height: 32px; border-radius: 9999px; border: 3px solid rgba(255, 255, 255, 0.2); border-top-color: var(--accent); animation: sp-spin 0.8s linear infinite; }
@keyframes sp-spin { to { transform: rotate(360deg); } }

/* Вкладка очереди внутри иммерсивного экрана */
.imm-queue-wrap { flex: 1; min-height: 0; display: flex; justify-content: center; overflow-y: auto; width: 100%; }
.imm-queue-panel { width: 100%; max-width: 640px; background: rgba(20, 18, 22, 0.68); backdrop-filter: blur(22px); border: 1px solid rgba(255, 255, 255, 0.12); border-radius: 16px; padding: 20px; align-self: flex-start; }

/* Кнопка «Переключить на клип» в правой колонке */
.clip-switch-btn { display: inline-flex; align-items: center; justify-content: center; gap: 8px; width: 100%; padding: 8px 12px; border-radius: 9999px; border: 1px solid rgba(255, 255, 255, 0.16); background: rgba(255, 255, 255, 0.06); color: #ffffff; font-size: 12px; font-weight: 700; cursor: pointer; transition: background-color 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); }
.clip-switch-btn:hover { background: rgba(255, 255, 255, 0.14); border-color: rgba(255, 255, 255, 0.3); transform: scale(1.01); }

/* === ЭКРАН ТЕКСТА ПЕСНИ (LEGACY + MINI CARD) === */
.lyric-line { max-width: 100%; box-sizing: border-box; overflow-wrap: break-word; font-family: var(--encore-title-font-stack); font-size: 28px; font-weight: 700; line-height: 1.38; color: rgba(255, 255, 255, 0.42); cursor: pointer; transition: color 0.18s var(--encore-productive), transform 0.18s var(--encore-productive); transform-origin: left center; }
.lyric-line:hover { color: rgba(255, 255, 255, 0.86); }
.lyric-line.past { color: rgba(255, 255, 255, 0.72); }
.lyric-line.active { color: #ffffff; transform: scale(1.02); }
.lyric-plain { width: 100%; max-width: 760px; box-sizing: border-box; overflow-wrap: break-word; word-break: break-word; font-size: 21px; font-weight: 700; line-height: 1.65; color: rgba(255, 255, 255, 0.92); white-space: pre-wrap; }
.lyric-plain-row { max-width: 100%; box-sizing: border-box; overflow-wrap: break-word; display: flex; flex-direction: column; gap: 2px; margin-bottom: 10px; font-size: 20px; font-weight: 700; line-height: 1.45; color: rgba(255, 255, 255, 0.92); }
.lyric-plain-tr { display: block; font-size: 15px; font-weight: 500; line-height: 1.38; color: rgba(255, 255, 255, 0.58); }
.lyrics-source-badge { display: inline-flex; align-items: center; gap: 5px; width: fit-content; padding: 3px 9px; border-radius: 9999px; font-size: 11px; font-weight: 700; letter-spacing: 0.02em; background: rgba(255, 255, 255, 0.12); color: rgba(255, 255, 255, 0.88); border: 1px solid rgba(255, 255, 255, 0.14); }
.lyrics-source-badge.genius { background: rgba(255, 255, 100, 0.16); color: #ffff64; border-color: rgba(255, 255, 100, 0.34); }
.unrel-badge { display: inline-flex; align-items: center; justify-content: center; height: 16px; padding: 0 5px; border-radius: 3px; font-size: 9px; font-weight: 800; letter-spacing: 0.04em; text-transform: uppercase; flex-shrink: 0; background: rgba(255, 255, 255, 0.12); color: var(--text-subdued); }
.unrel-badge.sc { background: rgba(255, 85, 0, 0.18); color: #ff7a33; }
.unrel-badge.yt { background: rgba(255, 68, 68, 0.16); color: #ff7a7a; }
.lyrics-card-mini { background: linear-gradient(135deg, #24576b, #1a3744); border-radius: 8px; padding: 14px; display: flex; flex-direction: column; gap: 8px; cursor: pointer; transition: filter 0.15s var(--encore-productive); }
.lyrics-card-mini:hover { filter: brightness(1.1); }
.lyrics-card-mini-text { font-size: 13px; font-weight: 700; line-height: 1.48; color: rgba(255, 255, 255, 0.9); display: -webkit-box; -webkit-line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden; white-space: pre-wrap; }

/* === НАСТРОЙКИ === */
.settings-wrap { max-width: 760px; padding: 28px 32px 60px; display: flex; flex-direction: column; gap: 22px; }
.settings-card { background: var(--background-card); border-radius: 10px; padding: 20px 22px; display: flex; flex-direction: column; gap: 14px; border: none; }
.settings-row { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
.settings-label { font-size: 15px; font-weight: 700; color: var(--text-base); }
.settings-desc { font-size: 13px; color: var(--text-subdued); margin-top: 3px; }
.toggle-switch { width: 44px; height: 24px; border-radius: 9999px; background: #535353; border: none; position: relative; cursor: pointer; transition: background-color 0.2s var(--encore-productive); flex-shrink: 0; }
.toggle-switch.on { background: var(--accent); }
.toggle-switch::after { content: ''; position: absolute; top: 3px; left: 3px; width: 18px; height: 18px; border-radius: 9999px; background: #ffffff; transition: transform 0.16s var(--encore-productive); }
.toggle-switch.on::after { transform: translateX(20px); }

/* === ПЕРЕКЛЮЧАТЕЛЬ ТЕМ В НАСТРОЙКАХ === */
.theme-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(210px, 1fr)); gap: 10px; }
.theme-card { position: relative; display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 8px; background: var(--background-elevated-base); border: 1px solid rgba(255, 255, 255, 0.08); color: var(--text-base); cursor: pointer; text-align: left; transition: border-color 0.16s var(--encore-productive), background-color 0.16s var(--encore-productive), transform 0.12s var(--encore-productive); }
.theme-card:hover { background: var(--background-elevated-highlight); border-color: rgba(255, 255, 255, 0.22); transform: translateY(-1px); }
.theme-card.active { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
.theme-swatch { position: relative; width: 42px; height: 34px; border-radius: 6px; border: 1px solid rgba(255, 255, 255, 0.16); flex-shrink: 0; overflow: hidden; }
.theme-swatch-card { position: absolute; left: 5px; right: 5px; bottom: 5px; height: 14px; border-radius: 3px; border: 1px solid rgba(255, 255, 255, 0.08); }
.theme-swatch-dot { position: absolute; top: 5px; right: 5px; width: 10px; height: 10px; border-radius: 9999px; box-shadow: 0 0 8px rgba(0, 0, 0, 0.5); }
.theme-card-meta { min-width: 0; flex: 1; }
.theme-card-name { font-size: 13px; font-weight: 700; color: var(--text-base); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.theme-card-desc { font-size: 11px; color: var(--text-subdued); margin-top: 2px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.theme-card-check { color: var(--accent); display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; }

/* === ГОРЯЧИЕ КЛАВИШИ И ЛОКАЛЬНЫЕ ФАЙЛЫ В НАСТРОЙКАХ === */
.hotkey-grid { display: flex; flex-direction: column; gap: 10px; }
.hotkey-row { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 8px 12px; border-radius: 8px; background: var(--background-elevated-base); border: 1px solid rgba(255, 255, 255, 0.06); }
.hotkey-input { width: 168px; padding: 6px 12px; border-radius: 9999px; border: 1px solid rgba(255, 255, 255, 0.14); background: var(--bg-backdrop); color: var(--text-base); font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 12px; font-weight: 700; text-align: center; letter-spacing: 0.03em; outline: none; transition: border-color 0.15s var(--encore-productive), box-shadow 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive); }
.hotkey-input:hover { border-color: rgba(255, 255, 255, 0.28); }
.hotkey-input:focus { border-color: var(--accent); box-shadow: 0 0 0 2px rgba(29, 185, 84, 0.35); background: var(--background-highlight); }

.local-dir-list { display: flex; flex-direction: column; gap: 8px; }
.local-dir-item { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 9px 12px; border-radius: 8px; background: var(--background-elevated-base); border: 1px solid rgba(255, 255, 255, 0.07); }
.local-dir-path { flex: 1; min-width: 0; font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 12px; color: var(--text-base); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.local-dir-remove { width: 28px; height: 28px; border-radius: 9999px; border: none; background: transparent; color: var(--text-subdued); display: inline-flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0; transition: background-color 0.14s var(--encore-productive), color 0.14s var(--encore-productive); }
.local-dir-remove:hover { background: rgba(237, 44, 63, 0.16); color: var(--text-negative); }

/* === 3. НИЖНЯЯ ПАНЕЛЬ ПЛЕЕРА (NOW PLAYING BAR 80px, 30% / 40% / 30%) === */
.player-bar { height: var(--now-playing-bar-height); background: var(--bg-backdrop); padding: 0 16px; display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-shrink: 0; position: relative; z-index: 40; }
.pb-left { width: 30%; min-width: 180px; display: flex; align-items: center; gap: 12px; }
.pb-center { width: 40%; max-width: 722px; display: flex; flex-direction: column; align-items: center; gap: 6px; }
.pb-btns { display: flex; align-items: center; gap: 16px; }
.pb-play { width: 34px; height: 34px; border-radius: 9999px; background: var(--essential-base); color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0; transition: transform 0.12s var(--encore-productive), background-color 0.12s var(--encore-productive); }
.pb-play:hover { transform: scale(1.06); background: #f0f0f0; }
.pb-play:active { transform: scale(1); background: #c7c7c7; }
.pb-scrub-row { width: 100%; display: flex; align-items: center; gap: 8px; font-size: 11px; color: var(--text-subdued); font-variant-numeric: tabular-nums; }
.pb-scrub-wrap { position: relative; flex: 1; display: flex; align-items: center; height: 14px; }
.pb-scrub-wrap .sp-range.scrub { width: 100%; position: relative; z-index: 2; }
.pb-ab-track { position: absolute; top: 50%; transform: translateY(-50%); height: 6px; border-radius: 3px; background: rgba(29, 185, 84, 0.38); border-left: 2px solid var(--bright-accent); border-right: 2px solid var(--bright-accent); pointer-events: none; z-index: 1; transition: left 0.15s ease, width 0.15s ease; }
.pb-right { width: 30%; min-width: 220px; display: flex; align-items: center; justify-content: flex-end; gap: 6px; }
.pb-vol-wrap { display: inline-flex; align-items: center; gap: 6px; }
.pb-vol-pct { font-size: 11px; font-weight: 600; color: var(--text-subdued); font-variant-numeric: tabular-nums; min-width: 30px; text-align: right; }
.pb-source-badge { display: inline-flex; align-items: center; gap: 5px; height: 24px; padding: 0 9px; border-radius: 9999px; border: 1px solid rgba(255, 255, 255, 0.12); background: rgba(255, 255, 255, 0.06); color: var(--text-subdued); font-size: 11px; font-weight: 700; letter-spacing: 0.01em; cursor: pointer; white-space: nowrap; flex-shrink: 0; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive); }
.pb-source-badge:hover { background: rgba(255, 255, 255, 0.14); color: var(--text-base); border-color: rgba(255, 255, 255, 0.24); }
.pb-source-badge.offline { color: var(--bright-accent); border-color: rgba(29, 185, 84, 0.4); background: rgba(29, 185, 84, 0.14); }
.pb-sleep-badge { display: inline-flex; align-items: center; gap: 4px; height: 22px; padding: 0 8px; border-radius: 9999px; background: rgba(29, 185, 84, 0.16); color: var(--bright-accent); font-size: 11px; font-weight: 700; font-variant-numeric: tabular-nums; white-space: nowrap; }

.cf-badge { background: var(--background-tinted-base); color: var(--text-subdued); border: none; border-radius: 9999px; padding: 4px 10px; font-size: 11px; font-weight: 700; cursor: pointer; transition: background-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive); }
.cf-badge:hover { background: var(--background-tinted-highlight); color: var(--text-base); }
.cf-badge.on { color: var(--text-bright-accent); background: rgba(30, 215, 96, 0.14); }

/* Прогресс-бар и слайдер громкости (4px track #4d4d4d, white -> hover #1db954 + 12px white thumb) */
.sp-range { -webkit-appearance: none; appearance: none; height: 4px; border-radius: 2px; background: linear-gradient(to right, var(--slider-fill, #ffffff) var(--pct, 0%), #4d4d4d var(--pct, 0%)); outline: none; cursor: pointer; transition: background 0.12s ease; touch-action: none; }
.sp-range.scrub { flex: 1; }
.sp-range.vol { width: 93px; }
.sp-range::-webkit-slider-thumb { -webkit-appearance: none; appearance: none; width: 12px; height: 12px; border-radius: 50%; background: #ffffff; box-shadow: 0 2px 4px rgba(0, 0, 0, 0.5); opacity: 0; transition: opacity 0.12s var(--encore-productive), transform 0.12s var(--encore-productive); }
.sp-range::-moz-range-thumb { width: 12px; height: 12px; border: none; border-radius: 50%; background: #ffffff; box-shadow: 0 2px 4px rgba(0, 0, 0, 0.5); opacity: 0; transition: opacity 0.12s var(--encore-productive); }
@media (hover: hover) {
    .sp-range:hover, .sp-range:active, .pb-scrub-row:hover .sp-range, .pb-vol-wrap:hover .sp-range { --slider-fill: var(--progress-active); }
    .sp-range:hover::-webkit-slider-thumb, .sp-range:active::-webkit-slider-thumb, .pb-scrub-row:hover .sp-range::-webkit-slider-thumb, .pb-vol-wrap:hover .sp-range::-webkit-slider-thumb { opacity: 1; }
    .sp-range:hover::-moz-range-thumb, .sp-range:active::-moz-range-thumb, .pb-scrub-row:hover .sp-range::-moz-range-thumb, .pb-vol-wrap:hover .sp-range::-moz-range-thumb { opacity: 1; }
}
/* Мобильный полноэкранный прогресс-бар: touch-action:none и подсветка ТОЛЬКО во время перетаскивания (без залипания :hover на iOS) */
.mob-scrub-wrap { width: 100%; padding: 10px 0; display: flex; align-items: center; touch-action: none; -webkit-user-select: none; user-select: none; cursor: pointer; }
.mob-scrub-wrap .sp-range { width: 100%; height: 4px; --slider-fill: #ffffff; }
.mob-scrub-wrap.scrubbing .sp-range { height: 6px; --slider-fill: var(--progress-active); }
.mob-scrub-wrap.scrubbing .sp-range::-webkit-slider-thumb { opacity: 1; width: 14px; height: 14px; transform: scale(1.08); }
.mob-scrub-wrap.scrubbing .sp-range::-moz-range-thumb { opacity: 1; width: 14px; height: 14px; }

/* Кнопки управления плеера (dwp-now-playing-bar.css — 4px green indicator dot) */
.ctrl-btn, .pb-icon { width: 32px; height: 32px; background: none; border: none; color: var(--text-subdued); cursor: pointer; display: inline-flex; align-items: center; justify-content: center; padding: 0; transition: color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); position: relative; flex-shrink: 0; }
.ctrl-btn:hover, .pb-icon:hover { color: var(--text-base); }
.ctrl-btn:active, .pb-icon:active { transform: scale(0.95); }
.ctrl-btn.on, .pb-icon.on { color: var(--accent); }
.ctrl-btn.on::after, .pb-icon.on::after { content: ''; position: absolute; bottom: 0; left: 50%; transform: translateX(-50%); width: 4px; height: 4px; border-radius: 9999px; background: var(--accent); transition: background-color 0.35s ease; }

/* === DSP / ЭКВАЛАЙЗЕР / СКОРОСТЬ / A-B LOOP / ТАЙМЕР СНА POPOVER === */
.dsp-popover { position: fixed; right: 16px; bottom: calc(var(--now-playing-bar-height) + 12px); width: 424px; max-width: calc(100vw - 24px); max-height: calc(100vh - var(--now-playing-bar-height) - 84px); overflow-y: auto; background: #242424; border: 1px solid rgba(255, 255, 255, 0.1); border-radius: 12px; padding: 18px; box-shadow: 0 20px 56px rgba(0, 0, 0, 0.72); z-index: 240; display: flex; flex-direction: column; gap: 16px; }
.dsp-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
.dsp-title { font-family: var(--encore-title-font-stack); font-size: 16px; font-weight: 800; color: var(--text-base); display: inline-flex; align-items: center; gap: 8px; }
.dsp-section { display: flex; flex-direction: column; gap: 10px; padding-top: 12px; border-top: 1px solid rgba(255, 255, 255, 0.08); }
.dsp-section:first-of-type { padding-top: 0; border-top: none; }
.dsp-sec-label { display: flex; align-items: center; justify-content: space-between; font-size: 12px; font-weight: 700; color: var(--text-subdued); text-transform: uppercase; letter-spacing: 0.05em; }
.dsp-row { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
.dsp-chips { display: flex; flex-wrap: wrap; gap: 6px; }
.dsp-chip { background: rgba(255, 255, 255, 0.08); color: var(--text-base); border: 1px solid transparent; border-radius: 9999px; padding: 5px 11px; font-size: 12px; font-weight: 600; cursor: pointer; white-space: nowrap; transition: background-color 0.14s var(--encore-productive), color 0.14s var(--encore-productive), border-color 0.14s var(--encore-productive); }
.dsp-chip:hover { background: rgba(255, 255, 255, 0.16); }
.dsp-chip.active { background: var(--accent); color: #000000; font-weight: 700; }

.eq-grid { display: grid; grid-template-columns: repeat(10, minmax(0, 1fr)); gap: 4px; align-items: end; padding: 12px 6px 8px; background: rgba(0, 0, 0, 0.28); border-radius: 8px; border: 1px solid rgba(255, 255, 255, 0.05); }
.eq-band { display: flex; flex-direction: column; align-items: center; gap: 6px; min-width: 0; }
.eq-db { font-size: 10px; font-weight: 600; color: var(--text-subdued); font-variant-numeric: tabular-nums; white-space: nowrap; }
.eq-slider-wrap { height: 108px; width: 22px; display: flex; align-items: center; justify-content: center; position: relative; }
.eq-slider-v { -webkit-appearance: none; appearance: none; width: 100px; height: 4px; transform: rotate(-90deg); border-radius: 2px; background: linear-gradient(to right, var(--accent) var(--pct, 50%), rgba(255, 255, 255, 0.22) var(--pct, 50%)); outline: none; cursor: ns-resize; }
.eq-slider-v::-webkit-slider-thumb { -webkit-appearance: none; appearance: none; width: 12px; height: 12px; border-radius: 50%; background: #ffffff; box-shadow: 0 2px 6px rgba(0, 0, 0, 0.55); transition: transform 0.12s var(--encore-productive), background-color 0.12s var(--encore-productive); }
.eq-slider-v:hover::-webkit-slider-thumb, .eq-slider-v:active::-webkit-slider-thumb { transform: scale(1.18); background: var(--bright-accent); }
.eq-slider-v::-moz-range-thumb { width: 12px; height: 12px; border: none; border-radius: 50%; background: #ffffff; box-shadow: 0 2px 6px rgba(0, 0, 0, 0.55); }
.eq-freq { font-size: 10px; font-weight: 600; color: var(--text-muted); font-variant-numeric: tabular-nums; white-space: nowrap; }

.ab-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.ab-btn { flex: 1; min-width: 78px; background: rgba(255, 255, 255, 0.08); color: var(--text-base); border: 1px solid rgba(255, 255, 255, 0.08); border-radius: 6px; padding: 7px 10px; font-size: 12px; font-weight: 700; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; gap: 6px; font-variant-numeric: tabular-nums; transition: background-color 0.14s var(--encore-productive), border-color 0.14s var(--encore-productive), color 0.14s var(--encore-productive); }
.ab-btn:hover { background: rgba(255, 255, 255, 0.16); }
.ab-btn.active { background: rgba(29, 185, 84, 0.18); border-color: var(--accent); color: var(--bright-accent); }

.dsp-speed-row { display: flex; align-items: center; gap: 10px; }
.dsp-speed-val { font-size: 13px; font-weight: 800; color: var(--bright-accent); font-variant-numeric: tabular-nums; min-width: 42px; text-align: right; }
.dsp-toggle-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 13px; color: var(--text-subdued); }
.sleep-pills { display: flex; flex-wrap: wrap; gap: 6px; }
.sleep-countdown { font-size: 12px; font-weight: 700; color: var(--bright-accent); font-variant-numeric: tabular-nums; }
.dsp-fx-grid { display: flex; flex-direction: column; gap: 10px; }
.dsp-fx-row { display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: 10px; }
.dsp-preset-pills { display: flex; flex-wrap: wrap; gap: 8px; }
.dsp-preset-pill { display: inline-flex; align-items: center; gap: 6px; padding: 6px 12px; border-radius: 9999px; background: rgba(255, 255, 255, 0.08); border: 1px solid rgba(255, 255, 255, 0.12); color: var(--text-base); font-size: 12px; font-weight: 700; cursor: pointer; white-space: nowrap; transition: background-color 0.15s var(--encore-productive), border-color 0.15s var(--encore-productive), color 0.15s var(--encore-productive), transform 0.12s var(--encore-productive); }
.dsp-preset-pill:hover { background: rgba(255, 255, 255, 0.16); border-color: rgba(255, 255, 255, 0.24); }
.dsp-preset-pill:active { transform: scale(0.97); }
.dsp-preset-pill.active,
.dsp-preset-pill.on { background: rgba(29, 185, 84, 0.2); border-color: var(--accent); color: var(--bright-accent); box-shadow: 0 0 12px rgba(29, 185, 84, 0.22); }

/* === МОДАЛКА ВЫБОРА ИСТОЧНИКА АУДИО === */
.source-modal { background: #1e1e1e; border: none; border-radius: 14px; padding: 22px; width: 100%; max-width: 520px; max-height: 84vh; overflow-y: auto; display: flex; flex-direction: column; gap: 12px; box-shadow: 0 22px 56px rgba(0, 0, 0, 0.72); }
.source-modal-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.source-cand-list { display: flex; flex-direction: column; gap: 6px; }
.source-cand-row { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 8px; background: rgba(255, 255, 255, 0.04); border: 1px solid transparent; cursor: pointer; text-align: left; width: 100%; color: var(--text-base); transition: background-color 0.14s var(--encore-productive), border-color 0.14s var(--encore-productive); }
.source-cand-row:hover { background: #2f2f2f; }
.source-cand-row.active { background: rgba(29, 185, 84, 0.14); border-color: rgba(29, 185, 84, 0.48); }
.source-cand-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
.source-cand-title { font-size: 14px; font-weight: 700; color: var(--text-base); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.source-cand-sub { font-size: 12px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.source-cand-badges { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; margin-top: 2px; }
.source-pill { display: inline-flex; align-items: center; padding: 2px 8px; border-radius: 9999px; font-size: 11px; font-weight: 700; background: rgba(255, 255, 255, 0.1); color: var(--text-base); }
.source-pill.provider { background: rgba(46, 119, 208, 0.22); color: #8cc2ff; }
.source-pill.kbps { background: rgba(29, 185, 84, 0.18); color: var(--bright-accent); font-variant-numeric: tabular-nums; }
.source-check { color: var(--accent); flex-shrink: 0; display: inline-flex; align-items: center; justify-content: center; }

/* === ЭКРАН СТАТИСТИКИ ПРОСЛУШИВАНИЙ (SPOTIFY WRAPPED DARK) === */
.stats-page { padding: 28px 28px 64px; max-width: 1080px; display: flex; flex-direction: column; gap: 22px; }
.stats-hero { background: linear-gradient(135deg, rgba(29, 185, 84, 0.26) 0%, rgba(45, 70, 185, 0.22) 55%, var(--background-card) 100%); border-radius: 12px; padding: 26px 28px; display: flex; align-items: flex-end; justify-content: space-between; gap: 16px; flex-wrap: wrap; border: 1px solid rgba(255, 255, 255, 0.07); }
.stats-hero-title { font-family: var(--encore-title-font-stack); font-size: clamp(28px, 3.6vw, 44px); font-weight: 900; letter-spacing: -0.04em; line-height: 1.06; }
.stats-hero-sub { font-size: 14px; color: var(--text-subdued); margin-top: 6px; }
.stats-kpi-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 14px; }
.stats-kpi-card { background: var(--background-card); border: 1px solid rgba(255, 255, 255, 0.06); border-radius: 10px; padding: 18px 20px; display: flex; flex-direction: column; gap: 6px; transition: background-color 0.2s var(--encore-productive); }
.stats-kpi-card:hover { background: #202020; }
.stats-kpi-label { font-size: 11px; font-weight: 700; color: var(--text-subdued); text-transform: uppercase; letter-spacing: 0.06em; }
.stats-kpi-val { font-family: var(--encore-title-font-stack); font-size: 30px; font-weight: 900; letter-spacing: -0.03em; color: var(--text-base); font-variant-numeric: tabular-nums; }
.stats-kpi-val.accent { color: var(--bright-accent); }
.stats-kpi-hint { font-size: 12px; color: var(--text-muted); }
.stats-grid-2 { display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 18px; }
.stats-section { background: var(--background-card); border: 1px solid rgba(255, 255, 255, 0.06); border-radius: 10px; padding: 20px 22px; display: flex; flex-direction: column; gap: 10px; }
.stats-section-title { font-family: var(--encore-title-font-stack); font-size: 18px; font-weight: 800; letter-spacing: -0.02em; display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-bottom: 4px; }
.stats-rank-row { display: grid; grid-template-columns: 26px 40px minmax(0, 1fr) auto; gap: 12px; align-items: center; padding: 8px 10px; border-radius: 6px; cursor: pointer; transition: background-color 0.14s var(--encore-productive); }
.stats-rank-row:hover { background: rgba(255, 255, 255, 0.08); }
.stats-rank-num { font-size: 14px; font-weight: 800; color: var(--text-subdued); text-align: center; font-variant-numeric: tabular-nums; }
.stats-rank-row:nth-child(-n+3) .stats-rank-num { color: var(--bright-accent); }
.stats-rank-meta { min-width: 0; display: flex; flex-direction: column; gap: 4px; }
.stats-rank-val { font-size: 12px; font-weight: 700; color: var(--text-subdued); font-variant-numeric: tabular-nums; white-space: nowrap; }
.stats-bar-wrap { width: 100%; height: 5px; border-radius: 9999px; background: rgba(255, 255, 255, 0.09); overflow: hidden; }
.stats-bar-fill { height: 100%; border-radius: 9999px; background: linear-gradient(90deg, var(--accent), var(--bright-accent)); transition: width 0.35s var(--encore-productive); }

/* === КОНТЕКСТНОЕ МЕНЮ ТРЕКА === */
.ctx-backdrop { position: fixed; inset: 0; z-index: 250; }
.ctx-menu { position: fixed; width: 244px; background: #282828; border-radius: 4px; padding: 4px; box-shadow: 0 16px 24px rgba(0, 0, 0, 0.35), 0 6px 8px rgba(0, 0, 0, 0.25); z-index: 260; }

/* === FLOATING TOAST (НЕ СДВИГАЕТ КОНТЕНТ) + INLINE STATUS & МОДАЛКИ === */
.sp-toast { position: fixed; left: 50%; bottom: 96px; transform: translateX(-50%); z-index: 420; max-width: min(520px, calc(100vw - 32px)); padding: 10px 18px; border-radius: 8px; background: #1f1f1f; color: #ffffff; border: 1px solid rgba(255, 255, 255, 0.12); font-size: 13px; font-weight: 600; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.55); display: inline-flex; align-items: center; gap: 10px; pointer-events: auto; animation: spToastIn 0.2s var(--encore-productive); }
.sp-toast.info { background: #2e77d0; border-color: rgba(255, 255, 255, 0.16); color: #ffffff; }
.sp-toast.ok, .sp-toast.success { background: #1f1f1f; border-color: rgba(29, 185, 84, 0.45); color: #ffffff; }
.sp-toast.err { background: #e91429; border-color: rgba(255, 255, 255, 0.18); color: #ffffff; }
@keyframes spToastIn { from { opacity: 0; transform: translate(-50%, 10px); } to { opacity: 1; transform: translate(-50%, 0); } }

.status-bar { padding: 7px 12px; font-size: 12px; font-weight: 600; color: var(--text-bright-accent); background: rgba(30, 215, 96, 0.12); border: 1px solid rgba(30, 215, 96, 0.22); border-radius: 6px; flex-shrink: 0; }
.status-bar.err { color: var(--text-negative); background: rgba(233, 20, 41, 0.16); border-color: rgba(233, 20, 41, 0.3); }

.modal-bg { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.62); backdrop-filter: blur(8px); -webkit-backdrop-filter: blur(8px); display: flex; align-items: center; justify-content: center; z-index: 300; padding: 16px; animation: spFadeIn 0.2s ease-out; }
.modal { background: var(--background-card); border: none; border-radius: 14px; padding: 24px; width: 100%; max-width: 480px; display: flex; flex-direction: column; gap: 12px; max-height: 90vh; overflow-y: auto; box-shadow: 0 20px 44px rgba(0, 0, 0, 0.7); }
@keyframes spFadeIn { from { opacity: 0; } to { opacity: 1; } }
@keyframes spSheetUp { from { transform: translateY(100%); } to { transform: translateY(0); } }
.login-modal-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.login-modal-title { font-family: var(--encore-title-font-stack); font-size: 24px; font-weight: 800; line-height: 1.2; word-break: normal; overflow-wrap: break-word; margin: 0; }
.modal h3 { font-family: var(--encore-title-font-stack); font-size: 19px; font-weight: 700; word-break: normal; overflow-wrap: break-word; }
.modal p { font-size: 13px; color: var(--text-subdued); line-height: 1.5; }
.modal-input { width: 100%; padding: 11px 14px; border-radius: 6px; border: 1px solid #3e3e3e; background: var(--background-elevated-base); color: var(--text-base); font-size: 13px; outline: none; transition: border-color 0.15s var(--encore-productive), background-color 0.15s var(--encore-productive); }
.modal-input:focus { border-color: var(--accent); background: var(--background-elevated-highlight); }
.modal-actions { display: flex; gap: 10px; justify-content: flex-end; margin-top: 4px; flex-wrap: wrap; }

/* === МОБИЛЬНЫЙ МИНИ-ПЛЕЕР, НАВИГАЦИЯ И FULLSCREEN NOW PLAYING (< 900px) === */
.mob-status-shield { display: none; }
.mob-home-avatar { display: none; }
.mob-back-fab { display: none; }
.mob-profile-backdrop { display: none; }
.mob-profile-sheet { display: none; }
.mob-mini-shell { display: none; width: 100%; overflow: hidden; touch-action: pan-y; pointer-events: none; }
.mobile-mini-player { display: none; position: relative; width: 100%; height: 58px; border-radius: 10px; padding: 0 6px 2px 8px; align-items: center; gap: 6px; overflow: hidden; cursor: pointer; flex-shrink: 0; box-shadow: 0 10px 28px rgba(0, 0, 0, 0.58); touch-action: pan-y; user-select: none; -webkit-user-select: none; transition: background 0.5s ease; will-change: transform, opacity; pointer-events: auto; }
.mob-mini-viewport { flex: 1; min-width: 0; overflow: hidden; display: flex; align-items: center; }
.mob-mini-swipe-track { display: flex; align-items: center; gap: 10px; width: 100%; min-width: 0; will-change: transform, opacity; }
.mob-mini-actions { display: flex; align-items: center; gap: 0; flex-shrink: 0; position: relative; z-index: 2; }
.mob-mini-cover { width: 42px; height: 42px; border-radius: 6px; object-fit: cover; flex-shrink: 0; background: #282828; }
.mob-mini-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.mob-mini-title { font-size: 13px; font-weight: 700; color: #ffffff; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.mob-mini-sub { font-size: 12px; color: rgba(255, 255, 255, 0.78); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.mobile-mini-bar { position: absolute; left: 8px; right: 8px; bottom: 0; height: 2px; background: rgba(255, 255, 255, 0.22); border-radius: 2px; overflow: hidden; }
.mobile-mini-fill { height: 100%; width: 0%; background: #ffffff; transition: width 0.25s linear; }
.mobile-nav { display: none; background: linear-gradient(180deg, rgba(18, 18, 18, 0.84) 0%, rgba(0, 0, 0, 0.96) 45%, #000000 100%); backdrop-filter: blur(18px); -webkit-backdrop-filter: blur(18px); border-top: 1px solid rgba(255, 255, 255, 0.06); justify-content: space-around; align-items: center; flex-shrink: 0; }
.nav-item { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; font-size: 10px; font-weight: 600; color: var(--text-subdued); cursor: pointer; background: none; border: none; padding: 6px 10px; min-width: 72px; white-space: nowrap; transition: transform 0.1s ease-out, opacity 0.1s ease-out, color 0.15s ease; }
.nav-item.active { color: var(--text-base); font-weight: 700; }

.mob-np-overlay { position: fixed; inset: 0; z-index: 280; background: linear-gradient(180deg, #274450 0%, #141d22 50%, var(--background-base) 100%); display: flex; flex-direction: column; overflow-y: auto; -webkit-overflow-scrolling: touch; padding: calc(10px + env(safe-area-inset-top)) 20px calc(36px + env(safe-area-inset-bottom)); gap: 16px; transition: background 0.5s ease; animation: spSheetUp 0.28s cubic-bezier(0.32, 0.72, 0, 1); will-change: transform; }
.mob-np-top { display: flex; align-items: center; justify-content: space-between; }
.mob-np-cover { width: 100%; max-width: 340px; aspect-ratio: 1 / 1; border-radius: 8px; object-fit: cover; margin: 4px auto; box-shadow: 0 16px 40px rgba(0, 0, 0, 0.55); }
.mob-np-controls { display: flex; align-items: center; justify-content: space-between; max-width: 360px; width: 100%; margin: 0 auto; }
.mob-np-play { width: 64px; height: 64px; border-radius: 9999px; background: #ffffff; color: #000000; border: none; display: flex; align-items: center; justify-content: center; cursor: pointer; transition: transform 0.12s var(--encore-productive); }
.mob-np-play:active { transform: scale(0.95); }
.mob-np-lyrics-card { max-width: 360px; width: 100%; margin: 4px auto 0; padding: 16px; border-radius: 12px; cursor: default; }
.mob-np-lyrics-scroll { max-height: 240px; overflow-y: auto; -webkit-overflow-scrolling: touch; font-size: 16px; font-weight: 700; line-height: 1.55; white-space: pre-line; color: rgba(255, 255, 255, 0.94); padding-right: 4px; }

@media (min-width: 900px) {
  .left-col { display: flex; }
  .right-col.open { display: flex; }
}
@media (min-width: 1280px) {
  .pl-hero-cover, .pl-hero-liked { width: 232px; height: 232px; }
}
@media (min-width: 1440px) {
  .quick-tile { height: 64px; }
  .quick-tile img, .quick-tile-box { width: 64px; height: 64px; }
}
@media (max-width: 1180px) {
  .quick-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
}
@media (max-width: 899px) {
  /* Совпадаем фоном с нативной подложкой WKWebView (#121212), чтобы не было чёрной вспышки при возврате */
  html, body, .shell { background: var(--background-base); }
  /* Скрываем все скроллбары на мобильных + единые отступы 16px */
  *::-webkit-scrollbar { display: none !important; width: 0 !important; height: 0 !important; }
  * { scrollbar-width: none !important; }
  .sheet-grabber { display: block; }
  .mob-inline-eq { display: inline-flex; }

  /* Скрываем десктопный хром — нативный 1-в-1 Spotify Mobile */
  .topbar, .left-col, .right-col, .player-bar { display: none !important; }
  .workspace { padding: 0; gap: 0; flex: 1; min-height: 0; width: 100%; max-width: 100vw; overflow-x: hidden; }
  .center-col { border-radius: 0; border: none; width: 100%; max-width: 100vw; height: 100%; overflow-x: hidden; }
  .center-scroll { -webkit-overflow-scrolling: touch; overflow-x: hidden; overscroll-behavior-y: contain; touch-action: pan-y; width: 100%; max-width: 100vw; }
  .center-pad { padding: 0 16px calc(136px + env(safe-area-inset-bottom)); width: 100%; max-width: 100%; min-width: 0; overflow-x: hidden; }
  .mob-safe-top { padding-top: calc(14px + env(safe-area-inset-top)) !important; }

  /* Увеличенные зоны касания (минимум 44x44px) для мелких мобильных иконок */
  .icon-btn, .ctrl-btn, .mob-back-fab, .row-action-btn, .dl-btn, .imm-icon-btn, .imm-mini-btn { min-width: 44px; min-height: 44px; }

  /* Фиксированная верхняя подложка под часы и Dynamic Island — контент при скролле не наезжает на статус-бар */
  .mob-status-shield { display: block; position: fixed; top: 0; left: 0; right: 0; height: calc(env(safe-area-inset-top) + 6px); z-index: 126; pointer-events: none; background: linear-gradient(180deg, rgba(0, 0, 0, 0.94) 0%, rgba(0, 0, 0, 0.72) 72%, rgba(0, 0, 0, 0) 100%); backdrop-filter: blur(10px); -webkit-backdrop-filter: blur(10px); }

  /* Убираем тяжёлый backdrop-filter со скроллящихся карточек и списков на iOS ради плавных 60-120 FPS */
  .shell.glass-ui .left-col,
  .shell.glass-ui .center-col,
  .shell.glass-ui .right-col,
  .shell.glass-ui .card,
  .shell.glass-ui .settings-card,
  .shell.glass-ui .top-result-card,
  .shell.glass-ui .track-table-head { backdrop-filter: none !important; -webkit-backdrop-filter: none !important; }

  /* Мобильная шапка на Главной: круглая аватарка + горизонтальные таблетки в одну строку */
  .home-grad { padding: calc(12px + env(safe-area-inset-top)) 16px 6px; width: 100%; max-width: 100%; overflow-x: hidden; }
  .home-pills { display: flex; align-items: center; gap: 8px; flex-wrap: nowrap; overflow-x: auto; overscroll-behavior-x: contain; touch-action: pan-x pan-y; -webkit-overflow-scrolling: touch; scrollbar-width: none; margin-bottom: 14px; padding-bottom: 2px; max-width: 100%; }
  .home-pills::-webkit-scrollbar { display: none; }
  .home-pills .pill { flex-shrink: 0; white-space: nowrap; height: 34px; padding: 0 14px; font-size: 13px; font-weight: 600; }
  .mob-home-avatar { display: flex; align-items: center; justify-content: center; width: 34px; height: 34px; border-radius: 9999px; background: var(--accent); color: #000000; font-size: 14px; font-weight: 900; border: none; flex-shrink: 0; cursor: pointer; }

  /* Плавающая кнопка «Назад» на вложенных экранах */
  .mob-back-fab { display: flex; align-items: center; justify-content: center; position: fixed; top: calc(8px + env(safe-area-inset-top)); left: 12px; z-index: 130; width: 44px; height: 44px; border-radius: 9999px; background: rgba(0, 0, 0, 0.58); backdrop-filter: blur(10px); -webkit-backdrop-filter: blur(10px); border: none; color: #ffffff; cursor: pointer; }

  /* Нативные iOS Bottom Sheets: профиль, контекстное меню ..., выбор источника и модалки */
  .mob-profile-backdrop, .ctx-backdrop { display: block; position: fixed; inset: 0; z-index: 240; background: rgba(0, 0, 0, 0.56); backdrop-filter: blur(8px); -webkit-backdrop-filter: blur(8px); animation: spFadeIn 0.2s ease-out; }
  .mob-profile-sheet { display: flex; flex-direction: column; gap: 6px; position: fixed; left: 0; right: 0; top: auto; bottom: 0; z-index: 250; background: #1e1e1e; border: none; border-radius: 20px 20px 0 0; padding: 12px 16px calc(24px + env(safe-area-inset-bottom)); box-shadow: 0 -14px 40px rgba(0, 0, 0, 0.72); animation: spSheetUp 0.28s cubic-bezier(0.32, 0.72, 0, 1); }
  .ctx-menu { left: 0 !important; right: 0 !important; top: auto !important; bottom: 0 !important; width: 100% !important; background: #1e1e1e; border-radius: 20px 20px 0 0; padding: 12px 12px calc(24px + env(safe-area-inset-bottom)); box-shadow: 0 -14px 40px rgba(0, 0, 0, 0.75); animation: spSheetUp 0.28s cubic-bezier(0.32, 0.72, 0, 1); }
  .ctx-menu .menu-item { min-height: 48px; font-size: 15px; border-radius: 8px; }

  /* Быстрая сетка 2 колонки: 56px, без правого 48px отступа, текст в 2 строки полностью читаем */
  .quick-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; margin-bottom: 14px; width: 100%; max-width: 100%; }
  .quick-tile { height: 56px; gap: 8px; padding: 0 8px 0 0; border-radius: 6px; background: #242424; min-width: 0; max-width: 100%; }
  .quick-tile img, .quick-tile-box { width: 56px; height: 56px; border-radius: 6px 0 0 6px; box-shadow: none; }
  .quick-tile .quick-play { display: none !important; }
  .quick-tile-name { flex: 1; min-width: 0; font-size: 13px; font-weight: 700; line-height: 1.2; white-space: normal; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; word-break: normal; overflow-wrap: break-word; }

  /* Горизонтальные свайп-карусели 148px — единственный разрешённый горизонтальный скролл */
  .section-head { margin: 20px 0 10px; max-width: 100%; min-width: 0; }
  .section-title { font-size: 20px; font-weight: 700; letter-spacing: -0.02em; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .h-scroll { display: flex; overflow-x: auto; overscroll-behavior-x: contain; touch-action: pan-x pan-y; gap: 12px; padding-bottom: 6px; scroll-snap-type: x proximity; -webkit-overflow-scrolling: touch; scrollbar-width: none; max-width: 100%; }
  .h-scroll::-webkit-scrollbar { display: none; }
  .card { width: 148px; padding: 0; background: transparent; border-radius: 0; scroll-snap-align: start; }
  .card:hover { background: transparent; }
  .card-img-wrap, .card img, .card .quick-tile-wave, .this-is-cover, .artist-radio-cover { width: 148px !important; height: 148px !important; }
  .card .card-play { display: none !important; }
  .card-name { font-size: 13px; margin-top: 8px; }
  .card-sub { font-size: 12px; margin-top: 2px; }

  /* Плавающий мини-плеер (вся карточка свайпается внутри .mob-mini-shell без горизонтального скролла экрана) */
  .mob-mini-shell { display: block; position: fixed; left: 0; right: 0; width: 100%; padding: 0 8px; bottom: calc(58px + env(safe-area-inset-bottom) + 6px); z-index: 120; overflow: hidden; touch-action: pan-y; }
  .mobile-mini-player { display: flex; }
  .mobile-nav { display: flex; position: fixed; left: 0; right: 0; bottom: 0; z-index: 115; height: calc(58px + env(safe-area-inset-bottom)); padding-bottom: env(safe-area-inset-bottom); }
  .sp-toast { bottom: calc(128px + env(safe-area-inset-bottom)); max-width: calc(100vw - 24px); font-size: 12px; padding: 9px 14px; }
  .dsp-popover { right: 12px; left: 12px; width: auto; bottom: calc(128px + env(safe-area-inset-bottom)); }

  /* Модалки на мобилке как нативные iOS Bottom Sheets */
  .modal-bg { padding: calc(env(safe-area-inset-top) + 18px) 0 0; align-items: flex-end; overflow: hidden; }
  .modal, .source-modal { width: 100%; max-width: 100%; margin-top: 0; padding: 14px 16px calc(24px + env(safe-area-inset-bottom)); border-radius: 20px 20px 0 0; max-height: calc(92dvh - env(safe-area-inset-top)); overflow-y: auto; -webkit-overflow-scrolling: touch; animation: spSheetUp 0.28s cubic-bezier(0.32, 0.72, 0, 1); }
  .skel-hero { flex-direction: column; align-items: center; }
  .skel-hero-art { width: 160px; height: 160px; }
  .skel-hero-lines { width: 100%; align-items: center; }
  .login-modal-title { font-size: 24px; line-height: 1.2; word-break: normal; overflow-wrap: break-word; }
  .modal-input { font-size: 16px; }

  /* Экраны поиска, плейлиста, артиста, текста, настроек и статистики — жёстко в рамках 100vw */
  .top-search-wrap { width: 100%; min-width: 0; max-width: 100%; box-sizing: border-box; }
  .top-search-input { font-size: 16px; min-width: 0; width: 100%; }
  .genre-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; width: 100%; max-width: 100%; }
  .genre-tile { min-width: 0; max-width: 100%; }
  .genre-title { font-size: 16px; }
  .search-top-grid { grid-template-columns: minmax(0, 1fr); width: 100%; max-width: 100%; }
  .search-top-grid > div { min-width: 0; max-width: 100%; overflow: hidden; }
  .top-result-card { width: 100%; max-width: 100%; min-width: 0; overflow: hidden; }
  .top-result-title { font-size: 24px; word-break: break-word; }
  .pl-hero { flex-direction: column; align-items: flex-start; padding: calc(56px + env(safe-area-inset-top)) 16px 18px; width: 100%; max-width: 100%; overflow: hidden; }
  .pl-hero-cover, .pl-hero-liked { width: 164px; height: 164px; margin: 0 auto; }
  .pl-hero-meta { width: 100%; box-sizing: border-box; padding-left: calc(52px + env(safe-area-inset-left)); }
  .pl-hero-title { font-size: 26px; max-width: 100%; }
  .action-bar { padding: 14px 16px 12px; max-width: 100%; }
  .pl-filter-input { width: 100%; margin-left: 0; font-size: 16px; }
  .artist-hero-spotify { flex-direction: column; align-items: flex-start; gap: 14px; padding: calc(56px + env(safe-area-inset-top)) 16px 18px; min-height: auto; width: 100%; max-width: 100%; overflow: hidden; }
  .artist-hero-avatar { width: 140px; height: 140px; }
  .artist-hero-name-xl { font-size: 36px; letter-spacing: -1px; max-width: 100%; }

  /* Чистые мобильные строки треков без десктопной шапки таблицы (# / Альбом / Дата добавления) */
  .track-table-head { display: none !important; }
  .track-num-cell, .track-album, .track-date, .track-plays { display: none !important; }
  .track-row, .track-row.compact, .track-row.album-mode { grid-template-columns: minmax(0, 1fr) auto; gap: 8px; height: 64px; margin: 0; padding: 0 16px; width: 100%; max-width: 100%; box-sizing: border-box; }
  .track-row .track-main { min-width: 0; max-width: 100%; gap: 12px; }
  .track-row .track-main .cover { width: 48px; height: 48px; border-radius: 4px; flex-shrink: 0; }
  .track-row .track-main .meta { min-width: 0; flex: 1; }
  .track-row .track-main .title, .track-row .track-main .sub { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .track-row .track-actions-cell { gap: 4px; flex-shrink: 0; }
  .track-row .row-action-btn { opacity: 1; padding: 6px; }
  .track-row .dur { display: none; }
  .row { max-width: 100%; min-width: 0; }

  /* Полноэкранный «Плеер и текст»: отдельный скроллящийся контейнер текста с автоскроллом */
  .lyrics-stage { padding: calc(20px + env(safe-area-inset-top)) 16px calc(140px + env(safe-area-inset-bottom)); }
  .imm-topbar { flex-wrap: wrap; padding: calc(10px + env(safe-area-inset-top)) 12px 8px; gap: 6px; }
  .imm-source-tag, .imm-viz-label, .imm-viz-ctrl { display: none; }
  .imm-body { padding: 0 12px 0; overflow: hidden; flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .imm-split { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 10px; overflow: hidden; }
  .imm-player-col { flex-shrink: 0; }
  .imm-player-card { max-width: none; padding: 12px 14px; gap: 10px; }
  .imm-cover-wrap { width: 52px; height: 52px; }
  .imm-lyrics-col { flex: 1; min-height: 0; overflow-y: auto !important; -webkit-overflow-scrolling: touch; padding: 14px 6px calc(140px + env(safe-area-inset-bottom)) 4px; }
  .imm-lyric-line { font-size: 22px; }
  .imm-lyric-tr { font-size: 14px; }
  .lyric-line { font-size: 22px; }
  .lyric-plain-row { font-size: 17px; }
  .lyric-plain-tr { font-size: 13px; }
  .hotkey-row { flex-direction: column; align-items: stretch; gap: 8px; }
  .hotkey-input { width: 100%; }
  .settings-page { padding: calc(56px + env(safe-area-inset-top)) 14px calc(136px + env(safe-area-inset-bottom)); }
  .stats-page { padding: calc(56px + env(safe-area-inset-top)) 14px calc(136px + env(safe-area-inset-bottom)); }
  .stats-grid-2 { grid-template-columns: 1fr; }
}

/* ================= НАТИВНАЯ ВКЛАДКА «КИНО» (NETFLIX КАТАЛОГ + ВИДЕОПЛЕЕР) ================= */
.cinema-sb-box { width: 48px; height: 48px; border-radius: 6px; flex-shrink: 0; background: linear-gradient(135deg, #e50914 0%, #831010 100%); display: flex; align-items: center; justify-content: center; color: #fff; box-shadow: 0 4px 12px rgba(229,9,20,0.28); }
.cinema-home { display: flex; flex-direction: column; gap: 18px; padding-bottom: 42px; }
.cinema-header-bar { display: flex; align-items: center; justify-content: space-between; gap: 14px; flex-wrap: wrap; }
.cinema-logo-badge { width: 40px; height: 40px; border-radius: 10px; background: linear-gradient(135deg, #e50914 0%, #991118 100%); display: flex; align-items: center; justify-content: center; color: #fff; flex-shrink: 0; }
.cinema-header-controls { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.cinema-search-wrap { display: flex; align-items: center; gap: 8px; background: rgba(255,255,255,0.08); border: 1px solid rgba(255,255,255,0.1); border-radius: 9999px; padding: 6px 12px; min-width: 220px; }
.cinema-search-input { background: transparent; border: none; outline: none; color: #fff; font-size: 13px; width: 100%; }
.cinema-hint-banner { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; background: rgba(229,9,20,0.12); border: 1px solid rgba(229,9,20,0.3); border-radius: 12px; padding: 10px 14px; font-size: 12.5px; color: #f0e6e7; }
.cinema-hero-banner { border-radius: 14px; background-size: cover; background-position: center; min-height: 270px; padding: 28px 28px; display: flex; flex-direction: column; justify-content: flex-end; gap: 8px; border: 1px solid rgba(255,255,255,0.08); }
.cinema-hero-title { font-size: 32px; font-weight: 900; letter-spacing: -0.7px; max-width: 720px; line-height: 1.12; }
.cinema-hero-desc { font-size: 13.5px; color: rgba(255,255,255,0.82); max-width: 640px; line-height: 1.48; display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
.cinema-badges-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.cinema-badge { font-size: 11px; font-weight: 800; padding: 3px 9px; border-radius: 6px; background: rgba(255,255,255,0.14); color: #fff; letter-spacing: 0.4px; }
.cinema-badge.netflix { background: #e50914; color: #fff; }
.cinema-badge.rating { background: rgba(255,204,0,0.18); color: #ffd43b; border: 1px solid rgba(255,204,0,0.35); }
.cinema-watch-btn { display: inline-flex; align-items: center; gap: 8px; border: none; border-radius: 9999px; background: #e50914; color: #fff; font-weight: 800; font-size: 14px; padding: 11px 22px; cursor: pointer; transition: transform 0.14s ease, filter 0.14s ease; }
.cinema-watch-btn:hover { transform: scale(1.03); filter: brightness(1.08); }
.cinema-watch-btn:disabled { opacity: 0.6; cursor: default; transform: none; }
.cinema-row { display: flex; gap: 14px; overflow-x: auto; padding-bottom: 8px; scrollbar-width: thin; }
.cinema-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); gap: 16px; }
.cinema-card { width: 158px; flex-shrink: 0; cursor: pointer; display: flex; flex-direction: column; gap: 6px; transition: transform 0.16s ease; }
.cinema-card:hover { transform: translateY(-4px); }
.cinema-poster-wrap { position: relative; width: 100%; aspect-ratio: 2 / 3; border-radius: 10px; overflow: hidden; background: #1e1e24; border: 1px solid rgba(255,255,255,0.08); }
.cinema-poster { width: 100%; height: 100%; object-fit: cover; display: block; }
.cinema-poster.placeholder { display: flex; align-items: center; justify-content: center; color: #666; }
.cinema-card-rating { position: absolute; top: 8px; left: 8px; font-size: 11px; font-weight: 800; background: rgba(0,0,0,0.75); color: #ffd43b; padding: 2px 7px; border-radius: 6px; backdrop-filter: blur(6px); }
.cinema-card-type { position: absolute; bottom: 8px; right: 8px; font-size: 10px; font-weight: 700; background: rgba(0,0,0,0.75); color: #e5e5e5; padding: 2px 7px; border-radius: 6px; }
.cinema-prog-track { position: absolute; left: 0; right: 0; bottom: 0; height: 4px; background: rgba(255,255,255,0.22); }
.cinema-prog-fill { height: 100%; background: #e50914; }
.cinema-card-title { font-size: 13.5px; font-weight: 700; color: var(--text-base); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.cinema-card-sub { font-size: 12px; color: var(--text-subdued); }
.cinema-detail-wrap { display: flex; flex-direction: column; padding-bottom: 48px; }
.cinema-detail-hero { background-size: cover; background-position: center; padding: 24px 28px 28px; }
.cinema-detail-main { display: flex; gap: 24px; align-items: flex-start; }
.cinema-detail-poster { width: 200px; height: 300px; object-fit: cover; border-radius: 12px; box-shadow: 0 18px 40px rgba(0,0,0,0.55); flex-shrink: 0; }
.cinema-detail-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 10px; }
.cinema-detail-title { font-size: 34px; font-weight: 900; letter-spacing: -0.8px; line-height: 1.1; }
.cinema-detail-orig { font-size: 14px; color: rgba(255,255,255,0.65); }
.cinema-genres { display: flex; gap: 6px; flex-wrap: wrap; }
.cinema-genre-chip { font-size: 11.5px; font-weight: 600; padding: 3px 10px; border-radius: 9999px; background: rgba(255,255,255,0.1); color: #e2e2e2; }
.cinema-overview { font-size: 14px; line-height: 1.55; color: rgba(255,255,255,0.88); max-width: 760px; margin: 4px 0; }
.cinema-actions-row { display: flex; gap: 10px; flex-wrap: wrap; align-items: center; margin-top: 6px; }
.cinema-direct-box { display: flex; flex-direction: column; gap: 8px; max-width: 560px; margin-top: 10px; padding: 12px; border-radius: 12px; background: rgba(0,0,0,0.45); border: 1px solid rgba(255,255,255,0.12); }
.cinema-seasons-section { padding: 18px 28px; display: flex; flex-direction: column; gap: 14px; }
.cinema-seasons-tabs { display: flex; gap: 8px; flex-wrap: wrap; }
.cinema-episodes-list { display: flex; flex-direction: column; gap: 10px; }
.cinema-episode-row { display: flex; align-items: center; gap: 14px; padding: 10px 12px; border-radius: 10px; background: rgba(255,255,255,0.04); border: 1px solid rgba(255,255,255,0.06); cursor: pointer; transition: background 0.14s ease; }
.cinema-episode-row:hover { background: rgba(255,255,255,0.1); }
.cinema-episode-row.unreleased { opacity: 0.56; cursor: not-allowed; }
.cinema-episode-row.unreleased:hover { background: rgba(255,255,255,0.04); }
.cinema-ep-num { width: 28px; text-align: center; font-size: 15px; font-weight: 800; color: var(--text-subdued); flex-shrink: 0; }
.cinema-ep-still { width: 140px; height: 80px; border-radius: 8px; object-fit: cover; flex-shrink: 0; background: #1e1e24; }
.cinema-ep-still.placeholder { display: flex; align-items: center; justify-content: center; color: rgba(255,255,255,0.78); background: linear-gradient(135deg, #22222b 0%, #141419 100%); border: 1px solid rgba(255,255,255,0.08); }
.cinema-ep-placeholder-num { font-size: 13px; font-weight: 800; letter-spacing: 0.6px; padding: 4px 9px; border-radius: 6px; background: rgba(0,0,0,0.55); border: 1px solid rgba(255,255,255,0.14); color: rgba(255,255,255,0.88); }
.cinema-ep-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
.cinema-ep-title { font-size: 14px; font-weight: 700; color: #fff; }
.cinema-ep-dur { font-size: 12px; font-weight: 500; color: var(--text-subdued); }
.cinema-ep-desc { font-size: 12.5px; color: var(--text-subdued); line-height: 1.4; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
.cinema-ep-play { width: 34px; height: 34px; border-radius: 50%; background: rgba(229,9,20,0.88); display: flex; align-items: center; justify-content: center; flex-shrink: 0; }
.cinema-ep-play.soon { width: auto; height: auto; padding: 5px 10px; border-radius: 9999px; background: rgba(229,9,20,0.22); border: 1px solid rgba(229,9,20,0.38); color: rgba(255,255,255,0.82); font-size: 11px; font-weight: 700; letter-spacing: 0.2px; }
.cinema-player-overlay { position: fixed; inset: 0; z-index: 99999; background: #000; display: flex; flex-direction: column; padding-bottom: env(safe-area-inset-bottom); }
.cinema-player-header, .cinema-player-topbar { flex: 0 0 auto; position: relative; z-index: 100001; min-height: 52px; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: calc(8px + env(safe-area-inset-top)) 14px 8px; background: #0a0a0f; border-bottom: 1px solid rgba(255,255,255,0.1); }
.cinema-header-left { flex: 1 1 auto; min-width: 0; display: flex; align-items: center; gap: 10px; }
.cinema-back-btn { flex-shrink: 0; padding: 7px 11px; gap: 4px; }
.cinema-player-title-wrap { flex: 1 1 auto; min-width: 0; text-align: left; overflow: hidden; }
.cinema-player-title { font-size: 14px; font-weight: 800; color: #fff; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.cinema-player-sub { font-size: 11px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; margin-top: 1px; }
.cinema-topbar-actions { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
.cinema-pip-btn { color: #fff; width: 32px; height: 32px; border-radius: 9999px; background: rgba(255,255,255,0.1); display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; }
.cinema-pip-btn:hover { background: rgba(255,255,255,0.2); }
.cinema-source-chip { max-width: 280px; padding: 6px 12px; font-size: 12px; gap: 6px; display: inline-flex; align-items: center; }
.cinema-source-chip.active { background: rgba(229,9,20,0.88); border-color: rgba(229,9,20,0.95); }
.cinema-source-chip-txt { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 215px; display: inline-block; }
.cinema-next-ep-btn { padding: 6px 11px; font-size: 11.5px; gap: 4px; }
.cinema-close-btn { color: #fff; width: 32px; height: 32px; flex-shrink: 0; }
.cinema-player-stage, .cinema-video-stage { flex: 1 1 auto; min-height: 0; display: flex; align-items: center; justify-content: center; background: #000; position: relative; z-index: 1; overflow: hidden; }
.cinema-video-el, .cinema-iframe-el { flex: 1; min-height: 0; width: 100%; height: 100%; max-height: 100%; object-fit: contain; background: #000; outline: none; border: 0; }
.cinema-source-sheet-backdrop { position: fixed; inset: 0; z-index: 100001; background: rgba(0,0,0,0.48); backdrop-filter: blur(2px); -webkit-backdrop-filter: blur(2px); }
.cinema-source-sheet { position: fixed; top: calc(56px + env(safe-area-inset-top)); right: 14px; z-index: 100002; width: min(380px, calc(100vw - 28px)); max-height: min(74vh, 540px); background: #141418; border: 1px solid rgba(255,255,255,0.14); border-radius: 14px; box-shadow: 0 18px 48px rgba(0,0,0,0.78); display: flex; flex-direction: column; overflow: hidden; }
.cinema-source-sheet-grabber { display: none; width: 38px; height: 4px; border-radius: 9999px; background: rgba(255,255,255,0.24); margin: 8px auto 2px; flex-shrink: 0; }
.cinema-source-sheet-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 12px 14px; border-bottom: 1px solid rgba(255,255,255,0.08); flex-shrink: 0; }
.cinema-source-sheet-title { font-size: 14px; font-weight: 800; color: #fff; }
.cinema-source-sheet-sub { font-size: 11.5px; color: var(--text-subdued); margin-top: 2px; }
.cinema-source-sheet-list { display: flex; flex-direction: column; gap: 6px; padding: 10px 12px 12px; overflow-y: auto; -webkit-overflow-scrolling: touch; }
.cinema-source-item { display: flex; align-items: center; justify-content: space-between; gap: 10px; width: 100%; text-align: left; padding: 10px 12px; border-radius: 10px; border: 1px solid rgba(255,255,255,0.09); background: rgba(255,255,255,0.05); color: #fff; cursor: pointer; transition: background 0.14s ease, border-color 0.14s ease; }
.cinema-source-item:hover { background: rgba(255,255,255,0.11); }
.cinema-source-item.active { background: rgba(229,9,20,0.24); border-color: rgba(229,9,20,0.85); }
.cinema-source-item.unavailable { opacity: 0.48; background: rgba(255,255,255,0.025); border-color: rgba(255,255,255,0.05); }
.cinema-source-item-main { display: flex; flex-direction: column; min-width: 0; gap: 3px; }
.cinema-source-item-top { display: flex; align-items: center; gap: 6px; min-width: 0; }
.cinema-lang-badge { font-size: 10px; font-weight: 900; letter-spacing: 0.3px; padding: 2px 6px; border-radius: 6px; flex-shrink: 0; line-height: 1.2; }
.cinema-lang-badge.ru { background: rgba(29,185,84,0.22); color: #1ed760; border: 1px solid rgba(29,185,84,0.45); }
.cinema-lang-badge.en { background: rgba(255,255,255,0.1); color: #c7c7d1; border: 1px solid rgba(255,255,255,0.18); }
.cinema-source-item-name { font-size: 13px; font-weight: 700; color: #fff; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.cinema-source-item-host { font-size: 11px; color: var(--text-subdued); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.cinema-source-badge-active { font-size: 10.5px; font-weight: 800; color: #fff; background: #e50914; padding: 3px 8px; border-radius: 9999px; flex-shrink: 0; }
.cinema-source-badge-dead { font-size: 10.5px; font-weight: 700; color: #a8a8b3; background: rgba(255,255,255,0.08); padding: 3px 8px; border-radius: 9999px; flex-shrink: 0; }
.cinema-error-toast { position: absolute; top: 12px; left: 50%; transform: translateX(-50%); z-index: 40; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; max-width: calc(100% - 24px); padding: 9px 12px; border-radius: 12px; background: rgba(28,14,18,0.94); border: 1px solid rgba(243,114,127,0.42); color: #ffd4d8; font-size: 12px; font-weight: 600; backdrop-filter: blur(12px); }
.cinema-player-controls-bar { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; padding: 10px 18px; background: rgba(12,12,16,0.95); border-top: 1px solid rgba(255,255,255,0.08); flex-shrink: 0; }
.cinema-ctrl-group { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
.cinema-ctrl-label { font-size: 12px; font-weight: 700; color: var(--text-subdued); margin-right: 2px; }

@media (max-width: 900px) {
  .shell.cinema-mode .workspace { height: 100%; padding-bottom: 0; }
  .shell.cinema-mode .center-pad { padding-bottom: calc(74px + env(safe-area-inset-bottom)); }
  .shell.cinema-mode .cinema-seasons-section { padding: 14px 16px calc(74px + env(safe-area-inset-bottom)); }
  .shell.cinema-mode .sp-toast { bottom: calc(72px + env(safe-area-inset-bottom)); }
  .cinema-header-bar { flex-direction: column; align-items: stretch; }
  .cinema-header-controls { width: 100%; flex-wrap: wrap; }
  .cinema-search-wrap { flex: 1; min-width: 160px; }
  .cinema-hero-banner { min-height: 220px; padding: 20px 16px; }
  .cinema-hero-title { font-size: 24px; }
  .cinema-detail-hero { padding: calc(56px + env(safe-area-inset-top)) 16px 22px; }
  .cinema-detail-main { flex-direction: column; align-items: flex-start; }
  .cinema-detail-poster { width: 150px; height: 225px; margin: 0 auto; }
  .cinema-detail-title { font-size: 26px; }
  .cinema-seasons-section { padding: 14px 16px calc(130px + env(safe-area-inset-bottom)); }
  .cinema-card { width: 132px; }
  .cinema-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .cinema-grid .cinema-card { width: 100%; }
  .cinema-player-header, .cinema-player-topbar { flex-wrap: nowrap; gap: 6px; padding: calc(8px + env(safe-area-inset-top)) 10px 8px; }
  .cinema-header-left { gap: 6px; }
  .cinema-back-btn { padding: 6px 9px; font-size: 12px; }
  .cinema-player-title { font-size: 13px; }
  .cinema-player-sub { font-size: 10px; }
  .cinema-topbar-actions { gap: 5px; }
  .cinema-source-chip { max-width: 148px; padding: 5px 8px; font-size: 11px; }
  .cinema-source-chip-txt { max-width: 96px; }
  .cinema-source-sheet { top: auto; left: 0; right: 0; bottom: 0; width: 100%; max-height: 68vh; border-radius: 18px 18px 0 0; border-left: 0; border-right: 0; border-bottom: 0; padding-bottom: calc(12px + env(safe-area-inset-bottom)); }
  .cinema-source-sheet-grabber { display: block; }
  .cinema-player-controls-bar { padding: 10px 12px calc(12px + env(safe-area-inset-bottom)); }
  .cinema-ep-still { width: 106px; height: 62px; }
}
@media (max-width: 420px) {
  .cinema-back-txt { display: none; }
}
"#;
