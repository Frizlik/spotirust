use crate::auth::WEB_UA;
use reqwest::header::{CONTENT_TYPE, ORIGIN, RANGE, USER_AGENT};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, RwLock};
use tokio::task::JoinSet;

const RESOLVE_TTL: Duration = Duration::from_secs(2 * 3600);

const PIPED_INSTANCES: &[&str] = &[
    "https://api.piped.private.coffee",
    "https://pipedapi.kavin.rocks",
    "https://pipedapi.tokhmi.xyz",
    "https://pipedapi.adminforge.de",
];

const INVIDIOUS_INSTANCES: &[&str] = &[
    "https://inv.nadeko.net",
    "https://yewtu.be",
    "https://invidious.nerdvpn.de",
];

const YT_PLAYER_HTML: &str = r##"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<style>
html, body { margin: 0; padding: 0; width: 100%; height: 100%; overflow: hidden; background: #000; }
.deck { position: absolute; left: 0; top: 0; width: 220px; height: 220px; opacity: 0.01; }
</style>
</head>
<body>
<div id="yt-deck-0" class="deck"></div>
<div id="yt-deck-1" class="deck"></div>
<audio id="yt-fallback-audio" preload="auto" style="display:none;"></audio>
<script>
(function() {
  let players = [null, null];
  let readyFlags = [false, false];
  let active = 0;
  let masterVol = 85;
  let crossfadeSec = 5;
  let gaplessEnabled = true;
  let fading = false;
  let fadeTimer = null;
  let outRatio = 1;
  let inRatio = 0;
  let nextReady = false;
  let pendingNextIds = null;
  let deckCandidates = [[], []];
  let deckCandIdx = [0, 0];
  let pendingPlayIds = null;
  let activeReqId = 0;

  let loadWatchdog = null;
  let wantPlaying = false;
  let lastGoodTime = 0;
  let stallTicks = 0;
  let stallNudged = false;
  let lastReportedTime = -1;
  let lastErrCode = 0;

  // Резервный HTML5 <audio> через локальный Rust-прокси /stream?vid=... (если все IFrame-кандидаты дали 101/150/таймаут)
  const fbAudio = document.getElementById('yt-fallback-audio');
  let fbActive = false;
  let fbCandIdx = 0;
  let fbList = [];

  function emit(payload) {
    try { window.parent.postMessage(Object.assign({ type: 'spDeck' }, payload), '*'); } catch (_) {}
  }

  function errorReasonText(code) {
    switch (code) {
      case 101:
      case 150:
        return 'Видео запрещено для встраивания правообладателем (код ' + code + '), резервный поток тоже недоступен.';
      case 100:
        return 'Видео удалено или скрыто на YouTube (код 100).';
      case 2:
        return 'Некорректный ID видео YouTube (код 2).';
      case 5:
        return 'Ошибка HTML5-декодера YouTube (код 5).';
      case 198:
        return 'Поток завис при буферизации (таймаут сети).';
      case 199:
        return 'Таймаут загрузки видео (YouTube не ответил за 6с).';
      default:
        return 'Не удалось воспроизвести ни одного кандидата (код ' + (code || 'сети') + ').';
    }
  }

  function stopFallbackAudio() {
    fbActive = false;
    fbList = [];
    fbCandIdx = 0;
    try {
      fbAudio.pause();
      fbAudio.removeAttribute('src');
      fbAudio.load();
    } catch (_) {}
  }

  function startFallbackStream(ids, startSec, code) {
    lastErrCode = code || lastErrCode;
    fbList = (ids || []).slice(0, 3);
    fbCandIdx = 0;
    if (!fbList.length) {
      wantPlaying = false;
      emit({ event: 'error', code: lastErrCode, reason: errorReasonText(lastErrCode) });
      return;
    }
    fbActive = true;
    try {
      const p = players[active];
      if (p && readyFlags[active]) p.pauseVideo();
    } catch (_) {}
    loadFallbackIdx(startSec || 0);
  }

  function loadFallbackIdx(startSec) {
    if (!fbActive || fbCandIdx >= fbList.length) {
      stopFallbackAudio();
      wantPlaying = false;
      emit({ event: 'error', code: lastErrCode, reason: errorReasonText(lastErrCode) });
      return;
    }
    const vid = fbList[fbCandIdx];
    fbAudio.volume = Math.max(0, Math.min(1, masterVol / 100));
    fbAudio.src = window.location.origin + '/stream?vid=' + encodeURIComponent(vid);
    fbAudio.load();
    const onLoaded = () => {
      fbAudio.removeEventListener('loadedmetadata', onLoaded);
      if (startSec > 0 && isFinite(fbAudio.duration) && startSec < fbAudio.duration) {
        try { fbAudio.currentTime = startSec; } catch (_) {}
      }
    };
    fbAudio.addEventListener('loadedmetadata', onLoaded);
    const pr = fbAudio.play();
    if (pr && typeof pr.catch === 'function') {
      pr.catch(() => {});
    }
  }

  fbAudio.addEventListener('playing', () => {
    if (!fbActive) return;
    wantPlaying = true;
    emit({ event: 'state', playing: true });
  });
  fbAudio.addEventListener('pause', () => {
    if (!fbActive || fbAudio.ended) return;
    wantPlaying = false;
    emit({ event: 'state', playing: false });
  });
  fbAudio.addEventListener('timeupdate', () => {
    if (!fbActive) return;
    if (isFinite(fbAudio.duration) && fbAudio.duration > 0) {
      emit({ event: 'timeupdate', current: fbAudio.currentTime || 0, duration: fbAudio.duration });
    }
  });
  fbAudio.addEventListener('ended', () => {
    if (!fbActive) return;
    stopFallbackAudio();
    wantPlaying = false;
    emit({ event: 'ended' });
  });
  fbAudio.addEventListener('error', () => {
    if (!fbActive) return;
    fbCandIdx++;
    loadFallbackIdx(0);
  });

  function clearWatchdog() {
    if (loadWatchdog) { clearTimeout(loadWatchdog); loadWatchdog = null; }
  }

  function clearFade() {
    if (fadeTimer) { clearInterval(fadeTimer); fadeTimer = null; }
    fading = false;
    outRatio = 1;
    inRatio = 0;
  }

  function safeCall(p, fn) {
    try { if (p && typeof p[fn] === 'function') return p[fn](); } catch (_) {}
    return undefined;
  }

  function armWatchdog(deckIdx, startSec) {
    clearWatchdog();
    if (deckIdx !== active) return;
    loadWatchdog = setTimeout(() => {
      if (deckIdx !== active || !wantPlaying || fbActive) return;
      const p = players[deckIdx];
      const st = safeCall(p, 'getPlayerState');
      if (st !== 1) {
        tryNextCandidate(deckIdx, startSec || 0, 199);
      }
    }, 6000);
  }

  function tryNextCandidate(deckIdx, resumeSec, errCode) {
    if (errCode) lastErrCode = errCode;
    const nextIdx = deckCandIdx[deckIdx] + 1;
    const list = deckCandidates[deckIdx] || [];
    if (nextIdx < list.length) {
      deckCandIdx[deckIdx] = nextIdx;
      const p = players[deckIdx];
      stallTicks = 0;
      stallNudged = false;
      try {
        if (deckIdx === active) {
          p.unMute();
          p.setVolume(masterVol);
          p.loadVideoById({ videoId: list[nextIdx], startSeconds: Math.max(0, Math.floor(resumeSec || 0)) });
          armWatchdog(deckIdx, resumeSec || 0);
        } else {
          p.setVolume(0);
          p.cueVideoById({ videoId: list[nextIdx], startSeconds: 0 });
        }
      } catch (_) {}
      return true;
    }
    if (deckIdx === active) {
      clearWatchdog();
      clearFade();
      // Все IFrame-кандидаты исчерпаны -> пробуем локальный Rust-стример /stream?vid=...
      startFallbackStream(list, resumeSec || 0, lastErrCode);
    } else {
      nextReady = false;
    }
    return false;
  }

  function hardResetDeck(idx) {
    deckCandidates[idx] = [];
    deckCandIdx[idx] = 0;
    const p = players[idx];
    if (!p || !readyFlags[idx]) return;
    try {
      p.mute();
      p.setVolume(0);
      p.pauseVideo();
      p.stopVideo();
      if (typeof p.clearVideo === 'function') p.clearVideo();
    } catch (_) {}
  }

  function applyPreload(ids, reqId) {
    if (!ids || !ids.length) return;
    if (reqId && reqId !== activeReqId) return;
    const othIdx = 1 - active;
    const oth = players[othIdx];
    if (!oth || !readyFlags[othIdx]) {
      pendingNextIds = { ids: ids.slice(), reqId: reqId || activeReqId };
      return;
    }
    deckCandidates[othIdx] = ids.slice();
    deckCandIdx[othIdx] = 0;
    try {
      oth.mute();
      oth.setVolume(0);
      oth.cueVideoById({ videoId: ids[0], startSeconds: 0 });
      nextReady = true;
    } catch (_) {}
  }

  function finishFadeNow() {
    if (!fading) return;
    const cur = players[active];
    const nxt = players[1 - active];
    clearFade();
    hardResetDeck(active);
    active = 1 - active;
    lastGoodTime = 0;
    stallTicks = 0;
    stallNudged = false;
    try { if (nxt) { nxt.unMute(); nxt.setVolume(masterVol); } } catch (_) {}
    if (pendingNextIds && pendingNextIds.reqId === activeReqId) {
      const nextObj = pendingNextIds;
      pendingNextIds = null;
      applyPreload(nextObj.ids, nextObj.reqId);
    } else {
      pendingNextIds = null;
    }
  }

  function loadOnDeck(deckIdx, ids, startPlaying, reqId) {
    if (!ids || !ids.length) {
      emit({ event: 'error', reason: 'Трек не найден на YouTube Music.' });
      return;
    }
    const p = players[deckIdx];
    if (!p || !readyFlags[deckIdx]) {
      if (startPlaying) pendingPlayIds = { ids: ids.slice(), reqId: reqId || activeReqId };
      else pendingNextIds = { ids: ids.slice(), reqId: reqId || activeReqId };
      return;
    }
    deckCandidates[deckIdx] = ids.slice();
    deckCandIdx[deckIdx] = 0;
    lastErrCode = 0;
    try {
      p.unMute();
      p.setVolume(startPlaying ? masterVol : 0);
      if (startPlaying) {
        wantPlaying = true;
        lastGoodTime = 0;
        lastReportedTime = -1;
        stallTicks = 0;
        stallNudged = false;
        p.loadVideoById({ videoId: ids[0], startSeconds: 0 });
        armWatchdog(deckIdx, 0);
      } else {
        p.cueVideoById({ videoId: ids[0], startSeconds: 0 });
      }
    } catch (_) {}
  }

  function beginRequest(reqId) {
    if (reqId && reqId < activeReqId) return;
    activeReqId = reqId || (activeReqId + 1);
    wantPlaying = false;
    stopFallbackAudio();
    clearWatchdog();
    clearFade();
    nextReady = false;
    pendingNextIds = null;
    pendingPlayIds = null;
    hardResetDeck(active);
    hardResetDeck(1 - active);
  }

  function playNow(ids, reqId) {
    if (reqId && reqId < activeReqId) return;
    activeReqId = reqId || (activeReqId + 1);
    stopFallbackAudio();
    clearWatchdog();
    clearFade();
    nextReady = false;
    pendingNextIds = null;
    hardResetDeck(1 - active);
    try {
      const cur = players[active];
      if (cur && readyFlags[active]) cur.pauseVideo();
    } catch (_) {}
    loadOnDeck(active, ids, true, activeReqId);
  }

  function startCrossfade() {
    if (fading || !nextReady || fbActive) return;
    const cur = players[active];
    const nxt = players[1 - active];
    if (!cur || !nxt || !readyFlags[1 - active]) return;

    fading = true;
    nextReady = false;
    outRatio = 1;
    inRatio = 0;
    try {
      nxt.unMute();
      nxt.setVolume(0);
      nxt.playVideo();
    } catch (_) {}

    const steps = Math.max(10, crossfadeSec * 20);
    let step = 0;
    emit({ event: 'crossfade_advance' });

    fadeTimer = setInterval(() => {
      step++;
      const t = Math.min(1, step / steps);
      outRatio = Math.cos(t * Math.PI * 0.5);
      inRatio = Math.sin(t * Math.PI * 0.5);
      try { cur.setVolume(Math.round(Math.max(0, outRatio * masterVol))); } catch (_) {}
      try { nxt.setVolume(Math.round(Math.min(masterVol, inRatio * masterVol))); } catch (_) {}
      if (step >= steps) {
        finishFadeNow();
      }
    }, 50);
  }

  function onPlayerError(deckIdx, ev) {
    if (fbActive && deckIdx === active) return;
    tryNextCandidate(deckIdx, deckIdx === active ? lastGoodTime : 0, ev ? ev.data : 0);
  }

  function onPlayerStateChange(deckIdx, ev) {
    if (deckIdx !== active || fbActive) return;
    const st = ev.data;
    if (st === 1) {
      clearWatchdog();
      stallTicks = 0;
      stallNudged = false;
      wantPlaying = true;
      emit({ event: 'state', playing: true });
    } else if (st === 2) {
      if (!fading) {
        clearWatchdog();
        wantPlaying = false;
        emit({ event: 'state', playing: false });
      }
    } else if (st === 0) {
      clearWatchdog();
      if (fading) return;
      if (gaplessEnabled && nextReady && players[1 - active] && readyFlags[1 - active]) {
        const nxt = players[1 - active];
        nextReady = false;
        active = 1 - active;
        lastGoodTime = 0;
        stallTicks = 0;
        stallNudged = false;
        try {
          nxt.unMute();
          nxt.setVolume(masterVol);
          nxt.playVideo();
          armWatchdog(active, 0);
        } catch (_) {}
        emit({ event: 'crossfade_advance' });
        return;
      }
      wantPlaying = false;
      emit({ event: 'ended' });
    }
  }

  function createDecks() {
    for (let i = 0; i < 2; i++) {
      players[i] = new YT.Player('yt-deck-' + i, {
        width: '220',
        height: '220',
        playerVars: {
          autoplay: 0,
          controls: 0,
          disablekb: 1,
          fs: 0,
          iv_load_policy: 3,
          modestbranding: 1,
          playsinline: 1,
          rel: 0,
          origin: window.location.origin
        },
        events: {
          onReady: function() {
            readyFlags[i] = true;
            try { players[i].setVolume(i === active ? masterVol : 0); } catch (_) {}
            if (readyFlags[0] && readyFlags[1]) {
              emit({ event: 'ready' });
              if (pendingPlayIds) {
                const pObj = pendingPlayIds;
                pendingPlayIds = null;
                playNow(pObj.ids, pObj.reqId);
              }
              if (pendingNextIds && pendingNextIds.reqId === activeReqId) {
                const nObj = pendingNextIds;
                pendingNextIds = null;
                applyPreload(nObj.ids, nObj.reqId);
              }
            }
          },
          onStateChange: function(ev) { onPlayerStateChange(i, ev); },
          onError: function(ev) { onPlayerError(i, ev); }
        }
      });
    }
  }

  window.onYouTubeIframeAPIReady = function() {
    createDecks();
  };

  setInterval(() => {
    if (fbActive) return;
    const p = players[active];
    if (!p || !readyFlags[active]) return;
    const st = safeCall(p, 'getPlayerState');
    const cur = safeCall(p, 'getCurrentTime') || 0;
    const dur = safeCall(p, 'getDuration') || 0;

    if (wantPlaying && !fading) {
      const progressed = Math.abs(cur - lastReportedTime) > 0.05;
      if (st === 1 && progressed) {
        lastGoodTime = cur;
        lastReportedTime = cur;
        stallTicks = 0;
        stallNudged = false;
      } else if (st === 3 || (st === 1 && !progressed && cur > 0.5)) {
        stallTicks++;
        if (stallTicks === 28 && !stallNudged) {
          stallNudged = true;
          try {
            p.seekTo(lastGoodTime + 0.4, true);
            p.playVideo();
          } catch (_) {}
        } else if (stallTicks >= 56) {
          tryNextCandidate(active, lastGoodTime, 198);
          return;
        }
      }
    }

    if (st !== 1 && st !== 2) return;
    if (!isFinite(dur) || dur <= 0) return;
    emit({ event: 'timeupdate', current: cur, duration: dur });

    const rem = dur - cur;
    if (st === 1 && crossfadeSec > 0 && nextReady && !fading && rem <= crossfadeSec && rem > 0.3) {
      startCrossfade();
    }
  }, 250);

  window.addEventListener('message', function(ev) {
    const d = ev.data;
    if (!d || d.type !== 'spCmd') return;
    switch (d.cmd) {
      case 'beginRequest':
        beginRequest(d.reqId);
        break;
      case 'playNow':
        playNow(d.ids, d.reqId);
        break;
      case 'preloadNext':
        if (d.reqId && d.reqId !== activeReqId) break;
        if (fading) pendingNextIds = { ids: d.ids, reqId: d.reqId || activeReqId };
        else applyPreload(d.ids, d.reqId || activeReqId);
        break;
      case 'toggle': {
        if (fbActive) {
          if (fbAudio.paused) fbAudio.play().catch(() => {});
          else fbAudio.pause();
          break;
        }
        if (fading) finishFadeNow();
        const p = players[active];
        if (!p || !readyFlags[active]) break;
        const st = safeCall(p, 'getPlayerState');
        try {
          if (st === 1) {
            wantPlaying = false;
            clearWatchdog();
            p.pauseVideo();
          } else {
            wantPlaying = true;
            p.unMute();
            p.setVolume(masterVol);
            p.playVideo();
          }
        } catch (_) {}
        break;
      }
      case 'seek': {
        if (fbActive) {
          if (isFinite(fbAudio.duration) && fbAudio.duration > 0) {
            fbAudio.currentTime = (d.pct / 100) * fbAudio.duration;
          }
          break;
        }
        if (fading) finishFadeNow();
        const p = players[active];
        if (!p || !readyFlags[active]) break;
        const dur = safeCall(p, 'getDuration') || 0;
        if (isFinite(dur) && dur > 0) {
          const target = (d.pct / 100) * dur;
          lastGoodTime = target;
          stallTicks = 0;
          try { p.seekTo(target, true); } catch (_) {}
        }
        break;
      }
      case 'seekToSec': {
        if (fbActive) {
          fbAudio.currentTime = Math.max(0, Number(d.sec) || 0);
          fbAudio.play().catch(() => {});
          break;
        }
        if (fading) finishFadeNow();
        const p = players[active];
        if (!p || !readyFlags[active]) break;
        const target = Math.max(0, Number(d.sec) || 0);
        lastGoodTime = target;
        stallTicks = 0;
        try {
          p.seekTo(target, true);
          p.unMute();
          p.setVolume(masterVol);
          p.playVideo();
          wantPlaying = true;
        } catch (_) {}
        break;
      }
      case 'setVolume': {
        masterVol = Math.round(Math.max(0, Math.min(1, d.vol)) * 100);
        if (fbActive) {
          fbAudio.volume = Math.max(0, Math.min(1, masterVol / 100));
        }
        const cur = players[active];
        const nxt = players[1 - active];
        if (fading) {
          try { if (cur) cur.setVolume(Math.round(Math.max(0, outRatio * masterVol))); } catch (_) {}
          try { if (nxt) nxt.setVolume(Math.round(Math.min(masterVol, inRatio * masterVol))); } catch (_) {}
        } else {
          try { if (cur && readyFlags[active]) cur.setVolume(masterVol); } catch (_) {}
        }
        break;
      }
      case 'setCrossfade':
        crossfadeSec = Math.max(0, Math.min(12, d.sec | 0));
        break;
      case 'setGapless':
        gaplessEnabled = !!d.enabled;
        break;
    }
  });

  const tag = document.createElement('script');
  tag.src = 'https://www.youtube.com/iframe_api';
  document.head.appendChild(tag);
})();
</script>
</body>
</html>"##;

fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(WEB_UA)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(9))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn stream_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(45))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn resolve_cache() -> &'static RwLock<HashMap<String, (Vec<String>, Instant)>> {
    static CACHE: OnceLock<RwLock<HashMap<String, (Vec<String>, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn direct_stream_cache() -> &'static RwLock<HashMap<String, (String, String, Instant)>> {
    static CACHE: OnceLock<RwLock<HashMap<String, (String, String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn fastest_mirror() -> &'static RwLock<Option<String>> {
    static MIRROR: OnceLock<RwLock<Option<String>>> = OnceLock::new();
    MIRROR.get_or_init(|| RwLock::new(None))
}

fn player_server_port() -> &'static Mutex<Option<u16>> {
    static PORT: OnceLock<Mutex<Option<u16>>> = OnceLock::new();
    PORT.get_or_init(|| Mutex::new(None))
}

