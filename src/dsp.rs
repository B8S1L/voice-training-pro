//! Pitch, loudness and resonance analysis, plus session statistics.

use std::f64::consts::PI;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::audio::{AtomicF32, CaptureSource, History};
use crate::i18n::{translate, Lang};

pub const PITCH_MIN: f64 = 50.0;
pub const PITCH_MAX: f64 = 500.0;
pub const DB_FLOOR: f64 = -100.0;
pub const HOP_SECONDS: f64 = 0.02;

const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

type C64 = Complex<f64>;

pub fn rms_dbfs(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return DB_FLOOR;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    let rms = (sum / samples.len() as f64).sqrt();
    if rms <= 1e-5 {
        return DB_FLOOR;
    }
    (20.0 * rms.log10()).max(DB_FLOOR)
}

pub fn hz_to_note(hz: f64) -> (String, f64) {
    match note_parts(hz) {
        Some((name, octave, cents)) => (format!("{name}{octave}"), cents),
        None => ("—".into(), 0.0),
    }
}

/// Note name, octave and cents offset without allocating.
pub fn note_parts(hz: f64) -> Option<(&'static str, i32, f64)> {
    if hz <= 0.0 || !hz.is_finite() {
        return None;
    }
    let midi = 69.0 + 12.0 * (hz / 440.0).log2();
    let nearest = midi.round_ties_even() as i32;
    Some((NOTE_NAMES[nearest.rem_euclid(12) as usize], nearest.div_euclid(12) - 1, (midi - nearest as f64) * 100.0))
}

pub fn midi_to_hz(midi: i32) -> f64 {
    440.0 * 2f64.powf((midi - 69) as f64 / 12.0)
}

pub fn analysis_window_size(sample_rate: u32) -> usize {
    let needed = (2.1 * sample_rate as f64 / PITCH_MIN).ceil() as usize;
    let mut size = 1024;
    while size < needed {
        size *= 2;
    }
    if sample_rate >= 32000 {
        size.max(2048)
    } else {
        size
    }
}

fn mean(x: &[f32]) -> f64 {
    x.iter().map(|&v| v as f64).sum::<f64>() / x.len() as f64
}

fn hann(n: usize) -> Vec<f64> {
    (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / (n - 1) as f64).cos()).collect()
}

