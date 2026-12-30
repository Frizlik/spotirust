//! Быстрый беззависимостный детектор BPM, сетки сильных долей (Beat Grid) и тихих
//! участков интро/аутро для режима AutoMix (сведение в бит) на iOS.
//!
//! Алгоритм рассчитан на PCM-окно ~15–20 с (interleaved stereo `f32`, 44100 Гц)
//! и выполняется в фоновом потоке за ~10–20 мс:
//! 1. Моно-даунмикс + полосовой фильтр 50–250 Гц (акцент на бочку/бас) + RMS-огибающая (окно 20 мс).
//! 2. По RMS определяются точка реального входа звука (`entry_sec`, пропуск тихого интро > 0.5 с)
//!    и начало тихого аутро (`outro_sec`).
//! 3. Логарифмический onset envelope (шаг 10 мс = 100 Гц) с вычитанием локального среднего.
//! 4. Автокорреляция в диапазоне 70–175 BPM с параболической интерполяцией пика и оценкой
//!    уверенности `confidence` (0.0..=1.0).
//! 5. Подбор фазы сетки ударов (`beat_timestamps`) с точностью до 5 мс.

#![allow(dead_code)]

use std::f32::consts::PI;

pub const MIN_BPM: f32 = 70.0;
pub const MAX_BPM: f32 = 175.0;
const HOP_MS: f32 = 10.0;
const RMS_FRAME_MS: f32 = 20.0;
const SILENCE_MIN_SKIP_SEC: f64 = 0.5;

/// Результат анализа PCM-окна (хвоста уходящего или начала входящего трека).
#[derive(Clone, Debug)]
pub struct BeatAnalysis {
    /// Доминирующий темп в диапазоне 70–175 BPM (`0.0`, если бит не обнаружен).
    pub bpm: f32,
    /// Уверенность детектора темпа (`0.0..=1.0`).
    pub confidence: f32,
    /// Таймкоды сильных долей / ударов в секундах от начала проанализированного окна.
    pub beat_timestamps: Vec<f64>,
    /// Точка реального входа звука (в секундах от начала окна; > 0 только если тихое интро > 0.5 с).
    pub entry_sec: f64,
    /// Начало тихого аутро (в секундах от начала окна; меньше `window_dur_sec`, если хвост тихий > 0.5 с).
    pub outro_sec: f64,
    /// Полная длительность проанализированного окна в секундах.
    pub window_dur_sec: f64,
}

impl Default for BeatAnalysis {
    fn default() -> Self {
        Self {
            bpm: 0.0,
            confidence: 0.0,
            beat_timestamps: Vec::new(),
            entry_sec: 0.0,
            outro_sec: 0.0,
            window_dur_sec: 0.0,
        }
    }
}

/// Сопоставляет темпы уходящего (`bpm_out`) и входящего (`bpm_in`) треков с учётом
/// кратности 0.5x / 1x / 2x (например, 75 BPM и 150 BPM сводятся к `ratio = 1.0`).
/// Возвращает `(adjusted_in_bpm, ratio = bpm_out / adjusted_in_bpm)`.
pub fn match_bpm_ratio(bpm_out: f32, bpm_in: f32) -> (f32, f32) {
    if !bpm_out.is_finite() || !bpm_in.is_finite() || bpm_out <= 1.0 || bpm_in <= 1.0 {
        return (bpm_in, 1.0);
    }
    let candidates = [bpm_in * 0.5, bpm_in, bpm_in * 2.0];
    let mut best_in = bpm_in;
    let mut best_err = f32::MAX;
    for cand in candidates {
        if cand <= 1.0 {
            continue;
        }
        let ratio = bpm_out / cand;
        let err = (ratio - 1.0).abs();
        if err < best_err {
            best_err = err;
            best_in = cand;
        }
    }
    (best_in, bpm_out / best_in)
}