/// Проверяет, что прямой аудиопоток живой (не 403/404/5xx) с помощью быстрого Range: bytes=0-1
async fn validate_stream_url(url: &str, ua: &str) -> bool {
    let req = stream_client()
        .get(url)
        .header(USER_AGENT, ua)
        .header(RANGE, "bytes=0-1")
        .send();
    match tokio::time::timeout(Duration::from_secs(2), req).await {
        Ok(Ok(resp)) => resp.status().is_success() || resp.status().as_u16() == 206,
        _ => false,
    }
}

async fn resolve_stream_from_piped(base: &str, vid: &str) -> Option<(String, String, String)> {
    let url = format!("{base}/streams/{vid}");
    let resp = tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let streams = json["audioStreams"].as_array()?;
    // Предпочитаем audio/mp4 (m4a / AAC) для 100% поддержки WebView2 + Android 16
    let mut best_url: Option<String> = None;
    for s in streams {
        let mime = s["mimeType"].as_str().unwrap_or_default().to_lowercase();
        if mime.starts_with("audio/mp4") {
            if let Some(u) = s["url"].as_str() {
                best_url = Some(u.to_string());
                break;
            }
        }
    }
    if best_url.is_none() {
        best_url = streams
            .iter()
            .find_map(|s| s["url"].as_str().map(ToString::to_string));
    }
    let audio_url = best_url?;
    if validate_stream_url(&audio_url, WEB_UA).await {
        Some((audio_url, WEB_UA.to_string(), base.to_string()))
    } else {
        None
    }
}