fn hamming(n: usize) -> Vec<f64> {
    (0..n).map(|i| 0.54 - 0.46 * (2.0 * PI * i as f64 / (n - 1) as f64).cos()).collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PitchResult {
    pub hz: f64,
    pub confidence: f64,
}

impl PitchResult {
    pub fn voiced(&self) -> bool {
        self.hz > 0.0
    }
}

// ------------------------------------------------------------------ YIN

pub struct YinPitchDetector {
    pub sample_rate: u32,
    pub window_size: usize,
    pub confidence_threshold: f64,
    tau_min: usize,
    tau_max: usize,
    range: (f64, f64),
    integration: usize,
    nfft: usize,
    fwd: Arc<dyn Fft<f64>>,
    inv: Arc<dyn Fft<f64>>,
    scratch: Vec<C64>,
    full: Vec<C64>,
    head: Vec<C64>,
    x: Vec<f64>,
    energy: Vec<f64>,
    diff: Vec<f64>,
    cmnd: Vec<f64>,
}

impl YinPitchDetector {
    pub fn new(sample_rate: u32) -> Self {
        Self::with_range(sample_rate, PITCH_MIN, PITCH_MAX)
    }

    /// Detector for a custom pitch range. `low` must fit inside the analysis window.
    pub fn with_range(sample_rate: u32, low: f64, high: f64) -> Self {
        let window_size = analysis_window_size(sample_rate);
        let sr = sample_rate as f64;
        let tau_min = ((sr / high).floor() as usize).max(2);
        let tau_max = (sr / low).ceil() as usize + 1;
        assert!(tau_max < window_size - 16, "window_size is too small for fmin");
        let integration = window_size - tau_max - 1;
        let nfft = (window_size + integration).next_power_of_two();
        let mut planner = FftPlanner::new();
        let fwd = planner.plan_fft_forward(nfft);
        let inv = planner.plan_fft_inverse(nfft);
        let scratch = vec![C64::default(); fwd.get_inplace_scratch_len().max(inv.get_inplace_scratch_len())];
        Self {
            sample_rate,
            window_size,
            confidence_threshold: 0.80,
            tau_min,
            tau_max,
            range: (low, high),
            integration,
            nfft,
            fwd,
            inv,
            scratch,
            full: vec![C64::default(); nfft],
            head: vec![C64::default(); nfft],
            x: vec![0.0; window_size],
            energy: vec![0.0; window_size + 1],
            diff: vec![0.0; tau_max + 1],
            cmnd: vec![1.0; tau_max + 1],
        }
    }

    fn difference(&mut self) {
        let w = self.integration;
        self.full.fill(C64::default());
        self.head.fill(C64::default());
        for (i, &v) in self.x.iter().enumerate() {
            self.full[i].re = v;
            if i < w {
                self.head[i].re = v;
            }
            self.energy[i + 1] = self.energy[i] + v * v;
        }
        self.fwd.process_with_scratch(&mut self.full, &mut self.scratch);
        self.fwd.process_with_scratch(&mut self.head, &mut self.scratch);
        for (f, h) in self.full.iter_mut().zip(&self.head) {
            *f *= h.conj();
        }
        self.inv.process_with_scratch(&mut self.full, &mut self.scratch);
        let scale = 1.0 / self.nfft as f64;
        let e0 = self.energy[w];
        self.diff[0] = 0.0;
        for tau in 1..=self.tau_max {
            let shifted = self.energy[w + tau] - self.energy[tau];
            let corr = self.full[tau].re * scale;
            self.diff[tau] = (e0 + shifted - 2.0 * corr).max(0.0);
        }
    }

    fn cmndf(&mut self) {
        let mut cum = 0.0;
        self.cmnd[0] = 1.0;
        for tau in 1..=self.tau_max {
            cum += self.diff[tau];
            self.cmnd[tau] = if cum > 1e-12 { self.diff[tau] * tau as f64 / cum } else { 1.0 };
        }
    }

    pub fn detect(&mut self, frame: &[f32]) -> PitchResult {
        assert_eq!(frame.len(), self.window_size);
        let m = mean(frame);
        let mut power = 0.0;
        for (o, &v) in self.x.iter_mut().zip(frame) {
            *o = v as f64 - m;
            power += *o * *o;
        }
        if power < 1e-10 {
            return PitchResult::default();
        }
        self.difference();
        self.cmndf();
        let threshold = 1.0 - self.confidence_threshold.clamp(0.0, 0.999);
        let c = &self.cmnd;
        let Some(mut tau) = (self.tau_min..self.tau_max).find(|&t| c[t] < threshold) else {
            let best = c[self.tau_min..self.tau_max].iter().copied().fold(f64::INFINITY, f64::min);
            let best = if best.is_finite() { best } else { 1.0 };
            return PitchResult { hz: 0.0, confidence: (1.0 - best).max(0.0) };
        };
        if tau == self.tau_min && c[tau - 1] < c[tau] {
            while tau > 2 && c[tau - 1] < c[tau] {
                tau -= 1;
            }
        }
        while tau + 1 < self.tau_max && c[tau + 1] < c[tau] {
            tau += 1;
        }
        let confidence = (1.0 - c[tau]).clamp(0.0, 1.0);
        let hz = self.sample_rate as f64 / parabolic(&self.diff, tau);
        let (low, high) = self.range;
        if hz < low * 0.98 || hz > high * 1.02 {
            return PitchResult { hz: 0.0, confidence };
        }
        PitchResult { hz: hz.clamp(low, high), confidence }
    }
}

fn parabolic(v: &[f64], i: usize) -> f64 {
    if i == 0 || i >= v.len() - 1 {
        return i as f64;
    }
    let (a, b, c) = (v[i - 1], v[i], v[i + 1]);
    let denom = a - 2.0 * b + c;
    if denom.abs() < 1e-15 {
        return i as f64;
    }
    i as f64 + (0.5 * (a - c) / denom).clamp(-1.0, 1.0)
}

// ------------------------------------------------------------------ resonance

/// Levinson-Durbin recursion into `a` (length order + 1).
fn levinson_durbin(r: &[f64], a: &mut [f64]) -> bool {
    if r[0] <= 0.0 {
        return false;
    }
    a.fill(0.0);
    a[0] = 1.0;
    let mut error = r[0];
    for i in 1..a.len() {
        let mut acc = r[i];
        for j in 1..i {
            acc += a[j] * r[i - j];
        }
        let k = -acc / error;
        for j in 1..=(i - 1) / 2 {
            let (p, q) = (a[j], a[i - j]);
            a[j] = p + k * q;
            a[i - j] = q + k * p;
        }
        if i % 2 == 0 {
            a[i / 2] += k * a[i / 2];
        }
        a[i] = k;
        error *= 1.0 - k * k;
        if error <= 0.0 {
            return false;
        }
    }
    true
}

/// Aberth-Ehrlich root finder for a monic polynomial `a` (highest degree first).
fn poly_roots(a: &[f64], roots: &mut [C64]) {
    let n = roots.len();
    for (i, r) in roots.iter_mut().enumerate() {
        let ang = 2.0 * PI * i as f64 / n as f64 + 0.4;
        *r = C64::from_polar(0.9, ang);
    }
    for _ in 0..200 {
        let mut moved = 0.0f64;
        for i in 0..n {
            let z = roots[i];
            let mut p = C64::new(a[0], 0.0);
            let mut dp = C64::default();
            for &c in &a[1..] {
                dp = dp * z + p;
                p = p * z + c;
            }
            if dp.norm_sqr() < 1e-300 {
                continue;
            }
            let ratio = p / dp;
            let mut s = C64::default();
            for (j, &o) in roots.iter().enumerate() {
                if j != i {
                    let d = z - o;
                    if d.norm_sqr() > 1e-300 {
                        s += d.inv();
                    }
                }
            }
            let step = ratio / (1.0 - ratio * s);
            if !step.re.is_finite() || !step.im.is_finite() {
                continue;
            }
            roots[i] -= step;
            moved = moved.max(step.norm());
        }
        if moved < 1e-10 {
            break;
        }
    }
}

pub struct ResonanceAnalyzer {
    window_size: usize,
    window: Vec<f64>,
    bin_hz: f64,
    fft: Arc<dyn Fft<f64>>,
    buf: Vec<C64>,
    scratch: Vec<C64>,
    pub power: Vec<f64>,
    factor: usize,
    lpc_rate: f64,
    order: usize,
    fir: Vec<f64>,
    lpc_x: Vec<f64>,
    lpc_window: Vec<f64>,
    auto: Vec<f64>,
    coeffs: Vec<f64>,
    roots: Vec<C64>,
    /// Bandwidths of the most recent F1 and F2 estimates.
    pub bandwidths: (f64, f64),
    /// Third formant from the most recent estimate, or 0.
    pub f3: f64,
}

impl ResonanceAnalyzer {
    pub fn new(sample_rate: u32, window_size: usize) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(window_size);
        let factor = ((sample_rate as f64 / 11025.0).round_ties_even() as usize).max(1);
        let lpc_rate = sample_rate as f64 / factor as f64;
        let order = (2.0 + lpc_rate / 1000.0) as usize;
        let taps = 8 * factor + 1;
        let cutoff = 0.45 / factor as f64;
        let hw = hamming(taps);
        let mut fir: Vec<f64> = (0..taps)
            .map(|i| {
                let n = i as f64 - (taps - 1) as f64 / 2.0;
                let u = 2.0 * cutoff * n;
                let sinc = if u == 0.0 { 1.0 } else { (PI * u).sin() / (PI * u) };
                2.0 * cutoff * sinc * hw[i]
            })
            .collect();
        let sum: f64 = fir.iter().sum();
        fir.iter_mut().for_each(|v| *v /= sum);
        let lpc_len = window_size.div_ceil(factor);
        Self {
            window_size,
            window: hann(window_size),
            bin_hz: sample_rate as f64 / window_size as f64,
            scratch: vec![C64::default(); fft.get_inplace_scratch_len()],
            fft,
            buf: vec![C64::default(); window_size],
            power: vec![0.0; window_size / 2 + 1],
            factor,
            lpc_rate,
            order,
            fir,
            lpc_x: vec![0.0; lpc_len],
            lpc_window: hamming(lpc_len),
            auto: vec![0.0; order + 1],
            coeffs: vec![0.0; order + 1],
            roots: vec![C64::default(); order],
            bandwidths: (0.0, 0.0),
            f3: 0.0,
        }
    }

    /// Compute the Hann-windowed power spectrum into `self.power`.
    pub fn spectrum(&mut self, frame: &[f32]) {
        let m = mean(frame);
        for ((b, &v), &w) in self.buf.iter_mut().zip(frame).zip(&self.window) {
            *b = C64::new((v as f64 - m) * w, 0.0);
        }
        self.fft.process_with_scratch(&mut self.buf, &mut self.scratch);
        for (p, c) in self.power.iter_mut().zip(&self.buf) {
            *p = c.norm_sqr();
        }
    }

    pub fn high_band_ratio(&self) -> f64 {
        let total: f64 = self.power[1..].iter().sum();
        if total <= 1e-12 {
            return 0.0;
        }
        let split = ((3000.0 / self.bin_hz).ceil() as usize).min(self.power.len());
        self.power[split..].iter().sum::<f64>() / total
    }

    pub fn centroid(&self) -> f64 {
        let lo = (100.0 / self.bin_hz).ceil() as usize;
        let hi = ((5000.0 / self.bin_hz).floor() as usize).min(self.power.len() - 1);
        if lo > hi {
            return 0.0;
        }
        let (mut total, mut weighted) = (0.0, 0.0);
        for i in lo..=hi {
            total += self.power[i];
            weighted += self.power[i] * i as f64 * self.bin_hz;
        }
        if total <= 1e-12 {
            0.0
        } else {
            weighted / total
        }
    }

    pub fn formants(&mut self, frame: &[f32]) -> (f64, f64) {
        let m = mean(frame);
        let n = self.window_size as isize;
        let half = (self.fir.len() / 2) as isize;
        for (k, out) in self.lpc_x.iter_mut().enumerate() {
            let i = (k * self.factor) as isize;
            if self.factor == 1 {
                *out = frame[i as usize] as f64 - m;
                continue;
            }
            let mut acc = 0.0;
            for (t, &h) in self.fir.iter().enumerate() {
                let j = i + half - t as isize;
                if j >= 0 && j < n {
                    acc += h * (frame[j as usize] as f64 - m);
                }
            }
            *out = acc;
        }
        let x = &mut self.lpc_x;
        for i in (1..x.len()).rev() {
            x[i] -= 0.97 * x[i - 1];
        }
        for (v, w) in x.iter_mut().zip(&self.lpc_window) {
            *v *= w;
        }
        for lag in 0..=self.order {
            let mut s = 0.0;
            for i in lag..x.len() {
                s += x[i] * x[i - lag];
            }
            self.auto[lag] = s;
        }
        self.auto[0] *= 1.0001;
        if !levinson_durbin(&self.auto, &mut self.coeffs) {
            return (0.0, 0.0);
        }
        poly_roots(&self.coeffs, &mut self.roots);
        let mut found = [(f64::INFINITY, 0.0); 3];
        for r in &self.roots {
            if r.im <= 0.01 {
                continue;
            }
            let f = r.arg() * self.lpc_rate / (2.0 * PI);
            let bw = -r.norm().max(1e-12).ln() * self.lpc_rate / PI;
            if f > 150.0 && f < self.lpc_rate / 2.0 - 100.0 && bw < 500.0 {
                if let Some(i) = found.iter().position(|p| f < p.0) {
                    found.copy_within(i..2, i + 1);
                    found[i] = (f, bw);
                }
            }
        }
        let [(f1, b1), (f2, b2), (f3, _)] = found;
        self.bandwidths = (b1, b2);
        self.f3 = if f3.is_finite() { f3 } else { 0.0 };
        let fin = |v: f64| if v.is_finite() { v } else { 0.0 };
        (fin(f1), fin(f2))
    }

    /// Strongest power near `hz`, or `None` outside the usable range.
    fn peak_near(&self, hz: f64, spacing: f64) -> Option<f64> {
        let c = hz / self.bin_hz;
        let tol = (0.12 * spacing / self.bin_hz).max(1.0);
        let (lo, hi) = ((c - tol).floor().max(1.0) as usize, (c + tol).ceil() as usize);
        if hi >= self.power.len() || hz > 5000.0 {
            return None;
        }
        Some(self.power[lo..=hi].iter().copied().fold(0.0, f64::max))
    }

    /// How strongly the odd harmonics of `low` stand out, compared with its even
    /// ones. Near 0 means the true pitch is `2 * low`. `None` when undecidable.
    pub fn subharmonic_ratio(&self, low: f64) -> Option<f64> {
        if low / self.bin_hz < 4.0 {
            return None;
        }
        let (mut odd, mut even, mut pairs) = (0.0, 0.0, 0);
        for k in 0..5 {
            let (Some(o), Some(e)) = (self.peak_near(low * (2 * k + 1) as f64, low), self.peak_near(low * (2 * k + 2) as f64, low)) else {
                break;
            };
            odd += o.sqrt();
            even += e.sqrt();
            pairs += 1;
        }
        (pairs >= 2 && even > 1e-9).then(|| odd / even)
    }
}

