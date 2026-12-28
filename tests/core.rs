//! Core audio, DSP and playback behaviour.

mod common;

use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Instant;

use common::{noise, voice};
use voice_training_pro::audio::*;
use voice_training_pro::dsp::*;
use voice_training_pro::playback::*;
use zeroize::Zeroizing;

#[test]
fn yin_accuracy() {
    for sr in [16000, 44100, 48000, 96000] {
        let mut det = YinPitchDetector::new(sr);
        for hz in [55.0, 82.4, 110.0, 165.0, 220.0, 330.0, 440.0, 490.0] {
            let f = voice(hz, sr, 0.3, 0.3);
            let r = det.detect(&f[..det.window_size]);
            assert!(r.voiced(), "{sr} {hz}");
            assert!((r.hz - hz).abs() / hz < 0.01, "{sr} {hz} {}", r.hz);
        }
    }
}

#[test]
fn gate_and_noise() {
    let mut a = VoiceAnalyzer::new(44100);
    let n = a.window_size;
    assert!(!a.analyze(&noise(n), 0.0).voiced);
    let q = a.analyze(&vec![0.0; n], 0.0);
    assert!(q.gated && !q.voiced && q.spectrum.is_none());
    let f = voice(200.0, 44100, 0.2, 0.01);
    a.noise_gate_db = -20.0;
    assert!(a.analyze(&f[..n], 0.0).gated);
    a.noise_gate_db = -70.0;
    assert!(a.analyze(&f[..n], 0.0).voiced);
}

#[test]
fn formants() {
    let sr = 44100;
    let mut a = VoiceAnalyzer::new(sr);
    let x: Vec<f32> = (0..a.window_size)
        .map(|i| {
            let t = i as f64 / sr as f64;
            (1..40)
                .map(|k| {
                    let f = 120.0 * k as f64;
                    let g = (-((f - 700.0) / 120.0).powi(2)).exp() + 0.6 * (-((f - 1200.0) / 150.0).powi(2)).exp() + 0.02;
                    g * (2.0 * PI * f * t).sin()
                })
                .sum::<f64>() as f32
        })
        .collect();
    let (f1, f2) = a.resonance.formants(&x);
    assert!((f1 - 700.0).abs() < 150.0, "{f1}");
    assert!((f2 - 1200.0).abs() < 200.0, "{f2}");
}

#[test]
fn helpers() {
    assert!(rms_dbfs(&[1.0; 100]).abs() < 1e-9);
    assert_eq!(hz_to_note(220.0).0, "A3");
    assert_eq!(hz_to_note(261.63).0, "C4");
    let mut s = MedianSmoother::new(3);
    s.push(100.0);
    s.push(100.0);
    assert_eq!(s.push(300.0), 100.0);
    s.enabled = false;
    assert_eq!(s.push(300.0), 300.0);
}

#[test]
fn analysis_loop_frames() {
    let h = Arc::new(History::new(44100 * 2));
    let (mut lp, mut rx) = AnalysisLoop::new(h.clone(), None, 44100, Arc::default(), 0.0);
    let sig = voice(180.0, 44100, 1.0, 0.3);
    let count: usize = sig.chunks(4410).map(|c| {
        h.write(c);
        lp.process_available()
    }).sum();
    assert!(count > 45);
    let frames: Vec<_> = std::iter::from_fn(|| rx.pop().ok()).collect();
    assert_eq!(frames.len(), count);
    assert!(frames.iter().all(|f| f.voiced));
    assert!((frames[1].t - frames[0].t - 0.02).abs() < 1e-3);
    let col = frames[0].spectrum.unwrap();
    assert!(col.iter().copied().fold(0.0, f32::max) > 0.5);
}

#[test]
fn history_wraparound_and_clear() {
    let h = History::new(10);
    let a: Vec<f32> = (0..15).map(|i| i as f32).collect();
    h.write(&a[..7]);
    h.write(&a[7..]);
    assert_eq!(&h.read_latest(None)[..], &a[5..]);
    let mut out = [0.0; 4];
    assert!(h.read_range(8, &mut out));
    assert_eq!(&out, &a[8..12]);
    assert!(!h.read_range(0, &mut out[..2]));
    let b: Vec<f32> = (100..125).map(|i| i as f32).collect();
    h.write(&b);
    assert_eq!(&h.read_latest(None)[..], &b[15..]);
    h.clear();
    assert_eq!(h.available(), 0);
    assert!(h.is_wiped());
}

