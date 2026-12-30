//! Synthetic signals and scratch directories shared by the integration tests.
#![allow(dead_code)]

use std::f64::consts::PI;
use std::path::PathBuf;

pub fn voice(hz: f64, sr: u32, seconds: f64, amp: f64) -> Vec<f32> {
    let n = (sr as f64 * seconds) as usize;
    let x: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 / sr as f64;
            (1..6).map(|k| (2.0 * PI * hz * k as f64 * t).sin() / k as f64).sum()
        })
        .collect();
    let peak = x.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    x.iter().map(|v| (amp * v / peak) as f32).collect()
}

pub fn series(f0: f64, weights: &[f64], n: usize, sr: u32) -> Vec<f32> {
    let total: f64 = weights.iter().sum();
    (0..n)
        .map(|i| {
            let t = i as f64 / sr as f64;
            let w: f64 = weights.iter().enumerate().map(|(k, a)| a * (2.0 * PI * f0 * (k + 1) as f64 * t).sin()).sum();
            (0.2 * w / total) as f32
        })
        .collect()
}

pub fn noise(n: usize) -> Vec<f32> {
    let mut s = 0x1234_5678u64;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            ((s >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.3
        })
        .collect()
}

pub fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("vtp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Vowel built from a tilted glottal source through cascaded two-pole formants.
/// `h1_boost` is the extra source level of H1 in dB; `tilt` is dB per octave.
pub fn vowel(f0: f64, formants: &[(f64, f64)], tilt: f64, h1_boost: f64, n: usize, sr: u32) -> Vec<f32> {
    let fs = 11025.0;
    let mut amps = Vec::new();
    let mut k = 1;
    while f0 * (k as f64) < 5000.0 {
        let f = f0 * k as f64;
        let mut db = tilt * (k as f64).log2() + if k == 1 { h1_boost } else { 0.0 };
        for &(fi, bw) in formants {
            db += voice_training_pro::dsp::formant_gain_db(f, fi, bw, fs);
        }
        amps.push((f, 10f64.powf(db / 20.0), (k as f64 * 2.4) % (2.0 * PI)));
        k += 1;
    }
    let x: Vec<f64> = (0..n).map(|i| amps.iter().map(|&(f, a, p)| a * (2.0 * PI * f * i as f64 / sr as f64 + p).sin()).sum()).collect();
    let peak = x.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    x.iter().map(|v| (0.3 * v / peak) as f32).collect()
}

pub const VOWELS: [(f64, f64, f64); 8] = [
    (730.0, 1090.0, 2440.0),
    (270.0, 2290.0, 3010.0),
    (300.0, 870.0, 2240.0),
    (530.0, 1840.0, 2480.0),
    (660.0, 1720.0, 2410.0),
    (570.0, 840.0, 2410.0),
    (440.0, 1020.0, 2240.0),
    (390.0, 1990.0, 2550.0),
];
