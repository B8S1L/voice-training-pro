//! Removes the reference tone from microphone audio, even while someone speaks.
//!
//! The tone is a steady sine at a known frequency. When it is clearly separate
//! from the voice, its level and phase are measured in each frame. When the
//! voice sits on the same pitch, the level and phase learned while the tone was
//! heard alone are carried forward and subtracted.

use std::f64::consts::TAU;

use zeroize::Zeroize;

/// Frames of learned leakage kept before it is treated as stale.
const MEMORY_FRAMES: u32 = 1500;

pub struct ToneCanceller {
    sr: f64,
    window: Vec<f64>,
    window_sum: f64,
    hz: f64,
    /// Learned leakage as a complex amplitude referred to sample 0.
    learned: (f64, f64),
    learned_hz: f64,
    age: u32,
    known: bool,
    /// Clock mismatch between speaker and microphone, in Hz.
    drift: f64,
    /// Seconds of tone the drift estimate rests on.
    tracked: f64,
    last: Option<(f64, u64)>,
    pub out: Vec<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cancelled {
    Nothing,
    /// The tone was measured in this frame and removed.
    Measured,
    /// A previously learned tone was removed.
    Remembered,
    /// Trial removal while the voice pitch is still unknown.
    Probed,
}

impl ToneCanceller {
    pub fn new(sr: u32, n: usize) -> Self {
        let window: Vec<f64> = (0..n).map(|i| 0.5 - 0.5 * (TAU * i as f64 / (n - 1) as f64).cos()).collect();
        let window_sum = window.iter().sum();
        Self {
            sr: sr as f64,
            window,
            window_sum,
            hz: 0.0,
            learned: (0.0, 0.0),
            learned_hz: 0.0,
            age: 0,
            known: false,
            drift: 0.0,
            tracked: 0.0,
            last: None,
            out: vec![0.0; n],
        }
    }

    pub fn reset(&mut self) {
        self.known = false;
        self.learned = (0.0, 0.0);
        self.age = 0;
        self.drift = 0.0;
        self.tracked = 0.0;
        self.last = None;
    }

    /// Forget learned leakage when the tone changes.
    pub fn set_tone(&mut self, hz: f64) {
        if (hz - self.hz).abs() > 1e-6 {
            self.hz = hz;
            self.reset();
        }
    }

    fn phase_at(&self, hz: f64, pos: u64) -> f64 {
        // Keep precision over long sessions by reducing whole cycles.
        ((hz / self.sr) * pos as f64).fract() * TAU
    }

    /// Complex amplitude of `hz` in `x`, referred to absolute sample 0.
    fn measure(&self, x: &[f32], hz: f64, pos: u64) -> (f64, f64) {
        let mean = x.iter().map(|&v| v as f64).sum::<f64>() / x.len() as f64;
        let step = TAU * hz / self.sr;
        let (ds, dc) = step.sin_cos();
        let (mut s, mut c) = self.phase_at(hz, pos).sin_cos();
        let (mut re, mut im) = (0.0, 0.0);
        for (&v, &w) in x.iter().zip(&self.window) {
            let v = (v as f64 - mean) * w;
            re += v * c;
            im -= v * s;
            let nc = c * dc - s * ds;
            s = s * dc + c * ds;
            c = nc;
        }
        let k = 2.0 / self.window_sum;
        (re * k, im * k)
    }

    fn subtract(&mut self, x: &[f32], hz: f64, pos: u64, amp: (f64, f64)) {
        let step = TAU * hz / self.sr;
        let (ds, dc) = step.sin_cos();
        let (mut s, mut c) = self.phase_at(hz, pos).sin_cos();
        for (o, &v) in self.out.iter_mut().zip(x) {
            *o = (v as f64 - (amp.0 * c - amp.1 * s)) as f32;
            let nc = c * dc - s * ds;
            s = s * dc + c * ds;
            c = nc;
        }
    }