/// Возвращает первый удар входящего трека не раньше `entry_sec` (или сам `entry_sec`, если бит не найден).
pub fn incoming_start_point(in_an: &BeatAnalysis) -> f64 {
    let entry = in_an.entry_sec.max(0.0);
    if in_an.confidence >= 0.45 && !in_an.beat_timestamps.is_empty() {
        if let Some(&b) = in_an
            .beat_timestamps
            .iter()
            .find(|&&t| t >= (entry - 0.06).max(0.0))
        {
            // Не отрезаем больше 1.5 с полезного звука ради выравнивания первого удара
            if b <= entry + 1.5 {
                return b.max(0.0);
            }
        }
    }
    entry
}

/// Экстраполирует сетку ударов вперёд до `limit_sec` и находит ближайшую сильную долю >= `from_sec`.
pub fn next_beat_at_or_after(
    beat_timestamps: &[f64],
    bpm: f32,
    from_sec: f64,
    limit_sec: f64,
) -> Option<f64> {
    if beat_timestamps.is_empty() || bpm < MIN_BPM * 0.5 {
        return None;
    }
    if let Some(&t) = beat_timestamps.iter().find(|&&t| t >= from_sec) {
        if t <= limit_sec {
            return Some(t);
        }
    }
    let period = 60.0 / (bpm as f64);
    let last = *beat_timestamps.last()?;
    if period <= 0.1 || from_sec < last {
        return None;
    }
    let steps = ((from_sec - last) / period).ceil().max(1.0);
    let next = last + steps * period;
    if next <= limit_sec {
        Some(next)
    } else {
        None
    }
}