async fn resolve_stream_from_invidious(base: &str, vid: &str) -> Option<(String, String, String)> {
    let url = format!("{base}/api/v1/videos/{vid}");
    let resp = tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send())
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let formats = json["adaptiveFormats"].as_array()?;
    let best = formats
        .iter()
        .find(|f| {
            f["type"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
                .starts_with("audio/mp4")
        })
        .or_else(|| {
            formats.iter().find(|f| {
                f["type"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase()
                    .starts_with("audio/")
            })
        })?;
    let audio_url = best["url"].as_str()?.to_string();
    if validate_stream_url(&audio_url, WEB_UA).await {
        Some((audio_url, WEB_UA.to_string(), base.to_string()))
    } else {
        None
    }
}

async fn resolve_stream_from_innertube(
    vid: &str,
    client_name: &str,
    client_ver: &str,
    ua: &str,
) -> Option<(String, String, String)> {
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": client_name,
                "clientVersion": client_ver,
                "hl": "ru",
                "gl": "RU"
            }
        },
        "videoId": vid,
        "contentCheckOk": true,
        "racyCheckOk": true
    });
    let req = http_client()
        .post("https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false")
        .header(USER_AGENT, ua)
        .header(CONTENT_TYPE, "application/json")
        .json(&body)
        .send();
    let resp = tokio::time::timeout(Duration::from_secs(4), req)
        .await
        .ok()?
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    let formats = json["streamingData"]["adaptiveFormats"].as_array()?;
    let best = formats
        .iter()
        .find(|f| {
            f["mimeType"]
                .as_str()
                .unwrap_or_default()
                .to_lowercase()
                .starts_with("audio/mp4")
                && f["url"].as_str().is_some()
        })
        .or_else(|| {
            formats.iter().find(|f| {
                f["mimeType"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase()
                    .starts_with("audio/")
                    && f["url"].as_str().is_some()
            })
        })?;
    let audio_url = best["url"].as_str()?.to_string();
    if validate_stream_url(&audio_url, ua).await {
        Some((audio_url, ua.to_string(), client_name.to_string()))
    } else {
        None
    }
}