// ------------------------------------------------------------------ smoothing

pub struct MedianSmoother {
    pub enabled: bool,
    length: usize,
    values: [f64; 16],
    count: usize,
}

impl MedianSmoother {
    pub fn new(length: usize) -> Self {
        Self { enabled: true, length: length.clamp(1, 16), values: [0.0; 16], count: 0 }
    }
    pub fn length(&self) -> usize {
        self.length
    }
    pub fn set_length(&mut self, length: usize) {
        self.length = length.clamp(1, 16);
        if self.count > self.length {
            let drop = self.count - self.length;
            self.values.copy_within(drop..self.count, 0);
            self.count = self.length;
        }
    }
    pub fn reset(&mut self) {
        self.count = 0;
    }
    pub fn push(&mut self, v: f64) -> f64 {
        if v <= 0.0 {
            self.count = 0;
            return 0.0;
        }
        if !self.enabled {
            self.count = 0;
            return v;
        }
        if self.count == self.length {
            self.values.copy_within(1..self.count, 0);
            self.count -= 1;
        }
        self.values[self.count] = v;
        self.count += 1;
        let mut sorted = self.values;
        let s = &mut sorted[..self.count];
        s.sort_unstable_by(f64::total_cmp);
        let n = s.len();
        if n % 2 == 1 {
            s[n / 2]
        } else {
            0.5 * (s[n / 2 - 1] + s[n / 2])
        }
    }
}

// ------------------------------------------------------------------ spectrum

pub const SPECTRUM_BINS: usize = 96;
pub const SPECTRUM_LO: f64 = 60.0;
pub const SPECTRUM_HI: f64 = 6000.0;
pub const SPECTROGRAM_SPAN: f64 = 10.0;
pub const SPECTROGRAM_CEILINGS: [f64; 3] = [2000.0, 4000.0, 6000.0];

pub type SpectrumColumn = [f32; SPECTRUM_BINS];

pub struct SpectrumBinner {
    ranges: [(usize, usize); SPECTRUM_BINS],
    scale: f64,
}

impl SpectrumBinner {
    pub fn new(sample_rate: u32, window_size: usize) -> Self {
        let bins = window_size / 2 + 1;
        let bin_hz = sample_rate as f64 / window_size as f64;
        let edge = |i: usize| {
            let f = SPECTRUM_LO * (SPECTRUM_HI / SPECTRUM_LO).powf(i as f64 / SPECTRUM_BINS as f64);
            ((f / bin_hz).ceil() as usize).min(bins - 1)
        };
        let mut ranges = [(0, 0); SPECTRUM_BINS];
        let last = edge(SPECTRUM_BINS - 1);
        let end = bins.min(edge(SPECTRUM_BINS).max(last + 1));
        for (i, r) in ranges.iter_mut().enumerate() {
            let s = edge(i);
            let mut e = end;
            for j in i + 1..SPECTRUM_BINS {
                if edge(j) > s {
                    e = edge(j);
                    break;
                }
            }
            *r = (s, e.max(s + 1).min(bins));
        }
        Self { ranges, scale: 1.0 / (window_size as f64 / 4.0).powi(2) }
    }

    pub fn apply(&self, power: &[f64]) -> SpectrumColumn {
        let mut out = [0.0; SPECTRUM_BINS];
        for (o, &(s, e)) in out.iter_mut().zip(&self.ranges) {
            let peak = power[s..e].iter().copied().fold(0.0, f64::max);
            let db = 10.0 * (peak * self.scale).max(1e-14).log10();
            *o = ((db + 90.0) / 80.0).clamp(0.0, 1.0) as f32;
        }
        out
    }
}

pub fn hz_to_erb(hz: f64) -> f64 {
    21.4 * (1.0 + 0.00437 * hz).log10()
}

pub fn erb_to_hz(erb: f64) -> f64 {
    (10f64.powf(erb / 21.4) - 1.0) / 0.00437
}

pub fn spectrum_axis(ceiling: f64, erb: bool) -> [f64; SPECTRUM_BINS] {
    let ceiling = ceiling.clamp(SPECTRUM_LO * 2.0, SPECTRUM_HI);
    std::array::from_fn(|i| {
        let frac = (i as f64 + 0.5) / SPECTRUM_BINS as f64;
        if erb {
            let (lo, hi) = (hz_to_erb(SPECTRUM_LO), hz_to_erb(ceiling));
            erb_to_hz(lo + frac * (hi - lo))
        } else {
            SPECTRUM_LO * (ceiling / SPECTRUM_LO).powf(frac)
        }
    })
}

pub fn spectrum_remap(ceiling: f64, erb: bool) -> [usize; SPECTRUM_BINS] {
    spectrum_axis(ceiling, erb).map(|f| {
        let pos = (f / SPECTRUM_LO).ln() / (SPECTRUM_HI / SPECTRUM_LO).ln() * SPECTRUM_BINS as f64;
        (pos.max(0.0) as usize).min(SPECTRUM_BINS - 1)
    })
}

#[derive(Clone, Copy)]
pub struct SpectroColumn {
    pub t: f64,
    pub data: SpectrumColumn,
    pub markers: [f32; 3],
    pub pitch: f32,
    pub dbfs: f32,
}

impl Default for SpectroColumn {
    fn default() -> Self {
        Self { t: f64::NEG_INFINITY, data: [0.0; SPECTRUM_BINS], markers: [0.0; 3], pitch: 0.0, dbfs: 0.0 }
    }
}

pub struct SpectrogramBuffer {
    pub span: f64,
    pub hop: f64,
    columns: Vec<SpectroColumn>,
    head: usize,
    count: usize,
    pub version: u64,
}

