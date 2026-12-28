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
