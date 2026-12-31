//! Нативный двухдековый аудио-движок для iOS на базе `symphonia` + `AVAudioEngine`:
//! - Потоково декодирует MP3 / AAC (M4A) / FLAC / OGG Vorbis / WAV / ALAC в единый PCM-поток
//!   (`f32` stereo, `44100 Гц`) и подаёт чанки в две независимые деки `AVAudioPlayerNode` (A = 0, B = 1)
//!   через `AVAudioUnitTimePitch` (аппаратный темп с сохранением тональности) и `AVAudioUnitEQ`
//!   (low-shelf 150 Гц для bass-swap при сведении).
//! - Полностью lock-free управление деками: общий `Mutex` НИКОГДА не удерживается во время FFI-вызовов
//!   `AVAudioEngine`, HTTP I/O, декодирования `symphonia`, BPM-анализа или ожидания буфера.
//! - Режим **AutoMix (сведение в бит)**:
//!   - В фоне анализирует хвост текущего трека и первые ~18 с следующего (за 22 с до конца) через `beatmatch`.
//!   - При уверенности >= 0.45 и разнице темпов в пределах ±10% (с учётом кратности 0.5x/2x) запускает
//!     входящую деку ровно в ближайшую сильную долю с `rate = bpm_out / bpm_in`, выполняет equal-power
//!     кроссфейд + bass-swap на сильной доле в середине перехода, а затем за 7 с плавно возвращает темп к 1.0.
//!   - При несовместимых темпах или низкой уверенности (эмбиент/подкаст) делает мягкий короткий
//!     кроссфейд 3–4 с с учётом `entry_sec` / `outro_sec` и `rate = 1.0`.
//! - Точная двухшаговая перемотка (`SeekMode::Coarse` + коррекция VBR-перелёта + быстрый пропуск
//!   пакетов без декодирования PCM) с реальным `time_base` и исходным `sample_rate` трека.
//! - Для HLS (`.m3u8`) или нестандартных кодеков автоматически используется `AVQueuePlayer` фолбэк.

#![allow(dead_code)]

use crate::audio_source::{self, ResolvedStreamSource};
use crate::beatmatch::{self, BeatAnalysis};
use crate::media_controls;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};

pub const TARGET_SAMPLE_RATE: u32 = 44_100;
pub const TARGET_CHANNELS: usize = 2;
/// ~93 мс на один запланированный `AVAudioPCMBuffer` — плавно и с низкой задержкой на кроссфейде/seek.
const CHUNK_FRAMES: usize = 4_096;
/// Целевой запас вперёд в `AVAudioPlayerNode`: ~1.8 секунды (в диапазоне 1.5–2.0 с).
const TARGET_BUFFER_FRAMES: i64 = 79_380;
/// Предзагрузка второго декодера и фоновый BPM-анализ начала следующего трека за 22 с до конца текущего.
const PRELOAD_TRIGGER_REMAINING_SEC: f64 = 22.0;
/// Начальный преддекодированный запас PCM для мгновенного старта кроссфейда (~1.6 с).
const STANDBY_PREBUFFER_FRAMES: usize = 70_560;
/// Длина окна анализа начала входящего трека (18 с) для BPM/фазы/тихого интро.
const INTRO_ANALYSIS_FRAMES: usize = 18 * TARGET_SAMPLE_RATE as usize;
/// Длина окна анализа хвоста уходящего трека (14 с, начиная за 24 с до конца).
const TAIL_ANALYSIS_FRAMES: usize = 14 * TARGET_SAMPLE_RATE as usize;
/// Длительность плавного возврата темпа `ratio -> 1.0` после завершения кроссфейда.
const TEMPO_RECOVERY_SECS: f32 = 7.0;
/// Размер одной HTTP Range-страницы (совпадает с прогретым head-кэшем локального прокси 256 КБ).
const HTTP_PAGE_SIZE: u64 = 262_144;
/// Максимум кэшированных страниц в RAM на один декодер (~4 МБ).
const HTTP_MAX_CACHED_PAGES: usize = 16;

/// Флаги для `spotirust_engine_set_active_deck_meta`.
const META_FLAG_NORMAL: i32 = 0;
const META_FLAG_PROMOTED: i32 = 1;
const META_FLAG_SEEK_COMPLETE: i32 = 2;

/// События, передаваемые из нативного двухдекового движка в UI-цикл (`src/main.rs`).
#[derive(Clone, Debug)]
pub enum EngineEvent {
    Time {
        gen: u64,
        cur_sec: f64,
        dur_sec: f64,
    },
    Playing(u64),
    Paused {
        gen: u64,
        user_paused: bool,
    },
    CrossfadeAdvanced {
        next_gen: u64,
        track_id: String,
    },
    TrackEnded {
        gen: u64,
        track_id: String,
    },
    Error {
        gen: u64,
        message: String,
    },
}

/// Независимый атомарный токен отмены для конкретной деки / конкретного запуска декодера.
#[derive(Clone)]
struct CancelToken {
    flag: Arc<AtomicBool>,
    deck_gen: Arc<AtomicU64>,
    expected_deck_gen: u64,
}

impl CancelToken {
    fn new(flag: Arc<AtomicBool>, deck_gen: Arc<AtomicU64>, expected_deck_gen: u64) -> Self {
        Self {
            flag,
            deck_gen,
            expected_deck_gen,
        }
    }

    #[inline]
    fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
            || self.deck_gen.load(Ordering::Acquire) != self.expected_deck_gen
    }

    async fn wait_cancelled(&self) {
        loop {
            if self.is_cancelled() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// FFI-обёртка к lock-free `SpotiRustDualDeckEngine` в `src/ios_auth.m`.
mod ffi {
    #[cfg(target_os = "ios")]
    use std::ffi::CString;
    #[cfg(target_os = "ios")]
    use std::os::raw::{c_char, c_int};

    #[cfg(target_os = "ios")]
    extern "C" {
        fn spotirust_engine_start_deck(
            deck: c_int,
            sample_rate: f64,
            channels: c_int,
            play_gen: u64,
            track_id_utf8: *const c_char,
        );
        fn spotirust_engine_push_pcm(deck: c_int, ptr: *const f32, frames: u32) -> c_int;
        fn spotirust_engine_set_volume(deck: c_int, vol: f32);
        fn spotirust_engine_set_rate(deck: c_int, rate: f32);
        fn spotirust_engine_set_low_eq(deck: c_int, gain_db: f32);
        fn spotirust_engine_set_mid_eq(deck: c_int, gain_db: f32);
        fn spotirust_engine_pause();
        fn spotirust_engine_resume();
        fn spotirust_engine_stop_deck(deck: c_int);
        fn spotirust_engine_queued_frames(deck: c_int) -> i64;
        fn spotirust_engine_played_frames(deck: c_int) -> i64;
        fn spotirust_engine_begin_seek(target_sec: f64) -> u64;
        fn spotirust_engine_set_active_deck_meta(
            deck: c_int,
            play_gen: u64,
            track_id_utf8: *const c_char,
            elapsed_sec: f64,
            duration_sec: f64,
            meta_flags: c_int,
        );
    }

    pub fn start_deck(deck: usize, sample_rate: f64, channels: usize, play_gen: u64, track_id: &str) {
        #[cfg(target_os = "ios")]
        {
            let c_tid = CString::new(track_id).unwrap_or_else(|_| CString::new("").unwrap());
            unsafe {
                spotirust_engine_start_deck(
                    deck as c_int,
                    sample_rate,
                    channels as c_int,
                    play_gen,
                    c_tid.as_ptr(),
                );
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deck, sample_rate, channels, play_gen, track_id);
        }
    }

    pub fn push_pcm(deck: usize, interleaved_stereo: &[f32]) -> bool {
        let frames = (interleaved_stereo.len() / 2) as u32;
        if frames == 0 {
            return true;
        }
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_push_pcm(deck as c_int, interleaved_stereo.as_ptr(), frames) != 0
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deck, frames);
            true
        }
    }

    pub fn set_volume(deck: usize, vol: f32) {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_set_volume(deck as c_int, vol.clamp(0.0, 1.0));
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deck, vol);
        }
    }

    pub fn set_rate(deck: i32, rate: f32) {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_set_rate(deck as c_int, rate.clamp(0.5, 2.0));
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deck, rate);
        }
    }

    pub fn set_low_eq(deck: usize, gain_db: f32) {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_set_low_eq(deck as c_int, gain_db.clamp(-24.0, 12.0));
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deck, gain_db);
        }
    }

    pub fn set_mid_eq(deck: usize, gain_db: f32) {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_set_mid_eq(deck as c_int, gain_db.clamp(-24.0, 12.0));
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deck, gain_db);
        }
    }

    pub fn pause() {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_pause();
        }
    }

    pub fn resume() {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_resume();
        }
    }

    pub fn stop_deck(deck: usize) {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_stop_deck(deck as c_int);
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = deck;
        }
    }

    pub fn queued_frames(deck: usize) -> i64 {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_queued_frames(deck as c_int)
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = deck;
            0
        }
    }

    pub fn played_frames(deck: usize) -> i64 {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_played_frames(deck as c_int)
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = deck;
            0
        }
    }

    pub fn begin_seek(target_sec: f64) -> u64 {
        #[cfg(target_os = "ios")]
        unsafe {
            spotirust_engine_begin_seek(target_sec)
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = target_sec;
            0
        }
    }

    pub fn set_active_deck_meta(
        deck: usize,
        play_gen: u64,
        track_id: &str,
        elapsed_sec: f64,
        duration_sec: f64,
        meta_flags: i32,
    ) {
        #[cfg(target_os = "ios")]
        {
            let c_tid = CString::new(track_id).unwrap_or_else(|_| CString::new("").unwrap());
            unsafe {
                spotirust_engine_set_active_deck_meta(
                    deck as c_int,
                    play_gen,
                    c_tid.as_ptr(),
                    elapsed_sec,
                    duration_sec,
                    meta_flags as c_int,
                );
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deck, play_gen, track_id, elapsed_sec, duration_sec, meta_flags);
        }
    }
}

/// Параметры кривых кроссфейда на текущем шаге `t` в `[0.0, 1.0]`.
#[derive(Clone, Copy, Debug)]
pub struct CrossfadeParams {
    pub out_vol: f32,
    pub in_vol: f32,
    pub out_low_db: f32,
    pub in_low_db: f32,
    pub out_mid_db: f32,
}

/// Проверяет, принадлежат ли два трека одному альбому (без учёта регистра и пробелов).
pub fn is_same_album(a: &str, b: &str) -> bool {
    let ca = a.trim();
    let cb = b.trim();
    !ca.is_empty() && ca.chars().count() >= 2 && ca.eq_ignore_ascii_case(cb)
}

/// Вычисляет кривые кроссфейда (`cos^2` спад уходящего, `sin` подъём входящего) и bass-swap (`0..-12 dB`).
pub fn crossfade_curve(t: f32) -> (f32, f32, f32, f32) {
    let p = crossfade_curve_full(t, 0.5, false, true);
    (p.out_vol, p.in_vol, p.out_low_db, p.in_low_db)
}

/// Расширенная кривая кроссфейда:
/// - `in_vol`: плавный `sin(t * pi/2)` подъём входящей деки;
/// - `out_vol`: ускоренный `cos^2(t * pi/2)` спад уходящей деки (гарантированно уводит старые слова в тишину во второй половине);
/// - `out_low_db` / `in_low_db`: мягкий или beat-focused bass-swap (`0 <-> -12 dB`);
/// - `out_mid_db`: вокальный dip (`1500 Гц`) во второй половине перехода (`0 -> -12 dB` на `t = 0.35..=0.90`).
pub fn crossfade_curve_full(
    t: f32,
    swap_center_t: f32,
    beat_focused: bool,
    enable_vocal_dip: bool,
) -> CrossfadeParams {
    let x = t.clamp(0.0, 1.0);
    let angle = x * std::f32::consts::FRAC_PI_2;
    let out_vol = angle.cos().powi(2);
    let in_vol = angle.sin();

    let eq_phase = if beat_focused {
        let c = swap_center_t.clamp(0.25, 0.75);
        let half_w = 0.12f32;
        ((x - (c - half_w)) / (2.0 * half_w)).clamp(0.0, 1.0)
    } else {
        x
    };
    let smooth = eq_phase * eq_phase * (3.0 - 2.0 * eq_phase);
    let out_low_db = -12.0 * smooth;
    let in_low_db = -12.0 * (1.0 - smooth);

    let out_mid_db = if enable_vocal_dip {
        let m_phase = ((x - 0.35) / (0.90 - 0.35)).clamp(0.0, 1.0);
        let m_smooth = m_phase * m_phase * (3.0 - 2.0 * m_phase);
        -12.0 * m_smooth
    } else {
        0.0
    };

    CrossfadeParams {
        out_vol,
        in_vol,
        out_low_db,
        in_low_db,
        out_mid_db,
    }
}