impl Default for SpectrogramBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrogramBuffer {
    pub fn new() -> Self {
        let n = (SPECTROGRAM_SPAN / HOP_SECONDS).round() as usize;
        Self { span: SPECTROGRAM_SPAN, hop: HOP_SECONDS, columns: vec![SpectroColumn::default(); n], head: 0, count: 0, version: 0 }
    }
    pub fn capacity(&self) -> usize {
        self.columns.len()
    }
    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn push(&mut self, col: SpectroColumn) {
        self.columns[self.head] = col;
        self.head = (self.head + 1) % self.columns.len();
        self.count = (self.count + 1).min(self.columns.len());
        self.version += 1;
    }
    pub fn push_frame(&mut self, t: f64, f: &AnalysisFrame) {
        self.push(SpectroColumn {
            t,
            data: f.spectrum.unwrap_or([0.0; SPECTRUM_BINS]),
            markers: [f.f1 as f32, f.f2 as f32, f.centroid as f32],
            pitch: f.display_pitch as f32,
            dbfs: f.dbfs as f32,
        });
    }
    pub fn push_gap(&mut self, t: f64) {
        self.push(SpectroColumn { t, dbfs: DB_FLOOR as f32, ..Default::default() });
    }
    /// Column `i` in chronological order.
    pub fn get(&self, i: usize) -> &SpectroColumn {
        let n = self.columns.len();
        &self.columns[(self.head + n - self.count + i) % n]
    }
    pub fn clear(&mut self) {
        self.columns.fill(SpectroColumn::default());
        self.head = 0;
        self.count = 0;
        self.version += 1;
    }
}

// ------------------------------------------------------------------ octave guard

pub struct OctaveGuard {
    pub enabled: bool,
    max_hold: u32,
    trust: f64,
    reference: f64,
    held: u32,
    silent: u32,
    /// Number of frames folded back into the previous octave.
    pub corrected: u64,
}

impl Default for OctaveGuard {
    fn default() -> Self {
        Self { enabled: false, max_hold: 3, trust: 0.95, reference: 0.0, held: 0, silent: 0, corrected: 0 }
    }
}

impl OctaveGuard {
    pub fn reset(&mut self) {
        self.reference = 0.0;
        self.held = 0;
        self.silent = 0;
    }
    /// The pitch an octave jump would be measured against, if `hz` is such a jump.
    pub fn jump_from(&self, hz: f64) -> Option<f64> {
        if !self.enabled || self.reference <= 0.0 || hz <= 0.0 {
            return None;
        }
        let semis = (12.0 * (hz / self.reference).log2()).abs();
        ((semis - 12.0).abs() <= 1.5).then_some(self.reference)
    }

    /// Decide an octave jump from the spectrum. `ratio` compares the odd and even
    /// harmonics of the lower of the two pitches. Clear evidence settles the jump
    /// at once; unclear evidence falls back to the short hold in [`Self::check`].
    pub fn check_with_evidence(&mut self, r: PitchResult, ratio: Option<f64>) -> PitchResult {
        let (Some(reference), Some(ratio)) = (self.jump_from(r.hz), ratio) else { return self.check(r) };
        let up = r.hz > reference;
        let lower_is_real = if ratio > 0.3 {
            true
        } else if ratio < 0.1 {
            false
        } else {
            return self.check(r);
        };
        self.silent = 0;
        if lower_is_real != up {
            // The spectrum confirms the new pitch, so follow it immediately.
            self.held = 0;
            self.reference = r.hz;
            return r;
        }
        let folded = if up { r.hz / 2.0 } else { r.hz * 2.0 };
        if !(PITCH_MIN..=PITCH_MAX).contains(&folded) {
            return self.check(r);
        }
        self.held = 0;
        self.reference = folded;
        self.corrected += 1;
        PitchResult { hz: folded, confidence: r.confidence }
    }

    pub fn check(&mut self, r: PitchResult) -> PitchResult {
        if !self.enabled {
            return r;
        }
        if !r.voiced() {
            self.silent += 1;
            if self.silent > 10 {
                self.reset();
            }
            return r;
        }
        self.silent = 0;
        if self.reference > 0.0 {
            let semis = (12.0 * (r.hz / self.reference).log2()).abs();
            if (semis - 12.0).abs() <= 1.5 && r.confidence < self.trust && self.held < self.max_hold {
                // Fold the frame back into the previous octave instead of discarding it.
                let folded = if r.hz > self.reference { r.hz / 2.0 } else { r.hz * 2.0 };
                if (PITCH_MIN..=PITCH_MAX).contains(&folded) {
                    self.held += 1;
                    self.corrected += 1;
                    return PitchResult { hz: folded, confidence: r.confidence };
                }
            }
        }
        self.held = 0;
        self.reference = r.hz;
        r
    }
}

// ------------------------------------------------------------------ harmonics

pub const HARMONIC_COUNT: usize = 8;
pub const HARMONIC_FLOOR_DB: f32 = -60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Harmonics {
    pub freqs: [f32; HARMONIC_COUNT],
    pub levels_db: [f32; HARMONIC_COUNT],
    pub h1_h2_db: f32,
    /// H1–H2 with the estimated F1 and F2 contributions removed.
    pub corrected_h1_h2_db: f32,
    pub corrected: bool,
}

/// Gain in dB that a two-pole formant resonance adds at `f` (Iseli & Alwan, 2004).
pub fn formant_gain_db(f: f64, formant: f64, bandwidth: f64, fs: f64) -> f64 {
    let r = (-PI * bandwidth / fs).exp();
    let phi = 2.0 * PI * formant / fs;
    let w = 2.0 * PI * f / fs;
    let num = r * r + 1.0 - 2.0 * r * phi.cos();
    let a = r * r + 1.0 - 2.0 * r * (phi - w).cos();
    let b = r * r + 1.0 - 2.0 * r * (phi + w).cos();
    20.0 * (num / (a * b).sqrt()).log10()
}

/// LPC bandwidths are noisy, so keep them near typical vowel values.
fn typical_bandwidth(formant: f64, measured: f64) -> f64 {
    let expected = 80.0 + formant / 20.0;
    if measured <= 0.0 {
        expected
    } else {
        (0.5 * (measured + expected)).clamp(expected * 0.6, expected * 1.6)
    }
}

/// Amount to add to raw H1–H2 to cancel the formant contribution.
pub fn h1_h2_correction(f0: f64, formants: [(f64, f64); 2]) -> Option<f64> {
    if f0 <= 0.0 || formants[0].0 <= 0.0 {
        return None;
    }
    const FS: f64 = 11025.0;
    let mut total = 0.0;
    for (fi, bw) in formants {
        if fi <= 0.0 {
            continue;
        }
        let bw = typical_bandwidth(fi, bw);
        total += formant_gain_db(2.0 * f0, fi, bw, FS) - formant_gain_db(f0, fi, bw, FS);
    }
    Some(total.clamp(-15.0, 15.0))
}

/// Correction that also models F3 and the higher formants and averages over the
/// uncertainty of the F1 estimate, which tames errors when F1 sits on a harmonic.
pub fn vocal_tract_correction(f0: f64, formants: [(f64, f64); 2], f3: f64) -> Option<f64> {
    let [(f1, b1), (f2, b2)] = formants;
    if f0 <= 0.0 || f1 <= 0.0 {
        return None;
    }
    const FS: f64 = 11025.0;
    let width = |f: f64, measured: f64| {
        let expected = 70.0 + f / 15.0;
        if measured <= 0.0 { expected } else { 0.7 * expected + 0.3 * measured.clamp(expected * 0.5, expected * 2.0) }
    };
    let effect = |f: f64, bw: f64| formant_gain_db(2.0 * f0, f, bw, FS) - formant_gain_db(f0, f, bw, FS);
    let spread = (0.25 * f0 / f1).clamp(0.03, 0.12);
    let mut total = 0.0;
    for (o, w) in [(-1.0, 0.2), (-0.5, 0.2), (0.0, 0.2), (0.5, 0.2), (1.0, 0.2)] {
        let f = f1 * (1.0 + o * spread);
        total += w * effect(f, width(f, b1));
    }
    if f2 > 0.0 {
        total += effect(f2, width(f2, b2));
    }
    let f3 = if (1700.0..4000.0).contains(&f3) { f3 } else { (f2 + 600.0).clamp(2600.0, 3900.0) };
    total += effect(f3, 200.0) + effect((f3 + 900.0).max(3700.0), 250.0) + effect((f3 + 1700.0).clamp(4500.0, 5200.0), 300.0);
    Some(total.clamp(-20.0, 20.0))
}

