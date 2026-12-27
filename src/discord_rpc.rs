//! Discord Rich Presence integration (desktop only; clean no-op stubs on Android).

/// Metadata snapshot describing the currently playing or paused track for Discord RPC.
#[derive(Clone, Debug)]
pub struct RpcTrackInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover_url: String,
    pub duration_sec: u64,
    pub elapsed_sec: u64,
    pub is_playing: bool,
}

/// Initializes the Discord Rich Presence worker with the given enabled flag.
/// Safe to call multiple times; subsequent calls update the enabled state.
pub fn init(enabled: bool) {
    imp::init(enabled);
}

/// Enables or disables Discord Rich Presence.
/// When disabled, clears any active presence and closes the IPC connection cleanly.
pub fn set_enabled(enabled: bool) {
    imp::set_enabled(enabled);
}

/// Publishes or refreshes the active track in Discord Rich Presence.
pub fn update_track(info: RpcTrackInfo) {
    imp::update_track(info);
}

/// Clears the active Discord Rich Presence without shutting down the worker.
pub fn clear() {
    imp::clear();
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod imp {
    use std::sync::{mpsc, OnceLock};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};

    use super::RpcTrackInfo;

    const DISCORD_APP_ID: &str = "1346582722950037565";
    const RETRY_INTERVAL: Duration = Duration::from_secs(15);

    enum RpcMsg {
        SetEnabled(bool),
        UpdateTrack(RpcTrackInfo),
        Clear,
    }

    static RPC_TX: OnceLock<mpsc::Sender<RpcMsg>> = OnceLock::new();

    fn spawn_worker(initial_enabled: bool) -> mpsc::Sender<RpcMsg> {
        let (tx, rx) = mpsc::channel::<RpcMsg>();
        let _ = std::thread::Builder::new()
            .name("spotirust-discord-rpc".to_string())
            .spawn(move || worker_loop(rx, initial_enabled));
        tx
    }

    fn get_or_spawn(initial_enabled: bool) -> &'static mpsc::Sender<RpcMsg> {
        RPC_TX.get_or_init(|| spawn_worker(initial_enabled))
    }

    pub fn init(enabled: bool) {
        let mut already_started = true;
        let tx = RPC_TX.get_or_init(|| {
            already_started = false;
            spawn_worker(enabled)
        });
        if already_started {
            let _ = tx.send(RpcMsg::SetEnabled(enabled));
        }
    }

    pub fn set_enabled(enabled: bool) {
        let _ = get_or_spawn(enabled).send(RpcMsg::SetEnabled(enabled));
    }

    pub fn update_track(info: RpcTrackInfo) {
        let _ = get_or_spawn(false).send(RpcMsg::UpdateTrack(info));
    }

    pub fn clear() {
        if let Some(tx) = RPC_TX.get() {
            let _ = tx.send(RpcMsg::Clear);
        }
    }

    struct RpcWorker {
        enabled: bool,
        client: Option<DiscordIpcClient>,
        last_connect_attempt: Option<Instant>,
        last_track: Option<RpcTrackInfo>,
    }

    impl RpcWorker {
        fn new(enabled: bool) -> Self {
            Self {
                enabled,
                client: None,
                last_connect_attempt: None,
                last_track: None,
            }
        }

        fn disconnect(&mut self, clear_first: bool) {
            if let Some(mut client) = self.client.take() {
                if clear_first {
                    let _ = client.clear_activity();
                }
                let _ = client.close();
            }
        }

        fn ensure_connected(&mut self) -> bool {
            if self.client.is_some() {
                return true;
            }
            if let Some(last) = self.last_connect_attempt {
                if last.elapsed() < RETRY_INTERVAL {
                    return false;
                }
            }

            self.last_connect_attempt = Some(Instant::now());

            let Ok(mut client) = DiscordIpcClient::new(DISCORD_APP_ID) else {
                return false;
            };

            if client.connect().is_ok() {
                self.client = Some(client);
                true
            } else {
                false
            }
        }

        fn publish_track(&mut self, info: &RpcTrackInfo) {
            if !self.enabled || !self.ensure_connected() {
                return;
            }

            let details = format_rpc_str(&info.title, "SpotiRust");
            let state_raw = if info.is_playing {
                let artist = info.artist.trim();
                let album = info.album.trim();
                match (artist.is_empty(), album.is_empty()) {
                    (false, false) => format!("{} — {}", artist, album),
                    (false, true) => artist.to_string(),
                    (true, false) => album.to_string(),
                    (true, true) => "SpotiRust".to_string(),
                }
            } else {
                let artist = info.artist.trim();
                if artist.is_empty() {
                    "На паузе".to_string()
                } else {
                    format!("На паузе • {}", artist)
                }
            };
            let state = format_rpc_str(&state_raw, "SpotiRust");

            let mut act = activity::Activity::new()
                .activity_type(activity::ActivityType::Listening)
                .details(&details)
                .state(&state);

            let cover_ok = (info.cover_url.starts_with("http://")
                || info.cover_url.starts_with("https://"))
                && info.cover_url.len() <= 256;
            let large_text = if !info.album.trim().is_empty() {
                Some(format_rpc_str(&info.album, ""))
            } else {
                None
            };

            if cover_ok || large_text.is_some() {
                let mut assets = activity::Assets::new();
                if cover_ok {
                    assets = assets.large_image(&info.cover_url);
                }
                if let Some(ref lt) = large_text {
                    if !lt.is_empty() {
                        assets = assets.large_text(lt);
                    }
                }
                act = act.assets(assets);
            }

            if info.is_playing {
                let now_sec = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let start_sec = now_sec.saturating_sub(info.elapsed_sec) as i64;
                let mut ts = activity::Timestamps::new().start(start_sec);
                if info.duration_sec > 0 {
                    let end_sec = start_sec.saturating_add(info.duration_sec as i64);
                    ts = ts.end(end_sec);
                }
                act = act.timestamps(ts);
            }

            let failed = match self.client.as_mut() {
                Some(client) => client.set_activity(act).is_err(),
                None => true,
            };

            if failed {
                self.client = None;
                self.last_connect_attempt = Some(Instant::now());
            }
        }
    }

    fn format_rpc_str(input: &str, fallback: &str) -> String {
        let trimmed = input.trim();
        let base = if trimmed.is_empty() { fallback } else { trimmed };
        if base.is_empty() {
            return String::new();
        }
        let mut out: String = base.chars().take(128).collect();
        // Discord IPC rejects 1-character details/state/large_text strings.
        if out.chars().count() == 1 {
            out.push(' ');
        }
        out
    }

    fn worker_loop(rx: mpsc::Receiver<RpcMsg>, initial_enabled: bool) {
        let mut worker = RpcWorker::new(initial_enabled);

        while let Ok(msg) = rx.recv() {
            match msg {
                RpcMsg::SetEnabled(new_enabled) => {
                    if !new_enabled {
                        worker.enabled = false;
                        worker.disconnect(true);
                    } else {
                        let was_disabled = !worker.enabled;
                        worker.enabled = true;
                        if was_disabled {
                            worker.last_connect_attempt = None;
                        }
                        if let Some(track) = worker.last_track.clone() {
                            worker.publish_track(&track);
                        }
                    }
                }
                RpcMsg::UpdateTrack(info) => {
                    worker.last_track = Some(info.clone());
                    if worker.enabled {
                        worker.publish_track(&info);
                    }
                }
                RpcMsg::Clear => {
                    worker.last_track = None;
                    if let Some(client) = worker.client.as_mut() {
                        if client.clear_activity().is_err() {
                            worker.client = None;
                            worker.last_connect_attempt = Some(Instant::now());
                        }
                    }
                }
            }
        }

        worker.disconnect(true);
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
mod imp {
    use super::RpcTrackInfo;

    pub fn init(_enabled: bool) {}
    pub fn set_enabled(_enabled: bool) {}
    pub fn update_track(_info: RpcTrackInfo) {}
    pub fn clear() {}
}
