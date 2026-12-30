//! Нативный двухдековый аудио-движок для iOS на базе `symphonia` + `AVAudioEngine`:
//! - Потоково декодирует MP3 / AAC (M4A) / FLAC / OGG Vorbis / WAV / ALAC в единый PCM-поток
//!   (`f32` stereo, `44100 Гц`) и подаёт чанки в две независимые деки `AVAudioPlayerNode` (A = 0, B = 1)
//!   через `AVAudioUnitTimePitch` (аппаратный темп с сохранением тональности) и `AVAudioUnitEQ`
//!   (low-shelf 150 Гц для мягкого bass-swap при сведении).
//! - Полностью lock-free управление деками: общий `Mutex` НИКОГДА не удерживается во время FFI-вызовов
//!   `AVAudioEngine`, HTTP I/O, декодирования `symphonia` или ожидания буфера (`sleep`).
//! - Каждая дека имеет независимый атомарный токен поколения (`Arc<AtomicU64>`), так что `Next`, `Seek`
//!   и завершение кроссфейда срабатывают мгновенно (< 0.1 мс), а старые потоки/HTTP-запросы отменяются
//!   в фоне не позже чем через 50 мс без `.join()`.
//! - За 15 секунд до конца текущего трека подготавливается второй декодер на неактивной деке.
//! - За `crossfade_secs` до конца запускается вторая дека с equal-power кроссфейдом (`cos`/`sin`)
//!   и мягким bass-swap (`0 -> -12 dB` у уходящего трека, `-12 dB -> 0 dB` у входящего).
//! - Для HLS (`.m3u8`) или нестандартных кодеков автоматически используется `AVQueuePlayer` фолбэк.

#![allow(dead_code)]

use crate::audio_source::{self, ResolvedStreamSource};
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
use symphonia::core::units::Time;

pub const TARGET_SAMPLE_RATE: u32 = 44_100;
pub const TARGET_CHANNELS: usize = 2;
/// ~93 мс на один запланированный `AVAudioPCMBuffer` — плавно и с низкой задержкой на кроссфейде/seek.
const CHUNK_FRAMES: usize = 4_096;
/// Целевой запас вперёд в `AVAudioPlayerNode`: ~1.8 секунды (в диапазоне 1.5–2.0 с).
const TARGET_BUFFER_FRAMES: i64 = 79_380;
/// Предзагрузка и подготовка второго декодера на неактивную деку за 15 секунд до конца трека.
const PRELOAD_TRIGGER_REMAINING_SEC: f64 = 15.0;
/// Начальный преддекодированный запас PCM для резервной деки (~1.6 с), чтобы старт кроссфейда был 0 мс.
const STANDBY_PREBUFFER_FRAMES: usize = 70_560;
/// Размер одной HTTP Range-страницы (совпадает с прогретым head-кэшем локального прокси 256 КБ).
const HTTP_PAGE_SIZE: u64 = 262_144;
/// Максимум кэшированных страниц в RAM на один декодер (~4 МБ).
const HTTP_MAX_CACHED_PAGES: usize = 16;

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
/// Позволяет мгновенно инвалидировать любой поток декодера или HTTP-запрос без блокировок.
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

/// FFI-обёртка к lock-free `SpotiRustDualDeckEngine` в `src/ios_auth.m`
/// (на не-iOS — пустые заглушки, чтобы весь модуль декодера и кроссфейда компилировался и тестировался на Windows).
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
        fn spotirust_engine_pause();
        fn spotirust_engine_resume();
        fn spotirust_engine_stop_deck(deck: c_int);
        fn spotirust_engine_queued_frames(deck: c_int) -> i64;
        fn spotirust_engine_played_frames(deck: c_int) -> i64;
        fn spotirust_engine_set_active_deck_meta(
            deck: c_int,
            play_gen: u64,
            track_id_utf8: *const c_char,
            elapsed_sec: f64,
            duration_sec: f64,
            promoted: c_int,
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

    pub fn set_active_deck_meta(
        deck: usize,
        play_gen: u64,
        track_id: &str,
        elapsed_sec: f64,
        duration_sec: f64,
        promoted: bool,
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
                    if promoted { 1 } else { 0 },
                );
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deck, play_gen, track_id, elapsed_sec, duration_sec, promoted);
        }
    }
}

