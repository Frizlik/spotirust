use crate::auth::WEB_UA;
use reqwest::header::{CONTENT_TYPE, ORIGIN, USER_AGENT};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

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

  let loadWatchdog = null;
  let wantPlaying = false;
  let lastGoodTime = 0;
  let stallTicks = 0;
  let stallNudged = false;
  let lastReportedTime = -1;

  function emit(payload) {
    try { window.parent.postMessage(Object.assign({ type: 'spDeck' }, payload), '*'); } catch (_) {}
  }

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
      if (deckIdx !== active || !wantPlaying) return;
      const p = players[deckIdx];
      const st = safeCall(p, 'getPlayerState');
      if (st !== 1) {
        tryNextCandidate(deckIdx, startSec || 0, 199);
      }
    }, 7500);
  }

  function tryNextCandidate(deckIdx, resumeSec, errCode) {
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
      wantPlaying = false;
      emit({ event: 'error', code: errCode || 0 });
    } else {
      nextReady = false;
    }
    return false;
  }

  function applyPreload(ids) {
    if (!ids || !ids.length) return;
    const othIdx = 1 - active;
    const oth = players[othIdx];
    if (!oth || !readyFlags[othIdx]) {
      pendingNextIds = ids;
      return;
    }
    deckCandidates[othIdx] = ids.slice();
    deckCandIdx[othIdx] = 0;
    try {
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
    try { if (cur) { cur.pauseVideo(); cur.setVolume(0); } } catch (_) {}
    active = 1 - active;
    lastGoodTime = 0;
    stallTicks = 0;
    stallNudged = false;
    try { if (nxt) nxt.setVolume(masterVol); } catch (_) {}
    if (pendingNextIds) {
      const ids = pendingNextIds;
      pendingNextIds = null;
      applyPreload(ids);
    }
  }

  function loadOnDeck(deckIdx, ids, startPlaying) {
    if (!ids || !ids.length) {
      emit({ event: 'error', message: 'Не найдено доступное видео на YouTube.' });
      return;
    }
    const p = players[deckIdx];
    if (!p || !readyFlags[deckIdx]) {
      if (startPlaying) pendingPlayIds = ids;
      else pendingNextIds = ids;
      return;
    }
    deckCandidates[deckIdx] = ids.slice();
    deckCandIdx[deckIdx] = 0;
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

  function playNow(ids) {
    clearWatchdog();
    clearFade();
    nextReady = false;
    pendingNextIds = null;
    const oth = players[1 - active];
    try { if (oth) { oth.pauseVideo(); oth.setVolume(0); } } catch (_) {}
    loadOnDeck(active, ids, true);
  }

  function startCrossfade() {
    if (fading || !nextReady) return;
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
    tryNextCandidate(deckIdx, deckIdx === active ? lastGoodTime : 0, ev ? ev.data : 0);
  }

  function onPlayerStateChange(deckIdx, ev) {
    if (deckIdx !== active) return;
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
                const ids = pendingPlayIds;
                pendingPlayIds = null;
                playNow(ids);
              }
              if (pendingNextIds) {
                const nids = pendingNextIds;
                pendingNextIds = null;
                applyPreload(nids);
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
        if (stallTicks === 32 && !stallNudged) {
          stallNudged = true;
          try {
            p.seekTo(lastGoodTime + 0.4, true);
            p.playVideo();
          } catch (_) {}
        } else if (stallTicks >= 64) {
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
      case 'playNow':
        playNow(d.ids);
        break;
      case 'preloadNext':
        if (fading) pendingNextIds = d.ids;
        else applyPreload(d.ids);
        break;
      case 'toggle': {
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
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn player_server_port() -> &'static Mutex<Option<u16>> {
    static PORT: OnceLock<Mutex<Option<u16>>> = OnceLock::new();
    PORT.get_or_init(|| Mutex::new(None))
}

async fn handle_player_http(mut socket: TcpStream) {
    let mut buf = [0u8; 2048];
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
    } else {
        let _ = socket
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
    }
}

/// Поднимает локальный HTTP-сервер на 127.0.0.1 и отдаёт URL официального YouTube IFrame-плеера.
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
    /// Истинно, если кандидат пришёл из официального каталога YouTube Music (фильтр «Песни»)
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
    // Если все слова короткие (например "Я" или "X"), оставляем их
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
                            .map(|c| join_runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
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
    if out.len() >= 14 {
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
                        if out.len() >= 14 {
                            return;
                        }
                    }
                }
            }
            for v in map.values() {
                collect_yt_candidates(v, out);
                if out.len() >= 14 {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_yt_candidates(item, out);
                if out.len() >= 14 {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn score_candidate(
    cand: &YtCandidate,
    expected_duration_sec: u64,
    artist: &str,
    track_title: &str,
) -> i32 {
    let mut score: i32 = 0;

    // Пропускаем прямые эфиры / ролики без длительности
    let Some(dur) = cand.duration_sec else {
        return -600;
    };

    let clean_target_title = crate::lyrics::clean_track_title(track_title);
    let title_tokens = extract_tokens(&clean_target_title);
    let artist_tokens = extract_tokens(artist);

    let cand_title_norm = format!(" {} ", normalize_text(&cand.title));
    let cand_channel_norm = format!(" {} ", normalize_text(&cand.channel));
    let cand_combined_norm = format!("{cand_title_norm}{cand_channel_norm}");
    let query_combined_norm = format!(
        " {} {} ",
        normalize_text(artist),
        normalize_text(track_title)
    );

    // 1. Жёсткая проверка совпадения названия трека (отсекает чужие треки из рекомендаций!)
    let mut title_matched = 0usize;
    for tok in &title_tokens {
        if cand_title_norm.contains(tok) {
            title_matched += 1;
        }
    }
    if !title_tokens.is_empty() {
        if title_matched == title_tokens.len() {
            score += 200;
        } else if title_matched * 2 >= title_tokens.len() {
            score += 95;
        } else if title_matched == 0 {
            return -550;
        } else {
            score -= 120;
        }
    }

    // 2. Проверка совпадения исполнителя
    let mut artist_matched = 0usize;
    for tok in &artist_tokens {
        if cand_combined_norm.contains(tok) {
            artist_matched += 1;
        }
    }
    if !artist_tokens.is_empty() {
        if artist_matched > 0 {
            score += 130;
            if cand_channel_norm.contains(&artist_tokens[0]) {
                score += 45;
            }
        } else {
            score -= 160;
        }
    }

    // 3. Официальный студийный трек из YouTube Music (Songs) имеет главный приоритет
    if cand.is_ytm_song {
        score += 150;
    }

    // 4. Проверка длительности (отсекаем Shorts, обрезки, часовые лупы)
    if expected_duration_sec >= 90 {
        if dur < 60 {
            return -500;
        }
        let min_ok = (expected_duration_sec * 65) / 100;
        let max_ok = (expected_duration_sec * 185) / 100;
        if dur < min_ok {
            score -= 240;
        } else if dur > max_ok {
            score -= 160;
        } else {
            let diff = dur.abs_diff(expected_duration_sec);
            if diff <= 5 {
                score += 130;
            } else if diff <= 15 {
                score += 90;
            } else if diff <= 30 {
                score += 45;
            }
        }
    } else if expected_duration_sec > 0 {
        let diff = dur.abs_diff(expected_duration_sec);
        if diff <= 15 {
            score += 90;
        } else if dur > expected_duration_sec * 3 {
            score -= 120;
        }
    } else if dur < 55 {
        score -= 180;
    }

    // 5. Жёсткий фильтр против ИИ-треков, каверов, ремиксов и фейков
    let vt_raw = cand.title.to_lowercase().replace('ё', "е");
    const AI_AND_FAKE_TOKENS: &[&str] = &[
        " ai ",
        " ии ",
        "suno",
        "udio",
        "нейросет",
        "искусственн",
        "ai cover",
        "ai version",
        "cover",
        "кавер",
        "remix",
        "ремикс",
        "parody",
        "пародия",
        "mashup",
        "мешап",
        "мэшап",
        "slowed",
        "sped up",
        "nightcore",
        "8d",
        "karaoke",
        "караоке",
        "instrumental",
        "минус",
        "type beat",
        "бит в стиле",
        "reaction",
        "реакция",
        "shorts",
        "teaser",
        "тизер",
        "snippet",
        "сниппет",
        "preview",
        "отрывок",
        "1 hour",
        "10 hours",
    ];
    for kw in AI_AND_FAKE_TOKENS {
        let in_cand = cand_combined_norm.contains(kw) || vt_raw.contains(kw.trim());
        let in_query = query_combined_norm.contains(kw) || query_combined_norm.contains(kw.trim());
        if in_cand && !in_query {
            score -= 320;
        }
    }
    if (vt_raw.contains("live") || vt_raw.contains("концерт"))
        && !query_combined_norm.contains("live")
        && !query_combined_norm.contains("концерт")
    {
        score -= 60;
    }

    score
}

fn rank_candidates(
    candidates: Vec<YtCandidate>,
    expected_duration_sec: u64,
    artist: &str,
    track_title: &str,
) -> Vec<String> {
    let mut best_by_id: HashMap<String, i32> = HashMap::new();
    let mut order_idx: HashMap<String, usize> = HashMap::new();

    for (idx, c) in candidates.into_iter().enumerate() {
        let sc = score_candidate(&c, expected_duration_sec, artist, track_title);
        order_idx.entry(c.video_id.clone()).or_insert(idx);
        best_by_id
            .entry(c.video_id)
            .and_modify(|e| {
                if sc > *e {
                    *e = sc;
                }
            })
            .or_insert(sc);
    }

    let mut ranked: Vec<(String, i32, usize)> = best_by_id
        .into_iter()
        .map(|(id, sc)| {
            let ord = order_idx.get(&id).copied().unwrap_or(usize::MAX);
            (id, sc, ord)
        })
        .collect();

    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));

    // Оставляем только реально совпавшие треки (отсекаем AI-фейки и чужие песни!)
    let good: Vec<String> = ranked
        .iter()
        .filter(|(_, sc, _)| *sc >= 0)
        .take(6)
        .map(|(id, _, _)| id.clone())
        .collect();

    if !good.is_empty() {
        good
    } else {
        ranked
            .into_iter()
            .filter(|(_, sc, _)| *sc > -350)
            .take(4)
            .map(|(id, _, _)| id)
            .collect()
    }
}

async fn search_ytm_songs(query: &str) -> Vec<YtCandidate> {
    let client = http_client();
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
        // Фильтр YouTube Music: только официальные «Песни» (Songs)
        "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"
    });

    let Ok(resp) = client
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(USER_AGENT, WEB_UA)
        .header(ORIGIN, "https://music.youtube.com")
        .header(CONTENT_TYPE, "application/json")
        .json(&body)
        .send()
        .await
    else {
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
    let client = http_client();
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

    let Ok(resp) = client
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(USER_AGENT, WEB_UA)
        .header(CONTENT_TYPE, "application/json")
        .json(&search_body)
        .send()
        .await
    else {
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

/// Находит официальный студийный трек через YouTube Music (Songs) + чистый резерв на YouTube,
/// со строгой проверкой совпадения названия/исполнителя и фильтрацией AI-фейков/каверов/Shorts.
pub async fn resolve_video_ids(
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Result<Vec<String>, String> {
    let primary_artist = crate::artist::primary_artist_name(artist);
    let clean_title = crate::lyrics::clean_track_title(title);

    let ytm_query = format!("{primary_artist} {clean_title}");
    let yt_query = format!("{primary_artist} - {clean_title}");

    let (mut cands, yt_cands) = tokio::join!(
        search_ytm_songs(&ytm_query),
        search_youtube_candidates(&yt_query)
    );
    cands.extend(yt_cands);

    let mut ranked = rank_candidates(cands, expected_duration_sec, artist, title);

    // Если точных совпадений не нашлось — пробуем полную строку artist + title на обычном YouTube
    if ranked.is_empty() {
        let fallback_q = format!("{artist} {title}");
        let fb_cands = search_youtube_candidates(&fallback_q).await;
        ranked = rank_candidates(fb_cands, expected_duration_sec, artist, title);
    }

    if ranked.is_empty() {
        return Err(
            "Не удалось найти оригинальный трек на YouTube Music — проверь VPN или попробуй другой трек."
                .into(),
        );
    }
    Ok(ranked)
}

#[cfg(test)]
mod tests {
    use super::{collect_yt_candidates, parse_duration_text, rank_candidates, YtCandidate};

    #[test]
    fn parses_youtube_duration_strings() {
        assert_eq!(parse_duration_text("3:42"), Some(222));
        assert_eq!(parse_duration_text("0:35"), Some(35));
        assert_eq!(parse_duration_text("1:02:15"), Some(3735));
        assert_eq!(parse_duration_text("LIVE"), None);
        assert_eq!(parse_duration_text(""), None);
    }

    #[test]
    fn prefers_official_ytm_song_and_rejects_ai_covers_and_wrong_tracks() {
        let cands = vec![
            YtCandidate {
                video_id: "ai111111111".into(),
                title: "Забытый бала (AI Cover Suno)".into(),
                channel: "Neural Music - Topic".into(),
                duration_sec: Some(222),
                is_ytm_song: false,
            },
            YtCandidate {
                video_id: "wrong222222".into(),
                title: "Доза".into(),
                channel: "22 Герца".into(),
                duration_sec: Some(129),
                is_ytm_song: true,
            },
            YtCandidate {
                video_id: "short333333".into(),
                title: "Santiz - Забытый бала #shorts".into(),
                channel: "Clips".into(),
                duration_sec: Some(34),
                is_ytm_song: false,
            },
            YtCandidate {
                video_id: "tfRddjhml5U".into(),
                title: "Забытый бала".into(),
                channel: "Santiz 52 Герца".into(),
                duration_sec: Some(223),
                is_ytm_song: true,
            },
        ];
        let ranked = rank_candidates(cands, 222, "Santiz", "Забытый бала");
        assert_eq!(ranked, vec!["tfRddjhml5U"]);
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
}