pub fn harmonic_cue(h1_h2_db: f32) -> &'static str {
    if h1_h2_db >= 6.0 {
        "Lighter / softer"
    } else if h1_h2_db <= -3.0 {
        "Heavier / brighter"
    } else {
        "Balanced"
    }
}

/// Cue for formant-corrected H1–H2, which usually sits a little above the raw value.
pub fn corrected_cue(h1_h2_db: f32) -> &'static str {
    harmonic_cue(h1_h2_db - 2.0)
}

pub struct HarmonicTracker {
    bin_hz: f64,
    ceiling: f64,
    alpha: f32,
    pub levels: [f32; HARMONIC_COUNT],
    active: bool,
    f0: f64,
}

impl HarmonicTracker {
    pub fn new(sample_rate: u32, window_size: usize) -> Self {
        let bin_hz = sample_rate as f64 / window_size as f64;
        Self {
            bin_hz,
            ceiling: SPECTRUM_HI.min(sample_rate as f64 / 2.0 - 2.0 * bin_hz),
            alpha: 0.35,
            levels: [HARMONIC_FLOOR_DB; HARMONIC_COUNT],
            active: false,
            f0: 0.0,
        }
    }
    pub fn reset(&mut self) {
        self.levels = [HARMONIC_FLOOR_DB; HARMONIC_COUNT];
        self.active = false;
        self.f0 = 0.0;
    }
    pub fn measure(&self, power: &[f64], f0: f64) -> ([f32; HARMONIC_COUNT], [f64; HARMONIC_COUNT]) {
        let mut freqs = [0.0; HARMONIC_COUNT];
        let mut peaks = [0.0; HARMONIC_COUNT];
        if f0 <= 0.0 {
            return (freqs, peaks);
        }
        let spacing = f0 / self.bin_hz;
        let tol = ((0.2 * spacing).round_ties_even() as isize).max(1);
        let tol = tol.min((((spacing - 1.0) / 2.0).floor() as isize).max(0));
        let last = power.len() as isize - 2;
        for k in 1..=HARMONIC_COUNT {
            let target = k as f64 * f0;
            if target > self.ceiling {
                break;
            }
            let centre = (target / self.bin_hz).round_ties_even() as isize;
            let lo = (centre - tol).max(1);
            let hi = (centre + tol).min(last);
            if lo > hi {
                break;
            }
            let mut i = lo as usize;
            for j in lo as usize..=hi as usize {
                if power[j] > power[i] {
                    i = j;
                }
            }
            let l = |v: f64| v.max(1e-20).ln();
            let (a, b, c) = (l(power[i - 1]), l(power[i]), l(power[i + 1]));
            let denom = a - 2.0 * b + c;
            let shift = if denom.abs() < 1e-12 { 0.0 } else { (0.5 * (a - c) / denom).clamp(-0.5, 0.5) };
            freqs[k - 1] = ((i as f64 + shift) * self.bin_hz) as f32;
            peaks[k - 1] = (b - 0.25 * (a - c) * shift).exp();
        }
        (freqs, peaks)
    }
    pub fn update(&mut self, power: &[f64], f0: f64) -> Option<Harmonics> {
        let (freqs, peaks) = self.measure(power, f0);
        if peaks[0] <= 1e-20 {
            self.reset();
            return None;
        }
        let smooth = self.active && (f0 / self.f0 - 1.0).abs() < 0.25;
        for i in 0..HARMONIC_COUNT {
            if freqs[i] <= 0.0 {
                self.levels[i] = HARMONIC_FLOOR_DB;
                continue;
            }
            let db = (10.0 * (peaks[i].max(1e-20) / peaks[0]).log10()).clamp(HARMONIC_FLOOR_DB as f64, 40.0) as f32;
            self.levels[i] = if smooth { self.levels[i] + self.alpha * (db - self.levels[i]) } else { db };
        }
        self.active = true;
        self.f0 = f0;
        let h1_h2_db = if freqs[1] > 0.0 { self.levels[0] - self.levels[1] } else { 0.0 };
        Some(Harmonics { freqs, levels_db: self.levels, h1_h2_db, corrected_h1_h2_db: h1_h2_db, corrected: false })
    }
}

// ------------------------------------------------------------------ analyzer

#[derive(Clone, Copy, Debug, Default)]
pub struct AnalysisFrame {
    pub t: f64,
    pub pitch: f64,
    pub display_pitch: f64,
    pub confidence: f64,
    pub dbfs: f64,
    pub voiced: bool,
    pub gated: bool,
    pub f1: f64,
    pub f2: f64,
    pub centroid: f64,
    pub spectrum: Option<SpectrumColumn>,
    pub harmonics: Option<Harmonics>,
    /// The frame was dominated by the reference tone leaking into the microphone.
    pub bleed: bool,
    /// Leaked reference tone was subtracted before this frame was analysed.
    pub tone_removed: bool,
}

pub struct VoiceAnalyzer {
    pub sample_rate: u32,
    pub window_size: usize,
    pub hop_size: usize,
    pub detector: YinPitchDetector,
    pub resonance: ResonanceAnalyzer,
    binner: SpectrumBinner,
    pub smoother: MedianSmoother,
    pub octave_guard: OctaveGuard,
    pub harmonics: HarmonicTracker,
    pub noise_gate_db: f64,
    /// Frequency of the reference tone while it plays, or 0.
    pub tone_hz: f64,
    f1: f64,
    f2: f64,
    b1: f64,
    b2: f64,
    f3: f64,
    correction: Option<f64>,
    centroid: f64,
    canceller: crate::tone_cancel::ToneCanceller,
    /// Absolute index of the frame's first sample, used to track the tone's phase.
    position: Option<u64>,
    last_pitch: f64,
}

fn ema(prev: f64, v: f64) -> f64 {
    if v <= 0.0 {
        prev
    } else if prev <= 0.0 {
        v
    } else {
        prev + 0.3 * (v - prev)
    }
}