pub fn crossfade_curve_with_swap(t: f32, swap_center_t: f32, beat_focused: bool) -> (f32, f32, f32, f32) {
    let p = crossfade_curve_full(t, swap_center_t, beat_focused, true);
    (p.out_vol, p.in_vol, p.out_low_db, p.in_low_db)
}

/// Непрерывный потоковый ресэмплер с линейной интерполяцией -> stereo `f32` `44100 Гц`.
pub struct StereoResampler {
    src_rate: u32,
    dst_rate: u32,
    src_channels: usize,
    step: f64,
    frac: f64,
    prev_l: f32,
    prev_r: f32,
    has_prev: bool,
}

impl StereoResampler {
    pub fn new(src_rate: u32, src_channels: usize, dst_rate: u32) -> Self {
        let safe_src = src_rate.max(8_000);
        let safe_dst = dst_rate.max(8_000);
        let safe_ch = src_channels.max(1);
        Self {
            src_rate: safe_src,
            dst_rate: safe_dst,
            src_channels: safe_ch,
            step: (safe_src as f64) / (safe_dst as f64),
            frac: 0.0,
            prev_l: 0.0,
            prev_r: 0.0,
            has_prev: false,
        }
    }

    pub fn reset(&mut self) {
        self.frac = 0.0;
        self.prev_l = 0.0;
        self.prev_r = 0.0;
        self.has_prev = false;
    }

    #[inline]
    fn sample_stereo(interleaved: &[f32], ch: usize, frame: usize) -> (f32, f32) {
        let base = frame * ch;
        if ch == 1 {
            let s = interleaved[base];
            (s, s)
        } else {
            (interleaved[base], interleaved[base + 1])
        }
    }

    pub fn push(&mut self, interleaved: &[f32], out: &mut Vec<f32>) {
        let ch = self.src_channels;
        let frames = interleaved.len() / ch;
        if frames == 0 {
            return;
        }
        if self.src_rate == self.dst_rate && ch == 2 {
            out.extend_from_slice(&interleaved[..frames * 2]);
            let last = (frames - 1) * 2;
            self.prev_l = interleaved[last];
            self.prev_r = interleaved[last + 1];
            self.has_prev = true;
            return;
        }
        if self.src_rate == self.dst_rate {
            out.reserve(frames * 2);
            for f in 0..frames {
                let (l, r) = Self::sample_stereo(interleaved, ch, f);
                out.push(l);
                out.push(r);
            }
            let (l, r) = Self::sample_stereo(interleaved, ch, frames - 1);
            self.prev_l = l;
            self.prev_r = r;
            self.has_prev = true;
            return;
        }

        let total = if self.has_prev { frames + 1 } else { frames };
        let mut pos = self.frac;
        let est_out = (((total as f64) / self.step).ceil() as usize + 2) * 2;
        out.reserve(est_out);

        while pos < (total as f64) - 1.0 {
            let i0 = pos.floor() as usize;
            let i1 = i0 + 1;
            let alpha = (pos - (i0 as f64)) as f32;

            let (l0, r0) = if self.has_prev {
                if i0 == 0 {
                    (self.prev_l, self.prev_r)
                } else {
                    Self::sample_stereo(interleaved, ch, i0 - 1)
                }
            } else {
                Self::sample_stereo(interleaved, ch, i0)
            };
            let (l1, r1) = if self.has_prev {
                Self::sample_stereo(interleaved, ch, i1 - 1)
            } else {
                Self::sample_stereo(interleaved, ch, i1)
            };

            out.push(l0 + (l1 - l0) * alpha);
            out.push(r0 + (r1 - r0) * alpha);
            pos += self.step;
        }

        let (last_l, last_r) = Self::sample_stereo(interleaved, ch, frames - 1);
        self.prev_l = last_l;
        self.prev_r = last_r;
        self.has_prev = true;
        self.frac = pos - ((total - 1) as f64);
        if self.frac < 0.0 {
            self.frac = 0.0;
        }
    }
}

/// `MediaSource` поверх `Arc<Vec<u8>>` для буферизованных треков в RAM.
struct ArcBytesMediaSource {
    data: Arc<Vec<u8>>,
    pos: usize,
}

impl ArcBytesMediaSource {
    fn new(data: Arc<Vec<u8>>) -> Self {
        Self { data, pos: 0 }
    }
}

impl Read for ArcBytesMediaSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let avail = &self.data[self.pos..];
        let n = avail.len().min(buf.len());
        buf[..n].copy_from_slice(&avail[..n]);
        self.pos += n;
        Ok(n)
    }
}

impl Seek for ArcBytesMediaSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let len = self.data.len() as i64;
        let next = match pos {
            SeekFrom::Start(o) => o as i64,
            SeekFrom::Current(d) => (self.pos as i64).saturating_add(d),
            SeekFrom::End(d) => len.saturating_add(d),
        };
        if next < 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "negative seek",
            ));
        }
        self.pos = (next as usize).min(self.data.len());
        Ok(self.pos as u64)
    }
}

impl MediaSource for ArcBytesMediaSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.data.len() as u64)
    }
}

/// Потоковый HTTP Range-источник (`127.0.0.1/stream?key=...`) с постраничным кэшем 256 КБ,
/// поддержкой `Seek`, дочитыванием неполных страниц и отменой по `CancelToken` (<= 50 мс).
struct HttpRangeMediaSource {
    url: String,
    client: reqwest::Client,
    rt: tokio::runtime::Handle,
    pos: u64,
    total_len: Option<u64>,
    seekable: bool,
    cancel: CancelToken,
    pages: HashMap<u64, Vec<u8>>,
    page_order: VecDeque<u64>,
    content_type: Option<String>,
}

fn local_no_proxy_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .no_proxy()
                .connect_timeout(Duration::from_secs(6))
                .timeout(Duration::from_secs(12))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new())
        })
        .clone()
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let slash = header_val.rfind('/')?;
    let total_str = header_val[slash + 1..].trim();
    if total_str == "*" {
        return None;
    }
    total_str.parse::<u64>().ok()
}

impl HttpRangeMediaSource {
    fn open(
        url: String,
        rt: tokio::runtime::Handle,
        cancel: CancelToken,
    ) -> Result<Self, String> {
        let mut src = Self {
            url,
            client: local_no_proxy_client(),
            rt,
            pos: 0,
            total_len: None,
            seekable: false,
            cancel,
            pages: HashMap::new(),
            page_order: VecDeque::new(),
            content_type: None,
        };
        src.fetch_page(0)?;
        Ok(src)
    }

    fn content_type(&self) -> Option<&str> {
        self.content_type.as_deref()
    }

    fn fetch_range_chunk(
        &self,
        start: u64,
        end: u64,
    ) -> Result<(u16, Option<String>, Option<u64>, Option<u64>, Vec<u8>), String> {
        if self.cancel.is_cancelled() {
            return Err("cancelled".to_string());
        }
        let url = self.url.clone();
        let client = self.client.clone();
        let cancel = self.cancel.clone();
        let range_hdr = format!("bytes={start}-{end}");
        self.rt.block_on(async move {
            let fetch_fut = async move {
                let resp = client
                    .get(&url)
                    .header(reqwest::header::RANGE, range_hdr)
                    .send()
                    .await
                    .map_err(|e| format!("http send: {e}"))?;
                let status = resp.status();
                if !status.is_success() && status.as_u16() != 206 {
                    return Err(format!("http status {}", status.as_u16()));
                }
                let ct = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.split(';').next().unwrap_or(s).trim().to_ascii_lowercase());
                let cr_total = resp
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_content_range_total);
                let cl = resp
                    .headers()
                    .get(reqwest::header::CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok());
                let body = resp
                    .bytes()
                    .await
                    .map_err(|e| format!("http body: {e}"))?
                    .to_vec();
                Ok((status.as_u16(), ct, cr_total, cl, body))
            };
            tokio::select! {
                biased;
                _ = cancel.wait_cancelled() => Err("cancelled".to_string()),
                res = tokio::time::timeout(Duration::from_secs(10), fetch_fut) => {
                    match res {
                        Ok(inner) => inner,
                        Err(_) => Err("http range timeout (10s)".to_string()),
                    }
                }
            }
        })
    }

    fn fetch_page(&mut self, page_idx: u64) -> Result<(), String> {
        if self.pages.contains_key(&page_idx) {
            return Ok(());
        }
        if self.cancel.is_cancelled() {
            return Err("cancelled".to_string());
        }
        let start = page_idx.saturating_mul(HTTP_PAGE_SIZE);
        if let Some(total) = self.total_len {
            if start >= total {
                return Ok(());
            }
        }
        let end = match self.total_len {
            Some(total) => (start + HTTP_PAGE_SIZE - 1).min(total.saturating_sub(1)),
            None => start + HTTP_PAGE_SIZE - 1,
        };
        let expected_len = (end - start + 1) as usize;

        let mut assembled: Vec<u8> = Vec::new();
        let mut last_err = String::new();

        for attempt in 0..3 {
            if self.cancel.is_cancelled() {
                return Err("cancelled".to_string());
            }
            let cur_start = start + (assembled.len() as u64);
            if cur_start > end {
                break;
            }
            match self.fetch_range_chunk(cur_start, end) {
                Ok((status, ct, cr_total, cl, body)) => {
                    if self.content_type.is_none() {
                        self.content_type = ct;
                    }
                    if let Some(tot) = cr_total {
                        self.total_len = Some(tot);
                        self.seekable = true;
                    } else if status == 200 && page_idx == 0 && assembled.is_empty() {
                        let len = cl.unwrap_or(body.len() as u64);
                        self.total_len = Some(len);
                        self.seekable = (body.len() as u64) >= len;
                    } else if status == 206 {
                        self.seekable = true;
                    }

                    if status == 200
                        && page_idx == 0
                        && assembled.is_empty()
                        && (body.len() as u64) > HTTP_PAGE_SIZE
                    {
                        for (idx, chunk) in body.chunks(HTTP_PAGE_SIZE as usize).enumerate() {
                            self.insert_page(idx as u64, chunk.to_vec());
                        }
                        return Ok(());
                    }

                    if body.is_empty() {
                        if !assembled.is_empty() {
                            break;
                        }
                        last_err = "empty range body".to_string();
                        if attempt < 2 {
                            std::thread::sleep(Duration::from_millis(60));
                        }
                        continue;
                    }

                    assembled.extend_from_slice(&body);
                    let target_len = match self.total_len {
                        Some(tot) => ((start + HTTP_PAGE_SIZE).min(tot).saturating_sub(start)) as usize,
                        None => expected_len,
                    };
                    if assembled.len() >= target_len {
                        break;
                    }
                }
                Err(e) => {
                    if e == "cancelled" {
                        return Err(e);
                    }
                    last_err = e;
                    if attempt < 2 {
                        for _ in 0..3 {
                            if self.cancel.is_cancelled() {
                                return Err("cancelled".to_string());
                            }
                            std::thread::sleep(Duration::from_millis(25));
                        }
                    }
                }
            }
        }

        if assembled.is_empty() && !last_err.is_empty() {
            return Err(last_err);
        }
        self.insert_page(page_idx, assembled);
        Ok(())
    }

    fn insert_page(&mut self, page_idx: u64, data: Vec<u8>) {
        if self.pages.len() >= HTTP_MAX_CACHED_PAGES && !self.pages.contains_key(&page_idx) {
            let tail_page = self
                .total_len
                .map(|t| t.saturating_sub(1) / HTTP_PAGE_SIZE)
                .unwrap_or(u64::MAX);
            let mut evicted = false;
            let len = self.page_order.len();
            for _ in 0..len {
                if let Some(old) = self.page_order.pop_front() {
                    if old != 0 && old != tail_page {
                        self.pages.remove(&old);
                        evicted = true;
                        break;
                    }
                    self.page_order.push_back(old);
                }
            }
            if !evicted {
                if let Some(old) = self.page_order.pop_front() {
                    self.pages.remove(&old);
                }
            }
        }
        self.pages.insert(page_idx, data);
        self.page_order.push_back(page_idx);
    }
}