#[test]
fn engine_stereo_pause_and_lengths() {
    let mut e = AudioEngine::new();
    e.configure(16000, None);
    assert_eq!(e.history.capacity(), 16000 * 30);
    e.feed(&[0.2, 0.4].repeat(100), 2);
    assert!((e.snapshot(None)[0] - 0.3).abs() < 1e-6);
    e.set_paused(true);
    e.feed(&[1.0; 100], 1);
    assert_eq!(e.history.available(), 100);
    e.set_paused(false);
    e.feed(&vec![0.5; 16000 * 15], 1);
    assert_eq!(e.snapshot(Some(5.0)).len(), 16000 * 5);
    e.shutdown();
    assert_eq!(e.history.available(), 0);
    assert!(e.history.is_wiped());
}

#[test]
fn spsc_overflow_is_counted_and_wiped() {
    let e = AudioEngine::new();
    let (mut sink, mut src) = e.channel(1);
    sink.push_interleaved(&vec![0.5f32; e.sample_rate as usize + 10]);
    assert_eq!(e.overflow_count(), 1);
    src.wipe();
    assert_eq!(src.pending(), 0);
}

#[test]
fn health_classification() {
    assert_eq!(classify_health(false, 0.1, 0), Health::Ok);
    assert_eq!(classify_health(false, 0.1, 2), Health::Xrun);
    assert_eq!(classify_health(false, 2.5, 0), Health::Disconnected);
    assert_eq!(classify_health(true, 0.0, 0), Health::Disconnected);
}

fn block<R: Renderer>(r: &mut R, n: usize) -> (Vec<f32>, bool) {
    r.begin_block(n);
    let out = (0..n).map(|_| r.next_sample()).collect();
    (out, r.end_block())
}

#[test]
fn tone_envelope() {
    let tone = ToneGenerator::new(220.0, 0.5);
    let mut osc = ToneOsc::new(tone.control(), 44100);
    let (first, done) = block(&mut osc, 512);
    assert!(!done && first[0].abs() < 0.01);
    let mut steady = vec![];
    for _ in 0..10 {
        steady = block(&mut osc, 512).0;
    }
    assert!(steady.iter().fold(0.0f32, |m, v| m.max(v.abs())) > 0.45);
    tone.stop();
    let mut res = (vec![], false);
    for _ in 0..10 {
        res = block(&mut osc, 512);
        if res.1 {
            break;
        }
    }
    assert!(res.1);
    assert_eq!(*res.0.last().unwrap(), 0.0);
}

#[test]
fn replay_resamples_and_wipes() {
    let ctl = Arc::new(ReplayControl::default());
    let mut src = ReplaySource::load(Zeroizing::new(vec![0.3; 4410]), 44100, 48000, ctl);
    assert_eq!(src.len(), 4800);
    let mut n = 0;
    loop {
        n += 1;
        if block(&mut src, 1000).1 {
            break;
        }
    }
    assert_eq!(n, 5);
    assert!(src.samples().iter().all(|&v| v == 0.0));

    let ctl = Arc::new(ReplayControl::default());
    let mut src = ReplaySource::load(Zeroizing::new(vec![0.3; 44100]), 44100, 44100, ctl.clone());
    ctl.stop();
    assert!(block(&mut src, 1000).1);
    assert!(src.samples().iter().all(|&v| v == 0.0));
}

/// Hardware smoke test: `cargo test live_audio -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_audio() {
    let (ins, outs) = scan_devices();
    for d in &ins.devices {
        eprintln!("in  {}", d.label);
    }
    for d in &outs.devices {
        eprintln!("out {}", d.label);
    }
    let mut e = AudioEngine::new();
    let mut src = e.start(&ins.devices[ins.default.unwrap()]).unwrap();
    let t0 = Instant::now();
    let mut max_gap = 0.0f64;
    let mut last = Instant::now();
    while t0.elapsed().as_secs_f64() < 3.0 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        if src.drain_into(&e.history) > 0 {
            max_gap = max_gap.max(last.elapsed().as_secs_f64());
            last = Instant::now();
        }
    }
    eprintln!(
        "rate {} buffered {:.2}s max gap {:.3}s xruns {} health {:?}",
        e.sample_rate,
        e.buffered_seconds(),
        max_gap,
        e.overflow_count(),
        e.health()
    );
    assert!(e.buffered_seconds() > 2.0);
    assert_eq!(e.health(), Health::Ok);
    e.shutdown();
    let mut r = ReplayPlayer::default();
    r.play(Zeroizing::new(vec![0.0; 22050]), 44100, &outs.devices[outs.default.unwrap()]).unwrap();
    let t0 = Instant::now();
    while r.is_playing() && t0.elapsed().as_secs() < 3 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        r.poll();
    }
    eprintln!("replay of 0.5s finished in {:.2}s", t0.elapsed().as_secs_f64());
    assert!(!r.is_playing());
}