impl VoiceAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let window_size = analysis_window_size(sample_rate);
        Self {
            sample_rate,
            window_size,
            hop_size: ((HOP_SECONDS * sample_rate as f64).round() as usize).max(1),
            detector: YinPitchDetector::new(sample_rate),
            resonance: ResonanceAnalyzer::new(sample_rate, window_size),
            binner: SpectrumBinner::new(sample_rate, window_size),
            smoother: MedianSmoother::new(5),
            octave_guard: OctaveGuard::default(),
            harmonics: HarmonicTracker::new(sample_rate, window_size),
            noise_gate_db: -50.0,
            tone_hz: 0.0,
            f1: 0.0,
            f2: 0.0,
            b1: 0.0,
            b2: 0.0,
            f3: 0.0,
            correction: None,
            centroid: 0.0,
            canceller: crate::tone_cancel::ToneCanceller::new(sample_rate, window_size),
            position: None,
            last_pitch: 0.0,
        }
    }

    /// Analyse a frame that starts at absolute sample `position`.
    pub fn analyze_at(&mut self, frame: &[f32], t: f64, position: u64) -> AnalysisFrame {
        self.position = Some(position);
        let f = self.analyze(frame, t);
        self.position = None;
        f
    }

    fn detect(&mut self, frame: &[f32]) -> PitchResult {
        let mut result = self.detector.detect(frame);
        if result.voiced() && self.resonance.high_band_ratio() > 0.5 {
            result.hz = 0.0;
        }
        result
    }

    pub fn analyze(&mut self, frame: &[f32], t: f64) -> AnalysisFrame {
        use crate::tone_cancel::Cancelled;
        self.canceller.set_tone(self.tone_hz);
        let dbfs = rms_dbfs(frame);
        if dbfs < self.noise_gate_db {
            self.smoother.reset();
            self.harmonics.reset();
            self.last_pitch = 0.0;
            self.octave_guard.check(PitchResult::default());
            return AnalysisFrame { t, dbfs, gated: true, ..Default::default() };
        }
        self.resonance.spectrum(frame);
        let mut column = self.binner.apply(&self.resonance.power);
        let mut result = self.detect(frame);
        let pos = self.position.unwrap_or_else(|| (t.max(0.0) * self.sample_rate as f64).round() as u64);
        if result.voiced() && self.tone_hz > 0.0 && self.is_tone_bleed(result.hz) {
            self.canceller.learn(frame, pos);
            self.smoother.reset();
            self.harmonics.reset();
            self.last_pitch = 0.0;
            return AnalysisFrame { t, dbfs, confidence: result.confidence, spectrum: Some(column), bleed: true, ..Default::default() };
        }
        if self.tone_hz <= 0.0 {
            return self.finish(frame, t, dbfs, column, result);
        }
        let guess = if result.voiced() { result.hz } else { self.last_pitch };
        let mut how = self.canceller.cancel(frame, pos, guess);
        if how == Cancelled::Nothing && !result.voiced() {
            // A loud tone can hide the voice's pitch. Try once without it.
            how = self.canceller.probe(frame, pos);
        }
        if how == Cancelled::Nothing {
            return self.finish(frame, t, dbfs, column, result);
        }
        let clean = std::mem::take(&mut self.canceller.out);
        let clean_db = rms_dbfs(&clean);
        let mut out = None;
        if clean_db < self.noise_gate_db {
            if how == Cancelled::Remembered {
                self.smoother.reset();
                self.harmonics.reset();
                self.last_pitch = 0.0;
                out = Some(AnalysisFrame { t, dbfs, confidence: result.confidence, spectrum: Some(column), bleed: true, ..Default::default() });
            }
        } else {
            self.resonance.spectrum(&clean);
            let again = self.detect(&clean);
            let usable = match how {
                Cancelled::Probed => again.voiced() && !self.canceller.overlaps(again.hz),
                _ => again.voiced() || !result.voiced(),
            };
            if usable {
                result = again;
                column = self.binner.apply(&self.resonance.power);
                let mut f = self.finish(&clean, t, dbfs, column, result);
                f.tone_removed = true;
                out = Some(f);
            }
        }
        self.canceller.out = clean;
        if let Some(f) = out {
            return f;
        }
        self.resonance.spectrum(frame);
        self.finish(frame, t, dbfs, column, result)
    }

    fn finish(&mut self, frame: &[f32], t: f64, dbfs: f64, column: SpectrumColumn, mut result: PitchResult) -> AnalysisFrame {
        let ratio = self.octave_guard.jump_from(result.hz).and_then(|prev| self.resonance.subharmonic_ratio(prev.min(result.hz)));
        result = self.octave_guard.check_with_evidence(result, ratio);
        self.last_pitch = result.hz;
        if !result.voiced() {
            self.smoother.reset();
            self.harmonics.reset();
            return AnalysisFrame { t, dbfs, confidence: result.confidence, spectrum: Some(column), ..Default::default() };
        }
        let display = self.smoother.push(result.hz);
        let (f1, f2) = self.resonance.formants(frame);
        let centroid = self.resonance.centroid();
        self.f1 = ema(self.f1, f1);
        self.f2 = ema(self.f2, f2);
        let (b1, b2) = self.resonance.bandwidths;
        self.b1 = ema(self.b1, b1);
        self.b2 = ema(self.b2, b2);
        self.f3 = ema(self.f3, self.resonance.f3);
        self.centroid = ema(self.centroid, centroid);
        let fresh = !self.harmonics.active;
        let mut harmonics = self.harmonics.update(&self.resonance.power, result.hz);
        if fresh {
            self.correction = None;
        }
        if let Some(h) = harmonics.as_mut() {
            if h.freqs[1] > 0.0 && f1 > 0.0 {
                if let Some(c) = vocal_tract_correction(result.hz, [(self.f1, self.b1), (self.f2, self.b2)], self.f3) {
                    let c = self.correction.map_or(c, |prev| prev + 0.35 * (c - prev));
                    self.correction = Some(c);
                    h.corrected_h1_h2_db = h.h1_h2_db + c as f32;
                    h.corrected = true;
                }
            }
        }
        AnalysisFrame {
            t,
            pitch: result.hz,
            display_pitch: display,
            confidence: result.confidence,
            dbfs,
            voiced: true,
            gated: false,
            f1: self.f1,
            f2: self.f2,
            centroid: self.centroid,
            spectrum: Some(column),
            harmonics,
            bleed: false,
            tone_removed: false,
        }
    }

    /// The tone is a pure sine, so a frame at its pitch with almost no overtones is leakage.
    fn is_tone_bleed(&self, hz: f64) -> bool {
        if (12.0 * (hz / self.tone_hz).log2()).abs() > 0.35 {
            return false;
        }
        let (freqs, peaks) = self.harmonics.measure(&self.resonance.power, self.tone_hz);
        let overtones: f64 = (1..HARMONIC_COUNT).filter(|&k| freqs[k] > 0.0).map(|k| peaks[k]).sum();
        peaks[0] > 0.0 && overtones < peaks[0] * 0.01
    }
}

// ------------------------------------------------------------------ worker

/// Detection settings shared lock-free with the worker thread.
pub struct DetectionParams {
    pub noise_gate: AtomicF32,
    pub confidence: AtomicF32,
    pub smoothing: AtomicBool,
    pub smoothing_window: AtomicUsize,
    pub octave_guard: AtomicBool,
    pub tone_hz: AtomicF32,
}

impl Default for DetectionParams {
    fn default() -> Self {
        Self {
            noise_gate: AtomicF32::new(-50.0),
            confidence: AtomicF32::new(0.8),
            smoothing: AtomicBool::new(true),
            smoothing_window: AtomicUsize::new(5),
            octave_guard: AtomicBool::new(false),
            tone_hz: AtomicF32::new(0.0),
        }
    }
}

impl DetectionParams {
    fn apply(&self, a: &mut VoiceAnalyzer) {
        a.noise_gate_db = self.noise_gate.load() as f64;
        a.tone_hz = self.tone_hz.load() as f64;
        a.detector.confidence_threshold = self.confidence.load() as f64;
        a.smoother.enabled = self.smoothing.load(Ordering::Relaxed);
        let len = self.smoothing_window.load(Ordering::Relaxed);
        if a.smoother.length() != len {
            a.smoother.set_length(len);
        }
        let guard = self.octave_guard.load(Ordering::Relaxed);
        if a.octave_guard.enabled != guard {
            a.octave_guard.reset();
            a.octave_guard.enabled = guard;
        }
    }
}

/// The analysis loop state, usable synchronously in tests.
pub struct AnalysisLoop {
    history: Arc<History>,
    source: Option<CaptureSource>,
    analyzer: VoiceAnalyzer,
    params: Arc<DetectionParams>,
    frames: Producer<AnalysisFrame>,
    window: Vec<f32>,
    origin: u64,
    next_end: u64,
    offset: f64,
}

impl AnalysisLoop {
    pub fn new(
        history: Arc<History>,
        source: Option<CaptureSource>,
        sample_rate: u32,
        params: Arc<DetectionParams>,
        offset: f64,
    ) -> (Self, Consumer<AnalysisFrame>) {
        let analyzer = VoiceAnalyzer::new(sample_rate);
        let (frames, rx) = RingBuffer::new(512);
        let origin = history.total_written();
        let window = vec![0.0; analyzer.window_size];
        let next_end = origin + analyzer.window_size as u64;
        (Self { history, source, analyzer, params, frames, window, origin, next_end, offset }, rx)
    }