/// Параллельная гонка за рабочим валидированным `audio/mp4` потоком для локального прокси `/stream`
async fn resolve_direct_audio_stream(vid: &str) -> Option<(String, String)> {
    if let Some((u, ua, ts)) = direct_stream_cache().read().await.get(vid).cloned() {
        if ts.elapsed() < Duration::from_secs(20 * 60) {
            return Some((u, ua));
        }
    }

    let mut set = JoinSet::new();
    let fav = fastest_mirror().read().await.clone();

    if let Some(m) = fav {
        let v = vid.to_string();
        if m.contains("piped") {
            set.spawn(async move { resolve_stream_from_piped(&m, &v).await });
        } else {
            set.spawn(async move { resolve_stream_from_invidious(&m, &v).await });
        }
    }
    for &p in PIPED_INSTANCES.iter().take(2) {
        let v = vid.to_string();
        set.spawn(async move { resolve_stream_from_piped(p, &v).await });
    }
    for &inv in INVIDIOUS_INSTANCES.iter().take(2) {
        let v = vid.to_string();
        set.spawn(async move { resolve_stream_from_invidious(inv, &v).await });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube(
                &v,
                "ANDROID_VR",
                "1.60.19",
                "com.google.android.apps.youtube.vr.oculus/1.60.19 (Linux; U; Android 12L) gzip",
            )
            .await
        });
    }
    {
        let v = vid.to_string();
        set.spawn(async move {
            resolve_stream_from_innertube(
                &v,
                "IOS",
                "20.10.4",
                "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
            )
            .await
        });
    }

    while let Some(res) = set.join_next().await {
        if let Ok(Some((url, ua, src))) = res {
            set.abort_all();
            if src.starts_with("https://") {
                *fastest_mirror().write().await = Some(src);
            }
            direct_stream_cache()
                .write()
                .await
                .insert(vid.to_string(), (url.clone(), ua.clone(), Instant::now()));
            return Some((url, ua));
        }
    }
    None
}

async fn handle_stream_proxy(mut socket: TcpStream, vid: &str, range_hdr: Option<String>) {
    let Some((audio_url, ua)) = resolve_direct_audio_stream(vid).await else {
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };

    let mut req = stream_client().get(&audio_url).header(USER_AGENT, &ua);
    if let Some(ref r) = range_hdr {
        req = req.header(RANGE, r);
    }

    let Ok(mut resp) = req.send().await else {
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };

    let status_code = resp.status().as_u16();
    if status_code >= 400 {
        // Инвалидируем кеш битого потока
        direct_stream_cache().write().await.remove(vid);
        let _ = socket
            .write_all(b"HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let status_line = if status_code == 206 {
        "HTTP/1.1 206 Partial Content"
    } else {
        "HTTP/1.1 200 OK"
    };
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("audio/mp4");
    let mut header = format!(
        "{status_line}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\n"
    );
    if let Some(cl) = resp.headers().get("content-length").and_then(|v| v.to_str().ok()) {
        header.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    if let Some(cr) = resp.headers().get("content-range").and_then(|v| v.to_str().ok()) {
        header.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    header.push_str("Connection: close\r\n\r\n");

    if socket.write_all(header.as_bytes()).await.is_err() {
        return;
    }

    while let Ok(Some(chunk)) = resp.chunk().await {
        if socket.write_all(&chunk).await.is_err() {
            break;
        }
    }
}

async fn handle_player_http(mut socket: TcpStream) {
    let mut buf = [0u8; 4096];
    let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(4), socket.read(&mut buf)).await else {
        return;
    };
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let path = req
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("/");

    if path.starts_with("/yt-player.html") {
        let body = YT_PLAYER_HTML.as_bytes();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = socket.write_all(resp.as_bytes()).await;
        let _ = socket.write_all(body).await;
    } else if let Some(query) = path.strip_prefix("/stream?") {
        let vid = query
            .split('&')
            .find_map(|kv| kv.strip_prefix("vid="))
            .and_then(|v| urlencoding::decode(v).ok())
            .map(|s| s.into_owned())
            .unwrap_or_default();
        let range_hdr = req.lines().find_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.eq_ignore_ascii_case("range") {
                Some(v.trim().to_string())
            } else {
                None
            }
        });
        if vid.len() == 11 {
            handle_stream_proxy(socket, &vid, range_hdr).await;
        } else {
            let _ = socket
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
        }
    } else {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
    }
}