/// Вычисляет кривые equal-power кроссфейда (`cos`/`sin`) и мягкого bass-swap (`0..-12 dB`)
/// для прогресса перехода `t` в `[0.0, 1.0]`.
pub fn crossfade_curve(t: f32) -> (f32, f32, f32, f32) {
    let x = t.clamp(0.0, 1.0);
    let angle = x * std::f32::consts::FRAC_PI_2;
    let out_vol = angle.cos();
    let in_vol = angle.sin();
    let smooth = x * x * (3.0 - 2.0 * x);
    let out_low_db = -12.0 * smooth;
    let in_low_db = -12.0 * (1.0 - smooth);
    (out_vol, in_vol, out_low_db, in_low_db)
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
/// поддержкой `Seek`, дочитыванием неполных страниц и мгновенной отменой по `CancelToken` (<= 50 мс).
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

    fn fetch_range_chunk(&self, start: u64, end: u64) -> Result<(u16, Option<String>, Option<u64>, Option<u64>, Vec<u8>), String> {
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

                    // Если сервер на page 0 отдал полный 200 OK — раскладываем по страницам сразу
                    if status == 200 && page_idx == 0 && assembled.is_empty() && (body.len() as u64) > HTTP_PAGE_SIZE {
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
                    // Страница пришла неполной (короткий чанк апстрима) — дочитываем остаток в следующей итерации
                }
                Err(e) => {
                    if e == "cancelled" {
                        return Err(e);
                    }
                    last_err = e;
                    if attempt < 2 {
                        // Короткая пауза с проверкой отмены каждые 25 мс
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
        // Если страница в кэше оказалась короче, чем total_len, пробуем перекачать 1 раз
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

/// Декодер `symphonia` поверх файла/буфера/HTTP с автоматическим ресэмплингом в stereo `f32` 44100 Гц.
pub struct SymphoniaStreamDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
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
        let src_rate = codec_params.sample_rate.unwrap_or(TARGET_SAMPLE_RATE);
        let src_channels = codec_params
            .channels
            .map(|c| c.count())
            .unwrap_or(TARGET_CHANNELS)
            .max(1);

        let probed_dur = match (codec_params.n_frames, codec_params.time_base) {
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

    pub fn seek_to(&mut self, target_sec: f64) -> Result<f64, String> {
        let clamped = target_sec.max(0.0);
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
        self.decoder.reset();
        self.resampler.reset();
        self.eof = false;
        self.consecutive_decode_errs = 0;

        let actual = self
            .format
            .tracks()
            .iter()
            .find(|t| t.id == self.track_id)
            .and_then(|t| t.codec_params.time_base)
            .map(|tb| {
                let t = tb.calc_time(res.actual_ts);
                (t.seconds as f64) + t.frac
            })
            .unwrap_or(clamped);
        Ok(actual)
    }

    /// Декодирует в `out` (interleaved stereo `f32` `44100 Гц`) минимум `min_frames` кадров.
    /// Возвращает `Ok(true)` если данные есть, `Ok(false)` при чистом EOF.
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

// MARK: - Lock-Free / Non-Blocking Dual-Deck Controller

enum StandbyCmd {
    Start,
    Cancel,
}

/// Отложенная FFI-операция, выполняемая СТРОГО ПОСЛЕ освобождения `Mutex<ControllerState>`.
enum DeferredFfiOp {
    StopDeck(usize),
    SetVolume(usize, f32),
    SetLowEq(usize, f32),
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
        promoted: bool,
    },
}

fn execute_ffi_ops(ops: Vec<DeferredFfiOp>) {
    for op in ops {
        match op {
            DeferredFfiOp::StopDeck(d) => ffi::stop_deck(d),
            DeferredFfiOp::SetVolume(d, v) => ffi::set_volume(d, v),
            DeferredFfiOp::SetLowEq(d, db) => ffi::set_low_eq(d, db),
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
                promoted,
            } => ffi::set_active_deck_meta(deck, gen, &track_id, elapsed, duration, promoted),
        }
    }
}

struct DeckSlot {
    gen: u64,
    track_id: String,
    url: String,
    duration_sec: f64,
    base_offset_sec: f64,
    active: bool,
    eof_reached: bool,
    /// Постоянный атомарный счётчик поколения деки (инкрементируется при любом stop/seek/switch).
    deck_gen: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
    preloaded_ready: bool,
    preloaded_pcm: Vec<f32>,
    standby_tx: Option<mpsc::SyncSender<StandbyCmd>>,
}

impl Default for DeckSlot {
    fn default() -> Self {
        Self {
            gen: 0,
            track_id: String::new(),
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
        }
    }
}

#[derive(Clone)]
struct PendingNextTrack {
    url: String,
    track_id: String,
    duration_sec: f64,
    preparing: bool,
    prepared_deck: Option<usize>,
}

struct ActiveCrossfade {
    from_deck: usize,
    to_deck: usize,
    started_at: Instant,
    duration_sec: f32,
}

struct ControllerState {
    active_deck: usize,
    decks: [DeckSlot; 2],
    crossfade_secs: f32,
    gapless_enabled: bool,
    master_volume: f32,
    playback_rate: f32,
    paused: bool,
    using_fallback_avqueue: bool,
    crossfade: Option<ActiveCrossfade>,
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
            gapless_enabled: true,
            master_volume: 1.0,
            playback_rate: 1.0,
            paused: false,
            using_fallback_avqueue: false,
            crossfade: None,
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

    /// Чисто in-memory отмена деки (0 FFI-вызовов под мьютексом!):
    /// инкрементирует атомарное поколение деки и возвращает отложенные FFI-операции.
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
        slot.url.clear();
        slot.duration_sec = 0.0;
        slot.base_offset_sec = 0.0;
        ffi_ops.push(DeferredFfiOp::StopDeck(deck));
        ffi_ops.push(DeferredFfiOp::SetLowEq(deck, 0.0));
        ffi_ops.push(DeferredFfiOp::SetVolume(deck, self.master_volume));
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
            std::thread::sleep(Duration::from_millis(40));
            tick_controller(&ctrl_bg);
        })
        .ok();
}

/// Основной 40 мс цикл мониторинга (НИКОГДА не вызывает FFI внутри `Mutex`!):
/// 1. Обновляет equal-power кроссфейд и bass-swap.
/// 2. За 15 с до конца подготавливает второй декодер на неактивной деке.
/// 3. За `crossfade_secs` до конца запускает вторую деку и плавный переход.
/// 4. Синхронизирует `currentTime` с UI и `MPNowPlayingInfoCenter`.
fn tick_controller(ctrl: &Arc<Mutex<ControllerState>>) {
    // Читаем lock-free атомарные счётчики обоих дек ДО захвата Mutex
    let queued_snap = [ffi::queued_frames(0), ffi::queued_frames(1)];
    let played_snap = [ffi::played_frames(0), ffi::played_frames(1)];

    let mut ffi_ops: Vec<DeferredFfiOp> = Vec::new();
    let mut wake_standby_tx: Option<mpsc::SyncSender<StandbyCmd>> = None;
    let mut spawn_standby_args: Option<(usize, String, String, f64, tokio::runtime::Handle)> = None;

    {
        let mut st = ctrl.lock().unwrap();
        if st.using_fallback_avqueue {
            return;
        }

        // 1. Активный кроссфейд (~25 Гц -> 125 плавных шагов за 5 с)
        if let Some(xf) = &st.crossfade {
            if !st.paused {
                let elapsed = xf.started_at.elapsed().as_secs_f32();
                let t = if xf.duration_sec > 0.05 {
                    (elapsed / xf.duration_sec).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let (out_vol, in_vol, out_low_db, in_low_db) = crossfade_curve(t);
                let master = st.master_volume;
                let from_d = xf.from_deck;
                let to_d = xf.to_deck;

                let from_done = t >= 1.0
                    || (st.decks[from_d].eof_reached && queued_snap[from_d] <= 0);
                if from_done {
                    ffi_ops.push(DeferredFfiOp::SetVolume(to_d, master));
                    ffi_ops.push(DeferredFfiOp::SetLowEq(to_d, 0.0));
                    st.reset_deck_slot_pure(from_d, &mut ffi_ops);
                    st.crossfade = None;
                } else {
                    ffi_ops.push(DeferredFfiOp::SetVolume(from_d, out_vol * master));
                    ffi_ops.push(DeferredFfiOp::SetLowEq(from_d, out_low_db));
                    ffi_ops.push(DeferredFfiOp::SetVolume(to_d, in_vol * master));
                    ffi_ops.push(DeferredFfiOp::SetLowEq(to_d, in_low_db));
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
            let cur_sec = base_off + (played as f64) / (TARGET_SAMPLE_RATE as f64);
            let remaining = if dur_sec > 0.5 {
                (dur_sec - cur_sec).max(0.0)
            } else {
                f64::INFINITY
            };

            // 2. Периодическая синхронизация времени (~250 мс)
            if st.last_time_emit.elapsed() >= Duration::from_millis(250) {
                st.last_time_emit = Instant::now();
                st.push_time_coalesced(gen, cur_sec, dur_sec);
                ffi_ops.push(DeferredFfiOp::SetActiveMeta {
                    deck: active,
                    gen,
                    track_id: tid.clone(),
                    elapsed: cur_sec,
                    duration: dur_sec,
                    promoted: false,
                });
            }

            if !st.paused {
                // 3. За 15 секунд до конца трека — подготавливаем второй декодер на неактивную деку
                let standby = 1 - active;
                let standby_inactive = !st.decks[standby].active;
                let rt_opt = st.rt_handle.clone();
                if st.crossfade.is_none()
                    && remaining <= PRELOAD_TRIGGER_REMAINING_SEC
                    && standby_inactive
                {
                    if let (Some(rt), Some(ref mut next)) = (rt_opt, &mut st.pending_next) {
                        if !next.preparing && next.prepared_deck.is_none() {
                            next.preparing = true;
                            spawn_standby_args = Some((
                                standby,
                                next.url.clone(),
                                next.track_id.clone(),
                                next.duration_sec,
                                rt,
                            ));
                        }
                    }
                }

                // 4. Триггер кроссфейда или бесшовного gapless-перехода
                let mut transitioned = false;
                if st.crossfade.is_none() && st.decks[standby].preloaded_ready {
                    let cf_setting = st.crossfade_secs;
                    let cf_dur = if cf_setting > 0.25 && dur_sec > (cf_setting as f64) + 4.0 {
                        cf_setting
                    } else {
                        0.0
                    };
                    let trigger_by_time = if cf_dur > 0.25 {
                        remaining <= (cf_dur as f64)
                    } else if st.gapless_enabled {
                        remaining <= 0.18 || (eof_reached && queued <= (CHUNK_FRAMES as i64))
                    } else {
                        eof_reached && queued <= 0
                    };

                    if trigger_by_time {
                        let next_gen = gen.wrapping_add(1).max(1);
                        let next_tid = st.decks[standby].track_id.clone();
                        let next_dur = st.decks[standby].duration_sec;
                        let pre_pcm = std::mem::take(&mut st.decks[standby].preloaded_pcm);
                        let rate = st.playback_rate;
                        let master = st.master_volume;

                        st.decks[standby].gen = next_gen;
                        st.decks[standby].active = true;
                        st.decks[standby].preloaded_ready = false;
                        st.decks[standby].base_offset_sec = 0.0;
                        wake_standby_tx = st.decks[standby].standby_tx.take();

                        if cf_dur > 0.25 {
                            ffi_ops.push(DeferredFfiOp::SetVolume(standby, 0.0));
                            ffi_ops.push(DeferredFfiOp::SetLowEq(standby, -12.0));
                        } else {
                            ffi_ops.push(DeferredFfiOp::SetVolume(standby, master));
                            ffi_ops.push(DeferredFfiOp::SetLowEq(standby, 0.0));
                        }
                        ffi_ops.push(DeferredFfiOp::SetRate(standby as i32, rate));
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
                            elapsed: 0.0,
                            duration: next_dur,
                            promoted: true,
                        });

                        st.active_deck = standby;
                        st.pending_next = None;
                        st.push_event(EngineEvent::CrossfadeAdvanced {
                            next_gen,
                            track_id: next_tid,
                        });

                        if cf_dur > 0.25 {
                            st.crossfade = Some(ActiveCrossfade {
                                from_deck: active,
                                to_deck: standby,
                                started_at: Instant::now(),
                                duration_sec: cf_dur,
                            });
                        } else {
                            st.reset_deck_slot_pure(active, &mut ffi_ops);
                        }
                        transitioned = true;
                    }
                }

                // 5. Естественное окончание трека (только для текущей активной деки и без кроссфейда!)
                if !transitioned && eof_reached && queued <= 0 && st.crossfade.is_none() {
                    st.reset_deck_slot_pure(active, &mut ffi_ops);
                    st.push_event(EngineEvent::TrackEnded { gen, track_id: tid });
                }
            }
        }
    } // Mutex<ControllerState> ОСВОБОЖДЁН здесь!

    // Выполняем все lock-free FFI операции ВНЕ мьютекса
    execute_ffi_ops(ffi_ops);

    if let Some(tx) = wake_standby_tx {
        let _ = tx.try_send(StandbyCmd::Start);
    }

    if let Some((standby_deck, url, tid, dur_sec, rt)) = spawn_standby_args {
        spawn_standby_decoder(ctrl, standby_deck, url, tid, dur_sec, rt);
    }
}

/// Поток подготовки второго декодера на неактивную деку.
fn spawn_standby_decoder(
    ctrl: &Arc<Mutex<ControllerState>>,
    deck: usize,
    url: String,
    track_id: String,
    duration_sec: f64,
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

            let mut pre_pcm = Vec::with_capacity(STANDBY_PREBUFFER_FRAMES * TARGET_CHANNELS);
            match dec.decode_frames(&mut pre_pcm, STANDBY_PREBUFFER_FRAMES) {
                Ok(true) if !pre_pcm.is_empty() => {}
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

            {
                let mut st = ctrl_bg.lock().unwrap();
                if cancel.is_cancelled() {
                    return;
                }
                st.decks[deck].duration_sec = dec.duration_sec().max(duration_sec);
                st.decks[deck].preloaded_pcm = pre_pcm;
                st.decks[deck].preloaded_ready = true;
                if let Some(ref mut next) = st.pending_next {
                    if next.track_id == track_id {
                        next.preparing = false;
                        next.prepared_deck = Some(deck);
                    }
                }
                eprintln!("[iOS-Engine] standby deck {deck} armed for crossfade track={track_id}");
            }

            // Ожидаем команды запуска кроссфейда с периодической проверкой токена отмены (50 мс)
            loop {
                if cancel.is_cancelled() {
                    return;
                }
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(StandbyCmd::Start) => {
                        if cancel.is_cancelled() {
                            return;
                        }
                        stream_decoder_loop(&ctrl_bg, deck, dec, cancel);
                        return;
                    }
                    Ok(StandbyCmd::Cancel) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });
}

/// Основной цикл подачи PCM-чанков в `AVAudioPlayerNode` с поддержанием запаса ~1.8 с.
/// Проверяет `cancel` каждые 25 мс, никогда не держит `Mutex` во время декодирования или FFI.
fn stream_decoder_loop(
    ctrl: &Arc<Mutex<ControllerState>>,
    deck: usize,
    mut dec: SymphoniaStreamDecoder,
    cancel: CancelToken,
) {
    let mut pcm_buf: Vec<f32> = Vec::with_capacity(CHUNK_FRAMES * TARGET_CHANNELS * 2);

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
                // Чистый EOF — помечаем ТОЛЬКО если поколение этой деки не изменилось!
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

/// Запускает воспроизведение трека на iOS (высший приоритет — мгновенно отменяет кроссфейд и обе деки).
pub fn play_track(url: String, gen: u64, track_id: String, duration_sec: f64, resume_sec: f64) {
    let ctrl = controller();
    ensure_ticker_running(ctrl);
    let rt = tokio::runtime::Handle::current();

    let mut ffi_ops = Vec::new();
    let (deck, cancel) = {
        let mut st = ctrl.lock().unwrap();
        st.rt_handle = Some(rt.clone());
        st.crossfade = None;
        st.pending_next = None;
        st.paused = false;
        st.using_fallback_avqueue = false;
        st.reset_deck_slot_pure(0, &mut ffi_ops);
        st.reset_deck_slot_pure(1, &mut ffi_ops);
        st.active_deck = 0;
        let tok = st.arm_new_token(0);
        st.decks[0].gen = gen;
        st.decks[0].track_id = track_id.clone();
        st.decks[0].url = url.clone();
        st.decks[0].duration_sec = duration_sec;
        st.decks[0].base_offset_sec = if resume_sec > 1.0 { resume_sec } else { 0.0 };
        (0usize, tok)
    };
    // Lock-free остановка старых дек ВНЕ мьютекса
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
                        if let Ok(actual) = d.seek_to(resume_sec) {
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
                let d = dec.duration_sec().max(duration_sec);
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
            ffi::set_active_deck_meta(deck, gen, &track_id, base_off, final_dur, false);
            {
                let mut st = ctrl_bg.lock().unwrap();
                if !cancel.is_cancelled() {
                    st.push_event(EngineEvent::Playing(gen));
                    st.push_time_coalesced(gen, base_off, final_dur);
                }
            }

            stream_decoder_loop(&ctrl_bg, deck, dec, cancel);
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

/// Регистрирует следующий трек для предзагрузки (за 15 с до конца текущего трека будет поднят второй декодер).
pub fn preload_next(url: String, track_id: String, duration_sec: f64) {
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

/// Мгновенная неблокирующая остановка обеих дек и фолбэка (высший приоритет, 0 блокировок UI).
pub fn stop() {
    let ctrl = controller();
    let mut ffi_ops = Vec::new();
    {
        let mut st = ctrl.lock().unwrap();
        st.crossfade = None;
        st.pending_next = None;
        st.paused = false;
        st.using_fallback_avqueue = false;
        st.reset_deck_slot_pure(0, &mut ffi_ops);
        st.reset_deck_slot_pure(1, &mut ffi_ops);
    }
    execute_ffi_ops(ffi_ops);
    media_controls::av_stop();
}

/// Мгновенная неблокирующая перемотка (высший приоритет):
/// инкрементирует атомарное поколение деки -> lock-free `stop_deck` вне мьютекса ->
/// фоновый поток открывает новый Range-запрос и делает `SeekMode::Coarse`.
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
            // Если шёл кроссфейд — мгновенно отменяем уходящую деку и выравниваем активную
            if let Some(xf) = st.crossfade.take() {
                st.reset_deck_slot_pure(xf.from_deck, &mut ffi_ops);
                ffi_ops.push(DeferredFfiOp::SetVolume(deck, st.master_volume));
                ffi_ops.push(DeferredFfiOp::SetLowEq(deck, 0.0));
            }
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

            // Отменяем предыдущий декодер / seek на этой деке через атомарный токен (0 блокировок!)
            st.decks[deck].cancel_flag.store(true, Ordering::Release);
            let new_cancel = st.arm_new_token(deck);
            st.decks[deck].eof_reached = false;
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
    // Все lock-free FFI-вызовы строго ВНЕ мьютекса!
    execute_ffi_ops(ffi_ops);

    let Some((deck, gen, url, tid, dur, was_paused, master, rate, cancel, rt)) = seek_job else {
        media_controls::av_seek(safe_target);
        return;
    };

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
            let actual = dec.seek_to(safe_target).unwrap_or(safe_target);
            if cancel.is_cancelled() {
                return;
            }
            let mut first_pcm = Vec::with_capacity(CHUNK_FRAMES * TARGET_CHANNELS * 2);
            let _ = dec.decode_frames(&mut first_pcm, CHUNK_FRAMES * 2);
            if cancel.is_cancelled() {
                return;
            }
            let paused_now = {
                let mut st = ctrl_bg.lock().unwrap();
                if cancel.is_cancelled() {
                    return;
                }
                st.decks[deck].base_offset_sec = actual;
                st.decks[deck].active = true;
                st.paused
            };
            if cancel.is_cancelled() {
                return;
            }
            ffi::set_volume(deck, master);
            ffi::set_low_eq(deck, 0.0);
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
            ffi::set_active_deck_meta(deck, gen, &tid, actual, dur, false);
            stream_decoder_loop(&ctrl_bg, deck, dec, cancel);
        });
}

pub fn set_crossfade_secs(secs: u32) {
    let mut st = controller().lock().unwrap();
    st.crossfade_secs = (secs.min(12)) as f32;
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
    fn crossfade_curve_is_equal_power_and_swaps_bass() {
        let (ov0, iv0, oe0, ie0) = crossfade_curve(0.0);
        assert!((ov0 - 1.0).abs() < 1e-5);
        assert!(iv0.abs() < 1e-5);
        assert!(oe0.abs() < 1e-5);
        assert!((ie0 + 12.0).abs() < 1e-5);

        for i in 0..=20 {
            let t = (i as f32) / 20.0;
            let (ov, iv, oe, ie) = crossfade_curve(t);
            let power = ov * ov + iv * iv;
            assert!((power - 1.0).abs() < 1e-5, "power={power} at t={t}");
            assert!((oe + ie + 12.0).abs() < 1e-4, "bass sum mismatch at t={t}");
        }

        let (ov_mid, iv_mid, oe_mid, ie_mid) = crossfade_curve(0.5);
        assert!((ov_mid - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
        assert!((iv_mid - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-4);
        assert!((oe_mid + 6.0).abs() < 1e-4);
        assert!((ie_mid + 6.0).abs() < 1e-4);

        let (ov1, iv1, oe1, ie1) = crossfade_curve(1.0);
        assert!(ov1.abs() < 1e-5);
        assert!((iv1 - 1.0).abs() < 1e-5);
        assert!((oe1 + 12.0).abs() < 1e-5);
        assert!(ie1.abs() < 1e-5);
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
    fn symphonia_decodes_in_memory_wav_to_44100_stereo() {
        let sr = 48_000u32;
        let num_samples = 4_800u32;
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
        let mut pcm = Vec::new();
        let has_data = dec
            .decode_frames(&mut pcm, 4_000)
            .expect("WAV decode must succeed");
        assert!(has_data);
        assert!(
            pcm.len() >= 8_000,
            "expected >= 4000 stereo frames, got {}",
            pcm.len() / 2
        );
    }
}