impl Read for HttpRangeMediaSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "cancelled",
            ));
        }
        if buf.is_empty() {
            return Ok(0);
        }
        if let Some(total) = self.total_len {
            if self.pos >= total {
                return Ok(0);
            }
        }
        let page_idx = self.pos / HTTP_PAGE_SIZE;
        let page_off = (self.pos % HTTP_PAGE_SIZE) as usize;
        if !self.pages.contains_key(&page_idx) {
            self.fetch_page(page_idx).map_err(|e| {
                let kind = if e == "cancelled" {
                    std::io::ErrorKind::Interrupted
                } else {
                    std::io::ErrorKind::Other
                };
                std::io::Error::new(kind, format!("range fetch: {e}"))
            })?;
        }
        if let Some(page) = self.pages.get(&page_idx) {
            if page_off >= page.len() && self.total_len.map(|t| self.pos < t).unwrap_or(false) {
                self.pages.remove(&page_idx);
                self.fetch_page(page_idx).map_err(|e| {
                    std::io::Error::new(std::io::ErrorKind::Other, format!("range refetch: {e}"))
                })?;
            }
        }
        let Some(page) = self.pages.get(&page_idx) else {
            return Ok(0);
        };
        if page_off >= page.len() {
            return Ok(0);
        }
        let avail = &page[page_off..];
        let n = avail.len().min(buf.len());
        buf[..n].copy_from_slice(&avail[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for HttpRangeMediaSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let next: i64 = match pos {
            SeekFrom::Start(o) => o as i64,
            SeekFrom::Current(d) => (self.pos as i64).saturating_add(d),
            SeekFrom::End(d) => {
                let Some(total) = self.total_len else {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Unsupported,
                        "unknown total length",
                    ));
                };
                (total as i64).saturating_add(d)
            }
        };
        if next < 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "negative seek",
            ));
        }
        self.pos = next as u64;
        Ok(self.pos)
    }
}

impl MediaSource for HttpRangeMediaSource {
    fn is_seekable(&self) -> bool {
        self.seekable
    }

    fn byte_len(&self) -> Option<u64> {
        self.total_len
    }
}

/// Декодер `symphonia` поверх файла/буфера/HTTP с автоматическим ресэмплингом в stereo `f32` 44100 Гц
/// и точным двухшаговым `seek_to_accurate` на базе реального `time_base` и исходного `sample_rate`.
pub struct SymphoniaStreamDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    src_sample_rate: u32,
    duration_sec: f64,
    resampler: StereoResampler,
    sample_buf: Option<SampleBuffer<f32>>,
    eof: bool,
    consecutive_decode_errs: usize,
}

impl SymphoniaStreamDecoder {
    pub fn open_media_source(
        source: Box<dyn MediaSource>,
        hint_mime: Option<&str>,
        hint_ext: Option<&str>,
        fallback_duration_sec: f64,
    ) -> Result<Self, String> {
        let mut hint = Hint::new();
        if let Some(m) = hint_mime {
            if !m.is_empty() && m != "application/octet-stream" {
                hint.mime_type(m);
            }
        }
        if let Some(ext) = hint_ext {
            if !ext.is_empty() {
                hint.with_extension(ext);
            }
        }

        let mss = MediaSourceStream::new(source, Default::default());
        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| format!("probe failed: {e}"))?;

        let format = probed.format;
        let track = format
            .default_track()
            .filter(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .or_else(|| {
                format
                    .tracks()
                    .iter()
                    .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            })
            .ok_or_else(|| "no supported audio track".to_string())?;

        let track_id = track.id;
        let codec_params = track.codec_params.clone();
        let time_base = codec_params.time_base;
        let src_rate = codec_params.sample_rate.unwrap_or(TARGET_SAMPLE_RATE);
        let src_channels = codec_params
            .channels
            .map(|c| c.count())
            .unwrap_or(TARGET_CHANNELS)
            .max(1);

        let probed_dur = match (codec_params.n_frames, time_base) {
            (Some(frames), Some(tb)) => {
                let t = tb.calc_time(frames);
                (t.seconds as f64) + t.frac
            }
            (Some(frames), None) if src_rate > 0 => (frames as f64) / (src_rate as f64),
            _ => 0.0,
        };
        let duration_sec = if probed_dur.is_finite() && probed_dur > 1.0 {
            probed_dur
        } else {
            fallback_duration_sec.max(0.0)
        };

        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|e| format!("decoder init failed: {e}"))?;

        Ok(Self {
            format,
            decoder,
            track_id,
            time_base,
            src_sample_rate: src_rate,
            duration_sec,
            resampler: StereoResampler::new(src_rate, src_channels, TARGET_SAMPLE_RATE),
            sample_buf: None,
            eof: false,
            consecutive_decode_errs: 0,
        })
    }

    fn open_resolved(
        resolved: ResolvedStreamSource,
        rt: tokio::runtime::Handle,
        cancel: CancelToken,
        fallback_duration_sec: f64,
    ) -> Result<Self, String> {
        match resolved {
            ResolvedStreamSource::Hls => Err("HLS stream requires AVQueuePlayer fallback".into()),
            ResolvedStreamSource::LocalFile(path) => {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase());
                let file = std::fs::File::open(&path)
                    .map_err(|e| format!("open local file failed: {e}"))?;
                Self::open_media_source(Box::new(file), None, None, fallback_duration_sec).or_else(
                    |_| {
                        let f2 = std::fs::File::open(&path)
                            .map_err(|e| format!("reopen local file failed: {e}"))?;
                        Self::open_media_source(
                            Box::new(f2),
                            None,
                            ext.as_deref(),
                            fallback_duration_sec,
                        )
                    },
                )
            }
            ResolvedStreamSource::Buffered(data) => Self::open_media_source(
                Box::new(ArcBytesMediaSource::new(data)),
                None,
                None,
                fallback_duration_sec,
            ),
            ResolvedStreamSource::Http(url) => {
                let http_src = HttpRangeMediaSource::open(url, rt, cancel)?;
                let mime = http_src.content_type().map(|s| s.to_string());
                Self::open_media_source(
                    Box::new(http_src),
                    mime.as_deref(),
                    None,
                    fallback_duration_sec,
                )
            }
        }
    }

    pub fn duration_sec(&self) -> f64 {
        self.duration_sec
    }

    /// Переводит контейнерный timestamp `ts` в секунды строго по реальному `time_base`
    /// и исходной частоте дискретизации `src_sample_rate` трека (например, 48000 Гц), а не 44100 Гц.
    #[inline]
    pub fn ts_to_sec(&self, ts: u64) -> f64 {
        if let Some(tb) = self.time_base {
            let t = tb.calc_time(ts);
            (t.seconds as f64) + t.frac
        } else if self.src_sample_rate > 0 {
            (ts as f64) / (self.src_sample_rate as f64)
        } else {
            (ts as f64) / (TARGET_SAMPLE_RATE as f64)
        }
    }

    fn coarse_seek_raw(&mut self, sec: f64) -> Result<f64, String> {
        let clamped = sec.max(0.0);
        let secs = clamped.floor() as u64;
        let frac = clamped - (secs as f64);
        let res = self
            .format
            .seek(
                SeekMode::Coarse,
                SeekTo::Time {
                    time: Time::new(secs, frac),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| format!("seek failed: {e}"))?;
        Ok(self.ts_to_sec(res.actual_ts))
    }

    /// Быстрый двухшаговый seek с проверкой отмены на каждом пакете:
    /// 1) `SeekMode::Coarse` до `target_sec` + проверка реального `actual_ts` через `time_base`.
    /// 2) При перелёте на VBR (`actual_sec > target_sec + 0.5`): корректирующий `Coarse`-seek на
    ///    `target_sec * (target_sec / actual_sec)`.
    /// 3) При недолёте (`actual_sec < target_sec - 0.5`): быстрый пропуск пакетов через
    ///    `format.next_packet()` БЕЗ декодирования PCM, пока `packet_sec < target_sec - 0.25`.
    fn seek_to_accurate(&mut self, target_sec: f64, cancel: &CancelToken) -> Result<f64, String> {
        let target = if self.duration_sec > 1.0 {
            target_sec.clamp(0.0, (self.duration_sec - 0.2).max(0.0))
        } else {
            target_sec.max(0.0)
        };
        if cancel.is_cancelled() {
            return Err("cancelled".to_string());
        }

        let mut actual_sec = self.coarse_seek_raw(target)?;
        if cancel.is_cancelled() {
            return Err("cancelled".to_string());
        }

        // Шаг 3 (коррекция перелёта VBR)
        if actual_sec > target + 0.5 && actual_sec > 0.1 {
            let corrected = (target * (target / actual_sec)).max(0.0);
            if let Ok(a2) = self.coarse_seek_raw(corrected) {
                actual_sec = a2;
            }
        }

        // Шаг 2 (быстрая докрутка пакетами без декодирования PCM при недолёте > 0.5 с)
        if actual_sec < target - 0.5 {
            let mut skipped_packets = 0usize;
            while !cancel.is_cancelled() && actual_sec < target - 0.25 {
                match self.format.next_packet() {
                    Ok(pkt) => {
                        if pkt.track_id() != self.track_id {
                            continue;
                        }
                        actual_sec = self.ts_to_sec(pkt.ts());
                        skipped_packets += 1;
                        // Предохранитель на случай аномального контейнера без прогресса ts
                        if skipped_packets > 25_000 {
                            break;
                        }
                    }
                    Err(SymphoniaError::IoError(ref ioe))
                        if ioe.kind() == std::io::ErrorKind::UnexpectedEof =>
                    {
                        self.eof = true;
                        break;
                    }
                    Err(SymphoniaError::IoError(ref ioe))
                        if ioe.kind() == std::io::ErrorKind::Interrupted =>
                    {
                        return Err("cancelled".to_string());
                    }
                    Err(_) => break,
                }
            }
        }

        self.decoder.reset();
        self.resampler.reset();
        self.eof = false;
        self.consecutive_decode_errs = 0;
        Ok(actual_sec)
    }

    /// Декодирует в `out` (interleaved stereo `f32` `44100 Гц`) минимум `min_frames` кадров.
    pub fn decode_frames(&mut self, out: &mut Vec<f32>, min_frames: usize) -> Result<bool, String> {
        let target_samples = min_frames * TARGET_CHANNELS;
        while out.len() < target_samples {
            if self.eof {
                return Ok(!out.is_empty());
            }
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(ref ioe))
                    if ioe.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.eof = true;
                    return Ok(!out.is_empty());
                }
                Err(SymphoniaError::IoError(ref ioe))
                    if ioe.kind() == std::io::ErrorKind::Interrupted =>
                {
                    return Err("cancelled".to_string());
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => {
                    return Err(format!("next_packet error: {e}"));
                }
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    self.consecutive_decode_errs = 0;
                    let spec = *decoded.spec();
                    let ch = spec.channels.count().max(1);
                    if spec.rate != self.resampler.src_rate || ch != self.resampler.src_channels {
                        self.resampler = StereoResampler::new(spec.rate, ch, TARGET_SAMPLE_RATE);
                    }
                    let cap = decoded.capacity() as u64;
                    let need_realloc = match &self.sample_buf {
                        Some(sb) => sb.capacity() < (cap as usize) * ch,
                        None => true,
                    };
                    if need_realloc {
                        self.sample_buf = Some(SampleBuffer::<f32>::new(cap, spec));
                    }
                    if let Some(sb) = self.sample_buf.as_mut() {
                        sb.copy_interleaved_ref(decoded);
                        self.resampler.push(sb.samples(), out);
                    }
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    self.consecutive_decode_errs += 1;
                    if self.consecutive_decode_errs >= 16 {
                        return Err("too many consecutive decode errors".to_string());
                    }
                }
                Err(SymphoniaError::IoError(ref ioe))
                    if ioe.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.eof = true;
                    return Ok(!out.is_empty());
                }
                Err(e) => {
                    return Err(format!("decode error: {e}"));
                }
            }
        }
        Ok(true)
    }
}