/// Анализирует interleaved stereo `f32` PCM-буфер (обычно 15–20 с на частоте 44100 Гц).
pub fn analyze_pcm_stereo(interleaved_stereo: &[f32], sample_rate: u32) -> BeatAnalysis {
    let sr = sample_rate.max(8_000) as f32;
    let total_frames = interleaved_stereo.len() / 2;
    let window_dur_sec = (total_frames as f64) / (sr as f64);
    if total_frames < (sr as usize) * 2 {
        return BeatAnalysis {
            outro_sec: window_dur_sec,
            window_dur_sec,
            ..Default::default()
        };
    }

    // 1. Моно-даунмикс и 50–250 Гц полосовой фильтр (1-pole HPF 50 Гц + 2-stage 1-pole LPF 250 Гц)
    let dt = 1.0 / sr;
    let rc_hp = 1.0 / (2.0 * PI * 50.0);
    let alpha_hp = rc_hp / (rc_hp + dt);
    let rc_lp = 1.0 / (2.0 * PI * 250.0);
    let alpha_lp = dt / (rc_lp + dt);

    let hop_samples = ((sr * (HOP_MS / 1000.0)).round() as usize).max(64);
    let fs_env = sr / (hop_samples as f32);
    let num_hops = total_frames / hop_samples;
    if num_hops < 120 {
        return BeatAnalysis {
            outro_sec: window_dur_sec,
            window_dur_sec,
            ..Default::default()
        };
    }

    let rms_frame_samples = ((sr * (RMS_FRAME_MS / 1000.0)).round() as usize).max(64);
    let num_rms_frames = total_frames / rms_frame_samples;
    let mut rms_vals = Vec::with_capacity(num_rms_frames);

    let mut log_energy = Vec::with_capacity(num_hops);
    let mut hp_prev_x = 0.0f32;
    let mut hp_prev_y = 0.0f32;
    let mut lp1 = 0.0f32;
    let mut lp2 = 0.0f32;

    let mut rms_acc = 0.0f64;
    let mut rms_cnt = 0usize;
    let mut hop_low_acc = 0.0f64;
    let mut hop_full_acc = 0.0f64;
    let mut hop_cnt = 0usize;

    for i in 0..total_frames {
        let l = interleaved_stereo[i * 2];
        let r = interleaved_stereo[i * 2 + 1];
        let m = 0.5 * (l + r);

        // High-pass 50 Hz
        let hp = alpha_hp * (hp_prev_y + m - hp_prev_x);
        hp_prev_x = m;
        hp_prev_y = hp;

        // 2-stage Low-pass 250 Hz
        lp1 += alpha_lp * (hp - lp1);
        lp2 += alpha_lp * (lp1 - lp2);

        let m_sq = (m as f64) * (m as f64);
        let lp_sq = (lp2 as f64) * (lp2 as f64);

        hop_low_acc += lp_sq;
        hop_full_acc += m_sq;
        hop_cnt += 1;
        if hop_cnt == hop_samples {
            let e_low = (hop_low_acc / (hop_samples as f64)) as f32;
            let e_full = (hop_full_acc / (hop_samples as f64)) as f32;
            let weighted = 0.80 * e_low + 0.20 * e_full;
            log_energy.push((1.0 + 120.0 * weighted).ln());
            hop_low_acc = 0.0;
            hop_full_acc = 0.0;
            hop_cnt = 0;
        }

        rms_acc += m_sq;
        rms_cnt += 1;
        if rms_cnt == rms_frame_samples {
            rms_vals.push((rms_acc / (rms_frame_samples as f64)).sqrt() as f32);
            rms_acc = 0.0;
            rms_cnt = 0;
        }
    }

    // 2. Детекция тихого интро (`entry_sec`) и тихого аутро (`outro_sec`) по RMS
    let (entry_sec, outro_sec) = detect_intro_outro(&rms_vals, RMS_FRAME_MS / 1000.0, window_dur_sec);

    // 3. Сглаживание energy-огибающей (2 прохода [0.25, 0.5, 0.25]) подавляет алиасинг
    //    бинауральных биений устойчивых аккордов/пэдов (> 25 Гц), сохраняя ритмические атаки (1–5 Гц).
    let n = log_energy.len();
    for _ in 0..2 {
        let prev = log_energy.clone();
        for i in 1..n.saturating_sub(1) {
            log_energy[i] = 0.25 * prev[i - 1] + 0.5 * prev[i] + 0.25 * prev[i + 1];
        }
    }

    // Onset envelope: положительная производная сглаженной log-energy минус локальное скользящее среднее
    let mut raw_flux = vec![0.0f32; n];
    for i in 1..n {
        let diff = log_energy[i] - log_energy[i - 1];
        if diff > 0.0 {
            raw_flux[i] = diff;
        }
    }

    let mut onset = vec![0.0f32; n];
    let half_win = 7usize; // ~150 мс окно локального среднего
    let mut onset_energy = 0.0f64;
    for i in 0..n {
        let lo = i.saturating_sub(half_win);
        let hi = (i + half_win + 1).min(n);
        let mut sum = 0.0f32;
        for &v in &raw_flux[lo..hi] {
            sum += v;
        }
        let local_mean = sum / ((hi - lo) as f32);
        let val = (raw_flux[i] - local_mean * 1.15).max(0.0);
        onset[i] = val;
        onset_energy += (val as f64) * (val as f64);
    }

    let onset_rms = (onset_energy / (n as f64)).sqrt() as f32;
    if onset_energy < 1e-6 || onset_rms < 0.008 {
        return BeatAnalysis {
            bpm: 0.0,
            confidence: 0.0,
            beat_timestamps: Vec::new(),
            entry_sec,
            outro_sec,
            window_dur_sec,
        };
    }

    // 4. Автокорреляция в диапазоне 70..=175 BPM
    let lag_min = ((60.0 * fs_env / MAX_BPM).floor() as usize).max(10);
    let lag_max = ((60.0 * fs_env / MIN_BPM).ceil() as usize).min(n / 2);
    if lag_max <= lag_min + 2 {
        return BeatAnalysis {
            bpm: 0.0,
            confidence: 0.0,
            beat_timestamps: Vec::new(),
            entry_sec,
            outro_sec,
            window_dur_sec,
        };
    }

    // Считаем нормированную автокорреляцию R[lag] для всех лагов до 2*lag_max (для 2x-гармоники)
    let max_calc_lag = (lag_max * 2 + 2).min(n - 1);
    let mut acf = vec![0.0f32; max_calc_lag + 1];
    for lag in lag_min..=max_calc_lag {
        let count = n - lag;
        if count < 20 {
            continue;
        }
        let mut dot = 0.0f64;
        let mut e1 = 0.0f64;
        let mut e2 = 0.0f64;
        for i in 0..count {
            let a = onset[i] as f64;
            let b = onset[i + lag] as f64;
            dot += a * b;
            e1 += a * a;
            e2 += b * b;
        }
        let denom = (e1 * e2).sqrt();
        if denom > 1e-9 {
            acf[lag] = (dot / denom) as f32;
        }
    }

    // Подбираем лучший лаг с гармонической поддержкой (R[lag] + 0.35*R[2*lag]) и мягким темповым приором
    let mut best_lag = lag_min;
    let mut best_score = -1.0f32;
    let mut acf_values = Vec::with_capacity(lag_max - lag_min + 1);

    for lag in lag_min..=lag_max {
        let r1 = acf[lag];
        acf_values.push(r1);
        let r2 = if lag * 2 <= max_calc_lag {
            acf[lag * 2]
        } else {
            0.0
        };
        let cand_bpm = 60.0 * fs_env / (lag as f32);
        // Очень мягкий гауссов приор вокруг ~118 BPM (амплитуда 0.94..1.0), чтобы при равных гармониках
        // избегать случайных скачков в крайние значения 70/175, но не мешать реальному темпу.
        let z = (cand_bpm - 118.0) / 55.0;
        let prior = 0.94 + 0.06 * (-0.5 * z * z).exp();
        let score = (r1 + 0.35 * r2) * prior;
        if score > best_score {
            best_score = score;
            best_lag = lag;
        }
    }

    // Параболическая интерполяция вокруг лучшего лага для точности < 0.2 BPM
    let refined_lag = if best_lag > lag_min && best_lag < lag_max {
        let y0 = acf[best_lag - 1] as f64;
        let y1 = acf[best_lag] as f64;
        let y2 = acf[best_lag + 1] as f64;
        let denom = y0 - 2.0 * y1 + y2;
        if denom.abs() > 1e-9 && y1 >= y0 && y1 >= y2 {
            let delta = (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5);
            (best_lag as f64) + delta
        } else {
            best_lag as f64
        }
    } else {
        best_lag as f64
    };

    let bpm = ((60.0 * (fs_env as f64)) / refined_lag) as f32;
    let bpm = bpm.clamp(MIN_BPM, MAX_BPM);

    // Оценка уверенности `confidence`: контраст пика относительно медианы + абсолютная сила корреляции
    acf_values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_r = acf_values[acf_values.len() / 2];
    let peak_r = acf[best_lag];
    let contrast = if peak_r > 1e-5 {
        ((peak_r - median_r) / peak_r).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let strength = (peak_r / 0.32).clamp(0.0, 1.0);
    // Гейт по реальной силе транзиентов (подавляет ложную периодичность на ровных дронах/пэдах)
    let transient_scale = (onset_rms / 0.045).clamp(0.0, 1.0);
    let confidence = ((contrast * 0.55 + strength * 0.45) * transient_scale).clamp(0.0, 1.0);

    // 5. Подбор фазы сетки ударов (`beat_timestamps`) с шагом 0.5 кадра (5 мс)
    let period_frames = (60.0 * (fs_env as f64)) / (bpm as f64);
    let phase_steps = ((period_frames * 2.0).ceil() as usize).max(2);
    let mut best_phase = 0.0f64;
    let mut best_phase_score = -1.0f64;

    for s in 0..phase_steps {
        let phi = (s as f64) * 0.5;
        if phi >= period_frames {
            break;
        }
        let mut score = 0.0f64;
        let mut pos = phi;
        while pos < (n as f64) {
            let idx = pos.round() as usize;
            if idx < n {
                score += onset[idx] as f64;
                if idx > 0 {
                    score += 0.45 * (onset[idx - 1] as f64);
                }
                if idx + 1 < n {
                    score += 0.45 * (onset[idx + 1] as f64);
                }
            }
            pos += period_frames;
        }
        if score > best_phase_score {
            best_phase_score = score;
            best_phase = phi;
        }
    }

    let mut beat_timestamps = Vec::new();
    let mut pos = best_phase;
    while pos < (n as f64) {
        let sec = pos / (fs_env as f64);
        if sec <= window_dur_sec {
            beat_timestamps.push(sec);
        }
        pos += period_frames;
    }

    BeatAnalysis {
        bpm,
        confidence,
        beat_timestamps,
        entry_sec,
        outro_sec,
        window_dur_sec,
    }
}

fn detect_intro_outro(rms_vals: &[f32], frame_sec: f32, window_dur_sec: f64) -> (f64, f64) {
    if rms_vals.is_empty() {
        return (0.0, window_dur_sec);
    }
    let mut sorted: Vec<f32> = rms_vals.iter().copied().filter(|v| *v > 1e-6).collect();
    if sorted.is_empty() {
        return (0.0, window_dur_sec);
    }
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let ref_rms = sorted[((sorted.len() as f32) * 0.85) as usize % sorted.len()];
    let thresh = (ref_rms * 0.08).max(0.0025);

    // Ищем первый устойчивый активный участок (>= 2 кадра = 40 мс подряд)
    let mut first_active = 0usize;
    let mut found_first = false;
    for i in 0..rms_vals.len().saturating_sub(1) {
        if rms_vals[i] >= thresh && rms_vals[i + 1] >= thresh {
            first_active = i;
            found_first = true;
            break;
        }
    }
    let raw_entry = if found_first {
        (first_active as f64) * (frame_sec as f64)
    } else {
        0.0
    };
    let entry_sec = if raw_entry > SILENCE_MIN_SKIP_SEC {
        (raw_entry - 0.04).max(0.0)
    } else {
        0.0
    };

    // Ищем последний устойчивый активный участок с конца
    let mut last_active = rms_vals.len().saturating_sub(1);
    let mut found_last = false;
    for i in (1..rms_vals.len()).rev() {
        if rms_vals[i] >= thresh && rms_vals[i - 1] >= thresh {
            last_active = i;
            found_last = true;
            break;
        }
    }
    let raw_outro = if found_last {
        ((last_active + 1) as f64) * (frame_sec as f64)
    } else {
        window_dur_sec
    };
    let outro_sec = if window_dur_sec - raw_outro > SILENCE_MIN_SKIP_SEC {
        (raw_outro + 0.04).min(window_dur_sec)
    } else {
        window_dur_sec
    };

    (entry_sec, outro_sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Генерирует синтетический стерео клик-трек с заданным BPM, смещением фазы и тихим интро/аутро.
    fn make_click_track(
        bpm: f32,
        dur_sec: f32,
        phase_sec: f32,
        silent_intro_sec: f32,
        silent_outro_sec: f32,
        sr: u32,
    ) -> Vec<f32> {
        let total = (dur_sec * sr as f32) as usize;
        let mut pcm = vec![0.0f32; total * 2];
        let period = 60.0 / bpm;
        let end_active = (dur_sec - silent_outro_sec).max(silent_intro_sec);

        let mut beat_t = phase_sec;
        while beat_t < end_active {
            if beat_t >= silent_intro_sec {
                let start = (beat_t * sr as f32) as usize;
                // Короткий удар бочки (80 Гц с быстрым экспоненциальным спадом ~70 мс)
                let kick_len = ((0.08 * sr as f32) as usize).min(total.saturating_sub(start));
                for k in 0..kick_len {
                    let t = (k as f32) / (sr as f32);
                    let env = (-t * 42.0).exp();
                    let freq = 60.0 + 90.0 * (-t * 50.0).exp();
                    let sample = (2.0 * PI * freq * t).sin() * env * 0.85;
                    let idx = (start + k) * 2;
                    pcm[idx] += sample;
                    pcm[idx + 1] += sample;
                }
            }
            beat_t += period;
        }
        pcm
    }

    #[test]
    fn detects_120_bpm_and_beat_phase_accurately() {
        let pcm = make_click_track(120.0, 16.0, 0.25, 0.0, 0.0, 44_100);
        let an = analyze_pcm_stereo(&pcm, 44_100);
        assert!(
            (an.bpm - 120.0).abs() < 1.2,
            "expected ~120 BPM, got {:.2} (conf={:.2})",
            an.bpm,
            an.confidence
        );
        assert!(
            an.confidence >= 0.70,
            "expected high confidence, got {:.2}",
            an.confidence
        );
        // Проверяем совпадение ближайшего удара к реальной доле 1.25 с (0.25 + 2*0.5)
        let nearest = an
            .beat_timestamps
            .iter()
            .copied()
            .min_by(|a, b| (a - 1.25).abs().partial_cmp(&(b - 1.25).abs()).unwrap())
            .expect("beat timestamps must be non-empty");
        assert!(
            (nearest - 1.25).abs() < 0.035,
            "beat phase error too large: nearest={nearest:.4}s vs expected 1.25s"
        );
    }

    #[test]
    fn detects_128_bpm_silent_intro_and_outro() {
        let pcm = make_click_track(128.0, 18.0, 0.0, 1.5, 2.0, 44_100);
        let an = analyze_pcm_stereo(&pcm, 44_100);
        assert!(
            (an.bpm - 128.0).abs() < 1.5,
            "expected ~128 BPM, got {:.2} (conf={:.2})",
            an.bpm,
            an.confidence
        );
        assert!(
            an.confidence >= 0.65,
            "expected confidence >= 0.65, got {:.2}",
            an.confidence
        );
        assert!(
            (1.35..=2.05).contains(&an.entry_sec),
            "expected entry_sec near first active kick (~1.5-1.87s), got {:.2}s",
            an.entry_sec
        );
        assert!(
            (15.2..=16.5).contains(&an.outro_sec),
            "expected outro_sec near 16.0s, got {:.2}s",
            an.outro_sec
        );
    }

    #[test]
    fn low_confidence_on_ambient_drone_without_beat() {
        let sr = 44_100usize;
        let total = sr * 12;
        let mut pcm = Vec::with_capacity(total * 2);
        for i in 0..total {
            let t = (i as f32) / (sr as f32);
            let s = 0.2 * (2.0 * PI * 110.0 * t).sin() + 0.1 * (2.0 * PI * 165.0 * t).sin();
            pcm.push(s);
            pcm.push(s);
        }
        let an = analyze_pcm_stereo(&pcm, 44_100);
        assert!(
            an.confidence < 0.35,
            "ambient drone should have low beat confidence, got {:.2}",
            an.confidence
        );
    }

    #[test]
    fn match_bpm_ratio_handles_double_and_half_time() {
        let (adj, ratio) = match_bpm_ratio(75.0, 150.0);
        assert!((adj - 75.0).abs() < 1e-4);
        assert!((ratio - 1.0).abs() < 1e-4);

        let (adj2, ratio2) = match_bpm_ratio(120.0, 128.0);
        assert!((adj2 - 128.0).abs() < 1e-4);
        assert!((ratio2 - (120.0 / 128.0)).abs() < 1e-4);
    }
}