    pub fn process_available(&mut self) -> usize {
        if let Some(src) = self.source.as_mut() {
            src.drain_into(&self.history);
        }
        self.params.apply(&mut self.analyzer);
        let total = self.history.total_written();
        let sr = self.analyzer.sample_rate as u64;
        let hop = self.analyzer.hop_size as u64;
        let win = self.analyzer.window_size as u64;
        if total > self.next_end + sr / 2 {
            self.next_end = total - hop;
        }
        let mut count = 0;
        while self.next_end <= total {
            if self.history.read_range(self.next_end - win, &mut self.window) {
                let t = self.offset + (self.next_end - self.origin) as f64 / sr as f64;
                let frame = self.analyzer.analyze_at(&self.window, t, self.next_end - win);
                let _ = self.frames.push(frame);
                count += 1;
            }
            self.next_end += hop;
        }
        count
    }
}

impl Drop for AnalysisLoop {
    fn drop(&mut self) {
        if let Some(src) = self.source.as_mut() {
            src.drain_into(&self.history);
            src.wipe();
        }
        self.window.zeroize();
    }
}

pub struct AnalysisWorker {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    rx: Consumer<AnalysisFrame>,
    pub hop_seconds: f64,
    pub window_size: usize,
}

impl AnalysisWorker {
    pub fn start(
        history: Arc<History>,
        source: Option<CaptureSource>,
        sample_rate: u32,
        params: Arc<DetectionParams>,
        offset: f64,
    ) -> Self {
        let (mut lp, rx) = AnalysisLoop::new(history, source, sample_rate, params, offset);
        let hop_seconds = lp.analyzer.hop_size as f64 / sample_rate as f64;
        let window_size = lp.analyzer.window_size;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::Builder::new()
            .name("voice-analysis".into())
            .spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    if lp.process_available() == 0 {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            })
            .expect("spawn analysis thread");
        Self { stop, handle: Some(handle), rx, hop_seconds, window_size }
    }
    pub fn next_frame(&mut self) -> Option<AnalysisFrame> {
        self.rx.pop().ok()
    }
    pub fn failed(&self) -> bool {
        self.handle.as_ref().is_some_and(|h| h.is_finished()) && !self.stop.load(Ordering::Relaxed)
    }
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for AnalysisWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

// ------------------------------------------------------------------ stats

#[derive(Clone, Copy, Debug, Default)]
pub struct StatsSnapshot {
    pub count: u64,
    pub minimum: f64,
    pub maximum: f64,
    pub mean: f64,
    pub median: f64,
    pub in_target_pct: f64,
    pub voiced_seconds: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Intonation {
    pub spread_st: f64,
    pub iqr_st: f64,
    pub std_st: f64,
    pub cue: &'static str,
}

pub const HISTOGRAM_BINS: usize = 450;

pub fn semitones(low: f64, high: f64) -> f64 {
    if low <= 0.0 || high <= 0.0 {
        0.0
    } else {
        12.0 * (high / low).log2()
    }
}

pub fn intonation_cue(spread: f64) -> &'static str {
    if spread < 2.0 {
        "Monotone"
    } else if spread < 5.0 {
        "Moderate"
    } else {
        "Expressive"
    }
}