    /// Remember the leakage in a frame that holds only the tone.
    pub fn learn(&mut self, x: &[f32], pos: u64) {
        // Track drift against the nominal frequency so every correction counts.
        let raw = self.measure(x, self.hz, pos);
        let phase = raw.1.atan2(raw.0);
        let mut hz = if self.known { self.learned_hz } else { self.hz };
        if let Some((prev, at)) = self.last.filter(|&(_, at)| pos > at && ((pos - at) as f64) < self.sr * 0.2) {
            let dt = (pos - at) as f64 / self.sr;
            let mut d = phase - prev - TAU * self.drift * dt;
            d -= TAU * (d / TAU).round();
            let err = d / TAU / dt;
            self.tracked += dt;
            let gain = (dt / self.tracked).max(0.02);
            self.drift = (self.drift + gain * err).clamp(-self.hz * 0.005, self.hz * 0.005);
            let next = self.hz + self.drift;
            // Rotate the remembered leakage about this frame's centre into the new frame of reference.
            let centre = pos as f64 + (self.window.len() as f64 - 1.0) / 2.0;
            let (s, c) = (-TAU * ((next - hz) / self.sr * centre).fract()).sin_cos();
            self.learned = (self.learned.0 * c - self.learned.1 * s, self.learned.0 * s + self.learned.1 * c);
            hz = next;
        }
        let amp = if hz == self.hz { raw } else { self.measure(x, hz, pos) };
        self.learned = if self.known { (0.7 * self.learned.0 + 0.3 * amp.0, 0.7 * self.learned.1 + 0.3 * amp.1) } else { amp };
        self.learned_hz = hz;
        self.last = Some((phase, pos));
        self.known = true;
        self.age = 0;
    }

    /// True when a voice harmonic lies too close to the tone to tell them apart.
    pub fn overlaps(&self, f0: f64) -> bool {
        if f0 <= 0.0 || self.hz <= 0.0 {
            return false;
        }
        let k = (self.hz / f0).round().max(1.0);
        let resolution = 2.5 * self.sr / self.window.len() as f64;
        (self.hz - k * f0).abs() < resolution.max(f0 * 0.02 * k)
    }

    /// Remove whatever sits at the tone frequency without learning from it.
    pub fn probe(&mut self, x: &[f32], pos: u64) -> Cancelled {
        let amp = self.measure(x, self.hz, pos);
        if self.hz <= 0.0 || amp.0.hypot(amp.1) < 1e-5 {
            return Cancelled::Nothing;
        }
        self.subtract(x, self.hz, pos, amp);
        Cancelled::Probed
    }

    /// Write `x` without the tone into `self.out`. `f0` is the voice pitch, or 0 if unknown.
    pub fn cancel(&mut self, x: &[f32], pos: u64, f0: f64) -> Cancelled {
        if self.hz <= 0.0 {
            return Cancelled::Nothing;
        }
        if self.known {
            self.age += 1;
            if self.age > MEMORY_FRAMES {
                self.reset();
            }
        }
        if f0 > 0.0 && !self.overlaps(f0) {
            let amp = self.measure(x, self.hz, pos);
            let level = amp.0.hypot(amp.1);
            if level < 1e-5 {
                return Cancelled::Nothing;
            }
            // Between harmonics only leakage can sit at this frequency.
            if !self.known {
                self.learned = amp;
                self.learned_hz = self.hz;
                self.known = true;
            } else {
                let same = self.measure(x, self.learned_hz, pos);
                self.learned = (0.9 * self.learned.0 + 0.1 * same.0, 0.9 * self.learned.1 + 0.1 * same.1);
            }
            self.age = 0;
            self.subtract(x, self.hz, pos, amp);
            return Cancelled::Measured;
        }
        if !self.known {
            return Cancelled::Nothing;
        }
        // Never remove more than is present, in case the leakage has dropped.
        let now = self.measure(x, self.learned_hz, pos);
        let (have, want) = (now.0.hypot(now.1), self.learned.0.hypot(self.learned.1));
        let mut amp = self.learned;
        if f0 <= 0.0 && have < want * 0.5 {
            amp = now;
        }
        self.subtract(x, self.learned_hz, pos, amp);
        Cancelled::Remembered
    }
}

impl Drop for ToneCanceller {
    fn drop(&mut self) {
        self.out.zeroize();
    }
}