// MARK: - Lock-Free / Non-Blocking Dual-Deck Controller + AutoMix

enum StandbyCmd {
    Start,
    Cancel,
}

enum DeferredFfiOp {
    StopDeck(usize),
    SetVolume(usize, f32),
    SetLowEq(usize, f32),
    SetMidEq(usize, f32),
    SetRate(i32, f32),
    StartDeck {
        deck: usize,
        gen: u64,
        track_id: String,
    },
    PushPcm {
        deck: usize,
        pcm: Vec<f32>,
    },
    SetActiveMeta {
        deck: usize,
        gen: u64,
        track_id: String,
        elapsed: f64,
        duration: f64,
        meta_flags: i32,
    },
}

fn execute_ffi_ops(ops: Vec<DeferredFfiOp>) {
    for op in ops {
        match op {
            DeferredFfiOp::StopDeck(d) => ffi::stop_deck(d),
            DeferredFfiOp::SetVolume(d, v) => ffi::set_volume(d, v),
            DeferredFfiOp::SetLowEq(d, db) => ffi::set_low_eq(d, db),
            DeferredFfiOp::SetMidEq(d, db) => ffi::set_mid_eq(d, db),
            DeferredFfiOp::SetRate(d, r) => ffi::set_rate(d, r),
            DeferredFfiOp::StartDeck {
                deck,
                gen,
                track_id,
            } => ffi::start_deck(
                deck,
                TARGET_SAMPLE_RATE as f64,
                TARGET_CHANNELS,
                gen,
                &track_id,
            ),
            DeferredFfiOp::PushPcm { deck, pcm } => {
                for chunk in pcm.chunks(CHUNK_FRAMES * TARGET_CHANNELS) {
                    if !ffi::push_pcm(deck, chunk) {
                        break;
                    }
                }
            }
            DeferredFfiOp::SetActiveMeta {
                deck,
                gen,
                track_id,
                elapsed,
                duration,
                meta_flags,
            } => ffi::set_active_deck_meta(deck, gen, &track_id, elapsed, duration, meta_flags),
        }
    }
}

/// Выбранный режим перехода между двумя треками на iOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionMode {
    AlbumGapless,
    Beatmatch,
    ShortVocalSafe,
    Crossfade,
    Gapless,
}

impl TransitionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TransitionMode::AlbumGapless => "album_gapless",
            TransitionMode::Beatmatch => "beatmatch",
            TransitionMode::ShortVocalSafe => "short_vocal_safe",
            TransitionMode::Crossfade => "crossfade",
            TransitionMode::Gapless => "gapless",
        }
    }
}

struct DeckSlot {
    gen: u64,
    track_id: String,
    album_name: String,
    url: String,
    duration_sec: f64,
    base_offset_sec: f64,
    active: bool,
    eof_reached: bool,
    deck_gen: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
    preloaded_ready: bool,
    preloaded_pcm: Vec<f32>,
    standby_tx: Option<mpsc::SyncSender<StandbyCmd>>,
    /// Анализ хвоста (уходящая дека — таймкоды в абсолютных секундах трека).
    out_analysis: Option<BeatAnalysis>,
    /// Анализ начала (резервная входящая дека — таймкоды в секундах от начала трека).
    in_analysis: Option<BeatAnalysis>,
    /// Живая оценка конца речи/вокала в финале трека из `StreamingVocalDetector`.
    live_vocal_end_sec: f64,
    /// `true`, если потоковый детектор зафиксировал голос/речь в последние ~5.5 с трека.
    live_tail_has_vocal: bool,
}

impl Default for DeckSlot {
    fn default() -> Self {
        Self {
            gen: 0,
            track_id: String::new(),
            album_name: String::new(),
            url: String::new(),
            duration_sec: 0.0,
            base_offset_sec: 0.0,
            active: false,
            eof_reached: false,
            deck_gen: Arc::new(AtomicU64::new(1)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            preloaded_ready: false,
            preloaded_pcm: Vec::new(),
            standby_tx: None,
            out_analysis: None,
            in_analysis: None,
            live_vocal_end_sec: 0.0,
            live_tail_has_vocal: false,
        }
    }
}

#[derive(Clone)]
struct PendingNextTrack {
    url: String,
    track_id: String,
    album_name: String,
    duration_sec: f64,
    preparing: bool,
    prepared_deck: Option<usize>,
}

struct ActiveCrossfade {
    from_deck: usize,
    to_deck: usize,
    started_at: Instant,
    duration_sec: f32,
    beat_focused: bool,
    enable_vocal_dip: bool,
    bass_swap_center_t: f32,
    /// После завершения кроссфейда плавно вернуть `rate` входящей деки с `from_rate` до `to_rate`.
    post_tempo_recovery: Option<(f32, f32)>,
}

struct ActiveTempoRamp {
    deck: usize,
    from_rate: f32,
    to_rate: f32,
    started_at: Instant,
    duration_sec: f32,
}

struct ControllerState {
    active_deck: usize,
    decks: [DeckSlot; 2],
    crossfade_secs: f32,
    automix_enabled: bool,
    gapless_enabled: bool,
    master_volume: f32,
    playback_rate: f32,
    paused: bool,
    using_fallback_avqueue: bool,
    crossfade: Option<ActiveCrossfade>,
    tempo_ramp: Option<ActiveTempoRamp>,
    pending_next: Option<PendingNextTrack>,
    events: VecDeque<EngineEvent>,
    rt_handle: Option<tokio::runtime::Handle>,
    ticker_started: bool,
    last_time_emit: Instant,
}

impl ControllerState {
    fn new() -> Self {
        Self {
            active_deck: 0,
            decks: [DeckSlot::default(), DeckSlot::default()],
            crossfade_secs: 5.0,
            automix_enabled: true,
            gapless_enabled: true,
            master_volume: 1.0,
            playback_rate: 1.0,
            paused: false,
            using_fallback_avqueue: false,
            crossfade: None,
            tempo_ramp: None,
            pending_next: None,
            events: VecDeque::new(),
            rt_handle: None,
            ticker_started: false,
            last_time_emit: Instant::now(),
        }
    }

    fn push_event(&mut self, ev: EngineEvent) {
        if self.events.len() >= 64 {
            self.events.pop_front();
        }
        self.events.push_back(ev);
    }

    fn push_time_coalesced(&mut self, gen: u64, cur_sec: f64, dur_sec: f64) {
        self.events
            .retain(|e| !matches!(e, EngineEvent::Time { .. }));
        self.push_event(EngineEvent::Time {
            gen,
            cur_sec,
            dur_sec,
        });
    }

    fn reset_deck_slot_pure(&mut self, deck: usize, ffi_ops: &mut Vec<DeferredFfiOp>) -> u64 {
        let slot = &mut self.decks[deck];
        slot.cancel_flag.store(true, Ordering::Release);
        let new_gen = slot.deck_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        if let Some(tx) = slot.standby_tx.take() {
            let _ = tx.try_send(StandbyCmd::Cancel);
        }
        slot.active = false;
        slot.eof_reached = false;
        slot.preloaded_ready = false;
        slot.preloaded_pcm.clear();
        slot.gen = 0;
        slot.track_id.clear();
        slot.album_name.clear();
        slot.url.clear();
        slot.duration_sec = 0.0;
        slot.base_offset_sec = 0.0;
        slot.out_analysis = None;
        slot.in_analysis = None;
        slot.live_vocal_end_sec = 0.0;
        slot.live_tail_has_vocal = false;
        ffi_ops.push(DeferredFfiOp::StopDeck(deck));
        ffi_ops.push(DeferredFfiOp::SetLowEq(deck, 0.0));
        ffi_ops.push(DeferredFfiOp::SetMidEq(deck, 0.0));
        ffi_ops.push(DeferredFfiOp::SetVolume(deck, self.master_volume));
        ffi_ops.push(DeferredFfiOp::SetRate(deck as i32, self.playback_rate));
        new_gen
    }

    fn arm_new_token(&mut self, deck: usize) -> CancelToken {
        let slot = &mut self.decks[deck];
        let flag = Arc::new(AtomicBool::new(false));
        let expected = slot.deck_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        slot.cancel_flag = Arc::clone(&flag);
        CancelToken::new(flag, Arc::clone(&slot.deck_gen), expected)
    }
}

fn controller() -> &'static Arc<Mutex<ControllerState>> {
    static CTRL: OnceLock<Arc<Mutex<ControllerState>>> = OnceLock::new();
    CTRL.get_or_init(|| Arc::new(Mutex::new(ControllerState::new())))
}

fn ensure_ticker_running(ctrl: &Arc<Mutex<ControllerState>>) {
    let should_spawn = {
        let mut st = ctrl.lock().unwrap();
        if st.ticker_started {
            false
        } else {
            st.ticker_started = true;
            true
        }
    };
    if !should_spawn {
        return;
    }
    let ctrl_bg = Arc::clone(ctrl);
    std::thread::Builder::new()
        .name("spotirust-ios-xfade".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(30));
            tick_controller(&ctrl_bg);
        })
        .ok();
}