/// Поднимает локальный HTTP-сервер на 127.0.0.1 (отдаёт двухдековый YT IFrame плеер + Range-прокси `/stream`).
pub async fn ensure_yt_player_url() -> Result<String, String> {
    let mut guard = player_server_port().lock().await;
    if let Some(p) = *guard {
        return Ok(format!("http://127.0.0.1:{p}/yt-player.html"));
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Не удалось поднять локальный плеер: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();

    tokio::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((socket, _)) => {
                    tokio::spawn(handle_player_http(socket));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    });

    *guard = Some(port);
    Ok(format!("http://127.0.0.1:{port}/yt-player.html"))
}

#[derive(Clone, Debug)]
struct YtCandidate {
    video_id: String,
    title: String,
    channel: String,
    duration_sec: Option<u64>,
    is_ytm_song: bool,
}

/// Парсит длительность YouTube вида "3:42" или "1:02:15" в секунды
pub fn parse_duration_text(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut total: u64 = 0;
    let mut count = 0;
    for part in trimmed.split(':') {
        let val = part.trim().parse::<u64>().ok()?;
        total = total.checked_mul(60)?.checked_add(val)?;
        count += 1;
    }
    if count >= 2 && total > 0 {
        Some(total)
    } else {
        None
    }
}

fn normalize_text(s: &str) -> String {
    s.to_lowercase()
        .replace('ё', "е")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_tokens(s: &str) -> Vec<String> {
    let norm = normalize_text(s);
    let mut out = Vec::new();
    for w in norm.split_whitespace() {
        if w.chars().count() >= 2 && !matches!(w, "feat" | "ft" | "the" | "and" | "prod") {
            out.push(w.to_string());
        }
    }
    if out.is_empty() {
        for w in norm.split_whitespace() {
            out.push(w.to_string());
        }
    }
    out
}

fn join_runs_text(val: &serde_json::Value) -> String {
    if let Some(s) = val["simpleText"].as_str() {
        return s.to_string();
    }
    if let Some(runs) = val["runs"].as_array() {
        let mut out = String::new();
        for r in runs {
            if let Some(t) = r["text"].as_str() {
                out.push_str(t);
            }
        }
        return out;
    }
    String::new()
}

fn collect_ytm_song_candidates(val: &serde_json::Value, out: &mut Vec<YtCandidate>) {
    if out.len() >= 10 {
        return;
    }
    match val {
        serde_json::Value::Object(map) => {
            if let Some(item) = map.get("musicResponsiveListItemRenderer") {
                if let Some(vid) = item["playlistItemData"]["videoId"].as_str() {
                    if vid.len() == 11 {
                        let cols = item["flexColumns"].as_array();
                        let title = cols
                            .and_then(|c| c.first())
                            .map(|c| {
                                join_runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"])
                            })
                            .unwrap_or_default();
                        let meta_col = cols
                            .and_then(|c| c.get(1))
                            .map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"]);
                        let mut channel_parts = Vec::new();
                        let mut duration_sec = None;
                        if let Some(runs) = meta_col.and_then(|m| m["runs"].as_array()) {
                            for r in runs {
                                let txt = r["text"].as_str().unwrap_or_default().trim();
                                if txt.is_empty() || txt == "•" || txt == "·" {
                                    continue;
                                }
                                if let Some(d) = parse_duration_text(txt) {
                                    duration_sec = Some(d);
                                } else {
                                    channel_parts.push(txt.to_string());
                                }
                            }
                        }
                        out.push(YtCandidate {
                            video_id: vid.to_string(),
                            title,
                            channel: channel_parts.join(" "),
                            duration_sec,
                            is_ytm_song: true,
                        });
                        if out.len() >= 10 {
                            return;
                        }
                    }
                }
            }
            for v in map.values() {
                collect_ytm_song_candidates(v, out);
                if out.len() >= 10 {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_ytm_song_candidates(item, out);
                if out.len() >= 10 {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn collect_yt_candidates(val: &serde_json::Value, out: &mut Vec<YtCandidate>) {
    if out.len() >= 12 {
        return;
    }
    match val {
        serde_json::Value::Object(map) => {
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(vid) = vr["videoId"].as_str() {
                    if vid.len() == 11 {
                        let title = join_runs_text(&vr["title"]);
                        let channel = {
                            let c = join_runs_text(&vr["ownerText"]);
                            if c.is_empty() {
                                join_runs_text(&vr["longBylineText"])
                            } else {
                                c
                            }
                        };
                        let dur_raw = join_runs_text(&vr["lengthText"]);
                        let duration_sec = parse_duration_text(&dur_raw);
                        out.push(YtCandidate {
                            video_id: vid.to_string(),
                            title,
                            channel,
                            duration_sec,
                            is_ytm_song: false,
                        });
                        if out.len() >= 12 {
                            return;
                        }
                    }
                }
            }
            for v in map.values() {
                collect_yt_candidates(v, out);
                if out.len() >= 12 {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_yt_candidates(item, out);
                if out.len() >= 12 {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn translit_ru_to_lat(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'а' => out.push('a'),
            'б' => out.push('b'),
            'в' => out.push('v'),
            'г' => out.push('g'),
            'д' => out.push('d'),
            'е' | 'ё' | 'э' => out.push('e'),
            'ж' => out.push_str("zh"),
            'з' => out.push('z'),
            'и' | 'й' | 'ы' => out.push('i'),
            'к' => out.push('k'),
            'л' => out.push('l'),
            'м' => out.push('m'),
            'н' => out.push('n'),
            'о' => out.push('o'),
            'п' => out.push('p'),
            'р' => out.push('r'),
            'с' => out.push('s'),
            'т' => out.push('t'),
            'у' => out.push('u'),
            'ф' => out.push('f'),
            'х' => out.push_str("kh"),
            'ц' => out.push_str("ts"),
            'ч' => out.push_str("ch"),
            'ш' => out.push_str("sh"),
            'щ' => out.push_str("shch"),
            'ю' => out.push_str("yu"),
            'я' => out.push_str("ya"),
            'ь' | 'ъ' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn contains_token_or_translit(haystack_norm: &str, haystack_lat: &str, token: &str) -> bool {
    let short = token.chars().count() <= 2;
    if short {
        let exact = format!(" {token} ");
        if haystack_norm.contains(&exact) {
            return true;
        }
        let tok_lat = translit_ru_to_lat(token);
        return !tok_lat.is_empty() && haystack_lat.contains(&format!(" {tok_lat} "));
    }
    if haystack_norm.contains(token) {
        return true;
    }
    let tok_lat = translit_ru_to_lat(token);
    tok_lat.len() >= 3 && haystack_lat.contains(&tok_lat)
}

/// Строгий скоринг оригинальной версии:
/// - Жёстко ОТБРАСЫВАЕТ кандидата (`Err(reason)`), если нет ключевых слов трека ИЛИ нет имени артиста
/// - `+60` если канал заканчивается на `- Topic`, содержит `VEVO` или совпадает с именем артиста
/// - `+100` если кандидат из официального каталога YouTube Music (Songs) при совпадении трека и артиста
/// - `+40` за совпадение длительности ±5с, `+20` за ±15с, `-100` если разница > 30с
/// - `-90` за каждое «мусорное» слово, если его НЕТ в оригинальном названии трека из Spotify
fn score_candidate(
    cand: &YtCandidate,
    expected_duration_sec: u64,
    artist: &str,
    track_title: &str,
) -> Result<i32, &'static str> {
    let mut score: i32 = 0;

    let Some(dur) = cand.duration_sec else {
        return Err("no_duration_or_live");
    };

    let clean_target_title = crate::lyrics::clean_track_title(track_title);
    let title_tokens = extract_tokens(&clean_target_title);
    let primary_artist = crate::artist::primary_artist_name(artist);
    let primary_artist_tokens = extract_tokens(&primary_artist);
    let all_artist_tokens = extract_tokens(artist);

    let cand_title_norm = format!(" {} ", normalize_text(&cand.title));
    let cand_channel_norm = format!(" {} ", normalize_text(&cand.channel));
    let cand_combined_norm = format!("{cand_title_norm}{cand_channel_norm}");
    let cand_title_lat = format!(" {} ", translit_ru_to_lat(&cand_title_norm));
    let cand_combined_lat = format!(" {} ", translit_ru_to_lat(&cand_combined_norm));

    let query_combined_norm = format!(
        " {} {} ",
        normalize_text(artist),
        normalize_text(track_title)
    );

    // 1. Жёсткая проверка совпадения названия трека
    let mut title_matched = 0usize;
    for tok in &title_tokens {
        if contains_token_or_translit(&cand_title_norm, &cand_title_lat, tok) {
            title_matched += 1;
        }
    }
    if !title_tokens.is_empty() {
        if title_matched == 0 {
            return Err("no_title_match");
        }
        if title_matched == title_tokens.len() {
            score += 140;
            if normalize_text(&cand.title) == normalize_text(&clean_target_title) {
                score += 35;
            }
        } else if title_matched * 2 >= title_tokens.len() {
            score += 75;
        } else {
            return Err("weak_title_match");
        }
    }

    // 2. Жёсткая проверка совпадения основного или любого из исполнителей
    let primary_artist_matched = primary_artist_tokens
        .iter()
        .any(|tok| contains_token_or_translit(&cand_combined_norm, &cand_combined_lat, tok));
    let any_artist_matched = primary_artist_matched
        || all_artist_tokens
            .iter()
            .any(|tok| contains_token_or_translit(&cand_combined_norm, &cand_combined_lat, tok));

    if !all_artist_tokens.is_empty() && !any_artist_matched {
        return Err("no_artist_match");
    }

    let ch_lc = cand.channel.to_lowercase();
    let is_official_channel = ch_lc.ends_with("- topic")
        || ch_lc.contains(" - topic")
        || ch_lc.contains("vevo")
        || primary_artist_tokens
            .first()
            .map(|a| contains_token_or_translit(&cand_channel_norm, &translit_ru_to_lat(&cand_channel_norm), a))
            .unwrap_or(false);

    if is_official_channel && primary_artist_matched {
        score += 60;
    } else if primary_artist_matched {
        score += 45;
    } else if any_artist_matched {
        score += 20;
    }

    // 3. Официальный каталог YouTube Music (Songs)
    if cand.is_ytm_song && title_matched > 0 && any_artist_matched {
        score += 100;
    }

    // 4. Проверка длительности (±5с => +40, ±15с => +20, >30с => -100, Shorts => отсеиваем)
    if expected_duration_sec > 0 {
        if expected_duration_sec >= 90 && dur < 55 {
            return Err("short_teaser");
        }
        let diff = dur.abs_diff(expected_duration_sec);
        if diff <= 5 {
            score += 40;
        } else if diff <= 15 {
            score += 20;
        } else if diff > 30 {
            score -= 100;
        }
    } else if dur < 55 {
        score -= 160;
    }

    // 5. -90 баллов за каждое «мусорное» слово, которого нет в оригинале из Spotify
    let vt_raw = cand.title.to_lowercase().replace('ё', "е");
    const JUNK_WORDS: &[&str] = &[
        "slowed",
        "reverb",
        "sped up",
        "nightcore",
        "remix",
        "ремикс",
        "cover",
        "кавер",
        "karaoke",
        "караоке",
        "instrumental",
        "минус",
        "live",
        "concert",
        "концерт",
        "8d",
        "mashup",
        "мэшап",
        "bass boosted",
        "acoustic",
        "акустик",
        "клип",
        "выступление",
        " ai ",
        " ии ",
        "suno",
        "udio",
        "нейросет",
        "shorts",
        "teaser",
        "тизер",
        "snippet",
        "сниппет",
        "1 hour",
    ];
    for kw in JUNK_WORDS {
        let in_cand = if kw.starts_with(' ') || kw.ends_with(' ') {
            cand_combined_norm.contains(kw)
        } else {
            vt_raw.contains(kw) || cand_combined_norm.contains(kw)
        };
        let in_orig = query_combined_norm.contains(kw);
        if in_cand && !in_orig {
            score -= 90;
        }
    }

    Ok(score)
}

#[derive(Clone, Debug)]
struct EvaluatedCandidate {
    cand: YtCandidate,
    result: Result<i32, &'static str>,
    order: usize,
}

fn evaluate_and_rank_candidates(
    candidates: Vec<YtCandidate>,
    expected_duration_sec: u64,
    artist: &str,
    track_title: &str,
) -> (Vec<String>, Vec<EvaluatedCandidate>) {
    let mut best_by_id: HashMap<String, EvaluatedCandidate> = HashMap::new();

    for (idx, c) in candidates.into_iter().enumerate() {
        let res = score_candidate(&c, expected_duration_sec, artist, track_title);
        let entry = EvaluatedCandidate {
            cand: c.clone(),
            result: res,
            order: idx,
        };
        best_by_id
            .entry(c.video_id)
            .and_modify(|existing| {
                let replace = match (existing.result, res) {
                    (Err(_), Ok(_)) => true,
                    (Ok(old), Ok(new)) => new > old,
                    _ => false,
                };
                if replace {
                    *existing = entry.clone();
                }
            })
            .or_insert(entry);
    }

    let mut evaluated: Vec<EvaluatedCandidate> = best_by_id.into_values().collect();
    evaluated.sort_by(|a, b| match (a.result, b.result) {
        (Ok(sa), Ok(sb)) => sb.cmp(&sa).then_with(|| a.order.cmp(&b.order)),
        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
        (Err(_), Err(_)) => a.order.cmp(&b.order),
    });

    // СТРОГО: возвращаем ТОЛЬКО прошедших фильтр кандидатов (`Ok(sc)` с `sc > -150`)!
    // Отброшенных (`Err` — чужой артист/чужое название) НИКОГДА не подставляем!
    let accepted: Vec<String> = evaluated
        .iter()
        .filter(|e| matches!(e.result, Ok(sc) if sc > -150))
        .take(8)
        .map(|e| e.cand.video_id.clone())
        .collect();

    (accepted, evaluated)
}

#[cfg(test)]
fn rank_candidates(
    candidates: Vec<YtCandidate>,
    expected_duration_sec: u64,
    artist: &str,
    track_title: &str,
) -> Vec<String> {
    evaluate_and_rank_candidates(candidates, expected_duration_sec, artist, track_title).0
}

async fn search_ytm_songs(query: &str) -> Vec<YtCandidate> {
    let body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20250101.01.00",
                "hl": "ru",
                "gl": "RU"
            }
        },
        "query": query,
        "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"
    });
    let req = http_client()
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(USER_AGENT, WEB_UA)
        .header(ORIGIN, "https://music.youtube.com")
        .header(CONTENT_TYPE, "application/json")
        .json(&body)
        .send();
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(5), req).await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let mut cands = Vec::new();
    collect_ytm_song_candidates(&json, &mut cands);
    cands
}

async fn search_youtube_candidates(query: &str) -> Vec<YtCandidate> {
    let search_body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250101.00.00",
                "hl": "ru",
                "gl": "RU"
            }
        },
        "query": query
    });
    let req = http_client()
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(USER_AGENT, WEB_UA)
        .header(CONTENT_TYPE, "application/json")
        .json(&search_body)
        .send();
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(5), req).await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let mut cands = Vec::new();
    collect_yt_candidates(&json, &mut cands);
    cands
}

async fn search_piped_candidates(base: &str, query: &str) -> Vec<YtCandidate> {
    let url = format!(
        "{base}/search?q={}&filter=music_songs",
        urlencoding::encode(query)
    );
    let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(3), http_client().get(&url).send()).await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(items) = json["items"].as_array() {
        for it in items.iter().take(6) {
            let vid = it["url"]
                .as_str()
                .and_then(|u| u.split("v=").nth(1))
                .map(|s| s.chars().take(11).collect::<String>())
                .unwrap_or_default();
            if vid.len() != 11 {
                continue;
            }
            let dur = it["duration"].as_i64().filter(|&d| d > 0).map(|d| d as u64);
            out.push(YtCandidate {
                video_id: vid,
                title: it["title"].as_str().unwrap_or_default().to_string(),
                channel: it["uploaderName"].as_str().unwrap_or_default().to_string(),
                duration_sec: dur,
                is_ytm_song: true,
            });
        }
    }
    if !out.is_empty() {
        *fastest_mirror().write().await = Some(base.to_string());
    }
    out
}

/// Быстрый многопоточный резолвер (JoinSet + строгий кэш по track_id + подробный eprintln! лог + жёсткая фильтрация оригиналов).
pub async fn resolve_audio_url(
    track_id: &str,
    artist: &str,
    title: &str,
    duration_ms: u64,
) -> Result<Vec<String>, String> {
    let expected_duration_sec = duration_ms / 1000;
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = crate::lyrics::clean_track_title(title);

    // Кэш привязан СТРОГО к track_id (Spotify/Deezer ID), никогда к голому названию!
    let clean_id = track_id.trim();
    let cache_key = if !clean_id.is_empty() {
        Some(format!("track_id:{clean_id}"))
    } else {
        None
    };

    if let Some(ref key) = cache_key {
        if let Some((cached_ids, ts)) = resolve_cache().read().await.get(key).cloned() {
            if ts.elapsed() < RESOLVE_TTL && !cached_ids.is_empty() {
                eprintln!(
                    "[SpotiRust][YT] CACHE HIT track_id=\"{clean_id}\" | \"{artist} - {title}\" ({duration_ms}ms) -> selected={} (total={})",
                    cached_ids[0],
                    cached_ids.len()
                );
                return Ok(cached_ids);
            }
        }
    }

    let ytm_q = format!("{primary_artist} {clean_title}");
    let yt_q = format!("{primary_artist} - {clean_title}");
    let yt_audio_q = format!("{primary_artist} {clean_title} audio");
    let piped_base = fastest_mirror()
        .read()
        .await
        .clone()
        .filter(|m| m.contains("piped"))
        .unwrap_or_else(|| PIPED_INSTANCES[0].to_string());

    eprintln!(
        "[SpotiRust][YT] RESOLVE track_id=\"{clean_id}\" | \"{artist} - {title}\" ({duration_ms}ms) | queries: ytm=\"{ytm_q}\", yt=\"{yt_q}\""
    );

    // Параллельная гонка 4 источников с жёстким общим лимитом 6 сек
    let mut set = JoinSet::new();
    {
        let q = ytm_q.clone();
        set.spawn(async move { search_ytm_songs(&q).await });
    }
    {
        let q = yt_q.clone();
        set.spawn(async move { search_youtube_candidates(&q).await });
    }
    {
        let q = yt_audio_q.clone();
        set.spawn(async move { search_youtube_candidates(&q).await });
    }
    {
        let q = ytm_q.clone();
        let b = piped_base.clone();
        set.spawn(async move { search_piped_candidates(&b, &q).await });
    }

    let mut all_cands = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, set.join_next()).await {
            Ok(Some(Ok(batch))) => {
                all_cands.extend(batch);
                if all_cands.len() >= 10 && all_cands.iter().any(|c| c.is_ytm_song) {
                    set.abort_all();
                    break;
                }
            }
            Ok(Some(Err(_))) => {}
            Ok(None) | Err(_) => {
                set.abort_all();
                break;
            }
        }
    }

    let (mut ranked, mut evaluated) =
        evaluate_and_rank_candidates(all_cands, expected_duration_sec, artist, title);

    // Умный фолбэк: очищаем пунктуацию/скобки и ищем на обычном YouTube без фильтра music_songs
    if ranked.is_empty() {
        let clean_q = format!(
            "{} {}",
            normalize_text(&primary_artist),
            normalize_text(&clean_title)
        );
        eprintln!("[SpotiRust][YT] FALLBACK query=\"{clean_q}\"");
        let fb_cands = search_youtube_candidates(&clean_q).await;
        let (fb_ranked, fb_eval) =
            evaluate_and_rank_candidates(fb_cands, expected_duration_sec, artist, title);
        ranked = fb_ranked;
        if !fb_eval.is_empty() {
            evaluated = fb_eval;
        }
    }

    // Логируем топ-5 кандидатов (название, канал, длительность, баллы/причина отсева)
    for (idx, ev) in evaluated.iter().take(5).enumerate() {
        let dur_s = ev
            .cand
            .duration_sec
            .map(|d| format!("{d}s"))
            .unwrap_or_else(|| "LIVE".into());
        let score_str = match ev.result {
            Ok(sc) => format!("score={sc}"),
            Err(why) => format!("REJECTED({why})"),
        };
        eprintln!(
            "[SpotiRust][YT]   #{} {} | {} | {} | ch=\"{}\" | title=\"{}\"",
            idx + 1,
            ev.cand.video_id,
            dur_s,
            score_str,
            ev.cand.channel,
            ev.cand.title
        );
    }

    if ranked.is_empty() {
        eprintln!(
            "[SpotiRust][YT] SELECTED=NONE for track_id=\"{clean_id}\" (\"{artist} - {title}\")"
        );
        return Err(format!(
            "Точный оригинал «{artist} — {title}» не найден на YouTube Music."
        ));
    }

    eprintln!(
        "[SpotiRust][YT] SELECTED video_id={} (fallbacks={:?})",
        ranked[0],
        &ranked[1..]
    );

    if let Some(key) = cache_key {
        resolve_cache()
            .write()
            .await
            .insert(key, (ranked.clone(), Instant::now()));
    }
    Ok(ranked)
}

