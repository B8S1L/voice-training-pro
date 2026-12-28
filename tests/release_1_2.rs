//! Features added in 1.2.

mod common;

use common::{series, temp_dir, voice};
use eframe::egui::{self, Key};
use voice_training_pro::app::{App, Drawer, View};
use voice_training_pro::audio::{alsa_label, classify_health, Health};
use voice_training_pro::dsp::*;
use voice_training_pro::storage::Settings;
use voice_training_pro::themes;
use voice_training_pro::training::ProgressMetric;
use voice_training_pro::ui;

#[test]
fn formant_correction_cancels_resonance() {
    assert!(formant_gain_db(0.0, 700.0, 100.0, 11025.0).abs() < 1e-9);
    assert!(formant_gain_db(700.0, 700.0, 100.0, 11025.0) > 10.0);
    // A formant above H2 boosts H2 more than H1, so the correction is positive.
    let c = h1_h2_correction(150.0, [(700.0, 100.0), (1200.0, 120.0)]).unwrap();
    assert!(c > 0.5 && c < 5.0, "{c}");
    assert!(h1_h2_correction(150.0, [(0.0, 0.0), (0.0, 0.0)]).is_none());

    let mut a = VoiceAnalyzer::new(48000);
    let h = a.analyze(&voice(150.0, 48000, 0.2, 0.3)[..a.window_size], 0.0).harmonics.unwrap();
    assert!(h.corrected);
    assert_ne!(h.corrected_h1_h2_db, h.h1_h2_db);
}

#[test]
fn tone_bleed_is_ignored_but_voice_is_kept() {
    let mut a = VoiceAnalyzer::new(48000);
    let n = a.window_size;
    let sine = series(220.0, &[1.0], n, 48000);
    assert!(a.analyze(&sine, 0.0).voiced);
    a.tone_hz = 220.0;
    let f = a.analyze(&sine, 0.02);
    assert!(f.bleed && !f.voiced);
    let f = a.analyze(&voice(220.0, 48000, 0.2, 0.3)[..n], 0.04);
    assert!(f.voiced && !f.bleed);
    let f = a.analyze(&series(150.0, &[1.0], n, 48000), 0.06);
    assert!(f.voiced && !f.bleed);

    for sr in [44100, 48000] {
        let mut a = VoiceAnalyzer::new(sr);
        for hz in [110.0, 130.8, 165.0, 196.0, 261.6, 330.0, 440.0] {
            a.tone_hz = hz;
            let mut sine = series(hz, &[1.0], a.window_size, sr);
            for (v, n) in sine.iter_mut().zip(common::noise(a.window_size)) {
                *v += n * 0.01;
            }
            assert!(a.analyze(&sine, 0.0).bleed, "{hz} Hz at {sr}");
            let v = voice(hz, sr, 0.2, 0.3);
            assert!(!a.analyze(&v[..a.window_size], 0.02).bleed, "voice {hz} Hz at {sr}");
        }
    }
}

#[test]
fn long_sessions_keep_fine_precision() {
    let mut s = SessionStats::new(100);
    for _ in 0..1000 {
        s.add(173.37, None);
    }
    assert!(!s.is_exact());
    assert!((s.snapshot(170.0, 180.0).median - 173.37).abs() < 0.05);
}

#[test]
fn disconnect_is_noticed_within_about_a_second() {
    assert_eq!(classify_health(false, 1.1, 0), Health::Disconnected);
    assert_eq!(alsa_label("default", "default"), "System default");
    assert_eq!(alsa_label("plughw:CARD=PCH,DEV=0", "HDA Intel PCH, ALC897 Analog"), "HDA Intel PCH · ALC897 Analog");
    assert_eq!(alsa_label("plughw:CARD=Mic,DEV=0", "USB Mic, USB Audio"), "USB Mic");
}

#[test]
fn replay_audio_expires() {
    let mut app = App::new(Some(temp_dir("retention")), false);
    app.begin_analysis(None);
    app.engine.feed(&[0.1; 4410], 1);
    app.stop_listening();
    assert!(app.retention_left().is_some_and(|l| l > 290.0));
    app.set_retention(-1.0);
    assert!(app.retention_left().is_none());
    app.set_retention(0.0);
    app.step(0.016);
    assert_eq!(app.engine.history.available(), 0);

    app.begin_analysis(None);
    app.engine.feed(&[0.1; 4410], 1);
    app.stop_listening();
    assert_eq!(app.engine.history.available(), 0);
    app.shutdown();
}