/// Основной 30 мс цикл мониторинга (0 FFI-вызовов под мьютексом!):
/// 1. Активный equal-power кроссфейд + bass-swap (по биту в режиме AutoMix).
/// 2. Плавный возврат темпа `ratio -> 1.0` после завершения кроссфейда за 7 с.
/// 3. Подготовка второго декодера и фоновый BPM-анализ начала следующего трека за 22 с до конца.
/// 4. Точный запуск AutoMix перехода в ближайшую сильную долю (или короткий кроссфейд 3–4 с).
fn tick_controller(ctrl: &Arc<Mutex<ControllerState>>) {
    let queued_snap = [ffi::queued_frames(0), ffi::queued_frames(1)];
    let played_snap = [ffi::played_frames(0), ffi::played_frames(1)];

    let mut ffi_ops: Vec<DeferredFfiOp> = Vec::new();
    let mut wake_standby_tx: Option<mpsc::SyncSender<StandbyCmd>> = None;
    let mut spawn_standby_args: Option<(usize, String, String, String, f64, bool, bool, tokio::runtime::Handle)> =
        None;

    {
        let mut st = ctrl.lock().unwrap();
        if st.using_fallback_avqueue {
            return;
        }

        // 1. Активный кроссфейд (~33 Гц -> суперплавный фейд, bass-swap и vocal dip на 1500 Гц)
        if let Some(xf) = &st.crossfade {
            if !st.paused {
                let elapsed = xf.started_at.elapsed().as_secs_f32();
                let t = if xf.duration_sec > 0.05 {
                    (elapsed / xf.duration_sec).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let params = crossfade_curve_full(
                    t,
                    xf.bass_swap_center_t,
                    xf.beat_focused,
                    xf.enable_vocal_dip,
                );
                let master = st.master_volume;
                let from_d = xf.from_deck;
                let to_d = xf.to_deck;
                let recovery = xf.post_tempo_recovery;

                let from_done =
                    t >= 1.0 || (st.decks[from_d].eof_reached && queued_snap[from_d] <= 0);
                if from_done {
                    ffi_ops.push(DeferredFfiOp::SetVolume(to_d, master));
                    ffi_ops.push(DeferredFfiOp::SetLowEq(to_d, 0.0));
                    ffi_ops.push(DeferredFfiOp::SetMidEq(to_d, 0.0));
                    st.reset_deck_slot_pure(from_d, &mut ffi_ops);
                    st.crossfade = None;
                    if let Some((from_rate, to_rate)) = recovery {
                        if (from_rate - to_rate).abs() > 0.004 {
                            st.tempo_ramp = Some(ActiveTempoRamp {
                                deck: to_d,
                                from_rate,
                                to_rate,
                                started_at: Instant::now(),
                                duration_sec: TEMPO_RECOVERY_SECS,
                            });
                        }
                    }
                } else {
                    ffi_ops.push(DeferredFfiOp::SetVolume(from_d, params.out_vol * master));
                    ffi_ops.push(DeferredFfiOp::SetLowEq(from_d, params.out_low_db));
                    ffi_ops.push(DeferredFfiOp::SetMidEq(from_d, params.out_mid_db));
                    ffi_ops.push(DeferredFfiOp::SetVolume(to_d, params.in_vol * master));
                    ffi_ops.push(DeferredFfiOp::SetLowEq(to_d, params.in_low_db));
                }
            }
        }

        // 2. Плавный возврат темпа `ratio -> user_playback_rate` за 7 секунд после сведения
        if let Some(ref ramp) = st.tempo_ramp {
            if !st.paused {
                let p = (ramp.started_at.elapsed().as_secs_f32() / ramp.duration_sec).clamp(0.0, 1.0);
                let smooth = p * p * (3.0 - 2.0 * p);
                let cur_rate = ramp.from_rate + (ramp.to_rate - ramp.from_rate) * smooth;
                let deck = ramp.deck;
                ffi_ops.push(DeferredFfiOp::SetRate(deck as i32, cur_rate));
                if p >= 1.0 {
                    st.tempo_ramp = None;
                }
            }
        }

        let active = st.active_deck;
        if st.decks[active].active {
            let gen = st.decks[active].gen;
            let tid = st.decks[active].track_id.clone();
            let dur_sec = st.decks[active].duration_sec;
            let base_off = st.decks[active].base_offset_sec;
            let eof_reached = st.decks[active].eof_reached;
            let played = played_snap[active];
            let queued = queued_snap[active];
            // Фактически проигранные фреймы (выведены через AVAudioPlayerNodeCompletionDataPlayedBack),
            // а не опережающий буфер декодера!
            let cur_sec = base_off + (played as f64) / (TARGET_SAMPLE_RATE as f64);
            let remaining = if dur_sec > 0.5 {
                (dur_sec - cur_sec).max(0.0)
            } else {
                f64::INFINITY
            };

            // Периодическая синхронизация времени (~250 мс)
            if st.last_time_emit.elapsed() >= Duration::from_millis(250) {
                st.last_time_emit = Instant::now();
                st.push_time_coalesced(gen, cur_sec, dur_sec);
                ffi_ops.push(DeferredFfiOp::SetActiveMeta {
                    deck: active,
                    gen,
                    track_id: tid.clone(),
                    elapsed: cur_sec,
                    duration: dur_sec,
                    meta_flags: META_FLAG_NORMAL,
                });
            }

            if !st.paused {
                // 3. За 22 секунды до конца трека — подготавливаем второй декодер + BPM/вокальный анализ интро
                let standby = 1 - active;
                let standby_inactive = !st.decks[standby].active;
                let rt_opt = st.rt_handle.clone();
                let automix_on = st.automix_enabled;
                let active_album = st.decks[active].album_name.clone();
                if st.crossfade.is_none()
                    && remaining <= PRELOAD_TRIGGER_REMAINING_SEC
                    && standby_inactive
                {
                    if let (Some(rt), Some(ref mut next)) = (rt_opt, &mut st.pending_next) {
                        if !next.preparing && next.prepared_deck.is_none() {
                            next.preparing = true;
                            let same_alb = is_same_album(&active_album, &next.album_name);
                            spawn_standby_args = Some((
                                standby,
                                next.url.clone(),
                                next.track_id.clone(),
                                next.album_name.clone(),
                                next.duration_sec,
                                automix_on,
                                same_alb,
                                rt,
                            ));
                        }
                    }
                }

                // 4. Умный выбор режима перехода (Album Gapless / Vocal Clash Protection / AutoMix / Crossfade / Gapless)
                let mut transitioned = false;
                if st.crossfade.is_none() && st.decks[standby].preloaded_ready {
                    let out_an = st.decks[active].out_analysis.clone();
                    let in_an = st.decks[standby].in_analysis.clone();
                    let same_album = is_same_album(&active_album, &st.decks[standby].album_name);

                    // Учитываем тихое аутро уходящего трека, чтобы не сводить в пустоту
                    let effective_end = out_an
                        .as_ref()
                        .map(|a| a.outro_sec)
                        .filter(|&o| o > cur_sec + 1.5 && o <= dur_sec + 0.5)
                        .unwrap_or(dur_sec);
                    let rem_to_end = if effective_end > 0.5 {
                        (effective_end - cur_sec).max(0.0)
                    } else {
                        remaining
                    };

                    let (out_bpm, out_conf) = out_an
                        .as_ref()
                        .map(|a| (a.bpm, a.confidence))
                        .unwrap_or((0.0, 0.0));
                    let (in_bpm, in_conf) = in_an
                        .as_ref()
                        .map(|a| (a.bpm, a.confidence))
                        .unwrap_or((0.0, 0.0));
                    let (adj_in_bpm, bpm_ratio) = beatmatch::match_bpm_ratio(out_bpm, in_bpm);

                    let vocal_end_sec = st.decks[active]
                        .live_vocal_end_sec
                        .max(out_an.as_ref().map(|a| a.vocal_end_sec).unwrap_or(0.0));
                    let out_vocal_in_last_5s = st.decks[active].live_tail_has_vocal
                        || out_an.as_ref().map(|a| a.tail_has_vocal).unwrap_or(false)
                        || (vocal_end_sec > 0.0
                            && vocal_end_sec >= (effective_end - 5.0).max(0.0))
                        || (out_an.is_some() && out_conf < 0.45);
                    let in_vocal_start = in_an.as_ref().map(|a| a.vocal_start_sec).unwrap_or(8.0);
                    let in_has_clean_intro = in_an
                        .as_ref()
                        .map(|a| a.has_clean_intro && a.vocal_start_sec >= 2.5)
                        .unwrap_or(true);
                    let vocal_clash_risk = out_vocal_in_last_5s || !in_has_clean_intro;

                    let (mode, cf_dur, target_in_rate, beat_offset_ms, swap_center_t, enable_vocal_dip, should_fire) =
                        if same_album {
                            // 1. Один альбом -> короткий бесшовный album_gapless (0.28 с), чтобы не резать скиты и аутро
                            let fire = remaining <= 0.30
                                || (eof_reached && queued <= (CHUNK_FRAMES as i64));
                            (
                                TransitionMode::AlbumGapless,
                                0.28f32,
                                st.playback_rate,
                                0.0,
                                0.5,
                                false,
                                fire,
                            )
                        } else if st.crossfade_secs > 0.25 && vocal_clash_risk {
                            // 2. Защита от наложения слов (Vocal Clash Protection):
                            //    ждём конца речи/вокала или последних ~1.2 с и делаем короткий чистый переход 0.8–1.2 с
                            let safe_cf = st.crossfade_secs.clamp(0.8, 1.5).min(1.2);
                            let fire = (vocal_end_sec <= cur_sec + 0.15
                                && rem_to_end <= (safe_cf as f64).max(1.2))
                                || rem_to_end <= 1.2
                                || (eof_reached && queued <= (CHUNK_FRAMES as i64));
                            (
                                TransitionMode::ShortVocalSafe,
                                safe_cf,
                                st.playback_rate,
                                0.0,
                                0.5,
                                true,
                                fire,
                            )
                        } else if st.automix_enabled
                            && st.crossfade_secs > 0.25
                            && out_conf >= 0.45
                            && in_conf >= 0.45
                            && (0.90..=1.10).contains(&bpm_ratio)
                            && effective_end > 12.0
                        {
                            // 3. Полноценный AutoMix (4–8 с в бит): оба трека ритмичные, близкий BPM и без vocal clash
                            let desired_cf = st.crossfade_secs.clamp(4.0, 8.0);
                            let beat_period = if out_bpm >= 60.0 {
                                60.0 / (out_bpm as f64)
                            } else {
                                0.5
                            };
                            let in_window = rem_to_end <= (desired_cf as f64) + beat_period;
                            if in_window {
                                let beat_opt = out_an.as_ref().and_then(|a| {
                                    beatmatch::next_beat_at_or_after(
                                        &a.beat_timestamps,
                                        a.bpm,
                                        (cur_sec - 0.025).max(0.0),
                                        effective_end,
                                    )
                                });
                                let (fire, offset_ms, mid_swap_t) = match beat_opt {
                                    Some(b) if cur_sec >= b - 0.022 => {
                                        let off_ms = (cur_sec - b) * 1000.0;
                                        let mid_sec = cur_sec + (desired_cf as f64) * 0.5;
                                        let mid_beat = out_an
                                            .as_ref()
                                            .and_then(|a| {
                                                beatmatch::next_beat_at_or_after(
                                                    &a.beat_timestamps,
                                                    a.bpm,
                                                    mid_sec - beat_period * 0.5,
                                                    cur_sec + (desired_cf as f64) * 0.78,
                                                )
                                            })
                                            .unwrap_or(mid_sec);
                                        let swap_t = (((mid_beat - cur_sec) / (desired_cf as f64))
                                            as f32)
                                            .clamp(0.32, 0.68);
                                        (true, off_ms, swap_t)
                                    }
                                    _ if rem_to_end <= (desired_cf as f64) - 0.35 => {
                                        (true, 0.0, 0.5)
                                    }
                                    _ => (false, 0.0, 0.5),
                                };
                                (
                                    TransitionMode::Beatmatch,
                                    desired_cf,
                                    (bpm_ratio * st.playback_rate).clamp(0.5, 2.0),
                                    offset_ms,
                                    mid_swap_t,
                                    true,
                                    fire,
                                )
                            } else {
                                (
                                    TransitionMode::Beatmatch,
                                    desired_cf,
                                    st.playback_rate,
                                    0.0,
                                    0.5,
                                    true,
                                    false,
                                )
                            }
                        } else if st.crossfade_secs > 0.25 && effective_end > 8.0 {
                            // 4. Обычный короткий кроссфейд (когда зона стыка чистая, но BPM не совпали или AutoMix выкл)
                            let desired_cf = if st.automix_enabled {
                                st.crossfade_secs.clamp(3.0, 4.0)
                            } else {
                                st.crossfade_secs
                            };
                            let fire = rem_to_end <= (desired_cf as f64);
                            (
                                TransitionMode::Crossfade,
                                desired_cf,
                                st.playback_rate,
                                0.0,
                                0.5,
                                true,
                                fire,
                            )
                        } else {
                            let fire = if st.gapless_enabled {
                                rem_to_end <= 0.18
                                    || (eof_reached && queued <= (CHUNK_FRAMES as i64))
                            } else {
                                eof_reached && queued <= 0
                            };
                            (
                                TransitionMode::Gapless,
                                0.0,
                                st.playback_rate,
                                0.0,
                                0.5,
                                false,
                                fire,
                            )
                        };

                    if should_fire {
                        let next_gen = gen.wrapping_add(1).max(1);
                        let next_tid = st.decks[standby].track_id.clone();
                        let next_dur = st.decks[standby].duration_sec;
                        let entry_off = st.decks[standby].base_offset_sec;
                        let pre_pcm = std::mem::take(&mut st.decks[standby].preloaded_pcm);
                        let master = st.master_volume;
                        let user_rate = st.playback_rate;
                        let use_beatmatch = mode == TransitionMode::Beatmatch;

                        eprintln!(
                            "[iOS-AutoMix] mode={} out_bpm={:.1} in_bpm={:.1} adj_in={:.1} ratio={:.4} beat_offset_ms={:.0} crossfade_dur={:.2}s vocal_end_sec={:.2}s in_vocal_start={:.2}s has_clean_intro={} out_conf={:.2} in_conf={:.2} entry={:.2}s outro={:.2}s same_album={}",
                            mode.as_str(),
                            out_bpm,
                            in_bpm,
                            adj_in_bpm,
                            bpm_ratio,
                            beat_offset_ms,
                            cf_dur,
                            vocal_end_sec,
                            in_vocal_start,
                            in_has_clean_intro,
                            out_conf,
                            in_conf,
                            entry_off,
                            effective_end,
                            same_album
                        );

                        st.decks[standby].gen = next_gen;
                        st.decks[standby].active = true;
                        st.decks[standby].preloaded_ready = false;
                        st.tempo_ramp = None;
                        wake_standby_tx = st.decks[standby].standby_tx.take();

                        if cf_dur > 0.20 {
                            ffi_ops.push(DeferredFfiOp::SetVolume(standby, 0.0));
                            ffi_ops.push(DeferredFfiOp::SetLowEq(
                                standby,
                                if enable_vocal_dip { -12.0 } else { 0.0 },
                            ));
                        } else {
                            ffi_ops.push(DeferredFfiOp::SetVolume(standby, master));
                            ffi_ops.push(DeferredFfiOp::SetLowEq(standby, 0.0));
                        }
                        ffi_ops.push(DeferredFfiOp::SetMidEq(standby, 0.0));
                        ffi_ops.push(DeferredFfiOp::SetRate(standby as i32, target_in_rate));
                        ffi_ops.push(DeferredFfiOp::StartDeck {
                            deck: standby,
                            gen: next_gen,
                            track_id: next_tid.clone(),
                        });
                        ffi_ops.push(DeferredFfiOp::PushPcm {
                            deck: standby,
                            pcm: pre_pcm,
                        });
                        ffi_ops.push(DeferredFfiOp::SetActiveMeta {
                            deck: standby,
                            gen: next_gen,
                            track_id: next_tid.clone(),
                            elapsed: entry_off,
                            duration: next_dur,
                            meta_flags: META_FLAG_PROMOTED,
                        });

                        st.active_deck = standby;
                        st.pending_next = None;
                        st.push_event(EngineEvent::CrossfadeAdvanced {
                            next_gen,
                            track_id: next_tid,
                        });

                        if cf_dur > 0.20 {
                            let post_rec =
                                if use_beatmatch && (target_in_rate - user_rate).abs() > 0.004 {
                                    Some((target_in_rate, user_rate))
                                } else {
                                    None
                                };
                            st.crossfade = Some(ActiveCrossfade {
                                from_deck: active,
                                to_deck: standby,
                                started_at: Instant::now(),
                                duration_sec: cf_dur,
                                beat_focused: use_beatmatch,
                                enable_vocal_dip,
                                bass_swap_center_t: swap_center_t,
                                post_tempo_recovery: post_rec,
                            });
                        } else {
                            st.reset_deck_slot_pure(active, &mut ffi_ops);
                        }
                        transitioned = true;
                    }
                }

                // 5. Естественное окончание трека (если резервная дека не была подготовлена)
                if !transitioned && eof_reached && queued <= 0 && st.crossfade.is_none() {
                    st.reset_deck_slot_pure(active, &mut ffi_ops);
                    st.push_event(EngineEvent::TrackEnded { gen, track_id: tid });
                }
            }
        }
    }

    execute_ffi_ops(ffi_ops);

    if let Some(tx) = wake_standby_tx {
        let _ = tx.try_send(StandbyCmd::Start);
    }

    if let Some((standby_deck, url, tid, alb, dur_sec, automix_on, same_alb, rt)) =
        spawn_standby_args
    {
        spawn_standby_decoder(ctrl, standby_deck, url, tid, alb, dur_sec, automix_on, same_alb, rt);
    }
}

/// Поток подготовки второго декодера на неактивную деку + фоновый BPM/BeatGrid/Vocal анализ (~18 с).
fn spawn_standby_decoder(
    ctrl: &Arc<Mutex<ControllerState>>,
    deck: usize,
    url: String,
    track_id: String,
    album_name: String,
    duration_sec: f64,
    automix_enabled: bool,
    same_album: bool,
    rt: tokio::runtime::Handle,
) {
    let (tx, rx) = mpsc::sync_channel::<StandbyCmd>(1);
    let mut ffi_ops = Vec::new();
    let cancel = {
        let mut st = ctrl.lock().unwrap();
        st.reset_deck_slot_pure(deck, &mut ffi_ops);
        let tok = st.arm_new_token(deck);
        st.decks[deck].url = url.clone();
        st.decks[deck].track_id = track_id.clone();
        st.decks[deck].album_name = album_name;
        st.decks[deck].duration_sec = duration_sec;
        st.decks[deck].standby_tx = Some(tx);
        tok
    };
    execute_ffi_ops(ffi_ops);

    let ctrl_bg = Arc::clone(ctrl);
    let _ = std::thread::Builder::new()
        .name(format!("spotirust-standby-d{deck}"))
        .spawn(move || {
            let resolved = rt.block_on(audio_source::lookup_stream_source(&url, &track_id));
            if cancel.is_cancelled() {
                return;
            }
            let mut dec = match SymphoniaStreamDecoder::open_resolved(
                resolved,
                rt.clone(),
                cancel.clone(),
                duration_sec,
            ) {
                Ok(d) => d,
                Err(e) => {
                    if !cancel.is_cancelled() {
                        eprintln!("[iOS-Engine] standby preload skipped ({track_id}): {e}");
                        let mut st = ctrl_bg.lock().unwrap();
                        if let Some(ref mut next) = st.pending_next {
                            if next.track_id == track_id {
                                next.preparing = false;
                            }
                        }
                    }
                    return;
                }
            };

            let target_decode_frames = if automix_enabled && !same_album {
                INTRO_ANALYSIS_FRAMES
            } else {
                STANDBY_PREBUFFER_FRAMES
            };
            let mut intro_pcm = Vec::with_capacity(target_decode_frames * TARGET_CHANNELS);
            match dec.decode_frames(&mut intro_pcm, target_decode_frames) {
                Ok(true) if !intro_pcm.is_empty() => {}
                Ok(_) | Err(_) => {
                    if !cancel.is_cancelled() {
                        let mut st = ctrl_bg.lock().unwrap();
                        if let Some(ref mut next) = st.pending_next {
                            if next.track_id == track_id {
                                next.preparing = false;
                            }
                        }
                    }
                    return;
                }
            }
            if cancel.is_cancelled() {
                return;
            }

            // Фоновый BPM + Beat Grid + вокальный анализ интро (при одном альбоме НЕ обрезаем интро/интерлюдию!)
            let (in_analysis, start_sec) = if same_album {
                (None, 0.0)
            } else if automix_enabled {
                let an = beatmatch::analyze_pcm_stereo(&intro_pcm, TARGET_SAMPLE_RATE);
                let start = beatmatch::incoming_start_point(&an);
                (Some(an), start)
            } else {
                (None, 0.0)
            };

            let total_intro_frames = intro_pcm.len() / TARGET_CHANNELS;
            let start_frame = ((start_sec * (TARGET_SAMPLE_RATE as f64)).round() as usize)
                .min(total_intro_frames.saturating_sub(CHUNK_FRAMES));
            let start_sample = start_frame * TARGET_CHANNELS;
            let actual_entry_sec = (start_frame as f64) / (TARGET_SAMPLE_RATE as f64);

            // Первые ~1.6 с от точки входа отдаём в `preloaded_pcm` для старта за 0 мс,
            // остаток уже декодированного интро держим локально в этом потоке (без повторного декода!)
            let pre_end_sample =
                (start_sample + STANDBY_PREBUFFER_FRAMES * TARGET_CHANNELS).min(intro_pcm.len());
            let pre_pcm = intro_pcm[start_sample..pre_end_sample].to_vec();
            let leftover_pcm = if pre_end_sample < intro_pcm.len() {
                intro_pcm[pre_end_sample..].to_vec()
            } else {
                Vec::new()
            };
            drop(intro_pcm);

            let final_dur = dec.duration_sec().max(duration_sec);
            let decoded_end_sec = actual_entry_sec
                + ((pre_pcm.len() + leftover_pcm.len()) / TARGET_CHANNELS) as f64
                    / (TARGET_SAMPLE_RATE as f64);

            {
                let mut st = ctrl_bg.lock().unwrap();
                if cancel.is_cancelled() {
                    return;
                }
                st.decks[deck].duration_sec = final_dur;
                st.decks[deck].base_offset_sec = actual_entry_sec;
                st.decks[deck].preloaded_pcm = pre_pcm;
                st.decks[deck].in_analysis = in_analysis.clone();
                st.decks[deck].preloaded_ready = true;
                if let Some(ref mut next) = st.pending_next {
                    if next.track_id == track_id {
                        next.preparing = false;
                        next.prepared_deck = Some(deck);
                    }
                }
                if let Some(ref a) = in_analysis {
                    eprintln!(
                        "[iOS-AutoMix] standby deck {deck} analyzed track={track_id} bpm={:.1} conf={:.2} entry={:.2}s in_vocal_start={:.2}s clean_intro={}",
                        a.bpm, a.confidence, actual_entry_sec, a.vocal_start_sec, a.has_clean_intro
                    );
                }
            }

            loop {
                if cancel.is_cancelled() {
                    return;
                }
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(StandbyCmd::Start) => {
                        if cancel.is_cancelled() {
                            return;
                        }
                        // Сначала отдаём оставшийся уже декодированный хвост интро
                        for chunk in leftover_pcm.chunks(CHUNK_FRAMES * TARGET_CHANNELS) {
                            while !cancel.is_cancelled()
                                && ffi::queued_frames(deck) >= TARGET_BUFFER_FRAMES
                            {
                                std::thread::sleep(Duration::from_millis(25));
                            }
                            if cancel.is_cancelled() || !ffi::push_pcm(deck, chunk) {
                                return;
                            }
                        }
                        stream_decoder_loop(
                            &ctrl_bg,
                            deck,
                            dec,
                            cancel,
                            decoded_end_sec,
                            final_dur,
                        );
                        return;
                    }
                    Ok(StandbyCmd::Cancel) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });
}

/// Основной цикл подачи PCM-чанков в `AVAudioPlayerNode` с поддержанием запаса ~1.8 с.
/// Также собирает окно хвоста (~14 с, начиная за 24 с до конца) и отправляет его на фоновый
/// BPM/BeatGrid/Outro анализ без блокировки декодера.
fn stream_decoder_loop(
    ctrl: &Arc<Mutex<ControllerState>>,
    deck: usize,
    mut dec: SymphoniaStreamDecoder,
    cancel: CancelToken,
    mut decoded_sec: f64,
    dur_sec: f64,
) {
    let mut pcm_buf: Vec<f32> = Vec::with_capacity(CHUNK_FRAMES * TARGET_CHANNELS * 2);
    let tail_capture_start = if dur_sec >= 24.0 {
        (dur_sec - 24.0).max(0.0)
    } else {
        0.0
    };
    let mut tail_buf: Vec<f32> = Vec::new();
    let mut tail_start_sec: Option<f64> = None;
    let mut tail_dispatched = false;
    let vocal_monitor_start = if dur_sec >= 12.0 {
        (dur_sec - 12.0).max(0.0)
    } else {
        0.0
    };
    let mut vocal_det: Option<beatmatch::StreamingVocalDetector> = None;

    while !cancel.is_cancelled() {
        while !cancel.is_cancelled() && ffi::queued_frames(deck) >= TARGET_BUFFER_FRAMES {
            std::thread::sleep(Duration::from_millis(25));
        }
        if cancel.is_cancelled() {
            break;
        }

        pcm_buf.clear();
        match dec.decode_frames(&mut pcm_buf, CHUNK_FRAMES) {
            Ok(true) if !pcm_buf.is_empty() => {
                let chunk_frames = pcm_buf.len() / TARGET_CHANNELS;
                // Живой мониторинг речи/вокала в финальных ~12 с (опережает воспроизведение на ~1.8 с)
                if decoded_sec >= vocal_monitor_start {
                    let det = vocal_det.get_or_insert_with(|| {
                        beatmatch::StreamingVocalDetector::new(TARGET_SAMPLE_RATE, decoded_sec)
                    });
                    if let Some((win_end_sec, true, _mid_ratio)) = det.push_stereo(&pcm_buf) {
                        let tail_thresh = (dur_sec - 5.5).max(0.0);
                        let mut st = ctrl.lock().unwrap();
                        if !cancel.is_cancelled() {
                            if win_end_sec > st.decks[deck].live_vocal_end_sec {
                                st.decks[deck].live_vocal_end_sec = win_end_sec;
                            }
                            if win_end_sec >= tail_thresh {
                                st.decks[deck].live_tail_has_vocal = true;
                            }
                        }
                    }
                }
                // Собираем окно хвоста трека для фонового BPM-анализа AutoMix
                if !tail_dispatched && dur_sec >= 14.0 && decoded_sec >= tail_capture_start {
                    if tail_start_sec.is_none() {
                        tail_start_sec = Some(decoded_sec);
                        tail_buf.reserve(TAIL_ANALYSIS_FRAMES * TARGET_CHANNELS);
                    }
                    tail_buf.extend_from_slice(&pcm_buf);
                    if tail_buf.len() >= TAIL_ANALYSIS_FRAMES * TARGET_CHANNELS {
                        tail_dispatched = true;
                        let pcm_for_bg = std::mem::take(&mut tail_buf);
                        let start_s = tail_start_sec.unwrap_or(tail_capture_start);
                        spawn_tail_bpm_analysis(ctrl, deck, cancel.clone(), pcm_for_bg, start_s);
                    }
                }
                decoded_sec += (chunk_frames as f64) / (TARGET_SAMPLE_RATE as f64);

                for chunk in pcm_buf.chunks(CHUNK_FRAMES * TARGET_CHANNELS) {
                    if cancel.is_cancelled() {
                        return;
                    }
                    if !ffi::push_pcm(deck, chunk) {
                        return;
                    }
                }
            }
            Ok(_) => {
                if !tail_dispatched && tail_buf.len() >= (4 * TARGET_SAMPLE_RATE as usize) * TARGET_CHANNELS {
                    let pcm_for_bg = std::mem::take(&mut tail_buf);
                    let start_s = tail_start_sec.unwrap_or(tail_capture_start);
                    spawn_tail_bpm_analysis(ctrl, deck, cancel.clone(), pcm_for_bg, start_s);
                }
                if !cancel.is_cancelled() {
                    let mut st = ctrl.lock().unwrap();
                    if !cancel.is_cancelled() {
                        st.decks[deck].eof_reached = true;
                    }
                }
                break;
            }
            Err(e) => {
                if cancel.is_cancelled() || e == "cancelled" {
                    break;
                }
                eprintln!("[iOS-Engine] decode stream ended early on deck {deck}: {e}");
                let mut st = ctrl.lock().unwrap();
                if !cancel.is_cancelled() {
                    st.decks[deck].eof_reached = true;
                }
                break;
            }
        }
    }
}

/// Запускает фоновый поток анализа BPM/BeatGrid/Outro для хвоста активного трека.
fn spawn_tail_bpm_analysis(
    ctrl: &Arc<Mutex<ControllerState>>,
    deck: usize,
    cancel: CancelToken,
    pcm: Vec<f32>,
    tail_start_sec: f64,
) {
    let ctrl_bg = Arc::clone(ctrl);
    let _ = std::thread::Builder::new()
        .name(format!("spotirust-bpm-out-d{deck}"))
        .spawn(move || {
            if cancel.is_cancelled() {
                return;
            }
            let mut an = beatmatch::analyze_pcm_stereo(&pcm, TARGET_SAMPLE_RATE);
            if cancel.is_cancelled() {
                return;
            }
            for ts in &mut an.beat_timestamps {
                *ts += tail_start_sec;
            }
            an.entry_sec += tail_start_sec;
            an.outro_sec += tail_start_sec;
            an.vocal_start_sec += tail_start_sec;
            if an.vocal_end_sec > 0.0 {
                an.vocal_end_sec += tail_start_sec;
            }

            eprintln!(
                "[iOS-AutoMix] tail analyzed deck={deck} bpm={:.1} conf={:.2} beats={} outro={:.2}s vocal_end={:.2}s tail_vocal={}",
                an.bpm,
                an.confidence,
                an.beat_timestamps.len(),
                an.outro_sec,
                an.vocal_end_sec,
                an.tail_has_vocal
            );
            let mut st = ctrl_bg.lock().unwrap();
            if !cancel.is_cancelled() {
                if an.vocal_end_sec > st.decks[deck].live_vocal_end_sec {
                    st.decks[deck].live_vocal_end_sec = an.vocal_end_sec;
                }
                if an.tail_has_vocal {
                    st.decks[deck].live_tail_has_vocal = true;
                }
                st.decks[deck].out_analysis = Some(an);
            }
        });
}

/// Запускает воспроизведение трека на iOS (высший приоритет — мгновенно отменяет кроссфейд и обе деки).
pub fn play_track(
    url: String,
    gen: u64,
    track_id: String,
    album_name: String,
    duration_sec: f64,
    resume_sec: f64,
) {
    let ctrl = controller();
    ensure_ticker_running(ctrl);
    let rt = tokio::runtime::Handle::current();

    let mut ffi_ops = Vec::new();
    let (deck, cancel) = {
        let mut st = ctrl.lock().unwrap();
        st.rt_handle = Some(rt.clone());
        st.crossfade = None;
        st.tempo_ramp = None;
        st.pending_next = None;
        st.paused = false;
        st.using_fallback_avqueue = false;
        st.reset_deck_slot_pure(0, &mut ffi_ops);
        st.reset_deck_slot_pure(1, &mut ffi_ops);
        st.active_deck = 0;
        let tok = st.arm_new_token(0);
        st.decks[0].gen = gen;
        st.decks[0].track_id = track_id.clone();
        st.decks[0].album_name = album_name;
        st.decks[0].url = url.clone();
        st.decks[0].duration_sec = duration_sec;
        st.decks[0].base_offset_sec = if resume_sec > 1.0 { resume_sec } else { 0.0 };
        (0usize, tok)
    };
    execute_ffi_ops(ffi_ops);

    let ctrl_bg = Arc::clone(ctrl);
    let _ = std::thread::Builder::new()
        .name(format!("spotirust-play-g{gen}"))
        .spawn(move || {
            let resolved = rt.block_on(audio_source::lookup_stream_source(&url, &track_id));
            if cancel.is_cancelled() {
                return;
            }

            let open_res = SymphoniaStreamDecoder::open_resolved(
                resolved,
                rt.clone(),
                cancel.clone(),
                duration_sec,
            );

            let mut dec = match open_res {
                Ok(mut d) => {
                    if resume_sec > 1.0 {
                        if let Ok(actual) = d.seek_to_accurate(resume_sec, &cancel) {
                            if !cancel.is_cancelled() {
                                let mut st = ctrl_bg.lock().unwrap();
                                if !cancel.is_cancelled() {
                                    st.decks[deck].base_offset_sec = actual;
                                }
                            }
                        }
                    }
                    d
                }
                Err(reason) => {
                    if cancel.is_cancelled() || reason == "cancelled" {
                        return;
                    }
                    activate_avqueue_fallback(
                        &ctrl_bg,
                        deck,
                        &cancel,
                        &url,
                        gen,
                        &track_id,
                        resume_sec,
                        &reason,
                    );
                    return;
                }
            };

            let mut first_pcm = Vec::with_capacity(CHUNK_FRAMES * TARGET_CHANNELS * 4);
            match dec.decode_frames(&mut first_pcm, CHUNK_FRAMES * 3) {
                Ok(true) if !first_pcm.is_empty() => {}
                Ok(_) | Err(_) => {
                    if cancel.is_cancelled() {
                        return;
                    }
                    activate_avqueue_fallback(
                        &ctrl_bg,
                        deck,
                        &cancel,
                        &url,
                        gen,
                        &track_id,
                        resume_sec,
                        "first PCM chunk decode failed",
                    );
                    return;
                }
            }
            if cancel.is_cancelled() {
                return;
            }

            let (master, rate, final_dur, base_off) = {
                let mut st = ctrl_bg.lock().unwrap();
                if cancel.is_cancelled() {
                    return;
                }
                let d = if dec.duration_sec() > 1.0 {
                    dec.duration_sec()
                } else {
                    duration_sec
                };
                st.decks[deck].duration_sec = d;
                st.decks[deck].active = true;
                (
                    st.master_volume,
                    st.playback_rate,
                    d,
                    st.decks[deck].base_offset_sec,
                )
            };

            if cancel.is_cancelled() {
                return;
            }
            ffi::set_volume(deck, master);
            ffi::set_low_eq(deck, 0.0);
            ffi::set_mid_eq(deck, 0.0);
            ffi::set_rate(deck as i32, rate);
            ffi::start_deck(
                deck,
                TARGET_SAMPLE_RATE as f64,
                TARGET_CHANNELS,
                gen,
                &track_id,
            );
            for chunk in first_pcm.chunks(CHUNK_FRAMES * TARGET_CHANNELS) {
                if cancel.is_cancelled() {
                    return;
                }
                if !ffi::push_pcm(deck, chunk) {
                    return;
                }
            }
            ffi::set_active_deck_meta(
                deck,
                gen,
                &track_id,
                base_off,
                final_dur,
                META_FLAG_SEEK_COMPLETE,
            );
            {
                let mut st = ctrl_bg.lock().unwrap();
                if !cancel.is_cancelled() {
                    st.push_event(EngineEvent::Playing(gen));
                    st.push_time_coalesced(gen, base_off, final_dur);
                }
            }

            let initial_decoded_sec =
                base_off + ((first_pcm.len() / TARGET_CHANNELS) as f64) / (TARGET_SAMPLE_RATE as f64);
            stream_decoder_loop(&ctrl_bg, deck, dec, cancel, initial_decoded_sec, final_dur);
        });
}

fn activate_avqueue_fallback(
    ctrl: &Arc<Mutex<ControllerState>>,
    deck: usize,
    cancel: &CancelToken,
    url: &str,
    gen: u64,
    track_id: &str,
    resume_sec: f64,
    reason: &str,
) {
    let pending_next_opt = {
        let mut st = ctrl.lock().unwrap();
        if cancel.is_cancelled() {
            return;
        }
        st.using_fallback_avqueue = true;
        st.decks[deck].active = false;
        st.pending_next.clone()
    };
    eprintln!("[iOS-Engine] fallback to AVQueuePlayer gen={gen} track={track_id}: {reason}");
    media_controls::av_play(url, gen, track_id);
    if resume_sec > 3.0 {
        media_controls::av_seek(resume_sec);
    }
    if let Some(next) = pending_next_opt {
        media_controls::av_preload_next(&next.url, &next.track_id);
    }
}

pub fn preload_next(url: String, track_id: String, album_name: String, duration_sec: f64) {
    let ctrl = controller();
    let rt_opt = tokio::runtime::Handle::try_current().ok();
    let mut ffi_ops = Vec::new();
    let use_fallback = {
        let mut st = ctrl.lock().unwrap();
        if let Some(rt) = rt_opt {
            st.rt_handle = Some(rt);
        }
        if st.using_fallback_avqueue {
            true
        } else {
            let standby = 1 - st.active_deck;
            if st.crossfade.is_none() {
                st.reset_deck_slot_pure(standby, &mut ffi_ops);
            }
            st.pending_next = Some(PendingNextTrack {
                url: url.clone(),
                track_id: track_id.clone(),
                album_name,
                duration_sec,
                preparing: false,
                prepared_deck: None,
            });
            false
        }
    };
    execute_ffi_ops(ffi_ops);
    if use_fallback {
        media_controls::av_preload_next(&url, &track_id);
    }
}

pub fn clear_preload() {
    let ctrl = controller();
    let mut ffi_ops = Vec::new();
    let use_fallback = {
        let mut st = ctrl.lock().unwrap();
        st.pending_next = None;
        if st.crossfade.is_none() {
            let standby = 1 - st.active_deck;
            st.reset_deck_slot_pure(standby, &mut ffi_ops);
        }
        st.using_fallback_avqueue
    };
    execute_ffi_ops(ffi_ops);
    if use_fallback {
        media_controls::av_clear_preload();
    }
}

pub fn pause() {
    let ctrl = controller();
    let use_fallback = {
        let mut st = ctrl.lock().unwrap();
        st.paused = true;
        st.using_fallback_avqueue
    };
    if use_fallback {
        media_controls::av_pause();
    } else {
        ffi::pause();
    }
}

pub fn resume() {
    let ctrl = controller();
    let use_fallback = {
        let mut st = ctrl.lock().unwrap();
        st.paused = false;
        st.using_fallback_avqueue
    };
    if use_fallback {
        media_controls::av_resume();
    } else {
        ffi::resume();
    }
}

pub fn sync_external_pause_state(paused: bool) {
    let mut st = controller().lock().unwrap();
    st.paused = paused;
}

pub fn stop() {
    let ctrl = controller();
    let mut ffi_ops = Vec::new();
    {
        let mut st = ctrl.lock().unwrap();
        st.crossfade = None;
        st.tempo_ramp = None;
        st.pending_next = None;
        st.paused = false;
        st.using_fallback_avqueue = false;
        st.reset_deck_slot_pure(0, &mut ffi_ops);
        st.reset_deck_slot_pure(1, &mut ffi_ops);
    }
    execute_ffi_ops(ffi_ops);
    media_controls::av_stop();
}

/// Мгновенная неблокирующая точная перемотка:
/// 1) Ставит оптимистичный guard в `MPNowPlayingInfoCenter` (`begin_seek`).
/// 2) Инкрементирует атомарное поколение деки и останавливает старую деку вне `Mutex`.
/// 3) В фоновом потоке открывает новый Range-запрос и выполняет двухшаговый `seek_to_accurate`.
pub fn seek(target_sec: f64) {
    let ctrl = controller();
    let rt_opt = tokio::runtime::Handle::try_current().ok();
    let safe_target = target_sec.max(0.0);

    let mut ffi_ops = Vec::new();
    let seek_job = {
        let mut st = ctrl.lock().unwrap();
        if let Some(rt) = rt_opt {
            st.rt_handle = Some(rt);
        }
        if st.using_fallback_avqueue {
            None
        } else {
            let deck = st.active_deck;
            if !st.decks[deck].active || st.decks[deck].url.is_empty() {
                return;
            }
            if let Some(xf) = st.crossfade.take() {
                st.reset_deck_slot_pure(xf.from_deck, &mut ffi_ops);
                ffi_ops.push(DeferredFfiOp::SetVolume(deck, st.master_volume));
                ffi_ops.push(DeferredFfiOp::SetLowEq(deck, 0.0));
                ffi_ops.push(DeferredFfiOp::SetMidEq(deck, 0.0));
            }
            st.tempo_ramp = None;
            let gen = st.decks[deck].gen;
            let url = st.decks[deck].url.clone();
            let tid = st.decks[deck].track_id.clone();
            let dur = st.decks[deck].duration_sec;
            let was_paused = st.paused;
            let master = st.master_volume;
            let rate = st.playback_rate;
            let rt = match st.rt_handle.clone() {
                Some(r) => r,
                None => return,
            };

            st.decks[deck].cancel_flag.store(true, Ordering::Release);
            let new_cancel = st.arm_new_token(deck);
            st.decks[deck].eof_reached = false;
            st.decks[deck].out_analysis = None;
            st.decks[deck].base_offset_sec = safe_target;
            ffi_ops.push(DeferredFfiOp::StopDeck(deck));

            Some((
                deck,
                gen,
                url,
                tid,
                dur,
                was_paused,
                master,
                rate,
                new_cancel,
                rt,
            ))
        }
    };

    let Some((deck, gen, url, tid, dur, was_paused, master, rate, cancel, rt)) = seek_job else {
        media_controls::av_seek(safe_target);
        return;
    };

    // Оптимистично фиксируем позицию на Lock Screen до завершения фонового seek
    let _seek_gen = ffi::begin_seek(safe_target);
    execute_ffi_ops(ffi_ops);

    let ctrl_bg = Arc::clone(ctrl);
    let _ = std::thread::Builder::new()
        .name(format!("spotirust-seek-g{gen}"))
        .spawn(move || {
            let resolved = rt.block_on(audio_source::lookup_stream_source(&url, &tid));
            if cancel.is_cancelled() {
                return;
            }
            let Ok(mut dec) = SymphoniaStreamDecoder::open_resolved(
                resolved,
                rt.clone(),
                cancel.clone(),
                dur,
            ) else {
                return;
            };
            let actual = match dec.seek_to_accurate(safe_target, &cancel) {
                Ok(a) => a,
                Err(_) => return,
            };
            if cancel.is_cancelled() {
                return;
            }
            let mut first_pcm = Vec::with_capacity(CHUNK_FRAMES * TARGET_CHANNELS * 2);
            let _ = dec.decode_frames(&mut first_pcm, CHUNK_FRAMES * 2);
            if cancel.is_cancelled() {
                return;
            }
            let real_dur = if dec.duration_sec() > 1.0 {
                dec.duration_sec()
            } else {
                dur
            };
            let paused_now = {
                let mut st = ctrl_bg.lock().unwrap();
                if cancel.is_cancelled() {
                    return;
                }
                st.decks[deck].base_offset_sec = actual;
                st.decks[deck].duration_sec = real_dur;
                st.decks[deck].active = true;
                st.push_time_coalesced(gen, actual, real_dur);
                st.paused
            };
            if cancel.is_cancelled() {
                return;
            }
            ffi::set_volume(deck, master);
            ffi::set_low_eq(deck, 0.0);
            ffi::set_mid_eq(deck, 0.0);
            ffi::set_rate(deck as i32, rate);
            ffi::start_deck(
                deck,
                TARGET_SAMPLE_RATE as f64,
                TARGET_CHANNELS,
                gen,
                &tid,
            );
            for chunk in first_pcm.chunks(CHUNK_FRAMES * TARGET_CHANNELS) {
                if cancel.is_cancelled() {
                    return;
                }
                if !ffi::push_pcm(deck, chunk) {
                    return;
                }
            }
            if was_paused || paused_now {
                ffi::pause();
            }
            ffi::set_active_deck_meta(
                deck,
                gen,
                &tid,
                actual,
                real_dur,
                META_FLAG_SEEK_COMPLETE,
            );
            let decoded_sec =
                actual + ((first_pcm.len() / TARGET_CHANNELS) as f64) / (TARGET_SAMPLE_RATE as f64);
            stream_decoder_loop(&ctrl_bg, deck, dec, cancel, decoded_sec, real_dur);
        });
}

pub fn set_crossfade_secs(secs: u32) {
    let mut st = controller().lock().unwrap();
    st.crossfade_secs = (secs.min(12)) as f32;
}

pub fn set_automix_enabled(enabled: bool) {
    let mut st = controller().lock().unwrap();
    st.automix_enabled = enabled;
}

pub fn set_gapless_enabled(enabled: bool) {
    let mut st = controller().lock().unwrap();
    st.gapless_enabled = enabled;
}

pub fn set_volume_pct(pct: u32) {
    let vol = (pct.min(100) as f32) / 100.0;
    let active_opt = {
        let mut st = controller().lock().unwrap();
        st.master_volume = vol;
        if st.crossfade.is_none() {
            Some(st.active_deck)
        } else {
            None
        }
    };
    if let Some(active) = active_opt {
        ffi::set_volume(active, vol);
    }
}

pub fn set_playback_rate(rate: f32) {
    let clamped = rate.clamp(0.5, 2.0);
    let use_fallback = {
        let mut st = controller().lock().unwrap();
        st.playback_rate = clamped;
        st.tempo_ramp = None;
        st.using_fallback_avqueue
    };
    ffi::set_rate(-1, clamped);
    if use_fallback {
        media_controls::av_set_rate(clamped as f64);
    }
}

pub fn poll_events() -> Vec<EngineEvent> {
    let mut st = controller().lock().unwrap();
    st.events.drain(..).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossfade_curve_is_steeper_cos2_with_bass_swap_and_vocal_dip() {
        let p0 = crossfade_curve_full(0.0, 0.5, false, true);
        assert!((p0.out_vol - 1.0).abs() < 1e-5);
        assert!(p0.in_vol.abs() < 1e-5);
        assert!(p0.out_low_db.abs() < 1e-5);
        assert!((p0.in_low_db + 12.0).abs() < 1e-5);
        assert!(p0.out_mid_db.abs() < 1e-5);

        // В середине перехода: cos^2(pi/4) = 0.50 (быстрее гасит старый трек), sin(pi/4) = 0.707
        let pm = crossfade_curve_full(0.5, 0.5, false, true);
        assert!((pm.out_vol - 0.5).abs() < 1e-4, "out_vol mid={}", pm.out_vol);
        assert!(
            (pm.in_vol - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4,
            "in_vol mid={}",
            pm.in_vol
        );
        assert!((pm.out_low_db + 6.0).abs() < 1e-4);
        assert!((pm.in_low_db + 6.0).abs() < 1e-4);
        assert!(
            pm.out_mid_db < -1.5 && pm.out_mid_db > -12.0,
            "expected active vocal dip at mid, got {} dB",
            pm.out_mid_db
        );

        // Во второй половине (t = 0.75): старый трек сильно затух (~0.146), вокальный вырез глубокий
        let p75 = crossfade_curve_full(0.75, 0.5, false, true);
        assert!(
            p75.out_vol < 0.16,
            "expected steep cos^2 fade at t=0.75, got {}",
            p75.out_vol
        );
        assert!(
            p75.out_mid_db < -8.0,
            "expected deep vocal dip at t=0.75, got {} dB",
            p75.out_mid_db
        );

        let p1 = crossfade_curve_full(1.0, 0.5, false, true);
        assert!(p1.out_vol.abs() < 1e-5);
        assert!((p1.in_vol - 1.0).abs() < 1e-5);
        assert!((p1.out_low_db + 12.0).abs() < 1e-5);
        assert!(p1.in_low_db.abs() < 1e-5);
        assert!((p1.out_mid_db + 12.0).abs() < 1e-5);

        // При album_gapless (enable_vocal_dip = false) середина остаётся 0 dB
        let pg = crossfade_curve_full(0.75, 0.5, false, false);
        assert!(pg.out_mid_db.abs() < 1e-5);

        for i in 0..=20 {
            let t = (i as f32) / 20.0;
            let (_, _, oe, ie) = crossfade_curve(t);
            assert!((oe + ie + 12.0).abs() < 1e-4, "bass sum mismatch at t={t}");
        }
    }

    #[test]
    fn same_album_helper_compares_trimmed_case_insensitive() {
        assert!(is_same_album("Utopia", "  utopia "));
        assert!(is_same_album("Random Access Memories", "RANDOM ACCESS MEMORIES"));
        assert!(!is_same_album("", ""));
        assert!(!is_same_album("A", "a"));
        assert!(!is_same_album("Utopia", "Astroworld"));
    }

    #[test]
    fn stereo_resampler_preserves_length_ratio_and_channels() {
        let mut r = StereoResampler::new(48_000, 1, 44_100);
        let input: Vec<f32> = (0..4_800).map(|i| (i as f32 * 0.01).sin()).collect();
        let mut out = Vec::new();
        r.push(&input, &mut out);
        let out_frames = out.len() / 2;
        assert!(
            (4_405..=4_415).contains(&out_frames),
            "unexpected resampled frames: {out_frames}"
        );
        for pair in out.chunks_exact(2) {
            assert!((pair[0] - pair[1]).abs() < 1e-6);
        }
    }

    #[test]
    fn deck_cancel_token_invalidates_immediately_on_generation_bump() {
        let mut st = ControllerState::new();
        let tok0 = st.arm_new_token(0);
        let tok1 = st.arm_new_token(1);
        assert!(!tok0.is_cancelled());
        assert!(!tok1.is_cancelled());

        let mut ops = Vec::new();
        st.reset_deck_slot_pure(0, &mut ops);
        assert!(tok0.is_cancelled(), "deck 0 token must cancel immediately");
        assert!(!tok1.is_cancelled(), "deck 1 token must remain active");
        assert!(ops.iter().any(|op| matches!(op, DeferredFfiOp::StopDeck(0))));
    }

    #[test]
    fn symphonia_decodes_and_accurately_seeks_48khz_wav() {
        // 48000 Гц WAV (4 секунды) — проверяем что ts_to_sec и seek используют 48000 Гц, а не 44100 Гц
        let sr = 48_000u32;
        let num_samples = sr * 4;
        let data_bytes = num_samples * 2;
        let mut wav = Vec::with_capacity(44 + data_bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let v =
                ((i as f32 * 440.0 * std::f32::consts::TAU / sr as f32).sin() * 16000.0) as i16;
            wav.extend_from_slice(&v.to_le_bytes());
        }

        let src = Box::new(ArcBytesMediaSource::new(Arc::new(wav)));
        let mut dec =
            SymphoniaStreamDecoder::open_media_source(src, Some("audio/wav"), Some("wav"), 0.0)
                .expect("WAV probe/open must succeed");
        assert!(
            (dec.duration_sec() - 4.0).abs() < 0.05,
            "48kHz duration must be 4.0s, got {:.3}s",
            dec.duration_sec()
        );

        let tok = CancelToken::new(
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicU64::new(1)),
            1,
        );
        let actual = dec
            .seek_to_accurate(2.5, &tok)
            .expect("accurate seek must succeed");
        assert!(
            (actual - 2.5).abs() < 0.28,
            "accurate seek to 2.5s landed at {actual:.3}s"
        );

        let mut pcm = Vec::new();
        let has_data = dec
            .decode_frames(&mut pcm, 4_000)
            .expect("WAV decode must succeed");
        assert!(has_data);
        assert!(pcm.len() >= 8_000);
    }
}