#[cfg(test)]
mod tests {
    use super::{
        collect_yt_candidates, parse_duration_text, rank_candidates, score_candidate, YtCandidate,
    };

    #[test]
    fn parses_youtube_duration_strings() {
        assert_eq!(parse_duration_text("3:42"), Some(222));
        assert_eq!(parse_duration_text("0:35"), Some(35));
        assert_eq!(parse_duration_text("1:02:15"), Some(3735));
        assert_eq!(parse_duration_text("LIVE"), None);
        assert_eq!(parse_duration_text(""), None);
    }

    #[test]
    fn prefers_official_ytm_song_and_penalizes_non_originals() {
        let cands = vec![
            YtCandidate {
                video_id: "slow1111111".into(),
                title: "Забытый бала (slowed + reverb)".into(),
                channel: "Chill Vibes".into(),
                duration_sec: Some(265),
                is_ytm_song: false,
            },
            YtCandidate {
                video_id: "ai222222222".into(),
                title: "Забытый бала (AI Cover Suno)".into(),
                channel: "Neural Music - Topic".into(),
                duration_sec: Some(222),
                is_ytm_song: false,
            },
            YtCandidate {
                video_id: "wrong333333".into(),
                title: "Доза".into(),
                channel: "22 Герца".into(),
                duration_sec: Some(129),
                is_ytm_song: true,
            },
            YtCandidate {
                video_id: "tfRddjhml5U".into(),
                title: "Забытый бала".into(),
                channel: "Santiz - Topic".into(),
                duration_sec: Some(223),
                is_ytm_song: true,
            },
        ];
        let ranked = rank_candidates(cands, 222, "Santiz", "Забытый бала");
        assert_eq!(ranked.first().map(String::as_str), Some("tfRddjhml5U"));
        assert!(!ranked.contains(&"wrong333333".to_string()));
    }