pub fn coaching_cue(hz: f64, low: f64, high: f64) -> &'static str {
    if hz <= 0.0 {
        ""
    } else if (low..=high).contains(&hz) {
        "In band"
    } else if hz < low {
        if semitones(hz, low) <= 2.0 { "Slightly below" } else { "Below band" }
    } else if semitones(high, hz) <= 2.0 {
        "Slightly above"
    } else {
        "Above band"
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Summary {
    pub frames: u64,
    pub voiced_seconds: f64,
    pub min_hz: f64,
    pub max_hz: f64,
    pub mean_hz: f64,
    pub median_hz: f64,
    pub p10_hz: f64,
    pub p90_hz: f64,
    pub spread_st: f64,
    pub iqr_st: f64,
    pub in_target_pct: f64,
    pub target_low_hz: f64,
    pub target_high_hz: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ended_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Every pitch value, grouped by its 1 Hz histogram bin so lookups stay fast.
struct ExactValues {
    groups: Vec<std::cell::RefCell<(Vec<f32>, bool)>>,
}

impl ExactValues {
    fn new() -> Self {
        Self { groups: (0..HISTOGRAM_BINS).map(|_| Default::default()).collect() }
    }
    fn push(&mut self, bin: usize, v: f32) {
        let g = self.groups[bin].get_mut();
        g.0.push(v);
        g.1 = false;
    }
    fn clear(&mut self) {
        for g in &mut self.groups {
            g.get_mut().0 = Vec::new();
        }
    }
    fn with<R>(&self, bin: usize, f: impl FnOnce(&[f32]) -> R) -> R {
        let mut g = self.groups[bin].borrow_mut();
        if !g.1 {
            g.0.sort_unstable_by(f32::total_cmp);
            g.1 = true;
        }
        f(&g.0)
    }
    /// The value at sorted position `rank`.
    fn nth(&self, bins: &[u64; HISTOGRAM_BINS], mut rank: u64) -> f64 {
        for (i, &c) in bins.iter().enumerate() {
            if rank < c {
                return self.with(i, |v| v[rank as usize] as f64);
            }
            rank -= c;
        }
        0.0
    }
}

pub struct SessionStats {
    pub hop_seconds: f64,
    values: ExactValues,
    bins: [u64; HISTOGRAM_BINS],
    count: u64,
    sum: f64,
    semi_mean: f64,
    semi_m2: f64,
    min: f64,
    max: f64,
    seconds: f64,
}

impl Default for SessionStats {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionStats {
    pub fn new() -> Self {
        Self {
            hop_seconds: HOP_SECONDS,
            values: ExactValues::new(),
            bins: [0; HISTOGRAM_BINS],
            count: 0,
            sum: 0.0,
            semi_mean: 0.0,
            semi_m2: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            seconds: 0.0,
        }
    }
    pub fn reset(&mut self) {
        self.values.clear();
        self.bins = [0; HISTOGRAM_BINS];
        self.count = 0;
        self.sum = 0.0;
        self.semi_mean = 0.0;
        self.semi_m2 = 0.0;
        self.min = f64::INFINITY;
        self.max = f64::NEG_INFINITY;
        self.seconds = 0.0;
    }
    pub fn count(&self) -> u64 {
        self.count
    }
    /// Stats always use every recorded value, however long the session runs.
    pub fn is_exact(&self) -> bool {
        true
    }
    pub fn bins(&self) -> &[u64; HISTOGRAM_BINS] {
        &self.bins
    }
    pub fn edge(i: usize) -> f64 {
        PITCH_MIN + i as f64 * (PITCH_MAX - PITCH_MIN) / HISTOGRAM_BINS as f64
    }
    pub fn add(&mut self, hz: f64, duration: Option<f64>) {
        if hz <= 0.0 || !hz.is_finite() {
            return;
        }
        let width = (PITCH_MAX - PITCH_MIN) / HISTOGRAM_BINS as f64;
        let idx = (((hz - PITCH_MIN) / width) as i64).clamp(0, HISTOGRAM_BINS as i64 - 1) as usize;
        self.bins[idx] += 1;
        self.values.push(idx, hz as f32);
        self.count += 1;
        self.sum += hz;
        let semi = 12.0 * (hz / PITCH_MIN).log2();
        let delta = semi - self.semi_mean;
        self.semi_mean += delta / self.count as f64;
        self.semi_m2 += delta * (semi - self.semi_mean);
        self.min = self.min.min(hz);
        self.max = self.max.max(hz);
        self.seconds += duration.unwrap_or(self.hop_seconds);
    }
    pub fn snapshot(&self, low: f64, high: f64) -> StatsSnapshot {
        if self.count == 0 {
            return StatsSnapshot::default();
        }
        let (lo, hi) = (low as f32, high as f32);
        let mut inside = 0u64;
        for (i, &c) in self.bins.iter().enumerate() {
            if c == 0 {
                continue;
            }
            // The outer bins also hold values beyond the pitch range.
            let a = if i == 0 { f64::NEG_INFINITY } else { Self::edge(i) - 0.01 };
            let b = if i == HISTOGRAM_BINS - 1 { f64::INFINITY } else { Self::edge(i + 1) + 0.01 };
            if b < low || a > high {
                continue;
            }
            inside += if a >= low && b <= high {
                c
            } else {
                self.values.with(i, |v| v.iter().filter(|&&x| x >= lo && x <= hi).count() as u64)
            };
        }
        let mid = self.values.nth(&self.bins, self.count / 2);
        let median = if self.count % 2 == 1 { mid } else { 0.5 * (self.values.nth(&self.bins, self.count / 2 - 1) + mid) };
        StatsSnapshot {
            count: self.count,
            minimum: self.min,
            maximum: self.max,
            mean: self.sum / self.count as f64,
            median,
            in_target_pct: 100.0 * inside as f64 / self.count as f64,
            voiced_seconds: self.seconds,
        }
    }
    /// Percentile with linear interpolation between neighbouring values.
    pub fn percentile(&self, q: f64) -> f64 {
        if self.count == 0 {
            return 0.0;
        }
        let pos = q.clamp(0.0, 100.0) / 100.0 * (self.count - 1) as f64;
        let i = pos.floor() as u64;
        let a = self.values.nth(&self.bins, i);
        let frac = pos - i as f64;
        if frac <= 0.0 || i + 1 >= self.count {
            return a;
        }
        a + frac * (self.values.nth(&self.bins, i + 1) - a)
    }
    pub fn intonation(&self) -> Intonation {
        if self.count == 0 {
            return Intonation { cue: "", ..Default::default() };
        }
        let spread = semitones(self.percentile(10.0), self.percentile(90.0));
        Intonation {
            spread_st: spread,
            iqr_st: semitones(self.percentile(25.0), self.percentile(75.0)),
            std_st: (self.semi_m2 / self.count as f64).max(0.0).sqrt(),
            cue: intonation_cue(spread),
        }
    }
    pub fn summary(&self, low: f64, high: f64) -> Summary {
        let s = self.snapshot(low, high);
        let t = self.intonation();
        Summary {
            frames: s.count,
            voiced_seconds: r2(s.voiced_seconds),
            min_hz: r2(s.minimum),
            max_hz: r2(s.maximum),
            mean_hz: r2(s.mean),
            median_hz: r2(s.median),
            p10_hz: r2(self.percentile(10.0)),
            p90_hz: r2(self.percentile(90.0)),
            spread_st: r2(t.spread_st),
            iqr_st: r2(t.iqr_st),
            in_target_pct: r2(s.in_target_pct),
            target_low_hz: low,
            target_high_hz: high,
            ended_at: String::new(),
            notes: String::new(),
        }
    }
    /// Write the summary and histogram in English.
    pub fn export_csv(&self, path: &Path, low: f64, high: f64) -> std::io::Result<()> {
        self.export_csv_in(path, low, high, Lang::En)
    }

    /// Write the summary and histogram with labels in `lang`.
    pub fn export_csv_in(&self, path: &Path, low: f64, high: f64, lang: Lang) -> std::io::Result<()> {
        use std::io::Write;
        let s = self.summary(low, high);
        let mut file = std::fs::File::create(path)?;
        if lang != Lang::En {
            // Lets spreadsheet apps recognise accented letters.
            file.write_all("\u{feff}".as_bytes())?;
        }
        let l = |key: &'static str, text: &'static str| if lang == Lang::En { key } else { translate(lang, text) };
        let mut w = csv::WriterBuilder::new().flexible(true).from_writer(file);
        w.write_record([l("metric", "Metric"), l("value", "Value")])?;
        w.write_record([l("frames", "Frames"), &s.frames.to_string()])?;
        for (k, text, v) in [
            ("voiced_seconds", "Voiced time (s)", s.voiced_seconds),
            ("min_hz", "Minimum (Hz)", s.min_hz),
            ("max_hz", "Maximum (Hz)", s.max_hz),
            ("mean_hz", "Mean (Hz)", s.mean_hz),
            ("median_hz", "Median (Hz)", s.median_hz),
            ("p10_hz", "10th percentile (Hz)", s.p10_hz),
            ("p90_hz", "90th percentile (Hz)", s.p90_hz),
            ("spread_st", "Spread (semitones)", s.spread_st),
            ("iqr_st", "Interquartile range (semitones)", s.iqr_st),
            ("in_target_pct", "Time in target (%)", s.in_target_pct),
            ("target_low_hz", "Target minimum (Hz)", s.target_low_hz),
            ("target_high_hz", "Target maximum (Hz)", s.target_high_hz),
        ] {
            w.write_record([l(k, text), &v.to_string()])?;
        }
        w.write_record([""])?;
        w.write_record([l("bin_low_hz", "Bin start (Hz)"), l("bin_high_hz", "Bin end (Hz)"), l("frames", "Frames")])?;
        for (g, chunk) in self.bins.chunks(5).enumerate() {
            let lo = Self::edge(g * 5);
            let hi = Self::edge(g * 5 + chunk.len());
            let n: u64 = chunk.iter().sum();
            w.write_record([r2(lo).to_string(), r2(hi).to_string(), n.to_string()])?;
        }
        w.flush()
    }
}

/// Plain-text session report in the current interface language.
pub fn format_summary(s: &Summary, notes: &str, when: &str) -> String {
    use crate::i18n::{n0, n1, tr, trf};
    let note = |hz: f64| format!("{hz:.1} Hz ({})", hz_to_note(hz).0);
    let mut lines = vec![format!("Voice Training Pro – {}", tr("Session Summary"))];
    if !when.is_empty() {
        lines.push(trf("Date: {0}", &[&when]));
    }
    lines.push(trf("Voiced time: {0} s", &[&n1(s.voiced_seconds)]));
    lines.push(trf("Range: {0} to {1}", &[&note(s.min_hz), &note(s.max_hz)]));
    lines.push(trf("Median: {0}", &[&note(s.median_hz)]));
    lines.push(trf("Mean: {0}", &[&note(s.mean_hz)]));
    lines.push(trf("Typical range (P10–P90): {0}–{1} Hz", &[&n0(s.p10_hz), &n0(s.p90_hz)]));
    lines.push(trf("Intonation: {0} semitones spread, IQR {1} st ({2})", &[&n1(s.spread_st), &n1(s.iqr_st), &tr(intonation_cue(s.spread_st))]));
    lines.push(trf("Target: {0}–{1} Hz", &[&n0(s.target_low_hz), &n0(s.target_high_hz)]));
    lines.push(trf("Time in target: {0}%", &[&n1(s.in_target_pct)]));
    let notes = notes.trim();
    lines.push(trf("Notes: {0}", &[&if notes.is_empty() { tr("None") } else { notes }]));
    lines.join("\n")
}

#[derive(Default)]
pub struct PhraseTracker {
    pub count: u32,
    start: Option<f64>,
    last: f64,
    counted: bool,
    pub current: f64,
    pub longest: f64,
}

impl PhraseTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn update(&mut self, t: f64, voiced: bool) {
        if self.start.is_some() && t - self.last > 0.35 {
            self.end_phrase();
        }
        if !voiced {
            return;
        }
        let start = match self.start {
            Some(s) => s,
            None => {
                self.start = Some(t);
                self.counted = false;
                t
            }
        };
        self.last = t;
        self.current = t - start;
        self.longest = self.longest.max(self.current);
        if !self.counted && self.current >= 0.15 {
            self.counted = true;
            self.count += 1;
        }
    }
    pub fn end_phrase(&mut self) {
        self.start = None;
        self.current = 0.0;
    }
}
