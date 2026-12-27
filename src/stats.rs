use crate::spotify::Track;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MIN_LISTEN_SECS: u64 = 30;
const DEDUP_WINDOW_SECS: u64 = 25;
const MAX_EVENTS: usize = 20_000;
const TOP_LIMIT: usize = 10;
const RECENT_LIMIT: usize = 15;
const WEEK_SECS: u64 = 7 * 86_400;
const MONTH_SECS: u64 = 30 * 86_400;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListenEvent {
    #[serde(default)]
    pub track_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub artist_id: String,
    #[serde(default)]
    pub album_id: String,
    #[serde(default)]
    pub album_name: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub listened_secs: u64,
    #[serde(default)]
    pub timestamp_unix: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatsPeriod {
    Week,
    Month,
    AllTime,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TopTrackStat {
    pub track: Track,
    pub play_count: u64,
    pub total_secs: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TopArtistStat {
    pub name: String,
    pub artist_id: String,
    pub cover_url: String,
    pub play_count: u64,
    pub total_secs: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatsSummary {
    pub total_secs: u64,
    pub total_plays: u64,
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub top_tracks: Vec<TopTrackStat>,
    pub top_artists: Vec<TopArtistStat>,
    pub recent_events: Vec<ListenEvent>,
}

fn stats_path() -> PathBuf {
    crate::auth::app_data_dir().join("stats.json")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_events_from_disk() -> Vec<ListenEvent> {
    let mut events: Vec<ListenEvent> = std::fs::read_to_string(stats_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if events.len() > MAX_EVENTS {
        let excess = events.len() - MAX_EVENTS;
        events.drain(0..excess);
    }
    events
}

fn events_store() -> &'static Mutex<Vec<ListenEvent>> {
    static EVENTS: OnceLock<Mutex<Vec<ListenEvent>>> = OnceLock::new();
    EVENTS.get_or_init(|| Mutex::new(load_events_from_disk()))
}

fn lock_events() -> MutexGuard<'static, Vec<ListenEvent>> {
    match events_store().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn save_events_atomic(events: &[ListenEvent]) -> Result<(), String> {
    let path = stats_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create stats directory: {e}"))?;
    }
    let bytes =
        serde_json::to_vec(events).map_err(|e| format!("Failed to serialize stats: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &bytes)
        .map_err(|e| format!("Failed to write temporary stats file: {e}"))?;
    if let Err(rename_err) = std::fs::rename(&tmp_path, &path) {
        if let Err(write_err) = std::fs::write(&path, &bytes) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!(
                "Failed to save stats file (rename: {rename_err}; fallback write: {write_err})"
            ));
        }
        let _ = std::fs::remove_file(&tmp_path);
    }
    Ok(())
}

fn is_same_track(ev: &ListenEvent, track: &Track) -> bool {
    let ev_id = ev.track_id.trim();
    let tr_id = track.id.trim();
    if !ev_id.is_empty() && !tr_id.is_empty() {
        return ev_id == tr_id;
    }
    ev.artist.trim().to_lowercase() == track.artist.trim().to_lowercase()
        && ev.title.trim().to_lowercase() == track.title.trim().to_lowercase()
}

fn primary_artist_for_stats(artist_field: &str) -> String {
    let first = artist_field
        .split(',')
        .next()
        .unwrap_or(artist_field)
        .trim();
    if first.is_empty() {
        "Unknown".to_string()
    } else {
        first.to_string()
    }
}

fn track_agg_key(ev: &ListenEvent) -> String {
    let id = ev.track_id.trim();
    if !id.is_empty() {
        format!("id:{id}")
    } else {
        format!(
            "meta:{}|{}",
            ev.artist.trim().to_lowercase(),
            ev.title.trim().to_lowercase()
        )
    }
}

fn record_listen_into(
    events: &mut Vec<ListenEvent>,
    track: &Track,
    listened_secs: u64,
    now: u64,
) -> bool {
    if listened_secs < MIN_LISTEN_SECS {
        return false;
    }

    let is_duplicate = events
        .iter()
        .rev()
        .take_while(|ev| now.abs_diff(ev.timestamp_unix) <= DEDUP_WINDOW_SECS)
        .any(|ev| is_same_track(ev, track));

    if is_duplicate {
        return false;
    }

    events.push(ListenEvent {
        track_id: track.id.clone(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        artist_id: track.artist_id.clone(),
        album_id: track.album_id.clone(),
        album_name: track.album_name.clone(),
        cover_url: track.cover_url.clone(),
        duration_ms: track.duration_ms,
        listened_secs,
        timestamp_unix: now,
    });

    if events.len() > MAX_EVENTS {
        let excess = events.len() - MAX_EVENTS;
        events.drain(0..excess);
    }

    true
}

/// Записывает событие прослушивания трека (минимум 30 секунд, дедупликация в окне 25 секунд).
pub fn record_listen(track: &Track, listened_secs: u64) -> bool {
    if listened_secs < MIN_LISTEN_SECS {
        return false;
    }
    let now = now_unix();
    let mut events = lock_events();
    if !record_listen_into(&mut events, track, listened_secs, now) {
        return false;
    }
    let _ = save_events_atomic(&events);
    true
}

struct TrackAgg {
    track: Track,
    play_count: u64,
    total_secs: u64,
    last_played: u64,
}

struct ArtistAgg {
    name: String,
    artist_id: String,
    cover_url: String,
    play_count: u64,
    total_secs: u64,
    last_played: u64,
}

fn compute_summary_from_events(
    events: &[ListenEvent],
    period: StatsPeriod,
    now: u64,
) -> StatsSummary {
    let cutoff = match period {
        StatsPeriod::Week => now.saturating_sub(WEEK_SECS),
        StatsPeriod::Month => now.saturating_sub(MONTH_SECS),
        StatsPeriod::AllTime => 0,
    };

    let filtered: Vec<&ListenEvent> = events
        .iter()
        .filter(|ev| ev.timestamp_unix >= cutoff)
        .collect();

    let mut total_secs: u64 = 0;
    let total_plays: u64 = filtered.len() as u64;

    let mut track_map: HashMap<String, TrackAgg> = HashMap::new();
    let mut artist_map: HashMap<String, ArtistAgg> = HashMap::new();

    for ev in &filtered {
        total_secs = total_secs.saturating_add(ev.listened_secs);

        let t_key = track_agg_key(ev);
        let t_entry = track_map.entry(t_key).or_insert_with(|| TrackAgg {
            track: Track {
                id: ev.track_id.clone(),
                title: ev.title.clone(),
                artist: ev.artist.clone(),
                artist_id: ev.artist_id.clone(),
                album_id: ev.album_id.clone(),
                album_name: ev.album_name.clone(),
                cover_url: ev.cover_url.clone(),
                duration_ms: ev.duration_ms,
            },
            play_count: 0,
            total_secs: 0,
            last_played: ev.timestamp_unix,
        });
        t_entry.play_count += 1;
        t_entry.total_secs = t_entry.total_secs.saturating_add(ev.listened_secs);
        if ev.timestamp_unix >= t_entry.last_played {
            t_entry.last_played = ev.timestamp_unix;
        }
        if t_entry.track.cover_url.is_empty() && !ev.cover_url.is_empty() {
            t_entry.track.cover_url = ev.cover_url.clone();
        }
        if t_entry.track.artist_id.is_empty() && !ev.artist_id.is_empty() {
            t_entry.track.artist_id = ev.artist_id.clone();
        }
        if t_entry.track.album_id.is_empty() && !ev.album_id.is_empty() {
            t_entry.track.album_id = ev.album_id.clone();
        }
        if t_entry.track.album_name.is_empty() && !ev.album_name.is_empty() {
            t_entry.track.album_name = ev.album_name.clone();
        }
        if t_entry.track.duration_ms == 0 && ev.duration_ms > 0 {
            t_entry.track.duration_ms = ev.duration_ms;
        }

        let primary_artist = primary_artist_for_stats(&ev.artist);
        let a_key = primary_artist.to_lowercase();
        let a_entry = artist_map.entry(a_key).or_insert_with(|| ArtistAgg {
            name: primary_artist,
            artist_id: ev.artist_id.clone(),
            cover_url: ev.cover_url.clone(),
            play_count: 0,
            total_secs: 0,
            last_played: ev.timestamp_unix,
        });
        a_entry.play_count += 1;
        a_entry.total_secs = a_entry.total_secs.saturating_add(ev.listened_secs);
        if ev.timestamp_unix >= a_entry.last_played {
            a_entry.last_played = ev.timestamp_unix;
        }
        if a_entry.artist_id.is_empty() && !ev.artist_id.is_empty() {
            a_entry.artist_id = ev.artist_id.clone();
        }
        if a_entry.cover_url.is_empty() && !ev.cover_url.is_empty() {
            a_entry.cover_url = ev.cover_url.clone();
        }
    }

    let unique_tracks = track_map.len();
    let unique_artists = artist_map.len();

    let mut track_list: Vec<TrackAgg> = track_map.into_values().collect();
    track_list.sort_by(|a, b| {
        b.play_count
            .cmp(&a.play_count)
            .then_with(|| b.total_secs.cmp(&a.total_secs))
            .then_with(|| b.last_played.cmp(&a.last_played))
            .then_with(|| a.track.title.cmp(&b.track.title))
    });
    let top_tracks: Vec<TopTrackStat> = track_list
        .into_iter()
        .take(TOP_LIMIT)
        .map(|agg| TopTrackStat {
            track: agg.track,
            play_count: agg.play_count,
            total_secs: agg.total_secs,
        })
        .collect();

    let mut artist_list: Vec<ArtistAgg> = artist_map.into_values().collect();
    artist_list.sort_by(|a, b| {
        b.play_count
            .cmp(&a.play_count)
            .then_with(|| b.total_secs.cmp(&a.total_secs))
            .then_with(|| b.last_played.cmp(&a.last_played))
            .then_with(|| a.name.cmp(&b.name))
    });
    let top_artists: Vec<TopArtistStat> = artist_list
        .into_iter()
        .take(TOP_LIMIT)
        .map(|agg| TopArtistStat {
            name: agg.name,
            artist_id: agg.artist_id,
            cover_url: agg.cover_url,
            play_count: agg.play_count,
            total_secs: agg.total_secs,
        })
        .collect();

    let mut recent_refs: Vec<&ListenEvent> = filtered.into_iter().rev().collect();
    recent_refs.sort_by(|a, b| b.timestamp_unix.cmp(&a.timestamp_unix));
    let recent_events: Vec<ListenEvent> = recent_refs
        .into_iter()
        .take(RECENT_LIMIT)
        .cloned()
        .collect();

    StatsSummary {
        total_secs,
        total_plays,
        unique_tracks,
        unique_artists,
        top_tracks,
        top_artists,
        recent_events,
    }
}

/// Вычисляет агрегированную статистику Mini-Wrapped за выбранный период.
pub fn compute_summary(period: StatsPeriod) -> StatsSummary {
    let events = lock_events();
    compute_summary_from_events(&events, period, now_unix())
}

/// Полностью очищает локальную историю прослушиваний (в памяти и на диске).
pub fn clear_stats() -> Result<(), String> {
    let mut events = lock_events();
    events.clear();

    let path = stats_path();
    let _ = std::fs::remove_file(path.with_extension("json.tmp"));
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Failed to delete stats file: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        compute_summary_from_events, record_listen_into, ListenEvent, StatsPeriod, MONTH_SECS,
        WEEK_SECS,
    };
    use crate::spotify::Track;

    fn sample_track(id: &str, title: &str, artist: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            artist_id: format!("art_{artist}"),
            album_id: format!("alb_{id}"),
            album_name: "Album".into(),
            cover_url: format!("https://example.com/{id}.jpg"),
            duration_ms: 210_000,
        }
    }

    #[test]
    fn rejects_short_listens_and_deduplicates_within_window() {
        let mut events = Vec::new();
        let tr = sample_track("t1", "Song 1", "Artist A");

        assert!(!record_listen_into(&mut events, &tr, 29, 1_000));
        assert!(events.is_empty());

        assert!(record_listen_into(&mut events, &tr, 30, 1_000));
        assert_eq!(events.len(), 1);

        // Duplicate within 25s
        assert!(!record_listen_into(&mut events, &tr, 45, 1_025));
        assert_eq!(events.len(), 1);

        // Allowed after 25s
        assert!(record_listen_into(&mut events, &tr, 60, 1_026));
        assert_eq!(events.len(), 2);

        // Deduplication by artist+title when track_id is empty
        let no_id = sample_track("", "Local Track", "Artist B");
        assert!(record_listen_into(&mut events, &no_id, 40, 2_000));
        assert!(!record_listen_into(&mut events, &no_id, 40, 2_010));
        assert_eq!(events.len(), 3);
    }

    #[test]
    fn aggregates_periods_primary_artist_and_sorting() {
        let now = 10_000_000;
        let mut events: Vec<ListenEvent> = Vec::new();

        // Older than 30 days (AllTime only)
        let old_tr = sample_track("old", "Old Song", "Old Artist");
        assert!(record_listen_into(
            &mut events,
            &old_tr,
            180,
            now - MONTH_SECS - 100
        ));

        // Within 30 days, outside 7 days (Month & AllTime)
        let month_tr = sample_track("m1", "Month Song", "Drake, 21 Savage");
        assert!(record_listen_into(
            &mut events,
            &month_tr,
            200,
            now - WEEK_SECS - 100
        ));

        // Within 7 days (Week, Month, AllTime)
        let week_tr1 = sample_track("w1", "Week Song 1", "Drake");
        let week_tr2 = sample_track("w2", "Week Song 2", "The Weeknd");
        assert!(record_listen_into(&mut events, &week_tr1, 150, now - 500));
        assert!(record_listen_into(&mut events, &week_tr1, 160, now - 400));
        assert!(record_listen_into(&mut events, &week_tr2, 220, now - 300));

        let week = compute_summary_from_events(&events, StatsPeriod::Week, now);
        assert_eq!(week.total_plays, 3);
        assert_eq!(week.total_secs, 530);
        assert_eq!(week.unique_tracks, 2);
        assert_eq!(week.unique_artists, 2);
        assert_eq!(week.top_tracks[0].track.id, "w1");
        assert_eq!(week.top_tracks[0].play_count, 2);
        assert_eq!(week.top_artists[0].name, "Drake");
        assert_eq!(week.recent_events[0].track_id, "w2");

        let month = compute_summary_from_events(&events, StatsPeriod::Month, now);
        assert_eq!(month.total_plays, 4);
        assert_eq!(month.unique_artists, 2); // "Drake, 21 Savage" merged with "Drake"
        assert_eq!(month.top_artists[0].name, "Drake");
        assert_eq!(month.top_artists[0].play_count, 3);

        let all = compute_summary_from_events(&events, StatsPeriod::AllTime, now);
        assert_eq!(all.total_plays, 5);
        assert_eq!(all.unique_tracks, 4);
        assert_eq!(all.unique_artists, 3);
    }
}