    #[test]
    fn keeps_acoustic_or_remix_when_present_in_original_spotify_title() {
        let acoustic_cand = YtCandidate {
            video_id: "acou1111111".into(),
            title: "Song Name (Acoustic)".into(),
            channel: "Artist - Topic".into(),
            duration_sec: Some(200),
            is_ytm_song: true,
        };
        let sc_orig_acoustic =
            score_candidate(&acoustic_cand, 200, "Artist", "Song Name (Acoustic)").unwrap();
        let sc_orig_studio = score_candidate(&acoustic_cand, 200, "Artist", "Song Name").unwrap();
        assert!(sc_orig_acoustic > sc_orig_studio + 70);
    }

    #[test]
    fn strictly_rejects_unrelated_artist_even_if_first_result() {
        let cands = vec![
            YtCandidate {
                video_id: "other111111".into(),
                title: "Лирика".into(),
                channel: "Совершенно Другой Артист - Topic".into(),
                duration_sec: Some(173),
                is_ytm_song: true,
            },
            YtCandidate {
                video_id: "wrong222222".into(),
                title: "Другая песня".into(),
                channel: "Вектор А - Topic".into(),
                duration_sec: Some(173),
                is_ytm_song: true,
            },
        ];
        // Ни один не совпадает по ОБА критерия (артист + название) => должен вернуть пусто!
        let ranked = rank_candidates(cands, 173, "Вектор А", "Лирика");
        assert!(ranked.is_empty());
    }

