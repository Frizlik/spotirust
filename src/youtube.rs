use crate::auth::WEB_UA;
use reqwest::header::{CONTENT_TYPE, USER_AGENT};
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
  let fading = false;
  let fadeTimer = null;
  let outRatio = 1;
  let inRatio = 0;
  let nextReady = false;
  let pendingNextIds = null;
  let deckCandidates = [[], []];
  let deckCandIdx = [0, 0];
  let pendingPlayIds = null;

  // Watchdog & stall recovery state for active deck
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
      // If still unstarted (-1), cued (5), or stuck buffering (3) with 0 progress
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
      if (nextReady && players[1 - active] && readyFlags[1 - active]) {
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

    // Detect mid-track buffering stall (state 3 or playing with frozen clock)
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
          // 8 seconds stalled -> nudge seek slightly forward to force fresh buffer segment
          stallNudged = true;
          try {
            p.seekTo(lastGoodTime + 0.4, true);
            p.playVideo();
          } catch (_) {}
        } else if (stallTicks >= 64) {
          // 16 seconds stalled -> switch to next YouTube candidate at current timestamp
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

fn collect_yt_candidates(val: &serde_json::Value, out: &mut Vec<YtCandidate>) {
    if out.len() >= 18 {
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
                        });
                        if out.len() >= 18 {
                            return;
                        }
                    }
                }
            }
            for v in map.values() {
                collect_yt_candidates(v, out);
                if out.len() >= 18 {
                    return;
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_yt_candidates(item, out);
                if out.len() >= 18 {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn score_candidate(cand: &YtCandidate, expected_duration_sec: u64, title_lc: &str) -> i32 {
    let mut score: i32 = 0;
    let vt = cand.title.to_lowercase();
    let ch = cand.channel.to_lowercase();

    // Пропускаем прямые эфиры / ролики без длительности
    let Some(dur) = cand.duration_sec else {
        return -500;
    };

    if expected_duration_sec >= 90 {
        if dur < 60 {
            // Почти наверняка Shorts / тизер / отрывок
            return -400;
        }
        let min_ok = (expected_duration_sec * 65) / 100;
        let max_ok = (expected_duration_sec * 185) / 100;
        if dur < min_ok {
            score -= 220;
        } else if dur > max_ok {
            score -= 140;
        } else {
            let diff = dur.abs_diff(expected_duration_sec);
            if diff <= 5 {
                score += 140;
            } else if diff <= 15 {
                score += 100;
            } else if diff <= 30 {
                score += 55;
            } else if diff <= 60 {
                score += 15;
            }
        }
    } else if expected_duration_sec > 0 {
        let diff = dur.abs_diff(expected_duration_sec);
        if diff <= 15 {
            score += 90;
        } else if dur > expected_duration_sec * 3 {
            score -= 100;
        }
    } else if dur < 55 {
        // Длительность трека неизвестна — всё равно избегаем Shorts
        score -= 150;
    }

    // Приоритет официальным полноразмерным аудио и Topic-каналам
    if ch.ends_with("- topic") || ch.contains(" - topic") {
        score += 95;
    }
    if vt.contains("official audio") || vt.contains("provided to youtube") {
        score += 55;
    } else if vt.contains("audio") || vt.contains("аудио") {
        score += 30;
    }
    if vt.contains("lyrics") || vt.contains("текст") || vt.contains("lyric video") {
        score += 25;
    }

    // Штраф за обрезанные/изменённые версии (если этого слова нет в названии самого трека)
    const BAD_KEYWORDS: &[&str] = &[
        "#shorts",
        "shorts",
        "teaser",
        "тизер",
        "snippet",
        "сниппет",
        "preview",
        "отрывок",
        "trailer",
        "reaction",
        "реакция",
        "karaoke",
        "караоке",
        "instrumental",
        "минус",
        "slowed",
        "sped up",
        "nightcore",
        "1 hour",
        "cover",
        "кавер",
    ];
    for kw in BAD_KEYWORDS {
        if vt.contains(kw) && !title_lc.contains(kw) {
            score -= 140;
        }
    }
    if (vt.contains("live") || vt.contains("концерт"))
        && !title_lc.contains("live")
        && !title_lc.contains("концерт")
    {
        score -= 45;
    }

    score
}

fn rank_candidates(
    candidates: Vec<YtCandidate>,
    expected_duration_sec: u64,
    track_title: &str,
) -> Vec<String> {
    let title_lc = track_title.to_lowercase();
    let mut best_by_id: HashMap<String, i32> = HashMap::new();
    let mut order_idx: HashMap<String, usize> = HashMap::new();

    for (idx, c) in candidates.into_iter().enumerate() {
        let sc = score_candidate(&c, expected_duration_sec, &title_lc);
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

    // Отбрасываем совсем мусорные (livestream / Shorts), если есть нормальные кандидаты
    let good: Vec<String> = ranked
        .iter()
        .filter(|(_, sc, _)| *sc > -250)
        .take(8)
        .map(|(id, _, _)| id.clone())
        .collect();

    if !good.is_empty() {
        good
    } else {
        ranked.into_iter().take(6).map(|(id, _, _)| id).collect()
    }
}

async fn search_youtube_candidates(query: &str) -> Vec<YtCandidate> {
    let client = http_client();
    let search_body = serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20250101.00.00",
                "hl": "en",
                "gl": "US"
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

/// Находит до 8 лучших полноразмерных кандидатов videoId на YouTube с проверкой длительности
/// (отсеивает Shorts/тизеры/обрезки, ставит первыми Topic и Official Audio).
pub async fn resolve_video_ids(
    artist: &str,
    title: &str,
    expected_duration_sec: u64,
) -> Result<Vec<String>, String> {
    let primary_artist = artist.split(',').next().unwrap_or(artist).trim();
    let q1 = format!("{primary_artist} - {title} official audio");
    let q2 = format!("{primary_artist} {title} topic");

    let (mut cands, cands2) = tokio::join!(
        search_youtube_candidates(&q1),
        search_youtube_candidates(&q2)
    );
    cands.extend(cands2);

    if cands.len() < 4 {
        let q3 = format!("{primary_artist} {title}");
        cands.extend(search_youtube_candidates(&q3).await);
    }

    let ranked = rank_candidates(cands, expected_duration_sec, title);
    if ranked.is_empty() {
        return Err(
            "Не удалось найти трек на YouTube — проверь, что VPN включён и открывает youtube.com."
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
    fn prefers_full_duration_topic_over_short_teaser() {
        let cands = vec![
            YtCandidate {
                video_id: "short111111".into(),
                title: "Track Name (Official Teaser) #shorts".into(),
                channel: "Random Channel".into(),
                duration_sec: Some(34),
            },
            YtCandidate {
                video_id: "full2222222".into(),
                title: "Track Name".into(),
                channel: "Artist - Topic".into(),
                duration_sec: Some(214),
            },
            YtCandidate {
                video_id: "slowed33333".into(),
                title: "Track Name (slowed + reverb)".into(),
                channel: "Vibes".into(),
                duration_sec: Some(245),
            },
        ];
        let ranked = rank_candidates(cands, 212, "Track Name");
        assert_eq!(ranked.first().map(String::as_str), Some("full2222222"));
        assert!(!ranked.contains(&"short111111".to_string()));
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
