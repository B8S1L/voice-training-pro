//! H1–H8 harmonic extraction and the harmonics view.

mod common;

use common::{noise, series, temp_dir};
use eframe::egui;
use voice_training_pro::app::{App, View};
use voice_training_pro::dsp::*;
use voice_training_pro::themes;
use voice_training_pro::ui::{self, harmonics::CAVEAT};

#[test]
fn harmonics_series() {
    let mut a = VoiceAnalyzer::new(48000);
    let f = a.analyze(&series(180.0, &[1.0, 0.5, 0.35, 0.25], a.window_size, 48000), 0.0);
    let h = f.harmonics.unwrap();
    for k in 0..4 {
        assert!((h.freqs[k] - 180.0 * (k + 1) as f32).abs() < 3.0);
    }
    assert!((h.h1_h2_db - 6.02).abs() < 1.0);
    assert!((h.levels_db[3] + 12.04).abs() < 1.0);
    let mut b = VoiceAnalyzer::new(48000);
    let heavy = b.analyze(&series(180.0, &[0.4, 1.0, 0.6, 0.3], b.window_size, 48000), 0.0).harmonics.unwrap();
    assert!(heavy.h1_h2_db < 0.0);
    assert_eq!(harmonic_cue(heavy.h1_h2_db), "Heavier / brighter");
    assert_eq!(harmonic_cue(10.0), "Lighter / softer");
    assert_eq!(harmonic_cue(0.0), "Balanced");
}

#[test]
fn harmonics_clear_on_silence() {
    let mut a = VoiceAnalyzer::new(48000);
    let n = a.window_size;
    let v = series(150.0, &[1.0, 0.6, 0.4], n, 48000);
    assert!(a.analyze(&v, 0.0).harmonics.is_some());
    let quiet: Vec<f32> = v.iter().map(|s| s * 1e-4).collect();
    let g = a.analyze(&quiet, 0.02);
    assert!(g.gated && g.harmonics.is_none());
    assert!(a.harmonics.levels.iter().all(|&l| l == HARMONIC_FLOOR_DB));
    assert!(a.analyze(&v, 0.04).harmonics.is_some());
    let u = a.analyze(&noise(n), 0.06);
    assert!(!u.gated && !u.voiced && u.harmonics.is_none());
    assert!(a.harmonics.levels.iter().all(|&l| l == HARMONIC_FLOOR_DB));
}

#[test]
fn pause_holds_harmonics_across_views() {
    let mut app = App::new(Some(temp_dir("pause")), false);
    let mut a = VoiceAnalyzer::new(48000);
    let f1 = a.analyze(&series(165.0, &[1.0, 0.4, 0.3], a.window_size, 48000), 0.0);
    let f2 = a.analyze(&series(250.0, &[1.0, 0.4, 0.3], a.window_size, 48000), 0.02);
    app.feed_frames(&[f1]);
    app.set_view(View::Harmonics);
    app.set_paused(true);
    app.feed_frames(&[f2]);
    for v in [View::Pitch, View::Spectrogram, View::Harmonics] {
        app.set_view(v);
        assert_eq!(app.spectrum.harmonics, Some(f1.harmonics.unwrap().freqs));
        assert_eq!(app.harmonics.data, f1.harmonics.unwrap());
    }
    app.set_paused(false);
    assert_eq!(app.spectrum.harmonics, Some(f2.harmonics.unwrap().freqs));
}

#[test]
fn all_eight_harmonics_are_found() {
    let mut a = VoiceAnalyzer::new(48000);
    let w = [1.0, 0.8, 0.6, 0.5, 0.4, 0.3, 0.25, 0.2];
    let h = a.analyze(&series(200.0, &w, a.window_size, 48000), 0.0).harmonics.unwrap();
    for k in 0..HARMONIC_COUNT {
        assert!((h.freqs[k] - 200.0 * (k + 1) as f32).abs() < 4.0, "H{} {}", k + 1, h.freqs[k]);
    }
    assert_eq!(h.levels_db[0], 0.0);
}

#[test]
fn levels_are_smoothed() {
    let mut a = VoiceAnalyzer::new(48000);
    let n = a.window_size;
    let first = a.analyze(&series(180.0, &[1.0, 0.5, 0.3], n, 48000), 0.0).harmonics.unwrap();
    let next = a.analyze(&series(180.0, &[1.0, 0.1, 0.3], n, 48000), 0.02).harmonics.unwrap();
    assert!(next.levels_db[1] < first.levels_db[1]);
    assert!(next.levels_db[1] > -19.0, "jumped straight to {}", next.levels_db[1]);
}

#[test]
fn renders_under_forest_moss() {
    assert!(CAVEAT.contains("same vowel"));
    let mut app = App::new(Some(temp_dir("harm-render")), false);
    app.theme = themes::index_of("Forest Moss").unwrap();
    let mut a = VoiceAnalyzer::new(48000);
    let f = a.analyze(&series(165.0, &[1.0, 0.5, 0.3], a.window_size, 48000), 0.0);
    app.feed_frames(&[f]);
    app.set_view(View::Harmonics);
    assert!(app.harmonics.inspect(0).is_some());
    let ctx = egui::Context::default();
    app.t().apply(&ctx);
    let out = ctx.run(egui::RawInput::default(), |ctx| ui::draw(&mut app, ctx));
    assert!(!out.shapes.is_empty());
    app.reset_session();
    assert!(!app.harmonics.active);
}