#[test]
fn new_settings_round_trip_and_default() {
    let old: Settings = serde_json::from_str(r#"{"theme":"Forest Moss"}"#).unwrap();
    assert!(old.formant_correction && old.ignore_bleed);
    assert_eq!(old.replay_retention, 300.0);

    let dir = temp_dir("new-settings");
    let mut app = App::new(Some(dir.clone()), false);
    app.request_persistence(true);
    app.harmonics.corrected = false;
    app.ignore_bleed = false;
    app.set_retention(60.0);
    app.ui_scale = 0.9;
    app.shutdown();
    let again = App::new(Some(dir.clone()), false);
    assert!(!again.harmonics.corrected && !again.ignore_bleed);
    assert_eq!(again.retention, 60.0);
    assert!((again.ui_scale - 0.9).abs() < 1e-6);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn key(k: Key) -> egui::Event {
    egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

fn press(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0))),
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| ui::draw(app, ctx));
}

#[test]
fn keyboard_shortcuts() {
    let ctx = egui::Context::default();
    themes::install_fonts(&ctx);
    let mut app = App::new(Some(temp_dir("keys")), false);
    press(&ctx, &mut app, vec![key(Key::P)]);
    assert!(app.paused);
    press(&ctx, &mut app, vec![key(Key::Num3)]);
    assert_eq!(app.view, View::Harmonics);
    press(&ctx, &mut app, vec![key(Key::C)]);
    assert!(!app.harmonics.corrected);
    press(&ctx, &mut app, vec![key(Key::R)]);
    assert!(app.status.contains("Nothing to replay"));
    press(&ctx, &mut app, vec![egui::Event::Text("?".into())]);
    assert_eq!(app.drawer, Some(Drawer::Shortcuts));
    press(&ctx, &mut app, vec![key(Key::H)]);
    assert_eq!(app.drawer, Some(Drawer::History));

    // Typing in a text box must not trigger shortcuts.
    ctx.memory_mut(|m| m.request_focus(egui::Id::new("typing")));
    press(&ctx, &mut app, vec![key(Key::Num1)]);
    assert_eq!(app.view, View::Harmonics);
}

fn summary(day: u32, pct: f64, median: f64) -> Summary {
    Summary {
        frames: 1000,
        voiced_seconds: 120.0,
        median_hz: median,
        in_target_pct: pct,
        spread_st: 4.0,
        target_low_hz: 145.0,
        target_high_hz: 185.0,
        ended_at: format!("2026-12-{day:02}T09:00:00"),
        ..Default::default()
    }
}

#[test]
fn progress_chart_tracks_sessions() {
    let h: Vec<Summary> = (1..=6).map(|d| summary(d, 40.0 + d as f64 * 5.0, 150.0 + d as f64)).collect();
    assert!(ProgressMetric::InTarget.trend(&h).unwrap() > 0.0);
    assert!(ProgressMetric::InTarget.trend(&h[..1]).is_none());
    let (lo, hi) = ProgressMetric::Median.range(&h);
    assert!(lo < 145.0 && hi > 185.0);

    let ctx = egui::Context::default();
    themes::install_fonts(&ctx);
    let mut app = App::new(Some(temp_dir("progress")), false);
    app.store.history = h;
    app.drawer = Some(Drawer::History);
    for i in 0..ProgressMetric::ALL.len() {
        app.progress_metric = i;
        press(&ctx, &mut app, vec![egui::Event::PointerMoved(egui::pos2(1200.0, 300.0))]);
    }
}

#[test]
fn interface_fits_small_windows() {
    assert_eq!(ui::fit_zoom(egui::vec2(1440.0, 900.0), 1.0), 1.0);
    let z = ui::fit_zoom(egui::vec2(960.0, 600.0), 1.0);
    assert!(z < 1.0 && z >= 0.7);
    assert_eq!(ui::fit_zoom(egui::vec2(400.0, 300.0), 1.0), 0.7);
    assert_eq!(ui::fit_zoom(egui::vec2(1920.0, 1080.0), 1.25), 1.25);
}