    #[test]
    fn collects_candidates_with_duration_from_youtubei_json() {
        let sample = serde_json::json!({
            "contents": [
                {
                    "videoRenderer": {
                        "videoId": "1QVd3MnXJH8",
                        "title": { "runs": [{ "text": "Untouchable" }] },
                        "ownerText": { "runs": [{ "text": "Miyagi - Topic" }] },
                        "lengthText": { "simpleText": "3:33" }
                    }
                }
            ]
        });
        let mut out = Vec::new();
        collect_yt_candidates(&sample, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].video_id, "1QVd3MnXJH8");
        assert_eq!(out[0].duration_sec, Some(213));
        assert_eq!(out[0].channel, "Miyagi - Topic");
    }

    #[tokio::test]
    #[ignore]
    async fn live_resolves_russian_and_western_originals_with_cache() {
        for (tid, art, title, dur) in [
            ("sp:santiz1", "Santiz", "Забытый бала", 222u64),
            ("sp:yasmi1", "YASMI", "Давай заново 2", 145u64),
            ("sp:weeknd1", "The Weeknd", "Blinding Lights", 200u64),
        ] {
            let t0 = std::time::Instant::now();
            let ids = super::resolve_audio_url(tid, art, title, dur * 1000)
                .await
                .expect("track must resolve");
            let ms = t0.elapsed().as_millis();
            assert!(!ids.is_empty());

            let t1 = std::time::Instant::now();
            let ids_cached = super::resolve_audio_url(tid, art, title, dur * 1000)
                .await
                .expect("cached track must resolve");
            let cached_ms = t1.elapsed().as_millis();
            assert_eq!(ids, ids_cached);
            assert!(cached_ms < 50);
            println!(
                "LIVE TRACK OK: {} - {} -> {} (total={}, first={}ms, cached={}ms)",
                art,
                title,
                ids[0],
                ids.len(),
                ms,
                cached_ms
            );
        }
    }
}
